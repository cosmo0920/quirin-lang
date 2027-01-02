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

//! Card **CLASS1-UNDECLARABLE-RETAINERS**: fail-closed enforcement for the four
//! undeclarable class-1 retainer shapes (contract specification §C04.14,
//! gateway rules 12t and 12w) against a declarable `resource_retained_by`
//! positive control.
//!
//! Fixtures use LLP64-safe spellings (`typedef __SIZE_TYPE__ size_t;`, `int`,
//! explicit declarations) so they read identically on Linux LP64 and Windows
//! LLP64.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn load(text: &str) -> Result<ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([(
        "class1_undeclarable.qv".to_owned(),
        format!("module contract;\n{text}"),
    )]))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CLASS1-UNDECLARABLE-RETAINERS test: {reason}");
            false
        }
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

// LLP64-safe prelude: `__SIZE_TYPE__` instead of plain `unsigned long`, `int`
// for integer parameters, and explicit declarations instead of hosted headers.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
struct holder { const char *kept; int tag; };\n\
struct opts { struct holder slot; };\n\
void *r_alloc(size_t n);\n\
void r_free_nonnull(void *p);\n\
int r_keep(struct holder *state, const char *src);\n\
void r_reset(struct holder *state);\n\
void r_global(const char *value);\n\
int undeclared_add_item(struct holder *obj, const char *key, void *item, int constant_key);\n";

const DECLARABLE_CONTRACTS: &str = "\
extern fn r_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn r_free_nonnull(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn r_keep(state: ptr<mut, u8>, src: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state);
    ensures normal resource_return_none();
};

extern fn r_reset(state: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_holder_reset(state);
    ensures normal resource_return_none();
};

extern fn r_global(value: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_retained_by(value, global);
    ensures normal resource_return_none();
};
";

fn analyze_row(
    source: &str,
    entry: &str,
    contracts: &ResourceContracts,
) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    let row = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing row for `{entry}`"));
    let unsupported = row
        .diagnostics
        .iter()
        .filter_map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect();
    (row.status, unsupported)
}

/// Shape 1: retention beside a return-code disposition (`add_item_to_object`
/// combination) or beside a literal-argument premise must be rejected by the
/// loader, never loaded into the plain or retaining tables.
#[test]
fn shape1_retention_beside_disposition_or_literal_premise_is_rejected() {
    let beside_disposition = "\
extern fn add_item(obj: ptr<mut, u8>, key: ptr<const, u8>, item: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_borrowed(key);
    ensures normal resource_retained_by(key, obj);
    ensures normal resource_on_return(eq, 0, resource_owned(item, nullable));
    ensures normal resource_on_return(ne, 0, resource_consumed(item, nullable));
    ensures normal resource_return_none();
};";
    assert!(
        load(beside_disposition).is_err(),
        "retention beside return-code disposition must reject"
    );

    let beside_literal_premise = "\
extern fn add_item_const(obj: ptr<mut, u8>, key: ptr<const, u8>, constant_key: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_arg_literal(constant_key, 1);
    ensures normal resource_borrowed(obj);
    ensures normal resource_borrowed(key);
    ensures normal resource_borrowed(constant_key);
    ensures normal resource_retained_by(key, obj);
    ensures normal resource_return_none();
};";
    assert!(
        load(beside_literal_premise).is_err(),
        "retention beside literal-argument premise must reject"
    );
}

/// Shape 2: retaining one parameter in multiple holders (two parameter
/// holders, parameter + global, or parameter + holder path) must be rejected.
#[test]
fn shape2_multiple_holders_for_one_parameter_is_rejected() {
    let cases = [
        (
            "two_param_holders",
            "\
extern fn keep_two(h1: ptr<mut, u8>, h2: ptr<mut, u8>, p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h1);
    ensures normal resource_borrowed(h2);
    ensures normal resource_borrowed(p);
    ensures normal resource_retained_by(p, h1);
    ensures normal resource_retained_by(p, h2);
    ensures normal resource_return_none();
};",
        ),
        (
            "param_and_global",
            "\
extern fn keep_param_global(h: ptr<mut, u8>, p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_borrowed(p);
    ensures normal resource_retained_by(p, h);
    ensures normal resource_retained_by(p, global);
    ensures normal resource_return_none();
};",
        ),
        (
            "param_and_path",
            "\
extern fn keep_param_path(h1: ptr<mut, u8>, h2: ptr<mut, u8>, p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h1);
    ensures normal resource_borrowed(h2);
    ensures normal resource_borrowed(p);
    ensures normal resource_retained_by(p, h1);
    ensures normal resource_retained_by(p, h2.slot);
    ensures normal resource_return_none();
};",
        ),
    ];
    for (label, text) in cases {
        assert!(load(text).is_err(), "{label} must reject");
    }
}

/// Shape 3: mismatched `result` nullability, `nullable` on non-`result`
/// holders, non-borrowed retained/holder parameters, scalar holders, and
/// self-retention must all be rejected by the loader.
#[test]
fn shape3_mismatched_nullability_or_non_borrowed_mode_is_rejected() {
    let cases = [
        (
            "plain_result_with_nullable_return",
            "\
extern fn make_bad(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_retained_by(p, result);
    ensures normal resource_return_owned(nullable);
};",
        ),
        (
            "nullable_result_with_nonnull_return",
            "\
extern fn make_bad2(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_retained_by(p, result, nullable);
    ensures normal resource_return_owned(nonnull);
};",
        ),
        (
            "nullable_on_parameter_holder",
            "\
extern fn keep_bad_nullable(h: ptr<mut, u8>, p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_borrowed(p);
    ensures normal resource_retained_by(p, h, nullable);
    ensures normal resource_return_none();
};",
        ),
        (
            "released_retained_parameter",
            "\
extern fn keep_released(h: ptr<mut, u8>, p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_released(p, nonnull);
    ensures normal resource_retained_by(p, h);
    ensures normal resource_return_none();
};",
        ),
        (
            "scalar_holder",
            "\
extern fn keep_scalar_holder(h: i32, p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_borrowed(p);
    ensures normal resource_retained_by(p, h);
    ensures normal resource_return_none();
};",
        ),
        (
            "self_retention",
            "\
extern fn keep_self(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_retained_by(p, p);
    ensures normal resource_return_none();
};",
        ),
    ];
    for (label, text) in cases {
        assert!(load(text).is_err(), "{label} must reject");
    }
}

/// Shape 4 (loader): non-partitioning guards, non-integer guard parameters,
/// guards on path holders, and guards on retained descriptors must all reject.
#[test]
fn shape4_indirect_or_unpartitioned_guard_is_rejected() {
    let cases = [
        (
            "unpartitioned_u32_ge_zero",
            "\
extern fn keep_trivial_guard(h: ptr<mut, u8>, p: ptr<const, u8>, k: u32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(k);
    ensures normal resource_retained_by(p, h) when k >= 0;
    ensures normal resource_return_none();
};",
        ),
        (
            "pointer_guard_parameter",
            "\
extern fn keep_ptr_guard(h: ptr<mut, u8>, p: ptr<const, u8>, q: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(q);
    ensures normal resource_retained_by(p, h) when q == 0;
    ensures normal resource_return_none();
};",
        ),
        (
            "guarded_holder_path",
            "\
extern fn keep_path_guard(h: ptr<mut, u8>, p: ptr<const, u8>, k: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(k);
    ensures normal resource_retained_by(p, h.slot) when k == 1;
    ensures normal resource_return_none();
};",
        ),
        (
            "guarded_descriptor_retention",
            "\
extern fn keep_fd_guard(h: ptr<mut, u8>, fd: i32, k: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(k);
    ensures normal resource_kind(fd, descriptor);
    ensures normal resource_retained_by(fd, h) when k == 1;
    ensures normal resource_return_none();
};",
        ),
    ];
    for (label, text) in cases {
        assert!(load(text).is_err(), "{label} must reject");
    }
}

/// Gateway fail-closed verification: undeclared class-1 retainers, global
/// holders of non-static pointers, indirect member-address holders, and
/// release-while-held hazards all stay `Unknown` and are never silently
/// discharged as plain `Borrowed` / `Safe`.
#[test]
fn undeclarable_retainers_fail_closed_in_gateway_never_plain_borrowed() {
    if !clang_available() {
        return;
    }
    let contracts = load(DECLARABLE_CONTRACTS).expect("declarable contracts load");

    // 1. Uncontracted class-1 retainer (add_item_to_object shape, rejected by
    //    the loader and therefore uncontracted) -> Unknown (never Safe).
    let (status, _) = analyze_row(
        "int caller_uncontracted(struct holder *obj) {\n\
             char *key = r_alloc(16);\n\
             if (!key) { return 0; }\n\
             void *item = r_alloc(16);\n\
             if (!item) { r_free_nonnull(key); return 0; }\n\
             int rc = undeclared_add_item(obj, key, item, 1);\n\
             r_free_nonnull(key);\n\
             r_free_nonnull(item);\n\
             return rc;\n\
         }",
        "caller_uncontracted",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "uncontracted class-1 retainer must stay Unknown"
    );

    // 2. Global holder of a non-static heap pointer (cJSON_ParseWithLengthOpts
    //    shape) -> non-Safe (`Pending` retention hold under FQ-41 or `Unknown`)
    //    with `retention-undecided`.
    let (status, unsupported) = analyze_row(
        "int caller_global_nonstatic(void) {\n\
             char *buf = r_alloc(32);\n\
             if (!buf) { return 0; }\n\
             r_global(buf);\n\
             r_free_nonnull(buf);\n\
             return 1;\n\
         }",
        "caller_global_nonstatic",
        &contracts,
    );
    assert!(
        matches!(status, AnalysisStatus::Unknown | AnalysisStatus::Pending),
        "global holder of a non-static pointer must stay non-Safe (Unknown/Pending), got {status:?}"
    );
    assert!(
        unsupported
            .iter()
            .any(|d| d.contains("retention-undecided")),
        "expected retention-undecided diagnostic, got: {unsupported:?}"
    );

    // 3. Indirect member-address holder `&opts->slot`
    //    (rd_kafka_confval_set_type / rd_kafka_interceptor_method_add shape) ->
    //    Unknown, never Safe.
    let (status, _) = analyze_row(
        "int caller_indirect_holder(struct opts *opts) {\n\
             char *buf = r_alloc(32);\n\
             if (!buf) { return 0; }\n\
             r_keep(&opts->slot, buf);\n\
             r_free_nonnull(buf);\n\
             return 1;\n\
         }",
        "caller_indirect_holder",
        &contracts,
    );
    assert!(
        matches!(status, AnalysisStatus::Unknown | AnalysisStatus::Pending),
        "indirect member-address holder must fail closed (Unknown or Pending retention hold), got {status:?}"
    );

    // 4. Tracked holder where the retained pointer is released before the
    //    holder is reset -> Unknown (`retention-released-while-held`).
    let (status, unsupported) = analyze_row(
        "int caller_release_while_held(void) {\n\
             struct holder *h = r_alloc(16);\n\
             if (!h) { return 0; }\n\
             char *buf = r_alloc(32);\n\
             if (!buf) { r_free_nonnull(h); return 0; }\n\
             r_keep(h, buf);\n\
             r_free_nonnull(buf);\n\
             r_reset(h);\n\
             r_free_nonnull(h);\n\
             return 1;\n\
         }",
        "caller_release_while_held",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "releasing a retained pointer while held must stay Unknown"
    );
    assert!(
        unsupported
            .iter()
            .any(|d| d.contains("retention-released-while-held")),
        "expected retention-released-while-held diagnostic, got: {unsupported:?}"
    );
}

/// Positive control: a declarable `resource_retained_by(src, state)` contract
/// is withheld from the plain function map (`contracts.contract("r_keep")` is
/// `None`) and discharges `Safe` when the holder is reset before the retained
/// pointer is released via `resource_released(p, nonnull)`.
#[test]
fn declarable_resource_retained_by_positive_control_is_safe() {
    let contracts = load(DECLARABLE_CONTRACTS).expect("declarable contracts load");
    assert!(
        contracts.contract("r_keep").is_none(),
        "retaining declaration must be withheld from the plain function map"
    );
    assert!(
        contracts.retaining_contract("r_keep").is_some(),
        "retaining declaration must be present in the retaining table"
    );

    if !clang_available() {
        return;
    }

    // Tracked heap holder reset before retained pointer is released.
    let (status, unsupported) = analyze_row(
        "int caller_heap_holder_safe(void) {\n\
             struct holder *h = r_alloc(16);\n\
             if (!h) { return 0; }\n\
             char *buf = r_alloc(32);\n\
             if (!buf) { r_free_nonnull(h); return 0; }\n\
             r_keep(h, buf);\n\
             r_reset(h);\n\
             r_free_nonnull(buf);\n\
             r_free_nonnull(h);\n\
             return 1;\n\
         }",
        "caller_heap_holder_safe",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "tracked holder reset before release must be Safe; diagnostics: {unsupported:?}"
    );

    // Frame holder reset before retained pointer is released.
    let (status, unsupported) = analyze_row(
        "int caller_frame_holder_safe(void) {\n\
             struct holder h;\n\
             char *buf = r_alloc(32);\n\
             if (!buf) { return 0; }\n\
             r_keep(&h, buf);\n\
             r_reset(&h);\n\
             r_free_nonnull(buf);\n\
             return 1;\n\
         }",
        "caller_frame_holder_safe",
        &contracts,
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "frame holder reset before release must be Safe; diagnostics: {unsupported:?}"
    );
}
