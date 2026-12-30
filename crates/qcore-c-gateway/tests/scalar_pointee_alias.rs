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

//! Card **MAY-ALIAS-SCALAR-POINTEE** (gateway rule 5f amended): `*p` and
//! `p[i]` after a release of a same-typed scalar pointer `q` (or a C11 6.5p7
//! character pointer `char *` / `signed char *` / `unsigned char *`) must fail
//! closed (`Unknown`), while disjoint non-character types (e.g. `int *` vs
//! `double *` or `struct s *`) remain `Safe`.
//!
//! `Safe` here is `Safe` over synthetic trusted declarations and promotes
//! nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn k_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn k_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };";

// Windows-safe (`__SIZE_TYPE__` for `usize` per docs/development/windows-types.md).
const CALLEES: &str = "void k_free(void *p); void k_look(void *p); void *k_new(void); \
    void *k_alloc(__SIZE_TYPE__ n);";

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

#[test]
fn same_typed_scalar_pointees_refuse_dereference_and_subscript() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "deref_int",
            "int w(int *p, int *q) { k_free(q); return *p; }",
        ),
        (
            "subscript_int",
            "int w(int *p, int *q, int i) { k_free(q); return p[i]; }",
        ),
        (
            "subscript_zero_int",
            "int w(int *p, int *q) { k_free(q); return p[0]; }",
        ),
        (
            "store_deref_int",
            "int w(int *p, int *q) { k_free(q); *p = 1; return 0; }",
        ),
        (
            "store_subscript_int",
            "int w(int *p, int *q, int i) { k_free(q); p[i] = 1; return 0; }",
        ),
        (
            "signed_unsigned_int",
            "int w(int *p, unsigned int *q) { k_free(q); return *p; }",
        ),
        (
            "const_qualified_int",
            "int w(const int *p, int *q) { k_free(q); return *p; }",
        ),
        (
            "typedef_int",
            "typedef int i32_t; int w(i32_t *p, int *q) { k_free(q); return *p; }",
        ),
        (
            "double_deref",
            "double w(double *p, double *q) { k_free(q); return *p; }",
        ),
        (
            "local_same_scalar",
            "int w(int *a, int *b) { int *p = a; int *q = b; k_free(q); return *p; }",
        ),
        (
            "nonzero_subscript_not_discharged_by_inequality",
            "int w(int *p, int *q, int i) { k_free(q); if (p != q) { return p[i]; } return 0; }",
        ),
    ];
    for (name, unit) in cases {
        let (status, keys) = outcome(unit);
        assert_eq!(status, "Unknown", "{name}: expected Unknown, got {keys:?}");
        assert!(
            keys.iter().any(|k| k.starts_with("unknown_alias:")),
            "{name}: expected unknown_alias diagnostic, got {keys:?}"
        );
    }
}

#[test]
fn character_pointers_may_alias_any_object_type() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "int_after_char_free",
            "int w(int *p, char *q) { k_free(q); return *p; }",
        ),
        (
            "int_after_signed_char_free",
            "int w(int *p, signed char *q) { k_free(q); return *p; }",
        ),
        (
            "int_after_unsigned_char_free",
            "int w(int *p, unsigned char *q) { k_free(q); return *p; }",
        ),
        (
            "char_after_int_free",
            "int w(char *p, int *q) { k_free(q); return *p; }",
        ),
        (
            "char_after_char_free",
            "int w(char *p, char *q) { k_free(q); return *p; }",
        ),
        (
            "record_after_char_free",
            "struct s { int n; }; int w(struct s *p, char *q) { k_free(q); return p->n; }",
        ),
        (
            "record_after_unsigned_char_free",
            "struct s { int n; }; int w(struct s *p, unsigned char *q) { k_free(q); return p->n; }",
        ),
        (
            "char_after_record_free",
            "struct s { int n; }; int w(char *p, struct s *q) { k_free(q); return *p; }",
        ),
        (
            "typedef_u8_after_int_free",
            "typedef unsigned char u8_t; int w(u8_t *p, int *q) { k_free(q); return *p; }",
        ),
    ];
    for (name, unit) in cases {
        let (status, keys) = outcome(unit);
        assert_eq!(status, "Unknown", "{name}: expected Unknown, got {keys:?}");
        assert!(
            keys.iter().any(|k| k.starts_with("unknown_alias:")),
            "{name}: expected unknown_alias diagnostic, got {keys:?}"
        );
    }
}

#[test]
fn disjoint_non_character_types_and_discharges_stay_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "int_vs_double",
            "int w(int *p, double *q) { k_free(q); return *p; }",
        ),
        (
            "int_vs_short",
            "int w(int *p, short *q) { k_free(q); return *p; }",
        ),
        (
            "int_vs_record",
            "struct s { int n; }; int w(int *p, struct s *q) { k_free(q); return *p; }",
        ),
        (
            "record_vs_int",
            "struct s { int n; }; int w(struct s *p, int *q) { k_free(q); return p->n; }",
        ),
        (
            "guard_discharges_deref",
            "int w(int *p, int *q) { k_free(q); if (p != q) { return *p; } return 0; }",
        ),
        (
            "guard_discharges_zero_subscript",
            "int w(int *p, int *q) { k_free(q); if (p != q) { return p[0]; } return 0; }",
        ),
        (
            "fresh_local_char_buffer_released_here",
            "struct s { int n; }; int w(struct s *p) { char *buf = k_alloc(16); if (!buf) { return 0; } k_free(buf); return p->n; }",
        ),
        (
            "provenance_discharges_fresh_int",
            "int w(int *q) {\n  int *p = k_new();\n  if (!p) {\n    k_free(q);\n    return 0;\n  }\n  k_free(q);\n  int v = *p;\n  k_free(p);\n  return v;\n}",
        ),
    ];
    for (name, unit) in cases {
        let (status, keys) = outcome(unit);
        assert_eq!(status, "Safe", "{name}: expected Safe, got {keys:?}");
    }
}
