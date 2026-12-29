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
//! Card **DECLARED-MEMBER-FILLED-BY-CALLEE** (gateway rules 10e and 38c
//! amended): a declared callee that may write a declared member through an
//! actual, without a declaration that says so.
//!
//! `memset(t, 0, sizeof(*t))` hands the record on as `void *`. Its declaration
//! says that `t` is borrowed and nothing of the record's counter, so the body
//! was published `Safe`. That a callee keeps a protocol is a premise of rules
//! 10e and 38c only for a callee that can know the record: one whose own
//! parameter type holds the declared member, and whose declaration states no
//! store through it. [`fills`] reports every other call that is handed storage
//! with a declared member in it. It asks
//!
//! * what the actual designates ([`Objects::pointer`]), whatever it was
//!   converted to;
//! * what the declaration in force states ([`fill_escapes`]);
//! * whether the object was born in this body and is still nobody else's
//!   ([`initialises`]); for a descriptor cell, also that the call is handed
//!   nothing its value could be copied from.
//!
//! No callee is known by its name. A callee whose body is here is read there,
//! and one with no declaration is refused by the rule that misses it.
//!
//! **Limits.** The extent of a write is not read: `memset(&t->other, 0,
//! sizeof(*t))` is seen as a write of `other`. A pointer that was converted
//! and kept before the call is card
//! DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE.

use qcore_schemas::contract::ResourceReturnMode;
use qcore_schemas::contract::{ResourceContracts, ResourceFunctionContract, ResourceParameterMode};
use serde_json::Value;

use super::declared_member_address::{callee_name, type_text};
use super::declared_member_birth::initialises;
use super::declared_member_object::{Objects, points_to_const};
use crate::declared_member_write::{Handed, fill_escapes};
use crate::typed_access_path::{StatementIndex, with_indirect_call_unit};
use crate::typed_c_ast::{children, kind};

/// The declarations in force of `callee`, whichever table holds them: one, or
/// one per exit class.
pub(super) fn stated<'a>(
    contracts: &'a ResourceContracts,
    callee: &str,
) -> Vec<&'a ResourceFunctionContract> {
    if let Some(contract) = contracts.contract(callee) {
        return vec![contract];
    }
    if let Some(found) = contracts
        .retaining_contract(callee)
        .or_else(|| contracts.lifetime_contract(callee))
    {
        return vec![&found.contract];
    }
    if let Some(found) = contracts.relational_contract(callee) {
        return found.classes.iter().map(|class| &class.contract).collect();
    }
    contracts
        .owned_unless(callee)
        .map(|found| &found.heap)
        .into_iter()
        .collect()
}

/// Whether the object `callee` returns is new: C declares it to return memory
/// no other pointer reaches, and its declaration in force, custody of it.
fn allocates(index: &StatementIndex, contracts: &ResourceContracts, callee: &str) -> bool {
    index.aggregates.allocates(callee)
        && contracts
            .contract(callee)
            .is_some_and(|found| matches!(found.result, ResourceReturnMode::Owned { .. }))
}

/// The line, callee and argument number of every call in the body `index`
/// holds that may write a declared member of `objects`. `states` says whether
/// a declaration states what the call does to the protocol at a position.
pub(super) fn fills(
    index: &StatementIndex,
    contracts: &ResourceContracts,
    objects: &Objects<'_>,
    states: &dyn Fn(&str, &ResourceFunctionContract, usize) -> bool,
) -> Vec<(usize, String)> {
    fills_with_newborn(index, contracts, objects, states).0
}

/// Like [`fills`], and also returns the `(line, callee)` pairs of calls that
/// were admitted solely as newborn untyped fills (card
/// NEW-RECORD-CELL-GUARD-NOT-CHECKED: these fill raw bytes of a newly
/// allocated record without reading its protocol, and leave its guard unset).
pub(super) type FillScanResult = (
    Vec<(usize, String)>,
    std::collections::BTreeSet<(usize, String)>,
);

pub(super) fn fills_with_newborn(
    index: &StatementIndex,
    contracts: &ResourceContracts,
    objects: &Objects<'_>,
    states: &dyn Fn(&str, &ResourceFunctionContract, usize) -> bool,
) -> FillScanResult {
    let mut found = Vec::new();
    let mut refused_calls = std::collections::BTreeSet::new();
    let mut newborn_fills = std::collections::BTreeSet::new();
    calls(&index.function, &mut |call| {
        let parts = children(call);
        let Some(callee) = parts.first().and_then(callee_name) else {
            return;
        };
        let actuals = parts.iter().skip(1).enumerate();
        for (position, actual) in actuals.filter(|(_, actual)| objects.pointer(actual)) {
            let declared = stated(contracts, callee);
            if declared.is_empty()
                || with_indirect_call_unit(|unit| unit.bodies(callee) > 0).unwrap_or(false)
            {
                return;
            }
            let ends = |contract: &ResourceFunctionContract| {
                matches!(
                    contract.parameters.get(position),
                    Some(ResourceParameterMode::Released { .. })
                )
            };
            let copies = parts.iter().skip(1).any(|other| {
                !std::ptr::eq(other, actual)
                    && type_text(&other["type"]).is_none_or(|ty| ty.contains('*'))
            });
            let handed = Handed {
                stated: declared
                    .iter()
                    .all(|contract| states(callee, contract, position)),
                ended: declared.iter().all(|contract| ends(contract)),
                newborn: !(objects.contents && copies)
                    && initialises(&index.function, call, actual, &|name| {
                        allocates(index, contracts, name)
                    }),
                written: declared
                    .iter()
                    .any(|contract| contract.written.contains(&position))
                    || contracts
                        .written_on_return(callee)
                        .is_some_and(|found| found.iter().any(|at| at.parameter == position)),
                read_only: points_to_const(actual),
                typed: objects.typed(actual),
            };
            let line = index.node_line(call).unwrap_or(0);
            if fill_escapes(handed) {
                found.push((line, format!("argument {} of {callee}", position + 1)));
                refused_calls.insert((line, callee.to_owned()));
            } else if handed.newborn
                && !handed.stated
                && !handed.ended
                && !handed.read_only
                && !handed.typed
            {
                newborn_fills.insert((line, callee.to_owned()));
            }
        }
    });
    newborn_fills.retain(|pair| !refused_calls.contains(pair));
    (found, newborn_fills)
}

fn calls(node: &Value, found: &mut dyn FnMut(&Value)) {
    if kind(node) == "CallExpr" {
        found(node);
    }
    for child in children(node) {
        calls(child, found);
    }
}
