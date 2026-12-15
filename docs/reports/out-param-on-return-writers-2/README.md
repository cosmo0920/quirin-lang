# OUT-PARAM-ON-RETURN-WRITERS-2: seven more return-correlated writers

Card OUT-PARAM-ON-RETURN-WRITERS-2. USER DECISION 2026-12-15: "Yup, we inject
both two census and implementation cards to the current cycle. launch them."
Base `eacaf67b4` is the tip of `card/out-param-on-return-init`, which is not
yet on main, so this card lands with or after that card. The card extends
OUT-PARAM-ON-RETURN-INIT's coverage (gateway rule 123, contract specification
§C04.13.3) and changes no analyser code, rule, theorem or spec text. Its
siblings are UNINIT-ARG-CENSUS (the ranking, branch `card/uninit-arg-census`
`1dc0278f3`, not merged) and OUT-PARAM-UNCONDITIONAL-WRITERS (writers that
write on every return, branch `card/out-param-unconditional-writers`).

## Increment

**OUT-PARAM-ON-RETURN-WRITERS-2 (§C04.13.3, rule 123; contracts only).**
The card walked down UNINIT-ARG-CENSUS's A-direct writer table. For seven
more writers, the body at Fluent Bit `26af7778b` writes the slot on every
return of a stated class, and the loader's restrictions hold. Each of them
now declares `resource_on_return(OP, K, resource_written(p))`, with every
return cited:

- chunkio: `cio_meta_read` (`ne -1`) and `cio_chunk_get_projected_size`
  (`eq 0`);
- cmetrics: `kvlist_fetch_uint64`, `set_up_time_series_for_label_set` and
  `point_fingerprint` (`eq 0`), and `prom_label_iter_next` (`ne 0`);
- librdkafka: `rd_kafka_broker_name_parse` (`ne -1`).

Measurement covered nine Fluent Bit `26af7778b` units. Before used base
checkers and trees; after used the tip. Source-review observations fell from
133 to 99 (34 removed, none added). 11 source-review rows moved from
`Unknown` to `Safe`.

Against the census's 269 A-direct sites, this card moves 28 sites. With the
parent's 35, that makes **63 of 269**. Seven `prom_label_iter_next` sites
stay: they sit in a `for` condition, and rule 123's walk does not read that
edge. The other 6 removed observations are in Fluent Bit's own
`kvlist_fetch_uint64` callers, outside the census table.

Six of the seven callees were uncontracted, so declaring them also states
their custody: every slot is `resource_borrowed`. This moved three custody
verdicts:

- `flb_input_chunk_get_projected_write_size` moved from `Unknown` to `Safe`.
  Its only leaf was the unmodeled `cio_chunk_get_projected_size` call.
- The two `kvlist_fetch_uint64` definitions moved from `Safe` to `Pending`.
  The cause is QP016: the cmetrics checker's claim on them is uncertified.

No unit verdict moved. A new locked suite has 15 cases (7 admitted, 8
controls) and reads the shipped declaration text.

## 1. Check before building

- The writers OUT-PARAM-ON-RETURN-INIT declared stand on the base:
  `cmt_mpack_consume_{uint,int,double}_tag`, `cio_chunk_get_content` and
  `cmt_exp_histogram_to_explicit`. Rule 123 reads these edge shapes:
  - `r OP C` and `C OP r`;
  - `r` and `!r`;
  - the call tested directly;
  - `&&` on the true edge and `||` on the false edge;
  - the true edge of a `while` condition.

  It reads **no** `for` condition: `ForStmt` goes through the generic loop
  arm, which never calls `on_edge`.
- `providers/resource-view-exclusions.json` does not exist on the base.
- The sibling (branch tip `b9f2264d9`) declares `resource_written(p)` as
  unconditional for these writers: `lua_tolstring`, `luaL_checklstring`,
  `flb_input_chunk_get_tag`, `flb_mp_validate_{metric,trace,log}_chunk` and
  `flb_vector8_load`. This card declares none of them.

## 2. Writers declared

Each body was read with `git show 26af7778b:<path>` in the read-only
Fluent Bit checkout. Every cited file is byte-identical at `1a9b0d532`
(`git diff --stat` is empty for chunkio and `rdkafka_broker.c`; the cmetrics
diffs touch none of the four bodies). So each declaration is pinned at both
revisions, with one body identity each.

| Writer (module) | Clause | Body evidence (Fluent Bit `26af7778b`) |
| --- | --- | --- |
| `cio_meta_read` (`chunkio/resource_content.qv`, extended) | `ne -1`: `meta_buf`, `meta_len` | `lib/chunkio/src/cio_meta.c:96-137`. There are five returns. The `0` returns at `:115` and `:132` follow the stores at `:112-113` and `:129-130`. The `-1` returns are at `:109`, `:119`, `:125` and `:135`. Every return is `0` or `-1`, and callers test `== -1` (`src/flb_input_chunk.c:306-307`, `:3862-3863`). The derived out slot (`resource_out_derived`) is unchanged. |
| `cio_chunk_get_projected_size` (same module, new) | `eq 0`: `size` | `lib/chunkio/src/cio_chunk.c:245-308` and `src/cio_size.h:28-104`. The six early returns are `CIO_ERROR` (`-1`). The last return passes on `cio_size_grow`'s result, and `cio_size_grow` returns `CIO_OK` only after `*out = current` (`:66-68`) or through `cio_size_round`. `cio_size_round` returns `CIO_OK` only after `*out = …` (`:48-50`). |
| `kvlist_fetch_uint64` (`cmetrics/resource_metrics.qv`, new) | `eq 0`: `out` | `lib/cmetrics/src/cmt_encode_opentelemetry.c:217-237`: `0` only after `*out` (`:227`, `:232`), `-1` otherwise (`:223`, `:236`). The name has a second file-static definition, `src/opentelemetry/flb_opentelemetry_otlp_json.c:1946-1968`, with the same returns (`:1958`/`:1963` before `0`, `-1` at `:1954`/`:1967`). The clause holds for both bodies, and the pin records both definitions. |
| `prom_label_iter_next` (same, new) | `ne 0`: `key`, `val` | `lib/cmetrics/src/cmt_encode_prometheus.c:336-372`. `CMT_TRUE` (`!CMT_FALSE`, `1`) is returned only after both stores (`:347-349`, `:365-367`). `CMT_FALSE` (`0`) is returned at `:371`. |
| `set_up_time_series_for_label_set` (same, new) | `eq 0`: `time_series` | `lib/cmetrics/src/cmt_encode_prometheus_remote_write.c:378-605` (static prototype `:72-76`). `SUCCESS` (`0`) is returned at `:419` after `:417`, and at `:604` after `:602`, past the `!= SUCCESS` return at `:583-589`. The other returns (`:454`, `:464`, `:475`, `:506`, `:588`) are nonzero. The stored entry is owned by `context`'s list (`:600`). |
| `point_fingerprint` (same, new) | `eq 0`: `fingerprint` | `lib/cmetrics/src/cmt_otlp_metadata.c:272-341`. It returns `-1` at `:306` before any store, and `0` at `:340` after `:339`. |
| `rd_kafka_broker_name_parse` (`librdkafka/conf_poll_topic.qv`, new) | `ne -1`: `name`, `proto`, `host`, `port` | `lib/librdkafka-2.15.0/src/rdkafka_broker.c:5706-5809`. It returns `-1` at `:5735`, `:5756` and `:5771`, and `0` only at `:5808`. That return follows stores to `*proto` (`:5759` or `:5782`), `*port` (`:5785`), `*host` (`:5805`) and `*name` (`:5806`). The one caller tests `== -1` and breaks (`:5866-5868`). |

Each name except `kvlist_fetch_uint64` has exactly one definition in the
tree (`git grep` of the definition pattern at `26af7778b`). Every slot is
`resource_borrowed`: none of the seven bodies allocates, releases or retains
what it stores. The stored values are:

- caller-owned scalars;
- pointers into chunk-owned metadata, a label list, the context's
  time-series list or the caller's own string.

The four cmetrics functions are bound to `checkers/cmetrics-check` in
`quirin-plugin.json`, as the parent did for its histogram declaration.

Commands (all exit 0):

- `quirin-audit pin --source-root <checkout> --load-path … --crate <crate>
  --function <name>…`, once at `26af7778b` (this worktree's prepared
  checkout) and once at `1a9b0d532` (the shared prepared checkout).
- `providers/contracts.py sync`.
- `contracts.py check`.
- `providers/package.py checkers`.

Lock and inventory changes:

- `cio_meta_read`: its 1a9b0d532/26af7778b identity was voided by the text
  change and re-recorded at both revisions.
- New pinned entries, at both revisions: `cio_chunk_get_projected_size`, the
  four cmetrics functions and `rd_kafka_broker_name_parse`.
- Inventory: `chunkio/resource_content.qv` and `librdkafka/conf_poll_topic.qv` change
  in `contract-inventory.lock`, and `quirin-provider-settings.json` and
  `contract/profiles/cmetrics-counter/source-contracts.json` are regenerated
  by sync.

## 3. Writers not declared (the A-direct table, 79 writers / 269 sites)

**Already handled elsewhere:**

- OUT-PARAM-ON-RETURN-INIT declared five writers, which cover 35 sites. Its
  named remainders are `flb_pipe_read_all` (12) and `getaddrinfo` (5).
- These writers write on **every** return, so they belong to the sibling
  OUT-PARAM-UNCONDITIONAL-WRITERS and are not duplicated here:
  - declared by the sibling: `flb_input_chunk_get_tag` (8) and
    `flb_mp_validate_{log,metric,trace}_chunk` (5/5/4);
  - not yet declared, the sibling's remainder:
    - `flb_input_chunk_drop_task_route` (4): `*dropped_* = -1` at
      `src/flb_input_chunk.c:848-849`, before any return;
    - `input_metrics_encode` (3): `:62-63`;
    - `request_data_point_count` (1): `*total = 0` at
      `cmt_encode_opentelemetry_batch.c:529`.

**Acquisitions.** The written value is a fresh heap resource, so a
borrowed slot with a written fact would hide it. They need a C04.13
`resource_out` disposition and a releaser kind, which is a custody change,
not a written clause:

- `cprof_mpack_consume_binary_tag` (12): `*output_buffer =
  cfl_sds_create_size(…)`, `cprof_mpack_utils.c:322`.
- `unpack_basic_type` (6): `*map = cmt_map_create(…)`,
  `cmt_decode_msgpack.c:1851`.
- `flb_notification_receive` (6). It hands over a heap notification through
  a pipe, and `result > 0` does not prove all 8 bytes were read
  (`flb_notification.c:291-298`).
- `build_profiles_dictionary` (3): `out_dict` and `out_states`.
- `clone_variant` (2). It also has seven file-static definitions of the
  name.
- `cprof_mpack_consume_string_tag` (2).
- `unpack_cfl_kvlist` (1). It has eight `static inline` copies.
- `LZ4F_createCompressionContext` (4) and `LZ4F_createDecompressionContext`
  (3).
- `PKCS12_parse` (4).
- `rd_kafka_mock_connection_read_request` (2).
- `flb_wasm_load_wasm_binary` (1): `out_buf`.

**Already a C04.13 disposition; the rows are not a written-clause matter.**
`ctr_mpack_consume_string_or_nil_tag` (10), `ctr_mpack_consume_string_tag` (2)
and `cmt_mpack_consume_string_tag` (2). The parent's finding
(UNINIT-ARG-RELATIONAL-CONTRACT-NOT-APPLIED) records the likely cause for the
`ctr_mpack_utils.c` pair. This card did not audit the `ctr_decode_msgpack.c`
rows.

**Not a signed result.** The loader requires a signed integer read by
`resource_return_none()`. These writers return something else:

| Return type | Writers (sites) |
| --- | --- |
| pointer | `cmt_double_non_finite_name` (3), `rd_kafka_txn_curr_api_begin` (7), `rd_http_get` (6), `rd_kafka_consumer_group_metadata_write` (9, unit-test sites), `rd_addrinfo_prepare` (2), `bh_read_file_to_buffer` (2), `flb_input_chunk_flush` (1), `mk_http_index_lookup` (1), `rd_getaddrinfo` (1), `rd_kafka_broker_any_up` (1), `rd_kafka_msg_new0` (1), `rd_kafka_idemp_broker_any` (1), `rd_kafka_msgq_find_pos` (2), `rd_kafka_share_ack_batch_resolve_leader_or_fail_acks` (2), `rd_map_find` (1) |
| `bool` | `pb_decode_tag` (5), `pb_decode_varint32` (3), `pb_get_encoded_size` (3) |
| `size_t` | `rd_slice_reader` (5), `rd_slice_peeker` (2), `rd_buf_get_writable` (2), `rd_slice_read` (1), `rd_slice_read_varint` (2), `rd_varint_dec_i64` (1) |
| `unsigned long` / `uint64` | `ERR_get_error_all` (3), `ERR_peek_last_error_all` (3), `wasm_runtime_module_malloc` (1) |
| enum `rd_kafka_resp_err_t` | `rd_kafka_share_find_ack_entry` (2), `rd_kafka_mock_pid_find` (1) |

**Cast actual or byte count.** Rule 123 needs the actual to be exactly
`&x`, and these writers fail that or need a counted written form:

- `flb_ring_buffer_read` (1): `(void *) &cr`.
- `read` / `flb_pipe_r` (1): byte count.
- `sasl_getprop` (3): `(const void **)&x`.
- `flb_random_bytes` (1): `(unsigned char *) &val`.
- `rd_kafka_transport_get_socket_error` (1): `getsockopt` length.

**Not reviewed (librdkafka, lower priority).** These are registered by
writer in OUT-PARAM-ON-RETURN-WRITERS-REMAINDER:

- `rd_kafka_cgrp_metadata_refresh` (1);
- `rd_kafka_broker_ApiVersion_supported` (1);
- `rd_kafka_transport_framed_recv` (1);
- `rd_string_split` (1);
- `rd_buf_get_write_iov` (1);
- `sasl_client_start` / `sasl_client_step` (2/2);
- the `indirect call` site (1).

## 4. Controls

The new suite is `crates/qcore-c-gateway/tests/out_param_on_return_writers_2.rs`,
with the lock `tests/locks/out_param_on_return_writers_2.verdicts.lock` (15
cases, written by `scripts/gateway_verdicts.py sync --suite
out_param_on_return_writers_2 --rule 123`).

Its contract set is not a copy. It is the exact text of the seven
declarations, cut from the three provider modules through `include_str!`. A
change to a shipped clause therefore moves the suite's contract digest.

**Admitted (`Safe`).** Each is the measured caller shape:

- `cio_meta_read` with an early exit on `== -1`;
- `cio_chunk_get_projected_size` tested directly, early exit on `!= 0`;
- `kvlist_fetch_uint64` with a status early exit;
- `prom_label_iter_next` in a `while` condition;
- `set_up_time_series_for_label_set` with `== 0` then;
- `point_fingerprint` with a fallback assignment on `!= 0`;
- `rd_kafka_broker_name_parse` with `== -1` break in a loop.

**Controls (`Unknown`, each naming the local):**

- `cio_meta_read >= -1`;
- `projected_size == -1` early exit (`ne -1` does not imply `eq 0`);
- `kvlist_fetch_uint64` used on its failing branch;
- `prom_label_iter_next >= 0`;
- `prom_label_iter_next` in a **`for` condition** (the remainder, locked);
- `time_series` used on the nonzero branch;
- `point_fingerprint == -1` early exit;
- `rd_kafka_broker_name_parse` used on the `-1` branch.

**Other tests.**

- `the_shipped_declarations_load_with_the_stated_writes` checks each
  writer's written positions and relation.
- `every_admitted_shape_needs_its_written_clause` (non-vacuity) strips the
  written clauses and requires every admitted shape `Unknown`.

**Checks on the suite.**

- `cargo test -p qcore-c-gateway --test out_param_on_return_writers_2`:
  6 passed.
- Clippy `-D warnings`, Linux and `--target x86_64-pc-windows-msvc`: 0.
- `rustfmt --check`: 0.
- LLP64 scan (`git diff --name-only eacaf67b4 -- '*tests*' | …
  llp64_fixture_scan.py --stdin`): `0 counted, 0 found`.

No Lean module changes: no rule, decision or vector moved. The declared
writes are trusted premises, cited and pinned, as §C04.13.3 item 4 states.

## 5. Measured verdict movement

`quirin-audit current` (release binary built from the base sources, sha256
`222a55850c506b90…`; this card changes no Rust under `src/`) ran over 9 units
of a prepared `26af7778b` checkout (`quirin-audit prepare`, this worktree's
`private/fb-26af7778b`):

- `src/flb_input_chunk.c`;
- `src/opentelemetry/flb_opentelemetry_otlp_json.c`;
- chunkio `cio_file.c` and `cio_memfs.c`;
- cmetrics `cmt_encode_opentelemetry.c`, `cmt_encode_prometheus.c`,
  `cmt_encode_prometheus_remote_write.c` and `cmt_otlp_metadata.c`;
- librdkafka `rdkafka_broker.c`.

The selection is [selection.json](selection.json).

**Before** used the base `providers/` and `contract/` trees (`git archive
eacaf67b4`), with checker packages built from those base sources
(`base-tree/providers/package.py checkers`). This follows the parent's
finding that tip-built checkers produce spurious rows. **After** used the
tip trees and tip checkers. Both ran back to back in **one** audit slot
(`gate_slot.py audit`, 14:48–15:00 UTC), and both exited 0.

| | functions | Safe | Pending | Unknown | Unsafe | source-review observations | functions with one |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| before | 530 | 124 | 6 | 398 | 2 | 133 | 40 |
| after | 530 | 123 | 8 | 397 | 2 | 99 | 29 |

[scripts/moved.py](scripts/moved.py) produced the comparison. The report
digests (sha256 of `diag.json`) are: before
`2fd8b2bd1e30158ffcee47a2fec4755e7ff93dc266ceed5c2ab2291e5e23e46f`, after
`7292389433dc6fd0b26d7ce7ab44ee5ec3d511995a7b672dcce5ee29d61de9ee`.

**Source review: 34 observations removed, 0 added.** Every one removed is an
`UninitializedCallArgument` on a local that one of the seven writers stores.
The 11 rows below moved from `Unknown` to `Safe` on the source-review row.
All 11 keep their custody verdict, `Unknown` except where noted:

- `cio_file.c::cio_file_write` (2 removed) and
  `cio_memfs.c::cio_memfs_write` (1);
- `cmt_encode_opentelemetry.c::resolve_target_scope_index` (2);
- `cmt_encode_prometheus_remote_write.c::pack_basic_metric_sample` (1) and
  `::pack_complex_metric_sample` (6);
- `cmt_otlp_metadata.c::pack_point_id` (1) and `::take_point_metadata` (1);
- `flb_input_chunk.c::input_chunk_metadata_view` (2) and
  `::flb_input_chunk_get_event_type` (1; custody already `Safe`, so the
  function is now clear on both);
- `flb_opentelemetry_otlp_json.c::resolve_target_scope_index` (2).

Three functions lose observations but keep others:

- `cmt_encode_prometheus.c::add_labels` (2 removed: `other_key`,
  `other_val` from the `while`; the `for`-condition rows stay);
- `rdkafka_broker.c::rd_kafka_brokers_add0` (9 removed);
- `flb_opentelemetry_otlp_json.c::add_data_point_common_fields` (2) and
  `::create_exemplar_json` (2).

**Against the census's 269 A-direct sites.** The seven writers hold 35
sites:

| Writer | A-direct sites | Removed |
| --- | ---: | ---: |
| `cio_meta_read` | 3 | 3 |
| `cio_chunk_get_projected_size` | 3 | 3 |
| `kvlist_fetch_uint64` | 2 | 2 |
| `prom_label_iter_next` | 9 | 2 |
| `set_up_time_series_for_label_set` | 7 | 7 |
| `point_fingerprint` | 2 | 2 |
| `rd_kafka_broker_name_parse` | 9 | 9 |

So **28** census sites move. The 7 that stay are `prom_label_iter_next`'s
`for` conditions (`cmt_encode_prometheus.c:450`, `:469`). The other 6
removed observations are the Fluent Bit copy's callers, outside the table.
With OUT-PARAM-ON-RETURN-INIT's 35, **63 of 269** A-direct sites move.

**Custody verdicts: three moves, each attributed.** Six of the seven callees
had no contract. Declaring one states its custody (`resource_borrowed` on
every parameter), which the parent's already-contracted callees did not
need. The diagnostics of 13 functions change. Ten of them lose only the
leaf `call to uncontracted function <writer>` (or `unmodeled call … in
branch condition` on the same call), or that call's alias leaf. Their
verdicts are unchanged except:

- **`flb_input_chunk.c::flb_input_chunk_get_projected_write_size`: `Unknown`
  → `Safe`.** Its only leaf was the unmodeled `cio_chunk_get_projected_size`
  call in its branch condition (`src/flb_input_chunk.c:985`). The obligation
  is discharged by the pinned declaration that every parameter is borrowed.
  The body reviewed in §2 allocates, releases and retains nothing. Its caller
  `input_chunk_append_raw` loses the leaf `call to uncontracted function
  flb_input_chunk_get_projected_write_size` and stays `Unknown`. **This is a
  custody `Unknown` → `Safe`, beyond the review-row movement the brief
  expected.** It is reported for the integrator's decision. Withholding the
  custody reading would require a written clause on a callee with no custody
  entry, which the loader does not offer.
- **Both `kvlist_fetch_uint64` definitions: `Safe` → `Pending`.** The cmetrics
  checker binding now proposes `Safe` for the declared function without a
  certificate (QP016, `plugin claim uncertified`). This is the same `Pending`
  the parent's histogram binding put on cmetrics functions. Its caller
  `resolve_data_point_start_timestamp` gains the same `Pending` diagnostic and
  stays `Pending`. It is a move toward fail-closed, not a weakening.
- `rd_kafka_brokers_add0` swaps one leaf for another: `call to uncontracted
  function rd_kafka_broker_name_parse in branch condition` becomes `unmodeled
  call, aggregate or indirect access in branch condition`. It stays
  `Unknown`.

No unit verdict moved, and no `Unsafe` row appeared or changed.

## 6. Gates

The scoped card gate ran on `77a24773a`. Command: `sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3
scripts/gate_scope.py --base eacaf67b4 --out <wt>/private/gate`. It exited
0 ([gate.json](gate.json), a compact copy with the target lists dropped; full record and logs in `private/gate/`). The plan had no Lean
step, because no file under `proof/` changed.

| Step | Exit | Counts |
| --- | ---: | --- |
| submodules, fmt, clippy (workspace and per crate) | 0 | |
| provider fmt / clippy | 0 / 0 | |
| provider package build / verify-all / verify | 0 / 0 / 0 | |
| python | 0 | 933 tests OK |
| rust-suite | 0 | 300 units, 5,527 passed, 0 failed, 12 ignored |
| provider-test | 0 | 224 passed, 0 failed, 1 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |

The first run, on `b8f0e94a0` (logs in `private/gate-run1/`), exited 1 for
two reasons:

- `production_symbolic_adoption` failed (see §7).
- `composition_capability` failed in provider-test. Its prebuilt packages'
  inputs digest did not match the source tree, because the fix was being
  edited while that step ran.

Targeted checks before the gate (all exit 0):

- `contracts.py sync` and `check`;
- `package.py checkers`;
- the four pin runs;
- the suite (6 passed);
- Clippy (Linux and Windows target);
- `rustfmt --check`;
- the LLP64 scan;
- `apply_amendments.py --check`;
- `check_report_hygiene.py`.

## 7. Findings and follow-ups

- The librdkafka declaration first went into `librdkafka/client.qv`. The first scoped gate failed `qcore-contract::test::production_symbolic_adoption`: `client.qv` is byte-pinned by the SP-series premise-migration records (`tests/support/sp2_premise_checkpoint.rs`, "unregistered change … after FQ-16"). The declaration moved unchanged to `librdkafka/conf_poll_topic.qv`, which no test pins, and was re-pinned at both revisions (same contract digest; only the lock's `module` changed). The measurement in §5 used the declaration text, which did not change.

- **OUT-PARAM-ON-RETURN-WRITERS-REMAINDER (registered).** The A-direct
  writers §3 leaves open, by writer and reason.
- **RETURN-CORRELATED-WRITE-FOR-CONDITION (registered).** The must-initialize
  walk reads no `for` condition edge (`ForStmt` takes the generic loop arm).
  `for (i = 0; f(&k, &v); i++) use(k)` keeps `k` missing, as do 7 census
  sites in `add_labels` (`cmt_encode_prometheus.c:450`, `:469`; the second
  also sits under `j < i && …`).
- **RETURN-CORRELATED-WRITE-BODY-CHECK (registered).** Five of the seven
  declarations are file-static helpers called in their own defining unit:
  `kvlist_fetch_uint64`, `prom_label_iter_next`,
  `set_up_time_series_for_label_set`, `point_fingerprint` and
  `rd_kafka_broker_name_parse`. No analysis checks the defining body against
  the written clause; it is a pinned, cited premise. The sibling registers
  the same gap for unconditional writes (OUT-PARAM-WRITTEN-BODY-CHECK, not on
  this base).
- **A declaration on a previously uncontracted callee also states custody.**
  This is the source of the one custody `Unknown` → `Safe` in §5. A future
  card that wants review-row movement only should prefer callees that are
  already contracted, or say up front that custody is in scope.
- `kvlist_fetch_uint64` is keyed by name across libraries. The cmetrics
  declaration also governs Fluent Bit's own file-static copy, because the
  `fluent_bit` library loads cmetrics' provider as a dependent library.
  Both bodies are cited, and the pin lists both definitions.

## 8. Files likely to conflict

- `providers/qcore-provider-chunkio/contracts/chunkio/resource_content.qv`,
  `providers/quirin-provider-cmetrics/contracts/cmetrics/resource_metrics.qv`
  and `providers/qcore-provider-librdkafka/contracts/librdkafka/conf_poll_topic.qv`
  (appends).
- Their `contracts.lock`, `contract-inventory.lock` and `contracts.json`.
- `quirin-provider-cmetrics/quirin-plugin.json` and
  `quirin-provider-settings.json`.
- `contract/profiles/cmetrics-counter/source-contracts.json`.

Rerun `contracts.py sync` and the pins after merging the parent and the
sibling. Generated: `docs/reports/INDEX.md`, `docs/reports/README.md`.
