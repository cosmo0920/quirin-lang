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
//! Card **UNREAD-MEMBER-SPELLINGS** (gateway rules 10e and 38c amended): a
//! use of a contract-declared member that writes it without naming it.
//!
//! Rules 10e and 38c read the writes that spell a declared user counter or
//! protocol cell. `int *u = &t->users; *u = 5;` spells none at the store, so
//! the body was published `Safe`.
//!
//! [`addresses`] reads Clang's AST of a body for every expression whose value
//! points at a declared member: `&PLACE`, and an array member that decays to
//! its first element. Such a value is accounted for in two uses only
//! ([`crate::declared_member_write::address_escapes`]):
//!
//! * it is dereferenced where it stands, and the caller's own reader sees
//!   that place as the member's;
//! * it is an actual, at a declared parameter, of a direct call to a function
//!   with a contract in force and no body in this unit. Whether that callee
//!   may write the member is [`super::declared_member_fill`]'s question.
//!
//! Every other use (a stored pointer, a cast that is then dereferenced, a
//! comparison, a callee whose body is here) leaves the protocol undecided for
//! the whole body, because the pointer may be written through anywhere. A body
//! that only reads through the pointer is refused as well.
//!
//! An assignment of a whole record that holds a declared member overwrites it
//! without naming it too: [`counters_overwritten`], for the counters. The
//! cell-write floor finds those of a protocol's record.
//!
//! **Limits.** An address that is no `&` of the member is not found: the
//! record's own pointer converted to another type (`(int *) t`), and a union
//! member sharing the storage.

use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::relational_post::RelationalOrigin;
use serde_json::Value;

use super::cell_frames_route::type_of;
use super::cell_write_floor::{segments, visit};
use crate::declared_member_write::{AddressUse, address_escapes};
use crate::typed_access_path::{StatementIndex, with_indirect_call_unit};
use crate::typed_c_ast::{children, kind};

/// The function a call's callee expression names.
pub(super) fn callee_name(mut node: &Value) -> Option<&str> {
    while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") {
        node = children(node).first()?;
    }
    (kind(node) == "DeclRefExpr" && node["referencedDecl"]["kind"].as_str() == Some("FunctionDecl"))
        .then(|| node["referencedDecl"]["name"].as_str())
        .flatten()
}

/// How many parameters the declaration in force of `callee` has, whichever
/// table holds it. A summary derived from a body is no declaration.
fn declared_parameters(contracts: &ResourceContracts, callee: &str) -> Option<usize> {
    if let Some(contract) = contracts.contract(callee) {
        return (!contracts.inferred_imports().contains_key(callee))
            .then_some(contract.parameters.len());
    }
    contracts
        .retaining_contract(callee)
        .or_else(|| contracts.lifetime_contract(callee))
        .map(|declared| declared.contract.parameters.len())
        .or_else(|| {
            contracts
                .relational_contract(callee)
                .filter(|relational| relational.origin == RelationalOrigin::Declared)
                .and_then(|relational| relational.classes.first())
                .map(|class| class.contract.parameters.len())
        })
        .or_else(|| {
            contracts
                .owned_unless(callee)
                .map(|declared| declared.heap.parameters.len())
        })
}

/// Whether an actual at `position` of a call to `callee` is at a declared
/// position: a declaration in force states the parameter, and `defined` says
/// this unit holds no body.
pub(super) fn declared_position(
    contracts: &ResourceContracts,
    callee: &str,
    position: usize,
    defined: bool,
) -> bool {
    !defined && declared_parameters(contracts, callee).is_some_and(|count| position < count)
}

struct Walk<'a> {
    index: &'a StatementIndex,
    contracts: &'a ResourceContracts,
    /// How a place is named when its address is a declared member's.
    declared: &'a dyn Fn(&Value) -> Option<String>,
    /// Whether the caller's write reader follows `[]`, `->` and pointer
    /// arithmetic on an address, or only `*`.
    elements: bool,
    found: Vec<(usize, String)>,
}

impl Walk<'_> {
    /// `used` is what becomes of the value of `node`.
    fn visit(&mut self, node: &Value, used: AddressUse) {
        let parts = children(node);
        let opcode = node["opcode"].as_str();
        let place = match kind(node) {
            "UnaryOperator" if opcode == Some("&") => parts.first(),
            "ImplicitCastExpr" if node["castKind"].as_str() == Some("ArrayToPointerDecay") => {
                parts.first()
            }
            _ => None,
        };
        if let Some(place) = place
            && address_escapes(used, self.elements)
            && let Some(what) = (self.declared)(place)
        {
            self.found
                .push((self.index.node_line(node).unwrap_or(0), what));
        }
        match kind(node) {
            _ if place.is_some() => self.all(parts, AddressUse::Kept),
            "ParenExpr" | "ImplicitCastExpr" => self.all(parts, used),
            "UnaryOperator" if opcode == Some("*") => self.all(parts, AddressUse::Dereferenced),
            "MemberExpr" if node["isArrow"].as_bool() == Some(true) => {
                self.all(parts, AddressUse::Element);
            }
            "ArraySubscriptExpr" => self.all(parts, AddressUse::Element),
            "BinaryOperator" if matches!(opcode, Some("+" | "-")) => {
                self.all(
                    parts,
                    match used {
                        AddressUse::Dereferenced => AddressUse::Element,
                        other => other,
                    },
                );
            }
            // A converted address handed to a declared position is still the
            // member's; one dereferenced as another type is no read place.
            "CStyleCastExpr" | "ConditionalOperator" if used == AddressUse::DeclaredActual => {
                self.all(parts, used);
            }
            "CallExpr" => {
                let callee = parts.first().and_then(callee_name);
                for (at, part) in parts.iter().enumerate() {
                    let used = match (callee, at.checked_sub(1)) {
                        (Some(callee), Some(position)) => self.actual(callee, position),
                        _ => AddressUse::Kept,
                    };
                    self.visit(part, used);
                }
            }
            _ => self.all(parts, AddressUse::Kept),
        }
    }

    fn all(&mut self, nodes: &[Value], used: AddressUse) {
        for node in nodes {
            self.visit(node, used);
        }
    }

    fn actual(&self, callee: &str, position: usize) -> AddressUse {
        let defined = with_indirect_call_unit(|unit| unit.bodies(callee) > 0).unwrap_or(true);
        if declared_position(self.contracts, callee, position, defined) {
            AddressUse::DeclaredActual
        } else {
            AddressUse::Kept
        }
    }
}

/// The line and name of every address of a declared member in the body `index`
/// holds that is neither dereferenced where it stands nor handed to a declared
/// position.
pub(super) fn addresses(
    index: &StatementIndex,
    contracts: &ResourceContracts,
    declared: &dyn Fn(&Value) -> Option<String>,
    elements: bool,
) -> Vec<(usize, String)> {
    let mut walk = Walk {
        index,
        contracts,
        declared,
        elements,
        found: Vec::new(),
    };
    walk.visit(&index.function, AddressUse::Kept);
    walk.found
}

/// The line and record type of every assignment in the body `index` holds that
/// overwrites a whole record with a declared counter in it, or one not read.
pub(super) fn counters_overwritten(
    index: &StatementIndex,
    counters: &dyn Fn(&str) -> bool,
) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    visit(&index.function, None, &mut |node, place, _| {
        if index.aggregates.store_reaches(place, &|_, name, ty| {
            counters(name) && may_count(type_text(ty))
        }) {
            found.push((
                index.node_line(node).unwrap_or(0),
                type_of(place).unwrap_or("record").to_owned(),
            ));
        }
    });
    found
}

/// The spelling of a member's type.
pub(super) fn type_text(ty: &Value) -> Option<&str> {
    ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())
}

/// Whether a member of this type can be a user counter: a scalar. A member
/// that shares a counter's name and is a list head or a pointer is none.
pub(super) fn may_count(ty: Option<&str>) -> bool {
    ty.is_none_or(|ty| {
        !ty.contains(['*', '[', '('])
            && !ty.split(' ').any(|word| matches!(word, "struct" | "union"))
    })
}

/// The declared counter `place` designates.
pub(super) fn counter_of(place: &Value, counters: &dyn Fn(&str) -> bool) -> Option<String> {
    let found = segments(place);
    let member = found.first()?;
    (counters(&member.name) && may_count(type_of(place))).then(|| member.name.clone())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use qcore_contract::contract_loader::load_resource_contract_sources;

    use super::declared_position;

    /// A variadic actual stands at no declared parameter, and a callee whose
    /// body is here is read, not taken on its declaration.
    #[test]
    fn only_a_stated_parameter_is_a_declared_position() {
        let contracts = load_resource_contract_sources(&BTreeMap::from([(
            "position.qv".to_owned(),
            "module contract;\nextern fn look(p: ptr<mut, u8>) -> unit\n\
             contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
             ensures normal resource_return_none(); };"
                .to_owned(),
        )]))
        .expect("the contract loads");
        assert!(declared_position(&contracts, "look", 0, false));
        assert!(!declared_position(&contracts, "look", 1, false));
        assert!(!declared_position(&contracts, "look", 0, true));
        assert!(!declared_position(&contracts, "other", 0, false));
    }
}
