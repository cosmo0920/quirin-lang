# FQ-62 (`PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE`): the parallel audit row records its calls under its own lock

Card **FQ-62** (`PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE`, base `04699617c`,
measured tip `2d3eb2e00`). Source follow-up: MUTEX-SHARE-CROSS-ARMS
([report](../archive/language-and-tooling/mutex-share-cross-arms/README.md) §9);
triaged by [FT-1](../ft-1-followup-triage/README.md) (`S`, `tooling`, no
dependency).

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

At the base, `scripts/tests/test_check_lean_audits.py::ParallelAuditTests::test_every_audit_runs_once_with_the_sequential_command`
still read `unittest.mock`'s `call_args_list` after `check_audits` ran the
patched `run_step` from a four-worker `ThreadPoolExecutor`. The follow-up was
open as stated. Constraint 16 (docs/agents/rules/16.md) lists no Python row.

## The recorded hypothesis, tested

The follow-up names a hypothesis, not a measurement: `call_args_list` is not
thread-safe, so concurrent recording could corrupt the list. Measured on the
host's Python 3.14.4 (GIL enabled), it does not hold:

- **Source.** `unittest.mock.CallableMixin._increment_mock_call` appends to
  `call_args_list` and sets `call_count` under the class-wide
  `NonCallableMock._lock`; `mock_calls` relies on `list.append`, which is atomic.
- **Direct stress** (`scripts/mockstress.py`): 300 trials of 8 threads × 500
  calls on one `MagicMock(return_value=0.0)` with `sys.setswitchinterval(1e-6)`
  (1,200,000 concurrent recordings). **0 of 300** trials lost, duplicated or
  reordered-out a call (`call_args_list`, `call_count` and `mock_calls` all
  exact).
- **Thread leak between tests** (`scripts/leak.py`), a second candidate: a pool
  worker of an earlier test still calling the patched `run_step`. Ten
  repetitions of every `ParallelAuditTests` test, checking live threads after
  each: **none** survived, no test failed.

## Reproduction under deliberate load (base `04699617c`)

| Load | Runs | Red |
|---|---|---|
| none: the row repeated in one process (`scripts/repro.py`) | 2,000 | 0 |
| none, `setswitchinterval(1e-6)` | 2,000 | 0 |
| a cold `cargo test --workspace --no-run` in this worktree (the recorded condition; load1 rose to ≈19 on 32 CPUs): whole module, one process per run (`scripts/discover_loop.sh`) | 40 | 0 |
| the same cargo build: the row repeated in one process | 3,000 | 0 |
| 64 CPU-bound processes on 32 CPUs (`scripts/burn.sh`, load1 up to ≈36): full `python3 -m unittest discover` in `scripts/tests` | 1 (938 tests, 294 s) | 0 |
| the same burners: whole module per process | 15 | 0 |
| the same burners: the row repeated in one process | 3,000 | 0 |

**Not reproduced.** The single red recorded in wave 35 kept no failure text,
so its mechanism cannot be recovered from the record. The row is therefore
**not** added to constraint 16's inventory: that list holds rows measured
load-sensitive, and this one measured 0 red in 10,056 runs of the row across both load
shapes. This follows the constraint's own precedent of repairing or measuring
rather than listing.

## What changed

- `scripts/tests/test_check_lean_audits.py` (test only):
  - `RecordingRunStep`, a `run_step` stand-in that appends `(command, kwargs,
    thread id)` to a list under its own `threading.Lock` and returns `0.0`.
    The row no longer depends on how any `unittest.mock` version guards its
    call list (Python before 3.13 updated `call_count` without a lock, and a
    free-threaded build changes the atomicity argument).
  - `surviving_pool_workers()`; the row asserts it is empty before reading the
    record, so a worker that outlived `check_audits` fails here with its name
    rather than as a miscount.
  - The row asserts no audit ran on the test thread, so it can no longer pass
    through the sequential path (`jobs` stays 4; the worker count was not
    lowered).
  - Every assertion prints the whole record on red, so a future red names its
    calls and threads instead of leaving only "red once".
- Nothing changed under `crates/*/src`, `compiler/src`, `scripts/*.py` or
  `proof/`. No Lean change: no semantic rule moved.

## Controls

`scripts/mutants.sh` copies the runner and the test to a scratch tree, applies
one mutation to `scripts/check_lean_audits.py`, and runs the row:

| Runner mutant | Row at tip |
|---|---|
| none | green |
| sequential path (`if jobs > 1:` → `if False:`) | **red**: an audit ran on the test thread (the record is printed) |
| audit 2 submitted twice | **red**: command list differs (Audit2 twice) |
| `pool.shutdown(...)` removed | **red**: four `ThreadPoolExecutor-0_*` workers survive |

At tip, under the same 64 burners (load1 up to ≈80 with other host work): the
module 15 of 15 green, the row 3,000 of 3,000 green, and 3,000 of 3,000 green
with `setswitchinterval(1e-6)`.

## Verdict movement

None. Test-only change: no lock, vector, digest, pinned expectation or
verdict moved.

## What stays open

Nothing for this follow-up. It is retired: the recorded hypothesis is refuted
by source and measurement, the row is not reproducible under the recorded load
or a heavier one, and the assertion is now thread-safe by construction and
self-describing if it ever goes red again.

## Findings

- The recorded mechanism (mock list corruption) is not possible on the host's
  Python; the wave-35 red remains unexplained because its failure text was not
  kept. The new record-on-red messages close that gap for this row.

## Files likely to conflict

`scripts/tests/test_check_lean_audits.py` (two helpers before `RunnerTests`,
and the body of the one row), and the generated `docs/reports/INDEX.md`.

## Gates

| Command | Exit | Notes |
|---|---|---|
| `python3 -m unittest test_check_lean_audits` (`scripts/tests`) | 0 | 40 tests |
| `scripts/mutants.sh` | as tabled | 1 green control, 3 red mutants |
| `apply_amendments.py integration-amendments.json --check` | 0 | retires `PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE` |
| `check_report_hygiene.py` | 0 | |
| scoped gate `gate_scope.py --base 04699617c` on `c4b1d23f4` | 0 | 5 steps passed: submodules; `cargo fmt --check`; clippy `quirin-audit-plugin-measure` test targets; Python `unittest discover` **938 tests OK** (246 s); rust-suite 7 units (`quirin-audit-plugin-measure` tests), **34 passed, 0 failed** (700 s including about 11 min waiting for the audit slots). Lean was not planned, because `proof/` is unchanged. Logs: `private/gate/` (worktree-private). |
| LLP64 fixture scan over the changed paths | 0 | 0 counted, 0 found (no C fixture) |
