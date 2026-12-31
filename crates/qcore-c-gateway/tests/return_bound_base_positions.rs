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

//! Card **W45-RETURN-BOUND-BASE-POSITIONS**: scalar-result return reads
//! involving a bound name's position:
//!
//! * Part A: record-object member reads (`state.err`, using `.` with no
//!   pointer dereference) admitted on scalar-result returns without requiring
//!   a pointer dereference check;
//! * Part B: short-circuiting scalar-result return expressions (`||`, `&&`,
//!   `?:`) desugared through the condition/branch route so each dereference
//!   of a bound base is checked only on the edge C evaluates it;
//! * Part C: chained member reads through a bound base
//!   (`rkb->rkb_rsal->rsal_cnt`) carrying W44-INDIRECT-CHAIN-ACCESS link
//!   obligations for every dereferenced link.
//!
//! All synthetic C declarations use LLP64-safe types (`__SIZE_TYPE__`, `int`)
//! per `docs/development/windows-types.md`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// `__SIZE_TYPE__` keeps allocator parameter declarations identical on LP64 and LLP64.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
int k_touch(const void *p); \
struct k_box { int n; int m; void *item; }; \
struct k_inner { int cnt; }; \
struct k_outer { struct k_inner *inner; int tag; }; \
struct k_sub { int code; }; \
struct k_state { int err; struct k_sub sub; struct k_inner *ptr; int *ip; }; \
typedef union k_u { int err; void *p; } k_u_t; \
struct k_bits { unsigned int err : 4; };";

fn contract_text() -> String {
    format!(
        "{}\n\
         extern fn k_touch(p: ptr<const, u8>) -> i32\n\
         contract {{\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(p);\n\
             ensures normal resource_return_none();\n\
         }};\n",
        include_str!("fixtures/contracts/descriptor_generic.qv"),
    )
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "return_bound_base_positions.qv".to_owned(),
        contract_text(),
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
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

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
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

// =========================================================================
// Part A: Record-object member reads (`state.err`) on scalar-result returns
// =========================================================================

#[test]
fn part_a_record_object_member_reads_positive() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "bound_by_field_write",
            "int w(void) { struct k_state state; state.err = 1; return state.err; }",
        ),
        (
            "bound_by_address_taken_borrowed",
            "int w(void) { struct k_state state; state.err = 0; k_touch(&state); return state.err; }",
        ),
        (
            "bound_by_address_taken_arith_expr",
            "int w(void) { struct k_state state; state.err = 0; k_touch(&state); return state.err + 1; }",
        ),
        (
            "bound_nested_embedded_dot_member",
            "int w(void) { struct k_state state; state.sub.code = 7; k_touch(&state); return state.sub.code + 1; }",
        ),
        (
            "bound_record_object_in_ternary",
            "int w(int flag) { struct k_state state; state.err = 1; k_touch(&state); return flag ? state.err : 0; }",
        ),
        (
            "bound_union_record_object_member",
            "int w(void) { k_u_t state; state.err = 1; k_touch(&state); return state.err; }",
        ),
        (
            "bound_union_record_object_arith",
            "int w(void) { k_u_t state; state.err = 1; k_touch(&state); return state.err + 1; }",
        ),
        (
            "bound_bitfield_record_object_member",
            "int w(void) { struct k_bits state; state.err = 1; k_touch(&state); return (int)state.err; }",
        ),
        (
            "bound_record_object_with_sizeof",
            "int w(void) { struct k_state state; state.err = 1; k_touch(&state); return state.err + (int)sizeof(struct k_state); }",
        ),
    ];
    for (name, body) in cases {
        let (status, keys) = outcome(body);
        assert_eq!(
            (status, keys.as_slice()),
            ("Safe", &[][..]),
            "Part A positive case `{name}` failed: status={status}, keys={keys:?}"
        );
    }
}

#[test]
fn part_a_record_object_negative_controls() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "record_object_null_pointer_member_arrow",
            "int w(void) { struct k_state state; state.ptr = 0; k_touch(&state); return state.ptr->cnt; }",
        ),
        (
            "record_object_null_pointer_member_star",
            "int w(void) { struct k_state state; state.ip = 0; k_touch(&state); return *state.ip; }",
        ),
        (
            "pointer_deref_released_still_not_safe",
            "int w(void) { struct k_box *p = k_alloc(1); if (!p) return 0; k_free(p); return p->n; }",
        ),
        (
            "pointer_result_from_bound_record_refused",
            "struct k_inner *w(void) { struct k_state state; state.ptr = 0; k_touch(&state); return state.ptr; }",
        ),
        (
            "pointer_result_from_bound_pointer_refused",
            "struct k_inner *w(void) { struct k_outer *o = k_alloc(1); if (!o) return 0; k_free(o); return o->inner; }",
        ),
    ];
    for (name, body) in cases {
        let (status, keys) = outcome(body);
        assert_ne!(
            status, "Safe",
            "Part A negative control `{name}` must NOT be Safe (got keys={keys:?})"
        );
    }
}

// =========================================================================
// Part B: Short-circuiting scalar-result returns (`||`, `&&`, `?:`)
// =========================================================================

#[test]
fn part_b_short_circuit_positive() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "or_protected_formal_is_incremental",
            "int w(const char *str) { if (!str) return 0; return *str == '+' || *str == '-'; }",
        ),
        (
            "or_protected_formal_after_borrowed_use",
            "int w(const char *str) { if (!str) return 0; k_touch(str); return *str == '+' || *str == '-'; }",
        ),
        (
            "and_null_guard_bound_formal",
            "int w(const struct k_box *p) { k_touch(p); return p && p->n; }",
        ),
        (
            "ternary_null_guarded_formal",
            "int w(int cond, const struct k_box *p) { if (!p) return 0; k_touch(p); return cond ? p->n : p->m; }",
        ),
        (
            "ternary_inner_null_guard_chain",
            "int w(const struct k_outer *p) { if (!p) return 0; return p->inner ? p->inner->cnt : 0; }",
        ),
        (
            "ternary_inner_null_guard_chain_bound_formal",
            "int w(const struct k_outer *p) { if (!p) return 0; k_touch(p); return p->inner ? p->inner->cnt : 0; }",
        ),
        (
            "negated_or_protected_formal",
            "int w(const char *str) { if (!str) return 0; k_touch(str); return !(*str == '+' || *str == '-'); }",
        ),
        (
            "negated_or_bound_local",
            "int w(const char *s) { const char *str = s; if (!str) return 0; return !(*str == '+' || *str == '-'); }",
        ),
        (
            "scalar_cast_or_bound_local",
            "int w(const char *s) { const char *str = s; if (!str) return 0; return (int)(*str == '+' || *str == '-'); }",
        ),
        (
            "and_null_guard_protected_formal",
            "int w(const struct k_box *p) { if (p && (*p).m) return 1; return p && p->n; }",
        ),
        (
            "and_chain_null_guard",
            "int w(const struct k_outer *p) { if (!p) return 0; return p->inner && p->inner->cnt; }",
        ),
    ];
    for (name, body) in cases {
        let (status, keys) = outcome(body);
        assert_eq!(
            (status, keys.as_slice()),
            ("Safe", &[][..]),
            "Part B positive case `{name}` failed: status={status}, keys={keys:?}"
        );
    }
}

#[test]
fn part_b_short_circuit_negative_controls() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "or_freed_rhs",
            "int w(int c) { char *s = k_alloc(4); if (!s) return 0; k_free(s); return c || *s == '+'; }",
        ),
        (
            "and_freed_rhs",
            "int w(int c) { struct k_box *p = k_alloc(1); if (!p) return 0; k_free(p); return c && p->n; }",
        ),
        (
            "ternary_freed_then_arm",
            "int w(int c) { struct k_box *p = k_alloc(1); if (!p) return 0; k_free(p); return c ? p->n : 0; }",
        ),
        (
            "ternary_freed_else_arm",
            "int w(int c) { struct k_box *p = k_alloc(1); if (!p) return 0; k_free(p); return c ? 0 : p->n; }",
        ),
        (
            "or_unchecked_null_rhs",
            "int w(int c) { struct k_box *p = k_alloc(1); return c || p->n; }",
        ),
        (
            "and_unchecked_null_rhs",
            "int w(int c) { struct k_box *p = k_alloc(1); return c && p->n; }",
        ),
        (
            "ternary_unchecked_null_arm",
            "int w(int c) { struct k_box *p = k_alloc(1); return c ? p->n : 0; }",
        ),
        (
            "or_explicit_null_rhs",
            "int w(int c) { struct k_box *p = 0; return c || p->n; }",
        ),
    ];
    for (name, body) in cases {
        let (status, keys) = outcome(body);
        assert_ne!(
            status, "Safe",
            "Part B negative control `{name}` must NOT be Safe (got keys={keys:?})"
        );
    }
}

// =========================================================================
// Part C: Chained member reads through a bound base (`rkb->rkb_rsal->rsal_cnt`)
// =========================================================================

#[test]
fn part_c_chained_member_reads_positive() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "chained_read_bound_formal",
            "int w(struct k_outer *rkb) { if (!rkb) return 0; k_touch(rkb); return rkb->inner->cnt; }",
        ),
        (
            "chained_read_bound_formal_arith",
            "int w(struct k_outer *rkb) { if (!rkb) return 0; k_touch(rkb); return rkb->inner->cnt + 1; }",
        ),
        (
            "chained_read_bound_formal_cmp",
            "int w(struct k_outer *rkb) { if (!rkb) return 0; k_touch(rkb); return rkb->inner->cnt > 0; }",
        ),
        (
            "chained_read_bound_formal_cast",
            "int w(struct k_outer *rkb) { if (!rkb) return 0; k_touch(rkb); return (int)rkb->inner->cnt; }",
        ),
        (
            "chained_read_protected_formal",
            "int w(struct k_outer *rkb) { if (!rkb) return 0; if ((*rkb).tag) return 1; return rkb->inner->cnt; }",
        ),
    ];
    for (name, body) in cases {
        let (status, keys) = outcome(body);
        assert_eq!(
            (status, keys.as_slice()),
            ("Safe", &[][..]),
            "Part C positive case `{name}` failed: status={status}, keys={keys:?}"
        );
    }
}

#[test]
fn part_c_chained_member_reads_negative_controls() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "freed_intermediate_link",
            "int w(void) { struct k_outer *o = k_alloc(1); struct k_inner *in = k_alloc(1); \
             if (!o || !in) { k_free(o); k_free(in); return 0; } \
             o->inner = in; k_free(in); return o->inner->cnt; }",
        ),
        (
            "null_intermediate_link",
            "int w(struct k_outer *o) { if (!o) return 0; o->inner = 0; return o->inner->cnt; }",
        ),
        (
            "freed_root_in_chain",
            "int w(void) { struct k_outer *o = k_alloc(1); if (!o) return 0; k_free(o); return o->inner->cnt; }",
        ),
        (
            "unchecked_null_root_in_chain",
            "int w(void) { struct k_outer *o = k_alloc(1); return o->inner->cnt; }",
        ),
    ];
    for (name, body) in cases {
        let (status, keys) = outcome(body);
        assert_ne!(
            status, "Safe",
            "Part C negative control `{name}` must NOT be Safe (got keys={keys:?})"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/return_bound_base_positions.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_bound_base_positions",
        "w",
        "return_bound_base_positions",
        &verdict_lock::canonical_contracts_sha256(&[(
            "return_bound_base_positions.qv",
            &contract_text(),
        )]),
        &[
            (
                "part_a_record_object_member_reads_positive",
                part_a_record_object_member_reads_positive as fn(),
            ),
            (
                "part_a_record_object_negative_controls",
                part_a_record_object_negative_controls as fn(),
            ),
            (
                "part_b_short_circuit_positive",
                part_b_short_circuit_positive as fn(),
            ),
            (
                "part_b_short_circuit_negative_controls",
                part_b_short_circuit_negative_controls as fn(),
            ),
            (
                "part_c_chained_member_reads_positive",
                part_c_chained_member_reads_positive as fn(),
            ),
            (
                "part_c_chained_member_reads_negative_controls",
                part_c_chained_member_reads_negative_controls as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_bound_base_positions.verdicts.lock"
    ));
}
