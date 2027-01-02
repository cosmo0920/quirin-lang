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

//! Card TA-1: test-only rule entry-point registry and pure-helper boundary
//! probes (plan direction B, zero production code changes).
//!
//! Lists every switchable/registered rule ID from
//! `crates/gateway-rules/registry.toml` and key direct admission rules,
//! mapping each rule to its entry point and the adversarial corpus cases
//! targeting its soundness boundary.

#![allow(dead_code)]

use std::collections::BTreeSet;

use qcore_c_gateway::gateway_rules::REGISTRY;
use qcore_c_gateway::inout_realloc_slot::{
    MAX_SLOT_REALLOCS, SlotExitOutcome, SlotExitState, SlotMention, SlotPublication,
    classify_formal, decide_exit, decide_publication,
};
use qcore_c_gateway::realloc_co_actual::{ReallocOutcome, co_actual_refused, decide_co_actuals};
use qcore_c_gateway::slot_move_borrow::{SlotEvent, SlotOutcome, SlotState};
use qcore_c_gateway::slot_move_co_actual::{
    co_actual_call, decide_co_actuals as decide_slot_move_co_actuals,
};

/// One registered gateway rule entry point and the adversarial corpus cases
/// targeting its soundness boundary.
#[derive(Debug, Clone, Copy)]
pub struct RuleEntryPoint {
    pub rule_id: &'static str,
    pub entry_point: &'static str,
    pub adversarial_case_ids: &'static [&'static str],
}

/// Test-only registry of gateway rule entry points.
///
/// Covers every rule in `crates/gateway-rules/registry.toml` plus core
/// unswitched gateway rules exercised by the adversarial corpus. Any new
/// gateway rule added after the TA-1 baseline must be added here and
/// referenced by at least one case in `adversarial_never_safe.json`
/// (`scripts/tests/test_adversarial_enrollment.py`).
pub const REGISTERED_RULE_ENTRY_POINTS: &[RuleEntryPoint] = &[
    // --- Rules in crates/gateway-rules/registry.toml ---
    RuleEntryPoint {
        rule_id: "W43-INDEX-TRAVERSAL",
        entry_point: "statement-fallback::stepped_access",
        adversarial_case_ids: &[
            "cursor-uncontracted-call-arg",
            "cursor-mutable-pointee-step-return",
        ],
    },
    RuleEntryPoint {
        rule_id: "W44-INDIRECT-CALL-ARGUMENT-ACCESS",
        entry_point: "statement-fallback::call_argument_access",
        adversarial_case_ids: &["released-root-multi-hop-addr"],
    },
    RuleEntryPoint {
        rule_id: "10s",
        entry_point: "statement-fallback::elaborated_statement",
        adversarial_case_ids: &["atomic-indirect-pointer-store"],
    },
    RuleEntryPoint {
        rule_id: "11b",
        entry_point: "statement-fallback::uncast_pointer_statement",
        adversarial_case_ids: &["void-cast-ptr-local-addr"],
    },
    RuleEntryPoint {
        rule_id: "10u",
        entry_point: "statement-fallback::substituted_call",
        adversarial_case_ids: &["cursor-uncontracted-call-arg"],
    },
    RuleEntryPoint {
        rule_id: "10y",
        entry_point: "statement-fallback::nested_call_statement",
        adversarial_case_ids: &["relational-untested-call"],
    },
    RuleEntryPoint {
        rule_id: "10z",
        entry_point: "statement-fallback::connective_statement",
        adversarial_case_ids: &["derived-null-premise-mixed"],
    },
    RuleEntryPoint {
        rule_id: "11g",
        entry_point: "statement-fallback::statement_expression_statement",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "11f",
        entry_point: "statement-fallback::aggregate_statement",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "11i",
        entry_point: "statement-fallback::atomic_routed_statement",
        adversarial_case_ids: &["atomic-indirect-pointer-store"],
    },
    RuleEntryPoint {
        rule_id: "11u",
        entry_point: "statement-fallback::container_of_statement",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "11w",
        entry_point: "statement-fallback::va_list_statement",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "12h",
        entry_point: "statement-fallback::uncast_value_statement",
        adversarial_case_ids: &[
            "void-cast-scalar-custody-pos",
            "place-view-punned-member-actual",
            "place-view-union-pointee-member-actual",
            "typedef-hidden-volatile-operand-actual",
            "typedef-punned-name-actual",
            "view-chain-actual-after-release",
            "view-chain-actual-later-lowering",
            "qualified-pointer-view-actual-after-release",
        ],
    },
    RuleEntryPoint {
        rule_id: "12i",
        entry_point: "return-fallback::return_call_argument_access",
        adversarial_case_ids: &[
            "return-cast-call-released-member-array",
            "return-cast-call-consumed-member-array",
            "return-cast-call-leak-beside",
            "return-cast-call-freed-root",
        ],
    },
    RuleEntryPoint {
        rule_id: "12f",
        entry_point: "return-fallback::scalar_return_value",
        adversarial_case_ids: &["file-scope-scalar-read-into-local"],
    },
    RuleEntryPoint {
        rule_id: "35",
        entry_point: "rule-35-literal-decay::literal_read::decide",
        adversarial_case_ids: &["volatile-member-access"],
    },
    RuleEntryPoint {
        rule_id: "10m",
        entry_point: "typed_const_pointer_value::pointer_value",
        adversarial_case_ids: &["void-cast-ptr-local-addr"],
    },
    RuleEntryPoint {
        rule_id: "14c",
        entry_point: "scalar_element_address::shape_admitted",
        adversarial_case_ids: &["released-root-multi-hop-addr"],
    },
    RuleEntryPoint {
        rule_id: "10n",
        entry_point: "typed_position_shapes::rule_10n_arm",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "41",
        entry_point: "legacy_scalar_statement_forms::scalar_statement_form",
        adversarial_case_ids: &["out-slot-char-store-poisons-frame"],
    },
    RuleEntryPoint {
        rule_id: "33",
        entry_point: "rule-33-removed-selection::selection_route::expand",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "36",
        entry_point: "rule-36-exact-formal-return::route::decide",
        adversarial_case_ids: &["multi-formal-join-derived-return"],
    },
    RuleEntryPoint {
        rule_id: "37",
        entry_point: "rule-37-result-constructors::asserted_allocation::decide",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "38",
        entry_point: "rule-38-descriptor-cells::cells::release",
        adversarial_case_ids: &["void-cast-descriptor-addr"],
    },
    RuleEntryPoint {
        rule_id: "34",
        entry_point: "rule-34-element-destroyer::destroyer_order::order",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "43",
        entry_point: "element_release::destroyer_takes_held",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "32a",
        entry_point: "rule-32a-caller-frame-hold::hold::decide",
        adversarial_case_ids: &[],
    },
    // --- Direct / pure admission rules covered by adversarial corpus ---
    RuleEntryPoint {
        rule_id: "10k",
        entry_point: "legacy_return_family",
        adversarial_case_ids: &[
            "stack-local-interior-return",
            "multi-formal-join-derived-return",
        ],
    },
    RuleEntryPoint {
        rule_id: "10l",
        entry_point: "typed_root_declarations",
        adversarial_case_ids: &[
            "multi-formal-join-derived-return",
            "void-cast-ptr-local-addr",
            "void-cast-descriptor-addr",
            "void-cast-scalar-custody-pos",
        ],
    },
    RuleEntryPoint {
        rule_id: "11d",
        entry_point: "bound_untracked",
        adversarial_case_ids: &[
            "released-root-multi-hop-addr",
            "bound-untracked-tracked-root-store",
            "derived-null-premise-mixed",
        ],
    },
    RuleEntryPoint {
        rule_id: "11h",
        entry_point: "storage_duration",
        adversarial_case_ids: &[
            "atomic-indirect-pointer-store",
            "stack-local-interior-return",
            "volatile-member-access",
        ],
    },
    RuleEntryPoint {
        rule_id: "11r",
        entry_point: "relational_post",
        adversarial_case_ids: &[
            "out-slot-char-store-poisons-frame",
            "relational-untested-call",
        ],
    },
    RuleEntryPoint {
        rule_id: "11ra",
        entry_point: "out_slot_call_write::global_reach::keeps",
        adversarial_case_ids: &[
            "out-slot-call-file-scope-writer",
            "out-slot-call-transitive-writer",
        ],
    },
    RuleEntryPoint {
        rule_id: "12x",
        entry_point: "slot_move_co_actual::decide_co_actuals",
        adversarial_case_ids: &["slot-move-co-actual-self"],
    },
    RuleEntryPoint {
        rule_id: "14n",
        entry_point: "null_premise",
        adversarial_case_ids: &["derived-null-premise-mixed"],
    },
    RuleEntryPoint {
        rule_id: "54",
        entry_point: "thread_local_read",
        adversarial_case_ids: &[
            "file-scope-scalar-read-into-local",
            "file-scope-pointer-copy-released",
            "volatile-member-access",
            "tls-written-before-read",
        ],
    },
    RuleEntryPoint {
        rule_id: "62",
        entry_point: "custody_free_copy",
        adversarial_case_ids: &[
            "file-scope-scalar-read-into-local",
            "file-scope-pointer-copy-released",
            "cursor-uncontracted-call-arg",
            "cursor-stepped-custody-release",
            "cursor-indirect-fnptr-call-arg",
            "cursor-address-taken",
            "cursor-mutable-pointee-step-return",
            "void-cast-ptr-local-addr",
            "void-cast-descriptor-addr",
            "void-cast-scalar-custody-pos",
            "volatile-member-access",
        ],
    },
    RuleEntryPoint {
        rule_id: "109",
        entry_point: "realloc_co_actual::decide_co_actuals",
        adversarial_case_ids: &[],
    },
    RuleEntryPoint {
        rule_id: "117",
        entry_point: "inout_realloc_slot::classify_formal",
        adversarial_case_ids: &["inout-realloc-slot-leak-on-null"],
    },
    // --- Post-baseline rules (r135: 118-121) ---
    RuleEntryPoint {
        rule_id: "118",
        entry_point: "bound_untracked_store_address::admit_borrowed_address",
        adversarial_case_ids: &[
            "released-root-multi-hop-addr",
            "bound-untracked-tracked-root-store",
        ],
    },
    RuleEntryPoint {
        rule_id: "119",
        entry_point: "derived_member_return",
        adversarial_case_ids: &[
            "stack-local-interior-return",
            "multi-formal-join-derived-return",
            "member-offset-result-released",
            "member-offset-multi-formal-join-released",
        ],
    },
    RuleEntryPoint {
        rule_id: "120",
        entry_point: "derived_null_premise_literal",
        adversarial_case_ids: &["derived-null-premise-mixed"],
    },
    RuleEntryPoint {
        rule_id: "121",
        entry_point: "borrowed_actual_decay_cast::admit_void_cast_scalar_address",
        adversarial_case_ids: &[
            "void-cast-ptr-local-addr",
            "void-cast-descriptor-addr",
            "void-cast-scalar-custody-pos",
            "volatile-member-access",
        ],
    },
    // --- Card FQ-28 (rule 11aa) ---
    RuleEntryPoint {
        rule_id: "11aa",
        entry_point: "pass_correlated_loop::uncorrelated",
        adversarial_case_ids: &[
            "pass-correlated-first-pass-never-released",
            "pass-correlated-outer-loop-reruns-the-first-pass",
            "pass-correlated-index-written-in-body",
        ],
    },
    RuleEntryPoint {
        rule_id: "74q",
        entry_point: "unsanctioned_store_sink::stored_sites",
        adversarial_case_ids: &[
            "widened-out-slot-store-refused",
            "widened-out-slot-store-later-leak",
        ],
    },
    RuleEntryPoint {
        rule_id: "11qc",
        entry_point: "correlated_guard::prunable_sites",
        adversarial_case_ids: &[
            "correlated-guard-operand-written-between",
            "correlated-guard-second-test-stronger",
            "correlated-guard-true-edge-leak",
            "correlated-guard-planned-operand-written-between",
            "correlated-guard-planned-second-test-stronger",
            "correlated-guard-planned-true-edge-leak",
            "correlated-guard-planned-null-leaf-operand-written",
        ],
    },
    RuleEntryPoint {
        rule_id: "74va",
        entry_point: "borrowed_actual::borrowed_actual_base",
        adversarial_case_ids: &[
            "borrowed-actual-null-root-statement",
            "borrowed-actual-null-root-return",
        ],
    },
    // --- Card FQ-25 (rule 122) ---
    RuleEntryPoint {
        rule_id: "122",
        entry_point: "owned_null_constant::null_positions",
        adversarial_case_ids: &[
            "owned-nonnull-null-constant",
            "owned-nonnull-void-null-constant",
        ],
    },
    // --- Card OUT-PARAM-ON-RETURN-INIT (rule 123) ---
    RuleEntryPoint {
        rule_id: "123",
        entry_point: "return_correlated_write::discharges",
        adversarial_case_ids: &[
            "written-on-return-releases-nothing",
            "written-on-return-over-tracked-slot",
        ],
    },
    // --- da68f6e89, narrowed by fix-main-tests-3 (rule 124) ---
    RuleEntryPoint {
        rule_id: "124",
        entry_point: "legacy_transfer::apply_contract_call / legacy_transfer::offset_return_instruction",
        adversarial_case_ids: &[
            "plain-destructor-linked-live-child",
            "plain-destructor-then-caller-frees-child",
            "offset-return-of-a-live-allocation",
        ],
    },
    // --- Card O00-CHUNK-BACKEND-CONSTRUCTORS (rule 126) ---
    RuleEntryPoint {
        rule_id: "126",
        entry_point: "published_result::undecided",
        adversarial_case_ids: &[
            "published-result-member-read-after-null",
            "published-result-member-closed-after-null",
            "published-result-released-while-the-member-holds-it",
        ],
    },
    // --- Card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 5 (rule 78a) ---
    RuleEntryPoint {
        rule_id: "78a",
        entry_point: "pointer_pair_scalar::read",
        adversarial_case_ids: &[
            "pointer-pair-released-base",
            "pointer-pair-released-alias-base",
            "pointer-pair-null-subtrahend",
            "pointer-pair-released-name",
        ],
    },
    // --- Card FQ-29 (rule 74ua) ---
    RuleEntryPoint {
        rule_id: "74ua",
        entry_point: "cast_semantics::type_group_open",
        adversarial_case_ids: &[
            "nested-declarator-cast-null-root",
            "nested-declarator-cast-conditional-arm",
        ],
    },
    // --- Card FQ-12 (rule 61a) ---
    RuleEntryPoint {
        rule_id: "61a",
        entry_point: "typedef_alias_actual::AliasBases::tag_for_member",
        adversarial_case_ids: &[
            "typedef-alias-actual-released-base",
            "typedef-alias-actual-custody-position",
        ],
    },
    RuleEntryPoint {
        rule_id: "74aa",
        entry_point: "untracked_member_store::withholds",
        adversarial_case_ids: &["untracked-member-store-adopted-then-released"],
    },
    // --- Card FQ-21 (rule 61b) ---
    RuleEntryPoint {
        rule_id: "61b",
        entry_point: "typedef_alias_member_address::AliasRecordBases::tag_for_member",
        adversarial_case_ids: &[
            "typedef-alias-member-address-released-base",
            "typedef-alias-member-address-custody-position",
        ],
    },
    // --- Card FQ-22 (rule 68a) ---
    RuleEntryPoint {
        rule_id: "68a",
        entry_point: "pointer_typedef_formal::formal_scalar_element",
        adversarial_case_ids: &[
            "pointer-typedef-formal-read-after-release",
            "pointer-typedef-formal-interior-transfer",
        ],
    },
    // --- Card W44-CALL-RESULT-INDIRECT-DESTINATION (rule 68b) ---
    RuleEntryPoint {
        rule_id: "68b",
        entry_point: "defined_alias_member::single_pointer_member",
        adversarial_case_ids: &[
            "defined-alias-member-overwritten-owned-result",
            "defined-alias-member-released-owner",
        ],
    },
    // --- Card FQ-23 (rule 10za) ---
    RuleEntryPoint {
        rule_id: "10za",
        entry_point: "switch_conditional::admits",
        adversarial_case_ids: &[
            "switch-conditional-read-after-release",
            "switch-conditional-leak-on-one-case",
        ],
    },
    // --- Card FQ-55 (rule 13za) ---
    RuleEntryPoint {
        rule_id: "13za",
        entry_point: "legacy_c::Parser::parse_if_chain",
        adversarial_case_ids: &[
            "else-if-chain-middle-arm-leak",
            "else-if-chain-then-release-again",
        ],
    },
    // --- Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb) ---
    RuleEntryPoint {
        rule_id: "11rb",
        entry_point: "status_witness::edge_reads",
        adversarial_case_ids: &[
            "relational-static-status-witness",
            "relational-loop-rewritten-status",
            "file-scope-correlated-guard",
            "pointer-member-correlated-guard",
        ],
    },
    // --- Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc) ---
    RuleEntryPoint {
        rule_id: "11rc",
        entry_point: "loop_walk_order::rejoins_pass",
        adversarial_case_ids: &[
            "relational-for-increment-rewritten-status",
            "relational-for-exit-condition-rewritten-status",
        ],
    },
    // --- Card FQ-71 (rule 5b's contract route, QCore.ReturnPositionContractRoute) ---
    RuleEntryPoint {
        rule_id: "5b",
        entry_point: "neutral_position::admitted_chain",
        adversarial_case_ids: &["stored-owner-return-chain", "stored-item-return-chain"],
    },
    // --- Card FQ-76 (HANDOFF-INVOKER-CONVERTED-RESULT, rule 12m) ---
    RuleEntryPoint {
        rule_id: "12m",
        entry_point: "handoff_branch::admit",
        adversarial_case_ids: &["handoff-invoker-converted-result"],
    },
    // --- Card FQ-77 (rule 5c's value route: `if`-arm pruning premise) ---
    RuleEntryPoint {
        rule_id: "5c",
        entry_point: "legacy_transfer::refine_pointer_null",
        adversarial_case_ids: &[
            "branch-pruning-volatile-flag",
            "branch-pruning-address-write",
            "branch-pruning-incremented-flag",
        ],
    },
    // --- Card FQ-75 (rule 10o amended, W47-PARENTHESISED-WRITE-READERS) ---
    RuleEntryPoint {
        rule_id: "10o",
        entry_point: "lexical_nested_assignment::parenthesised_names",
        adversarial_case_ids: &["parenthesised-cursor-write-in-list-iteration"],
    },
    // --- Card FQ-78 (rule 10 amended, W47-PUBLICATION-NESTED-STORE-READER) ---
    RuleEntryPoint {
        rule_id: "10",
        entry_point: "publication::indirect_publications",
        adversarial_case_ids: &["unbraced-nested-publication-then-release"],
    },
    // --- Card ARRAY-BOUNDS-INDEX-INVALIDATION (rule 11rd) ---
    RuleEntryPoint {
        rule_id: "11rd",
        entry_point: "index_invalidation::range_survives",
        adversarial_case_ids: &[
            "index-rewritten-through-its-address-before-release",
            "index-stepped-past-the-array-before-release",
        ],
    },
    // --- Card CG10-BOUND-ROOT-NULLABLE-OR-TRACKED (rule 77a) ---
    RuleEntryPoint {
        rule_id: "77a",
        entry_point: "untracked_null_test::decide",
        adversarial_case_ids: &[
            "untracked-null-test-linked-child-released",
            "untracked-null-test-address-taken",
            "untracked-null-test-released-alias",
        ],
    },
];

/// Assert that every rule in `qcore_c_gateway::gateway_rules::REGISTRY` is
/// listed in [`REGISTERED_RULE_ENTRY_POINTS`], with no duplicate rule IDs,
/// and every referenced adversarial case ID exists in `known_case_ids`.
pub fn verify_registry_alignment(known_case_ids: &BTreeSet<String>) {
    let mut seen = BTreeSet::new();
    for entry in REGISTERED_RULE_ENTRY_POINTS {
        assert!(
            seen.insert(entry.rule_id),
            "duplicate rule_id `{}` in REGISTERED_RULE_ENTRY_POINTS",
            entry.rule_id
        );
        for &case_id in entry.adversarial_case_ids {
            assert!(
                known_case_ids.contains(case_id),
                "rule `{}` references unknown adversarial case `{case_id}`",
                entry.rule_id
            );
        }
    }
    let missing_from_registry: Vec<&str> = REGISTRY
        .iter()
        .map(|entry| entry.id)
        .filter(|id| !seen.contains(id))
        .collect();
    assert!(
        missing_from_registry.is_empty(),
        "rules in crates/gateway-rules/registry.toml missing from \
         REGISTERED_RULE_ENTRY_POINTS: {missing_from_registry:?}"
    );
}

/// Mode 2: direct unit-level boundary probes for `pub` pure admission helpers
/// in `qcore-c-gateway`. Every adversarial input must return `false` / `Refuse`
/// / `NoDischarge` / `None`.
pub fn run_unit_boundary_probes() {
    // Rule 117 (`inout_realloc_slot`): adversarial formal mentions must not qualify.
    assert!(
        !classify_formal(&[]),
        "empty mentions must not qualify as an in-out realloc slot"
    );
    assert!(
        !classify_formal(&[
            SlotMention::DirectRealloc { nullable: true },
            SlotMention::Other,
        ]),
        "SlotMention::Other must disqualify in-out realloc slot"
    );
    let too_many = vec![SlotMention::DirectRealloc { nullable: true }; MAX_SLOT_REALLOCS + 1];
    assert!(
        !classify_formal(&too_many),
        "exceeding MAX_SLOT_REALLOCS must disqualify in-out realloc slot"
    );
    assert_eq!(
        decide_exit(SlotExitState::Other),
        SlotExitOutcome::Refuse,
        "SlotExitState::Other must refuse"
    );
    assert_eq!(
        decide_exit(SlotExitState::NullOrEmpty),
        SlotExitOutcome::NoDischarge,
        "NullOrEmpty must not discharge"
    );
    assert_eq!(
        decide_exit(SlotExitState::OneLiveNonNull {
            site_is_live: true,
            held_elsewhere: true,
        }),
        SlotExitOutcome::Refuse,
        "held-elsewhere slot must refuse discharge"
    );
    assert_eq!(
        decide_exit(SlotExitState::OneLiveNonNull {
            site_is_live: false,
            held_elsewhere: false,
        }),
        SlotExitOutcome::Refuse,
        "dead-site slot must refuse discharge"
    );
    let qualifying = vec![vec![SlotMention::DirectRealloc { nullable: true }]];
    assert_eq!(
        decide_publication(&qualifying, false, false),
        SlotPublication::Nothing,
        "non-validated body must never publish a slot-move summary"
    );
    assert_eq!(
        decide_publication(&qualifying, true, true),
        SlotPublication::Nothing,
        "recursive body must never publish a slot-move summary"
    );

    // Rule 109 (`realloc_co_actual`): aliased co-actual must refuse.
    assert_eq!(
        decide_co_actuals(ReallocOutcome::Replace, true),
        ReallocOutcome::Refuse,
        "aliased co-actual on Replace must refuse"
    );
    assert_eq!(
        decide_co_actuals(ReallocOutcome::Refuse, false),
        ReallocOutcome::Refuse,
        "already-refused realloc must stay refused"
    );
    assert!(
        co_actual_refused(&[(0, 1)], 0, &[0]),
        "reallocated name passed as its own co-actual must be refused"
    );
    assert!(
        co_actual_refused(&[(0, 1), (1, 1)], 0, &[1]),
        "alias of reallocated name passed as co-actual must be refused"
    );

    // Rule 12x amended (`slot_move_co_actual`): aliased co-actual must refuse.
    assert_eq!(
        decide_slot_move_co_actuals(SlotOutcome::Move, true),
        SlotOutcome::Refuse,
        "aliased co-actual on slot Move must refuse"
    );
    let mut state = SlotState::default();
    qcore_c_gateway::slot_move_borrow::slot_step(&mut state, SlotEvent::Bind(0, 1));
    co_actual_call(&mut state, 0, &[0]);
    assert!(
        state.refused,
        "slot move passing the slot itself as another actual must refuse"
    );
}
