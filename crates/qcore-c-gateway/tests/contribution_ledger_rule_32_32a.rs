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

//! Card **CONTRIBUTION-LEDGER-RULE-32-32A**: verify fail-closed switch-off
//! enforcement for non-switchable hold `32a` and switch-off contribution
//! monotonicity for switchable gateway rules via `QCORE_GATEWAY_RULES_OFF`.
//!
//! - Rule `32a` (`rule-32a-caller-frame-hold`) is registered as a
//!   non-switchable `Hold` (`Off::NotSwitchable`, `Position::TokenHold`):
//!   `RulesOff::parse` refuses any list naming `32a` (alone or beside
//!   switchable rules), `RulesOff::all` excludes `32a`, and attempting to set
//!   `QCORE_GATEWAY_RULES_OFF=32a` (or `35,32a`) in a child process leaves
//!   the caller-frame hold active while failing closed on all switchable rules.
//! - Switching off a switchable rule (`35`, `10s,12f`) in a child process is
//!   monotone: admitted rows move `Safe -> Unknown` (measuring the rule's
//!   contribution ledger), `Unknown` rows never become `Safe`, and the `32a`
//!   caller-frame hold remains intact.
//! - All C fixtures and `.qv` contracts are LLP64-safe (`__SIZE_TYPE__` / `int`,
//!   `-> unit`, `ptr<mut, u8>`).

use std::collections::BTreeMap;
use std::process::Command;

use qcore_c_gateway::gateway_rules;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    analyze_legacy_c_translation_unit, analyze_unrestricted_c11, caller_frame_hold,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_gateway_rule_api::traits::RulePackage;
use qcore_gateway_rule_api::{Answer, Off, Position, RulesOff, SwitchError, check_registry};
use rule_32a_caller_frame_hold::{CallerFrameHold, SELF_RELIANCE, hold};

const CHILD: &str = "CONTRIBUTION_LEDGER_RULE_32_32A_CHILD";

const LOG_CALLER_FRAME_DECLARATIONS: &str = include_str!(
    "../../../providers/qcore-provider-librdkafka/contracts/librdkafka/log_caller_frame.qv"
);

// LLP64-safe synthetic logger frame fixture (uses only `int` and pointers).
const LOGGER_FRAME_SOURCE: &str = r#"
typedef struct rd_kafka_conf_s { int log_level; int log_queue; } rd_kafka_conf_t;
typedef struct rd_kafka_s { void *rk_logq; } rd_kafka_t;
void rd_kafka_q_enq_fixture(void *q, const char *buf);

static void rd_kafka_log_buf(const rd_kafka_conf_t *conf, const rd_kafka_t *rk, int level,
                             int ctx, const char *fac, const char *buf)
{
    if (level > conf->log_level) {
        return;
    }
    rd_kafka_q_enq_fixture(rk->rk_logq, buf);
}

void rd_kafka_log0(const rd_kafka_conf_t *conf, const rd_kafka_t *rk, const char *extra,
                   int level, int ctx, const char *fac, const char *fmt, ...)
{
    if (level > conf->log_level) {
        return;
    }
    rd_kafka_log_buf(conf, rk, level, ctx, fac, fmt);
}

void outside_caller(const rd_kafka_conf_t *conf, const rd_kafka_t *rk)
{
    rd_kafka_log0(conf, rk, 0, 7, 0, "FAC", "plain");
}
"#;

// LLP64-safe contract using `ptr<mut, u8>`, `usize`, and `-> unit`.
const SWITCHABLE_CONTRACTS: &str = r#"module contract;

extern fn buf_touch(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe C prelude using `__SIZE_TYPE__` and `int`.
const SWITCHABLE_PRELUDE: &str = r#"
typedef __SIZE_TYPE__ cl_size_t;
void buf_touch(void *p, cl_size_t n);
void unmodeled_sink(void *p, cl_size_t n);
struct cl_rec { unsigned tag; unsigned words[4]; cl_size_t len; };
"#;

/// Rule 35 arm 1 (literal read in branch condition): Safe with 35 on, Unknown with 35 off.
const RULE35_LITERAL_BODY: &str = r#"
void f(int flag) {
    if (!*"lit") return;
    if (flag) return;
}
"#;

/// Rule 35 arm 2 (scalar array member decay at borrowed actual): Safe with 35 on, Unknown with 35 off.
const RULE35_DECAY_BODY: &str = r#"
void f(struct cl_rec *r) {
    buf_touch(r->words, r->len);
}
"#;

/// Unmodeled callee: Unknown with all rules on; must NEVER become Safe when any rule is off.
const UNMODELED_UNKNOWN_BODY: &str = r#"
void f(struct cl_rec *r) {
    unmodeled_sink(r->words, r->len);
}
"#;

const INDIRECT_LEAF: &str = "indirect memory access is outside the resource projection";
const BRANCH_LEAF: &str = "unmodeled call, aggregate or indirect access in branch condition";

fn logger_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "log_caller_frame.qv".to_owned(),
        LOG_CALLER_FRAME_DECLARATIONS.to_owned(),
    )]))
    .expect("production caller-frame declarations load")
}

fn switchable_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "cl_switch.qv".to_owned(),
        SWITCHABLE_CONTRACTS.to_owned(),
    )]))
    .expect("switchable test contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CONTRIBUTION-LEDGER-RULE-32-32A test: {reason}");
            false
        }
    }
}

fn analyze_logger(entry: &str) -> LegacyProgramSummary {
    analyze_legacy_c_translation_unit(LOGGER_FRAME_SOURCE, entry, &logger_contracts())
        .expect("logger fixture analyses")
}

fn function<'a>(summary: &'a LegacyProgramSummary, name: &str) -> &'a LegacyFunctionSummary {
    summary
        .functions
        .get(name)
        .unwrap_or_else(|| panic!("missing function `{name}`"))
}

fn is_held(summary: &LegacyFunctionSummary, callee: &str) -> bool {
    summary.diagnostics.iter().any(|diagnostic| {
        let description = match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description }
            | LegacyDiagnosticKind::CountedUser { description } => description.as_str(),
            _ => return false,
        };
        caller_frame_hold::held_call(description) == Some(callee)
    })
}

/// Returns `Ok(())` for `Safe`, `Err(leaves)` for non-Safe (`Unknown` / `Unsafe`).
fn analyze_switchable(body: &str) -> Result<(), Vec<String>> {
    let source = format!("{SWITCHABLE_PRELUDE}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "f",
        &switchable_contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(_) => Ok(()),
        UnrestrictedLegacyResult::Unsafe(_) => Err(vec!["Unsafe".into()]),
        UnrestrictedLegacyResult::Unknown { partial, .. } => Err(partial
            .and_then(|summary| summary.functions.get("f").cloned())
            .map(|fn_summary| {
                fn_summary
                    .diagnostics
                    .iter()
                    .map(|diagnostic| match &diagnostic.kind {
                        LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                        other => format!("{other:?}"),
                    })
                    .collect()
            })
            .unwrap_or_default()),
    }
}

fn run_child(test: &str, list: &str) {
    let status = Command::new(std::env::current_exe().expect("the test binary"))
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, test)
        .env(gateway_rules::RULES_OFF_VARIABLE, list)
        .status()
        .expect("child test process executes");
    assert!(status.success(), "{test} with {list:?}: {status}");
}

fn is_child(test: &str) -> bool {
    std::env::var(CHILD).is_ok_and(|named| named == test)
}

#[test]
fn rule_32a_is_registered_non_switchable_hold_and_decision_vectors_match() {
    if std::env::var_os(CHILD).is_some() {
        return;
    }
    assert_eq!(check_registry(gateway_rules::REGISTRY), Ok(()));
    let entry = gateway_rules::REGISTRY
        .iter()
        .find(|entry| entry.id == "32a")
        .expect("rule 32a is registered");
    assert_eq!(entry.crate_name, "rule-32a-caller-frame-hold");
    assert_eq!(entry.off, Off::NotSwitchable);
    assert_eq!(CallerFrameHold.id(), "32a");
    assert_eq!(entry.reason_keys, [SELF_RELIANCE]);
    assert_eq!(
        entry
            .placements
            .iter()
            .map(|placement| (
                placement.position,
                placement.position.is_hold(),
                placement.arm,
                placement.route
            ))
            .collect::<Vec<_>>(),
        [(
            Position::TokenHold,
            true,
            Some("caller-frame-hold"),
            "hold::decide"
        )]
    );

    // Verify all 8 truth-table rows of `rule_32a_caller_frame_hold::hold::DECISION_VECTORS`.
    let frames: &[&[&str]] = &[&["member_a", "member_b"]];
    for &(caller_member, callee_member, in_force, expected_held) in hold::DECISION_VECTORS {
        let caller = if caller_member { "member_a" } else { "outside" };
        let callee = if callee_member { "member_b" } else { "other" };
        let answer = hold::decide(frames, caller, callee, in_force);
        let actual_held = matches!(answer, Answer::Admit(_));
        assert_eq!(
            actual_held, expected_held,
            "vector ({caller_member}, {callee_member}, {in_force})"
        );
    }
}

#[test]
fn rules_off_parse_refuses_hold_32a_and_all_preserves_hold_32a() {
    if std::env::var_os(CHILD).is_some() {
        return;
    }
    for list in ["32a", " 32a ", "35,32a", "32a,10s", "33,34,32a,35"] {
        assert_eq!(
            RulesOff::parse(list, gateway_rules::REGISTRY),
            Err(SwitchError::NotSwitchable(vec!["32a".into()])),
            "list `{list}` must be refused as non-switchable"
        );
    }

    // Rule `32` is not registered as a switchable rule yet; naming it must be
    // refused as unknown, never silently ignored.
    assert_eq!(
        RulesOff::parse("32", gateway_rules::REGISTRY),
        Err(SwitchError::Unknown(vec!["32".into()]))
    );

    // `RulesOff::all` switches off every switchable rule while preserving hold `32a`.
    let all_off = RulesOff::all(gateway_rules::REGISTRY);
    assert!(!all_off.is_off("32a"), "hold 32a must never be in RulesOff::all");
    for switchable in ["35", "33", "34", "36", "37", "38", "10s"] {
        assert!(
            all_off.is_off(switchable),
            "switchable rule `{switchable}` must be in RulesOff::all"
        );
    }
}

#[test]
fn baseline_nothing_off_measures_32a_hold_and_switchable_rule_35() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    assert_eq!(gateway_rules::check().map(RulesOff::is_empty), Ok(true));
    assert!(gateway_rules::effective_off().is_empty());

    // In-frame member call is held `Unknown` by rule 32a.
    let member_summary = analyze_logger("rd_kafka_log0");
    let log0 = function(&member_summary, "rd_kafka_log0");
    assert_eq!(log0.status, AnalysisStatus::Unknown, "{log0:#?}");
    assert!(is_held(log0, "rd_kafka_log_buf"));

    // Outside caller reads rule 32's caller-frame declaration and is `Safe`.
    let outside_summary = analyze_logger("outside_caller");
    let outside = function(&outside_summary, "outside_caller");
    assert_eq!(outside.status, AnalysisStatus::Safe, "{outside:#?}");
    assert!(!is_held(outside, "rd_kafka_log0"));

    // Switchable rule 35 admits both LLP64-safe fixtures; unmodeled stays `Unknown`.
    assert_eq!(analyze_switchable(RULE35_LITERAL_BODY), Ok(()));
    assert_eq!(analyze_switchable(RULE35_DECAY_BODY), Ok(()));
    assert!(
        analyze_switchable(UNMODELED_UNKNOWN_BODY).is_err(),
        "unmodeled callee must stay Unknown"
    );
}

#[test]
fn child_process_refusing_hold_32a_preserves_hold_and_fails_closed() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    run_child("child_hold_32a_refused", "32a");
    run_child("child_hold_32a_refused", "35,32a");
}

#[test]
fn child_hold_32a_refused() {
    if !is_child("child_hold_32a_refused") {
        return;
    }
    assert_eq!(
        gateway_rules::check(),
        Err(&SwitchError::NotSwitchable(vec!["32a".into()]))
    );
    let effective = gateway_rules::effective_off();
    assert!(
        !effective.contains("32a"),
        "refused list fallback must never switch off hold 32a: {effective:?}"
    );
    assert!(
        effective.contains("35") && effective.contains("10s"),
        "refused list fallback must switch off switchable rules: {effective:?}"
    );

    // Hold 32a stays active: in-frame member row remains Unknown and held.
    let member_summary = analyze_logger("rd_kafka_log0");
    let log0 = function(&member_summary, "rd_kafka_log0");
    assert_eq!(log0.status, AnalysisStatus::Unknown, "{log0:#?}");
    assert!(is_held(log0, "rd_kafka_log_buf"));

    // Fail-closed fallback: every switchable-rule fixture and unmodeled fixture is non-Safe.
    assert!(analyze_switchable(RULE35_LITERAL_BODY).is_err());
    assert!(analyze_switchable(RULE35_DECAY_BODY).is_err());
    assert!(analyze_switchable(UNMODELED_UNKNOWN_BODY).is_err());
}

#[test]
fn child_process_switching_off_rule_35_is_monotone_and_preserves_32a_hold() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    run_child("child_rule_35_off_monotonicity", "35");
}

#[test]
fn child_rule_35_off_monotonicity() {
    if !is_child("child_rule_35_off_monotonicity") {
        return;
    }
    let off = gateway_rules::check().expect("rule 35 is switchable");
    assert_eq!(off.ids().iter().collect::<Vec<_>>(), ["35"]);
    assert_eq!(
        gateway_rules::effective_off().into_iter().collect::<Vec<_>>(),
        ["35"]
    );

    // Rule 35's contribution ledger: both admitted rows move Safe -> Unknown.
    let lit_leaves = analyze_switchable(RULE35_LITERAL_BODY)
        .expect_err("literal-read must be refused with rule 35 off");
    assert!(
        lit_leaves.iter().any(|leaf| leaf == BRANCH_LEAF),
        "{lit_leaves:?}"
    );
    let decay_leaves = analyze_switchable(RULE35_DECAY_BODY)
        .expect_err("array-member-decay must be refused with rule 35 off");
    assert!(
        decay_leaves.iter().any(|leaf| leaf == INDIRECT_LEAF),
        "{decay_leaves:?}"
    );

    // Monotonicity: Unknown never turns into Safe when switching off rule 35.
    assert!(
        analyze_switchable(UNMODELED_UNKNOWN_BODY).is_err(),
        "Unknown must never flip to Safe under QCORE_GATEWAY_RULES_OFF=35"
    );

    // Hold 32a stays intact; outside caller still reads rule 32 declaration.
    let member_summary = analyze_logger("rd_kafka_log0");
    let log0 = function(&member_summary, "rd_kafka_log0");
    assert_eq!(log0.status, AnalysisStatus::Unknown, "{log0:#?}");
    assert!(is_held(log0, "rd_kafka_log_buf"));

    let outside_summary = analyze_logger("outside_caller");
    let outside = function(&outside_summary, "outside_caller");
    assert_eq!(outside.status, AnalysisStatus::Safe, "{outside:#?}");
}

#[test]
fn child_process_switching_off_unrelated_rules_preserves_rule_35_and_32a_hold() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    run_child("child_unrelated_rules_off", "10s,12f");
}

#[test]
fn child_unrelated_rules_off() {
    if !is_child("child_unrelated_rules_off") {
        return;
    }
    assert_eq!(
        gateway_rules::effective_off().into_iter().collect::<Vec<_>>(),
        ["10s", "12f"]
    );
    assert_eq!(analyze_switchable(RULE35_LITERAL_BODY), Ok(()));
    assert_eq!(analyze_switchable(RULE35_DECAY_BODY), Ok(()));
    assert!(analyze_switchable(UNMODELED_UNKNOWN_BODY).is_err());

    let member_summary = analyze_logger("rd_kafka_log0");
    let log0 = function(&member_summary, "rd_kafka_log0");
    assert_eq!(log0.status, AnalysisStatus::Unknown, "{log0:#?}");
    assert!(is_held(log0, "rd_kafka_log_buf"));
}
