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

//! Card **W43-INDIRECT-PROTECTED-FORMAL-INCREMENT** (gateway rule 41
//! amended): which `for` clauses the formal-mutation gate refused only step
//! the object a protected name designates.
//!
//! The gate (`Parser::classify_simple_base`) refuses every text that holds a
//! step or a nested write and mentions a protected name, because `p++`
//! changes which object `p` names. `(*p)++` and `p->count++` do not: they
//! write the pointee. A statement, condition, `return` or value of that form
//! is read by rule 10s after the gate; a `for` clause has no such fallback,
//! so rule 41's clause hook asks this module.
//!
//! The decision reads Clang's node, never token adjacency, so precedence
//! (`*p++` steps `p`), parentheses (`(p)++`) and a macro's expansion are
//! already resolved. Every operand of the clause must either name no
//! protected name or be a step (`++`, `--`, prefix or postfix) whose place is
//! exactly `*P` or `P->F` with `P` a protected name the function declares
//! once ([`Reach::Pointee`], [`Reach::Arrow`]), and one must be such a step.
//! The write readers of rule 10o ([`written_in_parentheses`]) must also find
//! no parenthesised write of a protected name. This is a necessary condition
//! only: rule 41 then types the place, so a pointer-typed pointee or member
//! (`(*pp)++`, `p->next++`) and a `volatile` one refuse, and the typed reader
//! keeps its per-hop obligations, so a released base is reported by the flow.
//! A declined clause keeps the gate's refusal byte for byte.
//!
//! Card **FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE** adds the statement
//! `(P->F = E);`, the expansion of `#define set(p, v) ((p)->f = (v))`: the
//! gate takes any `=` inside parentheses for a write of the name.
//! [`statement_member_write`] answers how many enclosing pairs the statement
//! has when it is exactly one plain assignment in parentheses, its place is
//! `P->F` of a non-pointer, non-`volatile` scalar type, and `E` writes
//! nothing. The hook (`legacy_parenthesised_member_write.rs`) then lowers the
//! statement without those pairs, through every route of that statement.
//!
//! Card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP** adds a sound derived-pointer
//! cursor step of `*pp` (`(*pp)++`, `++(*pp)`, `(*pp)--`, `--(*pp)`,
//! `*pp += E`, `*pp -= E`) in both statement and `for`-clause positions when
//! `pp` is a single unambiguous non-owned `T **` cursor formal whose body uses
//! `pp` only in discarded cursor steps of `*pp` and non-pointer scalar reads
//! through `*pp`. The hook lowers the step to a rule-10v
//! `LegacyInstruction::PointerStore` (`same-object-derived`), so the flow
//! enforces an untracked owner, refuses any tracked binding rooted at `pp`,
//! forgets stale bindings of `*pp`, and suppresses `Borrowed` summary
//! publication.
//!
//! Lean: `QCore.ProtectedPointeeStep`; vectors
//! `tests/vectors/protected_pointee_step.vectors.json`.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::lexical_nested_assignment::written_in_parentheses;
use crate::scalar_statement_forms::{Form, Shape, scalar_class, shape};
use crate::storage_duration::{Storage, storage_of};
use crate::typed_access_path::{is_pointer, is_pointer_type, qual, strip};
use crate::typed_c_ast::{children, kind};

/// The parentheses around a plain assignment, and the assignment.
pub(crate) fn parenthesised_assignment(mut node: &Value) -> Option<(usize, &Value)> {
    let mut pairs = 0;
    while kind(node) == "ParenExpr" {
        let [inner] = children(node) else { return None };
        node = inner;
        pairs += 1;
    }
    (pairs > 0 && kind(node) == "BinaryOperator" && node["opcode"].as_str() == Some("="))
        .then_some((pairs, node))
}

/// The node a parenthesised member write is matched to.
pub(crate) fn member_write_candidate(node: &Value) -> bool {
    parenthesised_assignment(node).is_some()
}

/// Whether evaluating `node` may write an object itself: an assignment, a
/// step, or a statement expression, whose statements are not read here. A
/// call is the lowering's.
fn writes(node: &Value) -> bool {
    match kind(node) {
        "CompoundAssignOperator" | "StmtExpr" => true,
        "BinaryOperator" if node["opcode"].as_str() == Some("=") => true,
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--")) => true,
        _ => children(node).iter().any(writes),
    }
}

/// Whether the gate's refusal may be reconsidered for a parenthesised
/// statement of this form and reach
/// (`QCore.ProtectedPointeeStep.statementReconsidered`).
pub(crate) fn statement_reconsidered(
    form: Form,
    reach: Reach,
    scalar_place: bool,
    value_writes: bool,
) -> bool {
    form == Form::Assignment && reach == Reach::Arrow && scalar_place && !value_writes
}

/// The number of parentheses around the statement `node` when it is one
/// parenthesised plain write of a protected name's scalar member;
/// `enum_scalar` is the typed reader's scalar test.
pub(crate) fn statement_member_write(
    node: &Value,
    function: &Value,
    protected: &BTreeSet<String>,
    enum_scalar: &dyn Fn(&Value) -> bool,
) -> Option<usize> {
    let (pairs, assignment) = parenthesised_assignment(node)?;
    let Shape::Assignment { place, value } = shape(assignment)? else {
        return None;
    };
    statement_reconsidered(
        Form::Assignment,
        reach(assignment, place, function, protected),
        scalar_class(strip(place)?, enum_scalar).is_none(),
        writes(value),
    )
    .then_some(pairs)
}

/// How one clause operand reaches a protected name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// It names none.
    Absent,
    /// Its place is the protected name itself.
    Name,
    /// Its place is `*P`.
    Pointee,
    /// Its place is `P->F`.
    Arrow,
    /// Anywhere else (a value, an index, a longer path, a cast base).
    Elsewhere,
}

/// Whether the gate's refusal may be reconsidered for a clause of these
/// operands (`QCore.ProtectedPointeeStep.reconsidered`).
pub(crate) fn reconsidered(operands: &[(Form, Reach)]) -> bool {
    let pointee = |reach: Reach| matches!(reach, Reach::Pointee | Reach::Arrow);
    operands.iter().any(|(_, reach)| pointee(*reach))
        && operands.iter().all(|(form, reach)| {
            *reach == Reach::Absent || (*form == Form::Step && pointee(*reach))
        })
}

/// [`reconsidered`] over the operands of one clause, read from Clang's nodes;
/// `texts` is the clause's own spelling.
pub(crate) fn clause_reconsidered(
    operands: &[&Value],
    texts: &[&str],
    function: &Value,
    protected: &BTreeSet<String>,
) -> bool {
    if !written_in_parentheses(texts).is_disjoint(protected) {
        return false;
    }
    let read = operands
        .iter()
        .map(|operand| {
            let (form, place) = match shape(operand)? {
                Shape::Update { form, place, .. } => (form, place),
                Shape::Assignment { place, .. } => (Form::Assignment, place),
                Shape::Declarators(_) | Shape::TypeDeclaration(_) => return None,
            };
            Some((form, reach(operand, place, function, protected)))
        })
        .collect::<Option<Vec<_>>>();
    read.is_some_and(|read| reconsidered(&read))
}

/// The reach of one operand whose written place is `place`.
fn reach(operand: &Value, place: &Value, function: &Value, protected: &BTreeSet<String>) -> Reach {
    if !mentions(operand, protected) {
        return Reach::Absent;
    }
    let protected_object = |node: &Value| {
        strip(node).is_some_and(|bare| {
            let declaration = &bare["referencedDecl"];
            kind(bare) == "DeclRefExpr"
                && matches!(
                    declaration["kind"].as_str(),
                    Some("VarDecl" | "ParmVarDecl")
                )
                && declaration["name"].as_str().is_some_and(|name| {
                    protected.contains(name)
                        && declaration["id"]
                            .as_str()
                            .is_some_and(|id| unambiguous_declaration(function, name, id))
                })
        })
    };
    let Some(bare) = strip(place) else {
        return Reach::Elsewhere;
    };
    if protected_object(bare) {
        return Reach::Name;
    }
    let [base] = children(bare) else {
        return Reach::Elsewhere;
    };
    match kind(bare) {
        "UnaryOperator" if bare["opcode"].as_str() == Some("*") && protected_object(base) => {
            Reach::Pointee
        }
        "MemberExpr" if bare["isArrow"].as_bool() == Some(true) && protected_object(base) => {
            Reach::Arrow
        }
        _ => Reach::Elsewhere,
    }
}

struct ScopedDeclaration<'a> {
    node: &'a Value,
    id: &'a str,
    scope: Vec<usize>,
}

/// Every declaration naming `name` inside `function`, with the AST path to
/// its enclosing block scope (`FunctionDecl`, `CompoundStmt`, or `ForStmt`).
fn scoped_declarations_named<'a>(
    node: &'a Value,
    name: &str,
    path: &mut Vec<usize>,
    current_scope: &[usize],
    out: &mut Vec<ScopedDeclaration<'a>>,
) {
    if matches!(
        kind(node),
        "VarDecl" | "ParmVarDecl" | "FunctionDecl" | "EnumConstantDecl" | "TypedefDecl"
    ) && node["name"].as_str() == Some(name)
    {
        out.push(ScopedDeclaration {
            node,
            id: node["id"].as_str().unwrap_or(""),
            scope: current_scope.to_vec(),
        });
    }
    for (index, child) in children(node).iter().enumerate() {
        path.push(index);
        if matches!(kind(child), "CompoundStmt" | "ForStmt") {
            let next_scope = path.clone();
            scoped_declarations_named(child, name, path, &next_scope, out);
        } else {
            scoped_declarations_named(child, name, path, current_scope, out);
        }
        path.pop();
    }
}

/// Two block scopes are disjoint when neither encloses the other.
fn scopes_disjoint(a: &[usize], b: &[usize]) -> bool {
    !a.starts_with(b) && !b.starts_with(a)
}

/// Whether `decl_id` unambiguously identifies a single declaration of `name`
/// in `function` (card FORMAL-MUTATION-MEMBER-WRITE-REDECLARED-NAME):
/// - either `name` has exactly one declaration in `function` (a `VarDecl` or
///   `ParmVarDecl` with `id == decl_id`), or
/// - every declaration of `name` in `function` is an automatic `VarDecl` in
///   pairwise disjoint block scopes (e.g. sibling blocks, never shadowing a
///   formal parameter or an enclosing local) and one of them has
///   `id == decl_id`.
fn unambiguous_declaration(function: &Value, name: &str, decl_id: &str) -> bool {
    if decl_id.is_empty() {
        return false;
    }
    let mut declarations = Vec::new();
    let mut path = Vec::new();
    // Walk `function`'s children rather than `function` itself so a function
    // whose own name matches `name` is not counted as a local declaration.
    for (index, child) in children(function).iter().enumerate() {
        path.push(index);
        if matches!(kind(child), "CompoundStmt" | "ForStmt") {
            let next_scope = path.clone();
            scoped_declarations_named(child, name, &mut path, &next_scope, &mut declarations);
        } else {
            scoped_declarations_named(child, name, &mut path, &[], &mut declarations);
        }
        path.pop();
    }
    match declarations.as_slice() {
        [single] => matches!(kind(single.node), "VarDecl" | "ParmVarDecl") && single.id == decl_id,
        many if many.len() > 1 => {
            many.iter().any(|decl| decl.id == decl_id)
                && many.iter().all(|decl| {
                    kind(decl.node) == "VarDecl"
                        && matches!(storage_of(decl.node, true), Some(Storage::Automatic))
                })
                && many.iter().enumerate().all(|(i, a)| {
                    many[i + 1..]
                        .iter()
                        .all(|b| scopes_disjoint(&a.scope, &b.scope))
                })
        }
        _ => false,
    }
}

/// Whether any reference under `node` is spelled as a protected name.
fn mentions(node: &Value, protected: &BTreeSet<String>) -> bool {
    (kind(node) == "DeclRefExpr"
        && node["referencedDecl"]["name"]
            .as_str()
            .is_some_and(|name| protected.contains(name)))
        || children(node)
            .iter()
            .any(|child| mentions(child, protected))
}

/// Whether any reference under `node` is spelled as `name`.
fn mentions_name(node: &Value, name: &str) -> bool {
    (kind(node) == "DeclRefExpr" && node["referencedDecl"]["name"].as_str() == Some(name))
        || children(node)
            .iter()
            .any(|child| mentions_name(child, name))
}

/// Whether a node's type spelling carries `volatile` or `_Atomic`.
fn type_qualified(node: &Value) -> bool {
    ["qualType", "desugaredQualType"].iter().any(|key| {
        node["type"][key]
            .as_str()
            .is_some_and(|text| text.contains("volatile") || text.contains("_Atomic"))
    })
}

/// Pure decision predicate for card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP**
/// (`QCore.ProtectedPointeeStep.cursorStepReconsidered`).
pub(crate) fn cursor_step_reconsidered(
    form: Form,
    reach: Reach,
    cursor_type: bool,
    unowned_formal: bool,
    pure_offset: bool,
    untracked_owner: bool,
) -> bool {
    matches!(form, Form::Step | Form::Compound)
        && reach == Reach::Pointee
        && cursor_type
        && unowned_formal
        && pure_offset
        && untracked_owner
}

/// Card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP**: whether `*pp` (`place`)
/// and `pp` (`base`) have a non-`volatile`, non-`_Atomic`, non-`void`,
/// single-indirection cursor pointer type `T *` behind `T **` (so stepping
/// `*pp` moves a cursor over elements of `T`, never `void *`, `T **`,
/// function pointers, or pointers to arrays).
pub(crate) fn is_cursor_pointer_type(place: &Value, base: &Value) -> bool {
    if type_qualified(place) || type_qualified(base) {
        return false;
    }
    let Some(place_ty) = qual(place) else {
        return false;
    };
    let Some(base_ty) = qual(base) else {
        return false;
    };
    if place_ty.contains('(')
        || base_ty.contains('(')
        || place_ty.contains('[')
        || base_ty.contains('[')
    {
        return false;
    }
    // `base` must be a pointer to a pointer (`T **`, allowing top-level
    // `const`/`restrict` on `pp` itself).
    let base_trimmed = base_ty.trim_end();
    let base_trimmed = base_trimmed
        .strip_suffix("const")
        .or_else(|| base_trimmed.strip_suffix("restrict"))
        .map(str::trim_end)
        .unwrap_or(base_trimmed);
    if !is_pointer_type(base_trimmed) {
        return false;
    }
    let Some(base_pointee) = base_trimmed.strip_suffix('*').map(str::trim_end) else {
        return false;
    };
    let base_pointee = base_pointee
        .strip_suffix("restrict")
        .map(str::trim_end)
        .unwrap_or(base_pointee);
    if !base_pointee.ends_with('*') {
        return false;
    }
    // `place` (`*pp`) is a modifiable `T *`; `T` must be a complete non-`void`,
    // non-pointer element type (not `void *`, not `T **`, not `T *const`).
    let place_trimmed = place_ty.trim_end();
    let place_trimmed = place_trimmed
        .strip_suffix("restrict")
        .map(str::trim_end)
        .unwrap_or(place_trimmed);
    if !is_pointer_type(place_trimmed) {
        return false;
    }
    let Some(elem_ty) = place_trimmed.strip_suffix('*').map(str::trim) else {
        return false;
    };
    if elem_ty.is_empty() || elem_ty.ends_with('*') || elem_ty.contains(']') {
        return false;
    }
    let elem_core = elem_ty
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "restrict"))
        .collect::<Vec<_>>();
    !elem_core.is_empty() && elem_core.as_slice() != ["void"]
}

/// Card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP**: whether `name` (with
/// `decl_id`) is a single unambiguous `ParmVarDecl` in `function` whose body
/// uses `name` ONLY in:
/// - discarded cursor steps of `*name`: `(*name)++`, `++(*name)`, `(*name)--`,
///   `--(*name)`, `*name += E`, `*name -= E` (with `E` not mentioning `name`
///   and not writing any object), and
/// - non-pointer, non-qualified scalar reads through `*name`: `**name`,
///   `(*name)[i]`, `(*name)->f`.
///
/// Any release of `name` or `*name`, any reassignment `*name = ...`, any
/// aliasing copy `q = *name` or `q = name`, any call taking `name` or `*name`,
/// any address-of `&(*name)` or `&name`, any step of `name` itself, or any
/// non-discarded use of `(*name)++` returns `false` (fail-closed).
pub(crate) fn cursor_slot_formal(function: &Value, name: &str, decl_id: &str) -> bool {
    if decl_id.is_empty() {
        return false;
    }
    let mut declarations = Vec::new();
    let mut path = Vec::new();
    for (index, child) in children(function).iter().enumerate() {
        path.push(index);
        if matches!(kind(child), "CompoundStmt" | "ForStmt") {
            let next_scope = path.clone();
            scoped_declarations_named(child, name, &mut path, &next_scope, &mut declarations);
        } else {
            scoped_declarations_named(child, name, &mut path, &[], &mut declarations);
        }
        path.pop();
    }
    let [single] = declarations.as_slice() else {
        return false;
    };
    if kind(single.node) != "ParmVarDecl" || single.id != decl_id {
        return false;
    }
    let Some(body) = children(function)
        .iter()
        .find(|node| kind(node) == "CompoundStmt")
    else {
        return false;
    };

    fn peel(mut node: &Value) -> &Value {
        while matches!(kind(node), "ImplicitCastExpr" | "ParenExpr") && children(node).len() == 1 {
            node = &children(node)[0];
        }
        node
    }

    fn is_ref(node: &Value, id: &str) -> bool {
        let bare = peel(node);
        kind(bare) == "DeclRefExpr" && bare["referencedDecl"]["id"].as_str() == Some(id)
    }

    fn is_deref_of(node: &Value, id: &str) -> bool {
        let bare = peel(node);
        kind(bare) == "UnaryOperator"
            && bare["opcode"].as_str() == Some("*")
            && children(bare).len() == 1
            && is_ref(&children(bare)[0], id)
    }

    fn walk(node: &Value, name: &str, id: &str, discarded: bool) -> bool {
        if kind(node) == "DeclRefExpr" && node["referencedDecl"]["name"].as_str() == Some(name) {
            return false;
        }
        // Allowed use 1: discarded unary cursor step `(*pp)++`, `++(*pp)`,
        // `(*pp)--`, `--(*pp)`.
        if kind(node) == "UnaryOperator"
            && matches!(node["opcode"].as_str(), Some("++" | "--"))
            && children(node).len() == 1
            && is_deref_of(&children(node)[0], id)
        {
            return discarded;
        }
        // Allowed use 2: discarded compound cursor step `*pp += E`, `*pp -= E`.
        if kind(node) == "CompoundAssignOperator"
            && matches!(node["opcode"].as_str(), Some("+=" | "-="))
            && let [lhs, rhs] = children(node)
            && is_deref_of(lhs, id)
        {
            return discarded && !mentions_name(rhs, name) && !writes(rhs);
        }
        // Allowed use 3: non-pointer, non-qualified scalar read through `*pp`:
        // `**pp`, `(*pp)[i]`, `(*pp)->f`.
        if kind(node) == "ImplicitCastExpr"
            && node["castKind"].as_str() == Some("LValueToRValue")
            && !is_pointer(node)
            && !type_qualified(node)
            && let [inner] = children(node)
        {
            let operand = peel(inner);
            if kind(operand) == "UnaryOperator"
                && operand["opcode"].as_str() == Some("*")
                && let [ptr] = children(operand)
                && is_deref_of(ptr, id)
            {
                return true;
            }
            if kind(operand) == "ArraySubscriptExpr"
                && let [a, b] = children(operand)
            {
                if is_deref_of(a, id) {
                    return walk(b, name, id, false);
                }
                if is_deref_of(b, id) {
                    return walk(a, name, id, false);
                }
            }
            if kind(operand) == "MemberExpr"
                && operand["isArrow"].as_bool() == Some(true)
                && let [base] = children(operand)
                && is_deref_of(base, id)
            {
                return true;
            }
        }
        let inner = children(node);
        inner.iter().enumerate().all(|(index, child)| {
            let statement = discarded
                && match kind(node) {
                    "CompoundStmt" => true,
                    "IfStmt" => {
                        let arms = if node["hasElse"].as_bool() == Some(true) {
                            2
                        } else {
                            1
                        };
                        index >= inner.len().saturating_sub(arms)
                    }
                    "ForStmt" => inner.len() == 5 && matches!(index, 0 | 3 | 4),
                    "WhileStmt" | "SwitchStmt" | "LabelStmt" | "CaseStmt" | "DefaultStmt"
                    | "AttributedStmt" => index + 1 == inner.len(),
                    "DoStmt" => index == 0,
                    "ParenExpr" => inner.len() == 1,
                    "BinaryOperator" if node["opcode"].as_str() == Some(",") => true,
                    _ => false,
                };
            walk(child, name, id, statement)
        })
    }

    walk(body, name, decl_id, true)
}

/// Card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP**: if `node` is a sound
/// derived-pointer cursor step (`(*pp)++`, `++(*pp)`, `(*pp)--`, `--(*pp)`,
/// `*pp += E`, `*pp -= E`) of a non-owned `T **` cursor slot formal `pp`,
/// returns `Some((pp_name, offset_value))`.
pub(crate) fn cursor_slot_step<'n>(
    node: &'n Value,
    function: &Value,
    protected: &BTreeSet<String>,
    fixed: &BTreeSet<String>,
    own_out: &BTreeSet<String>,
) -> Option<(&'n str, Option<&'n Value>)> {
    let (form, place, value) = match kind(node) {
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--")) => {
            let [place] = children(node) else {
                return None;
            };
            (Form::Step, place, None)
        }
        "CompoundAssignOperator" if matches!(node["opcode"].as_str(), Some("+=" | "-=")) => {
            let [place, value] = children(node) else {
                return None;
            };
            (Form::Compound, place, Some(value))
        }
        _ => return None,
    };
    let bare_place = strip(place)?;
    if kind(bare_place) != "UnaryOperator" || bare_place["opcode"].as_str() != Some("*") {
        return None;
    }
    let [base] = children(bare_place) else {
        return None;
    };
    let bare_base = strip(base)?;
    if kind(bare_base) != "DeclRefExpr" {
        return None;
    }
    let decl = &bare_base["referencedDecl"];
    if decl["kind"].as_str() != Some("ParmVarDecl") {
        return None;
    }
    let name = decl["name"].as_str()?;
    let decl_id = decl["id"].as_str()?;
    let cursor_type = is_cursor_pointer_type(bare_place, bare_base);
    let unowned_formal = protected.contains(name)
        && !fixed.contains(name)
        && !own_out.contains(name)
        && cursor_slot_formal(function, name, decl_id);
    let pure_offset = value.is_none_or(|val| !mentions_name(val, name) && !writes(val));
    // Owner untrackedness is enforced at transfer time by `PointerStore`.
    cursor_step_reconsidered(
        form,
        Reach::Pointee,
        cursor_type,
        unowned_formal,
        pure_offset,
        true,
    )
    .then_some((name, value))
}

/// Whether a single statement refused by the formal-mutation gate may be
/// reconsidered as a pointer-to-pointer cursor step.
pub(crate) fn cursor_statement_reconsidered(
    node: &Value,
    texts: &[&str],
    function: &Value,
    protected: &BTreeSet<String>,
    fixed: &BTreeSet<String>,
    own_out: &BTreeSet<String>,
) -> bool {
    written_in_parentheses(texts).is_disjoint(protected)
        && cursor_slot_step(node, function, protected, fixed, own_out).is_some()
}

/// Whether a `for` clause (single or comma-separated) refused by the
/// formal-mutation gate may be reconsidered when at least one operand is a
/// sound pointer-to-pointer cursor step and every other operand either names
/// no protected name or is a sound cursor step or scalar pointee/arrow step.
pub(crate) fn cursor_clause_reconsidered(
    operands: &[&Value],
    texts: &[&str],
    function: &Value,
    protected: &BTreeSet<String>,
    fixed: &BTreeSet<String>,
    own_out: &BTreeSet<String>,
) -> bool {
    if !written_in_parentheses(texts).is_disjoint(protected) {
        return false;
    }
    let mut saw_cursor = false;
    for operand in operands {
        if cursor_slot_step(operand, function, protected, fixed, own_out).is_some() {
            saw_cursor = true;
            continue;
        }
        let Some((form, place)) = (match shape(operand) {
            Some(Shape::Update { form, place, .. }) => Some((form, place)),
            Some(Shape::Assignment { place, .. }) => Some((Form::Assignment, place)),
            _ => None,
        }) else {
            return false;
        };
        let operand_reach = reach(operand, place, function, protected);
        let ok = operand_reach == Reach::Absent
            || (form == Form::Step && matches!(operand_reach, Reach::Pointee | Reach::Arrow));
        if !ok {
            return false;
        }
    }
    saw_cursor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/protected_pointee_step.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "clause",
            |row| {
                let forms = row.str_list("forms");
                let reaches = row.str_list("reaches");
                assert_eq!(forms.len(), reaches.len());
                let operands = forms
                    .iter()
                    .zip(&reaches)
                    .map(|(form, reach)| (form_named(form), reach_named(reach)))
                    .collect::<Vec<_>>();
                reconsidered(&operands)
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.assert_table(
            "statement",
            |row| {
                statement_reconsidered(
                    form_named(row.str("form")),
                    reach_named(row.str("reach")),
                    row.bool("scalar_place"),
                    row.bool("value_writes"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.assert_table(
            "cursor_step",
            |row| {
                cursor_step_reconsidered(
                    form_named(row.str("form")),
                    reach_named(row.str("reach")),
                    row.bool("cursor_type"),
                    row.bool("unowned_formal"),
                    row.bool("pure_offset"),
                    row.bool("untracked_owner"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.finish();
    }

    fn form_named(form: &str) -> Form {
        match form {
            "step" => Form::Step,
            "compound" => Form::Compound,
            "assignment" => Form::Assignment,
            other => panic!("unknown form `{other}`"),
        }
    }

    fn reach_named(reach: &str) -> Reach {
        match reach {
            "absent" => Reach::Absent,
            "name" => Reach::Name,
            "pointee" => Reach::Pointee,
            "arrow" => Reach::Arrow,
            "elsewhere" => Reach::Elsewhere,
            other => panic!("unknown reach `{other}`"),
        }
    }

    #[test]
    fn unambiguous_declaration_distinguishes_disjoint_siblings_from_shadowing() {
        use serde_json::json;

        let sibling_blocks = json!({
            "kind": "FunctionDecl",
            "name": "r",
            "inner": [{
                "kind": "CompoundStmt",
                "inner": [
                    {
                        "kind": "CompoundStmt",
                        "inner": [{"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x1", "name": "r"}]}]
                    },
                    {
                        "kind": "CompoundStmt",
                        "inner": [{"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x2", "name": "r"}]}]
                    }
                ]
            }]
        });
        assert!(unambiguous_declaration(&sibling_blocks, "r", "0x1"));
        assert!(unambiguous_declaration(&sibling_blocks, "r", "0x2"));
        assert!(!unambiguous_declaration(&sibling_blocks, "r", "0x999"));
        assert!(!unambiguous_declaration(&sibling_blocks, "r", ""));

        let nested_blocks = json!({
            "kind": "FunctionDecl",
            "name": "w",
            "inner": [{
                "kind": "CompoundStmt",
                "inner": [
                    {"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x1", "name": "r"}]},
                    {
                        "kind": "CompoundStmt",
                        "inner": [{"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x2", "name": "r"}]}]
                    }
                ]
            }]
        });
        assert!(!unambiguous_declaration(&nested_blocks, "r", "0x1"));
        assert!(!unambiguous_declaration(&nested_blocks, "r", "0x2"));

        let formal_shadowed = json!({
            "kind": "FunctionDecl",
            "name": "w",
            "inner": [
                {"kind": "ParmVarDecl", "id": "0x1", "name": "p"},
                {
                    "kind": "CompoundStmt",
                    "inner": [{
                        "kind": "CompoundStmt",
                        "inner": [{"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x2", "name": "p"}]}]
                    }]
                }
            ]
        });
        assert!(!unambiguous_declaration(&formal_shadowed, "p", "0x1"));
        assert!(!unambiguous_declaration(&formal_shadowed, "p", "0x2"));

        let static_sibling = json!({
            "kind": "FunctionDecl",
            "name": "w",
            "inner": [{
                "kind": "CompoundStmt",
                "inner": [
                    {
                        "kind": "CompoundStmt",
                        "inner": [{"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x1", "name": "r", "storageClass": "static"}]}]
                    },
                    {
                        "kind": "CompoundStmt",
                        "inner": [{"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x2", "name": "r"}]}]
                    }
                ]
            }]
        });
        assert!(!unambiguous_declaration(&static_sibling, "r", "0x1"));
        assert!(!unambiguous_declaration(&static_sibling, "r", "0x2"));

        let for_init_shadowed = json!({
            "kind": "FunctionDecl",
            "name": "w",
            "inner": [{
                "kind": "CompoundStmt",
                "inner": [{
                    "kind": "ForStmt",
                    "inner": [
                        {"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x1", "name": "r"}]},
                        {},
                        {},
                        {},
                        {
                            "kind": "CompoundStmt",
                            "inner": [{"kind": "DeclStmt", "inner": [{"kind": "VarDecl", "id": "0x2", "name": "r"}]}]
                        }
                    ]
                }]
            }]
        });
        assert!(!unambiguous_declaration(&for_init_shadowed, "r", "0x1"));
        assert!(!unambiguous_declaration(&for_init_shadowed, "r", "0x2"));
    }

    #[test]
    fn cursor_pointer_type_accepts_t_ptr_ptr_and_refuses_void_triple_volatile() {
        use serde_json::json;

        let ty = |qual: &str| json!({ "type": { "qualType": qual } });

        assert!(is_cursor_pointer_type(&ty("int *"), &ty("int **")));
        assert!(is_cursor_pointer_type(
            &ty("const char *"),
            &ty("const char **")
        ));
        assert!(is_cursor_pointer_type(
            &ty("unsigned char *"),
            &ty("unsigned char **")
        ));
        assert!(is_cursor_pointer_type(
            &ty("struct x_rec *"),
            &ty("struct x_rec **")
        ));
        assert!(is_cursor_pointer_type(&ty("int *"), &ty("int **const")));
        assert!(is_cursor_pointer_type(
            &ty("int *restrict"),
            &ty("int *restrict *")
        ));

        // Refused: scalar pointee, const cursor, void**, triple pointer, volatile, atomic, function pointer.
        assert!(!is_cursor_pointer_type(&ty("int"), &ty("int *")));
        assert!(!is_cursor_pointer_type(
            &ty("int *const"),
            &ty("int *const *")
        ));
        assert!(!is_cursor_pointer_type(&ty("void *"), &ty("void **")));
        assert!(!is_cursor_pointer_type(
            &ty("const void *"),
            &ty("const void **")
        ));
        assert!(!is_cursor_pointer_type(&ty("int **"), &ty("int ***")));
        assert!(!is_cursor_pointer_type(
            &ty("volatile int *"),
            &ty("volatile int **")
        ));
        assert!(!is_cursor_pointer_type(
            &ty("int *volatile"),
            &ty("int *volatile *")
        ));
        assert!(!is_cursor_pointer_type(&ty("int *"), &ty("int **volatile")));
        assert!(!is_cursor_pointer_type(
            &ty("_Atomic(int *)"),
            &ty("_Atomic(int *) *")
        ));
        assert!(!is_cursor_pointer_type(
            &ty("void (*)(void)"),
            &ty("void (**)(void)")
        ));
    }

    #[test]
    fn cursor_slot_formal_accepts_step_and_read_and_refuses_release_reassign_alias() {
        use serde_json::json;

        let decl_ref = || {
            json!({
                "kind": "DeclRefExpr",
                "type": { "qualType": "int **" },
                "referencedDecl": { "kind": "ParmVarDecl", "id": "0x1", "name": "pp" }
            })
        };
        let deref_pp = || {
            json!({
                "kind": "UnaryOperator",
                "opcode": "*",
                "type": { "qualType": "int *" },
                "inner": [decl_ref()]
            })
        };
        let step_pp = || {
            json!({
                "kind": "UnaryOperator",
                "opcode": "++",
                "type": { "qualType": "int *" },
                "inner": [{ "kind": "ParenExpr", "inner": [deref_pp()] }]
            })
        };
        let fn_with = |body_stmts: Value| {
            json!({
                "kind": "FunctionDecl",
                "name": "w",
                "inner": [
                    { "kind": "ParmVarDecl", "id": "0x1", "name": "pp", "type": { "qualType": "int **" } },
                    { "kind": "CompoundStmt", "inner": body_stmts }
                ]
            })
        };

        assert!(cursor_slot_formal(
            &fn_with(json!([step_pp()])),
            "pp",
            "0x1"
        ));

        let compound_step = json!({
            "kind": "CompoundAssignOperator",
            "opcode": "+=",
            "type": { "qualType": "int *" },
            "inner": [
                deref_pp(),
                { "kind": "DeclRefExpr", "type": { "qualType": "int" }, "referencedDecl": { "kind": "ParmVarDecl", "id": "0x2", "name": "n" } }
            ]
        });
        assert!(cursor_slot_formal(
            &fn_with(json!([compound_step])),
            "pp",
            "0x1"
        ));

        let scalar_read = json!({
            "kind": "ImplicitCastExpr",
            "castKind": "LValueToRValue",
            "type": { "qualType": "int" },
            "inner": [{
                "kind": "UnaryOperator",
                "opcode": "*",
                "type": { "qualType": "int" },
                "inner": [{
                    "kind": "ImplicitCastExpr",
                    "castKind": "LValueToRValue",
                    "type": { "qualType": "int *" },
                    "inner": [deref_pp()]
                }]
            }]
        });
        assert!(cursor_slot_formal(
            &fn_with(json!([scalar_read, step_pp()])),
            "pp",
            "0x1"
        ));

        let free_call = json!({
            "kind": "CallExpr",
            "inner": [
                { "kind": "DeclRefExpr", "referencedDecl": { "kind": "FunctionDecl", "name": "x_free" } },
                deref_pp()
            ]
        });
        assert!(!cursor_slot_formal(
            &fn_with(json!([step_pp(), free_call])),
            "pp",
            "0x1"
        ));

        let reassign = json!({
            "kind": "BinaryOperator",
            "opcode": "=",
            "inner": [
                deref_pp(),
                { "kind": "DeclRefExpr", "referencedDecl": { "kind": "ParmVarDecl", "id": "0x3", "name": "other" } }
            ]
        });
        assert!(!cursor_slot_formal(
            &fn_with(json!([reassign, step_pp()])),
            "pp",
            "0x1"
        ));

        let ret_step = json!({
            "kind": "ReturnStmt",
            "inner": [step_pp()]
        });
        assert!(!cursor_slot_formal(
            &fn_with(json!([ret_step])),
            "pp",
            "0x1"
        ));

        let local_fn = json!({
            "kind": "FunctionDecl",
            "name": "w",
            "inner": [{
                "kind": "CompoundStmt",
                "inner": [
                    { "kind": "DeclStmt", "inner": [{ "kind": "VarDecl", "id": "0x1", "name": "pp" }] },
                    step_pp()
                ]
            }]
        });
        assert!(!cursor_slot_formal(&local_fn, "pp", "0x1"));
    }
}
