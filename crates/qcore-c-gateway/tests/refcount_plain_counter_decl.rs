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

//! Card REFCOUNT-PLAIN-COUNTER-DECLARATION (contract spec §C04.17, gateway
//! rules 13b and 13c): fail-closed separation of uncontracted atomic counter
//! primitives (`rd_atomic32_add`/`_sub`/`_set`), explicitly contracted
//! borrowed plain-counter operations, and reference-count keep/drop wrappers.
//!
//! - Negative fail-closed controls:
//!   1. Uncontracted atomic counter increment/decrement/set primitives
//!      (`rd_atomic32_add`, `rd_atomic32_sub`, `rd_atomic32_set`) stay
//!      refused (`Unknown`, never `Safe`) on both plain statistics counters
//!      and reference-count fields, including beside balanced `ref_keep`/`ref_drop`.
//!   2. Explicitly contracted borrowed plain-counter operations
//!      (`plain_counter64_add`, `plain_counter64_sub`, `plain_counter64_set`)
//!      cannot discharge a live `ref_keep(o)` or `ref_new()` obligation: the
//!      unbalanced reference stays non-`Safe` (`Leak` / `Unsafe`).
//!   3. Calling a contracted borrowed plain-counter operation on a handle
//!      after its possibly-final `ref_drop(o)` stays refused (`Unknown`,
//!      never `Safe`).
//! - Positive controls:
//!   4. Explicitly contracted borrowed plain-counter operations certify `Safe`
//!   (with certificate recheck) both standalone on a plain statistics
//!   counter and alongside balanced `ref_keep`/`ref_drop` and
//!   `ref_new`/`ref_drop`.
//!
//! All fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int`
//! and `long long` instead of plain `long`, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` for 32-bit
// counters, `long long` for 64-bit counters, no plain `long`, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef int int32_t;
typedef long long int64_t;
typedef struct { volatile int32_t val; } rd_atomic32_t;
typedef struct { volatile int64_t val; } rd_atomic64_t;
struct Obj {
    rd_atomic32_t refcnt;
    rd_atomic32_t stats32;
    rd_atomic64_t stats64;
};
int32_t rd_atomic32_add(rd_atomic32_t *ra, int32_t v);
int32_t rd_atomic32_sub(rd_atomic32_t *ra, int32_t v);
int32_t rd_atomic32_set(rd_atomic32_t *ra, int32_t v);
int64_t plain_counter64_add(rd_atomic64_t *ra, int64_t v);
int64_t plain_counter64_sub(rd_atomic64_t *ra, int64_t v);
int64_t plain_counter64_set(rd_atomic64_t *ra, int64_t v);
int64_t plain_counter64_get(rd_atomic64_t *ra);
void *ref_new(void);
void *ref_keep(void *p);
void ref_drop(void *p);
";

// `rd_atomic32_add`, `rd_atomic32_sub`, and `rd_atomic32_set` are deliberately
// omitted: they back both `rd_refcnt_t` and plain 32-bit counters.
const CONTRACTS_TEXT: &str = "\
module contract;

extern fn plain_counter64_add(ra: ptr<mut, u8>, v: i64) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ra);
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn plain_counter64_sub(ra: ptr<mut, u8>, v: i64) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ra);
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn plain_counter64_set(ra: ptr<mut, u8>, v: i64) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ra);
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn plain_counter64_get(ra: ptr<mut, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ra);
    ensures normal resource_return_none();
};

extern fn ref_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
    ensures normal resource_return_kind(reference);
};

extern fn ref_keep(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_kept(p);
    ensures normal resource_return_alias(p, nonnull);
};

extern fn ref_drop(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "refcount_plain_counter_decl.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent REFCOUNT-PLAIN-COUNTER-DECLARATION test: {reason}");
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

    fn mentions(&self, key: &str) -> bool {
        self.diagnostics.iter().any(|diag| diag.contains(key))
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
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Negative control: uncontracted atomic counter increment/decrement/set
//    primitives stay refused fail-closed (`Unknown`, never `Safe`)
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_atomic_counter_primitives_stay_unknown() {
    if !clang_available() {
        return;
    }
    for (callee, source) in [
        (
            "rd_atomic32_add",
            "void subject(struct Obj *o) {\n\
                 rd_atomic32_add(&o->stats32, 1);\n\
             }",
        ),
        (
            "rd_atomic32_sub",
            "void subject(struct Obj *o) {\n\
                 rd_atomic32_sub(&o->stats32, 1);\n\
             }",
        ),
        (
            "rd_atomic32_set",
            "void subject(struct Obj *o) {\n\
                 rd_atomic32_set(&o->stats32, 0);\n\
             }",
        ),
        (
            "rd_atomic32_add",
            "void subject(struct Obj *o) {\n\
                 rd_atomic32_add(&o->refcnt, 1);\n\
             }",
        ),
        (
            "rd_atomic32_sub",
            "void subject(struct Obj *o) {\n\
                 rd_atomic32_sub(&o->refcnt, 1);\n\
             }",
        ),
        (
            "rd_atomic32_add",
            "void subject(struct Obj *o) {\n\
                 ref_keep(o);\n\
                 rd_atomic32_add(&o->stats32, 1);\n\
                 ref_drop(o);\n\
             }",
        ),
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.unknown() && res.mentions(callee) && !res.mentions("Leak"),
            "uncontracted atomic counter primitive `{callee}` must stay Unknown (not Safe, not Leak): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative control: borrowed plain-counter operations cannot discharge a
//    live reference-count keep or acquire obligation
// ---------------------------------------------------------------------------

#[test]
fn borrowed_plain_counter_cannot_discharge_live_refcount_drop() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Obj *o) {\n\
             ref_keep(o);\n\
             plain_counter64_add(&o->stats64, 1);\n\
         }",
        "void subject(struct Obj *o) {\n\
             ref_keep(o);\n\
             plain_counter64_sub(&o->stats64, 1);\n\
         }",
        "void subject(struct Obj *o) {\n\
             ref_keep(o);\n\
             plain_counter64_set(&o->stats64, 0);\n\
         }",
        "void subject(void) {\n\
             struct Obj *o = ref_new();\n\
             plain_counter64_sub(&o->stats64, 1);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.mentions("Leak"),
            "borrowed plain-counter operation must not discharge a live refcount obligation: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative control: borrowed plain-counter operation after a possibly-final
//    refcount drop stays refused (`Unknown`, never `Safe`)
// ---------------------------------------------------------------------------

#[test]
fn borrowed_plain_counter_after_final_drop_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Obj *o) {\n\
             ref_keep(o);\n\
             ref_drop(o);\n\
             plain_counter64_add(&o->stats64, 1);\n\
         }",
        "void subject(void) {\n\
             struct Obj *o = ref_new();\n\
             ref_drop(o);\n\
             plain_counter64_sub(&o->stats64, 1);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.unknown(),
            "borrowed plain-counter access after possibly-final ref_drop must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Positive control: explicitly contracted borrowed plain-counter primitive
//    certifies Safe standalone and alongside balanced refcount keep/drop
// ---------------------------------------------------------------------------

#[test]
fn contracted_plain_counter_certifies_safe_with_balanced_refcount() {
    if !clang_available() {
        return;
    }
    for source in [
        "long long subject(struct Obj *o) {\n\
             plain_counter64_add(&o->stats64, 1);\n\
             plain_counter64_sub(&o->stats64, 1);\n\
             plain_counter64_set(&o->stats64, 0);\n\
             return plain_counter64_get(&o->stats64);\n\
         }",
        "void subject(struct Obj *o) {\n\
             ref_keep(o);\n\
             plain_counter64_add(&o->stats64, 1);\n\
             plain_counter64_sub(&o->stats64, 1);\n\
             plain_counter64_set(&o->stats64, 0);\n\
             ref_drop(o);\n\
         }",
        "void subject(void) {\n\
             struct Obj *o = ref_new();\n\
             plain_counter64_add(&o->stats64, 1);\n\
             plain_counter64_set(&o->stats64, 0);\n\
             ref_drop(o);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "contracted plain counter standalone or beside balanced refcount keep/drop must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/refcount_plain_counter_decl.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_plain_counter_decl",
        "subject",
        "refcount_plain_counter_decl",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_plain_counter_decl.qv",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_atomic_counter_primitives_stay_unknown",
                uncontracted_atomic_counter_primitives_stay_unknown as fn(),
            ),
            (
                "borrowed_plain_counter_cannot_discharge_live_refcount_drop",
                borrowed_plain_counter_cannot_discharge_live_refcount_drop as fn(),
            ),
            (
                "borrowed_plain_counter_after_final_drop_stays_unknown",
                borrowed_plain_counter_after_final_drop_stays_unknown as fn(),
            ),
            (
                "contracted_plain_counter_certifies_safe_with_balanced_refcount",
                contracted_plain_counter_certifies_safe_with_balanced_refcount as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/refcount_plain_counter_decl.verdicts.lock"
    ));
}
