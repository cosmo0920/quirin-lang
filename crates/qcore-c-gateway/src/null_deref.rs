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

//! The null-dereference consumer of route G (card **NULL-SAFETY-PROPERTY**,
//! gateway rules 14k–14p, contract specification C09.3).
//!
//! A separately selected property, `c.null.deref.v1`, beside custody and
//! bounds. Nothing in the custody analysis calls this module; a caller asks
//! for it ([`analyze_null_c11`], [`analyze_null_preprocessed`], or the
//! audit's `QCORE_NULL_PROPERTY` selection), and the custody result is
//! unchanged whether or not it does.
//!
//! # What is read
//!
//! Clang's typed AST of the whole translation unit: every function
//! definition (header `static inline` ones included) is compacted as it is
//! read. For each selected definition the consumer walks the body forward,
//! joining paths, and judges every **dereference** (a `*p`, `p->f` or `p[i]`
//! read or write, an atomic access, and an actual at a `quant null-deref`
//! position) through [`qcore_core::null_deref::check`]. A form it does not
//! read is a named function-level reason (`Unknown`), never skipped.
//!
//! # Sources, guards and the dominating dereference
//!
//! * **Possibly null:** an allocation result (a resource contract's owned
//!   nullable result), a nullable or lookup result, a result no contract
//!   states, a formal (unless its clause is declared or inferred), a pointer
//!   read from memory or a global, a null constant on some path, an
//!   uninitialized local.
//! * **Non-null:** an address, an array decay, a string literal, a function;
//!   a declared non-null contract result (a listed assumption); a non-null
//!   in-unit summary result; a NULL test's non-null arm (`if (p)`, `!p`,
//!   `p != NULL`, `&&`/`||`, `?:`, `__builtin_expect`), an early exit or a
//!   no-return call on the other arm; `assert(p)`'s surviving arm when the
//!   analysed text still holds it (`NDEBUG` absent: a listed premise).
//! * **User decision 1:** after a real read or write through `B`, `B` is
//!   non-null with its question moved to that check, until `B` is reassigned;
//!   `&B->G` is non-null exactly when `B` is; forming `&B->G` and an
//!   unevaluated operand (`sizeof`) is no dereference. Facts on locals survive
//!   calls (no address is taken); facts on memory paths (`s->next`, globals)
//!   are forgotten at every call and every store that could write a pointer
//!   (a non-character scalar store keeps them, C11 6.5p7, as a listed
//!   premise).
//!
//! # The clause and its inference
//!
//! A declaration's `quant null-deref #B;` (bounds contract v1, pinned like
//! every bounds declaration) makes `B` non-null at the body's entry (the row
//! is then conditional on it) and an obligation at every call: the actual
//! must be proved non-null, or the call is a candidate. A body checks its own
//! clause: a test of `B` before its first dereference, or a path without one,
//! is reported **stronger than necessary**, never wrong. In-unit, a body that
//! dereferences a formal on every terminating path before any test of it
//! infers the clause, and its callers in the unit carry the obligation; a
//! body whose every return is non-null gives its callers a non-null result.
//! Neither summary leaves the unit.

use std::collections::{BTreeMap, BTreeSet};

use qcore_contract::bounds_contract::{BoundsClause, BoundsContracts};
use qcore_core::null_deref::{self as core, Nullness, Outcome, Proof, Source};
use qcore_schemas::contract::ResourceContracts;
use serde_json::Value;

/// Card NULL-CANDIDATE-TRIAGE: the core decisions the audit's run fold
/// reads (the null property's model and the triage's).
pub use qcore_core::null_deref as core_model;
pub use qcore_core::null_deref::{NULL_PROPERTY, NullVerdict, Request, compose};
/// Card NULL-MEMBER-INVARIANT-SCOPE: the scoped member decisions.
pub use qcore_core::null_member_scope;
pub use qcore_core::null_triage;

use crate::legacy_c::C11TranslationUnit;
use crate::typed_c_ast::kind;

mod ast;
mod count_guard;
// Card OTEL-PROTO-NULL-CONDITIONAL-READING (gateway rule 93).
mod conditional;
mod protocol;
mod range;
pub use range::Derived as ResultDerivation;
mod scope;
// Card OTEL-NULL-SHORT-CIRCUIT-FORMAL.
mod short_circuit;
mod walk;
mod wellformed;
mod witness;
mod written;
pub use written::WrittenDerived;

use ast::kids;
pub use scope::{NullPremise, PREMISE_DEPENDENCY, StableStore, member_fact_premises, premises_of};
use walk::{Declared, Entry, Env, MemberDecl, ResultDecl, Summary, Walker};
pub use walk::{ExternalCall, MemberStore, UntypedWrite};
pub use witness::{PathStep, Witness};

/// Card NULL-CANDIDATE-TRIAGE (rule 14r): the source kinds a candidate
/// carries for its path to be searched (a NULL condition the search can
/// name: an allocation, a lookup, a null constant, a test's null arm).
pub const STRONG_SOURCE_KINDS: [&str; 6] = [
    "allocation",
    "nullable-result",
    "lookup",
    "null-literal",
    "uninitialized",
    "global",
];

/// Card NULL-CANDIDATE-TRIAGE: the triage of one strong-source candidate.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct TriageRecord {
    /// The check's id.
    pub check: usize,
    /// `finding`, `infeasible`, `unresolved` or `indeterminate`.
    pub status: &'static str,
    /// A finding's class (`null-on-allocation-failure`,
    /// `null-on-normal-path`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<&'static str>,
    /// The NULL condition (a finding) or why there is none.
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub witness: Option<Witness>,
    /// Paths the search ran.
    pub paths: usize,
}

/// Card NULL-TRAVEL-CALLER-REINFERENCE (gateway rule 14v): a confirmed
/// cross-unit callee's exported inferred non-null preconditions, for a caller
/// unit's second null pass.
///
/// Built only from exports confirmed by
/// [`qcore_core::null_triage::travel_export`] (a sole external definition, or
/// one definition analysed in several configurations with one source identity
/// and agreeing summaries; never from an unconfirmed, internal, or ambiguous
/// callee).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TravelledCallee {
    pub parameters: usize,
    /// Exported inferred clause positions and formal names.
    pub inferred: Vec<(usize, String)>,
    /// Dependencies the callee's summary rests on.
    pub dependencies: Vec<String>,
    /// Optional home file label for check subject rendering.
    pub home_file: Option<String>,
}

/// Card NULL-TRAVEL-CALLER-REINFERENCE (gateway rule 14v): confirm cross-unit
/// exported callee preconditions across analysed units via
/// [`qcore_core::null_triage::travel_export`].
///
/// Each item in `units` is `(library, file, definitions)`. A callee exports
/// only when every analysed definition of it is external and either there is
/// exactly one definition or all definitions share one source identity
/// `(library, file, body_sha256)` and identical summaries, and none of its
/// dependencies is in `withdrawn`. Internal (`static` / `inline`), ambiguous,
/// missing-digest multi-configuration, or withdrawn-dependent callees export
/// nothing (fail-closed).
#[must_use]
pub fn confirmed_travelled_callees<'a>(
    units: impl IntoIterator<Item = (&'a str, &'a str, &'a [DefinitionSummary])>,
    withdrawn: &BTreeSet<String>,
) -> BTreeMap<String, TravelledCallee> {
    let mut grouped: BTreeMap<String, Vec<(&'a str, &'a str, &'a DefinitionSummary)>> =
        BTreeMap::new();
    for (library, file, definitions) in units {
        for def in definitions {
            grouped
                .entry(def.function.clone())
                .or_default()
                .push((library, file, def));
        }
    }
    let mut confirmed = BTreeMap::new();
    for (name, defined) in grouped {
        let Some(&(_, first_file, first_def)) = defined.first() else {
            continue;
        };
        if first_def.inferred.is_empty() {
            continue;
        }
        let external = defined.iter().filter(|(_, _, d)| d.external).count();
        let identities: Vec<Option<(&str, &str, &str)>> = defined
            .iter()
            .map(|(lib, file, d)| d.body_sha256.as_deref().map(|sha| (*lib, *file, sha)))
            .collect();
        let one_identity = identities.iter().all(Option::is_some)
            && identities.iter().collect::<BTreeSet<_>>().len() == 1;
        let summaries_agree = defined.iter().all(|(_, _, d)| *d == first_def);
        if qcore_core::null_triage::travel_export(
            defined.len(),
            external,
            one_identity,
            summaries_agree,
        ) != qcore_core::null_triage::TravelExport::Exported
        {
            continue;
        }
        if first_def
            .dependencies
            .iter()
            .any(|dep| withdrawn.contains(dep))
        {
            continue;
        }
        confirmed.insert(
            name,
            TravelledCallee {
                parameters: first_def.parameters,
                inferred: first_def.inferred.clone(),
                dependencies: first_def.dependencies.clone(),
                home_file: Some(first_file.to_owned()),
            },
        );
    }
    confirmed
}

/// Card NULL-CANDIDATE-TRIAGE (rule 14v): what one analysed definition
/// exports for cross-unit travel.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DefinitionSummary {
    pub function: String,
    /// External linkage (not `static`, not an `inline` definition).
    pub external: bool,
    pub parameters: usize,
    /// The inferred clauses: position and formal name.
    pub inferred: Vec<(usize, String)>,
    pub returns_non_null: bool,
    pub returns_null_on_a_path: bool,
    /// The declarations its summary rests on.
    pub dependencies: Vec<String>,
    /// Card NULL-TRIAGE-UNRESOLVED-PATHS (rule 15q): this body's evidence on
    /// the function's declared result range (`validated`, `unvalidated`,
    /// `refuted`), when one is declared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_range: Option<&'static str>,
    /// Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the inferred
    /// `quant wellformed` clauses kept by the unit's fixpoint: position and
    /// clause text. A caller in another unit cannot discharge one (marks do
    /// not travel), so the run's fold makes its actual a candidate.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wellformed: Vec<(usize, String)>,
    /// Card NULL-SYSTEM-CONFIGURATION-AMBIGUITY (rule 14v): SHA-256 of the
    /// definition's own text in the analysed unit (its span, from the
    /// declaration's first token to its closing brace). With the unit's
    /// library and file it is the definition's source identity: a name
    /// defined in several configurations of one file travels only when this
    /// is the same in every one. Absent when Clang gives no span.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_sha256: Option<String>,
}

/// One judged check.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct NullCheck {
    pub id: usize,
    /// `member-access`, `dereference`, `element-access`, `atomic-access`,
    /// `call-precondition`.
    pub kind: &'static str,
    /// Line in the analysed (preprocessed) text.
    pub line: usize,
    /// The pointer expression checked.
    pub subject: String,
    /// `proved`, `moved`, `held`, `candidate`, `violation`,
    /// `violation-reachability-unresolved`, `excluded`.
    pub outcome: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub proofs: Vec<String>,
}

/// A declared clause's standing against the body that defines it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ClauseStanding {
    pub clause: String,
    /// `necessary` or `stronger-than-necessary`.
    pub standing: &'static str,
}

/// The null row of one function.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct NullFunctionRow {
    pub function: String,
    pub property: &'static str,
    pub verdict: &'static str,
    pub reasons: Vec<String>,
    /// `unconditional`, or the function's own null-deref preconditions.
    pub scope: String,
    /// Every declared, inferred or asserted fact a judgement relied on.
    pub assumptions: Vec<String>,
    pub checks: Vec<NullCheck>,
    /// The formals this unit's inference found dereferenced before any test
    /// on every terminating path (`#B`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inferred_preconditions: Vec<String>,
    /// The function's own declared clauses against its body.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clause_standing: Vec<ClauseStanding>,
    /// Every return is non-null (the in-unit summary callers read).
    pub returns_non_null: bool,
    /// The declared names (and in-unit inferences) the row consulted.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub contract_dependencies: Vec<String>,
    /// Calls through a function pointer, whose own null-ness is not checked
    /// (a registered residual).
    #[serde(skip_serializing_if = "is_zero")]
    pub indirect_calls: usize,
    /// Card NULL-CANDIDATE-TRIAGE (rule 14r): every strong-source
    /// candidate's path search.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub triage: Vec<TriageRecord>,
    /// Card LIBRDKAFKA-PLUGIN-PREMISE-REMAINDER: the named premises of the
    /// member facts the row rests on (a stable member or a scope entry whose
    /// declaration states `resource_premise`), each also listed in
    /// `contract_dependencies` as `premise:NAME`. Read by no decision.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub premises: Vec<NullPremise>,
}

/// Card LIBRDKAFKA-PLUGIN-PREMISE-REMAINDER: list on `row` the premises of
/// every premised member fact its dependency set names (`premises` from
/// [`member_fact_premises`]), and name each in its dependencies. Changes no
/// verdict, check or reason.
pub fn attach_premises(
    row: &mut NullFunctionRow,
    premises: &BTreeMap<String, Vec<(String, String)>>,
) {
    let listed = premises_of(
        row.contract_dependencies.iter().map(String::as_str),
        premises,
    );
    if listed.is_empty() {
        return;
    }
    for premise in &listed {
        row.contract_dependencies
            .push(format!("{PREMISE_DEPENDENCY}{}", premise.name));
    }
    row.contract_dependencies.sort();
    row.contract_dependencies.dedup();
    row.premises = listed;
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// The null report of one translation unit.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct NullUnitReport {
    pub property: &'static str,
    pub model_version: &'static str,
    pub source_sha256: String,
    /// The bounds environment's digest (the clauses' source).
    pub contracts_sha256: String,
    /// Resource result modes and checked-result metadata; the legacy modes-only
    /// identity is preserved when no checked non-null result is present.
    pub resource_contracts_sha256: String,
    pub functions: Vec<NullFunctionRow>,
    /// Card NULL-CANDIDATE-TRIAGE: every store to a declared member in the
    /// unit's analysed definitions (rule 14t's evidence).
    pub member_stores: Vec<MemberStore>,
    /// Card NULL-MEMBER-INVARIANT-SCOPE: every store to a stable member in
    /// the unit's analysed definitions (rule 14x's evidence).
    pub stable_stores: Vec<StableStore>,
    /// Card FQ-64 (NULL-MEMBER-WHOLE-OBJECT-WRITES): the fills and copies
    /// through an untyped pointer in a unit that completes a record with a
    /// declared or stable member (sized; absent when none, so a unit without
    /// one keeps its bytes).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub untyped_whole_object_writes: Vec<UntypedWrite>,
    /// Card NULL-CANDIDATE-TRIAGE: every analysed definition's export
    /// (rule 14v), and each declared result's body (rule 14u).
    pub definitions: Vec<DefinitionSummary>,
    /// Card NULL-CANDIDATE-TRIAGE: the pointer actuals of calls to functions
    /// the unit neither defines nor declares (rule 14v).
    pub external_calls: Vec<ExternalCall>,
}

impl NullUnitReport {
    pub fn row(&self, function: &str) -> Option<&NullFunctionRow> {
        self.functions.iter().find(|row| row.function == function)
    }
}

/// The verdict of a row, as the core's four values.
pub fn row_verdict(row: &NullFunctionRow) -> NullVerdict {
    match row.verdict {
        "Safe" => NullVerdict::Safe,
        "Pending" => NullVerdict::Pending,
        "Unsafe" => NullVerdict::Unsafe,
        _ => NullVerdict::Unknown,
    }
}

fn render_source(source: &Source) -> String {
    source.render()
}

fn render_proof(proof: &Proof) -> String {
    match proof {
        Proof::Tested(line) => format!("tested:{line}"),
        Proof::Asserted(line) => format!("asserted:{line}"),
        Proof::Precondition(text) => format!("precondition:{text}"),
        Proof::NonNullResult(name) => format!("result:{name}"),
        Proof::Address => "address".into(),
        Proof::Moved(site) => format!("moved:{site}"),
        Proof::Infeasible => "path-search:infeasible".into(),
    }
}

/// Card NULL-TRIAGE-UNRESOLVED-PATHS (rule 15t): the proofs of a check the
/// path search removed: the search itself and, for each declaration it read
/// that the run's fold may withdraw, the proof naming it (so a withdrawal
/// makes the check a candidate again, rule 14w).
fn infeasibility_proofs(consulted: &BTreeSet<String>) -> BTreeSet<Proof> {
    let mut proofs = BTreeSet::from([Proof::Infeasible]);
    for name in consulted {
        let proof = if let Some(member) = name.strip_prefix("member:") {
            Some(format!("member:{member}"))
        } else if let Some(result) = name.strip_prefix("result:") {
            Some(format!("declared-result:{result}"))
        } else if let Some(range) = name.strip_prefix("range:") {
            Some(format!("declared-range:{range}"))
        } else if let Some(stable) = name.strip_prefix("stable:") {
            Some(format!("stable:{stable}"))
        } else {
            name.strip_prefix("declared:")
                .map(|declared| format!("declared:{declared}"))
        };
        if let Some(proof) = proof {
            proofs.insert(Proof::NonNullResult(proof));
        }
    }
    proofs
}

fn record(check: walk::CheckRecord) -> NullCheck {
    let (sources, proofs) = match &check.outcome {
        Outcome::Proved(proofs) | Outcome::Moved(proofs) => {
            (Vec::new(), proofs.iter().map(render_proof).collect())
        }
        Outcome::Candidate(sources) => (sources.iter().map(render_source).collect(), Vec::new()),
        Outcome::Held(hold) => (Vec::new(), vec![format!("held:{hold}")]),
        Outcome::Violation { .. } | Outcome::Excluded => (Vec::new(), Vec::new()),
    };
    NullCheck {
        id: check.id,
        kind: check.kind,
        line: check.line,
        subject: check.subject,
        outcome: check.outcome.class(),
        sources,
        proofs,
    }
}

/// The declared clauses of the bounds environment, by function.
fn declared_clauses(contracts: &BoundsContracts) -> BTreeMap<String, Declared> {
    contracts
        .null_derefs()
        .map(|(name, contract)| {
            let positions = contract
                .clauses
                .iter()
                .filter_map(|entry| match &entry.clause {
                    BoundsClause::NullDeref { parameter } => contract
                        .parameter(parameter)
                        .map(|(index, _)| (index, entry.text.clone())),
                    _ => None,
                })
                .collect();
            let held = contract.held().then(|| contract.holds().join("; "));
            (
                name.clone(),
                Declared {
                    parameters: contract.parameters.len(),
                    positions,
                    held,
                },
            )
        })
        .collect()
}

/// Card NULL-CANDIDATE-TRIAGE: the declared non-null members and results.
fn declared_members_and_results(
    contracts: &BoundsContracts,
) -> (
    BTreeMap<(String, String), MemberDecl>,
    BTreeMap<String, ResultDecl>,
) {
    let mut members = BTreeMap::new();
    let mut results = BTreeMap::new();
    for (name, contract) in contracts.null_declarations() {
        let held = contract.held().then(|| contract.holds().join("; "));
        for entry in &contract.clauses {
            match &entry.clause {
                BoundsClause::NonnullMember { tag, field } => {
                    let decl = MemberDecl {
                        host: name.clone(),
                        held: held.clone(),
                    };
                    // Two hosts of one member: held when either is.
                    members
                        .entry((tag.clone(), field.clone()))
                        .and_modify(|existing: &mut MemberDecl| {
                            if existing.held.is_none() {
                                existing.held.clone_from(&decl.held);
                            }
                        })
                        .or_insert(decl);
                }
                BoundsClause::NonnullResult => {
                    results.insert(name.clone(), ResultDecl { held: held.clone() });
                }
                _ => {}
            }
        }
    }
    (members, results)
}

/// Callees first: a post-order of the in-unit call graph (a recursive edge
/// is cut, so its callee's summary is not yet known: no clause, no result).
fn bottom_up(unit: &ast::Unit) -> Vec<String> {
    fn visit(name: &str, unit: &ast::Unit, seen: &mut BTreeSet<String>, out: &mut Vec<String>) {
        if !seen.insert(name.to_owned()) {
            return;
        }
        if let Some(definition) = unit.definitions.get(name) {
            let mut callees = BTreeSet::new();
            ast::callees(definition, &mut callees);
            for callee in callees {
                if unit.definitions.contains_key(&callee) {
                    visit(&callee, unit, seen, out);
                }
            }
        }
        out.push(name.to_owned());
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for name in unit.definitions.keys() {
        visit(name, unit, &mut seen, &mut out);
    }
    out
}

fn formal_names(definition: &Value) -> Vec<String> {
    kids(definition)
        .filter(|c| kind(c) == "ParmVarDecl")
        .map(|c| c["name"].as_str().unwrap_or("").to_owned())
        .collect()
}

/// What one definition's analysis produced besides its row.
struct Analysed {
    row: NullFunctionRow,
    summary: Summary,
    member_stores: Vec<MemberStore>,
    stable_stores: Vec<StableStore>,
    untyped_writes: Vec<UntypedWrite>,
    external_calls: Vec<ExternalCall>,
    export: DefinitionSummary,
    /// Card OTEL-PROTO-NULL-CONDITIONAL-READING: the inferred `quant
    /// wellformed` clauses (the allowed ones the walk used) and the inferred
    /// callee clauses a call did not discharge.
    wellformed: wellformed::Clauses,
    undischarged: BTreeSet<(String, usize)>,
}

/// Analyse one definition: its row and its in-unit summary. `allowed` are
/// the `quant wellformed` clauses the unit's fixpoint still admits at its
/// formals (rule 93).
fn analyze_function(
    env: &Env<'_>,
    name: &str,
    definition: &Value,
    allowed: &wellformed::Clauses,
) -> Analysed {
    let names = formal_names(definition);
    // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the formals marked
    // at entry: a declared clause in force, and every allowed one.
    let declared_wellformed = env
        .wellformed
        .declared
        .get(name)
        .filter(|d| d.parameters == names.len());
    let mut marks = allowed.clone();
    if let Some(declared) = declared_wellformed
        && declared.held.is_none()
    {
        marks.extend(declared.clauses.clone());
    }
    let pointers = kids(definition)
        .filter(|c| kind(c) == "ParmVarDecl")
        .map(|c| ast::is_pointer(ast::ty(c)))
        .collect::<Vec<_>>();
    let declared = env.declared.get(name);
    let mut entries = BTreeMap::new();
    let mut scope_clauses = Vec::new();
    let mut reasons_before = Vec::new();
    // Card NULL-MEMBER-INVARIANT-SCOPE (rule 14z): the function's declared
    // scope entries are preconditions of its row.
    let member_scope = env.scopes.get(name);
    if let Some(member_scope) = member_scope {
        if member_scope.parameters == names.len() {
            scope_clauses.extend(member_scope.entries.iter().map(|e| e.text.clone()));
        } else {
            reasons_before.push(format!(
                "null-declaration-withdrawn: `{name}`'s scope declaration does not match its C definition"
            ));
        }
    }
    if let Some(declared) = declared {
        if declared.parameters == names.len() {
            for (position, text) in &declared.positions {
                let entry = match &declared.held {
                    Some(hold) => Entry::Held(hold.clone()),
                    None => Entry::Declared(text.clone()),
                };
                entries.insert(*position, entry);
                scope_clauses.push(text.clone());
            }
        } else {
            reasons_before.push(format!(
                "null-declaration-withdrawn: `{name}`'s declaration does not match its C definition"
            ));
        }
    }
    // The inference pass (rule 14p): the body under its declared clauses
    // only; what every terminating path did first with each formal (and with
    // each stable member `P->FIELD`, card NULL-MEMBER-SCOPE-ENTRY-INFERENCE).
    let first = Walker::walk(env, name, definition, &entries, &[], &marks);
    let mut inferred = Vec::new();
    for (index, exits) in first.exits.iter().enumerate() {
        if pointers.get(index) == Some(&true)
            && core::inferred(exits)
            && !entries.contains_key(&index)
        {
            let text = format!("quant null-deref #{}", names[index]);
            inferred.push((index, text));
        }
    }
    let declared_scope_keys: BTreeSet<(usize, String)> = member_scope
        .filter(|s| s.parameters == names.len())
        .map(|s| {
            s.entries
                .iter()
                .map(|e| (e.position, e.field.clone()))
                .collect()
        })
        .unwrap_or_default();
    let mut inferred_scopes = Vec::new();
    for ((index, tag, field), exits) in &first.member_exits {
        if pointers.get(*index) == Some(&true)
            && core::inferred(exits)
            && !declared_scope_keys.contains(&(*index, field.clone()))
        {
            inferred_scopes.push(scope::ScopeEntry {
                position: *index,
                tag: tag.clone(),
                field: field.clone(),
                text: format!("nonnull_member_scope({tag}, {field}, {})", names[*index]),
            });
        }
    }
    let clause_standing = declared
        .map(|declared| {
            declared
                .positions
                .iter()
                .map(|(position, text)| ClauseStanding {
                    clause: text.clone(),
                    standing: core::clause_standing(
                        first.exits.get(*position).unwrap_or(&BTreeSet::new()),
                    ),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let walked = if inferred.is_empty() && inferred_scopes.is_empty() {
        first
    } else {
        for (index, text) in &inferred {
            entries.insert(*index, Entry::Inferred(text.clone()));
        }
        Walker::walk(env, name, definition, &entries, &inferred_scopes, &marks)
    };
    // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): an allowed clause
    // is inferred when the walk used its formal's mark.
    let inferred_wellformed = allowed
        .iter()
        .filter(|(position, _)| walked.wellformed_consulted.contains(position))
        .map(|(position, clause)| (*position, clause.clone()))
        .collect::<wellformed::Clauses>();
    let undischarged = walked.wellformed_undischarged.clone();
    // Card NULL-CANDIDATE-TRIAGE (rule 14r): each strong-source candidate's
    // path search; a validated path is a finding (provisional `Unsafe`).
    let mut walked = walked;
    let mut triage = Vec::new();
    let mut removed_by_search = BTreeSet::new();
    for check in &mut walked.checks {
        let Outcome::Candidate(sources) = &check.outcome else {
            continue;
        };
        if !sources
            .iter()
            .any(|s| STRONG_SOURCE_KINDS.contains(&s.kind()))
        {
            continue;
        }
        let found = witness::search(env, name, definition, &entries, &check.key);
        // Card NULL-TRIAGE-UNRESOLVED-PATHS (rule 15t): a proved-infeasible
        // candidate is removed: its check is proved by the search, resting
        // on every declaration the explored paths read.
        if qcore_core::null_paths::removes(&found.triage) {
            check.outcome = Outcome::Proved(infeasibility_proofs(&found.consulted));
            removed_by_search.extend(found.consulted.iter().cloned());
        }
        triage.push(TriageRecord {
            check: check.id,
            status: found.triage.as_str(),
            class: match found.triage {
                qcore_core::null_triage::Triage::Finding(class) => Some(class.as_str()),
                _ => None,
            },
            reason: found.reason,
            witness: found.witness,
            paths: found.runs,
        });
    }
    if !removed_by_search.is_empty() || triage.iter().any(|t| t.status == "infeasible") {
        walked.assumptions.insert(
            "path-search: every path of the body was explored and none reaches the removed dereference NULL (rule 15t; the search's facts, cached memory values forgotten at every call, store and variable assignment, are a review premise)".into(),
        );
        walked.consulted.extend(removed_by_search);
    }
    let outcomes = walked
        .checks
        .iter()
        .map(|check| check.outcome.clone())
        .collect::<Vec<_>>();
    let mut reasons = reasons_before;
    reasons.extend(walked.reasons.iter().cloned());
    let (verdict, mut reasons) = core::null_verdict(&outcomes, &reasons);
    let findings = triage.iter().filter(|t| t.status == "finding").count();
    let verdict = qcore_core::null_triage::triaged_verdict(verdict, findings);
    if findings > 0 {
        reasons.push(format!(
            "{}: {findings} validated path(s) to a NULL dereference (provisional; never an upstream defect)",
            qcore_core::null_triage::FINDING
        ));
    }
    let mut scope = String::from("unconditional");
    let mut conditions = scope_clauses
        .iter()
        .map(|text| format!("declared {text}"))
        .collect::<Vec<_>>();
    conditions.extend(inferred.iter().map(|(_, text)| format!("inferred {text}")));
    conditions.extend(
        inferred_scopes
            .iter()
            .map(|entry| format!("inferred {}", entry.text)),
    );
    if let Some(declared) = declared_wellformed {
        conditions.extend(
            declared
                .clauses
                .values()
                .map(|(_, text)| format!("declared {text}")),
        );
    }
    conditions.extend(
        inferred_wellformed
            .values()
            .map(|(_, text)| format!("inferred {text}")),
    );
    if !conditions.is_empty() {
        scope = format!(
            "conditional on `{name}`'s null-deref preconditions: {}",
            conditions.join("; ")
        );
    }
    let returns_non_null = walked.returns.as_ref().is_some_and(Nullness::is_non_null);
    let returns_null_on_a_path = walked.returns_null_on_a_path;
    let mut dependencies = walked.consulted.iter().cloned().collect::<Vec<_>>();
    if declared.is_some() || member_scope.is_some() || declared_wellformed.is_some() {
        dependencies.push(name.to_owned());
    }
    dependencies.sort();
    dependencies.dedup();
    let summary = Summary {
        derefs: inferred
            .iter()
            .map(|(index, _)| *index)
            .chain(
                declared
                    .filter(|d| d.held.is_none() && d.parameters == names.len())
                    .map(|d| d.positions.keys().copied().collect::<Vec<_>>())
                    .unwrap_or_default(),
            )
            .collect(),
        member_scopes: inferred_scopes.clone(),
        returns_non_null,
        dependencies: walked.consulted.clone(),
    };
    let external =
        definition["storageClass"].as_str() != Some("static") && definition["inline"] != true;
    let export = DefinitionSummary {
        function: name.to_owned(),
        external,
        parameters: names.len(),
        inferred: inferred
            .iter()
            .map(|(index, _)| (*index, names[*index].clone()))
            .collect(),
        returns_non_null,
        returns_null_on_a_path,
        dependencies: walked.consulted.iter().cloned().collect(),
        result_range: None,
        wellformed: inferred_wellformed
            .iter()
            .map(|(index, (_, text))| (*index, text.clone()))
            .collect(),
        body_sha256: None,
    };
    let finding_ids = triage
        .iter()
        .filter(|t| t.status == "finding")
        .map(|t| t.check)
        .collect::<BTreeSet<_>>();
    let row = NullFunctionRow {
        function: name.to_owned(),
        property: NULL_PROPERTY,
        verdict: verdict.as_str(),
        reasons,
        scope,
        assumptions: walked.assumptions.into_iter().collect(),
        checks: walked
            .checks
            .into_iter()
            .map(|check| {
                let finding = finding_ids.contains(&check.id);
                let mut recorded = record(check);
                if finding {
                    recorded.outcome = "finding";
                }
                recorded
            })
            .collect(),
        inferred_preconditions: inferred
            .iter()
            .map(|(index, _)| format!("#{}", names[*index]))
            .chain(inferred_scopes.iter().map(|entry| entry.text.clone()))
            .collect(),
        clause_standing,
        returns_non_null,
        contract_dependencies: dependencies,
        indirect_calls: walked.indirect_calls,
        triage,
        premises: Vec::new(),
    };
    Analysed {
        row,
        summary,
        member_stores: walked.member_stores,
        stable_stores: walked.stable_stores,
        untyped_writes: walked.untyped_writes,
        external_calls: walked.external_calls,
        export,
        wellformed: inferred_wellformed,
        undischarged,
    }
}

/// Keep each top-level declaration, compacted, as it is read.
struct TopSeed<'a> {
    unit: &'a mut ast::Unit,
}

impl<'de> serde::de::DeserializeSeed<'de> for TopSeed<'_> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> serde::de::Visitor<'de> for TopSeed<'_> {
    type Value = ();
    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a Clang translation-unit AST")
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            if key == "inner" {
                map.next_value_seed(InnerSeed {
                    unit: &mut *self.unit,
                })?;
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

struct InnerSeed<'a> {
    unit: &'a mut ast::Unit,
}

impl<'de> serde::de::DeserializeSeed<'de> for InnerSeed<'_> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> serde::de::Visitor<'de> for InnerSeed<'_> {
    type Value = ();
    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the translation unit's declarations")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(decl) = seq.next_element::<Value>()? {
            ast::read_declaration(self.unit, &decl);
        }
        Ok(())
    }
}

const ANALYSIS_STACK: usize = 256 << 20;

/// Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the walks of a unit
/// the `quant wellformed` fixpoint may take before it keeps no clause.
const WELLFORMED_PASSES: usize = 64;

/// One bottom-up walk of a unit's definitions.
#[derive(Default)]
struct Pass {
    rows: BTreeMap<String, NullFunctionRow>,
    summaries: BTreeMap<String, Summary>,
    member_stores: Vec<MemberStore>,
    stable_stores: Vec<StableStore>,
    untyped_writes: Vec<UntypedWrite>,
    external_calls: Vec<ExternalCall>,
    definitions: Vec<DefinitionSummary>,
    undischarged: BTreeSet<(String, usize)>,
}

fn resource_digest(resource: &ResourceContracts, checked_results: &BTreeSet<String>) -> String {
    let bytes = if checked_results.is_empty() {
        serde_json::to_vec(resource.functions()).unwrap_or_default()
    } else {
        serde_json::to_vec(&(resource.functions(), checked_results)).unwrap_or_default()
    };
    qcore_schemas::digest::sha256_hex(&bytes)
}

fn analyze_on_stack(
    preprocessed: &str,
    unit: &C11TranslationUnit<'_>,
    functions: &[String],
    resource: &ResourceContracts,
    bounds: &BoundsContracts,
    travelled: &BTreeMap<String, TravelledCallee>,
) -> Result<NullUnitReport, String> {
    use serde::de::DeserializeSeed;
    let mut read = ast::Unit::default();
    crate::typed_c_ast::translation_unit_ast_read(preprocessed, unit, |reader| {
        let mut deserializer =
            serde_json::Deserializer::from_reader(std::io::BufReader::new(reader));
        deserializer.disable_recursion_limit();
        TopSeed { unit: &mut read }.deserialize(&mut deserializer)
    })?;
    let newlines = preprocessed
        .bytes()
        .enumerate()
        .filter(|(_, b)| *b == b'\n')
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    // Card PLATFORM-ONLY-DECLARATION-SCOPE: the declarations of the unit's own
    // target, as the custody analysis reads them.
    let resource = crate::legacy_c::contracts_for_unit_target(&unit.preprocessor_options, resource);
    let resource = resource.as_ref();
    // Card BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE: apply `[[quant #platform ...]]`
    // bounds declarations only under the unit's own target.
    let bounds = crate::legacy_c::bounds_for_unit_target(&unit.preprocessor_options, bounds);
    let bounds = bounds.as_ref();
    // Rule 37: a custody specification is not an unchecked null-result
    // declaration. Independent null summaries are still derived bottom-up.
    let checked_results =
        qcore_contract::contract_loader::declared_checked_specifications(resource)?
            .into_iter()
            .filter(|name| {
                resource.functions().get(name).is_some_and(|contract| {
                    matches!(
                        contract.result,
                        qcore_schemas::contract::ResourceReturnMode::Owned { nullable: false }
                            | qcore_schemas::contract::ResourceReturnMode::Reallocated {
                                nullable: false,
                                ..
                            }
                            | qcore_schemas::contract::ResourceReturnMode::Derived {
                                nullable: false,
                                ..
                            }
                    ) || contract
                        .multi_parent_borrow
                        .as_ref()
                        .is_some_and(|effect| !effect.nullable)
                })
            })
            .collect::<BTreeSet<_>>();
    // Card RSCM-NO-RETURN-OUTSIDE-CUSTODY: callees declared with
    // `resource_no_return()` in `resource`, read once per unit.
    let declared_no_return = crate::call_exits::declared_no_return(resource);
    let declared = declared_clauses(bounds);
    let (members, results) = declared_members_and_results(bounds);
    let (stable, scopes) = scope::declared_stable_and_scopes(bounds);
    // Card LIBRDKAFKA-PLUGIN-PREMISE-REMAINDER: the member facts' premises.
    let premises = member_fact_premises(bounds);
    // Card NULL-TRIAGE-UNRESOLVED-PATHS (rule 15q): declared result ranges,
    // each checked against this unit's own body of the function (a refuting
    // body takes it out of force here; the run's fold withdraws it), and this
    // unit's validated summaries of integer result ranges.
    // Card CELL-GUARD-RESULT-RANGE-CHECKED (C09.4): a C library result set
    // is among them, unbound where this unit defines the name.
    let mut ranges = range::declared_ranges(bounds, &read);
    let mut range_evidence = BTreeMap::new();
    let names = ranges.keys().cloned().collect::<Vec<_>>();
    for name in names {
        if let Some(definition) = read.definitions.get(&name) {
            let decl = ranges[&name].clone();
            let evidence = range::evidence(&name, definition, &read, &ranges, &decl);
            if let Some(entry) = ranges.get_mut(&name) {
                entry.refuted = evidence == qcore_core::null_triage::ResultEvidence::Refuted;
            }
            range_evidence.insert(name.clone(), range::evidence_name(evidence));
        }
    }
    let range_summaries = read
        .definitions
        .keys()
        .filter_map(|name| range::summary(name, &read, &ranges).map(|range| (name.clone(), range)))
        .collect::<BTreeMap<_, _>>();
    // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the declared
    // `quant wellformed` clauses, the well-formed results in force and the
    // eligible formals; a unit with none is walked once, as before.
    let (wellformed_declared, wellformed_results) = wellformed::declared(bounds);
    let taken = wellformed::address_taken(&read);
    let mut allowed = read
        .definitions
        .iter()
        .filter(|(name, _)| !taken.contains(*name) && !wellformed_declared.contains_key(*name))
        .map(|(name, definition)| (name.clone(), wellformed::eligible(&read, definition)))
        .filter(|(_, clauses)| !clauses.is_empty())
        .collect::<BTreeMap<_, _>>();
    let mut fallback = allowed.clone();
    // Card NULL-SYSTEM-CONFIGURATION-AMBIGUITY (rule 14v): each definition's
    // source identity, the digest of its own text.
    let bodies = read
        .spans
        .iter()
        .filter_map(|(name, (from, to))| {
            preprocessed.get(*from..*to).map(|text| {
                (
                    name.clone(),
                    qcore_schemas::digest::sha256_hex(text.as_bytes()),
                )
            })
        })
        .collect::<BTreeMap<_, _>>();
    let order = bottom_up(&read);
    let selected = functions.iter().collect::<BTreeSet<_>>();
    let no_clauses = wellformed::Clauses::new();
    let mut passes = 0usize;
    let pass = loop {
        passes += 1;
        let mut pass = Pass::default();
        let mut wellformed_summaries = BTreeMap::new();
        for name in &order {
            let Some(definition) = read.definitions.get(name) else {
                continue;
            };
            let env = Env {
                unit: &read,
                resource,
                declared_no_return: &declared_no_return,
                checked_results: &checked_results,
                declared: &declared,
                summaries: &pass.summaries,
                travelled,
                newlines: &newlines,
                members: &members,
                results: &results,
                stable: &stable,
                scopes: &scopes,
                ranges: &ranges,
                range_summaries: &range_summaries,
                wellformed: wellformed::View {
                    results: &wellformed_results,
                    declared: &wellformed_declared,
                    summaries: &wellformed_summaries,
                    fallback: &fallback,
                },
            };
            let clauses = allowed.get(name).unwrap_or(&no_clauses);
            let mut analysed = analyze_function(&env, name, definition, clauses);
            analysed.export.result_range = range_evidence.get(name).copied();
            analysed.export.body_sha256 = bodies.get(name).cloned();
            pass.member_stores.extend(analysed.member_stores);
            pass.stable_stores.extend(analysed.stable_stores);
            pass.untyped_writes.extend(analysed.untyped_writes);
            if selected.contains(name) {
                pass.external_calls.extend(analysed.external_calls);
                pass.rows.insert(name.clone(), analysed.row);
            }
            pass.definitions.push(analysed.export);
            pass.summaries.insert(name.clone(), analysed.summary);
            pass.undischarged.extend(analysed.undischarged);
            if !analysed.wellformed.is_empty() {
                wellformed_summaries.insert(name.clone(), analysed.wellformed);
            }
        }
        // Keep only the clauses the walk used and every call site
        // discharged; stop when nothing is removed.
        let next = wellformed_summaries
            .iter()
            .map(|(name, clauses)| {
                let kept = clauses
                    .iter()
                    .filter(|(position, _)| {
                        !pass.undischarged.contains(&(name.clone(), **position))
                    })
                    .map(|(position, clause)| (*position, clause.clone()))
                    .collect::<wellformed::Clauses>();
                (name.clone(), kept)
            })
            .filter(|(_, clauses)| !clauses.is_empty())
            .collect::<BTreeMap<_, _>>();
        if next == allowed && wellformed_summaries == fallback {
            break pass;
        }
        if passes >= WELLFORMED_PASSES {
            // Fail-closed: no clause is kept; one last walk as before.
            allowed.clear();
            fallback.clear();
            if passes > WELLFORMED_PASSES {
                break pass;
            }
            continue;
        }
        fallback = next.clone();
        allowed = next;
    };
    let Pass {
        mut rows,
        member_stores,
        stable_stores,
        untyped_writes,
        external_calls,
        definitions,
        ..
    } = pass;
    let rows = functions
        .iter()
        .map(|name| {
            rows.remove(name).unwrap_or_else(|| NullFunctionRow {
                function: name.clone(),
                property: NULL_PROPERTY,
                verdict: "Unknown",
                reasons: vec![
                    "null-import-failure: no definition of the function in the unit's AST".into(),
                ],
                scope: "unconditional".into(),
                assumptions: Vec::new(),
                checks: Vec::new(),
                inferred_preconditions: Vec::new(),
                clause_standing: Vec::new(),
                returns_non_null: false,
                contract_dependencies: Vec::new(),
                indirect_calls: 0,
                triage: Vec::new(),
                premises: Vec::new(),
            })
        })
        .map(|mut row| {
            attach_premises(&mut row, &premises);
            row
        })
        .collect();
    Ok(NullUnitReport {
        property: NULL_PROPERTY,
        model_version: core::NULL_MODEL_VERSION,
        source_sha256: qcore_schemas::digest::sha256_hex(preprocessed.as_bytes()),
        contracts_sha256: bounds.digest(),
        resource_contracts_sha256: resource_digest(resource, &checked_results),
        functions: rows,
        member_stores,
        stable_stores,
        untyped_whole_object_writes: untyped_writes,
        definitions,
        external_calls,
    })
}

/// The null report of the selected functions of an already preprocessed unit
/// (the text the custody analysis read), under the resource environment
/// (result nullability) and the bounds environment (the clauses).
pub fn analyze_null_preprocessed(
    preprocessed: &str,
    unit: &C11TranslationUnit<'_>,
    functions: &[String],
    resource: &ResourceContracts,
    bounds: &BoundsContracts,
) -> Result<NullUnitReport, String> {
    analyze_null_preprocessed_with_travelled(
        preprocessed,
        unit,
        functions,
        resource,
        bounds,
        &BTreeMap::new(),
    )
}

/// Card NULL-TRAVEL-CALLER-REINFERENCE: [`analyze_null_preprocessed`] with
/// confirmed cross-unit callee preconditions (`travelled`) in the caller's
/// environment so callers whose untested formal reaches a confirmed callee on
/// every terminating path re-infer their own `quant null-deref` clause.
pub fn analyze_null_preprocessed_with_travelled(
    preprocessed: &str,
    unit: &C11TranslationUnit<'_>,
    functions: &[String],
    resource: &ResourceContracts,
    bounds: &BoundsContracts,
    travelled: &BTreeMap<String, TravelledCallee>,
) -> Result<NullUnitReport, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(ANALYSIS_STACK)
            .spawn_scoped(scope, || {
                analyze_on_stack(preprocessed, unit, functions, resource, bounds, travelled)
            })
            .map_err(|error| format!("cannot start the null reader: {error}"))?
            .join()
            .map_err(|_| "the null reader panicked".to_owned())?
    })
}

/// Card **CELL-GUARD-RESULT-RANGE-CHECKED** (contract specification C09.4,
/// gateway rule 38e): the result set of `function`'s body in the configured
/// unit, derived as the null property's summaries are, reading only the C
/// library's result sets (the flexible `result_set` declarations of `bounds`)
/// and the unit's own helpers. `quirin-audit pin --bounds --derive-results`
/// reads it; nothing here runs during an audit.
///
/// # Errors
///
/// The unit does not validate or preprocess, Clang's AST cannot be read, or
/// the unit defines no `function` with an integer result.
pub fn derive_result_set_c11(
    unit: &C11TranslationUnit<'_>,
    function: &str,
    bounds: &BoundsContracts,
) -> Result<ResultDerivation, String> {
    let preprocessed =
        crate::legacy_c::validate_unrestricted_c11(unit).map_err(|e| format!("{e:?}"))?;
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(ANALYSIS_STACK)
            .spawn_scoped(scope, || {
                use serde::de::DeserializeSeed;
                let mut read = ast::Unit::default();
                crate::typed_c_ast::translation_unit_ast_read(&preprocessed, unit, |reader| {
                    let mut deserializer =
                        serde_json::Deserializer::from_reader(std::io::BufReader::new(reader));
                    deserializer.disable_recursion_limit();
                    TopSeed { unit: &mut read }.deserialize(&mut deserializer)
                })?;
                let bounds =
                    crate::legacy_c::bounds_for_unit_target(&unit.preprocessor_options, bounds);
                let mut declared = range::declared_ranges(bounds.as_ref(), &read);
                declared.retain(|_, decl| decl.flexible);
                range::Deriver::new(&read, &declared)
                    .derive(function)
                    .ok_or_else(|| {
                        format!(
                            "the unit defines no `{function}` whose integer result set can be derived"
                        )
                    })
            })
            .map_err(|error| format!("cannot start the result derivation: {error}"))?
            .join()
            .map_err(|_| "the result derivation panicked".to_owned())?
    })
}

/// Card **CELL-RESULT-SET-WRITTEN-SET-DERIVATION** (contract specification
/// C09.4, gateway rule 38e as amended): `function`'s written sets in the
/// configured unit, one per requested `(parameter position, element,
/// class)`, derived from its body chain reading only the C library's result
/// and written sets (the flexible declarations of `bounds`) and the unit's
/// own helpers ([`written`]'s module docs). `quirin-audit pin --bounds
/// --derive-results` reads it; nothing here runs during an audit.
///
/// # Errors
///
/// The unit does not validate or preprocess, or Clang's AST cannot be read;
/// a slot nothing is derived for is its own `Err` with the reason.
pub fn derive_written_sets_c11(
    unit: &C11TranslationUnit<'_>,
    function: &str,
    slots: &[(usize, u32, i128)],
    bounds: &BoundsContracts,
) -> Result<Vec<Result<WrittenDerived, String>>, String> {
    let preprocessed =
        crate::legacy_c::validate_unrestricted_c11(unit).map_err(|e| format!("{e:?}"))?;
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(ANALYSIS_STACK)
            .spawn_scoped(scope, || {
                use serde::de::DeserializeSeed;
                let mut read = ast::Unit::default();
                crate::typed_c_ast::translation_unit_ast_read(&preprocessed, unit, |reader| {
                    let mut deserializer =
                        serde_json::Deserializer::from_reader(std::io::BufReader::new(reader));
                    deserializer.disable_recursion_limit();
                    TopSeed { unit: &mut read }.deserialize(&mut deserializer)
                })?;
                let bounds =
                    crate::legacy_c::bounds_for_unit_target(&unit.preprocessor_options, bounds);
                let mut declared = range::declared_ranges(bounds.as_ref(), &read);
                declared.retain(|_, decl| decl.flexible);
                let stated = written::declared_written(bounds.as_ref(), &declared);
                Ok(slots
                    .iter()
                    .map(|(parameter, element, class)| {
                        written::WrittenDeriver::new(&read, &declared, &stated)
                            .derive(function, *parameter, *element, *class)
                    })
                    .collect())
            })
            .map_err(|error| format!("cannot start the written-set derivation: {error}"))?
            .join()
            .map_err(|_| "the written-set derivation panicked".to_owned())?
    })
}

/// [`analyze_null_preprocessed`] after the gateway's own validation and
/// preprocessing of `unit`.
pub fn analyze_null_c11(
    unit: &C11TranslationUnit<'_>,
    functions: &[String],
    resource: &ResourceContracts,
    bounds: &BoundsContracts,
) -> Result<NullUnitReport, String> {
    let preprocessed =
        crate::legacy_c::validate_unrestricted_c11(unit).map_err(|e| format!("{e:?}"))?;
    analyze_null_preprocessed(&preprocessed, unit, functions, resource, bounds)
}

/// Card NULL-TRAVEL-CALLER-REINFERENCE: [`analyze_null_c11`] with confirmed
/// cross-unit callee preconditions (`travelled`) in the caller's environment.
pub fn analyze_null_c11_with_travelled(
    unit: &C11TranslationUnit<'_>,
    functions: &[String],
    resource: &ResourceContracts,
    bounds: &BoundsContracts,
    travelled: &BTreeMap<String, TravelledCallee>,
) -> Result<NullUnitReport, String> {
    let preprocessed =
        crate::legacy_c::validate_unrestricted_c11(unit).map_err(|e| format!("{e:?}"))?;
    analyze_null_preprocessed_with_travelled(
        &preprocessed,
        unit,
        functions,
        resource,
        bounds,
        travelled,
    )
}
