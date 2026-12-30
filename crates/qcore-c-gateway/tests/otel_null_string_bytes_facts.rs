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

//! Card **OTEL-NULL-STRING-BYTES-FACTS**: the null walk reads the OTP block's
//! `otp_string_nonnull` (singular and selected-oneof `string` members are
//! never NULL on an unpacked message) and `otp_bytes_data_iff_length`
//! (`ProtobufCBinaryData.data` is non-NULL when `len > 0`) through the
//! well-formed mark, beside fail-closed negative controls (unguarded `data`,
//! mutated/reassigned field, unmarked message, non-positive length guard,
//! unselected oneof, repeated string/bytes).
//!
//! Sizes are spelled `__SIZE_TYPE__` and enumerations use an `unsigned int`
//! typedef beside an untagged enum for LLP64 parity
//! (`docs/development/windows-types.md`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const UNPACK: &str =
    "opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack";

const DECLARATIONS: &str = "\
typedef struct ProtobufCMessage { const void *descriptor; unsigned n_unknown_fields; void *unknown_fields; } ProtobufCMessage;
typedef struct ProtobufCBinaryData { __SIZE_TYPE__ len; unsigned char *data; } ProtobufCBinaryData;
typedef struct Opentelemetry__Proto__Common__V1__AnyValue Opentelemetry__Proto__Common__V1__AnyValue;
typedef struct Opentelemetry__Proto__Common__V1__KeyValue Opentelemetry__Proto__Common__V1__KeyValue;
typedef struct Opentelemetry__Proto__Trace__V1__Span Opentelemetry__Proto__Trace__V1__Span;
typedef struct Opentelemetry__Proto__Collector__Trace__V1__ExportTraceServiceRequest Opentelemetry__Proto__Collector__Trace__V1__ExportTraceServiceRequest;
typedef unsigned int Opentelemetry__Proto__Common__V1__AnyValue__ValueCase;
enum {
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE__NOT_SET = 0,
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_STRING_VALUE = 1,
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_BYTES_VALUE = 7
};
struct Opentelemetry__Proto__Common__V1__AnyValue {
  ProtobufCMessage base;
  Opentelemetry__Proto__Common__V1__AnyValue__ValueCase value_case;
  union {
    char *string_value;
    ProtobufCBinaryData bytes_value;
  };
};
struct Opentelemetry__Proto__Common__V1__KeyValue {
  ProtobufCMessage base;
  char *key;
  Opentelemetry__Proto__Common__V1__AnyValue *value;
};
struct Opentelemetry__Proto__Trace__V1__Span {
  ProtobufCMessage base;
  ProtobufCBinaryData trace_id;
  ProtobufCBinaryData span_id;
  char *name;
  __SIZE_TYPE__ n_tags;
  char **tags;
  __SIZE_TYPE__ n_blobs;
  ProtobufCBinaryData *blobs;
  __SIZE_TYPE__ n_attributes;
  Opentelemetry__Proto__Common__V1__KeyValue **attributes;
};
struct Opentelemetry__Proto__Collector__Trace__V1__ExportTraceServiceRequest {
  ProtobufCMessage base;
  __SIZE_TYPE__ n_spans;
  Opentelemetry__Proto__Trace__V1__Span **spans;
};
typedef Opentelemetry__Proto__Collector__Trace__V1__ExportTraceServiceRequest Request;
typedef Opentelemetry__Proto__Trace__V1__Span Span;
typedef Opentelemetry__Proto__Common__V1__KeyValue KeyValue;
typedef Opentelemetry__Proto__Common__V1__AnyValue AnyValue;
Request *opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(void *allocator, __SIZE_TYPE__ len, const unsigned char *data);
void opentelemetry__proto__collector__trace__v1__export_trace_service_request__free_unpacked(Request *message, void *allocator);
void *calloc(__SIZE_TYPE__ count, __SIZE_TYPE__ size);
void touch(int value);
";

const RESOURCE: &str = "module contract;
extern fn opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(allocator: ptr<mut, u8>, len: usize, data: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(allocator);
    ensures normal resource_borrowed(len);
    ensures normal resource_borrowed(data);
    ensures normal resource_return_owned(nullable);
};
";

const WELLFORMED: &str = "module contract;
extern fn opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(allocator: ptr<mut, u8>, len: usize, data: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal wellformed_result();
};
";

fn resource() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "otel.qv".to_owned(),
        RESOURCE.to_owned(),
    )]))
    .expect("the fixture resource contracts load")
}

fn bounds(text: &str) -> BoundsContracts {
    load_bounds_contract_sources(&BTreeMap::from([(
        "otel_bounds.qv".to_owned(),
        text.to_owned(),
    )]))
    .expect("the fixture bounds contracts load")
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

fn rows(source: &str, functions: &[&str], clauses: Option<&str>) -> Vec<NullFunctionRow> {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = functions
        .iter()
        .map(|f| (*f).to_owned())
        .collect::<Vec<_>>();
    let environment = match clauses {
        Some(text) => bounds(text),
        None => BoundsContracts::default(),
    };
    let rows = analyze_null_c11(&unit, &functions, &resource(), &environment)
        .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
        .functions;
    for row in &rows {
        record_row(&text, row);
    }
    rows
}

/// Reports one analysed function to the lock replay.
fn record_row(source: &str, row: &NullFunctionRow) {
    verdict_lock::record_running_case(
        &format!("// function: {}\n{source}", row.function),
        row.verdict,
        row.checks
            .iter()
            .map(|check| check.outcome.to_string())
            .collect(),
    );
}

fn row<'a>(rows: &'a [NullFunctionRow], function: &str) -> &'a NullFunctionRow {
    rows.iter()
        .find(|r| r.function == function)
        .unwrap_or_else(|| panic!("no row {function}"))
}

#[test]
fn unpacked_singular_and_oneof_string_derefs_are_safe() {
    if !clang_available() {
        return;
    }
    let source = "
static int read_any(AnyValue *value) {
  if (value == 0) return 0;
  if (value->value_case == OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_STRING_VALUE) {
    touch(0);
    return (int) value->string_value[0];
  }
  return 0;
}
static int read_any_switch(AnyValue *value) {
  if (value == 0) return 0;
  switch (value->value_case) {
  case OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_STRING_VALUE:
    return (int) *value->string_value;
  default:
    return 0;
  }
}
int decode_strings(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  __SIZE_TYPE__ j;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    acc += (int) *span->name;
    for (j = 0; j < span->n_attributes; j++) {
      KeyValue *kv = span->attributes[j];
      acc += (int) kv->key[0];
      acc += read_any(kv->value) + read_any_switch(kv->value);
    }
  }
  opentelemetry__proto__collector__trace__v1__export_trace_service_request__free_unpacked(req, 0);
  return acc;
}
";
    let read = rows(
        source,
        &["read_any", "read_any_switch", "decode_strings"],
        Some(WELLFORMED),
    );
    for func in ["read_any", "read_any_switch", "decode_strings"] {
        let r = row(&read, func);
        assert_eq!(r.verdict, "Safe", "{r:#?}");
        let proofs = r
            .checks
            .iter()
            .flat_map(|c| c.proofs.iter().cloned())
            .collect::<Vec<_>>();
        assert!(
            proofs.contains(&"result:wellformed:string".to_owned()),
            "{r:#?}"
        );
        assert!(
            r.assumptions.iter().any(|a| a.starts_with("wellformed: ")),
            "{r:#?}"
        );
    }
    let decode = row(&read, "decode_strings");
    assert!(
        decode
            .contract_dependencies
            .contains(&format!("wellformed-result:{UNPACK}")),
        "{decode:#?}"
    );
}

#[test]
fn length_guarded_bytes_data_derefs_are_safe() {
    if !clang_available() {
        return;
    }
    let source = "
static int read_bytes_any(AnyValue *value) {
  if (value == 0) return 0;
  if (value->value_case == OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_BYTES_VALUE) {
    if (value->bytes_value.len > 0) {
      touch(0);
      return (int) value->bytes_value.data[0];
    }
  }
  return 0;
}
int decode_bytes(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  __SIZE_TYPE__ k;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    if (span->trace_id.len > 0) {
      touch(0);
      acc += (int) span->trace_id.data[0];
    }
    if (span->trace_id.len != 0) {
      acc += (int) *span->trace_id.data;
    }
    if (span->trace_id.len >= 1) {
      acc += (int) span->trace_id.data[0];
    }
    if (span->trace_id.len == 16) {
      acc += (int) span->trace_id.data[0];
    }
    if (span->span_id.len) {
      acc += (int) span->span_id.data[0];
    }
    for (k = 0; k < span->span_id.len; k++) {
      acc += (int) span->span_id.data[k];
    }
    if (span->trace_id.len == 0) {
      continue;
    }
    acc += (int) span->trace_id.data[0];
    for (k = 0; k < span->n_attributes; k++) {
      acc += read_bytes_any(span->attributes[k]->value);
    }
  }
  return acc;
}
";
    let read = rows(
        source,
        &["read_bytes_any", "decode_bytes"],
        Some(WELLFORMED),
    );
    for func in ["read_bytes_any", "decode_bytes"] {
        let r = row(&read, func);
        assert_eq!(r.verdict, "Safe", "{r:#?}");
        let proofs = r
            .checks
            .iter()
            .flat_map(|c| c.proofs.iter().cloned())
            .collect::<Vec<_>>();
        assert!(
            proofs.contains(&"result:wellformed:bytes-data".to_owned()),
            "{r:#?}"
        );
    }
}

fn candidates(row: &NullFunctionRow) -> Vec<String> {
    row.checks
        .iter()
        .filter(|c| c.outcome == "candidate")
        .map(|c| format!("{}:{}", c.kind, c.subject))
        .collect()
}

#[test]
fn unguarded_bytes_data_deref_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "
int unguarded_bytes(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    acc += (int) span->trace_id.data[0];
  }
  return acc;
}
int unselected_oneof_string(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  __SIZE_TYPE__ j;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    for (j = 0; j < span->n_attributes; j++) {
      KeyValue *kv = span->attributes[j];
      if (kv->value != 0) {
        acc += (int) *kv->value->string_value;
      }
    }
  }
  return acc;
}
int unselected_oneof_bytes(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  __SIZE_TYPE__ j;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    for (j = 0; j < span->n_attributes; j++) {
      KeyValue *kv = span->attributes[j];
      if (kv->value != 0 && kv->value->bytes_value.len > 0) {
        acc += (int) kv->value->bytes_value.data[0];
      }
    }
  }
  return acc;
}
";
    let read = rows(
        source,
        &[
            "unguarded_bytes",
            "unselected_oneof_string",
            "unselected_oneof_bytes",
        ],
        Some(WELLFORMED),
    );
    assert_eq!(
        row(&read, "unguarded_bytes").verdict,
        "Unknown",
        "{read:#?}"
    );
    assert_eq!(
        candidates(row(&read, "unguarded_bytes")),
        vec!["element-access:span->trace_id.data".to_owned()],
        "{read:#?}"
    );
    assert_eq!(
        row(&read, "unselected_oneof_string").verdict,
        "Unknown",
        "{read:#?}"
    );
    assert_eq!(
        candidates(row(&read, "unselected_oneof_string")),
        vec!["dereference:kv->value->.string_value".to_owned()],
        "{read:#?}"
    );
    assert_eq!(
        row(&read, "unselected_oneof_bytes").verdict,
        "Unknown",
        "{read:#?}"
    );
    assert_eq!(
        candidates(row(&read, "unselected_oneof_bytes")),
        vec!["element-access:kv->value->.bytes_value.data".to_owned()],
        "{read:#?}"
    );
}

#[test]
fn non_positive_length_guards_stay_unknown() {
    if !clang_available() {
        return;
    }
    let source = "
int eq_zero(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    if (span->trace_id.len == 0) {
      acc += (int) span->trace_id.data[0];
    }
  }
  return acc;
}
int le_zero(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    if (span->trace_id.len <= 0) {
      acc += (int) span->trace_id.data[0];
    }
  }
  return acc;
}
int ge_zero(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    if (span->trace_id.len >= 0) {
      acc += (int) span->trace_id.data[0];
    }
  }
  return acc;
}
int lt_sixteen(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    if (span->trace_id.len < 16) {
      acc += (int) span->trace_id.data[0];
    }
  }
  return acc;
}
";
    let read = rows(
        source,
        &["eq_zero", "le_zero", "ge_zero", "lt_sixteen"],
        Some(WELLFORMED),
    );
    for func in ["eq_zero", "le_zero", "ge_zero", "lt_sixteen"] {
        let r = row(&read, func);
        assert_eq!(r.verdict, "Unknown", "{func}: {r:#?}");
        assert_eq!(
            candidates(r),
            vec!["element-access:span->trace_id.data".to_owned()],
            "{func}: {r:#?}"
        );
    }
}

#[test]
fn mutated_or_reassigned_fields_and_unmarked_messages_stay_unknown() {
    if !clang_available() {
        return;
    }
    let source = "
int mutated_string(const unsigned char *bytes, __SIZE_TYPE__ size, char *other) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    span->name = other;
    acc += (int) *span->name;
  }
  return acc;
}
int reassigned_local_string(const unsigned char *bytes, __SIZE_TYPE__ size, char *other) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    char *s = req->spans[i]->name;
    s = other;
    acc += (int) *s;
  }
  return acc;
}
int mutated_bytes_data(const unsigned char *bytes, __SIZE_TYPE__ size, unsigned char *other) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    if (span->trace_id.len > 0) {
      span->trace_id.data = other;
      acc += (int) span->trace_id.data[0];
    }
  }
  return acc;
}
int mutated_bytes_len(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    span->trace_id.len = 4;
    if (span->trace_id.len > 0) {
      acc += (int) span->trace_id.data[0];
    }
  }
  return acc;
}
int unmarked_allocated(void) {
  Span *span = calloc(1, sizeof(Span));
  if (span == 0) return -1;
  int acc = (int) *span->name;
  if (span->trace_id.len > 0) {
    acc += (int) span->trace_id.data[0];
  }
  return acc;
}
int repeated_string_and_bytes(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  __SIZE_TYPE__ j;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    for (j = 0; j < span->n_tags; j++) {
      acc += (int) *span->tags[j];
    }
    for (j = 0; j < span->n_blobs; j++) {
      if (span->blobs[j].len > 0) {
        acc += (int) span->blobs[j].data[0];
      }
    }
  }
  return acc;
}
";
    let read = rows(
        source,
        &[
            "mutated_string",
            "reassigned_local_string",
            "mutated_bytes_data",
            "mutated_bytes_len",
            "unmarked_allocated",
            "repeated_string_and_bytes",
        ],
        Some(WELLFORMED),
    );
    for func in [
        "mutated_string",
        "reassigned_local_string",
        "mutated_bytes_data",
        "mutated_bytes_len",
        "unmarked_allocated",
        "repeated_string_and_bytes",
    ] {
        assert_eq!(row(&read, func).verdict, "Unknown", "{func}: {read:#?}");
    }

    // Without the `wellformed_result` clause, the unpacked message gains nothing.
    let without_clause = "
int no_clause(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ i;
  int acc = 0;
  Request *req = opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack(0, size, bytes);
  if (req == 0) return -1;
  for (i = 0; i < req->n_spans; i++) {
    Span *span = req->spans[i];
    acc += (int) *span->name;
    if (span->trace_id.len > 0) {
      acc += (int) span->trace_id.data[0];
    }
  }
  return acc;
}
";
    let read = rows(without_clause, &["no_clause"], None);
    assert_eq!(row(&read, "no_clause").verdict, "Unknown", "{read:#?}");
}

/// Every case above, replayed and pinned by
/// `locks/otel_null_string_bytes_facts.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "otel_null_string_bytes_facts",
        "each function analysed",
        "otel_null_string_bytes_facts",
        &verdict_lock::canonical_contracts_sha256(&[
            ("otel.qv", RESOURCE),
            ("otel_bounds.qv", WELLFORMED),
        ]),
        &[
            (
                "unpacked_singular_and_oneof_string_derefs_are_safe",
                unpacked_singular_and_oneof_string_derefs_are_safe as fn(),
            ),
            (
                "length_guarded_bytes_data_derefs_are_safe",
                length_guarded_bytes_data_derefs_are_safe as fn(),
            ),
            (
                "unguarded_bytes_data_deref_stays_unknown",
                unguarded_bytes_data_deref_stays_unknown as fn(),
            ),
            (
                "non_positive_length_guards_stay_unknown",
                non_positive_length_guards_stay_unknown as fn(),
            ),
            (
                "mutated_or_reassigned_fields_and_unmarked_messages_stay_unknown",
                mutated_or_reassigned_fields_and_unmarked_messages_stay_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/otel_null_string_bytes_facts.verdicts.lock"
    ));
}
