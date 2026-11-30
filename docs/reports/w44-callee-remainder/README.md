# W44-CALLEE-REMAINDER

USER DECISION 2026-11-30: "launch them all". Base `0da0e95c9`
(integrate/r101) with the W44-CALLEE-NO-CORPUS-BODY tip `83f77026c` merged
on top (its declarations are in every figure called "merged base" below).
Fluent Bit 046accf6 (prepared tree `private/fb-046accf6`, read only). The
prediction is [PREDICTION.md](PREDICTION.md), committed before the semantic
commit `92de73f7b`.

**Question.** W44-CALLEE-NO-CORPUS-BODY named two neutral callees it read
but did not declare (`flb_ring_buffer_mark_flushed`, CMetrics' generated
`prometheus__*__init`). After those, which of the remaining no-body callees
can a declaration read from the body, or from the C/POSIX text, state
exactly in the existing vocabulary?

**Answer.** At the merged base the re-count is opt-in current 136 no-body
callees / 376 leaves / 12 rows blocked by one alone, fluent-bit-system 108 /
427 / 16 (§1). No callee that blocks a row alone is declarable: each is
refused by an earlier card or owned elsewhere. The card declares 23 callees
(§2): the two named groups, the CMetrics write request's
`get_packed_size`/`pack`/`unpack`/`free_unpacked` (the protobuf-c shapes
OTEL-PROTO-PHASE-B1 declared), six more Fluent Bit helpers and six libc
calls. At tip every declared callee has no leaf left (opt-in 122 / 360 / 12,
system 98 / 407 / 16). Measured base `0da0e95c9` against tip `92de73f7b`:
opt-in current 1,223 / 2 / 3,572 / 7 → 1,228 / 2 / 3,566 / 8; fluent-bit-system
126 / 0 / 318 / 4 → 132 / 0 / 312 / 4 (§5). Against the merged base the card
itself moves two opt-in rows, both unpredicted: `mk_http_range_set` Unknown →
Safe (`labs`), and `pack_metric_metadata` Unknown → Unsafe, a provisional
Unsafe that `prometheus__metric_metadata__init` exposes on the encoder's
error arms (the leak W44-LEAK-PIN-AUDIT already classed as class (a)
evidence). No Safe row is lost.

No analyser, gateway or Lean code changes, so no rule id is used and no Lean
parity is due; every verdict move rests on a new declaration, named per row
(§5).

## 1. The re-count and the ranking

W44's [scripts/recount.py](scripts/recount.py) and [scripts/defs.py](scripts/defs.py)
(copied) over the merged base's two reports:
[artifacts/recount-merged.json](artifacts/recount-merged.json); at tip
[artifacts/recount-tip.json](artifacts/recount-tip.json); input digests in
[artifacts/digests.sha256](artifacts/digests.sha256).

| Route | Merged base | Tip |
|---|---|---|
| opt-in current | 136 callees / 376 leaves / 194 rows naming one / 12 blocked alone | 122 / 360 / 184 / 12 |
| fluent-bit-system | 108 / 427 / 45 / 16 | 98 / 407 / 44 / 16 |

The merged base has one opt-in callee more than W44's tip (135 / 375):
`fgets`, which W44 withdrew after its gate. Ranked by rows blocked alone,
then leaves:

| Callee | Leaves (opt-in / system) | Alone | Disposition |
|---|---|---|---|
| `flb_kv_release`, `flb_input_coro_finished` | 0 / 8, 0 / 2 | 0 / 2 each | refused: release objects reached through the argument (W44 §3) |
| `flb_config_map_create` | 0 / 4 | 0 / 2 | refused: allocates into caller structures and logs (W44 §3) |
| `flb_input_pause_all` | 0 / 4 | 0 / 2 | refused: reaches a log path and `cb_pause` (W46) |
| `flb_config_prop_get` | 0 / 2 | 0 / 2 | refused: its pin in the unbalanced `src/flb_config.c` takes `flb_config_set_property`'s out of force (C-IDENTITY-SITES-AFTER-UNBALANCED-BODY, running beside this card) |
| `flb_config_task_map_grow` | 0 / 2 | 0 / 2 | refused: reallocates `config->task_map` and logs |
| `flb_http_client_debug_setup` | 0 / 2 | 0 / 2 | refused: registers retained callbacks and logs |
| `sscanf` | 0 / 2 | 0 / 2 | refused: `%m` allocates into a tail pointer |
| `bind`, `accept4` | 2, 1 / 0 | 1 / 0 each | refused by earlier libc cards (`libc/socket.qv`) |
| `mremap`, `munmap` | 1 / 0 each | 1 / 0 each | refused: the mapping lifecycle is undeclared (`libc/unistd.qv`) |
| `pthread_rwlock_init`, `_destroy` | 1 / 0 each | 1 / 0 each | refused: in-place lifecycles (W43-LIBC-IN-PLACE-LIFECYCLE) |
| `realpath` | 1 / 0 | 1 / 0 | refused: conditional alias or fresh allocation |
| `RAND_priv_bytes` | 1 / 0 | 1 / 0 | owned elsewhere (quirin-provider-openssl's manual-page route) |
| `__builtin_nanf` | 1 / 0 | 1 / 0 | owned elsewhere (RUST-SIDE-CONTRACT-MIGRATION phase 2) |
| `cb`, `compare`, `rd_qsort_r_cmp` | 1 / 0 each | 1 / 0 each | calls through a function-pointer parameter: no callee to declare |
| `__builtin_alloca`, `__builtin_memcpy`, `__builtin_memmove` | 91 / 0 | 0 | owned elsewhere (builtins) |
| `msgpack_pack_*` | 0 / 122 | 0 | refused: invoke the packer's registered write callback (W44 §3) |
| `flb_hash_table_del_ptr`, `flb_hash_table_get` | 26 / 26 | 0 | refused: free a table entry; `get` writes an interior pointer to an out slot |
| `mpack_read_tag` | 14 / 0 | 0 | refused earlier (MPACK-STRUCT-RESULT-BY-VALUE) |
| `flb_metrics_add`, `flb_router_chunk_context_destroy`, `flb_kv_item_create`, `flb_config_map_destroy`, `flb_tls_destroy`, `flb_callback_destroy`, `flb_chunk_trace_*` | 0 / 4-14 each | 0 | refused (W44 §3: allocation into caller structures, reachable release, log or callback) |
| `flb_config_map_properties_check`, `flb_mp_count_log_records`, `flb_input_pause`, `flb_input_rate_update`, `flb_routes_mask_clear_bit`, `flb_utils_timer_consume` | 4-8 each | 0 | refused: reach a Fluent Bit or CMetrics log path or a plugin callback (W46) |
| `OPENSSL_sk_pop_free`, `BIO_new_mem_buf` and the other OpenSSL names | 1-10 each | 0 | owned elsewhere |
| `realloc` | 6 / 0 | 0 | owned elsewhere (RUST-SIDE-CONTRACT-MIGRATION) |
| `freeaddrinfo`, `thrd_join` | 6, 5 / 0 | 0 | refused by earlier libc cards (list release; in-place lifecycle) |
| **the 23 of §2** | 16 / 20 | 0 | **declared** |

The tail below four leaves, ranked after the declared callees, was not read
within the time budget and is left as it stands, by class: the libc
in-place lifecycles (`cnd_init`, `cnd_destroy`, `mtx_destroy`,
`pthread_attr_init`/`_destroy`, `pthread_mutex_destroy`: the W43 refusal),
socket calls with a `sockaddr` (`connect`, `getsockname`, `recvmsg`: the
socket refusal), `globfree` (releases), and the unread `sigaction`, `fork`,
`pthread_create`; `void` is a re-count artefact (a cast read as a call
name); zlib, zstd and SASL names have no crate; OpenSSL, builtin and
`unresolved` names are owned elsewhere or calls through a parameter;
`cfl_arena_*`, `cfl_variant_create_from_kvlist` and the mpack names are
CFL-MPACK-EXTERNAL-DECLARATIONS' census; and the Fluent Bit system tail of
2-leaf lifecycle callees (`flb_*_init_all`, `flb_*_exit`, `flb_*_destroy`,
`flb_tls_set_*`, `flb_upstream_set_*`, `flb_notification_*`,
`flb_mp_validate_*_chunk`, `flb_env_var_translate` and the rest of
[artifacts/recount-tip.json](artifacts/recount-tip.json)) was not read. None
of the tail blocks a row alone.

## 2. Declared

Each reading is written above its declaration. Libc declarations are
`revision flexible` (trust boundary 28, read from the audited host's
prototypes and the C and POSIX texts); the Fluent Bit and CMetrics ones are
pinned at 046accf6, and each definition, with each body it reaches, is
byte-identical at 66910c10 ([scripts/fetch.sh](scripts/fetch.sh) and
[scripts/bodies.py](scripts/bodies.py) over the files fetched from the
public upstream repository, which has no checkout here; line ranges and
SHA-256 per definition in [artifacts/bodies.json](artifacts/bodies.json)).
The names are in [artifacts/declared-names.txt](artifacts/declared-names.txt).

| Callee | Module | Mode |
|---|---|---|
| `labs` | `libc/stdlib.qv` | borrowed, none (`__attribute__((__const__))`) |
| `getenv` | same | borrowed, none (the environment's string: `strerror`'s statement for a pointer result with no custody) |
| `backtrace` | same | borrowed, none (writes the caller's array) |
| `getentropy`, `uname` | `libc/unistd.qv` | borrowed, none (write the caller's buffer or record) |
| `getpwnam` | same | borrowed, none (a static record the caller must not free) |
| `flb_ring_buffer_mark_flushed` | `fluent_bit/scalar_helpers.qv` | borrowed, none (its own lock, `lwrb_get_full`, which sends no event, and a flag write) |
| `flb_router_chunk_context_init`, `flb_net_ctx_init`, `flb_net_setup_init` | same | borrowed, none (constants and list heads into storage the caller owns) |
| `flb_tls_set_verify_hostname`, `flb_pack_init` | same | borrowed, none (one integer store; `flb_pack_init` into a file-scope `int`) |
| `flb_http_server_property_is_allowed` | same | borrowed, none (compares with six literals) |
| `flb_plugin_alias_get` | same | borrowed, none (a string of the library's alias tables, under its static mutex) |
| `prometheus__{label,time_series,metric_metadata,sample,write_request}__init` | `cmetrics/prometheus_remote_write.qv` (new, selected in `cycle19-resource-contracts.json`) | borrowed, none (copy a static initializer) |
| `prometheus__write_request__get_packed_size`, `__pack` | same | borrowed, none |
| `prometheus__write_request__unpack` | same | `resource_return_owned(nullable)` |
| `prometheus__write_request__free_unpacked` | same | `resource_released(message, nullable)`, allocator borrowed |

The CMetrics module follows `fluent_otel_proto/generated.qv`
(OTEL-PROTO-PHASE-B1) clause for clause for each generated function kind.
Every Fluent Bit body admitted here, and every body it reaches, logs nothing
and invokes no configured callback, so W46's refusals do not apply; none
allocates or releases through an argument.

## 3. Pins and locks

`providers/contracts.py sync` regenerated the three inventory locks and the
load path (one new module; 23 declarations). `quirin-audit pin` at 046accf6
([scripts/pin.sh](scripts/pin.sh), private logs `private/pin/{before,after}/`)
recorded the 6 flexible libc entries, the 8 Fluent Bit ones and the 9
CMetrics ones. `pin --check`, before and after:

| Crate | Before (merged base) | After (tip) |
|---|---|---|
| quirin-provider-libc | exit 0 | exit 0 |
| quirin-provider-fluent-bit | exit 1: 115 recorded, 3 not in force | exit 1: 123 recorded, the same 3 not in force (`flb_config_set_program_name`, `flb_tail_config_destroy`, `flb_tail_file_remove`, as at base) |
| qcore-provider-cmetrics | 31 recorded, 0 not in force (the first run's log records exit 2 with no message; rerun with the merged base's binary, exit 0, `private/pin/recheck-before-cmetrics.log`) | exit 0: 40 recorded, 0 not in force |

No new pin takes an existing one out of force, so no declaration was
withdrawn; `src/flb_config.c` gets no new pin. `pin --verify-contracts`
exits 0. No identity is recorded at 66910c10.

The CMetrics manifest's digest is pinned in
`contract/profiles/cmetrics-counter/source-contracts.json`; the new module
changes it, so that pin is updated to the new manifest digest
(`f49e9ae6…`), as earlier cmetrics modules did (the gate's
`shipped_cmetrics_selection_loads_canonical_policy` named it).

## 4. Fixtures

[`w44_callee_remainder.rs`](../../../crates/qcore-c-gateway/tests/cfl_mpack_external_declarations/w44_callee_remainder.rs),
a module of the existing `cfl_mpack_external_declarations` target (no new
binary; one `mod` line in the parent), over the production modules: each
measured call shape Safe (12 bodies); the same bodies refused at an
uncontracted call without the card's sections; a `getenv`, `getpwnam` or
`flb_plugin_alias_get` result released is never Safe; an unpacked message
leaked is one leak and released twice is never Safe (released once is among
the Safe shapes); an owned object handed only to a borrowed position
(`getentropy`, `flb_net_setup_init`, `__pack`, and, added after the
measurement, `prometheus__metric_metadata__init` on a message embedded in a
heap entry, `pack_metric_metadata`'s error-arm shape) is still one leak.
Size types are `__SIZE_TYPE__` and
`labs` is spelled `long long`; the LLP64 scan over the card's test files
exits 0.

## 5. Measurement

Opt-in `current --monkey-linked` and the fluent-bit-system route, each
revision from its own `git archive` tree and release binary
([scripts/job.sh](scripts/job.sh), `build.sh`, `routes.sh`,
`opt-in-current.sh`, `system.sh`; outputs in `private/m/`, digests in
[artifacts/digests.sha256](artifacts/digests.sha256)): base `0da0e95c9`,
merged base (`83f77026c` merged) and tip `92de73f7b`. The tip tree was
checked equal to `git archive 92de73f7b`. Later commits change records and
the cmetrics-counter profile's manifest digest only. Pinned routes
(`quirin-audit measure --declared`) cannot run on this host (no
`build/cycle19` inputs): not run, nothing fabricated.

| Route | Base | Merged base | Tip |
|---|---|---|---|
| opt-in current | 1,223 / 2 / 3,572 / 7 | 1,227 / 2 / 3,568 / 7 | **1,228** / 2 / **3,566** / **8** |
| fluent-bit-system | 126 / 0 / 318 / 4 | 132 / 0 / 312 / 4 | 132 / 0 / 312 / 4 |

Safe / Pending / Unknown / Unsafe. Every moved row, base → tip
([artifacts/optin-moved.jsonl](artifacts/optin-moved.jsonl),
[artifacts/system-moved.jsonl](artifacts/system-moved.jsonl)):

| Route | Row | Move | Rests on |
|---|---|---|---|
| opt-in | `rdkafka_timer.c::rd_kafka_timers_interrupt` | Unknown → Safe | W44 (`cnd_signal`) |
| opt-in | `mk_user.c::mk_user_undo_uidgid` | Unknown → Safe | W44 (`setegid`, `seteuid`) |
| opt-in | `mk_utils.c::mk_utils_gmt2utime` | Unknown → Safe | W44 (`strptime`) |
| opt-in | `tls_openssl.c::tls_pread` | Unknown → Safe | W44 (`pread`) |
| opt-in | `mk_http.c::mk_http_range_set` | Unknown → Safe | **this card**: `labs`, `lseek` |
| opt-in | `cmt_encode_prometheus_remote_write.c::pack_metric_metadata` | Unknown → **Unsafe** | **this card**: `prometheus__metric_metadata__init`; `calloc`, `cfl_sds_create`, `__errno_location` |
| system ×2 | `flb_output.c::prop_key_check` | Unknown → Safe | W44 (`strncasecmp`) |
| system ×2 | `flb_scheduler.c::random_uniform` | Unknown → Safe | W44 (`flb_random_bytes`, `rand`) |
| system ×2 | `flb_scheduler.c::backoff_full_jitter` | Unknown → Safe | W44 (`random_uniform` summarised) |

The W44 rows are W44's measured moves, carried by the merge and justified in
its report. This card's two:

* **`mk_http_range_set` Unknown → Safe.** At the merged base its refusals
  were the store `in->bytes_total = labs(sh->ranges[1] - sh->ranges[0]) + 1`
  (`mk_http.c:434`, "indirect memory access is outside the resource
  projection": the stored value was an uncontracted call's result) and, after
  it, `unresolved resource identity` for `sh` and `in` at `:438-440`. With
  `labs` declared as a `__const__` scalar function (borrowed argument, no
  custody returned) the store is a scalar field store, the call can neither
  move custody nor touch memory, and the aliases `sh = &sr->headers` and
  `in = &sr->in_file` stay resolved. The row acquires no resource, has no
  refusal left, and rests on `labs` and `lseek` only; its dereferences of
  `sh` and `in` are recorded as null premises (two more than at the merged
  base, the `:434` line's), not discharged by the declaration.
* **`pack_metric_metadata` Unknown → Unsafe (provisional).** At the merged
  base the uncontracted `prometheus__metric_metadata__init(&metadata_entry->data)`
  left `metadata_entry` (the `calloc` at `:612`) unresolved at every later
  line. Declared borrowed (it copies a static initializer into the embedded
  struct and neither frees nor retains it), the identity resolves and the
  analyser reports the obligation live at the four error returns
  (`:638` unexpected metric type, `:649`, `:660`, `:671` after a failed
  `cfl_sds_create`), where the body returns without freeing or linking
  `metadata_entry`. The row keeps Unknown refusals (indirect member access,
  the uncontracted `cfl_list_add`); Unsafe dominates the join. This is the
  same leak W44-LEAK-PIN-AUDIT classed as class (a) error-path evidence
  (`classification.md` rows 50-51, with the same reading of the `__init`
  call): provisional-Unsafe evidence on allocation-failure and
  unexpected-type arms, not an upstream defect claim, and nothing is filed.

Other changed rows stay Unknown ([artifacts/optin-changed.txt](artifacts/optin-changed.txt),
[artifacts/system-changed.txt](artifacts/system-changed.txt), merged base →
tip): every declared callee's leaf leaves its row; some rows gain an
`unresolved resource identity` in its place (`append_entry_to_prometheus_label_list`'s
`index` and `label_list`, `flb_output_set_property`'s `tmp`, `mk_http_init`'s
`sr`), and `cmt_decode_prometheus_remote_write_create`,
`set_up_time_series_for_label_set`, `append_metric_to_timeseries`,
`render_remote_write_context_to_sds`, `flb_output_init_all` (which also loses
two interior-borrow-ended uses), `flb_engine_start`, `flb_task_create`,
`schedule_request_promote`, `rd_rand_bytes`, `mk_kernel_version`,
`mk_user_init`, `mk_user_set_uidgid`, `mk_utils_stacktrace`,
`flb_input_chunk_ring_buffer_collector`, `rd_unittest` and
`unittest_idempotent_producer` keep other refusals.

**Prediction against measured.** [PREDICTION.md](PREDICTION.md): the
system block (three moves in both units, `delta Safe +6`) as predicted, no
missing and no extra move. Opt-in: W44's four as predicted; two unpredicted
moves (`mk_http_range_set` → Safe, `pack_metric_metadata` → Unsafe), so the
prediction's "no Safe → non-Safe and no new Unsafe" holds for the first half
and misses the second: the prediction considered only the release pair's
caller and not an obligation an `__init` call had hidden behind an
unresolved identity. The leaf counts (16 opt-in, 20 system) are as predicted.
No Safe row is lost.

## 6. Gate

`python3 scripts/gate_scope.py --base 0da0e95c9 --out private/gate`
through the toolchain environment, at head `92de73f7b` (started
2026-11-30T06:16Z, finished 16:35Z; private record `private/gate/gate.json`,
`"ok": false`):

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy (seven targets) | 0 | |
| rust-suite | 101 | 297 units, 5,312 passed, **1 failed**, 11 ignored, 10 filtered |
| both re-evaluation probes | 0 | |
| python | 1 | 834 tests, **1 failure** |
| provider package build, verify-all, verify | 0 | |
| provider-test | 0 | 188 passed, 0 failed, 1 ignored |
| provider fmt, provider clippy | 0 | |

* The Rust failure is this card's: `qcore-audit::test::source_contract_config`'s
  `shipped_cmetrics_selection_loads_canonical_policy` ("contract inventory
  digest mismatch"): the new module changed the cmetrics manifest that
  `contract/profiles/cmetrics-counter/source-contracts.json` pins (§3).
  Fixed in `fabb52e9c`; re-run after the gate through `scripts/gate_slot.py`
  (`cargo test -p qcore-audit --test source_contract_config
  shipped_cmetrics_selection_loads_canonical_policy`): exit 0, 1 passed
  (`private/post/cmetrics.log`).
* The Python failure is the base's:
  `CommittedMatrixIsSelfConsistent.test_each_derived_dimension_matches_the_section_it_counts`
  (`dimensions.named_followups` 1,166 against 1,168), which W44's report
  records failing the same way on the base tree; this card adds no matrix
  entry.
* The fixture control added after the measurement (§4) re-run through
  `scripts/gate_slot.py` (`cargo test -p qcore-c-gateway --test
  cfl_mpack_external_declarations w44r_`, Clang 21 present): exit 0, 5
  passed (`private/post/w44r.log`).
* No Lean change; LLP64 scan over the card's test files and
  `check_report_hygiene.py`: exit 0.

## 7. Follow-ups

* W44-CALLEE-NO-CORPUS-BODY (amended): the two named groups and 21 more
  callees are declared; what remains blocks no row alone that a declaration
  could free (every such callee is refused or owned elsewhere), and the
  sub-4-leaf tail of §1 is unread.
* `pack_metric_metadata`'s provisional Unsafe is the W44-LEAK-PIN-AUDIT
  class (a) leaf now visible on opt-in current; it is evidence for that
  audit's classification, not a new item.
* STATUS's contract-corpus line is left to the integrator's regeneration,
  as W44 left it.

## Increment paragraph

See `integration-amendments.json`.
