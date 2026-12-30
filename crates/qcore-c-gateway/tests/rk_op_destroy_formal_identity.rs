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

//! Card **RK-OP-DESTROY-FORMAL-IDENTITY** (gateway rule 12o): positive and
//! fail-closed soundness controls for formal-identity entry seeding on
//! type-switched release wrappers (such as `rd_kafka_op_err_destroy` calling
//! `rd_kafka_op_destroy`).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = r#"
module contract;

extern fn c_op_free(rko: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_discriminant(rko, type, 0);
    ensures normal resource_released(rko, nonnull);
    ensures normal resource_arm_released(rko, payload) when type == 1;
    ensures normal resource_arm_empty(rko) otherwise;
    ensures normal resource_return_none();
};

extern fn c_op_destroy(rko: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_discriminant(rko, type, 0);
    ensures normal resource_released(rko, nonnull);
    ensures normal resource_callback_member_invoked(rko, op.op_cb, _, _, rko);
    ensures normal resource_arm_released(rko, payload) when type == 1;
    ensures normal resource_arm_empty(rko) otherwise;
    ensures normal resource_return_none();
};

// Exact shape of `rd_kafka_op_err_destroy`: nullable released formal,
// discriminant + arms with otherwise, and member callback on that formal.
extern fn c_op_err_destroy(rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_discriminant(rko, type, 0);
    ensures normal resource_released(rko, nullable);
    ensures normal resource_callback_member_invoked(rko, op.op_cb, _, _, rko);
    ensures normal resource_arm_released(rko, payload) when type == 1;
    ensures normal resource_arm_empty(rko) otherwise;
    ensures normal resource_return_none();
};

// Direct non-null wrapper without callback clause.
extern fn c_op_direct_wrapper(rko: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_discriminant(rko, type, 0);
    ensures normal resource_released(rko, nonnull);
    ensures normal resource_arm_released(rko, payload) when type == 1;
    ensures normal resource_arm_empty(rko) otherwise;
    ensures normal resource_return_none();
};

// Wrapper with an extra borrowed formal (for unrelated-pointer control).
extern fn c_op_two_param_wrapper(rko: ptr<mut, u8>, other: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_discriminant(rko, type, 0);
    ensures normal resource_released(rko, nullable);
    ensures normal resource_borrowed(other);
    ensures normal resource_arm_released(rko, payload) when type == 1;
    ensures normal resource_arm_empty(rko) otherwise;
    ensures normal resource_return_none();
};

// Wrapper with a scalar condition formal (for branch-leak control).
extern fn c_op_cond_wrapper(rko: ptr<mut, u8>, cond: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_discriminant(rko, type, 0);
    ensures normal resource_released(rko, nullable);
    ensures normal resource_borrowed(cond);
    ensures normal resource_arm_released(rko, payload) when type == 1;
    ensures normal resource_arm_empty(rko) otherwise;
    ensures normal resource_return_none();
};

// Borrowed formal (must never seed as released).
extern fn c_op_borrowed_wrapper(rko: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rko);
    ensures normal resource_return_none();
};

// Missing `otherwise` arm (must stay fail-closed).
extern fn c_op_partial_wrapper(rko: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_discriminant(rko, type, 0);
    ensures normal resource_released(rko, nonnull);
    ensures normal resource_arm_released(rko, payload) when type == 1;
    ensures normal resource_return_none();
};
"#;

const PRELUDE: &str = "\
#include <stddef.h>
struct item { int x; };
struct op {
    int type;
    int err;
    int (*op_cb)(void *rk, void *rkq, struct op *rko);
    struct item *payload;
};
union op_alias {
    struct op *as_op;
    void *as_raw;
};
void c_op_free(struct op *rko);
void c_op_destroy(struct op *rko);
static int noop_op_cb(void *rk, void *rkq, struct op *rko) { return 0; }
void register_noop_op_cb(struct op *o) { o->op_cb = noop_op_cb; }
";

fn environment() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "rk_op_destroy_formal_identity.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent RK-OP-DESTROY-FORMAL-IDENTITY test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn analyze(entry: &str, source: &str) -> BTreeMap<String, Row> {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &environment(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            (
                name.clone(),
                Row {
                    status: row.status,
                    diagnostics: row.diagnostics.iter().map(|d| d.kind.clone()).collect(),
                },
            )
        })
        .collect()
}

#[test]
fn nullable_wrapper_with_guard_and_member_callback_discharges_safe() {
    if !clang_available() {
        return;
    }
    let rows = analyze(
        "c_op_err_destroy",
        r#"
int c_op_err_destroy(struct op *rko) {
    int err = -1;
    if (rko) {
        err = rko->err;
        c_op_destroy(rko);
    }
    return err;
}
"#,
    );
    let row = &rows["c_op_err_destroy"];
    assert_eq!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(row.diagnostics.is_empty(), "{row:?}");
}

#[test]
fn direct_nonnull_wrapper_discharges_safe() {
    if !clang_available() {
        return;
    }
    let rows = analyze(
        "c_op_direct_wrapper",
        r#"
void c_op_direct_wrapper(struct op *rko) {
    c_op_free(rko);
}
"#,
    );
    let row = &rows["c_op_direct_wrapper"];
    assert_eq!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert!(row.diagnostics.is_empty(), "{row:?}");
}

#[test]
fn arms_withdrawn_still_refuses_callers_in_defining_unit() {
    if !clang_available() {
        return;
    }
    let rows = analyze(
        "caller",
        r#"
void c_op_direct_wrapper(struct op *rko) {
    c_op_free(rko);
}
void caller(struct op *o) {
    c_op_direct_wrapper(o);
}
"#,
    );
    assert_eq!(
        rows["c_op_direct_wrapper"].status,
        AnalysisStatus::Safe,
        "{:?}",
        rows["c_op_direct_wrapper"]
    );
    assert_eq!(
        rows["caller"].status,
        AnalysisStatus::Unknown,
        "{:?}",
        rows["caller"]
    );
    assert!(
        rows["caller"].diagnostics.iter().any(|d| matches!(
            d,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("arm-withdrawn")
        )),
        "{:?}",
        rows["caller"]
    );
}

#[test]
fn double_release_of_declared_released_formal_is_unsafe() {
    if !clang_available() {
        return;
    }
    let guarded = analyze(
        "c_op_err_destroy",
        r#"
int c_op_err_destroy(struct op *rko) {
    int err = -1;
    if (rko) {
        err = rko->err;
        c_op_destroy(rko);
        c_op_destroy(rko);
    }
    return err;
}
"#,
    );
    let row = &guarded["c_op_err_destroy"];
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{row:?}");
    assert!(
        row.diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::DoubleRelease { .. })),
        "{row:?}"
    );

    let direct = analyze(
        "c_op_direct_wrapper",
        r#"
void c_op_direct_wrapper(struct op *rko) {
    c_op_free(rko);
    c_op_free(rko);
}
"#,
    );
    let direct_row = &direct["c_op_direct_wrapper"];
    assert_eq!(direct_row.status, AnalysisStatus::Unsafe, "{direct_row:?}");
    assert!(
        direct_row
            .diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::DoubleRelease { .. })),
        "{direct_row:?}"
    );
}

#[test]
fn unchecked_nullable_formal_handed_to_nonnull_release_is_unsafe() {
    if !clang_available() {
        return;
    }
    let rows = analyze(
        "c_op_err_destroy",
        r#"
int c_op_err_destroy(struct op *rko) {
    c_op_destroy(rko);
    return 0;
}
"#,
    );
    let row = &rows["c_op_err_destroy"];
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{row:?}");
}

#[test]
fn use_after_release_of_declared_released_formal_is_unsafe() {
    if !clang_available() {
        return;
    }
    let rows = analyze(
        "c_op_err_destroy",
        r#"
int c_op_err_destroy(struct op *rko) {
    int err = -1;
    if (rko) {
        c_op_destroy(rko);
        err = rko->err;
    }
    return err;
}
"#,
    );
    let row = &rows["c_op_err_destroy"];
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{row:?}");
    assert!(
        row.diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "{row:?}"
    );
}

#[test]
fn releasing_borrowed_formal_never_discharges_safe() {
    if !clang_available() {
        return;
    }
    let rows = analyze(
        "c_op_borrowed_wrapper",
        r#"
void c_op_borrowed_wrapper(struct op *rko) {
    c_op_free(rko);
}
"#,
    );
    let row = &rows["c_op_borrowed_wrapper"];
    assert_ne!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert_eq!(row.status, AnalysisStatus::Unknown, "{row:?}");
}

#[test]
fn leaking_formal_on_a_branch_never_discharges_safe() {
    if !clang_available() {
        return;
    }
    let rows = analyze(
        "c_op_cond_wrapper",
        r#"
int c_op_cond_wrapper(struct op *rko, int cond) {
    int err = -1;
    if (rko) {
        err = rko->err;
        if (cond) {
            c_op_free(rko);
        }
    }
    return err;
}
"#,
    );
    let row = &rows["c_op_cond_wrapper"];
    assert_ne!(row.status, AnalysisStatus::Safe, "{row:?}");
    assert_eq!(row.status, AnalysisStatus::Unknown, "{row:?}");
}

#[test]
fn unrelated_pointer_and_union_alias_stay_unknown() {
    if !clang_available() {
        return;
    }
    let unrelated = analyze(
        "c_op_two_param_wrapper",
        r#"
void c_op_two_param_wrapper(struct op *rko, struct op *other) {
    if (other) {
        c_op_free(other);
    }
    if (rko) {
        c_op_free(rko);
    }
}
"#,
    );
    let unrelated_row = &unrelated["c_op_two_param_wrapper"];
    assert_eq!(
        unrelated_row.status,
        AnalysisStatus::Unknown,
        "{unrelated_row:?}"
    );

    let union_alias = analyze(
        "c_op_err_destroy",
        r#"
int c_op_err_destroy(struct op *rko) {
    union op_alias u;
    u.as_op = rko;
    if (u.as_op) {
        c_op_free(u.as_op);
    }
    return 0;
}
"#,
    );
    let union_row = &union_alias["c_op_err_destroy"];
    assert_eq!(union_row.status, AnalysisStatus::Unknown, "{union_row:?}");

    let partial = analyze(
        "c_op_partial_wrapper",
        r#"
void c_op_partial_wrapper(struct op *rko) {
    c_op_free(rko);
}
"#,
    );
    let partial_row = &partial["c_op_partial_wrapper"];
    assert_eq!(
        partial_row.status,
        AnalysisStatus::Unknown,
        "{partial_row:?}"
    );
}
