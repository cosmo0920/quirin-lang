# FIX-SCALAR-FLAG-LOOP-REPLAY: rule 84's replay applies the scalar-flag correlation

Regression fix for `fa88eb594` ("track nonzero scalar-flag correlation across
loops and break"). Base `482b74789`. It amends gateway rule **84**. It
discharges the follow-up `FQ78-SCALAR-FLAG-LOOP-REPLAY-ASSERT`, which the
unlanded card FQ-78 registers. This card does not retire that entry, because
it is not in the ledger yet. Nothing here is a validated `Unsafe` or an
upstream defect claim.

## Root cause

Rule 84 (`legacy_joined_leak_witness.rs`) rests on premise P3: the replay is
the work list. `Replay::step` re-runs every node's transfer and edge
refinements from the settled states. `settle` asserts, under
`debug_assertions`, that the uncut replay reproduces the settled states.

`fa88eb594` added two hooks to the custody work list
(`analyze_cfg_with_entry_collected`) and its exit pass, but not to the
replay:

- `update_nonzero_scalar_flags` after the transfer. It maintains
  `AbstractState::nonzero_scalars` and `site_nonzero_flags`.
- `refine_nonzero_flag_edge` on each edge, between the CB-2 correlated-guard
  refinement and `refine_edge`.

Both new fields take part in `AbstractState` equality and in the join, so
any function whose body writes a non-zero constant to a tracked scalar
diverges. In `contextual_recursion`'s `n = 7;` row, the first divergent node
is node 0: the settled state has `nonzero_scalars = {"n"}` and the replay's
is empty.

The assertion fired wherever such a function also had a rule 84 candidate (a
marked exit beside an `Unknown` or `Pending` leaf). That made the seven
reported tests fail. In a release build the assertion is skipped, and `settle`
published or withdrew leak reports from restricted replays that had lost the
correlation, which the work list never computed.

The parent commit `bf3bc6e91` had already left one more hook unmirrored, with
no fixture exposing it: `refused_operands::apply_interior`, which extends
`unresolved_interior`. It is part of the same equality, so the replay now
applies it too.

## Which commit introduces it

`fa88eb594` introduces the failure. Cards disagreed about this. FQ-78 and
FQ-79 reported that the seven tests pass at `892c0d37b` and `bf3bc6e91`.
FQ-77 reported that they fail at both `892c0d37b` and `fa88eb594`, on
`git archive` trees. This card checked in proper worktrees
(`git worktree add --detach`, submodule initialised, sources built from that
worktree):

| Revision | Seven tests | Evidence |
|---|---|---|
| `892c0d37b` | all pass (9, 14, 5, 15, 23, 22; exit 0) | isolated target dir, full build of that tree (1 min 11 s) |
| `bf3bc6e91` | all pass (exit 0) | full rebuild of that tree's crates (1 min 44 s) |
| `482b74789` (contains `fa88eb594`) | fail at the P3 assertion | this worktree before the fix |

`fa88eb594` has only one parent, `bf3bc6e91`, and `bf3bc6e91`'s only parent
is `892c0d37b`. Instrumenting the base showed the first divergent node
differing only in `nonzero_scalars`, a field `fa88eb594` adds; `892c0d37b`'s
tree has no occurrence of it. So `892c0d37b` cannot fail this way.

FQ-77's `892c0d37b` failure is a build artifact, not an environment
dependence. Its log shows `qcore-c-gateway` rebuilding in 0.67 s, and then
it runs `contextual_recursion-ed22b6f8058a8d6f`, the same executable hash as
its `fa88eb594` run in the same shared `target-at/`. Test executable hashes
here do not depend on the source path: this card's base, parent and
`892c0d37b` builds all produced `contextual_recursion-a3c2f6547648c76f`.
`git archive` stamps the extracted files with the commit time, which is
older than the outputs of the `fa88eb594` build. Cargo's mtime freshness
check therefore kept those outputs, and the `892c0d37b` run executed
`fa88eb594` code. That agrees with the fq16 and fq17 full gates (0 failures).

## Fix

`crates/qcore-c-gateway/src/legacy_joined_leak_witness.rs`:

- `Replay::step` now does what the work list does, in the work list's order:
  - it reads `before_nonzero` and `handed_interior` from the post-shift
    state;
  - it calls `update_nonzero_scalar_flags` right after `transfer`;
  - it calls `refused_operands::apply_interior` after
    `refused_operands::apply`;
  - it calls `refine_nonzero_flag_edge` after the correlated-guard
    refinement on each edge.
- `settle` now checks P3 in every build:
  `let agrees = replay.fixed_point(None) == settled`. Under
  `debug_assertions` a disagreement still panics. Otherwise it withdraws every
  candidate (`settle` returns before deciding any). A candidate is always
  beside an `Unknown` or `Pending` leaf, so a withdrawal leaves the row at
  least `Pending`, and in practice `Unknown`, never `Safe`. It is never an
  unvalidated `Unsafe` built from a state that does not match the work list.
  The cost is one extra uncut fixed point, only in functions that have a
  candidate. Debug builds already paid it.

`docs/agents/rules/84.md` (regenerated into `docs/agents/gateway.md`) states
the every-build check and its withdrawal.

`fa88eb594`'s improvement is kept. The work list is unchanged, and
`slot_move_interior_borrow` (which includes its `inout_realloc_slot` tests)
passes 47 of 47.

## Verdict movement

No pinned verdict moves. The seven previously failing tests pass with their
recorded expectations (below). `relational_postconditions` alone takes about
130 s in a debug build, as it did before. The new suite pins two rows that
panicked before the fix (debug build). Both are `Unknown` after it, because
the member store is refused. In a release build before the fix, these rows'
candidates were settled from the divergent replay. This card did not measure
what that produced.

## Tests

New locked suite `crates/qcore-c-gateway/tests/scalar_flag_loop_replay.rs`,
locked by `tests/locks/scalar_flag_loop_replay.verdicts.lock` (6 cases,
written by `scripts/gateway_verdicts.py sync`):

| Case | Before fix (debug) | After |
|---|---|---|
| `for_member_store_flag_break` | panic (P3 assertion) | `Unknown` |
| `for_member_store_flag_break_release` | panic (P3 assertion) | `Unknown` |
| `for_member_store` (reported minimal form) | `Unknown` | `Unknown` |
| `for_pointer_member_store` | `Unknown` | `Unknown` |
| `flag_break_leak` (control: genuine leak) | `Unsafe` | `Unsafe` |
| `nonzero_counter_release` (control) | `Safe` | `Safe` |

The before-fix column comes from running the suite with only
`legacy_joined_leak_witness.rs` reverted to base. The brief's minimal form,
`for (loc.slot = h; n > 0; n--)`, does not panic at base in this harness. The
panic needs a flag set non-zero and broken out on beside the member store.
The card's original reproducer presumably had more context than the brief
quotes.

The seven tests that failed at `fa88eb594` and the base, run directly
through `scripts/gate_slot.py build` after the fix:

| Test | Result |
|---|---|
| `qcore-c-gateway` `contextual_recursion` (2 tests; binary 14/14) | pass |
| `handoff_direct_call` (binary 5/5) | pass |
| `nullable_lazy_constructor::the_other_shapes_stay_refused_without_a_leak` (binary 15/15) | pass |
| `parenthesised_callee` (binary 23/23) | pass |
| `relational_postconditions` (binary 22/22) | pass |
| `qcore-audit` `no_build_cli::the_call_boundary_acceptance_fixtures_read_as_recorded` (binary 9/9) | pass |

`cargo test --no-fail-fast -p qcore-c-gateway` (same lane, after the fix):
exit 0, 372 libtest summaries, 5297 passed, 0 failed, 13 ignored.

Confirmed at the parent `bf3bc6e91` (a detached temporary worktree, since
removed): the same six binaries all pass (9, 14, 5, 15, 23, 22 tests), exit 0.

## Lean

None is needed. The work list and the rule's decision are unchanged. The
replay now computes what P3 already assumed it computes. The every-build
check only withdraws, which is `publishes true false = false`. That case is
already a row of `PUBLISH_VECTORS`, which is shared with
`QCore.SettledLeakJoined.publishVectors`. `fa88eb594`'s own correlation
(`site_nonzero_flags`, `refine_nonzero_flag_edge`) has no Lean model. This
card does not change it, and it records that as a follow-on below rather
than closing it.

## Gate

Scoped card gate, run with `sh <abs>/private/toolchain/env.sh python3
scripts/gate_scope.py --base 482b74789 --out private/gate` on tip
`1a06f61f2`. That tip carries the code of `c2447499e`; the later commits
change only docs. Exit 0, 7 steps passed. The record is
[`gate/gate.json`](gate/gate.json), and the Clang recording sits beside it.
The diff reaches `qcore-c-gateway` as a whole, so the rust suite is the
whole suite.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy | 0 | |
| python | 0 | 938 tests, 0 skipped |
| rust-suite | 0 | 803 units, 849 summaries; 11563 passed, 0 failed, 27 ignored (2530 s) |
| probe-reevaluation_probe | 0 | |
| probe-reevaluation_followup | 0 | |
| lean | not selected | no `proof/` change |

Two earlier attempts are discarded as validation evidence. Their logs are
kept under `private/` in the worktree:

- Attempt 1 refused at once because the out directory already existed.
- Attempt 2 failed rust-suite and both probes with E0464 (duplicate
  `.rlib`/`.so` candidates). Its `target/` was left in a bad state after the
  card built `bf3bc6e91` into this worktree's shared `target/` to confirm the
  parent. The card deleted its own `target/` and reran.

## Follow-ons

- `LEAK-WITNESS-CENSUS-REPLAY-DRIFT` (registered): the leak-witness census
  (`legacy_leak_witness.rs`, behind the `indirect-census` feature) re-runs
  the work list "exactly", but it lacks `update_nonzero_scalar_flags`,
  `refine_nonzero_flag_edge`, `apply_interior` and the descriptor-cell
  `refine_protocol`. It is a measurement and decides no verdict.
- `SCALAR-FLAG-ACQUIRE-BEFORE-FLAG-WRITE` (registered): a probe shape
  `void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1;
  break; } } if (found) k_free(h);` reads as `Unsafe`, `Leak@0`, with or
  without this fix. `update_nonzero_scalar_flags` records a site's flags from
  the state before its acquisition, so a flag written after the acquisition
  on the same path is never correlated. That is a provisional `Unsafe`. Its
  status at `bf3bc6e91` was not measured.
- Not a registered follow-up: no fixture drives the release-build withdrawal
  arm of `settle`, because tests run with `debug_assertions`, where a
  disagreement panics first. Its reachability is the P3 check itself.
- `fa88eb594`'s correlation has no Lean model (see Lean above). It is left to
  the integrator, who can register it against that commit.
