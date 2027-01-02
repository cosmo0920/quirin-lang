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

//! Card **W46-METRIC-TRACE-REACHABLE-OWNERSHIP** (Batch 81): positive and
//! negative controls for ownership-replacing setters (`ctr_id_set`) and
//! trace-ID member aliases (`ctr_id_get_buf`).
//!
//! Synthetic fixtures only. Types are spelled LLP64-safely (`__SIZE_TYPE__`
//! for `size_t`, no plain `long` at contract positions, no `typedef enum`,
//! no hosted `#include <stddef.h>`).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe prelude: `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64,
// no plain `long`, no `typedef enum`, no `#include <stddef.h>`.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ my_size_t;
typedef char *cfl_sds_t;
struct ctrace_id { cfl_sds_t buf; };
struct ctrace_id *id_create(void);
void id_destroy(struct ctrace_id *cid);
void *buf_alloc(my_size_t n);
void buf_free(void *p);
cfl_sds_t sds_dup(void *src, my_size_t len);
void sds_destroy(cfl_sds_t s);
int ctr_id_set(struct ctrace_id *cid, void *buf, my_size_t len);
void *ctr_id_get_buf(struct ctrace_id *cid);
";

const BASE_CONTRACTS: &str = "\
module contract;

extern fn id_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn id_destroy(cid: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(cid, nullable);
    ensures normal resource_return_none();
};

extern fn buf_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn buf_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn sds_dup(src: ptr<mut, u8>, len: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(src);
    ensures normal resource_borrowed(len);
    ensures normal resource_return_owned(nullable);
};

extern fn sds_destroy(s: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(s, nullable);
    ensures normal resource_return_none();
};
";

const SETTER_CONTRACT: &str = "\
extern fn ctr_id_set(cid: ptr<mut, u8>, buf: ptr<mut, u8>, len: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cid);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(len);
    ensures normal resource_return_none();
};
";

const GETTER_CONTRACT: &str = "\
extern fn ctr_id_get_buf(cid: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cid);
    ensures normal resource_return_borrowed_from(cid, nullable);
};
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent W46-METRIC-TRACE-REACHABLE-OWNERSHIP test: {reason}"
            );
            false
        }
    }
}

fn load_contracts(extra: &str) -> ResourceContracts {
    let text = format!("{BASE_CONTRACTS}\n{extra}");
    load_resource_contract_sources(&BTreeMap::from([(
        "w46_metric_trace_reachable_ownership.qv".to_owned(),
        text,
    )]))
    .expect("synthetic W46 reachable-ownership contracts load")
}

fn analyze_entry(
    entry: &str,
    body: &str,
    contracts: &ResourceContracts,
) -> UnrestrictedLegacyResult {
    let source = format!("{PRELUDE}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("Clang rejected synthetic fixture: {error:?}\n{source}"))
}

fn function_summary<'a>(
    result: &'a UnrestrictedLegacyResult,
    entry: &str,
) -> &'a LegacyFunctionSummary {
    let program: &LegacyProgramSummary = match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("expected a projected result for `{entry}`: {other:?}"),
    };
    program
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("entry function `{entry}` not found in summary"))
}

fn unsupported_reasons(result: &UnrestrictedLegacyResult, entry: &str) -> Vec<String> {
    function_summary(result, entry)
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Positive controls: declared ownership-replacing setter & member alias getter
// ---------------------------------------------------------------------------

#[test]
fn declared_replacing_setter_preserves_caller_custody_and_rechecks() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(SETTER_CONTRACT);
    let body = "\
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    void *buf = buf_alloc((my_size_t)16);
    if (!buf) {
        id_destroy(cid);
        return -1;
    }
    int rc = ctr_id_set(cid, buf, (my_size_t)16);
    buf_free(buf);
    id_destroy(cid);
    return rc;
}
";
    let result = analyze_entry("caller", body, &contracts);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("declared ownership-replacing setter with full cleanup must be Safe: {result:?}");
    };
    check_legacy_safety_certificate(&certificate).expect("Safe certificate must recheck");
}

#[test]
fn declared_member_alias_getter_is_safe_when_owner_is_released() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(GETTER_CONTRACT);
    let body = "\
void *ctr_id_get_buf(struct ctrace_id *cid) {
    return cid->buf;
}
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    void *b = ctr_id_get_buf(cid);
    int non_null = (b != (void *)0);
    id_destroy(cid);
    return non_null;
}
";
    let result = analyze_entry("caller", body, &contracts);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("declared member-alias getter with owner cleanup must be Safe: {result:?}");
    };
    check_legacy_safety_certificate(&certificate).expect("Safe certificate must recheck");
}

// ---------------------------------------------------------------------------
// Negative controls: undeclared setters and getters fail closed (Unknown)
// ---------------------------------------------------------------------------

#[test]
fn undeclared_replacing_setter_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts("");
    let body = "\
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    void *buf = buf_alloc((my_size_t)16);
    if (!buf) {
        id_destroy(cid);
        return -1;
    }
    int rc = ctr_id_set(cid, buf, (my_size_t)16);
    buf_free(buf);
    id_destroy(cid);
    return rc;
}
";
    let result = analyze_entry("caller", body, &contracts);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "undeclared replacing setter must never be Safe: {result:?}"
    );
    assert_eq!(
        function_summary(&result, "caller").status,
        AnalysisStatus::Unknown
    );
    let reasons = unsupported_reasons(&result, "caller");
    assert!(
        reasons
            .iter()
            .any(|reason| reason == "call to uncontracted function `ctr_id_set`"),
        "expected uncontracted refusal for ctr_id_set, got {reasons:?}"
    );
}

#[test]
fn undeclared_member_alias_getter_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts("");
    let body = "\
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    void *b = ctr_id_get_buf(cid);
    int non_null = (b != (void *)0);
    id_destroy(cid);
    return non_null;
}
";
    let result = analyze_entry("caller", body, &contracts);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "undeclared member-alias getter must never be Safe: {result:?}"
    );
    assert_eq!(
        function_summary(&result, "caller").status,
        AnalysisStatus::Unknown
    );
    let reasons = unsupported_reasons(&result, "caller");
    assert!(
        reasons
            .iter()
            .any(|reason| reason == "call to uncontracted function `ctr_id_get_buf`"),
        "expected uncontracted refusal for ctr_id_get_buf, got {reasons:?}"
    );
}

// ---------------------------------------------------------------------------
// Negative controls: custody conservation & member-alias misuse are refused
// ---------------------------------------------------------------------------

#[test]
fn declared_replacing_setter_does_not_discharge_owner_or_buffer_custody() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(SETTER_CONTRACT);

    // Leaking `cid` after `ctr_id_set` must report a leak.
    let leak_owner = "\
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    void *buf = buf_alloc((my_size_t)16);
    if (!buf) {
        id_destroy(cid);
        return -1;
    }
    int rc = ctr_id_set(cid, buf, (my_size_t)16);
    buf_free(buf);
    return rc;
}
";
    let owner_result = analyze_entry("caller", leak_owner, &contracts);
    assert!(
        !matches!(owner_result, UnrestrictedLegacyResult::Safe(_)),
        "omitting id_destroy after ctr_id_set must never be Safe"
    );
    assert!(
        function_summary(&owner_result, "caller")
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic when owner is not released: {owner_result:?}"
    );

    // Leaking `buf` after `ctr_id_set` must report a leak.
    let leak_buf = "\
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    void *buf = buf_alloc((my_size_t)16);
    if (!buf) {
        id_destroy(cid);
        return -1;
    }
    int rc = ctr_id_set(cid, buf, (my_size_t)16);
    id_destroy(cid);
    return rc;
}
";
    let buf_result = analyze_entry("caller", leak_buf, &contracts);
    assert!(
        !matches!(buf_result, UnrestrictedLegacyResult::Safe(_)),
        "omitting buf_free after ctr_id_set must never be Safe"
    );
    assert!(
        function_summary(&buf_result, "caller")
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic when source buffer is not released: {buf_result:?}"
    );
}

#[test]
fn calling_setter_or_getter_on_released_owner_is_refused() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&format!("{SETTER_CONTRACT}\n{GETTER_CONTRACT}"));

    let setter_uaf = "\
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    void *buf = buf_alloc((my_size_t)16);
    if (!buf) {
        id_destroy(cid);
        return -1;
    }
    id_destroy(cid);
    int rc = ctr_id_set(cid, buf, (my_size_t)16);
    buf_free(buf);
    return rc;
}
";
    let setter_result = analyze_entry("caller", setter_uaf, &contracts);
    assert!(
        !matches!(setter_result, UnrestrictedLegacyResult::Safe(_)),
        "calling ctr_id_set on released owner must never be Safe: {setter_result:?}"
    );
    assert!(
        !function_summary(&setter_result, "caller")
            .diagnostics
            .is_empty(),
        "expected diagnostic for released owner at ctr_id_set"
    );

    let getter_uaf = "\
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    id_destroy(cid);
    void *b = ctr_id_get_buf(cid);
    return b != (void *)0;
}
";
    let getter_result = analyze_entry("caller", getter_uaf, &contracts);
    assert!(
        !matches!(getter_result, UnrestrictedLegacyResult::Safe(_)),
        "calling ctr_id_get_buf on released owner must never be Safe: {getter_result:?}"
    );
    assert!(
        !function_summary(&getter_result, "caller")
            .diagnostics
            .is_empty(),
        "expected diagnostic for released owner at ctr_id_get_buf"
    );
}

#[test]
fn freeing_borrowed_member_alias_is_refused() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(GETTER_CONTRACT);
    let body = "\
void *ctr_id_get_buf(struct ctrace_id *cid) {
    return cid->buf;
}
void caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return;
    void *b = ctr_id_get_buf(cid);
    if (b) {
        buf_free(b);
    }
    id_destroy(cid);
}
";
    let result = analyze_entry("caller", body, &contracts);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "freeing a borrowed trace-ID member alias must never be Safe: {result:?}"
    );
    assert!(
        !function_summary(&result, "caller").diagnostics.is_empty(),
        "expected diagnostic when freeing borrowed member alias"
    );
}

// ---------------------------------------------------------------------------
// Negative controls: body-level sub-object store & member-effect P2 gates
// ---------------------------------------------------------------------------

#[test]
fn undeclared_replacing_setter_body_fails_closed_at_sub_object_store_and_member_effect() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts("");
    // The setter body releases `cid->buf` and stores a freshly allocated
    // `cfl_sds_t` into `cid->buf`: `legacy_sub_object_store` refuses storing
    // an owned pointer into a member, and `legacy_member_effect` P2 rejects
    // the post-release non-null store so no member-release summary is emitted.
    let body = "\
int local_id_set(struct ctrace_id *cid, void *src, my_size_t len) {
    cfl_sds_t fresh = sds_dup(src, len);
    if (!fresh) return -1;
    if (cid->buf) {
        sds_destroy(cid->buf);
    }
    cid->buf = fresh;
    return 0;
}
int caller(void) {
    struct ctrace_id *cid = id_create();
    if (!cid) return -1;
    void *buf = buf_alloc((my_size_t)16);
    if (!buf) {
        id_destroy(cid);
        return -1;
    }
    int rc = local_id_set(cid, buf, (my_size_t)16);
    buf_free(buf);
    id_destroy(cid);
    return rc;
}
";
    let body_result = analyze_entry("local_id_set", body, &contracts);
    assert!(
        !matches!(body_result, UnrestrictedLegacyResult::Safe(_)),
        "ownership-replacing setter body must fail closed (never Safe): {body_result:?}"
    );
    assert_eq!(
        function_summary(&body_result, "local_id_set").status,
        AnalysisStatus::Unknown
    );

    let caller_result = analyze_entry("caller", body, &contracts);
    assert!(
        !matches!(caller_result, UnrestrictedLegacyResult::Safe(_)),
        "caller of uncontracted replacing setter body must fail closed (never Safe): {caller_result:?}"
    );
    assert_eq!(
        function_summary(&caller_result, "caller").status,
        AnalysisStatus::Unknown
    );
}
