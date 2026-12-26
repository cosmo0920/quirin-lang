# CONDVAR-NEVER-INITIALISED: a condvar is made before it is used

Base `8d1b6b17a`, measured tip `5d4e2828d`. Gateway rule **10q** amended. Retires
`CONDVAR-NEVER-INITIALISED`.

- The census approved a destroy, wait, signal or broadcast on a condvar that
  nothing ever initialised. It now approves one only where an `init` or a static
  initialiser made that condvar on every path to the use.
- **Fluent Bit `1a9b0d532` and `046accf6`:** six decisions move on each, the same
  six, from `Discharged` to `Unresolved`. By reading, all six are lost precision.
  Three of the nine approved pairs are left. No release or thread exit moves.
- **Confirmed, and still open:** a second `init` of a condvar that is already
  initialised is approved (`CONDVAR-REPEATED-INIT`).

## Increment paragraph

The `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## The failing control

`struct box b;` with no `pthread_cond_init` anywhere, whose condvar is destroyed
after the last signal, was `discharged`. The first mutation in
[mutations.log](mutations.log) restores the base's decision, and the controls fail
under it.

| Object | Its condvar | Decision now |
|---|---|---|
| declared, `= {0}`, `memset`, `static` or file scope | no `init` | refused |
| any of these | `init` on every path before the use, or in a called function | approved |
| declared, `static` or file scope | `= { .cond = PTHREAD_COND_INITIALIZER }`, or the token at its position in a `struct` that is read | approved |
| declared | the token for another field, nested, behind a macro, or overridden by a later `.cond` | refused |
| `malloc`, `calloc` | no `init` | refused |
| any | `init` on one arm, under `&&`, in a loop body that may not run, under `sizeof`, of another object, by a macro of that name, or after the use | refused |
| any | an `init` whose result is tested and nonzero on this arm | refused |
| any | an `init` whose failure returns or exits | approved |
| any | another object, `memset` or `memcpy` written over it after its `init` | refused |
| from a call that is not read, its out-pointer, or a call through a pointer | no `init` after it | refused |
| found through memory (`p = e.data;`) | a raw object is left where others can find it | refused |
| found through memory | none is left, and the field is initialised somewhere | approved |

"Refused" is `Unresolved`, and the reason names the object.

An `init` after a destroy makes the condvar again; that part is
CONDVAR-REPEATED-DESTROY's reader, unchanged.

Older fixtures declared `struct box b;` with no `init`: they had the defect. They
now initialise the condvar, and no expected decision changed. In one,
`instance_init` took its object from a caller that did not exist; it now makes the
object itself. In another, a pointer hid the box of the same name.

## The design

`condvar_census/initialised.rs` follows each path with the condvars that are
ready, by name, and the raw objects with every name each is known by.

- An object is raw from its declaration, its allocation, or the unread code it
  came from. An `init` through any of its names makes it ready.
- An object whose address is stored, or handed to code that is not read, may be
  what any other pointer to that field finds. A use through a pointer the reader
  does not know to be ready is approved only if no function leaves such an object
  raw, and the program initialises the field at all.
- A tested `init` result is followed through variables and through the return
  values of helpers.
- Loops and recursion run until nothing changes. A function starts with what all
  its callers hand it.

The kernel's `initialisation_verdict` joins the result to the site's own verdict,
so it can only withhold an approval.

**Premises stated, not proved.** An `init` whose result nothing tests succeeds. A
deallocated object is not used. An object another thread meets before its `init`
is decided at that `init`. A macro given a `struct` type finds an object. An object
kept in a place whose type is not read was not left raw by unread code
(`CONDVAR-RAW-OBJECT-FROM-UNSEEN-CODE`).

## Before and after

| | `1a9b0d532` | `046accf6` |
|---|---|---|
| 10q sites | 125, 6 move | 117, 6 move |
| 10q admitted pairs | 9 -> 3 | 9 -> 3 |
| releases, thread exits, cut runs | same | same |
| census time, two paired runs | 25.8, 32.1 s -> 28.7, 28.6 s | 9.9, 11.9 s -> 12.0, 11.8 s |

Every decision that moves, all `Discharged` before and `Unresolved` now, all lost
precision (line in `1a9b0d532` / `046accf6`):

| Site | Why the reader loses it |
|---|---|
| `lib/monkey/mk_server/mk_scheduler.c:456`, wait in `mk_sched_launch_thread` | another `mk_server` is made by `mk_mem_alloc`, which is not read, at `mk_bin/monkey.c:66`; that one only lists plugins |
| `plugins/filter_kubernetes/kubernetes.c:917` / `:913`, signal in `cb_kube_exit` | the `init` is made only under a configuration flag, and the signal only under a flag set after it |
| `src/flb_input_thread.c:717` / `:693`, signal in `input_thread_instance_set_status` | the test `tests/internal/input_pause.c:149` declares an instance, zeroes it and never initialises its condvar; it is another program |
| `src/flb_input_thread.c:734` / `:710`, wait in `input_thread_instance_get_status` | the same |
| `tests/internal/thread_storage.c:40` / `:39`, wait in `thread_storage_concurrent_worker` | `thread->cond` is a pointer to the test's own local condvar, which is initialised |
| `tests/internal/downstream_worker.c:160`, wait in `downstream_worker_test_block` | the context is declared at `:397` in a function with a `goto`, whose body is not read; a helper initialises it |

Still approved on both: the read at `kubernetes.c:75`, the wait at
`flb_log.c:1172`, and the `init` at `flb_input_thread.c:258` / `:248`.

Another 28 rows on each were already unresolved and gain a reason. All are in
[moved-1a9b0d532.json](moved-1a9b0d532.json) and
[moved-046accf6.json](moved-046accf6.json). No `pthread_cond_destroy` was approved
on either database before, so the fixtures, not the databases, show the soundness
effect. No row is an upstream defect claim.

## Findings, not closed

- **`CONDVAR-REPEATED-INIT`** (soundness). On a fixture,
  `pthread_cond_init(&b.cond, NULL);` twice in a row is `discharged` twice.
- **`CONDVAR-RAW-OBJECT-FROM-UNSEEN-CODE`** (soundness). On a fixture,
  `start_something(&e); p = e.data;`, where `start_something` is not read, keeps a
  use of `p`'s condvar approved if the field is initialised somewhere.
- **`CONDVAR-INIT-LOST-PRECISION`** (precision): the six rows above.

## Changes, by file

| File | Change |
|---|---|
| `qcore-core/src/condvar_join.rs` | `initialisation_verdict` |
| `qcore-c-gateway/src/condvar_census/initialised.rs` | new: the reader |
| `qcore-c-gateway/src/condvar_census/destroyed.rs` | the call graph and the name frame are shared; its decisions are unchanged |
| `qcore-c-gateway/src/condvar_census.rs` | runs it; a site carries the raw object; names the deallocators and the calls that write over an object |
| `quirin-source-analysis/src/condvar_join_census.rs` | joins the verdict |
| `quirin-source-analysis/tests/condvar_path_budgets/initialised.rs` | new: the controls |
| `quirin-source-analysis/tests/condvar_*`, `qcore-audit/tests/sync_prepass_retention.rs` | older fixtures initialise their condvar |

## Lean

`QCore.CondvarJoin`, section `Initialisation`, 9 theorems, audited, no project
axiom.

| Theorem | Statement |
|---|---|
| `a_read_program_uses_only_initialised_condvars` | in a program read to its end, no run, over any number of iterations, uses a condvar no `init` made |
| `a_joined_reading_is_made_after_either_path` | what two paths agree on holds after either |
| `a_new_object_read_as_ready_admits_a_raw_use` | the base's reading, a declared object taken as ready, approves a run that uses one that is not |
| `an_init_some_path_misses_makes_nothing` | an `init` on one arm, in a loop, or of another object does not help |

49 new decision vectors bind `initialisationControl` to the Rust census, each
checked for a destroy, a wait and a signal. A call is modelled as its body in
place. Not modelled: the reader that finds objects and names, a second name for a
raw object, what unread code makes, and threads.

## Controls

[`scripts/mutations.py`](scripts/mutations.py) makes 64 changes, one blanket
refusal among them; every one is caught ([mutations.log](mutations.log)). Earlier runs missed
some. One was a real gap, `memset` over an initialised condvar, and it is closed; one
was code without effect, and it is removed; the others lacked a control or did not
change a decision, and were given one or replaced.

## Files likely to conflict

`condvar_census.rs`, `condvar_census/destroyed.rs`, `condvar_join_census.rs`,
`qcore-core/src/condvar_join.rs`, `docs/agents/rules/10q.md`,
`proof/QCore/CondvarJoin.lean`, `tests/condvar_path_budgets/*.rs`; generated:
`docs/agents/gateway.md`, `docs/agents/README.md`, `CondvarJoinVectors.lean`,
`docs/reports/INDEX.md`, `docs/reports/README.md`. No `legacy_*.rs` file is touched.

## Gate

See [gate.md](gate.md).
