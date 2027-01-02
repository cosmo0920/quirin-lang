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

//! Card **W46-METRIC-TRACE-CALLBACK-PREMISES** — conformance controls for
//! `resource_callback_invoked` / `resource_callback_invoked_or_default`
//! (metric-logging helper patterns) and `resource_callback_table`
//! (trace-mpack helper patterns) in `legacy_callback_route.rs`.
//!
//! Positive controls verify that closed, contracted, custody-neutral callbacks
//! and unmutated automatic callback tables certify `Safe`. Negative controls
//! verify fail-closed refusal (`Unknown`) for missing callback premises,
//! uncontracted/effectful handlers, open callbacks, null without `or_default`,
//! body withdrawal (rule 13y), non-automatic (`static`/global) tables, mutated
//! or escaped tables, open table entries, and empty handler tables.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

/// LLP64-safe C declarations (`__SIZE_TYPE__` for `size_t`, no plain `long` at
/// contract positions, no `typedef enum`).
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
struct cmt_ctx { int level; };\n\
struct mpack_reader { size_t pos; };\n\
typedef void (*cmt_log_cb_t)(struct cmt_ctx *ctx, int level, const char *msg);\n\
typedef int (*mpack_handler_t)(struct mpack_reader *reader, void *opaque);\n\
struct mpack_dispatch_entry { const char *tag; mpack_handler_t handler; };\n\
void *malloc(size_t size);\n\
void free(void *ptr);\n\
void cmt_log_print_cb(struct cmt_ctx *ctx, int level, const char *msg, cmt_log_cb_t cb);\n\
void cmt_log_print_or_default(struct cmt_ctx *ctx, int level, const char *msg, cmt_log_cb_t cb);\n\
void cmt_log_print_uncontracted(struct cmt_ctx *ctx, int level, const char *msg, cmt_log_cb_t cb);\n\
int ctr_mpack_consume_table(struct mpack_reader *reader, struct mpack_dispatch_entry *table, void *opaque);\n\
int ctr_mpack_consume_uncontracted(struct mpack_reader *reader, struct mpack_dispatch_entry *table, void *opaque);\n\
void inspect_table(struct mpack_dispatch_entry *table);\n\
void neutral_log_cb(struct cmt_ctx *ctx, int level, const char *msg);\n\
void uncontracted_log_cb(struct cmt_ctx *ctx, int level, const char *msg);\n\
void effectful_log_cb(struct cmt_ctx *ctx, int level, const char *msg);\n\
int neutral_mpack_handler_a(struct mpack_reader *reader, void *opaque);\n\
int neutral_mpack_handler_b(struct mpack_reader *reader, void *opaque);\n\
int uncontracted_mpack_handler(struct mpack_reader *reader, void *opaque);\n\
int effectful_mpack_handler(struct mpack_reader *reader, void *opaque);\n";

const CONTRACTS: &str = "module contract;

extern fn malloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn free(ptr: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ptr, nullable);
    ensures normal resource_return_none();
};

extern fn cmt_log_print_cb(ctx: ptr<mut, u8>, level: i32, msg: ptr<const, u8>, cb: fnptr) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(msg);
    ensures normal resource_borrowed(cb);
    ensures normal resource_callback_invoked(cb, ctx, level, msg);
    ensures normal resource_return_none();
};

extern fn cmt_log_print_or_default(ctx: ptr<mut, u8>, level: i32, msg: ptr<const, u8>, cb: fnptr) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(msg);
    ensures normal resource_borrowed(cb);
    ensures normal resource_callback_invoked_or_default(cb, ctx, level, msg);
    ensures normal resource_return_none();
};

extern fn ctr_mpack_consume_table(reader: ptr<mut, u8>, table: ptr<mut, u8>, opaque: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(table);
    ensures normal resource_borrowed(opaque);
    ensures normal resource_callback_table(table, reader, opaque);
    ensures normal resource_return_none();
};

extern fn inspect_table(table: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(table);
    ensures normal resource_return_none();
};

extern fn neutral_log_cb(ctx: ptr<mut, u8>, level: i32, msg: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(msg);
    ensures normal resource_return_none();
};

extern fn effectful_log_cb(ctx: ptr<mut, u8>, level: i32, msg: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ctx, nonnull);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(msg);
    ensures normal resource_return_none();
};

extern fn neutral_mpack_handler_a(reader: ptr<mut, u8>, opaque: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(opaque);
    ensures normal resource_return_none();
};

extern fn neutral_mpack_handler_b(reader: ptr<mut, u8>, opaque: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(opaque);
    ensures normal resource_return_none();
};

extern fn effectful_mpack_handler(reader: ptr<mut, u8>, opaque: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(reader, nonnull);
    ensures normal resource_borrowed(opaque);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w46_metric_trace_callback_premises.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W46-METRIC-TRACE-CALLBACK-PREMISES test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        }
        | UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        other => panic!("expected an analyzable summary: {other:?}"),
    }
}

fn analyze(body: &str, entry: &str) -> LegacyFunctionSummary {
    let source = format!("{PRELUDE}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    program(&result)
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"))
        .clone()
}

fn unsupported(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

fn assert_unknown_with(summary: &LegacyFunctionSummary, expected_reason: &str) {
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "expected Unknown ({expected_reason}), got {:?}: {:?}",
        summary.status,
        summary.diagnostics
    );
    let reasons = unsupported(summary);
    assert!(
        reasons.iter().any(|text| text.contains(expected_reason)),
        "expected unsupported diagnostic containing `{expected_reason}`, got {reasons:?}"
    );
}

#[test]
fn metric_logging_synchronous_callback_positive_controls_certify_safe() {
    if !clang_available() {
        return;
    }
    let closed_neutral = analyze(
        "void f(struct cmt_ctx *ctx) { cmt_log_print_cb(ctx, 1, \"ok\", neutral_log_cb); }",
        "f",
    );
    assert_eq!(
        closed_neutral.status,
        AnalysisStatus::Safe,
        "closed neutral metric callback must certify Safe: {:?}",
        closed_neutral.diagnostics
    );

    let null_default = analyze(
        "void f(struct cmt_ctx *ctx) { cmt_log_print_or_default(ctx, 1, \"ok\", (cmt_log_cb_t)0); }",
        "f",
    );
    assert_eq!(
        null_default.status,
        AnalysisStatus::Safe,
        "null actual under resource_callback_invoked_or_default must certify Safe: {:?}",
        null_default.diagnostics
    );
}

#[test]
fn metric_logging_synchronous_callback_negative_controls_fail_closed() {
    if !clang_available() {
        return;
    }
    // Missing callback premise (uncontracted helper).
    let missing = analyze(
        "void f(struct cmt_ctx *ctx) { cmt_log_print_uncontracted(ctx, 1, \"ok\", neutral_log_cb); }",
        "f",
    );
    assert_eq!(
        missing.status,
        AnalysisStatus::Unknown,
        "uncontracted metric logging helper must fail closed: {:?}",
        missing.diagnostics
    );

    // Open callback actual (formal parameter without forwarding).
    let open = analyze(
        "void f(struct cmt_ctx *ctx, cmt_log_cb_t cb) { cmt_log_print_cb(ctx, 1, \"ok\", cb); }",
        "f",
    );
    assert_unknown_with(&open, "callback-undecided");

    // Null callback actual without `or_default`.
    let null_strict = analyze(
        "void f(struct cmt_ctx *ctx) { cmt_log_print_cb(ctx, 1, \"ok\", (cmt_log_cb_t)0); }",
        "f",
    );
    assert_unknown_with(&null_strict, "callback-undecided");

    // Uncontracted callback candidate.
    let uncontracted = analyze(
        "void f(struct cmt_ctx *ctx) { cmt_log_print_cb(ctx, 1, \"ok\", uncontracted_log_cb); }",
        "f",
    );
    assert_unknown_with(&uncontracted, "callback-uncontracted");

    // Effectful callback candidate (releases borrowed context).
    let effectful = analyze(
        "void f(struct cmt_ctx *ctx) { cmt_log_print_cb(ctx, 1, \"ok\", effectful_log_cb); }",
        "f",
    );
    assert_unknown_with(&effectful, "callback-effectful");

    // Rule 13y body withdrawal: defining body violates its declared clause.
    let withdrawn = analyze(
        "void cmt_log_print_cb(struct cmt_ctx *ctx, int level, const char *msg, cmt_log_cb_t cb) {\n\
             cb = neutral_log_cb;\n\
             cb(ctx, level, msg);\n\
         }\n\
         void f(struct cmt_ctx *ctx) { cmt_log_print_cb(ctx, 1, \"ok\", neutral_log_cb); }",
        "f",
    );
    assert_unknown_with(&withdrawn, "callback-withdrawn");
}

#[test]
fn trace_mpack_callback_table_positive_control_certifies_safe() {
    if !clang_available() {
        return;
    }
    let ok = analyze(
        "int f(struct mpack_reader *r, void *opaque) {\n\
             struct mpack_dispatch_entry table[] = {\n\
                 { \"trace\", neutral_mpack_handler_a },\n\
                 { \"span\", neutral_mpack_handler_b },\n\
                 { (const char *)0, (mpack_handler_t)0 }\n\
             };\n\
             return ctr_mpack_consume_table(r, table, opaque);\n\
         }",
        "f",
    );
    assert_eq!(
        ok.status,
        AnalysisStatus::Safe,
        "automatic unmutated callback table with neutral handlers must certify Safe: {:?}",
        ok.diagnostics
    );
}

#[test]
fn trace_mpack_callback_table_negative_controls_fail_closed() {
    if !clang_available() {
        return;
    }
    // Missing table premise (uncontracted mpack helper).
    let missing = analyze(
        "int f(struct mpack_reader *r, void *opaque) {\n\
             struct mpack_dispatch_entry table[] = {\n\
                 { \"trace\", neutral_mpack_handler_a }\n\
             };\n\
             return ctr_mpack_consume_uncontracted(r, table, opaque);\n\
         }",
        "f",
    );
    assert_eq!(
        missing.status,
        AnalysisStatus::Unknown,
        "uncontracted trace-mpack helper must fail closed: {:?}",
        missing.diagnostics
    );

    // Non-automatic `static` callback table.
    let static_table = analyze(
        "int f(struct mpack_reader *r, void *opaque) {\n\
             static struct mpack_dispatch_entry table[] = {\n\
                 { \"trace\", neutral_mpack_handler_a }\n\
             };\n\
             return ctr_mpack_consume_table(r, table, opaque);\n\
         }",
        "f",
    );
    assert_unknown_with(&static_table, "callback-undecided");

    // File-scope / global callback table.
    let global_table = analyze(
        "struct mpack_dispatch_entry g_table[] = {\n\
             { \"trace\", neutral_mpack_handler_a }\n\
         };\n\
         int f(struct mpack_reader *r, void *opaque) {\n\
             return ctr_mpack_consume_table(r, g_table, opaque);\n\
         }",
        "f",
    );
    assert_unknown_with(&global_table, "callback-undecided");

    // Mutated local automatic callback table.
    let mutated = analyze(
        "int f(struct mpack_reader *r, void *opaque) {\n\
             struct mpack_dispatch_entry table[] = {\n\
                 { \"trace\", neutral_mpack_handler_a }\n\
             };\n\
             table[0].handler = neutral_mpack_handler_b;\n\
             return ctr_mpack_consume_table(r, table, opaque);\n\
         }",
        "f",
    );
    assert_unknown_with(&mutated, "callback-undecided");

    // Escaped / otherwise-referenced local automatic callback table.
    let escaped = analyze(
        "int f(struct mpack_reader *r, void *opaque) {\n\
             struct mpack_dispatch_entry table[] = {\n\
                 { \"trace\", neutral_mpack_handler_a }\n\
             };\n\
             inspect_table(table);\n\
             return ctr_mpack_consume_table(r, table, opaque);\n\
         }",
        "f",
    );
    assert_unknown_with(&escaped, "callback-undecided");

    // Table containing an uncontracted handler.
    let uncontracted = analyze(
        "int f(struct mpack_reader *r, void *opaque) {\n\
             struct mpack_dispatch_entry table[] = {\n\
                 { \"trace\", neutral_mpack_handler_a },\n\
                 { \"bad\", uncontracted_mpack_handler }\n\
             };\n\
             return ctr_mpack_consume_table(r, table, opaque);\n\
         }",
        "f",
    );
    assert_unknown_with(&uncontracted, "callback-uncontracted");

    // Table containing an effectful handler.
    let effectful = analyze(
        "int f(struct mpack_reader *r, void *opaque) {\n\
             struct mpack_dispatch_entry table[] = {\n\
                 { \"trace\", neutral_mpack_handler_a },\n\
                 { \"drop\", effectful_mpack_handler }\n\
             };\n\
             return ctr_mpack_consume_table(r, table, opaque);\n\
         }",
        "f",
    );
    assert_unknown_with(&effectful, "callback-effectful");

    // Table containing an open (non-designator) handler entry.
    let open_entry = analyze(
        "int f(struct mpack_reader *r, void *opaque, mpack_handler_t h) {\n\
             struct mpack_dispatch_entry table[] = {\n\
                 { \"trace\", neutral_mpack_handler_a },\n\
                 { \"dyn\", h }\n\
             };\n\
             return ctr_mpack_consume_table(r, table, opaque);\n\
         }",
        "f",
    );
    assert_unknown_with(&open_entry, "callback-undecided");

    // Table with no handlers (all null/scalar).
    let empty = analyze(
        "int f(struct mpack_reader *r, void *opaque) {\n\
             struct mpack_dispatch_entry table[] = {\n\
                 { \"empty\", (mpack_handler_t)0 }\n\
             };\n\
             return ctr_mpack_consume_table(r, table, opaque);\n\
         }",
        "f",
    );
    assert_unknown_with(&empty, "callback-undecided");
}
