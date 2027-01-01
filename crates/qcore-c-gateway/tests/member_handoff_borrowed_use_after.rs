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

//! Card **MEMBER-EFFECT-STORES-BORROWED-USE-AFTER**: admitting strictly
//! borrowed post-store uses of a handed-off member place (`state->buf = new_buf;
//! memcpy(state->buf, src, n);`, `memset`, `q_observe`, or direct scalar field
//! reads/writes `state->node->val = 1;`) while keeping post-store release,
//! consume, out-slot, rebind/overwrite, alias/copy escape, uncontracted or
//! indirect calls, intervening formal releases/aliases, and pre-store releases
//! fail-closed.
//!
//! All fixtures are LLP64-safe: `size_t` is spelled via `__SIZE_TYPE__`, no
//! hosted headers are included, and no plain `long` appears at any contract
//! position.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_c_gateway::member_handoff;
use qcore_contract::contract_loader::load_resource_contract_sources;

// Use `__SIZE_TYPE__` (not `unsigned long`) so `size_t` matches `usize` on both LP64 and LLP64.
const PRELUDE: &str = "\
void *memcpy(void *d, const void *s, size_t n);
void *memset(void *s, int c, size_t n);
void use_uncontracted(void *p);
void take_state(void *p);
struct Node { int val; struct Node *next; };
struct State {
    char *buf;
    char *other_buf;
    struct Node *node;
    int count;
    void (*cb)(void *p);
};
";

const EXTRA_CONTRACTS: &str = "\
module contract;\n\
extern fn memcpy(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(d);\n\
    ensures normal resource_borrowed(s);\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_alias(d, nonnull);\n\
};\n\
extern fn memset(s: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(s);\n\
    ensures normal resource_borrowed(c);\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_alias(s, nonnull);\n\
};\n";

fn contract_texts() -> std::collections::BTreeMap<String, String> {
    let mut files = clang_gap::contract_sources();
    files.insert("mem_borrowed.qcore".to_owned(), EXTRA_CONTRACTS.to_owned());
    files
}

fn contracts_with_mem() -> ResourceContracts {
    load_resource_contract_sources(&contract_texts()).expect("contracts load")
}

fn analyse(body: &str) -> LegacyFunctionSummary {
    let text = format!("{DECLARATIONS}\n{PRELUDE}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts_with_mem(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let row = summary
        .and_then(|summary| summary.functions.get("subject"))
        .cloned()
        .unwrap_or_else(|| panic!("no row for `subject`: {outcome:?}"));
    verdict_lock::record_running_case(
        &text,
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    row
}

// ---------------------------------------------------------------------------
// Admitted: strictly borrowed post-store uses of the handed-off member place
// ---------------------------------------------------------------------------

#[test]
fn borrowed_post_store_uses_are_admitted_under_mes_caller_slot() {
    if !clang_available() {
        return;
    }
    for body in [
        // Fluent Bit `series_state_update_histogram` hand-off + memcpy shape:
        // local acquisition, null-checked, handed off into `state->buf`, then
        // initialized with `memcpy(state->buf, src, n)`.
        "int subject(struct State *state, const void *src, size_t n) { \
             char *new_buf = q_maybe_alloc(); \
             if (!new_buf) return -1; \
             state->buf = new_buf; \
             memcpy(state->buf, src, n); \
             return 0; \
         }",
        // Direct owned call result handed off, then `memcpy(state->buf, ...)`.
        "void subject(struct State *state, const void *src, size_t n) { \
             state->buf = q_alloc(); \
             memcpy(state->buf, src, n); \
         }",
        // Direct owned call result handed off, then `memset(state->buf, 0, n)`.
        "void subject(struct State *state, size_t n) { \
             state->buf = q_alloc(); \
             memset(state->buf, 0, n); \
         }",
        // Nullable call result handed off, null-checked, then `memcpy`.
        "int subject(struct State *state, const void *src, size_t n) { \
             state->buf = q_maybe_alloc(); \
             if (!state->buf) return -1; \
             memcpy(state->buf, src, n); \
             return 0; \
         }",
        // Unbraced `if (n > 0) memcpy(state->buf, src, n);` after hand-off.
        "void subject(struct State *state, const void *src, size_t n) { \
             state->buf = q_alloc(); \
             if (n > 0) memcpy(state->buf, src, n); \
         }",
        // Pointer cast `(void *)state->buf` at a borrowed `memcpy` parameter.
        "void subject(struct State *state, const void *src, size_t n) { \
             state->buf = q_alloc(); \
             memcpy((void *)state->buf, src, n); \
         }",
        // Contracted `Borrowed` calls with `ResourceReturnMode::None`
        // (usable both as statements and in expressions).
        "int subject(struct State *state) { \
             state->buf = q_alloc(); \
             q_observe(state->buf); \
             return r_borrow_code(state->buf); \
         }",
        // Intervening sibling member update before borrowed `memcpy`.
        "void subject(struct State *state, const void *src, size_t n) { \
             state->buf = q_alloc(); \
             state->count = 1; \
             memcpy(state->buf, src, n); \
         }",
        // Multiple borrowed uses after hand-off (`memset`, `memcpy`, `q_observe`).
        "void subject(struct State *state, const void *src, size_t n) { \
             state->buf = q_alloc(); \
             memset(state->buf, 0, n); \
             memcpy(state->buf, src, n); \
             q_observe(state->buf); \
         }",
        // Direct scalar field write and read through the handed-off struct member.
        "int subject(struct State *state) { \
             state->node = q_alloc(); \
             state->node->val = 42; \
             return state->node->val; \
         }",
        // Sibling hand-off stores with post-store borrowed `memcpy` on the first.
        "void subject(struct State *state, const void *src, size_t n) { \
             state->buf = q_alloc(); \
             state->other_buf = q_alloc(); \
             memcpy(state->buf, src, n); \
         }",
        // A possibly-null value read only under a null test of the member.
        "void subject(struct State *state) { \
             state->node = q_maybe_alloc(); \
             if (state->node) { state->node->val = 1; } \
         }",
        "int subject(struct State *state) { \
             state->node = q_maybe_alloc(); \
             if (state->node == 0) { state->count = 0; return -1; } \
             state->node->val = 1; \
             return 0; \
         }",
    ] {
        let summary = analyse(body);
        assert_eq!(summary.status, AnalysisStatus::Safe, "{body}: {summary:?}");
        assert!(
            member_handoff::premise_carried(&summary),
            "{body}: expected mes_caller_slot premise"
        );
    }
}

// ---------------------------------------------------------------------------
// Refused: fail-closed negative controls
// ---------------------------------------------------------------------------

#[test]
fn non_borrowed_or_unsafe_post_store_uses_stay_refused() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        // Post-store release of the handed-off member.
        (
            "post-store q_free(state->buf)",
            "void subject(struct State *state) { \
                 state->buf = q_alloc(); \
                 q_free(state->buf); \
             }",
        ),
        // Post-store nullable release of the handed-off member.
        (
            "post-store q_nullable_free(state->buf)",
            "void subject(struct State *state) { \
                 state->buf = q_alloc(); \
                 q_nullable_free(state->buf); \
             }",
        ),
        // Post-store consume of the handed-off member.
        (
            "post-store q_consume(state->buf)",
            "void subject(struct State *state) { \
                 state->buf = q_alloc(); \
                 q_consume(state->buf); \
             }",
        ),
        // Post-store out-slot `&state->buf`.
        (
            "post-store q_make(&state->buf)",
            "void subject(struct State *state) { \
                 state->buf = q_alloc(); \
                 q_make((void **)&state->buf); \
             }",
        ),
        // Post-store uncontracted call on `state->buf`.
        (
            "post-store uncontracted call",
            "void subject(struct State *state) { \
                 state->buf = q_alloc(); \
                 use_uncontracted(state->buf); \
             }",
        ),
        // Post-store overwrite leaking `new_buf` (rebind to NULL).
        (
            "post-store overwrite to NULL",
            "int subject(struct State *state, const void *src, size_t n) { \
                 char *new_buf = q_maybe_alloc(); \
                 if (!new_buf) return -1; \
                 state->buf = new_buf; \
                 state->buf = 0; \
                 memcpy(state->buf, src, n); \
                 return 0; \
             }",
        ),
        // Post-store overwrite leaking `new_buf` (second allocation).
        (
            "post-store second hand-off overwrite",
            "void subject(struct State *state, const void *src, size_t n) { \
                 state->buf = q_alloc(); \
                 memcpy(state->buf, src, n); \
                 state->buf = q_alloc(); \
             }",
        ),
        // Post-store copy / alias escape of `state->buf`.
        (
            "post-store alias copy escape",
            "void subject(struct State *state, const void *src, size_t n) { \
                 state->buf = q_alloc(); \
                 char *alias = state->buf; \
                 memcpy(alias, src, n); \
             }",
        ),
        // Post-store `memcpy` whose alias return value is captured into a local.
        (
            "post-store memcpy alias return captured",
            "void subject(struct State *state, const void *src, size_t n) { \
                 state->buf = q_alloc(); \
                 char *alias = memcpy(state->buf, src, n); \
                 q_observe(alias); \
             }",
        ),
        // Post-store `memcpy` whose alias return value is returned.
        (
            "post-store memcpy alias return escaped",
            "void *subject(struct State *state, const void *src, size_t n) { \
                 state->buf = q_alloc(); \
                 return memcpy(state->buf, src, n); \
             }",
        ),
        // Post-store `q_free(state)` before `memcpy(state->buf, src, n)`.
        (
            "post-store free(state) before memcpy(state->buf, ...)",
            "void subject(struct State *state, const void *src, size_t n) { \
                 state->buf = q_alloc(); \
                 q_free(state); \
                 memcpy(state->buf, src, n); \
             }",
        ),
        // Post-store `take_state(state)` before `memcpy(state->buf, src, n)`.
        (
            "post-store uncontracted formal escape before memcpy",
            "void subject(struct State *state, const void *src, size_t n) { \
                 state->buf = q_alloc(); \
                 take_state(state); \
                 memcpy(state->buf, src, n); \
             }",
        ),
        // Post-store whole-formal borrowed call before `memcpy(state->buf, ...)`.
        (
            "post-store whole-formal call before memcpy",
            "void subject(struct State *state, const void *src, size_t n) { \
                 state->buf = q_alloc(); \
                 q_observe(state); \
                 memcpy(state->buf, src, n); \
             }",
        ),
        // Intervening aliasing write through another pointer before `memcpy`.
        (
            "post-store aliasing write through other pointer",
            "void subject(struct State *state, struct State *other, const void *src, size_t n) { \
                 state->buf = q_alloc(); \
                 other->buf = 0; \
                 memcpy(state->buf, src, n); \
             }",
        ),
        // Post-store indirect function-pointer call through `state->cb`.
        (
            "post-store indirect call state->cb(state->buf)",
            "void subject(struct State *state) { \
                 state->buf = q_alloc(); \
                 state->cb(state->buf); \
             }",
        ),
        // Post-store array subscript write `state->buf[0] = 'x'`.
        (
            "post-store subscript write",
            "void subject(struct State *state) { \
                 state->buf = q_maybe_alloc(); \
                 state->buf[0] = 'x'; \
             }",
        ),
        // Post-store deeper pointer hop `state->node->next->val = 1`.
        (
            "post-store deeper pointer hop",
            "void subject(struct State *state) { \
                 state->node = q_alloc(); \
                 state->node->next->val = 1; \
             }",
        ),
        // Pre-store member release without formal release stays fail-closed
        // (preserving `the_trace_state_setter_follows_its_tree`).
        (
            "pre-store free(state->buf) without formal release",
            "int subject(struct State *state, const void *src, size_t n) { \
                 char *new_buf = q_maybe_alloc(); \
                 if (!new_buf) return -1; \
                 q_nullable_free(state->buf); \
                 state->buf = new_buf; \
                 memcpy(state->buf, src, n); \
                 return 0; \
             }",
        ),
        // A possibly-null value read through the member with no null test, or
        // with a test that does not cover the use.
        (
            "null value: field write",
            "void subject(struct State *state) { \
                 state->node = q_maybe_alloc(); \
                 state->node->val = 1; \
             }",
        ),
        (
            "null value: field write through a local",
            "void subject(struct State *state) { \
                 struct Node *n = q_maybe_alloc(); \
                 state->node = n; \
                 state->node->val = 1; \
             }",
        ),
        (
            "null value: borrowed call",
            "void subject(struct State *state, const void *src, size_t n) { \
                 state->buf = q_maybe_alloc(); \
                 memcpy(state->buf, src, n); \
             }",
        ),
        (
            "null value: use before the test",
            "int subject(struct State *state) { \
                 state->node = q_maybe_alloc(); \
                 state->node->val = 1; \
                 if (!state->node) return -1; \
                 return 0; \
             }",
        ),
        (
            "null value: the null arm falls through",
            "void subject(struct State *state) { \
                 state->node = q_maybe_alloc(); \
                 if (!state->node) { state->count = 0; } \
                 state->node->val = 1; \
             }",
        ),
        (
            "null value: the null arm returns on one path only",
            "void subject(struct State *state, int c) { \
                 state->node = q_maybe_alloc(); \
                 if (!state->node) { if (c) return; } \
                 state->node->val = 1; \
             }",
        ),
        (
            "null value: the test is in another block",
            "void subject(struct State *state, int c) { \
                 state->node = q_maybe_alloc(); \
                 if (c) { if (!state->node) return; } \
                 state->node->val = 1; \
             }",
        ),
        (
            "null value: the use is in the null arm",
            "void subject(struct State *state) { \
                 state->node = q_maybe_alloc(); \
                 if (state->node) { state->count = 1; } else { state->node->val = 1; } \
             }",
        ),
        (
            "null value: a case label jumps over the test",
            "void subject(struct State *state, int c) { \
                 state->node = q_maybe_alloc(); \
                 switch (c) { \
                 case 0: if (!state->node) return; \
                 case 1: state->node->val = 1; \
                 } \
             }",
        ),
        (
            "null value: another member is tested",
            "void subject(struct State *state) { \
                 state->node = q_maybe_alloc(); \
                 if (!state->buf) return; \
                 state->node->val = 1; \
             }",
        ),
    ] {
        let summary = analyse(body);
        assert_ne!(
            summary.status,
            AnalysisStatus::Safe,
            "negative control `{label}` must stay non-Safe: {summary:?}"
        );
    }
}

#[test]
fn unit_lexical_borrowed_post_store_checks() {
    let borrowed = |callee: &str| match callee {
        "memcpy" | "memset" => {
            Some(member_handoff::BorrowedCallKind::AliasReturnDiscardedOnly { arity: 3 })
        }
        "q_observe" => Some(member_handoff::BorrowedCallKind::NoAliasReturn { arity: 1 }),
        _ => None,
    };
    let check = |text: &str| {
        let body = text.split(' ').collect::<Vec<_>>();
        let store_base = body.iter().position(|t| *t == "state").unwrap();
        let store_end = (store_base..body.len())
            .find(|&at| body[at] == ";")
            .unwrap();
        let arrows = member_handoff::place_and_formal_with_post_store_borrows(
            &body,
            "state",
            &["buf".to_owned()],
            store_base,
            store_end,
            borrowed,
        )?;
        if member_handoff::indirect_after_excluding(&body, "state", store_end, &arrows) {
            return Err(member_handoff::Reason::BorrowedUseAfter);
        }
        Ok(())
    };

    // Admitted post-store borrowed uses.
    assert_eq!(
        check("state -> buf = new_buf ; memcpy ( state -> buf , src , n ) ;"),
        Ok(())
    );
    assert_eq!(
        check("state -> buf = new_buf ; q_observe ( state -> buf ) ;"),
        Ok(())
    );
    assert_eq!(
        check("state -> buf = new_buf ; state -> buf -> val = 1 ;"),
        Ok(())
    );

    // Refused post-store uses.
    assert_eq!(
        check("state -> buf = new_buf ; q_free ( state -> buf ) ;"),
        Err(member_handoff::Reason::PlaceUsed)
    );
    assert_eq!(
        check("state -> buf = new_buf ; char * a = memcpy ( state -> buf , src , n ) ;"),
        Err(member_handoff::Reason::PlaceUsed)
    );
    assert_eq!(
        check("state -> buf = new_buf ; state -> cb ( state -> buf ) ;"),
        Err(member_handoff::Reason::PlaceUsed)
    );
    assert_eq!(
        check("state -> buf = new_buf ; state -> buf = 0 ;"),
        Err(member_handoff::Reason::PlaceUsed)
    );
    assert_eq!(
        check("state -> buf = new_buf ; state -> buf -> next -> val = 1 ;"),
        Err(member_handoff::Reason::PlaceUsed)
    );
    assert_eq!(
        check("state -> buf = new_buf ; other -> buf = 0 ; memcpy ( state -> buf , src , n ) ;"),
        Err(member_handoff::Reason::BorrowedUseAfter)
    );
    assert_eq!(
        check("state -> buf = new_buf ; state -> cb ( ) ; memcpy ( state -> buf , src , n ) ;"),
        Err(member_handoff::Reason::BorrowedUseAfter)
    );
}

/// Every case above, replayed and pinned by
/// `locks/member_handoff_borrowed_use_after.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_handoff_borrowed_use_after",
        "subject",
        "member_handoff_borrowed_use_after",
        &{
            let sources = contract_texts();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "borrowed_post_store_uses_are_admitted_under_mes_caller_slot",
                borrowed_post_store_uses_are_admitted_under_mes_caller_slot as fn(),
            ),
            (
                "non_borrowed_or_unsafe_post_store_uses_stay_refused",
                non_borrowed_or_unsafe_post_store_uses_stay_refused as fn(),
            ),
            (
                "unit_lexical_borrowed_post_store_checks",
                unit_lexical_borrowed_post_store_checks as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_handoff_borrowed_use_after.verdicts.lock"
    ));
}
