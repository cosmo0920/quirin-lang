# MISSING-CONTRACTS-27-DOWNSTREAM-TLS-SESSION

Queue row #27 of the [missing-contract queue](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md)
(Downstream & TLS Session Lifecycle). Base `53a2ad246`. New module
`providers/quirin-provider-fluent-bit/contracts/fluent_bit/downstream_tls_session.qv`,
read and pinned at Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e`.

## Increment

**MISSING-CONTRACTS-27-DOWNSTREAM-TLS-SESSION** (Fluent Bit missing-contract
queue row #27; contracts only, no rule or analyser change; [report](../../reports/missing-contracts-27-downstream-tls-session/README.md)).
`fluent_bit/downstream_tls_session.qv` declares three of the row's nine
candidates in `resource_contract_v1`, each read at Fluent Bit `1a9b0d532` and
pinned there with 0 flexible: `flb_downstream_create` (owned nullable result,
every argument borrowed), `flb_tls_session_create` and `flb_tls_set_alpn`
(every argument borrowed, no result custody). Six stay undeclared,
fail-closed, with their reasons in the module header:
`flb_downstream_destroy` frees by the `dynamically_allocated` flag,
`flb_tls_session_destroy` frees only when the session holds a backend pointer
and the backend destroy succeeds, `flb_downstream_conn_get` returns the same
stream-retained connection on datagram transports, and
`flb_downstream_conn_release`, `flb_downstream_conn_event_resume` and
`flb_downstream_conn_event_call_parent` run plugin-registered callbacks whose
effects on other caller identities are unproven. MEASURED_SENTENCE

## Candidates at 1a9b0d532

The queue's figures are from `046accf6`. Re-measured at `1a9b0d532` with
[scripts/call_sites.py](scripts/call_sites.py) (regex call lines over `src/`
and `plugins/`, comment lines included; [artifacts/call-sites.txt](artifacts/call-sites.txt)).
All nine are out-of-line functions (no macro, no static inline), so none was
dropped.

| Function | Calls / files | Outcome |
|---|---:|---|
| `flb_downstream_create` | 9 / 7 | declared |
| `flb_downstream_destroy` | 9 / 8 | omitted: flag-conditional release |
| `flb_downstream_conn_release` | 9 / 8 | omitted: plugin callbacks |
| `flb_downstream_conn_event_resume` | 7 / 4 | omitted: plugin callbacks |
| `flb_downstream_conn_get` | 6 / 4 | omitted: transport-dependent result |
| `flb_downstream_conn_event_call_parent` | 6 / 5 | omitted: plugin callbacks |
| `flb_tls_session_create` | 6 / 3 | declared |
| `flb_tls_session_destroy` | 6 / 4 | omitted: state-conditional release |
| `flb_tls_set_alpn` | 6 / 2 | declared |

## Declarations

Line citations are to `1a9b0d532`.

- `flb_downstream_create(transport: i32, flags: i32, host: ptr<const, u8>,
  port: u16, tls, config, net_setup: ptr<mut, u8>) -> ptr<mut, u8>`: every
  argument `resource_borrowed`, `resource_return_owned(nullable)`. The body
  (`src/flb_downstream.c:329-362`) allocates with `flb_calloc` and sets
  `base.dynamically_allocated`; `flb_downstream_setup` (`:247-326`) copies
  `host` with `flb_strdup`, keeps `tls`, `config` and `net_setup` as
  non-owning references (`flb_stream_setup`, `flb_stream.h:58-80`;
  `flb_downstream_destroy` frees none of them), and links the stream into
  `config->downstreams`, which only the connection sweeps walk
  (`flb_engine.c:235`, `:1870`), never freeing a stream. A failed setup
  destroys the stream and returns `NULL`. `flb_downstream_setup` has no other
  caller in the tree. Retained non-owning arguments are `resource_borrowed`
  as in `flb_upstream_create` (`http_upstream_tls_ht.qv`).
- `flb_tls_session_create(tls, connection, co: ptr<mut, u8>) -> i32`: every
  argument borrowed, `resource_return_none()`. The session it allocates
  (`src/tls/flb_tls.c:1114`) is stored in `connection->tls_session` on
  success (`:1320`) and destroyed or freed on every failure exit
  (`:1143-1153`, `:1167-1177`, `:1316-1317`). Chaining over a proxy session
  frees that session's wrapper (`:1186`), a child of `connection` no caller
  holds. The handshake may yield `co` (`:1276`), as the borrowed
  `flb_io_net_read` does.
- `flb_tls_set_alpn(tls: ptr<mut, u8>, alpn: ptr<const, u8>) -> i32`: both
  borrowed, `resource_return_none()`. It sets the backend ALPN and stores a
  `flb_strdup` copy of `alpn` (`tls_store_string`, `:356-378`).

## Fail-closed omissions

- `flb_downstream_destroy` (`src/flb_downstream.c:611-672`): frees `stream`
  only under `stream->base.dynamically_allocated` (`:668-670`), the ownership
  by a flag the common rules leave undeclared (as row #2 left the log-event
  encoder destroy). Every downstream in this tree comes from
  `flb_downstream_create`, which sets the flag, but that is a whole-tree
  invariant the vocabulary cannot state per call. Its drain also runs each
  connection's `drop_notification_callback` (`:374-376`).
- `flb_tls_session_destroy` (`src/tls/flb_tls.c:1339-1356`): frees `session`
  only when `session->ptr` is non-NULL and the backend destroy does not return
  -1 (`:1345-1353`); returns 0 without freeing when `ptr` is NULL, so not even
  a return-conditional release states it.
- `flb_downstream_conn_get` (`src/flb_downstream.c:501-595`): on UDP and
  Unix-datagram streams returns `stream->dgram_connection`, the same pointer
  on every call (`:523-527`); otherwise a fresh connection linked into
  `stream->busy_queue`. Neither `resource_return_owned` (a second identity for
  one object) nor `resource_return_borrowed_from` (the caller releases it with
  `flb_downstream_conn_release`) holds on every transport.
- `flb_downstream_conn_release` (`:674-709`): both arms end the caller's hold
  (`event_release_pending`, honoured by the event coroutine at `:62-65`,
  `:85-88`, `:169-176`; or `prepare_destroy_conn`), which
  `resource_consumed(connection, nonnull)` would state. But the immediate arm
  runs the plugin-registered `drop_notification_callback`
  (`plugins/in_forward/fw_conn.c:309-328` frees the plugin's wrapper there,
  the very object `fw_conn_del` holds when it calls the release) and the
  thread-safe arm resumes the event coroutine (`:704-706`), so a contract
  naming only `connection` would hide effects on other caller identities.
- `flb_downstream_conn_event_resume` (`:994-1032`): resumes the event
  coroutine and runs its parent callback, which may request the connection's
  release (`:1017-1023`); unproven callback effects.
- `flb_downstream_conn_event_call_parent` (`:967-992`): calls
  `callback(callback_data)` directly or yields to the parent that runs it;
  unproven callback effects (as row #10 left `flb_sqldb_query`).

## Pin and sync

All through `private/toolchain/env.sh`; builds and syncs through
`scripts/gate_slot.py`.

- `providers/contracts.py sync` before pinning: exit 1, as it must be (the
  three new declarations are not in `contracts.lock`); it wrote the load path.
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit` (debug build of this tree): exit 0,
  `305 pinned, 0 flexible; recorded at git 1a9b0d532ff3…`, adding
  `flb_downstream_create`, `flb_tls_session_create`, `flb_tls_set_alpn`.
- `providers/contracts.py sync`: exit 0. `check`: exit 0 (fluent-bit lock
  lists every declaration, 305 pinned, 0 flexible).
- The inventory lock records the three declarations with 9, 5 and 4 clauses,
  all in the `functions` resource table; the module joins the crate's
  `modules` and `resource_view` lists in `providers/contract-load-path.json`.
  No absolute host path is in any committed file.

## Measurement

MEASUREMENT_SECTION

## Gate

GATE_SECTION

## Files likely to conflict

Five cards change the same crate. `providers/quirin-provider-fluent-bit/contracts.lock`,
`contract-inventory.lock`, `providers/contract-load-path.json`, the crate's
`src/lib.rs` index (one sorted entry after `cf_env_kv_parser.qv`) and
`cycle19-resource-contracts.json` (one sorted line after `cf_env_kv_parser.qv`)
are generated or single sorted insertions: resolve by re-running `pin` and
`providers/contracts.py sync`. The queue row #27 is this card's only edit
there. No gateway hook point is touched.

## Follow-ups

Row #27 had no matrix follow-up. Two genuinely new ones are registered in
[integration-amendments.json](integration-amendments.json):
`DOWNSTREAM-CONN-CALLBACK-EFFECTS` (the three callback-running functions) and
`DOWNSTREAM-TLS-CONDITIONAL-MODES` (destroy by flag, TLS session destroy by
state, connection get by transport).
