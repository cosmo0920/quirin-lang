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

//! Card FQ-22 (follow-up K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC, gateway rule
//! 68a): a formal declared through an agreeing pointer typedef to a scalar is
//! read as its `SPEC *` spelling
//! (`docs/reports/fq-22-k4-typedef-pointer-formal-arithmetic/`).
//!
//! Each typedef'd case has its spelled twin; the bodies are reductions of
//! `metric_escape` (cmetrics `cmt_encode_prometheus.c:80`, Fluent Bit
//! `046accf6`) taken from the K4-FORMAL-CUSTODY-ALIASES probe, with synthetic
//! contracts mirroring the cfl_sds ones. They are not claims about any
//! upstream body.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_len(s: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_cat(b: ptr<mut, ptr<mut, u8>>, s: ptr<const, u8>, n: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(b);\n\
           ensures normal resource_borrowed(s); ensures normal resource_borrowed(n);\n\
           ensures normal resource_slot_moved(b, nullable);\n\
           ensures normal resource_return_none(); };\n";

// `__SIZE_TYPE__` keeps the `usize` contract position readable on both LP64
// Linux and LLP64 Windows (docs/development/windows-types.md).
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; \
void x_free(void *p); x_size x_len(const char *s); void x_cat(char **b, const char *s, int n); \
typedef char *x_sds_t; typedef unsigned char x_u8; typedef x_u8 *x_bytes_t;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "pointer_typedef_formal.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent pointer-typedef formal test: {reason}");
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

/// The status of `w` and its sorted, de-duplicated diagnostic keys.
fn outcome(body: &str) -> (&'static str, Vec<String>) {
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

/// `metric_escape`'s shape with the formal spelled `T`.
fn escape(formal: &str) -> String {
    format!(
        "void w(char **buf, {formal} description, _Bool q) {{ int i; x_size len; \
         len = x_len(description); \
         for (i = 0; i < len; i++) {{ switch (description[i]) {{ \
           case '\\\\': x_cat(buf, \"\\\\\\\\\", 2); break; \
           case '\"': if (q) {{ x_cat(buf, \"x\", 2); break; }} \
           default: x_cat(buf, description + i, 1); break; }} }} }}"
    )
}

/// The reduced shape (probe row B2): a subscript in a loop and an arithmetic
/// actual.
fn reduced(formal: &str) -> String {
    format!(
        "void w(char **buf, {formal} d) {{ int i; x_size len; len = x_len(d); \
         for (i = 0; i < len; i++) {{ switch (d[i]) {{ \
           default: x_cat(buf, d + i, 1); break; }} }} }}"
    )
}

const RELEASED_REFUSAL: [&str; 2] = [
    "unknown_alias:d",
    "unsupported:call has an unmodeled formal address or borrowed expression",
];

/// Every case: (id, body, expected status, expected diagnostic keys).
fn cases() -> Vec<(&'static str, String, &'static str, Vec<&'static str>)> {
    vec![
        // Positive controls: the typedef'd formal decides as its spelling.
        (
            "t01_escape_typedef_formal",
            escape("x_sds_t"),
            "Safe",
            vec![],
        ),
        (
            "s01_escape_spelled_formal",
            escape("char *"),
            "Safe",
            vec![],
        ),
        (
            "t02_reduced_typedef_formal",
            reduced("x_sds_t"),
            "Safe",
            vec![],
        ),
        (
            "s02_reduced_spelled_formal",
            reduced("char *"),
            "Safe",
            vec![],
        ),
        (
            "t03_reduced_typedef_scalar_pointee",
            reduced("x_bytes_t")
                .replace("x_len(d)", "x_len((const char *) d)")
                .replace(
                    "x_cat(buf, d + i, 1)",
                    "x_cat(buf, (const char *) (d + i), 1)",
                ),
            "Safe",
            vec![],
        ),
        (
            "s03_reduced_spelled_scalar_pointee",
            reduced("x_u8 *")
                .replace("x_len(d)", "x_len((const char *) d)")
                .replace(
                    "x_cat(buf, d + i, 1)",
                    "x_cat(buf, (const char *) (d + i), 1)",
                ),
            "Safe",
            vec![],
        ),
        // A formal handed by arithmetic and then released keeps the same
        // refusal under both spellings (no reading of this rule admits it).
        (
            "t04_released_typedef_formal",
            "void w(x_sds_t d) { if (d[0] == 'a') x_len(d + 1); x_free(d); }".to_owned(),
            "Unknown",
            RELEASED_REFUSAL.to_vec(),
        ),
        (
            "s04_released_spelled_formal",
            "void w(char *d) { if (d[0] == 'a') x_len(d + 1); x_free(d); }".to_owned(),
            "Unknown",
            RELEASED_REFUSAL.to_vec(),
        ),
        // Negative controls: a qualified formal is not read under this rule and
        // keeps the earlier answer; a block-scope local initialized from a
        // formal now resolves its own pointer-typedef element type under
        // K4-TYPEDEF-POINTER-LOCAL-ELEMENT while still refusing the unmodeled
        // alias of `f`.
        (
            "n01_qualified_typedef_formal",
            reduced("const x_sds_t"),
            "Unknown",
            vec!["unknown_alias:d"],
        ),
        (
            "n02_typedef_local_copy_of_formal",
            "void w(char **buf, char *f) { x_sds_t d = f; int i; x_size len; len = x_len(d); \
             for (i = 0; i < len; i++) { switch (d[i]) { \
               default: x_cat(buf, d + i, 1); break; } } }"
                .to_owned(),
            "Unknown",
            vec!["unknown_alias:f"],
        ),
    ]
}

#[test]
fn a_pointer_typedef_formal_decides_as_its_spelling() {
    if !clang_available() {
        return;
    }
    let mut differ = Vec::new();
    for (id, body, status, vector) in cases() {
        let (measured, keys) = outcome(&body);
        let keys = keys.iter().map(String::as_str).collect::<Vec<_>>();
        if (measured, keys.clone()) != (status, vector.clone()) {
            differ.push(format!(
                "{id}: {body}\n  measured {measured} {keys:?}, expected {status} {vector:?}"
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{} rows differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("pointer_typedef_formal.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("pointer_typedef_formal");
    for (id, body, _, _) in cases() {
        let full_source = format!("{DECLARATIONS}\n{body}");
        let (verdict, diagnostics) = outcome(&body);
        session.record(
            id,
            "w",
            "pointer_typedef_formal",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), 10);
    session.verify_or_emit(include_str!("locks/pointer_typedef_formal.verdicts.lock"));
}
