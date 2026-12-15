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

//! Card FQ-23 (follow-up K6-SWITCH-CONDITIONAL-TYPEDEF-BASE, gateway rule
//! 10za): a switch whose controlling expression holds a value `?:` every
//! older switch route refused is lowered as rule 10z lowers the declaration
//! of a fresh scalar temporary
//! (`docs/reports/fq-23-k6-switch-conditional-typedef-base/`).
//!
//! Each `sw_` case has its `tmp_` twin, the same function with the
//! controlling expression stored in a fresh `int t` first and the switch over
//! `t`: C evaluates the controlling expression once (C11 6.8.4.2p4), so the
//! two may differ only where the switch keeps a refusal its twin does not
//! (never the other way). The bodies are reductions of librdkafka's
//! `rd_kafka_event_name` (`rdkafka_event.c:39`) over the generic descriptor
//! contracts; they are not claims about any upstream body.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const CONTRACTS: &str = include_str!("fixtures/contracts/descriptor_generic.qv");

// `__SIZE_TYPE__` and `__PTRDIFF_TYPE__` keep the `usize` and `isize` contract
// positions readable on both LP64 Linux and LLP64 Windows
// (docs/development/windows-types.md).
const DECLARATIONS: &str = "\
int k_open(const char *path); int k_close(int fd); \
__PTRDIFF_TYPE__ k_read(int fd, char *buffer, __SIZE_TYPE__ size); \
void *k_alloc(__SIZE_TYPE__ size); void k_free(void *p); int ext(int); \
typedef struct ev_s { int rko_evtype; } ev_t; \
struct ev_plain { int rko_evtype; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_generic.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent switch-conditional test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// The status of `w` and its sorted, de-duplicated diagnostic keys.
fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

/// `rd_kafka_event_name`'s shape: `prefix` before the switch, then a switch
/// over `control` (directly, or through a fresh `int t` for the twin).
fn event_name(formals: &str, prefix: &str, control: &str, twin: bool) -> String {
    let (declare, over) = if twin {
        (format!("int t = {control}; "), "t".to_owned())
    } else {
        (String::new(), control.to_owned())
    };
    format!(
        "const char *w({formals}) {{ {prefix}{declare}switch ({over}) {{ \
           case 0x0: return \"(NONE)\"; case 0x1: return \"Dr\"; \
           default: return \"?ERROR?\"; }} }}"
    )
}

const SWITCH_REFUSAL: &str =
    "unsupported:unmodeled call, aggregate or indirect access in switch expression";

/// One case: (id, body, expected status, expected diagnostic keys).
type Case = (&'static str, String, &'static str, Vec<&'static str>);

/// A switch case and its temporary twin with their expectations.
fn pair(
    cases: &mut Vec<Case>,
    ids: [&'static str; 2],
    formals: &str,
    prefix: &str,
    control: &str,
    expected: [(&'static str, Vec<&'static str>); 2],
) {
    let [switch, twin] = expected;
    cases.push((
        ids[0],
        event_name(formals, prefix, control, false),
        switch.0,
        switch.1,
    ));
    cases.push((
        ids[1],
        event_name(formals, prefix, control, true),
        twin.0,
        twin.1,
    ));
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    let safe = || ("Safe", vec![]);
    // Positive controls: the switch decides as its temporary twin.
    pair(
        &mut cases,
        ["sw01_typedef_conditional", "tmp01_typedef_conditional"],
        "const ev_t *rkev",
        "",
        "rkev ? rkev->rko_evtype : 0x0",
        [safe(), safe()],
    );
    pair(
        &mut cases,
        [
            "sw02_typedef_omitted_middle",
            "tmp02_typedef_omitted_middle",
        ],
        "const ev_t *rkev",
        "",
        "rkev->rko_evtype ?: 3",
        [safe(), safe()],
    );
    pair(
        &mut cases,
        ["sw03_typedef_connective", "tmp03_typedef_connective"],
        "const ev_t *rkev",
        "",
        "rkev && rkev->rko_evtype",
        [safe(), safe()],
    );
    pair(
        &mut cases,
        [
            "sw04_typedef_nested_conditional",
            "tmp04_typedef_nested_conditional",
        ],
        "const ev_t *rkev, int c",
        "",
        "c ? (rkev ? rkev->rko_evtype : 1) : 0x0",
        [safe(), safe()],
    );
    // The `struct` spelling: an older switch route decides it, so rule 10za
    // is never asked; unchanged.
    pair(
        &mut cases,
        ["sw05_struct_conditional", "tmp05_struct_conditional"],
        "const struct ev_plain *rkev",
        "",
        "rkev ? rkev->rko_evtype : 0x0",
        [safe(), safe()],
    );
    // Negative controls. A released base is read on the selected edge: the
    // read of the released identity still refuses, as in the twin.
    pair(
        &mut cases,
        ["sw06_released_typedef_base", "tmp06_released_typedef_base"],
        "ev_t *rkev",
        "k_free(rkev); ",
        "rkev ? rkev->rko_evtype : 0x0",
        [
            ("Unknown", vec!["unknown_alias:rkev"]),
            ("Unknown", vec!["unknown_alias:rkev"]),
        ],
    );
    // An uncontracted call in an arm: the edge's older route refuses, so the
    // whole switch keeps its refusal.
    pair(
        &mut cases,
        ["sw07_uncontracted_call_arm", "tmp07_uncontracted_call_arm"],
        "const ev_t *rkev",
        "",
        "rkev ? ext(rkev->rko_evtype) : 0x0",
        [
            ("Unknown", vec![SWITCH_REFUSAL]),
            (
                "Unknown",
                vec!["unsupported:call to uncontracted function `ext`"],
            ),
        ],
    );
    // An acquisition in an arm: its result is never stored, so the edge's
    // statement refuses and the switch keeps its refusal (the twin, which
    // stores it, leaks).
    pair(
        &mut cases,
        ["sw08_acquiring_arm", "tmp08_acquiring_arm"],
        "const ev_t *rkev",
        "",
        "rkev ? k_open(\"x\") : 0x0",
        [("Unknown", vec![SWITCH_REFUSAL]), ("Unsafe", vec!["leak"])],
    );
    // A cast arm: rule 10za reads no typedef and crosses no cast; the edge's
    // older routes refuse the cast's pointee read, as in the twin.
    pair(
        &mut cases,
        ["sw09_cast_arm", "tmp09_cast_arm"],
        "const void *p",
        "",
        "p ? ((const ev_t *)p)->rko_evtype : 0x0",
        [
            ("Unknown", vec![SWITCH_REFUSAL]),
            (
                "Unknown",
                vec!["unsupported:indirect memory access is outside the resource projection"],
            ),
        ],
    );
    // A body with a fall-through and `break`s: the dispatch keeps every case
    // entry a successor.
    cases.push((
        "sw10_typedef_fallthrough_body",
        "int w(const ev_t *rkev) { int r = 0; switch (rkev ? rkev->rko_evtype : 0x0) { \
           case 0x0: r = 1; break; case 0x1: r = 2; default: r = 3; } return r; }"
            .to_owned(),
        "Safe",
        vec![],
    ));
    // A descriptor closed on one case only: the dispatch is not pruned by
    // value, so the leak on the `default` path is found.
    cases.push((
        "sw11_typedef_descriptor_closed_on_one_case",
        "int w(const ev_t *rkev) { int fd = k_open(\"x\"); if (fd < 0) return -1; \
           switch (rkev ? rkev->rko_evtype : 0x0) { \
           case 0x0: k_close(fd); return 0; default: return 1; } }"
            .to_owned(),
        "Unsafe",
        vec!["leak"],
    ));
    cases.push((
        "sw12_typedef_descriptor_closed_on_every_case",
        "int w(const ev_t *rkev) { int fd = k_open(\"x\"); if (fd < 0) return -1; \
           switch (rkev ? rkev->rko_evtype : 0x0) { \
           case 0x0: k_close(fd); return 0; default: k_close(fd); return 1; } }"
            .to_owned(),
        "Safe",
        vec![],
    ));
    // A connective whose right operand is a contracted call controlling a
    // switch (the desugaring's `SwitchShape` refusal arm): the condition CFG
    // evaluates the call only where C does, as in the twin.
    pair(
        &mut cases,
        [
            "sw13_connective_call_switch",
            "tmp13_connective_call_switch",
        ],
        "int c, int fd",
        "char buf[1]; ",
        "c && k_read(fd, buf, 1)",
        [safe(), safe()],
    );
    cases
}

#[test]
fn a_switch_conditional_decides_as_its_temporary() {
    if !clang_available() {
        return;
    }
    let mut differ = Vec::new();
    for (id, body, status, vector) in cases() {
        let (measured, keys) = outcome(&body);
        let keys = keys.iter().map(String::as_str).collect::<Vec<_>>();
        if (measured, keys.clone()) != (status, vector.clone()) {
            differ.push(format!(
                "{id}: {body}\n  measured {measured} {keys:?}, expected {status} {vector:?}"
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{} rows differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

/// The rule never admits a switch its twin refuses: for every pair, a `Safe`
/// switch has a `Safe` twin.
#[test]
fn a_safe_switch_has_a_safe_twin() {
    if !clang_available() {
        return;
    }
    let cases = cases();
    for (id, body, _, _) in &cases {
        let Some(twin_id) = id.strip_prefix("sw").map(|rest| format!("tmp{rest}")) else {
            continue;
        };
        let Some((_, twin, _, _)) = cases.iter().find(|(other, ..)| *other == twin_id) else {
            continue;
        };
        if outcome(body).0 == "Safe" {
            assert_eq!(outcome(twin).0, "Safe", "{id} is Safe but {twin_id} is not");
        }
    }
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("descriptor_generic.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("switch_conditional");
    for (id, body, _, _) in cases() {
        let full_source = format!("{DECLARATIONS}\n{body}");
        let (verdict, diagnostics) = outcome(&body);
        session.record(
            id,
            "w",
            "descriptor_generic",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), 23);
    session.verify_or_emit(include_str!("locks/switch_conditional.verdicts.lock"));
}
