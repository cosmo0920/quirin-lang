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

//! Card `OUT-SLOT-SCALAR-CALL-VALUE` — fail-closed boundary for scalar stores
//! through call-valued pointers or macro-local pointers whose value is a call
//! alongside a bound out-slot.
//!
//! Negative fail-closed controls:
//! * `*get_ptr() = 1;` alongside `*out = q_alloc(4);` stays non-`Safe`.
//! * `int *p = get_ptr(); *p = 1;` alongside `*out = q_alloc(4);` stays
//!   non-`Safe`.
//! * Macro-local pointer store whose RHS is a call (`int *_vp = dstptr; *_vp =
//!   swap_val(v);`), standalone or alongside `*out = q_alloc(4);`, stays
//!   non-`Safe`.
//! * Macro-local pointer `VarDecl` plain scalar store alongside `*out =
//!   q_alloc(4);` stays non-`Safe` (rule 11r(7) keys only `ParmVarDecl`
//!   formals).
//! * Character scalar store through a formal alongside `*out = q_alloc(4);`
//!   stays non-`Safe` (C11 6.5p7 permits character aliasing).
//!
//! Positive controls:
//! * Plain direct wide-scalar store into a formal `int *flag` alongside `*out
//!   = q_alloc(4);` (and its return-code-checking caller) certifies `Safe`.
//! * Standalone plain scalar store into a formal `int *flag` certifies `Safe`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
char *q_alloc(__SIZE_TYPE__ n);\n\
void q_free(void *p);\n\
int *get_ptr(void);\n\
int swap_val(int v);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "out_slot_scalar_call_value.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent out-slot scalar call-value test: {reason}");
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

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    result
}

fn assert_unknown(label: &str, body: &str, func: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: expected non-Safe overall verdict, got Safe\n{body}"
    );
    let summary = program(&result);
    let function = summary
        .functions
        .get(func)
        .unwrap_or_else(|| panic!("{label}: missing function `{func}`\n{body}"));
    assert_eq!(
        function.status,
        AnalysisStatus::Unknown,
        "{label}: expected Unknown for `{func}`, got {:?} with diagnostics {:?}\n{body}",
        function.status,
        function.diagnostics
    );
    assert!(
        function
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Unsupported { .. })),
        "{label}: expected an Unsupported fail-closed diagnostic for `{func}`, got {:?}\n{body}",
        function.diagnostics
    );
}

fn assert_safe(label: &str, body: &str, funcs: &[&str]) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: expected Safe overall verdict, got {result:?}\n{body}"
    );
    let summary = program(&result);
    for func in funcs {
        let function = summary
            .functions
            .get(*func)
            .unwrap_or_else(|| panic!("{label}: missing function `{func}`\n{body}"));
        assert_eq!(
            function.status,
            AnalysisStatus::Safe,
            "{label}: expected Safe for `{func}`, got {:?} with diagnostics {:?}\n{body}",
            function.status,
            function.diagnostics
        );
        assert!(
            function.diagnostics.is_empty(),
            "{label}: expected zero diagnostics for `{func}`, got {:?}\n{body}",
            function.diagnostics
        );
    }
}

// -- Negative fail-closed controls --------------------------------------------

#[test]
fn direct_call_valued_pointer_store_alongside_out_slot_stays_unknown() {
    assert_unknown(
        "`*get_ptr() = 1` alongside `*out = q_alloc(4)` must stay Unknown",
        "int w(char **out) {\n\
             char *p = q_alloc(4);\n\
             if (!p) return -1;\n\
             *out = p;\n\
             *get_ptr() = 1;\n\
             return 0;\n\
         }",
        "w",
    );
}

#[test]
fn local_call_valued_pointer_store_alongside_out_slot_stays_unknown() {
    assert_unknown(
        "`int *q = get_ptr(); *q = 1;` alongside `*out = q_alloc(4)` must stay Unknown",
        "int w(char **out) {\n\
             char *p = q_alloc(4);\n\
             if (!p) return -1;\n\
             *out = p;\n\
             int *q = get_ptr();\n\
             *q = 1;\n\
             return 0;\n\
         }",
        "w",
    );
}

#[test]
fn macro_local_pointer_store_with_call_value_stays_unknown() {
    assert_unknown(
        "standalone macro-local scalar store whose RHS is a call must stay Unknown",
        "void w(int *dstptr, int v) {\n\
             int *_vp = dstptr;\n\
             *_vp = swap_val(v);\n\
         }",
        "w",
    );
    assert_unknown(
        "macro-local scalar store whose RHS is a call alongside `*out = q_alloc(4)` must stay Unknown",
        "int w(char **out, int *dstptr, int v) {\n\
             char *p = q_alloc(4);\n\
             if (!p) return -1;\n\
             *out = p;\n\
             int *_vp = dstptr;\n\
             *_vp = swap_val(v);\n\
             return 0;\n\
         }",
        "w",
    );
}

#[test]
fn macro_local_plain_scalar_store_alongside_out_slot_stays_unknown() {
    assert_unknown(
        "macro-local `VarDecl` pointer alias store alongside `*out = q_alloc(4)` must stay Unknown",
        "int w(char **out, int *flag) {\n\
             char *p = q_alloc(4);\n\
             if (!p) return -1;\n\
             *out = p;\n\
             int *_vp = flag;\n\
             *_vp = 1;\n\
             return 0;\n\
         }",
        "w",
    );
}

#[test]
fn character_formal_store_alongside_out_slot_stays_unknown() {
    assert_unknown(
        "character store `*ch = 1` alongside `*out = q_alloc(4)` must stay Unknown",
        "int w(char **out, char *ch) {\n\
             char *p = q_alloc(4);\n\
             if (!p) return -1;\n\
             *out = p;\n\
             *ch = 1;\n\
             return 0;\n\
         }",
        "w",
    );
}

// -- Positive controls --------------------------------------------------------

#[test]
fn plain_formal_scalar_store_alongside_out_slot_certifies_safe() {
    assert_safe(
        "plain scalar store `*flag = 1` into formal `int *flag` alongside `*out = q_alloc(4)` certifies Safe",
        "static int produce(char **out, int *flag) {\n\
             char *p = q_alloc(4);\n\
             if (!p) return -1;\n\
             *out = p;\n\
             *flag = 1;\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *buf;\n\
             int flag;\n\
             if (produce(&buf, &flag) != 0) return -1;\n\
             q_free(buf);\n\
             return 0;\n\
         }",
        &["produce", "w"],
    );
}

#[test]
fn standalone_plain_formal_scalar_store_certifies_safe() {
    assert_safe(
        "plain scalar store `*flag = 1` into formal `int *flag` certifies Safe",
        "void w(int *flag) {\n\
             *flag = 1;\n\
         }",
        &["w"],
    );
}

/// Every case above, replayed and pinned by
/// `locks/out_slot_scalar_call_value.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "out_slot_scalar_call_value",
        "w",
        "out_slot_scalar_call_value",
        &verdict_lock::canonical_contracts_sha256(&[("out_slot_scalar_call_value.qv", CONTRACTS)]),
        &[
            (
                "direct_call_valued_pointer_store_alongside_out_slot_stays_unknown",
                direct_call_valued_pointer_store_alongside_out_slot_stays_unknown as fn(),
            ),
            (
                "local_call_valued_pointer_store_alongside_out_slot_stays_unknown",
                local_call_valued_pointer_store_alongside_out_slot_stays_unknown as fn(),
            ),
            (
                "macro_local_pointer_store_with_call_value_stays_unknown",
                macro_local_pointer_store_with_call_value_stays_unknown as fn(),
            ),
            (
                "macro_local_plain_scalar_store_alongside_out_slot_stays_unknown",
                macro_local_plain_scalar_store_alongside_out_slot_stays_unknown as fn(),
            ),
            (
                "character_formal_store_alongside_out_slot_stays_unknown",
                character_formal_store_alongside_out_slot_stays_unknown as fn(),
            ),
            (
                "plain_formal_scalar_store_alongside_out_slot_certifies_safe",
                plain_formal_scalar_store_alongside_out_slot_certifies_safe as fn(),
            ),
            (
                "standalone_plain_formal_scalar_store_certifies_safe",
                standalone_plain_formal_scalar_store_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/out_slot_scalar_call_value.verdicts.lock"
    ));
}
