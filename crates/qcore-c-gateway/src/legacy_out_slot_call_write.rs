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

//! Card **OUT-SLOT-CALL-WRITE-ALIASING** (gateway rule 11r(8), amending rule
//! 4's W4 `Out` summaries and rules 11r(4)/(6)/(7) and 12s(2)): a call that
//! may write caller memory poisons every bound out slot it may reach.
//!
//! # Why
//!
//! `int r(char **buf, size_t *size) { … *buf = data; memcpy(size, &n, sizeof
//! n); return 0; }` validated its out slot: a contracted call whose positions
//! are `Borrowed` writes no binding, so nothing touched `*buf`. But
//! `memcpy`'s copy is character-typed (C11 7.24.2.1, 6.5p7's character
//! exception) and `size` may designate the caller's `char *` object, or a byte
//! of it: the slot then holds no pointer the summary can name. A `Borrowed`
//! mode states that the call takes no custody through the position and
//! transfers no tracked obligation through it (contract specification C04.1,
//! "`resource_borrowed(p)`"); the v1 vocabulary has no read/write distinction
//! (C04.3.1 item 6), and rule 10k's W48 amendment already reads a `Borrowed`
//! mode alone as no read-only frame. So a call reaches whatever its actuals
//! designate, and an out slot is caller memory.
//!
//! # The decision
//!
//! An analysis whose contract sanctions out slots (`*X`, an `Out` formal)
//! carries a [`Frame`] read from the function's Clang AST: every call, the
//! lines of its statement, its callee, and the positions whose actual **may
//! designate caller memory**. At a node that applies a call
//! ([`call_bearing`]) on those lines, after the call's own effect, every
//! sanctioned slot still **bound** is poisoned (`unknown`, possibly null) as
//! the typed scalar store's refused-write frame poisons it: the slot is
//! `Ambiguous` at every exit it reaches, so no `Out` mode, unwritten class or
//! per-class row that needed it validates, and the function's row returns
//! to its uncontracted reading (`store through `*X` without an out-parameter
//! contract`). Nothing is accused.
//!
//! An actual may **not** designate caller memory when, and only when, it is
//! (positively read):
//!
//! * not a pointer: an integer, an enumeration, a floating value (a record or
//!   union passed by value may carry a pointer, so it reaches);
//! * a function pointer, a null pointer constant or a string literal;
//! * a pointer whose pointee Clang types `const` at the position (the
//!   parameter type the actual is converted to; in a variadic tail, the
//!   actual's own) **and** whose pointee type is provably pointer-free
//!   (Card **OUT-SLOT-CONST-POINTEE-DEEP-REACH**): a scalar, an enumeration,
//!   or a complete record/union whose fields contain no pointer (transitively).
//!   `const void *`, pointers to pointers (`char *const *`), incomplete/opaque
//!   records, and records holding pointer members all reach because the callee
//!   may load a mutable pointer through the `const` pointee and write the
//!   caller's out slot;
//! * `&NAME`, `&NAME.f`, `&NAME[i]` or the decay of the array `NAME`, where
//!   `NAME` is an automatic local of this function or a formal's own
//!   variable whose declared type holds no pointer (no `*`, no record or
//!   union): an object of this frame, distinct from every caller object, and
//!   holding nothing that could lead the callee to one;
//! * at a position the call's own contract declares `Out`: the call states
//!   the object it writes there (`*actual`), and the slot that object is
//!   keeps the binding the call's effect gave it.
//!
//! Every other actual reaches: another formal (the slot's own formal at a
//! non-`Out` position is already refused, "out-slot pointer passed without a
//! modeled Out effect"), the value of a local pointer, a member or element
//! read, `*X`, a call's result, a file-scope or `static` object, an address of
//! a pointer or record local. The effective-type premise of rule 11r(7)
//! never spares a call: a call's write is untyped.
//!
//! What is not poisoned: a slot no store has bound yet. A `Borrowed`
//! position transfers no tracked obligation, so a write through it passes no
//! custody into the slot, and rule 11r(2)'s consumer already reads the
//! caller's variable as untracked on a class that leaves the slot unwritten.
//! Bindings other than sanctioned slots (members, locals) are not this rule's.
//!
//! When the AST does not read (no source context, no unique body), or no
//! call of the AST lies on a call-bearing node's lines, every position of
//! the node's calls but an `Out` one reaches: no reading is no exclusion.
//!
//! The Lean model is `QCore.OutSlotCallWrite`.
//!
//! Card **OUT-SLOT-CALL-WRITE-FRESH-OBJECT** (rule 11r(9)) spares one more
//! actual: the value of a clean fresh local at a position the call's own
//! contract releases ([`fresh_object`]).
//!
//! Card **FQ-30 / OUT-SLOT-CALL-GLOBAL-REACH** (rule 11ra) adds the callee's
//! own reach: a bound slot is kept only when, besides no reaching actual,
//! every function the call names is bodiless or read global-free, and a call
//! the AST does not read poisons whatever its positions ([`global_reach`]).

#[path = "legacy_out_slot_fresh_object.rs"]
mod fresh_object;

// Card FQ-30 / OUT-SLOT-CALL-GLOBAL-REACH (rule 11ra): the functions a call
// names may reach caller memory through non-automatic objects.
#[path = "legacy_out_slot_global_reach.rs"]
pub(crate) mod global_reach;

// Card OUT-SLOT-DIRECT-GLOBAL-STORE: a direct by-name mention of a
// non-automatic object in the function's own body may overwrite a bound
// out slot.
#[path = "legacy_out_slot_direct_global_store.rs"]
pub(crate) mod direct_global_store;

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::ResourceParameterMode;
use serde_json::Value;

use crate::legacy_c::LegacyInstruction;

/// One call of the function's body, as the frame keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Call {
    /// The first line of the call's statement and the last line of the call.
    lines: (usize, usize),
    /// The directly named callee, when there is one.
    callee: Option<String>,
    /// The argument positions whose actual may designate caller memory.
    reaching: BTreeSet<usize>,
    /// Card OUT-SLOT-CALL-WRITE-FRESH-OBJECT (rule 11r(9)): the reaching
    /// positions whose actual is a clean fresh local; one does not reach
    /// where the applied contract releases it.
    fresh: BTreeSet<usize>,
    /// Reaching positions whose AST actual is `*X` for a formal/local `X`
    /// (stored as `"*X"`), used to spare fresh heap buffers held in a
    /// sanctioned slot `*X` when passed at a `Borrowed` position.
    slot_derefs: BTreeMap<usize, String>,
    /// Card FQ-30 (rule 11ra): the class of every function the call names
    /// (and of every indirect call inside it).
    callees: Vec<global_reach::Callee>,
}

/// What a call may write, over one analysis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    /// The AST read: every call of the body, the CFG lines where each
    /// logical callee is modeled by a call-bearing instruction, and the names
    /// of automatic local array variables (`T a[N]`) whose storage is strictly
    /// in this function's stack frame.
    Read {
        calls: Vec<Call>,
        modeled_lines: BTreeMap<String, BTreeSet<usize>>,
        local_arrays: BTreeSet<String>,
        direct_global: direct_global_store::DirectGlobalFrame,
    },
    /// The AST did not read: no actual is read as excluded.
    Unread,
}

/// Outcome of checking a call-bearing instruction against the out-slot call-write
/// frame (rules 11r(8), 11r(9), and 11ra).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallCheck {
    /// No call-bearing instruction, or the call keeps every bound out slot
    /// without resting on `P-BORROW-FRAME` for out slots.
    Keep,
    /// The call keeps every bound out slot, resting on `P-BORROW-FRAME` for
    /// out slots (at least one named function is bodiless or reaches a
    /// bodiless function).
    KeepUnderBorrowFrame,
    /// The call may write caller memory and poisons bound out slots.
    Poison,
}

impl Frame {
    /// Whether `name` is an automatic local array variable of this function
    /// (storage strictly in this frame, disjoint from every caller out-slot).
    pub(crate) fn is_local_array(&self, name: &str) -> bool {
        match self {
            Self::Read { local_arrays, .. } => local_arrays.contains(name),
            Self::Unread => false,
        }
    }

    /// Card OUT-SLOT-DIRECT-GLOBAL-STORE: whether the statement at `line`
    /// directly mentions a non-automatic object other than a pointer-free read
    /// (or the AST is unread / unlocated, failing closed).
    pub(crate) fn direct_global_writes(&self, line: usize) -> bool {
        match self {
            Self::Read { direct_global, .. } => direct_global.writes(line),
            Self::Unread => !direct_global_store::keeps(false, &[]),
        }
    }
    /// Whether the call-bearing instruction at `line` may write a caller
    /// object: a call on its lines has a reaching position that is not an
    /// `Out` position of the instruction's own contract for that callee.
    /// With no call of the AST on those lines (or no AST), every position
    /// but an `Out` one reaches.
    pub(crate) fn writes(
        &self,
        line: usize,
        instruction: &LegacyInstruction,
        fresh_slot_places: &BTreeSet<&str>,
    ) -> bool {
        self.check_call(line, instruction, fresh_slot_places) == CallCheck::Poison
    }

    /// Check the call-bearing instruction at `line`, distinguishing whether it
    /// poisons bound out slots, keeps them under `P-BORROW-FRAME` for out
    /// slots, or keeps them without resting on that premise.
    pub(crate) fn check_call(
        &self,
        line: usize,
        instruction: &LegacyInstruction,
        fresh_slot_places: &BTreeSet<&str>,
    ) -> CallCheck {
        let applied = call_bearing(instruction);
        if applied.is_empty() {
            return CallCheck::Keep;
        }
        let (on_line, modeled_lines) = match self {
            Self::Read {
                calls,
                modeled_lines,
                ..
            } => (
                calls
                    .iter()
                    .filter(|call| call.lines.0 <= line && line <= call.lines.1)
                    .collect::<Vec<_>>(),
                Some(modeled_lines),
            ),
            Self::Unread => (Vec::new(), None),
        };
        if on_line.is_empty() {
            // Rule 11ra: no AST call is no reading of the callee's reach.
            return if global_reach::keeps(false, &[global_reach::Callee::Unread]) {
                CallCheck::Keep
            } else {
                CallCheck::Poison
            };
        }
        let mut any_matched = false;
        let mut used_borrow_frame = false;
        for call in &on_line {
            let matching = applied
                .iter()
                .filter(|applied| {
                    let logical = applied
                        .callee
                        .strip_prefix(crate::retained_by::RETAINED_PREFIX)
                        .unwrap_or(applied.callee);
                    Some(logical) == call.callee.as_deref()
                })
                .collect::<Vec<_>>();
            if !matching.is_empty() {
                any_matched = true;
            } else if let Some(callee_name) = call.callee.as_deref()
                && modeled_lines
                    .and_then(|map| map.get(callee_name))
                    .is_some_and(|lines| {
                        lines
                            .iter()
                            .any(|other| call.lines.0 <= *other && *other <= call.lines.1)
                    })
            {
                // Another call in the same statement (e.g. a sibling branch of
                // a desugared `if (a() || b())` or a macro-expanded
                // `if (check()) log(...)`) that has its own call-bearing CFG
                // node in this statement's line range, where it is checked.
                continue;
            }
            let out = matching
                .iter()
                .flat_map(|applied| applied.out_positions.iter().copied())
                .collect::<BTreeSet<_>>();
            // Rule 11r(9): a clean fresh local at a position every matching
            // applied call releases.
            let released = |position: &usize| {
                fresh_object::spares(
                    call.fresh.contains(position),
                    !matching.is_empty()
                        && matching
                            .iter()
                            .all(|applied| applied.released_positions.contains(position)),
                )
            };
            // Explicitly declared or body-verified `resource_confined_writes(p)`
            // (`QCore.OutSlotCallWrite.Reach.confinedWrites`).
            let confined = |position: &usize| {
                !matching.is_empty()
                    && matching
                        .iter()
                        .all(|applied| applied.confined_positions.contains(position))
            };
            // A fresh heap buffer held in a sanctioned slot `*X` (or a local
            // derived from a confined handle) passed at a `Borrowed` position
            // (`QCore.OutSlotCallWrite.Reach.freshSlotBuffer`).
            let fresh_slot_buf = |position: &usize| {
                !fresh_slot_places.is_empty()
                    && !matching.is_empty()
                    && matching.iter().all(|applied| {
                        let by_place = applied.borrowed_places.iter().any(|(pos, place)| {
                            pos == position && fresh_slot_places.contains(place)
                        });
                        let by_deref = applied.borrowed_positions.contains(position)
                            && call
                                .slot_derefs
                                .get(position)
                                .is_some_and(|slot| fresh_slot_places.contains(slot.as_str()));
                        by_place || by_deref
                    })
            };
            let actual_reaches = call.reaching.iter().any(|position| {
                !out.contains(position)
                    && !released(position)
                    && !confined(position)
                    && !fresh_slot_buf(position)
            });
            // Rule 11ra: and every function the call names must be bodiless
            // or read global-free.
            if !global_reach::keeps(actual_reaches, &call.callees) {
                return CallCheck::Poison;
            }
            if global_reach::rests_on_borrow_frame(actual_reaches, &call.callees) {
                used_borrow_frame = true;
            }
        }
        if !any_matched {
            // Rule 11ra: no AST call matches the applied callee, so its
            // reach is unread.
            return if global_reach::keeps(false, &[global_reach::Callee::Unread]) {
                CallCheck::Keep
            } else {
                CallCheck::Poison
            };
        }
        if used_borrow_frame {
            CallCheck::KeepUnderBorrowFrame
        } else {
            CallCheck::Keep
        }
    }
}

/// A call an instruction applies: its callee and its `Out`
/// positions.
#[derive(Debug)]
pub(crate) struct Applied<'a> {
    callee: &'a str,
    out_positions: Vec<usize>,
    /// The places the `Out` positions write (`*X` for a forwarded slot).
    pub(crate) out_places: Vec<&'a str>,
    /// The positions the call's own contract releases (rule 11r(9)).
    released_positions: Vec<usize>,
    /// The positions the call's own contract marks `resource_confined_writes`.
    confined_positions: Vec<usize>,
    /// The positions the call's own contract declares `Borrowed`.
    borrowed_positions: Vec<usize>,
    /// `(position, place)` pairs for `Borrowed` positions with a resolved place.
    borrowed_places: Vec<(usize, &'a str)>,
}

impl<'a> Applied<'a> {
    fn borrowed(callee: &'a str) -> Self {
        Self {
            callee,
            out_positions: Vec::new(),
            out_places: Vec::new(),
            released_positions: Vec::new(),
            confined_positions: Vec::new(),
            borrowed_positions: Vec::new(),
            borrowed_places: Vec::new(),
        }
    }
}

/// The calls `instruction` applies; empty for an instruction that applies
/// none. A refusal (`Unknown`) already poisons every slot binding.
pub(crate) fn call_bearing(instruction: &LegacyInstruction) -> Vec<Applied<'_>> {
    let mut found = Vec::new();
    collect(instruction, &mut found);
    found
}

fn collect<'a>(instruction: &'a LegacyInstruction, found: &mut Vec<Applied<'a>>) {
    match instruction {
        LegacyInstruction::ContractCall {
            function,
            arguments,
            contract,
            nested,
            ..
        } => {
            let out = contract
                .parameters
                .iter()
                .enumerate()
                .filter(|(_, mode)| matches!(mode, ResourceParameterMode::Out { .. }))
                .map(|(index, _)| index)
                .collect::<Vec<_>>();
            found.push(Applied {
                callee: function,
                out_places: out
                    .iter()
                    .filter_map(|index| arguments.get(*index)?.as_deref())
                    .collect(),
                out_positions: out,
                released_positions: (0..contract.parameters.len())
                    .filter(|position| fresh_object::releases(&contract.parameters, *position))
                    .collect(),
                confined_positions: contract.confined_writes.iter().copied().collect(),
                borrowed_positions: contract
                    .parameters
                    .iter()
                    .enumerate()
                    .filter_map(|(index, mode)| {
                        matches!(mode, ResourceParameterMode::Borrowed).then_some(index)
                    })
                    .collect(),
                borrowed_places: contract
                    .parameters
                    .iter()
                    .enumerate()
                    .filter_map(|(index, mode)| {
                        matches!(mode, ResourceParameterMode::Borrowed)
                            .then(|| arguments.get(index)?.as_deref().map(|place| (index, place)))
                            .flatten()
                    })
                    .collect(),
            });
            for call in nested {
                let mut nested_applied = Applied::borrowed(&call.function);
                nested_applied.confined_positions =
                    call.contract.confined_writes.iter().copied().collect();
                found.push(nested_applied);
            }
        }
        LegacyInstruction::ElementStore {
            call: Some(call), ..
        } => collect(call, found),
        LegacyInstruction::ElementRelease { callee, .. } => {
            found.push(Applied::borrowed(callee));
        }
        LegacyInstruction::SubObjectStore {
            value: crate::legacy_c::sub_object_store::StoredValue::Call(call),
            ..
        } => collect(call, found),
        LegacyInstruction::SelfInitCall { function, .. }
        | LegacyInstruction::TrackedSelfInit { function, .. } => {
            found.push(Applied::borrowed(function));
        }
        _ => {}
    }
}

/// Whether a validated `Borrowed`-only same-unit function's own body makes no
/// writes outside its confined handles (and locals derived from confined
/// handles), so its `Borrowed` parameters can safely carry `confined_writes`.
pub(crate) fn body_is_confined(function: &str, cfg: &crate::legacy_c::LegacyCfg) -> bool {
    let sentinel = BTreeSet::from(["__qcore_confined_probe__"]);
    let Some(frame) = frame(
        function,
        &sentinel,
        cfg.nodes.iter().map(|node| (node.line, &node.instruction)),
    ) else {
        return false;
    };
    if matches!(frame, Frame::Unread) {
        return false;
    }
    // Collect local names written ONLY by `derived_outs` of calls whose base
    // parameter is marked `confined_writes` (e.g. `native` from
    // `wasm_runtime_module_malloc(fw->module_inst, ..., (void **)&native)`).
    let mut derived_from_confined = BTreeSet::<String>::new();
    for node in &cfg.nodes {
        if let LegacyInstruction::ContractCall {
            contract,
            retention: Some(retained),
            ..
        } = &node.instruction
        {
            for slot in &retained.slots {
                if let crate::legacy_c::slot_move_route::SlotOperand::Out {
                    actual: crate::legacy_c::slot_move_route::SlotActual::Local(slot_name),
                    ..
                } = slot
                    && !contract.confined_writes.is_empty()
                {
                    derived_from_confined.insert(slot_name.clone());
                }
            }
        }
    }
    let derived_refs: BTreeSet<&str> = derived_from_confined.iter().map(String::as_str).collect();
    for node in &cfg.nodes {
        if frame.direct_global_writes(node.line) {
            return false;
        }
        match &node.instruction {
            LegacyInstruction::Unknown { .. }
            | LegacyInstruction::AggregateStore { .. }
            | LegacyInstruction::ElementStore { .. }
            | LegacyInstruction::ScalarMemberStore { .. } => return false,
            LegacyInstruction::IndirectScalarAccess { bases, frame, .. }
                if crate::legacy_c::RefusedWrites::through_pointer(frame).is_some() =>
            {
                if bases.is_empty() || !bases.iter().all(|b| derived_from_confined.contains(b)) {
                    return false;
                }
            }
            LegacyInstruction::ContractCall { .. }
                if frame.writes(node.line, &node.instruction, &derived_refs) =>
            {
                return false;
            }
            _ => {}
        }
    }
    true
}

/// The frame of `function`'s analysis whose sanctioned out slots are
/// `sanctioned`: `None` when it sanctions none (nothing to poison).
/// `instructions` are the analysis's own, read for rule 11r(9)'s fresh
/// constructors.
pub(crate) fn frame<'a>(
    function: &str,
    sanctioned: &BTreeSet<&str>,
    nodes: impl Iterator<Item = (usize, &'a LegacyInstruction)>,
) -> Option<Frame> {
    if sanctioned.is_empty() {
        return None;
    }
    let collected: Vec<(usize, &'a LegacyInstruction)> = nodes.collect();
    let mut modeled_lines: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for &(line, instruction) in &collected {
        for applied in call_bearing(instruction) {
            let logical = applied
                .callee
                .strip_prefix(crate::retained_by::RETAINED_PREFIX)
                .unwrap_or(applied.callee);
            modeled_lines
                .entry(logical.to_owned())
                .or_default()
                .insert(line);
        }
    }
    let constructors = fresh_object::fresh_constructors(collected.iter().map(|(_, i)| *i));
    let cfg_lines: BTreeSet<usize> = collected.iter().map(|(line, _)| *line).collect();
    Some(
        crate::typed_access_path::with_indirect_call_unit(|unit| {
            let ast = unit.function(function)?;
            let mut automatic = BTreeMap::new();
            let mut local_arrays = BTreeSet::new();
            walk(ast, &mut |node| {
                if matches!(node["kind"].as_str(), Some("VarDecl" | "ParmVarDecl"))
                    && let Some(id) = node["id"].as_str()
                {
                    let local = node["kind"].as_str() == Some("ParmVarDecl")
                        || !matches!(node["storageClass"].as_str(), Some("static" | "extern"));
                    automatic.insert(id.to_owned(), local && pointer_free(node));
                    if node["kind"].as_str() == Some("VarDecl")
                        && local
                        && let Some(name) = node["name"].as_str()
                        && crate::typed_access_path::qual(node)
                            .is_some_and(|ty| ty.contains('[') && ty.contains(']'))
                    {
                        local_arrays.insert(name.to_owned());
                    }
                }
            });
            let clean = fresh_object::clean_locals(ast, &automatic, &constructors);
            let mut reach = global_reach::Reader::new(unit);
            let mut calls = Vec::new();
            let line = |node: &Value| unit.node_line(node);
            let direct_global =
                direct_global_store::DirectGlobalFrame::collect(ast, &line, &cfg_lines);
            statements(ast, None, &line, &mut |node, statement| {
                if node["kind"].as_str() != Some("CallExpr") {
                    return;
                }
                let arguments = node["inner"]
                    .as_array()
                    .map_or(&[][..], |inner| inner.get(1..).unwrap_or(&[]));
                let reaching = arguments
                    .iter()
                    .enumerate()
                    .filter(|(_, argument)| may_reach(argument, &automatic, unit.aggregates()))
                    .map(|(index, _)| index)
                    .collect::<BTreeSet<_>>();
                let fresh = reaching
                    .iter()
                    .copied()
                    .filter(|index| fresh_object::clean_actual(&arguments[*index], &clean))
                    .collect::<BTreeSet<_>>();
                let slot_derefs = reaching
                    .iter()
                    .copied()
                    .filter_map(|index| {
                        slot_deref_name(&arguments[index]).map(|slot| (index, slot))
                    })
                    .collect::<BTreeMap<_, _>>();
                let Some(first) = statement.or_else(|| line(node)) else {
                    calls.push(None);
                    return;
                };
                let mut last = first;
                walk(node, &mut |inner| {
                    if let Some(at) = line(inner) {
                        last = last.max(at);
                    }
                });
                calls.push(Some(Call {
                    lines: (first.min(last), last),
                    callee: callee(node).map(str::to_owned),
                    reaching,
                    fresh,
                    slot_derefs,
                    callees: reach.call_callees(node),
                }));
            });
            // A call whose lines the AST does not give is no exclusion.
            calls
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .map(|calls| (calls, local_arrays, direct_global))
        })
        .flatten()
        .map_or(Frame::Unread, |(calls, local_arrays, direct_global)| {
            Frame::Read {
                calls,
                modeled_lines,
                local_arrays,
                direct_global,
            }
        }),
    )
}

/// The directly named callee of a call (`f(…)`, `(f)(…)`).
fn callee(call: &Value) -> Option<&str> {
    let mut node = call["inner"].get(0)?;
    while matches!(
        node["kind"].as_str(),
        Some("ImplicitCastExpr" | "ParenExpr")
    ) {
        node = node["inner"].get(0)?;
    }
    (node["kind"].as_str()? == "DeclRefExpr"
        && node["referencedDecl"]["kind"].as_str()? == "FunctionDecl")
        .then(|| node["referencedDecl"]["name"].as_str())
        .flatten()
}

/// If `argument` is `*X` (through implicit/explicit casts and parens) where `X`
/// is a variable, return `"*X"`.
fn slot_deref_name(argument: &Value) -> Option<String> {
    let mut node = argument;
    while matches!(
        node["kind"].as_str(),
        Some("ImplicitCastExpr" | "ParenExpr" | "CStyleCastExpr")
    ) {
        node = node["inner"].get(0)?;
    }
    if node["kind"].as_str() != Some("UnaryOperator") || node["opcode"].as_str() != Some("*") {
        return None;
    }
    let mut target = node["inner"].get(0)?;
    while matches!(
        target["kind"].as_str(),
        Some("ImplicitCastExpr" | "ParenExpr")
    ) {
        target = target["inner"].get(0)?;
    }
    if target["kind"].as_str() != Some("DeclRefExpr") {
        return None;
    }
    let name = target["referencedDecl"]["name"].as_str()?;
    Some(format!("*{name}"))
}

/// Whether `argument` may designate caller memory (the module's list,
/// read positively; everything unread reaches).
fn may_reach(
    argument: &Value,
    automatic: &BTreeMap<String, bool>,
    aggregates: &crate::aggregate_value::AggregateFacts,
) -> bool {
    let Some(text) = crate::typed_access_path::qual(argument) else {
        return true;
    };
    if !is_pointer(text) {
        return is_record(text);
    }
    if text.contains("(*)(") || argument_const_pointee_pointer_free(argument, text, aggregates) {
        return false;
    }
    let mut node = argument;
    loop {
        match node["kind"].as_str() {
            Some("ImplicitCastExpr" | "CStyleCastExpr")
                if node["castKind"].as_str() == Some("NullToPointer") =>
            {
                return false;
            }
            Some("ImplicitCastExpr")
                if node["castKind"].as_str() == Some("ArrayToPointerDecay") =>
            {
                let Some(array) = node["inner"].get(0) else {
                    return true;
                };
                let array = unparenthesised(array);
                if array["kind"].as_str() == Some("StringLiteral") {
                    return false;
                }
                return !frame_object(array, automatic);
            }
            Some("ParenExpr" | "ImplicitCastExpr" | "CStyleCastExpr") => {
                let Some(inner) = node["inner"].get(0) else {
                    return true;
                };
                node = inner;
            }
            Some("UnaryOperator") if node["opcode"].as_str() == Some("&") => {
                return node["inner"]
                    .get(0)
                    .is_none_or(|object| !frame_object(object, automatic));
            }
            _ => return true,
        }
    }
}

fn unparenthesised(mut node: &Value) -> &Value {
    while node["kind"].as_str() == Some("ParenExpr") {
        match node["inner"].get(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// Whether the lvalue `object` designates (part of) an automatic local or a
/// formal's own variable whose declared type holds no pointer: `NAME`,
/// `NAME.f`, `NAME[i]` with `NAME` an array.
fn frame_object(object: &Value, automatic: &BTreeMap<String, bool>) -> bool {
    let object = unparenthesised(object);
    match object["kind"].as_str() {
        Some("DeclRefExpr") => object["referencedDecl"]["id"]
            .as_str()
            .and_then(|id| automatic.get(id))
            .copied()
            .unwrap_or(false),
        Some("MemberExpr") => {
            object["isArrow"].as_bool() == Some(false)
                && object["inner"]
                    .get(0)
                    .is_some_and(|base| frame_object(base, automatic))
        }
        Some("ArraySubscriptExpr") => object["inner"].get(0).is_some_and(|base| {
            let base = unparenthesised(base);
            base["kind"].as_str() == Some("ImplicitCastExpr")
                && base["castKind"].as_str() == Some("ArrayToPointerDecay")
                && base["inner"]
                    .get(0)
                    .is_some_and(|array| frame_object(array, automatic))
        }),
        _ => false,
    }
}

/// A declaration whose type (Clang's desugared spelling) holds no pointer:
/// no `*`, no record or union, no function type, no `volatile`/`_Atomic`.
fn pointer_free(declaration: &Value) -> bool {
    crate::typed_access_path::qual(declaration).is_some_and(|text| {
        !text.contains('*')
            && !text.contains('(')
            && !is_record(text)
            && !text.contains("volatile")
            && !text.contains("_Atomic")
    })
}

fn is_record(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|word| matches!(word, "struct" | "union"))
}

const QUALIFIERS: [&str; 4] = ["const", "volatile", "restrict", "__restrict"];

/// `text` with its top-level qualifiers removed (`char *const` -> `char *`).
fn unqualified(text: &str) -> &str {
    let mut text = text.trim();
    loop {
        let before = text;
        for qualifier in QUALIFIERS {
            if let Some(rest) = text.strip_suffix(qualifier)
                && rest.ends_with([' ', '*'])
            {
                text = rest.trim_end();
            }
        }
        if text == before {
            return text;
        }
    }
}

fn is_pointer(text: &str) -> bool {
    unqualified(text).ends_with('*') || text.contains("(*)")
}

/// Whether `argument` is a pointer whose pointee Clang types `const` at the
/// parameter position **and** whose pointee type is provably pointer-free
/// (Card **OUT-SLOT-CONST-POINTEE-DEEP-REACH**, rule 11r(8)):
///
/// * If the parameter position's pointee type is a `const`-qualified scalar,
///   enumeration, or complete pointer-free record/union, excluded (`true`).
/// * If the parameter position's pointee type is `const void` (e.g., `memcpy`'s
///   `const void *s`), excluded **only** when `argument` is an implicit
///   `BitCast` from a pointer whose own pointee type is provably pointer-free
///   (e.g., `const char *` or `size_t *`). Passing `const void *`, `void *`,
///   a pointer to a pointer-bearing or incomplete record, a pointer-to-pointer,
///   or an explicit cast `(const void *)...` all fail closed (`false`).
/// * Any other `const` pointee (`char *const *`, `const struct holder *`,
///   `const struct opaque *`, `const volatile int *`, `const _Atomic int *`,
///   `const T (*)[N]`) fails closed (`false`).
fn argument_const_pointee_pointer_free(
    argument: &Value,
    text: &str,
    aggregates: &crate::aggregate_value::AggregateFacts,
) -> bool {
    if pointee_const_pointer_free(text, aggregates) {
        return true;
    }
    if !is_const_void_pointer(text) {
        return false;
    }
    let node = unparenthesised(argument);
    if node["kind"].as_str() != Some("ImplicitCastExpr")
        || node["castKind"].as_str() != Some("BitCast")
    {
        return false;
    }
    let Some(source) = node["inner"].get(0) else {
        return false;
    };
    let Some(source_text) = crate::typed_access_path::qual(source) else {
        return false;
    };
    pointee_pointer_free(source_text, aggregates)
}

/// Whether `text` is a pointer to `const void` (with optional top-level
/// qualifiers, never `volatile` or `_Atomic`, never `const void **`).
fn is_const_void_pointer(text: &str) -> bool {
    let Some(inner) = unqualified(text).strip_suffix('*') else {
        return false;
    };
    let words: Vec<&str> = inner.split_whitespace().collect();
    words.contains(&"void")
        && words.contains(&"const")
        && words
            .iter()
            .all(|w| matches!(*w, "const" | "void" | "restrict" | "__restrict"))
}

/// Whether the object a pointer of type `text` designates is provably
/// pointer-free (without requiring `const` on the pointee).
fn pointee_pointer_free(text: &str, aggregates: &crate::aggregate_value::AggregateFacts) -> bool {
    let Some(inner) = unqualified(text).strip_suffix('*') else {
        return false;
    };
    let inner = inner.trim_end();
    if inner.contains('*') || inner.contains('(') || inner.contains('[') {
        return false;
    }
    aggregates.is_pointer_free_type_spelling(inner)
}

/// Whether the object a pointer of type `text` designates is `const` AND
/// provably pointer-free (Card **OUT-SLOT-CONST-POINTEE-DEEP-REACH**, rule
/// 11r(8)): a scalar, an enumeration, or a complete record/union whose fields
/// are transitively pointer-free. Fails closed on `const void *`, pointers to
/// pointers (`char *const *`, `const char **`), pointers to arrays (`T (*)[N]`),
/// incomplete/opaque records, records holding pointer members, `volatile`/
/// `_Atomic`, and any unread type.
fn pointee_const_pointer_free(
    text: &str,
    aggregates: &crate::aggregate_value::AggregateFacts,
) -> bool {
    let Some(inner) = unqualified(text).strip_suffix('*') else {
        return false;
    };
    let inner = inner.trim_end();
    if inner.contains('*') || inner.contains('(') || inner.contains('[') {
        return false;
    }
    inner.split_whitespace().any(|word| word == "const")
        && aggregates.is_pointer_free_type_spelling(inner)
}

fn walk<'a>(node: &'a Value, visit: &mut impl FnMut(&'a Value)) {
    visit(node);
    if let Some(children) = node["inner"].as_array() {
        for child in children {
            walk(child, visit);
        }
    }
}

/// Visit every node with the first line of the statement holding it: a
/// compound statement's child starts a statement; everything else inherits.
fn statements<'a>(
    node: &'a Value,
    statement: Option<usize>,
    line: &dyn Fn(&Value) -> Option<usize>,
    visit: &mut dyn FnMut(&'a Value, Option<usize>),
) {
    visit(node, statement);
    let compound = node["kind"].as_str() == Some("CompoundStmt");
    if let Some(children) = node["inner"].as_array() {
        for child in children {
            let inner = if compound { line(child) } else { statement };
            statements(child, inner, line, visit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualifier_readings() {
        let empty = crate::aggregate_value::AggregateFacts::default();
        assert!(is_pointer("const void **"));
        assert!(!pointee_const_pointer_free("const void **", &empty));
        // Card OUT-SLOT-CONST-POINTEE-DEEP-REACH: `const void *` erases the
        // pointee type and must fail closed.
        assert!(!pointee_const_pointer_free("const void *", &empty));
        assert!(!pointee_const_pointer_free("void *", &empty));
        assert!(is_pointer("char *const"));
        assert!(!pointee_const_pointer_free("char *const", &empty));
        assert!(pointee_const_pointer_free("const char *const", &empty));
        assert!(pointee_const_pointer_free("const char *", &empty));
        assert!(pointee_const_pointer_free("const int *", &empty));
        assert!(pointee_const_pointer_free("int const *", &empty));
        assert!(pointee_const_pointer_free("const unsigned int *", &empty));
        // A `const` pointer-to-pointer still lets the callee load a mutable
        // pointer and write through it: must fail closed.
        assert!(!pointee_const_pointer_free("char *const *", &empty));
        assert!(!pointee_const_pointer_free("const char *const *", &empty));
        // Incomplete/unread record and `volatile`/`_Atomic` fail closed.
        assert!(!pointee_const_pointer_free("const struct opaque *", &empty));
        assert!(!pointee_const_pointer_free("const volatile int *", &empty));
        assert!(!pointee_const_pointer_free("const _Atomic int *", &empty));
        assert!(!is_pointer("unsigned long"));
        assert!(is_pointer("void (*)(int)"));
        assert!(is_record("struct x_chunk"));
        assert!(!is_record("unsigned long"));
    }
}
