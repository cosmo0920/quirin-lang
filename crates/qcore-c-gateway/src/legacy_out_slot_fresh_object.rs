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

//! Card **OUT-SLOT-CALL-WRITE-FRESH-OBJECT** (gateway rule 11r(9), amending
//! 11r(8)): a call that releases a **clean fresh object** of the frame does
//! not reach caller memory through it.
//!
//! # Why
//!
//! Rule 11r(8) reads the value of a local pointer as possibly designating
//! caller memory, so `*buf = data; x_obj_destroy(o);` poisons the bound slot
//! even when `o` holds an object this body acquired. The object itself is not
//! caller memory (a fresh heap object is distinct from every object live at
//! the function's entry), but a releaser may follow the object's members:
//! `rd_kafka_op_destroy` frees member objects by type and runs callbacks the
//! op holds. So the object's own identity is not enough; what its members
//! may designate is the premise.
//!
//! # The decision
//!
//! A local is **clean** when the frame's own flow proves its object, and
//! everything that object's members may designate, holds no caller address:
//!
//! * an automatic local of pointer type (not `static`, not `extern`, not a
//!   formal), whose address is never taken;
//! * initialised, and assigned only in statement position, from a null
//!   pointer constant or a direct call of a **fresh constructor**: a callee
//!   whose every lowered call in the analysis states `resource_return_owned`
//!   of heap kind (C04.1: a fresh heap object; a `resource_return_kind
//!   (reference)` result, a `Removed`, `Reallocated`, derived or non-owning
//!   result is not one), every actual of that call **carrying no address**;
//! * every other mention of it is one of: a null test (`!o`, `o == …`,
//!   `o != …`, `&&`/`||` operands, an `if`/`while`/`do`/`?:` condition); a
//!   scalar member read `o->f` (`.g` chains allowed) whose type is an
//!   integer, floating or enumeration type; a member store `o->f = v` whose
//!   `v` carries no address; or an actual of a direct call whose result is
//!   `void` or such a scalar and whose every other actual carries no address.
//!
//! An actual **carries no address** when it is (positively read) an integer,
//! floating or enumeration value, a function pointer, a null pointer
//! constant, a string literal, or `&NAME`/`&NAME.f`/`&NAME[i]`/the decay of an
//! array `NAME` with `NAME` an automatic pointer-free object of the frame
//! (rule 11r(8)'s frame object). A pointer to `const` is not exempt here: a
//! callee may read a caller pointer through it and store it into the object.
//!
//! At a call on whose position a clean local stands, the position does not
//! reach when the call's own contract **releases** it (`Released` or
//! `Consumed`). Every other position keeps 11r(8)'s reading byte for byte;
//! a clean local at a non-releasing position still reaches.
//!
//! # Premise
//!
//! Stated, not proved: a callee reaches caller memory only through what its
//! actuals designate and what is reachable from there (11r(8)'s own frame,
//! extended to the constructor's result: a constructor handed no address
//! stores none into its fresh result). File-scope reach is rule 11ra's
//! (`legacy_out_slot_global_reach.rs`). The Lean model is
//! `QCore.OutSlotCallWriteFresh`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{ResourceKind, ResourceParameterMode, ResourceReturnMode};
use serde_json::Value;

use crate::legacy_c::LegacyInstruction;

/// The callees whose every lowered call in `instructions` states a fresh
/// heap result (`resource_return_owned`, heap kind).
pub(crate) fn fresh_constructors<'a>(
    instructions: impl Iterator<Item = &'a LegacyInstruction>,
) -> BTreeSet<String> {
    let mut verdict: BTreeMap<String, bool> = BTreeMap::new();
    for instruction in instructions {
        let mut note =
            |function: &str, contract: &qcore_schemas::contract::ResourceFunctionContract| {
                let fresh = matches!(contract.result, ResourceReturnMode::Owned { .. })
                    && contract.result_kind == ResourceKind::Heap;
                *verdict.entry(function.to_owned()).or_insert(true) &= fresh;
            };
        if let LegacyInstruction::ContractCall {
            function,
            contract,
            nested,
            ..
        } = instruction
        {
            note(function, contract);
            for call in nested {
                note(&call.function, &call.contract);
            }
        }
    }
    verdict
        .into_iter()
        .filter_map(|(name, fresh)| fresh.then_some(name))
        .collect()
}

/// Whether the call's own contract releases `position` (`Released` or
/// `Consumed`).
pub(crate) fn releases(modes: &[ResourceParameterMode], position: usize) -> bool {
    matches!(
        modes.get(position),
        Some(ResourceParameterMode::Released { .. } | ResourceParameterMode::Consumed { .. })
    )
}

/// The ids of the clean locals of the function body `ast` (the module's
/// reading). `automatic` maps every declaration id to whether it is an
/// automatic pointer-free object of the frame (11r(8)'s map).
pub(crate) fn clean_locals(
    ast: &Value,
    automatic: &BTreeMap<String, bool>,
    constructors: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut candidates = BTreeMap::new();
    walk(ast, &mut |node| {
        if node["kind"].as_str() == Some("VarDecl")
            && let Some(id) = node["id"].as_str()
            && !matches!(node["storageClass"].as_str(), Some("static" | "extern"))
            && crate::typed_access_path::qual(node).is_some_and(object_pointer)
        {
            let initialiser = (node["init"].as_str() == Some("c"))
                .then(|| node["inner"].as_array())
                .flatten()
                .filter(|inner| inner.len() == 1)
                .map(|inner| &inner[0]);
            let source = initialiser.map_or(Source::Other, |value| {
                source(value, automatic, constructors)
            });
            candidates.insert(id.to_owned(), (source, Vec::new()));
        }
    });
    let mut stack = Vec::new();
    uses(ast, &mut stack, &mut |node, ancestors| {
        if node["kind"].as_str() != Some("DeclRefExpr") {
            return;
        }
        let Some(id) = node["referencedDecl"]["id"].as_str() else {
            return;
        };
        if let Some((_, mentions)) = candidates.get_mut(id) {
            mentions.push(mention(node, ancestors, automatic, constructors));
        }
    });
    candidates
        .into_iter()
        .filter_map(|(id, (source, mentions))| clean(source, &mentions).then_some(id))
        .collect()
}

/// Whether `argument` is the value of a clean local (casts and parentheses
/// aside).
pub(crate) fn clean_actual(argument: &Value, clean: &BTreeSet<String>) -> bool {
    let mut node = argument;
    let mut read = false;
    loop {
        match node["kind"].as_str() {
            Some("ParenExpr") => {}
            Some("ImplicitCastExpr" | "CStyleCastExpr") => match node["castKind"].as_str() {
                Some("LValueToRValue") => read = true,
                Some("BitCast" | "NoOp") => {}
                _ => return false,
            },
            Some("DeclRefExpr") => {
                return read
                    && node["referencedDecl"]["id"]
                        .as_str()
                        .is_some_and(|id| clean.contains(id));
            }
            _ => return false,
        }
        match node["inner"].get(0) {
            Some(inner) => node = inner,
            None => return false,
        }
    }
}

/// A data pointer type (not a function pointer, not `volatile`/`_Atomic`).
fn object_pointer(text: &str) -> bool {
    crate::typed_access_path::is_pointer_type(text)
}

/// What a value assigned to a candidate is: a null pointer constant, or a
/// direct call of a fresh constructor (clean when every actual carries no
/// address).
fn source(
    value: &Value,
    automatic: &BTreeMap<String, bool>,
    constructors: &BTreeSet<String>,
) -> Source {
    let mut node = value;
    loop {
        match node["kind"].as_str() {
            Some("ImplicitCastExpr" | "CStyleCastExpr")
                if node["castKind"].as_str() == Some("NullToPointer") =>
            {
                return Source::Null;
            }
            Some("ParenExpr") => {}
            Some("ImplicitCastExpr" | "CStyleCastExpr")
                if matches!(node["castKind"].as_str(), Some("BitCast" | "NoOp")) => {}
            Some("CallExpr") => {
                if !super::callee(node).is_some_and(|name| constructors.contains(name)) {
                    return Source::Other;
                }
                return if arguments(node)
                    .iter()
                    .all(|argument| carries_no_address(argument, automatic))
                {
                    Source::FreshClean
                } else {
                    Source::FreshAddress
                };
            }
            _ => return Source::Other,
        }
        match node["inner"].get(0) {
            Some(inner) => node = inner,
            None => return Source::Other,
        }
    }
}

fn arguments(call: &Value) -> &[Value] {
    call["inner"]
        .as_array()
        .map_or(&[][..], |inner| inner.get(1..).unwrap_or(&[]))
}

/// The module's positive list of actuals that hold no address a callee
/// could store.
fn carries_no_address(argument: &Value, automatic: &BTreeMap<String, bool>) -> bool {
    let Some(text) = crate::typed_access_path::qual(argument) else {
        return false;
    };
    if scalar_text(text) {
        return true;
    }
    if text.contains("(*)(") {
        return true;
    }
    let mut node = argument;
    loop {
        match node["kind"].as_str() {
            Some("ImplicitCastExpr" | "CStyleCastExpr")
                if node["castKind"].as_str() == Some("NullToPointer") =>
            {
                return true;
            }
            Some("ImplicitCastExpr")
                if node["castKind"].as_str() == Some("ArrayToPointerDecay") =>
            {
                let Some(array) = node["inner"].get(0) else {
                    return false;
                };
                let array = super::unparenthesised(array);
                return array["kind"].as_str() == Some("StringLiteral")
                    || super::frame_object(array, automatic);
            }
            Some("ParenExpr" | "ImplicitCastExpr" | "CStyleCastExpr") => {
                let Some(inner) = node["inner"].get(0) else {
                    return false;
                };
                node = inner;
            }
            Some("UnaryOperator") if node["opcode"].as_str() == Some("&") => {
                return node["inner"]
                    .get(0)
                    .is_some_and(|object| super::frame_object(object, automatic));
            }
            _ => return false,
        }
    }
}

/// An integer, floating or enumeration type, read positively.
fn scalar_text(text: &str) -> bool {
    let words = text
        .split_whitespace()
        .filter(|word| !matches!(*word, "const" | "restrict" | "__restrict"))
        .collect::<Vec<_>>();
    if let [first, tag] = words.as_slice()
        && *first == "enum"
        && tag.chars().all(|c| c.is_alphanumeric() || c == '_')
    {
        return true;
    }
    !words.is_empty()
        && words.iter().all(|word| {
            matches!(
                *word,
                "signed"
                    | "unsigned"
                    | "short"
                    | "long"
                    | "char"
                    | "int"
                    | "float"
                    | "double"
                    | "_Bool"
                    | "bool"
                    | "__int128"
            )
        })
}

/// What a mention of a candidate local is (the module's list; the Lean
/// model's `Use`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mention {
    /// `L = SOURCE;` in statement position, `SOURCE` clean.
    AssignClean,
    /// Any other assignment to `L`.
    AssignOther,
    /// A null test of the value.
    NullTest,
    /// `L->f` (`.g` chains allowed) read as an integer, floating or
    /// enumeration value.
    ScalarMemberRead,
    /// `L->f = v` with `v` carrying no address.
    CleanMemberStore,
    /// `L->f = v` with `v` that may carry an address.
    MemberStoreAddress,
    /// An actual of a direct call with a `void` or scalar result whose other
    /// actuals carry no address.
    CleanCall,
    /// An actual of a call with another actual that may carry an address.
    CallWithAddress,
    /// An actual of a call whose result may carry an address (a pointer, a
    /// record) or whose callee is not named.
    PointerResultCall,
    /// `L->f` read as a pointer, record or array value, or used otherwise.
    PointerMemberRead,
    /// Every other mention: `&L`, a copy, arithmetic, `sizeof`, ...
    Other,
}

impl Mention {
    /// Whether the mention keeps the local clean.
    pub(crate) fn allowed(self) -> bool {
        matches!(
            self,
            Self::AssignClean
                | Self::NullTest
                | Self::ScalarMemberRead
                | Self::CleanMemberStore
                | Self::CleanCall
        )
    }
}

/// What a candidate's initialiser or assigned value is (the Lean model's
/// `Source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// A null pointer constant.
    Null,
    /// A direct call of a fresh constructor whose every actual carries no
    /// address.
    FreshClean,
    /// A direct call of a fresh constructor with an actual that may carry an
    /// address.
    FreshAddress,
    /// Anything else, an absent initialiser included.
    Other,
}

impl Source {
    pub(crate) fn clean(self) -> bool {
        matches!(self, Self::Null | Self::FreshClean)
    }
}

/// A local is clean when its initialiser is and every mention is allowed.
pub(crate) fn clean(initialiser: Source, mentions: &[Mention]) -> bool {
    initialiser.clean() && mentions.iter().all(|mention| mention.allowed())
}

/// Rule 11r(9)'s spare: a clean local at a position the call releases.
pub(crate) fn spares(clean: bool, released: bool) -> bool {
    clean && released
}

/// The vectors shared with `proof/QCore/OutSlotCallWriteFresh.lean`
/// (`freshVectors`), one per fixture of `tests/out_slot_call_write_aliasing.rs`'s
/// `fresh_object` module that reaches the reading: the initialiser, the
/// mentions in source order, whether the call after the slot store releases
/// the local, and whether the slot is kept.
#[cfg(test)]
pub(crate) const FRESH_VECTORS: &[(Source, &[Mention], bool, bool)] = &[
    // a_fresh_object_released_after_the_slot
    (Source::FreshClean, &[Mention::CleanCall], true, true),
    // a_fresh_object_with_scalar_members_released_after_the_slot
    (
        Source::FreshClean,
        &[
            Mention::NullTest,
            Mention::CleanMemberStore,
            Mention::CleanMemberStore,
            Mention::NullTest,
            Mention::ScalarMemberRead,
            Mention::CleanCall,
        ],
        true,
        true,
    ),
    // a_possibly_null_fresh_object_released_under_its_test
    (
        Source::FreshClean,
        &[Mention::NullTest, Mention::CleanCall],
        true,
        true,
    ),
    // a_fresh_object_assigned_after_a_null_initialiser
    (
        Source::Null,
        &[Mention::AssignClean, Mention::CleanCall],
        true,
        true,
    ),
    // a_fresh_object_used_by_a_clean_call_before_the_slot
    (
        Source::FreshClean,
        &[Mention::CleanCall, Mention::CleanCall],
        true,
        true,
    ),
    // a_borrowed_or_global_object_still_poisons (the non-owning result)
    (Source::Other, &[Mention::CleanCall], true, false),
    // a_member_stored_from_caller_memory_still_poisons
    (
        Source::FreshClean,
        &[
            Mention::NullTest,
            Mention::MemberStoreAddress,
            Mention::CleanCall,
        ],
        true,
        false,
    ),
    // a_call_handing_the_object_caller_memory_still_poisons (attach)
    (
        Source::FreshClean,
        &[Mention::CallWithAddress, Mention::CleanCall],
        true,
        false,
    ),
    // a_call_handing_the_object_caller_memory_still_poisons (second actual)
    (Source::FreshClean, &[Mention::CallWithAddress], true, false),
    // a_const_source_copied_into_the_object_still_poisons
    (
        Source::FreshClean,
        &[Mention::CallWithAddress, Mention::CleanCall],
        true,
        false,
    ),
    // a_call_that_does_not_release_the_object_still_poisons
    (
        Source::FreshClean,
        &[Mention::CleanCall, Mention::CleanCall],
        false,
        false,
    ),
    // a_constructor_handed_caller_memory_still_poisons
    (Source::FreshAddress, &[Mention::CleanCall], true, false),
    // a_copied_or_address_taken_object_still_poisons (the copy `q`)
    (Source::Other, &[Mention::CleanCall], true, false),
    // a_copied_or_address_taken_object_still_poisons (`&o`)
    (
        Source::FreshClean,
        &[Mention::Other, Mention::CleanCall],
        true,
        false,
    ),
    // the_move_out_shape_still_refuses
    (
        Source::FreshClean,
        &[
            Mention::NullTest,
            Mention::PointerMemberRead,
            Mention::CleanMemberStore,
            Mention::CleanCall,
        ],
        true,
        false,
    ),
];

/// The mention of the candidate local `node` (a `DeclRefExpr`) under
/// `ancestors` (outermost first).
fn mention(
    node: &Value,
    ancestors: &[&Value],
    automatic: &BTreeMap<String, bool>,
    constructors: &BTreeSet<String>,
) -> Mention {
    let parent = |depth: usize| ancestors.len().checked_sub(depth + 1).map(|i| ancestors[i]);
    let Some(first) = parent(0) else {
        return Mention::Other;
    };
    if first["kind"].as_str() == Some("BinaryOperator")
        && first["opcode"].as_str() == Some("=")
        && first["inner"]
            .get(0)
            .is_some_and(|lhs| std::ptr::eq(lhs, node))
    {
        let statement =
            parent(1).is_some_and(|holder| holder["kind"].as_str() == Some("CompoundStmt"));
        let clean = first["inner"]
            .get(1)
            .is_some_and(|value| source(value, automatic, constructors).clean());
        return if statement && clean {
            Mention::AssignClean
        } else {
            Mention::AssignOther
        };
    }
    // Every other mention is a read of the value.
    if !(first["kind"].as_str() == Some("ImplicitCastExpr")
        && first["castKind"].as_str() == Some("LValueToRValue"))
    {
        return Mention::Other;
    }
    let mut depth = 0;
    let mut expression = first;
    while let Some(next) = parent(depth + 1) {
        let transparent = match next["kind"].as_str() {
            Some("ParenExpr") => true,
            Some("ImplicitCastExpr" | "CStyleCastExpr") => {
                matches!(next["castKind"].as_str(), Some("BitCast" | "NoOp"))
            }
            _ => false,
        };
        if !transparent {
            break;
        }
        depth += 1;
        expression = next;
    }
    let Some(holder) = parent(depth + 1) else {
        return Mention::Other;
    };
    let is = |child: Option<&Value>| child.is_some_and(|child| std::ptr::eq(child, expression));
    let test = |yes: bool| {
        if yes {
            Mention::NullTest
        } else {
            Mention::Other
        }
    };
    match holder["kind"].as_str() {
        Some("UnaryOperator") => test(holder["opcode"].as_str() == Some("!")),
        Some("BinaryOperator") => test(matches!(
            holder["opcode"].as_str(),
            Some("==" | "!=" | "&&" | "||")
        )),
        Some("ImplicitCastExpr") => test(holder["castKind"].as_str() == Some("PointerToBoolean")),
        Some("IfStmt" | "WhileStmt" | "DoStmt") => Mention::NullTest,
        Some("ConditionalOperator") => test(is(holder["inner"].get(0))),
        Some("CallExpr") => {
            let Some(position) = arguments(holder)
                .iter()
                .position(|argument| std::ptr::eq(argument, expression))
            else {
                return Mention::Other;
            };
            if super::callee(holder).is_none()
                || !crate::typed_access_path::qual(holder)
                    .is_some_and(|text| text == "void" || scalar_text(text))
            {
                return Mention::PointerResultCall;
            }
            let others_clean = arguments(holder)
                .iter()
                .enumerate()
                .all(|(index, argument)| {
                    index == position || carries_no_address(argument, automatic)
                });
            if others_clean {
                Mention::CleanCall
            } else {
                Mention::CallWithAddress
            }
        }
        Some("MemberExpr") => {
            if holder["isArrow"].as_bool() != Some(true) {
                return Mention::Other;
            }
            let mut member = holder;
            let mut at = depth + 1;
            while let Some(next) = parent(at + 1) {
                if next["kind"].as_str() == Some("MemberExpr")
                    && next["isArrow"].as_bool() == Some(false)
                {
                    member = next;
                    at += 1;
                } else {
                    break;
                }
            }
            let Some(user) = parent(at + 1) else {
                return Mention::PointerMemberRead;
            };
            match user["kind"].as_str() {
                Some("ImplicitCastExpr")
                    if user["castKind"].as_str() == Some("LValueToRValue")
                        && crate::typed_access_path::qual(member).is_some_and(scalar_text) =>
                {
                    Mention::ScalarMemberRead
                }
                Some("BinaryOperator")
                    if user["opcode"].as_str() == Some("=")
                        && user["inner"]
                            .get(0)
                            .is_some_and(|lhs| std::ptr::eq(lhs, member)) =>
                {
                    if user["inner"]
                        .get(1)
                        .is_some_and(|value| carries_no_address(value, automatic))
                    {
                        Mention::CleanMemberStore
                    } else {
                        Mention::MemberStoreAddress
                    }
                }
                _ => Mention::PointerMemberRead,
            }
        }
        _ => Mention::Other,
    }
}

fn walk<'a>(node: &'a Value, visit: &mut impl FnMut(&'a Value)) {
    visit(node);
    if let Some(children) = node["inner"].as_array() {
        for child in children {
            walk(child, visit);
        }
    }
}

/// Visit every node with its ancestors (outermost first).
fn uses<'a>(
    node: &'a Value,
    stack: &mut Vec<&'a Value>,
    visit: &mut dyn FnMut(&'a Value, &[&'a Value]),
) {
    visit(node, stack);
    if let Some(children) = node["inner"].as_array() {
        stack.push(node);
        for child in children {
            uses(child, stack, visit);
        }
        stack.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_readings() {
        assert!(scalar_text("int"));
        assert!(scalar_text("unsigned long"));
        assert!(scalar_text("const int"));
        assert!(scalar_text("enum rd_kafka_op_type_t"));
        assert!(!scalar_text("char *"));
        assert!(!scalar_text("struct x_obj"));
        assert!(!scalar_text("void"));
        assert!(!scalar_text("enum x *"));
    }

    #[test]
    fn the_fresh_vectors_hold() {
        for (source, mentions, released, kept) in FRESH_VECTORS {
            assert_eq!(
                spares(clean(*source, mentions), *released),
                *kept,
                "{source:?} {mentions:?} {released}"
            );
        }
    }

    #[test]
    fn only_a_release_spares() {
        let released = [ResourceParameterMode::Released { nullable: true }];
        let consumed = [ResourceParameterMode::Consumed { nullable: false }];
        let borrowed = [ResourceParameterMode::Borrowed];
        assert!(releases(&released, 0));
        assert!(releases(&consumed, 0));
        assert!(!releases(&borrowed, 0));
        assert!(!releases(&released, 1));
    }
}
