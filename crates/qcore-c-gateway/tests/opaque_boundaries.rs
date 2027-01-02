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

//! Card CG21-OPAQUE-BOUNDARIES (gateway rule 11o): inline assembly (`__asm__`),
//! `asm goto`, computed goto (`goto *p`), GNU label addresses (`&&lbl`), and
//! `setjmp`/`longjmp` stay explicit named fail-closed refusals (`Unknown`,
//! never `Safe`), even beside clean allocations or inside dead/conditional
//! branches, while ordinary `goto cleanup;` releasing an owned allocation
//! remains `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `support/clang_gap.rs`,
//! no plain `long`, no `typedef enum`, no `<setjmp.h>`, one `subject` function
//! per source). Contracts are the CG00 fixture assumptions
//! (`support/clang_gap.rs`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::clang_available;

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> clang_gap::G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

const INLINE_ASM_REFUSAL: &str =
    "inline assembly is an opaque boundary: its clobbers and memory effects are not modelled";
const ASM_GOTO_PREFIX: &str = "`asm goto` is an opaque boundary";
const COMPUTED_GOTO_REFUSAL: &str = "a computed `goto *` has no modelled target set";
const LABEL_ADDRESS_REFUSAL: &str =
    "a label's address (`&&label`) is the operand of a computed goto, which is not modelled";

#[test]
fn inline_assembly_is_named_fail_closed_refusal() {
    if !clang_available() {
        return;
    }
    for source in [
        // Inline assembly beside a clean acquire/release pair.
        "void subject(void) { void *p = q_alloc(); __asm__ volatile(\"\" ::: \"memory\"); q_free(p); }",
        // Inline assembly inside a conditional branch beside a clean allocation.
        "void subject(int c) { void *p = q_alloc(); if (c) { __asm__ volatile(\"\" ::: \"memory\"); } q_free(p); }",
        // Inline assembly inside a syntactically dead branch must still refuse.
        "void subject(void) { void *p = q_alloc(); if (0) { __asm__ volatile(\"\" ::: \"memory\"); } q_free(p); }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "inline assembly must never certify Safe: {source}\n{run:?}"
        );
        assert!(
            run.unknown(),
            "inline assembly must refuse as Unknown: {source}\n{run:?}"
        );
        assert!(
            run.refused(INLINE_ASM_REFUSAL),
            "must emit named inline-assembly refusal: {source}\n{run:?}"
        );
    }
}

#[test]
fn asm_goto_is_named_fail_closed_refusal() {
    if !clang_available() {
        return;
    }
    let source =
        "void subject(void) { void *p = q_alloc(); __asm__ goto(\"\" :::: out); out: q_free(p); }";
    let run = g(source);
    assert!(!run.safe(), "asm goto must never certify Safe: {run:?}");
    assert!(run.unknown(), "asm goto must refuse as Unknown: {run:?}");
    assert!(
        run.refused_prefix(ASM_GOTO_PREFIX),
        "must emit named asm-goto refusal: {run:?}"
    );
}

#[test]
fn computed_goto_and_label_address_are_named_fail_closed_refusals() {
    if !clang_available() {
        return;
    }
    // Combined label address + computed goto.
    let combined =
        "void subject(void) { void *p = q_alloc(); void *t = &&done; goto *t; done: q_free(p); }";
    let run = g(combined);
    assert!(
        !run.safe(),
        "computed goto + label address must never certify Safe: {run:?}"
    );
    assert!(
        run.unknown(),
        "computed goto + label address must refuse as Unknown: {run:?}"
    );
    assert!(
        run.refused(LABEL_ADDRESS_REFUSAL) && run.refused(COMPUTED_GOTO_REFUSAL),
        "must emit both named label-address and computed-goto refusals: {run:?}"
    );

    // Label address alone inside a dead branch.
    let label_only = "void subject(void) { void *p = q_alloc(); if (0) { void *t = &&done; (void)t; } done: q_free(p); }";
    let run_label = g(label_only);
    assert!(
        !run_label.safe(),
        "label address must never certify Safe: {run_label:?}"
    );
    assert!(
        run_label.unknown(),
        "label address must refuse as Unknown: {run_label:?}"
    );
    assert!(
        run_label.refused(LABEL_ADDRESS_REFUSAL),
        "must emit named label-address refusal: {run_label:?}"
    );

    // Computed goto inside a dead branch with a valid GNU C label target.
    let computed_only = "void subject(void *t) { void *p = q_alloc(); if (0) { goto *t; } done: (void)&&done; q_free(p); }";
    let run_computed = g(computed_only);
    assert!(
        !run_computed.safe(),
        "computed goto must never certify Safe: {run_computed:?}"
    );
    assert!(
        run_computed.unknown(),
        "computed goto must refuse as Unknown: {run_computed:?}"
    );
    assert!(
        run_computed.refused(COMPUTED_GOTO_REFUSAL),
        "must emit named computed-goto refusal: {run_computed:?}"
    );
}

#[test]
fn setjmp_and_longjmp_are_named_fail_closed_refusals() {
    if !clang_available() {
        return;
    }
    // Synthetic LLP64-safe declarations (no `<setjmp.h>`, no `long`).
    let setjmp_src = "int setjmp(int *env);\n\
         void subject(int *env) { void *p = q_alloc(); int r = setjmp(env); (void)r; q_free(p); }";
    let run_setjmp = g(setjmp_src);
    assert!(
        !run_setjmp.safe(),
        "setjmp must never certify Safe: {run_setjmp:?}"
    );
    assert!(
        run_setjmp.unknown(),
        "setjmp must refuse as Unknown: {run_setjmp:?}"
    );
    assert!(
        run_setjmp.refused(
            "`setjmp` is a returns-twice call, which no resource contract or route models"
        ),
        "must emit named setjmp returns-twice refusal: {run_setjmp:?}"
    );

    let longjmp_src = "void longjmp(int *env, int val);\n\
         void subject(int *env, int c) { void *p = q_alloc(); if (c) { longjmp(env, 1); } q_free(p); }";
    let run_longjmp = g(longjmp_src);
    assert!(
        !run_longjmp.safe(),
        "longjmp must never certify Safe: {run_longjmp:?}"
    );
    assert!(
        run_longjmp.unknown(),
        "longjmp must refuse as Unknown: {run_longjmp:?}"
    );
    assert!(
        run_longjmp
            .refused("`longjmp` is a non-local exit, which no resource contract or route models"),
        "must emit named longjmp non-local-exit refusal: {run_longjmp:?}"
    );
}

#[test]
fn ordinary_named_goto_cleanup_remains_safe() {
    if !clang_available() {
        return;
    }
    // `clang_gap::g` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        // Unconditional `goto cleanup;` releasing an owned allocation.
        "void subject(void) { void *p = q_alloc(); goto cleanup; cleanup: q_free(p); }",
        // Conditional error-path `goto cleanup;` releasing an owned allocation.
        "void subject(int c) { void *p = q_alloc(); if (c) goto cleanup; q_observe(p); cleanup: q_free(p); }",
    ] {
        let run = g(source);
        assert!(
            run.safe(),
            "ordinary named goto cleanup must certify Safe with rechecked certificate: {source}\n{run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/opaque_boundaries.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "opaque_boundaries",
        "subject",
        "opaque_boundaries",
        &{
            let sources = clang_gap::contract_sources();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "inline_assembly_is_named_fail_closed_refusal",
                inline_assembly_is_named_fail_closed_refusal as fn(),
            ),
            (
                "asm_goto_is_named_fail_closed_refusal",
                asm_goto_is_named_fail_closed_refusal as fn(),
            ),
            (
                "computed_goto_and_label_address_are_named_fail_closed_refusals",
                computed_goto_and_label_address_are_named_fail_closed_refusals as fn(),
            ),
            (
                "setjmp_and_longjmp_are_named_fail_closed_refusals",
                setjmp_and_longjmp_are_named_fail_closed_refusals as fn(),
            ),
            (
                "ordinary_named_goto_cleanup_remains_safe",
                ordinary_named_goto_cleanup_remains_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/opaque_boundaries.verdicts.lock"));
}
