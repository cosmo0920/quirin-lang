# FQ-84: VERIFIER-HOST-EARLY-ARM-OVERLOAD

Card FQ-84, base `482b74789`, branch `card/fq-84-verifier-host-early-arm-overload`.
Discharges `VERIFIER-HOST-EARLY-ARM-OVERLOAD`
([source](../verifier-host-control-budget/README.md) §5).

**Increment.** The first arm of
`closed_input_does_not_mask_descendant_timeout_or_accept_a_partial_request`
(`crates/qcore-verifier-host/tests/standalone_host.rs`) no longer asserts a
fixed `start.elapsed() < 1 s`. It asserts bounds derived from the declared
budget (40 ms) and the descendant's declared lifetime (300 ms), over the
interval the budget governs, plus a causal check that load cannot move. Test
file only; no `src`, verdict, lock or Lean change.

## 1. The gap was still open at base

At `482b74789` the guard read `assert!(start.elapsed() < Duration::from_secs(1));`
(line 193). The follow-up is current; constraint 16 still listed the guard as
the sixth row's load-sensitive part.

## 2. Where the second went

`start` is taken before `provider.verify(&request)`, and `verify` encodes the
8 MiB request into a frame before `verify_process` starts its execution record
(`crates/qcore-verifier-host/src/lib.rs`, `started` at the top of
`verify_process`; the deadline itself starts just before `spawn`, line ~1883).
Encoding is host work outside the declared budget and, in the unoptimised test
build, CPU-bound.

Measured on an instrumented base binary (the guard replaced by a print of the
caller's elapsed time, the record's `wall_time_ms`, and whether the descendant's
marker existed at return; the script also wrote a `started.marker` as its first
command). 32-CPU host, 96 added busy-loop spinners
([`scripts/load_probe.py`](scripts/load_probe.py),
[`base-instrumented-load.log`](base-instrumented-load.log)):

| load1 | caller elapsed | record `wall_time_ms` | marker at return |
|---|---|---|---|
| ~9.5 (ambient, 6 reps) | 143–149 ms | 40–41 ms | absent |
| 52–93 (10 reps) | 429–1,221 ms; **4 of 10 over 1 s** | **40 ms every rep** | absent |

So the whole overrun is outside the budget: the execution itself held at the
budget while the encoding grew with load. This is constraint 16's shape, and
the reason the retired guard was sensitive at the *top* of the range.

## 3. The guard now

```rust
assert!(!package.join("descendant.marker").exists());          // at return
let record = provider.last_execution().unwrap();
assert_eq!(record.outcome, ProcessOutcome::WallClockTimeout);
assert!(budget_ms <= record.wall_time_ms
    && u128::from(record.wall_time_ms) <= observed.as_millis()
    && record.wall_time_ms < descendant_ms);
```

- **Marker absent at return** — causal: the descendant writes its marker before
  it exits, so a host that waited for it anywhere before returning finds it. It
  covers the caller-side interval the record does not.
- **`budget ≤ wall_time_ms`** — the deadline did not fire before the declared
  budget (new; the retired guard had no lower bound).
- **`wall_time_ms ≤ observed`** — the host's record fits inside the caller's own
  observation, so a host misreporting its own time cannot satisfy the bound.
- **`wall_time_ms < descendant lifetime`** — the execution the budget governs
  ended before the descendant could. `descendant_ms` is the fixture's declared
  figure, now a named value that also builds the script's `sleep` and the later
  wait; `budget_ms < descendant_ms` is asserted.

Over what the budget governs the upper bound is 300 ms, tighter than the retired
second; nothing was raised or deleted. The existing post-wait check (marker
still absent after the descendant's lifetime plus 50 ms) is unchanged.

## 4. Controls

| control | base | tip |
|---|---|---|
| ambient load, whole binary (3 tests) | pass | pass (3 passed) |
| 96 spinners, load1 104–137, 12 reps ([`tip-load.log`](tip-load.log)) | 4 of 10 would-fail at 52–93 (§2) | **12 of 12 pass** |
| mutation `late-at-deadline` (host sleeps 500 ms before returning `Timeout`) | survives at ambient (≈145 + 500 ms < 1 s; arithmetic from §2, not run) | **killed** (marker present at return) |
| mutation `early-deadline` (deadline at a quarter of the budget) | survives (no lower bound) | **killed** (`record 10 ms`, budget 40 ms) |

Mutation harness: [`scripts/mutation_controls.py`](scripts/mutation_controls.py)
(rewrites `lib.rs`, builds through `gate_slot.py build`, runs the arm, restores
the bytes and asserts the SHA-256). Logs:
[`mutation-logs/`](mutation-logs/). The tip binary was rebuilt from the restored
source before the load run.

## 5. Findings

- **The arm can be vacuous under load.** In rep 9 of the base load run the
  provider shell had not written `started.marker` (its first command) when the
  40 ms deadline killed its group: the descendant was never created, and the arm
  asserted nothing about descendants. The test still passes (the outcome is a
  timeout either way), so a load-dependent fraction of runs does not exercise the
  arm's subject. 1 of 10 at load ≈93. Registered as
  `VERIFIER-HOST-EARLY-ARM-VACUOUS-UNDER-LOAD`; not fixed here (fixing it
  without a new load-sensitive refusal is a design question).
- `STANDALONE-HOST-CLOSED-INPUT-LOAD`'s premise (the one-second bound) no longer
  exists; it is amended with this card's measurement rather than retired, since
  its recorded full-gate red at load ≈40 did not name the failing assertion.

## 6. Open

- `HOST-ROW-STARVATION-DESCRIPTION` (quiet-host measurement) and the row's other
  arms are untouched, so the row stays on constraint 16's list.
- `VERIFIER-HOST-CONTROL-MARGIN-UNPINNED` (the large-response control's margin)
  is a different arm and stays open.

## 7. Files likely to conflict

`crates/qcore-verifier-host/tests/standalone_host.rs` (first arm only),
`docs/agents/rules/16.md` and generated `docs/agents/providers.md` (one appended
paragraph inside constraint 16), `docs/reports/INDEX.md` (generated).

## 8. Gate

Scoped card gate, `scripts/gate_scope.py --base 482b74789` on tip `e037e5331`
(9 steps; no Lean step planned, no Lean change; logs under the worktree's
`private/gate/`):

| step | exit | counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (5 packages, scoped targets) | 0 | |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests OK |
| rust-suite (12 targets) | 0 | 65 passed / 0 failed / 0 ignored; `standalone_host` 3 passed |
| Windows Clippy (`--target x86_64-pc-windows-msvc -p qcore-verifier-host --all-targets`) | 0 | run separately |
| LLP64 fixture scan over the diff | 0 | 0 counted, 0 found |
| `apply_amendments.py --check` | 0 | |
| `check_report_hygiene.py`, `gen_rule_docs.py --check` | 0 | |

None of the seven pre-existing failures from main's `fa88eb594` is in this
scoped plan; none was hit.
