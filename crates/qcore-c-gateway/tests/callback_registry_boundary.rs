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

//! Card CG22-CALLBACK-REGISTRY-CONTRACT (gateway rules 11p, 12k, 13u–13y):
//! callback registration calls (`register_cb(ctx, my_cb, p)` without a
//! callback-capture contract vocabulary) and callback invocations through a
//! struct member (`ctx->cb(ctx->data)`) must stay fail-closed:
//!
//! - Negative fail-closed controls:
//!   1. Uncontracted `register_cb(ctx, my_cb, p)` passing a function designator
//!      and tracked `q_alloc()` userdata stays `Unknown` (never `Safe`) and
//!      never silently discharges or drops `p`'s custody.
//!   2. Storing `ctx->cb = my_cb; ctx->data = p;` and invoking
//!      `ctx->cb(ctx->data);` stays `Unknown` (never `Safe`) and never silently
//!      discharges custody.
//!   3. Calling a contracted `Borrowed` registration function on a leaked
//!      `q_alloc()` userdata catches `Leak` (`Unsafe`, never `Safe`).
//! - Positive control:
//!   4. Direct contracted `Borrowed` call on a freed-before-exit `q_alloc()`
//!   pointer certifies `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef void (*cb_t)(void *);
struct cb_ctx {
    cb_t cb;
    void *data;
};
void *q_alloc(void);
void q_free(void *p);
void q_observe(void *p);
int q_observe_code(void *p);
void my_cb(void *p);
void register_cb(struct cb_ctx *ctx, cb_t cb, void *data);
void register_cb_borrowed(struct cb_ctx *ctx, cb_t cb, void *data);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn q_observe_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn register_cb_borrowed(ctx: ptr<mut, u8>, cb: fnptr, data: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(data);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "callback_registry_boundary.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn unsafe_(&self) -> bool {
        self.status == AnalysisStatus::Unsafe
    }

    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, LegacyDiagnosticKind::Leak { .. }))
    }
}

fn run(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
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
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Uncontracted callback registration stays Unknown and never drops custody
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_callback_registration_stays_unknown_and_never_discharges_custody() {
    if !clang_available() {
        return;
    }
    // Uncontracted `register_cb(ctx, my_cb, p)` followed by `q_free(p)` must
    // stay `Unknown` (never `Safe`).
    for source in [
        "void subject(struct cb_ctx *ctx) { void *p = q_alloc(); register_cb(ctx, my_cb, p); q_free(p); }",
        "void subject(struct cb_ctx *ctx) { void *p = q_alloc(); register_cb(ctx, &my_cb, p); q_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "uncontracted callback registration must stay Unknown: {source}\n{res:?}"
        );
    }

    // Without `q_free(p)`, passing tracked userdata to an uncontracted
    // registration call must never silently discharge custody or certify Safe.
    let leaked = run(
        "void subject(struct cb_ctx *ctx) { void *p = q_alloc(); register_cb(ctx, my_cb, p); }",
    );
    assert!(
        !leaked.safe() && (leaked.unknown() || leaked.unsafe_()),
        "uncontracted registration without release must never certify Safe: {leaked:?}"
    );
    assert!(
        leaked.has_leak() || leaked.unknown(),
        "uncontracted registration must retain leak/unknown evidence: {leaked:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Struct-member callback store & invocation stays Unknown (never Safe)
// ---------------------------------------------------------------------------

#[test]
fn member_callback_store_and_invocation_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct cb_ctx *ctx) { void *p = q_alloc(); \
         ctx->cb = my_cb; ctx->data = p; ctx->cb(ctx->data); q_free(p); }",
        "void subject(struct cb_ctx *ctx) { void *p = q_alloc(); \
         ctx->cb = my_cb; ctx->data = p; (*ctx->cb)(ctx->data); q_free(p); }",
        "void subject(struct cb_ctx *ctx) { void *p = q_alloc(); \
         ctx->cb(p); q_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "struct-member callback invocation must stay Unknown: {source}\n{res:?}"
        );
    }

    // Without `q_free(p)`, storing `p` in `ctx->data` and invoking through
    // `ctx->cb(ctx->data)` must never silently discharge custody or certify Safe.
    let leaked = run("void subject(struct cb_ctx *ctx) { void *p = q_alloc(); \
         ctx->cb = my_cb; ctx->data = p; ctx->cb(ctx->data); }");
    assert!(
        !leaked.safe() && (leaked.unknown() || leaked.unsafe_()),
        "member callback store & invoke without release must never certify Safe: {leaked:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Contracted Borrowed registration on leaked userdata catches Leak
// ---------------------------------------------------------------------------

#[test]
fn contracted_borrowed_registration_catches_leaked_userdata() {
    if !clang_available() {
        return;
    }
    let res = run("void subject(struct cb_ctx *ctx) { void *p = q_alloc(); \
         register_cb_borrowed(ctx, my_cb, p); }");
    assert!(
        res.unsafe_() && !res.safe(),
        "contracted Borrowed registration on leaked userdata must be Unsafe: {res:?}"
    );
    assert!(
        res.has_leak(),
        "contracted Borrowed registration on leaked userdata must report Leak: {res:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive control: direct contracted borrowed call on freed-before-exit ptr
// ---------------------------------------------------------------------------

#[test]
fn direct_contracted_borrowed_call_with_release_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(void) { void *p = q_alloc(); q_observe(p); q_free(p); }",
        "int subject(void) { void *p = q_alloc(); int rc = q_observe_code(p); q_free(p); return rc; }",
        "void subject(struct cb_ctx *ctx) { void *p = q_alloc(); \
         register_cb_borrowed(ctx, my_cb, p); q_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "direct contracted borrowed call with release before exit must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/callback_registry_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callback_registry_boundary",
        "subject",
        "callback_registry_boundary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "callback_registry_boundary.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_callback_registration_stays_unknown_and_never_discharges_custody",
                uncontracted_callback_registration_stays_unknown_and_never_discharges_custody
                    as fn(),
            ),
            (
                "member_callback_store_and_invocation_stays_unknown",
                member_callback_store_and_invocation_stays_unknown as fn(),
            ),
            (
                "contracted_borrowed_registration_catches_leaked_userdata",
                contracted_borrowed_registration_catches_leaked_userdata as fn(),
            ),
            (
                "direct_contracted_borrowed_call_with_release_certifies_safe",
                direct_contracted_borrowed_call_with_release_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callback_registry_boundary.verdicts.lock"
    ));
}
