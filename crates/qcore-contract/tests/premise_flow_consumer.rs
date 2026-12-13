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

//! Positive, negative, 9-coordinate, refutation, and invalidation controls for
//! the bounded production checked premise-flow consumer (`FL-04`).

#[path = "../../qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use qcore_contract::{
    contract_loader,
    guarded_decomposition::{self as guarded, Inline, Lowered},
    hypothesis,
    premise_flow_consumer::{
        self as consumer, CJSON_DETACH_DECLARATION, CJSON_DETACH_ELIGIBLE_ATOMS,
        CJSON_DETACH_ELIGIBLE_GUARDED_SYMBOLS, CJSON_DETACH_MODULE, CheckedAtomEvidence,
        CheckedGuardedEvidence, CheckedOutcome, ConsumerInput, ScopedTarget,
    },
};
use qcore_schemas::{
    hypothesis::{Context, Disposition, Graph, Warrant},
    premise_flow::View,
    verdict::Verdict,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct ProductionFixture {
    target: ScopedTarget,
    sources: BTreeMap<String, String>,
    source_sha256: String,
    graph: Graph,
    graph_sha256: String,
    inline: Inline,
    lowered: Lowered,
    context: Context,
}

impl ProductionFixture {
    fn load() -> Self {
        let target = ScopedTarget::cjson_detach_resource();
        let source = fs::read_to_string(root().join(CJSON_DETACH_MODULE)).unwrap();
        let source_sha256 = qcore_schemas::sha256_hex(source.as_bytes());
        let sources = BTreeMap::from([(CJSON_DETACH_MODULE.to_string(), source.clone())]);
        let graphs = hypothesis::replay(&sources).unwrap();
        let graph = graphs[CJSON_DETACH_DECLARATION].clone();
        let graph_sha256 = hypothesis::digest(&graph).unwrap();
        let parsed = qcore_frontend::frontend::parse_source_program(&source).unwrap();
        let decl = parsed
            .declarations
            .iter()
            .find(|d| d.value.name == CJSON_DETACH_DECLARATION)
            .unwrap();
        let inline = guarded::declaration(&decl.value, &graph).unwrap().unwrap();
        let lowered = guarded::replay_inline(
            View::Resource,
            &sources,
            CJSON_DETACH_MODULE,
            CJSON_DETACH_DECLARATION,
            &graph,
            &inline,
        )
        .unwrap();
        let context = Context {
            artifact: "cjson.c#cJSON_DetachItemViaPointer".into(),
            property: "resource".into(),
            semantic_profile: "c11-cjson-detach-v1".into(),
            scope: "cJSON_DetachItemViaPointer;9-atom-guarded-v1".into(),
            bounds: "single-thread;bounded-list-representation".into(),
            assumptions: "observed-caller-and-representation-witness".into(),
            source_identity: source_sha256.clone(),
            build_identity: "linux-x86_64-clang18-c11".into(),
            evidence_version: "premise-flow-consumer.v1".into(),
        };
        Self {
            target,
            sources,
            source_sha256,
            graph,
            graph_sha256,
            inline,
            lowered,
            context,
        }
    }

    fn atom_evidence(&self, overrides: &[(&str, Disposition)]) -> Vec<CheckedAtomEvidence> {
        let ov: BTreeMap<&str, Disposition> = overrides.iter().copied().collect();
        CJSON_DETACH_ELIGIBLE_ATOMS
            .iter()
            .map(|&atom| {
                let atom_sha256 = qcore_schemas::sha256_hex(
                    &serde_json::to_vec(&self.graph.atoms[atom]).unwrap(),
                );
                CheckedAtomEvidence {
                    atom: atom.into(),
                    atom_sha256,
                    context: self.context.clone(),
                    disposition: ov.get(atom).copied().unwrap_or(Disposition::Supported),
                    warrant: Warrant::Observed,
                    reference: format!("observed://cjson/{atom}"),
                }
            })
            .collect()
    }

    fn guarded_evidence(&self, overrides: &[(&str, Disposition)]) -> Vec<CheckedGuardedEvidence> {
        let ov: BTreeMap<&str, Disposition> = overrides.iter().copied().collect();
        CJSON_DETACH_ELIGIBLE_GUARDED_SYMBOLS
            .iter()
            .map(|&symbol| {
                let default_disp = match symbol {
                    "invalid_membership" | "failure_case" => Disposition::Refuted,
                    _ => Disposition::Supported,
                };
                CheckedGuardedEvidence {
                    symbol: symbol.into(),
                    symbol_sha256: self.lowered.symbol_sha256(symbol).unwrap(),
                    context: self.context.clone(),
                    disposition: ov.get(symbol).copied().unwrap_or(default_disp),
                    warrant: Warrant::Observed,
                    reference: format!("observed://cjson/guarded/{symbol}"),
                }
            })
            .collect()
    }
}

fn mutate_coordinate(base: &Context, index: usize, value: &str) -> Context {
    let mut c = base.clone();
    match index {
        0 => c.artifact = value.into(),
        1 => c.property = value.into(),
        2 => c.semantic_profile = value.into(),
        3 => c.scope = value.into(),
        4 => c.bounds = value.into(),
        5 => c.assumptions = value.into(),
        6 => c.source_identity = value.into(),
        7 => c.build_identity = value.into(),
        8 => c.evidence_version = value.into(),
        _ => unreachable!(),
    }
    c
}

#[test]
fn positive_complete_observed_evidence_discharges_but_contributes_unknown_without_correspondence() {
    let f = ProductionFixture::load();
    let atoms = f.atom_evidence(&[]);
    let guarded = f.guarded_evidence(&[]);
    let input = ConsumerInput {
        target: &f.target,
        sources: &f.sources,
        expected_graph: &f.graph,
        expected_guarded: &f.inline,
        expected_source_sha256: &f.source_sha256,
        expected_graph_sha256: &f.graph_sha256,
        held_context: &f.context,
        presented_context: &f.context,
        epoch: 1,
        atom_evidence: &atoms,
        guarded_evidence: &guarded,
    };

    let discharge = consumer::consume(&input).unwrap();
    assert_eq!(discharge.outcome(), CheckedOutcome::Discharged);
    assert_eq!(discharge.flow_disposition(), Disposition::Supported);
    assert_eq!(discharge.epoch(), 1);
    assert_eq!(discharge.atom_dependencies().len(), 9);
    assert_eq!(discharge.guarded_dependencies().len(), 17);

    let revoked = BTreeSet::new();
    assert_eq!(
        discharge.verdict_contribution(None, &f.context, 1, &revoked),
        Verdict::Unknown
    );
    // Caller-presented `Warrant::Observed` evidence is held antecedent
    // evidence, not source truth: without a `SourceCorrespondence` (no producer
    // exists in this slice) a discharge never contributes `Safe`, so a Safe
    // caller is demoted to Unknown and no non-Safe caller is rescued.
    assert_eq!(
        discharge.compose_verdict(Verdict::Safe, None, &f.context, 1, &revoked),
        Verdict::Unknown
    );
    assert_eq!(
        discharge.compose_verdict(Verdict::Pending, None, &f.context, 1, &revoked),
        Verdict::Unknown
    );
    assert_eq!(
        discharge.compose_verdict(Verdict::Unknown, None, &f.context, 1, &revoked),
        Verdict::Unknown
    );
    assert_eq!(
        discharge.compose_verdict(Verdict::Unsafe, None, &f.context, 1, &revoked),
        Verdict::Unsafe
    );

    // Legacy contract erasure/classification stays intact.
    let premises = contract_loader::declaration_premises(&f.sources).unwrap();
    assert!(
        premises[CJSON_DETACH_DECLARATION]
            .iter()
            .any(|p| p.name == "detach_list_representation")
    );
}

#[test]
fn every_nine_coordinate_mismatch_or_blank_refuses_and_never_contributes_safe() {
    let f = ProductionFixture::load();
    let atoms = f.atom_evidence(&[]);
    let guarded = f.guarded_evidence(&[]);
    let valid_input = ConsumerInput {
        target: &f.target,
        sources: &f.sources,
        expected_graph: &f.graph,
        expected_guarded: &f.inline,
        expected_source_sha256: &f.source_sha256,
        expected_graph_sha256: &f.graph_sha256,
        held_context: &f.context,
        presented_context: &f.context,
        epoch: 1,
        atom_evidence: &atoms,
        guarded_evidence: &guarded,
    };
    let discharge = consumer::consume(&valid_input).unwrap();
    let revoked = BTreeSet::new();

    for coord in 0..9 {
        let foreign = mutate_coordinate(&f.context, coord, "foreign-coordinate");
        let blank = mutate_coordinate(&f.context, coord, "   ");

        // Presented context mismatch refuses.
        let mut bad_presented = ConsumerInput {
            presented_context: &foreign,
            ..valid_input
        };
        assert!(consumer::consume(&bad_presented).is_err());

        // Blank held/presented context refuses.
        bad_presented.held_context = &blank;
        bad_presented.presented_context = &blank;
        assert!(consumer::consume(&bad_presented).is_err());

        // Foreign atom evidence context refuses.
        let mut bad_atoms = atoms.clone();
        bad_atoms[0].context = foreign.clone();
        let bad_atom_input = ConsumerInput {
            atom_evidence: &bad_atoms,
            ..valid_input
        };
        assert!(consumer::consume(&bad_atom_input).is_err());

        // Foreign guarded evidence context refuses.
        let mut bad_guarded = guarded.clone();
        bad_guarded[0].context = foreign.clone();
        let bad_guarded_input = ConsumerInput {
            guarded_evidence: &bad_guarded,
            ..valid_input
        };
        assert!(consumer::consume(&bad_guarded_input).is_err());

        // Foreign context on verdict_contribution fails closed to Unknown.
        assert_eq!(
            discharge.verdict_contribution(None, &foreign, 1, &revoked),
            Verdict::Unknown
        );
    }
}

#[test]
fn out_of_scope_target_stale_identity_and_non_observed_warrants_refuse() {
    let f = ProductionFixture::load();
    let atoms = f.atom_evidence(&[]);
    let guarded = f.guarded_evidence(&[]);
    let base = ConsumerInput {
        target: &f.target,
        sources: &f.sources,
        expected_graph: &f.graph,
        expected_guarded: &f.inline,
        expected_source_sha256: &f.source_sha256,
        expected_graph_sha256: &f.graph_sha256,
        held_context: &f.context,
        presented_context: &f.context,
        epoch: 1,
        atom_evidence: &atoms,
        guarded_evidence: &guarded,
    };

    // Epoch 0 refuses.
    assert!(consumer::consume(&ConsumerInput { epoch: 0, ..base }).is_err());

    // Out-of-scope target refuses.
    let mut foreign_target = f.target.clone();
    foreign_target.declaration = "cJSON_Delete".into();
    assert!(
        consumer::consume(&ConsumerInput {
            target: &foreign_target,
            ..base
        })
        .is_err()
    );

    let mut wrong_view = f.target.clone();
    wrong_view.view = View::Bounds;
    assert!(
        consumer::consume(&ConsumerInput {
            target: &wrong_view,
            ..base
        })
        .is_err()
    );

    // Stale source or graph digest refuses.
    assert!(
        consumer::consume(&ConsumerInput {
            expected_source_sha256: &"0".repeat(64),
            ..base
        })
        .is_err()
    );
    assert!(
        consumer::consume(&ConsumerInput {
            expected_graph_sha256: &"0".repeat(64),
            ..base
        })
        .is_err()
    );

    // Every non-Observed warrant refuses on both atom and guarded evidence.
    for warrant in [
        Warrant::Declared,
        Warrant::HumanReviewed,
        Warrant::Derived,
        Warrant::ProviderProposed,
    ] {
        let mut bad_atoms = atoms.clone();
        bad_atoms[0].warrant = warrant;
        assert!(
            consumer::consume(&ConsumerInput {
                atom_evidence: &bad_atoms,
                ..base
            })
            .is_err()
        );

        let mut bad_guarded = guarded.clone();
        bad_guarded[0].warrant = warrant;
        assert!(
            consumer::consume(&ConsumerInput {
                guarded_evidence: &bad_guarded,
                ..base
            })
            .is_err()
        );
    }

    // Missing or duplicate atom/guarded evidence refuses.
    assert!(
        consumer::consume(&ConsumerInput {
            atom_evidence: &atoms[..8],
            ..base
        })
        .is_err()
    );
    assert!(
        consumer::consume(&ConsumerInput {
            guarded_evidence: &guarded[..16],
            ..base
        })
        .is_err()
    );

    let mut dup_atoms = atoms.clone();
    dup_atoms.push(atoms[0].clone());
    assert!(
        consumer::consume(&ConsumerInput {
            atom_evidence: &dup_atoms,
            ..base
        })
        .is_err()
    );

    // Split-brain disagreement between atom and guarded symbol refuses.
    let disagree_guarded = f.guarded_evidence(&[("detach_chain", Disposition::Open)]);
    assert!(
        consumer::consume(&ConsumerInput {
            guarded_evidence: &disagree_guarded,
            ..base
        })
        .is_err()
    );
}

#[test]
fn open_and_refuted_antecedents_fail_closed_and_never_mint_unsafe() {
    let f = ProductionFixture::load();
    let revoked = BTreeSet::new();

    // 1. Open forbidden condition (invalid_membership = Open) stays Open -> Unknown.
    let atoms = f.atom_evidence(&[]);
    let open_forbid = f.guarded_evidence(&[("invalid_membership", Disposition::Open)]);
    let res = consumer::consume(&ConsumerInput {
        target: &f.target,
        sources: &f.sources,
        expected_graph: &f.graph,
        expected_guarded: &f.inline,
        expected_source_sha256: &f.source_sha256,
        expected_graph_sha256: &f.graph_sha256,
        held_context: &f.context,
        presented_context: &f.context,
        epoch: 1,
        atom_evidence: &atoms,
        guarded_evidence: &open_forbid,
    })
    .unwrap();
    assert_eq!(res.outcome(), CheckedOutcome::Open);
    assert_eq!(
        res.verdict_contribution(None, &f.context, 1, &revoked),
        Verdict::Unknown
    );

    // 2. Open alternative case (failure_case = Open) stays Open -> Unknown.
    let open_case = f.guarded_evidence(&[("failure_case", Disposition::Open)]);
    let res = consumer::consume(&ConsumerInput {
        target: &f.target,
        sources: &f.sources,
        expected_graph: &f.graph,
        expected_guarded: &f.inline,
        expected_source_sha256: &f.source_sha256,
        expected_graph_sha256: &f.graph_sha256,
        held_context: &f.context,
        presented_context: &f.context,
        epoch: 1,
        atom_evidence: &atoms,
        guarded_evidence: &open_case,
    })
    .unwrap();
    assert_eq!(res.outcome(), CheckedOutcome::Open);
    assert_eq!(
        res.verdict_contribution(None, &f.context, 1, &revoked),
        Verdict::Unknown
    );

    // 3. Supported forbidden condition (invalid_membership = Supported) -> Refuted,
    //    contributes Unknown (NEVER Unsafe!).
    let triggered_forbid = f.guarded_evidence(&[("invalid_membership", Disposition::Supported)]);
    let res = consumer::consume(&ConsumerInput {
        target: &f.target,
        sources: &f.sources,
        expected_graph: &f.graph,
        expected_guarded: &f.inline,
        expected_source_sha256: &f.source_sha256,
        expected_graph_sha256: &f.graph_sha256,
        held_context: &f.context,
        presented_context: &f.context,
        epoch: 1,
        atom_evidence: &atoms,
        guarded_evidence: &triggered_forbid,
    })
    .unwrap();
    assert_eq!(res.outcome(), CheckedOutcome::Refuted);
    assert_eq!(
        res.verdict_contribution(None, &f.context, 1, &revoked),
        Verdict::Unknown
    );
    assert_eq!(
        res.compose_verdict(Verdict::Safe, None, &f.context, 1, &revoked),
        Verdict::Unknown
    );

    // 4. Refuted prerequisite atom -> Refuted, contributes Unknown (NEVER Unsafe!).
    let refuted_atoms = f.atom_evidence(&[("detach_no_writer", Disposition::Refuted)]);
    let refuted_guarded = f.guarded_evidence(&[("detach_no_writer", Disposition::Refuted)]);
    let res = consumer::consume(&ConsumerInput {
        target: &f.target,
        sources: &f.sources,
        expected_graph: &f.graph,
        expected_guarded: &f.inline,
        expected_source_sha256: &f.source_sha256,
        expected_graph_sha256: &f.graph_sha256,
        held_context: &f.context,
        presented_context: &f.context,
        epoch: 1,
        atom_evidence: &refuted_atoms,
        guarded_evidence: &refuted_guarded,
    })
    .unwrap();
    assert_eq!(res.outcome(), CheckedOutcome::Refuted);
    assert_eq!(res.flow_disposition(), Disposition::Refuted);
    assert_eq!(
        res.verdict_contribution(None, &f.context, 1, &revoked),
        Verdict::Unknown
    );
}

#[test]
fn versioned_invalidation_propagates_dependents_and_revokes_prior_epoch() {
    let f = ProductionFixture::load();
    let atoms = f.atom_evidence(&[]);
    let guarded = f.guarded_evidence(&[]);
    let discharge = consumer::consume(&ConsumerInput {
        target: &f.target,
        sources: &f.sources,
        expected_graph: &f.graph,
        expected_guarded: &f.inline,
        expected_source_sha256: &f.source_sha256,
        expected_graph_sha256: &f.graph_sha256,
        held_context: &f.context,
        presented_context: &f.context,
        epoch: 1,
        atom_evidence: &atoms,
        guarded_evidence: &guarded,
    })
    .unwrap();
    assert_eq!(discharge.outcome(), CheckedOutcome::Discharged);

    // Foreign context, non-advancing epoch, empty symbols, and unknown symbol all refuse.
    let foreign = mutate_coordinate(&f.context, 0, "other.c#other");
    assert!(consumer::invalidate(&discharge, &foreign, 2, &["detach_no_writer".into()]).is_err());
    assert!(consumer::invalidate(&discharge, &f.context, 1, &["detach_no_writer".into()]).is_err());
    assert!(consumer::invalidate(&discharge, &f.context, 0, &["detach_no_writer".into()]).is_err());
    assert!(consumer::invalidate(&discharge, &f.context, 2, &[]).is_err());
    assert!(consumer::invalidate(&discharge, &f.context, 2, &["nonexistent".into()]).is_err());

    // Valid invalidation propagates through detach -> cases -> terminals and
    // returns post_invalidation_outcome == Open (never Refuted or Unsafe).
    let receipt =
        consumer::invalidate(&discharge, &f.context, 2, &["detach_no_writer".into()]).unwrap();
    assert_eq!(
        receipt.retired_discharge_sha256(),
        discharge.discharge_sha256()
    );
    assert_eq!(receipt.prior_epoch(), 1);
    assert_eq!(receipt.new_epoch(), 2);
    assert_eq!(receipt.post_invalidation_outcome(), CheckedOutcome::Open);
    for expected_recheck in [
        "detach_no_writer",
        "detach",
        "success_case",
        "failure_case",
        "remaining_list_valid",
        "original_list_unchanged",
    ] {
        assert!(
            receipt
                .symbols_requiring_recheck()
                .iter()
                .any(|s| s == expected_recheck),
            "missing dependent recheck symbol {expected_recheck}"
        );
    }
    assert!(!receipt.affected_guard_indices().is_empty());
    assert!(!receipt.affected_alternative_indices().is_empty());
    assert!(!receipt.affected_terminal_indices().is_empty());

    // Advancing epoch or recording the retired digest revokes the prior discharge.
    let empty_revoked = BTreeSet::new();
    assert_eq!(
        discharge.verdict_contribution(None, &f.context, 2, &empty_revoked),
        Verdict::Unknown
    );
    let revoked = BTreeSet::from([receipt.retired_discharge_sha256().to_string()]);
    assert_eq!(
        discharge.verdict_contribution(None, &f.context, 1, &revoked),
        Verdict::Unknown
    );
}

/// Single-source decision-vector binding for `QCore.PremiseFlowConsumer`
/// (`tests/vectors/premise_flow_consumer.vectors.json`, generated to
/// `QCore.Vectors.PremiseFlowConsumerVectors`): the Rust `safe_admitted` and
/// `classify_outcome` decisions agree with Lean `safeAdmitted` and
/// `classifyFlags` row for row.
#[test]
fn premise_flow_consumer_decision_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "vectors/premise_flow_consumer.vectors.json"
    ));
    let mut harness = vf.harness();
    let admitted = harness.assert_table(
        "safe_admission",
        |row| {
            consumer::safe_admitted(
                row.bool("discharged"),
                row.bool("corresponded"),
                row.bool("active_epoch_positive"),
                row.bool("epoch_matches"),
                row.bool("context_complete"),
                row.bool("context_matches"),
                row.bool("revoked"),
            )
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(admitted.iter().filter(|a| **a).count(), 1);
    let classified = harness.assert_table(
        "classify",
        |row| match consumer::classify_outcome(
            row.bool("any_refuted"),
            row.bool("flow_supported"),
            row.bool("guards_ok"),
            row.bool("alts_ok"),
            row.bool("terms_ok"),
        ) {
            CheckedOutcome::Discharged => "discharged",
            CheckedOutcome::Open => "open",
            CheckedOutcome::Refuted => "refuted",
        },
        |row| row.expected_str(),
    );
    assert_eq!(classified.len(), 32);
    harness.finish();
}
