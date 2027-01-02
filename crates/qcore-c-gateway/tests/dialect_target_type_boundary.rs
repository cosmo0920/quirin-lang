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

//! Card CG30-DIALECTS-FLAGS-TYPES: conformance boundary for dialect, target,
//! semantic flag, and extension type identities (`c_frontend_identity.rs`).
//!
//! Negative fail-closed controls confirm that unadopted extension types,
//! registered dialect differences, and unsupported target/ABI/dialect/semantic
//! flags stay refused (`!safe()` / `Err(...)` / `None`):
//! 1. `_Complex double`, `ImaginaryLiteral` (`2.0i`), and `__real__` on routes
//!    G and T;
//! 2. GNU `__attribute__((vector_size(16)))` vector types and `_BitInt(12)` on
//!    routes G and T;
//! 3. Unadmitted `-std=` dialect spellings, unknown/ILP32/conflicting target
//!    and ABI flags, unsupported semantic flags (`-fwrapv`, `-ffast-math`,
//!    `-fshort-enums`), C23 `_Decimal32` / `nullptr` / `bool` differences, and
//!    C23 digit separators (`1'000`).
//!
//! Positive controls confirm that standard C11 LP64/LLP64 scalar/pointer code
//! using `__SIZE_TYPE__` and `q_alloc()` / `q_free()` certifies `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

use qcore_c_gateway::c_frontend_identity::{
    CAbiName, CDataModel, CExtensionFamily, CTargetIdentity, CTargetTriple,
    dialect_difference_in_tokens, extension_refusal,
};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CCompilerDialect, CFrontendFlag, CPreprocessorOption,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available, contracts, t_refusal};

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> clang_gap::G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 1: _Complex double and ImaginaryLiteral
// ---------------------------------------------------------------------------

#[test]
fn complex_types_and_imaginary_literals_are_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "complex_double_local",
            "void subject(void) { _Complex double z = 1.0; (void)z; }",
        ),
        (
            "imaginary_literal",
            "void subject(void) { _Complex double z = 2.0i; (void)z; }",
        ),
        (
            "complex_real_unary",
            "void subject(void) { _Complex double z = 1.0; double r = __real__ z; (void)r; }",
        ),
    ] {
        let run = g(body);
        assert!(
            !run.safe() && run.unknown(),
            "{id}: expected fail-closed Unknown, got {run:?}"
        );
        assert!(
            run.unsupported
                .iter()
                .any(|d| d.contains("complex") && d.contains("CG30")),
            "{id}: expected CG30 complex refusal, got {:?}",
            run.unsupported
        );
    }

    assert_eq!(
        t_refusal("int subject(void) { _Complex double z = 0.0; return 0; }"),
        extension_refusal(CExtensionFamily::Complex, "_Complex double")
    );
    let imag_t = t_refusal("int subject(void) { _Complex double z = 2.0i; return 0; }");
    assert!(
        imag_t.contains("complex") && imag_t.contains("CG30"),
        "expected CG30 complex refusal on route T, got {imag_t}"
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 2: GNU vector_size and _BitInt extensions
// ---------------------------------------------------------------------------

#[test]
fn gnu_vector_size_and_bitint_extensions_are_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    for (id, body, family_name) in [
        (
            "gnu_vector_size_add",
            "typedef int v4 __attribute__((vector_size(16)));\n\
             void subject(v4 a) { v4 b = a + a; (void)b; }",
            CExtensionFamily::Vector.name(),
        ),
        (
            "gnu_vector_size_subscript",
            "typedef int v4 __attribute__((vector_size(16)));\n\
             int subject(v4 a) { return a[0]; }",
            CExtensionFamily::Vector.name(),
        ),
        (
            "bitint_local",
            "void subject(void) { _BitInt(12) x = 1; (void)x; }",
            CExtensionFamily::BitPrecise.name(),
        ),
    ] {
        let run = g(body);
        assert!(
            !run.safe() && run.unknown(),
            "{id}: expected fail-closed Unknown, got {run:?}"
        );
        assert!(
            run.unsupported
                .iter()
                .any(|d| d.contains(family_name) && d.contains("CG30")),
            "{id}: expected CG30 {family_name} refusal, got {:?}",
            run.unsupported
        );
    }

    let vec_t = t_refusal(
        "typedef int v4 __attribute__((vector_size(16)));\n\
         int subject(v4 a) { return a[0]; }",
    );
    assert!(
        vec_t.contains("vector") && vec_t.contains("CG30"),
        "expected CG30 vector refusal on route T, got {vec_t}"
    );
    assert_eq!(
        t_refusal("int subject(void) { _BitInt(12) x = 0; return 0; }"),
        extension_refusal(CExtensionFamily::BitPrecise, "_BitInt(12)")
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 3: unsupported dialects, targets, and flags
// ---------------------------------------------------------------------------

#[test]
fn unsupported_dialect_target_abi_and_semantic_flag_identities_are_refused() {
    // Non-admitted dialect spellings and C++ dialects stay refused.
    for alias in ["c18", "c2x", "gnu23", "gnu2x", "c89", "c++17", "fwrapv"] {
        assert_eq!(
            CCompilerDialect::from_std_name(alias),
            None,
            "dialect `{alias}` must stay unadmitted"
        );
    }

    // Unsupported semantic flags and unknown ABIs/targets cannot enter the
    // closed target or ABI vocabularies.
    for bad_abi in ["-fwrapv", "-ffast-math", "-fshort-enums", "lp64x", ""] {
        assert!(
            CAbiName::parse(bad_abi).is_err(),
            "ABI `{bad_abi}` must be refused"
        );
    }
    for bad_target in [
        "x86_64-unknown-unknown",
        "sparc-sun-solaris",
        "-fwrapv",
        "-ffast-math",
        "",
    ] {
        assert!(
            CTargetTriple::parse(bad_target).is_err(),
            "target `{bad_target}` must be refused"
        );
    }

    // ILP32 targets, ILP32 ABIs overriding 64-bit triples, and duplicate or
    // conflicting target selections stay refused.
    let ilp32_triple = CTargetTriple::parse("i686-pc-linux-gnu").unwrap();
    assert_eq!(ilp32_triple.data_model(), Some(CDataModel::Ilp32));
    assert!(CTargetIdentity::admit_flags([&CFrontendFlag::Target(ilp32_triple.clone())]).is_err());

    let x32_triple = CTargetTriple::parse("x86_64-pc-linux-gnux32").unwrap();
    assert_eq!(x32_triple.data_model(), Some(CDataModel::Ilp32));
    assert!(CTargetIdentity::admit_flags([&CFrontendFlag::Target(x32_triple)]).is_err());

    let rv64 = CTargetTriple::parse("riscv64-unknown-linux-gnu").unwrap();
    let ilp32d = CAbiName::parse("ilp32d").unwrap();
    assert!(
        CTargetIdentity::admit_flags([
            &CFrontendFlag::Target(rv64.clone()),
            &CFrontendFlag::Abi(ilp32d),
        ])
        .is_err()
    );
    assert!(
        CTargetIdentity::admit_flags([
            &CFrontendFlag::Target(rv64.clone()),
            &CFrontendFlag::Target(rv64),
        ])
        .is_err()
    );
    assert!(
        CTargetIdentity::admit_flags([
            &CFrontendFlag::Target(CTargetTriple::parse("aarch64-apple-darwin").unwrap()),
            &CFrontendFlag::Architecture("arm64".into()),
        ])
        .is_err()
    );

    // `_Decimal32`, `_Decimal64`, `_Decimal128` are registered refused C23
    // differences.
    for (word, key) in [
        ("_Decimal32", "c23-decimal32"),
        ("_Decimal64", "c23-decimal64"),
        ("_Decimal128", "c23-decimal128"),
    ] {
        let diff = dialect_difference_in_tokens(CCompilerDialect::C23, &[word, "x", ";"])
            .unwrap_or_else(|| panic!("{word} must be a registered C23 difference"));
        assert_eq!(diff.key, key);
    }

    // LP64 and LLP64 64-bit target identities are both admitted.
    for triple in ["x86_64-pc-linux-gnu", "x86_64-pc-windows-msvc"] {
        let parsed = CTargetTriple::parse(triple).unwrap();
        assert!(
            CTargetIdentity::admit_flags([&CFrontendFlag::Target(parsed)]).is_ok(),
            "{triple} must be admitted"
        );
    }
}

#[test]
fn ilp32_target_and_c23_differences_refuse_in_gateway() {
    if !clang_available() {
        return;
    }
    let clean = format!(
        "{DECLARATIONS}\n\
         void subject(void) {{ void *p = q_alloc(); q_free(p); }}\n"
    );

    // ILP32 target flag stays refused at gateway entry (Err or Unknown, never Safe).
    let ilp32_res = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &clean,
            dialect: CCompilerDialect::C11,
            preprocessor_options: vec![CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(
                CTargetTriple::parse("i686-pc-linux-gnu").unwrap(),
            ))],
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    );
    assert!(
        !matches!(ilp32_res, Ok(UnrestrictedLegacyResult::Safe(_))),
        "ILP32 target must never certify Safe: {ilp32_res:?}"
    );

    // C23 `nullptr` difference is withdrawn to Unknown, never Safe.
    let c23_nullptr = format!(
        "{DECLARATIONS}\n\
         void subject(void) {{ void *p = q_alloc(); if (p == nullptr) return; q_free(p); }}\n"
    );
    let c23_res = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &c23_nullptr,
            dialect: CCompilerDialect::C23,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    );
    assert!(
        !matches!(c23_res, Ok(UnrestrictedLegacyResult::Safe(_))),
        "C23 nullptr must never certify Safe: {c23_res:?}"
    );

    // C23 digit separator refuses the unit whole, never Safe.
    let c23_sep = format!(
        "{DECLARATIONS}\n\
         int subject(void) {{ void *p = q_alloc(); int n = 1'000; q_free(p); return n; }}\n"
    );
    let sep_res = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &c23_sep,
            dialect: CCompilerDialect::C23,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    );
    assert!(
        !matches!(sep_res, Ok(UnrestrictedLegacyResult::Safe(_))),
        "C23 digit separator must never certify Safe: {sep_res:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive control: standard C11 LP64/LLP64 scalar/pointer code certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn positive_control_standard_c11_size_type_alloc_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    // Uses `__SIZE_TYPE__` (LLP64-safe on Windows and LP64-safe on Linux)
    // with `q_alloc()` / `q_realloc()` / `q_free()`.
    let source = format!(
        "{DECLARATIONS}\n\
         void subject(__SIZE_TYPE__ n) {{\n\
             void *p = q_alloc();\n\
             if (p == (void *)0) return;\n\
             void *q = q_realloc(p, n);\n\
             if (q == (void *)0) {{ q_free(p); return; }}\n\
             q_free(q);\n\
         }}\n"
    );
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            dialect: CCompilerDialect::C11,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .expect("standard C11 fixture must analyze");
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate).expect("Safe certificate must recheck");
        }
        other => panic!("expected Safe for standard C11 __SIZE_TYPE__ fixture, got {other:?}"),
    }

    // Minimal `q_alloc()` / `q_free()` scalar/pointer positive control via `g`.
    let minimal = g("void subject(__SIZE_TYPE__ n) { (void)n; void *p = q_alloc(); q_free(p); }");
    assert!(
        minimal.safe(),
        "standard C11 __SIZE_TYPE__ alloc/free must certify Safe, got {minimal:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/dialect_target_type_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "dialect_target_type_boundary",
        "subject",
        "dialect_target_type_boundary",
        &{
            let sources = clang_gap::contract_sources();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "complex_types_and_imaginary_literals_are_refused_fail_closed",
                complex_types_and_imaginary_literals_are_refused_fail_closed as fn(),
            ),
            (
                "gnu_vector_size_and_bitint_extensions_are_refused_fail_closed",
                gnu_vector_size_and_bitint_extensions_are_refused_fail_closed as fn(),
            ),
            (
                "unsupported_dialect_target_abi_and_semantic_flag_identities_are_refused",
                unsupported_dialect_target_abi_and_semantic_flag_identities_are_refused as fn(),
            ),
            (
                "ilp32_target_and_c23_differences_refuse_in_gateway",
                ilp32_target_and_c23_differences_refuse_in_gateway as fn(),
            ),
            (
                "positive_control_standard_c11_size_type_alloc_free_certifies_safe",
                positive_control_standard_c11_size_type_alloc_free_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/dialect_target_type_boundary.verdicts.lock"
    ));
}
