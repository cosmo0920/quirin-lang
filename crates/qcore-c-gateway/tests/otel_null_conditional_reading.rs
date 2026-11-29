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

//! Card OTEL-PROTO-NULL-CONDITIONAL-READING (gateway rule 93): the null
//! property's conditional reading of protobuf-c messages on the reproduced
//! OpenTelemetry shapes (protoc-c 1.5 layouts: a repeated field `n_F`/`F`, a
//! oneof `O_case` with its anonymous union and `PREFIX__O_M` numbers, a
//! singular sub-message), each move beside its fail-closed refusal.
//!
//! The fixture declarations are trusted test assumptions, not library facts:
//! the unpack has an owned nullable result (its custody contract) and, where
//! a test says so, `ensures normal wellformed_result();` (the bounds clause
//! the provider crate states for the four OpenTelemetry unpacks). Sizes are
//! spelled `__SIZE_TYPE__` and the case enumeration is an `unsigned int`
//! typedef beside an untagged enum, so the fixture reads the same under
//! LLP64 (docs/development/windows-types.md).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const UNPACK: &str =
    "opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack";

// `__SIZE_TYPE__` and the `unsigned int` case typedef: LLP64-stable spellings.
const DECLARATIONS: &str = "\
typedef struct ProtobufCMessage { const void *descriptor; unsigned n_unknown_fields; void *unknown_fields; } ProtobufCMessage;
typedef struct Opentelemetry__Proto__Common__V1__AnyValue Opentelemetry__Proto__Common__V1__AnyValue;
typedef struct Opentelemetry__Proto__Common__V1__ArrayValue Opentelemetry__Proto__Common__V1__ArrayValue;
typedef struct Opentelemetry__Proto__Common__V1__KeyValue Opentelemetry__Proto__Common__V1__KeyValue;
typedef struct Opentelemetry__Proto__Collector__Metrics__V1__ExportMetricsServiceRequest Opentelemetry__Proto__Collector__Metrics__V1__ExportMetricsServiceRequest;
typedef unsigned int Opentelemetry__Proto__Common__V1__AnyValue__ValueCase;
enum {
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE__NOT_SET = 0,
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_STRING_VALUE = 1,
  OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_ARRAY_VALUE = 5
};
struct Opentelemetry__Proto__Common__V1__AnyValue {
  ProtobufCMessage base;
  Opentelemetry__Proto__Common__V1__AnyValue__ValueCase value_case;
  union {
    char *string_value;
    Opentelemetry__Proto__Common__V1__ArrayValue *array_value;
  };
};
struct Opentelemetry__Proto__Common__V1__ArrayValue {
  ProtobufCMessage base;
  __SIZE_TYPE__ n_values;
  Opentelemetry__Proto__Common__V1__AnyValue **values;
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
Request *opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(void *allocator, __SIZE_TYPE__ len, const unsigned char *data);
void opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__free_unpacked(Request *message, void *allocator);
void *calloc(__SIZE_TYPE__ count, __SIZE_TYPE__ size);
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
    analyze_null_c11(&unit, &functions, &resource(), &environment)
        .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
        .functions
}

fn row<'a>(rows: &'a [NullFunctionRow], function: &str) -> &'a NullFunctionRow {
    rows.iter()
        .find(|r| r.function == function)
        .unwrap_or_else(|| panic!("no row {function}"))
}

fn candidates(row: &NullFunctionRow) -> Vec<String> {
    row.checks
        .iter()
        .filter(|c| c.outcome == "candidate")
        .map(|c| format!("{}:{}", c.kind, c.subject))
        .collect()
}

const DECODE_LOOP: &str = "
int decode(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ index;
  Request *request = opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(0, size, bytes);
  if (request == 0) return -1;
  for (index = 0; index < request->n_items; index++) {
    KeyValue *item = request->items[index];
    touch(item->value != 0);
  }
  opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__free_unpacked(request, 0);
  return 0;
}
";

#[test]
fn an_element_below_the_tested_count_of_an_unpacked_message_is_non_null() {
    if !clang_available() {
        return;
    }
    let read = rows(DECODE_LOOP, &["decode"], Some(WELLFORMED));
    let decode = row(&read, "decode");
    assert_eq!(decode.verdict, "Safe", "{decode:#?}");
    let proofs = decode
        .checks
        .iter()
        .flat_map(|c| c.proofs.iter().cloned())
        .collect::<Vec<_>>();
    assert!(
        proofs.contains(&"result:wellformed:array".to_owned()),
        "{decode:#?}"
    );
    assert!(
        proofs.contains(&"result:wellformed:element".to_owned()),
        "{decode:#?}"
    );
    assert!(
        decode
            .assumptions
            .iter()
            .any(|a| a.starts_with("wellformed: ")),
        "{decode:#?}"
    );
    assert!(
        decode
            .contract_dependencies
            .contains(&format!("wellformed-result:{UNPACK}")),
        "{decode:#?}"
    );
}

#[test]
fn without_the_wellformed_result_clause_the_same_body_gains_nothing() {
    if !clang_available() {
        return;
    }
    let read = rows(DECODE_LOOP, &["decode"], None);
    let decode = row(&read, "decode");
    assert_eq!(decode.verdict, "Unknown", "{decode:#?}");
    assert_eq!(
        candidates(decode),
        vec![
            "element-access:request->items".to_owned(),
            "member-access:item".to_owned()
        ],
        "{decode:#?}"
    );
}

#[test]
fn a_write_to_the_index_or_into_the_message_forgets_the_fact() {
    if !clang_available() {
        return;
    }
    let index_written = "
int decode(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ index;
  Request *request = opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(0, size, bytes);
  if (request == 0) return -1;
  for (index = 0; index < request->n_items; index++) {
    index = index + 1;
    touch(request->items[index]->value != 0);
  }
  return 0;
}
";
    let read = rows(index_written, &["decode"], Some(WELLFORMED));
    assert_eq!(row(&read, "decode").verdict, "Unknown", "{read:#?}");
    let message_written = "
int decode(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ index;
  Request *request = opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(0, size, bytes);
  if (request == 0) return -1;
  request->n_items = 7;
  for (index = 0; index < request->n_items; index++) {
    touch(request->items[index]->value != 0);
  }
  return 0;
}
";
    let read = rows(message_written, &["decode"], Some(WELLFORMED));
    assert_eq!(row(&read, "decode").verdict, "Unknown", "{read:#?}");
}

#[test]
fn a_signed_index_compared_without_conversion_states_no_fact() {
    if !clang_available() {
        return;
    }
    let signed = "
int decode(const unsigned char *bytes, __SIZE_TYPE__ size) {
  int index;
  int count;
  Request *request = opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(0, size, bytes);
  if (request == 0) return -1;
  count = (int) request->n_items;
  for (index = 0; index < count; index++) {
    touch(request->items[index]->value != 0);
  }
  return 0;
}
";
    let read = rows(signed, &["decode"], Some(WELLFORMED));
    assert_eq!(row(&read, "decode").verdict, "Unknown", "{read:#?}");
    // A signed index the comparison converts to the count's unsigned type.
    let converted = "
int decode(const unsigned char *bytes, __SIZE_TYPE__ size) {
  int index;
  Request *request = opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(0, size, bytes);
  if (request == 0) return -1;
  for (index = 0; index < request->n_items; index++) {
    touch(request->items[index]->value != 0);
  }
  return 0;
}
";
    let read = rows(converted, &["decode"], Some(WELLFORMED));
    assert_eq!(row(&read, "decode").verdict, "Safe", "{read:#?}");
}

const SELECTED: &str = "
static int length(AnyValue *value) {
  if (value == 0) return 0;
  if (value->value_case == OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_ARRAY_VALUE) {
    touch(1);
    return (int) value->array_value->n_values;
  }
  return 0;
}
static int length_switch(AnyValue *value) {
  if (value == 0) return 0;
  switch (value->value_case) {
  case OPENTELEMETRY__PROTO__COMMON__V1__ANY_VALUE__VALUE_ARRAY_VALUE:
    return (int) value->array_value->n_values;
  default:
    return 0;
  }
}
static int unselected(AnyValue *value) {
  if (value == 0) return 0;
  return (int) value->array_value->n_values;
}
int decode(const unsigned char *bytes, __SIZE_TYPE__ size) {
  __SIZE_TYPE__ index;
  int total = 0;
  Request *request = opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(0, size, bytes);
  if (request == 0) return -1;
  for (index = 0; index < request->n_items; index++) {
    KeyValue *item = request->items[index];
    if (item->value != 0) {
      touch(0);
      total += item->value->value_case;
    }
    total += length(item->value) + length_switch(item->value) + unselected(item->value);
  }
  return total;
}
";

#[test]
fn a_oneof_member_under_its_tested_case_and_a_tested_present_sub_message_are_non_null() {
    if !clang_available() {
        return;
    }
    let read = rows(
        SELECTED,
        &["length", "length_switch", "unselected", "decode"],
        Some(WELLFORMED),
    );
    for function in ["length", "length_switch"] {
        let r = row(&read, function);
        assert_eq!(r.verdict, "Safe", "{r:#?}");
        assert!(
            r.scope.contains("inferred quant wellformed #value"),
            "{r:#?}"
        );
    }
    // The member read without its case test stays a candidate; its formal
    // gets no clause (its mark proved nothing).
    let unselected = row(&read, "unselected");
    assert_eq!(unselected.verdict, "Unknown", "{unselected:#?}");
    assert!(!unselected.scope.contains("wellformed"), "{unselected:#?}");
    // The presence fact survives the call (`item->value` after `touch`).
    let decode = row(&read, "decode");
    assert_eq!(decode.verdict, "Safe", "{decode:#?}");
    assert!(
        decode
            .checks
            .iter()
            .any(|c| c.proofs.contains(&"result:wellformed:present".to_owned())),
        "{decode:#?}"
    );
}

const CHAIN: &str = "
static int keys(KeyValue **items, __SIZE_TYPE__ count) {
  __SIZE_TYPE__ index;
  int total = 0;
  for (index = 0; index < count; index++) {
    total += items[index]->value != 0;
  }
  return total;
}
int decode(const unsigned char *bytes, __SIZE_TYPE__ size) {
  int total;
  Request *request = opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__unpack(0, size, bytes);
  if (request == 0) return -1;
  total = keys(request->items, request->n_items);
  return total;
}
";

#[test]
fn an_inferred_array_clause_is_kept_when_every_caller_discharges_it() {
    if !clang_available() {
        return;
    }
    let read = rows(CHAIN, &["keys", "decode"], Some(WELLFORMED));
    let keys = row(&read, "keys");
    assert_eq!(keys.verdict, "Safe", "{keys:#?}");
    assert!(
        keys.scope
            .contains("inferred quant wellformed #items[#count]"),
        "{keys:#?}"
    );
    let decode = row(&read, "decode");
    assert_eq!(decode.verdict, "Safe", "{decode:#?}");
    assert!(
        decode
            .checks
            .iter()
            .any(|c| c.subject.contains("quant wellformed #items[#count]") && c.outcome == "proved"),
        "{decode:#?}"
    );
    // A body that only hands the array on with its count (no loop) pairs
    // them too, so the chain through it keeps the callee's clause.
    let handed = CHAIN
        .replace(
            "int decode(",
            "static int hand(__SIZE_TYPE__ n, KeyValue **list) { return keys(list, n); }\nint decode(",
        )
        .replace(
            "keys(request->items, request->n_items)",
            "hand(request->n_items, request->items)",
        );
    let read = rows(&handed, &["keys", "hand", "decode"], Some(WELLFORMED));
    assert_eq!(row(&read, "keys").verdict, "Safe", "{read:#?}");
    let hand = row(&read, "hand");
    assert!(
        hand.scope.contains("inferred quant wellformed #list[#n]"),
        "{hand:#?}"
    );
}

#[test]
fn an_encoder_built_array_or_a_mismatched_count_removes_the_clause() {
    if !clang_available() {
        return;
    }
    // A second caller passes an array the body built: no mark, so the
    // clause is removed and the callee's elements stay candidates; no caller
    // gains a candidate.
    let encoder = format!(
        "{CHAIN}
int encode(void) {{
  KeyValue **items = calloc(2, sizeof(KeyValue *));
  if (items == 0) return -1;
  return keys(items, 2);
}}
"
    );
    let read = rows(&encoder, &["keys", "decode", "encode"], Some(WELLFORMED));
    let keys = row(&read, "keys");
    assert_eq!(keys.verdict, "Unknown", "{keys:#?}");
    assert!(!keys.scope.contains("wellformed"), "{keys:#?}");
    assert_eq!(row(&read, "decode").verdict, "Safe", "{read:#?}");
    assert!(
        !row(&read, "encode")
            .checks
            .iter()
            .any(|c| c.subject.contains("wellformed"))
    );
    // A count actual that is not the array's count discharges nothing.
    let mismatched = CHAIN.replace(
        "keys(request->items, request->n_items)",
        "keys(request->items, size)",
    );
    let read = rows(&mismatched, &["keys", "decode"], Some(WELLFORMED));
    assert_eq!(row(&read, "keys").verdict, "Unknown", "{read:#?}");
}

#[test]
fn a_declared_clause_is_an_obligation_of_every_caller() {
    if !clang_available() {
        return;
    }
    let declared = format!(
        "{WELLFORMED}
extern fn first_key(item: ptr<mut, u8>) -> i32
contract {{
    requires bounds_contract_v1;
    quant wellformed #item;
}};
"
    );
    let source = "
int first_key(KeyValue *item) {
  if (item == 0 || item->value == 0) return 0;
  return item->value->value_case;
}
int caller(void) {
  KeyValue *item = calloc(1, sizeof(KeyValue));
  if (item == 0) return 0;
  return first_key(item);
}
";
    let read = rows(source, &["first_key", "caller"], Some(&declared));
    let first = row(&read, "first_key");
    assert!(
        first.scope.contains("declared quant wellformed #item"),
        "{first:#?}"
    );
    let caller = row(&read, "caller");
    assert_eq!(caller.verdict, "Unknown", "{caller:#?}");
    assert!(
        candidates(caller)
            .iter()
            .any(|c| c.contains("declared `first_key` quant wellformed #item")),
        "{caller:#?}"
    );
}

#[test]
fn the_wellformed_clauses_parse_and_refuse_other_shapes() {
    let program = "module contract;
extern fn take(items: ptr<mut, u8>, count: usize) -> i32
contract {
    requires bounds_contract_v1;
    quant wellformed #items[#count];
};
";
    let loaded = bounds(program);
    let text = loaded.functions["take"]
        .clauses
        .iter()
        .map(|c| c.text.clone())
        .collect::<Vec<_>>();
    assert_eq!(text, vec!["quant wellformed #items[#count]".to_owned()]);
    for wrong in [
        "quant wellformed #count;",
        "quant wellformed #items[#items];",
        "quant wellformed items;",
    ] {
        let source = program.replace("quant wellformed #items[#count];", wrong);
        let error =
            load_bounds_contract_sources(&BTreeMap::from([("wrong.qv".to_owned(), source)]))
                .expect_err(wrong);
        assert!(error.contains("quant-wellformed"), "{wrong}: {error}");
    }
    let scalar_result = "module contract;
extern fn size(m: ptr<mut, u8>) -> usize
contract {
    requires bounds_contract_v1;
    ensures normal wellformed_result();
};
";
    let error = load_bounds_contract_sources(&BTreeMap::from([(
        "scalar.qv".to_owned(),
        scalar_result.to_owned(),
    )]))
    .expect_err("a scalar result");
    assert!(error.contains("wellformed-result-pointer"), "{error}");
}
