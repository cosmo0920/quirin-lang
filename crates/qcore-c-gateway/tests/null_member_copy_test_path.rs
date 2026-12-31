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

//! End-to-end regression tests for conformance card `NULL-MEMBER-COPY-TEST-PATH`
//! (FQ-79), mirroring Fluent Bit's `flb_input_pre_run_all` and `flb_input_exit_all`
//! loop pattern (`for (...) { p = ins->p; if (!p) continue; scope_call(ins); }`).
//!
//! Fixture types avoid plain `long`/`unsigned long` and hosted headers so that
//! the translation units read identically on Linux (LP64) and Windows (LLP64).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, NullUnitReport, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_schemas::contract::ResourceContracts;

const DECLARATIONS: &str = "\
struct flb_input_plugin { int flags; int kind; };
struct flb_input_instance { struct flb_input_plugin *p; int active; };
struct flb_config { struct flb_input_instance **inputs; int input_count; };
void flb_input_log(struct flb_input_instance *ins);
struct flb_input_plugin *flb_plugin_fallback(void);
";

const SCOPE_ONLY: &str = "module contract;
extern fn flb_input_instance_pre_run(ins: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    requires nonnull_member(flb_input_instance, p, ins) where quant #scope [[scope]];
};
extern fn flb_input_instance_exit(ins: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    requires nonnull_member(flb_input_instance, p, ins) where quant #scope [[scope]];
};
";

const STABLE_AND_SCOPE: &str = "module contract;
extern fn flb_input_log(ins: ptr<mut, u8>) -> unit
contract {
    requires bounds_contract_v1;
    requires nonnull_member(flb_input_instance, p) where quant #scope [[stable]];
};
extern fn flb_input_instance_pre_run(ins: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    requires nonnull_member(flb_input_instance, p, ins) where quant #scope [[scope]];
};
extern fn flb_input_instance_exit(ins: ptr<mut, u8>, config: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    requires nonnull_member(flb_input_instance, p, ins) where quant #scope [[scope]];
};
";

const CALLEES: &str = "\
int flb_input_instance_pre_run(struct flb_input_instance *ins, struct flb_config *config) {
    if (!ins || !config) return -1;
    return ins->p->flags;
}
int flb_input_instance_exit(struct flb_input_instance *ins, struct flb_config *config) {
    if (!ins || !config) return -1;
    return ins->p->kind;
}
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent regression: {reason}");
            false
        }
    }
}

fn bounds(text: &str) -> BoundsContracts {
    load_bounds_contract_sources(&BTreeMap::from([(
        "fb_input.qv".to_owned(),
        text.to_owned(),
    )]))
    .expect("fixture bounds contracts load")
}

fn report(source: &str, functions: &[&str], clauses: &str) -> NullUnitReport {
    let text = format!("{DECLARATIONS}\n{CALLEES}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = functions
        .iter()
        .map(|f| (*f).to_owned())
        .collect::<Vec<_>>();
    let report = analyze_null_c11(
        &unit,
        &functions,
        &ResourceContracts::default(),
        &bounds(clauses),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"));
    for function in &functions {
        let row = row(&report, function);
        verdict_lock::record_running_case(
            &format!("// function: {function}\n{text}"),
            row.verdict,
            row.checks
                .iter()
                .map(|check| check.outcome.to_string())
                .collect(),
        );
    }
    report
}

fn row<'a>(unit: &'a NullUnitReport, name: &str) -> &'a NullFunctionRow {
    unit.row(name).expect("expected function row")
}

fn scope_check<'a>(
    unit: &'a NullUnitReport,
    function: &str,
    callee: &str,
) -> (&'a str, Vec<String>) {
    let row = row(unit, function);
    let prefix = format!("ins->p at `{callee}`");
    let check = row
        .checks
        .iter()
        .find(|c| c.kind == "call-precondition" && c.subject.starts_with(&prefix))
        .unwrap_or_else(|| panic!("expected scope check `{prefix}` in {function}: {row:#?}"));
    (check.outcome, check.proofs.clone())
}

#[test]
fn fluent_bit_loop_tested_copy_discharges_scope_entry_without_stable() {
    if !clang_available() {
        return;
    }
    let source = "\
int flb_input_pre_run_all(struct flb_config *config) {
    int ret = 0;
    if (!config || !config->inputs) return 0;
    for (int i = 0; i < config->input_count; i++) {
        struct flb_input_instance *ins = config->inputs[i];
        struct flb_input_plugin *p;
        if (!ins) continue;
        p = ins->p;
        if (!p) continue;
        ret += flb_input_instance_pre_run(ins, config);
    }
    return ret;
}
int flb_input_exit_all(struct flb_config *config) {
    int ret = 0;
    if (!config || !config->inputs) return 0;
    for (int i = 0; i < config->input_count; i++) {
        struct flb_input_instance *ins = config->inputs[i];
        struct flb_input_plugin *p;
        if (!ins) continue;
        p = ins->p;
        if (!p) continue;
        ret += flb_input_instance_exit(ins, config);
    }
    return ret;
}";
    let unit = report(
        source,
        &[
            "flb_input_instance_pre_run",
            "flb_input_instance_exit",
            "flb_input_pre_run_all",
            "flb_input_exit_all",
        ],
        SCOPE_ONLY,
    );

    for (caller, callee) in [
        ("flb_input_pre_run_all", "flb_input_instance_pre_run"),
        ("flb_input_exit_all", "flb_input_instance_exit"),
    ] {
        let (outcome, proofs) = scope_check(&unit, caller, callee);
        assert_eq!(outcome, "proved", "{caller}: {proofs:?}");
        assert!(
            !proofs.iter().any(|p| p.contains("stable:")),
            "{caller} should not depend on stable without an intervening call: {proofs:?}"
        );
        assert!(
            !row(&unit, caller)
                .contract_dependencies
                .iter()
                .any(|d| d.starts_with("stable:")),
            "{caller}: {:#?}",
            row(&unit, caller)
        );
    }
}

#[test]
fn fluent_bit_loop_tested_copy_with_stable_member_survives_intervening_call() {
    if !clang_available() {
        return;
    }
    let source = "\
int flb_input_pre_run_all_call_before_test(struct flb_config *config) {
    int ret = 0;
    if (!config || !config->inputs) return 0;
    for (int i = 0; i < config->input_count; i++) {
        struct flb_input_instance *ins = config->inputs[i];
        struct flb_input_plugin *p;
        if (!ins) continue;
        p = ins->p;
        flb_input_log(ins);
        if (!p) continue;
        ret += flb_input_instance_pre_run(ins, config);
    }
    return ret;
}
int flb_input_exit_all_call_after_test(struct flb_config *config) {
    int ret = 0;
    if (!config || !config->inputs) return 0;
    for (int i = 0; i < config->input_count; i++) {
        struct flb_input_instance *ins = config->inputs[i];
        struct flb_input_plugin *p;
        if (!ins) continue;
        p = ins->p;
        if (!p) continue;
        flb_input_log(ins);
        ret += flb_input_instance_exit(ins, config);
    }
    return ret;
}";
    let unit = report(
        source,
        &[
            "flb_input_instance_pre_run",
            "flb_input_instance_exit",
            "flb_input_pre_run_all_call_before_test",
            "flb_input_exit_all_call_after_test",
        ],
        STABLE_AND_SCOPE,
    );

    for (caller, callee) in [
        (
            "flb_input_pre_run_all_call_before_test",
            "flb_input_instance_pre_run",
        ),
        (
            "flb_input_exit_all_call_after_test",
            "flb_input_instance_exit",
        ),
    ] {
        let (outcome, proofs) = scope_check(&unit, caller, callee);
        assert_eq!(outcome, "proved", "{caller}: {proofs:?}");
        assert!(
            proofs.contains(&"result:stable:flb_input_instance.p".to_owned()),
            "{caller}: {proofs:?}"
        );
        assert!(
            row(&unit, caller)
                .contract_dependencies
                .contains(&"stable:flb_input_instance.p".to_owned()),
            "{caller}: {:#?}",
            row(&unit, caller)
        );
    }
}

#[test]
fn fluent_bit_loop_negative_controls_fail_closed() {
    if !clang_available() {
        return;
    }
    let source = "\
int untested_copy(struct flb_config *config) {
    int ret = 0;
    if (!config || !config->inputs) return 0;
    for (int i = 0; i < config->input_count; i++) {
        struct flb_input_instance *ins = config->inputs[i];
        struct flb_input_plugin *p;
        if (!ins) continue;
        p = ins->p;
        (void)p;
        ret += flb_input_instance_pre_run(ins, config);
    }
    return ret;
}
int overwritten_copy_before_test(struct flb_config *config) {
    int ret = 0;
    if (!config || !config->inputs) return 0;
    for (int i = 0; i < config->input_count; i++) {
        struct flb_input_instance *ins = config->inputs[i];
        struct flb_input_plugin *p;
        if (!ins) continue;
        p = ins->p;
        p = flb_plugin_fallback();
        if (!p) continue;
        ret += flb_input_instance_pre_run(ins, config);
    }
    return ret;
}
int intervening_call_without_stable(struct flb_config *config) {
    int ret = 0;
    if (!config || !config->inputs) return 0;
    for (int i = 0; i < config->input_count; i++) {
        struct flb_input_instance *ins = config->inputs[i];
        struct flb_input_plugin *p;
        if (!ins) continue;
        p = ins->p;
        flb_input_log(ins);
        if (!p) continue;
        ret += flb_input_instance_pre_run(ins, config);
    }
    return ret;
}
int loop_reassigns_member(struct flb_config *config, struct flb_input_plugin *other) {
    int ret = 0;
    if (!config || !config->inputs) return 0;
    for (int i = 0; i < config->input_count; i++) {
        struct flb_input_instance *ins = config->inputs[i];
        struct flb_input_plugin *p;
        if (!ins) continue;
        p = ins->p;
        ins->p = other;
        if (!p) continue;
        ret += flb_input_instance_exit(ins, config);
    }
    return ret;
}";
    let unit = report(
        source,
        &[
            "flb_input_instance_pre_run",
            "flb_input_instance_exit",
            "untested_copy",
            "overwritten_copy_before_test",
            "intervening_call_without_stable",
            "loop_reassigns_member",
        ],
        SCOPE_ONLY,
    );

    for (caller, callee) in [
        ("untested_copy", "flb_input_instance_pre_run"),
        ("overwritten_copy_before_test", "flb_input_instance_pre_run"),
        (
            "intervening_call_without_stable",
            "flb_input_instance_pre_run",
        ),
        ("loop_reassigns_member", "flb_input_instance_exit"),
    ] {
        let (outcome, proofs) = scope_check(&unit, caller, callee);
        assert_eq!(outcome, "candidate", "{caller}: {proofs:?}");
        assert_eq!(
            row(&unit, caller).verdict,
            "Unknown",
            "{caller}: {:#?}",
            row(&unit, caller)
        );
    }

    // Even when `ins->p` is declared stable, reassigning `ins->p` in the loop
    // body invalidates the copy link and must remain fail-closed.
    let unit_stable = report(
        source,
        &["flb_input_instance_exit", "loop_reassigns_member"],
        STABLE_AND_SCOPE,
    );
    let (outcome, proofs) = scope_check(
        &unit_stable,
        "loop_reassigns_member",
        "flb_input_instance_exit",
    );
    assert_eq!(outcome, "candidate", "stable reassign: {proofs:?}");
    assert_eq!(
        row(&unit_stable, "loop_reassigns_member").verdict,
        "Unknown"
    );
}

/// Every case above, replayed and pinned by
/// `locks/null_member_copy_test_path.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_member_copy_test_path",
        "per-case",
        "null_member_copy_test_path",
        &verdict_lock::canonical_contracts_sha256(&[
            ("scope_only.qv", SCOPE_ONLY),
            ("stable_and_scope.qv", STABLE_AND_SCOPE),
        ]),
        &[
            (
                "fluent_bit_loop_tested_copy_discharges_scope_entry_without_stable",
                fluent_bit_loop_tested_copy_discharges_scope_entry_without_stable as fn(),
            ),
            (
                "fluent_bit_loop_tested_copy_with_stable_member_survives_intervening_call",
                fluent_bit_loop_tested_copy_with_stable_member_survives_intervening_call as fn(),
            ),
            (
                "fluent_bit_loop_negative_controls_fail_closed",
                fluent_bit_loop_negative_controls_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_member_copy_test_path.verdicts.lock"
    ));
}
