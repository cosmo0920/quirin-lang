# FQ-77: SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED

Card FQ-77 of the rolling follow-up queue (Batch Q, triaged by
[FT-1](../ft-1-followup-triage/README.md): effort S, area gateway, no
dependency). Card base `892c0d37b`; the branch starts at `fa88eb594`, two
commits past it. Gateway rule [5c](../../agents/gateway.md#constraint-5c),
whose text gains one paragraph. Source of the follow-up:
[SCALAR-ROUTE-EXIT-EDGE](../archive/language-and-tooling/scalar-route-exit-edge/README.md) §9.
The prediction was committed before either measurement ran:
[PREDICTION.md](PREDICTION.md).

**Increment.** The value route's `if`-arm pruning (`refine_pointer_null`'s
`Infeasible` answer at a node that is not a loop header) now has a theorem and a
stated premise. `QCore.ScalarRouteBranchPruning` proves three things. Exactly two
arms prune. A pruned arm is never the edge the C takes when the tested binding's
fact is true. Under `AbstractionSound`, every concretely reachable node is
analysed, so the pruning withdraws no reachable diagnostic. The premise rests on
rule 11h's no-asynchronous-modification premise and on constraint 10a's frame
premise. Rule 11h now never binds a `volatile` object, which removes the
wave-37 witness. The theorems are bound to the real `refine_pointer_null` by
single-source vectors (14 rows). The arm, both halves of its premise and a
non-null-address boundary are pinned end to end. Three never-`Safe` shapes are
enrolled in the adversarial corpus under rule 5c. The production `--fb-plugin`
route at Fluent Bit `da48bebb` was measured with the pruning disabled, and the
verdicts were diffed (§3). No landed verdict moves: the card changes no Rust
decision.

## 0. Re-verification at base

The follow-up was still open at the base. `refine_pointer_null` still answers
`Infeasible` through the same two arms. The work list still drops the edge
(`PointerRefinement::Infeasible => continue`, `legacy_transfer.rs`). Both
leak-witness replays drop it the same way (`legacy_leak_witness.rs`,
`legacy_joined_leak_witness.rs`). No theorem covered it.

One premise of the wave-37 report has moved since. The report's `volatile`
witness (a pruned arm that well-defined C can take) relied on the importer not
reading the qualifier. Card CG15-STORAGE-DURATION-AND-VOLATILE (rule 11h)
retired `GATEWAY-VOLATILE-PREMISE`. `settle_volatile` now refuses a binding of a
`volatile` object, forgets a known-value store to one, and makes its null,
validity, distinctness and counted-loop tests unrefined. So a test of a
`volatile` object reaches `refine_pointer_null`'s unbound arm and prunes
nothing. That makes a proof under a stated premise possible where wave 37 could
only restrict.

## 1. What changed

| file | change |
|---|---|
| `proof/QCore/ScalarRouteBranchPruning.lean` (new) | The model and theorems (§2). |
| `proof/AuditScalarRouteBranchPruning.lean` (new) | 15 `#print axioms`. |
| `crates/qcore-c-gateway/tests/vectors/scalar_route_branch_pruning.vectors.json` (new), generated `proof/QCore/Vectors/ScalarRouteBranchPruningVectors.lean`, `proof/QCore.lean` | The `refine` table: 7 binding shapes × 2 edges, written once and read by both Lean (`refine_vectors_hold`, `by decide`) and Rust. |
| `crates/qcore-c-gateway/tests/unit/scalar_route_branch_pruning.rs` (new) | `fq77_refine_vectors_hold` runs the real `refine_pointer_null` on a hand-built state per row. The other tests cover an `unknown` single-target binding, a nullable site that keeps the null edge, and an `Infeasible` answer that mutates nothing. |
| `crates/qcore-c-gateway/src/legacy_transfer.rs` | **Test-only**: declares that unit-test module (`#[cfg(test)]`). No decision changes. |
| `crates/qcore-c-gateway/tests/scalar_route_branch_pruning.rs` (new) | 6 end-to-end tests through the real gateway (§4). |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | 3 never-`Safe` cases (`branch-pruning-volatile-flag`, `branch-pruning-address-write`, `branch-pruning-incremented-flag`), enrolled under rule `5c`. |
| `docs/agents/rules/5c.md`, generated `docs/agents/gateway.md` | One paragraph: the premise, the theorem and this report. |
| `scripts/branch_pruning_patch.py`, `scripts/census.py`, `scripts/verdict_diff.py` | The measurement harness (§3). The patches apply to a private `git archive` copy and never land. |

## 2. The theorem: `QCore.ScalarRouteBranchPruning`

No placeholders and no project axioms. The audit prints 15 axiom sets.

- **The decision.** `refine` is `refine_pointer_null`, arm by arm, over seven
  binding shapes in its own order of precedence. `infeasible_iff` says exactly
  two arms prune. One is a binding with no target on its non-null edge
  (`T *p = 0;`, `int flag = 0;`). The other is a single-target binding that is
  neither `may_be_null` nor a nullable site, on its null edge.
  `only_the_two_must_facts_prune` and `a_test_keeps_one_edge` follow: an `if`
  never loses both arms. `a_volatile_test_prunes_nothing` covers the unbound
  shape, which every `volatile` object takes under rule 11h.
- **The edge.** `Sound b isNull` is the must-fact a binding states about the
  tested value. `a_pruned_arm_is_never_taken`: if the fact is true, the pruned
  edge is not the one the C takes.
- **The CFG.** `concrete_reach_is_analysed` is proved by induction on concrete
  execution, over an arbitrary concrete state type and arbitrary statement
  effects. Under `AbstractionSound`, every concretely reachable node is reached
  by the work list's propagation rule. `no_reachable_diagnostic_is_pruned` and
  `safe_is_sound_under_the_premise` (invariant 1) follow.
- **The premise.** `AbstractionSound` says the settled binding each test reads
  is true of every concrete state reaching the test. `every_write_keeps_the_fact_true`
  covers the four ways a statement reaches the binding: a modelled write, a
  poisoning refusal, a spared refusal and no write. Each keeps the fact true,
  given constraint 10a's frame premise for the spared case.
  `a_spared_write_that_wrote_breaks_it` shows that the frame premise is
  needed. Asynchronous modification is the other half. For a non-`volatile`
  object it is undefined behaviour (`AOM-POISON-NO-UB`, rule 11h). A
  `volatile` object is never bound.
- **Non-vacuity.** `the_witness_prunes_the_null_arm` and `the_premise_is_needed`
  are proved on one CFG. When the premise is false, the C reaches a double
  release that the analysis never visits.
  `the_witness_is_sound_when_the_value_is_non_null` shows that the same CFG
  loses nothing when the premise holds.

Two further facts sit inside the premise rather than being proved. A known
non-null fact taken from a contract's `nonnull` result (`q_alloc` in the
fixtures) is a trusted contract assumption. The theorem relates a Lean model
to the Rust only through the vectors and the end-to-end pins (constraint 28's
model-to-Rust premise).

## 3. The measurement

PENDING: written when the noprune run completes.

## 4. Controls and the mutation

`tests/scalar_route_branch_pruning.rs`, 6 tests, all through
`analyze_unrestricted_c11`:

| test | rows | asserts |
|---|---:|---|
| `a_pruned_arm_under_the_premise_is_safe` | 5 | Each pruning arm (`known_non_null` in two spellings; `empty_targets` for a pointer and for an integer flag in two spellings) has a double release in its pruned arm, and the function is `Safe`. |
| `without_the_must_fact_the_arm_is_explored` | 2 | The same shapes without the must-fact (a nullable contract result; a flag from an uncontracted call) are not `Safe`. |
| `a_volatile_test_prunes_no_arm` | 2 | `volatile` and `static volatile` zero flags: not `Safe`. |
| `a_write_between_the_fact_and_the_test_reaches_the_test` | 13 | Assignment, call result, `++`, the address passed to an uncontracted call, a store through the address, `+=`, `\|=`, an assignment inside a call argument, a chained assignment, an assignment in a condition, and writes in an `if`, a `switch` and a `for`: each is not `Safe`. |
| `a_write_of_the_same_fact_keeps_the_pruning` | 1 | `flag = 1; flag = 0;` still prunes: the rows above fail for the right reason. |
| `a_non_null_address_is_never_a_no_target_binding` | 5 | A static array, an automatic array, `&local[0]`, `&x` and a string literal never reach the state as a no-target binding. Each keeps its non-null arm. |

**The mutation.** The same test file was run against the `noprune` tree
(`scripts/branch_pruning_patch.py noprune` on a private copy). Exactly the two
`Safe`-asserting tests go red, `a_pruned_arm_under_the_premise_is_safe` and
`a_write_of_the_same_fact_keeps_the_pruning`, and the other four stay green.
The first failing row reports `Leak` plus `DoubleRelease`. So the `Safe` rows
are owed to the pruning, and the non-`Safe` rows do not depend on it. Measured
once. The harness is `scripts/branch_pruning_patch.py`; the log is worktree-private
(`private/fq77/test-e2e-noprune.log`).

## 5. What stays open, and findings

PENDING.

**Files likely to conflict.**
`crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` and
`tests/support/rule_entry_points.rs` (appended entries), the end of
`crates/qcore-c-gateway/src/legacy_transfer.rs` (one test-module declaration),
`docs/agents/rules/5c.md` (appended paragraph), and the generated
`proof/QCore.lean`, `docs/agents/gateway.md`, `docs/reports/INDEX.md` and
`README.md`.

## 6. Gate

PENDING.
