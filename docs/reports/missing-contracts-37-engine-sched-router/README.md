# MISSING-CONTRACTS-37-ENGINE-SCHED-ROUTER

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r128, rows #37-#41). Queue row **#37** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `99e33064a`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule change,
no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-37-ENGINE-SCHED-ROUTER** (USER DECISION 2026-12-04; queue row #37; [report](README.md)). New provider module `quirin-provider-fluent-bit:fluent_bit/engine_sched_router.qv` (every candidate is defined directly in Fluent Bit `src/`, so the module is flat) declares four of the ten row-37 candidates in resource contract v1, each body read at `1a9b0d532`: `flb_router_match` borrows every argument (a read-only tag/pattern match); `flb_env_destroy` and `flb_callback_destroy` release a non-NULL argument on their only path (neither calls a callback); `flb_sched_destroy` releases a nullable `sched` on every non-NULL path after tearing down its requests, timers and channel. Six are omitted fail-closed: `flb_config_exit` (invokes every registered plugin's `cb_destroy`, joins the log worker, `dlclose`s DSO plugins), `flb_engine_flush` (dispatches tasks, starts output flushes and test-formatter callbacks), `flb_notification_cleanup` (a `destructor` function pointer and a free conditional on `dynamically_allocated`), `flb_sched_timer_invalidate` (a deferred transfer of the timer to `sched->timers_drop`), and `flb_engine_evl_get` / `flb_engine_evl_set` (a thread-local pointer; row-11 precedent). Call sites re-measured at `1a9b0d532` (9/2, 7/5, 7/4, 8/5, 7/5, 6/5, 6/5, 6/4, 5/3, 5/4; none a macro or static inline). Pinned with 0 flexible (372 pinned, 368 before; no existing entry changed); `contracts.py sync`/`check` exit 0. Not measured by this card (batch brief: the fluent-bit-system route stalls on this host; the integrator measures the batch once): no moved row and no Unknown -> Safe is claimed. The prediction (`route system` / `none`) rests on the probe: the declared releases reach the system rows `flb_sched_create`, `flb_output_instance_destroy` and `flb_output_new`, each expected to keep other refusals.

## Declarations

Every candidate is defined directly in Fluent Bit `src/`, so the module is
flat: `fluent_bit/engine_sched_router.qv` (USER DECISION 2026-12-04 on module
placement).

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_router_match` | `src/flb_router.c:144-148`, `static inline router_match` `:38-142` | `tag`, `tag_len`, `match`, `match_regex` borrowed | none (`int` match flag) |
| `flb_env_destroy` | `src/flb_env.c:97-119` | `resource_released(env, nonnull)` | none |
| `flb_callback_destroy` | `src/flb_callback.c:118-134` | `resource_released(ctx, nonnull)` | none |
| `flb_sched_destroy` | `src/flb_scheduler.c:815-866` | `resource_released(sched, nullable)` | none (`int` count) |

- `flb_router_match` only reads `tag` (to `tag_len`), the NUL-terminated
  `match` and, under `FLB_HAVE_REGEX`, `match_regex->regex` (`onig_match`);
  it allocates, stores and frees nothing.
- `flb_env_destroy` dereferences `env` unconditionally, frees every variable
  node and its strings, destroys `env->ht` and frees `env` on its only path.
- `flb_callback_destroy` destroys the table (whose values are by-value copies
  of entry pointers), frees every entry and its name, and frees `ctx` on its
  only path. It calls no entry's `cb` (only `flb_callback_do` does). This
  matches the earlier reading in `fluent_bit/aws/aws_client_sigv4.qv`.
- `flb_sched_destroy` returns `0` for `NULL`; otherwise it destroys every
  request on `requests` and `requests_wait` (the declared
  `flb_sched_request_destroy`, which moves each request's timer onto
  `timers_drop`), every timer on `timers` (event removed, then
  `flb_sched_timer_destroy`) and on `timers_drop`, the notification channel
  when open, and frees `sched`. No timer callback runs.

The module header cites each custody fact by line and lists what is NOT
CLAIMED: `flb_router_match`'s semantics and its `flb_error` reach on a regex
failure; that no holder still points at a released object (`config->env`,
`ins->callback`, `aws_client->http_cb_ctx`, `config->sched`, a thread's TLS
scheduler); `flb_sched_destroy`'s untouched coroutine timer lists and timer or
request `data`; the borrowed `sched->evl` and `sched->config`; nullability
beyond the cited guards.

## Omissions

| Function | Body (`1a9b0d532`) | Reason (fail-closed) |
|---|---|---|
| `flb_config_exit` | `src/flb_config.c:613-817` | Frees `config` on its only path, but invokes every registered custom/input/output/filter/processor plugin's `cb_destroy` function pointer (`flb_plugins_unregister`, `include/fluent-bit/flb_plugins.h.in:55-103`), joins the log worker thread (`flb_log_destroy`, `src/flb_log.c:1342-1347`) and `dlclose`s each DSO plugin (`src/flb_plugin.c:174-180`): callbacks with unproven effects during teardown. |
| `flb_engine_flush` | `src/flb_engine.c:206-224` | Runs `flb_engine_dispatch` per input (`src/flb_engine_dispatch.c:412-519`): creates tasks from chunks, starts output flushes (`tasks_start` `:280`, `flb_output_task_flush` `:380`), invokes `test_formatter.callback` (`:332`), destroys finished test tasks. Callbacks and task custody with unproven effects. |
| `flb_notification_cleanup` | `src/flb_notification.c:372-381` | Calls `notification->destructor` when set (a function pointer) and frees `notification` only when `dynamically_allocated`: a callback with unproven effects and a conditional free. |
| `flb_sched_timer_invalidate` | `src/flb_scheduler.c:894-902` | Moves the timer onto `timer->sched->timers_drop`, freed after the event-loop round by `flb_sched_timer_cleanup`: a deferred ownership transfer to a holder reached through `timer`, not a parameter. The declared `flb_sched_request_destroy` models the same step as `#moved`; `resource_borrowed(timer)` would hide it. |
| `flb_engine_evl_get` | `src/flb_engine.c:127-133` | `FLB_TLS_GET` of the thread-local `flb_engine_evl`: a thread-local pointer not owned by the caller and not tied to a parameter (row 11 omitted `flb_sched_ctx_get` for the same reason). |
| `flb_engine_evl_set` | `src/flb_engine.c:135-138` | `FLB_TLS_SET` of its argument into the thread-local: a retention by a thread-local holder, not expressible in v1. |

On the TLS pair there are two precedents. Row 11
(`cf_env_kv_parser.qv`) and `output_flush_id.qv` leave raw TLS getters
undeclared. But `retry_lifecycle.qv` declares `flb_output_thread_instance_get`
`resource_return_none()`, and gateway rule 54 (THREAD-LOCAL-CUSTODY-FREE-READ)
already reads `flb_engine_evl_get`'s own body as custody-free. This card
follows the batch brief and the row-11 precedent. Declaring the getter
`resource_return_none()` is left as a follow-up for a user decision.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(definitions, prototypes and comment lines excluded; queue figures from
`046accf6` in parentheses): `flb_config_exit` 9/2 (10/2), `flb_engine_evl_set`
7/5 (9/5), `flb_engine_flush` 7/4 (9/4), `flb_notification_cleanup` 8/5 (9/6),
`flb_sched_timer_invalidate` 7/5 (8/5), `flb_engine_evl_get` 6/5 (7/6),
`flb_router_match` 6/5 (7/5), `flb_env_destroy` 6/4 (7/5),
`flb_callback_destroy` 5/3 (6/4), `flb_sched_destroy` 5/4 (6/4). None is a
macro or a static inline (each has one out-of-line definition in `src/` and a
prototype in `include/fluent-bit/`). None was declared under
`providers/*/contracts` before. Constructors not declared by this card:
`flb_env_create`, `flb_callback_create` and `flb_sched_create`. Their results
therefore reach the three releases unbound, and such a release refuses rather
than accuses.

### fluent-bit-system units

[scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt):

| System unit | Candidate calls (line, enclosing function) |
|---|---|
| `src/flb_engine.c` | `flb_engine_flush` :1100 (`flb_engine_manager`), :1122 (`flb_engine_handle_event`), :1697 (`flb_engine_start`); `flb_engine_evl_set` :1338 (`flb_engine_start`); `flb_notification_cleanup` :1847 (`flb_engine_start`), :2021 (`flb_engine_shutdown`). All omitted. |
| `src/flb_scheduler.c` | `flb_sched_timer_invalidate` :346 (`flb_sched_request_destroy`, omitted callee); `flb_sched_destroy` :799 (`flb_sched_create`, event-channel failure arm; **declared**). Also defines `flb_sched_destroy` and `flb_sched_timer_invalidate`. |
| `src/flb_output.c` | `flb_callback_destroy` :1024 (`flb_output_instance_destroy`), :1435 and :1479 (`flb_output_new` failure arms; `instance->callback` is non-NULL past `:1331-1332`); **declared**. |
| `plugins/in_storage_backlog/sb.c`, `src/flb_input_chunk.c`, `src/flb_storage.c`, `src/flb_task.c`, `src/flb_engine_dispatch.c` | none |

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`b9cabef2d`) before the semantic commit. The system rows a
declaration can reach are `flb_sched_create`, `flb_output_instance_destroy` and
`flb_output_new` (as callers) and `flb_sched_destroy` (its own row). Each is
expected to keep other refusals: `flb_sched_create` keeps its event-loop
registration exit and an undeclared `flb_pipe_event_channel_create`, and the
two output functions keep their plugin and teardown paths. If one of them was
blocked only by the newly declared call, it moves Unknown -> Safe and the
comparison names it as unpredicted.

**Not measured by this card**, per the batch brief: the fluent-bit-system
route stalls on this host over the prepared `1a9b0d532` inputs (r126), and the
integrator measures the batch once; opt-in current is likewise left to the
integrator. Pinned routes (`quirin-audit measure --declared`) cannot run on
this host. No moved row and no Unknown -> Safe move is claimed.

## Pin and provider checks

- First `python3 providers/contracts.py sync`, before the pin: exit 1 asking
  for the pin (four `stale lock` lines for the new declarations), as designed.
  (`quirin-audit pin` run before that first sync refused with QI014, the
  module not yet in the regenerated inventory.)
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 372 pinned, 0 flexible (368 before),
  the four new entries added (`flb_callback_destroy`, `flb_env_destroy`,
  `flb_router_match`, `flb_sched_destroy`), no existing entry changed (the
  lock diff is additions only).
- `python3 providers/contracts.py sync`, then `check`: exit 0 / 0.
  `contract-inventory.lock`: module `fluent_bit/engine_sched_router.qv`, 4
  declarations, 15 clauses (6 + 3 + 3 + 3), all in `functions`. The crate's
  `src/lib.rs` `CONTRACTS` table and the root
  `cycle19-resource-contracts.json` gain the module by hand in sorted
  position (after `engine_blockers.qv`).
- No host path in `providers/`.

### Live routes' revisions (USER DECISION 2026-12-05, "Pin at audited revisions")

`quirin-audit pin --source-root <tree> --check --crate
quirin-provider-fluent-bit` (read only) at each live revision, after the
1a9b0d532 pin:

| Revision (route) | Crate summary | This card's four declarations |
|---|---|---|
| `66910c10` (corpus / twelve-home) | exit 1: 82 recorded, 242 in force through another revision, 48 not in force, 0 stale | all 4 in force through the identity reviewed at `1a9b0d532` |
| `046accf6` (system) | exit 1: 147 recorded, 184 in force through another revision, 41 not in force, 0 stale | all 4 in force through the identity reviewed at `1a9b0d532` |
| `6d12f29c` (slice) | exit 1: 0 recorded, 331 in force through another revision, 41 not in force, 0 stale | all 4 in force through the identity reviewed at `1a9b0d532` |

The audited sites of `flb_router_match`, `flb_env_destroy`,
`flb_callback_destroy` and `flb_sched_destroy` match the reviewed `1a9b0d532`
identity at every live revision. None of the four is listed not in force,
so no `--function` pin and no revision-specific omission was needed, and
`contracts.lock` is unchanged by this step. Each nonzero exit comes only from
other modules' entries that are not in force at that revision. Logs:
`private/mc37/check-{66910c10,046accf6,6d12f29c}.log`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` and any
other inventory `contracts.py sync` regenerates (one sorted insertion each, or
generated: resolve by re-running pin and sync; the other r128 cards add
neighbouring fluent-bit modules), `docs/reports/INDEX.md` (regenerate) and the
queue row #37 line of `missing-contracts-queue.md`. No hook point in any
analyser crate.

## Follow-ups

- `flb_engine_evl_get`: precedents conflict (row 11 / `output_flush_id.qv`
  omit raw TLS getters; `retry_lifecycle.qv` declares
  `flb_output_thread_instance_get` `resource_return_none()`). A user decision
  could settle one rule for TLS getters; `flb_engine_evl_get` and
  `flb_sched_ctx_get` would follow it.
- Constructors paired with this card's releases are undeclared:
  `flb_env_create` (`src/flb_env.c:71-95`, owned nullable result, release
  `flb_env_destroy`), `flb_callback_create` (`src/flb_callback.c:25-45`) and
  `flb_sched_create` (`src/flb_scheduler.c:737-812`, which retains its frame
  timer's event in `evl`). A later row could declare the first two now that
  their releases exist.
- Observed, outside custody: `flb_sched_destroy` never destroys the coroutine
  timer lists (`timer_coro_list`, `timer_coro_list_drop`), and
  `flb_callback_create` leaves `ctx->name` and `ctx->config` uninitialised.

## Gate

Every command ran through `private/toolchain/env.sh`, with builds and tests
under `scripts/gate_slot.py`. Logs are under the worktree's `private/mc37/`
and `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` (rust-suite slot) | 0 | 4 + 0 passed |
| `providers/contracts.py sync` / `check` (after the pin) | 0 / 0 | |
| `scripts/gate_scope.py --base 99e33064a` (scoped; run on `1b9849083`) | 0 | 17 steps passed: fmt, clippy (4 scoped targets), `rust-suite` 279 units, 3,536 passed, 0 failed, 10 ignored; both reevaluation probes; Python 861 tests; provider package build (6,283 s on the shared host), verify-all and verify `qcore.libevent`; provider workspace tests 190 passed, 1 ignored (17,875 s); provider fmt and clippy |
| `quirin-audit pin --check` at `66910c10`, `046accf6`, `6d12f29c` | 1 / 1 / 1 | the four declarations are in force at each; the nonzero exits come from other modules' entries (table above) |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

The only commits after the gated tip are this report's live-revision section
and this table, both under `docs/reports/`. No Rust code changed apart from
the `src/lib.rs` `CONTRACTS` entry, so Windows-target Clippy was not run. No
test fixture changed, so there was no LLP64 scan. No Lean change.
