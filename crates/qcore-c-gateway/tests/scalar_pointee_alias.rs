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

//! Card **MAY-ALIAS-SCALAR-POINTEE** (gateway rule 5f amended): `*p` and `p[i]`
//! after a release of a same-typed scalar pointer (or a character pointer under
//! C11 6.5p7) are never certified `Safe`.
//!
//! At the base `int w(int *p, int *q) { k_free(q); return *p; }` and `p[i]`
//! answered `Safe` because the may-alias obligation was kept per record class
//! only. Scalar pointees now carry their own classes (with signed/unsigned
//! corresponding integer types sharing one class and character types aliasing
//! any classed object per C11 6.5p7).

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
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };";

const CALLEES: &str = "void k_free(void *p); void *k_new(void);";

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
fn released_scalar_peer_dereference_is_never_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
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
            "struct s { int n; }; int w(unsigned char *p, struct s *q) { k_free(q); return *p; }",
            "unknown_alias:p/q",
        ),
        (
            "record_reads_after_schar_release",
            "struct s { int n; }; int w(struct s *p, signed char *q) { k_free(q); return p->n; }",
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
            "file_scope_scalar_pointer",
            "static int *g; int w(int *q) { k_free(q); return *g; }",
            "unknown_alias:g/q",
        ),
        (
            "loaded_scalar_pointer",
            "struct h { int *v; }; int w(struct h *h, int *q) { k_free(q); return *h->v; }",
            "unknown_alias:h->v/q",
        ),
    ];

    for (name, unit, expected_diag) in cases {
        let (status, keys) = outcome(unit);
        assert_eq!(
            status, "Unknown",
            "{name}: expected Unknown, got {status} ({keys:?})"
        );
        assert!(
            keys.iter().any(|k| k == expected_diag),
            "{name}: expected `{expected_diag}` in {keys:?}"
        );
    }
}

#[test]
fn non_aliasing_and_discharged_scalar_controls_stay_safe() {
    if !clang_available() {
        return;
    }
    let controls = [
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
            "struct s { int n; }; int w(struct s *p, int *q) { k_free(q); return p->n; }",
        ),
        (
            "non_char_scalar_vs_record",
            "struct s { int n; }; int w(int *p, struct s *q) { k_free(q); return *p; }",
        ),
        (
            "guarded_distinct_star",
            "int w(int *p, int *q) { if (p != q) { k_free(q); return *p; } k_free(q); return 0; }",
        ),
        (
            "guarded_distinct_subscript",
            "int w(int *p, int *q) { if (p != q) { k_free(q); return p[0]; } k_free(q); return 0; }",
        ),
        ("no_release", "int w(int *p, int *q) { return *p + *q; }"),
        (
            "local_array_is_not_aliased_pointer",
            "int w(int *q) { int a[2] = { 1, 2 }; k_free(q); return a[0]; }",
        ),
    ];

    for (name, unit) in controls {
        let (status, keys) = outcome(unit);
        assert_eq!(
            status, "Safe",
            "{name}: expected Safe, got {status} ({keys:?})"
        );
    }
}
