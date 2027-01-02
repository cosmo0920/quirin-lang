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

//! Card CG09-CONTROL-SHAPE-RESIDUALS (gateway rule 11l(5)): conformance
//! boundary on Route T (`typed_source.rs` / `typed_source_control.rs`) between
//! admitted acyclic control shapes (clean `switch`/`case`/`default`/`break`,
//! `do … while (0)` with `break`/`continue`, and forward `goto` to an
//! enclosing-scope label) and the six control shapes CG09 refuses by name:
//!
//! 1. `goto` into a scope it does not enclose (an `if` arm, loop, or `switch` body);
//! 2. `goto` skipping a local declaration into its target scope;
//! 3. a declaration or ordinary label at a `switch` body's top level;
//! 4. a `case`/`default` label below that top level (Duff's device);
//! 5. a GNU case range (`case 1 ... 3:`);
//! 6. backward `goto` (cycle without invariant/summary, CG27).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long`, no
//! `typedef enum`, one `subject` function per `source` string).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::clang_available;
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::typed_source::{
    ControlAdmission, SourceImportProfile, SourceResult, SourceSummary,
    import_source_functions_admitting_control,
};
use qcore_c_gateway::typed_source_nodes::NodeAdmission;

const CONSUMER: &str = "CG09 control-shape consumer";

/// Consumer admitting every acyclic CG09 control form.
const ACYCLIC: ControlAdmission =
    ControlAdmission::new(CONSUMER, &["switch", "break", "continue", "goto"]);

/// Minimal LLP64-safe callee prototypes (`__SIZE_TYPE__`, no plain `long`, no
/// `typedef enum`).
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void cg_1(void);
void cg_2(void);
";

fn import_route_t(source: &str, control: &ControlAdmission) -> Result<SourceSummary, String> {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let results = import_source_functions_admitting_control(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "cg09-control-shape-residuals",
        &["subject"],
        &SourceImportProfile {
            records: &[],
            sizeof_types: &[],
            signature_constraints: &[],
            restricted_calls: &[],
        },
        &NodeAdmission::LEGACY,
        control,
    )
    .unwrap_or_else(|error| panic!("Route T refused unit before import: {error}\n{text}"));
    let outcome = match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("Route T returned no result for `subject`"),
    };
    verdict_lock::record_admission(&format!("// control: {control:?}\n{text}"), &outcome);
    outcome
}

#[test]
fn positive_controls_clean_switch_and_forward_goto_are_accepted_on_route_t() {
    if !clang_available() {
        return;
    }
    // Clean switch with case / default / break.
    let switch_summary = import_route_t(
        "int subject(int a) { \
             int out = 0; \
             switch (a) { \
                 case 1: out = 10; break; \
                 case 2: out = 20; break; \
                 default: out = 30; break; \
             } \
             return out; \
         }",
        &ACYCLIC,
    )
    .expect("clean switch with case/default/break must be accepted on Route T");
    assert_eq!(switch_summary.paths().len(), 3);

    // Forward `goto done;` in the same enclosing scope.
    let goto_same_scope = import_route_t(
        "int subject(int a) { \
             int rc = 0; \
             if (a) { rc = 1; goto done; } \
             cg_1(); \
         done: \
             return rc; \
         }",
        &ACYCLIC,
    )
    .expect("forward goto to enclosing cleanup label must be accepted on Route T");
    assert_eq!(goto_same_scope.paths().len(), 2);

    // Clean `do { ... } while (0)` with `break` and `continue`.
    let do_once = import_route_t(
        "int subject(int a, int b) { \
             do { \
                 if (a) break; \
                 cg_1(); \
                 if (b) continue; \
                 cg_2(); \
             } while (0); \
             return 0; \
         }",
        &ACYCLIC,
    )
    .expect("do-while(0) with break/continue must be accepted on Route T");
    assert_eq!(do_once.paths().len(), 3);
}

#[test]
fn goto_into_inner_scope_is_refused_fail_closed_on_route_t() {
    if !clang_available() {
        return;
    }
    for source in [
        // Jump into an `if` arm.
        "int subject(int a) { goto inside; if (a) { inside: cg_1(); } return 0; }",
        // Jump into a `do ... while (0)` body.
        "int subject(int a) { if (a) goto inside; do { inside: cg_1(); } while (0); return 0; }",
        // Jump into a `switch` body.
        "int subject(int a) { if (a) goto inside; switch (a) { case 1: { inside: cg_1(); } break; } return 0; }",
    ] {
        let reason = import_route_t(source, &ACYCLIC)
            .expect_err("goto into non-enclosing scope must be refused fail-closed");
        assert_eq!(
            reason, "goto target is not a later statement of an enclosing block",
            "{source}"
        );
    }
}

#[test]
fn goto_skipping_local_declaration_is_refused_fail_closed_on_route_t() {
    if !clang_available() {
        return;
    }
    let source = "int subject(int a) { if (a) goto done; int x = 1; cg_1(); done: return 0; }";
    let reason = import_route_t(source, &ACYCLIC)
        .expect_err("goto skipping local declaration must be refused fail-closed");
    assert_eq!(
        reason, "goto skips a declaration in its target scope",
        "{source}"
    );
}

#[test]
fn switch_top_level_declaration_and_label_are_refused_fail_closed_on_route_t() {
    if !clang_available() {
        return;
    }
    let decl_source =
        "int subject(int a) { switch (a) { int x; case 1: cg_1(); break; } return 0; }";
    let decl_reason = import_route_t(decl_source, &ACYCLIC)
        .expect_err("declaration at switch top level must be refused fail-closed");
    assert_eq!(
        decl_reason, "declaration at a switch body's top level",
        "{decl_source}"
    );

    let label_source =
        "int subject(int a) { switch (a) { case 1: target: cg_1(); break; } return 0; }";
    let label_reason = import_route_t(label_source, &ACYCLIC)
        .expect_err("ordinary label at switch top level must be refused fail-closed");
    assert_eq!(
        label_reason, "label at a switch body's top level",
        "{label_source}"
    );
}

#[test]
fn duffs_device_nested_case_is_refused_fail_closed_on_route_t() {
    if !clang_available() {
        return;
    }
    for source in [
        // `case` nested inside an `if` block inside `switch`.
        "int subject(int a) { switch (a) { case 1: if (a) { case 2: cg_1(); } break; } return 0; }",
        // `case` nested inside a `do ... while (0)` inside `switch` (Duff's device shape).
        "int subject(int a) { switch (a) { case 1: do { case 2: cg_1(); } while (0); break; } return 0; }",
    ] {
        let reason = import_route_t(source, &ACYCLIC)
            .expect_err("nested case label (Duff's device) must be refused fail-closed");
        assert_eq!(
            reason, "case label outside its switch body's top level",
            "{source}"
        );
    }
}

#[test]
fn gnu_case_range_is_refused_fail_closed_on_route_t() {
    if !clang_available() {
        return;
    }
    let source = "int subject(int a) { switch (a) { case 1 ... 3: cg_1(); break; } return 0; }";
    let reason =
        import_route_t(source, &ACYCLIC).expect_err("GNU case range must be refused fail-closed");
    assert_eq!(reason, "GNU case range is outside route T", "{source}");
}

#[test]
fn backward_goto_is_refused_fail_closed_on_route_t() {
    if !clang_available() {
        return;
    }
    let expected = format!(
        "typed-source control `goto backward` has a back-edge, and the {CONSUMER} supplies no \
         invariant or summary for it (CG27)"
    );
    for source in [
        "int subject(int a) { again: cg_1(); if (a) goto again; return 0; }",
        "int subject(void) { spin: goto spin; return 0; }",
    ] {
        let reason = import_route_t(source, &ACYCLIC)
            .expect_err("backward goto must be refused fail-closed");
        assert_eq!(reason, expected, "{source}");
    }
}

#[test]
fn legacy_admission_refuses_even_structured_switch_and_forward_goto() {
    if !clang_available() {
        return;
    }
    let switch_reason = import_route_t(
        "int subject(int a) { switch (a) { case 1: cg_1(); break; default: break; } return 0; }",
        &ControlAdmission::LEGACY,
    )
    .expect_err("legacy admission must refuse switch by name");
    assert_eq!(
        switch_reason,
        "typed-source control `switch` is not admitted by the legacy typed-source consumer"
    );

    let goto_reason = import_route_t(
        "int subject(int a) { if (a) goto done; cg_1(); done: return 0; }",
        &ControlAdmission::LEGACY,
    )
    .expect_err("legacy admission must refuse forward goto by name");
    assert_eq!(
        goto_reason,
        "typed-source control `goto` is not admitted by the legacy typed-source consumer"
    );
}

/// Every case above, replayed and pinned by
/// `locks/route_t_control_shape_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "route_t_control_shape_residuals",
        "subject",
        "route_t_control_shape_residuals",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "positive_controls_clean_switch_and_forward_goto_are_accepted_on_route_t",
                positive_controls_clean_switch_and_forward_goto_are_accepted_on_route_t as fn(),
            ),
            (
                "goto_into_inner_scope_is_refused_fail_closed_on_route_t",
                goto_into_inner_scope_is_refused_fail_closed_on_route_t as fn(),
            ),
            (
                "goto_skipping_local_declaration_is_refused_fail_closed_on_route_t",
                goto_skipping_local_declaration_is_refused_fail_closed_on_route_t as fn(),
            ),
            (
                "switch_top_level_declaration_and_label_are_refused_fail_closed_on_route_t",
                switch_top_level_declaration_and_label_are_refused_fail_closed_on_route_t as fn(),
            ),
            (
                "duffs_device_nested_case_is_refused_fail_closed_on_route_t",
                duffs_device_nested_case_is_refused_fail_closed_on_route_t as fn(),
            ),
            (
                "gnu_case_range_is_refused_fail_closed_on_route_t",
                gnu_case_range_is_refused_fail_closed_on_route_t as fn(),
            ),
            (
                "backward_goto_is_refused_fail_closed_on_route_t",
                backward_goto_is_refused_fail_closed_on_route_t as fn(),
            ),
            (
                "legacy_admission_refuses_even_structured_switch_and_forward_goto",
                legacy_admission_refuses_even_structured_switch_and_forward_goto as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/route_t_control_shape_residuals.verdicts.lock"
    ));
}
