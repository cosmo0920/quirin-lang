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

//! Card OTEL-NULL-SHORT-CIRCUIT-FORMAL: integer-constant local tracking and
//! constant-decided loop-condition short-circuit prefix peeling in the null
//! walk (`clone_array` / `clone_kvlist` shapes and fail-closed negative
//! controls).
//!
//! Sizes are spelled `__SIZE_TYPE__` and the case enumeration is an
//! `unsigned int` typedef beside an untagged enum, so the fixtures read the
//! same under LP64 and LLP64 (`docs/development/windows-types.md`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

// `__SIZE_TYPE__` and the `unsigned int` case typedef: LLP64-stable spellings.
const DECLARATIONS: &str = "\
typedef struct ProtobufCMessage { const void *descriptor; unsigned n_unknown_fields; void *unknown_fields; } ProtobufCMessage;
typedef struct Opentelemetry__Proto__Common__V1__AnyValue Opentelemetry__Proto__Common__V1__AnyValue;
typedef struct Opentelemetry__Proto__Common__V1__ArrayValue Opentelemetry__Proto__Common__V1__ArrayValue;
typedef struct Opentelemetry__Proto__Common__V1__KeyValueList Opentelemetry__Proto__Common__V1__KeyValueList;
typedef struct Opentelemetry__Proto__Common__V1__KeyValue Opentelemetry__Proto__Common__V1__KeyValue;
typedef struct Opentelemetry__Proto__Collector__Metrics__V1__ExportMetricsServiceRequest Opentelemetry__Proto__Collector__Metrics__V1__ExportMetricsServiceRequest;
typedef unsigned int Opentelemetry__Proto__Common__V1__AnyValue__ValueCase;
enum {
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE__NOT_SET = 0,
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_STRING_VALUE = 1,
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_ARRAY_VALUE = 5,
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_KVLIST_VALUE = 6
};
enum {
  CMT_DECODE_OPENTELEMETRY_SUCCESS = 0,
  CMT_DECODE_OPENTELEMETRY_ALLOCATION_ERROR = 1
};
struct Opentelemetry__Proto__Common__V1__AnyValue {
  ProtobufCMessage base;
  Opentelemetry__Proto__Common__V1__AnyValue__ValueCase value_case;
  union {
    char *string_value;
    Opentelemetry__Proto__Common__V1__ArrayValue *array_value;
    Opentelemetry__Proto__Common__V1__KeyValueList *kvlist_value;
  };
};
struct Opentelemetry__Proto__Common__V1__ArrayValue {
  ProtobufCMessage base;
  __SIZE_TYPE__ n_values;
  Opentelemetry__Proto__Common__V1__AnyValue **values;
};
struct Opentelemetry__Proto__Common__V1__KeyValueList {
  ProtobufCMessage base;
  __SIZE_TYPE__ n_values;
  Opentelemetry__Proto__Common__V1__KeyValue **values;
};
struct Opentelemetry__Proto__Common__V1__KeyValue {
  ProtobufCMessage base;
  char *key;
  Opentelemetry__Proto__Common__V1__AnyValue *value;
};
struct Opentelemetry__Proto__Collector__Metrics__V1__ExportMetricsServiceRequest {
  ProtobufCMessage base;
  __SIZE_TYPE__ n_items;
  Opentelemetry__Proto__Common__V1__KeyValue **items;
};
typedef Opentelemetry__Proto__Collector__Metrics__V1__ExportMetricsServiceRequest Request;
typedef Opentelemetry__Proto__Common__V1__KeyValue KeyValue;
typedef Opentelemetry__Proto__Common__V1__AnyValue AnyValue;
typedef Opentelemetry__Proto__Common__V1__ArrayValue ArrayValue;
typedef Opentelemetry__Proto__Common__V1__KeyValueList KeyValueList;
struct cfl_array { int dummy; };
struct cfl_kvlist { int dummy; };
Request *opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(void *allocator, __SIZE_TYPE__ len, const unsigned char *data);
void opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__free_unpacked(Request *message, void *allocator);
int get_status(void);
void take_addr(int *p);
void touch(int value);
";

const RESOURCE: &str = "module contract;
extern fn opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(allocator: ptr<mut, u8>, len: usize, data: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(allocator);
    ensures normal resource_borrowed(len);
    ensures normal resource_borrowed(data);
    ensures normal resource_return_owned(nullable);
};
";

const WELLFORMED: &str = "module contract;
extern fn opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(allocator: ptr<mut, u8>, len: usize, data: ptr<const, u8>) -> ptr<mut, u8>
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

fn has_inferred_null_deref(row: &NullFunctionRow, formal: &str) -> bool {
    let needle = format!("quant null-deref #{formal}");
    row.scope.contains(&needle) || row.assumptions.iter().any(|a| a.contains(&needle))
}

#[test]
fn clone_array_and_clone_kvlist_infer_null_deref_and_callers_discharge() {
    if !clang_available() {
        return;
    }
    let source = "
static int clone_array_entry(struct cfl_array *target, AnyValue *source) {
  touch(source->value_case);
  return CMT_DECODE_OPENTELEMETRY_SUCCESS;
}

static int clone_array(struct cfl_array *target, ArrayValue *source) {
  int result;
  __SIZE_TYPE__ index;

  result = CMT_DECODE_OPENTELEMETRY_SUCCESS;

  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    result = clone_array_entry(target, source->values[index]);
  }

  return result;
}

static int clone_kvlist_entry(struct cfl_kvlist *target, KeyValue *source) {
  touch(source->value != 0);
  return CMT_DECODE_OPENTELEMETRY_SUCCESS;
}

static int clone_kvlist(struct cfl_kvlist *target, KeyValueList *source) {
  int result;
  __SIZE_TYPE__ index;

  result = CMT_DECODE_OPENTELEMETRY_SUCCESS;

  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    result = clone_kvlist_entry(target, source->values[index]);
  }

  return result;
}

int decode_caller(const unsigned char *bytes, __SIZE_TYPE__ size,
                  struct cfl_array *arr, struct cfl_kvlist *kv) {
  __SIZE_TYPE__ index;
  int rc = 0;
  Request *request = opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(0, size, bytes);
  if (request == 0) return -1;
  for (index = 0; index < request->n_items; index++) {
    KeyValue *item = request->items[index];
    if (item->value != 0) {
      if (item->value->value_case == OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_ARRAY_VALUE) {
        rc = clone_array(arr, item->value->array_value);
      } else if (item->value->value_case == OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_KVLIST_VALUE) {
        rc = clone_kvlist(kv, item->value->kvlist_value);
      }
    }
  }
  opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__free_unpacked(request, 0);
  return rc;
}

int forwarding_caller(struct cfl_array *arr, ArrayValue *maybe_null) {
  return clone_array(arr, maybe_null);
}
";
    let read = rows(
        source,
        &[
            "clone_array",
            "clone_kvlist",
            "decode_caller",
            "forwarding_caller",
        ],
        Some(WELLFORMED),
    );

    let clone_array = row(&read, "clone_array");
    assert_eq!(clone_array.verdict, "Safe", "{clone_array:#?}");
    assert!(
        has_inferred_null_deref(clone_array, "source"),
        "{clone_array:#?}"
    );

    let clone_kvlist = row(&read, "clone_kvlist");
    assert_eq!(clone_kvlist.verdict, "Safe", "{clone_kvlist:#?}");
    assert!(
        has_inferred_null_deref(clone_kvlist, "source"),
        "{clone_kvlist:#?}"
    );

    let decode_caller = row(&read, "decode_caller");
    assert_eq!(decode_caller.verdict, "Safe", "{decode_caller:#?}");

    // A caller that unconditionally forwards a formal propagates `quant null-deref`.
    let forwarding = row(&read, "forwarding_caller");
    assert_eq!(forwarding.verdict, "Safe", "{forwarding:#?}");
    assert!(
        has_inferred_null_deref(forwarding, "maybe_null"),
        "{forwarding:#?}"
    );
}

#[test]
fn conditional_caller_passing_unchecked_pointer_gets_call_precondition_candidate() {
    if !clang_available() {
        return;
    }
    let source = "
static int clone_array_len(ArrayValue *source) {
  int result;
  __SIZE_TYPE__ index;

  result = CMT_DECODE_OPENTELEMETRY_SUCCESS;

  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    result = get_status();
  }

  return result;
}

int unchecked_caller(int flag, ArrayValue *maybe_null) {
  if (flag) {
    return clone_array_len(maybe_null);
  }
  return 0;
}
";
    let read = rows(source, &["clone_array_len", "unchecked_caller"], None);

    let callee = row(&read, "clone_array_len");
    assert_eq!(callee.verdict, "Safe", "{callee:#?}");
    assert!(has_inferred_null_deref(callee, "source"), "{callee:#?}");

    let unchecked = row(&read, "unchecked_caller");
    assert_eq!(unchecked.verdict, "Unknown", "{unchecked:#?}");
    assert!(
        unchecked
            .checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome == "candidate"),
        "{unchecked:#?}"
    );
}

#[test]
fn init_decl_while_and_false_or_prefix_infer_null_deref() {
    if !clang_available() {
        return;
    }
    let source = "
int while_init(ArrayValue *source) {
  int result = CMT_DECODE_OPENTELEMETRY_SUCCESS;
  __SIZE_TYPE__ index = 0;
  while (result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values) {
    result = get_status();
    index++;
  }
  return result;
}

int false_or_prefix(ArrayValue *source) {
  int result = CMT_DECODE_OPENTELEMETRY_SUCCESS;
  __SIZE_TYPE__ index;
  for (index = 0;
       result != CMT_DECODE_OPENTELEMETRY_SUCCESS || index < source->n_values;
       index++) {
    result = get_status();
    if (result != 0) break;
  }
  return result;
}
";
    let read = rows(source, &["while_init", "false_or_prefix"], None);

    let while_init = row(&read, "while_init");
    assert_eq!(while_init.verdict, "Safe", "{while_init:#?}");
    assert!(
        has_inferred_null_deref(while_init, "source"),
        "{while_init:#?}"
    );

    let false_or = row(&read, "false_or_prefix");
    assert_eq!(false_or.verdict, "Safe", "{false_or:#?}");
    assert!(has_inferred_null_deref(false_or, "source"), "{false_or:#?}");
}

#[test]
fn negative_controls_do_not_infer_null_deref() {
    if !clang_available() {
        return;
    }
    let source = "
int non_matching_const(ArrayValue *source) {
  int result = CMT_DECODE_OPENTELEMETRY_ALLOCATION_ERROR;
  __SIZE_TYPE__ index;
  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    touch(result);
  }
  return result;
}

int mutated_by_call(ArrayValue *source) {
  int result = CMT_DECODE_OPENTELEMETRY_SUCCESS;
  __SIZE_TYPE__ index;
  result = get_status();
  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    touch(result);
  }
  return result;
}

int mutated_by_inc(ArrayValue *source) {
  int result = CMT_DECODE_OPENTELEMETRY_SUCCESS;
  __SIZE_TYPE__ index;
  result++;
  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    touch(result);
  }
  return result;
}

int address_taken_result(ArrayValue *source) {
  int result = CMT_DECODE_OPENTELEMETRY_SUCCESS;
  __SIZE_TYPE__ index;
  take_addr(&result);
  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    touch(result);
  }
  return result;
}

int volatile_result(ArrayValue *source) {
  volatile int result = CMT_DECODE_OPENTELEMETRY_SUCCESS;
  __SIZE_TYPE__ index;
  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    touch(result);
  }
  return result;
}

int conditional_assignment(ArrayValue *source, int flag) {
  int result = CMT_DECODE_OPENTELEMETRY_ALLOCATION_ERROR;
  __SIZE_TYPE__ index;
  if (flag) {
    result = CMT_DECODE_OPENTELEMETRY_SUCCESS;
  }
  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS && index < source->n_values;
       index++) {
    touch(result);
  }
  return result;
}

int short_circuit_or_true_lhs(ArrayValue *source) {
  int result = CMT_DECODE_OPENTELEMETRY_SUCCESS;
  __SIZE_TYPE__ index;
  for (index = 0;
       result == CMT_DECODE_OPENTELEMETRY_SUCCESS || index < source->n_values;
       index++) {
    result = get_status();
    if (result != 0) break;
  }
  return result;
}
";
    let functions = [
        "non_matching_const",
        "mutated_by_call",
        "mutated_by_inc",
        "address_taken_result",
        "volatile_result",
        "conditional_assignment",
        "short_circuit_or_true_lhs",
    ];
    let read = rows(source, &functions, None);
    for name in functions {
        let r = row(&read, name);
        assert_eq!(
            r.verdict, "Unknown",
            "negative control `{name}` must stay Unknown: {r:#?}"
        );
        assert!(
            !has_inferred_null_deref(r, "source"),
            "negative control `{name}` must not infer quant null-deref #source: {r:#?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/otel_null_short_circuit_formal.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "otel_null_short_circuit_formal",
        "each function analysed",
        "otel_null_short_circuit_formal",
        &verdict_lock::canonical_contracts_sha256(&[
            ("otel.qv", RESOURCE),
            ("otel_bounds.qv", WELLFORMED),
        ]),
        &[
            (
                "clone_array_and_clone_kvlist_infer_null_deref_and_callers_discharge",
                clone_array_and_clone_kvlist_infer_null_deref_and_callers_discharge as fn(),
            ),
            (
                "conditional_caller_passing_unchecked_pointer_gets_call_precondition_candidate",
                conditional_caller_passing_unchecked_pointer_gets_call_precondition_candidate
                    as fn(),
            ),
            (
                "init_decl_while_and_false_or_prefix_infer_null_deref",
                init_decl_while_and_false_or_prefix_infer_null_deref as fn(),
            ),
            (
                "negative_controls_do_not_infer_null_deref",
                negative_controls_do_not_infer_null_deref as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/otel_null_short_circuit_formal.verdicts.lock"
    ));
}
