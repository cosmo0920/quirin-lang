# FQ-66 (`W45-TSAN-QUIET-WAIT-ENFORCED-BEHAVIOURALLY`): a shape check for quiet TSan waits

Card **FQ-66** (`W45-TSAN-QUIET-WAIT-ENFORCED-BEHAVIOURALLY`, base `f1d65b9b5`,
measured tip `98cae06ac`). Source follow-up: W45-TSAN-ROWS-LOAD-SENSITIVE
([report](../archive/waves-40-47/w45-tsan-rows-load-sensitive/README.md));
triaged by [FT-2](../ft-2-followup-triage/README.md) (`S`, `CI`, no dependency).

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

`git log --oneline f1d65b9b5 --grep W45-TSAN-QUIET-WAIT` names only the wave-45
card that registered the follow-up. At the base, the only check over the
forcing header's text was `the_forcing_header_stays_invisible_to_thread_sanitizer`.
It lists forbidden pthread and C11 primitives and requires the `no_sanitize`
attribute on every function. A wait loop that calls `qcore_forced_lock`/`unlock`
on every poll still passes it. Nothing read `PTHREAD_BINDING`'s waits, so the
follow-up was open as stated.

## What changed

- `compiler/tests/task_route_tsan.rs`, new leg 5b:
  - **`every_wait_in_the_tsan_headers_polls_quietly`.** This test reads
    `PTHREAD_BINDING`, `SCHEDULE_FORCING` and `FAILURE_INJECTION`. Comments and
    string literals are blanked byte for byte, and so are preprocessor
    directives; a directive that names a loop keyword or a wait primitive is
    refused, so a wait cannot hide in a macro. A *wait loop* is a `while`, `for`
    or `do` loop that calls a wait primitive (`sched_yield`, `thrd_yield`,
    `pthread_yield`, `nanosleep`, `clock_nanosleep`, `thrd_sleep`, `usleep`,
    `sleep`, `pause`) or that has an empty body. Its *per-poll path* is the
    loop's controlling expression plus its body, minus any change-gated block.
    On that path every call must be `sched_yield` or an explicit atomic whose
    orders are all `relaxed`, `acquire` or `consume`. Anything else is refused
    by name: another call, a release, acq_rel or seq_cst order, an implicitly
    ordered atomic, or a fence. Sleep-polled waits are therefore refused rather
    than classified (fail-closed).
  - **Change gate.** A block counts as change-gated only when all of these
    hold:
    - the body snapshots a counter with
      `now = atomic_load_explicit(&counter, memory_order_relaxed)`;
    - the block's `if` condition tests `now != seen`;
    - the block records `seen = now;`;
    - nothing the block reaches through the header's call graph writes the
      counter with an atomic.

    A block that meets these conditions runs once per counter change, and the
    counter changes only with the cohort tables. Its lock round trip is
    therefore bounded by the cohort, not by how long the wait lasts. Today the
    exit barrier is the only gated site, and the test asserts that it was
    recognised as gated rather than missed.
  - **Registry `WAIT_SITES`.** It holds `(header, function, held row)` for the
    four wait sites of today:
    - `PTHREAD_BINDING::qcore_tsan_unordered_join` (held row
      `a_held_worker_still_has_the_removed_join_edge_reported_under_every_schedule`);
    - `SCHEDULE_FORCING::qcore_forced_lock`;
    - `SCHEDULE_FORCING::qcore_forced_park`;
    - `SCHEDULE_FORCING::qcore_forced_exit_barrier` (held row
      `a_held_partner_still_has_its_overlap_reported_under_forced_together`).

    The registry must match the headers both ways. An unregistered wait loop
    fails the test, and so does a registered site that is missing or holds a
    second loop. Each named held row is checked to exist in the file.
  - **`a_loud_or_unregistered_wait_is_rejected_by_the_quiet_wait_check`.**
    Nine controls. Each one rewrites one shipped wait through an anchor that
    must match, and asserts the exact rejection (table below).
  - The module doc's "Load, made deterministic" section names the new check.
- `tests/support/thread_sanitizer.rs`: three doc lines on `SCHEDULE_FORCING`
  (outside the C text) point to the check. **No header byte changes**, so no
  compiled row program changes.

No change under `crates/*/src` or `compiler/src`.

## Controls

| control | rewrite | rejected for |
|---|---|---|
| loud-barrier | the pre-card exit barrier (`mutate.py`'s `LOUD`) | ``a call to `qcore_forced_lock` / `qcore_forced_unlock` on every poll`` |
| visible-park | `with_visible_synchronization(SCHEDULE_FORCING)` | ``qcore_forced_park: a call to `qcore_forced_lock` on every poll`` |
| release-park | park loop stores `finished` with `memory_order_release` per poll | ``atomic_store_explicit` with `memory_order_release` `` |
| implicit-park | park polls `atomic_load(&worker->released)` | implicit (sequentially consistent) order |
| sleep-polled-join | stand-in polls with `nanosleep(1 ms)` | ``a call to `nanosleep` on every poll`` |
| self-triggering-gate | the gated block also calls `qcore_forced_changed()` | the gate is not recognised: lock, changed and unlock become per-poll calls |
| macro-wait | a `#define` holding a `while … sched_yield()` spin | `<preprocessor>: a directive that names …` |
| unregistered-quiet-wait | a new quiet `qcore_forced_await_finish` loop | `an unregistered wait site` (and no loudness finding) |
| sleep-50ms | the pre-card 50 ms stand-in (`mutate.py`'s `SLEEP`) | `registered with one wait loop, found 0` |

The shipped headers pass (positive control). The check finds exactly the four
registered loops, `FAILURE_INJECTION` has none, and exactly one gated block is
found, in the exit barrier, holding the lock round trip.

## What the check assumes

- **The quietness criterion is the discharge line's.** It allows no call and
  no release-ordered atomic on a poll. Two things follow:
  - `qcore_forced_lock`'s own spin (`atomic_flag_test_and_set_explicit(...,
    memory_order_acquire)` + `sched_yield`) passes, because an acquire RMW
    starts no new TSan epoch.
  - That this spin writes no trace TSan cannot deduplicate is taken from TSan
    v3's model, not measured. A spinning thread waits only for another thread's
    critical section, but that thread can be descheduled. Registered as
    `TSAN-LOCK-SPIN-QUIETNESS-UNMEASURED`.
- **The parser reads the headers' own C subset, not general C.** It handles
  balanced brackets, single-statement and braced loop bodies, and `do … while`.
  A construct it cannot parse panics the test (an assertion or an unbalanced
  bracket), so it never passes silently.
- **The change-gate recognition is syntactic.** It does not prove the counter
  moves only on a real table change. W45's measurement and the held exit-barrier
  row remain that guard.

## Verdict movement and Lean

None. The change is test-only: no analyser, verdict, pin, lock, digest or
header byte moves. It makes no semantic change, so it has no Lean obligation
and adds no theorem.

## What stays open

`TSAN-LOCK-SPIN-QUIETNESS-UNMEASURED` (new; see above). The follow-up itself is
discharged by its first arm: a shape check over `SCHEDULE_FORCING` and
`PTHREAD_BINDING`. The two held rows stay as named guards for their sites.

## Files likely to conflict

`compiler/tests/task_route_tsan.rs` (an additive section before "Enforcement,
half two") and `tests/support/thread_sanitizer.rs` (doc lines on
`SCHEDULE_FORCING`).

## Gates

Scoped card gate `python3 scripts/gate_scope.py --base f1d65b9b5` through the
toolchain env, on head `b9d3c8e1e` (implementation `98cae06ac` plus this
report): **exit 0, 7 steps passed**. Logs are under the worktree's private
`private/gate/`.

| step | exit | counts |
|---|---:|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy-qcore-audit (`rule_switch_entry_points`) | 0 | |
| clippy-qcore-compiler (6 test targets incl. `task_route_tsan`) | 0 | |
| clippy-qcore-core-lib | 0 | |
| python suite | 0 | 938 tests, 0 skipped |
| rust-suite (8 test units) | 0 | 1214 passed, 0 failed, 1 ignored |

Lean: none planned, because `proof/` is unchanged. The test file is
`#![cfg(target_os = "linux")]`, so Windows-target Clippy compiles none of the
change. LLP64 fixture scan over the changed files reports 16 findings, the same
16 `host-include` findings as the base versions of the same two files. No C
fixture file was added.
