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

//! Card **W45-RETURN-POINTER-RESULT-READS**: pointer-valued return reads —
//! distinguishing pointer loads (`B->ptr`, `B->a->ptr`, `B->elems[i]`) from
//! interior addresses (`&B->F`, array-member decay `B->arr`).
//!
//! All synthetic fixtures spell `size_t` as `__SIZE_TYPE__` and avoid hosted
//! headers and plain `long` so they read identically on LP64 and Windows LLP64.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, ResourceFunctionContract, ResourceReturnMode, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe declarations: __SIZE_TYPE__ for size_t, no plain long, no hosted headers.
const DECLARATIONS: &str = "\
void *d_alloc(__SIZE_TYPE__ n); \
void d_free(void *p); \
__SIZE_TYPE__ d_len(const char *s); \
struct node { char *host; int port; }; \
struct sub { char *name; int id; }; \
struct conf { int retries; }; \
struct rk { struct sub *sub; struct conf conf; char name_arr[64]; }; \
struct msgs { void **elems; char *inline_elems[8]; int count; }; \
union u_box { int tag; char *host; }; \
struct r_union { union u_box u; int kind; }; \
struct v_ptr_member { char * volatile host; }; \
struct v_pointee_member { volatile char *host; }; \
struct a_ptr_member { _Atomic(char *) host; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "derived_result_generic.qcore".to_owned(),
        include_str!("fixtures/contracts/derived_result_generic.qv").to_owned(),
    )]))
    .expect("derived_result_generic fixture loads")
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
        LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
        LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn analyze(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS} {body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn outcome(body: &str, entry: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body, entry);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result)
        .functions
        .get(entry)
        .expect("entry analysed");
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
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{DECLARATIONS} {body}"),
        status,
        keys.clone(),
    );
    (status, keys)
}

fn certified_summaries(body: &str, entry: &str) -> BTreeMap<String, ResourceFunctionContract> {
    let result = analyze(body, entry);
    let UnrestrictedLegacyResult::Safe(certificate) = &result else {
        panic!("expected a Safe unit for `{entry}`, got {result:?}\n{body}");
    };
    check_legacy_safety_certificate(certificate).expect("the certificate rechecks");
    certificate
        .summaries
        .iter()
        .map(|record| (record.function.clone(), record.contract.clone()))
        .collect()
}

#[test]
fn positive_pointer_member_chain_and_element_loads_are_safe() {
    if !clang_available() {
        return;
    }
    for (name, body) in [
        (
            "pointer_member_on_never_bound_formal",
            "char *w(const struct node *node) { return node->host; }",
        ),
        (
            "pointer_member_on_const_qualified_formal",
            "char *w(const struct node * const node) { return node->host; }",
        ),
        (
            "pointer_chain_on_never_bound_formal",
            "char *w(const struct rk *rk) { return rk->sub->name; }",
        ),
        (
            "pointer_element_from_pointer_to_pointer",
            "void *w(const struct msgs *msgs, int i) { return msgs->elems[i]; }",
        ),
        (
            "pointer_element_from_pointer_array_member",
            "char *w(const struct msgs *msgs, int i) { return msgs->inline_elems[i]; }",
        ),
        (
            "pointer_element_with_identity_cast",
            "void *w(const struct msgs *msgs, int i) { return (void *)msgs->elems[i]; }",
        ),
    ] {
        let (status, keys) = outcome(body, "w");
        assert_eq!(
            (status, keys.as_slice()),
            ("Safe", &[][..]),
            "{name}: expected Safe with no diagnostics, got ({status}, {keys:?})"
        );
    }
}

#[test]
fn interior_address_of_member_is_never_escape_free() {
    if !clang_available() {
        return;
    }
    // Unguarded `return &rk->conf;` must be refused on both ordinary and derived routes.
    let (unguarded_status, _) = outcome("struct conf *w(struct rk *rk) { return &rk->conf; }", "w");
    assert_eq!(
        unguarded_status, "Unknown",
        "unguarded &rk->conf must be refused fail-closed"
    );

    // Guarded `return &rk->conf;` validates ONLY as Derived(Borrowed, nullable), NEVER escape-free None.
    let safe_derived_caller = "\
        struct conf *get_conf(struct rk *rk) { if (!rk) return 0; return &rk->conf; } \
        void w(struct rk *rk) { struct conf *c = get_conf(rk); (void)c; }";
    let summaries = certified_summaries(safe_derived_caller, "w");
    let get_conf = summaries.get("get_conf").expect("get_conf summary");
    assert!(
        matches!(get_conf.result, ResourceReturnMode::Derived { .. }),
        "get_conf must publish Derived, never None: {:?}",
        get_conf.result
    );

    // A caller freeing the returned interior pointer `&rk->conf` is accused (InvalidRelease).
    let caller_frees_interior = "\
        struct conf *get_conf(struct rk *rk) { if (!rk) return 0; return &rk->conf; } \
        void w(void) { \
            struct rk *rk = (struct rk *)d_alloc(sizeof(struct rk)); \
            if (!rk) return; \
            struct conf *c = get_conf(rk); \
            d_free(c); \
            d_free(rk); \
        }";
    let (status, keys) = outcome(caller_frees_interior, "w");
    assert_ne!(
        status, "Safe",
        "freeing &rk->conf returned by helper must never be Safe (got {keys:?})"
    );

    // A caller freeing `rk` and then using the returned `&rk->conf` is accused (UseAfterRelease).
    let caller_uses_after_free = "\
        struct conf *get_conf(struct rk *rk) { if (!rk) return 0; return &rk->conf; } \
        int w(void) { \
            struct rk *rk = (struct rk *)d_alloc(sizeof(struct rk)); \
            if (!rk) return 0; \
            struct conf *c = get_conf(rk); \
            d_free(rk); \
            if (!c) return 0; \
            return c->retries; \
        }";
    let (uaf_status, uaf_keys) = outcome(caller_uses_after_free, "w");
    assert_ne!(
        uaf_status, "Safe",
        "using &rk->conf after freeing rk must never be Safe"
    );
    assert!(
        uaf_keys.iter().any(|k| {
            k == "use_after_release"
                || k.starts_with("unknown_alias:")
                || k.contains("interior-borrow-ended")
        }),
        "expected use_after_release, unknown_alias, or interior-borrow-ended, got {uaf_keys:?}"
    );
}

#[test]
fn array_member_decay_is_never_escape_free() {
    if !clang_available() {
        return;
    }
    // Array-member decay from a released local must be refused.
    let (released_status, _) = outcome(
        "char *w(void) { \
            struct rk *rk = (struct rk *)d_alloc(sizeof(struct rk)); \
            if (!rk) return 0; \
            d_free(rk); \
            return rk->name_arr; \
        }",
        "w",
    );
    assert_ne!(
        released_status, "Safe",
        "array decay from released base must never be Safe"
    );

    // Array-member decay from a formal publishes Derived(Borrowed, nullable), NEVER escape-free None.
    let safe_derived_caller = "\
        const char *get_name(const struct rk *rk) { return rk->name_arr; } \
        void w(const struct rk *rk) { const char *s = get_name(rk); (void)s; }";
    let summaries = certified_summaries(safe_derived_caller, "w");
    let get_name = summaries.get("get_name").expect("get_name summary");
    assert!(
        matches!(get_name.result, ResourceReturnMode::Derived { .. }),
        "get_name must publish Derived, never None: {:?}",
        get_name.result
    );

    // Freeing `rk` and then passing the returned array pointer to `d_len` is accused (UseAfterRelease).
    let caller_uaf = "\
        const char *get_name(const struct rk *rk) { return rk->name_arr; } \
        int w(void) { \
            struct rk *rk = (struct rk *)d_alloc(sizeof(struct rk)); \
            if (!rk) return 0; \
            const char *s = get_name(rk); \
            d_free(rk); \
            return (int)d_len(s); \
        }";
    let (uaf_status, uaf_keys) = outcome(caller_uaf, "w");
    assert_ne!(
        uaf_status, "Safe",
        "using decayed rk->name_arr after freeing rk must never be Safe, got ({uaf_status}, {uaf_keys:?})"
    );
    assert!(
        uaf_keys
            .iter()
            .any(|k| k == "use_after_release" || k.contains("interior-borrow-ended")),
        "expected use_after_release or interior-borrow-ended, got {uaf_keys:?}"
    );

    // Freeing the decayed array pointer must be accused (InvalidRelease).
    let caller_free = "\
        char *get_name(struct rk *rk) { return rk->name_arr; } \
        void w(void) { \
            struct rk *rk = (struct rk *)d_alloc(sizeof(struct rk)); \
            if (!rk) return; \
            char *s = get_name(rk); \
            d_free(s); \
            d_free(rk); \
        }";
    let (free_status, free_keys) = outcome(caller_free, "w");
    assert_ne!(
        free_status, "Safe",
        "freeing decayed rk->name_arr must never be Safe (got {free_keys:?})"
    );
}

#[test]
fn released_and_unchecked_null_bases_in_pointer_load_are_refused() {
    if !clang_available() {
        return;
    }
    for (name, body) in [
        (
            "released_base_pointer_load",
            "char *w(void) { \
                struct node *node = (struct node *)d_alloc(sizeof(struct node)); \
                if (!node) return 0; \
                d_free(node); \
                return node->host; \
            }",
        ),
        (
            "unchecked_null_literal_local_pointer_load",
            "char *w(void) { \
                struct node *node = 0; \
                return node->host; \
            }",
        ),
        (
            "unchecked_null_alloc_pointer_load",
            "char *w(void) { \
                struct node *node = (struct node *)d_alloc(sizeof(struct node)); \
                return node->host; \
            }",
        ),
    ] {
        let (status, keys) = outcome(body, "w");
        assert_ne!(
            status, "Safe",
            "{name}: must be accused or refused, never Safe (got {keys:?})"
        );
    }
}

#[test]
fn union_and_volatile_or_atomic_pointer_members_are_refused() {
    if !clang_available() {
        return;
    }
    for (name, body) in [
        (
            "direct_union_pointer_member",
            "char *w(const union u_box *u) { return u->host; }",
        ),
        (
            "nested_union_pointer_member",
            "char *w(const struct r_union *r) { return r->u.host; }",
        ),
        (
            "volatile_pointer_member",
            "char *w(const struct v_ptr_member *v) { return v->host; }",
        ),
        (
            "volatile_pointee_member",
            "volatile char *w(const struct v_pointee_member *v) { return v->host; }",
        ),
        (
            "atomic_pointer_member",
            "char *w(const struct a_ptr_member *a) { return a->host; }",
        ),
    ] {
        let (status, keys) = outcome(body, "w");
        assert_eq!(
            status, "Unknown",
            "{name}: expected fail-closed Unknown, got ({status}, {keys:?})"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/return_pointer_result_reads.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_pointer_result_reads",
        "per-case",
        "return_pointer_result_reads",
        &verdict_lock::canonical_contracts_sha256(&[(
            "derived_result_generic.qcore",
            include_str!("fixtures/contracts/derived_result_generic.qv"),
        )]),
        &[
            (
                "positive_pointer_member_chain_and_element_loads_are_safe",
                positive_pointer_member_chain_and_element_loads_are_safe as fn(),
            ),
            (
                "interior_address_of_member_is_never_escape_free",
                interior_address_of_member_is_never_escape_free as fn(),
            ),
            (
                "array_member_decay_is_never_escape_free",
                array_member_decay_is_never_escape_free as fn(),
            ),
            (
                "released_and_unchecked_null_bases_in_pointer_load_are_refused",
                released_and_unchecked_null_bases_in_pointer_load_are_refused as fn(),
            ),
            (
                "union_and_volatile_or_atomic_pointer_members_are_refused",
                union_and_volatile_or_atomic_pointer_members_are_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_pointer_result_reads.verdicts.lock"
    ));
}
