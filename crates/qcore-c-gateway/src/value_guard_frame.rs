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

//! Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: when a member tested twice
//! (`base->field == K`) still has the value of its first test.
//!
//! The member lives in memory any pointer may reach: `other->field = v`,
//! `(base)->field = v`, `base[0].field = v` and a callee all change it, under
//! spellings that do not name it. No instruction of the resource projection
//! records such a store reliably, so the question is asked of the whole body's
//! typed AST instead: a member guard is read only in a function in which
//! **nothing** can write through memory. That is
//!
//! * no assignment or step whose target is anything but a frame-protected
//!   automatic scalar or pointer;
//! * no call but a direct one to a contracted function the unit does not
//!   define, whose actuals all are scalars or pointers to `const`. The
//!   contract states the callee's effects on what it is handed;
//! * no node kind outside [`quiet_kind`]'s list, and no `volatile` read.
//!
//! Lean: `QCore.LoopCarriedLoadedDeref.quiet_body_keeps_member`.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// What the body check needs beside the AST.
pub(crate) struct Frame<'a> {
    /// Names whose storage no pointer reaches.
    pub(crate) protected: &'a BTreeSet<String>,
    /// A contracted function with no definition in the unit.
    pub(crate) contracted: &'a dyn Fn(&str) -> bool,
}

/// Node kinds that write nothing themselves; `Unary`, `Binary`, compound
/// assignment and call nodes are decided in [`quiet`].
fn quiet_kind(kind: &str) -> bool {
    matches!(
        kind,
        "FunctionDecl"
            | "ParmVarDecl"
            | "VarDecl"
            | "CompoundStmt"
            | "DeclStmt"
            | "IfStmt"
            | "ForStmt"
            | "WhileStmt"
            | "DoStmt"
            | "SwitchStmt"
            | "CaseStmt"
            | "DefaultStmt"
            | "BreakStmt"
            | "ContinueStmt"
            | "ReturnStmt"
            | "GotoStmt"
            | "LabelStmt"
            | "NullStmt"
            | "ParenExpr"
            | "ImplicitCastExpr"
            | "CStyleCastExpr"
            | "ConstantExpr"
            | "DeclRefExpr"
            | "MemberExpr"
            | "ArraySubscriptExpr"
            | "IntegerLiteral"
            | "FloatingLiteral"
            | "CharacterLiteral"
            | "StringLiteral"
            | "UnaryExprOrTypeTraitExpr"
            | "ConditionalOperator"
            | "InitListExpr"
            | "ImplicitValueInitExpr"
    )
}

fn canonical(node: &Value) -> &str {
    let ty = &node["type"];
    ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())
        .unwrap_or("")
}

fn record_or_array(ty: &str) -> bool {
    ty.is_empty()
        || ty.contains(['[', '('])
        || (!ty.contains('*') && (ty.contains("struct ") || ty.contains("union ")))
}

/// An assignment target no pointer reaches: a frame-protected automatic object
/// of scalar or pointer type.
fn local_target(node: &Value, frame: &Frame<'_>) -> bool {
    let mut node = node;
    while kind(node) == "ParenExpr" {
        let Some(child) = children(node).first() else {
            return false;
        };
        node = child;
    }
    let declaration = &node["referencedDecl"];
    kind(node) == "DeclRefExpr"
        && matches!(kind(declaration), "VarDecl" | "ParmVarDecl")
        && declaration["name"]
            .as_str()
            .is_some_and(|name| frame.protected.contains(name))
        && !record_or_array(canonical(node))
}

/// An actual that hands the callee no writable object: a scalar, or a pointer
/// to `const`.
fn read_only_actual(node: &Value) -> bool {
    let ty = canonical(node);
    if record_or_array(ty) {
        return false;
    }
    match ty.rsplit_once('*') {
        None => true,
        Some((pointee, _)) => {
            let pointee = pointee.trim();
            pointee.ends_with("const") || (!pointee.contains('*') && pointee.starts_with("const "))
        }
    }
}

fn quiet_call(node: &Value, frame: &Frame<'_>) -> bool {
    let Some((callee, actuals)) = children(node).split_first() else {
        return false;
    };
    let direct = children(callee).first();
    kind(callee) == "ImplicitCastExpr"
        && callee["castKind"].as_str() == Some("FunctionToPointerDecay")
        && direct.is_some_and(|direct| {
            kind(direct) == "DeclRefExpr"
                && kind(&direct["referencedDecl"]) == "FunctionDecl"
                && direct["referencedDecl"]["name"]
                    .as_str()
                    .is_some_and(frame.contracted)
        })
        && actuals
            .iter()
            .all(|actual| read_only_actual(actual) && quiet(actual, frame))
}

/// Whether nothing in `node` can write through memory. Fail-closed: an unknown
/// node kind answers no.
pub(crate) fn quiet(node: &Value, frame: &Frame<'_>) -> bool {
    // Clang writes an absent `for` part as an empty object.
    if node.as_object().is_some_and(serde_json::Map::is_empty) {
        return true;
    }
    if canonical(node).contains("volatile") || canonical(node).contains("_Atomic") {
        return false;
    }
    let own = match kind(node) {
        "CallExpr" => return quiet_call(node, frame),
        "CompoundAssignOperator" => children(node)
            .first()
            .is_some_and(|target| local_target(target, frame)),
        "BinaryOperator" => {
            node["opcode"].as_str() != Some("=")
                || children(node)
                    .first()
                    .is_some_and(|target| local_target(target, frame))
        }
        "UnaryOperator" => {
            !matches!(node["opcode"].as_str(), Some("++" | "--"))
                || children(node)
                    .first()
                    .is_some_and(|target| local_target(target, frame))
        }
        other => quiet_kind(other),
    };
    own && children(node).iter().all(|child| quiet(child, frame))
}

/// Whether `name` is an enumeration constant wherever `node` reads it, and is
/// read at least once. Any other identifier may change between two tests.
pub(crate) fn enumerator(node: &Value, name: &str) -> bool {
    fn read(node: &Value, name: &str, seen: &mut bool) -> bool {
        let declaration = &node["referencedDecl"];
        if kind(node) == "DeclRefExpr" && declaration["name"].as_str() == Some(name) {
            if kind(declaration) != "EnumConstantDecl" {
                return false;
            }
            *seen = true;
        }
        children(node).iter().all(|child| read(child, name, seen))
    }
    let mut seen = false;
    read(node, name, &mut seen) && seen
}
