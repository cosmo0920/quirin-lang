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

//! Card `CONTRACT-VIEW-CHUNK-CLOSE-BACKEND-COVERAGE`: conformance suite
//! exercising per-backend coverage controls for `cio_chunk_close` across
//! memory, filesystem, and unsupported backends in
//! `qcore_contract::contract_views`.
//!
//! No synthetic C fixtures are embedded here (pure `.qv` contract and
//! `contract_views` API checks), so the suite is byte-identical under LP64 and
//! LLP64.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use qcore_contract::contract_views::{
    CHUNK_CLOSE_MECHANISM_BRIDGE, PremiseClass, REGISTERED_RELATIONS, RegisteredRelation,
    RelationCheck, Vocabulary, check_relation, collect_declarations, entails, read_corpus,
    vocabulary,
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

fn memory_close_projection_relation() -> RegisteredRelation {
    *REGISTERED_RELATIONS
        .iter()
        .find(|rel| {
            rel.function == "cio_chunk_close"
                && rel.detailed == "chunkio/memory_close.qv"
                && rel.view == "chunkio/resource_open_close.qv"
                && matches!(rel.check, RelationCheck::Projection { .. })
        })
        .expect("missing registered cio_chunk_close memory_close projection")
}

#[test]
fn memory_close_projection_explicitly_tracks_memory_backend_coverage_premise() {
    let modules = corpus_modules();
    let rel = memory_close_projection_relation();

    assert_eq!(
        rel.finding,
        Some("CONTRACT-VIEW-CHUNK-CLOSE-BACKEND-COVERAGE"),
        "memory_close projection must carry the backend coverage finding"
    );

    let coverage_premises: Vec<&str> = rel
        .assumed_premises
        .iter()
        .filter(|(_, class)| *class == PremiseClass::Coverage)
        .map(|(premise, _)| *premise)
        .collect();
    assert_eq!(
        coverage_premises,
        vec!["nonnull_chunk_has_memory_backend"],
        "memory_close must pin nonnull_chunk_has_memory_backend as its Coverage premise"
    );

    let evidence = check_relation(&rel, &modules).expect("registered memory_close relation holds");
    assert!(
        evidence
            .assumed_premises
            .contains(&"nonnull_chunk_has_memory_backend".to_owned()),
        "nonnull_chunk_has_memory_backend must remain in computed assumed_premises"
    );
    assert!(
        evidence
            .discharged
            .iter()
            .any(|line| line.contains("requires nullable_owned_chunk: discharged by the view")),
        "nullable_owned_chunk must be discharged by the resource-v1 custody premise"
    );
    assert!(
        !evidence
            .discharged
            .iter()
            .any(|line| line.contains("nonnull_chunk_has_memory_backend")),
        "nonnull_chunk_has_memory_backend must never be silently discharged by the view"
    );
}

#[test]
fn filesystem_and_unsupported_close_policies_are_separate_from_cio_chunk_close_view() {
    let modules = corpus_modules();
    let declarations = collect_declarations(&modules).expect("corpus declarations must parse");

    // `cio_chunk_close` is declared in exactly three modules:
    // memory_close.qv (mechanism, memory-only), chunk_destructor.qv (language),
    // and resource_open_close.qv (resource-v1 view).
    let close_decls = declarations
        .get("cio_chunk_close")
        .expect("cio_chunk_close must exist in corpus");
    let close_modules: Vec<&str> = close_decls.iter().map(|d| d.module.as_str()).collect();
    assert_eq!(
        close_modules,
        vec![
            "chunkio/chunk_destructor.qv",
            "chunkio/memory_close.qv",
            "chunkio/resource_open_close.qv",
        ],
        "unexpected set of modules declaring cio_chunk_close"
    );
    assert_eq!(vocabulary(&close_decls[0]), Vocabulary::Language);
    assert_eq!(vocabulary(&close_decls[1]), Vocabulary::IntegerObservation);
    assert_eq!(vocabulary(&close_decls[2]), Vocabulary::ResourceV1);

    // Filesystem and unsupported close policies declare distinct policy names
    // and are not silently registered as projections into resource_open_close.qv.
    let fs_decls = declarations
        .get("filesystem_chunk_close")
        .expect("filesystem_chunk_close must exist in corpus");
    assert_eq!(fs_decls.len(), 1);
    assert_eq!(fs_decls[0].module, "chunkio/filesystem_chunk_close.qv");

    let unsup_decls = declarations
        .get("unsupported_chunk_close")
        .expect("unsupported_chunk_close must exist in corpus");
    assert_eq!(unsup_decls.len(), 1);
    assert_eq!(unsup_decls[0].module, "chunkio/unsupported_close.qv");

    assert!(
        !REGISTERED_RELATIONS.iter().any(|rel| {
            rel.detailed == "chunkio/filesystem_chunk_close.qv"
                || rel.detailed == "chunkio/unsupported_close.qv"
        }),
        "filesystem/unsupported policies must not be silently projected onto cio_chunk_close"
    );
}

#[test]
fn memory_close_entails_release_on_memory_backend_and_fails_outside_it() {
    // Guarded memory_close contract: release is guaranteed only when both
    // `nullable_owned_chunk` and `nonnull_chunk_has_memory_backend` hold.
    let guarded_memory_close = [
        "nullable_owned_chunk and chunk_was_nonnull",
        "not nullable_owned_chunk or not nonnull_chunk_has_memory_backend or not chunk_was_nonnull or chunk_released",
    ];

    // Positive control: on a memory-backed chunk, `chunk_released` is entailed.
    let mut with_memory_backend = guarded_memory_close.to_vec();
    with_memory_backend.push("nonnull_chunk_has_memory_backend");
    let mem_result = entails(&with_memory_backend, "chunk_released").expect("fragment decides");
    assert!(
        mem_result.holds,
        "memory-backed chunk must entail chunk_released under memory_close"
    );

    // Negative control 1: dropping the memory-backend premise breaks entailment.
    let dropped_result =
        entails(&guarded_memory_close, "chunk_released").expect("fragment decides");
    assert!(
        !dropped_result.holds,
        "dropping nonnull_chunk_has_memory_backend must break chunk_released entailment"
    );
    let ce = dropped_result
        .counterexample
        .expect("counterexample must be reported");
    assert_eq!(ce.get("nonnull_chunk_has_memory_backend"), Some(&0));
    assert_eq!(ce.get("chunk_released"), Some(&0));

    // Negative control 2: explicitly non-memory (filesystem or unsupported) fails.
    let mut non_memory = guarded_memory_close.to_vec();
    non_memory.push("not nonnull_chunk_has_memory_backend");
    let non_mem_result = entails(&non_memory, "chunk_released").expect("fragment decides");
    assert!(
        !non_mem_result.holds,
        "non-memory backend must not entail chunk_released from memory_close alone"
    );
}

#[test]
fn filesystem_close_conditional_nested_discharge_and_os_obligation_controls() {
    // Clauses from `chunkio/filesystem_chunk_close.qv`.
    let fs_clauses = [
        "chunk_was_nonnull == 1",
        "chunk_released == chunk_was_nonnull",
        "nested_discharge_permitted == (not mapping_unresolved and not descriptor_unresolved)",
    ];

    // Outer chunk release holds on the filesystem arm.
    let outer = entails(&fs_clauses, "chunk_released").expect("fragment decides");
    assert!(outer.holds, "filesystem arm must entail outer chunk_released");

    // Full nested discharge holds when both mapping and descriptor obligations are resolved.
    let mut resolved = fs_clauses.to_vec();
    resolved.push("not mapping_unresolved");
    resolved.push("not descriptor_unresolved");
    let nested_ok = entails(&resolved, "nested_discharge_permitted").expect("fragment decides");
    assert!(
        nested_ok.holds,
        "filesystem arm must permit nested discharge when OS obligations are resolved"
    );

    // Negative control: unresolved mapping blocks nested discharge.
    let mut mapping_open = fs_clauses.to_vec();
    mapping_open.push("mapping_unresolved");
    mapping_open.push("not descriptor_unresolved");
    let nested_map_fail =
        entails(&mapping_open, "nested_discharge_permitted").expect("fragment decides");
    assert!(
        !nested_map_fail.holds,
        "unresolved mapping obligation must block nested_discharge_permitted"
    );

    // Negative control: unresolved descriptor blocks nested discharge.
    let mut desc_open = fs_clauses.to_vec();
    desc_open.push("not mapping_unresolved");
    desc_open.push("descriptor_unresolved");
    let nested_desc_fail =
        entails(&desc_open, "nested_discharge_permitted").expect("fragment decides");
    assert!(
        !nested_desc_fail.holds,
        "unresolved descriptor obligation must block nested_discharge_permitted"
    );
}

#[test]
fn unsupported_close_withholds_backend_custody_unconditionally() {
    // Clauses from `chunkio/unsupported_close.qv`.
    let unsup_clauses = [
        "backend_calls == 0",
        "chunk_released",
        "backend_custody_unresolved",
        "not nested_discharge_permitted",
    ];

    // Outer chunk release holds, and unresolved backend custody is explicitly established.
    assert!(
        entails(&unsup_clauses, "chunk_released")
            .expect("fragment decides")
            .holds
    );
    assert!(
        entails(&unsup_clauses, "backend_custody_unresolved")
            .expect("fragment decides")
            .holds
    );

    // Nested discharge is NEVER permitted on an unsupported backend (Unknown by construction).
    let nested = entails(&unsup_clauses, "nested_discharge_permitted").expect("fragment decides");
    assert!(
        !nested.holds,
        "unsupported backend must never entail nested_discharge_permitted"
    );
}

#[test]
fn registry_refuses_omitted_coverage_premise_or_missing_finding_fail_closed() {
    let modules = corpus_modules();
    let real = memory_close_projection_relation();

    // 1. Omitting `nonnull_chunk_has_memory_backend` from pinned assumed_premises is refused.
    let without_coverage_pin: Vec<(&'static str, PremiseClass)> = real
        .assumed_premises
        .iter()
        .copied()
        .filter(|(premise, _)| *premise != "nonnull_chunk_has_memory_backend")
        .collect();
    let leaked_pin_leak: &'static [(&'static str, PremiseClass)] =
        Box::leak(without_coverage_pin.into_boxed_slice());
    let missing_coverage_rel = RegisteredRelation {
        assumed_premises: leaked_pin_leak,
        ..real
    };
    let err = check_relation(&missing_coverage_rel, &modules)
        .expect_err("dropping nonnull_chunk_has_memory_backend from pin must fail closed");
    assert!(
        err.contains("the view assumes"),
        "expected assumed-premise mismatch error, got: {err}"
    );

    // 2. Keeping `PremiseClass::Coverage` without a registered finding is refused.
    let missing_finding_rel = RegisteredRelation {
        finding: None,
        ..real
    };
    let err = check_relation(&missing_finding_rel, &modules)
        .expect_err("Coverage premise without a registered finding must fail closed");
    assert!(
        err.contains("a coverage-restricting premise needs a registered finding"),
        "expected missing-finding error, got: {err}"
    );

    // 3. Mutating memory_close.qv to drop `chunk_released` is refused by the bridge entailer.
    let mut mutated_no_release = modules.clone();
    let original = mutated_no_release
        .get("chunkio/memory_close.qv")
        .expect("memory_close.qv must exist")
        .clone();
    let stripped = original.replace(
        "ensures normal not chunk_was_nonnull or chunk_released;",
        "ensures normal not chunk_was_nonnull or name_released;",
    );
    assert_ne!(stripped, original, "mutation must change memory_close.qv");
    mutated_no_release.insert("chunkio/memory_close.qv".to_owned(), stripped);
    let err = check_relation(&real, &mutated_no_release)
        .expect_err("memory_close without chunk_released must fail projection check");
    assert!(
        err.contains("is not implied"),
        "expected entailment failure error, got: {err}"
    );

    // 4. Adding an extra backend coverage requirement to memory_close.qv is refused
    //    (cannot be silently discharged by CHUNK_CLOSE_MECHANISM_BRIDGE).
    let mut mutated_extra_req = modules;
    let extra = original.replace(
        "requires nonnull_chunk_has_memory_backend;",
        "requires nonnull_chunk_has_memory_backend;\n    requires nonnull_chunk_has_filesystem_backend;",
    );
    assert_ne!(extra, original, "mutation must add extra requirement");
    mutated_extra_req.insert("chunkio/memory_close.qv".to_owned(), extra);
    let extra_rel = RegisteredRelation {
        check: RelationCheck::Projection {
            bridge: &CHUNK_CLOSE_MECHANISM_BRIDGE,
        },
        ..real
    };
    let err = check_relation(&extra_rel, &mutated_extra_req)
        .expect_err("extra unpinned backend requirement must fail closed");
    assert!(
        err.contains("the view assumes"),
        "expected assumed-premise mismatch error, got: {err}"
    );
}
