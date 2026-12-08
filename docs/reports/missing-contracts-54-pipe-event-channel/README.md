# MISSING-CONTRACTS-54-PIPE-EVENT-CHANNEL

USER DECISION 2026-12-04 (work the queue five rows at a time; batch r132,
rows #52-#56). Queue row **#54** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Card R132-54. Base `36efb14d0`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. There is no analyser code, rule
or Lean change, only one provider contract module.

## Increment

**MISSING-CONTRACTS-54-PIPE-EVENT-CHANNEL** (USER DECISION 2026-12-04; batch r132, card R132-54; queue row #54; [report](../../reports/missing-contracts-54-pipe-event-channel/README.md)). A new `quirin-provider-fluent-bit` module, `fluent_bit/pipe_event_channel.qv`, declares four of the six row-54 candidates in resource contract v1. Each body was read at `1a9b0d532`. `flb_pipe_event_channel_create` carries the clauses of the landed `mk_event_channel_create` it forwards to: each slot's pointee is `#fresh(descriptor)` on 0, the event's `mk_event.fd` is `#same(read_fd)` on 0 and `{#stale(descriptor), #kept}` otherwise, and `event` is retained by `loop`. `flb_pipe_close` is a `valid` descriptor release, the libc `close` reading. `flb_pipe_set_nonblocking` and `flb_pipe_write_all` borrow every argument. `flb_pipe_create` and `flb_pipe_destroy` are omitted fail-closed: they create or close two descriptors through an `int[2]`, and a slot cell names element 0 only (FLB-PIPE-CREATE-CELL-DECLARATION, appended). The brief's `quant #view_of` projection of `flb_pipe_create` would have been a borrow-only custody declaration hiding two creations, so none is added, and `contract-views.lock` does not change. Call sites re-measured at `1a9b0d532`: 14/8, 14/6, 13/11, 12/7, 12/6 and 4/3. None is a macro or a static inline. Pinned with 0 flexible: 448 entries, 444 before, additions only. `contracts.py sync` and `check` exit 0. `flb_pipe_event_channel_create` does not exist at `66910c10`, `046accf6` or `6d12f29c`, a revision-specific omission. The other three are in force at all three through the `1a9b0d532` identity. This card did not measure: the integrator measures the batch once. Prediction: `route system` / `none`, `route slice` / `none`.

## Declarations

`fluent_bit/pipe_event_channel.qv` holds all four, because every row-54
function is defined in `src/flb_pipe.c` (module placement mirrors the source
directory). The bodies read are the Linux (`#else`) ones (`:95-134` and the
shared tail), where `flb_pipefd_t` is `int` (`include/fluent-bit/flb_pipe.h:34`).

| Function | Body (`1a9b0d532`) | Clauses |
|---|---|---|
| `flb_pipe_event_channel_create` | `src/flb_pipe.c:137-152` | `loop`, `read_fd`, `write_fd`, `event` borrowed; `resource_retained_by(event, loop)`; `#read_fd`/`#write_fd`: `#pointee \|-> #fresh(descriptor) when #result == 0`; `#event: mk_event.fd \|-> #same(read_fd) when #result == 0`, `\|-> {#stale(descriptor), #kept} when #result != 0`; `resource_return_none()` |
| `flb_pipe_close` | `src/flb_pipe.c:112-123` | `resource_released(fd, valid)` + `resource_kind(fd, descriptor)`; `resource_return_none()` |
| `flb_pipe_set_nonblocking` | `src/flb_pipe.c:125-133` | `fd` borrowed; `resource_return_none()` |
| `flb_pipe_write_all` | `src/flb_pipe.c:187-216` | `fd`, `buf`, `count` borrowed; `resource_return_none()` |

- `flb_pipe_event_channel_create` forwards to `mk_event_channel_create`
  through two locals and copies them into `*read_fd`/`*write_fd` only when
  it returns 0. The callee is `lib/monkey/mk_core/mk_event.c:181-190`, using
  the epoll backend's `_mk_event_channel_create` at `mk_event_epoll.c:355-387`,
  the body the landed declaration in
  `qcore-provider-libevent:monkey/event_loop.qv` describes. That body:
  - returns `pipe`'s failure with nothing written;
  - otherwise writes `event->fd = fd[0]` and registers `event`;
  - on a registration failure, closes both ends and returns non-zero, with
    the closed number left in `event->fd`;
  - on success, writes both slots and returns 0.

  The wrapper returns that result unchanged, so it carries exactly the
  callee's clauses. Its slots are untouched on failure because it writes
  them only under `ret == 0`. `event->fd` and `*read_fd` both receive
  `channel_read`, so `#same(read_fd)` holds for the wrapper's own slot. The
  two slot cells and the member cell use one status guard pair
  (`== 0` / `!= 0`), as G05d requires.
- `flb_pipe_close` is the libc `close` reading. The body returns -1 with no
  call when `fd == -1`. `valid` is therefore a stronger premise than the
  body needs: a caller that cannot prove its descriptor valid refuses, and
  is never read as a release.
- `flb_pipe_set_nonblocking` runs `fcntl` with `F_GETFL` and `F_SETFL` only.
  Neither command creates or closes a descriptor.
- `flb_pipe_write_all` is a `write` loop that sleeps in the declared
  `flb_time_msleep` and logs through the declared `flb_errno_print`
  (`flb_pipe_error()` -> `flb_errno()`). It stores and closes nothing.

The module header lists what is NOT CLAIMED:

- the Windows bodies (`evutil_*`, a wider `flb_pipefd_t`);
- the bytes `flb_pipe_write_all` writes, including a pointer handed over
  through the pipe by its caller (`flb_output_task_flush`);
- result values, flags and slot value sets (no bounds written set is
  declared);
- the `mk_bug` abort.

## Omissions

| Function | Body (`1a9b0d532`) | Reason (fail-closed) |
|---|---|---|
| `flb_pipe_create` | `src/flb_pipe.c:101-104` | `return pipe(pipefd);` writes two fresh descriptors into the caller's `int[2]`. A descriptor slot cell names `#pointee`, element 0 only. Contract spec C04.6 places multi-descriptor array out parameters (`pipe(int[2])`, `socketpair`) outside the vocabulary, and the libc crate leaves `pipe` undeclared for the same reason. A declaration that borrows `pipefd` would hide two creations. One that states only element 0 would leave the second end untracked while its close is read. |
| `flb_pipe_destroy` | `src/flb_pipe.c:106-110` | `close(pipefd[0]); close(pipefd[1]);` releases two descriptors named by elements of a caller array. No clause releases a descriptor through an array element: the same missing per-element place. |

**Departure from the brief.** The brief (cards-r132.md and the queue row)
asked for `flb_pipe_create` to be declared as a `quant #view_of` projection
of its bounds model `fluent_bit/result_range.qv`. A projection is still a
`resource_contract_v1` custody declaration. The only custody statements
available here are borrow-only, which hides the creation, or one slot,
which is partial. Both are unsound, so the function is omitted. The brief
says a doubtful candidate is an omission, not a stop. Because there is no
projection, there is no `quirin-audit views --sync`/`--check` change, and
`providers/contract-views.lock` is untouched. The discharge is the existing
follow-up FLB-PIPE-CREATE-CELL-DECLARATION (a per-element slot place in
G05d), which also covers `flb_pipe_destroy`.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) produces
[run/probe-call-sites.txt](run/probe-call-sites.txt). It excludes
definitions, prototypes and comment lines. The queue's figures are in
parentheses.

| Function | Calls/files |
|---|---|
| `flb_pipe_event_channel_create` | 14/8 (14/8) |
| `flb_pipe_close` | 14/6 (14/6) |
| `flb_pipe_create` | 13/11 (13/11) |
| `flb_pipe_set_nonblocking` | 12/7 (12/7) |
| `flb_pipe_destroy` | 12/6 (12/6), two of them in `flb_pipe.c`'s Windows `flb_pipe_create` |
| `flb_pipe_write_all` | 4/3 (4/3) |

None of the six is a macro or a static inline. Each has an out-of-line
definition in `src/flb_pipe.c` (four have a second, Windows, definition)
and a prototype in `include/fluent-bit/flb_pipe.h`. None was declared in
resource v1 before this card: the only existing declaration is
`flb_pipe_create`'s bounds model.

### Census and system units

[scripts/unit_refs.sh](scripts/unit_refs.sh) produces
[run/probe-unit-refs.txt](run/probe-unit-refs.txt) and, with
`S=<046accf6 tree>`,
[run/probe-unit-refs-046accf6.txt](run/probe-unit-refs-046accf6.txt).
The census-unit callers at `1a9b0d532` are:

- input: `flb_pipe_event_channel_create` in `input_instance_channel_events_init`
  (`src/flb_input.c:1418`), and the omitted `flb_pipe_create` in
  `flb_input_channel_init` (:2293);
- output: `flb_pipe_event_channel_create` in `flb_output_init_all`
  (`src/flb_output.c:2090`), and `flb_pipe_write_all` in
  `flb_output_task_flush` (:886) and `flb_output_dispatch_post_result`
  (:942).

The system units also call the declared functions from `flb_engine_start`,
`flb_engine_cancel_pending_dispatches`, `flb_engine_shutdown` and
`flb_sched_create`. At `046accf6`, the system route's tree, none of the
eight system units calls any of the four.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md), committed in `f24c4f034`
before the semantic commit (`route system` / `none`, `route slice` /
`none`). `flb_pipe_event_channel_create` does not exist at any live
revision. The other three live callees are reached only by the slice's
`plugins/in_tail/tail_config.c`, and those rows keep their other blockers
(the undeclared `flb_pipe_create`, or releases of untracked members).

**Not measured by this card.** Per the batch brief, the integrator measures
the batch once. No moved row and no Unknown -> Safe is claimed. Opt-in
current at `1a9b0d532` is where moves could show (PREDICTION.md):

- `flb_output_dispatch_post_result` could move Unknown -> Safe;
- `flb_output_task_flush` could show a provisional leak candidate for
  `dispatch` handed through the pipe. That would not be an upstream defect.

## Pin and provider checks

- Before the pin, `python3 providers/contracts.py sync` exited 1 and asked
  for a pin for the four new declarations. That is the designed behaviour.
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit` exited 0: 448 pinned, 0 flexible, against 444
  before. It added `flb_pipe_close`, `flb_pipe_event_channel_create`,
  `flb_pipe_set_nonblocking` and `flb_pipe_write_all`. The `contracts.lock`
  diff is additions only, so no existing entry changed.
- After the pin, `python3 providers/contracts.py sync` and then `check`
  exited 0 and 0.
- `contract-inventory.lock` lists `fluent_bit/pipe_event_channel.qv` with 4
  declarations and 23 clauses (11 + 4 + 3 + 5).
  `flb_pipe_event_channel_create` is in the `retaining` table and the other
  three are in `functions`.
- Two lists were updated by hand: `src/lib.rs` `CONTRACTS` (the module in
  sorted position) and the end of the fluent-bit group in
  `cycle19-resource-contracts.json` (145 to 146 modules).
- No host path appears under `providers/`.
- There is no `#view_of`, so `quirin-audit views --sync`/`--check` has
  nothing to maintain and `providers/contract-views.lock` is unchanged.

### Live routes' revisions (USER DECISION 2026-12-05)

After the `1a9b0d532` pin, `quirin-audit pin --source-root <tree> --check
--crate quirin-provider-fluent-bit` ran at each live revision. It is read
only.

| Revision | Crate summary | This card's four declarations |
|---|---|---|
| `66910c10` | exit 1: 119 recorded, 303 in force through another revision, 26 not in force, 0 stale | `flb_pipe_close`, `flb_pipe_set_nonblocking`, `flb_pipe_write_all` in force through the `1a9b0d532` identity; `flb_pipe_event_channel_create` not in force (source-changed) |
| `046accf6` | exit 1: 178 recorded, 245 in force through another revision, 25 not in force, 0 stale | the same |
| `6d12f29c` | exit 1: 34 recorded, 389 in force through another revision, 25 not in force, 0 stale | the same |

`flb_pipe_event_channel_create` does not exist at any of the three
revisions. There, `src/flb_pipe.c` differs from `1a9b0d532` by exactly that
function and its `mk_event.h` include, and callers call
`mk_event_channel_create` directly. That is the revision-specific omission:
there is no body to pin, so no `--function` pin was made. Each of the three
in-force bodies is byte-identical to `1a9b0d532`'s. Each exit 1 has only
"not recorded" lines plus the not-in-force entries; every not-in-force
entry other than this one predates the card. Logs are at
`private/r132-54/check-{66910c10,046accf6,6d12f29c}.log`.

## Files likely to conflict

These files each take one sorted insertion or are generated. Resolve them
by rerunning pin and sync. R132-52 adds neighbouring fluent-bit entries.

- `providers/quirin-provider-fluent-bit/contracts.lock`
- `providers/quirin-provider-fluent-bit/contract-inventory.lock`
- `providers/quirin-provider-fluent-bit/src/lib.rs`
- `providers/contract-load-path.json`
- `cycle19-resource-contracts.json` (one line at the end of the fluent-bit
  group)
- `docs/reports/INDEX.md` (regenerate)
- the row #54 line of `missing-contracts-queue.md`

## Follow-ups

- **FLB-PIPE-CREATE-CELL-DECLARATION (appended).** `flb_pipe_create` (13 /
  11) and `flb_pipe_destroy` (12 / 6) need a per-element descriptor slot
  place, `pipefd[0]` and `pipefd[1]`, for creation and release. That place
  would cover every row-54 omission and their callers: the `ch_data`, log,
  ingress, ring-buffer, HTTP-server slot and `in_tail`/`in_exec` channels.
  It is a candidate extension card for the integrator.
- **Event-channel slot value sets.** `flb_pipe_event_channel_create`
  declares no bounds `written_set` for its slots. Without one, rule 38f's
  live-set creation check cannot read its creations into the `> 0`
  protocol cells (`flb_input_instance`/`flb_output_instance.ch_events`). A
  derived `written_set(read_fd[0], [1, MAX]) when #result == 0` beside
  `mk_event_channel_create`'s would need `pin --bounds --derive-results` to
  derive through the wrapper's address-taken locals, which rule 38e
  currently refuses. Noted, not registered.
- **Brief correction.** cards-r132.md and the queue row asked for a
  `#view_of` projection of `flb_pipe_create`. No sound one exists (see
  Omissions).

## Gate

Builds and gate steps ran through `private/toolchain/env.sh` and
`scripts/gate_slot.py`. Logs are under the worktree's `private/r132-54/` and
`private/gate/`. The gate record is `private/gate/gate.json` and is not
committed. No full gate ran, per the user's 2026-12-08 restatement.

| Step | Exit | Counts |
|---|---|---|
| `cargo build --release --locked -p qcore-audit` (build slot) | 0 | |
| `providers/contracts.py sync` (before the pin) | 1 | asks for the pin, as designed |
| `quirin-audit pin --source-root <1a9b0d532> --crate quirin-provider-fluent-bit` | 0 | 448 pinned, 0 flexible; +4, no entry changed |
| `providers/contracts.py sync` / `check` (after the pin) | 0 / 0 | |
| `quirin-audit pin --check` at `66910c10`, `046accf6`, `6d12f29c` | 1 / 1 / 1 | three of four declarations in force at each; `flb_pipe_event_channel_create` absent there (table above) |
| `scripts/gate_scope.py --base 36efb14d0` (scoped; tree `545716724`) | 1 | see below |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | would write `docs/development/increments/wave-48-part13.md` and the matrix |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

Results of the scoped gate:

- These steps exited 0: submodules, fmt, the five scoped Clippy runs, both
  reevaluation probes, Python (861 tests), the provider package build,
  verify-all, verify `qcore.libevent`, provider fmt and provider Clippy.
- Provider workspace tests, including `quirin-provider-fluent-bit`, exited
  0: 190 passed, 0 failed, 1 ignored, in 26,318 s under host contention.
- `rust-suite` exited 101: 279 units, 3,547 passed, 1 failed, 10 ignored.

**The one failure was already on the base.** The failing test is
`qcore-compiler` `contract_loader::production_contracts_preserve_the_previous_resource_modes`
(`compiler/tests/contract_loader.rs:1465`). It failed on
`flb_output_task_singleplex_enqueue`. The test's literal `old` table
(`:814`) records that function's counted-user exits without entry-state
guards. Main's `83e0c6719` (counted-users, on the base `36efb14d0`) added
`when(dispatch_state == ...)` guards to `output_singleplex.qv` and did not
update the test. This card touches neither file. Its four new functions
have no `old` entry, and their modes are the generated inventory lock's,
which `contracts.py check` confirms. The assertion stops at the first
mismatch, so a later function's comparison was not reached in this run.
For the integrator: update the literal table, or drop the stale entry.
Nothing was rerun.

The only Rust change is the `src/lib.rs` `CONTRACTS` entry, so
Windows-target Clippy was not run. No test fixture changed, so there was no
LLP64 scan. There is no Lean change.
