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

//! Card **SETTLED-LEAK-JOINED-GENUINE-WITHDRAWN** (gateway rule 84): a leak
//! rule 74c (A) withdraws is published again when a path avoiding every mark
//! of its identity still carries it.
//!
//! Rule 74c (A) withdraws a held leak report when the settled exit marks the
//! identity unresolved, a refused release is among the marks, and the
//! function carries an `Unknown` leaf. The union join cannot tell a path
//! through the refused release from another path to the same exit, so a
//! genuine leak on the other path was withdrawn with it
//! (`int fd = k_open(path); if (flag && k_close(fd) == 0) {}`: the
//! `flag`-false path leaves a valid descriptor open).
//!
//! Whether an iterate claimed that leak at all depended on the work-list
//! schedule (rule 6): `if (flag) { k_close(fd); }` was never claimed, because
//! the marked arm reached the exit before it was first processed. [`settle`]
//! therefore takes as candidates every report (A) withdraws, held or not: at
//! each exit, the current-generation identities its settled incoming state
//! marks with a refused release among the marks, beside an `Unknown` leaf.
//!
//! [`Replay::witness`] keeps the marks path-separated. It runs the custody
//! work list again for one identity, with the same transfers, edge
//! refinements, joins and schedule as `analyze_cfg_with_entry_collected`,
//! except that an edge whose state marks the identity unresolved, or carries
//! any refusal (`unmodeled`), is not propagated. The restricted states are
//! then joins over exactly the CFG paths on which nothing marked the identity
//! and nothing was refused. Every refusing branch of a release marks its
//! targets (`mark_unresolved_effect`), so none of those paths passes a refused
//! release of it. None passes any other marking refusal of it (a refused
//! test's null edge, a refused hand-on, a refused re-acquisition, a refused
//! escape), any refused statement, an undecided test's edge or a retained
//! infeasible loop exit either: each of those sets `unmodeled`. Without the
//! refusal cut, a refused guard's null edge (rule 10b) carried a site live
//! that the test would have found NULL, the shape rule 74c (A) withdrew in
//! `rd_kafka_mock_handle_Metadata` and `ampersand_run_parity` pins. The
//! report is published only when both hold:
//!
//! * the restricted settled exit claims it by `report_leaks`' own conditions
//!   (`LIVE`, not exempt, not marked, no reference family) and is not
//!   `unmodeled`, read on the exit node's output as the work list reads it;
//! * a path from a producer of the identity to that exit keeps it `LIVE`,
//!   unmarked and unrefused on every restricted edge and node output it takes
//!   (the leak-witness census's search, over the restricted states).
//!
//! Otherwise the report stays withdrawn. The premises are the ones every
//! published leak already rests on (the analyzer's path-feasibility reading:
//! every CFG edge an edge refinement does not prove infeasible is taken, and a
//! `LIVE` bit at the exit is the may-evidence `report_leaks` publishes), plus
//! that the replay is the work list's (the uncut replay must reproduce the
//! settled states exactly: asserted under `debug_assertions`, and since card
//! FIX-SCALAR-FLAG-LOOP-REPLAY checked in every build, where a disagreement
//! withdraws every candidate). Nothing becomes `Safe`.
//!
//! Card **SETTLED-LEAK-OTHER-REFUSAL-SCHEDULE** extends the candidates to
//! every refusal kind. A refused hand-on, test, re-acquisition or escape marks
//! its identity too, and a leak claimed on an iterate before such a marker
//! joined the exit was published while the same leak was not when the marker
//! arrived first. [`candidates`] now takes, at every exit, each
//! current-generation identity that the settled incoming state or the exit's
//! own output marks unresolved by any refusal, beside an `Unknown` leaf
//! ([`decides`]). Rule 74c's held reports leave those to [`settle`], which
//! publishes each exactly when witnessed and withdraws it otherwise. Moves
//! follow both ways (`Unsafe -> Unknown` for a claim only an iterate made,
//! `Unknown -> Unsafe` for a refusal-free arm the schedule hid), never to
//! `Safe`: every decided report sits beside an `Unknown` leaf.
//!
//! Card **SETTLED-LEAK-MARK-WITHOUT-UNKNOWN-LEAF** widens the side condition
//! to an `Unknown` **or `Pending`** leaf
//! ([`super::mark_without_unknown_route::blocking`]): a call held for a human
//! act marks what it hands on, and in a function whose only blocking leaves
//! are such holds rule 74c's held report still read the schedule. A
//! withdrawal there keeps the `Pending` leaf and its reason, so the row stays
//! at least `Pending` (and rule 10i's standing analysis may raise it to
//! `Unknown`). A mark beside no blocking leaf stays with rule 74c.
//!
//! The Lean model is `QCore.SettledLeakJoined`
//! (`proof/QCore/SettledLeakJoined.lean`); [`PUBLISH_VECTORS`] is shared with
//! it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{
    AbstractState, EntryCustody, LIVE, LegacyCfg, LegacyCfgNode, LegacyDiagnostic,
    LegacyDiagnosticKind, NodeAliasFacts, PointerRefinement, TransferContext,
    field_link_join_route, instruction_produced_sites, is_path_poisoning, joined_provenance,
    loop_generations_route, refine_collection_edge, refine_edge, refine_nonzero_flag_edge,
    refused_operands, refused_test, transfer, update_nonzero_scalar_flags, widened_out_slot,
};

/// The decision (`QCore.SettledLeakJoined.publishes`): a held report is
/// published unless rule 74c (A) withdraws it and no avoiding path witnesses
/// it.
pub(super) const fn publishes(withdrawn: bool, witnessed: bool) -> bool {
    !withdrawn || witnessed
}

/// `(withdrawn by rule 74c (A), witnessed, published)`, shared with
/// `QCore.SettledLeakJoined.publishVectors` row by row.
#[cfg(test)]
pub(super) const PUBLISH_VECTORS: [(bool, bool, bool); 4] = [
    (false, false, true),
    (false, true, true),
    (true, false, false),
    (true, true, true),
];

/// Everything the custody work list read, so it can be replayed.
pub(super) struct Replay<'a, 'c> {
    pub(super) cfg: &'a LegacyCfg,
    pub(super) context: &'a TransferContext<'c>,
    pub(super) alias: &'a [NodeAliasFacts],
    pub(super) joined: &'a [BTreeMap<usize, BTreeSet<String>>],
    pub(super) tie: Option<&'a [BTreeMap<usize, BTreeSet<String>>]>,
    pub(super) acquisition_lines: &'a BTreeMap<usize, usize>,
    pub(super) entry: &'a EntryCustody,
}

/// One node's output and per-edge outputs, as the work list computes them.
pub(super) struct Step {
    output: AbstractState,
    edges: Vec<Option<AbstractState>>,
}

/// One node's output, per-edge outputs, and census metadata recorded during
/// the exact same work-list replay step (`Replay::step_census`).
#[cfg(feature = "indirect-census")]
pub(super) struct CensusStep {
    pub(super) output: AbstractState,
    pub(super) edges: Vec<Option<AbstractState>>,
    pub(super) read: BTreeSet<usize>,
    pub(super) called: BTreeSet<usize>,
    pub(super) withdrawn: BTreeSet<usize>,
    pub(super) local: BTreeSet<LegacyDiagnostic>,
    pub(super) edge_unknown: Vec<bool>,
}

trait StepObserver {
    fn on_post_shift(
        &mut self,
        _cfg: &LegacyCfg,
        _node: &LegacyCfgNode,
        _state: &AbstractState,
        _handed: &BTreeSet<usize>,
    ) {
    }

    fn on_local_diagnostics(&mut self, _local: BTreeSet<LegacyDiagnostic>) {}

    fn on_edge_unknown(&mut self, _is_unknown: bool) {}
}

struct NoopObserver;

impl StepObserver for NoopObserver {}

#[cfg(feature = "indirect-census")]
#[derive(Default)]
struct CensusObserver {
    read: BTreeSet<usize>,
    called: BTreeSet<usize>,
    withdrawn: BTreeSet<usize>,
    local: BTreeSet<LegacyDiagnostic>,
    edge_unknown: Vec<bool>,
}

#[cfg(feature = "indirect-census")]
impl StepObserver for CensusObserver {
    fn on_post_shift(
        &mut self,
        cfg: &LegacyCfg,
        node: &LegacyCfgNode,
        state: &AbstractState,
        handed: &BTreeSet<usize>,
    ) {
        self.read = refused_operands::handed_sites(
            state,
            &cfg.publications.line_reads,
            node,
            refused_operands::HandOn::Escape,
        );
        self.called = refused_operands::handed_sites(
            state,
            &cfg.publications.line_reads,
            node,
            refused_operands::HandOn::Operand,
        );
        self.withdrawn = handed.clone();
    }

    fn on_local_diagnostics(&mut self, local: BTreeSet<LegacyDiagnostic>) {
        self.local = local;
    }

    fn on_edge_unknown(&mut self, is_unknown: bool) {
        self.edge_unknown.push(is_unknown);
    }
}

fn live(state: &AbstractState, site: usize) -> bool {
    state
        .resources
        .get(&site)
        .is_some_and(|status| status & LIVE != 0)
}

/// No mark of `site` and no refusal at all lies on the paths `state` joins:
/// the identity is not marked unresolved, and the state is not `unmodeled`
/// (no instruction on the path was refused or reported an unresolved effect,
/// no edge taken was an undecided test or a retained infeasible loop exit).
fn clean(state: &AbstractState, site: usize) -> bool {
    !state.unmodeled && !state.unresolved_effect_sites.contains(&site)
}

impl Replay<'_, '_> {
    /// The work list's transfer of `node_id` from `state` and its edge
    /// outputs, exactly as `analyze_cfg_with_entry_collected` computes them
    /// (diagnostics discarded). An edge the refinement removes is `None`.
    fn step(&self, node_id: usize, state: AbstractState) -> Step {
        self.step_with(node_id, state, &mut NoopObserver)
    }

    /// Execute [`Self::step`] while recording the leak-witness census metadata
    /// from the exact same post-shift state, local diagnostics, and edge
    /// refinements (card LEAK-WITNESS-CENSUS-REPLAY-DRIFT).
    #[cfg(feature = "indirect-census")]
    pub(super) fn step_census(&self, node_id: usize, state: AbstractState) -> CensusStep {
        let mut observer = CensusObserver::default();
        let step = self.step_with(node_id, state, &mut observer);
        CensusStep {
            output: step.output,
            edges: step.edges,
            read: observer.read,
            called: observer.called,
            withdrawn: observer.withdrawn,
            local: observer.local,
            edge_unknown: observer.edge_unknown,
        }
    }

    /// Whether the uncut replay reproduces the settled work-list states
    /// exactly (rule 84 premise P3, shared with the leak-witness census).
    pub(super) fn agrees_with(&self, settled: &[Option<AbstractState>]) -> bool {
        self.fixed_point(None) == settled
    }

    fn step_with<O: StepObserver>(
        &self,
        node_id: usize,
        state: AbstractState,
        observer: &mut O,
    ) -> Step {
        let cfg = self.cfg;
        let context = self.context;
        let node = &cfg.nodes[node_id];
        let mut local = BTreeSet::new();
        let (state, shifted) = loop_generations_route::shift(
            &cfg.function,
            &cfg.pass_guarded_sites,
            node,
            state,
            &mut local,
        );
        let conditional_release =
            joined_provenance::release_site(node, &state, &self.joined[node_id]);
        let handed = refused_operands::read_sites(&state, &cfg.publications.line_reads, node);
        let handed_interior =
            refused_operands::read_interior(&state, &cfg.publications.line_reads, node);
        observer.on_post_shift(cfg, node, &state, &handed);
        // Card R130-CFL-ARENA-EXT (rule 111): as in the work list.
        let watched = super::owned_unless::watch(&state);
        // Card FIX-SCALAR-FLAG-LOOP-REPLAY: the scalar-flag correlation the
        // work list tracks, read from the same post-shift state.
        let before_flags = super::transfer::BeforeScalarFlags::capture(&state);
        let mut output = transfer(
            &cfg.function,
            node_id,
            node,
            state,
            self.acquisition_lines,
            context,
            &self.alias[node_id],
            &mut local,
        );
        update_nonzero_scalar_flags(
            node_id,
            node,
            &cfg.nonzero_scalar_writes,
            &before_flags,
            &mut output,
        );
        super::owned_unless::after_node(&cfg.function, node.line, watched, &mut output, &mut local);
        joined_provenance::finish_release(conditional_release, &mut output, &local);
        refused_operands::apply(&mut output, &handed, &local);
        refused_operands::apply_interior(&mut output, &handed_interior, &local);
        loop_generations_route::settle_refused(&shifted, &mut output, &local);
        field_link_join_route::prune(&mut output);
        output.unmodeled |= local.iter().any(is_path_poisoning);
        observer.on_local_diagnostics(local);
        let edges = (0..node.successors.len())
            .map(|edge| {
                let mut edge_output = output.clone();
                if let Some(step) = cfg.cell_tests.get(&node_id) {
                    super::descriptor_cells_route::refine_protocol(step, edge, &mut edge_output);
                }
                // Card CB-2 (rule 11qc): as the work list.
                super::correlated_guard_route::refine(
                    node_id,
                    edge,
                    &mut edge_output,
                    &context.correlated_prunes,
                );
                // Card FIX-SCALAR-FLAG-LOOP-REPLAY: as the work list.
                refine_nonzero_flag_edge(
                    node_id,
                    &node.instruction,
                    edge,
                    &cfg.scalar_eq_one_branches,
                    &mut edge_output,
                );
                // Card K5-LOOP-CARRIED-LOADED-DEREFERENCE: as the work list.
                if !super::transfer::null_join_route::refine_value_guard_edge(
                    node_id,
                    edge,
                    &cfg.value_guard_branches,
                    &mut edge_output,
                ) && node.loop_exit_edge != Some(edge)
                {
                    return None;
                }
                let refinement = refine_edge(
                    &node.instruction,
                    edge,
                    &mut edge_output,
                    &context.site_kinds,
                )
                .map(|(source, refinement)| {
                    (
                        source,
                        super::borrowed_path_local_route::guard_refinement(
                            refinement,
                            &node.instruction,
                            &output,
                            &context.traversal,
                        ),
                    )
                });
                observer.on_edge_unknown(matches!(
                    refinement,
                    Some((_, PointerRefinement::Unknown))
                ));
                if let Some((source, refinement)) = refinement {
                    match refinement {
                        PointerRefinement::Infeasible
                            if node.loop_exit_edge == Some(edge)
                                || super::transfer::loop_body_edge_retained(
                                    cfg, node_id, edge, source,
                                ) =>
                        {
                            edge_output = output.clone();
                            edge_output.unmodeled = true;
                        }
                        PointerRefinement::Infeasible => return None,
                        PointerRefinement::Unknown => {
                            edge_output.unmodeled = true;
                            refused_test::settle_absent_edge(
                                &node.instruction,
                                edge,
                                &output,
                                self.tie.map_or(&self.joined[node_id], |tie| &tie[node_id]),
                                &mut edge_output,
                            );
                        }
                        PointerRefinement::Refined => {}
                    }
                }
                refine_collection_edge(node, edge, &mut edge_output, &context.collection_owners())
                    .then_some(edge_output)
            })
            .collect();
        Step { output, edges }
    }

    /// The work list's output of `node_id` from `state` (card
    /// SETTLED-LEAK-MARK-WITHOUT-UNKNOWN-LEAF's census).
    #[cfg_attr(not(feature = "indirect-census"), allow(dead_code))]
    pub(super) fn step_output(&self, node_id: usize, state: AbstractState) -> AbstractState {
        self.step(node_id, state).output
    }

    /// The work list's fixed point, except that an edge whose state marks
    /// `cut` unresolved is not propagated. With `cut` `None` it is the work
    /// list's own fixed point, schedule included.
    fn fixed_point(&self, cut: Option<usize>) -> Vec<Option<AbstractState>> {
        let cfg = self.cfg;
        let mut incoming = vec![None::<AbstractState>; cfg.nodes.len()];
        incoming[cfg.entry] = Some(widened_out_slot::entry_state(self.entry, self.context));
        let mut work = VecDeque::from([cfg.entry]);
        // Card FORGET-PUBLISHED-STALE-MARK: a path that published `cut`.
        let clause = cut.is_some() && super::forget_published_route::applies_clause(cfg);
        while let Some(node_id) = work.pop_front() {
            let Some(state) = incoming[node_id].clone() else {
                continue;
            };
            let step = self.step(node_id, state);
            for (edge, edge_output) in step.edges.into_iter().enumerate() {
                let Some(edge_output) = edge_output else {
                    continue;
                };
                if cut.is_some_and(|site| {
                    !clean(&edge_output, site)
                        || super::forget_published_route::cuts(clause, &edge_output, site)
                }) {
                    continue;
                }
                let successor = cfg.nodes[node_id].successors[edge];
                let changed = match &mut incoming[successor] {
                    Some(current) => {
                        widened_out_slot::join_edge(current, &edge_output, cfg, self.context)
                    }
                    slot @ None => {
                        *slot = Some(edge_output);
                        true
                    }
                };
                if changed {
                    work.push_back(successor);
                }
            }
        }
        incoming
    }

    /// `report_leaks`' conditions on `site` at an exit output, the mark
    /// aside (card SETTLED-LEAK-MARK-WITHOUT-UNKNOWN-LEAF's census).
    #[cfg_attr(not(feature = "indirect-census"), allow(dead_code))]
    pub(super) fn claimable(&self, output: &AbstractState, site: usize) -> bool {
        live(output, site)
            && !self.entry.exempt_sites(output).contains(&site)
            && !output.references.contains_key(&site)
    }

    /// Whether the restricted exit claims `site` by `report_leaks`' own
    /// conditions.
    fn claims(&self, output: &AbstractState, site: usize) -> bool {
        live(output, site)
            && clean(output, site)
            && !self.entry.exempt_sites(output).contains(&site)
            && !output.unresolved_effect_sites.contains(&site)
            && !output.references.contains_key(&site)
    }

    /// The restricted replay for `site`: each node's step from its restricted
    /// settled incoming state.
    pub(super) fn restricted(&self, site: usize) -> Vec<Option<Step>> {
        self.fixed_point(Some(site))
            .into_iter()
            .enumerate()
            .map(|(node, state)| state.map(|state| self.step(node, state)))
            .collect()
    }

    /// A path from a producer of `site` to `exit` that no mark of `site`
    /// lies on and that keeps it live, over the restricted replay `steps`
    /// ([`Self::restricted`]), or `None`.
    pub(super) fn witness(
        &self,
        steps: &[Option<Step>],
        site: usize,
        exit: usize,
    ) -> Option<Vec<usize>> {
        if exit >= self.cfg.nodes.len() {
            return None;
        }
        let arrives = |node: usize| {
            steps[node].as_ref().is_some_and(|step| {
                if node == exit {
                    self.claims(&step.output, site)
                } else {
                    live(&step.output, site) && clean(&step.output, site)
                }
            })
        };
        let base = crate::loop_generations::base(site);
        // Card FORGET-PUBLISHED-STALE-MARK: the replay's cut, on the path too.
        let clause = super::forget_published_route::applies_clause(self.cfg);
        let mut previous = BTreeMap::<usize, Option<usize>>::new();
        let mut queue = VecDeque::new();
        for (node, n) in self.cfg.nodes.iter().enumerate() {
            if instruction_produced_sites(&n.instruction).contains(&base)
                && arrives(node)
                && !previous.contains_key(&node)
            {
                previous.insert(node, None);
                queue.push_back(node);
            }
        }
        while let Some(node) = queue.pop_front() {
            if node == exit {
                let mut path = vec![node];
                let mut cursor = previous.get(&node).copied().flatten();
                while let Some(current) = cursor {
                    path.push(current);
                    cursor = previous.get(&current).copied().flatten();
                }
                path.reverse();
                return Some(path);
            }
            let Some(step) = &steps[node] else {
                continue;
            };
            for (edge, edge_output) in step.edges.iter().enumerate() {
                let successor = self.cfg.nodes[node].successors[edge];
                let carries = edge_output.as_ref().is_some_and(|state| {
                    live(state, site)
                        && clean(state, site)
                        && !super::forget_published_route::cuts(clause, state, site)
                });
                if carries && !previous.contains_key(&successor) && arrives(successor) {
                    previous.insert(successor, Some(node));
                    queue.push_back(successor);
                }
            }
        }
        None
    }
}

/// Card SETTLED-LEAK-OTHER-REFUSAL-SCHEDULE: whether rule 84 decides a leak
/// report of an identity (`QCore.SettledLeakJoined.decides`): the settled
/// exit marks it unresolved, by any refusal, beside an `Unknown` leaf. Card
/// SETTLED-LEAK-MARK-WITHOUT-UNKNOWN-LEAF passes
/// [`super::mark_without_unknown_route::blocking`] (an `Unknown` or `Pending`
/// leaf) as the second argument.
pub(super) const fn decides(marked: bool, unknown_leaf: bool) -> bool {
    marked && unknown_leaf
}

/// The marked current-generation `(exit node, identity)` pairs of a settled
/// analysis: each exit's settled incoming state, or the exit's own output
/// computed from it, marks the identity unresolved.
pub(super) fn marked_exits(
    replay: &Replay<'_, '_>,
    settled: &[Option<AbstractState>],
) -> BTreeSet<(usize, usize)> {
    let mut marked = BTreeSet::new();
    for (exit, node) in replay.cfg.nodes.iter().enumerate() {
        let Some(state) = settled.get(exit).and_then(Option::as_ref) else {
            continue;
        };
        if !node.is_exit {
            continue;
        }
        let output = replay.step(exit, state.clone()).output;
        for &site in state
            .unresolved_effect_sites
            .union(&output.unresolved_effect_sites)
        {
            if crate::loop_generations::generation(site)
                == crate::loop_generations::Generation::Current
            {
                marked.insert((exit, site));
            }
        }
    }
    marked
}

/// The reports rule 84 decides, as `(exit node, identity)`: at every exit,
/// the current-generation identities its settled incoming state, or the
/// exit's own output computed from it, marks unresolved by any refusal (a
/// refused release, hand-on, test, re-acquisition, escape or any other
/// marking refusal), when the function carries an `Unknown` leaf or, since
/// card SETTLED-LEAK-MARK-WITHOUT-UNKNOWN-LEAF, a `Pending` leaf
/// ([`super::mark_without_unknown_route::blocking`]). Read from the settled
/// states only. Rule 74c's [`super::settled_leak_route::Held`] leaves these to
/// [`settle`], whether or not an iterate claimed them.
pub(super) fn candidates(
    replay: &Replay<'_, '_>,
    settled: &[Option<AbstractState>],
    diagnostics: &BTreeSet<LegacyDiagnostic>,
) -> BTreeSet<(usize, usize)> {
    // Card SETTLED-LEAK-MARK-WITHOUT-UNKNOWN-LEAF: an `Unknown` or `Pending`
    // leaf.
    let blocking_leaf = super::mark_without_unknown_route::blocking_leaf(diagnostics);
    if !decides(true, blocking_leaf) {
        return BTreeSet::new();
    }
    marked_exits(replay, settled)
}

/// Publish every leak report rule 84 decides ([`candidates`]) that a path
/// avoiding every mark of its identity, and every refusal, carries.
///
/// A candidate's identity is marked at a settled exit beside an `Unknown`
/// leaf, so rule 74c (A) and its held reports no longer decide it. Whether the
/// work list claimed it on some iterate depends on its schedule (rule 6: a
/// marked path that joins before the exit is first processed hides the claim,
/// one that joins after it does not), so each candidate is decided by
/// [`Replay::witness`] alone and the decision reads settled facts only.
pub(super) fn settle(
    replay: &Replay<'_, '_>,
    settled: &[Option<AbstractState>],
    candidates: &BTreeSet<(usize, usize)>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    if candidates.is_empty() {
        return;
    }
    // Premise (P3): the replay is the work list. Under `debug_assertions` a
    // disagreement fails the suite; in every build it withdraws every
    // candidate (card FIX-SCALAR-FLAG-LOOP-REPLAY), so no leak is settled
    // from a state the work list never reached. A withdrawn candidate sits
    // beside an `Unknown` or `Pending` leaf, so the row is never `Safe`.
    let agrees = replay.agrees_with(settled);
    debug_assert!(agrees, "the replay must reproduce the custody work list");
    if !agrees {
        return;
    }
    let mut restricted = BTreeMap::<usize, Vec<Option<Step>>>::new();
    let mut reports = BTreeSet::new();
    for &(exit, site) in candidates {
        let node = &replay.cfg.nodes[exit];
        let key = (
            node.line,
            super::acquisition_line(replay.acquisition_lines, site),
        );
        if reports.contains(&key) {
            continue;
        }
        let steps = restricted
            .entry(site)
            .or_insert_with(|| replay.restricted(site));
        // A candidate is withdrawn unless witnessed.
        if publishes(true, replay.witness(steps, site, exit).is_some()) {
            reports.insert(key);
        }
    }
    for (line, acquisition_line) in reports {
        diagnostics.insert(LegacyDiagnostic {
            function: replay.cfg.function.clone(),
            line,
            kind: LegacyDiagnosticKind::Leak { acquisition_line },
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_joined_leak_witness.rs"]
mod tests;
