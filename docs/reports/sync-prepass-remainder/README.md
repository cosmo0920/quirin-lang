# SYNC-PREPASS-WALL-TIME (remainder): a cut path run settles no site

Base `9cf85bf70`. Gateway rule **10q** amended. The sync pre-pass has no speed
problem left (24.2 s of 2,709.7 s, re-timed on `8632e6a7f`); this card asks
whether the budgets that made it fast (`5bf862897`) can settle a site.

**They could.** A truncated run could leave a refusing path out and let another
root's checked join admit the site. It is fixed. On Fluent Bit `1a9b0d532` no
admitted pair and no site decision moves, so no audit report byte is expected
to move; the full audit was not rerun.

## Increment paragraph

The `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## The defect

The C5 path reader marked the states it **kept** after a cut. The state that
refuses a release can be one it dropped, or one whose statement it skipped.
Then that root had no reading of the release. The adapter joins a `destroy`'s
readings over every root, so the remaining roots settled it.

| Where a run loses paths | Before | Now |
|---|---|---|
| step budget reaches 0 (`stmt`) | later statements skipped, states marked; releases in them had no row | every release and lifecycle call the root reaches is unresolved |
| `cap`, `cap_returns`, `cap_exits`, distinct-state cap (normal, break, continue, return, function-exit sets) | kept states marked, dropped ones gone | same |
| a callee not entered: unread body, recursion, more than eight frames | state marked, releases under the callee had no row | those releases are unresolved |
| a spawned entry's run | a dropped exit was gone; a kept unmarked exit could read as joined | the exit carries the cut's reason |
| a lifecycle clause check | L7 could be in force on the returns that were kept | every returned state carries the reason |
| lifecycle calls on a root | states before the call could be missing | the call is undetermined |

`exit`/`abort` arms, excluded null arms and `may_thread` callees are not cuts.

The controls reproduce the admission: with `close_run` removed, two roots that
reach one `pthread_cond_destroy`, one joined and one cut by its step budget,
read `Discharged` where the complete reading refuses.

## What changed

- `crates/qcore-c-gateway/src/condvar_census.rs`: `PathBudgets`,
  `read_program_budgeted`, `RunCut`, `CutCounts`, `C5::close_run` (with
  `leave_open`, `open_release`, `skip`); the distinct-state cap now applies with
  lifecycle roles too.
- `condvar_census/lifecycle.rs`: a cut clause run marks every state it returns;
  the runs of one scenario group share one step budget.
- `crates/quirin-source-analysis`: `census_budgeted`; a call with an unresolved
  reading is undetermined; the `condvar_path_budgets` example.
- `crates/qcore-audit`: `SyncPrepass::path_cuts`, a progress note, a line on the
  verbose console, the `sync_prepass_run` example.
- `proof/QCore/CondvarJoin.lean`, section `Budgets`; six theorems audited in
  `AuditCondvarJoin.lean`, and the two generated vector theorems.

## Which runs are cut

Full database, 1,391 files, 569 test roots. Names, dropped-state counts and
the new rows are in [cuts-1a9b0d532.json](cuts-1a9b0d532.json).

- **367 test roots** and **3 spawned entries** exhaust the step budget.
- 7 of those roots also drop states at the 4,096 cap.
- The entries are `mk_lib_worker`, `update_pod_service_map` and
  `codec_worker_run`.

## Before and after

| Program | Mode | Release rows | Verdicts that move | Sites and admitted pairs |
|---|---|---|---|---|
| `1a9b0d532` database | plain (the audit's) | 147 -> 407; the 260 new are unresolved | none | identical (125 sites, 11 pairs) |
| `1a9b0d532` database | lifecycle | 147 -> 407, same | none; clauses identical | identical |
| `046accf6`, W47 paths | plain | 228 -> 228 | none (byte-identical) | identical |
| `046accf6`, W47 paths | lifecycle | 215 -> 228; the 13 new are unresolved | 3, below | identical |
| `046accf6`, `tests/internal` | plain | 221 -> 284; the 63 new are unresolved | 1, below | identical |

Every row that moves goes from discharged to unresolved:

- lifecycle mode, step budget: the first `unlink` of `flb_test_db`
  (`tests/runtime/in_tail.c:2700`), `flb_test_db_delete_stale_file` (:2824) and
  `flb_test_db_compare_filename` (:3009). The complete reading discharges these
  three, so this is lost precision: a cut opens the whole root, including
  releases before the cut. No production verdict reads this mode.
- `tests/internal`, frame limit: `test_dlq_disabled_no_copy` at
  `lib/chunkio/src/cio_file_unix.c:466`, reached again under a callee the run
  does not enter.

None of the 18 `pthread_cond_destroy` sites in the database is admitted at
either revision, which is why the defect was not visible in a run.

## Fidelity against larger budgets

**A complete reading of the full database was not obtained.** Under a 32 GiB
cap, with no step or path budget, it was stopped at its 9 min wall limit, still
unfinished. The unbudgeted 1,325-entry cut stopped the same way (9 min), and the
1,307- and 1,315-entry cuts at 50 s: two spawned entries alone do not finish.
What was observed:

| Budget (steps) | Cut runs | Release rows, base code | Time | Peak RSS |
|---|---|---|---|---|
| 200,000 (production) | 370 | 147 | 14.9 s | 997,144 KiB |
| 1,000,000 | 332 | 156 | 37.1 s | 1,242,632 KiB |
| 5,000,000 | 284 | 199 | 138.6 s | 1,550,064 KiB |

- Sites and admitted pairs are identical at production and 5,000,000 steps.
- The 52 rows that a larger budget finds are all among the fixed reading's 260.
- 85 test roots are cut at production and complete at 5,000,000 steps. Their 16
  releases are unresolved in both; one had no row at the base.
- `046accf6` in lifecycle mode reads every test root completely at 2,000,000
  steps. The fixed production reading admits nothing it does not. **It refuses
  all 13 releases for which the base reading had no row.**

The one-sided property therefore rests on the code and the theorem, not on an
observed identity over the full database.

## Lean

A root is a list of statements over path states; the budgeted run stops at zero
steps, keeps a prefix of a full set, and may not enter a statement.

| Theorem | Statement |
|---|---|
| `an_uncut_run_is_the_complete_reading` | a run not marked cut equals the complete reading |
| `a_budgeted_run_records_only_what_the_complete_one_does` | recorded evidence is in the complete reading |
| `a_cut_run_never_discharges` | a site with a cut run is not discharged |
| `a_cut_reading_admits_only_what_the_complete_reading_admits` | over any roots, an admission under a budget is an admission of the complete reading |
| `forgetting_the_cut_admits_a_refused_site` | without the mark, each limit admits a site the complete reading refuses |

`completeSeen_mono` is a lemma. The 12 rows of
`condvar_path_budgets.vectors.json` bind `controlVerdict` to the Rust census on
C fixtures. Not modelled: that the Rust enumeration covers every site a run
could reach (trust boundary 28).

## Controls

`tests/condvar_path_budgets.rs` (4) and
`no_path_budget_strengthens_the_lifecycle` sweep small budgets and compare with
the complete reading. [`scripts/mutations.py`](scripts/mutations.py) removes
each of eight parts of the handling; each is caught
([mutations.log](mutations.log)).

## Memory

Measured alone (`sync_prepass_run`, both censuses, full database): **998,592
KiB** peak, 25.8 s. The 11,006,416 KiB of the full run is not this phase's.

New states come only from charged statements: each state entering a statement
costs a step and leaves a small constant number of states. So one run holds
O(steps) states, whose size is bounded by the program's threads, locals and
reasons, and at most eight runs are live. Two configurations escaped that, both
with lifecycle roles only (never the audit): the call-step state set had no cap,
and a clause check gave each stop run a fresh budget, so a group could take the
product of its state sets. Both are bounded now, fail-closed.

## Findings

- **`CONDVAR-RETAINER-PATHS`** (soundness, not fixed here). `RETAINING_CODE`
  names relative paths, but the pre-pass passes absolute ones, so it matches no
  file. A `pthread_cond_destroy` with its thread still running then reads
  `Discharged` and enters `RunSyncFacts`. The control's unjoined root reads
  `NotDischarged` as `tests/runtime/in_tail.c` and `Discharged` under an absolute
  or `tests/internal` path. No site of this database is admitted that way today.
- **`CONDVAR-PATH-LOOP-ITERATIONS`** (soundness, not fixed here). A loop body
  runs at most once. In `for (...) { unlink(f); spawn(...); }` the `unlink` reads
  `Discharged`, though the second iteration releases with the thread running.
- **`CONDVAR-PATH-BUDGET-CUT-ROOTS`** (precision). 367 of 569 roots are cut.
- `W47-LIFECYCLE-CENSUS-RELEASES-AFTER-DESTROY`: its 13 missing releases were the
  step budget; at `046accf6` they now have rows.

## Files likely to conflict

`condvar_census.rs`, `docs/agents/rules/10q.md`, `proof/QCore/CondvarJoin.lean`;
generated: `docs/agents/gateway.md`, `proof/QCore.lean`, `docs/reports/INDEX.md`.

## Gate

See [gate.md](gate.md).
