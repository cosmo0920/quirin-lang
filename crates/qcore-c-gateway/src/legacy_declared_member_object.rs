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
//! The object an expression designates, as rules 10e and 38c ask of it:
//! whether its storage holds a contract-declared counter or protocol member.
//!
//! Read by [`super::declared_member_fill`] (what a declared callee writes
//! through an actual) and [`super::declared_member_view`] (a pointer to the
//! record converted to another type).

use serde_json::Value;

use crate::aggregate_value::AggregateFacts;
use crate::typed_c_ast::{children, kind};

/// How a pass names its declared members.
pub(super) struct Objects<'a> {
    pub(super) facts: &'a AggregateFacts,
    /// Whether the place itself is a declared member's, or lies in one.
    pub(super) member: &'a dyn Fn(&Value) -> bool,
    /// Whether a record member (its record's tag, its name, its type) is one.
    pub(super) holds: &'a dyn Fn(Option<&str>, &str, &Value) -> bool,
    /// Whether the declaration also speaks of what a new object's member
    /// holds. A cell copied into a new record is a second name of its
    /// descriptor; a count copied into one is a count of nobody's users.
    pub(super) contents: bool,
}

/// A conversion Clang's tree carries, written or implicit.
pub(super) fn is_conversion(node: &Value) -> bool {
    matches!(kind(node), "CStyleCastExpr" | "ImplicitCastExpr")
}

/// The type text of an expression.
fn text(node: &Value) -> &str {
    node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or_default()
}

/// Whether an expression points to a `const` type.
pub(super) fn points_to_const(node: &Value) -> bool {
    text(node).rsplit_once('*').is_some_and(|(pointee, _)| {
        let pointee = pointee.trim();
        !pointee.contains('*') && pointee.split_whitespace().any(|word| word == "const")
            || pointee.ends_with("const")
    })
}

impl Objects<'_> {
    /// Whether the place's storage holds a declared member.
    pub(super) fn place(&self, place: &Value) -> bool {
        (self.member)(place) || self.facts.store_reaches(place, self.holds)
    }

    /// Whether `node` is the address of a declared member: `&PLACE`, or an
    /// array member that decays.
    pub(super) fn addressed(&self, node: &Value) -> bool {
        let address = kind(node) == "UnaryOperator" && node["opcode"].as_str() == Some("&")
            || kind(node) == "ImplicitCastExpr"
                && node["castKind"].as_str() == Some("ArrayToPointerDecay");
        address
            && children(node)
                .first()
                .is_some_and(|place| (self.member)(place))
    }

    /// Whether `node` is of a type that points to a record with one.
    pub(super) fn typed(&self, node: &Value) -> bool {
        self.facts.pointee_reaches(&node["type"], self.holds)
    }

    /// Whether the pointer `node` designates an object whose storage holds a
    /// declared member, whatever it was converted to. `t + 1` and `k ? t : o`
    /// designate what their operands do.
    pub(super) fn pointer(&self, node: &Value) -> bool {
        let parts = children(node);
        match kind(node) {
            "UnaryOperator" if node["opcode"].as_str() == Some("&") => {
                parts.first().is_some_and(|place| self.place(place))
            }
            "ImplicitCastExpr" if node["castKind"].as_str() == Some("ArrayToPointerDecay") => {
                parts.first().is_some_and(|place| self.place(place))
            }
            "ParenExpr" | "CStyleCastExpr" | "ImplicitCastExpr" => {
                self.typed(node) || parts.last().is_some_and(|inner| self.pointer(inner))
            }
            "BinaryOperator" if matches!(node["opcode"].as_str(), Some("+" | "-")) => {
                self.typed(node) || parts.iter().any(|part| self.pointer(part))
            }
            "BinaryOperator" if node["opcode"].as_str() == Some(",") => {
                parts.last().is_some_and(|last| self.pointer(last))
            }
            "ConditionalOperator" => parts.iter().skip(1).any(|part| self.pointer(part)),
            _ => self.typed(node),
        }
    }

    /// Whether `place` lies inside an enclosing object whose storage holds a
    /// declared member (even when `place` itself holds none).
    fn enclosing_place(&self, place: &Value) -> bool {
        let parts = children(place);
        match kind(place) {
            "ParenExpr" => parts
                .first()
                .is_some_and(|inner| self.enclosing_place(inner)),
            "MemberExpr" => {
                let Some(base) = parts.first() else {
                    return false;
                };
                if place["isArrow"].as_bool() == Some(true) {
                    self.pointer(base) || self.subobject_target(base).is_some()
                } else {
                    self.place(base) || self.enclosing_place(base)
                }
            }
            "ArraySubscriptExpr" => parts.first().is_some_and(|base| {
                self.place(base)
                    || self.enclosing_place(base)
                    || self.pointer(base)
                    || self.subobject_target(base).is_some()
            }),
            "UnaryOperator" if place["opcode"].as_str() == Some("*") => parts
                .first()
                .is_some_and(|base| self.pointer(base) || self.subobject_target(base).is_some()),
            _ => false,
        }
    }

    /// Card **DECLARED-MEMBER-FILL-EXTENT**: if `node` points into a subobject
    /// of an enclosing object that holds a declared member, returns
    /// `Some(Some(place))` when `node` points directly to the start of `place`,
    /// or `Some(None)` when pointer arithmetic, indexing through a non-array
    /// pointer, or branching prevents bounding a write by `sizeof(place)`.
    pub(super) fn subobject_target<'v>(&self, node: &'v Value) -> Option<Option<&'v Value>> {
        let parts = children(node);
        match kind(node) {
            "UnaryOperator" if node["opcode"].as_str() == Some("&") => {
                let place = parts.first()?;
                if !self.enclosing_place(place) {
                    return None;
                }
                // `&(&t->other)[1]` indexes through a non-array pointer and may
                // already point past `t->other`.
                let exact = if kind(place) == "ArraySubscriptExpr" {
                    children(place).first().is_some_and(|base| {
                        kind(base) == "ImplicitCastExpr"
                            && base["castKind"].as_str() == Some("ArrayToPointerDecay")
                    })
                } else {
                    true
                };
                Some(exact.then_some(place))
            }
            "ImplicitCastExpr" if node["castKind"].as_str() == Some("ArrayToPointerDecay") => {
                let place = parts.first()?;
                self.enclosing_place(place).then_some(Some(place))
            }
            "ParenExpr" | "CStyleCastExpr" | "ImplicitCastExpr" => {
                parts.last().and_then(|inner| self.subobject_target(inner))
            }
            "BinaryOperator" if matches!(node["opcode"].as_str(), Some("+" | "-")) => parts
                .iter()
                .any(|part| self.subobject_target(part).is_some())
                .then_some(None),
            "BinaryOperator" if node["opcode"].as_str() == Some(",") => {
                parts.last().and_then(|last| self.subobject_target(last))
            }
            "ConditionalOperator" => parts
                .iter()
                .skip(1)
                .any(|part| self.subobject_target(part).is_some())
                .then_some(None),
            _ => None,
        }
    }
}
