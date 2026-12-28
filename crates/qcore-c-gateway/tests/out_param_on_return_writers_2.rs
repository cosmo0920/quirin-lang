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

//! Card **OUT-PARAM-ON-RETURN-WRITERS-2** (gateway rule 123, contract
//! specification §C04.13.3): the seven writers this card declares, read
//! through their **shipped** provider declarations.
//!
//! The contract set is not a copy: each case loads the exact text of the
//! seven `extern fn` declarations, cut from the provider modules at build
//! time, so a change to a shipped clause moves this suite's contract digest.
//! Each writer has one admitted shape (the Fluent Bit 26af7778b caller the
//! card measured) and one control whose test does not imply the declared
//! relation. `prom_label_iter_next` has more: a `for` condition, true in the
//! loop's body and increment and not after the loop, with the ways a body, a
//! step or the condition itself may lose it. Rows are the source review's:
//! `Safe` when it leaves no observation, `Unknown` with every message
//! otherwise, pinned by `locks/out_param_on_return_writers_2.verdicts.lock`.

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
use qcore_schemas::relational_post::RelationOp;

const CHUNKIO_META: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/cio_meta.qv");
const CHUNKIO_CHUNK: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/cio_chunk.qv");
const CMETRICS: &str = include_str!(
    "../../../providers/quirin-provider-cmetrics/contracts/cmetrics/resource_metrics.qv"
);
const LIBRDKAFKA: &str = include_str!(
    "../../../providers/qcore-provider-librdkafka/contracts/librdkafka/conf_poll_topic.qv"
);

/// The declared writers: (module text, name, written parameters, relation).
const WRITERS: &[(&str, &str, &[usize], RelationOp, i64)] = &[
    (CHUNKIO_META, "cio_meta_read", &[1, 2], RelationOp::Ne, -1),
    (
        CHUNKIO_CHUNK,
        "cio_chunk_get_projected_size",
        &[2],
        RelationOp::Eq,
        0,
    ),
    (CMETRICS, "kvlist_fetch_uint64", &[2], RelationOp::Eq, 0),
    (CMETRICS, "prom_label_iter_next", &[1, 2], RelationOp::Ne, 0),
    (
        CMETRICS,
        "set_up_time_series_for_label_set",
        &[3],
        RelationOp::Eq,
        0,
    ),
    (CMETRICS, "point_fingerprint", &[2], RelationOp::Eq, 0),
    (
        LIBRDKAFKA,
        "rd_kafka_broker_name_parse",
        &[1, 2, 3, 4],
        RelationOp::Ne,
        -1,
    ),
];

/// The writers' C prototypes and the sinks every case shares (LLP64-clean:
/// no plain `long`, sizes spelled by the compiler's own macros).
const DECLARATIONS: &str = r#"
int cio_meta_read(void *ch, char **meta_buf, int *meta_len);
int cio_chunk_get_projected_size(void *ch, __SIZE_TYPE__ count, __SIZE_TYPE__ *size);
int kvlist_fetch_uint64(void *kvlist, const char *key, unsigned long long *out);
int prom_label_iter_next(void *iter, char **key, char **val);
struct ts_entry;
int set_up_time_series_for_label_set(void *context, void *map, void *metric,
                                     struct ts_entry **time_series);
int point_fingerprint(void *map, void *sample, unsigned long long *fingerprint);
typedef unsigned int secproto_t;
int rd_kafka_broker_name_parse(void *rk, char **name, secproto_t *proto,
                               const char **host, unsigned short *port);
void sink_ptr(const void *p);
void sink_int(int v);
void sink_u64(unsigned long long v);
void sink_size(__SIZE_TYPE__ n);
"#;

fn admitted() -> Vec<(&'static str, &'static str)> {
    vec![
        // `input_chunk_metadata_view` (`src/flb_input_chunk.c:306-319`).
        (
            "cio_meta_read_early_exit_on_minus_one",
            "int subject(void *ch) { char *buf; int len; int ret; \
             ret = cio_meta_read(ch, &buf, &len); if (ret == -1) { return -1; } \
             sink_ptr(buf); sink_int(len); return 0; }",
        ),
        // `cio_file_write` (`lib/chunkio/src/cio_file.c:1332-1337`).
        (
            "projected_size_direct_early_exit",
            "int subject(void *ch, __SIZE_TYPE__ count) { __SIZE_TYPE__ new_size; \
             if (cio_chunk_get_projected_size(ch, count, &new_size) != 0) { return -1; } \
             sink_size(new_size); return 0; }",
        ),
        // `resolve_target_scope_index`
        // (`lib/cmetrics/src/cmt_encode_opentelemetry.c:574-584`).
        (
            "kvlist_fetch_status_early_exit",
            "int subject(void *kv) { unsigned long long resource_index; int result; \
             result = kvlist_fetch_uint64(kv, \"resource_index\", &resource_index); \
             if (result != 0) { return 0; } sink_u64(resource_index); return 1; }",
        ),
        // `add_labels`' joining loop
        // (`lib/cmetrics/src/cmt_encode_prometheus.c:490-494`).
        (
            "prom_label_iter_while_condition",
            "void subject(void *it) { char *k; char *v; \
             while (prom_label_iter_next(it, &k, &v)) { sink_ptr(k); sink_ptr(v); } }",
        ),
        // `for` loop whose condition proves the written-on-return edge before
        // entering the body.
        (
            "prom_label_iter_for_condition",
            "void subject(void *it) { char *k; char *v; int i; \
             for (i = 0; prom_label_iter_next(it, &k, &v); i++) { sink_ptr(k); } }",
        ),
        // The increment runs after a pass, so after a true condition.
        (
            "prom_label_iter_for_increment",
            "void subject(void *it) { char *k; char *v; \
             for (; prom_label_iter_next(it, &k, &v); sink_ptr(k)) { sink_ptr(v); } }",
        ),
        // `pack_complex_metric_sample`
        // (`lib/cmetrics/src/cmt_encode_prometheus_remote_write.c:904-912`).
        (
            "time_series_status_then",
            "int subject(void *c, void *m, void *s) { struct ts_entry *ts; int result; \
             result = set_up_time_series_for_label_set(c, m, s, &ts); \
             if (result == 0) { sink_ptr(ts); } return result; }",
        ),
        // `pack_point_id` (`lib/cmetrics/src/cmt_otlp_metadata.c:360-378`):
        // a fallback assignment on failure.
        (
            "fingerprint_fallback_assign",
            "void subject(void *m, void *s) { unsigned long long fp; \
             if (point_fingerprint(m, s, &fp) != 0) { fp = 0; } sink_u64(fp); }",
        ),
        // `rd_kafka_brokers_add0`
        // (`lib/librdkafka-2.15.0/src/rdkafka_broker.c:5854-5905`).
        (
            "broker_name_parse_break_on_minus_one",
            "int subject(void *rk, char *s) { int cnt = 0; while (*s) { \
             unsigned short port; const char *host; secproto_t proto; \
             if (rd_kafka_broker_name_parse(rk, &s, &proto, &host, &port) == -1) { break; } \
             sink_ptr(host); sink_int(port); sink_int((int) proto); cnt++; } return cnt; }",
        ),
    ]
}

fn controls() -> Vec<(&'static str, &'static str)> {
    vec![
        // RETURN-CORRELATED-WRITE-FOR-CONDITION: the body rewrites the
        // witness, so the next pass's test says nothing of the call.
        (
            "for_body_rewrites_witness",
            "void subject(void *it) { char *k; char *v; int i; \
             int ok = prom_label_iter_next(it, &k, &v); \
             for (i = 0; i < 3; i++) { if (ok) { sink_ptr(k); } ok = 1; } }",
        ),
        (
            "for_condition_witness_rewritten_by_body",
            "void subject(void *it) { char *k; char *v; int i; \
             int ok = prom_label_iter_next(it, &k, &v); \
             for (i = 0; ok || i < 3; i++) { if (ok) { sink_ptr(k); } ok = 1; } }",
        ),
        // The condition itself changes the witness or is true without it.
        (
            "for_condition_steps_witness",
            "void subject(void *it) { char *k; char *v; \
             int ok = prom_label_iter_next(it, &k, &v); \
             for (; ok++ < 5; ) { sink_ptr(k); } }",
        ),
        (
            "for_condition_assigns_witness",
            "void subject(void *it, int n) { char *k; char *v; \
             int ok = prom_label_iter_next(it, &k, &v); \
             for (; (ok = n); n--) { sink_ptr(k); } }",
        ),
        (
            "for_condition_true_without_call",
            "void subject(void *it, int n) { char *k; char *v; \
             for (; n > 0 || prom_label_iter_next(it, &k, &v); n--) { sink_ptr(k); } }",
        ),
        (
            "for_condition_comma_discards_call",
            "void subject(void *it, int n) { char *k; char *v; \
             for (; prom_label_iter_next(it, &k, &v), n > 0; n--) { sink_ptr(k); } }",
        ),
        // `>= -1` admits the failing `-1`.
        (
            "cio_meta_read_weaker_relation",
            "int subject(void *ch) { char *buf; int len; int ret; \
             ret = cio_meta_read(ch, &buf, &len); if (ret >= -1) { sink_ptr(buf); } \
             return 0; }",
        ),
        // `!= -1` does not imply the declared `== 0`.
        (
            "projected_size_wrong_constant",
            "int subject(void *ch, __SIZE_TYPE__ count) { __SIZE_TYPE__ new_size; \
             if (cio_chunk_get_projected_size(ch, count, &new_size) == -1) { return -1; } \
             sink_size(new_size); return 0; }",
        ),
        // The use is on the failing branch.
        (
            "kvlist_fetch_failure_branch",
            "int subject(void *kv) { unsigned long long v; int result; \
             result = kvlist_fetch_uint64(kv, \"k\", &v); \
             if (result != 0) { sink_u64(v); return 0; } return 1; }",
        ),
        // `>= 0` admits the false `0`.
        (
            "prom_label_iter_weaker_relation",
            "void subject(void *it) { char *k; char *v; \
             if (prom_label_iter_next(it, &k, &v) >= 0) { sink_ptr(k); } }",
        ),
        // `for` loop exit: `prom_label_iter_next` may return 0 on the first
        // check, leaving `k` uninitialized after the loop.
        (
            "prom_label_iter_for_exit_uninitialized",
            "void subject(void *it) { char *k; char *v; int i; \
             for (i = 0; prom_label_iter_next(it, &k, &v); i++) {} sink_ptr(k); }",
        ),
        // The use is on the nonzero branch.
        (
            "time_series_failure_branch",
            "int subject(void *c, void *m, void *s) { struct ts_entry *ts; int result; \
             result = set_up_time_series_for_label_set(c, m, s, &ts); \
             if (result != 0) { sink_ptr(ts); } return result; }",
        ),
        // `!= -1` does not imply the declared `== 0`.
        (
            "fingerprint_wrong_constant",
            "void subject(void *m, void *s) { unsigned long long fp; \
             if (point_fingerprint(m, s, &fp) == -1) { return; } sink_u64(fp); }",
        ),
        // The use is on the `-1` branch.
        (
            "broker_name_parse_failure_branch",
            "int subject(void *rk, char *s) { unsigned short port; const char *host; \
             secproto_t proto; \
             if (rd_kafka_broker_name_parse(rk, &s, &proto, &host, &port) != -1) { return 0; } \
             sink_ptr(host); return 1; }",
        ),
    ]
}

/// The `extern fn NAME(` declaration of `module`, through its closing `};`.
fn declaration(module: &str, name: &str) -> String {
    let start = module
        .find(&format!("extern fn {name}("))
        .unwrap_or_else(|| panic!("{name} is declared"));
    let rest = &module[start..];
    let end = rest.find("\n};").expect("declaration is closed") + "\n};".len();
    rest[..end].to_owned()
}

fn fixture() -> String {
    let mut text = String::from("module contract;\n");
    for (module, name, _, _, _) in WRITERS {
        text.push('\n');
        text.push_str(&declaration(module, name));
        text.push('\n');
    }
    text
}

fn contract_sources() -> BTreeMap<String, String> {
    BTreeMap::from([("writers_2.qcore".to_owned(), fixture())])
}

/// The same declarations with every written clause removed: custody as
/// shipped, no write stated.
fn without_written_clauses() -> BTreeMap<String, String> {
    let text = fixture()
        .lines()
        .filter(|line| !line.contains("resource_written("))
        .collect::<Vec<_>>()
        .join("\n");
    BTreeMap::from([("writers_2.qcore".to_owned(), text)])
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-out-param-writers-2-{}-{}",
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

/// The source review's row for `subject`: `Safe` when it leaves no
/// observation, otherwise `Unknown` with every observation's message.
fn review(full_source: &str) -> (&'static str, Vec<String>) {
    review_with(&contract_sources(), full_source)
}

fn review_with(
    sources: &BTreeMap<String, String>,
    full_source: &str,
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
fn the_shipped_declarations_load_with_the_stated_writes() {
    let contracts = load_resource_contract_sources(&contract_sources()).unwrap();
    for (_, name, parameters, op, constant) in WRITERS {
        let facts = contracts
            .written_on_return(name)
            .unwrap_or_else(|| panic!("{name} declares written facts"));
        let mut declared = facts.iter().map(|fact| fact.parameter).collect::<Vec<_>>();
        declared.sort_unstable();
        assert_eq!(&declared, parameters, "{name}");
        for fact in facts {
            assert_eq!(fact.relation.op, *op, "{name}");
            assert_eq!(fact.relation.constant, *constant, "{name}");
        }
    }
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

/// Non-vacuity: each admitted shape is `Safe` only because of its written
/// clause; with the clauses removed every one keeps the refusal.
#[test]
fn every_admitted_shape_needs_its_written_clause() {
    if !clang_available() {
        return;
    }
    let bare = without_written_clauses();
    for (id, source) in admitted() {
        let (row, messages) = review_with(&bare, &full(source));
        assert_eq!(row, "Unknown", "{id}");
        assert!(
            messages
                .iter()
                .any(|m| m.contains("initialization of automatic")),
            "{id}: {messages:?}"
        );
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

/// Every case's row and complete observation vector, source digest and
/// contract digest, pinned by `locks/out_param_on_return_writers_2.verdicts.lock`.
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
    let mut session = verdict_lock::VerdictLockSession::new("out_param_on_return_writers_2");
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
            "writers_2",
            &contracts_sha,
            &text,
            row,
            messages,
        );
    }
    assert_eq!(session.len(), 23);
    session.verify_or_emit(include_str!(
        "locks/out_param_on_return_writers_2.verdicts.lock"
    ));
}
