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

//! Card `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`: a loop header's body/back edge is
//! retained when its condition variable is not proved loop-invariant across the
//! loop body, end to end through the real gateway.
//!
//! Card `SCALAR-ROUTE-EXIT-EDGE` (wave 37) restricted the EXIT direction of
//! `refine_pointer_null`'s `Infeasible` arm and deliberately left the sibling
//! BODY/BACK edge untouched. A positively spelled loop header (`while (flag)`
//! with a known-null binding, `while (!p)` with a known-non-null one) could
//! still drop its body edge from a modelled value even when the condition
//! variable is `volatile`, address-taken, static, mutated in the loop body, or
//! exposed to an unmodeled/spared statement in the loop body.
//!
//! The rule is fail-closed: a loop header's body/back edge is only pruned when
//! the tested variable is proved loop-invariant across the loop body. Ordinary
//! `if` branches keep their path sensitivity unchanged, and the proved-invariant
//! `do { q_free(p); } while (flag);` boundary pinned by `scalar_route_exit_edge`
//! is preserved. The theorems are `QCore.ScalarRouteBackEdge`.
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const RETAINED_BODY: &str = "loop body edge retained: a modeled value cannot remove it";

// LLP64-safe declarations: only `void *`, `void`, and `int` (no plain `long`).
const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *); \
int z_unknown(int n); void z_void(void);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &[(
            "q_base.qcore".to_owned(),
            include_str!("fixtures/contracts/q_base.qv").to_owned(),
        )]
        .into_iter()
        .collect(),
    )
    .unwrap()
}

struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn leaks(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
            .count()
    }

    fn double_releases(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. }))
            .count()
    }

    fn retained_body_edges(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| {
                matches!(kind, LegacyDiagnosticKind::Unsupported { description }
                    if description == RETAINED_BODY)
            })
            .count()
    }
}

fn run(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary.clone(),
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.expect("these fixtures always project partially")
        }
    };
    let function = summary
        .functions
        .get("subject")
        .expect("the entry is projected");
    Run {
        status: function.status,
        diagnostics: function
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

// ---------------------------------------------------------------------------
// 1. Volatile loop-header body retention
// ---------------------------------------------------------------------------

/// A `volatile` flag in a positively spelled loop header may become non-zero
/// asynchronously (C11 §5.1.2.3), so the loop body is reachable and a double
/// release or leak inside it must never be swallowed as `Safe`.
#[test]
fn volatile_loop_header_retains_body_edge_for_double_release_and_leak() {
    if !clang_available() {
        return;
    }
    for declaration in ["volatile int flag = 0;", "static volatile int flag = 0;"] {
        let double_release = run(&format!(
            "void subject(void) {{ {declaration} (void)flag; void *p = q_alloc(); \
             if (!p) {{ return; }} \
             while (flag) {{ q_free(p); q_free(p); }} q_free(p); }}"
        ));
        assert_ne!(
            double_release.status,
            AnalysisStatus::Safe,
            "`{declaration}` with `while (flag)` must not be Safe: {:?}",
            double_release.diagnostics
        );
        assert!(
            double_release.double_releases() >= 1
                || double_release.diagnostics.iter().any(|d| matches!(
                    d,
                    LegacyDiagnosticKind::Unsupported { description }
                        if description.contains("volatile")
                )),
            "double release or volatile refusal inside volatile loop body must be reported: {:?}",
            double_release.diagnostics
        );

        let leak = run(&format!(
            "void subject(void) {{ {declaration} (void)flag; \
             while (flag) {{ void *r = q_alloc(); (void)r; return; }} }}"
        ));
        assert_ne!(
            leak.status,
            AnalysisStatus::Safe,
            "`{declaration}` with leaking volatile loop body must not be Safe: {:?}",
            leak.diagnostics
        );
        assert!(
            leak.leaks() >= 1,
            "leak inside volatile loop body must be reported: {:?}",
            leak.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Body-mutated scalar loop-header retention
// ---------------------------------------------------------------------------

/// When the loop body mutates the condition variable, the body edge must not be
/// pruned as infeasible from the entry binding: real double releases and leaks
/// inside the body must be reported.
#[test]
fn body_mutated_scalar_loop_header_retains_body_edge() {
    if !clang_available() {
        return;
    }
    for header in ["while (flag)", "for (; flag; )"] {
        let double_release = run(&format!(
            "void subject(void) {{ int flag = 0; (void)flag; void *p = q_alloc(); \
             {header} {{ flag = 1; q_free(p); q_free(p); }} q_free(p); }}"
        ));
        assert_ne!(
            double_release.status,
            AnalysisStatus::Safe,
            "`{header}` with mutated `flag` must not be Safe: {:?}",
            double_release.diagnostics
        );
        assert!(
            double_release.double_releases() >= 1,
            "double release inside `{header}` with mutated `flag` must be reported: {:?}",
            double_release.diagnostics
        );

        let leak = run(&format!(
            "void subject(void) {{ int flag = 0; (void)flag; \
             {header} {{ flag = 1; void *r = q_alloc(); (void)r; return; }} }}"
        ));
        assert_ne!(
            leak.status,
            AnalysisStatus::Safe,
            "`{header}` with leaking mutated body must not be Safe: {:?}",
            leak.diagnostics
        );
        assert!(
            leak.leaks() >= 1,
            "leak inside `{header}` with mutated `flag` must be reported: {:?}",
            leak.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Unmodeled / spared-write and address-taken loop-header body retention
// ---------------------------------------------------------------------------

/// An uncontracted call (`z_void()`) in the loop body prevents proving the
/// condition variable loop-invariant (constraint 10a's `Sparing` completeness
/// is not assumed), so the body edge is retained and reports both the retention
/// refusal and any real custody violation inside the body.
#[test]
fn unmodeled_loop_body_retains_body_edge_and_reports_violations() {
    if !clang_available() {
        return;
    }
    let double_release = run(
        "void subject(void) { int flag = 0; (void)flag; void *p = q_alloc(); \
         while (flag) { q_free(p); q_free(p); z_void(); } q_free(p); }",
    );
    assert_ne!(
        double_release.status,
        AnalysisStatus::Safe,
        "unmodeled body must not be Safe: {:?}",
        double_release.diagnostics
    );
    assert!(
        double_release.double_releases() >= 1,
        "double release inside unmodeled body must be reported: {:?}",
        double_release.diagnostics
    );

    let leak = run(
        "void subject(void) { int flag = 0; (void)flag; \
         while (flag) { z_void(); void *r = q_alloc(); (void)r; return; } }",
    );
    assert_ne!(
        leak.status,
        AnalysisStatus::Safe,
        "leaking unmodeled body must not be Safe: {:?}",
        leak.diagnostics
    );
    assert!(
        leak.leaks() >= 1,
        "leak inside unmodeled body must be reported: {:?}",
        leak.diagnostics
    );
}

/// An address-taken scalar (`int *fp = &flag`) is not in `conditional_names`
/// and is therefore not proved loop-invariant; its loop body edge is retained.
#[test]
fn address_taken_scalar_loop_header_retains_body_edge() {
    if !clang_available() {
        return;
    }
    let run = run(
        "void subject(void) { int flag = 0; int *fp = &flag; (void)fp; \
         void *p = q_alloc(); while (flag) { q_free(p); q_free(p); } q_free(p); }",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "address-taken loop condition must not be Safe: {:?}",
        run.diagnostics
    );
    assert!(
        run.double_releases() >= 1,
        "double release inside address-taken loop body must be reported: {:?}",
        run.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 4. Boundary: ordinary `if` branches keep their path sensitivity
// ---------------------------------------------------------------------------

/// Non-loop `if` branches are not loop headers (`loop_exit_edge == None`), so
/// their path sensitivity is completely unchanged even when the pruned arm
/// mutates the tested variable.
#[test]
fn ordinary_if_branches_keep_path_sensitivity() {
    if !clang_available() {
        return;
    }
    for body in [
        "int flag = 0; (void)flag; void *p = q_alloc(); \
         if (flag) { flag = 1; q_free(p); q_free(p); } q_free(p);",
        "int flag = 0; (void)flag; void *p = q_alloc(); \
         if (!flag) { q_free(p); } else { flag = 1; q_free(p); q_free(p); }",
        "void *p = q_alloc(); if (!p) return; \
         if (p) { q_free(p); } else { p = 0; q_free(p); q_free(p); }",
    ] {
        let run = run(&format!("void subject(void) {{ {body} }}"));
        assert_eq!(
            run.retained_body_edges(),
            0,
            "an ordinary `if` has no loop body edge to retain: {:?}",
            run.diagnostics
        );
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "the pruned `if` arm must stay pruned: {:?}",
            run.diagnostics
        );
    }
}
