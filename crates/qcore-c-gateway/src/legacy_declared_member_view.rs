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
//! Card **DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE** (gateway rules 10e
//! and 38c amended): a pointer to storage with a declared member in it that is
//! converted to a type without one.
//!
//! `int *a = (int *) t; *a = 5;` writes the counter that comes first in `*t`,
//! and no store of the body names it. [`views`] reads Clang's tree for every
//! conversion of such a pointer ([`Objects::pointer`]) to a pointer of another
//! type or to an integer, and refuses it unless the converted value is
//! accounted for where it stands ([`crate::declared_member_write::View`]):
//!
//! * it is discarded, or compared;
//! * it is dereferenced at once and only read;
//! * it is stored into an automatic local or parameter of a `const`-pointer
//!   type (`const void *u = t;`) whose address is never taken and whose uses
//!   never cast away `const`, write through it, escape it, or pass it to an
//!   unmodeled or non-`const` callee (card **DECLARED-MEMBER-READING-VIEW**);
//! * it is an actual of a callee without a body here, which rules 10e and 38c
//!   settle from its declaration ([`super::declared_member_fill`] and the rule
//!   for a call with none), of one that ends the object, or of a unique body
//!   in this unit whose parameter is strictly read-only
//!   (card **DECLARED-MEMBER-READING-VIEW**).
//!
//! A pointer converted back (`(struct s *) (void *) t`) is no conversion. A
//! pointer that arrives as `void *` designates no record: the place that made
//! it one is what is refused, in this body or in its caller.
//!
//! A union member that shares the declared member's storage is found where the
//! places are read: [`AggregateFacts::peer_reaches`].
//!
//! [`AggregateFacts::peer_reaches`]: crate::aggregate_value::AggregateFacts::peer_reaches

use std::collections::BTreeSet;

use qcore_schemas::contract::{ResourceContracts, ResourceParameterMode};
use serde_json::Value;

use super::declared_member_address::{callee_name, type_text};
use super::declared_member_fill::stated;
use super::declared_member_object::{Objects, is_conversion, points_to_const};
use crate::declared_member_write::{View, view_escapes};
use crate::typed_access_path::{StatementIndex, with_indirect_call_unit};
use crate::typed_c_ast::{children, kind};

const MAX_CALLEE_DEPTH: usize = 16;

struct Walk<'a> {
    index: &'a StatementIndex,
    contracts: &'a ResourceContracts,
    objects: &'a Objects<'a>,
    found: Vec<(usize, String)>,
}

/// The operand of the conversions and parentheses `node` starts with, when one
/// of them gives the pointer another type.
fn converted(node: &Value) -> Option<&Value> {
    let mut inner = node;
    let mut changed = false;
    while kind(inner) == "ParenExpr"
        || is_conversion(inner)
            && !matches!(
                inner["castKind"].as_str(),
                Some("LValueToRValue" | "ArrayToPointerDecay")
            )
    {
        changed |= matches!(
            inner["castKind"].as_str(),
            Some("BitCast" | "PointerToIntegral" | "AddressSpaceConversion")
        );
        inner = children(inner).last()?;
    }
    (changed && is_conversion(node)).then_some(inner)
}

/// The base a place that is only read is dereferenced from: `*b`, `b[i]`,
/// `b->f`, `b->f.g`.
fn dereferenced(mut place: &Value) -> Option<&Value> {
    loop {
        place = match kind(place) {
            "ParenExpr" => children(place).first()?,
            "MemberExpr" if place["isArrow"].as_bool() != Some(true) => children(place).first()?,
            "MemberExpr" | "ArraySubscriptExpr" => return Some(place),
            "UnaryOperator" if place["opcode"].as_str() == Some("*") => return Some(place),
            _ => return None,
        };
    }
}

/// The declaration id of a bare variable reference (stripping parentheses).
fn local_var_ref_id(mut node: &Value) -> Option<&str> {
    while kind(node) == "ParenExpr" {
        node = children(node).first()?;
    }
    (kind(node) == "DeclRefExpr")
        .then(|| node["referencedDecl"]["id"].as_str())
        .flatten()
}

/// Whether `node` mentions `DeclRefExpr` for `id` in an evaluated position.
fn mentions(node: &Value, id: &str) -> bool {
    if kind(node) == "UnaryExprOrTypeTraitExpr" {
        return false;
    }
    if kind(node) == "DeclRefExpr" && node["referencedDecl"]["id"].as_str() == Some(id) {
        return true;
    }
    children(node).iter().any(|child| mentions(child, id))
}

/// Whether `id` is an automatic local `VarDecl` or `ParmVarDecl` in `function`
/// whose type points to `const`.
fn is_local_const_decl(function: &Value, id: &str) -> bool {
    find_local_decl(function, id).is_some_and(points_to_const)
}

/// Find an automatic local `VarDecl` or `ParmVarDecl` with `id` in `function`.
fn find_local_decl<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if node["id"].as_str() == Some(id)
        && (kind(node) == "ParmVarDecl"
            || kind(node) == "VarDecl" && node["storageClass"].is_null())
    {
        return Some(node);
    }
    for child in children(node) {
        if let Some(found) = find_local_decl(child, id) {
            return Some(found);
        }
    }
    None
}

/// How the value of a tracked pointer variable is used in its enclosing context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    /// Ignored (statement, `(void) expr`, LHS of `,`).
    Discarded,
    /// Compared or tested for null/truthiness.
    Compared,
    /// Dereferenced where it stands and only read (`LValueToRValue`).
    Read,
    /// Stored into a verified read-only `const` local or passed to a verified
    /// read-only callee parameter.
    SafeSink,
    /// Anything else: written through, cast away from `const`, address taken,
    /// returned, stored into an escaping place, or handed to an unmodeled /
    /// mutating callee.
    Escapes,
}

/// The local/parameter currently being checked for read-only uses in a body.
#[derive(Clone, Copy)]
struct VarTarget<'a> {
    function: &'a Value,
    id: &'a str,
    is_const: bool,
}

/// Card **DECLARED-MEMBER-READING-VIEW**: checks whether a local/parameter
/// pointer `id` is strictly read-only throughout `function` (and transitively
/// through any in-unit callees it is passed to).
struct ReadOnlyCheck<'a> {
    contracts: &'a ResourceContracts,
    active_callees: BTreeSet<(String, usize)>,
}

impl ReadOnlyCheck<'_> {
    fn var_is_readonly(
        &mut self,
        target: VarTarget<'_>,
        visited_vars: &mut BTreeSet<String>,
    ) -> bool {
        if !visited_vars.insert(target.id.to_owned()) {
            return true;
        }
        self.check_node(target, target.function, Use::Discarded, visited_vars)
    }

    fn callee_param_is_readonly(&mut self, callee: &str, position: usize) -> bool {
        if self.active_callees.len() >= MAX_CALLEE_DEPTH {
            return false;
        }
        let key = (callee.to_owned(), position);
        if !self.active_callees.insert(key.clone()) {
            return false;
        }
        let callee_ast = with_indirect_call_unit(|unit| {
            (unit.bodies(callee) == 1)
                .then(|| unit.function(callee).cloned())
                .flatten()
        })
        .flatten();
        let result = callee_ast.is_some_and(|callee_fn| {
            let has_body = children(&callee_fn)
                .iter()
                .any(|child| kind(child) == "CompoundStmt");
            if !has_body {
                return false;
            }
            let Some(param) = children(&callee_fn)
                .iter()
                .filter(|child| kind(child) == "ParmVarDecl")
                .nth(position)
            else {
                return false;
            };
            let Some(param_id) = param["id"].as_str() else {
                return false;
            };
            let target = VarTarget {
                function: &callee_fn,
                id: param_id,
                is_const: points_to_const(param),
            };
            let mut visited_vars = BTreeSet::new();
            self.var_is_readonly(target, &mut visited_vars)
        });
        self.active_callees.remove(&key);
        result
    }

    fn external_actual_is_readonly(&self, callee: &str, position: usize, actual: &Value) -> bool {
        if !points_to_const(actual) {
            return false;
        }
        let declared = stated(self.contracts, callee);
        if declared.is_empty() {
            return false;
        }
        let written = declared
            .iter()
            .any(|contract| contract.written.contains(&position))
            || self
                .contracts
                .written_on_return(callee)
                .is_some_and(|found| found.iter().any(|at| at.parameter == position));
        let released = declared.iter().any(|contract| {
            matches!(
                contract.parameters.get(position),
                Some(ResourceParameterMode::Released { .. })
            )
        });
        !written && !released
    }

    fn actual_is_readonly(
        &mut self,
        callee: &str,
        position: usize,
        actual: &Value,
        is_const: bool,
    ) -> bool {
        let bodies = with_indirect_call_unit(|unit| unit.bodies(callee));
        match bodies {
            Some(0) => self.external_actual_is_readonly(callee, position, actual),
            Some(1) => {
                if is_const && !points_to_const(actual) {
                    return false;
                }
                self.callee_param_is_readonly(callee, position)
            }
            _ => false,
        }
    }

    fn check_all(
        &mut self,
        target: VarTarget<'_>,
        nodes: &[Value],
        used: Use,
        visited_vars: &mut BTreeSet<String>,
    ) -> bool {
        nodes
            .iter()
            .all(|child| self.check_node(target, child, used, visited_vars))
    }

    fn check_deref_base(
        &mut self,
        target: VarTarget<'_>,
        parts: &[Value],
        base_use: Use,
        fallback_use: Use,
        visited_vars: &mut BTreeSet<String>,
    ) -> bool {
        match parts.first().and_then(dereferenced) {
            Some(place) => children(place).iter().enumerate().all(|(at, part)| {
                let part_use = if at == 0 { base_use } else { Use::Escapes };
                self.check_node(target, part, part_use, visited_vars)
            }),
            None => self.check_all(target, parts, fallback_use, visited_vars),
        }
    }

    fn cast_use(node: &Value, is_const: bool, used: Use) -> Use {
        if points_to_const(node)
            || (!is_const && matches!(used, Use::Discarded | Use::Compared | Use::Read))
        {
            used
        } else {
            Use::Escapes
        }
    }

    fn check_cast(
        &mut self,
        target: VarTarget<'_>,
        node: &Value,
        parts: &[Value],
        used: Use,
        visited_vars: &mut BTreeSet<String>,
    ) -> bool {
        match (kind(node), node["castKind"].as_str()) {
            ("ImplicitCastExpr", Some("LValueToRValue")) => {
                self.check_deref_base(target, parts, Use::Read, used, visited_vars)
            }
            ("ImplicitCastExpr", Some("PointerToBoolean")) => {
                self.check_all(target, parts, Use::Compared, visited_vars)
            }
            ("CStyleCastExpr", Some("ToVoid")) => {
                self.check_all(target, parts, Use::Discarded, visited_vars)
            }
            ("ImplicitCastExpr" | "CStyleCastExpr", Some("NoOp" | "BitCast")) => {
                let next_use = Self::cast_use(node, target.is_const, used);
                self.check_all(target, parts, next_use, visited_vars)
            }
            ("ImplicitCastExpr", Some("ArrayToPointerDecay")) if points_to_const(node) => {
                self.check_deref_base(target, parts, used, Use::Escapes, visited_vars)
            }
            _ => self.check_all(target, parts, Use::Escapes, visited_vars),
        }
    }

    fn check_binary(
        &mut self,
        target: VarTarget<'_>,
        node: &Value,
        parts: &[Value],
        used: Use,
        visited_vars: &mut BTreeSet<String>,
    ) -> bool {
        match node["opcode"].as_str() {
            Some("==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||") => {
                self.check_all(target, parts, Use::Compared, visited_vars)
            }
            Some(",") => parts.iter().enumerate().all(|(at, part)| {
                let part_use = if at == 0 { Use::Discarded } else { used };
                self.check_node(target, part, part_use, visited_vars)
            }),
            Some("+") => self.check_all(target, parts, used, visited_vars),
            Some("-") => {
                let next_use = if type_text(&node["type"]).is_some_and(|ty| ty.contains('*')) {
                    used
                } else {
                    Use::Compared
                };
                self.check_all(target, parts, next_use, visited_vars)
            }
            Some("=") => {
                let [lhs, rhs] = parts else {
                    return false;
                };
                if matches!(used, Use::Discarded | Use::Compared)
                    && let Some(lhs_id) = local_var_ref_id(lhs)
                    && (lhs_id == target.id
                        || is_local_const_decl(target.function, lhs_id)
                            && self.var_is_readonly(
                                VarTarget {
                                    function: target.function,
                                    id: lhs_id,
                                    is_const: true,
                                },
                                visited_vars,
                            ))
                {
                    return self.check_node(target, rhs, Use::SafeSink, visited_vars);
                }
                self.check_all(target, parts, Use::Escapes, visited_vars)
            }
            _ => self.check_all(target, parts, Use::Escapes, visited_vars),
        }
    }

    fn check_node(
        &mut self,
        target: VarTarget<'_>,
        node: &Value,
        used: Use,
        visited_vars: &mut BTreeSet<String>,
    ) -> bool {
        if !mentions(node, target.id) {
            return true;
        }
        if kind(node) == "DeclRefExpr" && node["referencedDecl"]["id"].as_str() == Some(target.id) {
            return used != Use::Escapes;
        }
        let parts = children(node);
        let opcode = node["opcode"].as_str();
        match kind(node) {
            "UnaryExprOrTypeTraitExpr" => true,
            "FunctionDecl"
            | "DeclStmt"
            | "ForStmt"
            | "SwitchStmt"
            | "LabelStmt"
            | "CaseStmt"
            | "DefaultStmt" => self.check_all(target, parts, Use::Discarded, visited_vars),
            "CompoundStmt" => {
                if used == Use::Discarded {
                    self.check_all(target, parts, Use::Discarded, visited_vars)
                } else {
                    let last = parts.len().saturating_sub(1);
                    parts.iter().enumerate().all(|(at, child)| {
                        let child_use = if at == last { used } else { Use::Discarded };
                        self.check_node(target, child, child_use, visited_vars)
                    })
                }
            }
            "StmtExpr" | "ParenExpr" => self.check_all(target, parts, used, visited_vars),
            "IfStmt" | "WhileStmt" => parts.iter().enumerate().all(|(at, child)| {
                let child_use = if at == 0 {
                    Use::Compared
                } else {
                    Use::Discarded
                };
                self.check_node(target, child, child_use, visited_vars)
            }),
            "DoStmt" => parts.iter().enumerate().all(|(at, child)| {
                let child_use = if at == 0 {
                    Use::Discarded
                } else {
                    Use::Compared
                };
                self.check_node(target, child, child_use, visited_vars)
            }),
            "VarDecl" => {
                let sink_ok = node["storageClass"].is_null()
                    && points_to_const(node)
                    && node["id"].as_str().is_some_and(|var_id| {
                        var_id == target.id
                            || self.var_is_readonly(
                                VarTarget {
                                    function: target.function,
                                    id: var_id,
                                    is_const: true,
                                },
                                visited_vars,
                            )
                    });
                let child_use = if sink_ok { Use::SafeSink } else { Use::Escapes };
                self.check_all(target, parts, child_use, visited_vars)
            }
            "ImplicitCastExpr" | "CStyleCastExpr" => {
                self.check_cast(target, node, parts, used, visited_vars)
            }
            "UnaryOperator" if opcode == Some("!") => {
                self.check_all(target, parts, Use::Compared, visited_vars)
            }
            "UnaryOperator" if opcode == Some("&") && points_to_const(node) => {
                self.check_deref_base(target, parts, used, Use::Escapes, visited_vars)
            }
            "BinaryOperator" => self.check_binary(target, node, parts, used, visited_vars),
            "ConditionalOperator" => parts.iter().enumerate().all(|(at, part)| {
                let part_use = if at == 0 { Use::Compared } else { used };
                self.check_node(target, part, part_use, visited_vars)
            }),
            "CallExpr" => {
                let callee = parts.first().and_then(callee_name);
                parts.iter().enumerate().all(|(at, part)| {
                    if !mentions(part, target.id) {
                        return true;
                    }
                    let part_use = match (callee, at.checked_sub(1)) {
                        (Some(callee), Some(position))
                            if self.actual_is_readonly(callee, position, part, target.is_const) =>
                        {
                            Use::SafeSink
                        }
                        _ => Use::Escapes,
                    };
                    self.check_node(target, part, part_use, visited_vars)
                })
            }
            _ => self.check_all(target, parts, Use::Escapes, visited_vars),
        }
    }
}

impl Walk<'_> {
    fn is_readonly_const_var(&self, id: &str) -> bool {
        let mut checker = ReadOnlyCheck {
            contracts: self.contracts,
            active_callees: BTreeSet::new(),
        };
        let target = VarTarget {
            function: &self.index.function,
            id,
            is_const: true,
        };
        let mut visited_vars = BTreeSet::new();
        checker.var_is_readonly(target, &mut visited_vars)
    }

    /// `used` is what becomes of the value of `node`.
    fn visit(&mut self, node: &Value, used: View) {
        if let Some(inner) = converted(node) {
            let facts = self.objects.facts;
            let record = facts.pointed_record(&inner["type"]);
            let same = record.is_some() && record == facts.pointed_record(&node["type"]);
            // The address of the member itself is `declared_member_address`'s.
            if view_escapes(used)
                && !same
                && self.objects.pointer(inner)
                && !self.objects.addressed(inner)
            {
                let what = format!(
                    "{} seen as {}",
                    type_text(&inner["type"]).unwrap_or("?"),
                    type_text(&node["type"]).unwrap_or("?")
                );
                self.found
                    .push((self.index.node_line(node).unwrap_or(0), what));
            }
            self.visit(inner, View::Kept);
            return;
        }
        let parts = children(node);
        let opcode = node["opcode"].as_str();
        match kind(node) {
            "FunctionDecl"
            | "DeclStmt"
            | "ForStmt"
            | "SwitchStmt"
            | "LabelStmt"
            | "CaseStmt"
            | "DefaultStmt" => self.all(parts, View::Discarded),
            "CompoundStmt" => {
                if used == View::Discarded {
                    self.all(parts, View::Discarded);
                } else {
                    let last = parts.len().saturating_sub(1);
                    for (at, part) in parts.iter().enumerate() {
                        self.visit(part, if at == last { used } else { View::Discarded });
                    }
                }
            }
            "IfStmt" | "WhileStmt" => {
                for (at, part) in parts.iter().enumerate() {
                    let part_use = if at == 0 {
                        View::Compared
                    } else {
                        View::Discarded
                    };
                    self.visit(part, part_use);
                }
            }
            "DoStmt" => {
                for (at, part) in parts.iter().enumerate() {
                    let part_use = if at == 0 {
                        View::Discarded
                    } else {
                        View::Compared
                    };
                    self.visit(part, part_use);
                }
            }
            "VarDecl" => {
                let readonly = node["storageClass"].is_null()
                    && points_to_const(node)
                    && node["id"]
                        .as_str()
                        .is_some_and(|id| self.is_readonly_const_var(id));
                self.all(parts, if readonly { View::Read } else { View::Kept });
            }
            "ImplicitCastExpr" if node["castKind"].as_str() == Some("LValueToRValue") => {
                let place = parts.first().and_then(dereferenced);
                match place {
                    // `((struct a *) t)->n`: the subscript is a value of its own.
                    Some(place) => {
                        for (at, part) in children(place).iter().enumerate() {
                            self.visit(part, if at == 0 { View::Read } else { View::Kept });
                        }
                    }
                    None => self.all(parts, View::Kept),
                }
            }
            "ImplicitCastExpr" if node["castKind"].as_str() == Some("PointerToBoolean") => {
                self.all(parts, View::Compared);
            }
            "CStyleCastExpr" if node["castKind"].as_str() == Some("ToVoid") => {
                self.all(parts, View::Discarded);
            }
            "StmtExpr" | "ParenExpr" | "ImplicitCastExpr" | "CStyleCastExpr" => {
                self.all(parts, used);
            }
            "UnaryOperator" if opcode == Some("!") => self.all(parts, View::Compared),
            "BinaryOperator"
                if matches!(opcode, Some("==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||")) =>
            {
                self.all(parts, View::Compared);
            }
            "BinaryOperator" if opcode == Some(",") => {
                for (at, part) in parts.iter().enumerate() {
                    self.visit(part, if at == 0 { View::Discarded } else { used });
                }
            }
            "BinaryOperator" if opcode == Some("=") => {
                if matches!(used, View::Discarded | View::Compared)
                    && let [lhs, rhs] = parts
                    && local_var_ref_id(lhs).is_some_and(|id| {
                        is_local_const_decl(&self.index.function, id)
                            && self.is_readonly_const_var(id)
                    })
                {
                    self.visit(lhs, View::Kept);
                    self.visit(rhs, View::Read);
                } else {
                    self.all(parts, View::Kept);
                }
            }
            "ConditionalOperator" => {
                for (at, part) in parts.iter().enumerate() {
                    self.visit(part, if at == 0 { View::Kept } else { used });
                }
            }
            "CallExpr" => {
                let callee = parts.first().and_then(callee_name);
                for (at, part) in parts.iter().enumerate() {
                    let used = match (callee, at.checked_sub(1)) {
                        (Some(callee), Some(position)) => self.actual(callee, position),
                        _ => View::Kept,
                    };
                    self.visit(part, used);
                }
            }
            _ => self.all(parts, View::Kept),
        }
    }

    fn all(&mut self, nodes: &[Value], used: View) {
        for node in nodes {
            self.visit(node, used);
        }
    }

    fn actual(&self, callee: &str, position: usize) -> View {
        let bodies = with_indirect_call_unit(|unit| unit.bodies(callee));
        if bodies == Some(0) {
            return View::Handed;
        }
        let declared = stated(self.contracts, callee);
        let ends = !declared.is_empty()
            && declared.iter().all(|contract| {
                matches!(
                    contract.parameters.get(position),
                    Some(ResourceParameterMode::Released { .. })
                )
            });
        if ends {
            return View::Handed;
        }
        if bodies == Some(1) {
            let mut checker = ReadOnlyCheck {
                contracts: self.contracts,
                active_callees: BTreeSet::new(),
            };
            if checker.callee_param_is_readonly(callee, position) {
                return View::Handed;
            }
        }
        View::Kept
    }
}

/// The line and the two types of every conversion in the body `index` holds
/// that lets a store reach a declared member of `objects` without naming it.
pub(super) fn views(
    index: &StatementIndex,
    contracts: &ResourceContracts,
    objects: &Objects<'_>,
) -> Vec<(usize, String)> {
    let mut walk = Walk {
        index,
        contracts,
        objects,
        found: Vec::new(),
    };
    walk.visit(&index.function, View::Discarded);
    walk.found
}
