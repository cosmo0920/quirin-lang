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

//! Card V2: end-to-end C11 verdict tests bridging `ArrayRefinement` and
//! `IndexRefinement` into the normal `qcore-c-gateway` verdict path
//! (`FixedArrayWrite` source observations and `array_bounds::ArrayBoundsReport`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::array_bounds::analyze_c_units_array_bounds;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::index_extent::source_observations::{ObservationKind, SourceObservation};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, ResourceContracts, prepare_translation_unit};
use qcore_schemas::verdict::Verdict;

fn extract_fixed_array_verdicts(
    tag: &str,
    source: &str,
) -> BTreeMap<String, (Verdict, Vec<SourceObservation>)> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let root: PathBuf = std::env::temp_dir().join(format!(
        "qcore-v2-array-refinement-{}-{}-{tag}",
        std::process::id(),
        id
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create temp dir");
    let store = BinaryFragmentStore::new(&root, MAX_OBJECT_BYTES).expect("open store");
    let contracts = ResourceContracts::default();
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        format!("{tag}.c"),
        "options",
        &contracts,
    )
    .expect("extract prepared unit");
    let manifest = store
        .read_manifest(&receipt.manifest_id)
        .expect("read manifest");
    let _ = fs::remove_dir_all(&root);

    let mut out = BTreeMap::new();
    let mut rows = Vec::new();
    let mut overall = Verdict::Safe;
    for leaf in manifest.functions {
        let mut fn_verdict = Verdict::Safe;
        for obs in &leaf.source_observations {
            fn_verdict = fn_verdict.join(obs.status);
        }
        overall = overall.join(fn_verdict);
        if leaf.source_observations.is_empty() {
            rows.push(format!("{}: Safe", leaf.function));
        } else {
            for obs in &leaf.source_observations {
                rows.push(format!(
                    "{}: {:?}: {}",
                    leaf.function, obs.status, obs.message
                ));
            }
        }
        out.insert(leaf.function, (fn_verdict, leaf.source_observations));
    }
    let verdict_str = match overall {
        Verdict::Safe => "Safe",
        Verdict::Pending => "Pending",
        Verdict::Unknown => "Unknown",
        Verdict::Unsafe => "Unsafe",
    };
    verdict_lock::record_running_case(source, verdict_str, rows);
    out
}

#[test]
fn v2_positive_refinement_discharges_safe() {
    if !clang_available() {
        return;
    }
    // Use `__SIZE_TYPE__` (never plain `unsigned long`) so the fixture is LP64/LLP64 portable.
    let source = r#"
struct ev_loop {
    unsigned int n_events;
};

void v2_unsigned_modulo(unsigned int i) {
    char buf[32];
    buf[i % 32] = 0;
}

void v2_bitmask_index(unsigned int i) {
    char buf[16];
    buf[i & 15] = 0;
}

void v2_unsigned_shift_index(unsigned char x) {
    char buf[16];
    buf[x >> 4] = 0;
}

void v2_early_return_upper_clamp(__SIZE_TYPE__ n) {
    char buf[256];
    if (n >= 256) {
        return;
    }
    buf[n] = 0;
}

void v2_bounded_capacity_loop(__SIZE_TYPE__ count) {
    int events[256];
    for (__SIZE_TYPE__ i = 0; i < count && i < 256; i++) {
        events[i] = 1;
    }
}

void v2_event_loop_clamped_iteration(struct ev_loop *evl) {
    int events[256];
    if (evl->n_events > 256) {
        return;
    }
    for (unsigned int i = 0; i < evl->n_events; i++) {
        events[i] = 1;
    }
}

void v2_sizeof_array_elem_loop(void) {
    int events[64];
    for (__SIZE_TYPE__ i = 0; i < sizeof(events) / sizeof(events[0]); i++) {
        events[i] = 1;
    }
}
"#;

    let gateway = extract_fixed_array_verdicts("v2_positive", source);
    let report = analyze_c_units_array_bounds(&[("v2_positive.c".into(), source.into())]);

    assert_eq!(report.to_verdict(), Verdict::Safe);
    let summary = report.summary();
    assert_eq!(summary.verdict, Verdict::Safe);
    assert_eq!(summary.checked_functions, 7);
    assert_eq!(summary.unknown_accesses, 0);
    assert_eq!(summary.unsafe_accesses, 0);

    for func in [
        "v2_unsigned_modulo",
        "v2_bitmask_index",
        "v2_unsigned_shift_index",
        "v2_early_return_upper_clamp",
        "v2_bounded_capacity_loop",
        "v2_event_loop_clamped_iteration",
        "v2_sizeof_array_elem_loop",
    ] {
        let (verdict, obs) = gateway
            .get(func)
            .unwrap_or_else(|| panic!("missing function {func} in gateway manifest"));
        assert_eq!(
            *verdict,
            Verdict::Safe,
            "{func} should discharge Safe in gateway, got: {obs:?}"
        );
        assert!(obs.is_empty(), "{func} unexpected observations: {obs:?}");
        assert_eq!(
            report.function_verdict(func),
            Some(Verdict::Safe),
            "{func} should be Safe in ArrayBoundsReport"
        );
    }
}

#[test]
fn v2_fail_closed_negative_controls_unknown_and_unsafe() {
    if !clang_available() {
        return;
    }
    let source = r#"
void v2_signed_modulo_unknown(int i) {
    char buf[32];
    buf[i % 32] = 0;
}

void v2_signed_shift_unknown(int x) {
    char buf[16];
    buf[x >> 28] = 0;
}

void v2_unguarded_index_unknown(unsigned int n) {
    char buf[32];
    buf[n] = 0;
}

void v2_signed_upper_only_clamp_unknown(int n) {
    char buf[256];
    if (n >= 256) {
        return;
    }
    buf[n] = 0;
}

void v2_provable_oob_unsafe(void) {
    char buf[32];
    buf[32] = 0;
}

void v2_provable_negative_oob_unsafe(void) {
    char buf[32];
    buf[-1] = 0;
}
"#;

    let gateway = extract_fixed_array_verdicts("v2_negative", source);
    let report = analyze_c_units_array_bounds(&[("v2_negative.c".into(), source.into())]);

    assert_eq!(report.to_verdict(), Verdict::Unsafe);
    let summary = report.summary();
    assert_eq!(summary.verdict, Verdict::Unsafe);
    assert_eq!(summary.checked_functions, 6);
    assert_eq!(summary.safe_accesses, 0);
    assert_eq!(summary.unknown_accesses, 4);
    assert_eq!(summary.unsafe_accesses, 2);

    for unk_fn in [
        "v2_signed_modulo_unknown",
        "v2_signed_shift_unknown",
        "v2_unguarded_index_unknown",
        "v2_signed_upper_only_clamp_unknown",
    ] {
        let (verdict, obs) = gateway
            .get(unk_fn)
            .unwrap_or_else(|| panic!("missing function {unk_fn} in gateway manifest"));
        assert_eq!(
            *verdict,
            Verdict::Unknown,
            "{unk_fn} must stay fail-closed Unknown, got: {obs:?}"
        );
        assert_eq!(obs.len(), 1, "{unk_fn}: {obs:?}");
        assert_eq!(obs[0].kind, ObservationKind::FixedArrayWrite);
        assert_eq!(obs[0].status, Verdict::Unknown);
        assert_eq!(
            report.function_verdict(unk_fn),
            Some(Verdict::Unknown),
            "{unk_fn} must stay Unknown in ArrayBoundsReport"
        );
    }

    for unsafe_fn in ["v2_provable_oob_unsafe", "v2_provable_negative_oob_unsafe"] {
        let (verdict, obs) = gateway
            .get(unsafe_fn)
            .unwrap_or_else(|| panic!("missing function {unsafe_fn} in gateway manifest"));
        assert_eq!(
            *verdict,
            Verdict::Unsafe,
            "{unsafe_fn} must be flagged Unsafe, got: {obs:?}"
        );
        assert_eq!(obs.len(), 1, "{unsafe_fn}: {obs:?}");
        assert_eq!(obs[0].kind, ObservationKind::FixedArrayWrite);
        assert_eq!(obs[0].status, Verdict::Unsafe);
        assert_eq!(
            report.function_verdict(unsafe_fn),
            Some(Verdict::Unsafe),
            "{unsafe_fn} must be Unsafe in ArrayBoundsReport"
        );
    }
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[]);
    let session = verdict_lock::replay_suite(
        "array_index_refinement_verdict",
        "unit",
        "none",
        &contracts_sha,
        &[
            (
                "v2_positive_refinement_discharges_safe",
                v2_positive_refinement_discharges_safe as fn(),
            ),
            (
                "v2_fail_closed_negative_controls_unknown_and_unsafe",
                v2_fail_closed_negative_controls_unknown_and_unsafe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/array_index_refinement_verdict.verdicts.lock"
    ));
}
