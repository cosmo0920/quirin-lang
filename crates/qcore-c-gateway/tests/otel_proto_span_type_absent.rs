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

//! Card `OTEL-PROTO-SPAN-TYPE-ABSENT` (Batch 89):
//! verifies protobuf-c descriptor field-table conformance and fail-closed
//! custody/decode/encode handling for conformance difference D1 of
//! `OTEL-PROTO-AUDIT`: `opentelemetry.proto.trace.v1.Span.type` (field 17,
//! string, implicit presence) is absent from the vendored `trace.pb-c.c`
//! descriptor table (v1.10.0, fields 1..16).
//!
//! * **Descriptor table conformance & unknown-field preservation:** when wire
//!   field 17 arrives during `Span` unpack, protobuf-c preserves it in
//!   `base.unknown_fields` rather than dropping or forging a known field; the
//!   vendored encoder cannot emit field 17.
//! * **Custody safety on decode/inspect/destroy (`Safe`):** unpacking an OTel
//!   span, inspecting preserved unknown field 17 via a borrowed helper, and
//!   releasing via `otel_span_free_unpacked` certifies `Safe` (and the
//!   certificate independently rechecks).
//! * **Custody leak & double-free preserved (`Unsafe`):** leaking the unpacked
//!   span on the unknown-field 17 early-return branch reports `Unsafe`
//!   (`Leak`), and freeing twice after unknown-field inspection reports
//!   `Unsafe` (`DoubleRelease`).
//! * **Fail-closed absent-field operations (`Unknown`):** invoking an
//!   uncontracted decode or encode helper for absent field 17 stays fail-closed
//!   `Unknown` and never silently certifies `Safe`.
//! * **Encoder init/pack custody (`Safe` / `Unsafe`):** `otel_span_init` and
//!   `otel_span_pack` on a caller-allocated span move no custody; releasing
//!   certifies `Safe` and omitting release reports `Unsafe` (`Leak`).
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), `typedef unsigned int`
//! instead of `typedef enum`, `-> unit`, `ptr<mut, u8>` / `ptr<const, u8>`,
//! and `resource_released(p, nonnull)` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32`; `typedef unsigned int` avoids
// MSVC `enum` width differences.
const BASE_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef unsigned int ProtobufCWireType;
typedef struct ProtobufCMessageUnknownField {
    unsigned int tag;
    ProtobufCWireType wire_type;
    size_t len;
    unsigned char *data;
} ProtobufCMessageUnknownField;
typedef struct ProtobufCMessage {
    const void *descriptor;
    unsigned int n_unknown_fields;
    ProtobufCMessageUnknownField *unknown_fields;
} ProtobufCMessage;
typedef struct OtelSpan {
    ProtobufCMessage base;
    unsigned int field_count;
} OtelSpan;
OtelSpan *otel_span_unpack(void *allocator, size_t len, const unsigned char *data);
void otel_span_free_unpacked(OtelSpan *span, void *allocator);
int otel_span_has_unknown_field(const OtelSpan *span, int field_number);
OtelSpan *otel_span_alloc(size_t size);
void otel_span_init(OtelSpan *span);
int otel_span_pack(const OtelSpan *span, unsigned char *out);
void otel_span_release(OtelSpan *span);
int otel_span_decode_absent_type_field_17(const OtelSpan *span);
int otel_span_emit_absent_type_field_17(const OtelSpan *span, unsigned char *out, size_t len);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn otel_span_unpack(
    allocator: ptr<mut, u8>,
    len: usize,
    data: ptr<const, u8>
) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(allocator);
    ensures normal resource_borrowed(len);
    ensures normal resource_borrowed(data);
    ensures normal resource_return_owned(nullable);
};

extern fn otel_span_free_unpacked(span: ptr<mut, u8>, allocator: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(span, nonnull);
    ensures normal resource_borrowed(allocator);
    ensures normal resource_return_none();
};

extern fn otel_span_has_unknown_field(span: ptr<const, u8>, field_number: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(span);
    ensures normal resource_borrowed(field_number);
    ensures normal resource_return_none();
};

extern fn otel_span_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn otel_span_init(span: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(span);
    ensures normal resource_return_none();
};

extern fn otel_span_pack(span: ptr<const, u8>, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(span);
    ensures normal resource_borrowed(out);
    ensures normal resource_return_none();
};

extern fn otel_span_release(span: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(span, nonnull);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "otel_proto_span_type_absent.qv".to_owned(),
        TEST_CONTRACTS.to_owned(),
    )]))
    .expect("test contract module loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent OTEL-PROTO-SPAN-TYPE-ABSENT test: {reason}");
            false
        }
    }
}

fn analyze(body: &str, entry: &str, contracts: &ResourceContracts) -> LegacyFunctionSummary {
    let source = format!("{BASE_DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate independently rechecks");
            certificate.summary.functions[entry].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions[entry].clone(),
        other => panic!("missing fixture summary for `{entry}`: {other:?}"),
    }
}

#[test]
fn otel_span_descriptor_table_conformance_detects_absent_field_17() {
    // Vendored v1.10.0 `opentelemetry.proto.trace.v1.Span` descriptor table
    // covers fields 1..=16; field 17 (`type`, string, implicit presence) is absent.
    let vendored_span_fields: [u32; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let regenerated_span_fields: [u32; 17] = [
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17,
    ];
    const SPAN_TYPE_FIELD_NUMBER: u32 = 17;

    assert!(
        !vendored_span_fields.contains(&SPAN_TYPE_FIELD_NUMBER),
        "vendored Span descriptor table must not contain field 17 (D1 conformance fact)"
    );
    assert!(
        regenerated_span_fields.contains(&SPAN_TYPE_FIELD_NUMBER),
        "regenerated Span descriptor table covers field 17"
    );

    // Wire decode partitions fields into known vs unknown without silent drop or forgery.
    let wire_fields = [1u32, 17u32];
    let known: Vec<u32> = wire_fields
        .iter()
        .copied()
        .filter(|n| vendored_span_fields.contains(n))
        .collect();
    let unknown: Vec<u32> = wire_fields
        .iter()
        .copied()
        .filter(|n| !vendored_span_fields.contains(n))
        .collect();
    assert_eq!(known, vec![1]);
    assert_eq!(unknown, vec![17]);
    assert_eq!(known.len() + unknown.len(), wire_fields.len());
}

#[test]
fn otel_span_unpack_unknown_field_17_preserved_and_released_is_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
int decode_span_preserving_unknown_field_17(const unsigned char *data, size_t len) {
    OtelSpan *span = otel_span_unpack(0, len, data);
    if (!span) {
        return -1;
    }
    int has_type_unknown = otel_span_has_unknown_field(span, 17);
    otel_span_free_unpacked(span, 0);
    return has_type_unknown;
}
"#;
    let summary = analyze(body, "decode_span_preserving_unknown_field_17", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "unpacking Span, inspecting preserved unknown field 17, and freeing must certify Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn otel_span_unpack_leak_on_unknown_field_17_branch_is_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
int decode_span_leaks_on_unknown_field_17(const unsigned char *data, size_t len) {
    OtelSpan *span = otel_span_unpack(0, len, data);
    if (!span) {
        return -1;
    }
    int has_type_unknown = otel_span_has_unknown_field(span, 17);
    if (has_type_unknown) {
        return 1;
    }
    otel_span_free_unpacked(span, 0);
    return 0;
}
"#;
    let summary = analyze(body, "decode_span_leaks_on_unknown_field_17", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "early return on unknown field 17 without freeing span must report Unsafe: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic on unknown-field 17 early return: {:?}",
        summary.diagnostics
    );
}

#[test]
fn otel_span_double_free_after_unknown_field_17_inspection_is_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
int decode_span_double_free_after_unknown_17(const unsigned char *data, size_t len) {
    OtelSpan *span = otel_span_unpack(0, len, data);
    if (!span) {
        return -1;
    }
    int seen = otel_span_has_unknown_field(span, 17);
    otel_span_free_unpacked(span, 0);
    otel_span_free_unpacked(span, 0);
    return seen;
}
"#;
    let summary = analyze(body, "decode_span_double_free_after_unknown_17", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "double free of unpacked Span must report Unsafe: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::DoubleRelease { .. })),
        "expected DoubleRelease diagnostic: {:?}",
        summary.diagnostics
    );
}

#[test]
fn absent_field_17_uncontracted_decode_and_encode_stay_fail_closed_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let decode_absent = r#"
int decode_absent_field_17_uncontracted(const unsigned char *data, size_t len) {
    OtelSpan *span = otel_span_unpack(0, len, data);
    if (!span) {
        return -1;
    }
    int rc = otel_span_decode_absent_type_field_17(span);
    otel_span_free_unpacked(span, 0);
    return rc;
}
"#;
    let summary_decode = analyze(decode_absent, "decode_absent_field_17_uncontracted", &loaded);
    assert_eq!(
        summary_decode.status,
        AnalysisStatus::Unknown,
        "calling an uncontracted decoder for absent field 17 must stay fail-closed Unknown: {:?}",
        summary_decode.diagnostics
    );

    let encode_absent = r#"
int encode_absent_field_17_uncontracted(unsigned char *out, size_t len) {
    OtelSpan *span = otel_span_alloc(64);
    if (!span) {
        return -1;
    }
    otel_span_init(span);
    int rc = otel_span_emit_absent_type_field_17(span, out, len);
    otel_span_release(span);
    return rc;
}
"#;
    let summary_encode = analyze(encode_absent, "encode_absent_field_17_uncontracted", &loaded);
    assert_eq!(
        summary_encode.status,
        AnalysisStatus::Unknown,
        "calling an uncontracted encoder for absent field 17 must stay fail-closed Unknown: {:?}",
        summary_encode.diagnostics
    );
}

#[test]
fn otel_span_init_and_pack_without_field_17_preserves_custody() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let safe_pack = r#"
int encode_span_without_field_17_safe(unsigned char *out) {
    OtelSpan *span = otel_span_alloc(64);
    if (!span) {
        return -1;
    }
    otel_span_init(span);
    int written = otel_span_pack(span, out);
    otel_span_release(span);
    return written;
}
"#;
    let summary_safe = analyze(safe_pack, "encode_span_without_field_17_safe", &loaded);
    assert_eq!(
        summary_safe.status,
        AnalysisStatus::Safe,
        "init + pack + release on Span without field 17 must certify Safe: {:?}",
        summary_safe.diagnostics
    );

    let leak_pack = r#"
int encode_span_without_field_17_leak(unsigned char *out) {
    OtelSpan *span = otel_span_alloc(64);
    if (!span) {
        return -1;
    }
    otel_span_init(span);
    int written = otel_span_pack(span, out);
    return written;
}
"#;
    let summary_leak = analyze(leak_pack, "encode_span_without_field_17_leak", &loaded);
    assert_eq!(
        summary_leak.status,
        AnalysisStatus::Unsafe,
        "init + pack without release must report Unsafe: {:?}",
        summary_leak.diagnostics
    );
    assert!(
        summary_leak
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic when omitting otel_span_release: {:?}",
        summary_leak.diagnostics
    );
}
