# MISSING-CONTRACTS-51-SCHED-PROXY-HS

USER DECISION 2026-12-04 (work the queue five rows at a time; batch r131,
rows #47-#51). Queue row **#51** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Card R131-51. Base `79563be2f`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, rule or Lean
change: two provider contract modules only.

## Increment

**MISSING-CONTRACTS-51-SCHED-PROXY-HS** (USER DECISION 2026-12-04; batch r131, card R131-51; queue row #51; [report](../../reports/missing-contracts-51-sched-proxy-hs/README.md)). Two new `quirin-provider-fluent-bit` modules, placed by source directory, declare five of the eight row-51 candidates in resource contract v1, each body read at `1a9b0d532`. `fluent_bit/sched_proxy_hs.qv` (`src/`) declares four. `flb_sched_timer_cb_destroy` is an element destroyer (`resource_unpublished(timer, _head)` beside `resource_released(timer, nonnull)`), as the landed `flb_sched_timer_destroy` it calls on its only path. `flb_plugin_proxy_symbol` borrows both arguments and has `resource_return_none()`, the libc `dlsym` reading. `flb_lock_init` (an in-place mutex init) and `flb_sqldb_last_id` (a scalar row id) borrow their argument. `fluent_bit/tls/sched_proxy_hs.qv` (`src/tls/`) declares `flb_tls_get_config_map`: `config` borrowed, owned nullable result released by `flb_config_map_destroy`. Three are omitted fail-closed. `flb_sched_timer_cb_create` and `flb_hs_register_endpoint` store the caller's callback and datum in a child they create and link into a parameter's list, for later invocation; `resource_callback_registered` covers only a parameter holder, and the first also writes its out slot only on success. `flb_upstream_get_config_map` writes `config`-owned strings into the global `upstream_net` table. Call sites re-measured at `1a9b0d532` (23/19, 23/2, 13/10, 7/6, 6/6, 5/4, 5/3, 4/4; none a macro or static inline). Pinned with 0 flexible (421 pinned, 416 before; additions only); `contracts.py sync`/`check` exit 0. Not measured by this card (the integrator measures the batch once): no moved row is claimed. Prediction `route system` / `none`.

## Declarations

The module layout follows the source directories (USER DECISION 2026-12-04):
`fluent_bit/sched_proxy_hs.qv` holds the functions defined in `src/`, and
`fluent_bit/tls/sched_proxy_hs.qv` holds the one in `src/tls/`. The row's
`src/http_server/` function is omitted, so that directory gets no module.

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_sched_timer_cb_destroy` | `src/flb_scheduler.c:730-734` | `resource_unpublished(timer, _head)` + `resource_released(timer, nonnull)` | none (constant `int`) |
| `flb_plugin_proxy_symbol` | `src/flb_plugin_proxy.c:467-478` | `proxy`, `symbol` borrowed | `resource_return_none()` |
| `flb_lock_init` | `src/flb_lock.c:6-17` | `lock` borrowed | none |
| `flb_sqldb_last_id` | `src/flb_sqldb.c:168-171` | `db` borrowed | none (`int64_t`) |
| `flb_tls_get_config_map` | `src/tls/flb_tls.c:153-159` | `config` borrowed | `resource_return_owned(nullable)` |

- `flb_sched_timer_cb_destroy` calls the landed element destroyer
  `flb_sched_timer_destroy` (`teardown_destroy.qv`; body `:905-913`: event
  disabled, `mk_list_del(&timer->_head)`, `flb_free`) on its only path, so it
  states the same clauses. Contract spec C04.8 (gateway rule 91) covers this
  shape: a body that hands a bound `resource_unpublished(p, MEMBER)` formal to
  an element destroyer that names the same `MEMBER` validates. A NULL `timer`
  faults in `flb_sched_timer_cb_disable` (`:722`). No timer callback runs.
- `flb_plugin_proxy_symbol` is `dlsym(proxy->dso_handler, symbol)` between two
  `dlerror()` calls. The result follows the libc `dlsym` reading
  (`quirin-provider-libc:libc/dlfcn.qv`): a symbol address carries no custody
  and is no C object of an argument, so `resource_return_none()`. Its lifetime
  ends at the DSO's close, which is the open `CG25-DLSYM-SYMBOL-LIFETIME`
  relation.
- `flb_lock_init` is an in-place `pthread_mutex_init(lock, NULL)` in caller
  storage. All seven call sites pass a member's address. It matches the landed
  borrow-only `flb_lock_destroy`, `flb_lock_acquire` and `flb_lock_release`.
- `flb_sqldb_last_id` returns `sqlite3_last_insert_rowid(db->handler)`.
- `flb_tls_get_config_map` returns `flb_config_map_create(config,
  tls_configmap)`. The callee is declared with an owned, nullable result
  released by `flb_config_map_destroy`, and it copies every entry of the table
  (`src/flb_config_map.c:273-362`). This is the same shape as the landed
  `flb_http_server_get_config_map`.

Each module header cites these facts by line and has a NOT CLAIMED list:

- the timer's `data` and the holder that kept the timer;
- the symbol's lifetime and the thread-local loader error state;
- the mutex state and the result values;
- the map's contents and the `flb_env_warn_unused` toggle;
- nullability beyond the dereferences cited.

## Omissions

| Function | Body (`1a9b0d532`) | Reason (fail-closed) |
|---|---|---|
| `flb_sched_timer_cb_create` | `src/flb_scheduler.c:638-693` | It creates a timer linked into `sched->timers` (`flb_sched_timer_create`, `:869-892`) and stores the caller's `cb` function pointer and `data` in it (`:659-660`). The event loop invokes them later (`flb_sched_event_handler`, `:614`, `:624`). It registers the event with `sched->evl` (`:672`) and writes `*out_timer` only on success and only when `out_timer` is non-NULL (`:688-690`). `resource_callback_registered(F, H)` needs a store `H->M = F` into a parameter holder (rule 13y). Here the holder is a child the callee creates and links into `sched`. On top of that, `data` is retained and the out slot is written on some paths only. |
| `flb_hs_register_endpoint` | `src/http_server/flb_hs.c:243-264` | It stores `path` and the `callback` function pointer in a fresh `flb_calloc` route linked into `hs->routes` (`:250-261`). `flb_hs_request_handler` invokes the route later (`:105`). This is the same callback-into-a-child shape, plus a retained `path`. |
| `flb_upstream_get_config_map` | `src/flb_upstream.c:177-217` | Before it builds the map, it writes `config->dns_mode` and `config->dns_resolver` into `def_value` of the global `upstream_net` table (`:37`, `:189-199`). That is a global retention of `config`-owned strings past the return, which `resource_borrowed(config)` would hide. Precedent: the omissions of global and TLS pointers. |

Correction to [PREDICTION.md](PREDICTION.md): it calls `upstream_net`
"file-static". The table has external linkage (`src/flb_upstream.c:37`, no
`static`). The reason for the omission does not change.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) produces
[run/probe-call-sites.txt](run/probe-call-sites.txt). It excludes
definitions, prototypes and comment lines. Queue figures are in parentheses.

| Function | Calls/files |
|---|---|
| `flb_sched_timer_cb_create` | 23/19 (23/19) |
| `flb_plugin_proxy_symbol` | 23/2 (23/2) |
| `flb_hs_register_endpoint` | 13/10 (13/10) |
| `flb_lock_init` | 7/6 (7/6) |
| `flb_sqldb_last_id` | 6/6 (7/6) |
| `flb_upstream_get_config_map` | 5/4 (5/4) |
| `flb_tls_get_config_map` | 5/3 (5/3) |
| `flb_sched_timer_cb_destroy` | 4/4 (4/4) |

None of the eight is a macro or a static inline. Each has one out-of-line
definition in `src/` and a prototype in `include/fluent-bit/`. The static
inline in `include/fluent-bit/flb_time_utils.h:62` calls
`flb_sched_timer_cb_create`. None of the eight was declared in resource v1
before this card.

### Census and system units

[scripts/unit_refs.sh](scripts/unit_refs.sh) produces
[run/probe-unit-refs.txt](run/probe-unit-refs.txt). The census units are
`src/flb_input.c` and `src/flb_output.c`. Each calls the two declared
functions:

- `flb_tls_get_config_map`, from `flb_input_instance_init` (:2004) and
  `flb_output_init_all` (:2437);
- `flb_sched_timer_cb_destroy`, from the static
  `flb_input_rate_gate_timer_cancel` (:2719) and
  `flb_output_throttle_wakeup_cancel` (:254).

They also call the omitted `flb_sched_timer_cb_create` and
`flb_upstream_get_config_map`. Of the system units, `src/flb_scheduler.c`
calls `flb_sched_timer_cb_destroy` at :615 (`flb_sched_event_handler`), and
`src/flb_engine.c` and `src/flb_storage.c` call only the omitted constructor.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed in `aa2a23665` before the semantic commit. The system rows a
declaration can reach are:

- `flb_output_throttle_wakeup_cancel`. It releases a timer loaded from
  `ins->throttle_wakeup`, which no declared constructor bound, so the release
  refuses rather than accuses.
- `flb_output_init_all` and `flb_sched_event_handler`. Both keep other
  refusals.
- The declared function's own row.

**Not measured by this card.** Per the batch brief, the integrator measures
the batch once. No moved row and no Unknown -> Safe is claimed.

## Pin and provider checks

- First `python3 providers/contracts.py sync`, before the pin: exit 1,
  asking for the pin for the new declarations, as designed.
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 421 pinned, 0 flexible (416 before).
  The five new entries were added (`flb_lock_init`,
  `flb_plugin_proxy_symbol`, `flb_sched_timer_cb_destroy`,
  `flb_sqldb_last_id`, `flb_tls_get_config_map`). No existing entry changed:
  the `contracts.lock` diff is additions only.
- `python3 providers/contracts.py sync`, then `check`: exit 0 / 0.
- `contract-inventory.lock` has `fluent_bit/sched_proxy_hs.qv` with 4
  declarations and 14 clauses (4 + 4 + 3 + 3), and
  `fluent_bit/tls/sched_proxy_hs.qv` with 1 declaration and 3 clauses. All
  are in `functions`.
- `src/lib.rs` `CONTRACTS` gained both modules in sorted position by hand.
  So did the end of the fluent-bit group in `cycle19-resource-contracts.json`
  (140 to 142 modules).
- No host path in the files this card changed under `providers/`.
- No `#view_of`, so no `views --sync`/`--check`.

### Live routes' revisions (USER DECISION 2026-12-05)

After the `1a9b0d532` pin, `quirin-audit pin --source-root <tree> --check
--crate quirin-provider-fluent-bit` (read only) ran at each live revision:

| Revision (route) | Crate summary | This card's five declarations |
|---|---|---|
| `66910c10` | exit 1: 120 recorded, 284 in force through another revision, 17 not in force, 0 stale | all 5 in force through the identity reviewed at `1a9b0d532` |
| `046accf6` | exit 1: 179 recorded, 226 in force through another revision, 16 not in force, 0 stale | all 5 in force through the `1a9b0d532` identity |
| `6d12f29c` | exit 1: 32 recorded, 373 in force through another revision, 16 not in force, 0 stale | all 5 in force through the `1a9b0d532` identity |

The not-in-force counts are r130's (17 / 16 / 16), and none of them belongs
to this card. So no `--function` pin and no revision-specific omission was
needed. Each exit 1 comes only from "not recorded" lines. Logs are at
`private/mc51/check-{66910c10,046accf6,6d12f29c}.log`.

## Files likely to conflict

These files take one sorted insertion each, or are generated. Resolve them by
re-running pin and sync. The other r131 fluent-bit cards (#49, #50 and the
instance constructors) add neighbouring entries.

- `providers/quirin-provider-fluent-bit/contracts.lock`
- `providers/quirin-provider-fluent-bit/contract-inventory.lock`
- `providers/quirin-provider-fluent-bit/src/lib.rs`
- `providers/contract-load-path.json`
- `cycle19-resource-contracts.json` (two lines appended to the end of the
  fluent-bit group)
- `docs/reports/INDEX.md` (regenerate)
- the row #51 line of `missing-contracts-queue.md`

## Follow-ups

- **Vocabulary: a callback registered into a callee-created child.**
  `flb_sched_timer_cb_create` (23 calls / 19 files) and
  `flb_hs_register_endpoint` (13 / 10) store a caller's function pointer and
  its datum in a record they allocate and link into a parameter's list, and an
  event loop or request handler invokes it later. `resource_callback_registered`
  covers only `H->M = F` on a parameter holder, and `resource_registration`
  (C04.23.4) returns the linked instance and says nothing of a callback. Two
  things would cover both functions and the callers listed in the probe: a
  child-registration capability (callback and datum retained by a child of
  `H`, invoked later under C04.19's candidate rules) and an out slot
  conditioned on success that holds a borrowed child. That is a candidate
  extension card for the integrator.
- **Global retention.** `flb_upstream_get_config_map` (5 / 4) could be
  declared only with a clause stating that a global holder keeps a member
  string of a borrowed argument. No such clause exists.
- **Paired releases undeclared.** `flb_lock_init` and `flb_lock_destroy` are
  borrow-only, so the mutex lifecycle is untracked. That is consistent with
  the landed lock declarations and is noted, not changed.

## Gate

Every command ran through `private/toolchain/env.sh`, with builds and tests
under `scripts/gate_slot.py`. Logs are under the worktree's `private/mc51/`
and `private/gate/`; the gate record is `private/gate/gate.json`, not
committed because of its size (432 KB), as for the r129 cards.

| Step | Exit | Counts |
|---|---|---|
| `cargo build --release --locked -p qcore-audit` (build slot) | 0 | |
| `providers/contracts.py sync` (before the pin) | 1 | asks for the pin, as designed |
| `quirin-audit pin --source-root <1a9b0d532> --crate quirin-provider-fluent-bit` | 0 | 421 pinned, 0 flexible; +5, no entry changed |
| `providers/contracts.py sync` / `check` (after the pin) | 0 / 0 | |
| `quirin-audit pin --check` at `66910c10`, `046accf6`, `6d12f29c` | 1 / 1 / 1 | the five declarations are in force at each; only "not recorded" lines (table above) |
| `scripts/gate_scope.py --base 79563be2f` (scoped; run on `1750c1036`) | 0 | 17 steps passed: fmt, Clippy (4 scoped targets), `rust-suite` 279 units, 3,541 passed, 0 failed, 10 ignored (1,212 s); both reevaluation probes; Python 861 tests; provider package build (483 s), verify-all and verify `qcore.libevent`; provider workspace tests (including `quirin-provider-fluent-bit`) 190 passed, 0 failed, 1 ignored (8,869 s); provider fmt and Clippy |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | would write `docs/development/increments/wave-48-part13.md` |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

The gated tree was `1750c1036` plus this README's uncommitted pin section,
also prose. The only commits after it are this report's pin and gate
sections, all under `docs/reports/`. The only Rust change is the `src/lib.rs`
`CONTRACTS` entries, so Windows-target Clippy was not run. No test fixture
changed, so there was no LLP64 scan. There is no Lean change.
