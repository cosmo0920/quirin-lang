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

//! Card **CG25-IN-PLACE-RESIDUAL-PAIRS**: conformance boundary for undeclared
//! residual in-place init/destroy pairs vs. declared in-place init/destroy
//! pairs.
//!
//! * **Undeclared residual pairs stay fail-closed (`Unknown`, never `Safe`):**
//!   `custom_lock_init(&m); custom_lock_destroy(&m);` without contracts in
//!   force, and C11 `mtx_init(&m, 0); mtx_destroy(&m);` (deliberately
//!   undeclared in `libc/threads.qv`), stay `Unknown`.
//! * **Declared in-place lifecycle violations are caught:** missing destroy
//!   reports `Leak` (`Unsafe`), double destroy reports `DoubleRelease`
//!   (`Unsafe`), mismatched destroy stays non-`Safe` (`KindMismatchedRelease`
//!   or fail-closed refusal), and discarded/untested status stays `Unknown`.
//! * **Balanced declared in-place init/destroy on a local automatic object
//!   certifies `Safe`** and its certificate rechecks.
//!
//! Lean parity: `QCore.InPlaceResidualPairs`
//! (`proof/AuditInPlaceResidualPairs.lean`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const THREADS: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/threads.qv");

const SYNTHETIC_IN_PLACE_CONTRACTS: &str = r#"
module contract;

extern fn my_in_place_init(obj: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_out(obj, nullable);
    ensures normal resource_kind(obj, regex);
    ensures normal resource_return_none();
};

extern fn my_in_place_destroy(obj: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(obj, nonnull);
    ensures normal resource_kind(obj, regex);
    ensures normal resource_return_none();
};

extern fn my_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn my_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn my_dlopen(path: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(dynamic_library);
};

extern fn my_dlclose(handle: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(handle, nonnull);
    ensures normal resource_kind(handle, dynamic_library);
    ensures normal resource_return_none();
};
"#;

// Target-portable LLP64-safe spellings (rule 11q): `__SIZE_TYPE__` for
// `size_t`, no plain `long` at contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef struct { void *state; __SIZE_TYPE__ count; } my_obj_t;
typedef struct { int locked; } custom_lock_t;
typedef struct { int state; } mtx_t;
typedef unsigned int pthread_key_t;
extern int my_in_place_init(my_obj_t *obj);
extern void my_in_place_destroy(my_obj_t *obj);
extern void *my_alloc(__SIZE_TYPE__ size);
extern void my_free(void *p);
extern void *my_dlopen(const char *path);
extern int my_dlclose(void *handle);
extern int custom_lock_init(custom_lock_t *m);
extern void custom_lock_destroy(custom_lock_t *m);
extern int mtx_init(mtx_t *m, int type);
extern void mtx_destroy(mtx_t *m);
extern int mtx_lock(mtx_t *m);
extern int mtx_unlock(mtx_t *m);
extern int pthread_key_delete(pthread_key_t key);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "synthetic/in_place_residual_pairs.qv".to_owned(),
            SYNTHETIC_IN_PLACE_CONTRACTS.to_owned(),
        ),
        ("libc/threads.qv".to_owned(), THREADS.to_owned()),
    ]))
    .expect("synthetic in-place and libc threads contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn has(&self, wanted: fn(&LegacyDiagnosticKind) -> bool) -> bool {
        self.diagnostics.iter().any(wanted)
    }
}

fn run(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

/// Negative fail-closed control: undeclared in-place init/destroy pairs
/// (`custom_lock_init`/`custom_lock_destroy`, and deliberately undeclared
/// `mtx_init`/`mtx_destroy`) must stay `Unknown`, never `Safe`.
#[test]
fn undeclared_in_place_pairs_stay_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { custom_lock_t m; custom_lock_init(&m); custom_lock_destroy(&m); }",
        "void subject(void) { custom_lock_t m; int r = custom_lock_init(&m); \
         if (r == 0) { custom_lock_destroy(&m); } }",
        "void subject(void) { mtx_t m; int r = mtx_init(&m, 0); \
         if (r == 0) { mtx_lock(&m); mtx_unlock(&m); mtx_destroy(&m); } }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
    }
}

/// Negative control: declared in-place init without destroy is `Unsafe` with
/// a `Leak` diagnostic.
#[test]
fn declared_in_place_missing_destroy_is_leak() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { my_obj_t m; int r = my_in_place_init(&m); \
         if (r == 0) { return; } }",
        "int subject(void) { my_obj_t m; int r; r = my_in_place_init(&m); \
         if (r) return 0; return 1; }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
        assert!(
            run.has(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
            "{source}: {run:?}"
        );
    }
}

/// Negative control: declared in-place init with double destroy is `Unsafe`
/// with a `DoubleRelease` diagnostic.
#[test]
fn declared_in_place_double_destroy_is_double_release() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { my_obj_t m; int r = my_in_place_init(&m); \
         if (r == 0) { my_in_place_destroy(&m); my_in_place_destroy(&m); } }",
        "int subject(void) { my_obj_t m; int r; r = my_in_place_init(&m); \
         if (r) return 0; my_in_place_destroy(&m); my_in_place_destroy(&m); return 1; }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
        assert!(
            run.has(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. })),
            "{source}: {run:?}"
        );
    }
}

/// Negative fail-closed control: mismatched destroy (wrong resource kind or
/// undeclared finaliser) is never `Safe`: pointer-kind mismatch emits
/// `KindMismatchedRelease` (`Unsafe`), and passing a tracked in-place object
/// to a non-matching finaliser refuses fail-closed (`Unknown`).
#[test]
fn mismatched_destroy_is_never_safe() {
    if !clang_available() {
        return;
    }
    let wrong_pointer_destroy =
        run("void subject(void) { void *h = my_dlopen(\"x\"); if (!h) return; my_free(h); }");
    assert_eq!(
        wrong_pointer_destroy.status,
        AnalysisStatus::Unsafe,
        "{wrong_pointer_destroy:?}"
    );
    assert!(
        wrong_pointer_destroy
            .has(|kind| matches!(kind, LegacyDiagnosticKind::KindMismatchedRelease { .. })),
        "{wrong_pointer_destroy:?}"
    );

    let wrong_in_place_destroy = run(
        "void subject(void) { my_obj_t m; int r = my_in_place_init(&m); \
         if (r == 0) { my_free(&m); } }",
    );
    assert_eq!(
        wrong_in_place_destroy.status,
        AnalysisStatus::Unknown,
        "{wrong_in_place_destroy:?}"
    );

    let untested_status =
        run("void subject(void) { my_obj_t m; my_in_place_init(&m); my_in_place_destroy(&m); }");
    assert_eq!(
        untested_status.status,
        AnalysisStatus::Unknown,
        "{untested_status:?}"
    );
}

/// Positive control: balanced declared in-place init + status check + destroy
/// on a local automatic object certifies `Safe` and its certificate rechecks.
#[test]
fn declared_balanced_in_place_pair_is_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { my_obj_t m; int r = my_in_place_init(&m); \
         if (r == 0) { my_in_place_destroy(&m); } }",
        "int subject(void) { my_obj_t m; int r; r = my_in_place_init(&m); \
         if (r) return 0; my_in_place_destroy(&m); return 1; }",
        "int subject(void) { my_obj_t m; int r; \
         if ((r = my_in_place_init(&m)) != 0) return 0; \
         my_in_place_destroy(&m); return 1; }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
        assert!(run.diagnostics.is_empty(), "{source}: {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/in_place_residual_pairs.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "in_place_residual_pairs",
        "subject",
        "in_place_residual_pairs",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "synthetic/in_place_residual_pairs.qv",
                SYNTHETIC_IN_PLACE_CONTRACTS,
            ),
            ("libc/threads.qv", THREADS),
        ]),
        &[
            (
                "undeclared_in_place_pairs_stay_unknown",
                undeclared_in_place_pairs_stay_unknown as fn(),
            ),
            (
                "declared_in_place_missing_destroy_is_leak",
                declared_in_place_missing_destroy_is_leak as fn(),
            ),
            (
                "declared_in_place_double_destroy_is_double_release",
                declared_in_place_double_destroy_is_double_release as fn(),
            ),
            (
                "mismatched_destroy_is_never_safe",
                mismatched_destroy_is_never_safe as fn(),
            ),
            (
                "declared_balanced_in_place_pair_is_safe",
                declared_balanced_in_place_pair_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/in_place_residual_pairs.verdicts.lock"));
}
