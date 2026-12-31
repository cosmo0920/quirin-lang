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

//! Card W45-REVISION-PIN-ROUTES: direct gateway calls (`analyze_unrestricted_c11`
//! and `analyze_legacy_c_translation_unit`) must hold any unevaluated pinned
//! contract fail-closed (`Unknown`, never `Safe`, `Unsafe`, or `Pending`), while
//! flexible contracts and pins explicitly evaluated by `apply_pins` continue to
//! apply.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::pin_hold::{held_call, unevaluated_pin_hold_description};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    analyze_legacy_c_translation_unit, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::{check_source_assumptions, load_resource_contract_sources};

const PRELUDE: &str = "void *k_open(void);\nvoid k_close(void *h, int n);\n";
const BALANCED: &str = "void w(void) { void *h; h = k_open(); if (!h) { return; } k_close(h, 0); }";
const TWICE: &str =
    "void w(void) { void *h; h = k_open(); if (!h) { return; } k_close(h, 0); k_close(h, 0); }";

const PINNED_CLOSE: &str = "module contract;

extern fn k_open() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_return_owned(nullable);
};

extern fn k_close(h: ptr<mut, u8>, n: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(pinned);
    ensures normal resource_released(h, nonnull);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

const CLAUSE_PINNED_CLOSE: &str = "module contract;

extern fn k_open() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_return_owned(nullable);
};

extern fn k_close(h: ptr<mut, u8>, n: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_revision(resource_released(h, nonnull), pinned);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

const FLEXIBLE_ALL: &str = "module contract;

extern fn k_open() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_return_owned(nullable);
};

extern fn k_close(h: ptr<mut, u8>, n: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_released(h, nonnull);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

fn load(text: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([("k.qcore".to_owned(), text.to_owned())]))
        .expect("fixture module loads")
}

fn function<'a>(summary: &'a LegacyProgramSummary, name: &str) -> &'a LegacyFunctionSummary {
    summary
        .functions
        .get(name)
        .expect("entry function is analysed")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent revision-pin-routes gateway test: {reason}");
            false
        }
    }
}

#[test]
fn unevaluated_pinned_contract_is_held_unknown_on_legacy_gateway() {
    for (label, text) in [
        ("contract-level pinned", PINNED_CLOSE),
        ("clause-level pinned", CLAUSE_PINNED_CLOSE),
    ] {
        let contracts = load(text);
        assert!(contracts.is_unevaluated_pin("k_close"), "{label}");
        assert!(!contracts.is_unevaluated_pin("k_open"), "{label}");

        for body in [BALANCED, TWICE] {
            let summary =
                analyze_legacy_c_translation_unit(&format!("{PRELUDE}{body}"), "w", &contracts)
                    .expect("fixture tokenizes");
            let w = function(&summary, "w");
            assert_eq!(w.status, AnalysisStatus::Unknown, "{label}: {body}");
            let expected = unevaluated_pin_hold_description("k_close");
            assert!(
                w.diagnostics.iter().any(|d| matches!(
                    &d.kind,
                    LegacyDiagnosticKind::Unsupported { description } if *description == expected
                )),
                "{label}: expected unevaluated-pin diagnostic, got {:?}",
                w.diagnostics
            );
            // Must NOT be classified as a human-resolvable `contract-pin-mismatch` (`Pending`).
            assert!(
                w.diagnostics.iter().all(|d| match &d.kind {
                    LegacyDiagnosticKind::Unsupported { description } =>
                        held_call(description).is_none(),
                    _ => true,
                }),
                "{label}: unevaluated pin must not be a Pending held_call"
            );
        }
    }
}

#[test]
fn flexible_and_evaluated_pinned_contracts_apply_on_legacy_gateway() {
    let flexible = load(FLEXIBLE_ALL);
    assert!(!flexible.is_unevaluated_pin("k_close"));
    let summary =
        analyze_legacy_c_translation_unit(&format!("{PRELUDE}{BALANCED}"), "w", &flexible)
            .expect("fixture tokenizes");
    assert_eq!(function(&summary, "w").status, AnalysisStatus::Safe);

    let mut evaluated = load(PINNED_CLOSE);
    evaluated.mark_pin_evaluated("k_close");
    assert!(!evaluated.is_unevaluated_pin("k_close"));
    check_source_assumptions(&evaluated).expect("evaluated pin passes source-assumption check");

    let summary =
        analyze_legacy_c_translation_unit(&format!("{PRELUDE}{BALANCED}"), "w", &evaluated)
            .expect("fixture tokenizes");
    assert_eq!(function(&summary, "w").status, AnalysisStatus::Safe);
}

#[test]
fn analyze_unrestricted_c11_refuses_unevaluated_pin_and_accepts_evaluated_pin() {
    if !clang_available() {
        return;
    }
    let source = format!("{PRELUDE}{BALANCED}");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };

    // Unevaluated pinned contract -> Unknown (never Safe, never Pending).
    let unevaluated = load(PINNED_CLOSE);
    let result = analyze_unrestricted_c11(&unit, "w", &unevaluated).expect("Clang analyses");
    match result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => {
            let w = function(&summary, "w");
            assert_eq!(w.status, AnalysisStatus::Unknown);
            let expected = unevaluated_pin_hold_description("k_close");
            assert!(w.diagnostics.iter().any(|d| matches!(
                &d.kind,
                LegacyDiagnosticKind::Unsupported { description } if *description == expected
            )));
        }
        UnrestrictedLegacyResult::Safe(_) => {
            panic!(
                "unevaluated pinned contract must NEVER produce Safe on analyze_unrestricted_c11"
            );
        }
        other => panic!("expected Unresolved with partial summary, got {other:?}"),
    }

    // Evaluated pinned contract -> Safe, and certificate replays cleanly.
    let mut evaluated = load(PINNED_CLOSE);
    evaluated.mark_pin_evaluated("k_close");
    let result = analyze_unrestricted_c11(&unit, "w", &evaluated).expect("Clang analyses");
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("certificate with evaluated pin replays cleanly");
        }
        other => panic!("expected Safe for evaluated pinned contract, got {other:?}"),
    }
}
