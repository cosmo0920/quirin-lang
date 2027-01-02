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

//! Card `CONTRACT-VIEW-UNENFORCED-PREMISES`: conformance suite exercising
//! satisfied vs violated view-entailment premise controls and fail-closed
//! unenforced-premise accounting in `qcore_contract::contract_views`.
//!
//! No synthetic C fixtures are embedded here (pure `.qv` contract and
//! `contract_views` API checks), so the suite is byte-identical under LP64 and
//! LLP64.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use qcore_contract::contract_views::{
    ALLOCATOR_OBSERVATION_BRIDGE, CHUNK_CLOSE_LANGUAGE_BRIDGE, CHUNK_CLOSE_MECHANISM_BRIDGE,
    PremiseClass, REGISTERED_RELATIONS, RegisteredRelation, RelationCheck, check_relation, entails,
    read_corpus,
};

fn corpus_modules() -> BTreeMap<String, String> {
    static CORPUS: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    CORPUS
        .get_or_init(|| {
            let index =
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/corpus.json");
            read_corpus(&index).expect("corpus index must load")
        })
        .clone()
}

fn projection_relation(function: &str, detailed: &str) -> RegisteredRelation {
    *REGISTERED_RELATIONS
        .iter()
        .find(|rel| {
            rel.function == function
                && rel.detailed == detailed
                && matches!(rel.check, RelationCheck::Projection { .. })
        })
        .unwrap_or_else(|| panic!("missing projection relation for {function} ({detailed})"))
}

#[test]
fn every_registered_projection_pins_its_exact_computed_unenforced_premises() {
    let modules = corpus_modules();
    let mut checked = 0usize;

    for relation in REGISTERED_RELATIONS {
        if !matches!(relation.check, RelationCheck::Projection { .. }) {
            continue;
        }
        let evidence = check_relation(relation, &modules).unwrap_or_else(|err| {
            panic!(
                "registered projection {} ({} -> {}) failed: {err}",
                relation.function, relation.detailed, relation.view
            )
        });
        let pinned: Vec<String> = relation
            .assumed_premises
            .iter()
            .map(|(premise, _)| (*premise).to_owned())
            .collect();
        assert_eq!(
            evidence.assumed_premises, pinned,
            "computed unenforced premises must exactly match pinned premises for {} ({})",
            relation.function, relation.detailed
        );
        if relation
            .assumed_premises
            .iter()
            .any(|(_, class)| *class == PremiseClass::Coverage)
        {
            assert!(
                relation.finding.is_some(),
                "coverage-restricting premise on {} ({}) must carry a registered finding",
                relation.function,
                relation.detailed
            );
        }
        checked += 1;
    }

    // All 10 registered projections across Fluent Bit, ChunkIO, and CFL must be checked.
    assert_eq!(checked, 10, "expected 10 registered projection relations");
}

#[test]
fn real_corpus_projection_premise_classifications_and_discharges_match_spec() {
    let modules = corpus_modules();

    // 1. Fluent Bit allocators: `ordinary_allocator_profile == 1` is Profile;
    //    `valid_input_extent == 1` is discharged for `flb_free`/`flb_realloc`/`flb_realloc_z`;
    //    `size > 0` / `new_size > 0` are Environment.
    for func in ["flb_malloc", "flb_calloc", "flb_free"] {
        let rel = projection_relation(func, "fluent_bit/memory.qv");
        assert_eq!(
            rel.assumed_premises,
            &[("ordinary_allocator_profile == 1", PremiseClass::Profile)]
        );
        let ev = check_relation(&rel, &modules).expect("allocator projection must hold");
        if func == "flb_free" {
            assert!(
                ev.discharged
                    .iter()
                    .any(|line| line.contains("valid_input_extent == 1: discharged by the view")),
                "flb_free must discharge valid_input_extent == 1 via view custody"
            );
        }
    }
    for (func, size_req) in [
        ("flb_realloc", "size > 0"),
        ("flb_realloc_z", "new_size > 0"),
    ] {
        let rel = projection_relation(func, "fluent_bit/memory.qv");
        assert_eq!(
            rel.assumed_premises,
            &[
                ("ordinary_allocator_profile == 1", PremiseClass::Profile),
                (size_req, PremiseClass::Environment),
            ]
        );
        let ev = check_relation(&rel, &modules).expect("realloc projection must hold");
        assert!(
            ev.discharged
                .iter()
                .any(|line| line.contains("valid_input_extent == 1: discharged by the view")),
            "{func} must discharge valid_input_extent == 1 via view custody"
        );
    }

    // 2. ChunkIO memory_close: 10 assumed premises (1 Coverage, 7 Environment, 2 Profile);
    //    `nullable_owned_chunk` discharged by the view.
    let mem_close = projection_relation("cio_chunk_close", "chunkio/memory_close.qv");
    assert_eq!(mem_close.assumed_premises.len(), 10);
    assert_eq!(
        mem_close
            .assumed_premises
            .iter()
            .filter(|(_, c)| *c == PremiseClass::Coverage)
            .count(),
        1
    );
    assert_eq!(
        mem_close
            .assumed_premises
            .iter()
            .filter(|(_, c)| *c == PremiseClass::Environment)
            .count(),
        7
    );
    assert_eq!(
        mem_close
            .assumed_premises
            .iter()
            .filter(|(_, c)| *c == PremiseClass::Profile)
            .count(),
        2
    );
    assert_eq!(
        mem_close.finding,
        Some("CONTRACT-VIEW-CHUNK-CLOSE-BACKEND-COVERAGE")
    );
    let mem_ev = check_relation(&mem_close, &modules).expect("memory_close projection must hold");
    assert!(
        mem_ev
            .discharged
            .iter()
            .any(|line| line.contains("requires nullable_owned_chunk: discharged by the view")),
        "memory_close must discharge nullable_owned_chunk via view custody"
    );

    // 3. Language-level destructors: every `quant condition entry` is unconditionally
    //    tracked as an Environment assumption with its proposition ID and SHA-256.
    for (func, detailed, expected_ids) in [
        (
            "cio_chunk_close",
            "chunkio/chunk_destructor.qv",
            &["r024", "r025", "r023"][..],
        ),
        (
            "cio_destroy",
            "chunkio/context_destructor.qv",
            &["r060", "r192"][..],
        ),
        (
            "cio_stream_destroy",
            "chunkio/stream_destructor.qv",
            &["r177"][..],
        ),
        (
            "cfl_arena_destroy",
            "cfl/lifetime/arena_lifetime.qv",
            &["r004"][..],
        ),
    ] {
        let rel = projection_relation(func, detailed);
        assert_eq!(rel.finding, Some("CONTRACT-VIEW-UNENFORCED-PREMISES"));
        assert_eq!(rel.assumed_premises.len(), expected_ids.len());
        for ((premise, class), expected_id) in rel.assumed_premises.iter().zip(expected_ids) {
            assert_eq!(*class, PremiseClass::Environment);
            let prefix = format!("quant-condition-entry:{expected_id}:");
            assert!(
                premise.starts_with(&prefix),
                "expected {func} premise to start with {prefix:?}, got {premise:?}"
            );
        }
    }
}

#[test]
fn guarded_allocator_entailment_holds_with_profile_premise_and_fails_when_dropped() {
    // Guarded `flb_malloc` postconditions: only guaranteed when
    // `ordinary_allocator_profile == 1`.
    let guarded_clauses = [
        "result_null == 0 or result_null == 1",
        "ordinary_allocator_profile != 1 or size != 0 or result_null == 1",
        "ordinary_allocator_profile != 1 or size == 0 or result_is_backend == 1",
        "ordinary_allocator_profile != 1 or live_after == (result_null == 0)",
    ];
    let goal = "(result_null == 1 and live_after == 0) or \
                (result_null == 0 and live_after == 1 and result_is_backend == 1)";

    // Satisfied control: with `ordinary_allocator_profile == 1`, entailment holds.
    let mut with_profile: Vec<&str> = guarded_clauses.to_vec();
    with_profile.push("ordinary_allocator_profile == 1");
    let satisfied = entails(&with_profile, goal).expect("fragment must decide");
    assert!(
        satisfied.holds,
        "allocator entailment must hold when ordinary_allocator_profile == 1"
    );

    // Violated control: dropping `ordinary_allocator_profile == 1` produces a counterexample.
    let violated = entails(&guarded_clauses, goal).expect("fragment must decide");
    assert!(
        !violated.holds,
        "allocator entailment must fail when ordinary_allocator_profile == 1 is dropped"
    );
    let ce = violated
        .counterexample
        .expect("violated entailment must return a counterexample");
    assert_ne!(
        ce.get("ordinary_allocator_profile").copied(),
        Some(1),
        "counterexample must violate ordinary_allocator_profile == 1: {ce:?}"
    );
}

#[test]
fn guarded_memory_close_entailment_fails_when_any_of_the_ten_unenforced_premises_is_dropped() {
    let ten_premises = [
        "nonnull_chunk_has_memory_backend",
        "backend_and_name_have_disjoint_owned_provenance",
        "both_links_are_live_reciprocal_memberships",
        "embedded_links_have_distinct_stream_memberships",
        "context_and_stream_outlive_chunk",
        "context_counter_covers_live_chunk",
        "no_lock_busy_task_route_or_transaction_obligations",
        "exclusive_access",
        "cross_unit_source_and_abi_bindings",
        "free_resolves_to_libc",
    ];
    // Detailed contract guarded by all 10 unenforced premises + `nullable_owned_chunk`.
    // Equivalent to: (nullable_owned_chunk ∧ p0 ∧ ... ∧ p9) → (¬chunk_was_nonnull ∨ chunk_released)
    let guard = format!(
        "not nullable_owned_chunk or not {} or not chunk_was_nonnull or chunk_released",
        ten_premises.join(" or not ")
    );

    // Satisfied control: view custody + all 10 unenforced premises entail `chunk_released`.
    let mut all_present: Vec<&str> =
        vec!["nullable_owned_chunk and chunk_was_nonnull", guard.as_str()];
    all_present.extend_from_slice(&ten_premises);
    let ok = entails(&all_present, "chunk_released").expect("fragment must decide");
    assert!(
        ok.holds,
        "memory_close must entail chunk_released when all 10 unenforced premises hold"
    );

    // Violated controls: dropping ANY SINGLE ONE of the 10 premises breaks entailment.
    for (drop_idx, dropped_name) in ten_premises.iter().enumerate() {
        let mut missing_one: Vec<&str> =
            vec!["nullable_owned_chunk and chunk_was_nonnull", guard.as_str()];
        for (idx, name) in ten_premises.iter().enumerate() {
            if idx != drop_idx {
                missing_one.push(name);
            }
        }
        let res = entails(&missing_one, "chunk_released").expect("fragment must decide");
        assert!(
            !res.holds,
            "dropping unenforced premise `{dropped_name}` must break memory_close entailment"
        );
        let ce = res
            .counterexample
            .expect("violated entailment must produce a counterexample");
        assert_eq!(
            ce.get(*dropped_name).copied(),
            Some(0),
            "counterexample must falsify `{dropped_name}`: {ce:?}"
        );
        assert_eq!(
            ce.get("chunk_released").copied(),
            Some(0),
            "counterexample must falsify chunk_released: {ce:?}"
        );
    }
}

#[test]
fn guarded_chunk_destructor_entailment_fails_when_any_entry_premise_is_dropped() {
    let entry_premises = [
        "r024_chunk_is_live",
        "r025_chunk_is_not_busy",
        "r023_no_task_or_route_custody",
    ];
    let guard = format!(
        "not {} or chunk_name_and_object_are_released",
        entry_premises.join(" or not ")
    );

    let mut all_present = vec![guard.as_str()];
    all_present.extend_from_slice(&entry_premises);
    let ok =
        entails(&all_present, "chunk_name_and_object_are_released").expect("fragment must decide");
    assert!(ok.holds);

    for (drop_idx, dropped_name) in entry_premises.iter().enumerate() {
        let mut missing_one = vec![guard.as_str()];
        for (idx, name) in entry_premises.iter().enumerate() {
            if idx != drop_idx {
                missing_one.push(name);
            }
        }
        let res = entails(&missing_one, "chunk_name_and_object_are_released")
            .expect("fragment must decide");
        assert!(
            !res.holds,
            "dropping entry premise `{dropped_name}` must break chunk_destructor entailment"
        );
        let ce = res.counterexample.expect("counterexample required");
        assert_eq!(ce.get(*dropped_name).copied(), Some(0));
        assert_eq!(
            ce.get("chunk_name_and_object_are_released").copied(),
            Some(0)
        );
    }
}

#[test]
fn unpinned_in_fragment_and_out_of_fragment_detailed_premises_are_never_silently_discharged() {
    let detail_base = r#"
module contract;

extern fn demo_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires ordinary_allocator_profile == 1;
    ensures normal size != 0 or result_null == 1;
    ensures normal size == 0 or result_is_backend == 1;
    ensures normal live_after == (result_null == 0);
};
"#;
    let view = r#"
module contract;

extern fn demo_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};
"#;

    let pinned_rel = RegisteredRelation {
        function: "demo_alloc",
        detailed: "demo/detail.qv",
        view: "demo/view.qv",
        check: RelationCheck::Projection {
            bridge: &ALLOCATOR_OBSERVATION_BRIDGE,
        },
        assumed_premises: &[("ordinary_allocator_profile == 1", PremiseClass::Profile)],
        finding: None,
    };

    let make_modules = |detail: &str| -> BTreeMap<String, String> {
        BTreeMap::from([
            ("demo/detail.qv".to_owned(), detail.to_owned()),
            ("demo/view.qv".to_owned(), view.to_owned()),
        ])
    };

    // 1. Satisfied control: exact pin succeeds.
    let ok = check_relation(&pinned_rel, &make_modules(detail_base))
        .expect("exact pinned profile premise must succeed");
    assert_eq!(ok.assumed_premises, vec!["ordinary_allocator_profile == 1"]);

    // 2. Violated control: dropping the pin from RegisteredRelation fails closed.
    let mut unpinned_rel = pinned_rel;
    unpinned_rel.assumed_premises = &[];
    let err = check_relation(&unpinned_rel, &make_modules(detail_base))
        .expect_err("dropping pinned premise must fail closed");
    assert!(
        err.contains("the view assumes"),
        "expected pin-mismatch refusal, got: {err}"
    );

    // 3. Violated control: adding an unpinned in-fragment `requires` fails closed.
    let extra_in_frag = detail_base.replace(
        "requires ordinary_allocator_profile == 1;",
        "requires ordinary_allocator_profile == 1;\n    requires caller_holds_arena_lock == 1;",
    );
    let err = check_relation(&pinned_rel, &make_modules(&extra_in_frag))
        .expect_err("unpinned in-fragment premise must fail closed");
    assert!(
        err.contains("caller_holds_arena_lock == 1"),
        "expected unpinned premise name in refusal, got: {err}"
    );

    // 4. Violated control: adding an unpinned out-of-fragment `requires` (arithmetic
    //    inequality `size > 0`) is NOT silently discharged; it is tracked and fails closed.
    let extra_out_of_frag = detail_base.replace(
        "requires ordinary_allocator_profile == 1;",
        "requires ordinary_allocator_profile == 1;\n    requires size > 0;",
    );
    let err = check_relation(&pinned_rel, &make_modules(&extra_out_of_frag))
        .expect_err("unpinned out-of-fragment premise must fail closed");
    assert!(
        err.contains("size > 0"),
        "expected out-of-fragment premise in refusal, got: {err}"
    );
}

#[test]
fn coverage_premise_requires_registered_finding_and_typed_entry_premises_are_never_erased() {
    // 1. Coverage premise guard on `CHUNK_CLOSE_MECHANISM_BRIDGE`.
    let detail = r#"
module contract;

extern fn demo_close(chunk: ptr<mut, Chunk>, del: i32) -> unit
contract {
    requires nullable_owned_chunk;
    requires nonnull_chunk_has_memory_backend;
    ensures normal not chunk_was_nonnull or chunk_released;
};
"#;
    let view = r#"
module contract;

extern fn demo_close(chunk: ptr<mut, u8>, del: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(chunk, nonnull);
    ensures normal resource_borrowed(del);
    ensures normal resource_return_none();
};
"#;
    let modules = BTreeMap::from([
        ("demo/detail.qv".to_owned(), detail.to_owned()),
        ("demo/view.qv".to_owned(), view.to_owned()),
    ]);

    let without_finding = RegisteredRelation {
        function: "demo_close",
        detailed: "demo/detail.qv",
        view: "demo/view.qv",
        check: RelationCheck::Projection {
            bridge: &CHUNK_CLOSE_MECHANISM_BRIDGE,
        },
        assumed_premises: &[("nonnull_chunk_has_memory_backend", PremiseClass::Coverage)],
        finding: None,
    };
    let err = check_relation(&without_finding, &modules)
        .expect_err("Coverage premise without finding must fail closed");
    assert!(
        err.contains("a coverage-restricting premise needs a registered finding"),
        "unexpected error: {err}"
    );

    let mut with_finding = without_finding;
    with_finding.finding = Some("DEMO-COVERAGE-FINDING");
    let ok = check_relation(&with_finding, &modules)
        .expect("Coverage premise with registered finding must succeed");
    assert_eq!(
        ok.assumed_premises,
        vec!["nonnull_chunk_has_memory_backend"]
    );

    // 2. Typed `quant condition entry` premise on `CHUNK_CLOSE_LANGUAGE_BRIDGE`
    //    cannot be silently discharged by the legacy `chunk_is_live` bridge premise.
    let lang_detail = r#"
module contract;

resource type Chunk {
    repr: ptr<mut, u8>;
    footprint: { chunks = 1 };
    destructor: demo_lang_close noexcept;
    copy: forbidden;
    move: allowed;
}

extern fn demo_lang_close(chunk: own<Chunk> use one, del: i32) -> unit
contract {
    quant condition entry #r900(#chunk: object, #env: environment, #live: predicate<environment, object>) = #live(#env,#chunk);
    ensures normal chunk_name_and_object_are_released;
};
"#;
    let lang_view = view.replace("demo_close", "demo_lang_close");
    let lang_modules = BTreeMap::from([
        ("demo/lang_detail.qv".to_owned(), lang_detail.to_owned()),
        ("demo/lang_view.qv".to_owned(), lang_view),
    ]);
    let empty_pin = RegisteredRelation {
        function: "demo_lang_close",
        detailed: "demo/lang_detail.qv",
        view: "demo/lang_view.qv",
        check: RelationCheck::Projection {
            bridge: &CHUNK_CLOSE_LANGUAGE_BRIDGE,
        },
        assumed_premises: &[],
        finding: None,
    };
    let err = check_relation(&empty_pin, &lang_modules)
        .expect_err("typed quant condition entry must not be silently discharged");
    assert!(
        err.contains("quant-condition-entry:r900:"),
        "expected tracked quant-condition-entry:r900 in refusal, got: {err}"
    );
}
