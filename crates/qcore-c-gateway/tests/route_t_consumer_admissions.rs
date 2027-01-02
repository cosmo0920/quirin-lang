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

//! Card **CG01-T-CONSUMER-ADMISSIONS** (gateway rule 10r): conformance
//! boundary on Route T (`typed_source.rs` / `typed_source_nodes.rs`).
//!
//! Production Route T import sites pass `NodeAdmission::LEGACY` and refuse
//! unmodeled CG01 operator/literal nodes (`CompoundAssignOperator`,
//! `FloatingLiteral`, `ImaginaryLiteral`, `CharacterLiteral`, `StringLiteral`
//! outside admitted pointer-decay positions, comma/conditional/bitwise/shift/
//! unary operators outside Route T's legacy expression grammar) fail-closed
//! by name (both under `ControlAdmission::LEGACY` and under acyclic control
//! admission), while admitted scalar/pointer/call constructs succeed.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, one `subject` function per `source` string).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::clang_available;
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::typed_source::{
    ControlAdmission, SourceImportProfile, SourceResult, SourceSummary, import_source_functions,
    import_source_functions_admitting_control,
};
use qcore_c_gateway::typed_source_nodes::{Classification, NodeAdmission};

const ACYCLIC_CONTROL: ControlAdmission = ControlAdmission::new(
    "CG01 consumer-admissions acyclic control",
    &["switch", "break", "continue", "goto"],
);

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows;
// no plain `long`, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
void q_log(const char *msg);
void q_sink_double(double v);
";

fn import_route_t_legacy(source: &str) -> Result<SourceSummary, String> {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let results = import_source_functions(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "cg01-t-consumer-admissions",
        &["subject"],
        &SourceImportProfile {
            records: &[],
            sizeof_types: &["int"],
            signature_constraints: &[],
            restricted_calls: &[],
        },
    )
    .unwrap_or_else(|error| panic!("Route T refused unit before import: {error}\n{text}"));
    let outcome = match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("Route T returned no result for `subject`"),
    };
    verdict_lock::record_admission(&format!("// control: legacy\n{text}"), &outcome);
    outcome
}

fn import_route_t_acyclic_control(source: &str) -> Result<SourceSummary, String> {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let results = import_source_functions_admitting_control(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "cg01-t-consumer-admissions",
        &["subject"],
        &SourceImportProfile {
            records: &[],
            sizeof_types: &["int"],
            signature_constraints: &[],
            restricted_calls: &[],
        },
        &NodeAdmission::LEGACY,
        &ACYCLIC_CONTROL,
    )
    .unwrap_or_else(|error| panic!("Route T refused unit before import: {error}\n{text}"));
    let outcome = match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("Route T returned no result for `subject`"),
    };
    verdict_lock::record_admission(&format!("// control: acyclic\n{text}"), &outcome);
    outcome
}

#[test]
fn positive_controls_admitted_scalar_pointer_call_constructs_succeed_on_route_t() {
    if !clang_available() {
        return;
    }
    // Straight-line acquire/release with pointer local and direct calls.
    let acquire_release = "void subject(void) { void *p = q_alloc(); q_free(p); }";
    let summary_legacy = import_route_t_legacy(acquire_release)
        .expect("clean straight-line acquire/release must be accepted on Route T (LEGACY)");
    assert_eq!(summary_legacy.paths().len(), 1);
    let summary_acyclic = import_route_t_acyclic_control(acquire_release)
        .expect("clean straight-line acquire/release must be accepted on Route T (acyclic)");
    assert_eq!(summary_acyclic.paths().len(), 1);

    // Clean scalar integer return using legacy arithmetic/comparison operators.
    let scalar_return =
        "int subject(int a, int b) { int c = a + b; if (c == 0) { return 0; } return c * 2; }";
    let scalar_summary = import_route_t_legacy(scalar_return)
        .expect("clean scalar integer return must be accepted on Route T");
    assert_eq!(scalar_summary.paths().len(), 2);

    // StringLiteral in admitted pointer-decay call argument position.
    let string_call = "void subject(void) { q_log(\"ok\"); }";
    let string_summary = import_route_t_legacy(string_call)
        .expect("StringLiteral in pointer-decay call argument must be accepted on Route T");
    assert_eq!(string_summary.paths().len(), 1);
}

#[test]
fn floating_imaginary_character_and_non_admitted_string_literals_are_refused() {
    if !clang_available() {
        return;
    }
    // Floating local declaration (`double d = 1.5;`).
    let double_local = "int subject(void) { double d = 1.5; return 0; }";
    for reason in [
        import_route_t_legacy(double_local).expect_err("double local must be refused (LEGACY)"),
        import_route_t_acyclic_control(double_local)
            .expect_err("double local must be refused (acyclic)"),
    ] {
        assert_eq!(reason, "local outside scalar/pointer callback profile");
    }

    // FloatingLiteral directly in expression position.
    let floating_expr = "void subject(void) { q_sink_double(1.5); }";
    for reason in [
        import_route_t_legacy(floating_expr).expect_err("FloatingLiteral must be refused (LEGACY)"),
        import_route_t_acyclic_control(floating_expr)
            .expect_err("FloatingLiteral must be refused (acyclic)"),
    ] {
        assert_eq!(
            reason,
            "typed-source node `literal floating` is not classified by the legacy typed-source consumer"
        );
    }

    // ImaginaryLiteral (CG30 complex extension).
    let imaginary = "int subject(void) { return (int)1.0i; }";
    for reason in [
        import_route_t_legacy(imaginary).expect_err("ImaginaryLiteral must be refused (LEGACY)"),
        import_route_t_acyclic_control(imaginary)
            .expect_err("ImaginaryLiteral must be refused (acyclic)"),
    ] {
        assert!(
            reason.contains("ImaginaryLiteral") || reason.contains("complex"),
            "unexpected ImaginaryLiteral refusal: {reason}"
        );
    }

    // CharacterLiteral (`'a'`).
    let char_lit = "int subject(void) { return 'a'; }";
    for reason in [
        import_route_t_legacy(char_lit).expect_err("CharacterLiteral must be refused (LEGACY)"),
        import_route_t_acyclic_control(char_lit)
            .expect_err("CharacterLiteral must be refused (acyclic)"),
    ] {
        assert_eq!(
            reason,
            "typed-source node `literal character` is not classified by the legacy typed-source consumer"
        );
    }

    // StringLiteral outside admitted pointer-decay position (local char array initializer).
    let string_array = "int subject(void) { char s[] = \"hi\"; return s != 0; }";
    for reason in [
        import_route_t_legacy(string_array)
            .expect_err("StringLiteral array init must be refused (LEGACY)"),
        import_route_t_acyclic_control(string_array)
            .expect_err("StringLiteral array init must be refused (acyclic)"),
    ] {
        assert_eq!(reason, "local outside scalar/pointer callback profile");
    }
}

#[test]
fn compound_assignments_are_refused_by_name_under_legacy_admission() {
    if !clang_available() {
        return;
    }
    for (op, stmt) in [
        ("+=", "x += 1;"),
        ("-=", "x -= 1;"),
        ("*=", "x *= 2;"),
        ("/=", "x /= 2;"),
        ("%=", "x %= 2;"),
        ("<<=", "x <<= 1;"),
        (">>=", "x >>= 1;"),
        ("&=", "x &= 1;"),
        ("^=", "x ^= 1;"),
    ] {
        let source = format!("int subject(int x) {{ {stmt} return x; }}");
        let expected = format!(
            "typed-source node `compound {op}` is not classified by the legacy typed-source consumer"
        );
        for reason in [
            import_route_t_legacy(&source)
                .expect_err("compound assignment must be refused (LEGACY)"),
            import_route_t_acyclic_control(&source)
                .expect_err("compound assignment must be refused (acyclic)"),
        ] {
            assert_eq!(reason, expected, "{source}");
        }
    }

    // Compound assignment in value position (CG02).
    let compound_val = "int subject(int x) { int y = (x += 1); return y; }";
    for reason in [
        import_route_t_legacy(compound_val)
            .expect_err("compound assignment value must be refused (LEGACY)"),
        import_route_t_acyclic_control(compound_val)
            .expect_err("compound assignment value must be refused (acyclic)"),
    ] {
        assert_eq!(
            reason,
            "typed-source value form `compound assignment value` is decided by no typed-source consumer (CG02)"
        );
    }
}

#[test]
fn comma_conditional_and_unadmitted_bitwise_shift_unary_operators_are_refused() {
    if !clang_available() {
        return;
    }
    // Comma operator (CG02 value form).
    let comma = "int subject(int a, int b) { int x = (a, b); return x; }";
    for reason in [
        import_route_t_legacy(comma).expect_err("comma operator must be refused (LEGACY)"),
        import_route_t_acyclic_control(comma)
            .expect_err("comma operator must be refused (acyclic)"),
    ] {
        assert_eq!(
            reason,
            "typed-source value form `comma` is decided by no typed-source consumer (CG02)"
        );
    }

    // Conditional operator (`c ? a : b`).
    let conditional = "int subject(int c, int a, int b) { int x = c ? a : b; return x; }";
    for reason in [
        import_route_t_legacy(conditional)
            .expect_err("conditional operator must be refused (LEGACY)"),
        import_route_t_acyclic_control(conditional)
            .expect_err("conditional operator must be refused (acyclic)"),
    ] {
        assert_eq!(reason, "unmodeled callback expression ConditionalOperator");
    }

    // CG01 bitwise / shift / subtraction / relational / unary operators.
    for (spelling, expr) in [
        ("binary ^", "a ^ b"),
        ("binary <<", "a << 1"),
        ("binary >>", "a >> 1"),
        ("binary -", "a - b"),
        ("binary <=", "a <= b"),
        ("binary >=", "a >= b"),
        ("unary ~", "~a"),
        ("unary +", "+a"),
    ] {
        let source = format!("int subject(int a, int b) {{ return {expr}; }}");
        let expected = format!(
            "typed-source node `{spelling}` is not classified by the legacy typed-source consumer"
        );
        for reason in [
            import_route_t_legacy(&source)
                .expect_err("unadmitted CG01 operator must be refused (LEGACY)"),
            import_route_t_acyclic_control(&source)
                .expect_err("unadmitted CG01 operator must be refused (acyclic)"),
        ] {
            assert_eq!(reason, expected, "{source}");
        }
    }

    // Pre-increment in value position (CG02).
    let pre_inc = "int subject(int a) { int y = ++a; return y; }";
    for reason in [
        import_route_t_legacy(pre_inc).expect_err("pre-increment value must be refused (LEGACY)"),
        import_route_t_acyclic_control(pre_inc)
            .expect_err("pre-increment value must be refused (acyclic)"),
    ] {
        assert_eq!(
            reason,
            "typed-source value form `pre increment` is decided by no typed-source consumer (CG02)"
        );
    }
}

#[test]
fn invalid_node_admission_rejects_fault_or_store_bearing_custody_neutral() {
    let invalid_store = NodeAdmission::new(
        "invalid store consumer",
        &[("compound +=", Classification::CustodyNeutral)],
    );
    assert!(
        invalid_store.validate().is_err(),
        "storing CG01 node must not validate as CustodyNeutral"
    );

    let invalid_fault = NodeAdmission::new(
        "invalid fault consumer",
        &[("binary <<", Classification::CustodyNeutral)],
    );
    assert!(
        invalid_fault.validate().is_err(),
        "fault-bearing CG01 node must not validate as CustodyNeutral"
    );

    assert!(NodeAdmission::LEGACY.validate().is_ok());
}

/// Every case above, replayed and pinned by
/// `locks/route_t_consumer_admissions.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "route_t_consumer_admissions",
        "subject",
        "route_t_consumer_admissions",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "positive_controls_admitted_scalar_pointer_call_constructs_succeed_on_route_t",
                positive_controls_admitted_scalar_pointer_call_constructs_succeed_on_route_t
                    as fn(),
            ),
            (
                "floating_imaginary_character_and_non_admitted_string_literals_are_refused",
                floating_imaginary_character_and_non_admitted_string_literals_are_refused as fn(),
            ),
            (
                "compound_assignments_are_refused_by_name_under_legacy_admission",
                compound_assignments_are_refused_by_name_under_legacy_admission as fn(),
            ),
            (
                "comma_conditional_and_unadmitted_bitwise_shift_unary_operators_are_refused",
                comma_conditional_and_unadmitted_bitwise_shift_unary_operators_are_refused
                    as fn(),
            ),
            (
                "invalid_node_admission_rejects_fault_or_store_bearing_custody_neutral",
                invalid_node_admission_rejects_fault_or_store_bearing_custody_neutral as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/route_t_consumer_admissions.verdicts.lock"
    ));
}
