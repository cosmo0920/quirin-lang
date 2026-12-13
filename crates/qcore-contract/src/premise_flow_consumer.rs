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

//! Total-or-reject checked semantic consumer for bounded production premise flows.
//!
//! Card FL-04 (`PREMISE-FLOW-PRODUCTION-DISCHARGE`, first sound slice):
//! freezes the `cJSON_DetachItemViaPointer` resource-view declaration and its
//! 9-atom / 17-symbol guarded predicate family, requires exact 9-coordinate
//! `Context`, whole-source/graph/flow/guarded replay, `Warrant::Observed`
//! completeness, and versioned invalidation with fail-closed verdict
//! composition (`Safe < Pending < Unknown < Unsafe`).
//!
//! A generic `ProposedEvaluation` or finite witness fixture cannot construct
//! `CheckedDischarge`. Retirement or refutation never constructs `Unsafe`.
//!
//! Authority boundary. The atom and guarded evidence a caller presents is
//! held antecedent evidence: its `Warrant::Observed` label is checked for
//! shape, digest and exact Context, but this module cannot establish that it
//! corresponds to the C source, the cJSON prose or the environment, nor that it
//! covers every feasible program path. A `Discharged` outcome therefore states
//! only that the frozen scoped obligation follows from that held evidence. It
//! contributes `Safe` to a verdict only together with a [`SourceCorrespondence`]
//! for the same discharge digest and Context, and no producer of that receipt
//! exists in this slice (follow-up `PREMISE-FLOW-PRODUCTION-DISCHARGE`), so
//! every contribution is `Unknown` today and no verdict moves.

use crate::{
    contract_loader,
    guarded_decomposition::{self, Clause, Inline, Lowered, Status},
    hypothesis, premise_flow,
};
use qcore_schemas::{
    hypothesis::{Context, Disposition, Graph, Warrant},
    premise_flow::{Expr, View},
    verdict::Verdict,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub const CJSON_DETACH_MODULE: &str =
    "providers/qcore-provider-librdkafka/contracts/librdkafka/cjson.qv";
pub const CJSON_DETACH_DECLARATION: &str = "cJSON_DetachItemViaPointer";
pub const CJSON_DETACH_ROOT_PREMISE: &str = "detach_list_representation";
pub const CJSON_DETACH_FLOW_ENTRY: &str = "decompose_detach_list_representation";
pub const CJSON_DETACH_GUARDED_ENTRY: &str = "detach_guarded";

pub const CJSON_DETACH_ELIGIBLE_ATOMS: [&str; 9] = [
    "detach_chain",
    "detach_distinct",
    "detach_empty",
    "detach_first_prev",
    "detach_last_next",
    "detach_link_targets",
    "detach_no_writer",
    "detach_parent_outside",
    "detach_predecessor",
];

pub const CJSON_DETACH_ELIGIBLE_GUARDED_SYMBOLS: [&str; 17] = [
    "detach",
    "detach_chain",
    "detach_distinct",
    "detach_empty",
    "detach_first_prev",
    "detach_last_next",
    "detach_link_targets",
    "detach_no_writer",
    "detach_parent_outside",
    "detach_predecessor",
    "environment",
    "failure_case",
    "invalid_membership",
    "membership",
    "original_list_unchanged",
    "remaining_list_valid",
    "success_case",
];

/// Bounded production declaration/property target and eligible predicate family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopedTarget {
    pub module: String,
    pub declaration: String,
    pub view: View,
    pub root_premise: String,
    pub flow_entry: String,
    pub guarded_entry: String,
    pub eligible_atoms: BTreeSet<String>,
    pub eligible_guarded_symbols: BTreeSet<String>,
}

impl ScopedTarget {
    /// The frozen production slice for `cJSON_DetachItemViaPointer` (`View::Resource`).
    pub fn cjson_detach_resource() -> Self {
        Self {
            module: CJSON_DETACH_MODULE.into(),
            declaration: CJSON_DETACH_DECLARATION.into(),
            view: View::Resource,
            root_premise: CJSON_DETACH_ROOT_PREMISE.into(),
            flow_entry: CJSON_DETACH_FLOW_ENTRY.into(),
            guarded_entry: CJSON_DETACH_GUARDED_ENTRY.into(),
            eligible_atoms: CJSON_DETACH_ELIGIBLE_ATOMS
                .into_iter()
                .map(String::from)
                .collect(),
            eligible_guarded_symbols: CJSON_DETACH_ELIGIBLE_GUARDED_SYMBOLS
                .into_iter()
                .map(String::from)
                .collect(),
        }
    }

    /// Total-or-reject allowlist check: only explicitly frozen production
    /// targets are admitted by the checked consumer.
    pub fn is_frozen_production_target(&self) -> bool {
        *self == Self::cjson_detach_resource()
    }
}

/// Independently held evidence for one graph atom in the exact 9-coordinate Context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedAtomEvidence {
    pub atom: String,
    pub atom_sha256: String,
    pub context: Context,
    pub disposition: Disposition,
    pub warrant: Warrant,
    pub reference: String,
}

/// Independently held evidence for one guarded-decomposition symbol in the exact
/// 9-coordinate Context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedGuardedEvidence {
    pub symbol: String,
    pub symbol_sha256: String,
    pub context: Context,
    pub disposition: Disposition,
    pub warrant: Warrant,
    pub reference: String,
}

/// Complete input bundle for the total-or-reject checked semantic consumer.
pub struct ConsumerInput<'a> {
    pub target: &'a ScopedTarget,
    pub sources: &'a BTreeMap<String, String>,
    pub expected_graph: &'a Graph,
    pub expected_guarded: &'a Inline,
    pub expected_source_sha256: &'a str,
    pub expected_graph_sha256: &'a str,
    pub held_context: &'a Context,
    pub presented_context: &'a Context,
    pub epoch: u64,
    pub atom_evidence: &'a [CheckedAtomEvidence],
    pub guarded_evidence: &'a [CheckedGuardedEvidence],
}

/// Checked semantic outcome for a scoped obligation, relative to the held
/// antecedent evidence. `Discharged` is not source truth (see
/// [`SourceCorrespondence`]); `Refuted` is a scoped obligation refutation,
/// never a validated C `Unsafe`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CheckedOutcome {
    Discharged,
    Open,
    Refuted,
}

/// Sealed checked discharge authority. No `Deserialize`, no unchecked constructor.
///
/// ```compile_fail
/// let _: qcore_contract::premise_flow_consumer::CheckedDischarge =
///     serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CheckedDischarge {
    version: u32,
    epoch: u64,
    module: String,
    declaration: String,
    view: View,
    root_premise: String,
    flow_entry: String,
    guarded_entry: String,
    source_sha256: String,
    graph_sha256: String,
    context: Context,
    outcome: CheckedOutcome,
    flow_disposition: Disposition,
    #[serde(skip)]
    guard_statuses: Vec<Status>,
    #[serde(skip)]
    alternative_statuses: Vec<Status>,
    #[serde(skip)]
    terminal_statuses: Vec<Status>,
    atom_dependencies: Vec<String>,
    guarded_dependencies: Vec<String>,
    discharge_sha256: String,
    #[serde(skip)]
    lowered: Lowered,
}

impl CheckedDischarge {
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn module(&self) -> &str {
        &self.module
    }
    pub fn declaration(&self) -> &str {
        &self.declaration
    }
    pub fn view(&self) -> View {
        self.view
    }
    pub fn root_premise(&self) -> &str {
        &self.root_premise
    }
    pub fn flow_entry(&self) -> &str {
        &self.flow_entry
    }
    pub fn guarded_entry(&self) -> &str {
        &self.guarded_entry
    }
    pub fn source_sha256(&self) -> &str {
        &self.source_sha256
    }
    pub fn graph_sha256(&self) -> &str {
        &self.graph_sha256
    }
    pub fn context(&self) -> &Context {
        &self.context
    }
    pub fn outcome(&self) -> CheckedOutcome {
        self.outcome
    }
    pub fn flow_disposition(&self) -> Disposition {
        self.flow_disposition
    }
    pub fn guard_statuses(&self) -> &[Status] {
        &self.guard_statuses
    }
    pub fn alternative_statuses(&self) -> &[Status] {
        &self.alternative_statuses
    }
    pub fn terminal_statuses(&self) -> &[Status] {
        &self.terminal_statuses
    }
    pub fn atom_dependencies(&self) -> &[String] {
        &self.atom_dependencies
    }
    pub fn guarded_dependencies(&self) -> &[String] {
        &self.guarded_dependencies
    }
    pub fn discharge_sha256(&self) -> &str {
        &self.discharge_sha256
    }

    /// Fail-closed verdict contribution in `Safe < Pending < Unknown < Unsafe`.
    /// Contributes `Safe` (join identity) ONLY when discharged, backed by a
    /// [`SourceCorrespondence`] for this exact discharge digest and Context,
    /// exact-context, active-epoch, and not revoked; otherwise `Unknown`.
    /// Never returns `Unsafe`. Mirrors `QCore.PremiseFlowConsumer.verdictContribution`.
    pub fn verdict_contribution(
        &self,
        correspondence: Option<&SourceCorrespondence>,
        expected_context: &Context,
        active_epoch: u64,
        revoked_digests: &BTreeSet<String>,
    ) -> Verdict {
        let corresponded = correspondence.is_some_and(|c| {
            c.discharge_sha256 == self.discharge_sha256 && c.context == self.context
        });
        if safe_admitted(
            self.outcome == CheckedOutcome::Discharged,
            corresponded,
            active_epoch > 0,
            self.epoch == active_epoch,
            context_complete_9(expected_context),
            self.context == *expected_context,
            revoked_digests.contains(&self.discharge_sha256),
        ) {
            Verdict::Safe
        } else {
            Verdict::Unknown
        }
    }

    /// Join a caller's own verdict with this obligation's fail-closed contribution.
    /// `Discharged` cannot rescue an `Unknown`, `Pending`, or `Unsafe` caller.
    pub fn compose_verdict(
        &self,
        caller_verdict: Verdict,
        correspondence: Option<&SourceCorrespondence>,
        expected_context: &Context,
        active_epoch: u64,
        revoked_digests: &BTreeSet<String>,
    ) -> Verdict {
        caller_verdict.join(self.verdict_contribution(
            correspondence,
            expected_context,
            active_epoch,
            revoked_digests,
        ))
    }
}

/// Sealed receipt that a [`CheckedDischarge`]'s held antecedent evidence
/// corresponds to the C source, the library prose and the environment in its
/// exact Context, over every feasible program path. It is the only way a
/// discharge contributes `Safe`.
///
/// It has no public constructor, no `Deserialize`, and no producer in this
/// crate: the independent source/prose/environment/feasible-path checker is
/// the open remainder of `PREMISE-FLOW-PRODUCTION-DISCHARGE`. Until a producer
/// lands, every contribution is `Unknown`.
///
/// ```compile_fail
/// let _: qcore_contract::premise_flow_consumer::SourceCorrespondence =
///     serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceCorrespondence {
    discharge_sha256: String,
    context: Context,
}

/// Pure Safe-admission decision behind [`CheckedDischarge::verdict_contribution`].
/// Mirrors `QCore.PremiseFlowConsumer.safeAdmitted`; bound by the
/// `safe_admission` decision-vector table.
pub fn safe_admitted(
    discharged: bool,
    corresponded: bool,
    active_epoch_positive: bool,
    epoch_matches: bool,
    context_complete: bool,
    context_matches: bool,
    revoked: bool,
) -> bool {
    discharged
        && corresponded
        && active_epoch_positive
        && epoch_matches
        && context_complete
        && context_matches
        && !revoked
}

/// Pure outcome classification behind [`consume`]. Any refuted antecedent or
/// obligation wins; otherwise `Discharged` needs every obligation family
/// discharged; anything else stays `Open`. Mirrors
/// `QCore.PremiseFlowConsumer.classifyFlags`; bound by the `classify`
/// decision-vector table.
pub fn classify_outcome(
    any_refuted: bool,
    flow_supported: bool,
    guards_discharged: bool,
    alternatives_discharged: bool,
    terminals_discharged: bool,
) -> CheckedOutcome {
    if any_refuted {
        CheckedOutcome::Refuted
    } else if flow_supported && guards_discharged && alternatives_discharged && terminals_discharged
    {
        CheckedOutcome::Discharged
    } else {
        CheckedOutcome::Open
    }
}

/// Sealed versioned invalidation receipt. No `Deserialize`, no unchecked constructor.
///
/// ```compile_fail
/// let _: qcore_contract::premise_flow_consumer::InvalidationReceipt =
///     serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InvalidationReceipt {
    version: u32,
    retired_discharge_sha256: String,
    prior_epoch: u64,
    new_epoch: u64,
    context: Context,
    changed_symbols: Vec<String>,
    symbols_requiring_recheck: Vec<String>,
    affected_guard_indices: Vec<usize>,
    affected_alternative_indices: Vec<usize>,
    affected_terminal_indices: Vec<usize>,
    post_invalidation_outcome: CheckedOutcome,
}

impl InvalidationReceipt {
    pub fn retired_discharge_sha256(&self) -> &str {
        &self.retired_discharge_sha256
    }
    pub fn prior_epoch(&self) -> u64 {
        self.prior_epoch
    }
    pub fn new_epoch(&self) -> u64 {
        self.new_epoch
    }
    pub fn context(&self) -> &Context {
        &self.context
    }
    pub fn changed_symbols(&self) -> &[String] {
        &self.changed_symbols
    }
    pub fn symbols_requiring_recheck(&self) -> &[String] {
        &self.symbols_requiring_recheck
    }
    pub fn affected_guard_indices(&self) -> &[usize] {
        &self.affected_guard_indices
    }
    pub fn affected_alternative_indices(&self) -> &[usize] {
        &self.affected_alternative_indices
    }
    pub fn affected_terminal_indices(&self) -> &[usize] {
        &self.affected_terminal_indices
    }
    pub fn post_invalidation_outcome(&self) -> CheckedOutcome {
        self.post_invalidation_outcome
    }
}

/// Extract and structurally validate the inline guarded decomposition for one
/// declaration from its contract source without exposing frontend internals.
pub fn inline_from_source(
    source: &str,
    declaration: &str,
    graph: &Graph,
) -> Result<Inline, String> {
    let parsed =
        qcore_frontend::frontend::parse_source_program(source).map_err(|e| e.to_string())?;
    let matching: Vec<_> = parsed
        .declarations
        .iter()
        .filter(|d| d.value.name == declaration)
        .collect();
    if matching.len() != 1 {
        return Err("premise-flow-consumer: declaration not uniquely present in source".into());
    }
    guarded_decomposition::declaration(&matching[0].value, graph)?
        .ok_or_else(|| "premise-flow-consumer: guarded decomposition absent".into())
}

/// Every one of the nine `Context` coordinates must be non-empty (no whitespace-only).
pub fn context_complete_9(c: &Context) -> bool {
    [
        &c.artifact,
        &c.property,
        &c.semantic_profile,
        &c.scope,
        &c.bounds,
        &c.assumptions,
        &c.source_identity,
        &c.build_identity,
        &c.evidence_version,
    ]
    .iter()
    .all(|s| !s.trim().is_empty())
}

fn digest_json<T: Serialize>(value: &T) -> Result<String, String> {
    Ok(qcore_schemas::sha256_hex(
        &serde_json::to_vec(value).map_err(|e| e.to_string())?,
    ))
}

fn eval_flow_expr(
    expr: &Expr,
    entries: &BTreeMap<String, Expr>,
    values: &BTreeMap<String, Disposition>,
) -> Disposition {
    use qcore_core::{hypothesis::Disposition as K, premise_flow as core};
    let to = |s| match s {
        Disposition::Open => K::Open,
        Disposition::Supported => K::Supported,
        Disposition::Refuted => K::Refuted,
    };
    let from = |s| match s {
        K::Open => Disposition::Open,
        K::Supported => Disposition::Supported,
        K::Refuted => Disposition::Refuted,
    };
    match expr {
        Expr::Atom { atom } => values.get(atom).copied().unwrap_or(Disposition::Open),
        // `premise_flow::declaration` admits only acyclic, resolved references;
        // an unresolved one still fails closed to `Open` rather than panicking.
        Expr::Flow { flow } => entries
            .get(flow)
            .map_or(Disposition::Open, |e| eval_flow_expr(e, entries, values)),
        Expr::And { left, right } => from(core::and(
            to(eval_flow_expr(left, entries, values)),
            to(eval_flow_expr(right, entries, values)),
        )),
        Expr::Or { left, right } => from(core::or(
            to(eval_flow_expr(left, entries, values)),
            to(eval_flow_expr(right, entries, values)),
        )),
        Expr::Except { left, right } => from(core::except(
            to(eval_flow_expr(left, entries, values)),
            to(eval_flow_expr(right, entries, values)),
        )),
        Expr::Terminal { left, right } => from(
            core::terminal(
                to(eval_flow_expr(left, entries, values)),
                to(eval_flow_expr(right, entries, values)),
            )
            .0,
        ),
    }
}

/// Total-or-reject checked semantic consumer for a bounded production declaration.
pub fn consume(input: &ConsumerInput<'_>) -> Result<CheckedDischarge, String> {
    if input.epoch == 0 {
        return Err("premise-flow-consumer: epoch must be nonzero".into());
    }
    if !input.target.is_frozen_production_target() {
        return Err("premise-flow-consumer: target outside frozen production scope".into());
    }
    if !context_complete_9(input.held_context) || input.held_context != input.presented_context {
        return Err("premise-flow-consumer: incomplete or foreign 9-coordinate Context".into());
    }

    // 1. Exact whole-source identity check.
    let source = input
        .sources
        .get(&input.target.module)
        .ok_or("premise-flow-consumer: missing target source module")?;
    let actual_source_sha256 = qcore_schemas::sha256_hex(source.as_bytes());
    if actual_source_sha256 != input.expected_source_sha256 {
        return Err("premise-flow-consumer: source digest mismatch".into());
    }

    // 2. Fresh hypothesis graph replay and legacy interpreted preservation check.
    let graphs = match input.target.view {
        View::Resource => hypothesis::replay(input.sources)?,
        View::Bounds => crate::bounds_hypotheses::replay(input.sources)?,
        View::Model => crate::bounds_hypotheses::replay_model(input.sources)?,
    };
    let graph = graphs
        .get(&input.target.declaration)
        .ok_or("premise-flow-consumer: missing declaration graph")?;
    if graph != input.expected_graph {
        return Err("premise-flow-consumer: graph mismatch".into());
    }
    let actual_graph_sha256 = hypothesis::digest(graph)?;
    if actual_graph_sha256 != input.expected_graph_sha256 {
        return Err("premise-flow-consumer: graph digest mismatch".into());
    }

    // Verify legacy contract loader, premises, and ABI signatures stay intact.
    if input.target.view == View::Resource {
        let _contracts = contract_loader::load_resource_contract_sources(input.sources)?;
        let premises = contract_loader::declaration_premises(input.sources)?;
        let _abis = contract_loader::declared_abi_signatures(input.sources)?;
        let decl_premises = premises
            .get(&input.target.declaration)
            .ok_or("premise-flow-consumer: legacy declaration premises absent")?;
        if !decl_premises
            .iter()
            .any(|p| p.name == input.target.root_premise)
        {
            return Err("premise-flow-consumer: legacy root premise absent".into());
        }
    }

    // 3. Replay declaration flow-v1 entries and verify exact eligible atom domain.
    let parsed =
        qcore_frontend::frontend::parse_source_program(source).map_err(|e| e.to_string())?;
    let matching: Vec<_> = parsed
        .declarations
        .iter()
        .filter(|d| d.value.name == input.target.declaration)
        .collect();
    if matching.len() != 1 {
        return Err("premise-flow-consumer: declaration not uniquely present in module".into());
    }
    let flow_entries = premise_flow::declaration(&matching[0].value, graph)?;
    let flow_deps = premise_flow::dependencies(&flow_entries, graph)?;
    let flow_expr = flow_entries
        .get(&input.target.flow_entry)
        .ok_or("premise-flow-consumer: missing target flow entry")?;
    let atom_dependencies = flow_deps[&input.target.flow_entry].clone();
    let actual_atom_set: BTreeSet<String> = atom_dependencies.iter().cloned().collect();
    if actual_atom_set != input.target.eligible_atoms {
        return Err("premise-flow-consumer: flow atom domain differs from frozen scope".into());
    }

    // 4. Replay inline guarded decomposition and verify exact eligible symbol domain.
    if input.expected_guarded.entry != input.target.guarded_entry {
        return Err("premise-flow-consumer: guarded entry mismatch".into());
    }
    let lowered = guarded_decomposition::replay_inline(
        input.target.view,
        input.sources,
        &input.target.module,
        &input.target.declaration,
        graph,
        input.expected_guarded,
    )?;
    let actual_guarded_set: BTreeSet<String> = lowered.bindings().keys().cloned().collect();
    if actual_guarded_set != input.target.eligible_guarded_symbols {
        return Err(
            "premise-flow-consumer: guarded symbol domain differs from frozen scope".into(),
        );
    }

    // 5. Validate complete, observed, exact-context atom evidence.
    let mut atom_values = BTreeMap::new();
    for ev in input.atom_evidence {
        if !input.target.eligible_atoms.contains(&ev.atom)
            || ev.context != *input.held_context
            || ev.warrant != Warrant::Observed
            || ev.reference.trim().is_empty()
            || ev.atom_sha256 != digest_json(&graph.atoms[&ev.atom])?
            || atom_values
                .insert(ev.atom.clone(), ev.disposition)
                .is_some()
        {
            return Err(
                "premise-flow-consumer: invalid, duplicate, foreign, stale, or non-observed atom evidence"
                    .into(),
            );
        }
    }
    if atom_values.len() != input.target.eligible_atoms.len() {
        return Err("premise-flow-consumer: incomplete atom evidence".into());
    }

    // 6. Validate complete, observed, exact-context guarded symbol evidence.
    let mut guarded_values = BTreeMap::new();
    let mut assignments = Vec::with_capacity(input.guarded_evidence.len());
    for ev in input.guarded_evidence {
        if !input.target.eligible_guarded_symbols.contains(&ev.symbol)
            || ev.context != *input.held_context
            || ev.warrant != Warrant::Observed
            || ev.reference.trim().is_empty()
            || ev.symbol_sha256 != lowered.symbol_sha256(&ev.symbol)?
            || guarded_values
                .insert(ev.symbol.clone(), ev.disposition)
                .is_some()
        {
            return Err(
                "premise-flow-consumer: invalid, duplicate, foreign, stale, or non-observed guarded evidence"
                    .into(),
            );
        }
        // Shared prerequisite atoms must agree between atom and guarded evidence.
        if let Some(&atom_disp) = atom_values.get(&ev.symbol)
            && atom_disp != ev.disposition
        {
            return Err(
                "premise-flow-consumer: atom and guarded symbol dispositions disagree".into(),
            );
        }
        assignments.push(guarded_decomposition::Assignment {
            symbol: ev.symbol.clone(),
            symbol_sha256: ev.symbol_sha256.clone(),
            context: ev.context.clone(),
            disposition: ev.disposition,
            warrant: ev.warrant,
        });
    }
    if guarded_values.len() != input.target.eligible_guarded_symbols.len() {
        return Err("premise-flow-consumer: incomplete guarded symbol evidence".into());
    }

    // 7. Evaluate flow and guarded obligations.
    let flow_disposition = eval_flow_expr(flow_expr, &flow_entries, &atom_values);
    let evaluated = guarded_decomposition::evaluate_proposed(
        &lowered,
        input.held_context,
        input.presented_context,
        &assignments,
    )?;

    // 8. Total-or-reject outcome classification.
    let any_refuted = flow_disposition == Disposition::Refuted
        || evaluated.guards.contains(&Status::Refuted)
        || evaluated.alternatives.contains(&Status::Refuted)
        || evaluated.terminal_postconditions.contains(&Status::Refuted);

    let guards_discharged =
        lowered
            .guards()
            .iter()
            .zip(&evaluated.guards)
            .all(|(clause, status)| match clause {
                Clause::Enable { .. } => *status == Status::Satisfied,
                Clause::Forbid { .. } => *status == Status::Inactive,
                _ => false,
            });
    let alternatives_discharged = !evaluated.alternatives.is_empty()
        && evaluated
            .alternatives
            .iter()
            .all(|s| *s == Status::Satisfied);
    let terminals_discharged = evaluated
        .terminal_postconditions
        .iter()
        .all(|s| matches!(s, Status::Satisfied | Status::Inactive))
        && evaluated
            .terminal_postconditions
            .contains(&Status::Satisfied);

    let outcome = classify_outcome(
        any_refuted,
        flow_disposition == Disposition::Supported,
        guards_discharged,
        alternatives_discharged,
        terminals_discharged,
    );

    let discharge_sha256 = digest_json(&(
        1u32,
        input.epoch,
        &input.target.module,
        &input.target.declaration,
        input.target.view,
        &input.target.root_premise,
        &input.target.flow_entry,
        &input.target.guarded_entry,
        &actual_source_sha256,
        &actual_graph_sha256,
        input.held_context,
        outcome,
        flow_disposition,
        &atom_dependencies,
        &evaluated.dependencies,
    ))?;

    Ok(CheckedDischarge {
        version: 1,
        epoch: input.epoch,
        module: input.target.module.clone(),
        declaration: input.target.declaration.clone(),
        view: input.target.view,
        root_premise: input.target.root_premise.clone(),
        flow_entry: input.target.flow_entry.clone(),
        guarded_entry: input.target.guarded_entry.clone(),
        source_sha256: actual_source_sha256,
        graph_sha256: actual_graph_sha256,
        context: input.held_context.clone(),
        outcome,
        flow_disposition,
        guard_statuses: evaluated.guards,
        alternative_statuses: evaluated.alternatives,
        terminal_statuses: evaluated.terminal_postconditions,
        atom_dependencies,
        guarded_dependencies: evaluated.dependencies,
        discharge_sha256,
        lowered,
    })
}

/// Versioned invalidation / retirement rule with exact-context protection and
/// transitive dependent recheck propagation. Never flips a retired obligation
/// to `Refuted` or `Unsafe`.
pub fn invalidate(
    discharge: &CheckedDischarge,
    presented_context: &Context,
    next_epoch: u64,
    changed_symbols: &[String],
) -> Result<InvalidationReceipt, String> {
    if !context_complete_9(presented_context) || *presented_context != discharge.context {
        return Err("premise-flow-consumer: invalidation context mismatch".into());
    }
    if next_epoch <= discharge.epoch {
        return Err("premise-flow-consumer: invalidation epoch must strictly advance".into());
    }
    if changed_symbols.is_empty() {
        return Err("premise-flow-consumer: invalidation requires at least one symbol".into());
    }
    let impact = guarded_decomposition::affected_obligations(
        &discharge.lowered,
        &discharge.context,
        presented_context,
        changed_symbols,
    )?;
    Ok(InvalidationReceipt {
        version: 1,
        retired_discharge_sha256: discharge.discharge_sha256.clone(),
        prior_epoch: discharge.epoch,
        new_epoch: next_epoch,
        context: discharge.context.clone(),
        changed_symbols: changed_symbols.to_vec(),
        symbols_requiring_recheck: impact.symbols_requiring_recheck,
        affected_guard_indices: impact.guard_indices,
        affected_alternative_indices: impact.alternative_indices,
        affected_terminal_indices: impact.terminal_indices,
        post_invalidation_outcome: CheckedOutcome::Open,
    })
}
