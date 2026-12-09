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

//! Card **SLOT-MOVE-AND-INTERIOR-BORROW**: the slot clauses of resource
//! vocabulary version 1 (contract specification §C04.15, §C04.16, grammar
//! G05), read total-or-reject like every other clause.
//!
//! ```text
//! ensures normal resource_slot_moved(s, n);       // class 2 (rule 12x)
//! ensures normal resource_out_derived(s, p, n);   // a derived out slot (rule 12z)
//! ensures normal resource_return_slot_pointee(s); // the result is `*s` after the call, or NULL
//! ```
//!
//! Card **CFL-SDS-PRINTF-SLOT-MOVE-FORMS**: a slot pointee result names a slot
//! the same declaration moves, over a `ptr<mut, u8>` result; and a
//! `resource_variadic_borrowed_tail()` stands beside slot moves that are the
//! declaration's only retaining clauses (the loader).
//!
//! `s` names a pointer-to-pointer parameter whose mode is `resource_borrowed`
//! and which carries no kind: `ptr<mut, ptr<mut, u8>>` for a slot move, that
//! or `ptr<mut, ptr<const, u8>>` for a derived out slot. `p` names a distinct
//! depth-one pointer parameter, `resource_borrowed`, with no kind. A slot is
//! named by at most one slot clause. A declaration carrying either clause is
//! withheld from the function map with the retaining declarations (the
//! loader, [`super::load_resource_contract_sources`]).
//!
//! The class-8 result, `resource_return_borrowed_from(p, n)` (§C04.3.4, rule
//! 12y), is a result mode and is read by the loader's result reader.

use std::collections::BTreeMap;

use qcore_frontend::lexer::{Symbol, TokenKind};
use qcore_schemas::contract::{ResourceFunctionContract, ResourceKind, ResourceParameterMode};
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
use qcore_schemas::slot_move::{DerivedOut, SlotMove};

/// `resource_slot_moved(s, n)`.
pub(super) const SLOT_MOVED: &str = "resource_slot_moved";

/// `resource_out_derived(s, p, n)`.
pub(super) const OUT_DERIVED: &str = "resource_out_derived";

/// `resource_out_derived_nonnull_on_return(s, p, n, op, constant)`.
pub(super) const OUT_DERIVED_NONNULL_ON_RETURN: &str = "resource_out_derived_nonnull_on_return";

/// `resource_return_borrowed_from(p, n)`.
pub(super) const RETURN_BORROWED_FROM: &str = "resource_return_borrowed_from";

/// Card **CFL-SDS-PRINTF-SLOT-MOVE-FORMS** (§C04.3.6, rule 12x):
/// `resource_return_slot_pointee(s)`, the result is `*s` after the call, or
/// NULL; `s` is a slot the same declaration moves.
pub(super) const RETURN_SLOT_POINTEE: &str = "resource_return_slot_pointee";

/// The result type a slot pointee result has: the moved slot's pointee.
const SLOT_POINTEE_RESULT: &str = "ptr<mut, u8>";

/// The slot type a slot move names.
const MOVED_SLOT: &str = "ptr<mut, ptr<mut, u8>>";

/// The slot types a derived out slot names.
const OUT_SLOTS: [&str; 2] = ["ptr<mut, ptr<mut, u8>>", "ptr<mut, ptr<const, u8>>"];

/// The depth-one pointer types a derived out slot's base may have.
const DEPTH_ONE: [&str; 2] = ["ptr<mut, u8>", "ptr<const, u8>"];

/// The result types a borrowed result may have: a depth-one pointer, or a
/// pointer to an array of child pointers the parent owns
/// (`rd_kafka_admin_result_ret_groups` returns `const T **`).
pub const BORROWED_RESULTS: [&str; 4] = [
    "ptr<mut, u8>",
    "ptr<const, u8>",
    "ptr<mut, ptr<mut, u8>>",
    "ptr<mut, ptr<const, u8>>",
];

/// A slot clause as written, before the declaration's parameters are known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum WrittenSlot {
    Moved {
        slot: String,
        null: String,
    },
    OutDerived {
        slot: String,
        base: String,
        null: String,
        nonnull_on_return: Option<(String, String)>,
    },
}

/// Parse `resource_out_derived_nonnull_on_return(s, p, n, op, constant)`
/// before the identifier-only predicate reader because `constant` is a signed
/// integer literal.
pub(super) fn parse_raw(expression: &str) -> Result<Option<WrittenSlot>, String> {
    let tokens = super::token_kinds(expression)?;
    if !matches!(tokens.first(), Some(TokenKind::Word(word)) if word == OUT_DERIVED_NONNULL_ON_RETURN)
    {
        return Ok(None);
    }
    let malformed = || {
        format!(
            "malformed `{OUT_DERIVED_NONNULL_ON_RETURN}` clause `{expression}`: write \
             `{OUT_DERIVED_NONNULL_ON_RETURN}(SLOT, BASE, nullable|non_null, eq|ne|lt|le|gt|ge, INT)`"
        )
    };
    let [
        TokenKind::Word(_),
        TokenKind::Symbol(Symbol::LeftParen),
        TokenKind::Word(slot),
        TokenKind::Symbol(Symbol::Comma),
        TokenKind::Word(base),
        TokenKind::Symbol(Symbol::Comma),
        TokenKind::Word(null),
        TokenKind::Symbol(Symbol::Comma),
        TokenKind::Word(op),
        TokenKind::Symbol(Symbol::Comma),
        rest @ ..,
    ] = tokens.as_slice()
    else {
        return Err(malformed());
    };
    let constant = match rest {
        [
            TokenKind::Symbol(Symbol::Minus),
            TokenKind::Integer(digits),
            TokenKind::Symbol(Symbol::RightParen),
        ] => format!("-{digits}"),
        [
            TokenKind::Integer(digits),
            TokenKind::Symbol(Symbol::RightParen),
        ] => digits.clone(),
        _ => return Err(malformed()),
    };
    Ok(Some(WrittenSlot::OutDerived {
        slot: slot.clone(),
        base: base.clone(),
        null: null.clone(),
        nonnull_on_return: Some((op.clone(), constant)),
    }))
}

/// Read one slot clause from its predicate words, `None` for any other
/// predicate.
pub(super) fn clause(words: &[&str]) -> Option<WrittenSlot> {
    match words {
        [SLOT_MOVED, slot, null] => Some(WrittenSlot::Moved {
            slot: (*slot).to_owned(),
            null: (*null).to_owned(),
        }),
        [OUT_DERIVED, slot, base, null] => Some(WrittenSlot::OutDerived {
            slot: (*slot).to_owned(),
            base: (*base).to_owned(),
            null: (*null).to_owned(),
            nonnull_on_return: None,
        }),
        [
            OUT_DERIVED_NONNULL_ON_RETURN,
            slot,
            base,
            null,
            op,
            constant,
        ] => Some(WrittenSlot::OutDerived {
            slot: (*slot).to_owned(),
            base: (*base).to_owned(),
            null: (*null).to_owned(),
            nonnull_on_return: Some(((*op).to_owned(), (*constant).to_owned())),
        }),
        _ => None,
    }
}

fn parse_return_relation(op: &str, constant: &str) -> Result<ReturnRelation, String> {
    let op = match op {
        "eq" => RelationOp::Eq,
        "ne" => RelationOp::Ne,
        "lt" => RelationOp::Lt,
        "le" => RelationOp::Le,
        "gt" => RelationOp::Gt,
        "ge" => RelationOp::Ge,
        other => {
            return Err(format!(
                "`{OUT_DERIVED_NONNULL_ON_RETURN}` comparison must be eq/ne/lt/le/gt/ge, not `{other}`"
            ));
        }
    };
    let value: i64 = constant.parse().map_err(|_| {
        format!(
            "`{OUT_DERIVED_NONNULL_ON_RETURN}` constant must be a signed integer, not `{constant}`"
        )
    })?;
    Ok(ReturnRelation::new(op, value))
}

fn nullability(word: &str) -> Result<bool, String> {
    match word {
        "nullable" => Ok(true),
        "nonnull" => Ok(false),
        other => Err(format!(
            "a slot clause takes `nullable` or `nonnull`, not `{other}`"
        )),
    }
}

/// Validate the slot clauses of one declaration whose custody contract
/// `contract` is already loaded.
pub(super) fn declaration(
    written: &[WrittenSlot],
    slot_result: Option<&str>,
    return_type: &str,
    contract: &ResourceFunctionContract,
    parameter_types: &[String],
    parameter_kinds: &[Option<ResourceKind>],
    names: &BTreeMap<&str, usize>,
) -> Result<(Vec<SlotMove>, Vec<DerivedOut>), String> {
    let index = |name: &str| {
        names
            .get(name)
            .copied()
            .ok_or_else(|| format!("unknown parameter {name}"))
    };
    let borrowed = |at: usize, name: &str, role: &str| -> Result<(), String> {
        if contract.parameters[at] != ResourceParameterMode::Borrowed {
            return Err(format!(
                "a {role} names a `resource_borrowed` parameter, not `{name}`"
            ));
        }
        if parameter_kinds[at].is_some() {
            return Err(format!("a {role} carries no kind (`{name}`)"));
        }
        Ok(())
    };
    let mut slots: Vec<usize> = Vec::new();
    let mut moves = Vec::new();
    let mut outs = Vec::new();
    for clause in written {
        let (slot_name, null) = match clause {
            WrittenSlot::Moved { slot, null } | WrittenSlot::OutDerived { slot, null, .. } => {
                (slot.as_str(), null.as_str())
            }
        };
        let slot = index(slot_name)?;
        if slots.contains(&slot) {
            return Err(format!(
                "a slot is named by one slot clause (`{slot_name}`)"
            ));
        }
        slots.push(slot);
        let nullable = nullability(null)?;
        match clause {
            WrittenSlot::Moved { .. } => {
                if parameter_types[slot] != MOVED_SLOT {
                    return Err(format!(
                        "a moved slot names a `{MOVED_SLOT}` parameter, not `{slot_name}`"
                    ));
                }
                borrowed(slot, slot_name, "moved slot")?;
                let result = slot_result == Some(slot_name);
                if result && return_type != SLOT_POINTEE_RESULT {
                    return Err(format!(
                        "a slot pointee result is a `{SLOT_POINTEE_RESULT}`, not `{return_type}`"
                    ));
                }
                moves.push(SlotMove {
                    slot,
                    nullable,
                    result,
                });
            }
            WrittenSlot::OutDerived {
                base,
                nonnull_on_return,
                ..
            } => {
                if !OUT_SLOTS.contains(&parameter_types[slot].as_str()) {
                    return Err(format!(
                        "a derived out slot names a pointer-to-pointer parameter, not `{slot_name}`"
                    ));
                }
                borrowed(slot, slot_name, "derived out slot")?;
                let base_at = index(base)?;
                if base_at == slot {
                    return Err(format!("a derived out slot is not its own base (`{base}`)"));
                }
                if !DEPTH_ONE.contains(&parameter_types[base_at].as_str()) {
                    return Err(format!(
                        "a derived out slot's base names a depth-one pointer parameter, not `{base}`"
                    ));
                }
                borrowed(base_at, base, "derived out slot's base")?;
                let nonnull_on_return = match nonnull_on_return {
                    Some((op, constant)) => {
                        if return_type == "unit" || return_type.starts_with("ptr<") {
                            return Err(format!(
                                "`{OUT_DERIVED_NONNULL_ON_RETURN}` requires an integer return type, not `{return_type}`"
                            ));
                        }
                        Some(parse_return_relation(op, constant)?)
                    }
                    None => None,
                };
                outs.push(DerivedOut {
                    slot,
                    base: base_at,
                    nullable,
                    const_dropped: parameter_types[base_at] == "ptr<const, u8>"
                        && parameter_types[slot] == "ptr<mut, ptr<mut, u8>>",
                    nonnull_on_return,
                });
            }
        }
    }
    Ok((moves, outs))
}
