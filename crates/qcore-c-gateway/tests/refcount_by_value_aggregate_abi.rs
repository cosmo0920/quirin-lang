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

//! Card REFCOUNT-BY-VALUE-AGGREGATE-ABI (gateway rules 12u, 13b, 13c):
//! callees that take or return a C `struct` by value (`struct ReplyQ` carrying
//! a pointer field `void *q`, modeling `rd_kafka_replyq_t`) stay undeclarable
//! / fail-closed in the custody/refcount gateway (`Unknown` or non-`Safe`,
//! never `Safe`), while passing a pointer `struct ReplyQ *q` to a contracted
//! `Borrowed` callee certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Calling an uncontracted function taking `struct ReplyQ` by value
//!      (`consume_by_val(rq);`) stays non-`Safe` (`Unknown`).
//!   2. Calling a function returning `struct ReplyQ` by value
//!      (`struct ReplyQ rq = make_by_val();`), whether uncontracted or
//!      declared `-> record` (which `legacy_declared_abi` withdraws because
//!      `struct ReplyQ` has a pointer field), stays non-`Safe` (`Unknown`).
//!   3. Packing a `ref_new()` or `q_alloc()` pointer into `struct ReplyQ` and
//!      passing it by value (to either an uncontracted `consume_by_val(rq)` or
//!      a `Borrowed`-only `record` callee `consume_by_val_record(rq)`) stays
//!      non-`Safe`.
//!   4. The contract loader rejects custody or reference-count clauses
//!      (`resource_released`, `resource_reference_kept`,
//!      `resource_reference_dropped`, `resource_return_owned`) on `record` ABI
//!      positions.
//! - Positive control:
//!   5. Passing a pointer `struct ReplyQ *q` to a contracted `Borrowed` callee
//!   (`use_by_ptr(q);`) certifies `Safe` (with certificate recheck).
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
struct ReplyQ {
    void *q;
    int version;
    size_t len;
};
void *ref_new(void);
void ref_use(void *p);
void ref_drop(void *p);
void *q_alloc(size_t n);
void q_free(void *p);
void consume_by_val(struct ReplyQ q);
void consume_by_val_record(struct ReplyQ q);
struct ReplyQ make_by_val(void);
struct ReplyQ make_by_val_contracted(void);
void use_by_ptr(struct ReplyQ *q);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn ref_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
    ensures normal resource_return_kind(reference);
};

extern fn ref_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn ref_drop(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p);
    ensures normal resource_return_none();
};

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn consume_by_val_record(q: record) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_return_none();
};

extern fn make_by_val_contracted() -> record
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn use_by_ptr(q: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "refcount_by_value_aggregate_abi.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files)
        .expect("synthetic refcount by-value aggregate ABI contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent REFCOUNT-BY-VALUE-AGGREGATE-ABI test: {reason}");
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
// 1. Negative fail-closed control: uncontracted callee taking `struct ReplyQ`
//    by value stays non-Safe (Unknown)
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_by_value_struct_param_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct ReplyQ rq) {\n\
             consume_by_val(rq);\n\
         }",
        "void subject(struct ReplyQ *p) {\n\
             consume_by_val(*p);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe() && result.unknown(),
            "uncontracted by-value struct parameter must stay Unknown, got {result:?} for:\n{source}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed control: callee returning pointer-bearing
//    `struct ReplyQ` by value stays non-Safe (Unknown), whether uncontracted
//    or declared `-> record` (withdrawn by declared-ABI check)
// ---------------------------------------------------------------------------

#[test]
fn by_value_pointer_bearing_struct_return_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) {\n\
             struct ReplyQ rq = make_by_val();\n\
             use_by_ptr(&rq);\n\
         }",
        "void subject(void) {\n\
             struct ReplyQ rq = make_by_val_contracted();\n\
             use_by_ptr(&rq);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe() && result.unknown(),
            "by-value pointer-bearing struct return must stay Unknown, got {result:?} for:\n{source}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed control: passing a `struct ReplyQ` carrying a
//    `ref_new()` or `q_alloc()` pointer by value stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn by_value_struct_carrying_ref_or_owned_pointer_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) {\n\
             void *r = ref_new();\n\
             struct ReplyQ rq = { .q = r, .version = 1, .len = 0 };\n\
             consume_by_val(rq);\n\
         }",
        "void subject(void) {\n\
             void *r = ref_new();\n\
             struct ReplyQ rq = { .q = r, .version = 1, .len = 0 };\n\
             consume_by_val_record(rq);\n\
         }",
        "void subject(void) {\n\
             void *r = q_alloc(16);\n\
             struct ReplyQ rq = { .q = r, .version = 1, .len = 16 };\n\
             consume_by_val(rq);\n\
         }",
        "void subject(void) {\n\
             void *r = q_alloc(16);\n\
             struct ReplyQ rq = { .q = r, .version = 1, .len = 16 };\n\
             consume_by_val_record(rq);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe(),
            "passing struct carrying ref_new()/q_alloc() by value must stay non-Safe, got {result:?} for:\n{source}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed control: contract loader rejects custody and
//    reference-count clauses on `record` ABI positions
// ---------------------------------------------------------------------------

#[test]
fn loader_rejects_custody_and_refcount_clauses_on_record_abi() {
    for (name, text) in [
        (
            "record_released",
            "\
module contract;
extern fn bad_release(q: record) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(q, nullable);
    ensures normal resource_return_none();
};
",
        ),
        (
            "record_ref_kept",
            "\
module contract;
extern fn bad_keep(q: record) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_reference_kept(q);
    ensures normal resource_return_none();
};
",
        ),
        (
            "record_ref_dropped",
            "\
module contract;
extern fn bad_drop(q: record) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_reference_dropped(q);
    ensures normal resource_return_none();
};
",
        ),
        (
            "record_return_owned",
            "\
module contract;
extern fn bad_make() -> record
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};
",
        ),
    ] {
        let files = BTreeMap::from([(format!("{name}.qcore"), text.to_owned())]);
        assert!(
            load_resource_contract_sources(&files).is_err(),
            "contract loader must reject `{name}` on `record` ABI type"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Positive control: passing `struct ReplyQ *q` to a contracted `Borrowed`
//    callee (`use_by_ptr(q)`) certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn by_pointer_borrowed_callee_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct ReplyQ *q) {\n\
             use_by_ptr(q);\n\
         }",
        "void subject(struct ReplyQ *q) {\n\
             void *r = ref_new();\n\
             use_by_ptr(q);\n\
             ref_use(r);\n\
             ref_drop(r);\n\
         }",
        "void subject(struct ReplyQ *q) {\n\
             void *p = q_alloc(16);\n\
             use_by_ptr(q);\n\
             q_free(p);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            result.safe(),
            "passing struct ReplyQ *q to contracted Borrowed callee must certify Safe, got {result:?} for:\n{source}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/refcount_by_value_aggregate_abi.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_by_value_aggregate_abi",
        "subject",
        "refcount_by_value_aggregate_abi",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_by_value_aggregate_abi.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_by_value_struct_param_stays_non_safe",
                uncontracted_by_value_struct_param_stays_non_safe as fn(),
            ),
            (
                "by_value_pointer_bearing_struct_return_stays_non_safe",
                by_value_pointer_bearing_struct_return_stays_non_safe as fn(),
            ),
            (
                "by_value_struct_carrying_ref_or_owned_pointer_stays_non_safe",
                by_value_struct_carrying_ref_or_owned_pointer_stays_non_safe as fn(),
            ),
            (
                "loader_rejects_custody_and_refcount_clauses_on_record_abi",
                loader_rejects_custody_and_refcount_clauses_on_record_abi as fn(),
            ),
            (
                "by_pointer_borrowed_callee_certifies_safe",
                by_pointer_borrowed_callee_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/refcount_by_value_aggregate_abi.verdicts.lock"
    ));
}
