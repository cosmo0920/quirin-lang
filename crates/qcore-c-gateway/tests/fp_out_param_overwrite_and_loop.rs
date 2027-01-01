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

//! Card **FP-PLUG-OUT-PARAM-OVERWRITE-AND-LOOP-TURNOVER**:
//! - C-08 / C-10 (`*out = buf.data; *out = dec; destroy(&buf);`): downgrades
//!   unvalidated `DoubleRelease` / `UseAfterRelease` after an uncontracted
//!   `*out` store to `Unknown` (`fp-downgrade(uncontracted-out-param-store)`).
//! - C-09 (loop-back-edge `Leak` with release-site `UnknownAlias`): downgrades
//!   to `Unknown` (`fp-downgrade(unknown-alias-at-release)`).
//! - TP D-4 (`*out = id;` + unfreed `Leak`) and genuine `DoubleRelease` without
//!   an uncontracted out-parameter store stay strictly `Unsafe`.
//!
//! All synthetic C declarations use `__SIZE_TYPE__` (no plain `long`/`unsigned
//! long` at contract positions and no hosted headers) so they read identically
//! on LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::custody_fp_classifier::{
    CustodyFpMechanism, ZeroLine, downgrade_unvalidated_unsafe,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnostic, LegacyDiagnosticKind,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate, verdict,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn sbuf_init(sbuf: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(sbuf);\n\
           ensures normal resource_interior_limited_init(sbuf, data);\n\
           ensures normal resource_return_none(); };\n\
extern fn sbuf_write(sbuf: ptr<mut, u8>, src: ptr<const, u8>, len: usize) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(sbuf);\n\
           ensures normal resource_borrowed(src); ensures normal resource_borrowed(len);\n\
           ensures normal resource_interior_limited_owned(sbuf, data);\n\
           ensures normal resource_return_none(); };\n\
extern fn sbuf_destroy(sbuf: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(sbuf);\n\
           ensures normal resource_interior_limited_released(sbuf, data);\n\
           ensures normal resource_return_none(); };\n\
extern fn run_decoder(in_buf: ptr<const, u8>, in_len: usize, out_buf: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(in_buf);\n\
           ensures normal resource_borrowed(in_len);\n\
           ensures normal resource_on_return(eq, 0, resource_out(out_buf, nullable));\n\
           ensures normal resource_on_return(ne, 0, resource_borrowed(out_buf));\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
typedef struct { __SIZE_TYPE__ size; char *data; __SIZE_TYPE__ alloc; } sbuf_t;\n\
char *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
void sbuf_init(sbuf_t *sbuf);\n\
int sbuf_write(sbuf_t *sbuf, const char *src, __SIZE_TYPE__ len);\n\
void sbuf_destroy(sbuf_t *sbuf);\n\
int run_decoder(const char *in_buf, __SIZE_TYPE__ in_len, char **out_buf);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "fp_out_param_overwrite_and_loop.qv".to_owned(),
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

fn analyze_entry(entry: &str, body: &str) -> (AnalysisStatus, Vec<LegacyDiagnosticKind>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    let function = program(&result)
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("no row for `{entry}`"));
    let diagnostics = function
        .diagnostics
        .iter()
        .map(|d| d.kind.clone())
        .collect::<Vec<_>>();
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{source}"),
        &format!("{:?}", function.status),
        diagnostics.iter().map(|kind| format!("{kind:?}")).collect(),
    );
    (function.status, diagnostics)
}

#[test]
fn c08_c10_out_param_overwrite_and_destroy_is_unknown_not_unsafe() {
    if !clang_available() {
        return;
    }
    // C-08 / C-10 shape: uncontracted `*out = p;` followed by a release/double-release
    // path when overwritten.
    let body = "\
int parse_record(const char *src, __SIZE_TYPE__ len, int has_dec, char **out) {\n\
    char *p;\n\
    char *dec_out = (char *)0;\n\
    int ret;\n\
    p = x_alloc(len);\n\
    if (!p) {\n\
        return -1;\n\
    }\n\
    *out = p;\n\
    if (has_dec) {\n\
        ret = run_decoder(src, len, &dec_out);\n\
        if (ret == 0) {\n\
            *out = dec_out;\n\
            x_free(p);\n\
            x_free(p);\n\
            return 0;\n\
        }\n\
    }\n\
    x_free(p);\n\
    return 0;\n\
}\n";
    let (status, diagnostics) = analyze_entry("parse_record", body);
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "C-08/C-10 shape must downgrade to Unknown (never Unsafe or Safe); diagnostics={diagnostics:?}"
    );
    assert!(
        diagnostics.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("without an out-parameter contract")
        )),
        "expected uncontracted out-parameter store refusal; diagnostics={diagnostics:?}"
    );
    assert!(
        !diagnostics.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::DoubleRelease { .. }
                | LegacyDiagnosticKind::UseAfterRelease { .. }
        )),
        "DoubleRelease/UseAfterRelease after uncontracted *out store must be downgraded; diagnostics={diagnostics:?}"
    );
}

#[test]
fn c09_loop_back_edge_leak_with_release_unknown_alias_is_unknown_not_unsafe() {
    // Direct C-09 shape: Leak at line 404 of acquisition 517 (`acquisition_line > leak_line`)
    // with release-site UnknownAlias at line 541.
    let mut diags = BTreeSet::from([
        LegacyDiagnostic {
            function: "flb_parser_decoder_do".to_owned(),
            line: 404,
            kind: LegacyDiagnosticKind::Leak {
                acquisition_line: 517,
            },
        },
        LegacyDiagnostic {
            function: "flb_parser_decoder_do".to_owned(),
            line: 541,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: "extra_mp_sbuf".to_owned(),
            },
        },
    ]);
    assert_eq!(
        verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
        AnalysisStatus::Unsafe
    );

    let report =
        downgrade_unvalidated_unsafe(&mut diags, ZeroLine::Unmapped, &BTreeSet::from([541]));
    assert_eq!(report.downgraded.len(), 1);
    assert_eq!(
        report.downgraded[0].mechanism,
        CustodyFpMechanism::UnknownAliasAtRelease
    );
    assert_eq!(
        verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
        AnalysisStatus::Unknown
    );
    assert!(
        diags.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("fp-downgrade(unknown-alias-at-release)")
        )),
        "expected fp-downgrade(unknown-alias-at-release); diags={diags:?}"
    );
}

#[test]
fn tp_d4_uncontracted_out_param_store_with_unfreed_leak_stays_unsafe() {
    if !clang_available() {
        return;
    }
    // TP D-4 control: `*out = id;` triggers uncontracted out-parameter store,
    // while `leaked` is allocated and never released -> Leak MUST stay Unsafe!
    let body = "\
int get_id(char *id, char **out) {\n\
    char *leaked = x_alloc(16);\n\
    if (!leaked) {\n\
        return -1;\n\
    }\n\
    *out = id;\n\
    return 0;\n\
}\n";
    let (status, diagnostics) = analyze_entry("get_id", body);
    assert_eq!(
        status,
        AnalysisStatus::Unsafe,
        "TP D-4 control (uncontracted *out store + Leak) MUST stay Unsafe; diagnostics={diagnostics:?}"
    );
    assert!(
        diagnostics.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("without an out-parameter contract")
        )),
        "expected uncontracted out-parameter store refusal; diagnostics={diagnostics:?}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic to stay active; diagnostics={diagnostics:?}"
    );
}

#[test]
fn genuine_double_release_without_uncontracted_out_param_store_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let body = "\
int bad_double_free(void) {\n\
    char *p = x_alloc(32);\n\
    if (!p) {\n\
        return -1;\n\
    }\n\
    x_free(p);\n\
    x_free(p);\n\
    return 0;\n\
}\n";
    let (status, diagnostics) = analyze_entry("bad_double_free", body);
    assert_eq!(
        status,
        AnalysisStatus::Unsafe,
        "genuine DoubleRelease without uncontracted *out store MUST stay Unsafe; diagnostics={diagnostics:?}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. })),
        "expected DoubleRelease diagnostic; diagnostics={diagnostics:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/fp_out_param_overwrite_and_loop.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "fp_out_param_overwrite_and_loop",
        "per-case",
        "fp_out_param_overwrite_and_loop",
        &verdict_lock::canonical_contracts_sha256(&[(
            "fp_out_param_overwrite_and_loop.qv",
            CONTRACTS,
        )]),
        &[
            (
                "c08_c10_out_param_overwrite_and_destroy_is_unknown_not_unsafe",
                c08_c10_out_param_overwrite_and_destroy_is_unknown_not_unsafe as fn(),
            ),
            (
                "c09_loop_back_edge_leak_with_release_unknown_alias_is_unknown_not_unsafe",
                c09_loop_back_edge_leak_with_release_unknown_alias_is_unknown_not_unsafe as fn(),
            ),
            (
                "tp_d4_uncontracted_out_param_store_with_unfreed_leak_stays_unsafe",
                tp_d4_uncontracted_out_param_store_with_unfreed_leak_stays_unsafe as fn(),
            ),
            (
                "genuine_double_release_without_uncontracted_out_param_store_stays_unsafe",
                genuine_double_release_without_uncontracted_out_param_store_stays_unsafe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/fp_out_param_overwrite_and_loop.verdicts.lock"
    ));
}
