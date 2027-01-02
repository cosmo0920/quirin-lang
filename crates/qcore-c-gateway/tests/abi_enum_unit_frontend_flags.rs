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

//! Card **ABI-ENUM-UNIT-FRONTEND-FLAGS** (gateway rule 12u):
//!
//! Verifies that the enumeration probe (`legacy_enum_projection::query` via
//! `typed_access_path::enter_source` and `appended_declarations`):
//!
//! 1. Forwards the analysed unit's admitted `CTargetIdentity` target flags
//!    (`--target=x86_64-pc-linux-gnu` vs `--target=x86_64-pc-windows-msvc`) to
//!    Clang so the underlying integer width and signedness match the unit's
//!    target, never assuming `int`.
//! 2. Refuses unadmitted target flags (`i686-pc-linux-gnu`,
//!    `x86_64-pc-linux-gnux32`, duplicate `--target`, `--target` + `-arch`)
//!    fail-closed before any reader runs.
//! 3. Fails closed (`AbiRefusal` -> `AnalysisStatus::Unknown`, never `Safe`)
//!    on underlying integer width/signedness disagreement, pointer-width
//!    (`isize`/`usize`) contract spellings, incomplete enumerations, or a
//!    forged probe prefix.
//!
//! LLP64 hygiene: every fixture uses tagged `enum <tag>_e` (no `typedef enum`
//! or plain `long` at contract positions) so the suite passes on both Linux
//! (LP64) and Windows (LLP64).

use std::collections::BTreeMap;

use qcore_c_gateway::c_frontend_identity::{CTargetIdentity, CTargetTriple};
use qcore_c_gateway::legacy_c::{
    AbiOutcome, AbiRefusal, AnalysisStatus, C11TranslationUnit, CCompilerDialect, CFrontendFlag,
    CPreprocessorOption, LegacyFunctionScope, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    declared_abi_census,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const LINUX_LP64: &str = "x86_64-pc-linux-gnu";
const WINDOWS_LLP64: &str = "x86_64-pc-windows-msvc";

fn clang_available() -> bool {
    if qcore_c_gateway::clang_command().is_err() {
        eprintln!("skipping: no Clang");
        return false;
    }
    true
}

fn load_contract(signature: &str, params: &[&str], result: &str) -> ResourceContracts {
    let mut clauses = String::new();
    for p in params {
        clauses.push_str(&format!("    ensures normal resource_borrowed({p});\n"));
    }
    let module = format!(
        "module contract;\n\nextern fn {signature}\ncontract {{\n    \
         requires resource_contract_v1;\n{clauses}    ensures normal {result};\n}};\n"
    );
    load_resource_contract_sources(&BTreeMap::from([("enum_abi.qv".to_owned(), module)]))
        .expect("fixture contract module loads")
}

fn analyze_under_target(
    source: &'static str,
    entry: &str,
    contracts: &ResourceContracts,
    triple: &str,
) -> Result<AnalysisStatus, String> {
    let unit = C11TranslationUnit {
        source,
        dialect: CCompilerDialect::C11,
        preprocessor_options: vec![CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(
            CTargetTriple::parse(triple)?,
        ))],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };
    let result =
        analyze_unrestricted_c11(&unit, entry, contracts).map_err(|err| format!("{err:?}"))?;
    let summary = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            return Ok(AnalysisStatus::Unknown);
        }
    };
    Ok(summary
        .functions
        .get(entry)
        .map_or(AnalysisStatus::Unknown, |row| row.status))
}

/// Non-negative tagged enum: `unsigned int` (`u32`) under LP64 Linux,
/// `int` (`i32`) under LLP64 Windows MSVC. The probe must observe the unit's
/// `--target=` flag so each target agrees only with its own underlying type.
const NONNEGATIVE_ENUM_UNIT: &str = "
enum mode_e { MODE_A = 0, MODE_B = 1 };
int k(enum mode_e v);
int caller(void) {
    return k(MODE_A);
}
";

#[test]
fn enum_probe_tracks_unit_target_flag_lp64_vs_llp64() {
    if !clang_available() {
        return;
    }
    let u32_contract = load_contract("k(v: u32) -> i32", &["v"], "resource_return_none()");
    let i32_contract = load_contract("k(v: i32) -> i32", &["v"], "resource_return_none()");

    // Under x86_64-pc-linux-gnu (LP64): enum mode_e is u32 -> Safe for u32, Unknown for i32.
    assert_eq!(
        analyze_under_target(NONNEGATIVE_ENUM_UNIT, "caller", &u32_contract, LINUX_LP64).unwrap(),
        AnalysisStatus::Safe
    );
    assert_eq!(
        analyze_under_target(NONNEGATIVE_ENUM_UNIT, "caller", &i32_contract, LINUX_LP64).unwrap(),
        AnalysisStatus::Unknown
    );

    // Under x86_64-pc-windows-msvc (LLP64): enum mode_e is i32 -> Safe for i32, Unknown for u32.
    assert_eq!(
        analyze_under_target(
            NONNEGATIVE_ENUM_UNIT,
            "caller",
            &i32_contract,
            WINDOWS_LLP64
        )
        .unwrap(),
        AnalysisStatus::Safe
    );
    assert_eq!(
        analyze_under_target(
            NONNEGATIVE_ENUM_UNIT,
            "caller",
            &u32_contract,
            WINDOWS_LLP64
        )
        .unwrap(),
        AnalysisStatus::Unknown
    );
}

/// Negative tagged enum: `int` (`i32`) under both LP64 and LLP64.
const NEGATIVE_ENUM_UNIT: &str = "
enum err_e { ERR_FAIL = -1, ERR_OK = 0 };
enum err_e k(enum err_e v);
int caller(void) {
    k(ERR_OK);
    return 0;
}
";

#[test]
fn negative_enum_agrees_with_i32_and_refuses_u32_on_both_targets() {
    if !clang_available() {
        return;
    }
    let i32_ok = load_contract("k(v: i32) -> i32", &["v"], "resource_return_none()");
    let u32_param = load_contract("k(v: u32) -> i32", &["v"], "resource_return_none()");
    let u32_ret = load_contract("k(v: i32) -> u32", &["v"], "resource_return_none()");

    for target in [LINUX_LP64, WINDOWS_LLP64] {
        assert_eq!(
            analyze_under_target(NEGATIVE_ENUM_UNIT, "caller", &i32_ok, target).unwrap(),
            AnalysisStatus::Safe,
            "target={target}"
        );
        assert_eq!(
            analyze_under_target(NEGATIVE_ENUM_UNIT, "caller", &u32_param, target).unwrap(),
            AnalysisStatus::Unknown,
            "param mismatch must fail closed on target={target}"
        );
        assert_eq!(
            analyze_under_target(NEGATIVE_ENUM_UNIT, "caller", &u32_ret, target).unwrap(),
            AnalysisStatus::Unknown,
            "return mismatch must fail closed on target={target}"
        );
    }

    // Same verdict through the standalone declared ABI census (host-independent for i32).
    let agreed = declared_abi_census(NEGATIVE_ENUM_UNIT, &i32_ok);
    assert_eq!(agreed.len(), 1);
    assert_eq!(agreed[0].outcome, AbiOutcome::Agreed);

    let param_mismatch = declared_abi_census(NEGATIVE_ENUM_UNIT, &u32_param);
    assert_eq!(param_mismatch.len(), 1);
    assert_eq!(
        param_mismatch[0].outcome,
        AbiOutcome::Withdrawn(AbiRefusal::ParameterTypeDisagreement)
    );

    let ret_mismatch = declared_abi_census(NEGATIVE_ENUM_UNIT, &u32_ret);
    assert_eq!(ret_mismatch.len(), 1);
    assert_eq!(
        ret_mismatch[0].outcome,
        AbiOutcome::Withdrawn(AbiRefusal::ReturnTypeDisagreement)
    );
}

/// Wide tagged enum on LP64: `u64`, never pointer-width `usize` and never `i32`.
const WIDE_ENUM_UNIT: &str = "
enum wide_e { WIDE_BIG = 0x100000000 };
int k(enum wide_e v);
int caller(void) {
    return k(WIDE_BIG);
}
";

#[test]
fn wide_enum_matches_u64_and_refuses_usize_and_i32_under_lp64() {
    if !clang_available() {
        return;
    }
    let u64_ok = load_contract("k(v: u64) -> i32", &["v"], "resource_return_none()");
    let usize_bad = load_contract("k(v: usize) -> i32", &["v"], "resource_return_none()");
    let i32_bad = load_contract("k(v: i32) -> i32", &["v"], "resource_return_none()");

    assert_eq!(
        analyze_under_target(WIDE_ENUM_UNIT, "caller", &u64_ok, LINUX_LP64).unwrap(),
        AnalysisStatus::Safe
    );
    assert_eq!(
        analyze_under_target(WIDE_ENUM_UNIT, "caller", &usize_bad, LINUX_LP64).unwrap(),
        AnalysisStatus::Unknown
    );
    assert_eq!(
        analyze_under_target(WIDE_ENUM_UNIT, "caller", &i32_bad, LINUX_LP64).unwrap(),
        AnalysisStatus::Unknown
    );
}

/// Incomplete enumeration and forged probe prefix must fail closed (`Unknown`, never `Safe`).
const INCOMPLETE_ENUM_UNIT: &str = "
enum later_e;
int k(enum later_e v);
int caller(enum later_e *p) {
    return k(*p);
}
";

const FORGED_PROBE_UNIT: &str = "
enum err_e { ERR_FAIL = -1, ERR_OK = 0 };
int __qcore_abi_enum_probe_0;
int k(enum err_e v);
int caller(void) {
    return k(ERR_OK);
}
";

#[test]
fn absent_or_forged_enum_probe_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let i32_contract = load_contract("k(v: i32) -> i32", &["v"], "resource_return_none()");
    let u32_contract = load_contract("k(v: u32) -> i32", &["v"], "resource_return_none()");

    // Incomplete enum cannot be probed under LP64; never Safe.
    let incomplete_status =
        analyze_under_target(INCOMPLETE_ENUM_UNIT, "caller", &u32_contract, LINUX_LP64);
    assert_ne!(incomplete_status, Ok(AnalysisStatus::Safe));

    // Forged probe prefix causes appended_declarations to return None -> UnreadableDeclaration -> Unknown.
    let forged_rows = declared_abi_census(FORGED_PROBE_UNIT, &i32_contract);
    assert_eq!(forged_rows.len(), 1);
    assert_eq!(
        forged_rows[0].outcome,
        AbiOutcome::Withdrawn(AbiRefusal::UnreadableDeclaration)
    );
    assert_eq!(
        analyze_under_target(FORGED_PROBE_UNIT, "caller", &i32_contract, LINUX_LP64).unwrap(),
        AnalysisStatus::Unknown
    );
    assert_eq!(
        analyze_under_target(FORGED_PROBE_UNIT, "caller", &i32_contract, WINDOWS_LLP64).unwrap(),
        AnalysisStatus::Unknown
    );
}

#[test]
fn unadmitted_ilp32_or_conflicting_target_flags_refuse_before_enum_probe() {
    let u32_contract = load_contract("k(v: u32) -> i32", &["v"], "resource_return_none()");

    // ILP32 targets are refused by CTargetIdentity::admit_flags and by analyze_unrestricted_c11.
    for ilp32 in ["i686-pc-linux-gnu", "x86_64-pc-linux-gnux32"] {
        let triple = CTargetTriple::parse(ilp32).expect("known triple");
        assert!(
            CTargetIdentity::admit_flags([&CFrontendFlag::Target(triple)]).is_err(),
            "{ilp32} must be refused"
        );
        let res = analyze_under_target(NONNEGATIVE_ENUM_UNIT, "caller", &u32_contract, ilp32);
        assert!(
            matches!(res, Err(_) | Ok(AnalysisStatus::Unknown)),
            "ILP32 target {ilp32} must fail closed before enum probing, got {res:?}"
        );
    }

    // Conflicting --target + -arch and duplicate --target are refused.
    let lp64 = CTargetTriple::parse(LINUX_LP64).expect("valid triple");
    assert!(
        CTargetIdentity::admit_flags([
            &CFrontendFlag::Target(lp64.clone()),
            &CFrontendFlag::Architecture("arm64".to_owned()),
        ])
        .is_err()
    );
    assert!(
        CTargetIdentity::admit_flags([
            &CFrontendFlag::Target(lp64.clone()),
            &CFrontendFlag::Target(lp64),
        ])
        .is_err()
    );
}
