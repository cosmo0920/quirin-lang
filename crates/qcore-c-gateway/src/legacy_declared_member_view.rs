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
//! * it is an actual of a callee without a body here, which rules 10e and 38c
//!   settle from its declaration ([`super::declared_member_fill`] and the rule
//!   for a call with none), or of one that ends the object.
//!
//! A pointer converted back (`(struct s *) (void *) t`) is no conversion. A
//! pointer that arrives as `void *` designates no record: the place that made
//! it one is what is refused, in this body or in its caller.
//!
//! A union member that shares the declared member's storage is found where the
//! places are read: [`AggregateFacts::peer_reaches`].
//!
//! [`AggregateFacts::peer_reaches`]: crate::aggregate_value::AggregateFacts::peer_reaches

use qcore_schemas::contract::{ResourceContracts, ResourceParameterMode};
use serde_json::Value;

use super::declared_member_address::{callee_name, type_text};
use super::declared_member_fill::stated;
use super::declared_member_object::{Objects, is_conversion};
use crate::declared_member_write::{View, view_escapes};
use crate::typed_access_path::{StatementIndex, with_indirect_call_unit};
use crate::typed_c_ast::{children, kind};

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

impl Walk<'_> {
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
            "CStyleCastExpr" if node["castKind"].as_str() == Some("ToVoid") => {
                self.all(parts, View::Discarded);
            }
            "ParenExpr" | "ImplicitCastExpr" | "CStyleCastExpr" => self.all(parts, used),
            "BinaryOperator" if matches!(opcode, Some("==" | "!=" | "<" | "<=" | ">" | ">=")) => {
                self.all(parts, View::Compared);
            }
            "BinaryOperator" if opcode == Some(",") => {
                for (at, part) in parts.iter().enumerate() {
                    self.visit(part, if at == 0 { View::Discarded } else { used });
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
        if !with_indirect_call_unit(|unit| unit.bodies(callee) > 0).unwrap_or(true) {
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
        if ends { View::Handed } else { View::Kept }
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
    walk.visit(&index.function, View::Kept);
    walk.found
}
