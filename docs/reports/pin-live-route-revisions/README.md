# PIN-LIVE-ROUTE-REVISIONS

USER DECISION 2026-12-05 ("Pin at audited revisions"). Base `ddc6364e3`
(integrate/r128: main `99e33064a` plus the integrator's withdrawal of
`flb_log_event_encoder_create`), with that withdrawal reverted on this branch
(`ed1f468ef`; the user reversed it the same day and integrate/r128 carries
the same revert). No contract text, no analyser code, no rule and no Lean
change: the card adds reviewed identities to existing lock entries.

## Increment

**PIN-LIVE-ROUTE-REVISIONS** (USER DECISION 2026-12-05, "Pin at audited revisions"; [report](../../reports/pin-live-route-revisions/README.md)). Revision mode withheld every pinned contract whose sites at a live route's Fluent Bit revision matched no reviewed identity (`contract-pin-mismatch`, Pending). `quirin-audit pin --check` (resource, `--bounds`, `--outer`) at `66910c10` (corpus, twelve-home), `046accf6` (system) and `6d12f29c` (slice) over every provider crate with sources in those trees found 63 / 46 / 46 resource entries out of force (fluent-bit 48 / 41 / 41, ctraces 9 / 0 / 0, cmetrics 3 / 2 / 2, chunkio 3 / 3 / 3), none in a bounds or outer lock, and in qcore-provider-libevent (Monkey) only the tip-tracked `mk_vhost_set`. Each was read at that revision against its reviewed `1a9b0d532` body; where custody (takes, releases, retains, returns, nullability) was unchanged it was pinned with `--function` per entry: fluent-bit 35 / 29 / 29, ctraces 6 / 0 / 0, cmetrics 3 / 2 / 2, chunkio 3 / 3 / 3. Omitted, fail-closed (stay withheld at that revision): nine fluent-bit functions absent at all three (`flb_file_{fopen,open,rename,unlink}_safe`, `flb_http_retry_after_parse_headers`, `flb_output_dispatch_destroy`, `flb_output_throttle_{now_ms,wakeup_schedule}`, `flb_task_route_{get,unqueue}`), `flb_mp_chunk_record_create` (custody differs: always a free-standing calloc, not borrowed from `chunk_cobj`), `flb_oauth2_create` (first parameter is `struct flb_config *`), `flb_input_instance_destroy` at `66910c10` (its `tls_crl_file` field effect has no counterpart), and ctraces `ctr_attributes_destroy`, `ctr_id_destroy`, `ctr_span_destroy` at `66910c10` (no NULL check, contract says nullable). After: not in force 13 / 12 / 12 (fluent-bit), 3 / 0 / 0 (ctraces), 0 elsewhere (the Monkey tip entry aside). Lock diffs are identity additions only (50 new identities, each naming the live revisions it was reviewed at; no identity removed, no contract digest changed); `pin` refreshes the `pinned_at` stamp of each touched entry, and none of those functions has a second declaration, so supersession is unaffected. `providers/contracts.py sync`/`check` and `quirin-audit views --check` exit 0. The `flb_log_event_encoder_create` withdrawal of the base is reverted (USER DECISION 2026-12-05); that entry is in force at all three revisions without a new pin. Not measured by this card (the integrator measures the batch): no moved row is claimed; the prediction names eight system rows that call a newly in-force contract and may leave Pending.

## Why

Revision mode (card W45-CONTRACT-REVISION-MODE,
`crates/qcore-audit/src/contract_revision.rs`) withholds a pinned contract
whose audited sites match none of the identities its lock records, so every
call relying on it is held as `contract-pin-mismatch` (`Pending`). The
missing-contract batches pinned their contracts at Fluent Bit `1a9b0d532`
only, while the live routes audit three other revisions:

| Live route | Revision | Confirmed by |
|---|---|---|
| corpus, twelve-home | `66910c10a4d7eafa810b84229cf2dcf7b0f26f97` | `crates/quirin-audit-plugin-measure/inputs/live.json` (`source_commit 66910c10`), `contract/evaluations/{eight-home,twelve-home}/evaluation.json`; tree `.git/HEAD` |
| system | `046accf6aded7906f66a1baf0202da349e521736` | `contract/evaluations/fluent-bit-system/evaluation.json`; tree `.git/HEAD` |
| slice (tail-pause) | `6d12f29c43b6b84fde91f1f124f53a67cf5be08e` | the slice checkout of `live.json`; tree `.git/HEAD` (no evaluation record names it; no lock recorded it before this card) |

The trees are the read-only prepared checkouts named in `live.json`
(`build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source`,
`private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source`,
`private/w47-tail/attempt-1/prep/fluent-bit-clang-source` under the shared
live inputs). Each HEAD was read from its `.git/HEAD` file (detached, equal
to the revision above).

## Method

For every provider crate whose lock covers code inside these trees,
`quirin-audit pin --source-root <tree> --check --crate <crate>` (and
`--bounds`, `--outer` where the crate has those locks) at each revision.
Every entry reported `x … not in force` was then read at that revision: its
sites (prototype and definition) were extracted from the tree and diffed
against the reviewed `1a9b0d532` text
([scripts/fdiff.py](scripts/fdiff.py), [scripts/alldiff.py](scripts/alldiff.py)),
then the differing region and the callees deciding custody were read in the
tree. Decision rule (the brief): custody unchanged (same takes, releases,
retains, returns and nullability) -> `pin --function <name>` at that
revision; custody different, or the function absent, a macro, or a different
signature -> no pin, a revision-specific omission (the contract stays
withheld there, fail-closed). Where a revision's sites are textually equal
to another revision already decided (6d12f29c equals 046accf6 for every
Fluent Bit entry not in force), the decision carries over and is recorded
for both.

## Pin-check counts, before and after

`recorded` = an identity reviewed at that revision; `other revision` = in force
through an identity reviewed at another revision (equal sites); `not in force`
= withheld there. Raw output: the worktree's `private/pincheck-before/` and
`private/pincheck-after/` (not under docs/reports). `quirin-provider-onigmo`
is refused by `pin` (not a crate on `providers/contract-load-path.json`), so it
is not in force on any route and was not checked. `quirin-provider-libc`,
`quirin-provider-openssl` and `quirin-provider-libcurl` have no source in the
Fluent Bit trees (flexible or empty locks) and were skipped.

| Crate | Lock | Revision | Before: recorded / other revision / not in force | After | Pinned | Omitted |
|---|---|---|---|---|---|---|
| `quirin-provider-fluent-bit` | resource | `66910c10` | 82 / 238 / 48 | 117 / 238 / 13 | 35 | 13 |
| `quirin-provider-fluent-bit` | resource | `046accf6` | 147 / 180 / 41 | 176 / 180 / 12 | 29 | 12 |
| `quirin-provider-fluent-bit` | resource | `6d12f29c` | 0 / 327 / 41 | 29 / 327 / 12 | 29 | 12 |
| `quirin-provider-fluent-bit` | bounds | `66910c10` | 20 / 0 / 0 | 20 / 0 / 0 | 0 | 0 |
| `quirin-provider-fluent-bit` | bounds | `046accf6` | 20 / 0 / 0 | 20 / 0 / 0 | 0 | 0 |
| `quirin-provider-fluent-bit` | bounds | `6d12f29c` | 0 / 20 / 0 | 0 / 20 / 0 | 0 | 0 |
| `quirin-provider-fluent-bit` | outer | `66910c10` | 2 / 0 / 0 | 2 / 0 / 0 | 0 | 0 |
| `quirin-provider-fluent-bit` | outer | `046accf6` | 2 / 0 / 0 | 2 / 0 / 0 | 0 | 0 |
| `quirin-provider-fluent-bit` | outer | `6d12f29c` | 0 / 2 / 0 | 0 / 2 / 0 | 0 | 0 |
| `qcore-provider-ctraces` | resource | `66910c10` | 20 / 16 / 9 | 26 / 16 / 3 | 6 | 3 |
| `qcore-provider-ctraces` | resource | `046accf6` | 20 / 25 / 0 | 20 / 25 / 0 | 0 | 0 |
| `qcore-provider-ctraces` | resource | `6d12f29c` | 0 / 45 / 0 | 0 / 45 / 0 | 0 | 0 |
| `qcore-provider-cmetrics` | resource | `66910c10` | 31 / 44 / 3 | 34 / 44 / 0 | 3 | 0 |
| `qcore-provider-cmetrics` | resource | `046accf6` | 45 / 31 / 2 | 47 / 31 / 0 | 2 | 0 |
| `qcore-provider-cmetrics` | resource | `6d12f29c` | 0 / 76 / 2 | 2 / 76 / 0 | 2 | 0 |
| `qcore-provider-cmetrics` | bounds | `66910c10` | 1 / 0 / 0 | 1 / 0 / 0 | 0 | 0 |
| `qcore-provider-cmetrics` | bounds | `046accf6` | 1 / 0 / 0 | 1 / 0 / 0 | 0 | 0 |
| `qcore-provider-cmetrics` | bounds | `6d12f29c` | 0 / 1 / 0 | 0 / 1 / 0 | 0 | 0 |
| `qcore-provider-chunkio` | resource | `66910c10` | 8 / 32 / 3 | 11 / 32 / 0 | 3 | 0 |
| `qcore-provider-chunkio` | resource | `046accf6` | 18 / 22 / 3 | 21 / 22 / 0 | 3 | 0 |
| `qcore-provider-chunkio` | resource | `6d12f29c` | 0 / 40 / 3 | 3 / 40 / 0 | 3 | 0 |
| `qcore-provider-chunkio` | bounds | `66910c10` | 5 / 0 / 0 | 5 / 0 / 0 | 0 | 0 |
| `qcore-provider-chunkio` | bounds | `046accf6` | 5 / 0 / 0 | 5 / 0 / 0 | 0 | 0 |
| `qcore-provider-chunkio` | bounds | `6d12f29c` | 0 / 5 / 0 | 0 / 5 / 0 | 0 | 0 |
| `quirin-provider-cfl` | resource | `66910c10` | 42 / 12 / 0 | 42 / 12 / 0 | 0 | 0 |
| `quirin-provider-cfl` | resource | `046accf6` | 44 / 10 / 0 | 44 / 10 / 0 | 0 | 0 |
| `quirin-provider-cfl` | resource | `6d12f29c` | 0 / 54 / 0 | 0 / 54 / 0 | 0 | 0 |
| `quirin-provider-cfl` | bounds | `66910c10` | 1 / 0 / 0 | 1 / 0 / 0 | 0 | 0 |
| `quirin-provider-cfl` | bounds | `046accf6` | 1 / 0 / 0 | 1 / 0 / 0 | 0 | 0 |
| `quirin-provider-cfl` | bounds | `6d12f29c` | 0 / 1 / 0 | 0 / 1 / 0 | 0 | 0 |
| `quirin-provider-msgpack` | resource | `66910c10` | 1 / 7 / 0 | 1 / 7 / 0 | 0 | 0 |
| `quirin-provider-msgpack` | resource | `046accf6` | 8 / 0 / 0 | 8 / 0 / 0 | 0 | 0 |
| `quirin-provider-msgpack` | resource | `6d12f29c` | 0 / 8 / 0 | 0 / 8 / 0 | 0 | 0 |
| `quirin-provider-mpack` | resource | `66910c10` | 34 / 0 / 0 | 34 / 0 / 0 | 0 | 0 |
| `quirin-provider-mpack` | resource | `046accf6` | 34 / 0 / 0 | 34 / 0 / 0 | 0 | 0 |
| `quirin-provider-mpack` | resource | `6d12f29c` | 0 / 34 / 0 | 0 / 34 / 0 | 0 | 0 |
| `quirin-provider-fluent-otel-proto` | resource | `66910c10` | 82 / 0 / 0 | 82 / 0 / 0 | 0 | 0 |
| `quirin-provider-fluent-otel-proto` | resource | `046accf6` | 82 / 0 / 0 | 82 / 0 / 0 | 0 | 0 |
| `quirin-provider-fluent-otel-proto` | resource | `6d12f29c` | 0 / 82 / 0 | 0 / 82 / 0 | 0 | 0 |
| `quirin-provider-fluent-otel-proto` | bounds | `66910c10` | 4 / 0 / 0 | 4 / 0 / 0 | 0 | 0 |
| `quirin-provider-fluent-otel-proto` | bounds | `046accf6` | 4 / 0 / 0 | 4 / 0 / 0 | 0 | 0 |
| `quirin-provider-fluent-otel-proto` | bounds | `6d12f29c` | 0 / 4 / 0 | 0 / 4 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | resource | `66910c10` | 241 / 8 / 0 | 241 / 8 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | resource | `046accf6` | 240 / 9 / 0 | 240 / 9 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | resource | `6d12f29c` | 0 / 249 / 0 | 0 / 249 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | bounds | `66910c10` | 86 / 0 / 0 | 86 / 0 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | bounds | `046accf6` | 86 / 0 / 0 | 86 / 0 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | bounds | `6d12f29c` | 0 / 86 / 0 | 0 / 86 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | outer | `66910c10` | 1 / 0 / 0 | 1 / 0 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | outer | `046accf6` | 1 / 0 / 0 | 1 / 0 / 0 | 0 | 0 |
| `qcore-provider-librdkafka` | outer | `6d12f29c` | 0 / 1 / 0 | 0 / 1 / 0 | 0 | 0 |
| `qcore-provider-libevent` | resource | `66910c10` | 28 / 12 / 1 | 28 / 12 / 1 | 0 | 0 |
| `qcore-provider-libevent` | resource | `046accf6` | 28 / 12 / 1 | 28 / 12 / 1 | 0 | 0 |
| `qcore-provider-libevent` | resource | `6d12f29c` | 0 / 40 / 1 | 0 / 40 / 1 | 0 | 0 |
| `qcore-provider-libevent` | bounds | `66910c10` | 1 / 0 / 0 | 1 / 0 / 0 | 0 | 0 |
| `qcore-provider-libevent` | bounds | `046accf6` | 1 / 0 / 0 | 1 / 0 / 0 | 0 | 0 |
| `qcore-provider-libevent` | bounds | `6d12f29c` | 0 / 1 / 0 | 0 / 1 / 0 | 0 | 0 |

The `qcore-provider-libevent` line is the Monkey crate: all 40 pinned entries
(the `monkey/` modules, sites under `lib/monkey`, plus the libevent-proper
entries reviewed elsewhere) are in force at every revision; the one entry not
in force is `mk_vhost_set`, which tracks the tip of an unreleased Monkey branch
and is unresolved on this host (`repository-missing`), not a revision
mismatch, so it is outside this card. The lock identifies Monkey sites by
paths relative to the Fluent Bit checkout root (`lib/monkey/...`), so the Fluent
Bit tree is the source root for these entries; the corpus route's separate
Monkey copy (`build/cycle19/c-gateway-wave-pin/monkey/monkey-source`) is a
byte copy of `lib/monkey` at `66910c10` per its `qcore-monkey-inputs.json`
(`source_revision 66910c10…`), with no `.git`.

## Decisions per crate and revision

Line numbers are at the named revision. `6d12f29c` has textually equal sites
to `046accf6` for every Fluent Bit and library entry out of force
(`scripts/fdiff.py` with `BASE=046accf6`), so its decisions are those of
`046accf6`; `pin` recorded it beside the `046accf6` identity.

### `quirin-provider-fluent-bit`

`66910c10` (corpus, twelve-home): 48 not in force before this card; 35 pinned, 13 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `flb_file_fopen_safe` | **omitted** | absent: no site in include/fluent-bit/flb_file.h or src/flb_file.c |
| `flb_file_open_safe` | **omitted** | absent (and src/flb_file_win32.c absent) |
| `flb_file_rename_safe` | **omitted** | absent |
| `flb_file_unlink_safe` | **omitted** | absent |
| `flb_http_retry_after_parse_headers` | **omitted** | absent (src/flb_http_retry_after.c, header absent) |
| `flb_input_instance_destroy` | **omitted** | custody differs: the contract's field effect `tls_crl_file |-> #released` has no counterpart (src/flb_input.c:1148 frees no tls_crl_file; the field is absent at this revision), and flb_processor_input_stop is not called |
| `flb_mp_chunk_record_create` | **omitted** | custody differs: src/flb_mp.c:1322 always flb_calloc's a free-standing record (no chunk_cobj record pool), so the result is not borrowed from chunk_cobj as the contract states |
| `flb_oauth2_create` | **omitted** | different signature: first parameter struct flb_config *config (include/fluent-bit/flb_oauth2.h:96, src/flb_oauth2.c:1181), contract names struct flb_output_instance *ins |
| `flb_output_dispatch_destroy` | **omitted** | absent |
| `flb_output_throttle_now_ms` | **omitted** | absent (src/flb_output_throttle.c absent) |
| `flb_output_throttle_wakeup_schedule` | **omitted** | absent |
| `flb_task_route_get` | **omitted** | absent |
| `flb_task_route_unqueue` | **omitted** | absent |
| `flb_config_map_set` | pinned | string kept-when-equal optimisation absent; borrowed |
| `flb_decompression_context_destroy` | pinned | snappy inner-context branch absent (src/flb_compression.c:125); context still freed when non-NULL (flb_free at end); release(context, nullable) unchanged |
| `flb_env_get` | pinned | static env_file_path() inlined as a file:// prefix skip on a local path; returned value still borrowed from env |
| `flb_http_client` | pinned | only the __EMSCRIPTEN__ guard around add_host_and_content_length absent |
| `flb_http_do` | pinned | only the __EMSCRIPTEN__ flb_wasm_http_execute branch absent |
| `flb_http_request_set_header` | pinned | older body: lowercase copy allocated and freed locally; name and value copied by flb_hash_table_add (value_length forced >0, so the copying arm); all arguments borrowed |
| `flb_http_response_commit` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_response_set_header` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_response_set_status` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_server_init_with_options` | pinned | max_decoded_body_size / http1_max_header_size defaults absent; borrowed |
| `flb_http_server_options_init` | pinned | two option defaults absent; borrowed |
| `flb_input_log_append` | pinned | input_log_append without exact_records; buf never freed (only a processor's distinct out_buf), same ring-buffer / processed_internal callees |
| `flb_input_set_property` | pinned | tls.crl_file absent; borrowed |
| `flb_log_event_decoder_next` | pinned | recursion with a depth limit instead of goto; context and event borrowed |
| `flb_log_event_encoder_group_end` | pinned | returns -1 instead of the commit code; borrowed |
| `flb_log_event_encoder_group_header_end` | pinned | same |
| `flb_log_event_encoder_init` | pinned | output_limit field absent, msgpack_sbuffer_write writer; borrowed |
| `flb_lua_tomsgpack` | pinned | stack index arithmetic only; borrowed |
| `flb_mp_chunk_cobj_destroy` | pinned | no record pool; records flb_free'd; chunk_cobj freed when non-NULL |
| `flb_mp_chunk_cobj_record_next` | pinned | records calloc'd and linked into chunk_cobj->records (src/flb_mp.c:1815) before out_record is set; derived from chunk_cobj |
| `flb_mp_count_log_records` | pinned | scan fast path absent; borrowed |
| `flb_msgpack_raw_to_json_sds` | pinned | loop on flb_msgpack_to_json; owned sds result unchanged |
| `flb_msgpack_to_json` | pinned | msgpack2json directly; borrowed |
| `flb_msgpack_to_json_str` | pinned | loop on flb_msgpack_to_json; owned result unchanged |
| `flb_oauth2_destroy` | pinned | stub absent; native body destroys tls before upstream (order only); ctx released when non-NULL |
| `flb_output_set_property` | pinned | throttle.* and __EMSCRIPTEN__ properties absent (66910c10 also tls.crl_file); borrowed |
| `flb_output_upstream_set` | pinned | __EMSCRIPTEN__ browser_url absent |
| `flb_regex_do` | pinned | error return -1 and no log; borrowed |
| `flb_regex_match` | pinned | no log; borrowed |
| `flb_tls_create` | pinned | platform system-certificate flag only; owned result unchanged |
| `flb_tls_destroy` | pinned | crl_file field absent; tls freed |
| `flb_tls_session_create` | pinned | no blocking restore, sleep-retry handshake; tls/connection/co borrowed |
| `flb_upstream_create` | pinned | upstream_create(..., FLB_FALSE) inlined; same calloc, strdup of host, registration in config->upstreams; owned |
| `flb_upstream_create_url` | pinned | https TLS requirement check absent; same flb_upstream_create |
| `flb_upstream_destroy` | pinned | list_mutex destroy absent; u freed |

`046accf6` (system): 41 not in force before this card; 29 pinned, 12 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `flb_file_fopen_safe` | **omitted** | absent: no site in include/fluent-bit/flb_file.h or src/flb_file.c |
| `flb_file_open_safe` | **omitted** | absent (and src/flb_file_win32.c absent) |
| `flb_file_rename_safe` | **omitted** | absent |
| `flb_file_unlink_safe` | **omitted** | absent |
| `flb_http_retry_after_parse_headers` | **omitted** | absent (src/flb_http_retry_after.c, header absent) |
| `flb_mp_chunk_record_create` | **omitted** | custody differs: src/flb_mp.c:1322 always flb_calloc's a free-standing record (no chunk_cobj record pool), so the result is not borrowed from chunk_cobj as the contract states |
| `flb_oauth2_create` | **omitted** | different signature: first parameter struct flb_config *config (include/fluent-bit/flb_oauth2.h:96, src/flb_oauth2.c:1181), contract names struct flb_output_instance *ins |
| `flb_output_dispatch_destroy` | **omitted** | absent |
| `flb_output_throttle_now_ms` | **omitted** | absent (src/flb_output_throttle.c absent) |
| `flb_output_throttle_wakeup_schedule` | **omitted** | absent |
| `flb_task_route_get` | **omitted** | absent |
| `flb_task_route_unqueue` | **omitted** | absent |
| `flb_decompression_context_destroy` | pinned | snappy inner-context branch absent (src/flb_compression.c:125); context still freed when non-NULL (flb_free at end); release(context, nullable) unchanged |
| `flb_env_get` | pinned | static env_file_path() inlined as a file:// prefix skip on a local path; returned value still borrowed from env |
| `flb_http_client` | pinned | only the __EMSCRIPTEN__ guard around add_host_and_content_length absent |
| `flb_http_do` | pinned | only the __EMSCRIPTEN__ flb_wasm_http_execute branch absent |
| `flb_http_request_set_header` | pinned | older body: lowercase copy allocated and freed locally; name and value copied by flb_hash_table_add (value_length forced >0, so the copying arm); all arguments borrowed |
| `flb_http_response_commit` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_response_set_header` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_response_set_status` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_server_init_with_options` | pinned | max_decoded_body_size / http1_max_header_size defaults absent; borrowed |
| `flb_http_server_options_init` | pinned | two option defaults absent; borrowed |
| `flb_input_log_append` | pinned | input_log_append without exact_records; buf never freed (only a processor's distinct out_buf), same ring-buffer / processed_internal callees |
| `flb_log_event_decoder_next` | pinned | msgpack_unpack_next instead of zone reuse; context and event borrowed |
| `flb_log_event_encoder_group_end` | pinned | returns -1 instead of the commit code; borrowed |
| `flb_log_event_encoder_group_header_end` | pinned | same |
| `flb_log_event_encoder_init` | pinned | output_limit field absent, msgpack_sbuffer_write writer; borrowed |
| `flb_lua_tomsgpack` | pinned | stack index arithmetic only; borrowed |
| `flb_mp_chunk_cobj_destroy` | pinned | no record pool; records flb_free'd; chunk_cobj freed when non-NULL |
| `flb_mp_chunk_cobj_record_next` | pinned | records calloc'd and linked into chunk_cobj->records (src/flb_mp.c:1815) before out_record is set; derived from chunk_cobj |
| `flb_mp_count_log_records` | pinned | scan fast path absent; borrowed |
| `flb_oauth2_destroy` | pinned | the reviewed identity also held the no-op browser stub src/wasm/http_client.c:293, absent here; native body identical |
| `flb_output_set_property` | pinned | throttle.* and __EMSCRIPTEN__ properties absent (66910c10 also tls.crl_file); borrowed |
| `flb_output_upstream_set` | pinned | __EMSCRIPTEN__ browser_url absent |
| `flb_regex_do` | pinned | error return -1 and no log; borrowed |
| `flb_regex_match` | pinned | no log; borrowed |
| `flb_tls_create` | pinned | platform system-certificate flag only; owned result unchanged |
| `flb_tls_session_create` | pinned | no blocking restore, sleep-retry handshake; tls/connection/co borrowed |
| `flb_upstream_create` | pinned | upstream_create(..., FLB_FALSE) inlined; same calloc, strdup of host, registration in config->upstreams; owned |
| `flb_upstream_create_url` | pinned | https TLS requirement check absent; same flb_upstream_create |
| `flb_upstream_destroy` | pinned | list_mutex destroy absent; u freed |

`6d12f29c` (slice): 41 not in force before this card; 29 pinned, 12 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `flb_file_fopen_safe` | **omitted** | absent: no site in include/fluent-bit/flb_file.h or src/flb_file.c |
| `flb_file_open_safe` | **omitted** | absent (and src/flb_file_win32.c absent) |
| `flb_file_rename_safe` | **omitted** | absent |
| `flb_file_unlink_safe` | **omitted** | absent |
| `flb_http_retry_after_parse_headers` | **omitted** | absent (src/flb_http_retry_after.c, header absent) |
| `flb_mp_chunk_record_create` | **omitted** | custody differs: src/flb_mp.c:1322 always flb_calloc's a free-standing record (no chunk_cobj record pool), so the result is not borrowed from chunk_cobj as the contract states |
| `flb_oauth2_create` | **omitted** | different signature: first parameter struct flb_config *config (include/fluent-bit/flb_oauth2.h:96, src/flb_oauth2.c:1181), contract names struct flb_output_instance *ins |
| `flb_output_dispatch_destroy` | **omitted** | absent |
| `flb_output_throttle_now_ms` | **omitted** | absent (src/flb_output_throttle.c absent) |
| `flb_output_throttle_wakeup_schedule` | **omitted** | absent |
| `flb_task_route_get` | **omitted** | absent |
| `flb_task_route_unqueue` | **omitted** | absent |
| `flb_decompression_context_destroy` | pinned | snappy inner-context branch absent (src/flb_compression.c:125); context still freed when non-NULL (flb_free at end); release(context, nullable) unchanged |
| `flb_env_get` | pinned | static env_file_path() inlined as a file:// prefix skip on a local path; returned value still borrowed from env |
| `flb_http_client` | pinned | only the __EMSCRIPTEN__ guard around add_host_and_content_length absent |
| `flb_http_do` | pinned | only the __EMSCRIPTEN__ flb_wasm_http_execute branch absent |
| `flb_http_request_set_header` | pinned | older body: lowercase copy allocated and freed locally; name and value copied by flb_hash_table_add (value_length forced >0, so the copying arm); all arguments borrowed |
| `flb_http_response_commit` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_response_set_header` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_response_set_status` | pinned | only __EMSCRIPTEN__ arm absent |
| `flb_http_server_init_with_options` | pinned | max_decoded_body_size / http1_max_header_size defaults absent; borrowed |
| `flb_http_server_options_init` | pinned | two option defaults absent; borrowed |
| `flb_input_log_append` | pinned | input_log_append without exact_records; buf never freed (only a processor's distinct out_buf), same ring-buffer / processed_internal callees |
| `flb_log_event_decoder_next` | pinned | msgpack_unpack_next instead of zone reuse; context and event borrowed |
| `flb_log_event_encoder_group_end` | pinned | returns -1 instead of the commit code; borrowed |
| `flb_log_event_encoder_group_header_end` | pinned | same |
| `flb_log_event_encoder_init` | pinned | output_limit field absent, msgpack_sbuffer_write writer; borrowed |
| `flb_lua_tomsgpack` | pinned | stack index arithmetic only; borrowed |
| `flb_mp_chunk_cobj_destroy` | pinned | no record pool; records flb_free'd; chunk_cobj freed when non-NULL |
| `flb_mp_chunk_cobj_record_next` | pinned | records calloc'd and linked into chunk_cobj->records (src/flb_mp.c:1815) before out_record is set; derived from chunk_cobj |
| `flb_mp_count_log_records` | pinned | scan fast path absent; borrowed |
| `flb_oauth2_destroy` | pinned | the reviewed identity also held the no-op browser stub src/wasm/http_client.c:293, absent here; native body identical |
| `flb_output_set_property` | pinned | throttle.* and __EMSCRIPTEN__ properties absent (66910c10 also tls.crl_file); borrowed |
| `flb_output_upstream_set` | pinned | __EMSCRIPTEN__ browser_url absent |
| `flb_regex_do` | pinned | error return -1 and no log; borrowed |
| `flb_regex_match` | pinned | no log; borrowed |
| `flb_tls_create` | pinned | platform system-certificate flag only; owned result unchanged |
| `flb_tls_session_create` | pinned | no blocking restore, sleep-retry handshake; tls/connection/co borrowed |
| `flb_upstream_create` | pinned | upstream_create(..., FLB_FALSE) inlined; same calloc, strdup of host, registration in config->upstreams; owned |
| `flb_upstream_create_url` | pinned | https TLS requirement check absent; same flb_upstream_create |
| `flb_upstream_destroy` | pinned | list_mutex destroy absent; u freed |

### `qcore-provider-ctraces`

`66910c10` (corpus, twelve-home): 9 not in force before this card; 6 pinned, 3 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `ctr_attributes_destroy` | **omitted** | nullability differs: lib/ctraces/src/ctr_attributes.c:41 dereferences attr without a NULL check; contract releases attr nullable |
| `ctr_id_destroy` | **omitted** | nullability differs: lib/ctraces/src/ctr_id.c:51 dereferences cid without a NULL check |
| `ctr_span_destroy` | **omitted** | nullability differs: lib/ctraces/src/ctr_span.c:350 dereferences span without a NULL check |
| `ctr_decode_msgpack_create` | pinned | argument checks and *out_context = NULL absent; out written only on success after the same tail; borrowed |
| `ctr_id_create` | pinned | buf==NULL check absent; owned result unchanged |
| `ctr_link_create` | pinned | span==NULL check absent; result linked into span, borrowed from span |
| `ctr_mpack_consume_int32_tag` | pinned | range check absent; borrowed |
| `ctr_mpack_consume_uint32_tag` | pinned | range check absent; borrowed |
| `ctr_span_event_add_ts` | pinned | attr NULL check absent; result borrowed from span |

`046accf6` (system): nothing was out of force.

`6d12f29c` (slice): nothing was out of force.

### `qcore-provider-cmetrics`

`66910c10` (corpus, twelve-home): 3 not in force before this card; 3 pinned, 0 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `cmt_cat` | pinned | static-label conflict staging absent; append_context(dst, src); borrowed |
| `cmt_decode_msgpack_create` | pinned | OTLP histogram/metadata restore and semantic-rejection offset handling absent; out written only on success, cmt destroyed otherwise (lib/cmetrics/src/cmt_decode_msgpack.c:2160 at 046accf6) |
| `cmt_decode_msgpack_destroy` | pinned | library declaration and definition textually equal to 1a9b0d532; the identity differed only by a site the scanner records in tests/runtime/in_prometheus_textfile.c at 1a9b0d532 (a call statement, line 69, read as a top-level declaration), a test file that differs at these revisions; release(cmt, nullable) unchanged |

`046accf6` (system): 2 not in force before this card; 2 pinned, 0 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `cmt_decode_msgpack_create` | pinned | OTLP histogram/metadata restore and semantic-rejection offset handling absent; out written only on success, cmt destroyed otherwise (lib/cmetrics/src/cmt_decode_msgpack.c:2160 at 046accf6) |
| `cmt_decode_msgpack_destroy` | pinned | library declaration and definition textually equal to 1a9b0d532; the identity differed only by a site the scanner records in tests/runtime/in_prometheus_textfile.c at 1a9b0d532 (a call statement, line 69, read as a top-level declaration), a test file that differs at these revisions; release(cmt, nullable) unchanged |

`6d12f29c` (slice): 2 not in force before this card; 2 pinned, 0 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `cmt_decode_msgpack_create` | pinned | OTLP histogram/metadata restore and semantic-rejection offset handling absent; out written only on success, cmt destroyed otherwise (lib/cmetrics/src/cmt_decode_msgpack.c:2160 at 046accf6) |
| `cmt_decode_msgpack_destroy` | pinned | library declaration and definition textually equal to 1a9b0d532; the identity differed only by a site the scanner records in tests/runtime/in_prometheus_textfile.c at 1a9b0d532 (a call statement, line 69, read as a top-level declaration), a test file that differs at these revisions; release(cmt, nullable) unchanged |

### `qcore-provider-chunkio`

`66910c10` (corpus, twelve-home): 3 not in force before this card; 3 pinned, 0 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `cio_file_resize` | pinned | PTRDIFF_MAX check and rollback absent; borrowed |
| `cio_file_sync` | pinned | CRC shadow-header write replaced by finalize_checksum, size-equality guard absent; still logs through cio_log_error; borrowed |
| `cio_meta_write` | pinned | equal-metadata early return absent; buf copied; borrowed |

`046accf6` (system): 3 not in force before this card; 3 pinned, 0 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `cio_file_resize` | pinned | PTRDIFF_MAX check and rollback absent; borrowed |
| `cio_file_sync` | pinned | CRC shadow-header write replaced by finalize_checksum, size-equality guard absent; still logs through cio_log_error; borrowed |
| `cio_meta_write` | pinned | equal-metadata early return absent; buf copied; borrowed |

`6d12f29c` (slice): 3 not in force before this card; 3 pinned, 0 omitted.

| Function | Decision | Difference from the reviewed `1a9b0d532` body |
|---|---|---|
| `cio_file_resize` | pinned | PTRDIFF_MAX check and rollback absent; borrowed |
| `cio_file_sync` | pinned | CRC shadow-header write replaced by finalize_checksum, size-equality guard absent; still logs through cio_log_error; borrowed |
| `cio_meta_write` | pinned | equal-metadata early return absent; buf copied; borrowed |


## Lock-diff check

`private/lockdiff.py` (worktree) compares each lock with its `HEAD` version
semantically: every entry survives with the same module and `contract_sha256`,
every old identity survives with all its old reviewed revisions, and the only
other change is a later `pinned_at`. Result: fluent-bit 368 -> 368 entries, 38
additions, 35 stamps refreshed; ctraces 6 and 6; cmetrics 3 and 3; chunkio 3 and
3; 0 violations. The textual `git diff` shows a few removed `body_sha256` /
`revision` lines; they are alignment artefacts of identities inserted before
existing ones (the semantic check finds every old identity intact). The stamp
refresh is `pin`'s design (a re-pin must carry a later stamp,
`crates/qcore-audit/src/contract_pin.rs` `Stamper::replacing`); supersession
reads stamps only where more than one module declares a function, and none of
the 47 re-pinned functions has a second resource declaration
(`private/dupdecl.py`).

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md), committed (`b0f6d67a6`) before the
pin commits. Eight system rows call a contract newly in force at `046accf6`
(`flb_mp_count_log_records`, `cio_meta_write`, `flb_output_upstream_set`,
`flb_tls_create`) and may leave Pending; no system unit names any other pinned
function or any omission. Not measured by this card (the brief: the integrator
measures the batch). No moved row is claimed.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/contracts.lock` (the five
missing-contract cards #37-#41 add entries; this card adds identities to
existing entries: resolve by keeping both sides' changes per entry, or by
re-running this card's pins with `--function` on the merged tree, then
`contracts.py sync`), `providers/qcore-provider-{ctraces,cmetrics,chunkio}/contracts.lock`,
`docs/reports/INDEX.md` (regenerate). No `.qv`, no inventory, no `src/lib.rs`.

## Follow-ups

- `flb_mp_chunk_record_create` at `1a9b0d532` itself: its fallback path (pool
  disabled or exhausted) returns an individually calloc'd record while the
  contract says `resource_return_borrowed_from(chunk_cobj, nullable)`; whether
  every caller links that record into `chunk_cobj->records` decides whether the
  claim holds. Recheck the `1a9b0d532` review; not changed here.
- `c_identity` records, for `cmt_decode_msgpack_destroy` at `1a9b0d532`, a
  `declaration` site in `tests/runtime/in_prometheus_textfile.c` that is a call
  statement inside a function body (line 69). It errs in the fail-closed
  direction (a false mismatch), but a test-file edit voids a library pin; worth
  a scanner card.
- `flb_oauth2_destroy` at `66910c10` destroys `ctx->tls` before `ctx->u`
  (the reverse of `1a9b0d532`, whose comment says connections must release TLS
  sessions first): not a custody change of `ctx`, but a possible use after
  release inside; outside this card.
- The omitted contracts stay withheld at those revisions; a revision-specific
  contract (for example `flb_oauth2_create` with a `config` first parameter, or
  the ctraces destroys as `nonnull` releases) would need new contract text.

## Gate

Every command with the `private/toolchain/env.sh` environment; builds and
gates under `scripts/gate_slot.py`; logs in the worktree's `private/`
(`private/gate/`, `private/pins/`, `private/pincheck-{before,after}/`).

| Step | Exit | Counts |
|---|---|---|
| `cargo build --release -p qcore-audit --bin quirin-audit` (build slot) | 0 | |
| `quirin-audit pin --check` (resource, `--bounds`, `--outer`), 11 crates x 3 revisions, before and after | 0/1 as designed (1 = an entry not recorded at that revision); onigmo 2 (not on the load path) | table above |
| `quirin-audit pin --function ...` (10 runs, 4 crates) | 0 each | 29 + 29 + 35 fluent-bit, 6 ctraces, 2 + 2 + 3 cmetrics, 3 + 3 + 3 chunkio |
| `providers/contracts.py sync`, then `check` | 0, 0 | no file beyond the four locks changed |
| `quirin-audit views --check` | 0 | 54 multi-module functions, 58 relations |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | |
| `build_docs_index.py`, `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | index regenerated; the two generators wrote nothing |
| `scripts/gate_scope.py --base ddc6364e3` (scoped) | stopped | scoped gate run through fmt/clippy (fmt 0; clippy 0; clippy for qcore-c-gateway, qcore-contract, qcore-verification lib and tests 0); rust-suite and later steps not run, stopped at the integrator's request because the host queue was saturated; covered by the r128 full landing gate |

No Rust code, no `.qv` text, no test fixture and no Lean changed, so no
Windows-target Clippy and no LLP64 scan.


