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

//! Card **W44-CALL-RESULT-UNION-PATH**: storing an owned call result into
//!
//! 1. a plain (non-union) single-pointer member of a `struct` holding an inline
//!    union (`alteration->user = rd_strdup(username)` in
//!    `rd_kafka_UserScramCredentialDeletion_new`), and
//! 2. a single-pointer member reached through a named `union` member
//!    (`b->u.str = rd_strdup(buf)` and `rko->rko_u.err.errstr = rd_strdup(buf)`
//!    in `rd_kafka_q_op_err`) under whole-body single-arm exclusivity and no
//!    address-taking.
//!
//! Every overlapping union-arm write/read, address-of-union, anonymous-union
//! member, top-level union record, overwrite leak, uncontracted callee,
//! bitfield record, and ambiguous record stays non-`Safe` (fail-closed).
//! All declarations are LLP64-safe.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn rec_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn rec_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn rd_strdup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn rd_strdup_try(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn str_of_rec(r: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn str_free(s: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(s, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn touch(p: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
typedef struct list_s { int cnt; } list_t;\n\
typedef struct alteration_s {\n\
    char *user;\n\
    list_t *list;\n\
    void *opaque;\n\
    union {\n\
        struct { int iterations; char *salt; } upsertion;\n\
        struct { int dummy; } deletion;\n\
    } u;\n\
} alteration_t;\n\
struct anon_union_rec_s {\n\
    char *user;\n\
    union {\n\
        char *anon_str;\n\
        int anon_code;\n\
    };\n\
};\n\
union payload_u {\n\
    char *str;\n\
    char *other_ptr;\n\
    int code;\n\
};\n\
struct named_union_rec_s {\n\
    int kind;\n\
    union payload_u u;\n\
};\n\
struct err_arm_s {\n\
    int code;\n\
    char *errstr;\n\
};\n\
struct rko_s {\n\
    int rko_type;\n\
    union {\n\
        struct {\n\
            int err;\n\
            char *errstr;\n\
            char **pp;\n\
            char * volatile vptr;\n\
        } err;\n\
        struct {\n\
            char *topic;\n\
        } fetch;\n\
        struct err_arm_s named_err;\n\
        char *direct_str;\n\
        char *other_str;\n\
        int code;\n\
    } rko_u;\n\
};\n\
typedef struct rko_s rko_t;\n\
union top_u {\n\
    char *str;\n\
    int code;\n\
};\n\
struct bitfield_rec_s {\n\
    char *user;\n\
    unsigned flag : 1;\n\
    union { int a; char *p; } u;\n\
};\n\
void *rec_new(void);\n\
void rec_free(void *r);\n\
char *rd_strdup(const char *s);\n\
char *rd_strdup_try(const char *s);\n\
char *str_of_rec(void *r);\n\
void str_free(char *s);\n\
void touch(const void *p);\n\
char *mystery(const char *s);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_result_union_path.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent call-result union-path test: {reason}");
            false
        }
    }
}

fn row_with_extra(extra_decls: &str, body: &str) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{DECLARATIONS}\n{extra_decls}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    let function = &summary.functions["w"];
    verdict_lock::record_running_case(
        &text,
        &format!("{:?}", function.status),
        function
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    (
        function.status,
        function
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    )
}

fn row(body: &str) -> (AnalysisStatus, Vec<String>) {
    row_with_extra("", body)
}

fn assert_safe(body: &str) {
    assert_eq!(row(body), (AnalysisStatus::Safe, Vec::new()), "{body}");
}

fn assert_not_safe(body: &str) -> (AnalysisStatus, Vec<String>) {
    let result = row(body);
    assert_ne!(result.0, AnalysisStatus::Safe, "{body}: {:?}", result.1);
    result
}

#[test]
fn plain_member_of_record_with_inline_union_is_admitted() {
    if !clang_available() {
        return;
    }
    // Defining typedef alias (rd_kafka_UserScramCredentialDeletion_new shape).
    assert_safe(
        "alteration_t *w(const char *username) { \
            alteration_t *alt = (alteration_t *)rec_new(); \
            alt->user = rd_strdup(username); \
            return alt; \
        }",
    );
    // Spelled `struct TAG *` base with defining-alias pointer member & void *.
    assert_safe(
        "struct alteration_s *w(const char *username) { \
            struct alteration_s *alt = (struct alteration_s *)rec_new(); \
            alt->user = rd_strdup(username); \
            alt->opaque = rd_strdup(username); \
            return alt; \
        }",
    );
    // Plain top-level member of a record holding an *anonymous* inline union.
    assert_safe(
        "struct anon_union_rec_s *w(const char *username) { \
            struct anon_union_rec_s *rec = (struct anon_union_rec_s *)rec_new(); \
            rec->user = rd_strdup(username); \
            return rec; \
        }",
    );
    // Release through the link, then release the record.
    assert_safe(
        "void w(const char *username) { \
            alteration_t *alt = (alteration_t *)rec_new(); \
            alt->user = rd_strdup(username); \
            str_free(alt->user); \
            rec_free(alt); \
        }",
    );
}

#[test]
fn exclusive_union_member_paths_are_admitted() {
    if !clang_available() {
        return;
    }
    // Inline union -> inline struct arm -> pointer leaf (rd_kafka_q_op_err shape).
    assert_safe(
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup(buf); \
            return rko; \
        }",
    );
    // Spelled `struct rko_s *` base -> direct pointer arm of inline union.
    assert_safe(
        "struct rko_s *w(const char *buf) { \
            struct rko_s *rko = (struct rko_s *)rec_new(); \
            rko->rko_u.direct_str = rd_strdup(buf); \
            return rko; \
        }",
    );
    // Inline union -> named `struct err_arm_s` arm -> pointer leaf.
    assert_safe(
        "struct rko_s *w(const char *buf) { \
            struct rko_s *rko = (struct rko_s *)rec_new(); \
            rko->rko_u.named_err.errstr = rd_strdup(buf); \
            return rko; \
        }",
    );
    // Named `union payload_u` member -> direct pointer arm.
    assert_safe(
        "struct named_union_rec_s *w(const char *buf) { \
            struct named_union_rec_s *b = (struct named_union_rec_s *)rec_new(); \
            b->u.str = rd_strdup(buf); \
            return b; \
        }",
    );
    // Release through the union path link, then release the record.
    assert_safe(
        "void w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup(buf); \
            str_free(rko->rko_u.err.errstr); \
            rec_free(rko); \
        }",
    );
    // Nullable call result + null test on the union path.
    assert_safe(
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup_try(buf); \
            if (!rko->rko_u.err.errstr) { \
                rec_free(rko); \
                return 0; \
            } \
            return rko; \
        }",
    );
}

#[test]
fn overlapping_union_arms_and_aliasing_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    // Overlapping direct union arm written after owned store -> refused.
    let (status, _) = assert_not_safe(
        "struct named_union_rec_s *w(const char *buf) { \
            struct named_union_rec_s *b = (struct named_union_rec_s *)rec_new(); \
            b->u.str = rd_strdup(buf); \
            b->u.code = 1; \
            return b; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);

    // Overlapping struct arm inside inline union -> refused.
    let (status, _) = assert_not_safe(
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup(buf); \
            rko->rko_u.fetch.topic = rd_strdup(buf); \
            return rko; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);

    // Overlapping union arm read/released -> refused.
    let (status, _) = assert_not_safe(
        "void w(const char *buf) { \
            struct named_union_rec_s *b = (struct named_union_rec_s *)rec_new(); \
            b->u.str = rd_strdup(buf); \
            str_free(b->u.other_ptr); \
            rec_free(b); \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);

    // Address-of union or union arm taken -> refused.
    for body in [
        "struct named_union_rec_s *w(const char *buf) { \
            struct named_union_rec_s *b = (struct named_union_rec_s *)rec_new(); \
            b->u.str = rd_strdup(buf); \
            touch(&b->u); \
            return b; \
        }",
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup(buf); \
            touch(&rko->rko_u); \
            return rko; \
        }",
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup(buf); \
            touch(&rko->rko_u.err); \
            return rko; \
        }",
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup(buf); \
            touch(&rko->rko_u.err.errstr); \
            return rko; \
        }",
    ] {
        let (status, _) = assert_not_safe(body);
        assert_eq!(status, AnalysisStatus::Unknown, "{body}");
    }

    // Whole struct-arm assignment -> refused.
    let (status, _) = assert_not_safe(
        "struct rko_s *w(const char *buf, struct err_arm_s other) { \
            struct rko_s *rko = (struct rko_s *)rec_new(); \
            rko->rko_u.named_err.errstr = rd_strdup(buf); \
            rko->rko_u.named_err = other; \
            return rko; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);
}

#[test]
fn non_admitted_shapes_and_custody_violations_stay_non_safe() {
    if !clang_available() {
        return;
    }
    // Anonymous union member store -> refused.
    let (status, _) = assert_not_safe(
        "struct anon_union_rec_s *w(const char *buf) { \
            struct anon_union_rec_s *rec = (struct anon_union_rec_s *)rec_new(); \
            rec->anon_str = rd_strdup(buf); \
            return rec; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);

    // Top-level union record -> refused.
    let (status, _) = assert_not_safe(
        "union top_u *w(const char *buf) { \
            union top_u *u = (union top_u *)rec_new(); \
            u->str = rd_strdup(buf); \
            return u; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);

    // Record with bitfield beside inline union -> refused.
    let (status, _) = assert_not_safe(
        "struct bitfield_rec_s *w(const char *buf) { \
            struct bitfield_rec_s *b = (struct bitfield_rec_s *)rec_new(); \
            b->user = rd_strdup(buf); \
            return b; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);

    // Overwriting the same union leaf -> Unsafe (leak).
    let (status, _) = assert_not_safe(
        "rko_t *w(const char *a, const char *b) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup(a); \
            rko->rko_u.err.errstr = rd_strdup(b); \
            return rko; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unsafe);

    // Releasing record with linked union leaf still owned -> non-Safe.
    assert_not_safe(
        "void w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = rd_strdup(buf); \
            rec_free(rko); \
        }",
    );

    // Uncontracted callee -> Unknown.
    let (status, _) = assert_not_safe(
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = mystery(buf); \
            return rko; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);

    // Callee releasing the record during store -> Unsafe.
    let (status, _) = assert_not_safe(
        "rko_t *w(void) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.errstr = str_of_rec(rko); \
            return rko; \
        }",
    );
    assert_eq!(status, AnalysisStatus::Unsafe);

    // Pointer-to-pointer or volatile union leaf -> Unknown.
    for body in [
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.pp = (char **)rd_strdup(buf); \
            return rko; \
        }",
        "rko_t *w(const char *buf) { \
            rko_t *rko = (rko_t *)rec_new(); \
            rko->rko_u.err.vptr = rd_strdup(buf); \
            return rko; \
        }",
    ] {
        let (status, _) = assert_not_safe(body);
        assert_eq!(status, AnalysisStatus::Unknown, "{body}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/call_result_union_path.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "call_result_union_path",
        "w",
        "call_result_union_path",
        &verdict_lock::canonical_contracts_sha256(&[("call_result_union_path.qv", CONTRACTS)]),
        &[
            (
                "plain_member_of_record_with_inline_union_is_admitted",
                plain_member_of_record_with_inline_union_is_admitted as fn(),
            ),
            (
                "exclusive_union_member_paths_are_admitted",
                exclusive_union_member_paths_are_admitted as fn(),
            ),
            (
                "overlapping_union_arms_and_aliasing_stay_fail_closed",
                overlapping_union_arms_and_aliasing_stay_fail_closed as fn(),
            ),
            (
                "non_admitted_shapes_and_custody_violations_stay_non_safe",
                non_admitted_shapes_and_custody_violations_stay_non_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/call_result_union_path.verdicts.lock"));
}
