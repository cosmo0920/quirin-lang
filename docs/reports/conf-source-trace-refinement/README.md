# CONF-SOURCE-TRACE-REFINEMENT: the task route, and a proved first slice

Rows R01, R02, R03, R04, R05 and R07. Base `68ec4a45e`.

**Increment.** For a scoped-task fragment, Lean now defines a lowering `lower`
from a source program to its trace. It proves, for every program of the
fragment, that an accepted program's trace passes the F02 order check. The
compiled Rust route is compared with that Lean definition on 430 generated
programs. This is a theorem about Lean definitions plus a measured comparison.
It is not a refinement of the Rust code, and it says nothing about the C.

No compiler source, verdict, digest, lock or matrix row changed. The rest of the
follow-up is split below into cards sized for one session each.

## The fragment

A program is one entry function with one thread scope. The body is a straight
line of statements, of any length:

- allocate a `Buffer` from a nonnegative `i32` literal;
- spawn a worker, moving one owned `Buffer` into it;
- join a child;
- read or drop an owned `Buffer`.

The entry returns an `i32` literal or a bound `i32`. A worker is a leaf function
over one owned `Buffer`. It reads the buffer any number of times and then
returns it, drops it, or returns a value read from it. The numbers of workers,
children, buffers and names are not bounded.

Outside the fragment: failure arms (a concrete program must have them, but their
runs are not described), negative payloads, writes, read loans, write leases,
typed worker errors, copied captures, nested workers, branches, loops, closures,
records and fixed-width values.

## What was proved

`proof/QCore/TaskTraceMonitor.lean` is about arbitrary traces:

| Theorem | Statement |
| --- | --- |
| `monitored_closed_trace_is_ordered` | If each event's guard held when it was appended, and every buffer is released and every child joined at the end, then `checkOrder t = 0`. `checkOrder` is F02's existing definition, unedited. |
| `monitored_closed_trace_class` | For such a trace, `declare t` is 2 if the trace repeats an event and 0 otherwise. |
| `monitored_closed_trace_is_declared` | The same with single reads: `declare t = 0`. |

`proof/QCore/SourceTaskTrace.lean` is about the fragment:

| Theorem | Statement |
| --- | --- |
| `accepted_program_trace_is_ordered` | For all programs `p` and traces `t`: `lower p = some t → checkOrder t = 0`. |
| `accepted_program_trace_is_declared` | For all `p` and `t`: `lower p = some t → readsOnce t = true → declare t = 0`. |
| `accepted_program_trace_relates_to_itself` | Under the same two hypotheses, `relate t t = 0`. |
| `single_reads_are_needed` | Without `readsOnce` the `declare` statement is false. The witness is an accepted program that reads one buffer twice. |
| `ct01_program_lowers_to_the_recorded_run`, `concurrent_program_lowers_to_the_recorded_run` | Two programs lower to the run constants F02 already used. |
| `defective_programs_are_refused`, `name_reuse_is_refused` | Named refusals. |

"The checker's predicate" here means `checkOrder` and `declare`, the Lean
counterparts of `AdmittedCausalOrder`. It does not mean `ScopedTaskLedger` or
`check_task_module`: no Lean definition of their whole acceptance exists.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_task_trace.vectors.json` holds 430
programs: 69 accepted and 361 refused. It has short programs, longer accepted
programs, one-defect variants and named cases. The generator
`scripts/make_vectors.py` is deterministic.

- Lean decides every row as a theorem in
  `proof/QCore/Vectors/SourceTaskTraceVectors.lean`.
- `compiler/tests/source_task_trace_vectors.rs` renders each row to source text
  and runs it through `compile_files` and the reference run. It then compares the
  decision, the whole trace and the F02 class with Lean's. The refusal codes seen
  are pinned as Q012, Q013, Q020, Q500 and Q600.

The renderer in that test is part of the comparison and is not proved.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes, and
ends with a green baseline. The log is [mutations.log](mutations.log).

| Mutation | Side | What failed |
| --- | --- | --- |
| drop is not lowered | frontend | 68 of 430 rows differ |
| allocation payload is 0 | frontend | 67 rows differ |
| spawn uses the first worker | frontend | 32 rows differ |
| checker skips the exit check | checker | on row `short_1` the reference run refuses the leaked buffer that the checker let through |
| join logged before the result | reference run | on row `short_41` F02 refuses the trace (class 17) |
| spawn keeps the moved name | Lean | 7 vector theorems are false |
| join precedes the child's events | Lean | 7 vector theorems are false |
| return ignores live names | Lean | 6 vector theorems are false |

All 8 were caught. The first three are wrong lowerings and are caught by the
comparison with Lean. The checker and reference-run mutants stop the test on a
vector row before that comparison, in a later check of the pipeline.

## Findings

1. **A double read has no F02 order.** An accepted program that reads one buffer
   twice from the same task repeats an event, so `AdmittedCausalOrder::derive`
   refuses its run as ambiguous. This is fail-closed. It limits which programs
   can have relational native evidence.
2. **Shadowing.** The compiler admits a consumed name bound again inside a nested
   success arm. `lower` refuses any reuse of a name. Such a program is outside
   the fragment until its names are made distinct. The test
   `shadowing_in_a_nested_arm_is_outside_the_fragment` pins both facts.
3. **Lists fit the vector schema.** CONF-04 recorded that `decision-vectors/1`
   cannot carry a list of declarations. Nested `ctor` arguments (`cons`, `nil`)
   do carry lists; this card's programs use them. R05's first card needs this.

## The objects on the task route

| Object | Rust | Lean |
| --- | --- | --- |
| Source text and tokens | `lexer.rs`, `lower_source_tasks` in `source_tasks.rs` | none |
| Source program | no separate syntax tree for task statements; read from tokens | `SourceTaskTrace.Program`, this fragment only (new) |
| Lowered module | `TaskModule`, a control-flow graph | none |
| Acceptance | `check_task_module` over `ScopedTaskLedger` | custody transfer, handle and slot rules as separate models; acceptance of the fragment inside `lower` (new); no model of the whole checker |
| Trace | `execute_task_module`, then `reference_trace` | `TaskTraceRelation.Event`; `lower` for the fragment (new) |
| Trace predicate | `AdmittedCausalOrder`, `relate` | `checkOrder`, `declare`, `relate` |
| Emitted C | `emit_task_c11` | none |
| Observable events of the C | `QCORE_*` lines on stdout, read by `parse_observed_trace` | the event alphabet only; no emitter, no C or thread semantics |

## The theorems wanted

`Source`, `parse`, `toModule`, `checks`, `run`, `emit` and `Observes` name
definitions still to be written.

1. **Module.** `lower p = some t ↔ checks (toModule p) ∧ run (toModule p) allSucceed = some t`.
2. **Trace, with failures.** For every failure script `s`:
   `checks m → run m s = some t → checkOrder t = 0`.
3. **Ledger.** `checks m` implies that every ledger step taken along any path of
   `m` is admitted, and that the ledger is empty at exit.
4. **Text.** `parse text = some p → render p` and `text` have the same tokens.
5. **Emitted program.** For a Lean model `emit` of the runtime and an abstract
   interleaving semantics `Observes`:
   `checks m → run m s = some t → Observes (emit m) s o → relate t o = 0`.

Statement 5 is about a model of the C, under the premises below. In this runtime
a leaf child's events are buffered and logged by the root after the join, so only
the root writes lines. The argument needed is that a child's buffered events do
not depend on the schedule.

## What stays a premise

[Constraint 28](../../agents/evidence.md#constraint-28) still applies in full.

- **Rust and Lean correspond.** Vectors measure this on finitely many programs.
  No card below proves it.
- **Clang** compiles the emitted C as C11 means it.
- **C semantics.** The abstract semantics in statement 5 would be a declared
  reading of C11 threads, not a verified one.
- **The platform.** `thrd_create`, `thrd_join`, `malloc` and stdout behave as
  specified, and the log lines are parsed back to the events that wrote them.

## The split

Order matters inside a route. Each card proves for its grammar, binds by vectors
and shows a mutation caught. A row changes only for the grammar its card covers.

### Task route (R02)

R02's sentence today: "source-to-trace and Rust/Lean/native refinement (each
proof leg binds one fixture's digest)".

| Order | Card | Work | What it would let R02 say |
| --- | --- | --- | --- |
| 1 | `TASK-TRACE-FAILURE-SCRIPTS` | Extend `lower` with a script of refused allocations and creations and with typed worker errors. Needs a monitor that admits failure events. | the theorem covers failing runs of the fragment |
| 2 | `TASK-TRACE-LOANS-WRITES` | Add writes, shared read loans and range write leases to the fragment and the monitor. | the fragment includes loans and leases |
| 3 | `TASK-TRACE-MODULE-MODEL` | Lean `TaskModule` for straight lines and matches, its run, and statement 1. Vectors compare the lowered module, not only the trace. | the lowered module is an object of the theorem |
| 4 | `TASK-TRACE-LEDGER-ACCEPTANCE` | One Lean ledger with the steps of `ScopedTaskLedger`, and statement 3 for the fragment. | acceptance by the ledger model is proved, not only trace order |
| 5 | `TASK-TRACE-SOURCE-GRAMMAR` | Tokens to `Program` in Lean, and statement 4. Resolves shadowing by renaming. | the theorem starts at tokens |
| 6 | `TASK-TRACE-EMITTED-EVENTS` | Lean model of the runtime's start, collect and log functions, an interleaving semantics, and statement 5. | "native" is replaced by "native, under the declared C11 thread reading" |

After card 6, R02 keeps its Rust correspondence, Clang and C sentences.

### Other rows

| Row | Card | Sentence today | Work | What would move |
| --- | --- | --- | --- | --- |
| R05 | `AXIS-DECLARATION-VECTORS` (first) | "bound to Rust by matching example rows, not a parser refinement" | Vectors over every declaration list up to a small length, comparing `SourceValidation.collectErrors` with `StaticEnvironment::check_all`: kinds, positions and order. | "matching example rows" becomes "decision vectors over all lists up to the stated length" |
| R05 | `AXIS-DECLARATION-GRAMMAR` (second) | "it is not a parser refinement" | Lean parser from tokens to `List Decl` for the `dimension` and `quant axis` forms of `parser.rs`. Prove it inverts a printer, and that validity of the text is `collectErrors = []`. Model the slice buffer `frontend.rs` rebuilds and prove each error index maps to its own declaration. Vectors over token lists. | the sentence would name the token grammar as proved; the lexer and the Rust correspondence stay premises |
| R04 | `SCALAR-CALLS-TYPE-SOUNDNESS` | "No type-checker soundness or whole-compiler refinement theorem." | A checker in Lean for the `ScalarCalls` expressions, statements and functions. Prove that a checked, non-recursive program returns a value of its declared type or faults by a named arithmetic rule. Vectors against `source.scalar-calls.v1`. | "No type-checker soundness" gains the exception "outside the scalar-calls fragment"; "whole-compiler refinement" stays |
| R07 | `LITERAL-READER-THEOREM` | "The Lean model above states the i32/i128 rule only" | One Lean reader from sign and digits to a value for every integer type and width, on `ScalarTypes.fits`, with vectors at each reading site CONF-19 listed. | that sentence is dropped for integers; floats stay |
| R07 | `LITERAL-C-RENDERING` | "no parser/Rust/C refinement proof is claimed" | Model `c_i32` and `scalar_types::c_literal`. Prove that the rendered C expression evaluates to the literal, including each minimum, under a declared C constant-expression reading. | the sentence would exclude integer literal rendering |
| R03 | `MUTEX-SOURCE-TRACE-FRAGMENT` | "no source/Rust/native refinement" | A fragment with one mutex and one `with lock` body per worker. Prove that its lowering passes `MutexInvariant.run`. | "no source" gains the fragment as an exception |
| R01 | `LIVENESS-SOURCE-TRACE-FRAGMENT` | "no arbitrary-source extraction" | Needs `CONF-LIFETIME-SOURCE-LOWERING` first, since no source reaches `check_concurrent` today. Then the same shape as this card over `Concurrency.run`. | the lowered grammar is named as covered; "arbitrary-source" stays |

## Proposed row text (not applied)

R02, replacing "source-to-trace and Rust/Lean/native refinement (each proof leg
binds one fixture's digest)":

> source-to-trace refinement beyond the straight-line owned-transfer fragment of
> `QCore.SourceTaskTrace` (there, every accepted program's all-success trace is
> proved to pass the F02 order check, and the compiled route is compared with
> the Lean lowering on 430 vectors, not proved equal to it), and any
> Rust/Lean/native refinement (each case's proof leg still binds one fixture's
> digest)

R01, R03, R04, R05 and R07 do not move.

## Files

- `proof/QCore/TaskTraceMonitor.lean`, `proof/QCore/SourceTaskTrace.lean`: the
  definitions and proofs.
- `proof/AuditSourceTaskTrace.lean`: axiom audit of every public theorem and
  every vector theorem.
- `proof/QCore/Vectors/SourceTaskTraceVectors.lean`, `proof/QCore.lean`:
  generated.
- `crates/qcore-core/tests/vectors/source_task_trace.vectors.json`: the vectors.
- `compiler/tests/source_task_trace_vectors.rs`: the Rust side.
- `docs/reports/conf-source-trace-refinement/`: this report, its scripts, the
  mutation log and the amendments.

Likely to conflict: `proof/QCore.lean` with any card adding a Lean module.
Regenerate it.

## Gate

Scoped gate at `12a0f1427` against base `68ec4a45e`. The commit after it changes
only this section and the amendments' `measured_tip`. Logs are private, under
`private/gate/` and `private/logs/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits | 0 | 737 audits; this card adds 1 |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 12504 passed, 0 failed, 27 ignored |
| two reevaluation probes | 0, 0 | |
| Windows-target Clippy (`x86_64-pc-windows-msvc`, the new test) | 0 | |
| LLP64 fixture scan | 0 | 0 counted |

Not run: the native C of any vector program, and the full or landing gate. The
vectors compare the reference run, not a compiled binary.
