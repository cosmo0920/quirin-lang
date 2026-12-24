# CONDVAR-REPEATED-DESTROY: a condvar is destroyed once per `init`

Base `6cc887374`, measured tip `0f5149385`. Gateway rule **10q** amended. Retires
`CONDVAR-REPEATED-DESTROY`.

- The census approved every destroy of a condvar that one thread destroys twice.
  It now approves a destroy only where no earlier destroy of the same condvar can
  reach it without an `init` between.
- A wait, signal or broadcast after a destroy had the same gap. It is closed
  where the reader follows the destroy to it, and **still open** where only code
  that is not read can run the destroy (`CONDVAR-USE-AFTER-UNSEEN-DESTROY`).
- **Fluent Bit `1a9b0d532` and `046accf6`:** two decisions move on each, the same
  two, from `Discharged` to `Unresolved`. Both are lost precision. No release,
  thread exit or 10p pair moves.

## Increment paragraph

The `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## The failing control

`for (i = 0; i < 2; i++) { pthread_cond_destroy(&b.cond); }` after the last
signal was `discharged`. So was every other shape below: the first mutation in
[mutations.log](mutations.log) restores the base's decision, and the controls
fail under it.

| Shape | Second destroy now | With an `init` between |
|---|---|---|
| two in a row, one arm of an `if` before it | refused | approved |
| `for`, `while`, `do`, with `continue` | refused | approved |
| two functions, a helper called twice, recursion | refused | approved |
| a thread started after the destroy | refused | approved |
| a thread that destroys, started before | refused | refused: the thread may run later |
| two destroys in one expression C does not order | both refused | |
| a macro that repeats its argument, or whose text destroys | refused | |
| a function called through a pointer, or by nothing that is read | refused | approved |
| a call or an `#include` that is not read | refused | approved |

"Refused" is `Unresolved`, with the earlier destroy's place in the reason.

An `init` does not count on one arm only, under `&&`, in a loop body that may not
run, under `sizeof`, through a pointer that has changed, of another object, or by
a macro named `pthread_cond_init`.

Still approved, correctly: a function that destroys and initialises again and is
called twice; a new allocation each time; two different local objects; a destroy on
an arm that returns or exits; separate test roots.

## The design

`condvar_census/destroyed.rs` follows each path with the destroys that may have
run, those another thread may still run, and the objects initialised since.

- Loops and recursion run until nothing changes.
- A function starts with what all its callers may have destroyed. It gives back
  only the destroys that no `init` of the same object follows.
- Two names are different objects only if both are declared in the function, or
  their struct or field differs.
- A call that is not read may destroy what it is given, and may run every
  function whose callers are not all read.

The kernel's `existence_verdict` joins the result to the site's own verdict, so it
can only withhold an approval.

**Uses.** The full reading would also refuse a wait after any call that is not
read. For a wait, signal or broadcast only destroys that are followed by name,
thread start, loop or recursion count. A destroy on another thread is judged at
that destroy.

## Before and after

| | `1a9b0d532` | `046accf6` |
|---|---|---|
| 10q sites | 125, 2 move | 117, 2 move |
| 10q admitted pairs | 11 -> 9 | 11 -> 9 |
| 10p admitted pairs | 13 -> 13, same | 11 -> 11, same |
| releases discharged / not / unresolved | 2 / 21 / 387, same | 2 / 64 / 184, same |
| cut roots / entries | 368 / 3, same | 40 / 1, same |
| census time | 25.0 s -> 24.8 s | 8.5 s -> 9.3 s |

Every decision that moves, the same on both databases:

| Site | Was | Now | Kind |
|---|---|---|---|
| `src/flb_downstream_worker.c:500`, wait in `flb_downstream_worker_runtime_stop` | Discharged | Unresolved | lost precision |
| `src/flb_downstream_worker.c:612`, signal in `flb_downstream_worker_runtime_foreach` | Discharged | Unresolved | lost precision |

By reading, each runtime is a new object that `flb_downstream_worker_runtime_start`
allocates, initialises and returns through `*out_runtime`. The reader cannot tell
it from one destroyed earlier (`CONDVAR-NEW-OBJECT-THROUGH-OUT-PARAMETER`).

Another 29 and 27 rows were already unresolved and gain a reason. They are
listed in full in [moved-1a9b0d532.json](moved-1a9b0d532.json) and
[moved-046accf6.json](moved-046accf6.json), and none loses an approval. No
`pthread_cond_destroy` was approved on either database before, so the fixtures,
not the databases, show the soundness effect. No row is an upstream defect claim.

## Findings, not closed

- **`CONDVAR-USE-AFTER-UNSEEN-DESTROY`** (soundness). On a fixture,
  `start_something(&b); waiter(&b);`, where `start_something` is not read, keeps
  the wait `discharged`. Counting such destroys for uses too was measured:
  seven more decisions would move on each database, nine in all, among them the waits in `flb_log_create` and `input_thread_instance_get_status`.
- **`CONDVAR-NEVER-INITIALISED`** (soundness). A declared `struct box b;` with no
  `init` anywhere is destroyed as `discharged`. The base does the same.
- **`CONDVAR-NEW-OBJECT-THROUGH-OUT-PARAMETER`** (precision), above.

## Changes, by file

| File | Change |
|---|---|
| `qcore-core/src/condvar_join.rs` | `existence_verdict` |
| `qcore-c-gateway/src/condvar_census/destroyed.rs` | new: the reader |
| `qcore-c-gateway/src/condvar_census.rs` | runs it; a site carries the earlier destroy |
| `qcore-c-gateway/src/condvar_census/{unseen,values}.rs` | the declaration scan and macro texts are shared |
| `quirin-source-analysis/src/condvar_join_census.rs` | joins the verdict |
| `quirin-source-analysis/tests/condvar_path_budgets/repeated.rs` | new: the controls |

No older expectation changed.

## Lean

`QCore.CondvarJoin`, section `Existence`, 10 theorems, audited, no project axiom.

| Theorem | Statement |
|---|---|
| `a_read_program_uses_no_destroyed_condvar` | in a program read to its end, no run, over any number of iterations and whenever the other threads run, uses a destroyed condvar |
| `a_joined_reading_holds_after_either_path` | what two paths agree on holds after either |
| `reading_a_loop_once_admits_the_second_destroy` | a body read once approves a run that destroys twice |
| `an_init_of_another_name_makes_nothing` | another object's `init` does not help |

54 new decision vectors bind `existenceControl` to the Rust census. A call is
modelled as its body in place. Not modelled: the reader that finds destroys, names
and calls, and the narrower reading used for waits and signals.

## Controls

[`scripts/mutations.py`](scripts/mutations.py) makes 45 changes, one blanket
refusal among them; every one is caught ([mutations.log](mutations.log)). A first
run missed some. One of those was a real gap, a called function whose body is an
`#include`, and it is closed; the others lacked a control.

## Files likely to conflict

`condvar_census.rs`, `condvar_join_census.rs`, `qcore-core/src/condvar_join.rs`,
`docs/agents/rules/10q.md`, `proof/QCore/CondvarJoin.lean`; generated:
`docs/agents/gateway.md`, `docs/agents/README.md`, `CondvarJoinVectors.lean`,
`docs/reports/INDEX.md`. No `legacy_*.rs` file is touched.

## Gate

See [gate.md](gate.md).
