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

//! Card **FORMAL-MUTATION-MEMBER-WRITE-REDECLARED-NAME** (gateway rule 41
//! amended): a parenthesised member write `((r)->f = v);` of a local declared
//! in pairwise disjoint sibling blocks is read as `(r)->f = v;`, while
//! shadowing a formal parameter, shadowing an enclosing local, or mutating the
//! name itself keeps the formal-mutation refusal.
//!
//! All synthetic C types use Windows-LLP64-safe spellings (`__SIZE_TYPE__`,
//! `typedef unsigned int` for enumerations, `int`).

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
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` for `usize`, `typedef unsigned int` for enum.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; typedef unsigned int x_prio; \
enum { X_LOW, X_FLASH = 7 }; \
struct x_rec { x_prio prio; int count; struct x_rec *next; }; \
struct x_rec *x_record(void); void x_record_free(struct x_rec *r);\n\
#define X_SET_PRIO(o, v) ((o)->prio = v)\n\
#define X_SET(o, f, v) ((o)->f = (v))\n\
#define X_NAME(o, v) ((o) = v)";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "formal_mutation_redeclared_name.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent redeclared-name test: {reason}");
            false
        }
    }
}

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
    let summary: &LegacyProgramSummary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    };
    let mut keys = summary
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
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

fn expect(label: &str, body: &str, status: &str, vector: &[&str]) {
    if !clang_available() {
        return;
    }
    let (measured, keys) = outcome(body);
    assert_eq!(
        (
            measured,
            keys.iter().map(String::as_str).collect::<Vec<_>>()
        ),
        (status, vector.to_vec()),
        "{label}\n{body}"
    );
}

const MUTATE: &str = "unsupported:unmodeled expression may mutate a formal resource identity";
const SHADOW: &str = "unsupported:local declaration may shadow a formal resource identity";

#[test]
fn sibling_block_locals_admit_parenthesised_member_write() {
    expect(
        "if/else sibling blocks declaring the same local",
        "int w(int k) { \
             if (k) { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_FLASH); \
                 x_record_free(r); \
             } else { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_LOW); \
                 x_record_free(r); \
             } \
             return 0; \
         }",
        "Safe",
        &[],
    );
    expect(
        "sequential sibling blocks declaring the same local",
        "int w(void) { \
             { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_FLASH); \
                 x_record_free(r); \
             } \
             { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_LOW); \
                 x_record_free(r); \
             } \
             return 0; \
         }",
        "Safe",
        &[],
    );
    expect(
        "switch case sibling blocks declaring the same local",
        "int w(int k) { \
             switch (k) { \
             case 0: { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_FLASH); \
                 x_record_free(r); \
                 break; \
             } \
             case 1: { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_LOW); \
                 x_record_free(r); \
                 break; \
             } \
             default: break; \
             } \
             return 0; \
         }",
        "Safe",
        &[],
    );
}

#[test]
fn sibling_block_locals_still_report_flow_defects() {
    expect(
        "use after release in one sibling block matches unparenthesised refusal",
        "int w(int k) { \
             if (k) { \
                 struct x_rec *r = x_record(); \
                 x_record_free(r); \
                 X_SET_PRIO(r, X_FLASH); \
             } else { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_LOW); \
                 x_record_free(r); \
             } \
             return 0; \
         }",
        "Unknown",
        &["unsupported:indirect memory access is outside the resource projection"],
    );
    expect(
        "leak in one sibling block",
        "int w(int k) { \
             if (k) { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_FLASH); \
             } else { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_LOW); \
                 x_record_free(r); \
             } \
             return 0; \
         }",
        "Unsafe",
        &["Leak"],
    );
}

#[test]
fn sibling_block_local_name_mutation_and_pointer_member_stay_refused() {
    expect(
        "mutating the local name itself in a sibling block",
        "int w(int k, struct x_rec *q) { \
             if (k) { \
                 struct x_rec *r = x_record(); \
                 X_NAME(r, q); \
                 x_record_free(r); \
             } else { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_LOW); \
                 x_record_free(r); \
             } \
             return 0; \
         }",
        "Unknown",
        &["unknown_alias:r", MUTATE],
    );
    expect(
        "writing a pointer member in a sibling block",
        "int w(int k, struct x_rec *q) { \
             if (k) { \
                 struct x_rec *r = x_record(); \
                 X_SET(r, next, q); \
                 x_record_free(r); \
             } else { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_LOW); \
                 x_record_free(r); \
             } \
             return 0; \
         }",
        "Unknown",
        &[MUTATE],
    );
}

#[test]
fn formal_shadowing_and_nested_local_shadowing_stay_refused() {
    expect(
        "formal shadowed in two sibling blocks",
        "int w(struct x_rec *p, int k) { \
             if (k) { \
                 struct x_rec *p = x_record(); \
                 X_SET_PRIO(p, X_FLASH); \
                 x_record_free(p); \
             } else { \
                 struct x_rec *p = x_record(); \
                 X_SET_PRIO(p, X_LOW); \
                 x_record_free(p); \
             } \
             x_record_free(p); \
             return 0; \
         }",
        "Unknown",
        &[
            "unknown_alias:p",
            SHADOW,
            "unsupported:local declaration may shadow a formal resource identity: `p` is not one declaration",
            MUTATE,
        ],
    );
    expect(
        "outer local shadowed by inner nested block",
        "int w(void) { \
             struct x_rec *r = x_record(); \
             { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_FLASH); \
                 x_record_free(r); \
             } \
             x_record_free(r); \
             return 0; \
         }",
        "Unsafe",
        &["DoubleRelease", "Leak", MUTATE],
    );
    expect(
        "for-init local shadowed by loop body block",
        "int w(int k) { \
             for (struct x_rec *r = x_record(); k < 1; k++) { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_FLASH); \
                 x_record_free(r); \
             } \
             return 0; \
         }",
        // Deliberate pin update, card W45-FOR-CLAUSE-ORIGINAL-SPELLING:
        // `struct x_rec *r = x_record()` in the `for` init is now classified
        // from its original spelling, so the acquisition is modeled and its
        // leak is reported alongside the formal-mutation refusal.
        "Unsafe",
        &["Leak", MUTATE],
    );
    expect(
        "sibling block static local keeps refusal",
        "int w(int k) { \
             if (k) { \
                 static struct x_rec *r = 0; \
                 X_SET_PRIO(r, X_FLASH); \
             } else { \
                 struct x_rec *r = x_record(); \
                 X_SET_PRIO(r, X_LOW); \
                 x_record_free(r); \
             } \
             return 0; \
         }",
        "Unknown",
        &[
            "unknown_alias:r",
            "unsupported:publication of a tracked resource into the static-storage object `r` is outside the resource projection",
            MUTATE,
        ],
    );
}

/// Every case above, replayed and pinned by `locks/formal_mutation_redeclared_name.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "formal_mutation_redeclared_name",
        "w",
        "formal_mutation_redeclared_name",
        &verdict_lock::canonical_contracts_sha256(&[(
            "formal_mutation_redeclared_name.qv",
            CONTRACTS,
        )]),
        &[
            (
                "sibling_block_locals_admit_parenthesised_member_write",
                sibling_block_locals_admit_parenthesised_member_write as fn(),
            ),
            (
                "sibling_block_locals_still_report_flow_defects",
                sibling_block_locals_still_report_flow_defects as fn(),
            ),
            (
                "sibling_block_local_name_mutation_and_pointer_member_stay_refused",
                sibling_block_local_name_mutation_and_pointer_member_stay_refused as fn(),
            ),
            (
                "formal_shadowing_and_nested_local_shadowing_stay_refused",
                formal_shadowing_and_nested_local_shadowing_stay_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/formal_mutation_redeclared_name.verdicts.lock"
    ));
}
