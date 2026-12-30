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

//! Cards **MAY-ALIAS-SCALAR-POINTEE** and **SCALAR-POINTEE-COMBINED** (gateway
//! rule 5f amended): a read through one scalar pointer after a release through
//! another that may denote the same object (C11 6.5p7) is never certified
//! `Safe`, unless this body shows that they are two objects or the row lists the
//! premise that a record owns what its members point to.
//!
//! Three facts of the body show it (`legacy_scalar_pair`): what is read is
//! acquired here and live, the read name is older than the released object, or
//! the released pointer was never copied. Each has positive shapes and, beside
//! them, the shapes one step away that must stay refused; so has the premise
//! (`legacy_owned_members`). A call that takes an argument over returns no new
//! object, for records too.
//!
//! `Safe` here is `Safe` over synthetic trusted declarations and promotes
//! nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn k_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable); ensures normal resource_return_none(); };\n\
extern fn k_done(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull); ensures normal resource_return_none(); };\n\
extern fn k_adopt(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(p, nullable); ensures normal resource_return_owned(nullable); };\n\
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn k_fresh() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn k_use(p: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p); ensures normal resource_return_none(); };\n\
extern fn k_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n); ensures normal resource_return_owned(nullable); };\n\
extern fn k_derive(p: ptr<mut, u8>, c: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p); ensures normal resource_borrowed(c); ensures normal resource_return_interior(p, nullable); };\n\
extern fn s_new(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n); ensures normal resource_return_owned(nullable); };\n\
extern fn s_free(s: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(s, nullable); ensures normal resource_return_none(); };\n\
extern fn s_grow(sds: ptr<mut, ptr<mut, u8>>, f: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(sds); ensures normal resource_borrowed(f); ensures normal resource_slot_moved(sds, nonnull); ensures normal resource_return_slot_pointee(sds); };\n\
extern fn s_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s); ensures normal resource_return_owned(nullable); };\n\
extern fn k_keep(o: ptr<mut, u8>, m: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(o); ensures normal resource_borrowed(m); ensures normal resource_retained_by(m, o); ensures normal resource_return_none(); };\n\
extern fn k_adopt_fresh(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(p, nullable); ensures normal resource_return_owned(nonnull); };\n\
extern fn k_watch(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(evl); ensures normal resource_borrowed(owner); ensures normal resource_event_registered(evl, owner); ensures normal resource_return_none(); };\n\
extern fn k_wrap(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p); ensures normal resource_consumed_on_nonnull_result(p, nullable); ensures normal resource_return_owned(nullable); };\n\
extern fn k_id(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p); ensures normal resource_return_interior(p, nullable); };\n\
";

const CALLEES: &str = "\
struct s { int n; struct s *next; }; struct h { int *v; int *b; }; struct t { char *a; char *b; };\n\
void k_free(void *p); void *k_new(void); void *k_fresh(void); void k_use(const void *p);\n\
void *k_alloc(__SIZE_TYPE__ n); void *k_derive(void *p, int c); int *s_new(__SIZE_TYPE__ n);\n\
void s_free(int *s); int *s_grow(int **s, const char *f); int *s_dup(const int *s);\n\
void k_done(void *p); void *k_adopt(void *p); void k_unknown(void *o, void *m); void k_keep(void *o, void *m); void *k_id(void *m); void k_watch(void *evl, void *owner); void *k_wrap(void *p); void *k_adopt_fresh(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "scalar_pointee_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent scalar-pointee-alias test: {reason}");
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

fn outcome(unit: &str) -> (&'static str, Vec<String>) {
    let source = format!("{CALLEES}\n{unit}");
    let measured = outcome_unrecorded(&source);
    verdict_lock::record_running_case(&source, measured.0, measured.1.clone());
    measured
}

fn analyze(source: &str) -> UnrestrictedLegacyResult {
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn outcome_unrecorded(source: &str) -> (&'static str, Vec<String>) {
    let result = analyze(source);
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
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

/// Each unit is `Unknown`, with the diagnostic beside it among its own.
fn refused(cases: &[(&str, &str, &str)]) {
    for (name, unit, expected) in cases {
        let (status, keys) = outcome(unit);
        assert_eq!(status, "Unknown", "{name}: {keys:?}");
        assert!(
            keys.iter().any(|key| key == expected),
            "{name}: expected `{expected}` in {keys:?}"
        );
    }
}

fn certified(cases: &[(&str, &str)]) {
    for (name, unit) in cases {
        let (status, keys) = outcome(unit);
        assert_eq!((status, keys), ("Safe", Vec::new()), "{name}");
    }
}

#[test]
fn released_scalar_peer_dereference_is_never_safe() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "same_int_star_read",
            "int w(int *p, int *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "same_int_subscript_read",
            "int w(int *p, int *q, int i) { k_free(q); return p[i]; }",
            "unknown_alias:p/q",
        ),
        (
            "same_int_star_write",
            "void w(int *p, int *q) { k_free(q); *p = 1; }",
            "unknown_alias:p/q",
        ),
        (
            "same_int_subscript_write",
            "void w(int *p, int *q, int i) { k_free(q); p[i] = 1; }",
            "unknown_alias:p/q",
        ),
        (
            "signed_unsigned_int_c11_6_5p7",
            "int w(int *p, unsigned int *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "const_qualified_int",
            "int w(const int *p, int *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "typedef_int_alias",
            "typedef int my_int_t; int w(my_int_t *p, int *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "parameter_array_decays_to_pointer",
            "int w(int p[], int *q, int i) { k_free(q); return p[i]; }",
            "unknown_alias:p/q",
        ),
        (
            "double_star_read",
            "int w(double *p, double *q) { k_free(q); return *p > 0.0; }",
            "unknown_alias:p/q",
        ),
        (
            "enum_pointer_read",
            "enum e { E_A = 1 }; int w(enum e *p, enum e *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "char_reads_after_int_release",
            "int w(char *p, int *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "int_reads_after_char_release",
            "int w(int *p, char *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "uchar_reads_after_record_release",
            "int w(unsigned char *p, struct s *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "record_reads_after_schar_release",
            "int w(struct s *p, signed char *q) { k_free(q); return p->n; }",
            "unknown_alias:p/q",
        ),
        (
            "typedef_uchar_reads_after_int_release",
            "typedef unsigned char u8_t; int w(u8_t *p, int *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "char_reads_after_char_release",
            "int w(char *p, char *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "subscript_zero_int",
            "int w(int *p, int *q) { k_free(q); return p[0]; }",
            "unknown_alias:p/q",
        ),
        (
            "local_same_scalar",
            "int w(int *a, int *b) { int *p = a; int *q = b; k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "nonzero_subscript_not_discharged_by_inequality",
            "int w(int *p, int *q, int i) { k_free(q); if (p != q) { return p[i]; } return 0; }",
            "unknown_alias:p/q",
        ),
        (
            "int_after_signed_char_free",
            "int w(int *p, signed char *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "int_after_unsigned_char_free",
            "int w(int *p, unsigned char *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "record_after_char_free",
            "int w(struct s *p, char *q) { k_free(q); return p->n; }",
            "unknown_alias:p/q",
        ),
        (
            "record_after_unsigned_char_free",
            "int w(struct s *p, unsigned char *q) { k_free(q); return p->n; }",
            "unknown_alias:p/q",
        ),
        (
            "char_after_record_free",
            "int w(char *p, struct s *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "file_scope_scalar_pointer",
            "static int *g; int w(int *q) { k_free(q); return *g; }",
            "unknown_alias:g/q",
        ),
        (
            "loaded_scalar_pointer",
            "int w(struct h *h, int *q) { k_free(q); return *h->v; }",
            "unknown_alias:h->v/q",
        ),
    ]);
}

#[test]
fn non_aliasing_and_discharged_scalar_controls_stay_safe() {
    if !clang_available() {
        return;
    }
    certified(&[
        (
            "distinct_scalar_int_vs_double",
            "int w(int *p, double *q) { k_free(q); return *p; }",
        ),
        (
            "distinct_scalar_int_vs_short",
            "int w(int *p, short *q) { k_free(q); return *p; }",
        ),
        (
            "record_vs_non_char_scalar",
            "int w(struct s *p, int *q) { k_free(q); return p->n; }",
        ),
        (
            "non_char_scalar_vs_record",
            "int w(int *p, struct s *q) { k_free(q); return *p; }",
        ),
        (
            "guarded_distinct_star",
            "int w(int *p, int *q) { if (p != q) { k_free(q); return *p; } k_free(q); return 0; }",
        ),
        (
            "guarded_distinct_subscript",
            "int w(int *p, int *q) { if (p != q) { k_free(q); return p[0]; } k_free(q); return 0; }",
        ),
        (
            "guard_after_the_release",
            "int w(int *p, int *q) { k_free(q); if (p != q) { return *p; } return 0; }",
        ),
        (
            "guard_after_the_release_zero_subscript",
            "int w(int *p, int *q) { k_free(q); if (p != q) { return p[0]; } return 0; }",
        ),
        (
            "fresh_local_char_buffer_released_here",
            "int w(struct s *p) { char *buf = k_alloc(16); if (!buf) { return 0; } k_free(buf); return p->n; }",
        ),
        (
            "provenance_discharges_fresh_int",
            "int w(int *q) {\n  int *p = k_new();\n  if (!p) {\n    k_free(q);\n    return 0;\n  }\n  k_free(q);\n  int v = *p;\n  k_free(p);\n  return v;\n}",
        ),
        ("no_release", "int w(int *p, int *q) { return *p + *q; }"),
        (
            "local_array_is_not_aliased_pointer",
            "int w(int *q) { int a[2] = { 1, 2 }; k_free(q); return a[0]; }",
        ),
        (
            "a_cast_relates_no_more_than_the_declaration",
            "int w(double *p, int *q) { k_free((char *) q); return p[0] > 0; }",
        ),
    ]);
}

/// C11 6.7.2.2p4: the implementation chooses the type.
#[test]
fn an_enumerated_type_relates_to_the_integers_it_may_be() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "int_after_enum",
            "enum e { E_A = 1 }; int w(int *p, enum e *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "enum_after_unsigned",
            "enum e { E_A = 1 }; int w(enum e *p, unsigned int *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "two_enums",
            "enum e { E_A = 1 }; enum f { F_A = 1 }; int w(enum e *p, enum f *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
    ]);
}

#[test]
fn an_enumerated_type_is_no_floating_type_or_record() {
    if !clang_available() {
        return;
    }
    certified(&[
        (
            "double",
            "enum e { E_A = 1 }; int w(enum e *p, double *q) { k_free(q); return *p; }",
        ),
        (
            "record",
            "enum e { E_A = 1 }; int w(enum e *p, struct s *q) { k_free(q); return *p; }",
        ),
    ]);
}

#[test]
fn a_view_of_an_untyped_pointer_is_read_as_its_type() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "subscript",
            "int w(void *a, int *q) { k_free(q); return ((int *)a)[1]; }",
            "unknown_alias:a/q",
        ),
        (
            "character",
            "int w(void *a, int *q) { k_free(q); return ((char *)a)[1]; }",
            "unknown_alias:a/q",
        ),
    ]);
}

/// The view and the name it is over both say what may be read: a `char *` seen
/// as a record may still denote what another scalar pointer does.
#[test]
fn a_view_of_a_scalar_pointer_keeps_the_class_of_its_name() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "a_character_name_seen_as_a_record",
            "int w(char *a, int *q) {\n k_free(q);\n return ((struct s *)a)->n;\n}",
            "unknown_alias:a/q",
        ),
        (
            "an_int_name_seen_as_characters",
            "int w(int *a, double *q) {\n k_free(q);\n int c = *(char *)a;\n return c;\n}",
            "unknown_alias:a/q",
        ),
    ]);
}

/// `read_uncompressed_length` of librdkafka's snappy.c: a character view beside
/// other pointers releases nothing, so there is nothing to relate it to. The
/// reader of a view refused it as if no other reader related scalars.
#[test]
fn a_character_view_beside_other_pointers_is_read() {
    if !clang_available() {
        return;
    }
    certified(&[
        (
            "read_uncompressed_length",
            "typedef unsigned int u32; typedef __SIZE_TYPE__ sz; struct source { const char *ptr; sz left; }; struct d { struct source *reader; const char *ip; };\nstatic const char *peek(struct source *s, sz *len) { *len = s->left; return s->ptr; }\nint w(struct d *d, u32 *result) {\n *result = 0;\n u32 shift = 0;\n while (1) {\n  if (shift >= 32) return 0;\n  sz n;\n  const char *ip = peek(d->reader, &n);\n  if (n == 0) return 0;\n  const unsigned char c = *(const unsigned char *)(ip);\n  k_use(d->reader);\n  *result |= (u32)(c & 0x7f) << shift;\n  if (c < 128) { break; }\n  shift += 7;\n }\n return 1;\n}",
        ),
        (
            "reduced",
            "unsigned w(const char *ip, unsigned *r) {\n unsigned s = 0;\n while (s < 32) {\n  const unsigned char c = *(const unsigned char *)(ip);\n  *r |= (unsigned)(c & 0x7f) << s;\n  s += 7;\n }\n return 1;\n}",
        ),
    ]);
}

/// The **live** discharge.
#[test]
fn what_is_read_is_acquired_here_and_live() {
    if !clang_available() {
        return;
    }
    certified(&[
        (
            "a_buffer_grown_and_stored_back",
            "int w(const char *f) { int *s = s_new(64); int *tmp; if (!s) return -1; tmp = s_grow(&s, f); if (!tmp) { s_free(s); return -1; } s = tmp; s_free(s); return 0; }",
        ),
        (
            "two_fresh_names",
            "void w(void) { int *a = k_new(); int *b = k_new(); k_free(a); k_use(b); k_free(b); }",
        ),
        (
            "two_fresh_elements",
            "void w(void) { int **v = k_alloc(16); if (!v) return; v[0] = k_fresh(); v[1] = k_fresh(); k_free(v[0]); k_free(v[1]); k_free(v); }",
        ),
        (
            "the_copy_of_a_live_object",
            "void w(int **o) { int *a = k_fresh(); int *b = k_fresh(); int *c = b; k_free(a); k_use(c); k_free(b); }",
        ),
    ]);
}

#[test]
fn a_dead_or_a_callers_object_is_not_live() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "a_copy_of_the_released_object",
            "void w(void) { int *a = k_fresh(); int *b = a; k_free(a); k_use(b); }",
            "unknown_alias:b/a",
        ),
        (
            "live_or_the_callers",
            "void w(int *t, int *q, int c) { int *b = k_fresh(); int *x = b; if (c) x = t; k_free(q); k_use(x); k_free(b); }",
            "unknown_alias:x/q",
        ),
    ]);
}

#[test]
fn a_released_element_is_not_live() {
    if !clang_available() {
        return;
    }
    refused(&[(
        "an_element_of_the_caller",
        "void w(int **v, int i) { k_free(v[0]); k_use(v[1]); }",
        "unknown_alias:v[1]/v[0]",
    )]);
}

/// The **older** discharge.
#[test]
fn a_name_older_than_the_released_object_is_another_one() {
    if !clang_available() {
        return;
    }
    certified(&[
        (
            "a_formal_lent",
            "void w(int *t) { int *m = k_new(); k_free(m); k_use(t); }",
        ),
        (
            "a_formal_followed",
            "int w(int *t) { int *m = k_new(); k_free(m); return t[0]; }",
        ),
        (
            "after_a_copy_of_the_released",
            "int w(int *t) { int *m = k_new(); int *c = m; k_use(c); k_free(m); return t[0]; }",
        ),
        (
            // MAY-ALIAS-RELEASED-HERE counts `t`, bound after the acquisition.
            "a_literal_bound_after_the_acquisition",
            "int w(void) { char *m = k_new(); char *c = m; const char *t = \"a\"; k_use(c); k_free(m); return t[0]; }",
        ),
        (
            "null_or_a_literal",
            "int w(void) { const char *t = \"a\"; char *m = k_new(); k_free(m); return t[0]; }",
        ),
    ]);
}

#[test]
fn a_name_that_may_hold_the_released_object_is_not_older() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "reassigned_to_it",
            "void w(int *t, int c) { int *m = k_new(); if (c) t = m; k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "its_address_is_taken",
            "void w(int *t, int ***o) { int *m = k_new(); *o = &t; **o = m; k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "the_released_name_held_a_formal",
            "void w(int *t, int *u, int c) { int *m = k_new(); int *k = m; if (c) k = u; k_free(k); k_use(t); }",
            "unknown_alias:t/k",
        ),
        (
            "the_released_name_outlives_the_call",
            "void w(int *t) { static int *m; k_free(m); k_use(t); m = k_new(); }",
            "unknown_alias:t/m",
        ),
        (
            "the_result_may_be_what_the_call_took",
            "void w(int *t, int *u) { int *m = k_adopt(u); k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "the_released_name_is_a_file_scope_one_first",
            "int *m; void w(int *t) { k_free(m); k_use(t); { int *m = k_new(); k_free(m); } }",
            "unknown_alias:t/m",
        ),
    ]);
}

/// Card SCALAR-POINTEE-COMBINED: what a call returns may be what it took over,
/// so its result is new only when what it took was. `Safe` before the card.
#[test]
fn the_result_of_a_call_that_takes_an_argument_is_not_new() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "a_record",
            "void w(struct s *t, struct s *u) { struct s *m = k_adopt(u); k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "consumed_when_the_result_is_not_null",
            "void w(struct s *t, struct s *u) { struct s *m = k_wrap(u); k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "a_scalar_consumed_when_the_result_is_not_null",
            "void w(int *t, int *u) { int *m = k_wrap(u); k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "an_untyped_result",
            "void w(struct s *t, struct s *u) { void *m = k_adopt(u); k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "of_two_calls",
            "void w(struct s *t, struct s *u) { struct s *m = k_adopt(k_adopt(u)); k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "on_one_path",
            "void w(struct s *t, struct s *u, int c) { struct s *m; if (c) m = k_new(); else m = k_adopt(u); k_free(m); k_use(t); }",
            "unknown_alias:t/m",
        ),
        (
            "read_after_another_release",
            "int w(struct s *t, struct s *u) { struct s *m = k_adopt(u); if (!m) return 0; k_free(t); int n = m->n; k_free(m); return n; }",
            "unknown_alias:m/t",
        ),
        (
            "a_copy_of_the_new_object_it_took",
            "void w(void) { struct s *u = k_new(); struct s *x = u; struct s *m = k_adopt(u); k_free(m); k_use(x); }",
            "unknown_alias:x/m",
        ),
        (
            "in_a_callee",
            "static void take(int *u) { int *m = k_adopt(u); k_free(m); }\nint w(int *t, int *u) { take(u); return t[0]; }",
            "unknown_alias:t/take()",
        ),
        (
            "an_element_that_took_an_argument",
            "void w(int *u, int *t) {\n int **v = k_alloc(16);\n if (!v) return;\n v[0] = k_adopt_fresh(u);\n k_free(t);\n k_use(v[0]);\n k_free(v[0]);\n k_free(v);\n}",
            "unknown_alias:v[0]/t",
        ),
        (
            "in_an_element",
            "void w(int *u, int *t) {\n int **v = k_alloc(16);\n if (!v) return;\n v[0] = k_adopt(u);\n k_free(t);\n k_use(v[0]);\n k_free(v[0]);\n k_free(v);\n}",
            "unknown_alias:v[0]/t",
        ),
    ]);
}

#[test]
fn the_result_of_a_call_that_takes_a_new_object_is_new() {
    if !clang_available() {
        return;
    }
    certified(&[
        (
            "a_record",
            "void w(struct s *t) { struct s *u = k_new(); struct s *m = k_adopt(u); k_free(m); k_use(t); }",
        ),
        (
            "a_scalar",
            "void w(int *t) { int *u = k_new(); int *m = k_adopt(u); k_free(m); k_use(t); }",
        ),
    ]);
}

/// The **uncaptured** discharge.
#[test]
fn a_pointer_never_copied_has_no_other_reader() {
    if !clang_available() {
        return;
    }
    certified(&[
        (
            "a_member",
            "void w(struct h *o) { int *m = k_new(); k_free(m); k_use(o->v); }",
        ),
        (
            "a_file_scope_name",
            "int *g; void w(void) { int *m = k_new(); k_free(m); k_use(g); }",
        ),
        (
            "a_reassigned_formal",
            "void w(int *t, int *u, int c) { int *m = k_new(); if (c) t = u; k_free(m); k_use(t); }",
        ),
        (
            "lent_and_tested",
            "void w(int **s) { int *m = k_new(); if (!m) return; k_use(m); k_free(m); k_use(s[1]); }",
        ),
        (
            "returned_on_another_path",
            "int *w(struct h *o, int c) { int *m = k_new(); if (c) return m; k_free(m); k_use(o->v); return 0; }",
        ),
        (
            "a_collection_filled_from_the_callers",
            "int w(int **src, __SIZE_TYPE__ n) {\n int **v; __SIZE_TYPE__ i; __SIZE_TYPE__ j;\n v = k_alloc(n * 8);\n if (!v) return 0;\n for (i = 0; i < n; i++) {\n  v[i] = s_dup(src[i]);\n  if (!v[i]) {\n   for (j = 0; j < i; j++) k_free(v[j]);\n   k_free(v);\n   return 0;\n  }\n }\n for (i = 0; i < n; i++) k_free(v[i]);\n k_free(v);\n return 1;\n}",
        ),
    ]);
}

#[test]
fn a_pointer_copied_anywhere_may_have_another_reader() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "to_a_member",
            "void w(struct h *o) { int *m = k_new(); o->v = m; k_free(m); k_use(o->v); }",
            "unknown_alias:o->v/m",
        ),
        (
            "to_a_file_scope_name",
            "int *g; void w(void) { int *m = k_new(); g = m; k_free(m); k_use(g); }",
            "unknown_alias:g/m",
        ),
        (
            "through_a_name",
            "void w(int **s, int *a, int c) { int *m = k_new(); int *k = m; s[0] = k; k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "one_past",
            "void w(int **s, int *a, int c) { int *m = k_new(); s[0] = m + 1; k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "the_address_of_a_part",
            "void w(int **s, int *a, int c) { int *m = k_new(); s[0] = &m[1]; k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "one_arm",
            "void w(int **s, int *a, int c) { int *m = k_new(); s[0] = c ? a : m; k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "after_a_comma",
            "void w(int **s, int *a, int c) { int *m = k_new(); s[0] = (c, m); k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "as_an_integer",
            "void w(int **s, int *a, int c) { int *m = k_new(); s[0] = (int *)(__UINTPTR_TYPE__)m; k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "a_statement_expression",
            "void w(int **s, int *a, int c) { int *m = k_new(); s[0] = ({ m; }); k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "the_omitted_arm",
            "void w(int **s, int *a, int c) { int *m = k_new(); s[0] = m ?: a; k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "what_a_call_returns",
            "void w(int **s, int *a, int c) { int *m = k_new(); s[0] = k_id(m); k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "to_a_call_with_no_contract",
            "void w(int **s, int *a, int c) { int *m = k_new(); k_unknown(s, m); k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "to_a_call_that_retains_it",
            "void w(int **s, int *a, int c) { int *m = k_new(); k_keep(s, m); k_free(m); k_use(s[0]); }",
            "unknown_alias:s[0]/m",
        ),
        (
            "in_a_record",
            "void w(struct h *o) { int *m = k_new(); struct h l = { m, 0 }; *o = l; k_free(m); k_use(o->v); }",
            "unknown_alias:o->v/m",
        ),
        (
            "by_its_address",
            "void w(int ***s) { int *m = k_new(); *s = &m; k_free(m); k_use(**s); }",
            "unknown_alias:**s/m",
        ),
        (
            "an_element",
            "void w(int **s) { int **v = k_alloc(16); if (!v) return; v[0] = k_fresh(); s[0] = v[0]; k_free(v[0]); k_use(s[0]); k_free(v); }",
            "unknown_alias:s[0]/v[0]",
        ),
        (
            "its_array",
            "void w(int ***s) { int **v = k_alloc(16); if (!v) return; v[0] = k_fresh(); *s = v; k_free(v[0]); k_use(**s); k_free(v); }",
            "unknown_alias:**s/v[0]",
        ),
        (
            "two_objects_of_one_name",
            "int *m; int *g; void w(void) { k_free(m); k_use(g); { int *m = k_new(); k_free(m); } }",
            "unknown_alias:g/m",
        ),
    ]);
}

/// A pair of records has none of these discharges, and keeps the answers it had.
#[test]
fn records_have_none_of_these_discharges() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "live",
            "void w(void) { struct s *a = k_new(); struct s *b = k_new(); k_free(a); k_use(b); k_free(b); }",
            "unknown_alias:b/a",
        ),
        (
            "uncaptured",
            "struct r { struct s *v; }; void w(struct r *o) { struct s *m = k_new(); k_free(m); k_use(o->v); }",
            "unknown_alias:o->v/m",
        ),
        (
            "live_elements",
            "void w(void) { struct s **v = k_alloc(16); if (!v) return; v[0] = k_fresh(); v[1] = k_fresh(); k_free(v[0]); k_free(v[1]); k_free(v); }",
            "unknown_alias:v[1]/v[0]",
        ),
        (
            "a_live_element_beside_a_name",
            "void w(void) {\n struct s **v = k_alloc(16);\n struct s *a = k_new();\n if (!v) {\n k_free(a);\n return;\n }\n v[0] = k_fresh();\n k_free(a);\n k_use(v[0]);\n k_free(v[0]);\n k_free(v);\n}",
            "unknown_alias:v[0]/a",
        ),
    ]);
}

/// Card MAY-ALIAS-RELEASED-HERE has since given a pair of records the answer of
/// **older**: the released object was acquired after the read name was bound.
#[test]
fn a_record_older_than_the_released_one_is_another_one() {
    if !clang_available() {
        return;
    }
    certified(&[(
        "older",
        "void w(struct s *t) { struct s *m = k_new(); k_free(m); k_use(t); }",
    )]);
}

/// The premise that a record owns what its members point to
/// (`legacy_owned_members::PREMISE`).
#[test]
fn a_record_owns_what_its_members_point_to() {
    if !clang_available() {
        return;
    }
    certified(&[
        (
            "one_character_member",
            "void w(struct t *o) {\n k_free(o->a);\n k_free(o);\n}",
        ),
        (
            "two_int_members",
            "void w(struct h *o) {\n k_free(o->v);\n k_free(o->b);\n k_free(o);\n}",
        ),
        (
            "two_formals_members",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nvoid w(struct r *o) {\n k_free(o->a);\n k_free(o->b);\n k_free(o);\n }",
        ),
        (
            "each_under_its_test",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nvoid w(struct r *o) {\n if (!o) return;\n if (o->a) k_free(o->a);\n if (o->b) k_free(o->b);\n k_free(o);\n }",
        ),
        (
            "the_parent_kept",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nvoid w(struct r *o) {\n k_free(o->a);\n o->a = 0;\n o->n = 3;\n }",
        ),
        (
            "another_member_read",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n k_free(o->a);\n return o->b[0];\n }",
        ),
        (
            // A store of a number shares no member, whatever its type is called.
            "an_enumerated_member_stored_between",
            "typedef enum { E_A = 1, E_B } e_t;\nstruct m { char *a; char *b; e_t e; };\nvoid w(struct m *o) {\n k_free(o->a);\n o->e = E_B;\n k_free(o->b);\n k_free(o);\n}",
        ),
        (
            "by_a_callee",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void clear(struct r *o) {\n k_free(o->a);\n } void w(struct r *o) {\n clear(o);\n k_free(o->b);\n k_free(o);\n }",
        ),
        (
            "by_two_callees",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void clear(struct r *o) {\n k_free(o->a);\n } static void other(struct r *o) {\n k_free(o->b);\n } void w(struct r *o) {\n clear(o);\n other(o);\n k_free(o);\n }",
        ),
        (
            "by_a_callee_of_a_callee",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void clear(struct r *o) {\n k_free(o->a);\n } static void outer(struct r *o) {\n clear(o);\n } void w(struct r *o) {\n outer(o);\n k_free(o);\n }",
        ),
    ]);
}

#[test]
fn the_premise_is_of_the_members_of_one_record() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "one_member_twice",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nvoid w(struct r *o) {\n k_free(o->a);\n k_free(o->a);\n }",
            "unknown_alias:o->a/o->a",
        ),
        (
            "the_released_member_read",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n k_free(o->a);\n return o->a[0];\n }",
            "unknown_alias:o->a/o->a",
        ),
        (
            "two_formals",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(char *p, char *q) {\n k_free(q);\n return p[0];\n }",
            "unknown_alias:p/q",
        ),
        (
            "a_formal_and_a_member",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o, char *p) {\n k_free(o->a);\n return p[0];\n }",
            "unknown_alias:p/o->a",
        ),
        (
            "another_record",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o, struct r *p) {\n k_free(o->a);\n return p->n;\n }",
            "unknown_alias:p/o->a",
        ),
        (
            "a_copied_member",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n char *t = o->b;\n k_free(o->a);\n return t[0];\n }",
            "unknown_alias:t/o->a",
        ),
        (
            "two_names_of_one_union",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n k_free(o->u.x);\n return o->u.y[0];\n }",
            "unknown_alias:o->u.y/o->u.x",
        ),
        (
            "a_file_scope_record",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstruct r *g;\n int w(void) {\n k_free(g->a);\n return g->b[0];\n }",
            "unknown_alias:g->b/g->a",
        ),
        (
            "another_type_of_the_base",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstruct q {\n char *z;\n };\n int w(struct r *o) {\n k_free(((struct q *)o)->z);\n return o->b[0];\n }",
            "unknown_alias:o->b/((struct q*)o)->z",
        ),
    ]);
}

/// A record the body rearranged owns nothing the premise can name.
#[test]
fn a_store_that_shares_a_member_ends_the_premise() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "a_member_shared",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n o->a = o->b;\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "the_record_itself_stored",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n o->a = (char *)o;\n k_free(o->a);\n return o->n;\n }",
            "unknown_alias:o/o->a",
        ),
        (
            "the_read_member_shared",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n o->b = o->a;\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "the_released_pointer_stored_later",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n char *t = o->a;\n k_free(o->a);\n o->b = t;\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "through_a_pointer_to_the_member",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n char **s = &o->a;\n *s = o->b;\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "through_the_address_a_call_was_given",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n k_use(&o->a);\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "through_a_pointer_of_the_caller",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o, char **s, char *t) {\n *s = t;\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "through_another_name",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n struct r *p = o;\n p->a = o->b;\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "a_whole_record",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o, struct r *p) {\n *o = *p;\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "what_a_call_took_over",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o) {\n o->a = k_adopt(o->b);\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "the_name_bound_again",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o, struct r *p) {\n k_free(o->a);\n o = p;\n return o->n;\n }",
            "unknown_alias:o/o->a",
        ),
        (
            "the_name_written_by_address",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o, struct r *p) {\n struct r **q = &o;\n k_free(o->a);\n *q = p;\n return o->n;\n }",
            "unknown_alias:o/o->a",
        ),
        (
            "in_a_callee",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void share(struct r *o) {\n o->a = o->b;\n } int w(struct r *o) {\n share(o);\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "in_a_callee_of_a_callee",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void share(struct r *o) {\n o->a = o->b;\n } static void outer(struct r *o) {\n share(o);\n } int w(struct r *o) {\n outer(o);\n k_free(o->a);\n return o->b[0];\n }",
            "unknown_alias:o->b/o->a",
        ),
        (
            "a_variable_made_of_one_pointer",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(char *t) {\n struct r v = {\n t, t };\n k_free(v.a);\n return v.b[0];\n }",
            "unknown_alias:v.b/v.a",
        ),
        (
            "on_the_next_turn_of_a_loop",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nint w(struct r *o, int n) {\n int s = 0;\n while (n--) {\n k_free(o->a);\n s += o->n;\n o->a = (char *)o;\n } return s;\n }",
            "unknown_alias:o/o->a",
        ),
    ]);
}

#[test]
fn a_callee_that_releases_a_member_is_read_through_its_argument() {
    if !clang_available() {
        return;
    }
    refused(&[
        (
            "another_record",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void clear(struct r *o) {\n k_free(o->a);\n } int w(struct r *o, struct r *p) {\n clear(o);\n return p->n;\n }",
            "unknown_alias:p/clear()",
        ),
        (
            "a_later_formal",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void clear(struct r *x, struct r *o) {\n k_free(o->a);\n } int w(struct r *o, struct r *p) {\n clear(p, o);\n return p->b[0];\n }",
            "unknown_alias:p->b/clear()",
        ),
        (
            "the_member_released_again",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void clear(struct r *o) {\n k_free(o->a);\n } void w(struct r *o) {\n clear(o);\n k_free(o->a);\n }",
            "unknown_alias:o->a/clear()",
        ),
        (
            "one_of_two_calls",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void clear(struct r *o) {\n k_free(o->a);\n } int w(struct r *o, struct r *p) {\n clear(o);\n clear(p);\n return o->b[0];\n }",
            "unknown_alias:o->b/clear()",
        ),
        (
            "shared_before_its_release",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void bad(struct r *o) {\n o->a = o->b;\n k_free(o->a);\n } int w(struct r *o) {\n bad(o);\n return o->b[0];\n }",
            "unknown_alias:o->b/bad()",
        ),
        (
            "its_formal_bound_again",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void bad(struct r *o, struct r *p) {\n o = p;\n k_free(o->a);\n } int w(struct r *o, struct r *p) {\n bad(o, p);\n return p->b[0];\n }",
            "unknown_alias:p->b/bad()",
        ),
        (
            "its_formal_bound_again_and_the_first_record_read",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void bad(struct r *o, struct r *p) {\n o = p;\n k_free(o->a);\n } int w(struct r *o, struct r *p) {\n bad(o, p);\n return o->b[0];\n }",
            "unknown_alias:o->b/bad()",
        ),
        (
            "a_recursive_one",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic void rec(struct r *o, int n) {\n if (n) rec((struct r *)o->b, n - 1);\n k_free(o->a);\n } int w(struct r *o) {\n rec(o, 2);\n return o->b[0];\n }",
            "unknown_alias:o->b/rec()",
        ),
    ]);
}

/// `cio_chunk_open`: a callee that releases a record it made and the name it
/// filled in it releases nothing the caller has a pointer to.
#[test]
fn a_member_of_a_record_the_callee_made_is_no_object_of_the_caller() {
    if !clang_available() {
        return;
    }
    let made = "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nchar *g;\n static struct r *make(char *s) {\n struct r *o = k_new();\n if (!o) return 0;\n o->a = k_new();\n if (!o->n) {\n k_free(o->a);\n k_free(o);\n return 0;\n } return o;\n } int w(char *p) {\n struct r *o = make(p);\n int n = p[0];\n k_free(o);\n return n;\n }";
    let (_, keys) = outcome(made);
    assert!(!keys.iter().any(|key| key.ends_with("/make()")), "{keys:?}");
    for (name, unit, expected) in [
        (
            "stored_elsewhere",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nchar *g;\n static struct r *make(char *s) {\n struct r *o = k_new();\n if (!o) return 0;\n o->a = k_new();\n g = o->a;\n if (!o->n) {\n k_free(o->a);\n k_free(o);\n return 0;\n } return o;\n } int w(char *p) {\n struct r *o = make(p);\n int n = g[0];\n k_free(o);\n return n;\n }",
            "unknown_alias:g/make()",
        ),
        (
            "not_acquired_by_it",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nchar *g;\n static struct r *make(char *s) {\n struct r *o = k_new();\n if (!o) return 0;\n o->a = s;\n if (!o->n) {\n k_free(o->a);\n k_free(o);\n return 0;\n } return o;\n } int w(char *p) {\n struct r *o = make(p);\n int n = p[0];\n k_free(o);\n return n;\n }",
            "unknown_alias:p/make()",
        ),
        (
            "never_filled_by_it",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nchar *g;\n static struct r *make(char *s) {\n struct r *o = k_new();\n if (!o) return 0;\n if (!o->n) {\n k_free(o->a);\n k_free(o);\n return 0;\n } return o;\n } int w(char *p) {\n struct r *o = make(p);\n int n = p[0];\n k_free(o);\n return n;\n }",
            "unknown_alias:p/make()",
        ),
        (
            "returned_with_the_released_member",
            "struct k { char *name; int n; }; struct r { char *a; char *b; int n; struct k in; struct k *c; union { char *x; char *y; } u; };\nstatic struct r *make(void) {\n struct r *o = k_new();\n if (!o) return 0;\n o->a = k_new();\n k_free(o->a);\n return o;\n } int w(void) {\n struct r *o = make();\n if (!o) return 0;\n int n = o->a[0];\n k_free(o);\n return n;\n }",
            "unknown_alias:o->a/make()",
        ),
    ] {
        let (_, keys) = outcome(unit);
        assert!(
            keys.iter().any(|key| key == expected),
            "{name}: expected `{expected}` in {keys:?}"
        );
    }
}

/// A row lists the premise when an answer of it rests on it, and only then.
#[test]
fn a_row_lists_the_premise_it_rests_on() {
    if !clang_available() {
        return;
    }
    let listed = |unit: &str, entry: &str| {
        let source = format!("{CALLEES}\n{unit}");
        let result = analyze(&source);
        program(&result).functions[entry]
            .rule_obligations
            .premises
            .iter()
            .filter(|one| one.rule == "5f")
            .map(|one| one.name.clone())
            .collect::<Vec<_>>()
    };
    let premise = "P-OWNED-MEMBERS: a record owns what its members point to: each member, \
                   however deep, points to an object of its own, and none of them is the record";
    for (unit, expected) in [
        (
            "void w(struct t *o) {\n k_free(o->a);\n k_free(o);\n}",
            true,
        ),
        (
            "int w(struct t *o) {\n k_free(o->a);\n return o->b[0];\n}",
            true,
        ),
        // An `int` is no part of a record, and its name is older.
        (
            "void w(struct h *o) {\n k_free(o->v);\n k_free(o);\n}",
            false,
        ),
        (
            "void w(int *t) {\n int *m = k_new();\n k_free(m);\n k_use(t);\n}",
            false,
        ),
        (
            "int w(int *p, int *q) {\n k_free(q);\n return *p;\n}",
            false,
        ),
        // A caller reads the summary of a body that rests on it.
        (
            "static void drop(struct t *o) {\n k_free(o->a);\n k_free(o);\n}\n\
             void w(void) {\n struct t *m = k_new();\n if (!m) return;\n m->a = 0;\n drop(m);\n}",
            true,
        ),
        // And not one that the unit merely holds.
        (
            "void other(struct t *o) {\n k_free(o->a);\n k_free(o);\n}\n\
             void w(void) {\n int *m = k_new();\n k_free(m);\n}",
            false,
        ),
    ] {
        let found = listed(unit, "w");
        assert_eq!(
            found,
            vec![premise.to_owned(); usize::from(expected)],
            "{unit}"
        );
    }
}

#[test]
fn one_int_member_is_no_part_of_its_record() {
    if !clang_available() {
        return;
    }
    certified(&[(
        "one_int_member",
        "void w(struct h *o) {\n k_free(o->v);\n k_free(o);\n}",
    )]);
}

/// An event loop keeps what is registered with it, so another pointer may reach
/// it. The release of a registered object is `Unsafe` by the registration's own
/// rule; the pair is refused beside it.
#[test]
fn a_registered_object_has_another_reader() {
    if !clang_available() {
        return;
    }
    let (_, keys) = outcome(
        "void w(int **s, int *a, int c) { int *m = k_new(); k_watch(s, m); k_free(m); k_use(s[0]); }",
    );
    assert!(
        keys.contains(&"unknown_alias:s[0]/m".to_owned()),
        "{keys:?}"
    );
}

/// An array of this body whose elements it releases: what is read through the
/// array may be the released element.
#[test]
fn an_element_of_this_body_released_and_read_is_refused() {
    if !clang_available() {
        return;
    }
    for (unit, status) in [
        (
            "void w(void) { int **v = k_alloc(16); if (!v) return; v[0] = k_fresh(); k_free(v[0]); k_free(v[0]); k_free(v); }",
            "Unsafe",
        ),
        (
            "void w(void) {\n int **v = k_alloc(16);\n if (!v) return;\n v[0] = k_fresh();\n k_free(v[0]);\n k_use(v[0]);\n k_free(v);\n}",
            "Unknown",
        ),
    ] {
        let (measured, keys) = outcome(unit);
        assert_eq!(measured, status, "{unit}: {keys:?}");
        assert!(
            keys.contains(&"unknown_alias:v[0]/v[0]".to_owned()),
            "{unit}: {keys:?}"
        );
    }
}

#[test]
fn an_address_taken_before_the_acquisition_is_older() {
    if !clang_available() {
        return;
    }
    for (unit, expected) in [
        (
            "int w(void) { int x = 1; int *t = &x; int *m = k_new(); int *c = m; k_use(c); k_free(m); return t[0]; }",
            false,
        ),
        (
            // Card MAY-ALIAS-RELEASED-HERE: `t` was bound before `m` was acquired.
            "int w(struct h *o) { int *t = &o->v[1]; int *m = k_new(); int *c = m; k_use(c); k_free(m); return t[0]; }",
            false,
        ),
    ] {
        let (_, keys) = outcome(unit);
        let kept = keys.iter().any(|key| key == "unknown_alias:t/m");
        assert_eq!(kept, expected, "{unit}: {keys:?}");
    }
}

/// `k_regfree(&re)` releases a variable of the body, and no pointer to it is kept.
#[test]
fn a_variable_released_in_place_has_no_other_reader() {
    if !clang_available() {
        return;
    }
    let kept = |unit: &str| {
        let (_, keys) = outcome(unit);
        keys.iter().any(|key| key == "unknown_alias:p/&x")
    };
    for (name, unit, expected) in [
        (
            "lent",
            "int w(const char *p) { struct h x; k_done(&x); return p[0]; }",
            false,
        ),
        (
            "its_address_is_copied",
            "int w(const char *p, int c) { struct h x; if (c) p = (char *)&x; k_done(&x); return p[0]; }",
            true,
        ),
        (
            "the_address_of_a_member_is_copied",
            "int w(const char *p, int c) { struct h x; if (c) p = (char *)&x.b; k_done(&x); return p[0]; }",
            true,
        ),
        (
            "what_it_holds_is_copied",
            "int w(const char *p, int c) { struct h x; if (c) p = (char *)x.v; k_done(&x); return p[0]; }",
            true,
        ),
    ] {
        assert_eq!(kept(unit), expected, "{name}: {unit}");
    }
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("scalar_pointee_alias.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "scalar_pointee_alias",
        "w",
        "scalar_pointee_alias",
        &contracts_sha,
        &[
            (
                "released_scalar_peer_dereference_is_never_safe",
                released_scalar_peer_dereference_is_never_safe as fn(),
            ),
            (
                "non_aliasing_and_discharged_scalar_controls_stay_safe",
                non_aliasing_and_discharged_scalar_controls_stay_safe as fn(),
            ),
            (
                "an_enumerated_type_relates_to_the_integers_it_may_be",
                an_enumerated_type_relates_to_the_integers_it_may_be as fn(),
            ),
            (
                "an_enumerated_type_is_no_floating_type_or_record",
                an_enumerated_type_is_no_floating_type_or_record as fn(),
            ),
            (
                "a_view_of_an_untyped_pointer_is_read_as_its_type",
                a_view_of_an_untyped_pointer_is_read_as_its_type as fn(),
            ),
            (
                "a_registered_object_has_another_reader",
                a_registered_object_has_another_reader as fn(),
            ),
            (
                "what_is_read_is_acquired_here_and_live",
                what_is_read_is_acquired_here_and_live as fn(),
            ),
            (
                "a_dead_or_a_callers_object_is_not_live",
                a_dead_or_a_callers_object_is_not_live as fn(),
            ),
            (
                "a_released_element_is_not_live",
                a_released_element_is_not_live as fn(),
            ),
            (
                "a_name_older_than_the_released_object_is_another_one",
                a_name_older_than_the_released_object_is_another_one as fn(),
            ),
            (
                "a_name_that_may_hold_the_released_object_is_not_older",
                a_name_that_may_hold_the_released_object_is_not_older as fn(),
            ),
            (
                "a_pointer_never_copied_has_no_other_reader",
                a_pointer_never_copied_has_no_other_reader as fn(),
            ),
            (
                "a_pointer_copied_anywhere_may_have_another_reader",
                a_pointer_copied_anywhere_may_have_another_reader as fn(),
            ),
            (
                "records_have_none_of_these_discharges",
                records_have_none_of_these_discharges as fn(),
            ),
            (
                "a_record_owns_what_its_members_point_to",
                a_record_owns_what_its_members_point_to as fn(),
            ),
            (
                "an_element_of_this_body_released_and_read_is_refused",
                an_element_of_this_body_released_and_read_is_refused as fn(),
            ),
            (
                "an_address_taken_before_the_acquisition_is_older",
                an_address_taken_before_the_acquisition_is_older as fn(),
            ),
            (
                "a_variable_released_in_place_has_no_other_reader",
                a_variable_released_in_place_has_no_other_reader as fn(),
            ),
            (
                "one_int_member_is_no_part_of_its_record",
                one_int_member_is_no_part_of_its_record as fn(),
            ),
            (
                "the_result_of_a_call_that_takes_an_argument_is_not_new",
                the_result_of_a_call_that_takes_an_argument_is_not_new as fn(),
            ),
            (
                "the_result_of_a_call_that_takes_a_new_object_is_new",
                the_result_of_a_call_that_takes_a_new_object_is_new as fn(),
            ),
            (
                "a_record_older_than_the_released_one_is_another_one",
                a_record_older_than_the_released_one_is_another_one as fn(),
            ),
            (
                "the_premise_is_of_the_members_of_one_record",
                the_premise_is_of_the_members_of_one_record as fn(),
            ),
            (
                "a_store_that_shares_a_member_ends_the_premise",
                a_store_that_shares_a_member_ends_the_premise as fn(),
            ),
            (
                "a_callee_that_releases_a_member_is_read_through_its_argument",
                a_callee_that_releases_a_member_is_read_through_its_argument as fn(),
            ),
            (
                "a_member_of_a_record_the_callee_made_is_no_object_of_the_caller",
                a_member_of_a_record_the_callee_made_is_no_object_of_the_caller as fn(),
            ),
            (
                "a_view_of_a_scalar_pointer_keeps_the_class_of_its_name",
                a_view_of_a_scalar_pointer_keeps_the_class_of_its_name as fn(),
            ),
            (
                "a_character_view_beside_other_pointers_is_read",
                a_character_view_beside_other_pointers_is_read as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/scalar_pointee_alias.verdicts.lock"));
}
