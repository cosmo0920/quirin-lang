# FQ-79: NULL-MEMBER-COPY-TEST-PATH

Card **FQ-79**, follow-up `NULL-MEMBER-COPY-TEST-PATH` (recorded by
FB-PLUGIN-DESCRIPTOR-NONNULL-SCOPE; triage FT-3, effort S, gateway). Branch
`card/fq-79-null-member-copy-test-path`. Briefed base `892c0d37b`; the
branch was created on `fa88eb594` (two `origin/main` commits above
`892c0d37b`, see Findings), so the card's own diff is `fa88eb594..`.
Commits: implementation `f5ce47ade`, prediction `9a2356fd7`, records
(this report).

## Increment paragraph

See `increment_paragraph` in
[integration-amendments.json](integration-amendments.json).

## The gap, re-checked at base

Still open at `fa88eb594`. Rule 14z's caller check (`scope_obligation` in
`null_deref/walk.rs`) reads the actual's member from the caller's facts on
the path `ins->p` only. An assignment `p = ins->p` gave `p` a fresh value
identity and kept nothing linking it to the path, so a later
`if (!p) continue;` refined `p` alone. The call
`flb_input_instance_pre_run(ins, config)` then read `ins->p` as a
memory-field candidate. Rule 14z stated this ("a copy tested before the call
... leaves `ins->p` a candidate").

## What changed

The walk links a tracked local to the memory path it was assigned from
(`State.copies`: copy id ↦ path key and link).

- **Set.** `C = V->FIELD` and `T *C = V->FIELD;` (a pointer-typed tracked
  local, the stored value's place a memory path not rooted at `C`) link `C`
  to the path, `Exact`.
- **Carried.** When a refinement or a dereference gives `C` (or any
  tracked variable sharing its value identity) a fact, a non-null fact is
  written to the linked path, unless the path already holds a non-null fact
  of its own. A NULL or possibly-null fact is never carried, so the change
  creates no violation and no `Unsafe`.
- **Ended.** Assigning or re-declaring `C`; assigning the root `V`
  (`forget_rooted`); assigning the path or an object holding it; a scalar
  store; a label widening (`widen_all`); a join where either side lacks the
  same link.
- **Kept across a call or a memory store** only when the path names a
  stable member in force (rule 14x, `stable_member_of_key`): the link
  becomes `Kept(TAG.FIELD)`, and a fact carried through it is
  `null_member_scope::persist`'s, carrying `stable:TAG.FIELD`, so the row
  depends on the stable declaration and is demoted if it is withdrawn.
  Without a stable member, every link ends.

### File by file

- `crates/qcore-core/src/null_member_scope.rs`: `CopyLink`, `CopyEvent`,
  `copy_link_after`, `join_copy_links`, `copy_fact_for_path` (the decisions,
  pure).
- `crates/qcore-c-gateway/src/null_deref/walk.rs`: `State.copies` (dead,
  entry, join, `widen_all`); `set_value` carries the fact; `key_through`,
  `unlink_variable`, `link_copy`; `forget_rooted`, `memory_written`, the
  `Var` and `Path` arms of `store`, and `DeclStmt` maintain the links.
- `crates/qcore-c-gateway/tests/null_member_invariant_scope.rs`: four tests
  (below), and the `support/decision_vectors.rs` harness.
- `crates/qcore-c-gateway/tests/vectors/null_member_copy.vectors.json` (new,
  30 rows in three tables: `after` 20, `join` 4, `transfer` 6) and the
  generated `proof/QCore/Vectors/NullMemberCopyVectors.lean`.
- `proof/QCore/NullMemberCopy.lean`, `proof/AuditNullMemberCopy.lean` (new),
  the generated `proof/QCore.lean`.
- `docs/agents/rules/14z.md` (amended in place) and the generated
  `docs/agents/gateway.md`.

No other file under `crates/*/src` changes.

## Lean

`QCore.NullMemberCopy`, beside `QCore.NullMemberScope` and on its heap
(`Heap`, `Ev`, `step`, `stable`, `keeps`), models the link (`Link`:
`exact`, `kept`), the events, `after`, `join` and `transfer`, and the
invariants `inv .exact c h o := h o = some c` and
`inv .kept c h o := c = false → h o = some false`. Eleven theorems, plus the
three generated `*_vectors_hold` and three `*_vectors_count`, all audited by
`proof/AuditNullMemberCopy.lean`. Each depends on nothing, on `propext`, or
on `propext` and `Quot.sound`: no placeholder, no project axiom.

- `exact_gives_kept`: the exact invariant implies the kept one.
- `a_link_survives_a_stable_write`: a link `after` keeps across a memory
  write satisfies the kept invariant after any step of a stable trace that
  does not end the object (through `NullMemberScope.step_keeps`).
- `assignments_end_the_link`, `nothing_survives_without_stability`: every
  assignment and scalar store, and a memory write without a stable member,
  end the link.
- `only_non_null_is_carried`, `a_carried_fact_holds`: a carried fact is
  non-null, came from a non-null fact, and is true of the member.
- `join_is_sound`: the joined link's invariant holds when either side's does.
- `a_tested_copy_discharges_the_scope_entry`: a linked copy tested non-null
  gives the scope's entry obligation, so with the member stable along the
  callee's trace every scoped read sees it non-null (through
  `NullMemberScope.a_scoped_use_sees_non_null`).
- `an_unstable_write_breaks_the_link`, `a_kept_link_carries_no_null`: the
  two counterexamples behind the fail-closed choices (an unproved store
  breaks the equality; a NULL copy says nothing of a kept member).
- `a_link_is_never_strengthened`: no event yields an `exact` link.

## Controls

`crates/qcore-c-gateway/tests/null_member_invariant_scope.rs`, each on a real
Clang AST:

| Test | Shape | Result |
| --- | --- | --- |
| `a_tested_copy_of_the_member_discharges_the_scope_check` | no stable member: `n = s->next; if (!n) return 0; scoped(s)`, the declaration form, a dereference of the copy, and the Fluent Bit loop shape (`continue`) | the caller's `s->next at scoped` check `proved`, no `stable:` proof or dependency; the first two rows `Safe` |
| `a_broken_copy_link_leaves_the_path_a_candidate` | a call between copy and test; the copy reassigned; the root reassigned; the path assigned; `s = s->next`; the NULL arm (`if (n) return 0;`); a link on one arm only | each check `candidate`, each row `Unknown` |
| `a_stable_member_keeps_the_copy_link_across_a_call` | `next` stable: a call between copy and test; the copy reassigned after the call; no call | `proved` with `result:stable:S.next` and the row's `stable:S.next` dependency (`Safe`); `candidate`; `proved` without a stable proof |
| `null_member_copy_decision_vectors_hold` | the 30 vector rows | `copy_link_after`, `join_copy_links`, `copy_fact_for_path` agree with the Lean; a kept link's fact carries `stable:S.next` |

Mutation checks, run by hand and reverted: with `copy_fact_for_path`
returning `None` the two positive tests fail; with `copy_link_after` always
keeping the link the negative and stable tests fail.

The existing suites of the null property and member reading (48 test
binaries named `*null*`, `*member*`, `*scope*`) pass except
`nullable_lazy_constructor::the_other_shapes_stay_refused_without_a_leak`,
which fails at the branch's parent `fa88eb594` without this card (Findings).

**Adversarial enrolment.** None. `adversarial_never_safe.json` drives
custody verdicts; this card changes a null-property reading and adds no rule
id. The never-Safe shapes it guards (a broken link) are the negative control
above.

## Measurement

**Not run.** The slice route (`fluent-bit-tail-pause`, the route the
follow-up was measured on) was scripted, base `fa88eb594` against tip
`f5ce47ade`, one side after the other under one `audit` slot each
([scripts/measure.sh](scripts/measure.sh), comparison
[scripts/null_compare.py](scripts/null_compare.py), prediction
[PREDICTION.md](PREDICTION.md)). Both sides' release binaries and checkers
built (base binary in `private/fq79/base/`). The base route then waited
1 h 02 min in the audit queue behind a draining integration rust-suite and
another queued one, without being admitted, and the tip route would have
queued behind two more rust-suites. Both were stopped with the scoped gate
(below); the remaining re-measurement is recorded in the amended follow-up.
`sh docs/reports/fq-79-null-member-copy-test-path/scripts/measure.sh base
TREE` then `... tip TREE` and `null_compare.py private/fq79/base
private/fq79/tip` reproduce it.

## What stays open

- **The re-measurement** (slice route): not run, queue-bound (Measurement).
  The follow-up is amended to name only it.
- The reverse direction (a test of the path refining the copy) is not
  needed by the follow-up's rows and is not registered.

## Findings

- **The branch is not at the briefed base.** The worktree's branch starts at
  `fa88eb594`, two `origin/main` commits (`bf3bc6e91`, `fa88eb594`, custody
  fixes in `legacy_transfer.rs` and others) above the briefed base
  `892c0d37b`. Sibling cards FQ-77, FQ-78 and FQ-80 contain the same two.
- **`fa88eb594` breaks a custody test.**
  `cargo test -p qcore-c-gateway --test nullable_lazy_constructor` passes at
  `892c0d37b` and `bf3bc6e91` (15 passed) and fails at `fa88eb594`
  (`the_other_shapes_stay_refused_without_a_leak`: "the replay must
  reproduce the custody work list", `legacy_joined_leak_witness.rs:461`).
  This card does not touch custody; it is outside its scope and not fixed
  here.

## Files likely to conflict

`crates/qcore-c-gateway/src/null_deref/walk.rs` (FQ-64 also edits it, in
`member_store`, `store`'s member branches and the fill handler; this card
edits `State`, `set_value`, `forget_rooted`, `memory_written`, `store`'s
`Var`/`Path` arms and `DeclStmt`, so the hunks are disjoint but adjacent in
`store`), `crates/qcore-core/src/null_member_scope.rs` (appended),
`crates/qcore-c-gateway/tests/null_member_invariant_scope.rs`, the generated
`proof/QCore.lean`, `docs/agents/gateway.md` and `docs/reports/INDEX.md`.

## Gate

Scoped card gate on `f84a47ed8`, `sh private/toolchain/env.sh python3
scripts/gate_scope.py --base 892c0d37b --out private/gate` (steps
`private/gate/*.log`):

| Step | Exit | Counts |
| --- | ---: | --- |
| submodules | 0 | 1 |
| `cargo fmt --check` | 0 | |
| `cargo clippy --all-targets -D warnings` | 0 | |
| Lean (`check_lean_audits.py`, all: a proof root changed) | 0 | **696** audits |
| Python suite | 0 | 938 tests |
| rust suite | **not run** | queued 50 min in the audit queue (position 4 of 5, behind a draining integration rust-suite, this card's own base audit and another rust-suite); stopped under the brief's one-hour rule |

The rust suite did not run. Its expected failure, from the Findings, is
`nullable_lazy_constructor::the_other_shapes_stay_refused_without_a_leak`,
which fails at `fa88eb594` without this card.

Also run:

- `cargo test -p qcore-c-gateway` over the 48 null, member and scope test
  binaries: all pass except that one (above).
- `cargo clippy -p qcore-core -p qcore-c-gateway --all-targets -D warnings`
  and Windows-target `cargo clippy --target x86_64-pc-windows-msvc -p
  qcore-core -p qcore-c-gateway --all-targets -- -D warnings`: exit 0
  (`private/fq79-winclippy.log`).
- `gate_lean.py --module QCore.NullMemberCopy --module
  QCore.Vectors.NullMemberCopyVectors --audit AuditNullMemberCopy.lean`:
  exit 0.
- `gen_decision_vectors.py --check` (55 files), `gen_lean_roots.py --check`
  (807 modules): exit 0.
- `apply_amendments.py --check`: exit 0. `check_report_hygiene.py`: pass.
- LLP64 fixture scan over the diff: 0 counted (one pre-existing uncontracted
  `memset` declaration, not counted).

## Conformance verification

Re-verified on `d6e55bfef`:

- **Dedicated Fluent Bit loop regression** added in
  `crates/qcore-c-gateway/tests/null_member_copy_test_path.rs` (3 tests,
  LLP64-safe, `llp64_fixture_scan.py`: 0 counted, 0 found), mirroring
  `flb_input_pre_run_all` and `flb_input_exit_all` (`for (...) { p = ins->p;
  if (!p) continue; scope_call(ins); }`) across positive (exact link without
  `stable`; kept link across an intervening call with `stable`) and negative
  fail-closed controls (untested copy, overwritten copy before test,
  intervening call without `stable`, loop body reassigning `ins->p`).
- **Rust & Lean checks**: `cargo test -p qcore-core --test null_member_scope`
  (3 passed), `cargo test -p qcore-c-gateway --test null_member_copy_test_path
  --test null_member_invariant_scope` (3 + 12 passed), `cargo clippy --lib --
  -D warnings` (exit 0), `cargo fmt --check` (exit 0), and
  `python3 scripts/gate_lean.py --module QCore.NullMemberCopy --audit
  AuditNullMemberCopy.lean` (2 targets built, 1 audit / 17 audited theorems
  passed).
- **Slice measurement (`scripts/measure.sh`)**: not executed on this host
  because `measure.sh` references external paths
  `/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh` and
  `/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs/private/w47-tail/attempt-1/prep/`
  (prepared Fluent Bit checkout and `compile_commands.json`), which are not
  present on this host.

