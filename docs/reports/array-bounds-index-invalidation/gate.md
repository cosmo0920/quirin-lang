# Gate of ARRAY-BOUNDS-INDEX-INVALIDATION

Measured on commit `4cd118817`; the commit after it changes only this report.
Logs are private to the card's worktree, under its `private/`. Every heavy step
ran through `scripts/gate_slot.py`.

| Command | Exit | Result | Log |
|---|---|---|---|
| `scripts/gate_scope.py --base b3c776287` | 0 | 8 steps passed | `private/gate/gate.json` |
| its Rust suite | 0 | 12,044 passed, 0 failed, 27 ignored, 152 filtered out | `private/gate/rust-suite.log` |
| its Python suite | 0 | 939 tests | `private/gate/python.log` |
| `python3 -m unittest discover -s scripts/tests`, again | 0 | 939 tests | `private/py.log` |
| `scripts/check_lean_audits.py` | 0 | 717 audits | `private/gate/lean.log` |
| clippy 1.100.0, workspace, Linux | 0 | no warning | `private/clippy.log` |
| clippy 1.100.0, workspace, `x86_64-pc-windows-msvc` | 0 | no warning | `private/clippy-windows.log` |
| `scripts/mutants.py` | 0 | 22 of 22 killed | `mutations/` |
| LLP64 fixture scan | 0 | 0 counted | |
| report hygiene, amendments `--check` | 0 | valid | |

The mutants ran before two later edits: a lifetime annotation removed from
`events.rs`, and the rule's enrolment in the adversarial corpus.

Failed on the way, and fixed: three `array_bounds` unit tests (two asserted an
unfounded `Safe`, one had lost sound precision); clippy; and three Python tests,
because rule 11rd was not enrolled and two vector counts were not audited.

Not run: the full and landing gates and the full audit, as the card asks.

## Second step

Measured on commit `0ffe82ffa`, against `e7d03fc67` (main `e1f022803` and two
cards); the commit after it changes only this report.

| Command | Exit | Result | Log |
|---|---|---|---|
| `scripts/gate_scope.py --base e7d03fc67` | 1 | one step failed: the Rust suite | `private/gate/gate.json` |
| its Rust suite | 101 | 12,071 passed, 1 failed, 27 ignored, 152 filtered out | `private/gate/rust-suite.log` |
| its Python suite | 0 | 939 tests | `private/gate/python.log` |
| its Lean audits | 0 | 718 audits | `private/gate/lean.log` |
| clippy 1.100.0, workspace, Linux and `x86_64-pc-windows-msvc` | 0 | no warning | `private/clippy-*.log` |
| `scripts/mutants.py` | 1 | 37 of 38 killed; see below | `mutations/` |
| LLP64 fixture scan | 0 | 0 counted | |
| report hygiene, amendments `--check` | 0 | valid | |

The failure is `slot_move_interior_borrow`,
`chunk_lifecycle_contracts::verdict_lock_matches`: the `contracts_sha256` of its
lock is out of date. This card changes neither that lock nor a provider
contract. `integrate/condvar-destroy` updates the lock in `41d74c055`, after the
tip merged here.

The mutant that survived, `m35-review-unsigned-constant-as-status`, removed a
check that another one makes redundant. The check was deleted and the mutant
replaced by `m35-review-unsigned-status-read-as-signed`, which was run alone and
is killed. The other 37 ran before that deletion and were not run again.

Not run: the full and landing gates and the full audit, as the card asks.

## Third step

Measured on the merge with `7fcbf336f` and the fixes after it. **The scoped gate
has not run**: 226 Rust tests fail on `7fcbf336f` itself, and the coordinator holds
the gate until that base is settled.

| Command | Exit | Result | Log |
|---|---|---|---|
| test binaries of the 8 packages that use the gateway | 101 | 9,938 passed, 225 failed; 224 are the base's, see below | `private/wide/` |
| `array_index_facts`, `array_index_invalidation`, `source_review_unknown_sweep`, after the last edit | 0 | 25 passed | |
| `lake build` and audits, Lean 4.35.0 and 4.37.1 | 0 | 773 audits on each | `private/lean3*-audit.log` |
| clippy 1.100.0, workspace, Linux and `x86_64-pc-windows-msvc` | 0 | no warning | `private/clip.log` |
| `scripts/mutants.py`, in three copies of the tree | 1 | 67 of 72 killed; 5 listed as `SECOND_CHECKS` | `mutations/` |
| Python suite | 0 | 939 tests | `private/python.log` |
| LLP64 fixture scan | 0 | 0 counted | |
| report hygiene, rule documents `--check` | 0 | valid | |

The 224 failures carry the same names as the list of the base's gate, and the same
messages as a run on plain main `5a097ae38`. The two others on that list are in
`qcore-contract`, which was not run. The 225th, `array_index_facts`
`verdict_lock_matches`, is no defect: the fixture was extended while that run was
being built, and the suite passes in the row below it.

The mutants ran while the controls were being completed: a mutant that survived
was run again with a control aimed at it, and `m48`, `m58`, `m59` and `m72` ran on
the last sources. The others were not run again after the last two fixes.

A first Lean 4.37.1 build passed its 16 GB limit: `ExecutionCoverage`,
`GuardCorrelatedCensus` and `LivenessPhases` were built at once. Built one after
the other, they fit.

Not run: the scoped, full and landing gates and the full audit.
