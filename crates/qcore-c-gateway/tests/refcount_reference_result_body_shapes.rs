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

//! Card `REFCOUNT-REFERENCE-RESULT-BODY-SHAPES` — fail-closed boundary for
//! reference-returning lookup and creator body shapes under gateway rule 13d.
//!
//! Negative fail-closed controls (all stay non-`Safe`):
//! * Declared lookup returning a struct member without `obj_keep` (`return
//!   b->item;` and `void *p = b->item; return p;`): withdrawn by rule 13d
//!   (`reference-withdrawn`).
//! * Conditional keep of a member read (`if ((p = b->item)) obj_keep(p);
//!   return p;`, `rd_kafka_q_fwd_get` / `rd_kafka_toppar_broker` shape):
//!   withdrawn by rule 13d (`reference-withdrawn`).
//! * List-walk lookup kept at `break` (`rd_kafka_topic_find_fl` shape):
//!   withdrawn by rule 13d (`reference-withdrawn`).
//! * Lookup calling an uncontracted inner helper before `obj_keep` — both
//!   the local-assignment shape (withdrawn by rule 13d) and the direct
//!   `return obj_keep(p);` shape (lookup body fails closed on the
//!   uncontracted callee) — keep the overall unit non-`Safe`.
//! * Conditional keep missing on one non-null exit (`if (!p) return 0; if
//!   (flag) return obj_keep(p); return p;`): withdrawn by rule 13d
//!   (`reference-withdrawn`).
//! * Formal-or-fresh mixed return (`if (flag) return arg; return obj_create();`,
//!   `rd_kafka_topic_proper` shape): withdrawn by rule 13d
//!   (`reference-withdrawn`).
//! * `goto` cleanup or local dropped before `return`: withdrawn by rule 13d
//!   (`reference-withdrawn`).
//! * Undeclared lookup body (no returned-reference contract): no inference
//!   publishes a reference-result summary; caller dropping the returned
//!   pointer stays non-`Safe`.
//!
//! Positive controls (certify `Safe`):
//! * Validated direct-creator body (`obj_alloc` + `obj_init` + `return p;`)
//!   with balanced caller `obj_put`.
//! * Validated keep-and-return wrapper (`obj_keep` + `return q;` / null)
//!   with balanced caller `obj_put`.
//! * Validated delegated lookup wrapper (`obj_lookup` + null check + `return p;`)
//!   with balanced caller `obj_put`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
module contract;

extern fn obj_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn obj_init(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn obj_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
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

extern fn obj_lookup(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn obj_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
    ensures normal resource_return_kind(reference);
};

extern fn obj_keep_wrapper(p: ptr<mut, u8>, flag: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn obj_get_wrapper(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_member_lookup(b: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_cond_keep_lookup(b: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_list_walk_lookup(head: ptr<mut, u8>, target: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(head);
    ensures normal resource_borrowed(target);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_uncontracted_local_lookup(b: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_uncontracted_direct_lookup(b: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_partial_keep_lookup(b: ptr<mut, u8>, flag: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_formal_or_fresh_lookup(arg: ptr<mut, u8>, flag: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arg);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_goto_lookup(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn bad_dropped_local_lookup(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};
";

// LLP64-safe: use __SIZE_TYPE__ for size_t at contract positions; no plain long, no typedef enum.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
struct box { void *item; };
struct node { struct node *next; int key; };
void *obj_alloc(size_t n);
void obj_init(void *p);
void obj_use(void *p);
void *obj_keep(void *p);
void obj_put(void *p);
void *obj_lookup(int k);
void *obj_create(void);
void *raw_find(struct box *b);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "refcount_reference_result_body_shapes.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic refcount reference-result contracts load")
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
                "skipping Clang-dependent refcount_reference_result_body_shapes test: {reason}"
            );
            false
        }
    }
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    kinds: Vec<String>,
}

impl Row {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn refused(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn mentions(&self, key: &str) -> bool {
        self.kinds.iter().any(|kind| kind.contains(key))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no program summary in outcome: {other:?}"),
    }
}

fn analyze(source: &str, entry: &str) -> (UnrestrictedLegacyResult, BTreeMap<String, Row>) {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &contracts(),
        &format!("entry: {entry}"),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let rows = summary_of(&outcome)
        .functions
        .iter()
        .map(|(name, row)| {
            (
                name.clone(),
                Row {
                    status: row.status,
                    kinds: row
                        .diagnostics
                        .iter()
                        .map(|diag| match &diag.kind {
                            LegacyDiagnosticKind::Unsupported { description } => {
                                description.clone()
                            }
                            other => format!("{other:?}"),
                        })
                        .collect(),
                },
            )
        })
        .collect();
    (outcome, rows)
}

fn assert_withdrawn_and_non_safe(label: &str, source: &str, caller: &str) {
    if !clang_available() {
        return;
    }
    let (outcome, rows) = analyze(source, caller);
    assert!(
        !matches!(outcome, UnrestrictedLegacyResult::Safe(_)),
        "{label}: expected non-Safe overall verdict, got Safe\n{source}"
    );
    let row = rows
        .get(caller)
        .unwrap_or_else(|| panic!("{label}: missing caller row `{caller}` in {rows:?}"));
    assert!(
        row.refused() && row.mentions("reference-withdrawn"),
        "{label}: expected caller `{caller}` to refuse with `reference-withdrawn`, got {row:?}\n{source}"
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn member_read_without_keep_is_withdrawn() {
    // Direct member return without obj_keep.
    assert_withdrawn_and_non_safe(
        "direct member return without keep",
        "void *bad_member_lookup(struct box *b) { return b->item; }\n\
         void caller(struct box *b) {\n\
             void *p = bad_member_lookup(b);\n\
             if (!p) return;\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }",
        "caller",
    );

    // Local copy of a member read returned without obj_keep.
    assert_withdrawn_and_non_safe(
        "local member return without keep",
        "void *bad_member_lookup(struct box *b) {\n\
             void *p = b->item;\n\
             return p;\n\
         }\n\
         void caller(struct box *b) {\n\
             void *p = bad_member_lookup(b);\n\
             if (!p) return;\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }",
        "caller",
    );
}

#[test]
fn conditional_keep_of_member_read_is_withdrawn() {
    // rd_kafka_q_fwd_get / rd_kafka_toppar_broker shape: conditional keep of a
    // member read into a local.
    assert_withdrawn_and_non_safe(
        "conditional keep of member read",
        "void *bad_cond_keep_lookup(struct box *b) {\n\
             void *p = b->item;\n\
             if (p) {\n\
                 obj_keep(p);\n\
             }\n\
             return p;\n\
         }\n\
         void caller(struct box *b) {\n\
             void *p = bad_cond_keep_lookup(b);\n\
             if (!p) return;\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }",
        "caller",
    );
}

#[test]
fn list_walk_kept_at_break_is_withdrawn() {
    // rd_kafka_topic_find_fl shape: list walk kept at `break`, NULL when walk ends.
    assert_withdrawn_and_non_safe(
        "list walk kept at break",
        "void *bad_list_walk_lookup(struct node *head, int target) {\n\
             struct node *cur = head;\n\
             while (cur) {\n\
                 if (cur->key == target) {\n\
                     obj_keep(cur);\n\
                     break;\n\
                 }\n\
                 cur = cur->next;\n\
             }\n\
             return cur;\n\
         }\n\
         void caller(struct node *head, int target) {\n\
             void *p = bad_list_walk_lookup(head, target);\n\
             if (!p) return;\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }",
        "caller",
    );
}

#[test]
fn uncontracted_helper_before_keep_stays_non_safe() {
    // Shape 1: uncontracted inner lookup assigned to a local, conditionally
    // kept, and returned via the local -> withdrawn by rule 13d.
    assert_withdrawn_and_non_safe(
        "uncontracted inner lookup via returned local",
        "void *bad_uncontracted_local_lookup(struct box *b) {\n\
             void *p = raw_find(b);\n\
             if (p) {\n\
                 obj_keep(p);\n\
             }\n\
             return p;\n\
         }\n\
         void caller(struct box *b) {\n\
             void *p = bad_uncontracted_local_lookup(b);\n\
             if (!p) return;\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }",
        "caller",
    );

    // Shape 2: uncontracted inner lookup followed by direct `return obj_keep(p);`
    // -> lookup body fails closed on the uncontracted callee, so overall unit
    // verdict stays non-Safe.
    if !clang_available() {
        return;
    }
    let source = "\
void *bad_uncontracted_direct_lookup(struct box *b) {
    void *p = raw_find(b);
    if (!p) return 0;
    return obj_keep(p);
}
void caller(struct box *b) {
    void *p = bad_uncontracted_direct_lookup(b);
    if (!p) return;
    obj_use(p);
    obj_put(p);
}";
    let (outcome, rows) = analyze(source, "caller");
    assert!(
        !matches!(outcome, UnrestrictedLegacyResult::Safe(_)),
        "uncontracted helper before direct return obj_keep must stay non-Safe, got Safe"
    );
    let lookup_row = rows
        .get("bad_uncontracted_direct_lookup")
        .unwrap_or_else(|| panic!("missing lookup row in {rows:?}"));
    assert!(
        lookup_row.refused(),
        "expected lookup body to refuse on uncontracted callee `raw_find`, got {lookup_row:?}"
    );
}

#[test]
fn conditional_keep_missing_on_one_non_null_exit_is_withdrawn() {
    assert_withdrawn_and_non_safe(
        "conditional keep missing on one non-null exit",
        "void *bad_partial_keep_lookup(struct box *b, int flag) {\n\
             void *p = b->item;\n\
             if (!p) return 0;\n\
             if (flag) return obj_keep(p);\n\
             return p;\n\
         }\n\
         void caller(struct box *b, int flag) {\n\
             void *p = bad_partial_keep_lookup(b, flag);\n\
             if (!p) return;\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }",
        "caller",
    );
}

#[test]
fn formal_or_fresh_mixed_return_is_withdrawn() {
    // rd_kafka_topic_proper shape: returns its formal on one path, a new
    // object on the other.
    assert_withdrawn_and_non_safe(
        "formal on one path, fresh object on the other",
        "void *bad_formal_or_fresh_lookup(void *arg, int flag) {\n\
             if (flag) return arg;\n\
             return obj_create();\n\
         }\n\
         void caller(void *arg, int flag) {\n\
             void *p = bad_formal_or_fresh_lookup(arg, flag);\n\
             if (!p) return;\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }",
        "caller",
    );
}

#[test]
fn goto_and_dropped_local_shapes_are_withdrawn() {
    assert_withdrawn_and_non_safe(
        "goto in reference-returning body",
        "void *bad_goto_lookup(int k) {\n\
             void *p = obj_lookup(k);\n\
             goto out;\n\
         out:\n\
             return p;\n\
         }\n\
         void caller(int k) {\n\
             void *p = bad_goto_lookup(k);\n\
             if (!p) return;\n\
             obj_use(p);\n\
             obj_put(p);\n\
         }",
        "caller",
    );

    assert_withdrawn_and_non_safe(
        "local dropped before return",
        "void *bad_dropped_local_lookup(int k) {\n\
             void *p = obj_lookup(k);\n\
             if (!p) return 0;\n\
             obj_put(p);\n\
             return p;\n\
         }\n\
         void caller(int k) {\n\
             void *p = bad_dropped_local_lookup(k);\n\
             if (!p) return;\n\
             obj_put(p);\n\
         }",
        "caller",
    );
}

#[test]
fn undeclared_lookup_does_not_publish_reference_summary() {
    if !clang_available() {
        return;
    }
    let source = "\
void *undeclared_lookup(struct box *b) {
    void *p = b->item;
    if (p) obj_keep(p);
    return p;
}
void caller(struct box *b) {
    void *p = undeclared_lookup(b);
    if (!p) return;
    obj_use(p);
    obj_put(p);
}";
    let (outcome, rows) = analyze(source, "caller");
    assert!(
        !matches!(outcome, UnrestrictedLegacyResult::Safe(_)),
        "undeclared lookup must not publish a reference-result summary or certify Safe"
    );
    let caller_row = rows
        .get("caller")
        .unwrap_or_else(|| panic!("missing caller row in {rows:?}"));
    assert!(
        !caller_row.safe(),
        "caller of undeclared lookup must stay non-Safe, got {caller_row:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

#[test]
fn validated_direct_creator_with_balanced_caller_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void *obj_create(void) {
    void *p = obj_alloc(8);
    obj_init(p);
    return p;
}
void caller(void) {
    void *p = obj_create();
    obj_use(p);
    obj_put(p);
}";
    let (_outcome, rows) = analyze(source, "caller");
    assert!(rows["caller"].safe(), "{rows:?}");
}

#[test]
fn validated_keep_and_return_wrapper_with_balanced_caller_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void *obj_keep_wrapper(void *p, int flag) {
    if (!flag) return 0;
    void *q = obj_keep(p);
    return q;
}
void caller(void *p, int flag) {
    void *q = obj_keep_wrapper(p, flag);
    if (!q) return;
    obj_use(q);
    obj_put(q);
}";
    let (outcome, rows) = analyze(source, "caller");
    assert!(
        matches!(outcome, UnrestrictedLegacyResult::Safe(_)),
        "validated keep-and-return wrapper + balanced caller must certify Safe, got {outcome:?}"
    );
    assert!(rows["obj_keep_wrapper"].safe(), "{rows:?}");
    assert!(rows["caller"].safe(), "{rows:?}");
}

#[test]
fn validated_delegated_lookup_wrapper_with_balanced_caller_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void *obj_get_wrapper(int k) {
    void *p = obj_lookup(k);
    if (!p) return 0;
    return p;
}
void caller(int k) {
    void *p = obj_get_wrapper(k);
    if (!p) return;
    obj_use(p);
    obj_put(p);
}";
    let (outcome, rows) = analyze(source, "caller");
    assert!(
        matches!(outcome, UnrestrictedLegacyResult::Safe(_)),
        "validated delegated lookup wrapper + balanced caller must certify Safe, got {outcome:?}"
    );
    assert!(rows["obj_get_wrapper"].safe(), "{rows:?}");
    assert!(rows["caller"].safe(), "{rows:?}");
}

/// Rule 13d reads chained casts through typedef names as casts, not as a call
/// of the cast value; a call of a returned function pointer in the same
/// position is still withdrawn.
#[test]
fn chained_typedef_casts_keep_the_returned_reference_clause() {
    if !clang_available() {
        return;
    }
    let source = "\
typedef struct rec rec_t;
void *obj_get_wrapper(int k) {
    return (void *) (rec_t *) (void *) obj_lookup(k);
}
void caller(int k) {
    void *p = obj_get_wrapper(k);
    if (!p) return;
    obj_put(p);
}";
    let (_, rows) = analyze(source, "caller");
    assert!(!rows["caller"].mentions("reference-withdrawn"), "{rows:?}");
    let called = "\
typedef void *(*get_t)(int);
get_t pick(int k);
void *obj_get_wrapper(int k) {
    return pick(k)(k);
}
void caller(int k) {
    void *p = obj_get_wrapper(k);
    if (!p) return;
    obj_put(p);
}";
    assert_withdrawn_and_non_safe("call of a returned pointer", called, "caller");
}

/// Every case above, replayed and pinned by
/// `locks/refcount_reference_result_body_shapes.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_reference_result_body_shapes",
        "per-case",
        "refcount_reference_result_body_shapes",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_reference_result_body_shapes.qv",
            CONTRACTS_QV,
        )]),
        &[
            (
                "member_read_without_keep_is_withdrawn",
                member_read_without_keep_is_withdrawn as fn(),
            ),
            (
                "conditional_keep_of_member_read_is_withdrawn",
                conditional_keep_of_member_read_is_withdrawn as fn(),
            ),
            (
                "list_walk_kept_at_break_is_withdrawn",
                list_walk_kept_at_break_is_withdrawn as fn(),
            ),
            (
                "uncontracted_helper_before_keep_stays_non_safe",
                uncontracted_helper_before_keep_stays_non_safe as fn(),
            ),
            (
                "conditional_keep_missing_on_one_non_null_exit_is_withdrawn",
                conditional_keep_missing_on_one_non_null_exit_is_withdrawn as fn(),
            ),
            (
                "formal_or_fresh_mixed_return_is_withdrawn",
                formal_or_fresh_mixed_return_is_withdrawn as fn(),
            ),
            (
                "goto_and_dropped_local_shapes_are_withdrawn",
                goto_and_dropped_local_shapes_are_withdrawn as fn(),
            ),
            (
                "undeclared_lookup_does_not_publish_reference_summary",
                undeclared_lookup_does_not_publish_reference_summary as fn(),
            ),
            (
                "validated_direct_creator_with_balanced_caller_certifies_safe",
                validated_direct_creator_with_balanced_caller_certifies_safe as fn(),
            ),
            (
                "validated_keep_and_return_wrapper_with_balanced_caller_certifies_safe",
                validated_keep_and_return_wrapper_with_balanced_caller_certifies_safe as fn(),
            ),
            (
                "validated_delegated_lookup_wrapper_with_balanced_caller_certifies_safe",
                validated_delegated_lookup_wrapper_with_balanced_caller_certifies_safe as fn(),
            ),
            (
                "chained_typedef_casts_keep_the_returned_reference_clause",
                chained_typedef_casts_keep_the_returned_reference_clause as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/refcount_reference_result_body_shapes.verdicts.lock"
    ));
}
