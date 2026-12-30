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

//! Card **OUT-PARAM-ON-RETURN-INIT** (gateway rule 123, contract
//! specification §C04.13.3): a return-correlated write
//! (`resource_on_return(OP, K, resource_written(p))`) initializes `x` at
//! `f(..., &x, ...)` only on a branch whose condition proves the relation.
//!
//! Each case is one translation unit whose function `subject` the source
//! review reads. Its row is `Safe` when the review leaves no observation and
//! `Unknown` otherwise; the row and every observation's message are pinned by
//! `locks/out_param_on_return_init.verdicts.lock`. The admitted cases are the
//! Fluent Bit shapes the card measured; every control keeps the refusal.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;

const FIXTURE: &str = include_str!("fixtures/contracts/written_on_return.qv");

/// The callees' C prototypes and the sinks every case shares (LLP64-clean:
/// no plain `long`, sizes spelled by the compiler's own macros).
const DECLARATIONS: &str = r#"
int wr_read_u64(void *reader, unsigned long long *out);
int wr_get_content(void *ch, char **buf, __SIZE_TYPE__ *size);
int wr_read_all(int fd, unsigned long long *out);
int wr_to_explicit(void *m, double **bounds, __SIZE_TYPE__ *n);
int wr_plain(void *reader, unsigned long long *out);
typedef char *sds_t;
int wr_take_string(void *reader, sds_t *out);
int cmp(const char *a, const char *b);
void destroy(sds_t p);
int other(void);
void sink_u64(unsigned long long v);
void sink_ptr(char *p);
void sink_size(__SIZE_TYPE__ n);
"#;

fn admitted() -> Vec<(&'static str, &'static str)> {
    vec![
        // `unpack_metric_ts`: `if (result == SUCCESS) use(timestamp)`.
        (
            "if_success_use",
            "int subject(void *rd) { unsigned long long v; int r; \
             r = wr_read_u64(rd, &v); if (r == 0) { sink_u64(v); } return r; }",
        ),
        // `unpack_metric_value`: the constant on the left, inside `&&`.
        (
            "constant_left_in_and",
            "int subject(void *rd, int flag) { unsigned long long v; int r; \
             r = wr_read_u64(rd, &v); if (0 == r && flag) { sink_u64(v); } return r; }",
        ),
        // `flb_input_chunk_map`: an early return on failure.
        (
            "early_return_on_failure",
            "int subject(void *ch) { char *buf; __SIZE_TYPE__ size; \
             int ret = wr_get_content(ch, &buf, &size); \
             if (ret != 0) { return -1; } sink_ptr(buf); sink_size(size); return 0; }",
        ),
        // An early `continue` on failure inside a loop.
        (
            "early_continue_on_failure",
            "void subject(void *rd, int n) { int i; for (i = 0; i < n; i++) { \
             unsigned long long v; int r = wr_read_u64(rd, &v); \
             if (r != 0) { continue; } sink_u64(v); } }",
        ),
        // `cmt_encode_influx`: the call tested directly in the condition.
        (
            "direct_condition",
            "void subject(void *m) { double *b; __SIZE_TYPE__ n; \
             if (wr_to_explicit(m, &b, &n) == 0) { sink_size(n); } }",
        ),
        // The `!r` spelling of the success test.
        (
            "negated_status",
            "void subject(void *rd) { unsigned long long v; int r = wr_read_u64(rd, &v); \
             if (!r) { sink_u64(v); } }",
        ),
        // The success branch is the `else`.
        (
            "else_branch",
            "void subject(void *rd) { unsigned long long v; int r = wr_read_u64(rd, &v); \
             if (r != 0) { other(); } else { sink_u64(v); } }",
        ),
        // `== 8` implies the written relation `!= -1`.
        (
            "implied_relation",
            "void subject(int fd) { unsigned long long v; \
             int n = wr_read_all(fd, &v); if (n == 8) { sink_u64(v); } }",
        ),
        // UNINIT-ARG-CENSUS's `ctr_mpack_unpack_map` shape: C04.13's
        // existing out reading, a `while` inside the guarded branch of a
        // `for` body (the disposition standing in this unit).
        (
            "relational_while_in_for_branch",
            "int subject(void *rd, unsigned n, const char **ids) { sds_t key; \
             int result = 0; unsigned i; int j; \
             for (i = 0; 0 == result && i < n; i++) { \
             result = wr_take_string(rd, &key); \
             if (0 == result) { j = 0; result = 9; \
             while (9 == result && ids[j] != 0) { \
             if (0 == cmp(ids[j], key)) { result = other(); } j++; } \
             destroy(key); } } return result; }",
        ),
    ]
}

fn controls() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "use_before_check",
            "void subject(void *rd) { unsigned long long v; int r = wr_read_u64(rd, &v); \
             sink_u64(v); if (r == 0) { other(); } }",
        ),
        (
            "use_on_failure_branch",
            "void subject(void *rd) { unsigned long long v; int r = wr_read_u64(rd, &v); \
             if (r != 0) { sink_u64(v); return; } }",
        ),
        (
            "return_ignored",
            "void subject(void *rd) { unsigned long long v; wr_read_u64(rd, &v); sink_u64(v); }",
        ),
        (
            "wrong_constant",
            "void subject(void *rd) { unsigned long long v; int r = wr_read_u64(rd, &v); \
             if (r == 1) { sink_u64(v); } }",
        ),
        (
            "weaker_relation",
            "void subject(void *rd) { unsigned long long v; int r = wr_read_u64(rd, &v); \
             if (r >= 0) { sink_u64(v); } }",
        ),
        (
            "overwritten_before_check",
            "void subject(void *rd) { unsigned long long v; int r = wr_read_u64(rd, &v); \
             r = other(); if (r == 0) { sink_u64(v); } }",
        ),
        (
            "either_disjunct",
            "void subject(void *rd, int flag) { unsigned long long v; \
             int r = wr_read_u64(rd, &v); if (r == 0 || flag) { sink_u64(v); } }",
        ),
        (
            "cast_actual",
            "void subject(void *rd) { unsigned int v; \
             int r = wr_read_u64(rd, (unsigned long long *)&v); if (r == 0) { sink_u64(v); } }",
        ),
        (
            "address_taken_witness",
            "void subject(void *rd) { unsigned long long v; int r; int *pr = &r; \
             r = wr_read_u64(rd, &v); *pr = 0; if (r == 0) { sink_u64(v); } }",
        ),
        (
            "volatile_witness",
            "void subject(void *rd) { unsigned long long v; \
             volatile int r = wr_read_u64(rd, &v); if (r == 0) { sink_u64(v); } }",
        ),
        (
            "static_witness",
            "void subject(void *rd) { unsigned long long v; static int r; \
             r = wr_read_u64(rd, &v); other(); if (r == 0) { sink_u64(v); } }",
        ),
        (
            "loop_back_edge",
            "void subject(void *rd, int n) { unsigned long long v; \
             int r = wr_read_u64(rd, &v); while (n-- > 0) { \
             if (r == 0) { sink_u64(v); } r = other(); } }",
        ),
        (
            "narrowed_result",
            "void subject(int fd) { unsigned long long v; \
             signed char n = wr_read_all(fd, &v); if (n == 8) { sink_u64(v); } }",
        ),
        (
            "undeclared_write",
            "void subject(void *rd) { unsigned long long v; int r = wr_plain(rd, &v); \
             if (r == 0) { sink_u64(v); } }",
        ),
    ]
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-out-param-on-return-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn contract_sources() -> BTreeMap<String, String> {
    BTreeMap::from([("written_on_return.qcore".to_owned(), FIXTURE.to_owned())])
}

/// The source review's row for `subject`: `Safe` when it leaves no
/// observation, otherwise `Unknown` with every observation's message.
fn review(full_source: &str) -> (&'static str, Vec<String>) {
    review_under(full_source, &contract_sources())
}

fn review_under(
    full_source: &str,
    sources: &BTreeMap<String, String>,
) -> (&'static str, Vec<String>) {
    let contracts = load_resource_contract_sources(sources).unwrap();
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source: full_source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "review.c",
        "options",
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let leaf = manifest
        .functions
        .iter()
        .find(|leaf| leaf.function == "subject")
        .expect("subject is reviewed");
    let messages = leaf
        .source_observations
        .iter()
        .map(|row| format!("{:?}: {}", row.kind, row.message))
        .collect::<Vec<_>>();
    (
        if messages.is_empty() {
            "Safe"
        } else {
            "Unknown"
        },
        messages,
    )
}

fn full(source: &str) -> String {
    format!("{DECLARATIONS}\n{source}\n")
}

#[test]
fn the_measured_shapes_are_initialized_on_the_proving_branch() {
    if !clang_available() {
        return;
    }
    for (id, source) in admitted() {
        let (row, messages) = review(&full(source));
        assert_eq!(row, "Safe", "{id}: {messages:?}");
    }
}

#[test]
fn every_control_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for (id, source) in controls() {
        let (row, messages) = review(&full(source));
        assert_eq!(row, "Unknown", "{id}");
        assert!(
            messages
                .iter()
                .any(|m| m.contains("initialization of automatic")),
            "{id}: {messages:?}"
        );
    }
}

/// An unsigned result (`rd_slice_read`'s shape): the clause's constant is
/// non-negative, and the comparison is C's. A negative constant there is a
/// large unsigned value, so `n <= -1` always holds and proves nothing.
#[test]
fn an_unsigned_result_is_compared_as_c_compares_it() {
    if !clang_available() {
        return;
    }
    let contracts = |relation: &str| {
        BTreeMap::from([(
            "unsigned.qcore".to_owned(),
            format!(
                "module contract;
extern fn wr_count(reader: ptr<mut, u8>, out: ptr<mut, u8>) -> usize
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return({relation}, resource_written(out));
    ensures normal resource_return_none();
}};
"
            ),
        )])
    };
    let mut wrong = Vec::new();
    for spelling in ["__SIZE_TYPE__", "size_t", "count_t"] {
        for (relation, condition, expected) in [
            ("ne, 0", "N != 0", "Safe"),
            ("ne, 0", "N", "Safe"),
            ("ne, 0", "N == 0", "Unknown"),
            ("ne, 0", "N <= -1", "Unknown"),
            ("ne, 0", "-1 >= N", "Unknown"),
            ("ne, 0", "N >= 0", "Unknown"),
            ("lt, 5", "N == -1", "Unknown"),
            ("lt, 5", "N <= -1", "Unknown"),
            ("lt, 5", "N < 5", "Safe"),
            ("lt, 5", "4 >= N", "Safe"),
            ("eq, 0", "(int) N == 0", "Unknown"),
            ("lt, 5", "(int) N < 5", "Unknown"),
        ] {
            for direct in [false, true] {
                let named = condition.replace('N', "n");
                let body = if direct {
                    let test = condition.replace('N', "wr_count(rd, &v)");
                    format!("if ({test}) {{ sink_u64(v); }}")
                } else {
                    format!("{spelling} n = wr_count(rd, &v); if ({named}) {{ sink_u64(v); }}")
                };
                let source = format!(
                    "typedef __SIZE_TYPE__ size_t; typedef size_t count_t;
{spelling} wr_count(void *reader, unsigned long long *out);
void sink_u64(unsigned long long v);
void subject(void *rd) {{ unsigned long long v; {body} }}
"
                );
                let (row, messages) = review_under(&source, &contracts(relation));
                if row != expected {
                    wrong.push(format!(
                        "{spelling}, {relation}, {condition}, direct {direct}: {row} {messages:?}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A signed result the comparison converts to unsigned: `r >= 0u` always
/// holds. The reader takes no relation from any such comparison.
#[test]
fn a_signed_result_in_an_unsigned_comparison_proves_nothing() {
    if !clang_available() {
        return;
    }
    for (function, condition) in [
        ("wr_read_u64", "r == 0u"),
        ("wr_read_u64", "r <= 0u"),
        ("wr_read_all", "r > 3u"),
        ("wr_read_all", "r >= 0u"),
    ] {
        let (row, messages) = review(&full(&format!(
            "void subject(int fd, void *rd) {{ unsigned long long v; int r = {function}({}, &v); \
             if ({condition}) {{ sink_u64(v); }} }}",
            if function == "wr_read_u64" {
                "rd"
            } else {
                "fd"
            }
        )));
        assert_eq!(row, "Unknown", "{function}, {condition}: {messages:?}");
    }
}

#[test]
fn a_written_clause_states_no_custody() {
    let contracts = load_resource_contract_sources(&contract_sources()).unwrap();
    let plain = contracts
        .functions()
        .get("wr_read_u64")
        .expect("plain entry");
    assert!(
        plain
            .parameters
            .iter()
            .all(|mode| *mode == qcore_schemas::contract::ResourceParameterMode::Borrowed)
    );
    assert_eq!(
        contracts.functions().get("wr_read_u64"),
        contracts.functions().get("wr_plain"),
        "the clause changes no custody entry"
    );
    assert!(contracts.written_on_return("wr_plain").is_none());
    assert!(contracts.relational_contract("wr_to_explicit").is_some());
    assert_eq!(
        contracts
            .written_on_return("wr_to_explicit")
            .map(<[_]>::len),
        Some(1)
    );
}

/// Every case's row and complete observation vector, source digest and
/// contract digest, pinned by `locks/out_param_on_return_init.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let sources = contract_sources();
    let pairs = sources
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect::<Vec<_>>();
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&pairs);
    let mut session = verdict_lock::VerdictLockSession::new("out_param_on_return_init");
    let cases = admitted()
        .into_iter()
        .map(|(id, source)| (format!("admitted_{id}"), source))
        .chain(
            controls()
                .into_iter()
                .map(|(id, source)| (format!("control_{id}"), source)),
        )
        .collect::<Vec<_>>();
    for (id, source) in &cases {
        let text = full(source);
        let (row, messages) = review(&text);
        session.record(
            id,
            "subject",
            "written_on_return",
            &contracts_sha,
            &text,
            row,
            messages,
        );
    }
    assert_eq!(session.len(), 23);
    session.verify_or_emit(include_str!("locks/out_param_on_return_init.verdicts.lock"));
}

/// Card **RETURN-CORRELATED-WRITE-BYTE-COUNT**: counted written form
/// `resource_written(buf, count)` with caller-side `sizeof` check, sound
/// narrowed-status `!=` reading (refusing `==` and non-representable constants),
/// `sizeof` comparand, and Clang-widened integer literal comparison
/// (`ssize_t n; n == 8`). LLP64-clean (uses `__SIZE_TYPE__` / `__PTRDIFF_TYPE__`).
#[test]
fn counted_byte_write_narrowing_sizeof_and_widened_literal() {
    if !clang_available() {
        return;
    }
    let contracts = BTreeMap::from([(
        "byte_count.qcore".to_owned(),
        "module contract;
extern fn byte_read_all(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(ne, -1, resource_written(buf, count));
    ensures normal resource_return_none();
};
extern fn byte_read_eq0(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(eq, 0, resource_written(buf, count));
    ensures normal resource_return_none();
};
extern fn byte_read_nz(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(ne, 0, resource_written(buf, count));
    ensures normal resource_return_none();
};
extern fn byte_read_ne_40000(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(ne, 40000, resource_written(buf, count));
    ensures normal resource_return_none();
};
"
        .to_owned(),
    )]);

    // LLP64-clean prototypes: sizes and signed sizes spelled via compiler macros.
    let header = r#"
struct dispatch_s { int tag; };
struct other_s { int tag; };
typedef struct dispatch_s *dispatch_p;
__PTRDIFF_TYPE__ byte_read_all(int fd, void *buf, __SIZE_TYPE__ count);
__PTRDIFF_TYPE__ byte_read_eq0(int fd, void *buf, __SIZE_TYPE__ count);
__PTRDIFF_TYPE__ byte_read_nz(int fd, void *buf, __SIZE_TYPE__ count);
__PTRDIFF_TYPE__ byte_read_ne_40000(int fd, void *buf, __SIZE_TYPE__ count);
void sink_ptr(const void *p);
void sink_u64(unsigned long long v);
"#;

    let cases: &[(&str, &str, &str)] = &[
        // Positive: exact `flb_engine.c:1725-1731` idiom (narrowed `int ret`, `sizeof(type)`).
        (
            "flb_engine_narrowed_sizeof_type",
            "int subject(int fd) { struct dispatch_s *dispatch; int ret; \
             ret = byte_read_all(fd, &dispatch, sizeof(struct dispatch_s *)); \
             if (ret != sizeof(struct dispatch_s *)) { return -1; } \
             sink_ptr(dispatch); return 0; }",
            "Safe",
        ),
        // Positive: exact `sizeof(var)` with narrowed `int ret`.
        (
            "narrowed_sizeof_var",
            "int subject(int fd) { struct dispatch_s *dispatch; int ret; \
             ret = byte_read_all(fd, &dispatch, sizeof(dispatch)); \
             if (ret != sizeof(dispatch)) { return -1; } \
             sink_ptr(dispatch); return 0; }",
            "Safe",
        ),
        // Positive: typedef-matched `sizeof(dispatch_p)`.
        (
            "narrowed_sizeof_typedef",
            "int subject(int fd) { struct dispatch_s *dispatch; int ret; \
             ret = byte_read_all(fd, &dispatch, sizeof(dispatch_p)); \
             if (ret != sizeof(dispatch_p)) { return -1; } \
             sink_ptr(dispatch); return 0; }",
            "Safe",
        ),
        // Positive: mirrored `sizeof(v) == ret`.
        (
            "mirrored_sizeof_comparand",
            "void subject(int fd) { unsigned long long v; int ret; \
             ret = byte_read_all(fd, &v, sizeof(v)); \
             if (sizeof(v) == ret) { sink_u64(v); } }",
            "Safe",
        ),
        // Positive: Clang-widened integer literal (`ssize_t n; n == 8`).
        (
            "widened_literal_eq_8",
            "void subject(int fd) { unsigned long long v; \
             __PTRDIFF_TYPE__ n = byte_read_all(fd, &v, sizeof(v)); \
             if (n == 8) { sink_u64(v); } }",
            "Safe",
        ),
        // Positive: mirrored Clang-widened integer literal (`8 == n`).
        (
            "widened_literal_8_eq_n",
            "void subject(int fd) { unsigned long long v; \
             __PTRDIFF_TYPE__ n = byte_read_all(fd, &v, sizeof(v)); \
             if (8 == n) { sink_u64(v); } }",
            "Safe",
        ),
        // Positive: narrowed `unsigned int` against `ne 0` (0 fits in `unsigned int`).
        (
            "narrowed_u32_ne_0",
            "void subject(int fd) { unsigned long long v; \
             unsigned int ret = byte_read_nz(fd, &v, sizeof(v)); \
             if (ret != 0) { sink_u64(v); } }",
            "Safe",
        ),
        // Negative: partial count `sizeof(v) - 1`.
        (
            "control_partial_count_sub_1",
            "void subject(int fd) { unsigned long long v; \
             __PTRDIFF_TYPE__ ret = byte_read_all(fd, &v, sizeof(v) - 1); \
             if (ret != -1) { sink_u64(v); } }",
            "Unknown",
        ),
        // Negative: literal partial count `4` for 8-byte `unsigned long long`.
        (
            "control_partial_count_literal",
            "void subject(int fd) { unsigned long long v; \
             __PTRDIFF_TYPE__ ret = byte_read_all(fd, &v, 4); \
             if (ret != -1) { sink_u64(v); } }",
            "Unknown",
        ),
        // Negative: mismatched scalar type `sizeof(int)` for `unsigned long long`.
        (
            "control_mismatched_scalar_type",
            "void subject(int fd) { unsigned long long v; \
             int ret = byte_read_all(fd, &v, sizeof(int)); \
             if (ret != sizeof(int)) { return; } \
             sink_u64(v); }",
            "Unknown",
        ),
        // Negative: mismatched struct pointer type `sizeof(struct other_s *)`.
        (
            "control_mismatched_struct_ptr_type",
            "int subject(int fd) { struct dispatch_s *dispatch; int ret; \
             ret = byte_read_all(fd, &dispatch, sizeof(struct other_s *)); \
             if (ret != sizeof(struct other_s *)) { return -1; } \
             sink_ptr(dispatch); return 0; }",
            "Unknown",
        ),
        // Negative: `==` relation across narrowing (`isize` -> `int` with `eq 0`) MUST refuse.
        (
            "control_eq_across_narrowing",
            "void subject(int fd) { unsigned long long v; \
             int ret = byte_read_eq0(fd, &v, sizeof(v)); \
             if (ret == 0) { sink_u64(v); } }",
            "Unknown",
        ),
        // Negative: non-representable constant across narrowing (`ne 40000` into `short`).
        (
            "control_non_representable_constant_short",
            "int subject(int fd) { unsigned long long v; \
             short ret = byte_read_ne_40000(fd, &v, sizeof(v)); \
             if (ret != sizeof(v)) { return -1; } \
             sink_u64(v); return 0; }",
            "Unknown",
        ),
        // Negative: non-representable `-1` across narrowing to `unsigned int`.
        (
            "control_non_representable_minus_one_u32",
            "int subject(int fd) { unsigned long long v; \
             unsigned int ret = byte_read_all(fd, &v, sizeof(v)); \
             if (ret != sizeof(v)) { return -1; } \
             sink_u64(v); return 0; }",
            "Unknown",
        ),
        // Negative: use on the `!= sizeof(...)` failure branch.
        (
            "control_sizeof_failure_branch",
            "int subject(int fd) { struct dispatch_s *dispatch; int ret; \
             ret = byte_read_all(fd, &dispatch, sizeof(struct dispatch_s *)); \
             if (ret != sizeof(struct dispatch_s *)) { sink_ptr(dispatch); return -1; } \
             return 0; }",
            "Unknown",
        ),
    ];

    for &(id, body, expected) in cases {
        let source = format!("{header}\n{body}\n");
        let (row, messages) = review_under(&source, &contracts);
        assert_eq!(row, expected, "{id}: {messages:?}");
    }
}

/// Card `UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION`: end-to-end gateway review
/// integration test covering `rd_kafka_buf_read` / `rd_kafka_buf_peek`
/// correlated `rd_kafka_buf_check_len` guards and fail-closed controls.
#[test]
fn librdkafka_read_correlation_positive_and_negative() {
    if !clang_available() {
        return;
    }
    // LLP64-clean: `__SIZE_TYPE__` and fixed-width `int` typedefs, no plain `long`.
    let contracts = BTreeMap::from([(
        "librdkafka_slice.qcore".to_owned(),
        "module contract;
extern fn rd_slice_read(slice: ptr<mut, u8>, dst: ptr<mut, u8>, size: usize) -> usize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(slice);
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(size);
    ensures normal resource_on_return(ne, 0, resource_written(dst));
    ensures normal resource_return_none();
};
extern fn rd_slice_peek(slice: ptr<const, u8>, offset: usize, dst: ptr<mut, u8>, size: usize) -> usize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(slice);
    ensures normal resource_borrowed(offset);
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(size);
    ensures normal resource_on_return(ne, 0, resource_written(dst));
    ensures normal resource_return_none();
};
"
        .to_owned(),
    )]);

    let header = "
typedef __SIZE_TYPE__ size_t;
typedef int int32_t;
typedef struct rd_slice_s { const void *base; size_t read; size_t end; } rd_slice_t;
typedef struct rd_kafka_buf_s { rd_slice_t rkbuf_reader; } rd_kafka_buf_t;
size_t rd_slice_read(rd_slice_t *slice, void *dst, size_t size);
size_t rd_slice_peek(const rd_slice_t *slice, size_t offset, void *dst, size_t size);
size_t rd_slice_remains(const rd_slice_t *slice);
void parse_fail(rd_kafka_buf_t *rkbuf);
int32_t bswap32(int32_t x);
void sink_i32(int32_t x);
";

    let cases: &[(&str, &str, &str)] = &[
        // Positive: full rd_kafka_buf_read + rd_kafka_buf_check_len macro expansion.
        (
            "ok_read_check_len_macro",
            "int subject(rd_kafka_buf_t *rkbuf) { int32_t v; \
             do { if (__builtin_expect(!!(!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))), 0)) { \
                 do { size_t __len = (size_t)(sizeof(v)); \
                      if (__builtin_expect(!!(__len > rd_slice_remains(&rkbuf->rkbuf_reader)), 0)) { \
                          parse_fail(rkbuf); goto err_parse; } \
                 } while (0); \
             } } while (0); \
             sink_i32(v); return 0; err_parse: return -1; }",
            "Safe",
        ),
        // Positive: rd_kafka_buf_read_i32 with local pointer alias.
        (
            "ok_read_i32_with_local_alias",
            "int subject(rd_kafka_buf_t *rkbuf) { int32_t x; \
             do { int32_t *_vp = &x; int32_t _v; \
                 if (!rd_slice_read(&rkbuf->rkbuf_reader, &_v, sizeof(_v))) { \
                     size_t __len = (size_t)(sizeof(_v)); \
                     if (__len > rd_slice_remains(&rkbuf->rkbuf_reader)) goto err_parse; \
                 } \
                 *_vp = bswap32(_v); \
             } while (0); \
             sink_i32(x); return 0; err_parse: return -1; }",
            "Safe",
        ),
        // Positive: rd_kafka_buf_peek with constant offset.
        (
            "ok_peek_const_offset",
            "int subject(rd_kafka_buf_t *rkbuf) { int32_t v; \
             if (!rd_slice_peek(&rkbuf->rkbuf_reader, 4, &v, sizeof(v))) { \
                 size_t __len = (size_t)(4 + sizeof(v)); \
                 if (__len > rd_slice_remains(&rkbuf->rkbuf_reader)) goto err_parse; \
             } \
             sink_i32(v); return 0; err_parse: return -1; }",
            "Safe",
        ),
        // Negative: failure arm can fall through without exiting.
        (
            "control_fallthrough_no_exit",
            "int subject(rd_kafka_buf_t *rkbuf) { int32_t v; \
             if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) { \
                 if (sizeof(v) > rd_slice_remains(&rkbuf->rkbuf_reader)) { parse_fail(rkbuf); } \
             } \
             sink_i32(v); return 0; }",
            "Unknown",
        ),
        // Negative: wrong polarity on writer return test.
        (
            "control_wrong_polarity",
            "int subject(rd_kafka_buf_t *rkbuf) { int32_t v; \
             if (rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) goto err_parse; \
             sink_i32(v); return 0; err_parse: return -1; }",
            "Unknown",
        ),
        // Negative: partial write (len < sizeof(v)).
        (
            "control_partial_write",
            "int subject(rd_kafka_buf_t *rkbuf) { int32_t v; \
             if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v) - 1)) goto err_parse; \
             sink_i32(v); return 0; err_parse: return -1; }",
            "Unknown",
        ),
        // Negative: different slice tested in check_len.
        (
            "control_different_slice",
            "int subject(rd_kafka_buf_t *a, rd_kafka_buf_t *b) { int32_t v; \
             if (!rd_slice_read(&a->rkbuf_reader, &v, sizeof(v))) { \
                 if (sizeof(v) > rd_slice_remains(&b->rkbuf_reader)) goto err_parse; \
             } \
             sink_i32(v); return 0; err_parse: return -1; }",
            "Unknown",
        ),
        // Negative: mutating call before rd_slice_remains invalidates correlation.
        (
            "control_mutated_before_check",
            "int subject(rd_kafka_buf_t *rkbuf) { int32_t v; \
             if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) { \
                 parse_fail(rkbuf); \
                 if (sizeof(v) > rd_slice_remains(&rkbuf->rkbuf_reader)) goto err_parse; \
             } \
             sink_i32(v); return 0; err_parse: return -1; }",
            "Unknown",
        ),
    ];

    for &(id, body, expected) in cases {
        let source = format!("{header}\n{body}\n");
        let (row, messages) = review_under(&source, &contracts);
        assert_eq!(row, expected, "{id}: {messages:?}");
    }
}
