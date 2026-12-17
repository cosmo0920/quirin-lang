# FQ-69 (`W47-CONDVAR-JOIN-RESPAWN-COLLAPSE`): a respawn of a possibly running entry is unresolved

Card **FQ-69** (`W47-CONDVAR-JOIN-RESPAWN-COLLAPSE`, base `f1d65b9b5`).
Source follow-up: W47-FLB-LIB-LIFECYCLE
([report](../archive/waves-40-47/w47-flb-lib-lifecycle/README.md)); triaged by
[FT-2](../ft-2-followup-triage/README.md) (`S`, `gateway`, no dependency).
Gateway rule **10q** amended.

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

The follow-up was open at the base, as stated. In
`crates/qcore-c-gateway/src/condvar_census.rs` the C5 path reader's spawn
arm ran `global.threads.insert(entry, Joined::Live(None))` with no look at
the entry's earlier record, and
`crates/quirin-source-analysis/tests/condvar_join_lifecycle.rs`
`nc_a_double_start_is_refused` asserted that the plain census **discharges**
the double start's `unlink` (`SyncVerdict::Discharged`). Only the declared
lifecycle (L1) refused it.

## What changed

- `crates/qcore-c-gateway/src/condvar_census.rs`: `may_still_run(prior)` is
  new. It is false only for an entry the path never spawned, or one whose
  join returned a checked zero (`Joined::Done(ReadJoin::CheckedSuccess, _)`).
  A live thread, a pending join result and an unchecked, failed or repeated
  join all leave the thread possibly running. When the spawn arm starts an
  entry whose record may still run, it adds this unresolved reason to the
  path: "`E` is spawned again at SITE while a thread of it may still run on
  this path: the reader keys a thread by its entry, so the two would collapse
  into one". It then records the new thread as before. The reason reaches
  the release through `ReleaseSite::unresolved`, so `release_verdict` can no
  longer discharge the release. It can only move a verdict away from
  `Discharged`. Nothing else in the reader changes.
- `crates/quirin-source-analysis/tests/condvar_join_census.rs`: three controls
  on the miniature engine (`respawn_unlink`). See "Controls".
- `crates/quirin-source-analysis/tests/condvar_join_lifecycle.rs`:
  `nc_a_double_start_is_refused`'s plain-census assertion moves from
  `Discharged` to `Unresolved` with the respawn reason. This is the pinned
  expectation that the card intends to move: the soundness fix moves it away
  from `Safe`. The module doc is updated to match. The lifecycle half of the
  test is unchanged (L1 still refuses).
- `proof/QCore/CondvarJoin.lean`: new section `Respawn`.
  `proof/AuditCondvarJoin.lean` audits its 11 theorems.
- `docs/agents/rules/10q.md`: amendment paragraph. `docs/agents/gateway.md`
  is regenerated (`scripts/gen_rule_docs.py`).

## Theorems (`QCore.CondvarJoin`, section `Respawn`)

The model has two sides:
- **The reader.** `RState` keeps a `Slot` per entry (`live`, `pending` or
  `done Evidence`) and the unresolved mark. `rstepWith mark` is the reader's
  step, and `rstep` is `rstepWith true`.
- **The concrete path.** In `CState`, threads are distinct. A spawn starts a
  fresh thread and makes it the entry's latest. A checked join ends the
  entry's latest thread (P-JOIN-IDENTITY). Any other join ends nothing.

`Bounds c r` states that every running thread is its entry's latest, and
that the entry's record says it may still run.

| Theorem | Statement |
|---|---|
| `rstep_unresolved_mono` | the mark is never cleared |
| `rstep_slot_other` | a step changes only its own entry's record |
| `cstep_join_latest`, `cstep_join_running` | a checked join leaves `latest` unchanged and removes the entry's latest thread |
| `bounds_step` | one step keeps `Bounds` on a path the reader leaves unmarked |
| `the_reader_bounds_every_running_thread` | `Bounds` holds over every unmarked run |
| `an_unmarked_all_joined_path_has_no_running_thread` | from the initial state, an unmarked path that records every entry as never spawned or joined with a checked zero has no running thread |
| `the_unmarked_reading_of_a_double_spawn_collapses` | without the mark, `spawn 0; spawn 0; joinChecked 0` reads as joined and unmarked while thread 0 still runs (the defect) |
| `a_double_spawn_never_discharges` | with the mark, the same path is unresolved, and `releaseVerdict [checkedSuccess]` over it is not `discharged` |
| `a_respawn_after_a_checked_join_is_not_marked` | a respawn after a checked join stays unmarked and ends joined |
| `a_respawn_after_an_unchecked_join_is_marked` | a respawn after an unchecked join is marked |

The Lean step builds `QCore.CondvarJoin` and audits `AuditCondvarJoin.lean`
with `-DwarningAsError=true`. All 11 new theorems use only `propext` and
`Quot.sound` (or no axioms), with no `sorry` and no project axiom.

**Binding.** Rule 10q has no decision-vector table. `may_still_run` mirrors
`mayStillRun` constructor for constructor: `Joined::Live` is `live`,
`Joined::Pending` is `pending`, and `Joined::Done(j, _)` is `done`, where
only `ReadJoin::CheckedSuccess` maps to `checkedSuccess`. The census
controls below run the three Lean witness paths through the Rust reader.

## Controls

Each control names the census outcome at the base, measured by running the
same tests with the mark disabled (`if false && may_still_run(...)`; log
`private/m/test-nomark.log`), and at the tip.

| Control | Base | Tip |
|---|---|---|
| `nc_a_second_spawn_of_a_live_entry_is_unresolved` (start, start, checked stop, `unlink`) | `Discharged` | `Unresolved` (respawn reason) |
| `nc_a_respawn_after_an_unchecked_join_is_unresolved` (start, unchecked stop, start, checked stop, `unlink`) | `Discharged` | `Unresolved` (respawn reason) |
| `a_respawn_after_a_checked_join_still_discharges` (start, checked stop, start, checked stop, `unlink`) | `Discharged` | `Discharged` |
| `nc_a_double_start_is_refused`, plain census | `Discharged` | `Unresolved` (respawn reason); the lifecycle half still refuses (L1) |

`cargo test -p quirin-source-analysis --test condvar_join_census --test
condvar_join_lifecycle --test condvar_join_stop_paths` gives 18, 14 and 8
passed, with 0 failed.

## The census at both revisions

[`scripts/census.sh`](scripts/census.sh) runs the rule 10q census example,
plain and under `fluent_bit/lib_engine_thread.qv`, with the W47 census paths
(`src plugins lib/monkey include tests/runtime/in_tail.c '!src/fluent-bit.c'`).
It uses `--thread-sync-module=libc/pthread_sync.qv` and runs over four
trees:
- `fixed`: the `90978ac6` export (the fixed test);
- `previous`: `90978ac6~1` (`cb8d69ffc`, the previous test, blob-identical
  to `046accf6`'s `in_tail.c`);
- `pin`: the `da48bebb` pin;
- `system`: the `046accf6` prepared clone.

The trees come from `git archive` of the read-only Fluent Bit checkout. The
base binary was built before any edit, and the tip binary from the change.
[`scripts/compare.py`](scripts/compare.py) writes
[`census-compare.json`](census-compare.json). Input hashes are in
[`inputs.sha256`](inputs.sha256).

| Tree | Mode | Release tally (base = tip) | Rows changed | Verdict moves | Sites |
|---|---|---|---|---|---|
| fixed | plain | 97 discharged, 134 not discharged | 22 | none (`not discharged` → `not discharged`) | identical |
| fixed | lifecycle | 97, 121 | 0 (byte-identical) | none | identical |
| previous | plain | 97, 131 | 22 | none | identical |
| previous | lifecycle | 97, 118 | 0 (byte-identical) | none | identical |
| system | plain | 97, 131 | 22 | none | identical |
| system | lifecycle | 97, 118 | 0 (byte-identical) | none | identical |
| pin | plain | 3 discharged, 67 unresolved | 0 (byte-identical) | none | identical |
| pin | lifecycle | 3, 67 | 0 (byte-identical) | none | identical |

In each plain tree the 22 changed rows are the releases of `flb_test_db` (5),
`flb_test_db_compare_filename` (6) and `flb_test_db_delete_stale_file` (11).
Each gains one reason: "`flb_lib_worker` is spawned again at
src/flb_lib.c:969". These tests start an engine and stop it with
`flb_stop`'s result dropped, which leaves the record unchecked or repeated.
They then destroy the context, create a second one and start it again. A
second spawn over a record the reader cannot show ended is exactly what the
mark covers. Every one of these rows was already `not discharged` by a
failing path (no join, or a repeated join), so no verdict moves.

**Production.** The audit's sync pre-pass (`crates/qcore-audit/src/sync_prepass.rs`)
reads the census plain, over a target's compile-database files, and consumes
only `Census::site_decisions`. A release reading reaches a site only through
a destroy that is decided after a join (`Phase::AfterJoin`). C5 roots are
`TEST_LIST` test functions only, and the mark can only turn such a site from
discharged to unresolved. `TEST_LIST` occurs nowhere in `src`, `plugins` or
`lib` at the pin. The `046accf6` production compile database does list 96
`tests/internal` units, which carry `TEST_LIST` roots, so
[`scripts/census-internal.sh`](scripts/census-internal.sh) runs the plain
census over `src plugins lib include tests/internal` at the pin and at the
`046accf6` clone, base against tip: see "The internal-test census" below. No
production audit was run.

## The internal-test census

[`scripts/census-internal.sh`](scripts/census-internal.sh) runs the plain
census over `src plugins lib include tests/internal '!src/fluent-bit.c'`,
which takes in the `tests/internal` `TEST_LIST` roots that the production
compile database lists. The base and tip outputs are **byte-identical** at
both trees, so no release or site moves, and the production pre-pass has no
reading for the change to move:

| Tree | Releases | Release tally (base = tip) | sha256 (base = tip), first 16 hex digits |
|---|---|---|---|
| `da48bebb` pin | 243 | 28 discharged, 17 not discharged, 198 unresolved | `552f2bfe0715a01a` |
| `046accf6` clone | 221 | 63 discharged, 56 not discharged, 102 unresolved | `7991a20bd01e3a1f` |

## Findings

- **The lifecycle census lacks 13 releases.** At `90978ac6`, `90978ac6~1`
  and `046accf6`, 13 releases that the plain census records are missing
  under `--lifecycle-module`. They are all in the same three db tests, after
  the first context's `flb_destroy`:
  - `flb_test_db` :2848, :2862, :2876, :2890;
  - `flb_test_db_compare_filename` :3175, :3204, :3211, :3225;
  - `flb_test_db_delete_stale_file` :2990, :3019, :3034, :3061, :3078.

  The lifecycle census's release denominator is therefore smaller than the
  plain one (218 against 231 at `fixed`). The cause is not determined here.
  This is out of scope, registered as
  `W47-LIFECYCLE-CENSUS-RELEASES-AFTER-DESTROY` (see
  `census-compare.json`, `*.plain_only_releases`).
- The mark is conservative for an unchecked first join that
  `join_succeeds` would admit at the release (P-POSIX-JOIN). The respawn
  happens before that decision, so it is marked. This costs precision only.
  No measured row depends on it, because all 22 were already not discharged.

## What stays open

Nothing of `W47-CONDVAR-JOIN-RESPAWN-COLLAPSE`: the amendments retire it. A
per-spawn-site identity, the precise alternative that the follow-up names,
is not needed for soundness and is not implemented.

## Files likely to conflict

`crates/qcore-c-gateway/src/condvar_census.rs` (spawn arm and one new helper),
`crates/quirin-source-analysis/tests/condvar_join_census.rs`,
`crates/quirin-source-analysis/tests/condvar_join_lifecycle.rs`,
`proof/QCore/CondvarJoin.lean` (appended section),
`proof/AuditCondvarJoin.lean` (appended lines), `docs/agents/rules/10q.md`
(appended amendment), and the generated `docs/agents/gateway.md` and
`docs/reports/INDEX.md`.

## Gate

See [gate.md](gate.md). The scoped gate (`scripts/gate_scope.py --base
f1d65b9b5`) exited 1:
- every step but rust-suite exited 0;
- the rust-suite ran 801 units, with 11519 passed and **2 failed**. Both
  failures are in `crates/qcore-audit`'s c99 dialect tests, which still
  expect `-std=c99` to be refused. The base commit `f1d65b9b5` admitted c99
  without updating them. This card does not touch that crate. The failures
  are recorded as a finding and are not fixed here.

`check_lean_audits.py` passed 693 audits. The Windows-target clippy passed.
