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

//! Card **R130-CFL-ARENA-EXT** (gateway rule 111, contract spec §C04.3.7):
//! the route-G reading of a `resource_return_owned_unless(p, n)` result
//! ([`qcore_schemas::owned_unless`]).
//!
//! The whole semantics of the mode is in this module; the rest of the
//! gateway calls it at named hook points and reads nothing of the mode
//! itself.
//!
//! # The two arms
//!
//! A call `D = F(…, A, …)` (or `return F(…);`) whose callee carries an
//! owned-unless declaration with selecting parameter `p` (actual `A`) has two
//! arms, chosen by `A`'s nullness at the call:
//!
//! * the **heap arm** (`A` is NULL): `D` holds a fresh object the caller owns
//!   (`Owned { n }`), released by the callee family's ordinary destructor;
//! * the **arena arm** (`A` is non-NULL): `D` holds a fresh block the arena
//!   `A` designates keeps. The caller owes nothing for it; a release through
//!   the same destructor returns the block to the arena (CFL:
//!   `cfl_arena_free_variant`) and is never accused; the block dies with the
//!   arena (`cfl_arena_destroy`).
//!
//! # The reading
//!
//! The call is lowered under its heap reading (the declaration's contract,
//! `Owned { n }`, installed under [`MINTED_PREFIX`] and renamed back), so it
//! produces one fresh site `S` exactly as an owned result does. Then
//! [`after_call`] reads `A`'s binding *before* the call:
//!
//! * **definitely NULL** (a name bound to the null constant, a refuted test):
//!   the heap arm alone. Nothing is recorded; `S` is an ordinary owned site.
//!   A null pointer constant spelled at the selecting position decides it
//!   earlier: the call keeps its minted name ([`MINTED_PREFIX`]), so it is an
//!   ordinary owned call and never reaches [`after_call`].
//! * otherwise `S` is recorded as an [`Arm`] whose `heap` flag says whether the
//!   heap arm may also hold (`A` may be NULL or is untracked) and whose base is
//!   `A`'s identities (or unknown).
//!
//! On a recorded site the ordinary transitions apply unchanged, because each
//! is sound on both arms: a release once (the heap arm discharges, the arena
//! arm returns the block), a hand-off to a parent (`cfl_kvlist_insert`'s and
//! `cfl_array_append`'s `eq 0` consumption: the parent owns it on the heap arm
//! and is the same arena's on the arena arm), a return (an escape). What the
//! arena arm changes is what may be *accused*:
//!
//! 1. **Leaks.** A recorded site live at an exit is no leak on the arena arm.
//!    With the arena arm decided (`heap == false`) it is exempt from the leak
//!    report ([`leak_exempt`]); with both arms possible the leak report stands
//!    and is published as a refusal (rule 3).
//! 2. **The arena's end.** When `A`'s identity leaves this body's custody (a
//!    release, an escape, a hand-off) while `S` is live, the arena arm's block
//!    is dead. With the arena arm decided, `S` becomes released (a later use
//!    or release is the ordinary use-after-release, refused by rule 3); with
//!    the heap arm possible, or `A` untracked and any tracked identity of this
//!    body leaving its custody, the call is refused ([`after_node`]).
//! 3. **No accusation rests on an undecided arm.** Every accusation whose
//!    acquisition is a recorded site (a leak, a double release, a release after
//!    escape, a custody conflict, an invalid release, a use after release or
//!    close, a kind mismatch) is published as a refusal naming the callee
//!    ([`settle_diagnostics`]): on the arena arm a second release corrupts the
//!    arena's free list rather than the C heap, and a use after a container's
//!    destroy reads arena memory still mapped, so neither is the validated
//!    violation `Unsafe` requires.
//! 4. **No summary.** An exit returning a recorded site, or delivering one
//!    through an out slot, is observed as ambiguous ([`observe_returned`],
//!    [`observe_out_slot`]): an `Owned` summary would accuse a wrapper's callers
//!    on the arena arm.
//!
//! # As an implementation of an allocator interface
//!
//! The two arms are two implementations of one allocator interface, selected
//! by the allocator argument: `heap` (fresh caller-owned object, released by
//! the destructor) and `arena(A)` (a block `A` keeps, recycled by the
//! destructor, invalidated by `A`'s end). [`Arm`] is that selection's
//! abstract value (which implementations may be in force, and the allocator's
//! identity); a declared interface binding could construct it in place of
//! [`after_call`]'s reading of the argument without changing any other hook.
//!
//! The Lean model is `QCore.OwnedUnlessResult`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::ResourceContracts;

use super::probe_state::ParserProbeState;
use super::transfer::{AbstractPointer, AbstractState, OutSlotValue, ReturnedValue};
use super::{
    CONTAINED, LIVE, LegacyCfg, LegacyDiagnostic, LegacyDiagnosticKind, LegacyInstruction, Parser,
    RELEASED, Statement, Token, call_argument_spans, is_null_constant, matching,
};

/// The prefix the heap reading of an owned-unless declaration is installed
/// under, read only by this module's direct-call route.
pub(crate) const MINTED_PREFIX: &str = "qcore_owned_unless_heap__";

/// What may be in force for one recorded site: the selection of an allocator
/// implementation the call made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Arm {
    /// The callee, for the published refusals.
    pub(crate) callee: String,
    /// Whether the heap arm may hold (the selecting actual may be NULL, or is
    /// untracked). The arena arm always may: a site whose arena arm is
    /// refuted is never recorded.
    pub(crate) heap: bool,
    /// The identities the selecting actual may designate (the arena).
    pub(crate) base: BTreeSet<usize>,
    /// Whether the selecting actual's binding is unknown or absent.
    pub(crate) base_unknown: bool,
}

/// The parser's environment with the heap reading of every owned-unless
/// declaration the stream names installed under its minted name, or `None`
/// when there is none.
pub(super) fn minted_environment(
    tokens: &[Token],
    contracts: &ResourceContracts,
) -> Option<ResourceContracts> {
    let mut seen = BTreeSet::new();
    let mut minted = Vec::new();
    for token in tokens {
        if !token
            .text
            .bytes()
            .next()
            .is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic())
            || !seen.insert(token.text.as_str())
        {
            continue;
        }
        if let Some(declaration) = contracts.owned_unless(&token.text)
            && let Some(heap) = declaration.heap_reading()
        {
            minted.push((format!("{MINTED_PREFIX}{}", token.text), heap.clone()));
        }
    }
    if minted.is_empty() {
        return None;
    }
    let mut environment = contracts.clone();
    for (name, heap) in minted {
        environment.insert_contract(name, heap);
    }
    Some(environment)
}

/// Record on `cfg` the owned-unless callees its direct calls were lowered
/// under, with their selecting positions.
pub(super) fn settle(cfg: &mut LegacyCfg, contracts: &ResourceContracts) {
    if !cfg
        .nodes
        .iter()
        .any(|node| matches!(node.instruction, LegacyInstruction::ContractCall { .. }))
    {
        return;
    }
    let declarations = contracts.owned_unless_declarations();
    if declarations.is_empty() {
        return;
    }
    for node in &cfg.nodes {
        if let LegacyInstruction::ContractCall { function, .. } = &node.instruction
            && let Some(declaration) = declarations.get(function)
        {
            cfg.owned_unless
                .insert(function.clone(), declaration.parameter);
        }
    }
}

impl Parser<'_> {
    /// Rule 111's direct-call route at a statement: `F(…);` or `D = F(…);`
    /// refused as a call to an undeclared function, where `F` carries an
    /// owned-unless declaration, classified again under its heap reading.
    pub(super) fn owned_unless_call(
        &mut self,
        tokens: &[Token],
        line: usize,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !matches!(instruction, LegacyInstruction::Unknown { .. }) {
            return None;
        }
        // `F ( … )`, or `DESTINATION = F ( … )` where the destination is
        // whatever the classifier reads before the first `=` (a name, a
        // place, or a declaration `T * v`).
        let callee_at = match texts.as_slice() {
            [_, "(", .., ")"] => 0,
            _ => texts.iter().position(|text| *text == "=")? + 1,
        };
        if texts.get(callee_at + 1) != Some(&"(") || texts.last() != Some(&")") {
            return None;
        }
        self.contracts.owned_unless(texts[callee_at])?;
        let saved = self.probe_state();
        self.owned_unless_reclassified(tokens, callee_at, instruction, &saved)
            .map(|instruction| Statement::Instruction(instruction, line))
    }

    /// `tokens` (a whole-statement call whose callee is at `callee_at`,
    /// ending at the call's closing parenthesis) classified under the callee's
    /// heap reading, when `instruction` (the ordinary classification) refused
    /// it and the callee carries an owned-unless declaration. The parser is
    /// first handed back `restore`; a declined reclassification hands it back
    /// again. The answer is the call node, renamed to the callee.
    pub(super) fn owned_unless_reclassified(
        &mut self,
        tokens: &[Token],
        callee_at: usize,
        instruction: &LegacyInstruction,
        restore: &ParserProbeState,
    ) -> Option<LegacyInstruction> {
        if !matches!(instruction, LegacyInstruction::Unknown { .. }) {
            return None;
        }
        let callee = tokens.get(callee_at)?.text.clone();
        if tokens.get(callee_at + 1)?.text != "(" {
            return None;
        }
        let parameter = self.contracts.owned_unless(&callee)?.parameter;
        if matching(tokens, callee_at + 1, "(", ")")? != tokens.len() - 1 {
            return None;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        // A null pointer constant at the selecting position decides the heap
        // arm here: the call keeps its minted name, so it is an ordinary call
        // under the heap reading and the transfer records nothing.
        let (start, end) = *call_argument_spans(&texts, callee_at)?.get(parameter)?;
        let heap_decided = is_null_constant(&texts[start..end]);
        let minted = format!("{MINTED_PREFIX}{callee}");
        let mut synthetic = tokens.to_vec();
        synthetic[callee_at].text.clone_from(&minted);
        self.restore_probe_state(restore);
        let mut classified = self.classify_simple(&synthetic);
        match &mut classified {
            LegacyInstruction::ContractCall { function, .. } if *function == minted => {
                if !heap_decided {
                    function.clone_from(&callee);
                }
                Some(classified)
            }
            _ => {
                self.restore_probe_state(restore);
                None
            }
        }
    }
}

/// After a call to the owned-unless callee `called` (selecting position
/// `parameter`), applied under its heap reading: record its produced site's
/// arms from `selecting`, the selecting actual's binding before the call
/// (`None`: unbound). A refused call (no site produced) records nothing.
pub(super) fn after_call(
    state: &mut AbstractState,
    called: &str,
    selecting: Option<&AbstractPointer>,
    produced_sites: &[usize],
) {
    let Some(&site) = produced_sites.first() else {
        return;
    };
    if !state.resources.contains_key(&site) {
        return;
    }
    let (heap, base, base_unknown) = match selecting {
        // A definitely-null actual: the heap arm alone, an ordinary owned site.
        Some(pointer) if pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null => {
            // A record the site already carries (an earlier iterate) keeps
            // the heap arm in force with it.
            if let Some(arm) = state.owned_unless.get_mut(&site) {
                arm.heap = true;
            }
            return;
        }
        Some(pointer) => (
            pointer.unknown || pointer.may_be_null || pointer.targets.is_empty(),
            pointer.targets.clone(),
            pointer.unknown || pointer.targets.is_empty() || !pointer.derivation.is_identity(),
        ),
        None => (true, BTreeSet::new(), true),
    };
    state.owned_unless.insert(
        site,
        Arm {
            callee: called.to_owned(),
            heap,
            base,
            base_unknown,
        },
    );
}

/// Join two paths' records: a site recorded on either path keeps its record,
/// the arms and bases joined by union.
pub(super) fn join(mine: &mut BTreeMap<usize, Arm>, incoming: &BTreeMap<usize, Arm>) {
    for (site, arm) in incoming {
        match mine.get_mut(site) {
            Some(current) => {
                current.heap |= arm.heap;
                current.base.extend(arm.base.iter().copied());
                current.base_unknown |= arm.base_unknown;
            }
            None => {
                mine.insert(*site, arm.clone());
            }
        }
    }
}

/// Move every mention of `from` to `into` (card CG04-LOOP-SITE-GENERATIONS'
/// renaming): the record of a renamed site, and a base naming it.
pub(super) fn rename(state: &mut AbstractState, from: usize, into: usize) {
    if let Some(arm) = state.owned_unless.remove(&from) {
        join(&mut state.owned_unless, &BTreeMap::from([(into, arm)]));
    }
    for arm in state.owned_unless.values_mut() {
        if arm.base.remove(&from) {
            arm.base.insert(into);
        }
    }
}

/// Whether `site` is a recorded site whose arena arm is decided: live at an
/// exit, it owes nothing.
pub(super) fn leak_exempt(state: &AbstractState, site: usize) -> bool {
    state.owned_unless.get(&site).is_some_and(|arm| !arm.heap)
}

/// The statuses to compare after a node, when some recorded site is live.
pub(super) fn watch(state: &AbstractState) -> Option<BTreeMap<usize, u8>> {
    state
        .owned_unless
        .keys()
        .any(|site| live(state, *site))
        .then(|| state.resources.clone())
}

fn live(state: &AbstractState, site: usize) -> bool {
    state
        .resources
        .get(&site)
        .is_some_and(|status| status & LIVE != 0)
}

/// After a node: the arena's end (rule 111 (2)). `before` is [`watch`]'s
/// answer on the node's incoming state.
pub(super) fn after_node(
    function: &str,
    line: usize,
    before: Option<BTreeMap<usize, u8>>,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let Some(before) = before else {
        return;
    };
    let left = before
        .iter()
        .filter(|(site, status)| {
            **status & LIVE != 0 && !state.owned_unless.contains_key(site) && !live(state, **site)
        })
        .map(|(site, _)| *site)
        .collect::<BTreeSet<_>>();
    if left.is_empty() {
        return;
    }
    let mut ended = Vec::new();
    let mut refused = Vec::new();
    for (site, arm) in &state.owned_unless {
        if before.get(site).is_none_or(|status| status & LIVE == 0) || !live(state, *site) {
            continue;
        }
        if arm.base_unknown || arm.base.iter().any(|base| left.contains(base)) {
            if arm.heap || arm.base_unknown {
                refused.push(arm.callee.clone());
            } else {
                ended.push(*site);
            }
        }
    }
    for site in ended {
        let status = state.resources.get(&site).copied().unwrap_or(0);
        state
            .resources
            .insert(site, (status & !(LIVE | CONTAINED)) | RELEASED);
    }
    for callee in refused {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: arena_left_refused(&callee),
            },
        });
        state.unmodeled = true;
    }
}

/// The refusal of an arena's end while a block it may keep is live.
pub(crate) fn arena_left_refused(callee: &str) -> String {
    format!(
        "an identity that may be the arena of `{callee}`'s live result left this body's \
         custody while that result's arm is not decided"
    )
}

/// The refusal an accusation on a recorded site is published as.
pub(crate) fn accusation_refused(callee: &str, accusation: &str) -> String {
    format!(
        "{accusation} on the result of `{callee}`, which an arena may keep \
         (resource_return_owned_unless): not accused on an undecided arm"
    )
}

/// An exit's returned value, with a recorded site read as ambiguous.
pub(super) fn observe_returned(state: &AbstractState, returned: ReturnedValue) -> ReturnedValue {
    match returned {
        ReturnedValue::Site { site, .. } | ReturnedValue::Derived { site, .. }
            if state.owned_unless.contains_key(&site) =>
        {
            ReturnedValue::Ambiguous
        }
        other => other,
    }
}

/// An exit's out-slot value, with a recorded site read as ambiguous.
pub(super) fn observe_out_slot(state: &AbstractState, value: OutSlotValue) -> OutSlotValue {
    match value {
        OutSlotValue::Site { site, .. } if state.owned_unless.contains_key(&site) => {
            OutSlotValue::Ambiguous
        }
        OutSlotValue::MutuallyExclusiveSites(ref sites)
            if sites
                .iter()
                .any(|delivered| state.owned_unless.contains_key(&delivered.site)) =>
        {
            OutSlotValue::Ambiguous
        }
        other => other,
    }
}

/// Rule 111 (3): publish every accusation whose acquisition is a site some
/// settled state records as a refusal naming the callee.
pub(super) fn settle_diagnostics(
    incoming: &[Option<AbstractState>],
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let mut callees = BTreeMap::<usize, String>::new();
    for state in incoming.iter().flatten() {
        for (site, arm) in &state.owned_unless {
            callees
                .entry(super::transfer::acquisition_line(acquisition_lines, *site))
                .or_insert_with(|| arm.callee.clone());
        }
    }
    if callees.is_empty() {
        return;
    }
    let rewritten = std::mem::take(diagnostics)
        .into_iter()
        .map(|diagnostic| {
            let accusation = match &diagnostic.kind {
                LegacyDiagnosticKind::Leak { acquisition_line } => {
                    Some((*acquisition_line, "a leak"))
                }
                LegacyDiagnosticKind::DoubleRelease { acquisition_line } => {
                    Some((*acquisition_line, "a double release"))
                }
                LegacyDiagnosticKind::ReleaseAfterEscape { acquisition_line } => {
                    Some((*acquisition_line, "a release after escape"))
                }
                LegacyDiagnosticKind::CustodyConflict { acquisition_line } => {
                    Some((*acquisition_line, "a custody conflict"))
                }
                LegacyDiagnosticKind::InvalidRelease {
                    acquisition_line, ..
                } => Some((*acquisition_line, "an invalid release")),
                LegacyDiagnosticKind::UseAfterRelease {
                    acquisition_line, ..
                } => Some((*acquisition_line, "a use after release")),
                LegacyDiagnosticKind::KindMismatchedRelease {
                    acquisition_line, ..
                } => Some((*acquisition_line, "a kind-mismatched release")),
                LegacyDiagnosticKind::UseAfterClose {
                    acquisition_line, ..
                } => Some((*acquisition_line, "a use after close")),
                _ => None,
            };
            match accusation.and_then(|(at, what)| callees.get(&at).map(|callee| (callee, what))) {
                Some((callee, what)) => LegacyDiagnostic {
                    function: diagnostic.function,
                    line: diagnostic.line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: accusation_refused(callee, what),
                    },
                },
                None => diagnostic,
            }
        })
        .collect();
    *diagnostics = rewritten;
}

#[cfg(test)]
#[path = "../tests/unit/owned_unless.rs"]
mod tests;
