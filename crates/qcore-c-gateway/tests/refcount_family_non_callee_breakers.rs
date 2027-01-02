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

//! Card REFCOUNT-FAMILY-NON-CALLEE-BREAKERS (gateway rules 13b, 13c, 13d;
//! contract spec §C04.17): fail-closed withdrawal of declared reference-family
//! members (`obj_new`, `obj_keep`, `obj_put`) whose locally defined body hits
//! a non-callee breaker (inline assembly, indirect function-pointer call, or
//! non-local exit), keeping callers `Unknown` (never `Safe`).
//!
//! - Negative fail-closed controls:
//!   1. Declared `obj_keep` body containing inline `__asm__` withdraws
//!      `obj_keep` (`reference-withdrawn`) so callers stay `Unknown`.
//!   2. Declared `obj_put` body containing inline `__asm__` withdraws
//!      `obj_put` (`reference-withdrawn`) so callers stay `Unknown`.
//!   3. Declared `obj_keep` body containing an indirect function-pointer call
//!      (`(*g_hook)()` or `p->on_event(p)`) withdraws `obj_keep`
//!      (`reference-withdrawn`) so callers stay `Unknown`.
//!   4. Declared `obj_put` body containing an indirect function-pointer call
//!      (`(*g_hook)()` or `p->on_event(p)`) withdraws `obj_put`
//!      (`reference-withdrawn`) so callers stay `Unknown`.
//!   5. Declared `obj_put` body containing a declared `resource_non_local_exit()`
//!      call withdraws `obj_put` (`reference-withdrawn`) so callers stay
//!      `Unknown`.
//!   6. Declared `obj_new` body containing inline `__asm__` or an indirect
//!      function-pointer call withdraws `obj_new` (`reference-withdrawn`) so
//!      callers stay `Unknown`.
//! - Positive controls:
//!   7. Clean declared extern `obj_new`/`obj_keep`/`obj_put` certifies balanced
//!   callers (`obj_new` + `obj_put`, `obj_new` + `obj_keep` + 2x `obj_put`,
//!   and borrowed `obj_keep` + `obj_put`) as `Safe` with certificate recheck.
//!   8. Clean locally defined validated `obj_keep`/`obj_put` (no non-callee
//!   breaker) certifies balanced callers as `Safe` with certificate recheck.
//!   9. Under the clean standing family, unbalanced callers (omitted drop or
//!   double drop) stay non-`Safe`.
//!
//! All fixtures are strictly LLP64-safe (`__SIZE_TYPE__` instead of `size_t`,
//! no plain `long`, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const TYPES_PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Obj;
typedef void (*obj_hook_fn)(struct Obj *p);
struct Obj {
    int refcnt;
    obj_hook_fn on_event;
};
void *q_malloc(size_t n);
void q_free(void *p);
void obj_use(struct Obj *p);
void abort_nonlocal(void);
static void (*g_hook)(void);
";

const EXTERN_FAMILY_DECLS: &str = "\
struct Obj *obj_new(void);
struct Obj *obj_keep(struct Obj *p);
void obj_put(struct Obj *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_malloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn obj_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn abort_nonlocal() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_non_local_exit();
    ensures normal resource_return_none();
};

extern fn obj_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
    ensures normal resource_return_kind(reference);
};

extern fn obj_keep(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_kept(p);
    ensures normal resource_return_alias(p, nonnull);
};

extern fn obj_put(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "refcount_family_non_callee_breakers.qv".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic .qv contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent REFCOUNT-FAMILY-NON-CALLEE-BREAKERS test: {reason}"
            );
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn mentions(&self, needle: &str) -> bool {
        self.diagnostics.iter().any(|diag| diag.contains(needle))
    }
}

fn run(body_and_subject: &str) -> Run {
    let text = format!("{TYPES_PRELUDE}\n{body_and_subject}\n");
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
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Negative controls: inline __asm__ in keep / drop / new bodies withdraws
//    the reference family and keeps callers Unknown (never Safe)
// ---------------------------------------------------------------------------

#[test]
fn inline_asm_in_keep_body_withdraws_family_and_keeps_caller_unknown() {
    if !clang_available() {
        return;
    }
    let res = run("struct Obj *obj_new(void);\n\
         void obj_put(struct Obj *p);\n\
         struct Obj *obj_keep(struct Obj *p) {\n\
             p->refcnt++;\n\
             __asm__ volatile (\"\" ::: \"memory\");\n\
             return p;\n\
         }\n\
         void subject(struct Obj *p) {\n\
             obj_keep(p);\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }");
    assert!(
        res.unknown() && res.mentions("reference-withdrawn"),
        "expected Unknown with reference-withdrawn when obj_keep has inline asm, got {res:?}"
    );
}

#[test]
fn inline_asm_in_drop_body_withdraws_family_and_keeps_caller_unknown() {
    if !clang_available() {
        return;
    }
    let res = run("struct Obj *obj_new(void);\n\
         struct Obj *obj_keep(struct Obj *p);\n\
         void obj_put(struct Obj *p) {\n\
             __asm__ volatile (\"\" ::: \"memory\");\n\
             if (--p->refcnt == 0) {\n\
                 q_free(p);\n\
             }\n\
         }\n\
         void subject(void) {\n\
             struct Obj *p = obj_new();\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }");
    assert!(
        res.unknown() && res.mentions("reference-withdrawn"),
        "expected Unknown with reference-withdrawn when obj_put has inline asm, got {res:?}"
    );
}

#[test]
fn inline_asm_in_new_body_withdraws_family_and_keeps_caller_unknown() {
    if !clang_available() {
        return;
    }
    let res = run("void obj_put(struct Obj *p);\n\
         struct Obj *obj_new(void) {\n\
             struct Obj *p = (struct Obj *)q_malloc(sizeof(struct Obj));\n\
             p->refcnt = 1;\n\
             __asm__ volatile (\"\" ::: \"memory\");\n\
             return p;\n\
         }\n\
         void subject(void) {\n\
             struct Obj *p = obj_new();\n\
             obj_put(p);\n\
         }");
    assert!(
        res.unknown() && res.mentions("reference-withdrawn"),
        "expected Unknown with reference-withdrawn when obj_new has inline asm, got {res:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative controls: indirect function-pointer calls in keep / drop / new
//    bodies withdraw the reference family and keep callers Unknown
// ---------------------------------------------------------------------------

#[test]
fn indirect_call_in_keep_body_withdraws_family_and_keeps_caller_unknown() {
    if !clang_available() {
        return;
    }
    for (label, keep_body) in [
        (
            "parenthesised_fn_ptr",
            "struct Obj *obj_keep(struct Obj *p) {\n\
                 p->refcnt++;\n\
                 (*g_hook)();\n\
                 return p;\n\
             }",
        ),
        (
            "member_fn_ptr",
            "struct Obj *obj_keep(struct Obj *p) {\n\
                 p->refcnt++;\n\
                 p->on_event(p);\n\
                 return p;\n\
             }",
        ),
    ] {
        let source = format!(
            "struct Obj *obj_new(void);\n\
             void obj_put(struct Obj *p);\n\
             {keep_body}\n\
             void subject(struct Obj *p) {{\n\
                 obj_keep(p);\n\
                 obj_use(p);\n\
                 obj_put(p);\n\
             }}"
        );
        let res = run(&source);
        assert!(
            res.unknown() && res.mentions("reference-withdrawn"),
            "[{label}] expected Unknown with reference-withdrawn, got {res:?}"
        );
    }
}

#[test]
fn indirect_call_in_drop_body_withdraws_family_and_keeps_caller_unknown() {
    if !clang_available() {
        return;
    }
    for (label, drop_body) in [
        (
            "parenthesised_fn_ptr",
            "void obj_put(struct Obj *p) {\n\
                 (*g_hook)();\n\
                 if (--p->refcnt == 0) {\n\
                     q_free(p);\n\
                 }\n\
             }",
        ),
        (
            "member_fn_ptr",
            "void obj_put(struct Obj *p) {\n\
                 if (--p->refcnt == 0) {\n\
                     p->on_event(p);\n\
                 }\n\
             }",
        ),
    ] {
        let source = format!(
            "struct Obj *obj_new(void);\n\
             struct Obj *obj_keep(struct Obj *p);\n\
             {drop_body}\n\
             void subject(void) {{\n\
                 struct Obj *p = obj_new();\n\
                 obj_use(p);\n\
                 obj_put(p);\n\
             }}"
        );
        let res = run(&source);
        assert!(
            res.unknown() && res.mentions("reference-withdrawn"),
            "[{label}] expected Unknown with reference-withdrawn, got {res:?}"
        );
    }
}

#[test]
fn indirect_call_in_new_body_withdraws_family_and_keeps_caller_unknown() {
    if !clang_available() {
        return;
    }
    let res = run("void obj_put(struct Obj *p);\n\
         struct Obj *obj_new(void) {\n\
             struct Obj *p = (struct Obj *)q_malloc(sizeof(struct Obj));\n\
             p->refcnt = 1;\n\
             (*g_hook)();\n\
             return p;\n\
         }\n\
         void subject(void) {\n\
             struct Obj *p = obj_new();\n\
             obj_put(p);\n\
         }");
    assert!(
        res.unknown() && res.mentions("reference-withdrawn"),
        "expected Unknown with reference-withdrawn when obj_new has indirect call, got {res:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative control: declared non-local exit in drop body withdraws family
// ---------------------------------------------------------------------------

#[test]
fn non_local_exit_in_drop_body_withdraws_family_and_keeps_caller_unknown() {
    if !clang_available() {
        return;
    }
    let res = run("struct Obj *obj_new(void);\n\
         void obj_put(struct Obj *p) {\n\
             if (--p->refcnt == 0) {\n\
                 abort_nonlocal();\n\
             }\n\
         }\n\
         void subject(void) {\n\
             struct Obj *p = obj_new();\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }");
    assert!(
        res.unknown() && res.mentions("reference-withdrawn"),
        "expected Unknown with reference-withdrawn when obj_put calls non-local exit, got {res:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive controls: clean declared extern family and clean locally
//    validated family certify balanced callers Safe (and reject unbalanced)
// ---------------------------------------------------------------------------

#[test]
fn clean_extern_family_certifies_balanced_callers_safe() {
    if !clang_available() {
        return;
    }
    for (label, caller) in [
        (
            "acquire_and_drop",
            "void subject(void) {\n\
                 struct Obj *p = obj_new();\n\
                 obj_use(p);\n\
                 obj_put(p);\n\
             }",
        ),
        (
            "acquire_keep_and_double_drop",
            "void subject(void) {\n\
                 struct Obj *p = obj_new();\n\
                 struct Obj *q = obj_keep(p);\n\
                 obj_use(q);\n\
                 obj_put(q);\n\
                 obj_use(p);\n\
                 obj_put(p);\n\
             }",
        ),
        (
            "borrowed_keep_and_drop",
            "void subject(struct Obj *p) {\n\
                 obj_keep(p);\n\
                 obj_use(p);\n\
                 obj_put(p);\n\
             }",
        ),
    ] {
        let source = format!("{EXTERN_FAMILY_DECLS}\n{caller}");
        let res = run(&source);
        assert!(res.safe(), "[{label}] expected Safe, got {res:?}");
    }
}

#[test]
fn clean_validated_local_keep_and_drop_bodies_certify_balanced_caller_safe() {
    if !clang_available() {
        return;
    }
    let res = run("struct Obj *obj_new(void);\n\
         struct Obj *obj_keep(struct Obj *p) {\n\
             p->refcnt++;\n\
             return p;\n\
         }\n\
         void obj_put(struct Obj *p) {\n\
             if (--p->refcnt == 0) {\n\
                 q_free(p);\n\
             }\n\
         }\n\
         void subject(void) {\n\
             struct Obj *p = obj_new();\n\
             obj_keep(p);\n\
             obj_use(p);\n\
             obj_put(p);\n\
             obj_put(p);\n\
         }");
    assert!(
        res.safe(),
        "expected Safe for balanced caller over clean validated local bodies, got {res:?}"
    );
}

#[test]
fn clean_extern_family_keeps_unbalanced_callers_non_safe() {
    if !clang_available() {
        return;
    }
    let leak = run(&format!(
        "{EXTERN_FAMILY_DECLS}\n\
         void subject(void) {{\n\
             struct Obj *p = obj_new();\n\
             obj_use(p);\n\
         }}"
    ));
    assert!(
        !leak.safe() && leak.mentions("Leak"),
        "expected non-Safe Leak for omitted drop, got {leak:?}"
    );

    let double_drop = run(&format!(
        "{EXTERN_FAMILY_DECLS}\n\
         void subject(void) {{\n\
             struct Obj *p = obj_new();\n\
             obj_put(p);\n\
             obj_put(p);\n\
         }}"
    ));
    assert!(
        !double_drop.safe() && double_drop.mentions("DoubleRelease"),
        "expected non-Safe DoubleRelease for double drop, got {double_drop:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/refcount_family_non_callee_breakers.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_family_non_callee_breakers",
        "subject",
        "refcount_family_non_callee_breakers",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_family_non_callee_breakers.qv",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "inline_asm_in_keep_body_withdraws_family_and_keeps_caller_unknown",
                inline_asm_in_keep_body_withdraws_family_and_keeps_caller_unknown as fn(),
            ),
            (
                "inline_asm_in_drop_body_withdraws_family_and_keeps_caller_unknown",
                inline_asm_in_drop_body_withdraws_family_and_keeps_caller_unknown as fn(),
            ),
            (
                "inline_asm_in_new_body_withdraws_family_and_keeps_caller_unknown",
                inline_asm_in_new_body_withdraws_family_and_keeps_caller_unknown as fn(),
            ),
            (
                "indirect_call_in_keep_body_withdraws_family_and_keeps_caller_unknown",
                indirect_call_in_keep_body_withdraws_family_and_keeps_caller_unknown as fn(),
            ),
            (
                "indirect_call_in_drop_body_withdraws_family_and_keeps_caller_unknown",
                indirect_call_in_drop_body_withdraws_family_and_keeps_caller_unknown as fn(),
            ),
            (
                "indirect_call_in_new_body_withdraws_family_and_keeps_caller_unknown",
                indirect_call_in_new_body_withdraws_family_and_keeps_caller_unknown as fn(),
            ),
            (
                "non_local_exit_in_drop_body_withdraws_family_and_keeps_caller_unknown",
                non_local_exit_in_drop_body_withdraws_family_and_keeps_caller_unknown as fn(),
            ),
            (
                "clean_extern_family_certifies_balanced_callers_safe",
                clean_extern_family_certifies_balanced_callers_safe as fn(),
            ),
            (
                "clean_validated_local_keep_and_drop_bodies_certify_balanced_caller_safe",
                clean_validated_local_keep_and_drop_bodies_certify_balanced_caller_safe as fn(),
            ),
            (
                "clean_extern_family_keeps_unbalanced_callers_non_safe",
                clean_extern_family_keeps_unbalanced_callers_non_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/refcount_family_non_callee_breakers.verdicts.lock"
    ));
}
