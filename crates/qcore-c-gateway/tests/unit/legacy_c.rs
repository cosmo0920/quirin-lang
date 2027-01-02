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

use super::*;

// Contract environments are loaded from `.qcore` fixtures through the
// total-or-reject v1 loader (W1 literal-site migration) rather than being
// constructed as Rust literals; the loader's own mapping tests stay in
// `compiler/tests/contract_loader.rs`.
const Q_BASE: (&str, &str) = (
    "q_base.qcore",
    include_str!("../fixtures/contracts/q_base.qv"),
);
const Q_RICH_MODES: (&str, &str) = (
    "q_rich_modes.qcore",
    include_str!("../fixtures/contracts/q_rich_modes.qv"),
);
const Q_NULLABLE: (&str, &str) = (
    "q_nullable.qcore",
    include_str!("../fixtures/contracts/q_nullable.qv"),
);
const Q_REALLOC: (&str, &str) = (
    "q_realloc.qcore",
    include_str!("../fixtures/contracts/q_realloc.qv"),
);
const Q_CONTAINER_STORE: (&str, &str) = (
    "q_container_store.qcore",
    include_str!("../fixtures/contracts/q_container_store.qv"),
);
const Q_CONTAINER_REMOVE: (&str, &str) = (
    "q_container_remove.qcore",
    include_str!("../fixtures/contracts/q_container_remove.qv"),
);
const Q_INTERNAL_MAKE: (&str, &str) = (
    "q_internal_make.qcore",
    include_str!("../fixtures/contracts/q_internal_make.qv"),
);

fn fixture_contracts(modules: &[(&str, &str)]) -> ResourceContracts {
    let sources = modules
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    crate::contract_loader::load_resource_contract_sources(&sources).unwrap()
}

fn contracts() -> ResourceContracts {
    fixture_contracts(&[Q_BASE])
}

fn analyze(body: &str) -> LegacyFunctionSummary {
    analyze_legacy_c(body, "subject", &contracts()).unwrap()
}

fn has(summary: &LegacyFunctionSummary, expected: fn(&LegacyDiagnosticKind) -> bool) -> bool {
    summary
        .diagnostics
        .iter()
        .any(|diagnostic| expected(&diagnostic.kind))
}

#[test]
fn safe_annotated_program_reaches_a_safe_fixed_point() {
    let summary = analyze("void subject(void) {\n void *p = q_alloc();\n q_free(p);\n return;\n}");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(summary.fixed_point_steps >= 3);
}

#[test]
fn finds_a_seeded_normal_exit_leak() {
    let summary = analyze("void subject(void) {\n void *p = q_alloc();\n return;\n}");
    assert_eq!(summary.status, AnalysisStatus::Unsafe);
    assert!(has(&summary, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Leak { .. }
    )));
}

#[test]
fn finds_a_seeded_double_free_through_an_alias() {
    let summary = analyze(
        "void subject(void) {\n void *p = q_alloc();\n void *q = p;\n q_free(p);\n q_free(q);\n}",
    );
    assert_eq!(summary.status, AnalysisStatus::Unsafe);
    assert!(has(&summary, |kind| matches!(
        kind,
        LegacyDiagnosticKind::DoubleRelease { .. }
    )));
}

#[test]
fn finds_a_seeded_error_path_leak() {
    let summary = analyze(
        "int subject(int fail) {\n void *p = q_alloc();\n if (fail) { return -1; }\n q_free(p);\n return 0;\n}",
    );
    assert_eq!(summary.status, AnalysisStatus::Unsafe);
    assert!(has(&summary, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Leak { .. }
    )));
}

#[test]
fn branch_cleanup_on_both_paths_is_safe() {
    let summary = analyze(
        "int subject(int fail) {\n void *p = q_alloc();\n if (fail) { q_free(p); return -1; } else { q_free(p); return 0; }\n}",
    );
    assert_eq!(summary.status, AnalysisStatus::Safe);
}

#[test]
fn loop_analysis_terminates_at_a_conservative_fixed_point() {
    let summary = analyze(
        "void subject(int again) {\n void *p = q_alloc();\n while (again) { q_free(p); }\n}",
    );
    assert_eq!(summary.status, AnalysisStatus::Unsafe);
    assert!(has(&summary, |kind| matches!(
        kind,
        LegacyDiagnosticKind::DoubleRelease { .. }
    )));
}

#[test]
fn ownership_transfer_discharges_the_local_obligation() {
    let summary =
        analyze("void subject(void) {\n void *p = q_alloc();\n q_transfer(p);\n return;\n}");
    assert_eq!(summary.status, AnalysisStatus::Safe);
}

#[test]
fn rich_contracts_distinguish_borrowed_owned_consumed_and_out_parameters() {
    let contracts = fixture_contracts(&[Q_BASE, Q_RICH_MODES]);

    let observed = analyze_legacy_c(
        "void subject(void) { void *p = q_alloc(); q_observe(p); q_mutate(p); q_free(p); }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(observed.status, AnalysisStatus::Safe);

    let consumed = analyze_legacy_c(
        "void subject(void) { void *p = q_alloc(); q_consume(p); }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(consumed.status, AnalysisStatus::Safe);

    let out = analyze_legacy_c(
        "void subject(void) { void *p; q_make(&p); q_free(p); }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(out.status, AnalysisStatus::Safe);

    let missing_owned =
        analyze_legacy_c("void subject(void) { q_mutate(p); }", "subject", &contracts).unwrap();
    assert_eq!(missing_owned.status, AnalysisStatus::Unknown);
}

#[test]
fn nullable_owned_results_require_nonnull_path_refinement() {
    let contracts = fixture_contracts(&[Q_BASE, Q_NULLABLE]);

    let checked = analyze_legacy_c(
        "void subject(void) { void *p = q_maybe_alloc(); if (!p) return; q_free(p); }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(checked.status, AnalysisStatus::Safe);

    let nullable_release = analyze_legacy_c(
        "void subject(void) { void *p = q_maybe_alloc(); q_nullable_free(p); }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(nullable_release.status, AnalysisStatus::Safe);

    let unchecked = analyze_legacy_c(
        "void subject(void) { void *p = q_maybe_alloc(); q_free(p); }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(unchecked.status, AnalysisStatus::Unknown);
    assert!(has(&unchecked, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Unsupported { description }
            if description.contains("nullable resource")
    )));

    let reconverged = analyze_legacy_c(
        "void subject(void) { void *p = q_maybe_alloc(); if (!p) { } q_free(p); }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(reconverged.status, AnalysisStatus::Unknown);
}

#[test]
fn null_checks_accept_parentheses_and_preprocessed_void_pointer_zero() {
    let contracts = fixture_contracts(&[Q_BASE, Q_NULLABLE]);
    for condition in [
        "((p)) == ((void *)0)",
        "((void *) (0)) == (p)",
        "!((p) != ((void *)0))",
        "!((p))",
        "((p) == (0))",
    ] {
        let source = format!(
            "void subject(void) {{ void *p = q_maybe_alloc(); if ({condition}) return; q_free((p)); }}"
        );
        let summary = analyze_legacy_c(&source, "subject", &contracts).unwrap();
        assert_eq!(
            summary.status,
            AnalysisStatus::Safe,
            "{condition}: {:?}",
            summary.diagnostics
        );
    }
    // The same predicate must refine the other edge, not discharge both.
    let summary = analyze_legacy_c(
        "void subject(void) { void *p = q_maybe_alloc(); if ((p) != ((void *)0)) q_free(p); }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(summary.status, AnalysisStatus::Safe);
    for condition in [
        "(p) == (void *)1",
        "(p) + 1 == 0",
        "p == 0 || other()",
        "p == 0 && other()",
    ] {
        let source = format!(
            "void subject(void) {{ void *p = q_maybe_alloc(); if ({condition}) return; q_free(p); }}"
        );
        let summary = analyze_legacy_c(&source, "subject", &contracts).unwrap();
        assert_ne!(summary.status, AnalysisStatus::Safe, "{condition}");
    }
}

#[test]
fn braced_declarations_retain_following_cleanup_without_certifying_their_effects() {
    for declaration in [
        "int values[2][2] = {{1, 2}, {3, 4}};",
        "struct local { int value; } item = {.value = 1};",
        "struct pair pair = (struct pair){.value = opaque()};",
        "void *other = ({ void *nested = q_alloc(); nested; });",
    ] {
        let source = format!(
            "void subject(void) {{ void *p = q_alloc(); {declaration} q_free(p); q_free(p); }}"
        );
        let summary = analyze(&source);
        assert!(has(
            &summary,
            |kind| matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description.contains("braced"))
        ));
        // Card AOM-BINDING-POISON re-pinned this assertion **deliberately**,
        // in the accusing direction. Before it, the refusal poisoned every
        // binding, so `p` was unresolvable at the first `q_free` and the
        // double release disappeared into one `UnknownAlias`. None of these
        // four declarations mentions `p`, and `p`'s address is never taken, so
        // none of them can write that slot: `p` now survives the refusal, the
        // first release discharges and the second is reported as what it is.
        // The refusal itself is untouched — the `braced` diagnostic above
        // still stands and the function is still not `Safe` — and the outcome
        // is strictly more informative, never weaker.
        assert!(
            has(&summary, |kind| matches!(
                kind,
                LegacyDiagnosticKind::DoubleRelease { .. }
            )),
            "unsupported effects must never certify subsequent cleanup: {declaration} {:?}",
            summary.diagnostics
        );
        assert_ne!(summary.status, AnalysisStatus::Safe, "{declaration}");
    }
    let returned = analyze("struct pair subject(void) { return (struct pair){.value = 0}; }");
    assert_eq!(returned.status, AnalysisStatus::Unknown);
    for source in [
        "void subject(void) { int x[] = {1, 2; }",
        "void subject(void) { int x[2) = {1, 2}; }",
        "void subject(void) { int x = 1 } void next(void) { ; }",
    ] {
        assert!(
            analyze_legacy_c(source, "subject", &contracts()).is_err(),
            "{source}"
        );
    }
}

/// Card **AOM-BINDING-POISON**: the write reader, pinned shape by shape.
///
/// Everything this reader does not positively recognise as a read must come
/// back as a write, so the list below is read in both directions.
#[test]
fn a_refused_statement_reads_its_write_positions_and_defaults_to_written() {
    let write = |text: &str| {
        let texts = text.split_whitespace().collect::<Vec<_>>();
        may_write_names(&texts).contains("n")
    };
    for written in [
        "n = x ;",
        "n = - 1 ;",
        "n + = 1 ;",
        "n - = 1 ;",
        "n & = m ;",
        "n < < = 1 ;",
        "n > > = 1 ;",
        "n + + ;",
        "+ + n ;",
        "- - n ;",
        "( n ) = 1 ;",
        "( ( n ) ) = 1 ;",
        "n . field = 1 ;",
        "x = f ( & n ) , n = 2 ;",
    ] {
        assert!(write(written), "must be read as a write: {written}");
    }
    for read in [
        "n [ i ] = 1 ;",
        "n -> field = 1 ;",
        "n -> a -> b = 1 ;",
        "x = n ;",
        "f ( n ) ;",
        "if ( n = = 0 ) x = 1 ;",
        "if ( n ! = 0 ) x = 1 ;",
        "if ( n < = 0 ) x = 1 ;",
        "if ( n > = - 1 ) x = 1 ;",
        "x = n < < 2 ;",
        "x = n & m ;",
        "x = a [ n ] ;",
        "x = ( n ) ;",
    ] {
        assert!(!write(read), "must be read as a read: {read}");
    }
}

/// The frame premise, pinned from the other side: a name a `&` reaches, a
/// `static` local and a file-scope object are never spared, whatever the
/// refused statement says.
#[test]
fn only_automatic_locals_whose_address_is_never_taken_are_spared() {
    let unit =
        "int global ; void subject ( void ) { int a ; int b ; static int c ; int d ; f ( & d ) ; }"
            .split_whitespace()
            .collect::<Vec<_>>();
    let body = &unit[unit.iter().position(|text| *text == "{").unwrap() + 1..unit.len() - 1];
    let formals = BTreeSet::from(["formal".to_owned()]);
    let protected = frame_protected_locals(&unit, body, &formals);
    assert!(protected.contains("a"), "{protected:?}");
    assert!(protected.contains("b"), "{protected:?}");
    assert!(protected.contains("formal"), "{protected:?}");
    assert!(!protected.contains("c"), "a static local outlives the call");
    assert!(!protected.contains("d"), "its address is taken");
    assert!(!protected.contains("global"), "a file-scope object");
}

/// The repair spares a binding an unrelated refusal cannot have written, and
/// keeps the full poison where any of the three premises fails.
#[test]
fn an_unrelated_refusal_no_longer_poisons_a_binding_it_cannot_write() {
    // `p` is automatic, never address-taken, and the refused store writes
    // through `q` rather than to `p`, so the release still discharges.
    let spared = analyze(
        "void subject(void) { void *p = q_alloc(); struct pair *q = opaque_pair(); q->value = 1; q_free(p); }",
    );
    assert!(
        !has(&spared, |kind| matches!(
            kind,
            LegacyDiagnosticKind::UnknownAlias { .. }
        )) && !has(&spared, |kind| matches!(
            kind,
            LegacyDiagnosticKind::Leak { .. }
        )),
        "{:?}",
        spared.diagnostics
    );
    // Still `Unknown`: the refusal itself is untouched.
    assert_eq!(spared.status, AnalysisStatus::Unknown);

    // Address taken anywhere in the body withdraws the sparing for that name,
    // so the same shape keeps the pre-repair unresolved release.
    let addressed = analyze(
        "void subject(void) { void *p = q_alloc(); void **slot = &p; struct pair *q = opaque_pair(); q->value = 1; q_free(p); consume(slot); }",
    );
    assert!(
        has(&addressed, |kind| matches!(
            kind,
            LegacyDiagnosticKind::UnknownAlias { .. }
        )),
        "{:?}",
        addressed.diagnostics
    );

    // A refused statement that *writes* the name poisons it exactly as before.
    let written =
        analyze("void subject(void) { void *p = q_alloc(); p = opaque_pair()->value; q_free(p); }");
    assert!(
        has(&written, |kind| matches!(
            kind,
            LegacyDiagnosticKind::UnknownAlias { .. }
        )),
        "{:?}",
        written.diagnostics
    );
}

#[test]
fn only_fixed_scalar_c_queries_leave_the_type_operand_refusal() {
    // Wave 23 deliberately replaces the sizeof/_Alignof scalar pins. GNU
    // type operators and the evaluated VLA case keep their original refusal.
    for operator in ["sizeof", "_Alignof"] {
        let summary = analyze(&format!(
            "void subject(void) {{ int x = {operator}(int); }}"
        ));
        assert_eq!(summary.status, AnalysisStatus::Safe);
    }
    for operator in ["typeof", "__typeof__"] {
        let source = format!("void subject(void) {{ int x = {operator}(int); }}");
        let summary = analyze(&source);
        assert_eq!(summary.status, AnalysisStatus::Unknown);
        assert!(has(
            &summary,
            |kind| matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description.contains("requires type/operand analysis"))
        ));
    }
    // sizeof may evaluate a VLA bound; treating every sizeof as neutral is unsound.
    let summary = analyze("void subject(void) { int x = sizeof(int[opaque()]); }");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn parenthesized_null_assignment_does_not_erase_an_owned_obligation() {
    let null_only = analyze("void subject(void) { void *p = ((void *)0); if ((p)) q_free(p); }");
    assert_eq!(null_only.status, AnalysisStatus::Safe);
    let lost = analyze("void subject(void) { void *p = q_alloc(); p = ((void *)0); }");
    assert_eq!(lost.status, AnalysisStatus::Unsafe);
    assert!(has(&lost, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Leak { .. }
    )));
    let invalid = analyze("void subject(void) { void *p = ((void *)1); q_free(p); }");
    assert_ne!(invalid.status, AnalysisStatus::Safe);
}

#[test]
fn braced_control_expressions_do_not_erase_nested_control_flow() {
    for source in [
        "void subject(void) { if (({ goto done; 1; })) {} done: return; }",
        "void subject(void) { while (({ goto done; 1; })) {} done: return; }",
        "void subject(void) { switch (({ goto done; 1; })) { default: break; } done: return; }",
    ] {
        assert_eq!(analyze(source).status, AnalysisStatus::Unknown, "{source}");
    }
}

#[test]
fn realloc_preserves_old_custody_on_failure_and_replaces_it_on_success() {
    let contracts = fixture_contracts(&[Q_BASE, Q_REALLOC]);

    let checked = analyze_legacy_c(
        "void subject(void) {\n\
             void *p = q_alloc();\n\
             void *next = q_realloc(p, 8);\n\
             if (!next) { q_free(p); return; }\n\
             p = next; q_free(p);\n\
             }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(checked.status, AnalysisStatus::Safe);

    let loses_old = analyze_legacy_c(
        "void subject(void) {\n\
             void *p = q_alloc();\n\
             p = q_realloc(p, 8);\n\
             if (!p) return;\n\
             q_free(p);\n\
             }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(loses_old.status, AnalysisStatus::Unsafe);
    assert!(has(&loses_old, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Leak { .. }
    )));
}

#[test]
fn container_contract_cascades_child_custody_on_release_or_transfer() {
    let contracts = fixture_contracts(&[Q_BASE, Q_CONTAINER_STORE]);

    let released = analyze_legacy_c(
        "void subject(void) {\n\
             void *container = q_alloc(); void *item = q_alloc();\n\
             q_store(container, item); q_free(container);\n\
             }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(released.status, AnalysisStatus::Safe);

    let transferred = analyze_legacy_c(
        "void *subject(void) {\n\
             void *container = q_alloc(); void *item = q_alloc();\n\
             q_store(container, item); return container;\n\
             }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(transferred.status, AnalysisStatus::Safe);

    let conflicting = analyze_legacy_c(
        "void subject(void) {\n\
             void *container = q_alloc(); void *item = q_alloc();\n\
             q_store(container, item); q_free(item); q_free(container);\n\
             }",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(conflicting.status, AnalysisStatus::Unsafe);
    assert!(has(&conflicting, |kind| matches!(
        kind,
        LegacyDiagnosticKind::CustodyConflict { .. }
    )));
}

#[test]
fn container_removal_restores_direct_child_custody() {
    let contracts = fixture_contracts(&[Q_BASE, Q_CONTAINER_STORE, Q_CONTAINER_REMOVE]);

    let removed = analyze_legacy_c(
        "void subject(void) {\n\
         void *container = q_alloc(); void *item = q_alloc();\n\
         q_store(container, item); q_remove(container, item);\n\
         q_free(container); q_free(item);\n}",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(removed.status, AnalysisStatus::Safe);

    let wrong_owner = analyze_legacy_c(
        "void subject(void) {\n\
         void *left = q_alloc(); void *right = q_alloc(); void *item = q_alloc();\n\
         q_store(left, item); q_remove(right, item);\n\
         q_free(left); q_free(right);\n}",
        "subject",
        &contracts,
    )
    .unwrap();
    assert_eq!(wrong_owner.status, AnalysisStatus::Unsafe);
    assert!(has(&wrong_owner, |kind| matches!(
        kind,
        LegacyDiagnosticKind::CustodyConflict { .. }
    )));
}

#[test]
fn returned_ownership_discharges_the_local_obligation() {
    let summary = analyze("void *subject(void) {\n void *p = q_alloc();\n return p;\n}");
    assert_eq!(summary.status, AnalysisStatus::Safe);
}

#[test]
fn uncontracted_calls_report_unknown_instead_of_safe() {
    let summary = analyze("void subject(void) {\n void *p = mystery();\n return;\n}");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
    assert!(has(&summary, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Unsupported { .. }
    )));
}

#[test]
fn unresolved_release_alias_reports_unknown() {
    let summary = analyze("void subject(void) {\n q_free(p);\n}");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
    assert!(has(&summary, |kind| matches!(
        kind,
        LegacyDiagnosticKind::UnknownAlias { .. }
    )));
}

#[test]
fn calls_in_conditions_and_returns_cannot_be_silently_accepted() {
    let condition = analyze("int subject(void) { if (mystery()) { return 1; } return 0; }");
    assert_eq!(condition.status, AnalysisStatus::Unknown);

    let returned = analyze("void *subject(void) { return mystery(); }");
    assert_eq!(returned.status, AnalysisStatus::Unknown);
}

#[test]
fn indirect_pointer_expressions_cannot_be_silently_accepted() {
    let arithmetic =
        analyze("void subject(void) { void *p = q_alloc(); p = p + 1; q_free(p); return; }");
    assert_eq!(arithmetic.status, AnalysisStatus::Unknown);

    let field = analyze("void subject(void) { void *p = q_alloc(); q_free(p->field); return; }");
    assert_eq!(field.status, AnalysisStatus::Unsafe);
    assert!(has(&field, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Unsupported { description } if description.contains("indirect memory access")
    )));
}

#[test]
fn standalone_compound_blocks_are_imported() {
    let summary = analyze("void subject(void) { { void *p = q_alloc(); q_free(p); } return; }");
    assert_eq!(summary.status, AnalysisStatus::Safe);
}

#[test]
fn for_do_while_break_and_continue_are_imported_as_cfg_edges() {
    let for_loop = analyze(
        "void subject(int again) {\n\
         for (; again; ) { void *p = q_alloc(); q_free(p); continue; }\n\
         return;\n}",
    );
    assert_eq!(for_loop.status, AnalysisStatus::Safe, "{for_loop:#?}");

    let do_while = analyze(
        "void subject(int again) {\n\
         do { void *p = q_alloc(); q_free(p); if (!again) break; } while (again);\n\
         return;\n}",
    );
    assert_eq!(do_while.status, AnalysisStatus::Safe, "{do_while:#?}");
}

#[test]
fn cleanup_goto_and_labels_preserve_resource_paths() {
    let cleaned = analyze(
        "void subject(int fail) {\n\
         void *p = q_alloc(); if (fail) goto cleanup;\n\
         cleanup: q_free(p); return;\n}",
    );
    assert_eq!(cleaned.status, AnalysisStatus::Safe);

    let skipped = analyze(
        "void subject(void) {\n\
         void *p = q_alloc(); goto done; q_free(p); done: return;\n}",
    );
    assert_eq!(skipped.status, AnalysisStatus::Unsafe);
    assert!(has(&skipped, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Leak { .. }
    )));
}

#[test]
fn switch_cases_fallthrough_and_break_are_explicit() {
    let complete = analyze(
        "void subject(int choice) {\n\
         void *p = q_alloc();\n\
         switch (choice) {\n\
           case 0: q_free(p); break;\n\
           case 1: q_free(p); break;\n\
           default: q_free(p); break;\n\
         }\n\
         return;\n}",
    );
    assert_eq!(complete.status, AnalysisStatus::Safe);

    let unmatched = analyze(
        "void subject(int choice) {\n\
         void *p = q_alloc();\n\
         switch (choice) { case 0: q_free(p); break; }\n\
         return;\n}",
    );
    assert_eq!(unmatched.status, AnalysisStatus::Unsafe);
}

#[test]
fn malformed_and_missing_functions_are_parse_errors() {
    assert!(matches!(
        analyze_legacy_c("void other(void) {}", "subject", &contracts()),
        Err(LegacyCError::FunctionNotFound(_))
    ));
    assert!(matches!(
        analyze_legacy_c("void subject(void) { q_free(p);", "subject", &contracts()),
        Err(LegacyCError::MalformedFunction { .. })
    ));
}

#[test]
fn unrestricted_projection_retains_successful_siblings() {
    // A `do` without its `while` fails the statement parse. (Before card
    // CG21-CALL-EXITS-AND-BOUNDARIES this test used a computed `goto *`,
    // which rule 11o now refuses by name inside its own function.)
    let source = "void bad(void) { do { } }\nvoid subject(void) { return; }";
    let analysis = analyze_legacy_c_translation_unit_selected_partial(
        source,
        "subject",
        &contracts(),
        None,
        (CCompilerDialect::C11, None),
    )
    .unwrap();
    assert_eq!(analysis.summary.status, AnalysisStatus::Unknown);
    assert!(analysis.summary.functions.contains_key("subject"));
    assert!(!analysis.summary.functions.contains_key("bad"));
    assert_eq!(analysis.projection_failures.len(), 1);
}

/// A compiled-out source entry does not block the unit from being analysed:
/// the effective entry falls back to a definition that survives preprocessing,
/// and that definition is analysed and clean.
///
/// **Deliberate pin update, unit E01-TAIL, residual E01-F1-DENOM.** This test
/// previously also asserted the *unit* was `Safe`. It is now `Unknown`: the
/// selected scope carries `hidden`, which the preprocessor removed, so nothing
/// analysed it, and hard invariant 2 forbids publishing a whole-unit `Safe`
/// over a definition the analysis never read. The property this test was really
/// protecting — that a compiled-out *entry selection* does not blind the unit,
/// and that `subject` is still reached and checked — is kept below, now read
/// out of the retained partial summary; and the control immediately after
/// shows the same source without the compiled-out definition is still `Safe`,
/// so the refusal is attributable to the unprojected definition alone.
#[test]
fn source_scope_uses_a_definition_that_survives_preprocessing() {
    if !crate::test_support::clang_available() {
        return;
    }
    let source = "#if 0\nvoid hidden(void) {}\n#endif\nvoid subject(void) { return; }";
    let selected = legacy_c_source_functions(source);
    assert_eq!(selected, vec!["hidden", "subject"]);
    let unit = C11TranslationUnit {
        source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };
    match analyze_unrestricted_c11(&unit, "hidden", &contracts()) {
        Ok(UnrestrictedLegacyResult::Unknown {
            reason,
            partial: Some(summary),
            ..
        }) => {
            // The entry fallback still happened, and `subject` was analysed.
            assert_eq!(summary.entry, "subject");
            assert_eq!(summary.status, AnalysisStatus::Safe);
            assert_eq!(
                summary.functions.keys().collect::<Vec<_>>(),
                vec!["subject"]
            );
            assert!(
                reason.contains("carry no analysed row") && reason.contains("`hidden`"),
                "the withheld Safe must name its ground and the definition: {reason}"
            );
        }
        Err(LegacyCError::ProductionParserUnavailable(_)) => {}
        other => panic!("compiled-out source entry blocked the unit: {other:?}"),
    }

    // Control: the same source without the compiled-out definition. Every
    // selected definition now carries a row, so the unit is `Safe` — the
    // refusal above is the unprojected definition and nothing else.
    let clean = "void subject(void) { return; }";
    let clean_unit = C11TranslationUnit {
        source: clean,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };
    match analyze_unrestricted_c11(&clean_unit, "subject", &contracts()) {
        Ok(UnrestrictedLegacyResult::Safe(certificate)) => {
            assert_eq!(certificate.checked_functions, vec!["subject"]);
        }
        Err(LegacyCError::ProductionParserUnavailable(_)) => {}
        other => panic!("the control unit must still be Safe: {other:?}"),
    }

    assert!(matches!(
        analyze_unrestricted_c11(&unit, "typo", &contracts()),
        Ok(UnrestrictedLegacyResult::Unknown { partial: None, .. })
            | Err(LegacyCError::ProductionParserUnavailable(_))
    ));
}

#[test]
fn unrestricted_gateway_accepts_data_only_translation_units() {
    if !crate::test_support::clang_available() {
        return;
    }
    let unit = C11TranslationUnit {
        source: "const int generated_table[] = { 1, 2, 3 };",
        ..C11TranslationUnit::default()
    };
    match validate_unrestricted_c11(&unit) {
        Ok(preprocessed) => assert!(preprocessed.contains("generated_table")),
        Err(LegacyCError::ProductionParserUnavailable(_)) => {}
        Err(error) => panic!("data-only unit failed the C gateway: {error}"),
    }
}

#[test]
fn aggregate_resource_places_require_an_access_importer() {
    let summary = analyze(
        "struct Pair { void *left; void *right[2]; };\nvoid subject(void) {\n struct Pair p;\n p.left = q_alloc();\n p.right[0] = q_alloc();\n q_free(p.right[0]);\n q_free(p.left);\n}",
    );
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn translation_unit_summary_propagates_callee_defects() {
    let source = "void helper(void) { void *p = q_alloc(); return; }\nvoid subject(void) { helper(); return; }";
    let summary = analyze_legacy_c_translation_unit(source, "subject", &contracts()).unwrap();
    assert_eq!(summary.status, AnalysisStatus::Unsafe);
    assert_eq!(summary.functions["subject"].status, AnalysisStatus::Unknown);
    assert_eq!(summary.functions["helper"].status, AnalysisStatus::Unsafe);
}

#[test]
fn documented_alias_widening_can_only_lose_a_safe_result() {
    let mut source = String::from("void subject(int c) {\n");
    for index in 0..=8 {
        source.push_str(&format!(" void *p{index} = q_alloc();\n"));
    }
    source.push_str(" void *q = p0;\n");
    for index in 1..=8 {
        source.push_str(&format!(" if (c) q = p{index};\n"));
    }
    for index in 0..=8 {
        source.push_str(&format!(" q_free(p{index});\n"));
    }
    source.push_str("}\n");
    let summary = analyze(&source);
    assert_eq!(summary.status, AnalysisStatus::Unknown);
    assert!(has(&summary, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Unsupported { description }
            if description.contains("widened")
    )));
}

#[test]
fn clang_gateway_rejects_invalid_c_before_projection() {
    if !crate::test_support::clang_available() {
        return;
    }
    let source = "void *q_alloc(void); void q_free(void *); void subject(void) { void *p = q_alloc(); q_free(p); }";
    match analyze_legacy_c11(source, "subject", &contracts()) {
        Ok(summary) => assert_eq!(summary.status, AnalysisStatus::Safe),
        Err(LegacyCError::ProductionParserUnavailable(_)) => return,
        Err(error) => panic!("unexpected production parser result: {error}"),
    }
    assert!(matches!(
        analyze_legacy_c11("void subject( {", "subject", &contracts()),
        Err(LegacyCError::ProductionParserRejected(_))
            | Err(LegacyCError::ProductionParserUnavailable(_))
    ));
}

#[test]
fn unrestricted_gateway_certifies_only_fully_checked_safe_summaries() {
    if !crate::test_support::clang_available() {
        return;
    }
    let unit = C11TranslationUnit {
        source: "#define RELEASE(x) q_free(x)\nvoid *q_alloc(void); void q_free(void *); void subject(void) { void *p = q_alloc(); RELEASE(p); }",
        ..C11TranslationUnit::default()
    };
    match analyze_unrestricted_c11(&unit, "subject", &contracts()) {
        Ok(UnrestrictedLegacyResult::Safe(certificate)) => {
            check_legacy_safety_certificate(&certificate).unwrap();
            assert_eq!(certificate.checked_functions, vec!["subject"]);
        }
        Err(LegacyCError::ProductionParserUnavailable(_)) => {}
        other => panic!("unexpected unrestricted-C result: {other:?}"),
    }
}

#[test]
fn unrestricted_projection_gaps_remain_unknown() {
    if !crate::test_support::clang_available() {
        return;
    }
    let unit = C11TranslationUnit {
        source: "int mystery(void); int subject(void) { return mystery(); }",
        ..C11TranslationUnit::default()
    };
    match analyze_unrestricted_c11(&unit, "subject", &contracts()) {
        Ok(UnrestrictedLegacyResult::Unknown { .. })
        | Err(LegacyCError::ProductionParserUnavailable(_)) => {}
        other => panic!("projection gap must remain Unknown: {other:?}"),
    }
}

#[test]
fn unrestricted_gateway_requires_an_explicit_gnu_dialect() {
    if !crate::test_support::clang_available() {
        return;
    }
    let source = "void subject(void) { typeof(1) value = 1; }";
    let strict = C11TranslationUnit {
        source,
        ..C11TranslationUnit::default()
    };
    match analyze_unrestricted_c11(&strict, "subject", &contracts()) {
        Err(LegacyCError::ProductionParserRejected(_)) => {}
        Err(LegacyCError::ProductionParserUnavailable(_)) => return,
        other => panic!("strict C11 unexpectedly admitted `typeof`: {other:?}"),
    }

    let gnu = C11TranslationUnit {
        source,
        dialect: CCompilerDialect::Gnu17,
        ..C11TranslationUnit::default()
    };
    match analyze_unrestricted_c11(&gnu, "subject", &contracts()) {
        Ok(UnrestrictedLegacyResult::Unknown { partial, .. }) => {
            assert!(partial.is_some());
        }
        Err(LegacyCError::ProductionParserUnavailable(_)) => {}
        other => panic!("GNU17 gateway did not reach conservative projection: {other:?}"),
    }
}

/// Deliberate pin update, unit **E01-F1**
/// (`docs/reports/remaining-e01-f1/README.md`).
///
/// This test used to assert that a definition produced by expanding a macro
/// *in the main source* was outside `MainSourceDefinitions` scope, and that
/// `subject` was therefore `Safe`. That was boundary **E01-B1** enshrined as a
/// feature: the expansion happens at a main-source line, so the definition is a
/// main-source definition, and excluding it bought a `Safe` verdict for the
/// rest of the unit. It is now enumerated, analysed by the unmodified analyzer,
/// and — being unmodeled — leaves the unit `Unknown`.
///
/// The property the test was really protecting is boundary **E01-B2**, header
/// scope, and that is kept: the third leg moves the same helper into a real
/// header, where the exclusion is genuine and `subject` is `Safe` again.
///
/// Deliberate pin update, card **SCALAR-STATEMENT-FORMS** (rule 41): the
/// helper's body was `struct Local { int value; };`, a declaration of no
/// object, which rule 41 now lowers to nothing. The helper only has to stay
/// unmodeled, so its body is now an object of an inline union, which every
/// route still refuses (rule 41's `inline-record-object`).
#[test]
fn main_source_scope_excludes_header_bodies_but_not_main_source_expansions() {
    if !crate::test_support::clang_available() {
        return;
    }
    let source = "\
#define HEADER_BODY static void header_helper(void) { union { int value; } local; local.value = 1; }\n\
HEADER_BODY\n\
void *q_alloc(void);\n\
void q_free(void *);\n\
void subject(void) { void *p = q_alloc(); q_free(p); }\n";
    let whole_unit = C11TranslationUnit {
        source,
        ..C11TranslationUnit::default()
    };
    match analyze_unrestricted_c11(&whole_unit, "subject", &contracts()) {
        Ok(UnrestrictedLegacyResult::Unknown { partial, .. }) => {
            let partial = partial.expect("whole-unit projection should be available");
            assert_eq!(
                partial.functions["header_helper"].status,
                AnalysisStatus::Unknown
            );
            assert!(partial.functions.contains_key("subject"));
        }
        Err(LegacyCError::ProductionParserUnavailable(_)) => return,
        other => panic!("expanded helper must prevent a whole-unit proof: {other:?}"),
    }

    let source_only = C11TranslationUnit {
        source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };
    // The raw token scan still misses it — that scan is the enumeration's
    // monotonicity base, not the audited denominator.
    assert_eq!(legacy_c_source_functions(source), vec!["subject"]);
    let inventory = enumerate_source_definitions(&source_only);
    assert_eq!(inventory.definitions(), ["header_helper", "subject"]);
    assert_eq!(inventory.absent_from_raw_scan(), ["header_helper"]);
    match analyze_unrestricted_c11(&source_only, "subject", &contracts()) {
        Ok(UnrestrictedLegacyResult::Unknown { partial, .. }) => {
            let partial = partial.expect("projection should be available");
            assert_eq!(
                partial.functions["header_helper"].status,
                AnalysisStatus::Unknown
            );
        }
        Err(LegacyCError::ProductionParserUnavailable(_)) => {}
        other => panic!("a main-source expansion must not be excluded: {other:?}"),
    }

    // Boundary E01-B2, unchanged: a definition spelled in a real header is out
    // of the audited scope, and the main source still proves.
    let directory = std::env::temp_dir().join(format!(
        "qcore-e01f1-scope-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("e01f1_scope.h"),
        "static void header_helper(void) { union { int value; } local; local.value = 1; }\n",
    )
    .unwrap();
    let header_source = "\
#include \"e01f1_scope.h\"\n\
void *q_alloc(void);\n\
void q_free(void *);\n\
void subject(void) { void *p = q_alloc(); q_free(p); }\n";
    let with_header = C11TranslationUnit {
        source: header_source,
        include_paths: vec![directory.to_string_lossy().into_owned()],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };
    match analyze_unrestricted_c11(&with_header, "subject", &contracts()) {
        Ok(UnrestrictedLegacyResult::Safe(certificate)) => {
            assert_eq!(certificate.checked_functions, vec!["subject"]);
            check_legacy_safety_certificate(&certificate).unwrap();
        }
        Err(LegacyCError::ProductionParserUnavailable(_)) => {}
        other => panic!("source-only proof was blocked by a header body: {other:?}"),
    }
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn source_function_discovery_ignores_block_macros() {
    let source = "\
void subject(void) {\n\
    cfl_list_foreach(item, list) { use(item); }\n\
}\n";
    assert_eq!(legacy_c_source_functions(source), vec!["subject"]);
}

#[test]
fn source_function_discovery_enters_cxx_linkage_blocks() {
    let source = "extern \"C\" {\nvoid first(void) {}\nint second(void) { return 0; }\n}";
    assert_eq!(legacy_c_source_functions(source), vec!["first", "second"]);
}

#[test]
fn internal_definitions_never_receive_an_automatic_neutral_contract() {
    // LC01's rule survives W4: being defined in the translation unit buys a
    // function nothing. A call is modeled only through a declared contract or a
    // custody summary that validated, and each body below defeats validation
    // for a different reason — an unmodeled statement, an unresolved alias, a
    // path-dependent parameter disposition, and recursion carrying an effect.
    // Positive movement from validated summaries is pinned in
    // `compiler/tests/unit/legacy_summary.rs`.
    //
    // The last case was narrowed by card C03-NFR: bare `subject() ` recursion
    // performs no custody event, so the neutral-frame route now validates and
    // publishes the neutral contract for it. Recursion that carries an effect
    // is still refused, which is what this list is about.
    for source in [
        "void helper(void *p) { int a[2] = { 1, 2 }; q_free(p); } void subject(void) { void *p = q_alloc(); helper(p); q_free(p); }",
        "void helper(void) { q_free(missing); } void subject(void) { void *p = q_alloc(); helper(); q_free(p); }",
        "void helper(void *p, int c) { if (c) { q_free(p); } } void subject(void) { void *p = q_alloc(); helper(p, 1); }",
        "void subject(void) { void *p = q_alloc(); subject(); q_free(p); q_free(p); }",
    ] {
        let summary = analyze_legacy_c_translation_unit(source, "subject", &contracts()).unwrap();
        assert_ne!(summary.status, AnalysisStatus::Safe, "{source}");
        assert!(
            summary.functions["subject"]
                .cfg
                .nodes
                .iter()
                .any(|node| matches!(node.instruction, LegacyInstruction::Unknown { .. })),
            "{source}"
        );
    }
}

#[test]
fn lc01_explicit_internal_return_contract_is_preserved() {
    let contracts = fixture_contracts(&[Q_BASE, Q_INTERNAL_MAKE]);
    for (cleanup, expected) in [
        ("", AnalysisStatus::Unsafe),
        ("q_free(p);", AnalysisStatus::Safe),
    ] {
        let source = format!(
            "void *make(void) {{ void *p = q_alloc(); return p; }} void subject(void) {{ void *p = make(); {cleanup} return; }}"
        );
        let summary = analyze_legacy_c_translation_unit(&source, "subject", &contracts).unwrap();
        assert_eq!(summary.status, expected);
        assert!(summary.functions["subject"].cfg.nodes.iter().any(|node| matches!(
            &node.instruction, LegacyInstruction::ContractCall { function, contract, .. }
            if function == "make" && contract.result == ResourceReturnMode::Owned { nullable: false }
        )));
    }
}

#[test]
fn unmodeled_memory_reads_do_not_become_neutral_effects() {
    let mut accepted = Vec::new();
    for (label, setup, tail) in [
        (
            "return dereference",
            "int *p = q_alloc(); q_free(p);",
            "return *p;",
        ),
        (
            "discarded dereference",
            "int *p = q_alloc(); q_free(p);",
            "*p; return 0;",
        ),
        (
            "alias dereference",
            "int *p = q_alloc(); int *alias = p; q_free(p);",
            "return *alias;",
        ),
        (
            "return subscript",
            "int *p = q_alloc(); q_free(p);",
            "return p[0];",
        ),
        (
            "discarded subscript",
            "int *p = q_alloc(); q_free(p);",
            "p[0]; return 0;",
        ),
        (
            "return member",
            "struct Cell *p = q_alloc(); q_free(p);",
            "return p->field;",
        ),
        (
            "discarded member",
            "struct Cell *p = q_alloc(); q_free(p);",
            "p->field; return 0;",
        ),
        (
            "condition dereference",
            "int *p = q_alloc(); q_free(p);",
            "if (*p) { return 1; } return 0;",
        ),
        (
            "condition subscript",
            "int *p = q_alloc(); q_free(p);",
            "if (p[0] == 0) { return 1; } return 0;",
        ),
        (
            "loop member",
            "struct Cell *p = q_alloc(); q_free(p);",
            "while (p->field) { break; } return 0;",
        ),
        (
            "borrowed argument",
            "int *p = q_alloc(); q_free(p);",
            "q_observe(*p); return 0;",
        ),
        (
            "cast dereference",
            "int *p = q_alloc(); q_free(p);",
            "return (int)*p;",
        ),
    ] {
        let source =
            format!("struct Cell {{ int field; }}; int subject(void) {{ {setup} {tail} }}");
        let result = analyze_legacy_c(
            &source,
            "subject",
            &fixture_contracts(&[Q_BASE, Q_RICH_MODES]),
        )
        .unwrap();
        if result.status == AnalysisStatus::Safe {
            accepted.push(label);
        }
    }
    assert!(
        accepted.is_empty(),
        "unmodeled reads were Safe: {accepted:?}"
    );
}

#[test]
fn memory_access_boundary_preserves_identifiable_scalar_expressions() {
    for body in [
        "int subject(int n) { return n * 2 + 1; }",
        "int subject(int n) { n++; if (n > 0) { return n; } return 0; }",
        "int subject(void) { int n = 0; n; return 3 * (4 + 5); }",
    ] {
        assert_eq!(analyze(body).status, AnalysisStatus::Safe, "{body}");
    }
    // A multiplication followed by dereference cannot be confused with a
    // typedef pointer declarator. No symbol-type evidence is available here.
    assert_ne!(
        analyze("int subject(int n) { int *p = q_alloc(); q_free(p); n **p; return 0; }").status,
        AnalysisStatus::Safe
    );
}

#[test]
fn c11_memory_read_projection_and_certificate_recheck_fail_closed() {
    if !crate::test_support::clang_available() {
        return;
    }
    let prefix = "void *q_alloc(void); void q_free(void *);";
    for tail in [
        "return *p;",
        "p[0]; return 0;",
        "if (*p) { return 1; } return 0;",
    ] {
        let source =
            format!("{prefix} int subject(void) {{ int *p = q_alloc(); q_free(p); {tail} }}");
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "subject",
            &contracts(),
        )
        .unwrap();
        // Deliberate pin update, card W43-INDEX-TRAVERSAL: the condition
        // `*p` is now a typed read whose base was released on the reaching
        // path, so it is a `use_after_release` candidate (provisional
        // `Unsafe`) rather than a bare refusal. Never `Safe` either way.
        // Deliberate pin update, card W45-RETURN-EXPRESSION-FAMILIES: `return
        // *p;` in a function returning `int` is that card's scalar-result read,
        // whose one dereference of the bound `p` keeps the same obligation.
        // W46 typed statement paths also resolve the indexed read.
        if tail.starts_with("if") || tail == "return *p;" || tail == "p[0]; return 0;" {
            let UnrestrictedLegacyResult::Unsafe(summary) = &result else {
                panic!("{tail}: {result:?}");
            };
            assert!(
                summary.functions["subject"]
                    .diagnostics
                    .iter()
                    .any(|diagnostic| matches!(
                        diagnostic.kind,
                        LegacyDiagnosticKind::UseAfterRelease { .. }
                    )),
                "{tail}: {result:?}"
            );
            continue;
        }
        assert!(
            matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
            "{tail}: {result:?}"
        );
    }
    let source =
        format!("{prefix} int subject(void) {{ int *p = q_alloc(); q_free(p); return 0; }}");
    let UnrestrictedLegacyResult::Safe(certificate) = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap() else {
        panic!("scalar control must certify")
    };
    for replacement in ["return *p;", "*p; return 0;", "p[0]; return 0;"] {
        let mut forged = certificate.clone();
        forged.preprocessed_source = forged.preprocessed_source.replace("return 0;", replacement);
        assert!(check_legacy_safety_certificate(&forged).is_err());
    }
}

// --------------------------------------------------------------------------
// C02-P-ALIAS: the may-alias pre-pass
// --------------------------------------------------------------------------

/// The pre-pass is deliberately separate from the custody work list. These
/// tests drive it directly over hand-built CFGs, so they measure the dataflow
/// and not the analyzer around it.
fn alias_cfg(nodes: Vec<LegacyCfgNode>) -> LegacyCfg {
    // These hand-built CFGs name no static-storage destination, so every
    // CTWIN-PUBLISH / CTWIN-RESIDUALS fact is empty and the may-alias
    // pre-pass measures exactly what it measured before those cards.
    LegacyCfg::fixture("w", nodes.len() - 1, nodes)
}

fn alias_exit() -> LegacyCfgNode {
    LegacyCfgNode::fixture(LegacyInstruction::NoOp, Vec::new(), 0, true)
}

fn alias_node(instruction: LegacyInstruction, successors: Vec<LegacyNodeId>) -> LegacyCfgNode {
    LegacyCfgNode::fixture(instruction, successors, 1, false)
}

fn alias_release(source: &str) -> LegacyInstruction {
    LegacyInstruction::Release {
        source: source.to_owned(),
    }
}

#[test]
fn the_alias_pre_pass_carries_a_release_forward() {
    // node 2 (entry): release a -> node 1: no-op -> node 0: exit
    let cfg = alias_cfg(vec![
        alias_exit(),
        alias_node(LegacyInstruction::NoOp, vec![0]),
        alias_node(alias_release("a"), vec![1]),
    ]);
    let facts = alias_facts(&cfg);
    assert!(facts[2].released.is_empty(), "entry facts precede the node");
    assert!(facts[1].released.contains("a"));
    assert!(facts[0].released.contains("a"));
}

#[test]
fn the_alias_pre_pass_unions_releases_at_a_join() {
    // 4: branch -> {3: release a, 2: release b} -> 1 -> 0
    let cfg = alias_cfg(vec![
        alias_exit(),
        alias_node(LegacyInstruction::NoOp, vec![0]),
        alias_node(alias_release("b"), vec![1]),
        alias_node(alias_release("a"), vec![1]),
        alias_node(LegacyInstruction::NoOp, vec![3, 2]),
    ]);
    let facts = alias_facts(&cfg);
    assert!(facts[1].released.contains("a") && facts[1].released.contains("b"));
}

#[test]
fn the_alias_pre_pass_intersects_guards_at_a_join() {
    // 3: branch on a != b -> {2: no-op, 1: no-op} -> 0.
    // Only the true edge proves distinctness, so the join drops it.
    let cfg = alias_cfg(vec![
        alias_exit(),
        alias_node(LegacyInstruction::NoOp, vec![0]),
        alias_node(LegacyInstruction::NoOp, vec![0]),
        alias_node(
            LegacyInstruction::BranchOnDistinct {
                left: "a".to_owned(),
                right: "b".to_owned(),
                true_is_distinct: true,
            },
            vec![2, 1],
        ),
    ]);
    let facts = alias_facts(&cfg);
    assert!(
        facts[2].proved_distinct("a", "b"),
        "the distinct edge carries it"
    );
    assert!(
        !facts[1].proved_distinct("a", "b"),
        "the other edge does not"
    );
    assert!(!facts[0].proved_distinct("a", "b"), "the join intersects");
}

#[test]
fn the_alias_pre_pass_drops_a_guard_when_either_name_is_rebound() {
    for rebound in ["a", "b"] {
        let cfg = alias_cfg(vec![
            alias_exit(),
            alias_node(
                LegacyInstruction::Acquire {
                    destination: rebound.to_owned(),
                    site: 0,
                },
                vec![0],
            ),
            alias_node(LegacyInstruction::NoOp, vec![0]),
            alias_node(
                LegacyInstruction::BranchOnDistinct {
                    left: "a".to_owned(),
                    right: "b".to_owned(),
                    true_is_distinct: true,
                },
                vec![1, 2],
            ),
        ]);
        let facts = alias_facts(&cfg);
        assert!(facts[1].proved_distinct("a", "b"), "before the rebinding");
        assert!(
            !facts[0].proved_distinct("a", "b"),
            "rebinding `{rebound}` drops the guard"
        );
    }
}

#[test]
fn the_alias_pre_pass_keeps_a_release_across_a_rebinding_of_that_name() {
    let cfg = alias_cfg(vec![
        alias_exit(),
        alias_node(
            LegacyInstruction::Acquire {
                destination: "a".to_owned(),
                site: 0,
            },
            vec![0],
        ),
        alias_node(alias_release("a"), vec![1]),
    ]);
    let facts = alias_facts(&cfg);
    assert!(
        facts[0].released.contains("a"),
        "rebinding a released name does not resurrect the object"
    );
}

#[test]
fn only_a_released_position_of_a_contracted_call_records_a_release() {
    let modes = [
        (ResourceParameterMode::Released { nullable: false }, true),
        (ResourceParameterMode::Consumed { nullable: false }, false),
        (ResourceParameterMode::Borrowed, false),
        (ResourceParameterMode::Owned { nullable: false }, false),
    ];
    for (mode, expected) in modes {
        let instruction = LegacyInstruction::ContractCall {
            function: "f".to_owned(),
            destination: None,
            arguments: vec![Some("a".to_owned())],
            contract: ResourceFunctionContract::new([mode], ResourceReturnMode::None),
            produced_sites: Vec::new(),
            aggregate_reads: Vec::new(),
            aggregate_consumed: Vec::new(),
            aggregate_addresses: Vec::new(),
            alias_reads: Vec::new(),
            nested: Vec::new(),
            container: None,
            retention: None,
            scalar_actuals: Vec::new(),
            reallocation_reads: Vec::new(),
            member_release_actuals: Vec::new(),
            characterised_touched: None,
            borrowed_actual_bases: Vec::new(),
        };
        assert_eq!(
            released_names(&instruction) == vec!["a"],
            expected,
            "{mode:?} must{} record a release",
            if expected { "" } else { " not" }
        );
    }
}

#[test]
fn an_indirect_release_place_records_no_release() {
    let instruction = LegacyInstruction::Release {
        source: "p->field".to_owned(),
    };
    assert!(
        released_names(&instruction).is_empty(),
        "a member place is not a name this rule relates"
    );
}

#[test]
fn scalar_increments_never_leave_a_stale_zero_branch_fact() {
    for mutation in [
        "n++",
        "++n",
        "n--",
        "--n",
        "++(n)",
        "((n))--",
        "n = !0",
        "n += 1",
        "n = 1 + 2",
    ] {
        let summary = analyze(&format!(
            "void subject(void) {{ int n = 0; {mutation}; if (n) {{ void *p = q_alloc(); }} }}"
        ));
        assert!(
            has(&summary, |kind| matches!(
                kind,
                LegacyDiagnosticKind::Leak { .. }
            )),
            "{mutation}: {:?}",
            summary.diagnostics
        );
        let clean = analyze(&format!(
            "void subject(void) {{ int n = 0; {mutation}; void *p = q_alloc(); q_free(p); }}"
        ));
        assert_eq!(
            clean.status,
            AnalysisStatus::Safe,
            "{mutation}: {:?}",
            clean.diagnostics
        );
    }
}

#[test]
fn scalar_assignment_effects_survive_unrelated_condition_frames() {
    for mutation in ["n = !0", "n = ON", "n = s->value", "n += s->value"] {
        let source = format!(
            "enum flag {{ ON = 1 }}; struct scalar {{ int value; }}; void subject(struct scalar *s) {{ int n = 0; {mutation}; if (external()) {{ }} if (n) {{ void *p = q_alloc(); }} }}"
        );
        let summary = analyze(&source);
        assert!(
            has(&summary, |kind| matches!(
                kind,
                LegacyDiagnosticKind::Leak { .. }
            )),
            "{mutation}: {:?}",
            summary.diagnostics
        );
    }
    for expression in ["n = 1", "n += 1", "n >>= 1", "n = (m = 1)"] {
        let summary = analyze(&format!(
            "void subject(void) {{ int n = 0; int m = 0; if ({expression}) {{ }} if (n) {{ void *p = q_alloc(); }} }}"
        ));
        // Card W43-INDEX-TRAVERSAL-CONDITION-WRITE reads some of these writes
        // exactly and then reports no refusal; the leak behind the written
        // value is reported either way.
        assert!(
            has(&summary, |kind| matches!(
                kind,
                LegacyDiagnosticKind::Leak { .. }
            )),
            "{expression}: {:?}",
            summary.diagnostics
        );
    }
}

#[test]
fn increment_side_effects_outside_the_unary_scalar_statement_remain_refused() {
    // Deliberate pin update, card CG02-ELABORATION-CORE (rule 10s): the
    // elaborator lowers these increments to a `ForgetScalar` of `n` sequenced
    // before the value's consumer, so no stale branch fact survives
    // (AOM-POISON-NOOP-INCREMENT's concern) and each is admitted.
    for body in [
        "int n = 0; int m = 0; m = n++;",
        "int n = 0; if (n++) {}",
        "int n = 0; while (n++) {}",
        "int n = 0; for (; n++; ) {}",
        "int n = 0; do {} while (n++);",
        "int n = 0; switch(n++) { default: break; }",
        "int n = 0; return n++;",
    ] {
        let summary = analyze(&format!("int subject(void) {{ {body} }}"));
        assert_eq!(
            summary.status,
            AnalysisStatus::Safe,
            "{body}: {:?}",
            summary.diagnostics
        );
    }
    // A call whose actual carries the increment keeps its refusal (CG03).
    let summary = analyze("int subject(void) { int n = 0; consume(n++); }");
    assert_ne!(summary.status, AnalysisStatus::Safe);
    assert!(
        has(&summary, |kind| matches!(
            kind,
            LegacyDiagnosticKind::Unsupported { .. }
        )),
        "{:?}",
        summary.diagnostics
    );
    // Deliberate pin update, card W43-INDEX-TRAVERSAL. `p++` on a declared
    // `char *` is now a modeled pointer step. It refuses because it steps the
    // allocation's only name (`unknown_alias`), and releasing the stepped
    // pointer is an `invalid_release` candidate: `p` no longer holds the value
    // the allocator returned. Stronger than the refusal it replaces, and still
    // never `Safe`.
    let body = "char *p = q_alloc(); p++; q_free(p);";
    let summary = analyze(&format!("int subject(void) {{ {body} }}"));
    assert_eq!(summary.status, AnalysisStatus::Unsafe, "{body}");
    assert!(
        has(&summary, |kind| matches!(
            kind,
            LegacyDiagnosticKind::UnknownAlias { variable } if variable == "p"
        )) && has(&summary, |kind| matches!(
            kind,
            LegacyDiagnosticKind::InvalidRelease { .. }
        )),
        "{body}: {:?}",
        summary.diagnostics
    );
}

#[test]
fn complete_refused_control_expressions_preserve_unwritten_automatic_bindings() {
    for expression in [
        "if (opaque()) {}",
        "while (opaque()) { break; }",
        "for (; opaque(); ) { break; }",
        "do {} while (opaque());",
        "switch (opaque()) { default: break; }",
        "switch (0) { case sizeof(struct Pair): break; }",
    ] {
        let summary = analyze(&format!(
            "struct Pair {{ int x; }}; void subject(void) {{ void *p = q_alloc(); {expression} q_free(p); q_free(p); }}"
        ));
        assert!(
            has(&summary, |kind| matches!(
                kind,
                LegacyDiagnosticKind::Unsupported { .. }
            )),
            "{expression}"
        );
        assert!(
            has(&summary, |kind| matches!(
                kind,
                LegacyDiagnosticKind::DoubleRelease { .. }
            )),
            "{expression}: {:?}",
            summary.diagnostics
        );
        assert!(
            !has(
                &summary,
                |kind| matches!(kind, LegacyDiagnosticKind::UnknownAlias { variable } if variable == "p")
            ),
            "{expression}"
        );
    }
    let returned = analyze("int subject(void) { void *p = q_alloc(); return opaque(); }");
    assert!(has(&returned, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Unsupported { .. }
    )));
    assert!(has(&returned, |kind| matches!(
        kind,
        LegacyDiagnosticKind::Leak { .. }
    )));
}

#[test]
fn refused_control_expressions_still_poison_written_or_reachable_slots() {
    for (setup, expression) in [
        ("", "if ((p = opaque())) {}"),
        ("", "if (++(p)) {}"),
        ("", "if (--((p))) {}"),
        ("", "if (((p))++) {}"),
        ("void **slot = &p;", "if (opaque(slot)) {}"),
    ] {
        let summary = analyze(&format!(
            "void subject(void) {{ char *p = q_alloc(); {setup} {expression} q_free(p); }}"
        ));
        assert!(
            has(
                &summary,
                |kind| matches!(kind, LegacyDiagnosticKind::UnknownAlias { variable } if variable == "p")
            ),
            "{expression}: {:?}",
            summary.diagnostics
        );
        assert_ne!(summary.status, AnalysisStatus::Safe);
    }
    for declaration in ["void *p;", "static void *p;"] {
        let source = if declaration.starts_with("static") {
            format!(
                "void subject(void) {{ {declaration} p = q_alloc(); if (opaque()) {{}} q_free(p); }}"
            )
        } else {
            format!(
                "{declaration} void subject(void) {{ p = q_alloc(); if (opaque()) {{}} q_free(p); }}"
            )
        };
        assert_ne!(analyze(&source).status, AnalysisStatus::Safe);
    }
    let malformed = analyze("void subject(void) { void *p = q_alloc(); goto missing; q_free(p); }");
    assert!(has(
        &malformed,
        |kind| matches!(kind, LegacyDiagnosticKind::UnknownAlias { variable } if variable == "p")
    ));
}

#[test]
fn joined_lookup_and_acquisition_release_only_the_conditional_known_site() {
    for release in ["q_free(p);", "void *r = p; q_free(r);"] {
        let source = format!(
            "extern void *external; void subject(void) {{ void *p = external; if (!p) {{ p = q_maybe_alloc(); if (!p) return; }} {release} }}"
        );
        let summary = analyze_legacy_c(
            &source,
            "subject",
            &fixture_contracts(&[Q_BASE, Q_NULLABLE]),
        )
        .unwrap();
        assert_eq!(
            summary.status,
            AnalysisStatus::Unknown,
            "{:?}",
            summary.diagnostics
        );
        assert!(has(&summary, |kind| matches!(
            kind,
            LegacyDiagnosticKind::UnknownAlias { .. }
        )));
        assert!(
            summary
                .exits
                .iter()
                .flat_map(|exit| &exit.sites)
                .any(|site| site.disposition == SiteDisposition::Released),
            "{release}: {:?}",
            summary.exits
        );
        assert!(
            !summary
                .exits
                .iter()
                .flat_map(|exit| &exit.sites)
                .any(|site| site.disposition == SiteDisposition::Mixed),
            "{release}: {:?}",
            summary.exits
        );
    }
}

#[test]
fn an_overwritten_live_acquisition_is_not_a_conditional_lookup_acquisition() {
    for body in [
        "void *p = q_maybe_alloc(); if (!p) return; if (flag) p = external; if (!p) return; q_free(p);",
        "void *p = external; if (flag) { p = q_maybe_alloc(); if (!p) return; } q_free(p);",
        "void *p = external; if (!p) { p = q_maybe_alloc(); if (!p) return; } p = external; if (!p) return; q_free(p);",
        // Card JOINED-PROVENANCE-CYCLES moved the fourth body of this table —
        // the same shape with a trailing `while` that rebinds nothing — into
        // `a_cycle_beside_an_off_cycle_acquisition_still_settles_the_release`.
        // It was pinned here by the wave-31 card that introduced the acyclic
        // pre-pass, to record that a cyclic CFG derived no facts at all; that
        // restriction is what this card lifts, so the pin is updated
        // deliberately rather than weakened. An overwrite still refuses, which
        // is what this test is named for and what the three bodies above check.
    ] {
        let source = format!("extern void *external; void subject(int flag) {{ {body} }}");
        let summary = analyze_legacy_c(
            &source,
            "subject",
            &fixture_contracts(&[Q_BASE, Q_NULLABLE]),
        )
        .unwrap();
        assert_ne!(summary.status, AnalysisStatus::Safe, "{body}");
        assert!(
            summary
                .exits
                .iter()
                .flat_map(|exit| &exit.sites)
                .any(|site| site.disposition == SiteDisposition::Mixed),
            "{body}: {:?}",
            summary.exits
        );
    }
}

#[test]
fn a_cycle_beside_an_off_cycle_acquisition_still_settles_the_release() {
    // Card JOINED-PROVENANCE-CYCLES. The acquisition runs at most once — its
    // node lies on no cycle — and nothing on the back edge rebinds `p`, so `p`
    // denotes the site on every path on which the site exists. Before this card
    // the function declined for carrying a back edge anywhere at all.
    for body in [
        "void *p = external; if (!p) { p = q_maybe_alloc(); if (!p) return; } while (flag) { flag = 0; } q_free(p);",
        "while (flag) { flag = 0; } void *p = external; if (!p) { p = q_maybe_alloc(); if (!p) return; } q_free(p);",
    ] {
        let source = format!("extern void *external; void subject(int flag) {{ {body} }}");
        let summary = analyze_legacy_c(
            &source,
            "subject",
            &fixture_contracts(&[Q_BASE, Q_NULLABLE]),
        )
        .unwrap();
        // The lookup's identity refusal is retained: this settles a
        // disposition, it does not resolve an identity (constraint 10b).
        assert_eq!(
            summary.status,
            AnalysisStatus::Unknown,
            "{body}: {:?}",
            summary.diagnostics
        );
        assert!(
            has(&summary, |kind| matches!(
                kind,
                LegacyDiagnosticKind::UnknownAlias { .. }
            )),
            "{body}"
        );
        assert!(
            summary
                .exits
                .iter()
                .flat_map(|exit| &exit.sites)
                .any(|site| site.disposition == SiteDisposition::Released),
            "{body}: {:?}",
            summary.exits
        );
        assert!(
            !summary
                .exits
                .iter()
                .flat_map(|exit| &exit.sites)
                .any(|site| site.disposition == SiteDisposition::Mixed),
            "{body}: {:?}",
            summary.exits
        );
    }
}

#[test]
fn an_acquisition_inside_a_cycle_derives_no_conditional_fact() {
    // The eligibility rule, and the arm that keeps the cyclic extension
    // fail-closed: a site created inside a loop stands for one abstract
    // resource per *site* and not per dynamic object, so a per-site identity
    // fact would not be a statement about one of them. Such a site declines.
    for body in [
        "void *p = external; while (flag) { if (!p) { p = q_maybe_alloc(); if (!p) return; } flag = 0; } q_free(p);",
        "void *p = external; while (flag) { p = q_maybe_alloc(); if (!p) return; flag = 0; } q_free(p);",
    ] {
        let source = format!("extern void *external; void subject(int flag) {{ {body} }}");
        let summary = analyze_legacy_c(
            &source,
            "subject",
            &fixture_contracts(&[Q_BASE, Q_NULLABLE]),
        )
        .unwrap();
        assert_ne!(summary.status, AnalysisStatus::Safe, "{body}");
        assert!(
            !summary
                .exits
                .iter()
                .flat_map(|exit| &exit.sites)
                .any(|site| site.disposition == SiteDisposition::Released),
            "{body}: {:?}",
            summary.exits
        );
    }
}

#[test]
fn unknown_identity_null_refinement_never_erases_a_resource() {
    for targets in [BTreeSet::new(), BTreeSet::from([1]), BTreeSet::from([1, 2])] {
        let mut state = AbstractState::default();
        state.resources.insert(1, LIVE);
        state.resources.insert(2, RELEASED);
        state.pointers.insert(
            "p".into(),
            AbstractPointer {
                targets,
                unknown: true,
                may_be_null: true,
                derivation: Derivation::Identity,
            },
        );
        let before = state.clone();
        assert!(matches!(
            refine_pointer_null(&mut state, "p", false),
            PointerRefinement::Unknown
        ));
        assert_eq!(state.resources, before.resources);
        assert!(state.pointers["p"].unknown);
        assert!(!state.pointers["p"].may_be_null);
        assert!(matches!(
            refine_pointer_null(&mut state, "p", true),
            PointerRefinement::Unknown
        ));
        assert_eq!(state.resources, before.resources);
        assert!(state.pointers["p"].targets.is_empty());
    }
}

/// Card VA-LOOP-AND-POINTER-ARG (rule 12c): the `va_arg` pointer binding is
/// the Lean `vaArgBinding := ⟨[], true, true⟩` of
/// `proof/QCore/VariadicConditions.lean` (no target, unknown, derived): never
/// accused at a release, and a null test narrows the binding alone.
#[test]
fn valoop_the_va_arg_pointer_binding_is_the_lean_vector() {
    let lean = include_str!("../../../../proof/QCore/VariadicConditions.lean");
    assert!(lean.contains("def vaArgBinding : Binding := ⟨[], true, true⟩"));
    let binding = derive_pointer(None, DerivedExtent::Exact, true, false);
    assert!(binding.targets.is_empty() && binding.unknown);
    assert!(matches!(binding.derivation, Derivation::Derived { .. }));
    for mode in [
        ResourceParameterMode::Released { nullable: true },
        ResourceParameterMode::Released { nullable: false },
    ] {
        assert!(!derived_release_is_accusable(mode, &binding));
    }
    let mut state = AbstractState::default();
    state.resources.insert(1, LIVE);
    state.pointers.insert("p".into(), binding);
    let before = state.resources.clone();
    assert!(matches!(
        refine_pointer_null(&mut state, "p", false),
        PointerRefinement::Refined
    ));
    assert!(matches!(
        refine_pointer_null(&mut state, "p", true),
        PointerRefinement::Refined
    ));
    assert_eq!(state.resources, before);
    assert!(state.pointers["p"].targets.is_empty());
}

#[test]
fn scalar_mutation_and_conditional_release_are_rederived_through_clang() {
    if !crate::test_support::clang_available() {
        return;
    }
    let safe_source = "void *q_alloc(void); void q_free(void *); void subject(void) { int n = 0; n++; if (n) { void *p = q_alloc(); q_free(p); } }";
    let safe_unit = C11TranslationUnit {
        source: safe_source,
        ..C11TranslationUnit::default()
    };
    let UnrestrictedLegacyResult::Safe(certificate) =
        analyze_unrestricted_c11(&safe_unit, "subject", &contracts()).unwrap()
    else {
        panic!("scalar cleanup must certify")
    };
    check_legacy_safety_certificate(&certificate).unwrap();
    let leaky_source = safe_source.replace("q_alloc(); q_free(p);", "q_alloc();");
    let leaky_unit = C11TranslationUnit {
        source: &leaky_source,
        ..C11TranslationUnit::default()
    };
    assert!(!matches!(
        analyze_unrestricted_c11(&leaky_unit, "subject", &contracts()).unwrap(),
        UnrestrictedLegacyResult::Safe(_)
    ));
    let source = "extern void *external; void *q_maybe_alloc(void); void q_free(void *); void subject(void) { void *p = external; if (!p) { p = q_maybe_alloc(); if (!p) return; } q_free(p); }";
    let unit = C11TranslationUnit {
        source,
        ..C11TranslationUnit::default()
    };
    let UnrestrictedLegacyResult::Unknown {
        partial: Some(summary),
        ..
    } = analyze_unrestricted_c11(&unit, "subject", &fixture_contracts(&[Q_BASE, Q_NULLABLE]))
        .unwrap()
    else {
        panic!("lookup identity must remain Unknown")
    };
    assert!(
        summary
            .functions
            .get("subject")
            .unwrap()
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Released)
    );
}

#[test]
fn conditional_provenance_excludes_shadowed_and_address_taken_names() {
    for body in [
        "void *p = external; if (!p) { void *p = q_maybe_alloc(); if (!p) return; } q_free(p);",
        "void *p = external; void **slot = &p; if (!p) { p = q_maybe_alloc(); if (!p) return; } q_free(p);",
    ] {
        let source = format!("extern void *external; void subject(void) {{ {body} }}");
        let summary = analyze_legacy_c(
            &source,
            "subject",
            &fixture_contracts(&[Q_BASE, Q_NULLABLE]),
        )
        .unwrap();
        assert!(!summary.cfg.conditional_names.contains("p"));
        assert!(
            !summary
                .exits
                .iter()
                .flat_map(|exit| &exit.sites)
                .any(|site| site.disposition == SiteDisposition::Released),
            "{body}: {:?}",
            summary.exits
        );
        assert_ne!(summary.status, AnalysisStatus::Safe);
    }
}

/// Card **C-GATEWAY-RETURN-CALL-W4**: a declined return-call probe leaves the
/// parser's site counter exactly where it found it.
///
/// The admission asks `Parser::classify_simple` to classify a synthetic
/// `PLACE = <expression>` and then *inspects* the answer, so that one existing
/// lookup decides which contract is in force. `classify_simple`'s only mutation
/// of the parser is `next_site`, so a probe whose answer the rule declines
/// restores it — otherwise every `return` this card refuses would silently
/// renumber the sites of the acquisitions that follow it, and site numbering is
/// certificate identity.
///
/// The observable is that the sites a body uses are exactly `0..n`. The probe
/// here is a `Reallocated` result, which this card refuses, placed on an
/// **early** `return` so that an unrestored counter would leave site 0 unused
/// and shift both later acquisitions up. Mutating the restore away turns this
/// assertion red, which is what makes it evidence rather than decoration.
#[test]
fn a_declined_return_call_probe_restores_the_site_counter() {
    let source = "void *q_alloc(void); void q_free(void *); \
                  void *q_realloc(void *p, __SIZE_TYPE__ size); \
                  void *subject(void *p, int c) { \
                      if (c) { return q_realloc(p, 8); } \
                      void *a = q_alloc(); q_free(a); return q_alloc(); }";
    let tokens = tokenize(source);
    let cfg = build_function_cfg(&tokens, "subject", &fixture_contracts(&[Q_BASE, Q_REALLOC]))
        .expect("the fixture projects");
    let mut sites = cfg
        .nodes
        .iter()
        .flat_map(|node| match &node.instruction {
            LegacyInstruction::Acquire { site, .. } => vec![*site],
            LegacyInstruction::ContractCall { produced_sites, .. } => produced_sites.clone(),
            _ => Vec::new(),
        })
        .collect::<Vec<_>>();
    sites.sort_unstable();
    sites.dedup();
    assert!(!sites.is_empty(), "the fixture must allocate sites at all");
    assert_eq!(
        sites,
        (0..sites.len()).collect::<Vec<_>>(),
        "a declined return-call probe must not consume a site: {sites:?}"
    );
}

/// Card W44-ASSIGNMENT-DESTINATION-SUFFIX-PLACE: the destination reader names
/// a suffix only when it is the whole left-hand side or follows a declarator
/// prefix; every other left-hand side with a place-spelling suffix names a
/// sub-object and is recognised as one.
#[test]
fn a_destination_is_the_whole_left_hand_side_or_a_declared_object() {
    let named = |source: &str| {
        let texts = source.split_whitespace().collect::<Vec<_>>();
        (
            direct_assignment_destination(&texts),
            names_a_sub_object(&texts),
        )
    };
    for (source, expected) in [
        ("name", "name"),
        ("( name )", "name"),
        ("p - > f", "p->f"),
        ("s . a . b", "s.a.b"),
        ("a [ 0 ]", "a[0]"),
        ("* out", "*out"),
        ("char * name", "name"),
        ("struct x_rec * const r", "r"),
        ("char * a , * name", "name"),
        ("int a [ 3 ]", "a[3]"),
    ] {
        assert_eq!(
            named(source),
            (Some(expected.to_owned()), false),
            "{source}"
        );
    }
    for source in [
        "recs [ i ] . name",
        "( * pp ) - > name",
        "( ( T * ) p ) - > u16",
        "f ( x ) - > name",
        "( & s ) - > str",
        "a - > b [ i ] . c",
        "x_note ( p , i",
    ] {
        assert_eq!(named(source), (None, true), "{source}");
    }
    // Neither named nor a sub-object: no suffix spells a place at all.
    for source in ["a [ i ]", "* p - > f", "* * p"] {
        assert_eq!(named(source), (None, false), "{source}");
    }
}

/// Card W44-ASSIGNMENT-DESTINATION-SUFFIX-PLACE: the protected-formal alias
/// closure is a candidate inventory in which a larger set only protects more,
/// so it keeps the pre-card suffix reader. `recs[i].q = p` still relates `q`
/// and `p`, and the formal `q` stays protected once `p` is released.
#[test]
fn the_protected_alias_closure_keeps_the_suffix_reader() {
    let source = "void subject(char *p, char *q, int i) { struct r { char *q; } recs[2]; \
                  recs[i].q = p; q_free(p); }";
    let tokens = tokenize(source);
    let (body_start, _) = find_function_body(&tokens, "subject").expect("the body");
    let parameters = function_parameters(&tokens, "subject").expect("the parameters");
    let protected =
        protected_resource_formals(&tokens, body_start, "subject", &parameters, &contracts());
    assert!(protected.contains("p"), "{protected:?}");
    assert!(protected.contains("q"), "{protected:?}");
}

/// Card GLP-1: single-source `decision-vectors/1` bindings for gateway rules
/// 5, 5a, 5d, 5e and 5f, exercising the real Rust gateway functions on every
/// admitted and refused arm.
mod glp1_decision_vectors {
    use super::*;
    use crate::decision_vectors;

    fn read_typed(
        source: &str,
        function: &str,
        contracts: &ResourceContracts,
    ) -> (
        crate::typed_field_access::TypedAccessModel,
        crate::typed_field_access::FunctionTypes,
        crate::borrowed_actual::UntrackedBases,
    ) {
        let tokens = tokenize(source);
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let model = crate::typed_field_access::TypedAccessModel::read(&texts);
        let (body_start, body_end) = find_function_body(&tokens, function)
            .and_then(|(start, _)| matching(&tokens, start, "{", "}").map(|end| (start, end)))
            .expect("function body");
        let params = function_parameters(&tokens, function).unwrap_or_default();
        let protected =
            protected_resource_formals(&tokens, body_start, function, &params, contracts);
        let body = tokens[body_start + 1..body_end]
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let param_texts = function_parameter_tokens(&tokens, function).unwrap_or_default();
        let types =
            crate::typed_field_access::FunctionTypes::read(&model, &param_texts, &body, &protected);
        let bases = crate::borrowed_actual::untracked_bases(
            &body,
            &BTreeSet::new(),
            contracts,
            &protected,
            &model,
            &types,
        );
        (model, types, bases)
    }

    fn function_parameter_tokens<'a>(tokens: &'a [Token], function: &str) -> Option<Vec<&'a str>> {
        let (body_start, _) = find_function_body(tokens, function)?;
        let close = body_start.checked_sub(1)?;
        if tokens.get(close)?.text != ")" {
            return None;
        }
        let mut depth = 0usize;
        let mut open = None;
        for index in (0..=close).rev() {
            match tokens[index].text.as_str() {
                ")" => depth += 1,
                "(" => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        open = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let open = open?;
        Some(
            tokens[open + 1..close]
                .iter()
                .map(|token| token.text.as_str())
                .collect(),
        )
    }

    #[test]
    fn rule_5_scalar_noop_alias_read_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../vectors/scalar_noop_alias_read.vectors.json"
        ));
        let mut harness = vf.harness();
        let c = contracts();
        let results = harness.assert_table(
            "whitelist",
            |row| {
                let base_never_bound = row.bool("base_never_bound");
                let record_ptr = row.bool("record_ptr");
                let scalar_field = row.bool("scalar_field");
                let has_call = row.bool("has_call");

                let source = match (base_never_bound, record_ptr) {
                    (true, true) => {
                        "struct r { int x; void *p; }; void subject(struct r *r) { int v = 0; }"
                    }
                    (true, false) => {
                        "struct r { int x; void *p; }; void subject(struct r r) { int v = 0; }"
                    }
                    (false, _) => {
                        "struct r { int x; void *p; }; void subject(void) { struct r *r = q_alloc(); q_free(r); }"
                    }
                };
                let (model, types, _) = read_typed(source, "subject", &c);
                let stmt = match (record_ptr, scalar_field, has_call) {
                    (true, true, false) => "r->x = 1",
                    (false, true, false) => "r.x = 1",
                    (true, false, false) => "r->p = 0",
                    (false, false, false) => "r.p = 0",
                    (true, true, true) => "r->x = f()",
                    (false, true, true) => "r.x = f()",
                    (true, false, true) => "r->p = f()",
                    (false, false, true) => "r.p = f()",
                };
                let stmt_tokens = tokenize(stmt);
                let stmt_texts = stmt_tokens
                    .iter()
                    .map(|token| token.text.as_str())
                    .collect::<Vec<_>>();
                let outcome = if contains_call(&stmt_tokens) {
                    "refused"
                } else {
                    match crate::typed_field_access::scalar_field_noop_pointer_bases(
                        &stmt_texts,
                        &model,
                        &types,
                    ) {
                        None => "refused",
                        Some(bases) if bases.is_empty() => "admittedDirect",
                        Some(_) => "admittedPointerBase",
                    }
                };
                outcome.to_owned()
            },
            |row| row.expected_str().to_owned(),
        );
        assert_eq!(results.len(), 5);
        harness.finish();
    }

    #[test]
    fn rule_5a_type_query_and_scalar_forget_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../vectors/type_query_and_scalar_forget.vectors.json"
        ));
        let mut harness = vf.harness();
        let c = contracts();
        let q_results = harness.assert_table(
            "type_query_operand",
            |row| {
                let readable = row.bool("readable");
                let is_sizeof = row.bool("is_sizeof");
                let parenthesised = row.bool("parenthesised");
                let scalar_type_name = row.bool("scalar_type_name");
                let declared_scalar_name = row.bool("declared_scalar_name");

                let source = if readable {
                    "void subject(void) { int n = 0; }"
                } else {
                    // A nested declarator makes FunctionTypes unreadable.
                    "void subject(void) { int (*a)[2]; int n = 0; }"
                };
                let (model, types, _) = read_typed(source, "subject", &c);
                assert_eq!(types.is_readable(), readable);
                let op = if is_sizeof { "sizeof" } else { "_Alignof" };
                let expr = match (parenthesised, scalar_type_name, declared_scalar_name) {
                    (true, true, _) => format!("{op}(int)"),
                    (true, false, true) => format!("{op}(n)"),
                    (true, false, false) => format!("{op}(void *)"),
                    (false, _, true) => format!("{op} n"),
                    (false, true, false) => format!("{op} int"),
                    (false, false, false) => format!("{op} p"),
                };
                let expr_tokens = tokenize(&expr);
                let expr_texts = expr_tokens
                    .iter()
                    .map(|token| token.text.as_str())
                    .collect::<Vec<_>>();
                let res = crate::type_query::scalar_operands(&expr_texts, &model, &types);
                if let Some(ref out) = res {
                    assert_eq!(out.as_slice(), &["1"], "admitted query yields marker `1`");
                }
                res.is_some()
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(q_results.len(), 8);

        let m_results = harness.assert_table(
            "scalar_mutation",
            |row| {
                let declared_scalar = row.bool("declared_scalar");
                let standalone_unary_inc_dec = row.bool("standalone_unary_inc_dec");
                let single_simple_assign = row.bool("single_simple_assign");
                let multiple_writes = row.bool("multiple_writes");
                let expr_position_mutation = row.bool("expr_position_mutation");

                let stmt = if !declared_scalar {
                    "p++;"
                } else if multiple_writes {
                    "n = (m = 1) + (m = 2);"
                } else if expr_position_mutation {
                    "n = (m = 1) + (n++);"
                } else if standalone_unary_inc_dec {
                    "n++;"
                } else if single_simple_assign {
                    "n = !0;"
                } else {
                    "n = (m = 1) + (n++);"
                };
                let source =
                    format!("int subject(void *p) {{ int n = 0; int m = 0; {stmt} return 0; }}");
                let summary = analyze_legacy_c(&source, "subject", &c).unwrap();
                match summary.status {
                    AnalysisStatus::Safe => "forgetScalar".to_owned(),
                    _ => "refused".to_owned(),
                }
            },
            |row| row.expected_str().to_owned(),
        );
        assert_eq!(m_results.len(), 5);
        harness.finish();
    }

    #[test]
    fn rule_5d_branch_condition_call_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../vectors/branch_condition_call.vectors.json"
        ));
        let mut harness = vf.harness();
        let c = fixture_contracts(&[
            Q_BASE,
            (
                "b02_vec.qv",
                "module contract;\nextern fn b02_probe(p: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(p);\n    ensures normal resource_return_none();\n};\n",
            ),
            // Card FQ-54: the descriptor surface the descriptor rows read.
            (
                "descriptor_generic.qcore",
                include_str!("../fixtures/contracts/descriptor_generic.qv"),
            ),
        ]);
        let results = harness.assert_table(
            "admits",
            |row| {
                let frequency = row.str("frequency");
                let externally_declared = row.bool("externally_declared");
                let call_modeled = row.bool("call_modeled");
                let residual_neutral = row.bool("residual_neutral");
                // Card FQ-54: the residual names a tracked descriptor.
                let carries_descriptor = row.bool("residual_carries_descriptor");

                let callee = if !call_modeled {
                    "unmodeled_call"
                } else if !externally_declared {
                    "local_probe"
                } else {
                    "b02_probe"
                };
                let cond = match (frequency, residual_neutral) {
                    ("exactlyOnce", true) if carries_descriptor => format!("{callee}(p) == fd"),
                    ("exactlyOnce", true) => format!("{callee}(p) == 0"),
                    // `*(q + 1)` is read since W43-CONDITION-CALL-INDIRECT-ARG;
                    // a write in the residual is never neutral.
                    ("exactlyOnce", false) => format!("{callee}(p) == (*q = 1)"),
                    ("shortCircuit", _) => format!("flag && {callee}(p) == 0"),
                    ("conditional", _) => format!("flag ? {callee}(p) : 0"),
                    ("typeOperator", _) => format!("sizeof({callee}(p))"),
                    ("multipleCalls", _) => format!("{callee}(p) + {callee}(p)"),
                    other => panic!("unexpected frequency/residual: {other:?}"),
                };
                let local_def = if !externally_declared {
                    "int local_probe(void *x) { return 0; }\n"
                } else {
                    ""
                };
                // Card FQ-54: the descriptor rows hold one guarded, closed
                // descriptor; with a descriptor-free residual the same body
                // certifies (`a_descriptor_free_residual_beside_a_descriptor_certifies`).
                let source = if carries_descriptor {
                    format!(
                        "{local_def}int subject(int flag, int *q) {{\n  void *p = q_alloc();\n  int fd = k_open(\"x\");\n  if (fd < 0) {{ q_free(p); return 0; }}\n  if ({cond}) {{ k_close(fd); q_free(p); return 1; }}\n  k_close(fd);\n  q_free(p);\n  return 0;\n}}"
                    )
                } else {
                    format!(
                        "{local_def}int subject(int flag, int *q) {{\n  void *p = q_alloc();\n  if ({cond}) {{ q_free(p); return 1; }}\n  q_free(p);\n  return 0;\n}}"
                    )
                };
                // Exercise B02/B03's exact `condition_call_instruction` gates:
                // 1) `unconditional_call_span` lexical frequency gate,
                // 2) `find_function_body` external-declaration gate,
                // 3) full `analyze_legacy_c` for residual neutrality and contract modeling.
                let cond_tokens = tokenize(&cond);
                let cond_texts = cond_tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<Vec<_>>();
                let Some((start, _end)) =
                    crate::legacy_condition_call::unconditional_call_span(&cond_texts)
                else {
                    return false;
                };
                let unit_tokens = tokenize(&source);
                if find_function_body(&unit_tokens, cond_texts[start]).is_some() {
                    return false;
                }
                let summary = analyze_legacy_c(&source, "subject", &c).unwrap();
                summary.status == AnalysisStatus::Safe
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(results.len(), 9);
        harness.finish();
    }

    /// Card FQ-54 (W44-B02-RESIDUAL-DESCRIPTOR-READ): controls for the
    /// descriptor rows above. The same descriptor body certifies when the
    /// B02 residual reads no descriptor (positive control), and stays
    /// refused when the residual reads the tracked descriptor as data
    /// (negative control), including through a cast or arithmetic.
    #[test]
    fn a_descriptor_free_residual_beside_a_descriptor_certifies() {
        let c = fixture_contracts(&[
            Q_BASE,
            (
                "b02_vec.qv",
                "module contract;\nextern fn b02_probe(p: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(p);\n    ensures normal resource_return_none();\n};\n",
            ),
            (
                "descriptor_generic.qcore",
                include_str!("../fixtures/contracts/descriptor_generic.qv"),
            ),
        ]);
        let body = |cond: &str| {
            format!(
                "int subject(int *q) {{\n  void *p = q_alloc();\n  int fd = k_open(\"x\");\n  if (fd < 0) {{ q_free(p); return 0; }}\n  if ({cond}) {{ k_close(fd); q_free(p); return 1; }}\n  k_close(fd);\n  q_free(p);\n  return 0;\n}}"
            )
        };
        for cond in ["b02_probe(p) == 0", "b02_probe(p) > 1", "3 != b02_probe(p)"] {
            let summary = analyze_legacy_c(&body(cond), "subject", &c).unwrap();
            assert_eq!(summary.status, AnalysisStatus::Safe, "{cond}: {summary:?}");
        }
        for cond in [
            "b02_probe(p) == fd",
            "fd < b02_probe(p)",
            "b02_probe(p) > (int) fd",
            "b02_probe(p) + fd",
        ] {
            let summary = analyze_legacy_c(&body(cond), "subject", &c).unwrap();
            assert_ne!(summary.status, AnalysisStatus::Safe, "{cond}: {summary:?}");
        }
    }

    #[test]
    fn rule_5d_and_5e_return_expression_evaluation_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../vectors/return_expression_evaluation.vectors.json"
        ));
        let mut harness = vf.harness();
        let c = fixture_contracts(&[
            Q_BASE,
            (
                "b01_vec.qv",
                "module contract;\nextern fn b01_probe(p: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(p);\n    ensures normal resource_return_none();\n};\n",
            ),
        ]);
        let s_results = harness.assert_table(
            "scalar_return",
            |row| {
                let calls = row.nat("calls");
                let conditional = row.bool("conditional");
                let short_circuit = row.bool("short_circuit");
                let assignment = row.bool("assignment");
                let mutation = row.bool("mutation");
                let type_operator = row.bool("type_operator");
                let collision = row.bool("collision");
                let result_carries_custody = row.bool("result_carries_custody");
                let residual_neutral = row.bool("residual_neutral");
                let externally_declared = row.bool("externally_declared");

                let callee = if result_carries_custody {
                    "q_alloc"
                } else if !externally_declared {
                    "local_probe"
                } else {
                    "b01_probe"
                };
                let call_expr = if result_carries_custody {
                    format!("{callee}()")
                } else {
                    format!("{callee}(p)")
                };
                let ret_expr = if calls == 2 {
                    format!("{call_expr} + {call_expr}")
                } else if conditional {
                    format!("flag ? {call_expr} : 0")
                } else if short_circuit {
                    format!("flag && {call_expr}")
                } else if assignment {
                    format!("(n = {call_expr})")
                } else if mutation {
                    format!("(n++) + {call_expr}")
                } else if type_operator {
                    format!("sizeof({call_expr})")
                } else if !residual_neutral {
                    format!("{call_expr} + *q")
                } else {
                    format!("1 + {call_expr}")
                };
                let local_def = if !externally_declared {
                    "int local_probe(void *x) { return 0; }\n"
                } else {
                    ""
                };
                let collision_decl = if collision {
                    format!("  int {} = 0;\n", return_call::RETURN_RESULT_PLACE)
                } else {
                    String::new()
                };
                let live_source = format!(
                    "{local_def}int subject(int flag, int *q, void *arg) {{\n  int n = 0;\n{collision_decl}  return {ret_expr};\n}}"
                )
                .replace("(p)", "(arg)");
                // Exercise B01's exact `return_expression_instruction` gates:
                // 1) `return_call::place_is_unspelled` collision check,
                // 2) `legacy_condition_call::unconditional_call_span` frequency/syntax gate,
                // 3) `find_function_body` external-declaration gate,
                // 4) `typed_field_access::is_scalar_operand_expression` residual gate,
                // 5) `ResourceReturnMode::None` contract result check,
                // 6) full `analyze_legacy_c` on the admitted shape.
                let unit_tokens = tokenize(&live_source);
                if !return_call::place_is_unspelled(&unit_tokens, return_call::RETURN_RESULT_PLACE)
                {
                    return false;
                }
                let ret_expr_live = ret_expr.replace("(p)", "(arg)");
                let ret_tokens = tokenize(&ret_expr_live);
                let ret_texts = ret_tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<Vec<_>>();
                let Some((call_index, call_end)) =
                    crate::legacy_condition_call::unconditional_call_span(&ret_texts)
                else {
                    return false;
                };
                if find_function_body(&unit_tokens, ret_texts[call_index]).is_some() {
                    return false;
                }
                let (model, types, _) = read_typed(&live_source, "subject", &c);
                let outside = ret_texts[..call_index]
                    .iter()
                    .chain(ret_texts[call_end..].iter())
                    .copied()
                    .collect::<Vec<_>>();
                if !crate::typed_field_access::is_scalar_operand_expression(
                    &outside, &model, &types,
                ) {
                    return false;
                }
                let Some(contract) = c.contract(ret_texts[call_index]) else {
                    return false;
                };
                if contract.result != ResourceReturnMode::None {
                    return false;
                }
                let live_summary = analyze_legacy_c(&live_source, "subject", &c).unwrap();
                live_summary.status == AnalysisStatus::Safe
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(s_results.len(), 11);

        let o_results = harness.assert_table(
            "opaque_return",
            |row| {
                let base_untracked = row.bool("base_untracked");
                let alias_valid = row.bool("alias_valid");
                let complete_read = row.bool("complete_read");
                let collision = row.bool("collision");

                let (source, expr) = if !base_untracked {
                    // Tracked local base `r` bound to an owned resource, then returned via member.
                    (
                        "struct r { void *field; };\nvoid *subject(void) {\n  struct r *r = q_alloc();\n  void *res = 0;\n  q_free(r);\n  return r->field;\n}".to_owned(),
                        "r->field",
                    )
                } else if !alias_valid {
                    // Same-type peer released before opaque member return: alias check refuses.
                    (
                        "struct r { void *field; };\nvoid *subject(struct r *r, struct r *peer) {\n  q_free(peer);\n  return r->field;\n}".to_owned(),
                        "r->field",
                    )
                } else if !complete_read {
                    // Conditional pointer member return is not one complete opaque member read.
                    (
                        "struct r { void *field; };\nvoid *subject(int flag, struct r *a, struct r *b) {\n  return flag ? a->field : b->field;\n}".to_owned(),
                        "flag ? a->field : b->field",
                    )
                } else if collision {
                    // Reserved synthetic return place collision refuses B01 opaque return.
                    (
                        format!(
                            "struct r {{ void *field; }};\nvoid *subject(struct r *r) {{\n  int {} = 0;\n  return r->field;\n}}",
                            return_call::RETURN_RESULT_PLACE
                        ),
                        "r->field",
                    )
                } else {
                    // Direct record-value member read through an untracked base.
                    (
                        "struct r { void *field; };\nvoid *subject(struct r r) {\n  return r.field;\n}".to_owned(),
                        "r.field",
                    )
                };
                // Exercise B01's exact opaque-return gates (`place_is_unspelled`,
                // `direct_member_read == 1`) plus full `analyze_legacy_c` for
                // untracked-base and alias-read validation.
                let unit_tokens = tokenize(&source);
                if !return_call::place_is_unspelled(&unit_tokens, return_call::RETURN_RESULT_PLACE)
                {
                    return false;
                }
                let expr_tokens = tokenize(expr);
                let expr_texts = expr_tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<Vec<_>>();
                let direct_member_read = expr_texts.iter().filter(|text| **text == ".").count()
                    + expr_texts.windows(2).filter(|pair| *pair == ["-", ">"]).count()
                    == 1;
                if !direct_member_read {
                    return false;
                }
                let summary = analyze_legacy_c(&source, "subject", &c).unwrap();
                summary.status == AnalysisStatus::Safe
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(o_results.len(), 5);
        harness.finish();
    }

    #[test]
    fn rule_5f_variadic_nested_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../vectors/variadic_nested.vectors.json"
        ));
        let mut harness = vf.harness();

        let n_results = harness.assert_table(
            "nested_admission",
            |row| {
                let declarations_read = row.bool("declarations_read");
                let one_level = row.bool("one_level");
                let whole_argument = row.bool("whole_argument");
                let inner_arguments_call_free = row.bool("inner_arguments_call_free");
                let callee_contracted = row.bool("callee_contracted");
                let outer_contracted = row.bool("outer_contracted");
                let inner_modes = row.str_list("inner_modes");
                let inner_result = row.str("inner_result");
                let slot = row.str("slot");
                let outer_declared_tail = row.bool("outer_declared_tail");
                let inner_arity_exact = row.bool("inner_arity_exact");
                let inner_actuals_denotable = row.bool("inner_actuals_denotable");

                let mode_clause = match inner_modes.as_slice() {
                    ["borrowed"] => "resource_borrowed(p)",
                    ["released"] => "resource_released(p, nonnull)",
                    other => panic!("unexpected inner_modes: {other:?}"),
                };
                let (ret_type, res_clause) = match inner_result {
                    "none" => ("i32", "resource_return_none()"),
                    "owned" => ("ptr<mut, u8>", "resource_return_owned(nonnull)"),
                    other => panic!("unexpected inner_result: {other}"),
                };
                let c = if callee_contracted {
                    let inner_qv = format!(
                        "module contract;\nextern fn inner(p: ptr<mut, u8>) -> {ret_type}\ncontract {{\n    requires resource_contract_v1;\n    ensures normal {mode_clause};\n    ensures normal {res_clause};\n}};\n"
                    );
                    fixture_contracts(&[Q_BASE, ("b04_vec.qv", &inner_qv)])
                } else {
                    fixture_contracts(&[Q_BASE])
                };
                let body_source = if declarations_read {
                    "void subject(void *a, void *b) { int n = 0; }"
                } else {
                    "void subject(void *a, void *b) { int (*arr)[2]; int n = 0; }"
                };
                let (model, types, bases) = read_typed(body_source, "subject", &c);
                assert_eq!(types.is_readable(), declarations_read);
                let outer = match slot {
                    "borrowedParameter" => ResourceFunctionContract::new(
                        [
                            ResourceParameterMode::Borrowed,
                            ResourceParameterMode::Borrowed,
                        ],
                        ResourceReturnMode::None,
                    ),
                    "custodyParameter" => ResourceFunctionContract::new(
                        [
                            ResourceParameterMode::Borrowed,
                            ResourceParameterMode::Released { nullable: false },
                        ],
                        ResourceReturnMode::None,
                    ),
                    "beyondNamedVector" => ResourceFunctionContract::new(
                        [ResourceParameterMode::Borrowed],
                        ResourceReturnMode::None,
                    ),
                    other => panic!("unexpected slot: {other}"),
                };
                let _ = outer_contracted;
                let inner_call = if !one_level || !inner_arguments_call_free {
                    "inner(inner(b))"
                } else if !inner_arity_exact {
                    "inner(a, b)"
                } else if !inner_actuals_denotable {
                    "inner(&b)"
                } else {
                    "inner(b)"
                };
                let arg1 = if whole_argument {
                    inner_call.to_owned()
                } else {
                    format!("1 + {inner_call}")
                };
                let stmt = format!("outer(a, {arg1})");
                let stmt_tokens = tokenize(&stmt);
                let stmt_texts = stmt_tokens
                    .iter()
                    .map(|token| token.text.as_str())
                    .collect::<Vec<_>>();
                let spans = call_argument_spans(&stmt_texts, 0).expect("outer call spans");
                let res = crate::variadic_nested::admitted_nested_calls(
                    &stmt_texts,
                    0,
                    &spans,
                    &outer,
                    outer_declared_tail,
                    &c,
                    &model,
                    &types,
                    &bases,
                );
                res.as_ref().is_some_and(|calls| !calls.is_empty())
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(n_results.len(), 11);

        let s_results = harness.assert_table(
            "sibling_set",
            |row| {
                let siblings = row.str_list("siblings");
                let c = fixture_contracts(&[
                    Q_BASE,
                    (
                        "b04_sib.qv",
                        "module contract;\nextern fn ok_inner(p: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(p);\n    ensures normal resource_return_none();\n};\n",
                    ),
                ]);
                let (model, types, bases) =
                    read_typed("void subject(void *a, void *b) { int n = 0; }", "subject", &c);
                let outer = ResourceFunctionContract::new(
                    [ResourceParameterMode::Borrowed],
                    ResourceReturnMode::None,
                );
                let args = siblings
                    .iter()
                    .map(|s| match *s {
                        "admitted" => "ok_inner(b)",
                        "refused" => "unknown_inner(b)",
                        other => panic!("unexpected sibling status: {other}"),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let stmt = format!("outer(a, {args})");
                let stmt_tokens = tokenize(&stmt);
                let stmt_texts = stmt_tokens
                    .iter()
                    .map(|token| token.text.as_str())
                    .collect::<Vec<_>>();
                let spans = call_argument_spans(&stmt_texts, 0).expect("outer call spans");
                let res = crate::variadic_nested::admitted_nested_calls(
                    &stmt_texts,
                    0,
                    &spans,
                    &outer,
                    true,
                    &c,
                    &model,
                    &types,
                    &bases,
                );
                res.as_ref().is_some_and(|calls| calls.len() == siblings.len())
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(s_results.len(), 3);
        harness.finish();
    }
}

/// Single-source decision-vector binding for `QCore.RefusedBindingPoison`
/// (gateway rule 10a, `tests/vectors/refused_binding_poison.vectors.json`).
#[test]
fn refused_binding_poison_decision_vectors_hold() {
    let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/refused_binding_poison.vectors.json"
    ));
    let mut harness = vf.harness();

    // Table 1: frame_protected (`is_plain_name_place` + `frame_protected_locals`)
    harness.assert_table(
        "frame_protected",
        |row| {
            let is_plain = row.bool("is_plain_name");
            let declared_or_formal = row.bool("declared_or_formal");
            let is_static = row.bool("is_static_duration");
            let is_file_scope = row.bool("is_file_scope");
            let address_taken = row.bool("address_taken");

            let place = if is_plain { "p" } else { "p->f" };
            if !is_plain_name_place(place) {
                return false;
            }
            let unit_tokens: Vec<&str> = if is_file_scope {
                vec!["int", "*", "p", ";"]
            } else {
                vec![]
            };
            let mut body_tokens: Vec<&str> = Vec::new();
            if declared_or_formal {
                if is_static {
                    body_tokens.extend(["static", "int", "*", "p", ";"]);
                } else {
                    body_tokens.extend(["int", "*", "p", ";"]);
                }
            }
            if address_taken {
                body_tokens.extend(["sink", "(", "&", "(", "p", ")", ")", ";"]);
            }
            let formals = BTreeSet::new();
            let protected = frame_protected_locals(&unit_tokens, &body_tokens, &formals);
            protected.contains(place)
        },
        |row| row.expected_bool(),
    );

    // Table 2: write_position (`may_write_names`)
    harness.assert_table(
        "write_position",
        |row| {
            let prefix_inc_dec = row.bool("prefix_inc_dec");
            let dot_follows = row.bool("dot_follows");
            let after_op = row.str("after_op");

            let mut tokens: Vec<&str> = Vec::new();
            if prefix_inc_dec {
                tokens.extend(["+", "+", "("]);
            }
            tokens.push("p");
            if prefix_inc_dec {
                tokens.push(")");
            }
            if dot_follows {
                tokens.extend([".", "f"]);
            }
            match after_op {
                "incDec" => tokens.extend(["+", "+"]),
                "comparison" => tokens.extend(["=", "=", "0"]),
                "otherWithEq" => tokens.extend(["+", "=", "1"]),
                "otherNoEq" => tokens.extend(["-", ">", "f"]),
                other => panic!("unknown AfterOp `{other}`"),
            }
            may_write_names(&tokens).contains("p")
        },
        |row| row.expected_bool(),
    );

    // Table 3: poison_decision (`RefusedWrites::poisons`)
    harness.assert_table(
        "poison_decision",
        |row| {
            let bounded = row.bool("bounded");
            let frame_protected = row.bool("frame_protected");
            let written_in_refused = row.bool("written_in_refused");

            let rw = if !bounded {
                RefusedWrites::Unbounded
            } else {
                let mut spared = BTreeSet::new();
                if frame_protected && !written_in_refused {
                    spared.insert("p".to_owned());
                }
                RefusedWrites::Sparing(spared)
            };
            rw.poisons("p")
        },
        |row| row.expected_bool(),
    );

    // Table 4: static_duration (card FQ-42). Every other premise of the frame
    // holds — a plain, declared, never address-taken name the unit does not
    // declare at file scope — so `p` is unprotected exactly when the storage
    // class gives it static duration.
    harness.assert_table(
        "static_duration",
        |row| {
            let mut body_tokens: Vec<&str> = Vec::new();
            if row.bool("static_spec") {
                body_tokens.push("static");
            }
            if row.bool("thread_local_spec") {
                body_tokens.push("_Thread_local");
            }
            if row.bool("extern_spec") {
                body_tokens.push("extern");
            }
            body_tokens.extend(["int", "*", "p", ";"]);
            !frame_protected_locals(&[], &body_tokens, &BTreeSet::new()).contains("p")
        },
        |row| row.expected_bool(),
    );

    harness.finish();
}

/// Card TOKENIZER-NEGATIVE-OPERAND-DECREMENT: the tokenizer keeps the
/// adjacency C11 6.4p4's maximal munch reads. A same-sign pair is a step
/// (`x--`, `x-\<new-line>-`) unless white space or a comment separated it
/// (`x - -1`, `x -/**/-1`).
#[test]
fn a_separated_sign_pair_is_not_a_step() {
    let steps = |source: &str| {
        tokenize(source)
            .windows(2)
            .filter(|pair| Token::is_step_pair(pair))
            .count()
    };
    assert_eq!(steps("y = x - -1;"), 0);
    assert_eq!(steps("y = x + +1;"), 0);
    assert_eq!(steps("y = x -/**/-1;"), 0);
    assert_eq!(steps("y = x -\n-1;"), 0);
    assert_eq!(steps("y = x - -\n#if 1\n-1;"), 0);
    assert_eq!(steps("x--;"), 1);
    assert_eq!(steps("++x;"), 1);
    assert_eq!(steps("x-\\\n-;"), 1);
    assert_eq!(steps("y = x---1;"), 2);
    assert_eq!(steps("y = x- --z;"), 1);
    // Synthetic tokens carry no separation: the pair stays a step.
    let synthetic = ["-", "-"].map(|text| Token {
        text: text.to_owned(),
        line: 1,
        separated_sign: false,
        offset: None,
    });
    assert!(Token::is_step_pair(&synthetic));
    // Only a sign is ever flagged, and only after the same sign.
    let flagged = tokenize("a - -b + -c * *d");
    let flags = flagged
        .iter()
        .filter(|token| token.separated_sign)
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(flags, ["-"]);
    // The write reader: `v = a - -2000` writes `v` alone; the text-only
    // reader (synthetic statements) keeps reading a step that writes `a`.
    let names = |source: &str| {
        may_write_token_names(&tokenize(source))
            .into_iter()
            .collect::<Vec<_>>()
    };
    assert_eq!(names("v = a - -2000;"), ["v"]);
    assert_eq!(names("v = - -a;"), ["v"]);
    assert_eq!(names("v = a--;"), ["a", "v"]);
    assert_eq!(names("v = --a;"), ["a", "v"]);
    assert_eq!(names("v = a-\\\n-;"), ["a", "v"]);
    let texts = tokenize("v = a - -2000;");
    let texts = texts
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        may_write_names(&texts).into_iter().collect::<Vec<_>>(),
        ["a", "v"]
    );
}

/// Card TOKENIZER-NEGATIVE-OPERAND-DECREMENT: the Rust binding of
/// `QCore.TokenStepAdjacency`'s two decision tables. `step_pair` builds the
/// pair from its inputs and reads it with `Token::is_step_pair`; `lexed_pair`
/// runs the real tokenizer over `-`, optional blank, optional splice, `-`.
#[test]
fn token_step_adjacency_vectors_hold() {
    let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/token_step_adjacency.vectors.json"
    ));
    let mut harness = vf.harness();
    let steps = harness.assert_table(
        "step_pair",
        |row| {
            let first = if row.bool("both_signs") { "-" } else { "x" };
            let second = if row.bool("same_spelling") {
                first
            } else if first == "-" {
                "+"
            } else {
                "y"
            };
            let pair =
                [(first, false), (second, row.bool("separated"))].map(|(text, separated_sign)| {
                    Token {
                        text: text.to_owned(),
                        line: 1,
                        separated_sign,
                        offset: None,
                    }
                });
            Token::is_step_pair(&pair)
        },
        crate::decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(steps.len(), 8);
    let lexed = harness.assert_table(
        "lexed_pair",
        |row| {
            let source = format!(
                "-{}{}-",
                if row.bool("blank_between") { " " } else { "" },
                if row.bool("splice_between") {
                    "\\\n"
                } else {
                    ""
                },
            );
            let tokens = tokenize(&source);
            assert_eq!(tokens.len(), 2, "{source:?}");
            Token::is_step_pair(&tokens)
        },
        crate::decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(lexed.len(), 4);
    harness.finish();
}

/// Card FQ-51 (follow-up TRAVERSAL-DERIVED-EXIT-STEPPED-ANY-NO-LEAN): the Rust
/// binding of `QCore.IndexTraversal`'s exit-publication tables. `exit_publish`
/// runs `published_derived_exit`, the derived arm of `observe_exit`'s escape;
/// `exit_step` and `exit_join` run `Derivation::step` and
/// `Derivation::join_derivations`, exhaustively over the fields the arm reads.
mod traversal_exit_publication {
    use super::*;
    use crate::decision_vectors::{CtorValue, VectorFile, VectorRow};

    fn extent(name: &str) -> DerivedExtent {
        match name {
            "exact" => DerivedExtent::Exact,
            "interior" => DerivedExtent::Interior,
            "borrowed" => DerivedExtent::Borrowed,
            other => panic!("unknown ExitExtent `{other}`"),
        }
    }

    fn extent_name(extent: DerivedExtent) -> &'static str {
        match extent {
            DerivedExtent::Exact => "exact",
            DerivedExtent::Interior => "interior",
            DerivedExtent::Borrowed => "borrowed",
        }
    }

    fn stepped(name: &str) -> Stepped {
        match name {
            "no" => Stepped::No,
            "forward" => Stepped::Forward,
            "any" => Stepped::Any,
            other => panic!("unknown Stepped `{other}`"),
        }
    }

    fn stepped_name(stepped: Stepped) -> &'static str {
        match stepped {
            Stepped::No => "no",
            Stepped::Forward => "forward",
            Stepped::Any => "any",
        }
    }

    /// `const_dropped` and the relative `nullable` are copied through and
    /// never read by the arm; the tables fix them to `false`.
    fn derivation(value: CtorValue<'_>, id: &str) -> Derivation {
        match value.ctor {
            "identity" => Derivation::Identity,
            "mixed" => Derivation::Mixed,
            "derived" => {
                value.expect_arity(2, id);
                Derivation::Derived {
                    extent: extent(value.arg_str(0, id)),
                    const_dropped: false,
                    nullable: false,
                    stepped: stepped(value.arg_str(1, id)),
                }
            }
            other => panic!("vector `{id}`: unknown ExitDerivation `{other}`"),
        }
    }

    /// The derivation's name in the table, asserting the copied-through
    /// fields stayed `false`.
    fn derivation_name(derivation: Derivation) -> String {
        match derivation {
            Derivation::Identity => "identity".to_owned(),
            Derivation::Mixed => "mixed".to_owned(),
            Derivation::Derived {
                extent,
                const_dropped,
                nullable,
                stepped,
            } => {
                assert!(!const_dropped && !nullable, "{derivation:?}");
                format!("derived {} {}", extent_name(extent), stepped_name(stepped))
            }
        }
    }

    fn expected_derivation(row: &VectorRow) -> String {
        derivation_name(derivation(row.expected_ctor(), &row.id))
    }

    #[test]
    fn traversal_exit_publication_vectors_hold() {
        let vf = VectorFile::from_json(include_str!(
            "../vectors/traversal_exit_publication.vectors.json"
        ));
        let mut harness = vf.harness();
        let published = harness.assert_table(
            "exit_publish",
            |row| {
                let site_count = if row.bool("one_target") { 1 } else { 2 };
                let pointer = AbstractPointer {
                    targets: (0..site_count).collect(),
                    unknown: row.bool("unknown"),
                    may_be_null: false,
                    derivation: derivation(row.ctor("derivation"), &row.id),
                };
                match published_derived_exit(&pointer) {
                    None => "notDerived",
                    Some(ReturnedValue::Derived {
                        site,
                        extent,
                        nullable,
                        const_dropped,
                    }) => {
                        assert_eq!(site, 0, "vector `{}`", row.id);
                        assert!(!nullable && !const_dropped, "vector `{}`", row.id);
                        extent_name(extent)
                    }
                    Some(other) => panic!("vector `{}`: published {other:?}", row.id),
                }
            },
            |row| match row.expected_str() {
                "notDerived" => "notDerived",
                name => extent_name(extent(name)),
            },
        );
        assert_eq!(published.len(), 44);
        let steps = harness.assert_table(
            "exit_step",
            |row| {
                derivation_name(
                    derivation(row.ctor("derivation"), &row.id).step(row.bool("forward")),
                )
            },
            expected_derivation,
        );
        assert_eq!(steps.len(), 22);
        let joins = harness.assert_table(
            "exit_join",
            |row| {
                derivation_name(Derivation::join_derivations(
                    derivation(row.ctor("derivation"), &row.id),
                    derivation(row.ctor("other"), &row.id),
                ))
            },
            expected_derivation,
        );
        assert_eq!(joins.len(), 121);
        let release_modes = [
            ResourceParameterMode::Released { nullable: false },
            ResourceParameterMode::Released { nullable: true },
            ResourceParameterMode::ReleasedIfHeap { nullable: false },
            ResourceParameterMode::ReleasedIfHeap { nullable: true },
        ];
        let non_release_modes = [
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Owned { nullable: false },
            ResourceParameterMode::Owned { nullable: true },
            ResourceParameterMode::Consumed { nullable: false },
            ResourceParameterMode::Consumed { nullable: true },
            ResourceParameterMode::Out { nullable: false },
            ResourceParameterMode::Out { nullable: true },
            ResourceParameterMode::Stored {
                owner_parameter: 0,
                nullable: false,
            },
            ResourceParameterMode::Stored {
                owner_parameter: 0,
                nullable: true,
            },
            ResourceParameterMode::Removed {
                owner_parameter: 0,
                nullable: false,
            },
            ResourceParameterMode::Removed {
                owner_parameter: 0,
                nullable: true,
            },
        ];
        let accusable = harness.assert_table(
            "accusable",
            |row| {
                let modes: &[ResourceParameterMode] = if row.bool("released") {
                    &release_modes
                } else {
                    &non_release_modes
                };
                let target_counts: &[usize] = if row.bool("one_target") {
                    &[1]
                } else {
                    &[0, 2]
                };
                let base_derivation = derivation(row.ctor("derivation"), &row.id);
                let mut first = None;
                for &mode in modes {
                    for &count in target_counts {
                        let pointer = AbstractPointer {
                            targets: (0..count).collect(),
                            unknown: row.bool("unknown"),
                            may_be_null: false,
                            derivation: base_derivation,
                        };
                        let result = derived_release_is_accusable(mode, &pointer);
                        if let Some(prev) = first {
                            assert_eq!(
                                result, prev,
                                "vector `{}`: mode {mode:?} / target count {count} disagreed",
                                row.id
                            );
                        } else {
                            first = Some(result);
                        }
                    }
                }
                first.expect("non-empty mode and target combinations")
            },
            VectorRow::expected_bool,
        );
        assert_eq!(accusable.len(), 88);
        harness.finish();
    }

    /// Card TRAVERSAL-ACCUSABLE-GUARD-VECTOR-BINDING: confirms the `accusable`
    /// table contains the `Stepped::Any` negative witness so widening
    /// `derived_release_is_accusable` from `Stepped::No | Stepped::Forward` to
    /// `stepped: _` fails the vector binding.
    #[test]
    fn accusable_table_rejects_widened_stepped_guard() {
        let vf = VectorFile::from_json(include_str!(
            "../vectors/traversal_exit_publication.vectors.json"
        ));
        let table = vf
            .tables
            .iter()
            .find(|t| t.name == "accusable")
            .expect("accusable table present");
        let any_witness = table
            .vectors
            .iter()
            .find(|row| row.id == "accusable_interior_any_released_known_one")
            .expect("interior+any+released+known+one witness present");
        assert!(
            !any_witness.expected_bool(),
            "Stepped::Any witness must expect false"
        );

        let widened_guard = |released: bool, unknown: bool, one_target: bool, d: Derivation| {
            released
                && !unknown
                && one_target
                && matches!(
                    d,
                    Derivation::Derived {
                        extent: DerivedExtent::Interior,
                        ..
                    }
                )
        };
        let mismatches: Vec<&str> = table
            .vectors
            .iter()
            .filter(|row| {
                let actual = widened_guard(
                    row.bool("released"),
                    row.bool("unknown"),
                    row.bool("one_target"),
                    derivation(row.ctor("derivation"), &row.id),
                );
                actual != row.expected_bool()
            })
            .map(|row| row.id.as_str())
            .collect();
        assert_eq!(
            mismatches,
            vec!["accusable_interior_any_released_known_one"],
            "widening stepped to `_` must fail on the Stepped::Any witness"
        );
    }
}

/// Card TOKENIZER-STEP-ADJACENCY-OTHER-READERS: unit tests for the token-aware
/// step readers (`Token::contains_step`, `leaf_token_features`,
/// `unconditional_call_token_span`, `is_sizeof_token_actual`).
#[test]
fn token_step_adjacency_other_readers_unit() {
    // Token::contains_step
    assert!(!Token::contains_step(&tokenize("a - -1")));
    assert!(!Token::contains_step(&tokenize("a + +1")));
    assert!(!Token::contains_step(&tokenize("a -/**/-1")));
    assert!(Token::contains_step(&tokenize("a--")));
    assert!(Token::contains_step(&tokenize("++a")));
    assert!(Token::contains_step(&tokenize("a-\\\n-")));

    // Synthetic unflagged tokens stay fail-closed (treated as a step).
    let synthetic = ["a", "-", "-", "1"].map(|text| Token {
        text: text.to_owned(),
        line: 1,
        separated_sign: false,
        offset: None,
    });
    assert!(Token::contains_step(&synthetic));

    // legacy_condition_acquisition::leaf_token_features
    let separated_leaf =
        super::condition_acquisition_route::leaf_token_features(&tokenize("f(p) == a - -1"))
            .expect("separated leaf features");
    assert!(!separated_leaf.increment);
    assert!(separated_leaf.call);
    let step_leaf =
        super::condition_acquisition_route::leaf_token_features(&tokenize("f(p) == a--"))
            .expect("step leaf features");
    assert!(step_leaf.increment);

    // legacy_condition_call::unconditional_call_token_span
    assert_eq!(
        crate::legacy_condition_call::unconditional_call_token_span(&tokenize(
            "probe(p) == a - -1"
        )),
        Some((0, 4))
    );
    assert_eq!(
        crate::legacy_condition_call::unconditional_call_token_span(&tokenize("probe(p) == a--")),
        None
    );

    // legacy_link_member::is_sizeof_token_actual
    assert!(
        super::container_publication::link_member::is_sizeof_token_actual(&tokenize(
            "sizeof(a - -1)"
        ))
    );
    assert!(
        super::container_publication::link_member::is_sizeof_token_actual(&tokenize(
            "sizeof(a + +1)"
        ))
    );
    assert!(
        !super::container_publication::link_member::is_sizeof_token_actual(&tokenize(
            "sizeof(a--)"
        ))
    );
    assert!(
        !super::container_publication::link_member::is_sizeof_token_actual(&tokenize(
            "sizeof(++a)"
        ))
    );
}

/// Card W43-RESULT-ALIAS-CONST-WRITE: unit tests for `const_dropped` write
/// refusal helpers (`Derivation::is_const_dropped`, `base_is_const_dropped`,
/// `scalar_member_store_base_resolves`, and `sub_object_store::call_runs`).
#[test]
fn const_dropped_write_refusal_unit() {
    assert!(!Derivation::Identity.is_const_dropped());
    assert!(!Derivation::Mixed.is_const_dropped());
    for extent in [
        DerivedExtent::Exact,
        DerivedExtent::Interior,
        DerivedExtent::Borrowed,
    ] {
        assert!(
            !Derivation::Derived {
                extent,
                const_dropped: false,
                nullable: false,
                stepped: Stepped::No,
            }
            .is_const_dropped()
        );
        assert!(
            Derivation::Derived {
                extent,
                const_dropped: true,
                nullable: false,
                stepped: Stepped::No,
            }
            .is_const_dropped()
        );
    }

    let mut state = AbstractState::default();
    state.resources.insert(1, LIVE);
    state.resources.insert(2, LIVE);
    state.pointers.insert(
        "id_p".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            unknown: false,
            may_be_null: false,
            derivation: Derivation::Identity,
        },
    );
    state.pointers.insert(
        "mut_borrowed".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            unknown: false,
            may_be_null: false,
            derivation: Derivation::Derived {
                extent: DerivedExtent::Borrowed,
                const_dropped: false,
                nullable: false,
                stepped: Stepped::No,
            },
        },
    );
    state.pointers.insert(
        "const_borrowed".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            unknown: false,
            may_be_null: false,
            derivation: Derivation::Derived {
                extent: DerivedExtent::Borrowed,
                const_dropped: true,
                nullable: false,
                stepped: Stepped::No,
            },
        },
    );
    state.pointers.insert(
        "const_interior".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([2]),
            unknown: false,
            may_be_null: false,
            derivation: Derivation::Derived {
                extent: DerivedExtent::Interior,
                const_dropped: true,
                nullable: true,
                stepped: Stepped::No,
            },
        },
    );
    state.pointers.insert(
        "mut_exact".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([2]),
            unknown: false,
            may_be_null: false,
            derivation: Derivation::Derived {
                extent: DerivedExtent::Exact,
                const_dropped: false,
                nullable: false,
                stepped: Stepped::No,
            },
        },
    );

    assert!(!base_is_const_dropped(&state, "unbound"));
    assert!(!base_is_const_dropped(&state, "id_p"));
    assert!(!base_is_const_dropped(&state, "mut_borrowed"));
    assert!(!base_is_const_dropped(&state, "mut_exact"));
    assert!(base_is_const_dropped(&state, "const_borrowed"));
    assert!(base_is_const_dropped(&state, "const_interior"));

    // ScalarMemberStore base resolution refuses const_dropped even for Borrowed.
    assert!(scalar_member_store_base_resolves(&state, "id_p"));
    assert!(scalar_member_store_base_resolves(&state, "mut_borrowed"));
    assert!(!scalar_member_store_base_resolves(&state, "const_borrowed"));
    assert!(!scalar_member_store_base_resolves(&state, "const_interior"));

    // SubObjectStore refuses a const_dropped destination base, admits a
    // non-const-dropped destination base, and still admits reading from a
    // const_dropped value base.
    let make_sub_object_store =
        |dest_base: &str, value_bases: Vec<String>| LegacyInstruction::SubObjectStore {
            destination: sub_object_store::Destination {
                base: Some(dest_base.to_owned()),
                place: format!("{dest_base}->flag"),
                member: sub_object_store::MemberKind::Scalar,
                links: Vec::new(),
                prefix: sub_object_store::RootPrefix::Direct,
                local_array: false,
            },
            value: sub_object_store::StoredValue::Scalar {
                bases: value_bases.clone(),
            },
            value_bases,
            alias_read: None,
            fallback: Box::new(LegacyInstruction::NoOp),
            chains: Vec::new(),
        };
    assert!(!sub_object_store::call_runs(
        &make_sub_object_store("const_interior", Vec::new()),
        &state
    ));
    assert!(!sub_object_store::call_runs(
        &make_sub_object_store("const_borrowed", Vec::new()),
        &state
    ));
    assert!(sub_object_store::call_runs(
        &make_sub_object_store("mut_exact", Vec::new()),
        &state
    ));
    assert!(sub_object_store::call_runs(
        &make_sub_object_store("id_p", vec!["const_interior".to_owned()]),
        &state
    ));
}
