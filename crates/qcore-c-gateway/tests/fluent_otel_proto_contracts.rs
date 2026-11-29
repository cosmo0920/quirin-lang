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

//! Card OTEL-PROTO-PHASE-B1: the shipped `quirin-provider-fluent-otel-proto`
//! declarations, read by the gateway as written. An `__unpack` result is an
//! owned, nullable message: released by `__free_unpacked` it is Safe, never
//! released it is a leak (Unsafe), released twice Unsafe, handed to an
//! undeclared callee Unknown — never Safe without its release. An `__init` of
//! memory the function holds moves no custody.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyProgramSummary, ResourceContracts, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/host_abi.rs"]
mod host_abi;

const GENERATED: &str = include_str!(
    "../../../providers/quirin-provider-fluent-otel-proto/contracts/fluent_otel_proto/generated.qv"
);
const RUNTIME: &str = include_str!(
    "../../../providers/quirin-provider-fluent-otel-proto/contracts/fluent_otel_proto/runtime.qv"
);
const LIBC_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");

const UNPACK: &str =
    "opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack";
const FREE: &str =
    "opentelemetry__proto__collector__trace__v1__export_trace_service_request__free_unpacked";
const INIT: &str = "opentelemetry__proto__trace__v1__span__init";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "fluent_otel_proto/generated.qv".to_owned(),
            GENERATED.to_owned(),
        ),
        (
            "fluent_otel_proto/runtime.qv".to_owned(),
            RUNTIME.to_owned(),
        ),
        ("libc/memory.qv".to_owned(), LIBC_MEMORY.to_owned()),
    ]))
    .expect("the crate's modules load with libc's")
}

// The lexical ABI checker reads this prelude and does not expand
// `__SIZE_TYPE__`: the host's own `size_t` spelling (LLP64 notice).
fn prelude() -> String {
    format!(
        "{}typedef struct R R;\n\
         typedef struct S S;\n\
         R *{UNPACK}(void *allocator, size_t len, const unsigned char *data);\n\
         void {FREE}(R *message, void *allocator);\n\
         void {INIT}(S *message);\n\
         void *calloc(size_t count, size_t size);\n\
         void mystery(R *message);\n",
        host_abi::size_t_declaration!()
    )
}

fn analyse(entry: &str, body: &str) -> LegacyProgramSummary {
    let source = format!(
        "{}{}",
        prelude(),
        body.replace("UNPACK", UNPACK)
            .replace("FREE", FREE)
            .replace("INIT", INIT)
    );
    analyze_legacy_c_translation_unit(&source, entry, &contracts()).expect("the fixture tokenizes")
}

fn status(entry: &str, body: &str) -> AnalysisStatus {
    let summary = analyse(entry, body);
    summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("{entry} analysed: {summary:?}"))
        .status
}

#[test]
fn the_declared_set_loads_and_states_its_shapes() {
    let loaded = contracts();
    for name in [UNPACK, FREE, INIT, "protobuf_c_message_unpack"] {
        assert!(loaded.contract(name).is_some(), "{name} is declared");
    }
    assert_eq!(GENERATED.matches("\nextern fn ").count(), 78);
    assert_eq!(RUNTIME.matches("\nextern fn ").count(), 4);
}

#[test]
fn an_unpack_result_released_by_free_unpacked_is_safe() {
    let body = "void a(const unsigned char *d, size_t n) { R *m; m = UNPACK(0, n, d); \
                if (!m) { return; } FREE(m, 0); }";
    assert_eq!(status("a", body), AnalysisStatus::Safe);
}

#[test]
fn an_unpack_result_never_released_is_never_safe() {
    let leak = "void b(const unsigned char *d, size_t n) { R *m; m = UNPACK(0, n, d); \
                if (!m) { return; } }";
    assert_eq!(status("b", leak), AnalysisStatus::Unsafe);
    let twice = "void c(const unsigned char *d, size_t n) { R *m; m = UNPACK(0, n, d); \
                 if (!m) { return; } FREE(m, 0); FREE(m, 0); }";
    assert_eq!(status("c", twice), AnalysisStatus::Unsafe);
    let handed = "void e(const unsigned char *d, size_t n) { R *m; m = UNPACK(0, n, d); \
                  if (!m) { return; } mystery(m); FREE(m, 0); }";
    assert_ne!(status("e", handed), AnalysisStatus::Safe);
}

#[test]
fn an_init_of_held_memory_moves_no_custody() {
    let body = "S *f(void) { S *s; s = calloc(1, 64); if (!s) { return 0; } INIT(s); return s; }";
    assert_eq!(status("f", body), AnalysisStatus::Safe);
    let lost = "void g(void) { S *s; s = calloc(1, 64); if (!s) { return; } INIT(s); }";
    assert_eq!(status("g", lost), AnalysisStatus::Unsafe);
}

// ---------------------------------------------------------------------------
// Card NULL-COUNT-GUARD, round 1 probe: the null property's reading of the
// protocol's conditional facts at base `1c948fa14`, on protobuf-c-like
// messages unpacked by the shipped `__unpack` declaration. Each fact (an
// element below a tested count, a member under a tested case) and each near
// miss (an encoder-built message, a write between the test and the read, a
// loop whose body calls before the read, an index bounded by another field's
// count, a case tested against the wrong number) is a candidate. These
// shapes have no protoc-c message record (no `ProtobufCMessage base`), so
// rule 93 gives them no mark and they stay candidates; rule 93's own
// fixtures are `otel_null_conditional_reading.rs`.

mod conditional_reading_probe {
    use qcore_c_gateway::legacy_c::C11TranslationUnit;
    use qcore_c_gateway::null_deref::{NullFunctionRow, analyze_null_c11};
    use qcore_contract::bounds_contract::BoundsContracts;

    use super::{FREE, UNPACK, contracts};

    /// protobuf-c 1.5's generated shapes: a request with a repeated message
    /// field (`n_spans`, `spans`) and a second count (`n_links`), an element
    /// with a singular sub-message (`attrs`), and a value with a oneof
    /// (`value_case`, member `kvlist_value` of field number 6).
    const SHAPES: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef unsigned int ValueCase;
typedef struct KvList { void *base; size_t n_values; void **values; } KvList;
typedef struct AnyValue { void *base; ValueCase value_case;
  union { char *string_value; KvList *kvlist_value; }; } AnyValue;
typedef struct Span { void *base; KvList *attrs; AnyValue *value; } Span;
typedef struct R { void *base; size_t n_spans; Span **spans; size_t n_links; } R;
void FREE_NAME(R *message, void *allocator);
R *UNPACK_NAME(void *allocator, size_t len, const unsigned char *data);
void *calloc(size_t count, size_t size);
int sink(void *p);
";

    fn rows(body: &str) -> Vec<NullFunctionRow> {
        if qcore_c_gateway::clang_command().is_err() {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid"
            );
            return Vec::new();
        }
        let text = format!(
            "{}\n{}\n",
            SHAPES
                .replace("FREE_NAME", FREE)
                .replace("UNPACK_NAME", UNPACK),
            body.replace("UNPACK", UNPACK).replace("FREE", FREE)
        );
        let unit = C11TranslationUnit {
            source: &text,
            ..Default::default()
        };
        analyze_null_c11(
            &unit,
            &["subject".to_owned()],
            &contracts(),
            &BoundsContracts::default(),
        )
        .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
        .functions
    }

    /// The row's verdict and the outcome of each check whose subject is
    /// `subject` (None when Clang is unavailable).
    fn outcome_of(body: &str, subject: &str) -> Option<(String, Vec<&'static str>)> {
        let rows = rows(body);
        let row = rows.first()?;
        let found = row
            .checks
            .iter()
            .filter(|c| c.subject == subject)
            .map(|c| c.outcome)
            .collect::<Vec<_>>();
        assert!(!found.is_empty(), "{subject} is checked: {row:?}");
        Some((row.verdict.to_owned(), found))
    }

    fn pinned_candidate(body: &str, subject: &str) {
        let Some((verdict, found)) = outcome_of(body, subject) else {
            return;
        };
        assert_eq!(found, vec!["candidate"], "{subject} in {body}");
        assert_eq!(verdict, "Unknown");
    }

    const ELEMENT: &str = "int subject(const unsigned char *d, size_t n) { size_t i; int r = 0; \
        R *m = UNPACK(0, n, d); if (m == 0) { return -1; } \
        for (i = 0; i < m->n_spans; i++) { r += m->spans[i]->attrs != 0; } \
        FREE(m, 0); return r; }";

    #[test]
    fn base_an_element_below_its_tested_count_is_a_candidate() {
        pinned_candidate(ELEMENT, "m->spans");
        pinned_candidate(ELEMENT, "m->spans[i]");
    }

    #[test]
    fn base_the_unpack_result_under_its_null_test_is_proved() {
        let Some((_, found)) = outcome_of(ELEMENT, "m") else {
            return;
        };
        assert!(found.iter().all(|o| *o == "proved"), "{found:?}");
    }

    #[test]
    fn base_a_member_under_its_tested_case_is_a_candidate() {
        let body = "int subject(const unsigned char *d, size_t n) { int r = 0; AnyValue *v; \
            R *m = UNPACK(0, n, d); if (m == 0 || m->n_spans == 0 || m->spans == 0) { return -1; } \
            if (m->spans[0] != 0 && m->spans[0]->value != 0) { v = m->spans[0]->value; \
            if (v->value_case == 6) { r = (int) v->kvlist_value->n_values; } } \
            FREE(m, 0); return r; }";
        pinned_candidate(body, "v->.kvlist_value");
    }

    #[test]
    fn base_near_misses_are_candidates() {
        // An encoder-built message: never unpacked.
        let encoder = "int subject(void) { size_t i; int r = 0; R *m = calloc(1, sizeof(R)); \
            if (m == 0) { return -1; } \
            for (i = 0; i < m->n_spans; i++) { r += m->spans[i] != 0; } return r; }";
        pinned_candidate(encoder, "m->spans");
        // A write to the count between the test and the read.
        let write = "int subject(const unsigned char *d, size_t n) { int r = 0; \
            R *m = UNPACK(0, n, d); if (m == 0) { return -1; } \
            if (0 < m->n_spans) { m->n_spans = 9; r = m->spans[0] != 0; } FREE(m, 0); return r; }";
        pinned_candidate(write, "m->spans");
        // A loop whose body calls between the bound and the read.
        let call = "int subject(const unsigned char *d, size_t n) { size_t i; int r = 0; \
            R *m = UNPACK(0, n, d); if (m == 0) { return -1; } \
            for (i = 0; i < m->n_spans; i++) { sink(m); r += m->spans[i] != 0; } \
            FREE(m, 0); return r; }";
        pinned_candidate(call, "m->spans");
        // An index bounded by another field's count.
        let other = "int subject(const unsigned char *d, size_t n) { size_t i; int r = 0; \
            R *m = UNPACK(0, n, d); if (m == 0) { return -1; } \
            for (i = 0; i < m->n_links; i++) { r += m->spans[i] != 0; } FREE(m, 0); return r; }";
        pinned_candidate(other, "m->spans");
        // A case tested against the wrong number (a formal, not unpacked).
        let wrong = "int subject(AnyValue *v) { if (v->value_case == 5) { \
            return (int) v->kvlist_value->n_values; } return 0; }";
        pinned_candidate(wrong, "v->.kvlist_value");
    }

    // Gateway rule 105: a count guard read under a positive count. The shape
    // of ctraces' `ctr_span_set_links` and `span_set_events`: an array
    // formal and its count formal, `if (n > 0 && p == NULL) return;`, then
    // `p[i]` below `i < n`. The facts live on variables a call cannot write.

    fn proved(body: &str, subject: &str) {
        let Some((verdict, found)) = outcome_of(body, subject) else {
            return;
        };
        assert!(
            found.iter().all(|o| *o == "proved"),
            "{subject}: {found:?} in {body}"
        );
        assert_eq!(verdict, "Safe");
    }

    const GUARDED: &str = "int subject(size_t n, Span **links) { int i; int r = 0; \
        if (n > 0 && links == 0) { return -1; } \
        for (i = 0; i < n; i++) { sink(0); r += links[i] != 0; } return r; }";

    #[test]
    fn rule_105_a_guarded_array_below_a_positive_count_is_proved() {
        proved(GUARDED, "links");
        // The nested form: `if (n > 0) { if (p == NULL) return; }`.
        let nested = "int subject(size_t n, Span **links) { size_t i; int r = 0; \
            if (n != 0) { if (links == 0) { return -1; } } \
            for (i = 0; i < n; i++) { r += links[i] != 0; } return r; }";
        proved(nested, "links");
        // A positive count tested directly.
        let direct = "int subject(size_t n, Span **links) { \
            if (n > 0 && links == 0) { return -1; } if (n) { return links[0] != 0; } return 0; }";
        proved(direct, "links");
        // The derived fact is the pointer's own: a later write to the count
        // does not undo it (the next iteration's test derives it again).
        let in_loop = "int subject(size_t n, Span **links) { size_t i; int r = 0; \
            if (n > 0 && links == 0) { return -1; } \
            for (i = 0; i < n; i++) { n = 7; r += links[i] != 0; } return r; }";
        proved(in_loop, "links");
    }

    #[test]
    fn rule_105_near_misses_stay_candidates() {
        // A write to the count between the guard and the bound.
        let count_written = "int subject(size_t n, Span **links) { size_t i; int r = 0; \
            if (n > 0 && links == 0) { return -1; } n = n + 1; \
            for (i = 0; i < n; i++) { r += links[i] != 0; } return r; }";
        pinned_candidate(count_written, "links");
        // A write to the pointer.
        let pointer_written = "int subject(size_t n, Span **links, Span **other) { size_t i; \
            int r = 0; if (n > 0 && links == 0) { return -1; } links = other; \
            for (i = 0; i < n; i++) { r += links[i] != 0; } return r; }";
        pinned_candidate(pointer_written, "links");
        // A signed count: `i < n` does not give `n > 0`.
        let signed = "int subject(int n, Span **links) { int i; int r = 0; \
            if (n > 0 && links == 0) { return -1; } \
            for (i = -1; i < n; i++) { r += links[0] != 0; } return r; }";
        pinned_candidate(signed, "links");
        // A count whose address is taken: a call may write it.
        let taken = "int subject(size_t n, Span **links) { size_t i; int r = 0; \
            if (n > 0 && links == 0) { return -1; } sink(&n); \
            for (i = 0; i < n; i++) { r += links[i] != 0; } return r; }";
        pinned_candidate(taken, "links");
        // `i <= n` holds with `n == 0`.
        let at_most = "int subject(size_t n, Span **links) { size_t i; int r = 0; \
            if (n > 0 && links == 0) { return -1; } \
            for (i = 0; i <= n; i++) { r += links[0] != 0; } return r; }";
        pinned_candidate(at_most, "links");
        // The guard names another count.
        let other_count = "int subject(size_t m, size_t n, Span **links) { size_t i; int r = 0; \
            if (m > 0 && links == 0) { return -1; } \
            for (i = 0; i < n; i++) { r += links[i] != 0; } return r; }";
        pinned_candidate(other_count, "links");
        // No guard at all.
        let unguarded = "int subject(size_t n, Span **links) { size_t i; int r = 0; \
            for (i = 0; i < n; i++) { r += links[i] != 0; } return r; }";
        let Some((_, found)) = outcome_of(unguarded, "links") else {
            return;
        };
        assert!(!found.contains(&"proved"), "{found:?}");
    }
}

// ---------------------------------------------------------------------------
// Card NULL-COUNT-GUARD (rule 105 beside rule 93): the overlap. A
// `T **` array formal paired with its count formal, guarded by
// `if (count > 0 && items == NULL) return 0;`, read below `index < count`.
// Rule 93 marks `items` (`quant wellformed #items[#count]`, inferred when the
// caller hands it an unpacked message's array) and proves the element base
// from the mark; rule 105 must defer to it on a marked pointer and prove the
// same base only where no mark is held (the caller passes an array it built).

mod rule_93_overlap {
    use std::collections::BTreeMap;

    use qcore_c_gateway::legacy_c::C11TranslationUnit;
    use qcore_c_gateway::null_deref::{NullFunctionRow, analyze_null_c11};
    use qcore_contract::bounds_contract::load_bounds_contract_sources;

    use super::contracts;

    const UNPACK: &str =
        "opentelemetry__proto__collector__trace__v1__export_trace_service_request__unpack";

    // protoc-c 1.5's shapes, `__SIZE_TYPE__` sizes (LLP64 notice).
    const SHAPES: &str = "\
typedef struct ProtobufCMessage { const void *descriptor; unsigned n_unknown_fields; void *unknown_fields; } ProtobufCMessage;
typedef struct Opentelemetry__Proto__Common__V1__KeyValue { ProtobufCMessage base; char *key; void *value; } KeyValue;
typedef struct Opentelemetry__Proto__Collector__Trace__V1__ExportTraceServiceRequest {
  ProtobufCMessage base; __SIZE_TYPE__ n_items; KeyValue **items; } Request;
Request *UNPACK_NAME(void *allocator, __SIZE_TYPE__ len, const unsigned char *data);
void *calloc(__SIZE_TYPE__ count, __SIZE_TYPE__ size);
";

    const WELLFORMED: &str = "module contract;
extern fn UNPACK_NAME(allocator: ptr<mut, u8>, len: usize, data: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal wellformed_result();
};
";

    const KEYS: &str = "
static int keys(KeyValue **items, __SIZE_TYPE__ count) {
  __SIZE_TYPE__ index;
  int total = 0;
  if (count > 0 && items == 0) return 0;
  for (index = 0; index < count; index++) {
    total += items[index] != 0;
  }
  return total;
}
";

    const UNPACKED: &str = "
int decode(const unsigned char *bytes, __SIZE_TYPE__ size) {
  Request *request = UNPACK_NAME(0, size, bytes);
  if (request == 0) return -1;
  return keys(request->items, request->n_items);
}
";

    const BUILT: &str = "
int build(__SIZE_TYPE__ n) {
  KeyValue **items = calloc(n, sizeof(KeyValue *));
  return keys(items, n);
}
";

    pub(super) fn rows(body: &str, functions: &[&str]) -> Vec<NullFunctionRow> {
        if qcore_c_gateway::clang_command().is_err() {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid"
            );
            return Vec::new();
        }
        let text = format!("{}\n{}\n", SHAPES, body).replace("UNPACK_NAME", UNPACK);
        let unit = C11TranslationUnit {
            source: &text,
            ..Default::default()
        };
        let bounds = load_bounds_contract_sources(&BTreeMap::from([(
            "otel_bounds.qv".to_owned(),
            WELLFORMED.replace("UNPACK_NAME", UNPACK),
        )]))
        .expect("the fixture bounds contracts load");
        let functions = functions
            .iter()
            .map(|f| (*f).to_owned())
            .collect::<Vec<_>>();
        analyze_null_c11(&unit, &functions, &contracts(), &bounds)
            .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
            .functions
    }

    /// The `items` element-access checks of `keys`: (outcome, proofs).
    /// One check's outcome and proofs.
    type Judged = (String, Vec<String>);

    fn keys_base(body: &str) -> Option<(NullFunctionRow, Vec<Judged>)> {
        let caller = if body.contains("int decode") {
            "decode"
        } else {
            "build"
        };
        let rows = rows(&format!("{KEYS}{body}"), &["keys", caller]);
        let row = rows.into_iter().find(|r| r.function == "keys")?;
        let found = row
            .checks
            .iter()
            .filter(|c| c.kind == "element-access" && c.subject == "items")
            .map(|c| (c.outcome.to_owned(), c.proofs.clone()))
            .collect::<Vec<_>>();
        assert!(!found.is_empty(), "{row:#?}");
        Some((row, found))
    }

    /// Rule 105 defers to rule 93 on a marked base: the check is rule 93's
    /// (its well-formed premise listed), not the count guard's alone.
    #[test]
    fn a_marked_base_is_rule_93s() {
        let Some((row, found)) = keys_base(UNPACKED) else {
            return;
        };
        assert!(
            row.scope
                .contains("inferred quant wellformed #items[#count]"),
            "{row:#?}"
        );
        assert_eq!(row.verdict, "Safe", "{row:#?}");
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, "proved");
        assert_ne!(
            found[0].1,
            vec!["tested:10".to_owned(), "tested:11".to_owned()],
            "{found:?}"
        );
        assert!(
            row.assumptions.iter().any(|a| a.starts_with("wellformed:")),
            "{row:#?}"
        );
    }

    /// An array the caller built carries no mark: rule 105 alone reads it.
    #[test]
    fn an_unmarked_base_is_proved_by_rule_105() {
        let Some((row, found)) = keys_base(BUILT) else {
            return;
        };
        assert_eq!(row.scope, "unconditional", "{row:#?}");
        assert_eq!(row.verdict, "Safe");
        assert_eq!(
            found,
            vec![(
                "proved".to_owned(),
                vec!["tested:10".to_owned(), "tested:11".to_owned()]
            )]
        );
    }
}
