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

//! Card **K3-SELF-OR-LITERAL-ERRMSG-STORE** (gateway rule 10v amended): a
//! pointer store whose value is the destination's own value or a value with
//! no identity, chosen by a test of the destination itself.
//!
//! ## The shape
//!
//! `P = P ? P : N` (and `P = P ? N : P`), under parentheses and
//! qualification or `void *` conversions only, where
//!
//! * the condition is a read of `P` (C11 6.5.15p4 compares it to 0),
//! * one arm is a read of `P`, and
//! * the other arm `N` is rule 10v's null constant or a string literal
//!   ([`crate::pointer_store::classify_value`]'s own reading).
//!
//! Every `P` is the destination's place: the same side-effect-free spelling
//! with parentheses skipped ([`crate::pointer_store_derived::same_place_through_parentheses`]),
//! so nanopb's `PB_SET_ERROR` (`stream->errmsg = (stream)->errmsg ?
//! (stream)->errmsg : (msg)`) is read.
//!
//! ## Why it moves no custody
//!
//! The stored value is either the place's current value or a value with
//! static storage (or null). Storing the current value back leaves every
//! reference relation of the owner as it was; storing `N` adds none (rule
//! 10v's neutral class). So the owner gains no reference it did not already
//! hold (`QCore.PointerStoreSelfOrNeutral.a_self_or_neutral_store_adds_no_reference`),
//! unlike Q36's example C. The class is neutral: the owner decides exactly as
//! for every other neutral value, rule 10v's old-value check stands, and the
//! two reads of `P` carry the place's own per-hop obligations.
//!
//! Everything else keeps the refusal: a condition other than the place
//! itself, two arms neither of which is the place, a non-neutral other arm
//! (a formal's pointer, a read of another place, a call), and the GNU `P ?: N`
//! form.
//!
//! The Lean model is `QCore.PointerStoreSelfOrNeutral`.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::pointer_store::ValueClass;
use crate::pointer_store_derived::{loaded_place, same_place_through_parentheses};
use crate::typed_access_path::FieldFacts;
use crate::typed_c_ast::{children, kind};
use crate::typed_place::TypedPlace;

/// Which arm holds the destination's own value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OwnArm {
    /// `P ? P : N`.
    Then,
    /// `P ? N : P`.
    Else,
}

impl OwnArm {
    /// The code the Lean vectors spell (tests only: both arms decide alike).
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Then => "own-then",
            Self::Else => "own-else",
        }
    }
}

/// A self-or-neutral value: the two place reads it evaluates.
pub(crate) struct SelfOrNeutral<'a> {
    /// Which arm holds the own value; both decide alike, so only the shared
    /// vectors read it.
    #[cfg(test)]
    pub(crate) arm: OwnArm,
    /// The condition's read of the place and the own arm's read (lvalues).
    pub(crate) reads: [&'a Value; 2],
}

/// Parentheses, qualification and `void *` conversions.
fn peel(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr" | "CStyleCastExpr"
                if matches!(node["castKind"].as_str()?, "BitCast" | "NoOp") => {}
            _ => return Some(node),
        }
        node = children(node).first()?;
    }
}

/// The place a truth test of a pointer read loads: the read itself (C11
/// 6.5.15p4 compares a conditional's first operand to 0; Clang spells no
/// conversion), or the read under an explicit `PointerToBoolean`.
fn tested_place(node: &Value) -> Option<&Value> {
    let mut node = node;
    while kind(node) == "ParenExpr" {
        node = children(node).first()?;
    }
    if kind(node) == "ImplicitCastExpr" && node["castKind"].as_str() == Some("PointerToBoolean") {
        node = children(node).first()?;
    }
    loaded_place(node)
}

/// Read `value` stored into `place` (whose CG10 reading is `destination`) as
/// a self-or-neutral value, or `None` (the refusal stands).
pub(crate) fn read<'a>(
    place: &Value,
    value: &'a Value,
    destination: &TypedPlace,
    fields: &BTreeMap<String, Option<FieldFacts>>,
) -> Option<SelfOrNeutral<'a>> {
    let conditional = peel(value)?;
    if kind(conditional) != "ConditionalOperator" {
        return None;
    }
    let [condition, then, otherwise] = children(conditional) else {
        return None;
    };
    let own = |node: &'a Value| {
        loaded_place(node).filter(|read| same_place_through_parentheses(place, read))
    };
    let neutral = |node: &Value| {
        matches!(
            crate::pointer_store::classify_value(node, destination, fields).class,
            ValueClass::Null | ValueClass::StringLiteral
        )
    };
    let tested =
        tested_place(condition).filter(|read| same_place_through_parentheses(place, read))?;
    let (arm, own_read) = match (own(then), own(otherwise)) {
        (Some(read), None) if neutral(otherwise) => (OwnArm::Then, read),
        (None, Some(read)) if neutral(then) => (OwnArm::Else, read),
        _ => return None,
    };
    #[cfg(not(test))]
    let _ = arm;
    Some(SelfOrNeutral {
        #[cfg(test)]
        arm,
        reads: [tested, own_read],
    })
}

#[cfg(test)]
#[path = "../tests/unit/pointer_store_self_or_neutral.rs"]
mod tests;
