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

//! Card `MPACK-GROWABLE-WRITER-DEFERRED-OUT-SLOT`:
//! `mpack_writer_init_growable(writer, &data, &size)` keeps the caller's
//! depth-two `char **` slot and `mpack_writer_destroy(writer)` delivers an
//! owned buffer through that stored slot on success only (`mpack_ok`).
//!
//! Under `resource_contract_v1`, neither depth-two pointer retention (`C04.14`
//! admits depth-one pointers only) nor deferred status-conditioned out-slot
//! delivery across two calls exists. Both callees stay undeclared and the
//! gateway must fail closed (`Unknown`) rather than falsely certifying `Safe`
//! or missing a leak when `free(data)` is omitted:
//!
//! 1. **Deferred growable writer with `q_free(data)` on success (`Unknown`)**:
//!    calling undeclared `mpack_writer_init_growable` + `mpack_writer_destroy`
//!    stays `Unknown` even when the caller checks `err == 0` and frees `data`.
//! 2. **Deferred growable writer omitting `q_free(data)` (`Unknown`, never `Safe`)**:
//!    omitting `q_free(data)` after `mpack_writer_destroy` never certifies `Safe`.
//! 3. **C04.14 depth-two retention refused by contract loader**:
//!    attempting to declare `resource_retained_by(target_data, writer)` on
//!    `target_data: ptr<mut, ptr<mut, u8>>` is rejected at contract load time.
//! 4. **Positive control — immediate single-call out-slot with `q_free` (`Safe`)**:
//!    a contracted single-call `resource_on_return(eq, 0, resource_out(out_buf, nonnull))`
//!    paired with `resource_on_return(ne, 0, resource_borrowed(out_buf))`
//!    certifies `Safe` (and rechecks via `check_legacy_safety_certificate`)
//!    when the caller releases `*out_buf` on `rc == 0` and skips release on `rc != 0`.
//! 5. **Positive control — immediate single-call out-slot omitting `q_free` (`Unsafe`)**:
//!    omitting `q_free(data)` on the `rc == 0` path is caught as `Unsafe` (leak).
//! 6. **Deferred growable writer with balanced independent local allocation (`Unknown`)**:
//!    a balanced `q_alloc`/`q_free` alongside undeclared `mpack_writer_init_growable`
//!    + `mpack_writer_destroy` still fails closed to `Unknown` (never `Safe`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` for scalars,
// no plain `long` at contract positions, no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef struct mpack_writer_t {
    char *buffer;
    size_t size;
    int error;
} mpack_writer_t;

void *q_alloc(size_t n);
void q_free(void *p);

void mpack_writer_init_growable(mpack_writer_t *writer, char **target_data, size_t *target_size);
void mpack_start_map(mpack_writer_t *writer, int count);
int mpack_writer_destroy(mpack_writer_t *writer);

int immediate_encode_out(char **out_buf, size_t *out_size);
";

const CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn mpack_start_map(writer: ptr<mut, u8>, count: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(writer);
    ensures normal resource_borrowed(count);
    ensures normal resource_return_none();
};

extern fn immediate_encode_out(out_buf: ptr<mut, ptr<mut, u8>>, out_size: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));
    ensures normal resource_on_return(ne, 0, resource_borrowed(out_buf));
    ensures normal resource_borrowed(out_size);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "mpack_growable_writer_deferred_out_slot.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic mpack growable writer deferred out-slot contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent mpack growable writer test: {reason}");
            false
        }
    }
}

fn analyze_entry(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts();
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &env,
    )
    .expect("fixture compiles")
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary for `{entry}`: {other:?}"),
    };
    program.functions[entry].clone()
}

#[test]
fn deferred_growable_writer_with_free_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
int encode_growable_with_free(void) {
    mpack_writer_t writer;
    char *data = (char *)0;
    size_t size = 0;
    int err;

    mpack_writer_init_growable(&writer, &data, &size);
    mpack_start_map(&writer, 1);
    err = mpack_writer_destroy(&writer);
    if (err == 0 && data != (char *)0) {
        q_free(data);
    }
    return err;
}
";
    let result = analyze_entry(body, "encode_growable_with_free");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "undeclared deferred growable writer pair must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "encode_growable_with_free");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn deferred_growable_writer_omitted_free_fails_closed_never_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
int encode_growable_leaking_buffer(void) {
    mpack_writer_t writer;
    char *data = (char *)0;
    size_t size = 0;
    int err;

    mpack_writer_init_growable(&writer, &data, &size);
    mpack_start_map(&writer, 1);
    err = mpack_writer_destroy(&writer);
    return err;
}
";
    let result = analyze_entry(body, "encode_growable_leaking_buffer");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "deferred growable writer omitting free(data) must stay Unknown (never Safe), got {result:?}"
    );
    let summary = function_summary(&result, "encode_growable_leaking_buffer");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn deferred_growable_writer_c04_14_depth_two_retention_rejected_by_loader() {
    let invalid_depth_two_retention_qv = "\
module contract;

extern fn mpack_writer_init_growable(
    writer: ptr<mut, u8>,
    target_data: ptr<mut, ptr<mut, u8>>,
    target_size: ptr<mut, u8>
) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(writer);
    ensures normal resource_borrowed(target_data);
    ensures normal resource_borrowed(target_size);
    ensures normal resource_retained_by(target_data, writer);
    ensures normal resource_return_none();
};
";
    let err = load_resource_contract_sources(&BTreeMap::from([(
        "invalid_depth_two_retention.qv".to_owned(),
        invalid_depth_two_retention_qv.to_owned(),
    )]))
    .expect_err("C04.14 must reject depth-two pointer retention on ptr<mut, ptr<mut, u8>>");
    assert!(
        !err.to_string().is_empty(),
        "loader rejection must carry a diagnostic explanation"
    );
}

#[test]
fn immediate_single_call_out_slot_balanced_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
int encode_immediate_balanced(void) {
    char *data = (char *)0;
    size_t size = 0;
    int rc = immediate_encode_out(&data, &size);
    if (rc != 0) {
        return rc;
    }
    q_free(data);
    return 0;
}
";
    let result = analyze_entry(body, "encode_immediate_balanced");
    match &result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["encode_immediate_balanced"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!(
            "expected Safe for immediate single-call out-slot with balanced free, got {other:?}"
        ),
    }
}

#[test]
fn immediate_single_call_out_slot_omitted_free_detected_as_unsafe() {
    if !clang_available() {
        return;
    }
    let body = "\
int encode_immediate_leaked(void) {
    char *data = (char *)0;
    size_t size = 0;
    int rc = immediate_encode_out(&data, &size);
    if (rc != 0) {
        return rc;
    }
    return 0;
}
";
    let result = analyze_entry(body, "encode_immediate_leaked");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "expected Unsafe (leak) when immediate single-call out-slot omits q_free, got {result:?}"
    );
    let summary = function_summary(&result, "encode_immediate_leaked");
    assert_eq!(summary.status, AnalysisStatus::Unsafe);
}

#[test]
fn deferred_growable_writer_with_independent_local_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
int encode_growable_with_local_alloc(void) {
    void *tmp = q_alloc(64);
    mpack_writer_t writer;
    char *data = (char *)0;
    size_t size = 0;
    int err;

    if (!tmp) {
        return -1;
    }
    mpack_writer_init_growable(&writer, &data, &size);
    mpack_start_map(&writer, 1);
    err = mpack_writer_destroy(&writer);
    q_free(tmp);
    return err;
}
";
    let result = analyze_entry(body, "encode_growable_with_local_alloc");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "balanced local allocation alongside undeclared deferred growable writer must stay Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "encode_growable_with_local_alloc");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}
