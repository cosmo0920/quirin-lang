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

//! Card `W44-TEST-CRITICAL-PATH-ROUTE-PARITY`: fast, deterministic, LLP64-safe
//! route-parity conformance controls for the symbolic unsupported-close
//! composition.
//!
//! Uses a single `OnceLock`-cached immutable `UnsupportedCloseCompositionSourceTask`
//! and its revalidated `FilesystemChunkCloseEvidence` so Clang runs at most once
//! across all tests in this binary while every positive and negative control
//! exercises the full core decision procedure on both entry points
//! (`check_unsupported_close_source` and `check_unsupported_close_bodies` /
//! `UnsupportedCloseCompositionSourceTask::evaluate`).

use std::sync::OnceLock;

use qcore_schemas::SemanticWitness;
use qcore_schemas::composition_summary::{
    CompositionProposalRecord, CompositionWitness, UnsupportedCloseCompositionRecord,
};
use qcore_verification::composition_source::UnsupportedCloseCompositionSourceTask;
use qcore_verification::filesystem_chunk_close_composition::FilesystemChunkCloseEvidence;
use qcore_verification::unsupported_close_composition::{
    UnsupportedCloseContracts, check_unsupported_close_bodies, check_unsupported_close_source,
};
use qcore_verification_fixtures::unsupported_close_composition::*;

fn cached_task() -> &'static UnsupportedCloseCompositionSourceTask {
    static TASK: OnceLock<UnsupportedCloseCompositionSourceTask> = OnceLock::new();
    TASK.get_or_init(task)
}

fn cached_filesystem() -> &'static FilesystemChunkCloseEvidence {
    static FILESYSTEM: OnceLock<FilesystemChunkCloseEvidence> = OnceLock::new();
    FILESYSTEM.get_or_init(|| cached_task().revalidate_prerequisites().unwrap())
}

#[test]
fn w44_legacy_and_compositional_routes_publish_byte_identical_unknown_certificates() {
    if !clang_available() {
        return;
    }
    let task = cached_task();
    let filesystem = cached_filesystem();
    let pinned_revision = revision();
    let pinned = UnsupportedCloseContracts {
        pinned_revision: &pinned_revision,
        contract: COMPOSITION_CONTRACT,
        probe_function: PROBE_FUNCTION,
    };

    let legacy = check_unsupported_close_source(filesystem, &pinned).unwrap();
    let compositional = task.evaluate().unwrap();
    let bodies = check_unsupported_close_bodies(
        filesystem.memory_scope(),
        filesystem.filesystem_kind_probe(),
        &pinned,
    )
    .unwrap();

    assert_eq!(legacy, compositional);
    assert_eq!(compositional, bodies);

    let legacy_json = serde_json::to_string(&legacy).unwrap();
    let compositional_json = serde_json::to_string(&compositional).unwrap();
    let bodies_json = serde_json::to_string(&bodies).unwrap();
    assert_eq!(
        legacy_json, compositional_json,
        "legacy and compositional routes must publish byte-identical certificates"
    );
    assert_eq!(compositional_json, bodies_json);

    // Fail-closed Unknown boundary: neither route ever certifies Safe or
    // permits nested backend custody discharge.
    assert_eq!(legacy.status(), "Unknown");
    assert_eq!(compositional.status(), "Unknown");
    assert_eq!(legacy.excluded_kinds(), [1, 0]);
    assert!(
        legacy
            .require_nested_discharge()
            .unwrap_err()
            .starts_with("Unknown:")
    );
    assert!(
        compositional
            .require_nested_discharge()
            .unwrap_err()
            .starts_with("Unknown:")
    );
    assert!(legacy_json.contains("\"status\":\"Unknown\""));
    assert!(legacy_json.contains("\"excluded_kinds\":[1,0]"));
    assert!(
        !legacy_json.contains("pinned_revision"),
        "internal contract selection must stay skipped on the wire"
    );

    // Witness admission succeeds for the honest reading while the published
    // certificate remains Unknown.
    assert!(accept(task, &witness_for(task)).is_ok());
    assert_eq!(legacy.recheck().unwrap(), legacy);
    assert_eq!(compositional.recheck().unwrap(), compositional);
}

#[test]
fn w44_both_routes_refuse_probe_and_revision_identity_mismatches() {
    if !clang_available() {
        return;
    }
    let filesystem = cached_filesystem();
    let valid_revision = revision();
    let foreign_revision = "0".repeat(40);

    let cases: [(&str, &str, &str); 5] = [
        ("wrong probe function", &valid_revision, "qcore_cio_memory_store_value"),
        ("empty probe function", &valid_revision, ""),
        ("unknown probe function", &valid_revision, "qcore_cio_other_probe"),
        ("foreign revision", &foreign_revision, PROBE_FUNCTION),
        ("empty revision", "", PROBE_FUNCTION),
    ];

    for (label, rev, probe_fn) in cases {
        let mutated = UnsupportedCloseContracts {
            pinned_revision: rev,
            contract: COMPOSITION_CONTRACT,
            probe_function: probe_fn,
        };
        let legacy = check_unsupported_close_source(filesystem, &mutated);
        let bodies = check_unsupported_close_bodies(
            filesystem.memory_scope(),
            filesystem.filesystem_kind_probe(),
            &mutated,
        );
        assert!(
            legacy.is_err(),
            "legacy route unexpectedly admitted `{label}`"
        );
        assert!(
            bodies.is_err(),
            "compositional bodies route unexpectedly admitted `{label}`"
        );
        assert_eq!(
            legacy.unwrap_err(),
            bodies.unwrap_err(),
            "both routes must produce the same refusal for `{label}`"
        );
    }
}

#[test]
fn w44_both_routes_refuse_forged_custody_and_release_contract_clauses() {
    if !clang_available() {
        return;
    }
    let filesystem = cached_filesystem();
    let valid_revision = revision();

    let mutations: [(&str, &str, &str); 6] = [
        (
            "custody marked resolved",
            "backend_custody_unresolved and not nested_discharge_permitted",
            "not backend_custody_unresolved and not nested_discharge_permitted",
        ),
        (
            "nested discharge permitted",
            "not nested_discharge_permitted",
            "nested_discharge_permitted",
        ),
        (
            "backend calls nonzero",
            "backend_calls == 0",
            "backend_calls == 1",
        ),
        ("call count altered", "call_count == 6", "call_count == 5"),
        (
            "deletion marked established",
            "not deletion_established",
            "deletion_established",
        ),
        (
            "constructor reachability marked established",
            "not constructor_reachability_established",
            "constructor_reachability_established",
        ),
    ];

    for (label, old, new) in mutations {
        let forged_contract = COMPOSITION_CONTRACT.replace(old, new);
        assert_ne!(
            forged_contract, COMPOSITION_CONTRACT,
            "mutation `{label}` must change the contract text"
        );
        let forged = UnsupportedCloseContracts {
            pinned_revision: &valid_revision,
            contract: &forged_contract,
            probe_function: PROBE_FUNCTION,
        };
        let legacy = check_unsupported_close_source(filesystem, &forged);
        let bodies = check_unsupported_close_bodies(
            filesystem.memory_scope(),
            filesystem.filesystem_kind_probe(),
            &forged,
        );
        assert!(
            legacy.is_err(),
            "legacy route unexpectedly admitted `{label}`"
        );
        assert!(
            bodies.is_err(),
            "compositional bodies route unexpectedly admitted `{label}`"
        );
        assert_eq!(
            legacy.unwrap_err(),
            bodies.unwrap_err(),
            "both routes must refuse `{label}` identically"
        );
    }
}

#[test]
fn w44_compositional_witness_checker_refuses_forged_readings_and_masquerades() {
    if !clang_available() {
        return;
    }
    let task = cached_task();
    let honest = core_record(task);

    let forged_records: [(&str, UnsupportedCloseCompositionRecord); 4] = [
        (
            "overlapping excluded kinds (memory == filesystem)",
            UnsupportedCloseCompositionRecord {
                memory_kind: honest.filesystem_kind,
                ..honest.clone()
            },
        ),
        (
            "swapped excluded kinds",
            UnsupportedCloseCompositionRecord {
                memory_kind: honest.filesystem_kind,
                filesystem_kind: honest.memory_kind,
                ..honest.clone()
            },
        ),
        (
            "retargeted source path",
            UnsupportedCloseCompositionRecord {
                source_path: honest.source_path.wrapping_add(1),
                ..honest.clone()
            },
        ),
        (
            "forged revision",
            UnsupportedCloseCompositionRecord {
                source_revision: "0".repeat(40),
                ..honest.clone()
            },
        ),
    ];

    for (label, record) in forged_records {
        assert_ne!(record, honest, "forged record `{label}` must differ");
        let witness = witness_of(task, record);
        assert!(
            accept(task, &witness).is_err(),
            "witness checker unexpectedly admitted `{label}`"
        );
    }

    // Foreign task digest must be refused even with the honest reading.
    let foreign_digest_witness = SemanticWitness::Composition(Box::new(CompositionWitness {
        task_digest: "0".repeat(64),
        summary: CompositionProposalRecord::UnsupportedClose(honest),
    }));
    assert!(
        accept(task, &foreign_digest_witness).is_err(),
        "witness with foreign task digest was admitted"
    );
}

#[test]
fn w44_cached_prerequisite_recheck_is_deterministic_and_idempotent() {
    if !clang_available() {
        return;
    }
    let task = cached_task();
    let filesystem = cached_filesystem();
    let valid_revision = revision();
    let pinned = UnsupportedCloseContracts {
        pinned_revision: &valid_revision,
        contract: COMPOSITION_CONTRACT,
        probe_function: PROBE_FUNCTION,
    };

    let rechecked_fs = filesystem.recheck().unwrap();
    assert_eq!(rechecked_fs.memory_scope(), filesystem.memory_scope());
    assert_eq!(
        rechecked_fs.filesystem_kind_probe(),
        filesystem.filesystem_kind_probe()
    );

    let first = serde_json::to_string(&check_unsupported_close_source(filesystem, &pinned).unwrap())
        .unwrap();
    let second =
        serde_json::to_string(&check_unsupported_close_source(&rechecked_fs, &pinned).unwrap())
            .unwrap();
    let third = serde_json::to_string(&task.evaluate().unwrap()).unwrap();

    assert_eq!(first, second);
    assert_eq!(second, third);
}
