# CONDVAR-THREAD-GAPS: a thread the reader does not see settles nothing

Base `61766de60`, measured tip `c542c7490`. Gateway rule **10q** amended. Retires
`CONDVAR-PATH-UNSEEN-THREADS`, `CONDVAR-PATH-STALE-CONSTANTS` and
`CONDVAR-ENTRY-NAME-COLLISIONS`.

- **Fluent Bit `1a9b0d532` and `046accf6`:** no site decision, admitted pair or
  run fact moves.
- 12 and 4 release rows are withdrawn, all lost precision.
- The third gap, found by reading only, is **reproduced**, in two forms.
- Four new follow-ups. Three of them are further ways a destroy can be approved
  too early, measured on fixtures and not fixed here.

## Increment paragraph

The `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## The gaps

Every fixture publishes a condvar's storage, runs one body, and destroys the
condvar. At the base each row below gave `discharged`.

| Gap | Failing control at the base | Now |
|---|---|---|
| unseen thread | `o.go(&b)`, `go(&b)`, `(*go)(&b)`, `go[0](&b)`, `(begin)(&b)`, a local that hides a function, a parameter called, `start_something(&b)` with no body, a macro, an `#include` in the body; each also in a called function; a field call, an unread call and an `#include` also in a joined thread | unresolved |
| | the same calls before a destroy that rests on the last signal | unresolved |
| | `launch(&b)` with an external definition in each of two files, one of which spawns | unresolved |
| stale constant | `i++`, `++i`, `i += 1`, `i <<= 1`, `i %= 1`, `f(&i)`, `*p = 1`, `if ((i = f()) > 0)`, `r = i = 1`, `r = 1, i = 1`, a second iteration's value, an inner `i`, a file-scope name | not discharged |
| | a `do` body read after its condition; `i = zero() + 1` read as `zero()`; `return !pthread_join(…)` read as the join's result | not discharged |
| shared name | two files each define `parent` and `child`. The first `parent` joins its child, the second does not on every path. The first one's exit answered for the second | unresolved |
| | a checked join of one file's `worker` ended the other file's `worker` | unresolved |

## The design

**What the reader does not follow leaves the path open**
(`condvar_census/unseen.rs`). A path is unresolved from the first call it cannot
follow. No file or function name decides anything; a call is followed when its
body is read, and passed when the census tables give the function a role (a
lock, a join, an allocator). No contract clause says today that a function
starts no thread, so `memset` blocks. A macro of a read file blocks unless its
replacement only computes.

The same fact reaches the other places that relied on having seen every thread:
a function called but not entered, a joined thread's children, a loop, and the
destroy after a last signal.

**A value is remembered only where every write is seen.** The name must be a
local declared once, in plain storage, with its address taken only for a write
the reader models. Every write forgets it, and a loop's head forgets all the
loop writes.

**A name spawned for two functions settles nothing.** Keying threads by file
would need every join identity to carry the file too. Refusing is smaller, and
no shared name costs a decision on either database.

A path records one reason only. The first version recorded all of them, which
kept equal states apart, and the `1a9b0d532` census took 253 s. It now takes
23 s, against 20 s at the base.

## Before and after

| | `1a9b0d532` | `046accf6` |
|---|---|---|
| 10q sites | 125, no decision or reason moves | 117, none moves |
| 10q admitted pairs | 11 -> 11, same | 11 -> 11, same |
| 10p admitted pairs | 13 -> 13, same | 11 -> 11, same |
| releases discharged | 14 -> 2 | 6 -> 2 |
| releases not discharged | 21 -> 21 | 61 -> 64 |
| releases unresolved | 375 -> 387 | 183 -> 184 |
| cut roots / entries | 373 / 4 -> 368 / 3 | 40 / 1, same |

A run fact is an admitted pair, so none moves. Every moved row, with its label,
is in [moved-1a9b0d532.json](moved-1a9b0d532.json) and
[moved-046accf6.json](moved-046accf6.json).

**Lost precision, 16 rows.** At `1a9b0d532`: two `unlink`s each in
`missing_value` and `indent_level_error` (`config_format_fluentbit.c`, after
`freopen`), five scope ends in `input_pause.c` and one in `output_throttle.c`
(after `memset`), and two in `upstream_tls.c` (after a header inline). At
`046accf6`: the same four `unlink`s. None had a live thread before.

**Neither, 3 rows.** At `046accf6` the `flb_destroy` under `test_reload`,
`test_reload_yaml` and `test_reload_yaml_missing_include` goes from unresolved
(step budget) to not discharged: the run now finishes a path on which the reload
watchdog thread has no join.

No row is withdrawn for soundness: no approval on either database rested on one
of the gaps. None of this is an upstream defect claim.

## Changes, by file

| File | Change |
|---|---|
| `qcore-c-gateway/src/condvar_census/unseen.rs` | new: unseen starts, writes, tracked locals, shared entries |
| `qcore-c-gateway/src/condvar_census.rs` | the path reader uses them; loop heads; `do` |
| `qcore-c-gateway/src/condvar_census/confined.rs` | `plain` visible to its siblings |
| `quirin-source-analysis/src/condvar_join_census.rs` | joined threads' children; the last-signal phase |
| `quirin-source-analysis/tests/condvar_path_budgets/threads.rs` | new: the controls |
| the three older condvar tests, `retention.rs` | see below |

**Older tests.** Their programs called functions with no body (`use`, `report`,
`pthread_mutex_init`, …), so their admitted controls became unresolved. Each now
has a read body. Two expectations changed instead: a joined worker that calls an
unread function (`retention_control`, four `unread` rows), and a pointer call to a
confined child. Both are now unresolved, for soundness.

## Lean

`QCore.CondvarJoin`, twelve theorems, audited, no project axiom.

| Theorem | Statement |
|---|---|
| `an_open_path_stays_open` | nothing resolves an open path |
| `a_closed_path_records_every_running_thread` | on a path with no unseen start, every running thread is recorded |
| `a_discharged_path_has_no_running_thread` | so a discharged release has none |
| `the_unmarked_reading_admits_an_unseen_thread` | without the mark, one is admitted |
| `the_remembered_values_are_true` | the remembered values hold after any writes |
| `the_head_values_are_true_after_any_iterations` | and at a loop's head after any number of iterations |
| `a_dropped_arm_is_not_taken` | so an arm the reader drops does not run |
| `a_kept_value_drops_the_arm_that_runs` | a kept value drops one that does |
| `a_joined_exit_is_the_threads_own` | with one function per name, a joined exit is that thread's own |
| `the_first_exit_of_a_shared_name_admits_the_other` | with two, it is not |

`a_set_value_is_true` and `a_write_keeps_every_other_local` are lemmas. 39 new
decision vectors bind `startControl`, `constantControl` and `entryControl` to the
Rust census. Not modelled: the readers that find a call, a write or a second
definition.

## Controls

[`scripts/mutations.py`](scripts/mutations.py) makes 27 changes, three blanket
refusals among them; every one is caught ([mutations.log](mutations.log)).

## What stays open

- **`CONDVAR-LAST-SIGNAL-OTHER-THREADS`** (soundness, measured). The destroy after
  a last signal ignores another visible thread that still waits.
- **`CONDVAR-PATH-CONDITIONAL-JOINS`** (soundness, measured).
  `i && pthread_join(tid, NULL)` is read as always joined.
- **`CONDVAR-PATH-VALUE-TYPES`** (soundness, measured). `char c = 256` is
  remembered as 256, and `010` is not read as 8.
- **`CONDVAR-THREAD-FREE-DECLARATIONS`** (precision). A clause that says a function
  starts no thread would restore the 16 rows.

No `pthread_cond_destroy` of either database is admitted, so no run fact rests on
them. Premises, stated and not proved: a macro defined only in a header hides no
call; a function with a role does only that; a spawn wrapper starts only the entry
its caller names. The full audit was not run.

## Files likely to conflict

`condvar_census.rs`, `condvar_join_census.rs`, `docs/agents/rules/10q.md`,
`proof/QCore/CondvarJoin.lean`; generated: `docs/agents/gateway.md`,
`docs/agents/README.md`, `CondvarJoinVectors.lean`, `docs/reports/INDEX.md`. No
`legacy_*.rs` file is touched.

## Gate

See [gate.md](gate.md).
