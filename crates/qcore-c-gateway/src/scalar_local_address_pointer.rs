// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card **SCALAR-FORMS-LOCAL-ADDRESS-POINTER**: admit a frame-local pointer
//! variable initialized from the address of an automatic scalar local
//! (`T *_vp = &_uva;`), lowering `*_vp` stores and reads to `_uva`'s own
//! scalar place (`ForgetScalar { destination: "_uva" }` / pure scalar read)
//! with no identity, no custody, and no heap dereference obligation.
//!
//! ## Fail-closed boundaries
//!
//! A pointer local `_vp` is admitted ONLY when ALL of the following hold
//! across the entire enclosing function's Clang AST:
//!
//! * `_vp` is an automatic-storage `VarDecl` in this function (never `static`,
//!   `_Thread_local`, file-scope, or `ParmVarDecl`), unshadowed across all
//!   declarations in the function, and neither `volatile` nor `_Atomic`.
//! * `_vp`'s type is a pointer to a non-pointer, non-`volatile`, non-`_Atomic`
//!   scalar (builtin scalar or admitted enum; never `void *`, function pointer,
//!   pointer-to-pointer, or aggregate pointer).
//! * `_vp` is initialized at its `VarDecl` to `&_uva` (with optional
//!   parentheses and qualifier-only pointer conversions that preserve the
//!   exact unqualified scalar pointee type and never strip `const` or touch
//!   `volatile`/`_Atomic`).
//! * `_uva` is an automatic scalar object of the same frame
//!   (`scalar_statement_forms::Destination::ScalarObject`: automatic storage,
//!   non-pointer, non-volatile, non-atomic, unshadowed).
//! * No `LabelStmt`/`CaseStmt`/`DefaultStmt` after `_vp`'s `DeclStmt` in its
//!   enclosing scope can reach a reference to `_vp` without executing `_vp`'s
//!   initializer.
//! * Every `DeclRefExpr` referencing `_vp` in the function is the direct
//!   operand of `UnaryOperator "*"` (peeling only `ParenExpr` and at most one
//!   `ImplicitCastExpr(LValueToRValue)`), and that `UnaryOperator "*"` is
//!   never the operand of `UnaryOperator "&"` (blocking `&(*_vp)` escape).
//!   This positively forbids reassignment, pointer arithmetic, subscripting,
//!   taking `&_vp`, passing `_vp` to any call, returning `_vp`, storing `_vp`
//!   to any memory/local/member, casting `_vp`, or comparing `_vp`.
//!
//! Every non-local, escaping, custody-carrying, volatile, type-punned, or
//! rebound case stays fail-closed (`Unknown`).
//!
//! The Lean 4 parity model is `QCore.ScalarLocalAddressPointer`.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::cast_semantics::{ConversionClass, Pointee, TypeClass, classify_node, type_class};
use crate::scalar_statement_forms::{Destination, declarations_named, object_class};
use crate::typed_access_path::qual;
use crate::typed_c_ast::{children, kind};

/// A verified frame-local pointer variable (`T *_vp = &_uva;`) that only ever
/// designates an automatic scalar local `_uva` of the same frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocalAddressTarget {
    pub(crate) pointer_id: String,
    pub(crate) target_id: String,
    pub(crate) target_name: String,
}

/// Peel zero or more `ParenExpr` wrappers.
fn peel_parens(mut node: &Value) -> Option<&Value> {
    while kind(node) == "ParenExpr" {
        let [inner] = children(node) else {
            return None;
        };
        node = inner;
    }
    Some(node)
}

/// Whether a node's type spelling mentions `volatile` or `_Atomic`.
fn has_volatile_or_atomic(node: &Value) -> bool {
    ["qualType", "desugaredQualType"].iter().any(|key| {
        node["type"][key]
            .as_str()
            .is_some_and(|text| text.contains("volatile") || text.contains("_Atomic"))
    })
}

/// Whether `node` is a qualifier-only pointer conversion (C11 6.3.2.3p2)
/// preserving the exact unqualified object/character pointee type, with no
/// `volatile`/`_Atomic` and never stripping `const`.
fn qualifier_only_pointer_cast(node: &Value) -> Option<&Value> {
    if !matches!(kind(node), "CStyleCastExpr" | "ImplicitCastExpr") {
        return None;
    }
    if node["castKind"].as_str() != Some("NoOp") {
        return None;
    }
    if classify_node(node) != Some(ConversionClass::Qualifier) {
        return None;
    }
    let [inner] = children(node) else {
        return None;
    };
    let from = qual(inner)?;
    let to = qual(node)?;
    let (from_class, from_q) = type_class(from);
    let (to_class, to_q) = type_class(to);
    if !matches!(
        from_class,
        TypeClass::Pointer(Pointee::Object(_) | Pointee::Character(_))
    ) || from_class != to_class
    {
        return None;
    }
    if from_q.volatile || to_q.volatile || from_q.atomic || to_q.atomic {
        return None;
    }
    if from_q.constant && !to_q.constant {
        return None;
    }
    Some(inner)
}

/// Whether any `TypedefDecl`, `EnumConstantDecl`, or `FunctionDecl` in
/// `node` shares `name`.
fn conflicts_with_non_var_decl(node: &Value, name: &str) -> bool {
    if matches!(
        kind(node),
        "TypedefDecl" | "EnumConstantDecl" | "FunctionDecl"
    ) && node["name"].as_str() == Some(name)
    {
        return true;
    }
    children(node)
        .iter()
        .any(|child| conflicts_with_non_var_decl(child, name))
}

/// Whether `node` contains a `LabelStmt`, `CaseStmt`, or `DefaultStmt`.
fn contains_jump_target(node: &Value) -> bool {
    if matches!(kind(node), "LabelStmt" | "CaseStmt" | "DefaultStmt") {
        return true;
    }
    children(node).iter().any(contains_jump_target)
}

/// Whether `node` contains any `DeclRefExpr` referencing `vp_id` or `vp_name`.
fn contains_ref(node: &Value, vp_id: &str, vp_name: &str) -> bool {
    if kind(node) == "DeclRefExpr"
        && (node["referencedDecl"]["id"].as_str() == Some(vp_id)
            || node["referencedDecl"]["name"].as_str() == Some(vp_name))
    {
        return true;
    }
    children(node)
        .iter()
        .any(|child| contains_ref(child, vp_id, vp_name))
}

/// Whether `decl_stmt` directly declares `vp_id`.
fn decl_stmt_contains(decl_stmt: &Value, vp_id: &str) -> bool {
    kind(decl_stmt) == "DeclStmt"
        && children(decl_stmt)
            .iter()
            .any(|child| kind(child) == "VarDecl" && child["id"].as_str() == Some(vp_id))
}

/// Verify that no `LabelStmt`/`CaseStmt`/`DefaultStmt` after `vp_id`'s
/// `DeclStmt` in its enclosing block can reach a reference to `vp_id`/`vp_name`
/// without executing `vp_id`'s initializer.
fn init_not_bypassed_by_jump(function: &Value, vp_id: &str, vp_name: &str) -> bool {
    fn walk(node: &Value, vp_id: &str, vp_name: &str) -> Option<bool> {
        if kind(node) == "CompoundStmt" {
            let stmts = children(node);
            if let Some(pos) = stmts
                .iter()
                .position(|stmt| decl_stmt_contains(stmt, vp_id))
            {
                let mut saw_label = false;
                for stmt in &stmts[pos + 1..] {
                    if contains_jump_target(stmt) {
                        saw_label = true;
                    }
                    if saw_label && contains_ref(stmt, vp_id, vp_name) {
                        return Some(false);
                    }
                }
                return Some(true);
            }
        }
        if kind(node) == "ForStmt" {
            let parts = children(node);
            if parts
                .first()
                .is_some_and(|init| decl_stmt_contains(init, vp_id))
            {
                let has_label = parts[1..].iter().any(contains_jump_target);
                let has_ref = parts[1..]
                    .iter()
                    .any(|part| contains_ref(part, vp_id, vp_name));
                return Some(!(has_label && has_ref));
            }
        }
        for child in children(node) {
            if let Some(res) = walk(child, vp_id, vp_name) {
                return Some(res);
            }
        }
        None
    }
    walk(function, vp_id, vp_name).unwrap_or(false)
}

/// Verify that every `DeclRefExpr` referencing `vp_id` or `vp_name` in
/// `function` is strictly a direct `*vp` dereference (never reassigned,
/// never subject to pointer arithmetic or subscripting, never escaped by
/// return/call/store/address-of/cast, and never `&(*vp)`).
fn all_uses_direct_deref(function: &Value, vp_id: &str, vp_name: &str) -> bool {
    fn check_parent_chain(parents: &[&Value]) -> bool {
        let mut idx = parents.len();
        let mut saw_lvalue_to_rvalue = false;
        while idx > 0 {
            idx -= 1;
            let parent = parents[idx];
            match kind(parent) {
                "ParenExpr" => continue,
                "ImplicitCastExpr"
                    if !saw_lvalue_to_rvalue
                        && parent["castKind"].as_str() == Some("LValueToRValue") =>
                {
                    saw_lvalue_to_rvalue = true;
                    continue;
                }
                "UnaryOperator" if parent["opcode"].as_str() == Some("*") => {
                    // Reject `&(*vp)` (peeling enclosing parentheses).
                    while idx > 0 {
                        idx -= 1;
                        let above = parents[idx];
                        if kind(above) == "ParenExpr" {
                            continue;
                        }
                        if kind(above) == "UnaryOperator" && above["opcode"].as_str() == Some("&") {
                            return false;
                        }
                        break;
                    }
                    return true;
                }
                _ => return false,
            }
        }
        false
    }

    fn walk<'a>(node: &'a Value, parents: &mut Vec<&'a Value>, vp_id: &str, vp_name: &str) -> bool {
        if kind(node) == "DeclRefExpr"
            && (node["referencedDecl"]["id"].as_str() == Some(vp_id)
                || node["referencedDecl"]["name"].as_str() == Some(vp_name))
            && !check_parent_chain(parents)
        {
            return false;
        }
        parents.push(node);
        for child in children(node) {
            if !walk(child, parents, vp_id, vp_name) {
                parents.pop();
                return false;
            }
        }
        parents.pop();
        true
    }

    let mut parents = Vec::new();
    walk(function, &mut parents, vp_id, vp_name)
}

/// Check a single `VarDecl` candidate and return its verified
/// [`LocalAddressTarget`] if all soundness conditions hold.
fn verify_candidate(
    function: &Value,
    decl: &Value,
    enum_scalar: &dyn Fn(&Value) -> bool,
) -> Option<LocalAddressTarget> {
    if kind(decl) != "VarDecl" {
        return None;
    }
    let vp_id = decl["id"].as_str()?;
    let vp_name = decl["name"].as_str()?;
    if crate::storage_duration::storage_of(decl, true)
        .is_none_or(crate::storage_duration::Storage::outlives_frame)
    {
        return None;
    }
    if has_volatile_or_atomic(decl) {
        return None;
    }
    let (vp_class, vp_q) = type_class(qual(decl)?);
    if !matches!(
        vp_class,
        TypeClass::Pointer(Pointee::Object(_) | Pointee::Character(_))
    ) || vp_q.volatile
        || vp_q.atomic
    {
        return None;
    }
    // `vp_name` must be unshadowed across the entire function.
    let mut named = Vec::new();
    declarations_named(function, vp_name, &mut named);
    if named.len() != 1 || named[0]["id"].as_str() != Some(vp_id) {
        return None;
    }
    if conflicts_with_non_var_decl(function, vp_name) {
        return None;
    }
    // Must be initialized at declaration to `&_uva` (with optional parentheses
    // and qualifier-only pointer conversions).
    let [init] = children(decl) else {
        return None;
    };
    let mut cur = init;
    loop {
        cur = peel_parens(cur)?;
        if let Some(inner) = qualifier_only_pointer_cast(cur) {
            cur = inner;
            continue;
        }
        break;
    }
    if kind(cur) != "UnaryOperator" || cur["opcode"].as_str() != Some("&") {
        return None;
    }
    let (addr_class, addr_q) = type_class(qual(cur)?);
    if addr_class != vp_class
        || addr_q.volatile
        || addr_q.atomic
        || (addr_q.constant && !vp_q.constant)
    {
        return None;
    }
    let [target_expr] = children(cur) else {
        return None;
    };
    let target_ref = peel_parens(target_expr)?;
    if kind(target_ref) != "DeclRefExpr" {
        return None;
    }
    if !matches!(
        target_ref["referencedDecl"]["kind"].as_str(),
        Some("VarDecl" | "ParmVarDecl")
    ) {
        return None;
    }
    let target_id = target_ref["referencedDecl"]["id"].as_str()?;
    let target_name = target_ref["referencedDecl"]["name"].as_str()?;
    if target_name == vp_name {
        return None;
    }
    if object_class(function, target_id, target_name, enum_scalar) != Destination::ScalarObject {
        return None;
    }
    if !init_not_bypassed_by_jump(function, vp_id, vp_name) {
        return None;
    }
    if !all_uses_direct_deref(function, vp_id, vp_name) {
        return None;
    }
    Some(LocalAddressTarget {
        pointer_id: vp_id.to_owned(),
        target_id: target_id.to_owned(),
        target_name: target_name.to_owned(),
    })
}

/// Collect all verified frame-local scalar-address pointers in `function`,
/// keyed by pointer variable spelling.
pub(crate) fn collect_local_address_pointers(
    function: &Value,
    enum_scalar: &dyn Fn(&Value) -> bool,
) -> BTreeMap<String, LocalAddressTarget> {
    fn walk(
        function: &Value,
        node: &Value,
        enum_scalar: &dyn Fn(&Value) -> bool,
        out: &mut BTreeMap<String, LocalAddressTarget>,
    ) {
        if kind(node) == "VarDecl"
            && let Some(target) = verify_candidate(function, node, enum_scalar)
            && let Some(name) = node["name"].as_str()
        {
            out.insert(name.to_owned(), target);
        }
        for child in children(node) {
            walk(function, child, enum_scalar, out);
        }
    }
    let mut out = BTreeMap::new();
    walk(function, function, enum_scalar, &mut out);
    out
}

/// If `node` (after peeling `ParenExpr`) is a direct dereference `*vp` of a
/// verified frame-local scalar-address pointer `vp` in `locals`, return the
/// automatic scalar local it designates.
pub(crate) fn unwrap_deref<'a>(
    node: &Value,
    locals: &'a BTreeMap<String, LocalAddressTarget>,
) -> Option<&'a LocalAddressTarget> {
    if locals.is_empty() {
        return None;
    }
    let cur = peel_parens(node)?;
    if kind(cur) != "UnaryOperator" || cur["opcode"].as_str() != Some("*") {
        return None;
    }
    let [operand] = children(cur) else {
        return None;
    };
    let mut operand = peel_parens(operand)?;
    if kind(operand) == "ImplicitCastExpr" && operand["castKind"].as_str() == Some("LValueToRValue")
    {
        let [inner] = children(operand) else {
            return None;
        };
        operand = peel_parens(inner)?;
    }
    if kind(operand) != "DeclRefExpr" {
        return None;
    }
    let name = operand["referencedDecl"]["name"].as_str()?;
    let id = operand["referencedDecl"]["id"].as_str()?;
    let target = locals.get(name)?;
    (target.pointer_id == id).then_some(target)
}

/// Whether `declaration` is the `VarDecl` of a verified frame-local
/// scalar-address pointer in `locals`.
pub(crate) fn verified_declaration<'a>(
    declaration: &Value,
    locals: &'a BTreeMap<String, LocalAddressTarget>,
) -> Option<&'a LocalAddressTarget> {
    if locals.is_empty() || kind(declaration) != "VarDecl" {
        return None;
    }
    let name = declaration["name"].as_str()?;
    let id = declaration["id"].as_str()?;
    let target = locals.get(name)?;
    (target.pointer_id == id).then_some(target)
}
