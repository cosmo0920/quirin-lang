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

//! Card W43-ABI-ENUM-AND-CONST-PP (gateway rule 12w): a guarded retention
//! (`resource_retained_by(src, state) when kind == 2`, contract specification
//! §C04.14.1) on route G. A decided actual that fails the guard drops the
//! clause at that call; a decided success, an undecided actual (a variable, a
//! value out of the parameter's range, a shadowed enumeration constant) keeps
//! it, the cautious reading; in a unit that defines the callee, the guard
//! stands only when the body validates it. Synthetic trusted assumptions: a
//! `Safe` here is `Safe` over them and promotes nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACT: &str = "module contract;

extern fn g_set(state: ptr<mut, u8>, kind: u32, src: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(kind);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state) when kind == 2;
    ensures normal resource_return_none();
};
";

const PRELUDE: &str = "\
struct st { const void *kept; int n; };
enum kinds { K_INT, K_STR, K_PTR };
int g_set(struct st *state, unsigned kind, const void *src);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "guarded.qcore".to_owned(),
        CONTRACT.to_owned(),
    )]))
    .expect("the fixture contract loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W43-ABI-ENUM-AND-CONST-PP test: {reason}");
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

/// Every row of `PRELUDE + source`: status and unsupported descriptions.
fn rows(source: &str, entry: &str) -> BTreeMap<String, (AnalysisStatus, Vec<String>)> {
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
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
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

const CALLERS: &str = "\
int decided_off(struct st *state, const void *src) { return g_set(state, 1, src); }
int decided_on(struct st *state, const void *src) { return g_set(state, 2, src); }
int decided_off_suffixed(struct st *state, const void *src) { return g_set(state, (0u), src); }
int undecided(struct st *state, const void *src, unsigned k) { return g_set(state, k, src); }
int out_of_range(struct st *state, const void *src) { return g_set(state, -1, src); }
int enum_off(struct st *state, const void *src) { return g_set(state, K_INT, src); }
int enum_on(struct st *state, const void *src) { return g_set(state, K_PTR, src); }
int shadowed(struct st *state, const void *src) { unsigned K_INT = 2; return g_set(state, K_INT, src); }
";

fn safe(rows: &BTreeMap<String, (AnalysisStatus, Vec<String>)>, name: &str) -> bool {
    rows[name].0 == AnalysisStatus::Safe
}

fn retention_undecided(rows: &BTreeMap<String, (AnalysisStatus, Vec<String>)>, name: &str) -> bool {
    rows[name].0 != AnalysisStatus::Safe
        && rows[name]
            .1
            .iter()
            .any(|description| description.contains("retention-undecided"))
}

#[test]
fn a_decided_failure_drops_the_clause_and_everything_else_keeps_it() {
    if !clang_available() {
        return;
    }
    let rows = rows(CALLERS, "decided_off");
    for name in ["decided_off", "decided_off_suffixed", "enum_off"] {
        assert!(safe(&rows, name), "{name}: {:?}", rows[name]);
    }
    // The caller supplied the holder: a retention that stands is undecided.
    for name in [
        "decided_on",
        "undecided",
        "out_of_range",
        "enum_on",
        "shadowed",
    ] {
        assert!(retention_undecided(&rows, name), "{name}: {:?}", rows[name]);
    }
}

#[test]
fn a_body_in_the_unit_validates_its_guard_or_the_cautious_reading_stands() {
    if !clang_available() {
        return;
    }
    let validating = "\
int g_set(struct st *state, unsigned kind, const void *src) {
    if (!src) return -1;
    switch (kind) {
    case K_PTR: state->kept = src; break;
    case K_INT: state->n = *(const int *)src; break;
    default: return -1;
    }
    return 0;
}
";
    let validated = rows(&format!("{validating}{CALLERS}"), "decided_off");
    assert!(
        safe(&validated, "decided_off"),
        "{:?}",
        validated["decided_off"]
    );
    assert!(
        retention_undecided(&validated, "decided_on"),
        "{:?}",
        validated["decided_on"]
    );
    // The retention depends on the holder's own state, not the argument
    // (the shape `rd_kafka_confval_set_type` has): not validated, so the
    // cautious reading stands at every call of this unit.
    let holder_switched = "\
int g_set(struct st *state, unsigned kind, const void *src) {
    switch (state->n) {
    case 2: state->kept = src; break;
    default: break;
    }
    return kind == 2 ? 0 : -1;
}
";
    let switched = rows(&format!("{holder_switched}{CALLERS}"), "decided_off");
    for name in ["decided_off", "enum_off"] {
        assert!(
            retention_undecided(&switched, name),
            "{name}: {:?}",
            switched[name]
        );
    }
}

// ---------------------------------------------------------------------------
// Card R130-INSTANCE-TRAIT (contract specification §C04.23.4, rule 12t): the
// clauses a custody trait's registration elaborates into, decided on route G
// by the ordinary retention table against the owner as holder. Synthetic
// trusted assumptions, in the elaborated form a `quant #via` produces (the
// trait forms themselves need a load path; `qcore-contract`'s
// `contract_inherit` tests cover the elaboration).
// ---------------------------------------------------------------------------

const REGISTRATION_CONTRACT: &str = "module contract;

extern fn cfg_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn cfg_free(config: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(config, nullable);
    ensures normal resource_return_none();
};

extern fn buf_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn buf_free(data: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(data, nullable);
    ensures normal resource_return_none();
};

extern fn ins_new(config: ptr<mut, u8>, name: ptr<const, u8>, data: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(config);
    ensures normal resource_borrowed(data);
    ensures normal resource_retained_by(data, config);
    ensures normal resource_return_interior(config, nullable);
    ensures normal resource_registered(InstanceRegistry, config, outputs, out_exit);
    ensures normal resource_registered_slot(config, config);
    ensures normal resource_registered_slot(config, processor);
    ensures normal resource_registered_slot(data, data);
    ensures normal resource_borrowed(name);
};
";

const REGISTRATION_PRELUDE: &str = "\
#define NULL ((void *) 0)
struct cfg;
struct ins;
struct cfg *cfg_new(void);
void cfg_free(struct cfg *config);
void *buf_new(void);
void buf_free(void *data);
struct ins *ins_new(struct cfg *config, const char *name, void *data);
";

fn registration_rows(source: &str) -> BTreeMap<String, (AnalysisStatus, Vec<String>)> {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "registration.qcore".to_owned(),
        REGISTRATION_CONTRACT.to_owned(),
    )]))
    .expect("the registration fixture loads");
    let registration = contracts
        .retaining_contract("ins_new")
        .and_then(|declaration| declaration.registration.clone())
        .expect("the registration is read");
    assert_eq!(registration.slots.len(), 3);
    let text = format!("{REGISTRATION_PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "owner_slots_and_null_data",
        &contracts,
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

const REGISTRATION_CALLERS: &str = "\
int owner_slots_and_null_data(void) {
    struct cfg *config = cfg_new();
    if (!config) return -1;
    struct ins *ins = ins_new(config, \"out\", NULL);
    (void) ins;
    cfg_free(config);
    return 0;
}
int literal_data(void) {
    struct cfg *config = cfg_new();
    if (!config) return -1;
    struct ins *ins = ins_new(config, \"out\", \"static\");
    (void) ins;
    cfg_free(config);
    return 0;
}
int data_outlives_owner(void) {
    struct cfg *config;
    void *data;
    config = cfg_new();
    if (!config) return -1;
    data = buf_new();
    if (!data) { cfg_free(config); return -1; }
    struct ins *ins = ins_new(config, \"out\", data);
    (void) ins;
    cfg_free(config);
    buf_free(data);
    return 0;
}
int data_released_while_registered(void) {
    struct cfg *config;
    void *data;
    config = cfg_new();
    if (!config) return -1;
    data = buf_new();
    if (!data) { cfg_free(config); return -1; }
    struct ins *ins = ins_new(config, \"out\", data);
    (void) ins;
    buf_free(data);
    cfg_free(config);
    return 0;
}
int released_on_the_failure_arm_only(void) {
    struct cfg *config;
    void *data;
    config = cfg_new();
    if (!config) return -1;
    data = buf_new();
    if (!data) { cfg_free(config); return -1; }
    struct ins *ins = ins_new(config, \"out\", data);
    if (!ins) {
        buf_free(data);
        cfg_free(config);
        return -1;
    }
    cfg_free(config);
    buf_free(data);
    return 0;
}
int caller_supplied_owner(struct cfg *config, void *data) {
    return ins_new(config, \"out\", data) != NULL;
}
int owner_kept_past_exit(void *data_unused) {
    struct cfg *config;
    void *data;
    (void) data_unused;
    config = cfg_new();
    if (!config) return -1;
    data = buf_new();
    if (!data) { cfg_free(config); return -1; }
    struct ins *ins = ins_new(config, \"out\", data);
    (void) ins;
    buf_free(data);
    return 0;
}
";

fn has(rows: &BTreeMap<String, (AnalysisStatus, Vec<String>)>, name: &str, text: &str) -> bool {
    rows[name]
        .1
        .iter()
        .any(|description| description.contains(text))
}

#[test]
fn a_registration_discharges_its_owner_slots_and_null_or_static_data() {
    if !clang_available() {
        return;
    }
    let rows = registration_rows(REGISTRATION_CALLERS);
    // The owner kept by its own instance and processor discharges; NULL and
    // a string literal retain nothing.
    for name in ["owner_slots_and_null_data", "literal_data"] {
        assert_eq!(
            rows[name].0,
            AnalysisStatus::Safe,
            "{name}: {:?}",
            rows[name]
        );
    }
    // Releasing the owner first ends the registration.
    assert_eq!(
        rows["data_outlives_owner"].0,
        AnalysisStatus::Safe,
        "{:?}",
        rows["data_outlives_owner"]
    );
}

#[test]
fn releasing_kept_data_while_registered_refuses_with_the_registration_trace() {
    if !clang_available() {
        return;
    }
    let rows = registration_rows(REGISTRATION_CALLERS);
    let name = "data_released_while_registered";
    assert_ne!(rows[name].0, AnalysisStatus::Safe, "{:?}", rows[name]);
    assert_ne!(rows[name].0, AnalysisStatus::Unsafe, "{:?}", rows[name]);
    assert!(
        has(&rows, name, "retention-released-while-held"),
        "{:?}",
        rows[name]
    );
    // Registration on one arm only: the retention is recorded at the call,
    // on both outcomes, so a release on the NULL arm still refuses.
    let arm = "released_on_the_failure_arm_only";
    assert_ne!(rows[arm].0, AnalysisStatus::Safe, "{:?}", rows[arm]);
    assert!(
        has(&rows, arm, "retention-released-while-held"),
        "{:?}",
        rows[arm]
    );
    // An owner the body does not track, and an owner still holding at exit.
    let caller = "caller_supplied_owner";
    assert!(
        has(&rows, caller, "retention-undecided"),
        "{:?}",
        rows[caller]
    );
    assert!(
        has(&rows, caller, "registration via InstanceRegistry")
            && has(&rows, caller, "config->outputs")
            && has(&rows, caller, "->data"),
        "{:?}",
        rows[caller]
    );
    assert_ne!(rows["owner_kept_past_exit"].0, AnalysisStatus::Safe);
}
