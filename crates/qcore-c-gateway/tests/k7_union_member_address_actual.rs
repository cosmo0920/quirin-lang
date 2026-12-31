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

//! Card **K7-UNION-MEMBER-ADDRESS-ACTUAL**: Clang end-to-end integration tests
//! for union member interior address actuals (`&P->member`) handed to a
//! `Borrowed` formal of a contracted or `Safe` same-unit callee.
//!
//! Fixture declarations use `__SIZE_TYPE__` and `long long`/`unsigned long long`
//! (never plain `long` at contract positions) so they read identically on LP64
//! Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DESCRIPTOR: &str = include_str!("fixtures/contracts/descriptor_generic.qv");
const DERIVED: &str = include_str!("fixtures/contracts/derived_result_generic.qv");

// LLP64-safe spellings: `__SIZE_TYPE__` for `size_t`, `unsigned long long` / `long long` for 64-bit.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__SIZE_TYPE__ d_len(const void *s); \
void d_consume(void *p); \
void unknown_ext(void *p); \
\
typedef struct { \
    unsigned int hashTable[16]; \
    unsigned int currentOffset; \
    unsigned int tableType; \
    const unsigned char *dictionary; \
    const void *dictCtx; \
    unsigned int dictSize; \
} LZ4_stream_t_internal; \
\
typedef union LZ4_stream_u { \
    unsigned long long table[16]; \
    LZ4_stream_t_internal internal_donotuse; \
} LZ4_stream_t; \
\
typedef struct LZ4HC_CCtx_internal_s { \
    unsigned int hashTable[16]; \
    unsigned int nextToUpdate; \
    const unsigned char *base; \
} LZ4HC_CCtx_internal; \
\
typedef union LZ4_streamHC_u { \
    char minStateSize[128]; \
    LZ4HC_CCtx_internal internal_donotuse; \
} LZ4_streamHC_t; \
\
typedef union ptr_u_s { \
    long long n; \
    char *name; \
} ptr_u_t; \
\
typedef union scalar_u_s { \
    int i; \
    long long l; \
} scalar_u_t; \
\
static void LZ4_prepareTable(LZ4_stream_t_internal *cctx, unsigned int inputSize, unsigned int tableType) { \
    if (!cctx) return; \
    cctx->currentOffset = inputSize; \
    cctx->tableType = tableType; \
} \
\
static void LZ4HC_init_internal(LZ4HC_CCtx_internal *hc4, const unsigned char *start) { \
    (void)start; \
    if (!hc4) return; \
    hc4->nextToUpdate = 0; \
} \
\
static void unknown_same_unit(LZ4_stream_t_internal *cctx) { \
    unknown_ext(cctx); \
}\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("descriptor_generic.qv".to_owned(), DESCRIPTOR.to_owned()),
        ("derived_result_generic.qv".to_owned(), DERIVED.to_owned()),
    ]))
    .unwrap_or_else(|error| panic!("fixture contracts rejected: {error}"))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
}

fn run(function: &str, body: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{body}\n");
    let contracts = contracts();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        function,
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get(function))
        .unwrap_or_else(|| panic!("`{function}` projected: {outcome:?}"));
    let run = Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    };
    verdict_lock::record_running_case(
        &format!("// entry: {function}\n{text}"),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

#[test]
fn lz4_union_member_address_actuals_are_admitted_at_borrowed_formals() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "LZ4_resetStream_fast",
            "void LZ4_resetStream_fast(LZ4_stream_t *ctx) { \
                LZ4_prepareTable(&ctx->internal_donotuse, 0, 0); \
            }",
        ),
        (
            "LZ4_resetStream_fast_paren",
            "void LZ4_resetStream_fast_paren(LZ4_stream_t *ctx) { \
                LZ4_prepareTable(&(ctx->internal_donotuse), 0, 0); \
            }",
        ),
        (
            "LZ4_resetStream_fast_keyword_union",
            "void LZ4_resetStream_fast_keyword_union(union LZ4_stream_u *ctx) { \
                LZ4_prepareTable(&ctx->internal_donotuse, 0, 0); \
            }",
        ),
        (
            "LZ4_createHC",
            "LZ4_streamHC_t *LZ4_createHC(void) { \
                LZ4_streamHC_t * const state = k_alloc(sizeof *state); \
                if (!state) return 0; \
                LZ4HC_init_internal(&state->internal_donotuse, 0); \
                return state; \
            }",
        ),
        (
            "external_borrowed_contract",
            "__SIZE_TYPE__ external_borrowed_contract(LZ4_stream_t *ctx) { \
                return d_len(&ctx->internal_donotuse); \
            }",
        ),
        (
            "scalar_union_member_borrowed",
            "__SIZE_TYPE__ scalar_union_member_borrowed(scalar_u_t *u) { \
                return d_len(&u->i); \
            }",
        ),
    ];
    for (name, body) in cases {
        let got = run(name, body);
        assert_eq!(got.status, AnalysisStatus::Safe, "{name}: {got:?}");
    }
}

#[test]
fn uaf_and_null_base_soundness_controls_are_never_safe() {
    if !clang_available() {
        return;
    }
    let uaf_formal = run(
        "uaf_formal",
        "void uaf_formal(LZ4_stream_t *ctx) { \
            k_free(ctx); \
            LZ4_prepareTable(&ctx->internal_donotuse, 0, 0); \
        }",
    );
    assert_eq!(
        uaf_formal.status,
        AnalysisStatus::Unknown,
        "uaf_formal: {uaf_formal:?}"
    );
    assert!(
        uaf_formal
            .diagnostics
            .iter()
            .any(|d| d.contains("UnknownAlias")),
        "uaf_formal: {uaf_formal:?}"
    );

    let uaf_local = run(
        "uaf_local",
        "void uaf_local(void) { \
            LZ4_streamHC_t *state = k_alloc(sizeof *state); \
            if (!state) return; \
            k_free(state); \
            LZ4HC_init_internal(&state->internal_donotuse, 0); \
        }",
    );
    assert_eq!(
        uaf_local.status,
        AnalysisStatus::Unsafe,
        "uaf_local: {uaf_local:?}"
    );
    assert!(
        uaf_local
            .diagnostics
            .iter()
            .any(|d| d.contains("UseAfterRelease")),
        "uaf_local: {uaf_local:?}"
    );

    let unchecked_alloc = run(
        "unchecked_alloc",
        "LZ4_streamHC_t *unchecked_alloc(void) { \
            LZ4_streamHC_t *state = k_alloc(sizeof *state); \
            LZ4HC_init_internal(&state->internal_donotuse, 0); \
            return state; \
        }",
    );
    assert_ne!(
        unchecked_alloc.status,
        AnalysisStatus::Safe,
        "unchecked_alloc: {unchecked_alloc:?}"
    );

    let null_base = run(
        "null_base",
        "void null_base(void) { \
            LZ4_stream_t *ctx = 0; \
            LZ4_prepareTable(&ctx->internal_donotuse, 0, 0); \
        }",
    );
    assert_ne!(
        null_base.status,
        AnalysisStatus::Safe,
        "null_base: {null_base:?}"
    );
}

#[test]
fn cast_punning_custody_and_uncontracted_controls_stay_refused() {
    if !clang_available() {
        return;
    }
    let refused = [
        (
            "cast_spelling_lz4_compresshc2",
            "void cast_spelling_lz4_compresshc2(void *p) { \
                LZ4_prepareTable(&((LZ4_stream_t *)p)->internal_donotuse, 0, 0); \
            }",
        ),
        (
            "outer_cast_spelling",
            "__SIZE_TYPE__ outer_cast_spelling(LZ4_stream_t *ctx) { \
                return d_len((const void *)&ctx->internal_donotuse); \
            }",
        ),
        (
            "punned_by_sibling_write",
            "void punned_by_sibling_write(LZ4_stream_t *ctx) { \
                ctx->table[0] = 0; \
                LZ4_prepareTable(&ctx->internal_donotuse, 0, 0); \
            }",
        ),
        (
            "punned_by_sibling_address",
            "void punned_by_sibling_address(LZ4_stream_t *ctx) { \
                (void)d_len(&ctx->table[0]); \
                LZ4_prepareTable(&ctx->internal_donotuse, 0, 0); \
            }",
        ),
        (
            "punned_by_whole_union_write",
            "void punned_by_whole_union_write(LZ4_stream_t *ctx, LZ4_stream_t other) { \
                *ctx = other; \
                LZ4_prepareTable(&ctx->internal_donotuse, 0, 0); \
            }",
        ),
        (
            "custody_bearing_sibling_arm",
            "__SIZE_TYPE__ custody_bearing_sibling_arm(ptr_u_t *u) { \
                return d_len(&u->n); \
            }",
        ),
        (
            "pointer_member_address",
            "__SIZE_TYPE__ pointer_member_address(ptr_u_t *u) { \
                return d_len(&u->name); \
            }",
        ),
        (
            "releasing_callee",
            "void releasing_callee(LZ4_stream_t *ctx) { \
                k_free(&ctx->internal_donotuse); \
            }",
        ),
        (
            "consuming_callee",
            "void consuming_callee(LZ4_stream_t *ctx) { \
                d_consume(&ctx->internal_donotuse); \
            }",
        ),
        (
            "uncontracted_callee",
            "void uncontracted_callee(LZ4_stream_t *ctx) { \
                unknown_ext(&ctx->internal_donotuse); \
            }",
        ),
        (
            "unknown_same_unit_callee",
            "void unknown_same_unit_callee(LZ4_stream_t *ctx) { \
                unknown_same_unit(&ctx->internal_donotuse); \
            }",
        ),
    ];
    for (name, body) in refused {
        let got = run(name, body);
        assert_eq!(got.status, AnalysisStatus::Unknown, "{name}: {got:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/k7_union_member_address_actual.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "k7_union_member_address_actual",
        "subject",
        "k7_union_member_address_actual",
        &verdict_lock::canonical_contracts_sha256(&[
            ("descriptor_generic.qv", DESCRIPTOR),
            ("derived_result_generic.qv", DERIVED),
        ]),
        &[
            (
                "lz4_union_member_address_actuals_are_admitted_at_borrowed_formals",
                lz4_union_member_address_actuals_are_admitted_at_borrowed_formals as fn(),
            ),
            (
                "uaf_and_null_base_soundness_controls_are_never_safe",
                uaf_and_null_base_soundness_controls_are_never_safe as fn(),
            ),
            (
                "cast_punning_custody_and_uncontracted_controls_stay_refused",
                cast_punning_custody_and_uncontracted_controls_stay_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/k7_union_member_address_actual.verdicts.lock"
    ));
}
