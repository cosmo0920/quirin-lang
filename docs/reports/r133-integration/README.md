# R133-INTEGRATION: integration decisions for batch r133

This page records what the integrator changed while assembling
`integrate/r133`, beyond merging the cards. The landing gate record is added
when the batch lands.

## Contents

On main `035b4637c`, five cards: queue rows #57–#61 of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Each card started from main `035b4637c`.

| Card | Row | Crate | Declared | Omitted | Module |
|---|---|---|---|---|---|
| [R133-57](../missing-contracts-57-downstream-conn-net-accept/README.md) | #57 downstream worker, connection timeouts and network accept | `quirin-provider-fluent-bit` | 5 of 10 | 5 | `fluent_bit/downstream_conn_net_accept.qv` (new) |
| [R133-58](../missing-contracts-58-rdkafka-conf-poll-topic/README.md) | #58 librdkafka client configuration, poll and topic lifecycle | `qcore-provider-librdkafka` | 7 of 10 | 3 | `librdkafka/conf_poll_topic.qv` (new) |
| [R133-59](../missing-contracts-59-cmetrics-codec-labels/README.md) | #59 CMetrics encoders/decoders, labels and value getters | `qcore-provider-cmetrics` | 10 of 10 | 0 | `cmetrics/resource_codec_labels.qv` (new) |
| [R133-60](../missing-contracts-60-ctraces-builders-otel/README.md) | #60 CTraces resource/scope/span builders and OTel codec | `qcore-provider-ctraces` | 10 of 10, plus one release | 0 (one partial) | `ctraces/builders_otel.qv` (new) |
| [R133-61](../missing-contracts-61-unicode-file-fstore-upstream-ha/README.md) | #61 unicode conversion, file read, fstore and upstream HA helpers | `quirin-provider-fluent-bit` | 8 of 8 | 0 | `fluent_bit/unicode/unicode_file_fstore_ha.qv` and `fluent_bit/unicode_file_fstore_ha.qv` (new) |

In all, 40 of 48 candidates are declared and 8 are omitted fail-closed.
R133-60 also declares `ctr_instrumentation_scope_destroy`, the release of a
new owned result, and declares `ctr_instrumentation_scope_create` only for
calls that pass a literal NULL `attr` (1 of its 4 call sites).

USER DECISIONS 2026-12-08 and 2026-12-09: the cards ran no full gate. On
2026-12-09 the user asked to merge the finished cards ("don't run the full
gate on each of the implementation cards. If you want to run the test cases
on each cards, you just need to run provider and quirin-audit related tests
and sync the custody task. After merging the r133 tip branch, you're finally
able to run the full gate"). Each card's scoped gate was therefore stopped
before its provider workspace tests finished; the steps that had finished
exited 0, apart from the base failure below. Each card's crate tests,
`contracts.py sync` and `check` exit 0. One full gate runs on this tip.

## What each card declares

- **R133-57.**
  - `flb_net_accept` returns an owned descriptor, released by `close`.
  - `flb_downstream_pause` and `flb_downstream_resume` borrow the stream.
  - `flb_downstream_conn_pending_destroy` borrows the stream; it frees only
    connections already on its destroy queue.
  - `flb_connection_unset_connection_timeout` borrows the connection.
- **R133-58.**
  - `rd_kafka_err2str` and `rd_kafka_last_error` return no resource.
  - `rd_kafka_name` returns the handle's interior name.
  - `rd_kafka_topic_name` returns a pointer borrowed from the topic, as a
    `#view_of librdkafka/null_deref.qv` projection.
  - `rd_kafka_conf_set_opaque` keeps `opaque` in the conf.
  - `rd_kafka_conf_destroy` releases the conf (the first declared release
    for `rd_kafka_conf_new`), under the premise `rk_plugin_callback_closure`.
  - `rd_kafka_poll` borrows the handle and states the 13 callback members it
    can run, under the same premise.
- **R133-59.**
  - `cmt_encode_text_create` and `cmt_encode_opentelemetry_create` return
    owned buffers, released by their `_destroy` pairs (also declared).
  - `cmt_encode_msgpack_create` and `cmt_decode_prometheus_create` write a
    fresh buffer or context only on return 0.
  - `cmt_histogram_buckets_create_size` returns owned buckets.
  - `cmt_label_add`, `cmt_counter_get_val` and `cmt_gauge_get_val` borrow.
- **R133-60.**
  - `ctr_resource_span_create` and `ctr_scope_span_create` return a node
    borrowed from its parent, whose list owns it.
  - `ctr_resource_span_get_resource` returns a field of its argument.
  - `ctr_scope_span_set_instrumentation_scope` consumes `scope`.
  - `ctr_id_create_random` and `ctr_encode_opentelemetry_create` return
    owned results; `ctr_encode_opentelemetry_destroy` releases the latter.
  - The two setters copy their inputs.
- **R133-61.**
  - `flb_convert_to_local_internal` and `flb_convert_to_utf_internal` borrow
    every argument and may invoke `conv_func`, which they never store.
  - `flb_file_read`, `flb_fstore_create` and `flb_hash_table_create_with_ttl`
    return owned results with declared releases.
  - `flb_fstore_file_inactive` releases `fsf`.
  - `flb_upstream_ha_node_get` returns a node borrowed from the context.
  - `flb_hash_table_set_case_sensitivity` borrows.

## Omissions and the vocabulary each needs

| Card | Function | Calls/files | Reason | Needs |
|---|---|---|---|---|
| R133-57 | `flb_downstream_worker_runtime_foreach` | 6/3 | worker threads run the caller's callback | callee-stored callback (rows #27, #51) |
| R133-57 | `flb_downstream_worker_runtime_start` | 4/4 | stores `parent` and three callbacks run on its threads | same; and review of the landed `flb_downstream_worker_runtime_stop` |
| R133-57 | `flb_downstream_conn_event_accept` | 5/5 | stores callbacks in a new connection and resumes its coroutine | same |
| R133-57 | `flb_net_dns_ctx_set` | 5/4 | stores a pointer in a thread-local global | TLS/global slot |
| R133-57 | `flb_connection_destroy` | 5/3 | frees only when a member flag is set | member-flag release (row #27) |
| R133-58 | `rd_kafka_conf_set` | 9/3 | a hidden pointer property keeps `value` depending on `name` | string-keyed retention, or a user decision that the unit-test property is out of scope |
| R133-58 | `rd_kafka_destroy` | 3/2 | runs rk_conf callbacks through the handle it frees | RDKAFKA-MEMBER-INVOKED-ON-RELEASED |
| R133-58 | `rd_kafka_topic_destroy` | 3/1 | reference count, frees only at zero | application topic reference family |
| R133-60 | `ctr_instrumentation_scope_create` (3 of 4 sites) | 3/2 | takes `attr` only when the result is non-NULL | CTR-POINTER-RESULT-CONDITIONED-TRANSFER |

## Decisions

- **Base test fix.** Main `035b4637c` fails
  `every_parser_field_is_classified_in_declaration_order`: `c17951915` added
  the parser field `declared_non_local_exit` without classifying it in
  `PARSER_FIELDS`. Commit `6edc07c8c` classifies it as a lazy cache, like
  `declared_no_return` beside it. R133-58 found it.
- **Merges.** The cards were merged in the order 57, 59, 60, 58, 61. The
  queue table and `docs/reports/INDEX.md` conflicted (rows kept, index
  regenerated). R133-57 and R133-61 both add entries to the fluent-bit pin
  lock; the merge takes the union of the two parents' entries, and neither
  card changed an entry of the base.
- **Pin locks.** Totals against main: fluent-bit 455 → 468, librdkafka
  249 → 256, cmetrics 91 → 101, ctraces 45 → 56; 0 flexible throughout.
  - R133-59 pins `cmt_gauge_get_val` at the three live revisions with
    `--function`: its body is identical there, and only test call sites
    differ.
  - R133-60 pins five functions at `66910c10` with `--function` and omits
    two there (`ctr_resource_span_create` frees a node still linked into
    `ctx`; `ctr_encode_opentelemetry_create` was not re-audited there).
  - All other new declarations are in force at the three live revisions
    through the `1a9b0d532` identity.
- **Generated files.** `providers/contracts.py sync` on the merged tree
  changes nothing, and `check` exits 0. `quirin-audit views --check` exits
  0 (80 multi-module functions, 84 relations; R133-58 adds the
  `rd_kafka_topic_name` projection).
- **Lean.** No card changes Lean.
- **Landing gate.** One full gate ran on the merged tip, as the user
  required, with `gate_scope.py --full --landing` (base `035b4637c`) through
  the private toolchain, on `0dbef4792`. All 14 steps exit 0. Rust: 737
  units, 10886 passed, 0 failed, 25 ignored. fmt, Clippy and both
  reevaluation examples exit 0. Python: 861 tests OK. Provider package build
  and verify exit 0. Provider tests: 206 passed, 1 ignored. Provider fmt and
  Clippy exit 0. `check_lean_audits.py` exits 0 (589 audits). Main had not
  moved, so the tip landed without a rebase.

## For the user

- **`cmt_decode_prometheus_destroy`** is undeclared. It is a plain
  `cmt_destroy` wrapper and the release used by two of row #59's callers.
- **`cmt_encode_msgpack_create`** may leak its MPack buffer when a pack step
  fails after the writer is torn down (`cmt_encode_msgpack.c:666-676`). The
  contract still holds, since the caller's slot stays unwritten; this is not
  presented as an upstream defect.
- **`rd_kafka_new`** is undeclared; it consumes `conf` only on success.
- **Stale note:** the landed `ctraces/resource_mpack_core.qv` still lists
  `ctr_instrumentation_scope_create` as omitted. It was left unchanged.
