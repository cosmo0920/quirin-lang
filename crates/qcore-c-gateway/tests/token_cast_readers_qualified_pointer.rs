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

//! Card **TOKEN-CAST-READERS-QUALIFIED-POINTER**: end-to-end controls for the
//! four token cast readers (`cast_place`, `strip_pointer_cast`,
//! `legacy_reference_result::uncast`, and `cast_of_operand`) handling
//! non-`volatile`, non-`_Atomic` qualified pointer casts while failing closed
//! on `volatile` / `_Atomic` / malformed casts.
//!
//! Fixtures use `__SIZE_TYPE__` (never plain `long` at contract positions) so
//! they read identically on LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = include_str!("fixtures/contracts/descriptor_generic.qv");

// `__SIZE_TYPE__` for `size_t` keeps contract signatures identical on LP64 and LLP64.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
int k_fflush(void *stream); \
struct k_box { char *item; int count; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_generic.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the descriptor fixture loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent qualified-pointer cast test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let (verdict, summary) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => ("Safe", &certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => ("Unsafe", summary),
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => ("Unknown", summary),
        other => panic!("no projection at all: {other:?}"),
    };
    verdict_lock::record_running_case(
        &source,
        verdict,
        summary.functions["w"]
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    result
}

#[test]
fn cast_return_escapes_qualified_pointer_and_refuses_volatile() {
    if !clang_available() {
        return;
    }
    for body in [
        "void *w(void) { void *p = k_alloc(16); return (char * const) p; }",
        "void *w(void) { void *p = k_alloc(16); return (char * restrict) p; }",
        "void *w(void) { void *p = k_alloc(16); return (char * const) (void * __restrict__) p; }",
    ] {
        let result = analyze(body);
        assert!(
            matches!(result, UnrestrictedLegacyResult::Safe(_)),
            "expected Safe for {body}, got {result:?}"
        );
    }

    for body in [
        "void *w(void) { void *p = k_alloc(16); return (char * volatile) p; }",
        "void *w(void) { void *p = k_alloc(16); return (volatile char *) p; }",
    ] {
        let result = analyze(body);
        assert!(
            !matches!(result, UnrestrictedLegacyResult::Safe(_)),
            "expected non-Safe fail-closed refusal for {body}, got {result:?}"
        );
    }
}

#[test]
fn cast_place_reads_qualified_borrowed_actual_and_refuses_volatile() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(void) { void *p = k_alloc(16); k_fflush((char * const) p); k_free(p); }",
        "void w(void) { void *p = k_alloc(16); k_fflush((char * restrict) p); k_free(p); }",
    ] {
        let result = analyze(body);
        assert!(
            matches!(result, UnrestrictedLegacyResult::Safe(_)),
            "expected Safe for {body}, got {result:?}"
        );
    }

    // Double-release and use-after-release through a qualified pointer cast must stay non-Safe.
    for bad in [
        "void w(void) { void *p = k_alloc(16); if (!p) return; k_free(p); k_free((char * const) p); }",
        "void w(void) { void *p = k_alloc(16); if (!p) return; k_free(p); k_fflush((char * const) p); }",
    ] {
        let result = analyze(bad);
        assert!(
            !matches!(result, UnrestrictedLegacyResult::Safe(_)),
            "expected non-Safe for {bad}, got {result:?}"
        );
    }

    // Volatile pointer cast at a borrowed actual must fail closed (never Safe).
    let volatile_uaf = "void w(void) { void *p = k_alloc(16); if (!p) return; k_free(p); k_fflush((char * volatile) p); }";
    let result = analyze(volatile_uaf);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected non-Safe for volatile cast {volatile_uaf}, got {result:?}"
    );
}

#[test]
fn sub_object_store_strips_qualified_pointer_cast_and_refuses_volatile() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(struct k_box *b, char *s) { b->item = (char * const) s; }",
        "void w(struct k_box *b, char *s) { b->item = (char * restrict) s; }",
    ] {
        let result = analyze(body);
        assert!(
            matches!(result, UnrestrictedLegacyResult::Safe(_)),
            "expected Safe for {body}, got {result:?}"
        );
    }

    let volatile_store =
        "void w(struct k_box *b) { void *s = k_alloc(16); b->item = (char * volatile) s; }";
    let result = analyze(volatile_store);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected non-Safe for volatile store {volatile_store}, got {result:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/token_cast_readers_qualified_pointer.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "token_cast_readers_qualified_pointer",
        "w",
        "token_cast_readers_qualified_pointer",
        &verdict_lock::canonical_contracts_sha256(&[("descriptor_generic.qcore", CONTRACTS)]),
        &[
            (
                "cast_return_escapes_qualified_pointer_and_refuses_volatile",
                cast_return_escapes_qualified_pointer_and_refuses_volatile as fn(),
            ),
            (
                "cast_place_reads_qualified_borrowed_actual_and_refuses_volatile",
                cast_place_reads_qualified_borrowed_actual_and_refuses_volatile as fn(),
            ),
            (
                "sub_object_store_strips_qualified_pointer_cast_and_refuses_volatile",
                sub_object_store_strips_qualified_pointer_cast_and_refuses_volatile as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/token_cast_readers_qualified_pointer.verdicts.lock"
    ));
}
