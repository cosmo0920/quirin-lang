# CB2-PLANNED-GUARD-NODES: a planned `if` as a CB-2 guard

USER DIRECTION 2026-12-14: "We have some custody breakage paths so we need
to fix them". Follow-up `CB2-PLANNED-GUARD-NODES`, registered by the
[FQ7 integration](../fq7-integration/README.md). Base `7fce426f2`, semantic
commit `62e6ecbb3`. Fluent Bit `11b1abf9c` (read-only checkout, extracted
with `git archive`).

**Increment.** Rule 11qc (CB-2) now reads an `if` whose condition rule 5h's
desugaring lowered into a plan as a guard. FQ-26's bare-connective hook
lowers a call-free conjunction with a null leaf, such as `flag == 1 && !nb`,
into one decision node per leaf. The CFG builder returned through the plan
branch before it recorded the guard node, so the pair's false edge kept the
identity and accused a leak. The builder now records a planned `if` when
every plan node is a two-way `BranchOnNull` or `NoOp` decision and the
plan's true exit is the target of exactly one edge, edge 0 of a node whose
edge 1 is the false exit (`correlated_guard::planned_guard`).

- As the first test, that *decider* node stands for the test: G6 cuts its
  edge 0.
- As the second test, every plan node whose edge 1 is the false exit is
  refined on that edge.
- Any other plan declines and leaves the edge unchanged.

The FQ7 probe moves from Unsafe [leak] to Safe, the converse shape stays
Safe, and CB-2's and FQ-26's locks are byte-identical. `QCore.CorrelatedGuard`
now imports FQ-26's model and proves the composition (10 new audited
theorems). A new locked suite has 5 positive and 7 negative controls. Four
adversarial cases are enrolled under 11qc. No measured Fluent Bit row moves:
the census finds no pair of the probe's shape (§5).

## 1. Check before building

- The follow-up is open on main: `CB2-PLANNED-GUARD-NODES` is in the
  acceptance matrix's `named_followups` (registered by FQ7-INTEGRATION) and
  says what the brief says.
- The probe's mechanism is as recorded. `legacy_cfg_builder.rs`'s planned
  branch returns before the `guard_nodes.insert` of the unplanned branch.
- Base reading, measured on this branch's suite with the new registration
  disabled (one line, restored before the commit):

| case | base | tip |
| --- | --- | --- |
| `pos_01_fq7_probe_null_leaf_in_the_first_test` | Unsafe [leak] | Safe |
| `pos_02_fq7_converse_nested_second_test` | Safe | Safe |
| `pos_03_null_comparison_leaf_last` | Unsafe [leak] | Safe |
| `pos_04_null_leaf_first_neutral_leaf_decides` | Unsafe [leak] | Safe |
| `pos_05_planned_second_test` | Unsafe [leak] | Safe |
| every `neg_*` case | as tip | see §4 |

## 2. The composition and why it is sound

CB-2's argument (`QCore.CorrelatedGuard.no_acquisition_on_the_false_edge`)
needs two facts from the CFG:

- the edge G6 cuts is taken only when the first condition holds;
- the refined edge is taken only when the second condition fails.

An unplanned `if` gives both as edge 0 and edge 1 of its one branch node. A
plan has no such node. Rule 5h's desugaring (`QCore.ConditionCallDesugar`)
assembles one decision node per leaf. `A && B` enters `B` from `A`'s true
edge, and a leaf's edges go to the plan's true and false exits or to other
leaves. In a plan that `planned_guard` admits:

- **First test.** Exactly one edge reaches the true exit, edge 0 of the
  decider `d`, and `d`'s edge 1 is the false exit. So an execution decides
  leaf `d` true exactly when it leaves by the true exit
  (`the_decider_true_edge_is_the_true_exit`). By the desugaring's
  correctness, that is exactly when C's value of the condition is true
  (`the_decider_true_edge_is_c_true`). Cutting `d`'s edge 0 therefore cuts
  every path through the plan's true exit. G6's reachability check stays
  sound as it was.
- **Second test.** A node whose edge 1 is the false exit is left false only
  when the plan leaves by the false exit (`a_false_exit_edge_is_a_false_exit`).
  So C's value is false (`a_false_exit_edge_is_c_false`). Refining that edge
  removes only states in which the condition failed.
- **Composition.** `a_planned_pair_keeps_the_path_argument` feeds both facts
  to `no_acquisition_on_the_false_edge`. Each test may be planned or plain,
  since a plain test is a one-leaf plan.

The other premises are unchanged:

- G1–G5 are still decided on the tokens, and the parser's `GuardSpan` is
  read before any route.
- A plan node writes and produces nothing. `planned_guard` admits only
  `BranchOnNull` and `NoOp` nodes (`a_non_deciding_node_declines`), so the
  plan adds no producer and no write between the tests.
- Neither test may lie on a cycle (`prunable_sites`, on the decider and on
  each refined node).
- The refinement still drops only `plain` sites.

Plans the selection declines keep the base reading, which is fail-closed:

- A negated last group (`a && !(b)`) reaches the true exit on edge 1
  (`a_negated_last_group_has_no_decider`).
- A disjunction reaches it from two leaves (`a_disjunction_has_no_decider`).
- A plan with a call node is never admitted.

Review premises (trust boundary 28), as for rule 5h itself:

- the plan graph is the Lean tree with shared targets unfolded;
- one plan node stands for one leaf;
- `planned_guard`'s graph premises are `guardedBy` and `noIsFalse` on that
  tree.

The selection itself is bound to Lean by `plannedVectors`.

## 3. What changed, file by file

- `crates/qcore-c-gateway/src/correlated_guard.rs`: `PlanEdge`,
  `PlannedGuard` and `planned_guard` (the pure selection). Unit tests
  `rule_11qc_planned_vectors_hold` (parses `plannedVectors` out of the Lean
  module, 12 rows) and `the_probe_plan_is_a_guard_and_a_negated_group_is_not`.
- `crates/qcore-c-gateway/src/legacy_correlated_guard.rs`: `GuardNode`
  (decider and false-edge nodes; `GuardNode::branch` for an unplanned `if`,
  which reproduces the base's single node) and `planned_guard` over a
  `ConditionPlan`. `settle` pairs every false-edge node of the second test
  with the first's decider.
- `crates/qcore-c-gateway/src/legacy_cfg_builder.rs`: the planned `if`
  branch records its `GuardNode` (only with a `GuardSpan` and no condition
  call). `guard_nodes` holds `GuardNode`s.
- `crates/qcore-c-gateway/tests/correlated_guard_planned.rs` and
  `tests/locks/correlated_guard_planned.verdicts.lock`: the new suite (12
  cases).
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` and
  `tests/support/rule_entry_points.rs`: four `correlated-guard-planned-*`
  cases under 11qc.
- `proof/QCore/CorrelatedGuard.lean`, `proof/AuditCorrelatedGuard.lean`: the
  planned-guard section and its audits.
- `docs/agents/rules/11qc.md` (amendment), regenerated `docs/agents/gateway.md`
  and `docs/agents/README.md`.

`legacy_condition_desugar.rs`, `legacy_bare_connective_null_leaf.rs` and
`legacy_c.rs` are unchanged. No file pinned in
`docs/reports/libc-reading-site-evidence/bindings.json` was edited.

## 4. Theorems, binding and controls

New in `QCore.CorrelatedGuard`, all audited, no `sorry`, no project axioms:

- `the_decider_true_edge_is_the_true_exit`: under `guardedBy d`, the run
  leaves by the true exit iff leaf `d` is decided true on it;
- `a_false_exit_edge_is_a_false_exit`: under `noIsFalse j`, deciding leaf
  `j` false leaves by the false exit;
- `the_decider_true_edge_is_c_true`, `a_false_exit_edge_is_c_false`: the
  same over `desugar c`, as C's value (`the_desugaring_is_c_evaluation`);
- `a_planned_pair_keeps_the_path_argument`: the composition with
  `no_acquisition_on_the_false_edge`;
- `the_probe_conjunction_is_a_planned_guard`: `flag == 1 && !nb` (leaves 0,
  1) is guarded by leaf 1, both `no` edges false exits;
- `a_negated_last_group_has_no_decider`, `a_disjunction_has_no_decider`: the
  declines;
- `planned_vectors_hold`: `plannedGuard` (the Rust selection) on 12 pinned
  plans;
- `a_non_deciding_node_declines`: any non-deciding node declines.

Controls (`correlated_guard_planned`, locked):

| case | verdict | why |
| --- | --- | --- |
| pos_01 FQ7 probe | Safe | planned first, decider `!nb` |
| pos_02 FQ7 converse (nested) | Safe | not a CB-2 pair; FQ-26 alone |
| pos_03 `flag == 1 && nb == 0` | Safe | planned first |
| pos_04 `!m && flag == 1` | Safe | the neutral leaf decides |
| pos_05 planned second `flag == 1 && !m` | Safe | both false edges refined |
| neg_01 operand written between | Unsafe [leak] | G4 |
| neg_02 stronger second test | Unsafe [leak] | G3 |
| neg_03 leak on the true edge | Unsafe [leak] | only false edges refined |
| neg_04 null-leaf operand written between | Unsafe [leak] | G4 on `nb` |
| neg_05 disjunction with a null leaf | Unsafe [leak] | G1 |
| neg_06 negated last group `!(nb != 0)` | Unsafe [leak] | no decider |
| neg_07 tests inside a loop | Unsafe [DoubleRelease, leak] | G5/G6 |

Verdict movement:

- `correlated_guard.verdicts.lock` (CB-2) and
  `bare_connective_null_leaf.verdicts.lock` (FQ-26) are byte-identical to
  the base. Both suites pass, as do `pass_correlated_loop` and
  `adversarial_never_safe`.
- No pinned verdict moved. The new lock's positive rows move from Unsafe to
  Safe only through the proved composition.
- No `Unknown` moved.

## 5. Census

`scripts/census.py` is a lexical, unpreprocessed upper bound over Fluent
Bit `11b1abf9c`'s `src/` and `plugins/`; the counts are in
[census.json](census.json).

- Scope: 659 files, 7,127 function bodies.
- 7,625 outermost-block `if`s read as G1 pure conjunctions, 53 of them
  connectives with a null-leaf-shaped atom (`NAME`, `!NAME`, `NAME == 0`).
- 69 G3/G4/G5 pairs: 66 with neither test planned and 3 with a planned
  first test. None has a planned second test.

The three planned-first pairs are:

- `flb_input_chunk.c` `input_chunk_append_raw`;
- `flb_input_log.c` `route_payload_apply_outputs`;
- `in_etw/etw.c` `configure_provider`.

In two of them the null-shaped leaf is an integer (`n_records == 0`,
`!have_name`). In the third the acquisition precedes both tests, so it is
not acquired under the first test. **No measured Fluent Bit row moves.**
The fix restores CB-2's reading for the composed shape, measured at unit
level.

## 6. What stays open

- `CB2-PLANNED-NEGATED-DECIDER` (registered): a planned first test whose
  true exit is reached on a leaf's edge 1 (a negated last group,
  `a && !(b != 0)`) declines; carrying the true-edge index through
  `correlated_guards` would admit it. Census yield 0.

## 7. Files likely to conflict

- `legacy_cfg_builder.rs` (the `If` arm);
- `adversarial_never_safe.json` and `rule_entry_points.rs` (the 11qc
  entry);
- generated `docs/agents/gateway.md`, `docs/agents/README.md` and
  `docs/reports/INDEX.md`.

## 8. Gate

The [gate record](gate.json) holds the figures.

| step | command | exit | counts |
| --- | --- | --- | --- |
| targeted suites | `cargo test -p qcore-c-gateway --test correlated_guard_planned --test correlated_guard --test bare_connective_null_leaf --test pass_correlated_loop --test adversarial_never_safe` | 0 | 19 passed |
| unit | `cargo test -p qcore-c-gateway --lib correlated_guard` | 0 | 10 passed |
| Lean | `gate_lean.py --module QCore.CorrelatedGuard --audit AuditCorrelatedGuard.lean` | 0 | 22 axioms printed, no project axioms |
| locks | `gateway_verdicts.py check` | 0 | 37 locks |
| fmt / Clippy | `cargo fmt --all -- --check`; `cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` | 0 / 0 | |
| LLP64 scan | `llp64_fixture_scan.py --stdin` over changed tests | 0 | 0 counted |
| scoped gate | `gate_scope.py --base 7fce426f2` on `97e3996a1` | 0 | 8 steps; Rust 788 units, 11,340 passed, 0 failed, 25 ignored; Python 933 OK; Lean 1 module, 1 audit; fmt, Clippy, both probes 0 |
| Lean audits | `check_lean_audits.py` | 0 | 676 audits |
| Windows Clippy | `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | |
