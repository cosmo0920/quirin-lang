# MUTEX-RAISE-CONTINUES-THE-TRACE: a raise ends its task

Row R03. Base `93f777dc8`.

**Increment.** On `source.mutex.guard.v1`, `raise E::V;` used to end only its
own critical section: later statements still ran in the emitted C, and a later
raise replaced the recorded error. By the user's decision the compiler now
refuses, at `Q600`, every statement of a task after the critical section that
task raised in. The cleanup the compiler emits is unchanged. The Lean lowering
has the same refusal, and Lean proves that only cleanup follows an error exit.
No program becomes newly accepted.

## The behaviour before, measured natively

At the base, seven accepted programs were compiled, linked with a printing
diagnostic sink and run once each under ASan and UBSan (Clang 21, Linux).

| Program | Exit | After the first `error-exit` line |
| --- | --- | --- |
| one raising section | 1 | cleanup only |
| a raise, then a section that writes | 1 | `lock`, `open`, `write 1 0 4`, `close`, `unlock`, then cleanup |
| a raise of `First`, then a raise of `Second` | **2** | `lock`, `error-exit 2 2`, then cleanup: `First` is lost |
| a raise, then a worker | 1 | `spawn`, the worker's section, `join`, then cleanup |
| a raise in an inner section, then a write in the outer one | 1 | `open`, `write`, `close`, `unlock`, then cleanup |
| a raise in an inner section, then `close` in the outer one | 1 | `close`, `unlock`, then cleanup |
| a raise in an inner section that ends both | 1 | `unlock` of the outer lock, then cleanup |

So finding 1 of [the fragment report](../mutex-source-trace-fragment/README.md)
holds in a run, for nested sections too.

## The boundary

A raise ends the **task** that performs it. The lowering records which task
raised, and refuses the next statement of that task wherever it stands. The
diagnostic is on that statement:

> `` `raise E::V;` ends its task, so no statement of that task may follow the
> critical section it leaves; the compiler itself releases enclosing locks, joins
> children and destroys payloads ``

| Shape | Now |
| --- | --- |
| A statement after `raise` in the same section | refused (`Q600`), as before |
| Any statement of the entry after its raising section: declaration, bare access, `wait`, section, second raise, worker block | refused |
| A raise in a nested (ranked) section, then a statement of an enclosing section: access, `open`, `close`, `grow`, `drop`, guard-local child, raise | refused |
| The same, then a statement after the enclosing section | refused |
| A statement of a worker after the worker's raising section, with or without `share … under …`, a nested worker included | refused |
| A raise in a nested section that ends every enclosing body | accepted; the enclosing locks are released |
| A raising worker, then statements of its **parent** | accepted: another task. The parent joins the worker first, and such a trace is still published without C |
| A raise after a worker or a guard-local child | accepted: a child block is joined where it closes |
| A raise after `grow` and `close` in the same section | accepted |

**A live child at a raise** cannot be written on this route: a child block is
joined at its closing brace, and a child cannot raise in its parent's section
(`Q600`, unchanged). So no join was lost.

**Shapes that can no longer be written.** An enclosing section cannot keep its
invariant open, or a borrow live, across an inner section that raises. Closing
or dropping it afterwards is a statement (`Q600`); leaving it out is refused by
the checker, as before (`Q613`, `Q615`). It must be settled before the inner
section starts. The compiler does not invent a `close`, which would declare the
invariant restored on the program's behalf.

**A changed code, not a new refusal.** A program that was already refused and
has a statement after the raise may now report this `Q600` first, for example
`open g; raise E::V;` followed by a section (`Q614` and its cascade before).

### Other routes that accept `raise`

The first three were probed at the tip through `compile_files`; the error region
and `source.epoch.bound.v1` were read from their source.

- `source.task-mutex.v1` has no `raise` statement and no error declaration in
  its grammar. A module with either falls to the mutex route and is refused at
  its `spawn` (`Q600`), before and after.
- The scoped-task route already refuses it (`Q500`, "unreachable statements after
  return/raise"), after an enclosing `thread scope` too. A raise with an unjoined
  child is refused (`Q600`, `ScopeBusy`).
- The composed epoch route lowers its tasks through that route and gives the same
  `Q500`. Its error region refuses a statement after the decided error edge.
- `source.epoch.bound.v1` runs nothing and has no `raise`.

None of them has the defect, and none was changed.

## Newly refused programs

- **Tracked `.qr` programs, fixtures, goldens and CT cases: none.** The tracked
  programs that raise in a mutex section are `CT29/case.qr`, `CT29/restored.qr`
  and their copies in `docs/reports/remaining-t03/`. The raise is the last
  statement of the entry in each. `ct_corpus`, `ct_mutex_guard_proof_leg` and
  the CT29 golden pass unedited.
- **Test sources: none written by hand.**
- **Generated vector programs: seven were accepted.** `accepted_5`, `accepted_7`,
  `accepted_38`, `accepted_43`, `accepted_47`, `edited_24` and
  `raise_then_another_section`.
- Three more vector programs were refused by the check and are now refused by
  the lowering: `edited_21`, `edited_22`, `edited_72`.

### Moved rows

`scripts/make_vectors.py` of the fragment card has the new rule. It draws the
same random programs and then keeps a raise only where it is last in its task.

- Same program, new answer: `raise_then_another_section` (accepted to not
  lowered) and `edited_22` (check refuses to not lowered).
- Program changed, same answer: the five `accepted_*` rows above and `edited_21`,
  `edited_24`, `edited_26`, `edited_47`, `edited_72`, `edited_76`.
- 11 named rows added.
- Pinned counts: 95 accepted, 208 checked and refused, 250 not lowered become
  99, 207 and 258, of 564.

No emitted byte, verdict lock, digest or CT expectation moved.

## Lean

In `proof/QCore/SourceMutexTrace.lean`, `lowerItems` and `lowerStmts` refuse a
statement after a raising section of the same task. The four theorems of the
fragment keep their statements. New:

| Theorem | Statement |
| --- | --- |
| `error_exit_is_followed_by_cleanup_only` | In every lowered trace, an error exit of the entry is followed by exactly the destruction of the mutex and the payload; a worker's is followed at once by that worker's join. |
| `entry_statement_after_a_raise_is_refused` | `lower` is `none` for every program with an entry statement after a raising section of the entry. |
| `worker_statement_after_a_raise_is_refused` | The same inside any worker. |
| `entry_continues_after_a_worker_raises` | One whole trace, written out. |

They are about the Lean lowering. The Rust route is compared with it on 564
vectors, not proved equal ([constraint 28](../../agents/evidence.md#constraint-28)).
**Nested sections are outside the Lean fragment**: their half of the boundary
rests on the tests below only (`MUTEX-SOURCE-TRACE-WIDER-FRAGMENT`).

## Controls

- `crates/qcore-frontend/tests/source_mutex.rs`: 21 refused programs, each with
  the refused statement checked; 6 accepted ones, each with the exact events
  after the error exit; the two unsettled enclosing sections.
- `compiler/tests/checked_mutex_guards.rs`: three accepted programs run natively
  under ASan, UBSan and LSan with exit status 1 and equal to the reference run;
  the two-raise program is refused at its second section.
- `compiler/tests/fixtures/diagnostic_goldens`: one `Q600` golden for the message.
- [scripts/mutations.py](scripts/mutations.py), log in
  [mutations.log](mutations.log): six Rust and three Lean mutants, all caught, and a
  green baseline last. Forgetting the enclosing sections is caught by the
  frontend suite alone, since the Lean fragment has none.

## Proposed row text (not applied)

R03, in `remaining_boundary`: replace "on 553 vectors" with "on 564 vectors".
`full_conformance` stays false.

## Follow-ups

`MUTEX-RAISE-CONTINUES-THE-TRACE` is retired. `MUTEX-SOURCE-TRACE-WIDER-FRAGMENT`
is amended: when nested sections enter the fragment, the refusal and
`error_exit_is_followed_by_cleanup_only` must cover them. What a worker's raise
means to its parent at the join stays with
`MUTEX-SHARE-CROSS-EMISSION-CHILD-ERROR-EXIT`.

## Files likely to conflict

`docs/QCORE_SPEC_r0_3.md` (§L16.3), `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`
(G02c), `goldens.json` (one case at the end), and the generated
`docs/agents/concurrency.md`, `docs/reports/INDEX.md` and `docs/reports/README.md`.

## Gate

Scoped gate at `6dcc8d669` against base `93f777dc8`, exit 0. The commit after it
changes only this section and the amendments' `measured_tip`. Logs are private,
under `private/gate/` and `private/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean, scoped | 0 | 2 modules, 1 audit |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 12895 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| `check_lean_audits.py`, all | 0 | 754 audits; this card adds none |
| Clippy 1.100.0, frontend and compiler, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| LLP64 fixture scan | 0 | 0 counted |

Not run: the full or landing gate, the provider gate, any test on Windows or macOS.
