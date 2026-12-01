# W44-CALLEE-NO-CORPUS-BODY

USER DECISION 2026-11-29: launch this card to write contracts. Base
`0da0e95c9` (integrate/r101). Fluent Bit 046accf6 (prepared tree
`private/fb-046accf6`, read only). The prediction is
[PREDICTION.md](PREDICTION.md), committed before the semantic commit.

**Question.** The matrix entry (W44-CORPUS-CALLEE-SUMMARIES, 950 leaves /
217 callees, cfl_sds_cat_safe 170) is stale: CFL, mpack and `flb_sds` have
been declared since. Which uncontracted callees with no body in any analysed
unit remain on the two routes this host can run, and which can a declaration
read from the body state truthfully?

**Answer.** At base, 150 such callees (395 leaves) on opt-in `current` and
119 (473 leaves) on fluent-bit-system, blocking 15 and 18 rows alone (§1).
None of the original entry's CFL or mpack names blocks a row any more;
`cfl_sds_cat_safe` has no leaf. The card declares 22 callees (§2): 13 libc
calls in quirin-provider-libc and 9 Fluent Bit helpers in
quirin-provider-fluent-bit. Every other ranked callee is refused with its
reason or owned elsewhere (§3). Measured base against tip `09e970543`: opt-in current 1,223 → 1,227 Safe
(the four predicted rows), fluent-bit-system 126 → 132 Safe (the four
predicted rows and, unpredicted, `backoff_full_jitter` in both units, whose
only leaf was a call to the newly Safe `random_uniform`). No other status
moves; no Safe row is lost and no Unsafe is added (§5).

No analyser, gateway or Lean code changes, so no rule and no Lean parity is
due; every verdict move rests on a new declaration, named per row (§5).

## 1. The re-count

[scripts/recount.py](scripts/recount.py) reads each route's
`resource-diagnostics.json` and keeps every `call to uncontracted function F`
leaf of an Unknown row whose F is no function row of any analysed unit of
either report. [scripts/defs.py](scripts/defs.py) then classes F by a lexical
scan of the prepared tree and the host's C library headers:

* `body-in-unit`: a header or `#include`d `.c` definition (Monkey's event
  backends are `#include`d into `mk_event.c`), so the calling unit has the
  body and the callee is a summary-route problem, not this entry's. Opt-in:
  81 callees, 352 leaves; system: 11, 34. Listed apart in the artifact.
* `libc` (the host headers declare it with `extern`): owned only by
  quirin-provider-libc, whatever emulations the tree defines (Windows glob,
  WAMR sockets);
* `builtin`: RUST-SIDE-CONTRACT-MIGRATION phase 2's;
* `library` (a `.c` body outside every analysed unit, or a known library
  prefix) and `unresolved` (no definition: a call through a parameter).

Inputs and digests: [artifacts/digests.sha256](artifacts/digests.sha256);
output [artifacts/recount-base.json](artifacts/recount-base.json) (per route:
status, per-callee leaves, rows naming it, rows it alone blocks and their
names, grouped by owner) and [artifacts/defs-base.json](artifacts/defs-base.json).
The lexical scan misses macro-generated definitions: msgpack-c's
`msgpack_pack_*` (`msgpack_pack_inline_func(_str)`) are header bodies the
scan reads as `library`; §3 records them as such.

| Route | Callees | Leaves | Rows naming one | Rows one alone blocks | by class |
|---|---|---|---|---|---|
| opt-in current | 150 | 395 | 206 | 15 | 47 libc, 74 library, 21 unresolved, 8 builtin |
| fluent-bit-system | 119 | 473 | 50 | 18 (9 functions × 2 units) | 6 libc, 113 library |

Ranked by rows alone blocked, then leaves (opt-in / system leaves; "alone"
counts rows):

| Callee | Owner | Leaves | Alone | Disposition |
|---|---|---|---|---|
| `strncasecmp` | libc | 1 / 10 | 0 / 2 | declared |
| `flb_kv_release` | fluent-bit | 0 / 8 | 0 / 2 | refused (§3) |
| `flb_config_map_create` | fluent-bit | 0 / 4 | 0 / 2 | refused |
| `flb_input_pause_all` | fluent-bit | 0 / 4 | 0 / 2 | refused |
| `sscanf` | libc | 1 / 2 | 0 / 2 | refused |
| `flb_config_prop_get` | fluent-bit | 0 / 2 | 0 / 2 | refused (pin tool) |
| `flb_config_task_map_grow` | fluent-bit | 0 / 2 | 0 / 2 | refused |
| `flb_http_client_debug_setup` | fluent-bit | 0 / 2 | 0 / 2 | refused |
| `flb_input_coro_finished` | fluent-bit | 0 / 2 | 0 / 2 | refused |
| `cnd_signal` | libc | 3 / 0 | 1 / 0 | declared |
| `pread`, `strptime` | libc | 1 / 0 each | 1 / 0 each | declared |
| `bind`, `accept4`, `mremap`, `munmap`, `pthread_rwlock_init`, `pthread_rwlock_destroy`, `realpath` | libc | 1-2 / 0 | 1 / 0 each | refused by earlier cards |
| `RAND_priv_bytes` | openssl | 1 / 0 | 1 / 0 | owned elsewhere |
| `__builtin_nanf` | builtins | 1 / 0 | 1 / 0 | owned elsewhere |
| `cb`, `compare`, `rd_qsort_r_cmp` | — | 1 / 0 each | 1 / 0 each | calls through a parameter |
| `__builtin_alloca`, `__builtin_memcpy`, `__builtin_memmove` | builtins | 91 / 0 | 0 | owned elsewhere |
| `msgpack_pack_str`, `_str_body`, `_uint64`, `_map` | msgpack | 0 / 118 | 0 | refused |
| `flb_hash_table_del_ptr`, `flb_hash_table_get` | fluent-bit | 26 / 26 | 0 | refused |
| `flb_metrics_add`, `flb_router_chunk_context_destroy`, `flb_kv_item_create` | fluent-bit | 0 / 40 | 0 | refused |
| `mpack_read_tag`, `mpack_peek_tag` | mpack | 18 / 0 | 0 | refused earlier (MPACK-STRUCT-RESULT-BY-VALUE) |
| `flb_utils_bytes_to_human_readable_size`, `flb_utils_size_to_bytes`, `flb_kv_init` | fluent-bit | 0 / 22 | 0 | declared |

The full table is the artifact; every callee with a row alone or four or
more leaves has a disposition in §2 or §3.

## 2. Declared

Each reading is written above its declaration. Libc declarations are
`revision flexible` (trust boundary 28, read from the host's prototypes and
the C and POSIX texts); Fluent Bit ones are pinned at 046accf6 and each
definition is byte-identical at 66910c10
([scripts/bodies.py](scripts/bodies.py) over the files fetched from the
public upstream repository; that revision has no checkout here).

| Callee | Module | Mode |
|---|---|---|
| `strncasecmp`, `strspn`, `atof`, `rand` | `libc/stdlib.qv` (`libc/string.qv` is published) | borrowed, none |
| `cnd_signal`, `cnd_broadcast` | `libc/threads.qv` (librdkafka builds with `WITH_C11THREADS 1`) | borrowed, none (`cnd_wait`'s statement) |
| `pread`, `isatty`, `chdir`, `setegid`, `seteuid` | `libc/unistd.qv` | borrowed, none (`read`'s statement for `pread`) |
| `strptime` | `libc/time.qv` | borrowed; `resource_return_interior(s, nullable)` (`strchr`'s statement) |
| `feof` | `libc/stdio.qv` | borrowed (a stream use), none |
| `flb_kv_init` | `fluent_bit/scalar_helpers.qv` (new, selected in `cycle19-resource-contracts.json`) | borrowed, none (`mk_list_init` on a head the caller owns) |
| `flb_utils_bool`, `flb_utils_size_to_bytes`, `flb_utils_time_to_seconds`, `flb_log_get_level_str` | same | borrowed, none |
| `flb_utils_bytes_to_human_readable_size` | same | borrowed, none (one `snprintf` into the caller's buffer) |
| `flb_mp_count` | same | borrowed, none (a function-local mpack reader, no callback installed) |
| `flb_random_bytes` | same | borrowed, none (a descriptor opened and closed inside) |
| `flb_time_get` | `fluent_bit/time.qv` | borrowed, none (`timespec_get` into the caller's struct) |

Every Fluent Bit body admitted here, and every body it reaches, logs nothing
and invokes no configured callback, so W46's refusals (a Fluent Bit log path
updates counters and can reach the cmetrics log callback) do not apply.

## 3. Refused or owned elsewhere

| Callee | Reason |
|---|---|
| `flb_config_prop_get` | reads as `resource_return_borrowed_from(list, nullable)`, but `src/flb_config.c`'s conditional groups do not balance, so `quirin-audit pin` digests a definition there to the end of the file and finds no later site: pinning line 777 took `flb_config_set_property` (line 855, `input_instance.qv`) out of force (`flb_config_set_program_name`, after both, is already not in force at base in the same file, consistent with the same scan but not separately diagnosed). Measured and reverted; C-IDENTITY-SITES-AFTER-UNBALANCED-BODY (amended) |
| `flb_kv_release`, `flb_input_coro_finished`, `flb_config_map_destroy`, `flb_chunk_trace_destroy`, `flb_tls_destroy`, `flb_callback_destroy`, `flb_router_chunk_context_destroy` | release objects reached through the argument (list elements, coroutines, members): W45-FB-BACKLOG-REACHABLE-RELEASE, LERI-ELEMENTS-RELEASED-DECLARED-FORM |
| `flb_config_task_map_grow` | `flb_config_task_map_resize` reallocates `config->task_map` (frees the old map) through a borrowed `config`, and logs on failure |
| `flb_config_map_create`, `flb_kv_item_create`, `flb_metrics_add`, `flb_net_host_set` | allocate objects linked into or stored in caller structures; each but the last also logs (`flb_errno`, `flb_warn`, `flb_error`) |
| `flb_input_pause_all`, `flb_input_pause`, `flb_input_resume`, `flb_input_rate_gate_protect`, `flb_input_rate_gate_maybe_resume`, `flb_config_map_properties_check`, `flb_utils_timer_consume`, `flb_mp_count_log_records`, `flb_routes_mask_clear_bit` | reach a Fluent Bit log path (and `flb_input_pause` the plugin's `cb_pause`): W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT |
| `flb_http_client_debug_setup` | registers default callbacks in `cb_ctx` (`flb_callback_set` allocates retained entries) and logs |
| `flb_input_rate_update` | `cmt_gauge_set` can reach `cmt_log_print` and `cmt->log_cb` (the same W46 refusal) |
| `flb_hash_table_get`, `flb_hash_table_del_ptr` | a TTL expiry or the delete frees a table entry; `get` also writes an interior pointer to an out slot |
| `flb_ring_buffer_read`, `flb_ring_buffer_write` | `lwrb_read`/`lwrb_write` send `BUF_SEND_EVT` to the buffer's configurable `evt_fn` |
| `flb_filter_do`, `flb_chunk_trace_do_input`, `flb_chunk_trace_pre_output`, `flb_input_log_append_processed` | invoke filter callbacks, allocate and log, or append records into the instance |
| `msgpack_pack_str`, `_str_body`, `_uint64`, `_map`, `_true`, `_false` | header bodies (macro-generated) that call the packer's registered write callback; CG22-CALLBACK-REGISTRY-CONTRACT left the invoking side undeclared |
| `sscanf` | a `%m` conversion allocates into a tail pointer; no declaration constrains the format |
| `fgets` | reads as `resource_return_alias(s, nullable)`, but two pinned native runs record `fgets` executions and the native descriptor binding (`qcore-contract`'s `descriptor_contract_binding`) refuses a derived result instead of passing it unchecked: declared at tip `09e970543`, the gate's `pinned_real_runs_contradict_no_landed_contract` failed on it, so it was withdrawn (its one opt-in leaf, in `mk_rconf_read`, returns) |
| `bind`, `accept4`, `getaddrinfo`, `freeaddrinfo` | refused by earlier libc cards (transparent `sockaddr` union; descriptor and list allocation), `libc/socket.qv` |
| `mremap`, `munmap` | the mapping lifecycle is not declared (`libc/unistd.qv`) |
| `pthread_rwlock_init`/`_destroy`, `pthread_mutex_init`, `mtx_init`, `thrd_join` | in-place object lifecycles (W43-LIBC-IN-PLACE-LIFECYCLE) |
| `realpath` | conditional alias or fresh allocation (`libc/stdlib.qv`) |
| `readdir` | a result owned by the stream, refused in `libc/dirent.qv` |
| `realloc` | the built-in allocator model's, RUST-SIDE-CONTRACT-MIGRATION |
| `__builtin_*` | RUST-SIDE-CONTRACT-MIGRATION phase 2 |
| `RAND_priv_bytes`, `OPENSSL_sk_pop_free`, `BIO_new_mem_buf` and the other OpenSSL names | quirin-provider-openssl's manual-page route (OPENSSL-PROVIDER-PLUGIN): not taken here |
| `cb`, `compare`, `callback`, `rd_qsort_r_cmp` and the other `unresolved` names | calls through a function-pointer parameter: no callee to declare |
| `mpack_read_tag`, `mpack_peek_tag`, `mpack_writer_init_growable`, `cfl_variant_create_from_array`/`_kvlist`, `cfl_arena_*` | refused or owned per CFL-MPACK-EXTERNAL-DECLARATIONS' census |
| zlib, zstd, SASL names | no crate (the user decision of 2026-09-28) |

Neutral and not taken: `flb_ring_buffer_mark_flushed` (`src/flb_ring_buffer.c:240-255`,
identical at 66910c10: a lock, `lwrb_get_full`, a flag write; 2 + 2 leaves,
no row) was read after the semantic commit and is left for a follow-up
rather than re-measured; the cmetrics `prometheus__*__init` generated
initialisers (1 leaf each) belong to qcore-provider-cmetrics.

## 4. Fixtures

[`w44_callee_no_corpus_body.rs`](../../../crates/qcore-c-gateway/tests/cfl_mpack_external_declarations/w44_callee_no_corpus_body.rs),
a module of the existing `cfl_mpack_external_declarations` target (no new
binary), over the production modules: each measured call shape Safe (12
bodies); the same bodies refused at an uncontracted call without the card's
sections; `free` of a `strptime` result never Safe; `feof` on a closed
stream never Safe; an owned buffer handed only to `pread`,
`flb_utils_bytes_to_human_readable_size` or `flb_random_bytes` still a leak.
Size types are `__SIZE_TYPE__`/`__PTRDIFF_TYPE__` and `pread`'s offset is
`long long`; the LLP64 scan exits 0 (the parent file's three deliberate
enumeration positions, and `libc_gap_declarations.rs`'s glibc headers in a
Linux-only target, now carry `llp64-scan: allow`). `libc_gap_declarations.rs`'s
`the_module_index_names_exactly_the_cards_declarations` also stops at this
card's section marker, as it already stopped at CURRENT-CONTEXT-NEW-TRIAGE's.

## 5. Measurement

Opt-in `current --monkey-linked` and the fluent-bit-system route, base
`0da0e95c9` against tip `09e970543` (the semantic commit), each from its own
`git archive` tree and release binary ([scripts/run.sh](scripts/run.sh),
`opt-in-current.sh`, `system.sh`; digests in
[artifacts/digests.sha256](artifacts/digests.sha256)). Later commits change
records, one comment of `scalar_helpers.qv` and the withdrawal of `fgets`
(a declaration none of the moved rows rests on; `mk_rconf_read`, its only
measured caller, stays Unknown with or without it) only. Pinned routes
(`quirin-audit measure --declared`) cannot run on this host (no
`build/cycle19` inputs): not run, nothing fabricated.

| Route | Base | Tip | Moves |
|---|---|---|---|
| opt-in current | 1,223 / 2 / 3,572 / 7 | **1,227** / 2 / **3,568** / 7 | 4 Unknown → Safe |
| fluent-bit-system | 126 / 0 / 318 / 4 | **132** / 0 / **312** / 4 | 6 Unknown → Safe |

Safe / Pending / Unknown / Unsafe. Rows are keyed by unit, so the system
route's static and shared builds of a file count twice (the copied
`moved.py` and `changed_rows.py` key a second unit as `FILE#2`; the
originals let it overwrite the first). Every moved row, with what its tip
row rests on (`contract_dependencies`):

| Route | Row | Base leaves | Rests on |
|---|---|---|---|
| opt-in | `rdkafka_timer.c::rd_kafka_timers_interrupt` | `cnd_signal` | `cnd_signal`, `mtx_lock`, `mtx_unlock`; summaries `rd_kafka_timers_lock`/`_unlock` |
| opt-in | `mk_user.c::mk_user_undo_uidgid` | `setegid`, `seteuid` (branch conditions) | `setegid`, `seteuid`, `mk_print` |
| opt-in | `mk_utils.c::mk_utils_gmt2utime` | `strptime` (branch condition) | `strptime`, `memset`, `timegm` |
| opt-in | `tls_openssl.c::tls_pread` | `pread` | `pread` |
| system ×2 | `flb_output.c::prop_key_check` | `strncasecmp` (branch condition) | `strncasecmp`, `strlen` |
| system ×2 | `flb_scheduler.c::random_uniform` | `flb_random_bytes` (branch condition), `rand` | `flb_random_bytes`, `rand`, `srand`, `time` |
| system ×2 | `flb_scheduler.c::backoff_full_jitter` | `random_uniform` (unpredicted) | the same four; summaries `random_uniform`, `ipow`, `xmin` |

Why each Unknown → Safe is justified: in every row the only refusals at base
were uncontracted calls to the callees now declared (or, for
`backoff_full_jitter`, to the unit's own static `random_uniform`, which is
now Safe and so summarised); each declaration is read from the callee's body
or, for libc, its prototype and the C/POSIX text (§2); each new declaration
is borrowed-only on every argument these rows pass, except `strptime`,
whose interior result `mk_utils_gmt2utime` only tests against NULL. No
obligation of these rows is discharged by a declaration: none of them
acquires a resource the callees could release.

The other changed rows stay Unknown ([artifacts/optin-changed.txt](artifacts/optin-changed.txt),
[artifacts/system-changed.txt](artifacts/system-changed.txt)): the declared
callees' leaves leave them, and some gain an `unresolved resource identity`
refusal in their place (`flb_output_new`'s `instance`, sixteen of
`flb_output_set_property`'s `tmp`, `cb_sb_init`'s `ctx`) or the condition's
other call (`rd_kafka_transport_ssl_set_endpoint_id`). Newly declared or newly Safe callees
remove leaves from `mk_tls_send_file`,
`flb_sched_request_create`, `mk_http_range_parse` and `mk_user_set_uidgid`,
and `metrics_append_input` loses the interior-borrow-ended uses that the
uncontracted `flb_utils_bytes_to_human_readable_size` had caused; each keeps
other refusals.

Re-count at tip ([artifacts/recount-tip.json](artifacts/recount-tip.json)):
opt-in 135 callees / 375 leaves / 12 rows blocked alone; system 108 / 427 /
16. Every declared callee has no leaf left on either route.

Prediction ([PREDICTION.md](PREDICTION.md)) against measured: the opt-in
four as predicted; the system block's two `move` lines as predicted (both
units each), and one unpredicted pair (`backoff_full_jitter`), so `delta
Safe +4` measured +6. No missing move.

## 6. Pins and locks

`providers/contracts.py sync` regenerated both inventory locks and the load
path (one new module; 22 declarations). `quirin-audit pin` at 046accf6
([scripts/pin.sh](scripts/pin.sh)) recorded the 13 flexible libc entries and
the 9 Fluent Bit ones (the libc lock re-pinned from base after `fgets` was
withdrawn); `pin --check` exits 0 for libc and 1 for Fluent Bit,
naming only the three entries already not in force at base
(`flb_config_set_program_name`, `flb_tail_config_destroy`,
`flb_tail_file_remove`); `pin --verify-contracts` and `contracts.py check`
exit 0. No identity is recorded at 66910c10.

## 7. Gate

`python3 scripts/gate_scope.py --base 0da0e95c9` through the toolchain
environment, at head `6bc834869` (private log `private/gate2/gate.json`):
submodules, fmt, clippy (seven), the Rust suite (297 units, 5,308 passed,
0 failed, 11 ignored), both re-evaluation probes, the provider package
build and verifies, the provider tests (188 passed, 0 failed), provider fmt
and clippy all exit 0. The Python suite exits 1 on one test,
`CommittedMatrixIsSelfConsistent.test_each_derived_dimension_matches_the_section_it_counts`
(`dimensions.named_followups` 1,166 against 1,168 entries), which fails the
same way on the base tree; this card adds no entry. `check_lean_audits.py`:
552 audits pass (no Lean change). The first gate run, on `f12bced67`, failed
the two targets §3 records under `fgets` and LIBC-GAP's index test; both are
fixed in `6d9f9e63f`. LLP64 scan over the touched test files: exit 0.

## 8. Follow-ups

* W44-CALLEE-NO-CORPUS-BODY (amended): the new figures, the classes and
  where each remaining group is owned.
* C-IDENTITY-SITES-AFTER-UNBALANCED-BODY (amended): a second measured
  file (`src/flb_config.c`) and a second effect: a new pin earlier in the
  file takes an existing pin out of force (`flb_config_prop_get` against
  `flb_config_set_property`), so a declaration there cannot be pinned until
  the scanner is fixed.
* `flb_ring_buffer_mark_flushed` and the cmetrics `prometheus__*__init`
  initialisers: neutral, unmeasured here (recorded in the amended entry).
* STATUS's contract-corpus line (154 modules, 1,002 declarations) was
  already behind the base's locks (160 modules, 1,112 declarations); this
  card makes it 161 / 1,135 and leaves the line to the integrator's
  regeneration rather than editing a figure it did not produce.
