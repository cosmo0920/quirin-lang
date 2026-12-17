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
| `crates/qcore-c-gateway/tests/scalar_route_branch_pruning.rs` (new), `tests/locks/scalar_route_branch_pruning.verdicts.lock` (new) | 7 end-to-end tests through the real gateway (§4). `verdict_lock_matches` locks all 28 cases (`gateway_verdicts.py sync`). |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | 3 never-`Safe` cases (`branch-pruning-volatile-flag`, `branch-pruning-address-write`, `branch-pruning-incremented-flag`), enrolled under rule `5c`. |
| `docs/agents/rules/5c.md`, generated `docs/agents/gateway.md` | One paragraph: the premise, the theorem and this report. |
| `scripts/branch_pruning_patch.py`, `scripts/census.py`, `scripts/verdict_diff.py`, `artifacts/` | The measurement harness and its compact results (§3). The patches apply to a private `git archive` copy and never land. |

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

**Route and binaries.** Both runs used `quirin-audit prepare --revision
da48bebbd878116853252914d9766491449e770f --run --fb-plugin`, each over its own
fresh worktree-private preparation. The `--repository` was a private
`git archive` of `fa88eb594`, and the checkers were installed by `prepare`
itself. Two release binaries were built from that copy, and neither lands:

| side | patch | sha256 | audit | wall (incl. slot wait) |
|---|---|---|---:|---:|
| `tip` | `branch_pruning_patch.py census`: the tip plus a read-only census | `220658e6…48f1` | exit 0 | 4,906 s |
| `noprune` | `branch_pruning_patch.py noprune`: the same census, and every pruned `if` arm kept | `e4f9ca13…4094` | exit 0 | 5,749 s |

The `noprune` patch keeps the edge in the work list and in both leak-witness
replays. It carries the state the refinement left, because an `Infeasible`
answer mutates nothing (`fq77_an_infeasible_answer_mutates_nothing`). A loop
header's body edge stays pruned, because `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`
owns it.

The census replaces a node's rows each time the work list processes the node,
so the rows that remain are the ones its settled incoming state decides
(constraint 6). The census only inserts into a local map and writes a file
after the fixed point. Its verdict neutrality rests on that code; it was not
compared against a census-free run, and no published baseline at `da48bebb`
exists.

**Census reach** (`artifacts/census-tip-da48bebb.json`; the deduplicated
streams are `artifacts/branch-census-*.jsonl.gz`):

| | tip | noprune |
|---|---:|---:|
| pruned edges, distinct `(function, node, edge)` | **397** | 400 |
| functions | 282 | 281 |
| `branch` / `empty_targets` | 32 | 32 |
| `branch` / `known_non_null` | 365 | 368 |
| loop-header body edges | **0** | 0 |

The route reads 413 units and 4,634 functions. Its pruning is real and is
dominated by `known_non_null` (92%). Wave 37 measured 154 on the 185-unit
corpus, which is not available on this host; the two figures are on different
corpora and are not a trend. The body-edge reach is still 0.

**The verdict diff** (`artifacts/verdict-diff-da48bebb.json`,
`scripts/verdict_diff.py`):

| verdict | tip | noprune |
|---|---:|---:|
| Safe | **920** | 890 |
| Pending | 52 | 48 |
| Unknown | 3,642 | 3,668 |
| Unsafe | 20 | 28 |

All 4,634 functions are matched on both sides. **43 move:**

| transition | functions | in a function with a census row |
|---|---:|---:|
| Safe → Unknown | 30 | 29 |
| Safe → Unsafe | 1 | 1 |
| Pending → Unknown | 4 | 4 |
| Unknown → Unsafe | 7 | 3 |
| Unknown → Safe | 1 | 1 |

57 more functions keep their verdict and change their diagnostics.

**The answer to the follow-up's question.** **31 of the 920 `Safe` functions
(3.4%) depend on a pruned `if` arm**: 30 move to `Unknown` and one to `Unsafe`.
The 30 are almost all destructor and exit callbacks
(`cb_*_exit`, `*_config_destroy`, `*_ctx_destroy`). Each has a
`known_non_null` census row, and keeping the pruned arm adds only
`UnknownAlias` refusals on the tested context (`ctx`, `data`, `settings`,
`stream`, ...). No leak or double release is added. The per-function
mechanism was not traced further. The one `Safe → Unsafe` is
`azb_uri_ensure_or_create_container` (`out_azure_blob/azure_blob_uri.c`), a
leak on the kept arm. `cb_calyptia_exit` and `cb_sw_exit` move through their
callees (`calyptia_ctx_destroy`, `sw_output_ctx_destroy`), whose summaries the
kept arm withdraws. `cb_sw_exit` is the one `Safe` move with no census row of
its own.

Each of the 31 is `Safe` today under `AbstractionSound` and only under it.
`safe_is_sound_under_the_premise` is the proof, and `the_premise_is_needed`
shows the premise is load-bearing for exactly such functions. This is the
"record the measured dependence" half of the discharge, beside the proof.

**Scoring the prediction.** (1) held: 397 edges, more than 154. (2) held: 31
`Safe` functions depend. (3) did not hold in full, and the two misses are
findings (§5). One function moves **toward** `Safe`: `otlp_kvpair_destroy`
(`out_opentelemetry/opentelemetry_utils.c`), `Unknown → Safe`. Five moves are
in functions with no census row: `cb_sw_exit`, attributed above, and four
`Unknown → Unsafe` moves (`setup_hec_tokens`, `produce_message`,
`pack_record`, `envelop_init`) that are not individually attributed.

## 4. Controls and the mutation

`tests/scalar_route_branch_pruning.rs`, 7 tests, all through
`analyze_unrestricted_c11`. `verdict_lock_matches` locks the 28 cases below
(verdict and diagnostic kinds). The other six assert:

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

`SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED` is discharged on both halves of its
discharge clause. The census harness was re-run with branch pruning disabled
and the verdicts diffed (§3). The branch arm is proved sound under a stated
premise (§2), and the measured dependence is recorded: 31 `Safe` functions.
The premise is stated, not checked. The analyzer cannot verify the
no-undefined-behaviour reading or the frame premise, and the pruning stays as
it was. Restricting the pruning was not done: it would make those 31 functions
non-`Safe` for a hazard the theorem rules out under the premise.

**Findings, registered as follow-ups.**

* `FQ77-PRUNING-NARROWS-INFERRED-RELEASE` is the one move toward `Safe`.
  `otlp_kvpair_destroy` begins `if (kvpair == NULL) return;` and is `Unknown`
  at the tip with a `SummaryConflict`: it infers `Released { nullable: false }`
  against a declared `Released { nullable: true }`. With the pruned arm kept,
  the inferred summary agrees with the declaration and the function is `Safe`.
  So summary inference reads the pruned states, and here the pruning makes the
  inferred contract *narrower* than the code. The tip's answer is the
  conservative one, so this is precision, not soundness. It shows that the
  pruning reaches summary inference as well as diagnostics. The theorem covers
  that reach only through `AbstractionSound`.
* `FQ77-NOPRUNE-MOVES-WITHOUT-CENSUS-ROW` covers four `Unknown → Unsafe`
  moves (`setup_hec_tokens`, `produce_message`, `pack_record`,
  `envelop_init`). They are in functions with no census row and are not
  individually attributed. The census keys rows by function name and not by
  unit, so a callee-summary change, the mechanism `cb_sw_exit` shows, is the
  likely cause, but it is not measured. None of them is a `Safe` function, so
  the follow-up's question is unaffected.

**Amended.** `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`: the CFG theorem
(`concrete_reach_is_analysed`) does not distinguish a loop header's body edge,
so under `AbstractionSound` it covers that pruning too, and the measured
body-edge reach at `da48bebb` is 0. Its discharge still asks for a premise the
analyzer can check, a measured re-pin and the `volatile`/spared-write tests at
a loop header. Those stay open.

**The base.** The branch starts at `fa88eb594`, two user commits past the
named base `892c0d37b` (`bf3bc6e91`, `fa88eb594`, both gateway fixes; not this
card's). The other batch cards (`fq-78` to `fq-80`) start there too. The
measured trees and the gate include them. The scoped gate was run with
`--base 892c0d37b` as briefed, so its scope is a superset of this card's own
diff.

**Files likely to conflict.**
`crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` and
`tests/support/rule_entry_points.rs` (appended entries), `tests/locks/` (a new lock file), the end of
`crates/qcore-c-gateway/src/legacy_transfer.rs` (one test-module declaration),
`docs/agents/rules/5c.md` (appended paragraph), and the generated
`proof/QCore.lean`, `docs/agents/gateway.md`, `docs/reports/INDEX.md` and
`README.md`.

## 6. Gate

Scoped card gate on `0474ea995` (the implementation, the verdict lock and the
report skeleton; the later commit adds records and artifacts only):
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 892c0d37b --out private/gate`,
**exit 1**. The log directory is worktree-private, `private/gate/`.

| step | exit | counts |
|---|---:|---|
| submodules | 0 | 1 submodule |
| fmt, clippy (`--all-targets -D warnings`) | 0 / 0 | |
| lean (all; `proof/QCore.lean` changed) | 0 | **696 audits** |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests |
| rust-suite | **101** | 11,546 passed, **7 failed**, 27 ignored, 848 summaries (4,962 s, most of it queued behind this card's own audit) |
| reevaluation_probe, reevaluation_followup | 0 / 0 | |

**The 7 failures predate this card.** Every one panics at the same debug
assertion, `legacy_joined_leak_witness.rs:461`: "the replay must reproduce the
custody work list". The failing tests are `contextual_recursion` (2),
`handoff_direct_call`, `nullable_lazy_constructor`, `parenthesised_callee`,
`relational_postconditions` and `qcore-audit::no_build_cli`. All seven fail
the same way on a pristine `git archive` of the named base `892c0d37b`
(`private/fq77/at-892c0d37b.log`, `at-892c-nobuild.log`) and of the branch
start `fa88eb594` (`private/fq77/at-fa88eb594.log`). This card's change is
test-only under `crates/*/src`, so it cannot cause them. They are registered as
`JOINED-LEAK-REPLAY-DIVERGES-AT-BASE`. This card's own suites pass in the run:
`scalar_route_branch_pruning` 8 passed, `adversarial_never_safe` 6 passed, and
the gateway lib 1,934 passed, including the 4 `fq77_*` unit tests.

A first gate attempt on `7944d6d8d` failed its Python step: the new suite had
no verdict lock (`test_gateway_verdicts`, 3 failures). The fix is `0474ea995`.
That attempt was stopped before its rust-suite started; its logs are in
`private/gate-attempt1/`.

Outside the gate, on the same tree:

- `cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` and
  `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --all-targets -- -D warnings`:
  exit 0 / 0.
- `lean -DwarningAsError=true QCore/ScalarRouteBranchPruning.lean`: exit 0.
- `gen_decision_vectors.py --check`: exit 0 (55 vector files).
- `gateway_verdicts.py check --base 892c0d37b`: exit 0 (56 locks).
- `test_adversarial_enrollment.py`: OK.
- LLP64 scan over the changed files: 0 counted, 0 found. The C fixtures are
  Rust string literals with no `size_t` or `long`.
- `apply_amendments.py --check`, `check_report_hygiene.py`: exit 0.
