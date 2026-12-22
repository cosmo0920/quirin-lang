# CONDVAR-RETAINER-PATHS: every live thread counts unless it cannot use the storage

Base `2e342f495`, measured tip `213590dc3`. Gateway rule **10q** amended.
Retires `CONDVAR-RETAINER-PATHS` and `CONDVAR-PATH-LOOP-ITERATIONS`.

- **Fluent Bit `1a9b0d532`, 1,421 entries:** no site decision, admitted pair or
  run fact moves.
- **Fluent Bit `046accf6`:** three site decisions and the three admitted pairs
  they gave are withdrawn, all in `input_thread_instance_get_status`.

## Increment paragraph

The `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## The defect

A release of storage must wait for every thread that may still use it. The
census took that set from a table of two relative paths
(`plugins/in_tail/`, `tests/runtime/in_tail.c`). The sync pre-pass names files
by absolute path, so the set was empty in every audit, and every live thread
was skipped. `crates/qcore-audit/tests/sync_prepass_retention.rs` runs the
pre-pass itself. At the base it fails: the destroy is admitted under a running
thread.

## The design

**The default is now that a thread counts.** It is left out only where its own
code shows it cannot reach the storage. The path table is removed, and no file
name decides a release, so all spellings give one answer.

A thread is left out when it is *confined*:

- every spawn names its entry directly, not through a local or an expression;
- the entry, and every function it calls, has a read body. Where two files
  define the name, both are read;
- those bodies name only their own locals, constants and types. A file-scope
  name, a macro, a static local, a call of an unread function, a call through a
  pointer, a directive in the body, or any use of the entry's argument except
  `(void) NAME;` makes the thread count.

Such a thread holds no foreign address and calls nothing that could hold one or
open a file. The alternative, a corrected or longer path table, was rejected: a
file it does not list would still help admit a site. A wider derivation (what a
thread's argument points to) would need an alias analysis; this one is narrow,
and no discharged row of either database rests on it.

`flb_destroy` still counts every live thread, confined or not.

## Other comparisons that went quiet

| Place | What was missed | Now |
|---|---|---|
| descendants | a spawner reached by an underived path was in no family | unresolved |
| a `destroy` several roots reach | the reader matches a published local by its name; a root that passes `&c` to `finish(b)` had no reading, and another root's join settled the site | unresolved, also where another thread or an underived path reaches it |
| single-signal derivation | a signal through a plain pointer has no key and was not counted | the derivation fails |
| whole-engine releases | none: the name table can only refuse | kept |
| 10p, `plugin_root` | under absolute names nothing has a plugin directory | only refuses; `LOOP-OWNER-PLUGIN-ROOT-PATHS` |

A spawn wrapper's own entry (`mk_utils_worker_entry`) is skipped as a
descendant only where every call of the wrapper names its entry.

## Loops

The path reader runs a loop body at most once. Where a loop's condition, step
or body starts or joins a thread, itself or in a function it calls, every
release in and after the loop is now unresolved. The condition is run again
after the iteration. `do … while (0)` is exempt.

## Before and after

Read by the audit's own pre-pass (`sync_prepass_run`) and by
`condvar_path_budgets`. Each moved row, with its reason, is in
[moved-1a9b0d532.json](moved-1a9b0d532.json) and
[moved-046accf6.json](moved-046accf6.json).

| | `1a9b0d532` | `046accf6` |
|---|---|---|
| 10q sites | 125, no decision moves | 117, 3 move |
| 10q admitted pairs | 11 -> 11, same | 14 -> 11 |
| 10p admitted pairs | 13 -> 13, same | 11 -> 11, same |
| releases discharged | 14 -> 14 | 6 -> 6 |
| releases not discharged | 0 -> 21 | 36 -> 61 |
| releases unresolved | 393 -> 375 | 208 -> 183 |
| cut roots / entries | 367 / 3 -> 373 / 4 | 40 / 1, same |

**The three withdrawn decisions at `046accf6`** are the destroy (:715), the init
(:716) and the read of `thi` (:719) in `src/flb_input_thread.c`. Each rested on
"the condvar is signalled once". `ares_thread_cond_signal` (c-ares) and
`os_cond_signal` (WAMR) signal through a pointer the census cannot name, so that
count was not derived. This is lost precision, not a found defect; by reading,
those wrappers serve their own libraries. `CONDVAR-UNKEYED-OBJECTS` would
restore it. At `1a9b0d532` the same sites were already unresolved, and only
their reason text changes.

**The release rows** all go from unresolved to not discharged: a thread that was
skipped is now seen running or unjoined at the release. At `1a9b0d532` they are
in `downstream_worker.c`, `http_server.c`, `thread_storage.c` and
`output_thread.c` under `tests/internal`. At `046accf6` they are in the first
three and at chunkio's `unlink`. A release row is not a run fact, and none is
an upstream defect claim. The 14 and 6 discharged rows have no live thread.

**Three rows are new at `1a9b0d532`**, unresolved: the scope ends of `route` in
`test_router_path_should_route_condition`, whose run now reaches its step
budget. The loop marks make more distinct states.

With lifecycle roles the same rows move, no clause changes, and at `046accf6`
five releases no longer have a conforming path apart. No audit reads that mode.

## Lean

`QCore.CondvarJoin`, nine theorems, audited.

| Theorem | Statement |
|---|---|
| `an_excluded_thread_uses_no_other_object` | a thread left out may use no object but its own |
| `a_discharged_release_joined_or_excluded_every_thread` | a discharge joined or excluded each live thread |
| `a_discharged_release_satisfies_the_release_rule` | so no live thread retains the object |
| `an_unmatched_thread_never_helps_admit` | adding a thread that is not excluded only adds an obligation |
| `a_table_that_misses_the_file_admits_a_running_thread` | the old table does admit one |
| `a_loop_reading_admits_only_what_every_iteration_count_admits` | an admitted loop has admitted evidence at any iteration count |
| `reading_the_body_once_admits_what_the_second_iteration_refuses` | without the mark it does not |

`completeSeen_append_left` and `completeSeen_append_of_unchanged` are lemmas. 32
decision vectors (four file spellings, four threads, joined or not) bind
`retentionControl` to the Rust census. Not modelled: the reader that classifies
what a body names, and the finding of calls that start or join a thread.

## Controls

`tests/condvar_path_budgets/retention.rs`: 16 ways a thread stops being
confined, each one edit from the admitted control; two definitions of one
name; descendants; roots without a reading; unkeyed signals; eight loops.
[`scripts/mutations.py`](scripts/mutations.py) makes 20 changes,
the old rule and a blanket refusal among them; every one is caught
([mutations.log](mutations.log)).

The wrapper in two older fixtures had a local named `start`, like the
fixture's function `start`. The census reads that as the function's address
taken, which now leaves the descendants open, so the local is renamed.

## What stays open

- **`CONDVAR-PATH-UNSEEN-THREADS`** (soundness, measured). A thread started
  through a function pointer, or in a function with no body, is not seen, and
  the release after it is discharged.
- **`CONDVAR-PATH-STALE-CONSTANTS`** (soundness, measured). `i++`, `f(&i)` and
  further loop iterations do not clear a local's constant, so a branch that
  starts a thread can be dropped.
- **`CONDVAR-ENTRY-NAME-COLLISIONS`** (soundness, by reading only). Two spawned
  entries of one name share one exit reading.
- **`CONDVAR-UNKEYED-OBJECTS`** and **`LOOP-OWNER-PLUGIN-ROOT-PATHS`**, above.

No `pthread_cond_destroy` of `1a9b0d532` is admitted, so no run fact there rests
on them. The full audit was not run.

## Files likely to conflict

`condvar_census.rs`, `condvar_join_census.rs`, `docs/agents/rules/10q.md`,
`proof/QCore/CondvarJoin.lean`; generated: `docs/agents/gateway.md`,
`CondvarJoinVectors.lean`, `docs/reports/INDEX.md`.

## Gate

See [gate.md](gate.md).
