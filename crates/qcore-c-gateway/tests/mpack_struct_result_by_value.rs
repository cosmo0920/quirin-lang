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

//! Card `MPACK-STRUCT-RESULT-BY-VALUE`:
//! `mpack_read_tag` and `mpack_peek_tag` return an `mpack_tag_t` structure by
//! value. This conformance suite verifies fail-closed enforcement across the
//! contract loader and declared-ABI comparison:
//!
//! 1. **Undeclared struct-by-value callees fail closed (`Unknown`)**:
//!    calling undeclared `mpack_read_tag` / `mpack_peek_tag` returning
//!    `mpack_tag_t` by value fails closed to `Unknown` and never certifies
//!    `Safe`.
//! 2. **Mismatched scalar / pointer / `unit` v1 contracts are ABI-withdrawn
//!    (`Unknown`)**:
//!    declaring `-> i32`, `-> u64`, `-> unit`, or `-> ptr<mut, u8>` for
//!    `mpack_read_tag` / `mpack_peek_tag` returning `mpack_tag_t` by value
//!    produces `AbiOutcome::Withdrawn(AbiRefusal::ReturnTypeDisagreement)` and
//!    fails closed to `Unknown` (never `Safe`).
//! 3. **Pointer-bearing struct-by-value return is ABI-withdrawn even under
//!    `-> record` (`Unknown`)**:
//!    a by-value struct result containing a pointer member fails Clang's
//!    custody-free record check, yielding
//!    `AbiOutcome::Withdrawn(AbiRefusal::UnreadableDeclaration)` and `Unknown`.
//! 4. **Custody-free `mpack_tag_t` with `-> record` + `resource_return_none()`
//!    certifies `Safe`, while non-`none` return modes on `-> record` are
//!    rejected at load time**:
//!    `contract_loader` rejects `resource_return_owned`, `resource_return_alias`,
//!    and `resource_return_interior` on `-> record`; a scalar-only `mpack_tag_t`
//!    with `-> record` + `resource_return_none()` agrees and certifies `Safe`.
//! 5. **Out-pointer positive controls (`-> i32` and `-> unit`, `ptr<mut, u8>`)
//!    certify `Safe` (and balanced local allocation `Safe` vs leak `Unsafe`)**:
//!    passing `mpack_tag_t *` through a borrowed out-pointer parameter with a
//!    scalar or `unit` return certifies `Safe` and passes
//!    `check_legacy_safety_certificate`, while an unfreed local allocation is
//!    still caught as `Unsafe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` /
//! `unsigned int` / `unsigned long long` / `long long` scalars, no plain `long`
//! at contract positions, no `typedef enum`, `.qv` contract extension).
//! Contracts are synthetic trusted test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AbiOutcome, AbiRefusal, AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind,
    LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate, declared_abi_census,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `typedef unsigned int`
// beside an untagged `enum`, `unsigned long long` / `long long` for 64-bit
// fields, no plain `long` at contract positions.
const MPACK_TAG_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef unsigned int mpack_type_t;
enum {
    MPACK_TYPE_NIL = 0,
    MPACK_TYPE_UINT = 1,
    MPACK_TYPE_INT = 2
};

typedef struct mpack_tag_s {
    mpack_type_t type;
    signed char exttype;
    union {
        unsigned long long u;
        long long i;
        double d;
    } v;
} mpack_tag_t;

typedef struct mpack_reader_s {
    int pos;
} mpack_reader_t;

void *q_alloc(size_t n);
void q_free(void *p);
mpack_tag_t mpack_read_tag(mpack_reader_t *reader);
mpack_tag_t mpack_peek_tag(mpack_reader_t *reader);
int mpack_read_tag_out(mpack_reader_t *reader, mpack_tag_t *out_tag);
void mpack_peek_tag_out(mpack_reader_t *reader, mpack_tag_t *out_tag);
";

const BASE_ALLOC_CONTRACTS_QV: &str = "\
extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn load_contracts(extra_qv: &str) -> ResourceContracts {
    let source = format!("module contract;\n\n{BASE_ALLOC_CONTRACTS_QV}\n{extra_qv}");
    load_resource_contract_sources(&BTreeMap::from([(
        "mpack_struct_result_by_value.qv".to_owned(),
        source,
    )]))
    .expect("synthetic MPACK-STRUCT-RESULT-BY-VALUE contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent MPACK-STRUCT-RESULT-BY-VALUE test: {reason}");
            false
        }
    }
}

fn analyze_source(source: &str, entry: &str, contracts: &ResourceContracts) -> UnrestrictedLegacyResult {
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .expect("fixture compiles")
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary for `{entry}`: {other:?}"),
    };
    program.functions[entry].clone()
}

fn unsupported_messages(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn mpack_read_tag_and_peek_tag_undeclared_fail_closed_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts("");
    let source = format!(
        "{MPACK_TAG_DECLS}\n\
int decode_undeclared(mpack_reader_t *reader) {{\n\
    mpack_tag_t peek = mpack_peek_tag(reader);\n\
    mpack_tag_t tag = mpack_read_tag(reader);\n\
    if (peek.type == MPACK_TYPE_UINT && tag.type == MPACK_TYPE_UINT) {{\n\
        return 1;\n\
    }}\n\
    return 0;\n\
}}\n"
    );

    let result = analyze_source(&source, "decode_undeclared", &contracts);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "undeclared mpack_read_tag/mpack_peek_tag must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "decode_undeclared");
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "undeclared struct-by-value summary must be Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn mpack_struct_result_mismatched_v1_contracts_are_abi_withdrawn_unknown() {
    if !clang_available() {
        return;
    }
    let source = format!(
        "{MPACK_TAG_DECLS}\n\
int decode_with_mismatched_contract(mpack_reader_t *reader) {{\n\
    mpack_tag_t peek = mpack_peek_tag(reader);\n\
    mpack_tag_t tag = mpack_read_tag(reader);\n\
    if (peek.type != MPACK_TYPE_NIL) {{\n\
        return (int)tag.type;\n\
    }}\n\
    return 0;\n\
}}\n"
    );

    let mismatched_cases = [
        ("i32", "ensures normal resource_return_none();"),
        ("u64", "ensures normal resource_return_none();"),
        ("unit", "ensures normal resource_return_none();"),
        ("ptr<mut, u8>", "ensures normal resource_return_none();"),
        ("ptr<mut, u8>", "ensures normal resource_return_owned(nullable);"),
    ];

    for (return_type, return_clause) in mismatched_cases {
        let extra = format!(
            "\
extern fn mpack_read_tag(reader: ptr<mut, u8>) -> {return_type}
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    {return_clause}
}};

extern fn mpack_peek_tag(reader: ptr<mut, u8>) -> {return_type}
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    {return_clause}
}};
"
        );
        let contracts = load_contracts(&extra);

        let census = declared_abi_census(&source, &contracts);
        for callee in ["mpack_read_tag", "mpack_peek_tag"] {
            let row = census
                .iter()
                .find(|row| row.function == callee)
                .unwrap_or_else(|| panic!("census row missing for `{callee}`"));
            assert_eq!(
                row.outcome,
                AbiOutcome::Withdrawn(AbiRefusal::ReturnTypeDisagreement),
                "`{callee}` declared `-> {return_type}` against struct-by-value C return must withdraw with ReturnTypeDisagreement"
            );
        }

        let result = analyze_source(&source, "decode_with_mismatched_contract", &contracts);
        assert!(
            matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
            "mismatched `-> {return_type}` contract for struct-by-value return must fail closed to Unknown, got {result:?}"
        );
        let summary = function_summary(&result, "decode_with_mismatched_contract");
        assert_eq!(summary.status, AnalysisStatus::Unknown);
        let messages = unsupported_messages(&summary);
        assert!(
            messages
                .iter()
                .any(|msg| msg.contains("abi-return-type-disagreement")),
            "expected abi-return-type-disagreement withdrawal diagnostic for `-> {return_type}`, got {messages:?}"
        );
    }
}

#[test]
fn pointer_bearing_struct_result_is_abi_withdrawn_even_with_record_contract() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(
        "\
extern fn mpack_read_ptr_tag(reader: ptr<mut, u8>) -> record
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_return_none();
};
",
    );
    let source = "\
typedef struct mpack_ptr_tag_s {
    void *data;
    int len;
} mpack_ptr_tag_t;

typedef struct mpack_reader_s {
    int pos;
} mpack_reader_t;

mpack_ptr_tag_t mpack_read_ptr_tag(mpack_reader_t *reader);

int decode_ptr_tag(mpack_reader_t *reader) {
    mpack_ptr_tag_t tag = mpack_read_ptr_tag(reader);
    return tag.len;
}
";

    let census = declared_abi_census(source, &contracts);
    let row = census
        .iter()
        .find(|row| row.function == "mpack_read_ptr_tag")
        .expect("census row for mpack_read_ptr_tag");
    assert_eq!(
        row.outcome,
        AbiOutcome::Withdrawn(AbiRefusal::UnreadableDeclaration),
        "pointer-bearing struct return must withdraw with UnreadableDeclaration even under `-> record`"
    );

    let result = analyze_source(source, "decode_ptr_tag", &contracts);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "pointer-bearing struct return must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "decode_ptr_tag");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
    assert!(
        unsupported_messages(&summary)
            .iter()
            .any(|msg| msg.contains("abi-unreadable-declaration")),
        "expected abi-unreadable-declaration diagnostic: {:?}",
        unsupported_messages(&summary)
    );
}

#[test]
fn custody_free_mpack_tag_record_result_certifies_safe_and_loader_rejects_custody_modes() {
    for bad_clause in [
        "ensures normal resource_return_owned(nullable);",
        "ensures normal resource_return_owned(nonnull);",
        "ensures normal resource_return_alias(reader, nullable);",
        "ensures normal resource_return_interior(reader, nullable);",
    ] {
        let bad_qv = format!(
            "module contract;\n\n\
extern fn mpack_read_tag(reader: ptr<mut, u8>) -> record\n\
contract {{\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(reader);\n\
    {bad_clause}\n\
}};\n"
        );
        let err = load_resource_contract_sources(&BTreeMap::from([(
            "mpack_bad_record.qv".to_owned(),
            bad_qv,
        )]))
        .expect_err(&format!("`-> record` must reject `{bad_clause}`"));
        assert!(!err.is_empty());
    }

    if !clang_available() {
        return;
    }

    let contracts = load_contracts(
        "\
extern fn mpack_read_tag(reader: ptr<mut, u8>) -> record
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_return_none();
};

extern fn mpack_peek_tag(reader: ptr<mut, u8>) -> record
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_return_none();
};
",
    );
    let source = format!(
        "{MPACK_TAG_DECLS}\n\
int decode_record_tag(mpack_reader_t *reader) {{\n\
    mpack_tag_t peek = mpack_peek_tag(reader);\n\
    mpack_tag_t tag = mpack_read_tag(reader);\n\
    if (peek.type == MPACK_TYPE_UINT && tag.type == MPACK_TYPE_UINT) {{\n\
        return 1;\n\
    }}\n\
    return 0;\n\
}}\n"
    );

    let census = declared_abi_census(&source, &contracts);
    for callee in ["mpack_read_tag", "mpack_peek_tag"] {
        let row = census
            .iter()
            .find(|row| row.function == callee)
            .unwrap_or_else(|| panic!("census row missing for `{callee}`"));
        assert_eq!(
            row.outcome,
            AbiOutcome::Agreed,
            "scalar-only mpack_tag_t under `-> record` must agree for `{callee}`"
        );
    }

    let result = analyze_source(&source, "decode_record_tag", &contracts);
    match &result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["decode_record_tag"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!(
            "scalar-only mpack_tag_t with `-> record` + `resource_return_none()` must certify Safe, got {other:?}"
        ),
    }
}

#[test]
fn out_pointer_scalar_and_unit_positive_controls_certify_safe_and_catch_leak() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(
        "\
extern fn mpack_read_tag_out(reader: ptr<mut, u8>, out_tag: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(out_tag);
    ensures normal resource_return_none();
};

extern fn mpack_peek_tag_out(reader: ptr<mut, u8>, out_tag: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(out_tag);
    ensures normal resource_return_none();
};
",
    );

    let balanced_source = format!(
        "{MPACK_TAG_DECLS}\n\
int decode_via_out_pointer(mpack_reader_t *reader, mpack_tag_t *out_tag, size_t n) {{\n\
    void *scratch = q_alloc(n);\n\
    if (!scratch) {{\n\
        return -1;\n\
    }}\n\
    mpack_peek_tag_out(reader, out_tag);\n\
    int rc = mpack_read_tag_out(reader, out_tag);\n\
    q_free(scratch);\n\
    return rc;\n\
}}\n"
    );
    let balanced_result = analyze_source(&balanced_source, "decode_via_out_pointer", &contracts);
    match &balanced_result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["decode_via_out_pointer"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!(
            "out-pointer scalar/unit positive control with balanced allocation must certify Safe, got {other:?}"
        ),
    }

    let leak_source = format!(
        "{MPACK_TAG_DECLS}\n\
int decode_via_out_pointer_leak(mpack_reader_t *reader, mpack_tag_t *out_tag, size_t n) {{\n\
    void *scratch = q_alloc(n);\n\
    if (!scratch) {{\n\
        return -1;\n\
    }}\n\
    int rc = mpack_read_tag_out(reader, out_tag);\n\
    return rc;\n\
}}\n"
    );
    let leak_result = analyze_source(&leak_source, "decode_via_out_pointer_leak", &contracts);
    assert!(
        matches!(leak_result, UnrestrictedLegacyResult::Unsafe(_)),
        "omitting q_free alongside out-pointer control must be caught as Unsafe, got {leak_result:?}"
    );
}
