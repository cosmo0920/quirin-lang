# CONDVAR-REMAINING-GAPS: a call made, a value held and a signal last only where derived

Base `f569fb9c4`, measured tip `3510dd001`. Gateway rule **10q** amended. Retires
`CONDVAR-LAST-SIGNAL-OTHER-THREADS`, `CONDVAR-PATH-CONDITIONAL-JOINS` and
`CONDVAR-PATH-VALUE-TYPES`.

- The unmeasured claim that an entry spawned twice is not excluded is
  **reproduced**, and closed.
- Each gap had siblings, found by fixture and closed with it.
- **Fluent Bit `1a9b0d532` and `046accf6`:** no site decision, admitted pair, run
  fact or release row moves, for soundness or for precision.
- One new follow-up, `CONDVAR-REPEATED-DESTROY`.

## Increment paragraph

The `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## The gaps

Every fixture publishes a condvar's storage, runs one body, and destroys the
condvar. `J` is `pthread_join(tid, NULL)` and `S` starts a worker. Each form in
the second column gave `discharged` at the base.

| Gap | Failing control | Fix |
|---|---|---|
| last signal | a second thread waits; the entry is spawned twice | the signal must be derived to be the last use |
| conditional join | `i && J;`, `i \|\| J;`, `i ? J : 0;`, `if (i && J != 0) { exit(1); }` | such a call is read as made and as not made |
| value types | `char c; c = 256; if (!c) { S }`, `i = 010; if (i == 8) { S }` | a value is kept only where the type holds it; a literal is read in its base |

## Siblings, closed

All discharged at the base; none does now.

**Conditional calls**
- operators: `i ? 0 : J`, `i ?: J`, `i and J`, a comma inside an arm;
- not evaluated: `sizeof(J)`, `__typeof__(J)`;
- macros: one that drops its argument, one that ends in `&&`, and one named
  `pthread_join` or `exit`;
- other calls: `i && wait_slot(&s)` where the callee joins, `i && (exit(1), 0)`,
  a conditional join in a thread that is itself joined;
- locks: `x && pthread_mutex_lock(&m)` counted as held, and the unlock too.

**Values**
- types: `short`, `_Bool`, `enum`, `float`, `typedef`, a second declarator;
- a parameter, and the result type of a call (`static char f(void)` returning 256);
- `pthread_join`'s result kept in a `char` or returned as one;
- `i = 4294967296`, and `u == 4294967295` with `u = -1`;
- `!i == 1` read as `!(i == 1)`.

**Last signal**
- starts: a loop, a starter called twice or nested, a starter that is itself
  spawned twice, an entry passed as a parameter, the signaller also spawned
  directly;
- uses: a timed wait, a wait through a wrapper the reader cannot key, another
  thread's `pthread_cond_init`, a join of only the waiter;
- predicate: set by the root, by another thread, by an initialiser, a copy, an
  alias or an address; set in an earlier section; signalled after the unlock;
  observed under another mutex or before the spawn.

**Other phases of the same rule**
- before publication: `(void *) &b` or `i ? &b : 0` as an argument did not count
  as publishing;
- a result read outside the mutex counted as final with a second publisher or
  an unseen thread.

## Siblings that held

- Conditional calls: `i & J`, `if (i) J`, loops, `_Generic`, `i && (tid = two); J`.
- Values: hexadecimal, binary, suffixed and character literals, `1e3`,
  initialisers, `static` locals, casts, `i = f() + 1`, `switch` (nothing was
  remembered, or the body is not read).
- Last signal: a cast entry, a recursive entry, `goto`, `atexit`, `memset` of the
  object, a broadcast.
- Still admitted, correctly: `J || i`, `i && r, J`, `f(i && r, J)`, 0 and 1 in
  every type, one start through a function, both threads joined.

**Not closed.** A thread that destroys the condvar twice in a loop is admitted
twice: the phase says no other thread uses it, not that it still exists. This is
`CONDVAR-REPEATED-DESTROY`. A wait on the same memory through a different struct
type is also not seen; C does not define that access, and it is stated as a
premise.

## The design

**Calls** (`condvar_census/evaluated.rs`). One scan of an expression finds the
calls it may not make. For each, the path keeps the states from before the call
beside those after it. A macro's argument counts as conditional, since the
reader does not expand macros.

**Values** (`condvar_census/values.rs`). A declaration gives the range every data
model agrees on: `int` and `long` 32 bits signed, `char` 0 to 127, an unknown
type 0 and 1. Outside it nothing is remembered and both arms run.

**Last use** (`condvar_census/last_use.rs` and the adapter's `last_use`). It needs
all of:

1. the signalling entry is started at most once, counting every call path;
2. the predicate becomes true only in the section that signals;
3. the predicate was observed under that section's mutex;
4. every wait, `init` and `destroy` of the condvar runs on the destroying thread.

The kernel's `Phase::AfterLastSignal` now carries that evidence, and
`last_use_derived` decides it. Where it fails, a checked join of every thread can
still admit the destroy.

## Before and after

| | `1a9b0d532` | `046accf6` |
|---|---|---|
| 10q sites | 125, none moves | 117, none moves |
| 10q admitted pairs | 11 -> 11, same | 11 -> 11, same |
| 10p admitted pairs | 13 -> 13, same | 11 -> 11, same |
| releases discharged / not / unresolved | 2 / 21 / 387, same | 2 / 64 / 184, same |
| cut roots / entries | 368 / 3, same | 40 / 1, same |
| census time | 23.0 s -> 24.1 s | 9.4 s -> 8.9 s |

Every reason and thread exit is also identical
([moved-1a9b0d532.json](moved-1a9b0d532.json),
[moved-046accf6.json](moved-046accf6.json)). No `pthread_cond_destroy` was
admitted on either database before, and most releases were already unresolved, so
the fixtures, not the databases, show the effect.

## Changes, by file

| File | Change |
|---|---|
| `qcore-core/src/condvar_join.rs` | `LastUse`, `last_use_derived`, the phase carries it |
| `qcore-c-gateway/src/condvar_census/{evaluated,values,last_use}.rs` | new, one per gap |
| `qcore-c-gateway/src/condvar_census.rs` | the readers use them; observed facts carry their mutex |
| `qcore-c-gateway/src/condvar_census/unseen.rs` | macros record a guard; tracked locals carry a range |
| `quirin-source-analysis/src/condvar_join_census.rs` | the last-signal phase and the final read |
| `quirin-source-analysis/tests/condvar_path_budgets/remaining.rs` | new: the controls |
| `qcore-core/tests/unit/condvar_join.rs` | the phase's evidence |

No older expectation changed.

## Lean

`QCore.CondvarJoin`, 15 theorems in three sections, audited, no project axiom.
The ones that carry the claim:

| Theorem | Statement |
|---|---|
| `no_thread_runs_where_every_reading_discharges` | with both readings of a guarded call, a discharged release has no running thread |
| `a_kept_value_is_the_stored_one` | a remembered value is the stored one, for every width and signedness the declaration may have |
| `an_error_number_stays_nonzero` | a failed join's result stays nonzero where it is kept |
| `a_discharged_destroy_follows_the_last_use` | after a discharged destroy only the destroying thread uses the condvar |

Five counterexample theorems show that each former reading admits a running
thread, a wrong value or a later signal. 110 new decision vectors bind
`conditionalControl`, `valueControl` and `lastUseControl` to the Rust census. Not
modelled: the token readers that find the operators, stores, calls and waits.

## Controls

[`scripts/mutations.py`](scripts/mutations.py) makes 37 changes, three blanket
refusals among them; every one is caught ([mutations.log](mutations.log)).

## What it costs

These safe forms are now refused, on fixtures: a join inside a statement
expression or a read macro's argument; the two arms of one `if` each starting the
signaller; a starter called once per object in a loop; and a destroy after both
threads are joined where the storage was only passed to the spawn, because the
join route reads stored addresses only.

The full audit was not run. None of this is an upstream defect claim.

## Files likely to conflict

`condvar_census.rs`, `condvar_join_census.rs`, `qcore-core/src/condvar_join.rs`,
`docs/agents/rules/10q.md`, `proof/QCore/CondvarJoin.lean`; generated:
`docs/agents/gateway.md`, `docs/agents/README.md`, `CondvarJoinVectors.lean`,
`docs/reports/INDEX.md`. No `legacy_*.rs` file is touched.

## Gate

See [gate.md](gate.md).
