# MISSING-CONTRACTS-27-DOWNSTREAM-TLS-SESSION

> **Integration (r126, USER DECISION 2026-12-04, "Withdraw it"):** the
> integrator withdrew `flb_downstream_create`'s declaration before landing.
> Its owned result has no declared release (`flb_downstream_destroy` is a
> fail-closed omission below), every audited caller stores it into a field
> of a parameter, and the full-route comparison that would show whether
> that reads as an escape or a leak was not run. The module lands with
> `flb_tls_session_create` and `flb_tls_set_alpn` only. The rest of this
> report is the card's record as handed back.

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
effects on other caller identities are unproven. The fluent-bit-system
measurement over the `1a9b0d532` inputs was blocked: base and tip alike
stalled after the member-facts pre-pass and were stopped at the 2 h stall
timeout. The card claims no moved row and no Unknown -> Safe.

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

**Blocked by a route stall, not by this change.** The fluent-bit-system
route ([scripts/system.sh](scripts/system.sh), driven by
[scripts/side.sh](scripts/side.sh)) ran base `53a2ad246` and tip `53acd1a67`,
each from its own `git archive` tree and release `quirin-audit` (build exit 0
on both; binary SHA-256 prefixes `76dc4b31…` and `51aefc0c…`), in `audit`
slots over the prepared `1a9b0d532` inputs. On both sides the run finished
the member-facts pre-pass over 1,421 units (208.7 s base, 231.7 s tip), then
wrote nothing and did no I/O for two hours while spending about one core,
with the tree's resident set above the 7 GiB admission budget (base peak
7,870,972 KiB). `gate_slot` stopped each at its 2 h stall timeout (exit 124,
child exit 143). The base, which carries none of this card's contracts,
stalled identically, so the stall belongs to the route on these inputs.
MISSING-CONTRACTS-28 saw the same. A fallback pair over the `046accf6`
preparation was queued and then stopped unrun at the integrator's
instruction, which also stopped further system-route measurement.

So this card claims no moved row and no Unknown -> Safe. The
[prediction](PREDICTION.md) (no system-route move, since none of the route's
eight files calls a declared function) is unmeasured. Pinned routes
(`quirin-audit measure --declared`) cannot run on this host, and opt-in
current is measured once for the batch by the integrator. Raw logs and
receipts are in the worktree's `private/mc27/`.

## Gate

All through `private/toolchain/env.sh`, heavy steps through `gate_slot`.

- Expected-value tests (`cargo test -p qcore-compiler --test
  qcore_contract_corpus --test contract_view_census --test contract_loader -p
  qcore-c-gateway --test neighbours --test prod_contracts -p qcore-audit
  --test provider_selection --test source_contract_config`): exit 0, 82
  passed, 0 failed (6 + 2 + 11 + 20 + 14 + 17 + 12). No pinned expectation
  moved: the counts come from the regenerated locks.
- Provider workspace tests (`cargo test --manifest-path providers/Cargo.toml
  --workspace --locked --offline`): exit 0, 190 passed in 54 binaries.
- Scoped card gate (`scripts/gate_scope.py --base 53a2ad246`, at
  `20190da73`): exit 1. Submodules, fmt, the six Clippy steps, the rust suite
  (278 units, 3,527 passed, 0 failed, 10 ignored), both reevaluation probes,
  provider package build and verify, provider tests (190 passed), provider
  fmt and provider Clippy all exited 0. The Python suite failed 1 of 861:
  `test_report_hygiene` found `docs/reports/INDEX.md` stale because the new
  report directory was not indexed. That is this card's own omission;
  `scripts/build_docs_index.py` regenerated `INDEX.md` and `README.md` in
  the records commit, and the test then passed on its own (exit 0). The
  whole gate was not rerun.
- Windows-target Clippy (`cargo clippy --workspace --all-targets --target
  x86_64-pc-windows-msvc --keep-going -- -D warnings`, `CARGO_TARGET_DIR` in
  the worktree's `private/win-target`): exit 0, no warning.
- `scripts/check_report_hygiene.py`: exit 0. `apply_amendments.py --check
  --profiles-base 53a2ad246`: exit 0. `gen_rule_docs.py` and
  `gen_lean_roots.py` changed nothing (no rule or Lean change).
- The LLP64 fixture scan has nothing to read, since no test file changed (the
  scan exits 2 on no paths). No gateway test was touched, so the Windows
  simulation does not apply.
- Gate logs are in the worktree's `private/gate/`; the card's other logs
  and receipts are in `private/mc27/`.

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
