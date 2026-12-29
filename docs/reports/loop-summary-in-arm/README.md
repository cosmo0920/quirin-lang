# LOOP-SUMMARY-IN-ARM: a summarized loop inside a branch arm

Follow-up `LOOP-SUMMARY-IN-ARM` (recorded by `CONF-14`), requirement row R06.
Base `7745d77e0`, implementation commit `4cde79014`; `d0e84c434` adds one control.

**Increment.** On the sequential route a `[| #summarize |]` loop may stand in an
arm of an `if`, at any depth, and in the statements after a branch one arm of
which returns. It was refused there (`Q097`). The branch joins the arms'
summarized flows and their identity models, so a loop that leaks or releases in
one arm only is still refused.

## What is admitted

```text
let x = qcore_acquire(1, true, Failure);
if (1 < 2) {
    [| #summarize |]
    for i in 0..3 { let y = qcore_acquire(2, true, Failure); drop y; }
} else { }
drop x;
```

- **One arm or both.** Two loops of different counts and bodies join when their
  net changes and the custody they leave agree.
- **A release in both arms**, in a loop, outside one, or one of each.
- **Nested arms, `else if` chains and hoisted continuations.** The continuation
  needed no design of its own: it is already lowered inside the arm that reaches
  it, and the same rule applies.
- **A parameter-bounded loop** in an arm is checked against its maximum, zero
  iterations included. It is not run (below).

## The rule that was missing

The ownership join compares the names each arm bound, released ones included. An
arm whose loop binds and drops `y` therefore never agreed with one that does not.
`OwnershipOp::Scope` ends the names of the loop's body with the loop:

- a name that still holds a resource there is **refused** (`LiveAtScopeEnd`),
  never forgotten;
- a release or a move of a resource acquired outside the loop **stays** visible to
  the join.

It wraps a summarized loop in an arm and nothing else, so an acquisition that is
only in an arm keeps its `Q103`.

## What is refused

| shape | code |
|---|---|
| a loop that leaks in one arm (the conditional leak) | Q046 |
| a loop that releases an outer resource in one arm (the conditional double release) | Q046 |
| equal net changes over different resources | Q046 |
| an acquiring loop in an arm that `&&` or `\|\|` writes more than once, a hoisted continuation included | Q097 |
| one identity in the loops of both arms | Q202, or Q099 when a body repeats |
| a body that repeats and is not the identity | Q099 |
| a nonzero-net body under a parameter bound | Q200 |
| a count of 0 or above 4096 | Q098 |
| a leak before the arm's `return` | Q202 |
| a call that passes a loop's count, **a forwarded one included**, in an arm or after a branch that returns | Q500 |
| a call of a function whose parameter-bounded loop is in an arm | Q500 |
| a called function without arguments that acquires in an arm | Q200 |

`&&` and `||` are eliminated by writing an arm in several places, and an identity
has one acquisition in a function. The cleanup lowering refused the copy already;
`Q097` says why and what to write instead.

Forwarding (`LOOP-SUMMARY-PARAMETER-FORWARDING`): both `Q500` refusals of calls
existed. They now name the arm as the reason.

## What moves

- **Newly admitted:** the shapes above, `Q097` before. One assertion of
  `source_loop_summary.rs` (an empty loop in an arm) is now a positive case.
- **Message only:** the `Q500` of a call that passes a count in an arm.
- **Emitted bytes, output and refusals of tracked programs: none.** `check` and
  `emit` of the 517 tracked `.qr` files give the same exit, output and C at the
  base and here; 196 of them emit C.
- **No** verdict lock, golden or contract pin.

## Evidence, by kind

- **Source route** (`compiler/tests/source_loop_emission.rs`, eight new tests).
- **Native runs** (same file, ASan and UBSan, Linux host, 64 bits): 18 runs of
  admitted programs. Twelve are six programs with the arm taken and not taken: one
  arm, both arms with different effects, a release in both arms (two forms),
  nested arms and an `else if` chain. Four go through a hoisted continuation, one
  has a call beside the branch and one a `||`. Each native trace is the reference.
  Thirteen are also compared with a program that has no branch and no loop, and the
  others with a written trace or its length. An allocator that refuses in the arm's
  second iteration releases that iteration's resource and the entry's.
- **Unit test** (`qcore-core`, `ownership`): the scope's joins and refusals.
- **Model** (`QCore.SourceLoopArm`, 15 theorems). It models the scope, the join
  and the count of copies. It is not a refinement of the compiler or the C.
  - `scope_hides_nothing_live`, `live_name_refused`: nothing live is forgotten;
    `unscoped_acquiring_arm_never_joins_empty`: why the scope is needed;
  - `balanced_loops_join`: balanced loops join at every pair of counts, zero
    included; `leaking_loop_arm_refused`, `release_joins_only_a_release`: the two
    refused shapes;
  - `exact_arms_join_iff`, `one_arm_nonzero_net_refused`,
    `joined_flow_covers_both`, `maximum_arm_joins_and_covers`: the joined flow;
  - `copies_count_the_arms`, `copies_admitted_iff_identities_once`: a condition is
    admitted exactly when each acquiring arm is written once.
- **Binding** (`source_loop_arm.vectors.json`, 264 rows, each compared with the
  compiler's decision on a program): 198 of `arms_admitted` (30 admitted), 10 of
  `maximum_arm_admitted`, 56 of `copies_admitted` (29 admitted).
- **CT mapping**: none added.

The condition of a branch on this route is decided at check time, so a native run
takes one arm. Both arms are emitted. A loop that runs zero times is the arm not
taken and the model's zero count: the literal `0..0` stays `Q098`.

## What changed

- `crates/qcore-core/src/ownership.rs`: `OwnershipOp::Scope`,
  `OwnershipError::LiveAtScopeEnd`.
- `crates/qcore-verification/src/driver/loop_summary.rs`: lowers the loop in an
  arm; the identity check of a body starts from the whole path to the loop.
- `crates/qcore-verification/src/driver.rs`: the enclosing operations of an arm,
  `ConditionTree::arm_copies`.
- `crates/qcore-verification/src/driver/loop_call.rs`: the named `Q500`.
- `crates/qcore-frontend/src/whole_program.rs`: identities inside a scope.
- Spec §L10 and §L21, grammar G02 and G02i-branch.

## Mutations

[`scripts/mutate.py`](scripts/mutate.py) applies 23 mutations to a scratch copy;
22 are caught, and the baseline passes before and after
([`mutations.log`](mutations.log)).

- `scope-takes-the-arm` survives. It wraps the whole arm in the scope, not the loop
  only. That differs only when the arm binds a name before its loop, and every such
  binding is refused before the join (`Q044`, `Q103`). It is recorded as equivalent
  on this route, not as covered.
- `copies-outer-arm-only` survived the first run: no control had a copied arm that
  acquires in a branch of its own. The control was added.

## What stays open

The follow-up is discharged, the hoisted continuation included. New:
`LOOP-SUMMARY-ARM-EMISSION`, a parameter-bounded loop in an arm, and a call that
passes a count in one, have no emitted form.

## Row edit for the integrator (not applied)

R06 `remaining_boundary`: replace "loops in branch arms (LOOP-SUMMARY-IN-ARM) are
refused." with:

> a summarized loop may stand in a branch arm and in a hoisted continuation, where
> the branch joins its summary and its identity models (LOOP-SUMMARY-IN-ARM: a leak
> or a release in one arm only is refused at Q046, an acquiring arm that a
> connective writes twice at Q097; proved in the model, native runs of literal
> counts), and a parameter-bounded loop there is checked and never run
> (LOOP-SUMMARY-ARM-EMISSION, Q500 at the call).

R06 `entry_points`: add
`crates/qcore-core/src/ownership.rs::OwnershipOp::Scope`. R06 `mechanized`: add
`proof/AuditSourceLoopArm.lean`. The status word does not change.
`docs/reviews/r0_3/acceptance.json` carries the same sentence and the follow-up's
name.

The audit file `proof/AuditSourceLoopArm.lean` is new: the matrix's
`lean_audits` and `lean_audit_files` are regenerated at landing.

## Files likely to conflict

`crates/qcore-verification/src/driver.rs`, spec §L10 and §L21, grammar G02, and
generated `proof/QCore.lean`, `docs/reports/INDEX.md` and `docs/reports/README.md`.

## Gate

`scripts/gate_scope.py --base 7745d77e0` on `54053580a`: 8 steps passed, exit 0.
The later commit changes this file only.

| step | exit | count |
|---|---|---|
| submodules, fmt, clippy (host, all targets) | 0 | |
| Lean, all audits | 0 | 777 |
| Python suite | 0 | 939 |
| Rust suite | 0 | 13186 passed, 0 failed, 28 ignored, 895 units |
| two re-evaluation probes | 0 | |
| the new Lean modules and audit on Lean 4.37.1 | 0 | 1 audit, 21 theorems |
| clippy 1.100.0, host and `x86_64-pc-windows-msvc`, the three changed crates and `qcore-compiler` | 0 | |
| LLP64 scan of the changed tests | 0 | 0 found |
| `gen_decision_vectors.py --check` | 0 | 127 files |

The Windows tests were linted and not run. The scoped gate leaves the provider
workspace to the landing gate, although `qcore-provider-conformance` depends on
`qcore-core`. A full Lean build needs more than 12 GB:
`proof/QCore/ExecutionCoverage.lean`, which this card does not touch, peaks at
12.8 GB alone.
