# MISSING-CONTRACTS-57-DOWNSTREAM-CONN-NET-ACCEPT

USER DECISION 2026-12-04, restated 2026-12-08 (work the queue five rows at a
time; batch r133, rows #57-#61; no card runs the full gate). Queue row
**#57** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Card R133-57. Base `035b4637c`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. The card changes one provider
contract module only: no analyser code, no rule and no Lean.

## Increment

**MISSING-CONTRACTS-57-DOWNSTREAM-CONN-NET-ACCEPT** (R133-57; USER DECISION 2026-12-04; queue row #57; [report](../../reports/missing-contracts-57-downstream-conn-net-accept/README.md)). The new provider module `quirin-provider-fluent-bit:fluent_bit/downstream_conn_net_accept.qv` declares five of the ten row-57 candidates in resource contract v1, each against its body at `1a9b0d532` (all defined directly in `src/`). `flb_net_accept` borrows `server_fd` and returns the `accept4` result, a fresh descriptor or `-1` (`resource_return_owned(sentinel)` of kind `descriptor`, released by `close`; the libc `accept4` and landed `flb_net_udp_connect` reading). `flb_downstream_pause` and `flb_downstream_resume` (NULL-tolerant writes of `stream->paused`) and `flb_connection_unset_connection_timeout` (two scalar writes) borrow their argument. `flb_downstream_conn_pending_destroy` borrows `stream`: it frees only connections already on `stream->destroy_queue`, stream-held children no caller holds, and runs no plugin callback or coroutine resume. Five are omitted fail-closed: `flb_downstream_worker_runtime_foreach` (worker threads run the caller's callback), `flb_downstream_worker_runtime_start` (stores `parent` and three callbacks run on the threads it starts; its release is landed under `resource_review_pending`), `flb_downstream_conn_event_accept` (stores callbacks in a fresh connection and resumes the coroutine that runs them), `flb_net_dns_ctx_set` (thread-local global store) and `flb_connection_destroy` (release keyed on the `dynamically_allocated` member flag). Call sites re-measured at `1a9b0d532` equal the queue's (48 calls / 15 files); none is a macro or static inline. Pinned with 0 flexible (460 pinned, 455 before, insertions only); all five are in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity. The prediction is `route system` / `none`: the only system-unit reference is `src/flb_engine.c`'s call of the omitted `flb_net_dns_ctx_set`.

## Declarations

Module `quirin-provider-fluent-bit:fluent_bit/downstream_conn_net_accept.qv`.
All ten row-57 candidates are defined directly in `src/` (`flb_network.c`,
`flb_downstream.c`, `flb_downstream_worker.c`, `flb_connection.c`), so the
module sits at `contracts/fluent_bit/` (one module per source directory;
existing modules are not moved or extended). The module header cites every
fact by file and line.

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_net_accept` | `src/flb_network.c:2027-2058` | `server_fd` borrowed | `resource_return_owned(sentinel)`, kind `descriptor`, released by `close` |
| `flb_downstream_pause` | `src/flb_downstream.c:597-602` | `stream` borrowed | none (`void`) |
| `flb_downstream_resume` | `src/flb_downstream.c:604-609` | `stream` borrowed | none (`void`) |
| `flb_downstream_conn_pending_destroy` | `src/flb_downstream.c:1189-1205` | `stream` borrowed | none (`int`, always 0) |
| `flb_connection_unset_connection_timeout` | `src/flb_connection.c:252-258` | `connection` borrowed | none (`void`) |

The points that decided the modes:

- **`flb_net_accept`** is one `accept4(server_fd, &local, &len,
  SOCK_NONBLOCK | SOCK_CLOEXEC)`; the prepared compile database defines
  `FLB_HAVE_ACCEPT4` for `src/flb_network.c` (probe). The `accept` fallback
  only adds `flb_net_socket_nonblocking`. The result is the libc result
  itself, a fresh descriptor or `-1`, so it carries the libc `accept4`
  reading (`libc/socket.qv`) and the landed `flb_net_udp_connect` shape.
  Its callers store the descriptor into a structure field
  (`connection->fd`, `src/flb_io.c:81`) or close it at once
  (`src/flb_downstream.c:514-517`, `:784-788`): unlike the withdrawn
  `flb_downstream_create` (r126), the owned result has a declared release.
- **`flb_downstream_conn_pending_destroy`** frees only connections already
  on `stream->destroy_queue`, which only `prepare_destroy_conn` fills
  (`:402`, the sole writer), after the plugin's drop notification ran and
  the caller's hold ended. The objects it frees (event coroutine, TLS
  session through the built-in OpenSSL backend table, the connection) are
  children of `stream` that no caller holds; it runs no plugin callback and
  resumes no coroutine, and never frees, stores or unlinks `stream`. This is
  the borrowed reading of the landed `flb_tls_session_create` (frees a
  callee-held wrapper) and `flb_kv_release` (frees `list`'s entries).
- **The other three** write scalars only (`stream->paused`,
  `connection->ts_connect_start`/`ts_connect_timeout`), as the landed
  `flb_connection_reset_io_timeout`.

## Omissions

- **`flb_downstream_worker_runtime_foreach`** (6 calls / 3 files): stores
  `callback` and `data` in each worker and waits while the worker thread
  runs `callback(worker, worker->context, data)`
  (`src/flb_downstream_worker.c:577-578`, `:194-196`). The call sites'
  callbacks (`in_forward`, `in_tcp`, `flb_http_server.c`) pause or resume
  per-worker downstreams; uncontracted, so unproven callback effects (the
  brief's "read first").
- **`flb_downstream_worker_runtime_start`** (4/4): stores `options->parent`
  and the `cb_init`, `cb_exit` and `cb_maintenance` callbacks in the runtime
  (`:406-410`) and starts threads that run them (`:263`, `:306`, `:316`);
  `*out_runtime` is owned on 0 and NULL otherwise, but its only release,
  `flb_downstream_worker_runtime_stop`, is landed under
  `resource_review_pending` (`lib_engine_thread.qv`).
- **`flb_downstream_conn_event_accept`** (5/5): through the static
  `downstream_conn_event_start` (`src/flb_downstream.c:753-864`) creates a
  connection linked into `stream->busy_queue`, stores `accept_callback`,
  `accept_callback_data` and `event_callback` in it (`:842-844`) and
  resumes its coroutine (`:855`), which runs them; the omission of the
  landed row-27 `flb_downstream_conn_event_resume`.
- **`flb_net_dns_ctx_set`** (5/4): `FLB_TLS_SET(flb_net_dns_ctx, dns_ctx)`
  (`src/flb_network.c:117-120`), a thread-local global store of a caller
  pointer (the row-11 `flb_sched_ctx_get` omission class).
- **`flb_connection_destroy`** (5/3): frees `connection` only when
  `connection->dynamically_allocated` is set (`src/flb_connection.c:81-88`),
  which only `flb_connection_create` sets (`:74`); a release keyed on a
  member flag (the row-27 `flb_downstream_destroy` omission class).

No omission needs a capability that a row card could add; the two
callback-registration shapes are the existing follow-ups for
callee-stored callbacks (rows #27, #51), so no new vocabulary follow-up is
named.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt) (calls/files in Fluent
Bit `src/` and `plugins/`, definition and comment lines dropped). Every
figure equals the queue row's: `flb_downstream_worker_runtime_foreach` 6/3,
`flb_downstream_conn_event_accept` 5/5,
`flb_downstream_conn_pending_destroy` 5/5, `flb_net_accept` 5/4,
`flb_net_dns_ctx_set` 5/4, `flb_connection_destroy` 5/3,
`flb_connection_unset_connection_timeout` 5/3,
`flb_downstream_worker_runtime_start` 4/4, `flb_downstream_pause` 4/3,
`flb_downstream_resume` 4/3 (48 calls / 15 files). Each candidate has one
definition in `src/` and a prototype in `include/fluent-bit/`
(`flb_downstream_conn_pending_destroy` has two prototypes, in
`flb_downstream.h` and `flb_downstream_conn.h`); none is a macro or static
inline, and none was already declared under `providers/`.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`c516ed7da`) after the probe (`9db6ec54c`) and before the
semantic commit. [scripts/system_refs.sh](scripts/system_refs.sh) writes
[run/probe-system-refs.txt](run/probe-system-refs.txt): the only
fluent-bit-system reference is `src/flb_engine.c:1276`, a call of the
omitted `flb_net_dns_ctx_set`. The lifecycle-census units call none.

**Not measured by this card.** Per the batch brief, this card does not run
the fluent-bit-system route, opt-in current or the full-route audits; the
integrator measures the batch once. No moved row and no Unknown -> Safe
move is claimed.

## Pin and provider checks

- First `providers/contracts.py sync` (before the pin): exit 1 with the
  "run `quirin-audit pin`" request, as designed; it wrote the new module
  into `contract-load-path.json` and `contract-inventory.lock`. A `pin`
  attempt before that sync refused with `QI014` (exit 2: module not yet in
  the inventory), as R132-52 recorded.
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 460 pinned, 0 flexible (455 before),
  the five new entries added; the `contracts.lock` diff is insertions only.
- Second `contracts.py sync`: exit 0. `contracts.py check`: see Gate.
- Live routes' revisions (USER DECISION 2026-12-05).
  [scripts/live_check.sh](scripts/live_check.sh) runs `quirin-audit pin
  --source-root <tree> --check --crate quirin-provider-fluent-bit` (read
  only). All five declarations are in force at each revision through the
  `1a9b0d532` identity, so no `--function` pin and no revision-specific
  omission was needed:

  | Revision | Route | This card's 5 declarations | Crate-wide line |
  |---|---|---|---|
  | `66910c10` | corpus / twelve-home | 5 through the `1a9b0d532` identity, 0 not in force | 121 recorded, 313 via another revision, 26 not in force, 0 stale |
  | `046accf6` | system | 5 through the `1a9b0d532` identity, 0 not in force | 180 recorded, 255 via another, 25 not in force, 0 stale |
  | `6d12f29c` | slice | 5 through the `1a9b0d532` identity, 0 not in force | 36 recorded, 399 via another, 25 not in force, 0 stale |

  Each check exits 1 with only "not recorded" lines for this card; the
  not-in-force entries belong to earlier cards. A first run of the script,
  while the second sync was still rewriting `contract-load-path.json`,
  refused (exit 2, "declares no resource view to pin"); it was rerun after
  the sync and those logs replaced. Logs:
  `private/mc57/check-{66910c10,046accf6,6d12f29c}.log`.
- The module was registered by hand in the module commit:
  `providers/quirin-provider-fluent-bit/src/lib.rs` (`CONTRACTS`, sorted,
  before `downstream_tls_session.qv`) and `cycle19-resource-contracts.json`
  (end of the fluent-bit group).
- No host path was written under `providers/`. No `#view_of` was added, so
  `quirin-audit views --check` does not apply.

## Files likely to conflict

R133-61 also adds a module to `quirin-provider-fluent-bit`:

- `providers/quirin-provider-fluent-bit/contracts.lock` and
  `contract-inventory.lock`: resolve by re-running pin and sync, or by the
  union of `pinned` entries.
- `providers/quirin-provider-fluent-bit/src/lib.rs` (`CONTRACTS`, before
  `downstream_tls_session.qv`) and `cycle19-resource-contracts.json` (end of
  the fluent-bit group, after `compress_parser_strptime.qv`): keep every
  card's line.
- `providers/contract-load-path.json`, if sync rewrites it.
- `docs/reports/INDEX.md`: regenerate.
- The row #57 line of `missing-contracts-queue.md` (this card's own row
  only).

## Follow-ups

- None new. The omitted callback registrations
  (`flb_downstream_worker_runtime_foreach`,
  `flb_downstream_worker_runtime_start`, `flb_downstream_conn_event_accept`)
  join the callee-stored-callback shape already recorded by rows #27 and
  #51; `flb_connection_destroy` joins the member-flag release of row #27's
  `flb_downstream_destroy`; `flb_downstream_worker_runtime_start` also waits
  on the review of the landed `flb_downstream_worker_runtime_stop`.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are under the worktree's `private/mc57/` and
`private/gate/`. The scoped gate started on module commit `9d00a0b11` (the
records commit `7ce6c2c58` landed while it ran; it changes only
documentation).

**Scoped gate stopped by user decision** (USER DECISION 2026-12-09: "don't
run the full gate on each of the implementation cards. If you want to run
the test cases on each cards, you just need to run provider and
quirin-audit related tests and sync the custody task. After merging the r133
tip branch, you're finally able to run the full gate."). It was stopped
during the provider workspace tests; the steps that had finished are listed
as measured, and the gate has no overall exit.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 035b4637c` (scoped; never `--full`/`--landing`) | stopped | see the finished steps below |
| &nbsp;&nbsp;fmt; root Clippy and the four scoped Clippy runs | 0 | |
| &nbsp;&nbsp;rust-suite | 0 | 280 units, 3,561 passed, 0 failed, 10 ignored (run 808 s) |
| &nbsp;&nbsp;`reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |
| &nbsp;&nbsp;Python (`unittest discover -s scripts/tests`) | 0 | 861 tests OK |
| &nbsp;&nbsp;provider packages build / verify | 0 / 0 | 5 packages verified |
| &nbsp;&nbsp;provider workspace tests | 143 (stopped) | 40 passed, 0 failed before the stop; not complete |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed, 0 failed (on `9d00a0b11`; a run before the module was committed failed `index_is_exactly_the_contract_tree`, which reads only tracked files) |
| `providers/contracts.py sync` (before pin / after pin) | 1 / 0 | the first asks for the pin, as designed |
| `providers/contracts.py check` | 0 | |
| `quirin-audit pin --crate quirin-provider-fluent-bit` at `1a9b0d532` | 0 | 460 pinned, 0 flexible, 5 added (first attempt before sync: 2, `QI014`) |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | this card's 5 in force at each |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

The provider content of the tree is the same for every check above:
`contracts.py sync` and `check` ran on the module's final bytes, and the
records commit changes only documentation, so they were not rerun after the
stop. The only Rust change is the `src/lib.rs` `CONTRACTS` entry and no test
fixture changed, so neither Windows-target Clippy nor the LLP64 scan
applies. No Lean change, no `#view_of` (`views --check` does not apply). The
fluent-bit-system route, opt-in current and the pinned routes were not run
(per the batch brief).
