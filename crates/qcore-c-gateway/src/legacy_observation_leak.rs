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

//! Card **CB-5** and **CUSTODY-BREAKAGE-ERRNO-WRITE-SET** (gateway rule 5h,
//! amendments *uncorrelated observations* and *errno write-set*):
//! decides or refuses a leak that rests on two scalar accessor observations
//! disagreeing (`!= K` before acquisition, `== K` after it).
//!
//! # The case
//!
//! Rule 5h's scalar accessor route reads `*F() == K` / `*F() != K` (in this
//! corpus, `errno`: `(*__errno_location ()) == 34`) as a decision that keeps
//! both successors and refines neither. Two observations of the same object
//! are therefore explored independently: the projection never assumes they
//! agree. That is sound for `Safe` (no path is removed), but it means a leak
//! can be reported on a path that takes `*F() != K` before an acquisition and
//! `*F() == K` after it, which C reaches only if something between the two
//! reads stores `K` into `*F()`:
//!
//! ```c
//! errno = 0;
//! n = strtoll(s, &end, 10);
//! v = errno == ERANGE ? NULL : make(n);   /* acquisition on `!= ERANGE` */
//! if (errno == ERANGE) return fail();     /* the reported leak of `v`   */
//! ```
//!
//! # Per-callee `errno` write-set ([`ErrnoWriteSet`])
//!
//! Each intervening call is classified fail-closed against literal `K`
//! (`QCore.ErrnoWriteSet.classifyWriteSet`):
//!
//! - **Absent write-set (default)**: [`NodeEffect::Unproven`]. Neither proves
//!   infeasibility (never `Safe`) nor witnesses a store of `K` (never `Unsafe`),
//!   preserving CB-5's `Unknown` refusal.
//! - **`resource_errno_no_store()`**: [`NodeEffect::Preserves`]. Never stores
//!   into `errno` on any normal return.
//! - **`resource_errno_no_store_on_success()`**: [`NodeEffect::Preserves`]
//!   *only* at the acquiring node of the leaked site itself (where the leaked
//!   resource being live implies success); [`NodeEffect::Unproven`] at every
//!   other call site.
//! - **`resource_errno_may_store(K1, ...)`**: [`NodeEffect::MayStoreK`] when
//!   `K` is listed (opening the observation fact so a genuine leak is kept as
//!   `Unsafe`); [`NodeEffect::Preserves`] when `K` is not listed.
//!
//! # The three-way decision ([`settle_diagnostics`])
//!
//! For a `Leak` reported at line `L` for the acquisition at line `A`:
//!
//! - **[`Decision::Discharge`]**: under some observed pair `(F, K)`, at least
//!   one path reaches `L`, every reaching acquisition enters with `UnequalClean`
//!   or `UnequalUnproven`, and every path to `L` arrives with `Fact::Infeasible`
//!   (all steps between `!= K` and `== K` are `Preserves`). The `Leak` is
//!   removed (`Safe` if no other diagnostic stands).
//! - **[`Decision::Refuse`]**: no pair discharges, and under some pair `(F, K)`,
//!   every reaching acquisition is guarded and every path to `L` arrives with
//!   `Infeasible` or `Refused` (at least one `Unproven` step, no `MayStoreK`
//!   or explicit touch). The `Leak` is replaced by CB-5's `Unsupported` refusal
//!   (`Unknown`).
//! - **[`Decision::Keep`]**: otherwise (unguarded, unreached, an explicit touch
//!   of `F`, or a `MayStoreK` call between the reads). The `Leak` stands
//!   (`Unsafe`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use qcore_schemas::contract::ErrnoWriteSet;

use super::{LegacyCfg, LegacyDiagnostic, LegacyDiagnosticKind, LegacyInstruction, LegacyNodeId};
use crate::scalar_accessor_condition::Observation;

/// Card CB-5's three-fact refusal predicate, mirrored by
/// `QCore.ObservationLeakRefusal.refuses`.
#[cfg(test)]
#[must_use]
pub(crate) fn refuses(reaches: bool, guarded: bool, reobserved: bool) -> bool {
    reaches && guarded && reobserved
}

/// Three-way decision for one leak diagnostic, mirrored by
/// `QCore.ErrnoWriteSet.Decision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    /// Keep the `Leak` diagnostic (`Unsafe`).
    Keep,
    /// Replace the `Leak` diagnostic with CB-5's `Unsupported` refusal (`Unknown`).
    Refuse,
    /// Discharge the `Leak` diagnostic as infeasible (`Safe` if no other diagnostic).
    Discharge,
}

/// The rule's decision over its four path facts, mirrored by
/// `QCore.ErrnoWriteSet.decide`.
#[must_use]
pub(crate) fn decide(
    reaches: bool,
    guarded: bool,
    all_infeasible: bool,
    all_contradicted: bool,
) -> Decision {
    if !reaches || !guarded || !all_contradicted {
        Decision::Keep
    } else if all_infeasible {
        Decision::Discharge
    } else {
        Decision::Refuse
    }
}

const REFUSAL_PREFIX: &str = "leak of the line ";
const REFUSAL_MID: &str = " acquisition rests on two uncorrelated `";
const REFUSAL_SUFFIX: &str = " is in force (rule 5h)";

/// The refusal a rewritten leak carries.
#[must_use]
pub(crate) fn refusal(acquisition_line: usize, callee: &str, literal: &str) -> String {
    format!(
        "{REFUSAL_PREFIX}{acquisition_line}{REFUSAL_MID}*{callee}()` observations \
         (`!= {literal}` before it, `== {literal}` after it): reachable only if a call \
         between them stores {literal}, and no write-set of `*{callee}()`{REFUSAL_SUFFIX}"
    )
}

/// Map the rule 5h observation-leak refusal's embedded preprocessed acquisition
/// line through `site` for human-readable presentation, matching how `Leak` and
/// other diagnostics present their acquisition coordinate. Returns `None` for
/// any description that is not a rule 5h observation-leak refusal.
#[must_use]
pub(crate) fn present_refusal(
    description: &str,
    site: &impl Fn(usize) -> String,
) -> Option<String> {
    let rest = description.strip_prefix(REFUSAL_PREFIX)?;
    let (digits, tail) = rest.split_once(REFUSAL_MID)?;
    if digits.is_empty()
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || !tail.ends_with(REFUSAL_SUFFIX)
    {
        return None;
    }
    let acquisition_line = digits.parse::<usize>().ok()?;
    Some(format!(
        "leak of the acquisition at {} rests on two uncorrelated `{tail}",
        site(acquisition_line)
    ))
}

/// What one CFG node may do to `*F()` with respect to literal `K`, mirrored by
/// `QCore.ErrnoWriteSet.NodeEffect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NodeEffect {
    /// Proven not to store `K` into `*F()`.
    Preserves,
    /// Fail-closed unproven: may or may not store `K`.
    Unproven,
    /// Witnessed to touch `*F()` or declared `may_store` containing `K`.
    MayStoreK,
}

impl NodeEffect {
    /// Join two effects on the same node (`Preserves < Unproven < MayStoreK`).
    const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::MayStoreK, _) | (_, Self::MayStoreK) => Self::MayStoreK,
            (Self::Unproven, _) | (_, Self::Unproven) => Self::Unproven,
            (Self::Preserves, Self::Preserves) => Self::Preserves,
        }
    }
}

/// Fail-closed classification of a declared `errno` write-set, mirrored by
/// `QCore.ErrnoWriteSet.classifyWriteSet`.
fn classify_write_set(
    write_set: Option<&ErrnoWriteSet>,
    is_acquisition_node: bool,
    literal: &str,
) -> NodeEffect {
    match write_set {
        None => NodeEffect::Unproven,
        Some(ErrnoWriteSet::NoStore) => NodeEffect::Preserves,
        Some(ErrnoWriteSet::NoStoreOnSuccess) => {
            if is_acquisition_node {
                NodeEffect::Preserves
            } else {
                NodeEffect::Unproven
            }
        }
        Some(ErrnoWriteSet::MayStore(values)) => {
            if values.contains(literal) {
                NodeEffect::MayStoreK
            } else {
                NodeEffect::Preserves
            }
        }
    }
}

/// The five-state path fact about `*F()` against `K`, mirrored by
/// `QCore.ErrnoWriteSet.Fact`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fact {
    /// Nothing is known about `*F()` against `K`.
    Open,
    /// The last observation was `!= K`, and every step since was `Preserves`.
    UnequalClean,
    /// The last observation was `!= K`, at least one `Unproven` step occurred
    /// since, and no `MayStoreK` step occurred.
    UnequalUnproven,
    /// After [`Fact::UnequalClean`], an `== K` edge was taken: proven infeasible.
    Infeasible,
    /// After [`Fact::UnequalUnproven`], an `== K` edge was taken: CB-5 refusal.
    Refused,
}

/// One edge's transition, mirrored by `QCore.ErrnoWriteSet.step`:
/// `observed` is `Some(true)` on an observation's `== K` edge, `Some(false)`
/// on its `!= K` edge, `None` off any observation of the pair.
fn transition(effect: NodeEffect, observed: Option<bool>, fact: Fact) -> Fact {
    match (fact, effect, observed) {
        (Fact::Infeasible, _, _) => Fact::Infeasible,
        (Fact::Refused, _, _) => Fact::Refused,
        (_, NodeEffect::MayStoreK, _) => Fact::Open,
        (Fact::UnequalClean | Fact::UnequalUnproven, NodeEffect::Unproven, None) => {
            Fact::UnequalUnproven
        }
        (Fact::Open, NodeEffect::Unproven, None) => Fact::Open,
        (Fact::UnequalClean | Fact::UnequalUnproven, NodeEffect::Unproven, Some(true)) => {
            Fact::Refused
        }
        (Fact::Open, NodeEffect::Unproven, Some(true)) => Fact::Open,
        (_, NodeEffect::Unproven, Some(false)) => Fact::UnequalUnproven,
        (Fact::UnequalClean, NodeEffect::Preserves, Some(true)) => Fact::Infeasible,
        (Fact::UnequalUnproven, NodeEffect::Preserves, Some(true)) => Fact::Refused,
        (Fact::Open, NodeEffect::Preserves, Some(true)) => Fact::Open,
        (_, NodeEffect::Preserves, Some(false)) => Fact::UnequalClean,
        (fact, NodeEffect::Preserves, None) => fact,
    }
}

/// Join two pre-acquisition facts in [`Pair::entering`]
/// (`UnequalClean < UnequalUnproven < Open`).
fn join_entering(a: Fact, b: Fact) -> Fact {
    match (a, b) {
        (x, y) if x == y => x,
        (Fact::UnequalClean, Fact::UnequalUnproven)
        | (Fact::UnequalUnproven, Fact::UnequalClean) => Fact::UnequalUnproven,
        _ => Fact::Open,
    }
}

/// One observed pair's view of the CFG.
struct Pair<'a> {
    cfg: &'a LegacyCfg,
    callee: &'a str,
    literal: &'a str,
}

impl Pair<'_> {
    /// The observation at `node` when it is this pair's: `Some(equal_edge)`.
    fn equal_edge(&self, node: LegacyNodeId) -> Option<usize> {
        let observation = self.cfg.scalar_observations.get(&node)?;
        let instruction = &self.cfg.nodes.get(node)?.instruction;
        (observation.callee == self.callee
            && observation.literal == self.literal
            && *instruction == LegacyInstruction::NoOp
            && self.cfg.nodes[node].successors.len() == 2
            && observation.equal_edge < 2)
            .then_some(observation.equal_edge)
    }

    /// Whether `node` is the scalar accessor call immediately feeding one of
    /// `self.callee`'s recorded observations.
    fn is_observation_accessor_read(&self, node: LegacyNodeId) -> bool {
        let successors = &self.cfg.nodes[node].successors;
        successors.len() == 1
            && self
                .cfg
                .scalar_observations
                .get(&successors[0])
                .is_some_and(|observation| observation.callee == self.callee)
    }

    /// What `node` may do to `*F()` with respect to `K`.
    fn node_effect(&self, node: LegacyNodeId, is_acquisition_node: bool) -> NodeEffect {
        match &self.cfg.nodes[node].instruction {
            LegacyInstruction::ContractCall {
                function,
                contract,
                nested,
                ..
            } => {
                let outer = if function == self.callee {
                    if self.is_observation_accessor_read(node) {
                        NodeEffect::Preserves
                    } else {
                        NodeEffect::MayStoreK
                    }
                } else {
                    classify_write_set(
                        contract.errno_write_set.as_ref(),
                        is_acquisition_node,
                        self.literal,
                    )
                };
                nested.iter().fold(outer, |acc, call| {
                    let eff = if call.function == self.callee {
                        NodeEffect::MayStoreK
                    } else {
                        classify_write_set(
                            call.contract.errno_write_set.as_ref(),
                            false,
                            self.literal,
                        )
                    };
                    acc.join(eff)
                })
            }
            LegacyInstruction::NoOp
            | LegacyInstruction::Alias { .. }
            | LegacyInstruction::Clear { .. }
            | LegacyInstruction::Escape { .. }
            | LegacyInstruction::EscapeIfOwned { .. }
            | LegacyInstruction::ExactFormalReturn { .. }
            | LegacyInstruction::DerivedMemberReturn { .. }
            | LegacyInstruction::BranchOnNull { .. }
            | LegacyInstruction::BranchOnValidity { .. }
            | LegacyInstruction::BranchOnResult { .. }
            | LegacyInstruction::BranchOnDistinct { .. }
            | LegacyInstruction::BranchOnElementNull { .. }
            | LegacyInstruction::CountedLoopHeader { .. }
            | LegacyInstruction::CountedLoopStep { .. }
            | LegacyInstruction::CountedLoopEntry { .. }
            | LegacyInstruction::DecrementLoopHeader { .. }
            | LegacyInstruction::ForgetScalar { .. }
            | LegacyInstruction::OpaqueValue { .. }
            | LegacyInstruction::VaArgPointer { .. }
            | LegacyInstruction::PointerStep { .. }
            | LegacyInstruction::ArgumentReads { .. }
            | LegacyInstruction::CellProtocolStep { .. }
            | LegacyInstruction::MoveOut { .. }
            | LegacyInstruction::InteriorMoveOut { .. }
            | LegacyInstruction::AggregateStore { .. }
            | LegacyInstruction::ScalarMemberStore { .. }
            | LegacyInstruction::SubObjectStore { .. }
            | LegacyInstruction::PointerStore { .. } => NodeEffect::Preserves,
            LegacyInstruction::IndirectScalarAccess {
                frame: None | Some(crate::legacy_c::RefusedWrites::MemberWrite),
                ..
            } => NodeEffect::Preserves,
            LegacyInstruction::IndirectScalarAccess { frame: Some(_), .. }
            | LegacyInstruction::Acquire { .. }
            | LegacyInstruction::Release { .. }
            | LegacyInstruction::ElementStore { .. }
            | LegacyInstruction::ElementRelease { .. }
            | LegacyInstruction::SelfInitCall { .. }
            | LegacyInstruction::TrackedSelfInit { .. }
            | LegacyInstruction::Unknown { .. }
            | LegacyInstruction::OffsetReturn { .. }
            | LegacyInstruction::CallbackFormalCall { .. } => NodeEffect::Unproven,
        }
    }

    /// The fact on edge `edge` out of `node`, entering with `fact`.
    fn step(&self, node: LegacyNodeId, edge: usize, fact: Fact, is_acquisition_node: bool) -> Fact {
        let observed = self.equal_edge(node).map(|equal| edge == equal);
        transition(self.node_effect(node, is_acquisition_node), observed, fact)
    }

    /// The must fact entering every node from the entry (`Open` there): the
    /// greatest fixed point (`UnequalClean < UnequalUnproven < Open`).
    fn entering(&self) -> Vec<Option<Fact>> {
        let count = self.cfg.nodes.len();
        let mut facts: Vec<Option<Fact>> = vec![None; count];
        let mut work = VecDeque::new();
        if self.cfg.entry < count {
            facts[self.cfg.entry] = Some(Fact::Open);
            work.push_back(self.cfg.entry);
        }
        while let Some(node) = work.pop_front() {
            let Some(fact) = facts[node] else { continue };
            for (edge, &next) in self.cfg.nodes[node].successors.iter().enumerate() {
                if next >= count {
                    continue;
                }
                // Before the acquisition a contradiction is just another
                // open fact: only the facts after it are the rule's.
                let out = match self.step(node, edge, fact, false) {
                    Fact::Infeasible | Fact::Refused => Fact::Open,
                    other => other,
                };
                let joined = match facts[next] {
                    None => out,
                    Some(previous) => {
                        let j = join_entering(previous, out);
                        if j == previous {
                            continue;
                        }
                        j
                    }
                };
                if facts[next] != Some(joined) {
                    facts[next] = Some(joined);
                    work.push_back(next);
                }
            }
        }
        facts
    }

    /// Whether every path from `start` (entering with `entry_fact`) to each
    /// reachable reporting node arrives `Infeasible`, and whether every path
    /// arrives `Infeasible` or `Refused`. `None` when no reporting node is
    /// reachable.
    fn reaching(
        &self,
        start: LegacyNodeId,
        entry_fact: Fact,
        reports: &BTreeSet<LegacyNodeId>,
    ) -> Option<(bool, bool)> {
        let count = self.cfg.nodes.len();
        let mut seen = BTreeSet::new();
        let mut work = VecDeque::from([(start, entry_fact)]);
        let mut reached = false;
        let mut all_infeasible = true;
        let mut all_contradicted = true;
        while let Some((node, fact)) = work.pop_front() {
            if !seen.insert((node, fact)) {
                continue;
            }
            if reports.contains(&node) && node != start {
                reached = true;
                all_infeasible &= fact == Fact::Infeasible;
                all_contradicted &= matches!(fact, Fact::Infeasible | Fact::Refused);
                continue;
            }
            let is_acq = node == start;
            for (edge, &next) in self.cfg.nodes[node].successors.iter().enumerate() {
                if next < count {
                    work.push_back((next, self.step(node, edge, fact, is_acq)));
                }
            }
        }
        reached.then_some((all_infeasible, all_contradicted))
    }
}

/// The nodes producing a site acquired at `line`.
fn acquisitions(
    cfg: &LegacyCfg,
    acquisition_lines: &BTreeMap<usize, usize>,
    line: usize,
) -> Vec<LegacyNodeId> {
    cfg.nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            super::instruction_produced_sites(&node.instruction)
                .into_iter()
                .any(|site| super::transfer::acquisition_line(acquisition_lines, site) == line)
        })
        .map(|(id, _)| id)
        .collect()
}

/// The nodes a leak reported at `line` may be reported at: its exits, or
/// every node at `line` when none is an exit.
fn reports(cfg: &LegacyCfg, line: usize) -> BTreeSet<LegacyNodeId> {
    let at = |exit: bool| {
        cfg.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.line == line && (!exit || node.is_exit))
            .map(|(id, _)| id)
            .collect::<BTreeSet<_>>()
    };
    let exits = at(true);
    if exits.is_empty() { at(false) } else { exits }
}

/// Decide a leak `(line, acquisition_line)` across all observed pairs `(F, K)`.
///
/// If any pair proves `Decision::Discharge`, the leak is infeasible and
/// discharged; else if any pair yields `Decision::Refuse`, returns that pair's
/// observation; else `Decision::Keep`.
fn classify_leak<'a>(
    cfg: &'a LegacyCfg,
    acquisition_lines: &BTreeMap<usize, usize>,
    line: usize,
    acquisition_line: usize,
) -> (Decision, Option<&'a Observation>) {
    let starts = acquisitions(cfg, acquisition_lines, acquisition_line);
    let reports = reports(cfg, line);
    if starts.is_empty() || reports.is_empty() {
        return (Decision::Keep, None);
    }
    let pairs = cfg
        .scalar_observations
        .values()
        .map(|observation| ((&observation.callee, &observation.literal), observation))
        .collect::<BTreeMap<_, _>>();
    let mut refused_by: Option<&'a Observation> = None;
    for observation in pairs.into_values() {
        let pair = Pair {
            cfg,
            callee: &observation.callee,
            literal: &observation.literal,
        };
        let entering = pair.entering();
        let mut reaches = false;
        let mut guarded = true;
        let mut all_infeasible = true;
        let mut all_contradicted = true;
        for &start in &starts {
            let entry_fact = entering[start].unwrap_or(Fact::Open);
            let is_guarded = matches!(entry_fact, Fact::UnequalClean | Fact::UnequalUnproven);
            let Some((infeasible, contradicted)) = pair.reaching(start, entry_fact, &reports)
            else {
                continue;
            };
            reaches = true;
            guarded &= is_guarded;
            all_infeasible &= infeasible;
            all_contradicted &= contradicted;
        }
        match decide(reaches, guarded, all_infeasible, all_contradicted) {
            Decision::Discharge => return (Decision::Discharge, Some(observation)),
            Decision::Refuse => {
                refused_by.get_or_insert(observation);
            }
            Decision::Keep => {}
        }
    }
    match refused_by {
        Some(observation) => (Decision::Refuse, Some(observation)),
        None => (Decision::Keep, None),
    }
}

/// Rule 5h (CB-5 & `CUSTODY-BREAKAGE-ERRNO-WRITE-SET`):
/// - Discharges leaks proved infeasible by declared `errno` write-sets (`Safe`).
/// - Refuses leaks resting on uncorrelated observations with unproven
///   intervening calls (`Unknown`).
/// - Keeps leaks witnessed by an explicit touch or a declared `may_store(K)`
///   call (`Unsafe`), as well as every non-leak diagnostic.
pub(super) fn settle_diagnostics(
    cfg: &LegacyCfg,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    if cfg.scalar_observations.is_empty() {
        return;
    }
    let rewritten = std::mem::take(diagnostics)
        .into_iter()
        .filter_map(|diagnostic| {
            let LegacyDiagnosticKind::Leak { acquisition_line } = diagnostic.kind else {
                return Some(diagnostic);
            };
            match classify_leak(cfg, acquisition_lines, diagnostic.line, acquisition_line) {
                (Decision::Discharge, _) => None,
                (Decision::Refuse, Some(observation)) => Some(LegacyDiagnostic {
                    function: diagnostic.function,
                    line: diagnostic.line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: refusal(
                            acquisition_line,
                            &observation.callee,
                            &observation.literal,
                        ),
                    },
                }),
                (Decision::Refuse, None) | (Decision::Keep, _) => Some(diagnostic),
            }
        })
        .collect();
    *diagnostics = rewritten;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transition_matches_every_lean_vector() {
        let proof = include_str!("../../../proof/QCore/ErrnoWriteSet.lean");
        assert!(proof.contains(
            "  [0, 1, 2, 3, 4, 1, 1, 1, 3, 4, 0, 3, 4, 3, 4,\n   0, 2, 2, 3, 4, 2, 2, 2, 3, 4, 0, 4, 4, 3, 4,\n   0, 0, 0, 3, 4, 0, 0, 0, 3, 4, 0, 0, 0, 3, 4]"
        ));
        let code = |fact| match fact {
            Fact::Open => 0,
            Fact::UnequalClean => 1,
            Fact::UnequalUnproven => 2,
            Fact::Infeasible => 3,
            Fact::Refused => 4,
        };
        let mut measured = Vec::new();
        for effect in [
            NodeEffect::Preserves,
            NodeEffect::Unproven,
            NodeEffect::MayStoreK,
        ] {
            for observed in [None, Some(false), Some(true)] {
                for fact in [
                    Fact::Open,
                    Fact::UnequalClean,
                    Fact::UnequalUnproven,
                    Fact::Infeasible,
                    Fact::Refused,
                ] {
                    measured.push(code(transition(effect, observed, fact)));
                }
            }
        }
        assert_eq!(
            measured,
            [
                0, 1, 2, 3, 4, 1, 1, 1, 3, 4, 0, 3, 4, 3, 4, 0, 2, 2, 3, 4, 2, 2, 2, 3, 4, 0, 4, 4,
                3, 4, 0, 0, 0, 3, 4, 0, 0, 0, 3, 4, 0, 0, 0, 3, 4
            ]
        );
    }

    #[test]
    fn the_decision_matches_every_lean_vector() {
        let cb5_proof = include_str!("../../../proof/QCore/ObservationLeakRefusal.lean");
        assert!(cb5_proof.contains(
            "def vectors : List Bool := [false, false, false, false, false, false, false, true]"
        ));
        for bits in 0..8 {
            assert_eq!(
                refuses(bits & 4 != 0, bits & 2 != 0, bits & 1 != 0),
                bits == 7
            );
        }

        let ws_proof = include_str!("../../../proof/QCore/ErrnoWriteSet.lean");
        assert!(ws_proof.contains("[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2]"));
        let code = |d| match d {
            Decision::Keep => 0,
            Decision::Refuse => 1,
            Decision::Discharge => 2,
        };
        let mut measured = Vec::new();
        for reaches in [false, true] {
            for guarded in [false, true] {
                for all_infeasible in [false, true] {
                    for all_contradicted in [false, true] {
                        measured.push(code(decide(
                            reaches,
                            guarded,
                            all_infeasible,
                            all_contradicted,
                        )));
                    }
                }
            }
        }
        assert_eq!(measured, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2]);
    }

    #[test]
    fn classify_write_set_is_fail_closed() {
        assert_eq!(classify_write_set(None, true, "34"), NodeEffect::Unproven);
        assert_eq!(classify_write_set(None, false, "34"), NodeEffect::Unproven);
        assert_eq!(
            classify_write_set(Some(&ErrnoWriteSet::NoStore), false, "34"),
            NodeEffect::Preserves
        );
        assert_eq!(
            classify_write_set(Some(&ErrnoWriteSet::NoStoreOnSuccess), true, "34"),
            NodeEffect::Preserves
        );
        assert_eq!(
            classify_write_set(Some(&ErrnoWriteSet::NoStoreOnSuccess), false, "34"),
            NodeEffect::Unproven
        );
        let may_erange = ErrnoWriteSet::MayStore(BTreeSet::from(["34".to_owned()]));
        assert_eq!(
            classify_write_set(Some(&may_erange), false, "34"),
            NodeEffect::MayStoreK
        );
        assert_eq!(
            classify_write_set(Some(&may_erange), false, "12"),
            NodeEffect::Preserves
        );
    }

    #[test]
    fn present_refusal_maps_rule_5h_acquisition_line_and_rejects_others() {
        let raw = refusal(25033, "__errno_location", "34");
        let mapped = present_refusal(&raw, &|line| format!("fts_values.c:{}", line - 23628));
        assert_eq!(
            mapped.as_deref(),
            Some(
                "leak of the acquisition at fts_values.c:1405 rests on two uncorrelated \
                 `*__errno_location()` observations (`!= 34` before it, `== 34` after it): \
                 reachable only if a call between them stores 34, and no write-set of \
                 `*__errno_location()` is in force (rule 5h)"
            )
        );
        // Non-rule-5h unsupported refusal is untouched.
        assert_eq!(
            present_refusal("call to uncontracted function `foo`", &|line| {
                format!("unit.c:{line}")
            }),
            None
        );
        // Malformed line numbers (signed, non-digit, missing suffix) are rejected fail-closed.
        let signed = raw.replacen("25033", "+25033", 1);
        assert_eq!(
            present_refusal(&signed, &|line| format!("u.c:{line}")),
            None
        );
        let non_digit = raw.replacen("25033", "abc", 1);
        assert_eq!(
            present_refusal(&non_digit, &|line| format!("u.c:{line}")),
            None
        );
        let truncated = raw.trim_end_matches(" (rule 5h)");
        assert_eq!(
            present_refusal(truncated, &|line| format!("u.c:{line}")),
            None
        );
    }
}
