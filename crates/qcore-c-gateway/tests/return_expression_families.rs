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

//! Card **W45-RETURN-EXPRESSION-FAMILIES**: the scalar-result read (S) and the
//! cast of a whole call (K) in `return` position, end to end through the real
//! gateway.
//!
//! Every row asserts the status and the **complete** set of diagnostic keys,
//! so a rule that silently dropped an accusation fails. Three kinds of row:
//!
//! * admissions — the family's shapes the return position used to refuse,
//!   now decided (`Safe` over the synthetic contracts), and the owned result of
//!   a pointer-cast call escaping exactly its fresh site;
//! * counterexamples — the returned value's custody stated exactly: a read
//!   through a released object is accused, an owned object read and not
//!   returned leaks, an interior pointer of a released object and a derived
//!   pointer under a cast keep the refusal, and a caller that frees what a
//!   derived wrapper returns is never certified;
//! * boundaries — every shape outside the families keeps the return-position
//!   refusal verbatim.
//!
//! The fixtures use the generic `k_*` surface of
//! `fixtures/contracts/descriptor_generic.qcore` and the `d_*` surface of
//! `fixtures/contracts/derived_result_generic.qcore`; `Safe` here is `Safe`
//! over those synthetic trusted test assumptions.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
int k_open(const char *path); \
int k_close(int fd); \
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
void *d_alloc(__SIZE_TYPE__ n); \
void d_free(void *p); \
__SIZE_TYPE__ d_len(const char *s); \
char *d_chr(const char *s, int c); \
int z_unknown(int n); \
struct k_box { void *item; long n; }; \
typedef struct j_item { int type; struct j_item *next; } j_item; \
typedef enum { K_READ, K_WRITE } k_kind_t; \
typedef struct k_acl { k_kind_t op; int code; int fatal; } k_acl_t; \
typedef union k_state { long table[8]; void *p; } k_state_t; \
struct k_u16 { unsigned short v; }; \
struct k_named { char name[16]; long n; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "descriptor_generic.qcore".to_owned(),
            include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
        ),
        (
            "derived_result_generic.qcore".to_owned(),
            include_str!("fixtures/contracts/derived_result_generic.qv").to_owned(),
        ),
    ]))
    .expect("the fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent return-family test: {reason}");
            false
        }
    }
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

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// The status of `w` and the sorted, de-duplicated keys of its diagnostics.
fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS} {body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

// Inline verdict assertions retired after side-by-side parity (card TA-5;
// docs/reports/test-arch-pilot-parity/README.md). Every case's verdict,
// complete diagnostic vector, source digest and contract digest is pinned
// exclusively by `locks/return_expression_families.verdicts.lock`.

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        (
            "descriptor_generic.qcore",
            include_str!("fixtures/contracts/descriptor_generic.qv"),
        ),
        (
            "derived_result_generic.qcore",
            include_str!("fixtures/contracts/derived_result_generic.qv"),
        ),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("return_expression_families");

    let cases: &[(&str, &str)] = &[
        (
            "scalar_read_bitmask_cmp",
            "int w(const j_item * const item) { return (item->type & 0xFF) == (1 << 5); }",
        ),
        (
            "scalar_read_enum_typedef_member",
            "k_kind_t w(const k_acl_t *acl) { return acl->op; }",
        ),
        (
            "scalar_read_and_ternary",
            "int w(const k_acl_t *e) { return e && e->fatal ? 1 : 0; }",
        ),
        (
            "scalar_read_null_guard_ternary",
            "int w(const k_acl_t *e) { return e ? e->code : 0; }",
        ),
        (
            "scalar_read_member_through_cast",
            "unsigned short w(const void *ptr) { return ((const struct k_u16 *) ptr)->v; }",
        ),
        (
            "scalar_read_sizeof_record",
            "int w(void) { return (int) sizeof(k_state_t); }",
        ),
        (
            "scalar_read_deep_chain_cmp",
            "int w(const j_item * const item) { return item->next->next->type > 0; }",
        ),
        (
            "bound_base_live_owned_leaks",
            "long w(void) { struct k_box *b = k_alloc(1); if (!b) return 0; return b->n + 1; }",
        ),
        (
            "bound_base_released_uar",
            "long w(void) { struct k_box *b = k_alloc(1); if (!b) return 0; k_free(b); return b->n; }",
        ),
        (
            "skipped_pos_conditional_deref_formal_safe",
            "int w(const char *str) { return (*str == '+' || *str == '-'); }",
        ),
        (
            "skipped_pos_conditional_bound_base_uar",
            "long w(int f) { struct k_box *b = k_alloc(1); if (!b) return 0; k_free(b); \
             return f ? b->n : 0; }",
        ),
        (
            "pointer_result_interior_released_refused",
            "char *w(void) { struct k_named *n = k_alloc(32); if (!n) return 0; k_free(n); \
             return n->name; }",
        ),
        (
            "pointer_result_interior_borrowed_safe",
            "const char *w(const struct k_named * const n) { return n->name; }",
        ),
        (
            "scalar_shape_call_inside_expr_refused",
            "int w(const j_item * const item) { return z_unknown(item->type) + 1; }",
        ),
        (
            "scalar_shape_address_of_member_refused",
            "int w(const j_item * const item) { return &item->type != 0; }",
        ),
        (
            "descriptor_control_plain_int_safe",
            "int w(const struct k_box *b, int fd) { return fd >= 0 ? (int) b->n : 0; }",
        ),
        (
            "descriptor_tracked_read_as_data_refused",
            "int w(const struct k_box *b, const char *path) { int fd = k_open(path); \
             return fd >= 0 ? (int) b->n : 0; }",
        ),
        (
            "accessor_read_then_release_safe",
            "static long acc(const struct k_box * const b) { return b->n > 0; } \
             long w(void) { struct k_box *b = k_alloc(1); long r; if (!b) return 0; \
             r = acc(b); k_free(b); return r; }",
        ),
        (
            "accessor_release_then_read_not_safe",
            "static long acc(const struct k_box * const b) { return b->n > 0; } \
             long w(void) { struct k_box *b = k_alloc(1); long r; if (!b) return 0; \
             k_free(b); r = acc(b); return r; }",
        ),
        (
            "cast_owned_call_plain_safe",
            "void *w(void) { return k_alloc(1); }",
        ),
        (
            "cast_owned_call_char_ptr_safe",
            "void *w(void) { return (char *) k_alloc(1); }",
        ),
        (
            "cast_owned_call_nested_struct_ptr_safe",
            "struct k_box *w(void) { return (struct k_box *) (void *) k_alloc(1); }",
        ),
        (
            "cast_owned_call_parenthesised_safe",
            "void *w(void) { return (k_alloc(1)); }",
        ),
        (
            "cast_owned_call_caller_frees_safe",
            "static struct k_box *make(void) { return (struct k_box *) k_alloc(1); } \
             void w(void) { struct k_box *b = make(); k_free(b); }",
        ),
        (
            "cast_owned_call_caller_drops_leaks",
            "static struct k_box *make(void) { return (struct k_box *) k_alloc(1); } \
             void w(void) { struct k_box *b = make(); (void) b; }",
        ),
        (
            "cast_owned_call_integer_refused",
            "long w(void) { return (long) k_alloc(1); }",
        ),
        (
            "cast_scalar_call_integer_safe",
            "long w(const char *s) { return (long) d_len(s); }",
        ),
        (
            "refused_call_under_cast_blocker",
            "long w(int n) { return (long) z_unknown(n); }",
        ),
        (
            "refused_call_uncast_blocker",
            "long w(int n) { return z_unknown(n); }",
        ),
        (
            "derived_under_cast_refused",
            "char *w(char *s) { return (char *) d_chr(s, 'x'); }",
        ),
        (
            "derived_under_cast_caller_frees_not_safe",
            "static char *find(char *s) { return (char *) d_chr(s, 'x'); } \
             void w(void) { char *s = d_alloc(8); char *r; if (!s) return; r = find(s); \
             d_free(r); d_free(s); }",
        ),
        (
            "derived_uncast_caller_frees_not_safe",
            "static char *find(char *s) { return d_chr(s, 'x'); } \
             void w(void) { char *s = d_alloc(8); char *r; if (!s) return; r = find(s); \
             d_free(r); d_free(s); }",
        ),
    ];

    for (id, body) in cases {
        let full_source = format!("{DECLARATIONS} {body}");
        let (status, keys) = outcome(body);
        session.record(
            *id,
            "w",
            "descriptor_generic+derived_result_generic",
            &contracts_sha,
            &full_source,
            status,
            keys,
        );
    }

    assert_eq!(session.len(), 32);
    session.verify_or_emit(include_str!(
        "locks/return_expression_families.verdicts.lock"
    ));
}
