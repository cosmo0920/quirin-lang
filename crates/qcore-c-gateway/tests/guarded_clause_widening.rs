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

//! Card `GUARDED-CLAUSE-WIDENING` (contract specification `§C04.14.1`,
//! gateway rule `12w`):
//!
//! Guards (`when X OP K`) stand **only** on `resource_retained_by` clauses
//! (never on parameter modes, result modes, holder resets, holder paths, or
//! retained descriptors), and no corpus declaration carries one. This test
//! suite verifies fail-closed enforcement across both the contract loader and
//! the C gateway:
//!
//! 1. **Loader rejection of guards on unsupported clauses**:
//!    guards on `resource_borrowed`, `resource_owned`, `resource_released`,
//!    `resource_return_none`, `resource_return_owned`, `resource_holder_reset`,
//!    dotted holder paths (`resource_retained_by(p, h.inner)`), retained
//!    descriptors (`resource_kind(fd, descriptor)`), `!=`, non-integer guard
//!    parameters, and non-partitioning guards all reject the contract module.
//! 2. **Guarded `resource_retained_by` positive controls with tracked heap
//!    allocations (`Safe` + certificate recheck)**:
//!    - Decided guard failure via integer literal (`1`) or unshadowed
//!      file-scope enumerator (`KIND_INT`) drops the retention clause, so
//!      freeing `buf` while the stack holder `&st` is still live certifies
//!      `Safe`.
//!    - Decided guard hold (`2` / `KIND_PTR`) followed by `g_reset(&st)`
//!      before `q_free(buf)` certifies `Safe`.
//! 3. **Guarded `resource_retained_by` negative controls (`Unknown`, never
//!    `Safe`)**:
//!    - Decided guard hold (`2`) releasing `buf` while `&st` is still live
//!      refuses with `retention-released-while-held`.
//!    - Undecided variable `dyn_kind`, shadowed enumerator `KIND_INT`, and
//!      out-of-range constant `-1` all take the cautious union and refuse with
//!      `retention-released-while-held`.
//! 4. **In-unit structural body check (`legacy_retention_guard::settle`)**:
//!    - A structurally validated in-unit body keeps its guard.
//!    - An unvalidated body (holder-switched like `rd_kafka_confval_set_type`,
//!      or using `goto` / mutating the guard parameter) strips the guard in
//!      that unit, forcing cautious unconditional retention even at decided-off
//!      call sites.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` /
//! `unsigned int` scalars, untagged `enum` beside `typedef unsigned int`,
//! `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`). Contracts are
//! synthetic trusted test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::{check_source_assumptions, load_resource_contract_sources};

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `unsigned int`
// typedef beside untagged `enum`, no plain `long` at contract positions.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef unsigned int kind_t;
enum { KIND_INT = 0, KIND_STR = 1, KIND_PTR = 2 };

struct holder_state {
    void *kept;
    int mode;
};

void *q_alloc(size_t n);
void q_free(void *p);
int g_store(struct holder_state *state, kind_t kind, void *src);
void g_reset(struct holder_state *state);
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

extern fn g_store(state: ptr<mut, u8>, kind: u32, src: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state) when kind == 2;
    ensures normal resource_return_none();
};

extern fn g_reset(state: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_holder_reset(state);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let loaded = load_resource_contract_sources(&BTreeMap::from([(
        "guarded_clause_widening.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic guarded_clause_widening contracts load");
    check_source_assumptions(&loaded).expect("source assumptions reload identically");
    loaded
}

fn load_single_contract(body: &str) -> Result<ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([(
        "guarded_clause_widening_probe.qv".to_owned(),
        format!("module contract;\n{body}"),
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
            eprintln!("skipping Clang-dependent GUARDED-CLAUSE-WIDENING test: {reason}");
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

fn analyze_rows(source: &str, entry: &str) -> BTreeMap<String, (AnalysisStatus, Vec<String>)> {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate)
            .expect("Safe guarded-retention certificate rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            (
                name.clone(),
                (
                    row.status,
                    row.diagnostics
                        .iter()
                        .filter_map(|d| match &d.kind {
                            LegacyDiagnosticKind::Unsupported { description } => {
                                Some(description.clone())
                            }
                            _ => None,
                        })
                        .collect(),
                ),
            )
        })
        .collect()
}

fn is_safe(rows: &BTreeMap<String, (AnalysisStatus, Vec<String>)>, name: &str) -> bool {
    rows[name].0 == AnalysisStatus::Safe
}

fn is_released_while_held(
    rows: &BTreeMap<String, (AnalysisStatus, Vec<String>)>,
    name: &str,
) -> bool {
    rows[name].0 == AnalysisStatus::Unknown
        && rows[name]
            .1
            .iter()
            .any(|description| description.contains("retention-released-while-held"))
}

#[test]
fn loader_rejects_guards_on_non_retained_by_clauses() {
    let rejected_contracts = [
        // Guard on parameter mode `resource_borrowed`.
        "extern fn f(state: ptr<mut, u8>, kind: u32, src: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_borrowed(src) when kind == 2;
    ensures normal resource_return_none();
};",
        // Guard on parameter mode `resource_owned`.
        "extern fn f(state: ptr<mut, u8>, kind: u32, src: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_owned(src) when kind == 2;
    ensures normal resource_return_none();
};",
        // Guard on parameter mode `resource_released`.
        "extern fn f(kind: u32, src: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(kind);
    ensures normal resource_released(src, nonnull) when kind == 2;
    ensures normal resource_return_none();
};",
        // Guard on result mode `resource_return_none`.
        "extern fn f(kind: u32, src: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(kind);
    ensures normal resource_borrowed(src);
    ensures normal resource_return_none() when kind == 2;
};",
        // Guard on result mode `resource_return_owned`.
        "extern fn f(kind: u32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(kind);
    ensures normal resource_return_owned(nullable) when kind == 2;
};",
        // Guard on `resource_holder_reset`.
        "extern fn f(state: ptr<mut, u8>, kind: u32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_holder_reset(state) when kind == 2;
    ensures normal resource_return_none();
};",
        // Guard on dotted holder path `resource_retained_by(src, state.inner)`.
        "extern fn f(state: ptr<mut, u8>, kind: u32, src: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state.inner) when kind == 2;
    ensures normal resource_return_none();
};",
        // Guard on retained descriptor (`resource_kind(fd, descriptor)`).
        "extern fn f(state: ptr<mut, u8>, kind: u32, fd: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_borrowed(fd);
    ensures normal resource_kind(fd, descriptor);
    ensures normal resource_retained_by(fd, state) when kind == 2;
    ensures normal resource_return_none();
};",
        // Unsupported operator `!=`.
        "extern fn f(state: ptr<mut, u8>, kind: u32, src: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state) when kind != 2;
    ensures normal resource_return_none();
};",
        // Non-integer guard parameter (`bool`).
        "extern fn f(state: ptr<mut, u8>, flag: bool, src: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state) when flag == 1;
    ensures normal resource_return_none();
};",
        // Non-partitioning guard (`kind >= 0` on `u32`).
        "extern fn f(state: ptr<mut, u8>, kind: u32, src: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state) when kind >= 0;
    ensures normal resource_return_none();
};",
    ];

    for (index, decl) in rejected_contracts.iter().enumerate() {
        assert!(
            load_single_contract(decl).is_err(),
            "case {index} should be rejected by contract loader:\n{decl}"
        );
    }

    // Positive control: guarded `resource_retained_by` loads cleanly.
    let _ = contracts();
}

const TRACKED_CALLERS: &str = "\
int decided_fail_literal_frees_immediately(void) {
    struct holder_state st;
    void *buf = q_alloc(16);
    if (!buf) return -1;
    g_store(&st, 1, buf);
    q_free(buf);
    return 0;
}

int decided_fail_enum_frees_immediately(void) {
    struct holder_state st;
    void *buf = q_alloc(16);
    if (!buf) return -1;
    g_store(&st, KIND_INT, buf);
    q_free(buf);
    return 0;
}

int decided_hold_resets_before_free(void) {
    struct holder_state st;
    void *buf = q_alloc(16);
    if (!buf) return -1;
    g_store(&st, KIND_PTR, buf);
    g_reset(&st);
    q_free(buf);
    return 0;
}

int decided_hold_releases_while_held(void) {
    struct holder_state st;
    void *buf = q_alloc(16);
    if (!buf) return -1;
    g_store(&st, 2, buf);
    q_free(buf);
    return 0;
}

int undecided_variable_releases_while_held(kind_t dyn_kind) {
    struct holder_state st;
    void *buf = q_alloc(16);
    if (!buf) return -1;
    g_store(&st, dyn_kind, buf);
    q_free(buf);
    return 0;
}

int shadowed_enum_releases_while_held(void) {
    struct holder_state st;
    kind_t KIND_INT = 2;
    void *buf = q_alloc(16);
    if (!buf) return -1;
    g_store(&st, KIND_INT, buf);
    q_free(buf);
    return 0;
}

int out_of_range_releases_while_held(void) {
    struct holder_state st;
    void *buf = q_alloc(16);
    if (!buf) return -1;
    g_store(&st, -1, buf);
    q_free(buf);
    return 0;
}
";

#[test]
fn guarded_retention_positive_and_negative_controls_with_tracked_heap_allocation() {
    if !clang_available() {
        return;
    }
    let rows = analyze_rows(TRACKED_CALLERS, "decided_fail_literal_frees_immediately");

    for name in [
        "decided_fail_literal_frees_immediately",
        "decided_fail_enum_frees_immediately",
        "decided_hold_resets_before_free",
    ] {
        assert!(is_safe(&rows, name), "{name}: {:?}", rows[name]);
    }

    for name in [
        "decided_hold_releases_while_held",
        "undecided_variable_releases_while_held",
        "shadowed_enum_releases_while_held",
        "out_of_range_releases_while_held",
    ] {
        assert!(
            is_released_while_held(&rows, name),
            "{name}: {:?}",
            rows[name]
        );
    }
}

#[test]
fn in_unit_body_check_validates_or_reverts_to_cautious_unconditional_retention() {
    if !clang_available() {
        return;
    }

    // Validated in-unit body: `src` is only stored inside `case KIND_PTR:`.
    let validated_body = "\
int g_store(struct holder_state *state, kind_t kind, void *src) {
    if (!src) return -1;
    switch (kind) {
    case KIND_PTR:
        state->kept = src;
        break;
    case KIND_INT:
        state->mode = *(int *)src;
        break;
    default:
        return -1;
    }
    return 0;
}
";
    let validated = analyze_rows(
        &format!("{validated_body}\n{TRACKED_CALLERS}"),
        "decided_fail_literal_frees_immediately",
    );
    assert!(
        is_safe(&validated, "decided_fail_literal_frees_immediately"),
        "{:?}",
        validated["decided_fail_literal_frees_immediately"]
    );
    assert!(
        is_safe(&validated, "decided_fail_enum_frees_immediately"),
        "{:?}",
        validated["decided_fail_enum_frees_immediately"]
    );
    assert!(
        is_released_while_held(&validated, "decided_hold_releases_while_held"),
        "{:?}",
        validated["decided_hold_releases_while_held"]
    );

    // Unvalidated body (holder-switched, `rd_kafka_confval_set_type` shape):
    // `settle` strips the guard, so even decided-off callers keep the retention.
    let holder_switched_body = "\
int g_store(struct holder_state *state, kind_t kind, void *src) {
    switch (state->mode) {
    case 2:
        state->kept = src;
        break;
    default:
        break;
    }
    return kind == 2 ? 0 : -1;
}
";
    let holder_switched = analyze_rows(
        &format!("{holder_switched_body}\n{TRACKED_CALLERS}"),
        "decided_fail_literal_frees_immediately",
    );
    for name in [
        "decided_fail_literal_frees_immediately",
        "decided_fail_enum_frees_immediately",
        "decided_hold_releases_while_held",
    ] {
        assert!(
            is_released_while_held(&holder_switched, name),
            "{name}: {:?}",
            holder_switched[name]
        );
    }

    // Unvalidated body with `goto`: `settle` strips the guard.
    let goto_body = "\
int g_store(struct holder_state *state, kind_t kind, void *src) {
    if (kind == 2) {
        state->kept = src;
    }
    goto done;
done:
    return 0;
}
";
    let with_goto = analyze_rows(
        &format!("{goto_body}\n{TRACKED_CALLERS}"),
        "decided_fail_literal_frees_immediately",
    );
    assert!(
        is_released_while_held(&with_goto, "decided_fail_literal_frees_immediately"),
        "{:?}",
        with_goto["decided_fail_literal_frees_immediately"]
    );
}
