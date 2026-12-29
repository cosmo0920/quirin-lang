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
//! Card **DECLARED-MEMBER-FILLED-BY-CALLEE** and **DECLARED-MEMBER-FILL-EXTENT**
//! (gateway rules 10e and 38c amended): a declared callee that may write a
//! declared member through an actual, without a declaration that says so.
//!
//! `memset(t, 0, sizeof(*t))` hands the record on as `void *`. Its declaration
//! says that `t` is borrowed and nothing of the record's counter, so the body
//! was published `Safe`. That a callee keeps a protocol is a premise of rules
//! 10e and 38c only for a callee that can know the record: one whose own
//! parameter type holds the declared member, and whose declaration states no
//! store through it. [`fills`] reports every other call that is handed storage
//! with a declared member in it, and every untyped call handed another member
//! of such a record whose byte extent cannot be proved `<= sizeof(member)`.
//! It asks
//!
//! * what the actual designates ([`Objects::pointer`] or
//!   [`Objects::subobject_target`]), whatever it was converted to;
//! * for a subobject of a record holding a declared member, whether the call's
//!   write extent is proved `<= sizeof(member)` ([`subobject_call_bounded`]);
//! * what the declaration in force states ([`fill_escapes`]);
//! * whether the object was born in this body and is still nobody else's
//!   ([`initialises`]); for a descriptor cell, also that the call is handed
//!   nothing its value could be copied from.
//!
//! No callee is known by its name. A callee whose body is here is read there,
//! and one with no declaration is refused by the rule that misses it.
//!
//! **Limits.** A pointer that was converted and kept before the call is card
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
        let all_actuals = &parts[1..];
        for (position, actual) in all_actuals.iter().enumerate() {
            let direct = objects.pointer(actual);
            let subobject = if direct {
                None
            } else {
                objects.subobject_target(actual)
            };
            if !direct && subobject.is_none() {
                continue;
            }
            let declared = stated(contracts, callee);
            if declared.is_empty()
                || with_indirect_call_unit(|unit| unit.bodies(callee) > 0).unwrap_or(false)
            {
                return;
            }
            // Card DECLARED-MEMBER-FILL-EXTENT: an actual pointing to another
            // member of a record that holds a declared member is safe only if
            // the pointer keeps the member's own type or the write extent is
            // proved `<= sizeof(member)`.
            if let Some(target) = subobject
                && subobject_call_bounded(position, actual, target, all_actuals)
            {
                continue;
            }
            let ends = |contract: &ResourceFunctionContract| {
                matches!(
                    contract.parameters.get(position),
                    Some(ResourceParameterMode::Released { .. })
                )
            };
            let copies = all_actuals.iter().any(|other| {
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
                typed: direct && objects.typed(actual),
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

/// Whether a call handed a non-declared subobject of a record holding a
/// declared member is proved not to write past that subobject.
fn subobject_call_bounded(
    position: usize,
    actual: &Value,
    target: Option<&Value>,
    all_actuals: &[Value],
) -> bool {
    let Some(place) = target else {
        return false;
    };
    if actual_matches_place_type(actual, place) {
        return true;
    }
    if position != 0 {
        return false;
    }
    let size_arg = match all_actuals {
        [_, _, size] | [_, size] => size,
        _ => return false,
    };
    extent_within_place(size_arg, place)
}

fn normalize_type_spelling(ty: &str) -> String {
    ty.split_whitespace()
        .filter(|word| !matches!(*word, "const" | "volatile" | "restrict" | "__restrict"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn pointee_type(ty: &str) -> Option<&str> {
    let (pointee, rest) = ty.rsplit_once('*')?;
    rest.split_whitespace()
        .all(|word| matches!(word, "const" | "volatile" | "restrict" | "__restrict"))
        .then_some(pointee.trim())
}

fn split_array_type(ty: &str) -> Option<(&str, u64)> {
    let open = ty.rfind('[')?;
    let close = ty.rfind(']')?;
    if close <= open {
        return None;
    }
    let len = ty[open + 1..close].trim().parse::<u64>().ok()?;
    Some((ty[..open].trim(), len))
}

fn actual_matches_place_type(actual: &Value, place: &Value) -> bool {
    let Some(actual_ty) = type_text(&actual["type"]) else {
        return false;
    };
    let Some(place_ty) = type_text(&place["type"]) else {
        return false;
    };
    let Some(pointee) = pointee_type(actual_ty) else {
        return false;
    };
    let pointee_norm = normalize_type_spelling(pointee);
    if pointee_norm.is_empty() || pointee_norm == "void" {
        return false;
    }
    let place_norm = normalize_type_spelling(place_ty);
    if pointee_norm == place_norm {
        return true;
    }
    split_array_type(&place_norm).is_some_and(|(elem, _)| pointee_norm == elem)
}

fn unwrap_size_expr(mut node: &Value) -> &Value {
    while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") {
        let Some(inner) = children(node).last() else {
            break;
        };
        node = inner;
    }
    node
}

fn sizeof_operand_type(node: &Value) -> Option<&str> {
    if kind(node) != "UnaryExprOrTypeTraitExpr" || node["name"].as_str() != Some("sizeof") {
        return None;
    }
    type_text(&node["argType"]).or_else(|| {
        children(node)
            .first()
            .and_then(|child| type_text(&child["type"]))
    })
}

/// Portable lower bound on `sizeof(ty)` across supported 64-bit targets
/// (LP64 Linux and LLP64 Windows). `None` for structs, unions, or unknown types.
fn min_type_size(ty: &str) -> Option<u64> {
    if let Some((elem, len)) = split_array_type(ty) {
        return min_type_size(elem)?.checked_mul(len);
    }
    match ty {
        "char" | "signed char" | "unsigned char" | "_Bool" => Some(1),
        "short" | "unsigned short" | "short int" | "unsigned short int" => Some(2),
        "int" | "unsigned int" | "float" | "long" | "unsigned long" | "long int"
        | "unsigned long int" => Some(4),
        "long long"
        | "unsigned long long"
        | "long long int"
        | "unsigned long long int"
        | "double" => Some(8),
        _ if ty.contains('*') => Some(4),
        _ => None,
    }
}

/// Portable upper bound on `sizeof(ty)` across supported 64-bit targets.
fn max_type_size(ty: &str) -> Option<u64> {
    if let Some((elem, len)) = split_array_type(ty) {
        return max_type_size(elem)?.checked_mul(len);
    }
    match ty {
        "char" | "signed char" | "unsigned char" | "_Bool" => Some(1),
        "short" | "unsigned short" | "short int" | "unsigned short int" => Some(2),
        "int" | "unsigned int" | "float" => Some(4),
        "long"
        | "unsigned long"
        | "long int"
        | "unsigned long int"
        | "long long"
        | "unsigned long long"
        | "long long int"
        | "unsigned long long int"
        | "double" => Some(8),
        _ => None,
    }
}

/// Whether `size_arg` is provably `<= sizeof(place)` without underflow.
fn extent_within_place(size_arg: &Value, place: &Value) -> bool {
    let Some(place_ty) = type_text(&place["type"]) else {
        return false;
    };
    let place_norm = normalize_type_spelling(place_ty);
    if place_norm.is_empty() {
        return false;
    }
    let arg = unwrap_size_expr(size_arg);
    if let Some(sizeof_ty) = sizeof_operand_type(arg) {
        let sizeof_norm = normalize_type_spelling(sizeof_ty);
        if !sizeof_norm.is_empty() && sizeof_norm == place_norm {
            return true;
        }
        return max_type_size(&sizeof_norm)
            .zip(min_type_size(&place_norm))
            .is_some_and(|(max_s, min_p)| max_s <= min_p);
    }
    if kind(arg) == "IntegerLiteral"
        && let Some(n) = arg["value"].as_str().and_then(|v| v.parse::<u64>().ok())
    {
        return n <= 1 || min_type_size(&place_norm).is_some_and(|min_p| n <= min_p);
    }
    if kind(arg) == "BinaryOperator"
        && arg["opcode"].as_str() == Some("-")
        && let [lhs, rhs] = children(arg)
        && let Some(sizeof_ty) = sizeof_operand_type(unwrap_size_expr(lhs))
        && normalize_type_spelling(sizeof_ty) == place_norm
    {
        let rhs = unwrap_size_expr(rhs);
        if kind(rhs) == "IntegerLiteral"
            && let Some(c) = rhs["value"].as_str().and_then(|v| v.parse::<u64>().ok())
        {
            return c <= min_type_size(&place_norm).unwrap_or(1);
        }
    }
    false
}

fn calls(node: &Value, found: &mut dyn FnMut(&Value)) {
    if kind(node) == "CallExpr" {
        found(node);
    }
    for child in children(node) {
        calls(child, found);
    }
}
