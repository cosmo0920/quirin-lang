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

//! Linker-like SCC-ordered function-by-function auditor over binary `.qc`
//! fragments.
//!
//! Stage 2 & 3 of the linker-like audit pipeline:
//! - **Plan (Stage 2):** Read only compact [`UnitFragmentManifest`] files
//!   (never function bodies or ASTs) and construct a callee-before-caller
//!   strongly connected component (SCC) schedule via [`AuditPlan`]. Cross-unit
//!   edges are admitted **only** through an explicit [`ExternalLinkPremise`];
//!   matching names across translation units are never guessed.
//! - **Audit (Stage 3):** Iterate one SCC at a time, loading only that SCC's
//!   binary `.qc` [`FunctionFragment`]s from [`BinaryFragmentStore`], supplying
//!   declared contracts plus compact validated summaries of already-audited
//!   direct callees, recording compact verdicts/summaries, and immediately
//!   dropping all loaded CFGs/tokens before moving to the next SCC.
//! - **Surgical Relink:** When a function body refutes its own declared
//!   contract, withdraw that contract and re-audit **only** the SCCs that
//!   transitively call or reference the refuted symbol — never the entire
//!   corpus.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use qcore_schemas::contract::{ResourceContracts, ResourceFunctionContract};
use qcore_schemas::contract_refutation::{ContractRefutation, RefutationTable, insert_refutation};
use qcore_schemas::verdict::Verdict;
use serde::{Deserialize, Serialize};

use crate::audit_ir::{AuditPlan, FunctionId};
use crate::audit_ir_store::ObjectId;
use crate::diagnostic_presentation::{DiagnosticPresentation, LineSpace, diagnostic_description};
use crate::fragment_link_standing::{
    CalleeExportStanding, CallerLinkExpectation, DerivedLinkStanding, LinkStandingVerdict,
    LinkedCall, check_linked_call,
};
use crate::fragment_link_target::{TargetContracts, component_target};
use crate::function_fragment::{
    BinaryFragmentStore, FragmentToken, FunctionFragment, FunctionLinkage, UnitFragmentManifest,
    UnitIdentity,
};
use crate::legacy_c::{
    AnalysisStatus, CCompilerDialect, analyze_legacy_c_translation_unit_selected_partial,
};

/// Explicit, conditional external-linkage resolution premise (`symbol -> home unit`).
/// Absent entries stay fail-closed (never inferred by matching names across TUs).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalLinkPremise {
    pub premise: String,
    pub homes: BTreeMap<String, String>,
}

impl ExternalLinkPremise {
    pub fn home_for(&self, symbol: &str) -> Option<&str> {
        self.homes.get(symbol).map(String::as_str)
    }
}

/// Metadata for one function scheduled in a [`LinkPlan`]. Contains no body or CFG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedFunction {
    pub qualified_name: String,
    pub unit_label: String,
    pub unit_identity: UnitIdentity,
    pub function: String,
    pub linkage: FunctionLinkage,
    pub definition_line: usize,
    pub direct_callees: Vec<String>,
    pub fragment_id: ObjectId,
    /// The unit's target (card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET).
    pub target: Option<String>,
}

/// Manifest-only link plan built over a set of translation units.
pub struct LinkPlan {
    plan: AuditPlan,
    functions: BTreeMap<String, PlannedFunction>,
    /// Map from `FunctionId` (in `plan`) -> index in `plan.components()`.
    component_of: Vec<usize>,
    /// Index of every function that directly mentions a given C symbol name
    /// (used for surgical caller-only relinking when a declared contract is refuted).
    symbol_callers: BTreeMap<String, Vec<usize>>,
    unit_count: usize,
    /// Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET: every premised
    /// cross-unit call the plan has no edge for, by caller, with its reason.
    link_refusals: BTreeMap<String, Vec<LinkStandingVerdict>>,
}

impl LinkPlan {
    /// Build a callee-before-caller SCC plan from unit manifests alone (no
    /// function bodies or CFGs are read).
    pub fn from_manifests(
        manifests: &[UnitFragmentManifest],
        premise: &ExternalLinkPremise,
    ) -> Result<Self, String> {
        Self::with_context(manifests, premise, &LinkContext::default())
    }

    /// [`Self::from_manifests`] with an edge only for a cross-unit call whose
    /// link standing `ctx` admits. The check precedes the plan because the
    /// members of one component are analysed together, by name: a refused edge
    /// may neither import a summary nor join two units into one component.
    pub fn with_context(
        manifests: &[UnitFragmentManifest],
        premise: &ExternalLinkPremise,
        ctx: &LinkContext,
    ) -> Result<Self, String> {
        let mut functions = BTreeMap::new();
        let mut unit_defs: BTreeMap<&str, BTreeMap<&str, String>> = BTreeMap::new();
        let mut external_defs: BTreeMap<(&str, &str), String> = BTreeMap::new();

        for manifest in manifests {
            let unit = manifest.unit_identity.unit_label.as_str();
            let defs = unit_defs.entry(unit).or_default();
            for entry in &manifest.functions {
                let qualified = qualify(unit, &entry.function);
                if functions.contains_key(&qualified) {
                    return Err(format!("duplicate function in link plan: {qualified}"));
                }
                defs.insert(entry.function.as_str(), qualified.clone());
                if entry.linkage == FunctionLinkage::External {
                    external_defs.insert((unit, entry.function.as_str()), qualified.clone());
                }
                functions.insert(
                    qualified.clone(),
                    PlannedFunction {
                        qualified_name: qualified,
                        unit_label: unit.to_owned(),
                        unit_identity: manifest.unit_identity.clone(),
                        function: entry.function.clone(),
                        linkage: entry.linkage,
                        definition_line: entry.definition_line,
                        direct_callees: entry.direct_callees.clone(),
                        fragment_id: entry.fragment_id.clone(),
                        target: manifest.link_unit.target.clone(),
                    },
                );
            }
        }

        let definitions = external_definitions(manifests);
        let targets = manifests
            .iter()
            .map(|manifest| {
                (
                    manifest.unit_identity.unit_label.as_str(),
                    manifest.link_unit.target.as_deref(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let mut link_refusals: BTreeMap<String, Vec<LinkStandingVerdict>> = BTreeMap::new();
        let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (qualified, planned) in &functions {
            let mut edges = BTreeSet::new();
            let same_unit = unit_defs.get(planned.unit_label.as_str());
            for callee in &planned.direct_callees {
                // 1. Prefer same-unit definition (C lexical/TU scope).
                if let Some(target) = same_unit.and_then(|m| m.get(callee.as_str())) {
                    edges.insert(target.clone());
                    continue;
                }
                // 2. Cross-unit edge ONLY when explicitly named by the link premise,
                //    exported with external linkage by that home unit, and
                //    admitted by the caller's link standing.
                let Some(home_unit) = premise.home_for(callee) else {
                    if let Some(derived) = ctx.derived_standing.as_deref() {
                        if !derived.artifact_verified {
                            link_refusals.entry(qualified.clone()).or_default().push(
                                LinkStandingVerdict::RefusedDerivedStanding {
                                    callee: callee.clone(),
                                    reason: derived.artifact_refusal.clone().unwrap_or_else(|| {
                                        "link resolution artifact digests did not verify".to_owned()
                                    }),
                                },
                            );
                        } else if let Some(reason) = derived.symbol_refusals.get(callee) {
                            link_refusals.entry(qualified.clone()).or_default().push(
                                LinkStandingVerdict::RefusedDerivedStanding {
                                    callee: callee.clone(),
                                    reason: reason.clone(),
                                },
                            );
                        }
                    }
                    continue;
                };
                let home = external_defs.get(&(home_unit, callee.as_str()));
                if home.is_none() && !ctx.enforce_link_standing {
                    continue;
                }
                let unread = CallerLinkExpectation {
                    callee: callee.clone(),
                    declared_signature: None,
                    config_id: String::new(),
                };
                let caller_target = planned.target.as_deref();
                let standing = check_linked_call(
                    &LinkedCall {
                        caller_unit: &planned.unit_label,
                        caller_target,
                        expectation: ctx
                            .caller_expectations
                            .get(&(planned.unit_label.clone(), callee.clone()))
                            .unwrap_or(&unread),
                        home_unit: Some(home_unit),
                        // A home no unit is has no target of its own to differ.
                        home_target: targets.get(home_unit).copied().unwrap_or(caller_target),
                        export: ctx
                            .link_exports
                            .get(&(home_unit.to_owned(), callee.clone())),
                        definitions: definitions.get(callee).map_or(&[], Vec::as_slice),
                        derived_standing: ctx.derived_standing.as_deref(),
                    },
                    ctx.enforce_link_standing,
                );
                match home {
                    Some(home) if standing.is_admitted() => {
                        edges.insert(home.clone());
                    }
                    _ if standing.is_admitted() => {}
                    _ => link_refusals
                        .entry(qualified.clone())
                        .or_default()
                        .push(standing),
                }
            }
            graph.insert(qualified.clone(), edges);
        }

        let plan = AuditPlan::from_call_graph(graph);
        let body_count = plan.bodies().count();
        let mut component_of = vec![0usize; body_count];
        for (comp_idx, component) in plan.components().iter().enumerate() {
            for member in component.members() {
                if let Some(id_idx) = function_id_index(&plan, *member) {
                    component_of[id_idx] = comp_idx;
                }
            }
        }

        let mut symbol_callers: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (comp_idx, component) in plan.components().iter().enumerate() {
            for member in component.members() {
                if let Some(qname) = plan.name(*member)
                    && let Some(planned) = functions.get(qname)
                {
                    for callee in &planned.direct_callees {
                        let list = symbol_callers.entry(callee.clone()).or_default();
                        if list.last().copied() != Some(comp_idx) {
                            list.push(comp_idx);
                        }
                    }
                }
            }
        }

        Ok(Self {
            plan,
            functions,
            component_of,
            symbol_callers,
            unit_count: manifests.len(),
            link_refusals,
        })
    }

    pub fn audit_plan(&self) -> &AuditPlan {
        &self.plan
    }

    pub fn unit_count(&self) -> usize {
        self.unit_count
    }

    pub fn function_count(&self) -> usize {
        self.functions.len()
    }

    pub fn component_count(&self) -> usize {
        self.plan.components().len()
    }

    /// Return all component indices that transitively depend on `seed_components`
    /// (sorted in topological callee-before-caller order).
    pub fn transitive_caller_components(&self, seed_components: &[usize]) -> Vec<usize> {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        for &comp in seed_components {
            if visited.insert(comp) {
                queue.push_back(comp);
            }
        }
        while let Some(comp_idx) = queue.pop_front() {
            let Some(component) = self.plan.components().get(comp_idx) else {
                continue;
            };
            for &member in component.members() {
                if let Some(callers) = self.plan.callers(member) {
                    for &caller in callers {
                        if let Some(caller_idx) = function_id_index(&self.plan, caller) {
                            let caller_comp = self.component_of[caller_idx];
                            if visited.insert(caller_comp) {
                                queue.push_back(caller_comp);
                            }
                        }
                    }
                }
            }
        }
        // `AuditPlan::components()` is already in callee-before-caller topological
        // order, so `BTreeSet` iteration yields valid topological relink order.
        visited.into_iter().collect()
    }

    /// Partition a sorted slice of component indices (in callee-before-caller
    /// topological order) into independent topological levels so every SCC in
    /// the same level can be audited/relinked in parallel without data races.
    pub fn topological_levels(&self, components: &[usize]) -> Vec<Vec<usize>> {
        if components.is_empty() {
            return Vec::new();
        }
        let mut level_of: BTreeMap<usize, usize> = BTreeMap::new();
        let mut max_level = 0usize;
        for &comp_idx in components {
            let mut my_level = 0usize;
            if let Some(component) = self.plan.components().get(comp_idx) {
                for &member in component.members() {
                    if let Some(callees) = self.plan.callees(member) {
                        for &callee in callees {
                            if let Some(callee_idx) = function_id_index(&self.plan, callee) {
                                let callee_comp = self.component_of[callee_idx];
                                if callee_comp != comp_idx
                                    && let Some(&dep_level) = level_of.get(&callee_comp)
                                {
                                    my_level = my_level.max(dep_level + 1);
                                }
                            }
                        }
                    }
                }
            }
            level_of.insert(comp_idx, my_level);
            max_level = max_level.max(my_level);
        }
        let mut levels = vec![Vec::new(); max_level + 1];
        for &comp_idx in components {
            let lvl = level_of[&comp_idx];
            levels[lvl].push(comp_idx);
        }
        levels
    }
}

/// The units that define each symbol with external linkage, by symbol.
pub(crate) fn external_definitions(
    manifests: &[UnitFragmentManifest],
) -> BTreeMap<String, Vec<String>> {
    let mut definitions: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for manifest in manifests {
        let unit = manifest.unit_identity.unit_label.as_str();
        let external = manifest
            .functions
            .iter()
            .filter(|entry| {
                entry.linkage == FunctionLinkage::External
                    && !manifest.link_exports.contains_key(&entry.function)
            })
            .map(|entry| &entry.function)
            .chain(
                manifest
                    .link_exports
                    .iter()
                    .filter(|(_, export)| export.external_linkage)
                    .map(|(symbol, _)| symbol),
            );
        for symbol in external {
            definitions.entry(symbol.clone()).or_default().insert(unit);
        }
    }
    definitions
        .into_iter()
        .map(|(symbol, units)| (symbol, units.into_iter().map(str::to_owned).collect()))
        .collect()
}

/// Compact diagnostic retained per audited function (no CFG or AST retained).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedDiagnostic {
    pub line: usize,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentation: Option<DiagnosticPresentation>,
}

impl LinkedDiagnostic {
    fn typed(
        audit: &crate::function_fragment::TypedFunctionAudit,
    ) -> impl Iterator<Item = Self> + '_ {
        audit
            .diagnostics
            .iter()
            .enumerate()
            .map(|(index, (line, message))| Self {
                line: *line,
                message: message.clone(),
                presentation: Some(audit.presentations.get(index).cloned().unwrap_or_else(|| {
                    DiagnosticPresentation {
                        line_space: LineSpace::Preprocessed,
                        site: crate::legacy_c::unlocated_site(*line),
                        description: message.clone(),
                        snippet: None,
                    }
                })),
            })
    }

    pub fn display(&self) -> String {
        match &self.presentation {
            Some(p) => {
                let mut text = format!("{}: {}", p.site, p.description);
                if let Some(snippet) = &p.snippet {
                    text.push_str(&format!(" | {snippet}"));
                }
                text
            }
            // A component cached before display coordinates were persisted may have been
            // reconstructed from tokens or analysed from a complete translation unit.
            None => format!("internal line {}: {}", self.line, self.message),
        }
    }
}

/// Compact per-function audit result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedFunctionVerdict {
    pub unit_label: String,
    pub function: String,
    pub verdict: Verdict,
    pub diagnostics: Vec<LinkedDiagnostic>,
    pub inferred_summary: Option<ResourceFunctionContract>,
    pub refutations: Vec<String>,
}

/// Per-function leaf nested under each unit in [`LinkedUnitSummary`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedUnitFunctionLeaf {
    /// Unresolved source obligations, independent of the custody verdict.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_observations: Vec<crate::index_extent::source_observations::SourceObservation>,
    pub verdict: Verdict,
    pub diagnostics: Vec<LinkedDiagnostic>,
    pub refutations: Vec<String>,
}

/// Compact per-unit summary produced by folding its function verdicts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedUnitSummary {
    pub unit_label: String,
    pub source_path: String,
    pub verdict: Verdict,
    pub function_count: usize,
    pub safe_count: usize,
    pub pending_count: usize,
    pub unknown_count: usize,
    pub unsafe_count: usize,
    /// Audited function leaves belonging to this unit, keyed by function name.
    pub functions: BTreeMap<String, LinkedUnitFunctionLeaf>,
    /// Card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT (rule 110): the reason of the
    /// standard per-unit publication this unit's verdict is floored by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_reason: Option<String>,
}

/// Execution telemetry proving bounded function-unit residency and surgical relinking.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkAuditStats {
    pub unit_count: usize,
    pub function_count: usize,
    pub component_count: usize,
    /// Maximum number of binary `.qc` fragments resident in RAM simultaneously
    /// (bounded by the largest SCC size, typically 1).
    pub peak_loaded_fragments: usize,
    /// Total number of `.qc` fragment loads across initial audit + surgical relinks.
    pub total_fragment_loads: usize,
    /// Number of SCC components re-audited due to surgical caller-only relinking.
    pub relinked_components: usize,
    /// Number of individual functions re-audited due to surgical relinking.
    pub relinked_functions: usize,
    /// Number of SCC components reused from binary `.qc` symbol-level verdict cache
    /// (without loading function bodies or running the analyzer).
    pub cached_components: usize,
    /// Number of individual functions reused from the binary `.qc` verdict cache.
    pub cached_functions: usize,
    /// Per-verdict function totals across the run.
    #[serde(default)]
    pub safe_functions: usize,
    #[serde(default)]
    pub pending_functions: usize,
    #[serde(default)]
    pub unknown_functions: usize,
    #[serde(default)]
    pub unsafe_functions: usize,
}

/// Qualified function names grouped by verdict for immediate inspection in JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerdictBuckets {
    #[serde(rename = "Safe")]
    pub safe: Vec<String>,
    #[serde(rename = "Pending")]
    pub pending: Vec<String>,
    #[serde(rename = "Unknown")]
    pub unknown: Vec<String>,
    #[serde(rename = "Unsafe")]
    pub unsafe_functions: Vec<String>,
}

/// Run-wide facts and Rule 40 link-standing metadata supplied to
/// [`link_audit_with_context`] (`LINKER-RUN-MEMBER-FACTS`, `LINKER-SYNC-CENSUS`,
/// `LINKER-LINK-STANDING`).
#[derive(Clone, Debug, Default)]
pub struct LinkContext {
    pub member_facts: Option<Arc<crate::member_run_facts::RunMemberFacts>>,
    pub sync_facts: Option<Arc<crate::sync_run_facts::RunSyncFacts>>,
    /// Per-`(unit_label, symbol)` exported standing metadata for Rule 40.
    pub link_exports: BTreeMap<(String, String), CalleeExportStanding>,
    /// Per-`(caller_unit, callee_symbol)` declared expectation metadata for Rule 40.
    pub caller_expectations: BTreeMap<(String, String), CallerLinkExpectation>,
    /// When `true`, every cross-unit summary import must pass all of
    /// [`check_linked_call`]'s conditions or be refused fail-closed. Without
    /// it only the units' targets must agree.
    pub enforce_link_standing: bool,
    /// Card `FRAGMENT-PARTIAL-LINK`: opt-in selective discharge of named
    /// waiting function-symbol obligations. When `true`, a row whose Stage 1
    /// typed audit was non-`Safe` solely because of attributed waiting
    /// function-symbol obligations may discharge to `Safe` once every waiting
    /// callee is resolved through admitted cross-unit link standing and
    /// re-analysis proves `Safe`; all other rows keep the conservative join
    /// `Safe < Pending < Unknown < Unsafe`. Default `false` preserves
    /// byte-identical Rule 110 floor behavior.
    pub enable_partial_link_discharge: bool,
    /// Card `LINKER-LINK-STANDING`: verified rule 40 standing derived from a
    /// `quirin-link-resolution/1` artifact. When `Some` and
    /// `artifact_verified == true`, cross-unit calls are checked against the
    /// artifact's linked/reproduced configurations and per-symbol executable
    /// standing (admitting harmless macro diffs within one executable while
    /// refusing unverified digests, dynamic relocations, and unextracted
    /// duplicates), and admitted cross-unit imports whose Stage 1 non-`Safe`
    /// verdict came solely from attributed waiting function-symbol obligations
    /// may promote to `Safe` once re-analysis proves `Safe`.
    pub derived_standing: Option<Arc<DerivedLinkStanding>>,
    /// Card `LINKER-RUN-MEMBER-FACTS` (rule 12n): `true` when Stage 1
    /// extraction already ran with [`Self::member_facts`] installed (verified
    /// by `member_facts_sha256` in the unit gate digest), so Stage 3 may take
    /// the Clang-typed fast path when no cross-unit import or refutation
    /// requires relinking while still installing `member_facts` on any slow
    /// path. Default `false` forces Stage 3 re-analysis whenever `member_facts`
    /// is present.
    pub stage1_has_member_facts: bool,
    /// Card `LINKER-SYNC-CENSUS`: `true` when Stage 1 extraction already ran
    /// with [`Self::sync_facts`] installed (verified by `sync_facts_sha256` in
    /// the unit gate digest), so Stage 3 may take the Clang-typed fast path
    /// when no cross-unit import or refutation requires relinking while still
    /// installing `sync_facts` on any slow path. Default `false` forces Stage 3
    /// re-analysis whenever `sync_facts` is present.
    pub stage1_has_sync_facts: bool,
    /// Precomputed SHA-256 digest of [`Self::member_facts`] (computed once by
    /// the coordinator) so Stage 2 component caching can key on it in O(1)
    /// without re-serializing `RunMemberFacts` per SCC.
    pub member_facts_digest: Option<String>,
    /// Precomputed SHA-256 digest of [`Self::sync_facts`] (computed once by
    /// the coordinator) so Stage 2 component caching can key on it in O(1).
    pub sync_facts_digest: Option<String>,
    /// Maximum number of worker threads used for level-parallel
    /// SCC linking and surgical relinking (`0` or `1` runs sequentially).
    pub jobs: usize,
    /// When `true` and Pass 1 discovers refuted declarations, skip Pass 2
    /// surgical relinking (used by Phase 1 of `current_route`, which
    /// immediately discards the Phase 1 report and runs Phase 2 under the
    /// refutation table).
    pub skip_surgical_relink_on_refutation: bool,
}

impl LinkContext {
    /// Returns `true` when cross-unit summary imports may promote a function
    /// whose Stage 1 non-`Safe` verdict came solely from attributed waiting
    /// function-symbol obligations (either via opt-in `enable_partial_link_discharge`
    /// or via a verified `quirin-link-resolution/1` `derived_standing`).
    #[must_use]
    pub fn allows_cross_unit_promotion(&self) -> bool {
        self.enable_partial_link_discharge
            || self
                .derived_standing
                .as_deref()
                .is_some_and(|standing| standing.artifact_verified)
    }
}

/// Assemble a run-wide [`LinkContext`] from per-unit [`UnitFragmentManifest`]s.
///
/// Fail-closed rules:
/// - `sync_facts`: merged across all units via [`crate::sync_run_facts::RunSyncFacts::merge_all`]
///   only when `manifests` is non-empty and every manifest has
///   `preprocessing_error.is_none()` and `sync_facts.is_some()`; otherwise `None`.
/// - `member_facts`: when at least one manifest carries `member_facts` and no
///   manifest has a `preprocessing_error`, decodes every present payload and
///   merges via [`crate::member_run_facts::RunMemberFacts::merge_all`] (recording
///   any unit missing `member_facts` as an unscoped unread unit, or failing
///   closed to `None` on any decode error or preprocessing error).
/// - `link_exports` and `caller_expectations`: indexed per
///   `(unit_label, symbol)` across all manifests.
pub fn link_context_from_manifests(
    manifests: &[UnitFragmentManifest],
    enforce_link_standing: bool,
) -> LinkContext {
    let any_preprocessing_error = manifests.iter().any(|m| m.preprocessing_error.is_some());

    let all_sync_complete = !manifests.is_empty()
        && !any_preprocessing_error
        && manifests.iter().all(|m| m.sync_facts.is_some());
    let sync_facts = all_sync_complete.then(|| {
        Arc::new(crate::sync_run_facts::RunSyncFacts::merge_all(
            manifests.iter().filter_map(|m| m.sync_facts.clone()),
        ))
    });

    let any_member_facts = manifests.iter().any(|m| m.member_facts.is_some());
    let member_facts = if any_member_facts && !any_preprocessing_error {
        let mut per_unit = Vec::with_capacity(manifests.len());
        let mut all_decoded = true;
        for manifest in manifests {
            if let Some(bytes) = manifest.member_facts.as_deref() {
                match postcard::from_bytes::<crate::member_run_facts::RunMemberFacts>(bytes) {
                    Ok(facts) => per_unit.push(facts),
                    Err(_) => {
                        all_decoded = false;
                        break;
                    }
                }
            } else {
                let mut unread = BTreeMap::new();
                unread.insert(
                    manifest.unit_identity.unit_label.clone(),
                    "manifest missing member_facts".to_owned(),
                );
                per_unit.push(crate::member_run_facts::RunMemberFacts::new(
                    Vec::new(),
                    unread,
                ));
            }
        }
        all_decoded.then(|| Arc::new(crate::member_run_facts::RunMemberFacts::merge_all(per_unit)))
    } else {
        None
    };

    let mut link_exports = BTreeMap::new();
    let mut caller_expectations = BTreeMap::new();
    for manifest in manifests {
        let unit_label = &manifest.unit_identity.unit_label;
        for (sym, export) in &manifest.link_exports {
            link_exports.insert((unit_label.clone(), sym.clone()), export.clone());
        }
        for exp in manifest.caller_expectations.values().flatten() {
            caller_expectations
                .entry((unit_label.clone(), exp.callee.clone()))
                // Two callers of one unit that do not read one type agree on none.
                .and_modify(|known: &mut CallerLinkExpectation| {
                    if known != exp {
                        known.declared_signature = None;
                    }
                })
                .or_insert_with(|| exp.clone());
        }
    }

    LinkContext {
        member_facts,
        sync_facts,
        link_exports,
        caller_expectations,
        enforce_link_standing,
        enable_partial_link_discharge: false,
        derived_standing: None,
        stage1_has_member_facts: false,
        stage1_has_sync_facts: false,
        member_facts_digest: None,
        sync_facts_digest: None,
        jobs: 1,
        skip_surgical_relink_on_refutation: false,
    }
}

/// Assemble a [`LinkContext`] backed by a `quirin-link-resolution/1`
/// [`DerivedLinkStanding`] (card `LINKER-LINK-STANDING`). Always enforces
/// link standing.
pub fn link_context_with_derived_standing(
    manifests: &[UnitFragmentManifest],
    derived_standing: DerivedLinkStanding,
) -> LinkContext {
    let mut ctx = link_context_from_manifests(manifests, true);
    ctx.derived_standing = Some(Arc::new(derived_standing));
    ctx
}

/// Complete output of a linker-like function-by-function audit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkAuditReport {
    pub verdict: Verdict,
    pub stats: LinkAuditStats,
    pub verdict_buckets: VerdictBuckets,
    pub units: Vec<LinkedUnitSummary>,
    pub functions: BTreeMap<String, LinkedFunctionVerdict>,
    pub refuted_contracts: Vec<String>,
    /// Card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT (rule 110): the refutation
    /// records behind `refuted_contracts`, for the route's second phase.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub refutation_table: RefutationTable,
    /// Per-function consulted symbol set (own name + direct callees) used for
    /// symbol-level restricted contract invalidation.
    pub symbol_dependencies: BTreeMap<String, Vec<String>>,
    /// Card LINKER-LINK-STANDING (rule 40): cross-unit imports refused by
    /// per-caller link-standing verification, keyed by caller qualified name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cross_unit_link_refusals: BTreeMap<String, Vec<LinkStandingVerdict>>,
    /// Card FRAGMENT-SYMBOL-TABLE: what stays undefined after the link. Set by
    /// `link-audit` once every verdict is final; `None` on every other route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undefined_symbols: Option<crate::fragment_symbol_link::UndefinedAfterLink>,
}

/// Execute the SCC-ordered function-by-function linker audit over binary `.qc`
/// fragments stored in `store`.
pub fn link_audit(
    store: &BinaryFragmentStore,
    manifests: &[UnitFragmentManifest],
    base_contracts: &ResourceContracts,
    premise: &ExternalLinkPremise,
) -> Result<LinkAuditReport, String> {
    link_audit_verbose(store, manifests, base_contracts, premise, false)
}

/// Execute the SCC-ordered function-by-function linker audit, emitting live
/// planning, per-SCC auditing, and surgical relinking progress logs to `stderr`
/// when `verbose` is `true`.
pub fn link_audit_verbose(
    store: &BinaryFragmentStore,
    manifests: &[UnitFragmentManifest],
    base_contracts: &ResourceContracts,
    premise: &ExternalLinkPremise,
    verbose: bool,
) -> Result<LinkAuditReport, String> {
    link_audit_with_context(
        store,
        manifests,
        base_contracts,
        premise,
        &LinkContext::default(),
        verbose,
    )
}

/// Execute the SCC-ordered function-by-function linker audit with explicit
/// run-wide member/sync facts and Rule 40 per-caller link-standing context.
pub fn link_audit_with_context(
    store: &BinaryFragmentStore,
    manifests: &[UnitFragmentManifest],
    base_contracts: &ResourceContracts,
    premise: &ExternalLinkPremise,
    ctx: &LinkContext,
    verbose: bool,
) -> Result<LinkAuditReport, String> {
    let plan_started = std::time::Instant::now();
    let link_plan = LinkPlan::with_context(manifests, premise, ctx)?;
    let contracts = TargetContracts::new(
        base_contracts,
        manifests
            .iter()
            .map(|manifest| manifest.link_unit.target.as_deref()),
    );
    let total_components = link_plan.component_count();
    if verbose {
        eprintln!(
            "[link-audit] plan built in {} ms: {} unit(s), {} function(s), {total_components} SCC component(s)",
            plan_started.elapsed().as_millis(),
            link_plan.unit_count(),
            link_plan.function_count(),
        );
    }
    let mut stats = LinkAuditStats {
        unit_count: link_plan.unit_count(),
        function_count: link_plan.function_count(),
        component_count: total_components,
        ..LinkAuditStats::default()
    };

    let mut results: BTreeMap<String, LinkedFunctionVerdict> = BTreeMap::new();
    let mut inferred_summaries: BTreeMap<String, ResourceFunctionContract> = BTreeMap::new();
    let mut refutation_table = RefutationTable::new();
    let mut newly_refuted_symbols: Vec<String> = Vec::new();
    let cross_unit_link_refusals = reported_refusals(&link_plan, &contracts);
    let cache_ctx = ComponentCacheContext::from_link_context(ctx)?;
    let worker_jobs = ctx.jobs.max(1);

    // Pass 1: Level-parallel callee-before-caller SCC order,
    // loading at most `worker_jobs` SCCs concurrently and folding results
    // strictly in deterministic SCC order after each level.
    let all_components: Vec<usize> = (0..total_components).collect();
    let pass1_levels = link_plan.topological_levels(&all_components);
    let mut completed_sccs = 0usize;
    for level in pass1_levels {
        let level_outcomes = run_level_parallel(&level, worker_jobs, |comp_idx| {
            audit_single_component(
                store,
                &link_plan,
                comp_idx,
                &contracts,
                ctx,
                &cache_ctx,
                &refutation_table,
                &inferred_summaries,
            )
        })?;
        for (comp_idx, outcome) in level_outcomes {
            completed_sccs += 1;
            if outcome.cached {
                stats.cached_components += 1;
                stats.cached_functions += outcome.cached_functions;
            } else {
                stats.peak_loaded_fragments =
                    stats.peak_loaded_fragments.max(outcome.loaded_fragments);
                stats.total_fragment_loads += outcome.loaded_fragments;
            }
            for (qname, verdict_record) in outcome.verdicts {
                results.insert(qname, verdict_record);
            }
            if verbose {
                let names = component_member_names(&link_plan, comp_idx);
                let mode = if outcome.cached { "cached" } else { "audited" };
                let scc_verdict = component_verdict(&link_plan, comp_idx, &results);
                eprintln!(
                    "[link-audit] scc [{completed_sccs}/{total_components}] {names}: {mode} verdict={scc_verdict:?} ({} ms)",
                    outcome.elapsed_ms,
                );
            }
            // Apply any validated summaries produced by this SCC to the compact
            // summary table for downstream callers.
            for (qname, summary) in outcome.validated_summaries {
                inferred_summaries.insert(qname, summary);
            }
            for (symbol, entries) in outcome.refutations {
                let was_present = refutation_table.contains_key(&symbol);
                for entry in entries {
                    insert_refutation(&mut refutation_table, &symbol, entry);
                }
                if !was_present {
                    if verbose {
                        eprintln!(
                            "[link-audit] refuted declared contract `{symbol}`; queuing transitive callers for surgical relink"
                        );
                    }
                    newly_refuted_symbols.push(symbol);
                }
            }
        }
    }

    // Pass 2 (Surgical Caller-Only Relinking): If any function refuted its own
    // declared contract, re-audit ONLY the transitive caller SCCs of the
    // refuted symbols in level-parallel topological order (skipped when the
    // caller will immediately discard this phase and run Phase 2).
    while !newly_refuted_symbols.is_empty() && !ctx.skip_surgical_relink_on_refutation {
        let refuted_batch_len = newly_refuted_symbols.len();
        let mut seed_components = Vec::new();
        for symbol in newly_refuted_symbols.drain(..) {
            if let Some(callers) = link_plan.symbol_callers.get(&symbol) {
                seed_components.extend(callers.iter().copied());
            }
        }
        seed_components.sort_unstable();
        seed_components.dedup();
        if seed_components.is_empty() {
            break;
        }
        let affected_components = link_plan.transitive_caller_components(&seed_components);
        let affected_len = affected_components.len();
        if verbose {
            eprintln!(
                "[link-audit] surgical relink: re-auditing {affected_len} caller SCC(s) for {refuted_batch_len} refuted contract(s)"
            );
        }
        let relink_levels = link_plan.topological_levels(&affected_components);
        let mut relink_done = 0usize;
        for level in relink_levels {
            let level_outcomes = run_level_parallel(&level, worker_jobs, |comp_idx| {
                audit_single_component(
                    store,
                    &link_plan,
                    comp_idx,
                    &contracts,
                    ctx,
                    &cache_ctx,
                    &refutation_table,
                    &inferred_summaries,
                )
            })?;
            for (comp_idx, outcome) in level_outcomes {
                relink_done += 1;
                let member_count = link_plan.audit_plan().components()[comp_idx]
                    .members()
                    .len();
                stats.relinked_components += 1;
                stats.relinked_functions += member_count;
                if outcome.cached {
                    stats.cached_components += 1;
                    stats.cached_functions += outcome.cached_functions;
                } else {
                    stats.peak_loaded_fragments =
                        stats.peak_loaded_fragments.max(outcome.loaded_fragments);
                    stats.total_fragment_loads += outcome.loaded_fragments;
                }
                for (qname, verdict_record) in outcome.verdicts {
                    results.insert(qname, verdict_record);
                }
                if verbose {
                    let names = component_member_names(&link_plan, comp_idx);
                    let scc_verdict = component_verdict(&link_plan, comp_idx, &results);
                    eprintln!(
                        "[link-audit] relink [{relink_done}/{affected_len}] {names}: verdict={scc_verdict:?} ({} ms)",
                        outcome.elapsed_ms,
                    );
                }
                for (qname, summary) in outcome.validated_summaries {
                    inferred_summaries.insert(qname, summary);
                }
                for (symbol, entries) in outcome.refutations {
                    let was_present = refutation_table.contains_key(&symbol);
                    for entry in entries {
                        insert_refutation(&mut refutation_table, &symbol, entry);
                    }
                    if !was_present {
                        newly_refuted_symbols.push(symbol);
                    }
                }
            }
        }
    }

    // Fold compact per-function verdicts into per-unit and overall verdicts
    // using the exact QCore lattice: Safe < Pending < Unknown < Unsafe.
    let mut overall = Verdict::Safe;
    let mut units = Vec::with_capacity(manifests.len());
    for manifest in manifests {
        let mut unit_verdict = if manifest.preprocessing_error.is_some() {
            Verdict::Unknown
        } else {
            Verdict::Safe
        };
        // Rule 110: never better than the standard per-unit publication,
        // except when verified derived link-resolution standing (or opt-in
        // partial-link discharge) allows attributed waiting obligations to
        // promote and the unit gate carried no unit-level refusal reason or
        // Unsafe verdict.
        if let Some(gate) = &manifest.unit_gate {
            let gate_only_from_function_obligations = ctx.allows_cross_unit_promotion()
                && gate.reason.is_none()
                && gate.verdict != Verdict::Unsafe
                && !manifest.functions.is_empty();
            if !gate_only_from_function_obligations {
                unit_verdict = unit_verdict.join(gate.verdict);
            }
        }
        let mut safe_count = 0usize;
        let mut pending_count = 0usize;
        let mut unknown_count = 0usize;
        let mut unsafe_count = 0usize;
        let mut unit_functions = BTreeMap::new();
        for entry in &manifest.functions {
            let qualified = qualify(&manifest.unit_identity.unit_label, &entry.function);
            let (verdict, diagnostics, refutations) = match results.get(&qualified) {
                Some(r) => (r.verdict, r.diagnostics.clone(), r.refutations.clone()),
                None => (Verdict::Unknown, Vec::new(), Vec::new()),
            };
            match verdict {
                Verdict::Safe => safe_count += 1,
                Verdict::Pending => pending_count += 1,
                Verdict::Unknown => unknown_count += 1,
                Verdict::Unsafe => unsafe_count += 1,
            }
            unit_verdict = unit_verdict.join(verdict);
            unit_functions.insert(
                entry.function.clone(),
                LinkedUnitFunctionLeaf {
                    source_observations: entry.source_observations.clone(),
                    verdict,
                    diagnostics,
                    refutations,
                },
            );
        }
        overall = overall.join(unit_verdict);
        stats.safe_functions += safe_count;
        stats.pending_functions += pending_count;
        stats.unknown_functions += unknown_count;
        stats.unsafe_functions += unsafe_count;
        units.push(LinkedUnitSummary {
            unit_label: manifest.unit_identity.unit_label.clone(),
            source_path: manifest.unit_identity.source_path.clone(),
            verdict: unit_verdict,
            function_count: manifest.functions.len(),
            safe_count,
            pending_count,
            unknown_count,
            unsafe_count,
            functions: unit_functions,
            gate_reason: manifest
                .unit_gate
                .as_ref()
                .and_then(|gate| gate.reason.clone())
                .or_else(|| manifest.preprocessing_error.clone()),
        });
    }

    let symbol_dependencies = link_plan
        .functions
        .iter()
        .map(|(qname, planned)| {
            let mut deps = BTreeSet::new();
            deps.insert(planned.function.clone());
            for callee in &planned.direct_callees {
                deps.insert(callee.clone());
            }
            (qname.clone(), deps.into_iter().collect())
        })
        .collect();

    let mut verdict_buckets = VerdictBuckets::default();
    for (qname, entry) in &results {
        match entry.verdict {
            Verdict::Safe => verdict_buckets.safe.push(qname.clone()),
            Verdict::Pending => verdict_buckets.pending.push(qname.clone()),
            Verdict::Unknown => verdict_buckets.unknown.push(qname.clone()),
            Verdict::Unsafe => verdict_buckets.unsafe_functions.push(qname.clone()),
        }
    }

    Ok(LinkAuditReport {
        verdict: overall,
        stats,
        verdict_buckets,
        units,
        functions: results,
        refuted_contracts: refutation_table.keys().cloned().collect(),
        refutation_table,
        symbol_dependencies,
        cross_unit_link_refusals,
        undefined_symbols: None,
    })
}

#[derive(Serialize, Deserialize)]
struct CachedComponentVerdict {
    verdicts: Vec<(String, LinkedFunctionVerdict)>,
    validated_summaries: Vec<(String, ResourceFunctionContract)>,
    refutations: Vec<(String, Vec<ContractRefutation>)>,
}

struct ComponentAuditOutcome {
    verdicts: Vec<(String, LinkedFunctionVerdict)>,
    validated_summaries: Vec<(String, ResourceFunctionContract)>,
    refutations: Vec<(String, Vec<ContractRefutation>)>,
    cached: bool,
    cached_functions: usize,
    loaded_fragments: usize,
    elapsed_ms: u128,
}

/// Precomputed run-level digests for O(1) component cache keying across all
/// SCCs (avoids re-serializing `RunMemberFacts` / `RunSyncFacts` /
/// `DerivedLinkStanding` per component).
struct ComponentCacheContext {
    enabled: bool,
    member_facts_digest: Option<String>,
    sync_facts_digest: Option<String>,
    derived_standing_digest: Option<String>,
    enforce_link_standing: bool,
    enable_partial_link_discharge: bool,
}

impl ComponentCacheContext {
    fn from_link_context(ctx: &LinkContext) -> Result<Self, String> {
        let member_facts_digest = match (&ctx.member_facts, &ctx.member_facts_digest) {
            (Some(_), Some(digest)) => Some(digest.clone()),
            _ => None,
        };
        let sync_facts_digest = match (&ctx.sync_facts, &ctx.sync_facts_digest) {
            (Some(_), Some(digest)) => Some(digest.clone()),
            (Some(facts), None) => Some(
                facts
                    .digest()
                    .map_err(|e| format!("component cache key {e}"))?,
            ),
            (None, _) => None,
        };
        let derived_standing_digest = ctx
            .derived_standing
            .as_deref()
            .map(DerivedLinkStanding::digest)
            .transpose()?;
        // Enable component caching whenever every active run-wide input has a
        // precomputed digest bound into the cache key (never poison unscoped
        // caches and never serialize full `RunMemberFacts` per SCC).
        let enabled = ctx.member_facts.is_none() || member_facts_digest.is_some();
        Ok(Self {
            enabled,
            member_facts_digest,
            sync_facts_digest,
            derived_standing_digest,
            enforce_link_standing: ctx.enforce_link_standing,
            enable_partial_link_discharge: ctx.enable_partial_link_discharge,
        })
    }
}

/// Execute `work` across every `comp_idx` in `level` using up to `jobs`
/// threads and return results strictly in `level` order.
fn run_level_parallel<F>(
    level: &[usize],
    jobs: usize,
    work: F,
) -> Result<Vec<(usize, ComponentAuditOutcome)>, String>
where
    F: Fn(usize) -> Result<ComponentAuditOutcome, String> + Sync,
{
    if jobs <= 1 || level.len() <= 1 {
        let mut out = Vec::with_capacity(level.len());
        for &comp_idx in level {
            out.push((comp_idx, work(comp_idx)?));
        }
        return Ok(out);
    }
    let worker_count = jobs.min(level.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Option<Result<ComponentAuditOutcome, String>>>> = (0..level
        .len())
        .map(|_| std::sync::Mutex::new(None))
        .collect();
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    let slot = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if slot >= level.len() {
                        break;
                    }
                    let comp_idx = level[slot];
                    let res = crate::with_audit_unit_lifetimes(|| work(comp_idx));
                    *results[slot]
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(res);
                }
            });
        }
    });
    let mut out = Vec::with_capacity(level.len());
    for (slot, slot_mutex) in results.into_iter().enumerate() {
        let res = slot_mutex
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ok_or_else(|| "parallel SCC worker produced no outcome".to_owned())?;
        out.push((level[slot], res?));
    }
    Ok(out)
}

/// The plan's refused calls without those to a function the caller has a
/// declared contract for: that contract is used whatever the link says.
fn reported_refusals(
    link_plan: &LinkPlan,
    contracts: &TargetContracts<'_>,
) -> BTreeMap<String, Vec<LinkStandingVerdict>> {
    link_plan
        .link_refusals
        .iter()
        .filter_map(|(caller, refusals)| {
            let target = link_plan.functions.get(caller)?.target.as_deref();
            let declared = contracts.of(target).functions();
            let kept = refusals
                .iter()
                .filter(|refusal| {
                    refusal
                        .callee()
                        .is_none_or(|callee| !declared.contains_key(callee))
                })
                .cloned()
                .collect::<Vec<_>>();
            (!kept.is_empty()).then(|| (caller.clone(), kept))
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn audit_single_component(
    store: &BinaryFragmentStore,
    link_plan: &LinkPlan,
    comp_idx: usize,
    contracts: &TargetContracts<'_>,
    ctx: &LinkContext,
    cache_ctx: &ComponentCacheContext,
    refutation_table: &RefutationTable,
    inferred_summaries: &BTreeMap<String, ResourceFunctionContract>,
) -> Result<ComponentAuditOutcome, String> {
    let scc_started = std::time::Instant::now();
    let component = &link_plan.audit_plan().components()[comp_idx];
    let members = component.members();

    // Resolve planned metadata and direct callee imports before touching disk.
    let mut planned_members = Vec::with_capacity(members.len());
    let mut consulted_symbols = BTreeSet::new();
    for &member in members {
        let qname = link_plan
            .audit_plan()
            .name(member)
            .ok_or_else(|| "link plan member missing symbol name".to_owned())?;
        let planned = link_plan
            .functions
            .get(qname)
            .ok_or_else(|| format!("link plan missing metadata for {qname}"))?;
        consulted_symbols.insert(planned.function.clone());
        for callee in &planned.direct_callees {
            consulted_symbols.insert(callee.clone());
        }
        planned_members.push(planned);
    }

    // Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET: everything below reads the
    // declarations in force for the component's one target.
    let target = component_target(
        planned_members
            .iter()
            .map(|planned| planned.target.as_deref()),
    );
    // Card FRAGMENT-RELINK-DIALECT: every unit in a component must share one
    // recognized C dialect; differing or unknown dialects fail closed to
    // Unknown rather than defaulting to C11.
    let dialect = component_dialect(&planned_members);
    let base_contracts = contracts.of(target);

    let mut callee_imports = BTreeMap::new();
    let mut callee_import_units: BTreeMap<String, String> = BTreeMap::new();
    let mut has_cross_unit_import = false;
    for &member in members {
        let member_qname = link_plan.audit_plan().name(member);
        let member_unit = member_qname
            .and_then(|q| link_plan.functions.get(q))
            .map(|p| p.unit_label.as_str());
        if let Some(callees) = link_plan.audit_plan().callees(member) {
            for &callee in callees {
                if let Some(callee_qname) = link_plan.audit_plan().name(callee)
                    && let Some(summary) = inferred_summaries.get(callee_qname)
                    && let Some(planned_callee) = link_plan.functions.get(callee_qname)
                    && !base_contracts
                        .functions()
                        .contains_key(&planned_callee.function)
                {
                    // The plan holds an edge to another unit only where the
                    // caller's link standing admits it.
                    if member_unit != Some(planned_callee.unit_label.as_str()) {
                        has_cross_unit_import = true;
                    }
                    callee_import_units.insert(
                        planned_callee.function.clone(),
                        planned_callee.unit_label.clone(),
                    );
                    callee_imports.insert(planned_callee.function.clone(), summary.clone());
                }
            }
        }
    }

    // Compute symbol-level restricted cache key over ONLY the symbols this SCC
    // defines or directly calls when component caching is enabled, binding any
    // precomputed run-wide digests in O(1).
    let cache_key = if cache_ctx.enabled {
        let key = component_cache_key(
            target,
            dialect.as_ref().ok().map(|d| d.std_name()),
            &planned_members,
            &consulted_symbols,
            base_contracts,
            refutation_table,
            &callee_imports,
            cache_ctx.enforce_link_standing,
            cache_ctx.enable_partial_link_discharge,
            cache_ctx.member_facts_digest.as_deref(),
            cache_ctx.sync_facts_digest.as_deref(),
            cache_ctx.derived_standing_digest.as_deref(),
        )?;
        if let Some(cached) = store.read_component_cache::<CachedComponentVerdict>(&key) {
            return Ok(ComponentAuditOutcome {
                verdicts: cached.verdicts,
                validated_summaries: cached.validated_summaries,
                refutations: cached.refutations,
                cached: true,
                cached_functions: planned_members.len(),
                loaded_fragments: 0,
                elapsed_ms: scc_started.elapsed().as_millis(),
            });
        }
        Some(key)
    } else {
        None
    };

    // Load ONLY this SCC's binary `.qc` fragments from disk.
    let mut loaded: Vec<(&PlannedFunction, FunctionFragment)> =
        Vec::with_capacity(planned_members.len());
    for planned in planned_members {
        let fragment = store.read_function(&planned.fragment_id)?;
        // Fail-closed identity verification: fragment must match its manifest entry.
        if fragment.function != planned.function || fragment.unit_identity != planned.unit_identity
        {
            return Err(format!(
                "binary .qc fragment identity mismatch for {}",
                planned.qualified_name
            ));
        }
        loaded.push((planned, fragment));
    }

    let loaded_fragments = loaded.len();

    // Card FRAGMENT-RELINK-DIALECT: fail closed to Unknown (joined with any
    // Stage 1 typed floor so Unsafe is never hidden) when the component's
    // units do not share one recognized C dialect.
    let component_dialect = match dialect {
        Ok(dialect) => dialect,
        Err(refusal_message) => {
            let mut component_verdicts = Vec::with_capacity(loaded.len());
            for (planned, fragment) in &loaded {
                let floor = fragment
                    .typed_audit
                    .as_ref()
                    .map_or(Verdict::Safe, |typed| typed.verdict);
                let verdict = Verdict::Unknown.join(floor);
                let mut diagnostics = vec![LinkedDiagnostic {
                    line: planned.definition_line,
                    presentation: None,
                    message: refusal_message.clone(),
                }];
                if verdict != Verdict::Unknown
                    && let Some(typed) = &fragment.typed_audit
                {
                    diagnostics.extend(LinkedDiagnostic::typed(typed));
                }
                let verdict_record = LinkedFunctionVerdict {
                    unit_label: planned.unit_label.clone(),
                    function: planned.function.clone(),
                    verdict,
                    diagnostics,
                    inferred_summary: None,
                    refutations: Vec::new(),
                };
                component_verdicts.push((planned.qualified_name.clone(), verdict_record));
            }
            if let Some(cache_key) = &cache_key {
                let _ = store.write_component_cache(
                    cache_key,
                    &CachedComponentVerdict {
                        verdicts: component_verdicts.clone(),
                        validated_summaries: Vec::new(),
                        refutations: Vec::new(),
                    },
                );
            }
            drop(loaded);
            return Ok(ComponentAuditOutcome {
                verdicts: component_verdicts,
                validated_summaries: Vec::new(),
                refutations: Vec::new(),
                cached: false,
                cached_functions: 0,
                loaded_fragments,
                elapsed_ms: scc_started.elapsed().as_millis(),
            });
        }
    };

    // Fast path (full Clang-typed parity): when every loaded fragment carries a
    // Stage 1 `TypedFunctionAudit` computed under matching symbol-scoped
    // contracts, no cross-unit callee import overrides it, and no symbol this
    // SCC consults is in `refutation_table`, admit the Clang-typed per-function
    // verdict directly (preserving full Clang `sizeof`/struct/typedef precision).
    let any_consulted_refuted = consulted_symbols
        .iter()
        .any(|sym| refutation_table.contains_key(sym));
    let needs_run_facts_relink = (ctx.member_facts.is_some() && !ctx.stage1_has_member_facts)
        || (ctx.sync_facts.is_some() && !ctx.stage1_has_sync_facts);
    if !has_cross_unit_import
        && !needs_run_facts_relink
        && !any_consulted_refuted
        && loaded.iter().all(|(planned, fragment)| {
            let expected_digest = crate::function_fragment::for_target(
                &crate::function_fragment::function_contracts_digest(
                    &planned.function,
                    &planned.direct_callees,
                    contracts.base(),
                ),
                target,
            );
            fragment
                .typed_audit
                .as_ref()
                .is_some_and(|audit| audit.contracts_digest == expected_digest)
        })
    {
        let mut validated_summaries = Vec::new();
        let mut refutations = Vec::new();
        let mut component_verdicts = Vec::with_capacity(loaded.len());
        for (planned, fragment) in &loaded {
            let typed = fragment
                .typed_audit
                .as_ref()
                .expect("verified typed_audit present");
            let diagnostics = LinkedDiagnostic::typed(typed).collect();
            if let Some(contract) = &typed.inferred_summary {
                validated_summaries.push((planned.qualified_name.clone(), contract.clone()));
            }
            let is_declared = base_contracts.functions().contains_key(&planned.function);
            let fn_refutations: Vec<String> = if is_declared {
                typed.refutations.iter().map(|r| r.reason.clone()).collect()
            } else {
                Vec::new()
            };
            if is_declared && !typed.refutations.is_empty() {
                refutations.push((planned.function.clone(), typed.refutations.clone()));
            }
            let verdict_record = LinkedFunctionVerdict {
                unit_label: planned.unit_label.clone(),
                function: planned.function.clone(),
                verdict: typed.verdict,
                diagnostics,
                inferred_summary: typed.inferred_summary.clone(),
                refutations: fn_refutations,
            };
            component_verdicts.push((planned.qualified_name.clone(), verdict_record));
        }
        if let Some(cache_key) = &cache_key {
            let _ = store.write_component_cache(
                cache_key,
                &CachedComponentVerdict {
                    verdicts: component_verdicts.clone(),
                    validated_summaries: validated_summaries.clone(),
                    refutations: refutations.clone(),
                },
            );
        }
        drop(loaded);
        return Ok(ComponentAuditOutcome {
            verdicts: component_verdicts,
            validated_summaries,
            refutations,
            cached: false,
            cached_functions: 0,
            loaded_fragments,
            elapsed_ms: scc_started.elapsed().as_millis(),
        });
    }

    // Build a minimal local contract environment for this SCC: avoid cloning
    // `base_contracts` altogether when neither refutations nor callee imports
    // apply.
    let local_contracts: std::borrow::Cow<'_, ResourceContracts> =
        if refutation_table.is_empty() && callee_imports.is_empty() {
            std::borrow::Cow::Borrowed(base_contracts)
        } else {
            let mut owned = base_contracts.clone();
            if !refutation_table.is_empty() {
                owned.set_refuted_by_body(refutation_table);
            }
            if !callee_imports.is_empty() {
                owned.set_inferred_imports(callee_imports);
            }
            std::borrow::Cow::Owned(owned)
        };

    // Reconstruct minimal C source containing ONLY this SCC's function tokens
    // (preserving original line numbers), then run the existing gateway
    // analyzer on this tiny SCC slice.
    let scc_source = render_scc_source(&loaded);
    let selected_names = loaded
        .iter()
        .map(|(planned, _)| planned.function.clone())
        .collect::<Vec<_>>();
    let entry = selected_names
        .first()
        .cloned()
        .ok_or_else(|| "empty SCC component in link plan".to_owned())?;

    let mut validated_summaries = Vec::new();
    let mut refutations = Vec::new();
    let mut component_verdicts = Vec::with_capacity(loaded.len());

    let partial_result = crate::member_run_facts::scoped(ctx.member_facts.clone(), || {
        crate::sync_run_facts::scoped(ctx.sync_facts.clone(), || {
            analyze_legacy_c_translation_unit_selected_partial(
                &scc_source,
                &entry,
                local_contracts.as_ref(),
                Some(&selected_names),
                (component_dialect, None),
            )
        })
    });
    match partial_result {
        Ok(partial) => {
            let inferred_by_name: BTreeMap<String, ResourceFunctionContract> = partial
                .summaries
                .into_iter()
                .map(|record| (record.function, record.contract))
                .collect();

            for (planned, fragment) in &loaded {
                if let Some(summary) = partial.summary.functions.get(&planned.function) {
                    let relinked = status_to_verdict(summary.status);
                    // Rule 110: by default, a re-analysis from the fragment's
                    // tokens never improves the Stage 1 typed (floored) verdict.
                    // Under verified derived link-resolution standing
                    // (`LINKER-LINK-STANDING`) or opt-in `FRAGMENT-PARTIAL-LINK`,
                    // a row whose Stage 1 non-Safe verdict came solely from
                    // attributed waiting function-symbol obligations may
                    // discharge to Safe when every waiting obligation is
                    // Discharged and re-analysis proves Safe; all other rows
                    // keep the conservative join.
                    let verdict = if ctx.allows_cross_unit_promotion()
                        && let Some(typed) = &fragment.typed_audit
                    {
                        let (non_ob_verdict, waiting_syms) =
                            crate::fragment_partial_link::non_obligation_verdict(
                                typed,
                                &fragment.symbols,
                            );
                        if !waiting_syms.is_empty() && non_ob_verdict == Verdict::Safe {
                            let caller_refusals = link_plan
                                .link_refusals
                                .get(&planned.qualified_name)
                                .map(Vec::as_slice)
                                .unwrap_or(&[]);
                            let waiting_states: Vec<crate::fragment_partial_link::ObligationState> =
                                waiting_syms
                                    .iter()
                                    .map(|sym| {
                                        if let Some(home_unit) = callee_import_units.get(sym) {
                                            if relinked == Verdict::Safe {
                                                crate::fragment_partial_link::ObligationState::Discharged {
                                                    symbol: sym.clone(),
                                                    home_unit: home_unit.clone(),
                                                    summary_digest: String::new(),
                                                }
                                            } else {
                                                crate::fragment_partial_link::ObligationState::Resolved {
                                                    symbol: sym.clone(),
                                                    home_unit: home_unit.clone(),
                                                    summary_digest: String::new(),
                                                }
                                            }
                                        } else if caller_refusals
                                            .iter()
                                            .any(|r| r.callee() == Some(sym.as_str()))
                                        {
                                            crate::fragment_partial_link::ObligationState::Refused {
                                                symbol: sym.clone(),
                                                reason: "link-standing-refused".to_owned(),
                                            }
                                        } else {
                                            crate::fragment_partial_link::ObligationState::Undefined {
                                                symbol: sym.clone(),
                                            }
                                        }
                                    })
                                    .collect();
                            crate::fragment_partial_link::linked_row_verdict(
                                non_ob_verdict,
                                relinked,
                                &waiting_states,
                                false,
                            )
                        } else {
                            relinked.join(typed.verdict)
                        }
                    } else {
                        let floor = fragment
                            .typed_audit
                            .as_ref()
                            .map_or(Verdict::Safe, |typed| typed.verdict);
                        relinked.join(floor)
                    };
                    let mut diagnostics: Vec<LinkedDiagnostic> = summary
                        .diagnostics
                        .iter()
                        .map(|d| LinkedDiagnostic {
                            line: d.line,
                            message: format!("{:?}", d.kind),
                            presentation: Some({
                                let site = |n| format!("reconstructed line {n}");
                                let (category, detail) = diagnostic_description(d, &site);
                                DiagnosticPresentation {
                                    line_space: LineSpace::Reconstructed,
                                    site: site(d.line),
                                    description: format!("{category}: {detail}"),
                                    snippet: None,
                                }
                            }),
                        })
                        .collect();
                    if verdict != status_to_verdict(summary.status)
                        && let Some(typed) = &fragment.typed_audit
                    {
                        diagnostics.extend(LinkedDiagnostic::typed(typed));
                    }
                    let inferred = inferred_by_name
                        .get(&planned.function)
                        .cloned()
                        .filter(|_| verdict == Verdict::Safe);
                    if let Some(contract) = &inferred {
                        validated_summaries
                            .push((planned.qualified_name.clone(), contract.clone()));
                    }
                    let is_declared = base_contracts.functions().contains_key(&planned.function);
                    let fn_refutations: Vec<String> = if is_declared {
                        summary
                            .refutations
                            .iter()
                            .map(|r| r.reason.clone())
                            .collect()
                    } else {
                        Vec::new()
                    };
                    if is_declared && !summary.refutations.is_empty() {
                        let records = summary
                            .refutations
                            .iter()
                            .map(|r| ContractRefutation {
                                unit: planned.unit_label.clone(),
                                kind: r.kind,
                                clause: r.clause.clone(),
                                origin: (r.line > 0)
                                    .then(|| format!("{}:{}", planned.unit_label, r.line)),
                                reason: r.reason.clone(),
                            })
                            .collect();
                        refutations.push((planned.function.clone(), records));
                    }
                    component_verdicts.push((
                        planned.qualified_name.clone(),
                        LinkedFunctionVerdict {
                            unit_label: planned.unit_label.clone(),
                            function: planned.function.clone(),
                            verdict,
                            diagnostics,
                            inferred_summary: inferred,
                            refutations: fn_refutations,
                        },
                    ));
                } else {
                    // Fail-closed: any selected function absent from summary is Unknown.
                    component_verdicts.push((
                        planned.qualified_name.clone(),
                        LinkedFunctionVerdict {
                            unit_label: planned.unit_label.clone(),
                            function: planned.function.clone(),
                            verdict: Verdict::Unknown,
                            diagnostics: vec![LinkedDiagnostic {
                                line: planned.definition_line,
                                presentation: None,
                                message: "function not projected by component analyzer".into(),
                            }],
                            inferred_summary: None,
                            refutations: Vec::new(),
                        },
                    ));
                }
            }
        }
        Err(error) => {
            // Fail-closed: any lowering or parser refusal marks every member of
            // this SCC as Unknown with the exact refusal diagnostic.
            let message = format!("{error:?}");
            for (planned, _fragment) in &loaded {
                component_verdicts.push((
                    planned.qualified_name.clone(),
                    LinkedFunctionVerdict {
                        unit_label: planned.unit_label.clone(),
                        function: planned.function.clone(),
                        verdict: Verdict::Unknown,
                        diagnostics: vec![LinkedDiagnostic {
                            line: planned.definition_line,
                            presentation: None,
                            message: message.clone(),
                        }],
                        inferred_summary: None,
                        refutations: Vec::new(),
                    },
                ));
            }
        }
    }

    // Persist compact binary `.qc` component verdict for symbol-level reuse.
    if let Some(cache_key) = &cache_key {
        let _ = store.write_component_cache(
            cache_key,
            &CachedComponentVerdict {
                verdicts: component_verdicts.clone(),
                validated_summaries: validated_summaries.clone(),
                refutations: refutations.clone(),
            },
        );
    }

    // Explicitly drop loaded `.qc` fragments and temporary SCC source before
    // returning so peak memory stays bounded to one SCC at a time.
    drop(scc_source);
    drop(loaded);

    Ok(ComponentAuditOutcome {
        verdicts: component_verdicts,
        validated_summaries,
        refutations,
        cached: false,
        cached_functions: 0,
        loaded_fragments,
        elapsed_ms: scc_started.elapsed().as_millis(),
    })
}

/// Parse the canonical dialect name persisted in `UnitIdentity::dialect`
/// (`format!("{dialect:?}")`). Unrecognized or empty names return `None` so
/// the caller fails closed rather than defaulting to C11.
fn parse_unit_dialect(name: &str) -> Option<CCompilerDialect> {
    match name {
        "C11" => Some(CCompilerDialect::C11),
        "Gnu99" => Some(CCompilerDialect::Gnu99),
        "Gnu11" => Some(CCompilerDialect::Gnu11),
        "Gnu17" => Some(CCompilerDialect::Gnu17),
        "C17" => Some(CCompilerDialect::C17),
        "C23" => Some(CCompilerDialect::C23),
        "C2y" => Some(CCompilerDialect::C2y),
        "C99" => Some(CCompilerDialect::C99),
        "Gnu90" => Some(CCompilerDialect::Gnu90),
        _ => None,
    }
}

/// Resolve the single C dialect shared by every unit in a component
/// (card `FRAGMENT-RELINK-DIALECT`).
fn component_dialect(planned_members: &[&PlannedFunction]) -> Result<CCompilerDialect, String> {
    let Some(first) = planned_members.first() else {
        return Err("empty SCC component has no unit dialect".to_owned());
    };
    let first_raw = first.unit_identity.dialect.as_str();
    let first_dialect = parse_unit_dialect(first_raw).ok_or_else(|| {
        format!(
            "unrecognized unit dialect `{first_raw}` for {} (fail-closed)",
            first.qualified_name
        )
    })?;
    for member in &planned_members[1..] {
        let raw = member.unit_identity.dialect.as_str();
        let dialect = parse_unit_dialect(raw).ok_or_else(|| {
            format!(
                "unrecognized unit dialect `{raw}` for {} (fail-closed)",
                member.qualified_name
            )
        })?;
        if dialect != first_dialect {
            return Err(format!(
                "component units have differing dialects: {} (`{first_raw}`) vs {} (`{raw}`) (fail-closed)",
                first.qualified_name, member.qualified_name
            ));
        }
    }
    Ok(first_dialect)
}

#[allow(clippy::too_many_arguments)]
fn component_cache_key(
    target: Option<&str>,
    dialect: Option<&str>,
    planned_members: &[&PlannedFunction],
    consulted_symbols: &BTreeSet<String>,
    base_contracts: &ResourceContracts,
    refutation_table: &RefutationTable,
    callee_imports: &BTreeMap<String, ResourceFunctionContract>,
    enforce_link_standing: bool,
    enable_partial_link_discharge: bool,
    member_facts_digest: Option<&str>,
    sync_facts_digest: Option<&str>,
    derived_standing_digest: Option<&str>,
) -> Result<String, String> {
    let member_ids: Vec<(&str, &str)> = planned_members
        .iter()
        .map(|p| (p.qualified_name.as_str(), p.fragment_id.as_str()))
        .collect();
    let symbol_slice: Vec<_> = consulted_symbols
        .iter()
        .map(|sym| {
            (
                sym.as_str(),
                base_contracts.functions().get(sym),
                base_contracts.relational().get(sym),
                base_contracts.quant_variants().get(sym),
                base_contracts.retaining().get(sym),
                base_contracts.owned_unless(sym),
                base_contracts.written_on_return(sym),
                base_contracts.platform_functions().get(sym),
                refutation_table.get(sym),
                callee_imports.get(sym),
            )
        })
        .collect();
    let encoded = serde_json::to_vec(&(
        crate::function_fragment::FRAGMENT_SCHEMA_VERSION,
        target,
        dialect,
        enforce_link_standing,
        enable_partial_link_discharge,
        member_facts_digest,
        sync_facts_digest,
        derived_standing_digest,
        member_ids,
        symbol_slice,
    ))
    .map_err(|e| format!("component cache key encode: {e}"))?;
    Ok(qcore_schemas::sha256_hex(&encoded))
}

fn qualify(unit_label: &str, function: &str) -> String {
    format!("{unit_label}::{function}")
}

fn component_member_names(link_plan: &LinkPlan, comp_idx: usize) -> String {
    link_plan.audit_plan().components()[comp_idx]
        .members()
        .iter()
        .filter_map(|m| link_plan.audit_plan().name(*m))
        .collect::<Vec<_>>()
        .join(", ")
}

fn component_verdict(
    link_plan: &LinkPlan,
    comp_idx: usize,
    results: &BTreeMap<String, LinkedFunctionVerdict>,
) -> Verdict {
    link_plan.audit_plan().components()[comp_idx]
        .members()
        .iter()
        .filter_map(|m| link_plan.audit_plan().name(*m))
        .map(|name| results.get(name).map_or(Verdict::Unknown, |r| r.verdict))
        .fold(Verdict::Safe, Verdict::join)
}

fn function_id_index(plan: &AuditPlan, target: FunctionId) -> Option<usize> {
    plan.bodies()
        .enumerate()
        .find_map(|(idx, (id, _))| (id == target).then_some(idx))
}

fn status_to_verdict(status: AnalysisStatus) -> Verdict {
    match status {
        AnalysisStatus::Safe => Verdict::Safe,
        AnalysisStatus::Pending => Verdict::Pending,
        AnalysisStatus::Unknown => Verdict::Unknown,
        AnalysisStatus::Unsafe => Verdict::Unsafe,
    }
}

fn render_scc_source(loaded: &[(&PlannedFunction, FunctionFragment)]) -> String {
    let mut out = String::new();
    for (_, fragment) in loaded {
        render_tokens(&fragment.tokens, &mut out);
        out.push('\n');
    }
    out
}

fn render_tokens(tokens: &[FragmentToken], out: &mut String) {
    let mut current_line = 1usize;
    let mut need_space = false;
    for token in tokens {
        if token.line > current_line {
            let newlines = (token.line - current_line).min(64);
            for _ in 0..newlines {
                out.push('\n');
            }
            current_line = token.line;
        } else if need_space {
            out.push(' ');
        }
        out.push_str(&token.text);
        need_space = true;
    }
}
