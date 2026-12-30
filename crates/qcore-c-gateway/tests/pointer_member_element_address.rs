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

//! Card **W44-CALL-ACTUAL-POINTER-MEMBER-ELEMENT-ADDRESS**, end to end
//! through the real gateway:
//!
//! 1. Admits `&p->f[n]` (and `&s.f[n]`) where `p->f` is a pointer-valued or
//!    array-valued member of a single complete non-union `struct` and `n` is a
//!    pure scalar index expression, at `Borrowed` and variadic data-tail call
//!    actuals, under the root's dereference obligation on `p` and the member
//!    read of `p->f` (no bounds/extent claim).
//! 2. Covers `d_copy(dst, &t->next[1], 4)` and
//!    `memmove(errstack->errs, &errstack->errs[1], sizeof(*errstack->errs) * errstack->cnt)`.
//! 3. Keeps negative controls fail-closed: released `p` -> `Unsafe`,
//!    `Released`/`Owned`/`Consumed`/`Out` formal positions -> `Unknown`, union
//!    base/member -> `Unknown`, side-effecting index (`n++`, `++n`, `n = 1`) ->
//!    `Unknown`, volatile member -> `Unknown`, uncontracted callee -> `Unknown`,
//!    and tracked root with sub-custody -> `Unknown`.
//!
//! All contract positions use `__SIZE_TYPE__` (never plain `long` / `unsigned
//! long`) for LLP64 Windows compatibility (`docs/development/windows-types.md`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const EXTRA_CONTRACTS: &str = "\
module contract;\n\
extern fn memmove(dest: ptr<mut, u8>, src: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(dest);\n\
    ensures normal resource_borrowed(src);\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn d_own(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_owned(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn d_out(p: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_out(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn v_log(fmt: ptr<const, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(fmt);\n\
    ensures normal resource_variadic_data_tail();\n\
    ensures normal resource_return_none();\n\
};\n";

// `__SIZE_TYPE__` at contract positions and `unsigned int` typedef for enum
// compatibility on LP64/LLP64.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
void *d_copy(void *dst, const void *src, __SIZE_TYPE__ n); \
void *memmove(void *dest, const void *src, __SIZE_TYPE__ n); \
void d_consume(void *p); \
void d_own(void *p); \
int d_out(void **p); \
int v_log(const char *fmt, ...); \
void uncontracted_fn(const void *p); \
typedef unsigned int err_code_t; \
typedef union { char b[40]; long long a; } mtx_t; \
typedef struct item { int v; } item_t; \
typedef struct t { mtx_t lock; mtx_t ulocks[4]; int cnt; char *name; void *data; struct t *next; char buf[16]; item_t items[4]; volatile char *vname; } t_t; \
typedef struct errstack_s { err_code_t *errs; int cnt; } errstack_t; \
typedef union u { struct t *next; char buf[8]; } u_t;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "descriptor_generic.qv".to_owned(),
            include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
        ),
        (
            "derived_result_generic.qv".to_owned(),
            include_str!("fixtures/contracts/derived_result_generic.qv").to_owned(),
        ),
        (
            "pointer_member_element_address.qv".to_owned(),
            EXTRA_CONTRACTS.to_owned(),
        ),
    ]))
    .expect("the fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W44 pointer-member element-address test: {reason}");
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
    let measured = outcome_unrecorded(body);
    verdict_lock::record_running_case(
        &format!("{DECLARATIONS}\n{body}"),
        measured.0,
        measured.1.clone(),
    );
    measured
}

fn outcome_unrecorded(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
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

fn assert_safe(label: &str, body: &str) {
    let (status, keys) = outcome(body);
    assert_eq!(
        (status, keys.as_slice()),
        ("Safe", &[][..]),
        "{label}\n{body}"
    );
}

fn assert_unknown(label: &str, body: &str) {
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "{label} expected Unknown, got {status} (keys={keys:?})\n{body}"
    );
}

fn assert_unsafe(label: &str, body: &str) {
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unsafe",
        "{label} expected Unsafe, got {status} (keys={keys:?})\n{body}"
    );
}

#[test]
fn pointer_and_array_member_element_addresses_are_admitted() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "FL-05 probe: d_copy(dst, &t->next[1], 4)",
            "int w(t_t *t, void *dst) {\n d_copy(dst, &t->next[1], 4);\n return 0;\n}",
        ),
        (
            "rd_kafka_mock_error_stack_next shape: memmove(errstack->errs, &errstack->errs[1], sizeof(*errstack->errs) * errstack->cnt)",
            "int w(errstack_t *errstack) {\n memmove(errstack->errs, &errstack->errs[1], sizeof(*errstack->errs) * (__SIZE_TYPE__)errstack->cnt);\n return 0;\n}",
        ),
        (
            "keyword struct pointer with pure scalar index expression",
            "int w(struct t *p, void *dst, int n) {\n d_copy(dst, &p->next[n + 1], 4);\n return 0;\n}",
        ),
        (
            "array-valued scalar member &t->buf[1]",
            "int w(t_t *t, void *dst) {\n d_copy(dst, &t->buf[1], 4);\n return 0;\n}",
        ),
        (
            "array-valued struct member &t->items[1]",
            "int w(t_t *t, void *dst) {\n d_copy(dst, &t->items[1], 4);\n return 0;\n}",
        ),
        (
            "value struct object &s.next[1]",
            "int w(struct t s, void *dst) {\n d_copy(dst, &s.next[1], 4);\n return 0;\n}",
        ),
        (
            "macro-expanded parenthesised base &(t)->next[1]",
            "int w(t_t *t, void *dst) {\n d_copy(dst, &(t)->next[1], 4);\n return 0;\n}",
        ),
        (
            "variadic data-tail position",
            "int w(t_t *t, const char *fmt) {\n v_log(fmt, &t->next[1]);\n return 0;\n}",
        ),
        (
            "condition with &t->next[1]",
            "int w(t_t *t, void *dst) {\n if (d_copy(dst, &t->next[1], 4))\n  return 1;\n return 0;\n}",
        ),
        (
            "return comparison with &t->next[1]",
            "int w(t_t *t, void *dst) {\n return d_copy(dst, &t->next[1], 4) != 0;\n}",
        ),
        (
            "live tracked root borrowed via &p->next[1] then released",
            "int w(void *dst) {\n t_t *p = k_alloc(sizeof(t_t));\n if (!p) return 0;\n d_copy(dst, &p->next[1], 4);\n k_free(p);\n return 0;\n}",
        ),
    ] {
        assert_safe(label, body);
    }
}

#[test]
fn released_base_with_pointer_member_element_address_is_unsafe() {
    if !clang_available() {
        return;
    }
    assert_unsafe(
        "released tracked root p in &p->next[1] yields UseAfterRelease",
        "int w(void *dst) {\n t_t *p = k_alloc(sizeof(t_t));\n if (!p) return 0;\n k_free(p);\n d_copy(dst, &p->next[1], 4);\n return 0;\n}",
    );
}

#[test]
fn pointer_member_element_address_negative_controls_stay_unknown() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "Released formal position refuses &t->next[1]",
            "int w(t_t *t) {\n k_free(&t->next[1]);\n return 0;\n}",
        ),
        (
            "Owned formal position refuses &t->next[1]",
            "int w(t_t *t) {\n d_own(&t->next[1]);\n return 0;\n}",
        ),
        (
            "Consumed formal position refuses &t->next[1]",
            "int w(t_t *t) {\n d_consume(&t->next[1]);\n return 0;\n}",
        ),
        (
            "Out formal position refuses &t->next[1]",
            "int w(t_t *t) {\n d_out((void **)&t->next[1]);\n return 0;\n}",
        ),
        (
            "union typedef base refuses &u->next[1]",
            "int w(u_t *u, void *dst) {\n d_copy(dst, &u->next[1], 4);\n return 0;\n}",
        ),
        (
            "keyword union base refuses &u->next[1]",
            "int w(union u *u, void *dst) {\n d_copy(dst, &u->next[1], 4);\n return 0;\n}",
        ),
        (
            "union array member refuses &t->ulocks[1]",
            "int w(t_t *t, void *dst) {\n d_copy(dst, &t->ulocks[1], 4);\n return 0;\n}",
        ),
        (
            "side-effecting post-increment index n++ refuses",
            "int w(t_t *t, void *dst, int n) {\n d_copy(dst, &t->next[n++], 4);\n return 0;\n}",
        ),
        (
            "side-effecting pre-increment index ++n refuses",
            "int w(t_t *t, void *dst, int n) {\n d_copy(dst, &t->next[++n], 4);\n return 0;\n}",
        ),
        (
            "side-effecting assignment index n = 1 refuses",
            "int w(t_t *t, void *dst, int n) {\n d_copy(dst, &t->next[n = 1], 4);\n return 0;\n}",
        ),
        (
            "volatile pointer member refuses &t->vname[1]",
            "int w(t_t *t, void *dst) {\n d_copy(dst, &t->vname[1], 4);\n return 0;\n}",
        ),
        (
            "uncontracted callee refuses &t->next[1]",
            "int w(t_t *t) {\n uncontracted_fn(&t->next[1]);\n return 0;\n}",
        ),
    ] {
        assert_unknown(label, body);
    }
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        (
            "descriptor_generic.qv",
            include_str!("fixtures/contracts/descriptor_generic.qv"),
        ),
        (
            "derived_result_generic.qv",
            include_str!("fixtures/contracts/derived_result_generic.qv"),
        ),
        ("pointer_member_element_address.qv", EXTRA_CONTRACTS),
    ]);
    let session = verdict_lock::replay_suite(
        "pointer_member_element_address",
        "w",
        "descriptor_generic+derived_result_generic+pointer_member_element_address",
        &contracts_sha,
        &[
            (
                "pointer_and_array_member_element_addresses_are_admitted",
                pointer_and_array_member_element_addresses_are_admitted as fn(),
            ),
            (
                "released_base_with_pointer_member_element_address_is_unsafe",
                released_base_with_pointer_member_element_address_is_unsafe as fn(),
            ),
            (
                "pointer_member_element_address_negative_controls_stay_unknown",
                pointer_member_element_address_negative_controls_stay_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/pointer_member_element_address.verdicts.lock"
    ));
}
