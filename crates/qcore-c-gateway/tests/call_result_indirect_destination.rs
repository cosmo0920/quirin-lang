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

//! Card W44-CALL-RESULT-INDIRECT-DESTINATION (gateway rule 68b): an owned
//! call result stored into a member declared `A * NAME`, where the alias `A`
//! is a typedef that *defines* its struct, union or enum, on a record this
//! body allocated. The store is O04-B08's field link; only the member's
//! spelling was unread.
//!
//! The admitted shapes are `rd_kafka_DeleteRecords_new`,
//! `rd_kafka_ListOffsetsResultInfo_new`, `rd_kafka_ElectLeaders_new` and
//! `rd_kafka_share_ack_batch_entry_new`. Every control keeps a non-`Safe`
//! answer. The contracts are synthetic: `Safe` here is `Safe` over trusted
//! test assumptions and promotes nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const GATE: &str = "indirect memory access is outside the resource projection";

const CONTRACTS: &str = "\
module contract;\n\
extern fn rec_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn rec_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn list_copy(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn list_of_rec(r: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn list_free(l: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(l, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn list_len(l: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(l);\n\
           ensures normal resource_return_none(); };\n\
extern fn list_try(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };";

const DECLARATIONS: &str = "\
typedef struct list_s { int cnt; int size; } list_t; \
typedef enum kind_e { K_A, K_B } kind_t; \
typedef union cell_u { int i; void *p; } cell_t; \
typedef struct fwd_s fwd_t; typedef struct fwd_s { int n; } fwd_t; \
struct rec_s { list_t *list; struct list_s *spelled; char *text; kind_t *kinds; cell_t *cells; fwd_t *fwd; const list_t *view; list_t **slots; list_t rows[4]; int n; }; \
typedef struct rec_s rec_t; \
rec_t *rec_new(void); void rec_free(rec_t *r); \
void *list_copy(const void *s); void *list_try(const void *s); void *list_of_rec(rec_t *r); void list_free(void *l); int list_len(const void *l); \
void *mystery(const void *s); int next_index(int *i);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_result_indirect_destination.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent call-result destination test: {reason}");
            false
        }
    }
}

fn row(body: &str) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{DECLARATIONS}\n{body}\n");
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

fn assert_safe(body: &str) {
    assert_eq!(row(body), (AnalysisStatus::Safe, Vec::new()), "{body}");
}

/// The row of `body`, which must not be `Safe`.
fn assert_not_safe(body: &str) -> (AnalysisStatus, Vec<String>) {
    let row = row(body);
    assert_ne!(row.0, AnalysisStatus::Safe, "{body}: {:?}", row.1);
    row
}

fn assert_gate(body: &str) {
    let (_, diagnostics) = assert_not_safe(body);
    assert!(
        diagnostics.iter().any(|d| d == GATE),
        "{body}: {diagnostics:?}"
    );
}

/// `body` stores into `list`, declared through the alias; its twin stores
/// into the member declared `struct list_s *`, which was always read.
fn assert_decided_as_spelled(body: &str) -> (AnalysisStatus, Vec<String>) {
    let twin = body.replace("->list", "->spelled");
    assert_ne!(twin, body);
    let answer = row(body);
    assert_eq!(answer, row(&twin), "{body}");
    answer
}

#[test]
fn an_owned_result_stored_through_a_defining_alias_is_linked() {
    if !clang_available() {
        return;
    }
    // `rd_kafka_DeleteRecords_new` (rdkafka_admin.c:3956). BEFORE: GATE.
    assert_safe(
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); return r; }",
    );
    assert_decided_as_spelled(
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); return r; }",
    );
    // An enum pointee (`rd_kafka_share_ack_batch_entry_new`), a union pointee,
    // a forward and a defining declaration, a const pointee.
    for field in ["kinds", "cells", "fwd", "view"] {
        assert_safe(&format!(
            "rec_t *w(const list_t *s) {{ rec_t *r; r = rec_new(); r->{field} = list_copy(s); return r; }}"
        ));
    }
    // A nullable result.
    assert_safe(
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_try(s); return r; }",
    );
    // A later release finds the link.
    assert_safe(
        "void w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); list_free(r->list); rec_free(r); }",
    );
}

#[test]
fn a_member_that_is_not_one_pointer_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    assert_gate(
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->slots = list_copy(s); return r; }",
    );
}

#[test]
fn an_uncontracted_callee_stays_refused() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = assert_decided_as_spelled(
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = mystery(s); return r; }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);
    assert_eq!(diagnostics, ["call to uncontracted function `mystery`"]);
}

#[test]
fn an_owned_result_nothing_tracks_is_never_safe() {
    if !clang_available() {
        return;
    }
    // A local alias of the record, a local array's element, a second path.
    assert_gate(
        "rec_t *w(const list_t *s) { rec_t *r; rec_t *q; r = rec_new(); q = r; r->list = list_copy(s); return q; }",
    );
    assert_not_safe("void w(const list_t *s, int i) { rec_t rs[4]; rs[i].list = list_copy(s); }");
    assert_not_safe(
        "rec_t *w(const list_t *s) { rec_t *r; list_t **p; r = rec_new(); p = &r->list; *p = list_copy(s); return r; }",
    );
    // The record released with the result still in it.
    let (status, _) = assert_decided_as_spelled(
        "void w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); rec_free(r); }",
    );
    assert_ne!(status, AnalysisStatus::Safe);
}

#[test]
fn overwriting_a_member_that_holds_an_owned_result_is_a_leak() {
    if !clang_available() {
        return;
    }
    for body in [
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); r->list = list_copy(s); return r; }",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); r->list = 0; return r; }",
        "rec_t *w(const list_t *s, int n) { rec_t *r; int i; r = rec_new(); for (i = 0; i < n; i++) { r->list = list_copy(s); } return r; }",
    ] {
        let (status, _) = assert_decided_as_spelled(body);
        assert_ne!(status, AnalysisStatus::Safe, "{body}");
    }
}

/// C leaves `r` in `r->list` and the call unsequenced: the record must be
/// this body's on both sides of the call.
#[test]
fn a_callee_that_releases_the_record_is_never_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "rec_t *w(void) { rec_t *r; r = rec_new(); r->list = list_of_rec(r); return r; }",
        "void w(void) { rec_t *r; r = rec_new(); r->list = list_of_rec(r); }",
        "void w(void) { rec_t *r; r = rec_new(); r->list = list_of_rec(r); list_free(r->list); }",
        // Released before the statement.
        "void w(const list_t *s) { rec_t *r; r = rec_new(); rec_free(r); r->list = list_copy(s); }",
    ] {
        let (status, _) = assert_decided_as_spelled(body);
        assert_ne!(status, AnalysisStatus::Safe, "{body}");
    }
}

/// The scalar half of the class is rule 14a's, unchanged by this card: pinned
/// here with its near-misses, an index the call may change among them.
#[test]
fn a_scalar_result_is_rule_14as_store() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->n = list_len(s); return r; }",
    );
    assert_safe("int w(rec_t *r, const list_t *s) { r->rows[r->n].cnt = list_len(s); return 0; }");
    assert_not_safe("int w(rec_t *r) { r->n = next_index(0); return 0; }");
    assert_not_safe("int w(rec_t *r, int i) { r->rows[i].cnt = next_index(&i); return 0; }");
    assert_not_safe("int w(rec_t *r) { rec_free(r); r->n = list_len(0); return 0; }");
}

/// The rows the lock pins; the tests above say why each one holds.
const LOCKED: &[(&str, &str)] = &[
    (
        "p01_owned_result_struct_alias",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); return r; }",
    ),
    (
        "p02_owned_result_spelled_twin",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->spelled = list_copy(s); return r; }",
    ),
    (
        "p03_owned_result_enum_alias",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->kinds = list_copy(s); return r; }",
    ),
    (
        "p04_owned_result_union_alias",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->cells = list_copy(s); return r; }",
    ),
    (
        "p05_owned_result_forward_and_defining_alias",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->fwd = list_copy(s); return r; }",
    ),
    (
        "p06_owned_result_const_pointee",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->view = list_copy(s); return r; }",
    ),
    (
        "p07_released_through_the_link",
        "void w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); list_free(r->list); rec_free(r); }",
    ),
    (
        "n01_two_stars",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->slots = list_copy(s); return r; }",
    ),
    (
        "n02_uncontracted_callee",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = mystery(s); return r; }",
    ),
    (
        "n03_overwritten_owned_result",
        "rec_t *w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); r->list = list_copy(s); return r; }",
    ),
    (
        "n04_record_released_with_link",
        "void w(const list_t *s) { rec_t *r; r = rec_new(); r->list = list_copy(s); rec_free(r); }",
    ),
    (
        "n05_callee_releases_the_record",
        "void w(void) { rec_t *r; r = rec_new(); r->list = list_of_rec(r); }",
    ),
    (
        "n06_released_record",
        "void w(const list_t *s) { rec_t *r; r = rec_new(); rec_free(r); r->list = list_copy(s); }",
    ),
    (
        "n07_aliased_record",
        "rec_t *w(const list_t *s) { rec_t *r; rec_t *q; r = rec_new(); q = r; r->list = list_copy(s); return q; }",
    ),
    (
        "n08_untracked_element",
        "void w(const list_t *s, int i) { rec_t rs[4]; rs[i].list = list_copy(s); }",
    ),
    (
        "n09_index_changed_by_the_call",
        "int w(rec_t *r, int i) { r->rows[i].cnt = next_index(&i); return 0; }",
    ),
];

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "call_result_indirect_destination.qv",
        CONTRACTS,
    )]);
    let mut session = verdict_lock::VerdictLockSession::new("call_result_indirect_destination");
    for (id, body) in LOCKED {
        let (status, diagnostics) = row(body);
        session.record(
            *id,
            "w",
            "call_result_indirect_destination",
            &contracts_sha,
            &format!("{DECLARATIONS}\n{body}"),
            format!("{status:?}"),
            diagnostics,
        );
    }
    assert_eq!(session.len(), LOCKED.len());
    session.verify_or_emit(include_str!(
        "locks/call_result_indirect_destination.verdicts.lock"
    ));
}

/// Card W44-CALL-RESULT-INDIRECT-DESTINATION — storing a single whole call
/// result (with optional leading scalar cast) into a typed scalar sub-object
/// (`p->count = f_int(x)`, `a[i].count = f_int(x)`, `s.count = f_int(x)`,
/// `p->inner.count = f_int(x)`), gated by `contract_is_static_none`.
///
/// All fixtures use LLP64-safe spellings (`int` for `i32`, `__SIZE_TYPE__` for
/// `usize`, no hosted headers) so they read identically on Linux LP64 and
/// Windows LLP64.
mod scalar_call_indirect_destination {
    use std::collections::BTreeMap;

    use qcore_c_gateway::legacy_c::{
        C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
        UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
    };
    use qcore_contract::contract_loader::load_resource_contract_sources;

    const CONTRACTS: &str = "\
module contract;\n\
extern fn f_int(x: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(x);\n\
           ensures normal resource_return_none(); };\n\
extern fn f_len(x: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(x);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_release_int(p: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_nullable() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_open(path: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(path);\n\
           ensures normal resource_return_owned(sentinel);\n\
           ensures normal resource_return_kind(descriptor); };";

    // LLP64-safe declarations: `__SIZE_TYPE__` for `usize`, `int` for `i32`.
    const DECLARATIONS: &str = "\
int f_int(const char *x); \
__SIZE_TYPE__ f_len(const char *x); \
char *x_dup(const char *s); \
void x_free(void *p); \
int x_release_int(void *p); \
int k_open(const char *path); \
int uncontracted_int(const char *x); \
struct x_inner { int count; }; \
struct x_rec { int count; int fd; struct x_inner inner; struct x_rec *next; }; \
struct x_rec *x_record(void); \
struct x_rec *x_record_nullable(void); \
void x_record_free(struct x_rec *r);";

    const GATE: &str = "unsupported:indirect memory access is outside the resource projection";

    fn contracts() -> ResourceContracts {
        load_resource_contract_sources(&BTreeMap::from([(
            "call_result_indirect_destination_scalar.qcore".to_owned(),
            CONTRACTS.to_owned(),
        )]))
        .expect("synthetic contracts load")
    }

    fn analyze(body: &str) -> UnrestrictedLegacyResult {
        let source = format!("{DECLARATIONS}\n{body}");
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "w",
            &contracts(),
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
    }

    fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
        match result {
            UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
            UnrestrictedLegacyResult::Unsafe(summary) => summary,
            UnrestrictedLegacyResult::Unknown {
                partial: Some(summary),
                ..
            } => summary,
            other => panic!("no projection at all: {other:?}"),
        }
    }

    fn outcome(body: &str) -> (&'static str, Vec<String>) {
        let result = analyze(body);
        let status = match &result {
            UnrestrictedLegacyResult::Safe(certificate) => {
                check_legacy_safety_certificate(certificate)
                    .expect("a Safe result carries a certificate that rechecks");
                "Safe"
            }
            UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
            UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
        };
        let mut keys = program(&result)
            .functions
            .get("w")
            .expect("missing function `w`")
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::UnknownAlias { variable } => {
                    format!("unknown_alias:{variable}")
                }
                LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
                LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
                LegacyDiagnosticKind::ReleaseAfterEscape { .. } => {
                    "release_after_escape".to_owned()
                }
                LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
                LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
                LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
                LegacyDiagnosticKind::KindMismatchedRelease { .. } => "invalid_release".to_owned(),
                LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_release".to_owned(),
                LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
                LegacyDiagnosticKind::Unsupported { description } => {
                    format!("unsupported:{description}")
                }
                LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
            })
            .collect::<Vec<_>>();
        keys.sort();
        keys.dedup();
        (status, keys)
    }

    fn expect(label: &str, body: &str, status: &str, diagnostics: &[&str]) {
        if !super::clang_available() {
            return;
        }
        let (actual_status, actual) = outcome(body);
        let mut wanted = diagnostics
            .iter()
            .map(|text| (*text).to_owned())
            .collect::<Vec<_>>();
        wanted.sort();
        assert_eq!(
            (actual_status, &actual),
            (status, &wanted),
            "{label}\n{body}"
        );
    }

    // -- Positive cases -------------------------------------------------------

    #[test]
    fn pointer_member_scalar_call_is_admitted() {
        expect(
            "`p->count = f_int(x)`",
            "void w(struct x_rec *p, const char *x) { p->count = f_int(x); }",
            "Safe",
            &[],
        );
        expect(
            "`p->count = (int) f_len(x)` with leading scalar cast",
            "void w(struct x_rec *p, const char *x) { p->count = (int) f_len(x); }",
            "Safe",
            &[],
        );
    }

    #[test]
    fn subscripted_member_scalar_call_is_admitted() {
        expect(
            "`a[i].count = f_int(x)` through a pointer formal",
            "void w(struct x_rec *a, int i, const char *x) { a[i].count = f_int(x); }",
            "Safe",
            &[],
        );
        expect(
            "`a[i].count = (int) f_len(x)` into a local struct array",
            "void w(int i, const char *x) { struct x_rec a[4]; a[i].count = (int) f_len(x); }",
            "Safe",
            &[],
        );
    }

    #[test]
    fn local_struct_member_scalar_call_is_admitted() {
        expect(
            "`s.count = f_int(x)` into a local struct object",
            "void w(const char *x) { struct x_rec s; s.count = f_int(x); }",
            "Safe",
            &[],
        );
    }

    #[test]
    fn nested_struct_member_scalar_call_is_admitted() {
        expect(
            "`p->inner.count = f_int(x)` into a nested aggregate scalar member",
            "void w(struct x_rec *p, const char *x) { p->inner.count = f_int(x); }",
            "Safe",
            &[],
        );
    }

    // -- Negative fail-closed controls ----------------------------------------

    #[test]
    fn descriptor_returning_call_stays_refused() {
        if !super::clang_available() {
            return;
        }
        let (status, actual) =
            outcome("void w(struct x_rec *p, const char *path) { p->fd = k_open(path); }");
        assert_eq!(
            status, "Unknown",
            "descriptor-returning call must stay Unknown: {actual:?}"
        );
    }

    #[test]
    fn uncontracted_call_stays_refused() {
        expect(
            "`p->count = uncontracted_int(x)` has no contract and stays refused",
            "void w(struct x_rec *p, const char *x) { p->count = uncontracted_int(x); }",
            "Unknown",
            &[GATE],
        );
    }

    #[test]
    fn releasing_call_stays_refused() {
        expect(
            "`p->count = x_release_int(b)` releases an argument and stays refused",
            "void w(struct x_rec *p, const char *x) { char *b = x_dup(x); p->count = x_release_int(b); }",
            "Unknown",
            &[GATE],
        );
    }

    #[test]
    fn freed_destination_base_stays_refused() {
        expect(
            "`x_record_free(p); p->count = f_int(x);` through a freed base stays refused",
            "void w(const char *x) { struct x_rec *p = x_record(); x_record_free(p); p->count = f_int(x); }",
            "Unknown",
            &["unknown_alias:p"],
        );
    }

    #[test]
    fn unchecked_nullable_destination_base_stays_refused() {
        if !super::clang_available() {
            return;
        }
        let (status, actual) = outcome(
            "void w(const char *x) { struct x_rec *p = x_record_nullable(); p->count = f_int(x); if (p) { x_record_free(p); } }",
        );
        assert_eq!(
            status, "Unknown",
            "unchecked nullable base must stay Unknown: {actual:?}"
        );
        assert!(
            actual.iter().any(|d| d == "unknown_alias:p"),
            "expected unknown_alias:p, got {actual:?}"
        );
    }

    #[test]
    fn freed_call_argument_is_detected() {
        expect(
            "`p->count = f_int(b)` with definitely-freed borrowed argument `b` stays refused",
            "void w(struct x_rec *p, const char *x) { char *b = x_dup(x); if (!b) { return; } x_free(b); p->count = f_int(b); }",
            "Unknown",
            &["unknown_alias:b"],
        );
    }
}
