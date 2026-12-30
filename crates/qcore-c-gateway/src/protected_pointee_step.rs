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
//! Lean: `QCore.ProtectedPointeeStep`; vectors
//! `tests/vectors/protected_pointee_step.vectors.json`.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::lexical_nested_assignment::written_in_parentheses;
use crate::scalar_statement_forms::{Form, Shape, scalar_class, shape};
use crate::storage_duration::{Storage, storage_of};
use crate::typed_access_path::strip;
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
}
