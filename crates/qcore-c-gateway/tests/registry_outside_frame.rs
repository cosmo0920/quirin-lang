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

//! Card CG22-REGISTRY-OUTSIDE-THE-FRAME (gateway rules 11p, 13w):
//! a callback registry accessed through a formal parameter
//! (`struct Reg *r; r->fn(p);`) or a struct member of a caller-supplied object
//! has no registration in force inside the calling body and must stay refused
//! (`Unknown`, never `Safe`), even when another function in the same
//! translation unit writes a contracted callback into `r->fn`, while an
//! in-frame local function pointer initialized to a contracted callee
//! certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Helper `void register_it(struct Reg *r) { r->fn = safe_cb; }` in the
//!      same TU does NOT close `void subject(struct Reg *r, void *p) { r->fn(p); }`
//!      (nor `(*r).fn(p)`, `r->sub.fn(p)`, or a tracked `q_alloc()` argument):
//!      all must stay `Unknown` (never `Safe`).
//!   2. Helper `void register_table(struct Reg *r) { r->table[0] = safe_cb; }`
//!      in the same TU does NOT close `void subject(struct Reg *r, int i, void *p)
//!      { r->table[i](p); }` (nor constant index `r->table[0](p)`): must stay
//!      `Unknown` (never `Safe`).
//!   3. Calling through a file-scope mutable `static void (*g_fn)(void *);` set
//!      in another function (or a file-scope mutable `static const void *
//!      (*g_const_ret)(void *) = r_const_ret;` whose return type is `const`-
//!      qualified) stays `Unknown` (never `Safe`).
//!   4. Calling through a member of a caller-supplied formal struct passed by
//!      value (`const struct Reg r; r.fn(p);`) stays `Unknown` (never `Safe`).
//! - Positive control:
//!   5. In-frame local function pointer `int (*fn)(void *) = r_borrow_code;
//!      fn(p);`, `int (*const fn)(void *) = r_borrow_code; fn(p);`, and direct
//!   contracted call `r_borrow_code(p);` certify `Safe` with certificate
//!   recheck.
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
struct SubReg {
    cb_t fn;
};
struct Reg {
    cb_t fn;
    cb_t table[4];
    struct SubReg sub;
};
void *q_alloc(void);
void q_free(void *p);
void safe_cb(void *p);
int r_borrow_code(void *p);
const void *r_const_ret(void *p);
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

extern fn safe_cb(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn r_borrow_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn r_const_ret(p: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "registry_outside_frame.qcore".to_owned(),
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
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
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
// 1. Formal registry pointer member stays Unknown despite same-TU helper
// ---------------------------------------------------------------------------

#[test]
fn formal_registry_member_stays_unknown_despite_same_tu_registration() {
    if !clang_available() {
        return;
    }
    for source in [
        "void register_it(struct Reg *r) { r->fn = safe_cb; }\n\
         void subject(struct Reg *r, void *p) { r->fn(p); }",
        "void register_it(struct Reg *r) { r->fn = safe_cb; }\n\
         void subject(struct Reg *r) { void *p = q_alloc(); r->fn(p); q_free(p); }",
        "void register_it(struct Reg *r) { r->fn = safe_cb; }\n\
         void subject(struct Reg *r, void *p) { (*r).fn(p); }",
        "void register_it(struct Reg *r) { r->sub.fn = safe_cb; }\n\
         void subject(struct Reg *r, void *p) { r->sub.fn(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "formal registry member must stay Unknown despite same-TU helper: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Formal registry table element stays Unknown despite same-TU helper
// ---------------------------------------------------------------------------

#[test]
fn formal_registry_table_element_stays_unknown_despite_same_tu_registration() {
    if !clang_available() {
        return;
    }
    for source in [
        "void register_table(struct Reg *r) { r->table[0] = safe_cb; }\n\
         void subject(struct Reg *r, int i, void *p) { r->table[i](p); }",
        "void register_table(struct Reg *r) { r->table[0] = safe_cb; }\n\
         void subject(struct Reg *r, void *p) { r->table[0](p); }",
        "void register_table(struct Reg *r) { r->table[0] = safe_cb; }\n\
         void subject(struct Reg *r, int i) { void *p = q_alloc(); r->table[i](p); q_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "formal registry table element must stay Unknown despite same-TU helper: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Mutable file-scope static function pointer stays Unknown
// ---------------------------------------------------------------------------

#[test]
fn mutable_file_scope_static_fnptr_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "static void (*g_fn)(void *);\n\
         void register_global(void) { g_fn = safe_cb; }\n\
         void subject(void *p) { g_fn(p); }",
        "static void (*g_fn)(void *) = safe_cb;\n\
         void register_global(void) { g_fn = safe_cb; }\n\
         void subject(void) { void *p = q_alloc(); g_fn(p); q_free(p); }",
        // Mutable pointer to a function returning a `const`-qualified type:
        // `const ` on the return type must not make the pointer itself `const`.
        "static const void *(*g_const_ret)(void *) = r_const_ret;\n\
         void register_const_ret(const void *(*cb)(void *)) { g_const_ret = cb; }\n\
         void subject(void) { void *p = q_alloc(); (void)g_const_ret(p); q_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "mutable file-scope static function pointer must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Caller-supplied formal struct passed by value stays Unknown
// ---------------------------------------------------------------------------

#[test]
fn formal_by_value_registry_member_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "void subject(const struct Reg r, void *p) { r.fn(p); }";
    let res = run(source);
    assert!(
        res.unknown() && !res.safe(),
        "caller-supplied by-value struct member must stay Unknown: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 5. Positive control: in-frame local function pointer certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn in_frame_local_contracted_fnptr_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "int subject(void) { void *p = q_alloc(); \
         int (*fn)(void *) = r_borrow_code; int rc = fn(p); q_free(p); return rc; }",
        "int subject(void) { void *p = q_alloc(); \
         int (*const fn)(void *) = r_borrow_code; int rc = fn(p); q_free(p); return rc; }",
        "int subject(void) { void *p = q_alloc(); \
         int rc = r_borrow_code(p); q_free(p); return rc; }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "in-frame local contracted fnptr or direct call must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/registry_outside_frame.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "registry_outside_frame",
        "subject",
        "registry_outside_frame",
        &verdict_lock::canonical_contracts_sha256(&[(
            "registry_outside_frame.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "formal_registry_member_stays_unknown_despite_same_tu_registration",
                formal_registry_member_stays_unknown_despite_same_tu_registration as fn(),
            ),
            (
                "formal_registry_table_element_stays_unknown_despite_same_tu_registration",
                formal_registry_table_element_stays_unknown_despite_same_tu_registration as fn(),
            ),
            (
                "mutable_file_scope_static_fnptr_stays_unknown",
                mutable_file_scope_static_fnptr_stays_unknown as fn(),
            ),
            (
                "formal_by_value_registry_member_stays_unknown",
                formal_by_value_registry_member_stays_unknown as fn(),
            ),
            (
                "in_frame_local_contracted_fnptr_certifies_safe",
                in_frame_local_contracted_fnptr_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/registry_outside_frame.verdicts.lock"));
}
