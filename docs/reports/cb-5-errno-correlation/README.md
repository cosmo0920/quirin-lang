# CB-5: errno as both an assignment guard and a later error test

Card CB-5 of the custody-breakage set. USER DIRECTION 2026-12-14: "We have
some custody breakage paths so we need to fix them." Source: the user's
external evaluation of 11 Fluent Bit processor leak findings, row 7
(`new_integer`, "FP, conditionally real"). Base `31a4bc13c`. Gateway rule
**5h** (amendment *uncorrelated observations*), Lean module
`QCore.ObservationLeakRefusal`. Prediction: [PREDICTION.md](PREDICTION.md).

## Increment

**CB-5 (gateway rule 5h).** Rule 5h's scalar accessor route reads
`errno == K` as a decision that keeps both successors, so two `errno`
observations are explored independently. In `new_integer`
(`plugins/processor_fts/fts_values.c`) `v` is acquired on the `errno !=
ERANGE` arm of a ternary and the error exit re-reads `errno == ERANGE`; the
gateway published a leak of `v` there, `Unsafe`. That path is reachable only
if a call between the two reads stores `ERANGE` into `errno`. No contract
states it does (`libc/errno.qv` states custody only), and C11 7.5p3 does not
exclude it, so the path is neither infeasible nor validated. Such a leak is
now published as a named refusal (`Unknown`): `legacy_observation_leak.rs`
reads, after the work list settles, the observations the CFG builder recorded
(`LegacyCfg::scalar_observations`) and refuses a `Leak` whose acquisition is
reached only on a `*F() != K` edge and whose every path to its exit then takes
a `*F() == K` edge, with no other reference to `F` (an explicit `errno = …`)
in between. Unsafe to Unknown only; a leak meeting no observed pair keeps its
leaf, and the two true-positive controls keep theirs.

## 1. Reproduction and attribution

**Route.** The standard `quirin-audit current` route over a restricted compile
database (`fts_values.c` plus the two control units `otel_envelope.c` and
`labels.c`) at Fluent Bit `26af7778b95` (an archive in this worktree's
`private/fb-26af7778`, configured as `quirin-audit prepare` configures it),
the `contract/profiles/fluent-bit` profile, base binary (`31a4bc13c`) against
the tip binary. Script `private/repro/run.sh`; selection
[run/selection.json](run/selection.json); the per-row comparison is
[run/rows.json](run/rows.json) (see §4).

**Leaf.** At the base the leak of `v` is reported at `fts_values.c:1413`
(`return luaL_error(l, "integer outside 64-bit range");`) for the
acquisitions at 1405 (`cfl_variant_create_from_uint64`) and 1409
(`cfl_variant_create_from_int64`).

**Producer.** `report_leaks` at the exit (`legacy_transfer.rs`): `v` is live
on the path `errno != 34` (ternary false arm, the acquisition) -> `errno == 34`
(line 1412, true edge) -> exit. Both comparisons are rule 5h's scalar accessor
observation (W48-BOTTOM-UP-BATCH3): the `__errno_location` `ContractCall` and
a `NoOp` decision exploring both edges and refining neither. The ternary
reaches the same condition plan.

**Why it misses the correlation.** By design: rule 5h infers no scalar value,
and `libc/errno.qv` says "nothing about which library functions set it".
Independent observations are sound for `Safe` (no path removed) but publish
an accusation that rests on the unproved premise that the constructor call
(`cfl_variant_create_*` -> `malloc`) stores `ERANGE`.

**The opposite direction.** The card asked whether `errno` could be treated as
an ordinary variable no call writes, which would correlate two reads wrongly
and could hide a real leak. It is not: no observation removes a successor
(`QCore.ScalarAccessorCondition.every_concrete_comparison_is_covered`), and the
new rule only turns a `Leak` into a refusal, never removes a path or a
diagnostic.

**Follow-ups checked.** `AG3-ERRNO-RETURN` is about `return errno;` (the
scalar accessor in a return position), not this mechanism; unchanged. No
existing entry covers the correlation; the remainder is registered as
`CUSTODY-BREAKAGE-ERRNO-WRITE-SET` (§6).

## 2. The verdict this deserves

The leak needs `errno(read 1) != ERANGE` and `errno(read 2) == ERANGE` with
only the constructor call between. `QCore.ObservationLeakRefusal` proves the
two reads disagree only if `ERANGE` is stored between them
(`disagreement_needs_a_store_of_K`) and that one store realises the path
(`one_store_of_K_realises_the_path`). So:

- not `Unsafe`: the violation is reachable only under a premise about
  `malloc`'s `errno` behaviour that nothing validates (on glibc a successful
  `malloc` does not store `ERANGE`; C11 7.5p3 permits it);
- not `Safe`: nothing in force says it does not happen;
- `Unknown`, with a refusal that names both comparisons and the missing
  write-set.

The narrowest sound change is therefore the refusal, not an `errno` write-set
model (which would need a new contract vocabulary for `errno` effects across
every helper; registered).

## 3. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/scalar_accessor_condition.rs` | `Observation { callee, literal, equal_edge }` and `observation(texts)`: the comparison an admitted leaf observes, read from exactly the shape `callee` admits (`callee` now delegates to the shared `parts`). Unit test `an_observation_names_its_equal_edge`. |
| `crates/qcore-c-gateway/src/legacy_condition_desugar.rs` | `ConditionPlan::observations` (decision node -> observation) filled only for leaves the scalar accessor route admitted; `assemble` reports each leaf's decision node; `connect_plan` records an observation on the CFG only where its decision node branches to exactly its two edges (not a switch dispatch or a dropped false exit). `fn scalar_accessor_condition` is unchanged. |
| `crates/qcore-c-gateway/src/legacy_c.rs` | `LegacyCfg::scalar_observations` (serde default, omitted when empty, so every body without an admitted observation serialises as before); module `observation_leak`. |
| `crates/qcore-c-gateway/src/legacy_cfg_builder.rs` | The builder's map, moved into the CFG. |
| `crates/qcore-c-gateway/src/legacy_observation_leak.rs` (new) | The refusal: the must fact `Open`/`Unequal`/`Contradicted` per pair `(F, K)` (`transition`, bound to Lean `stepVectors`), the entry-to-acquisition fixed point, the acquisition-to-exit search, the three-fact decision `refuses` (bound to Lean `vectors`), and `settle_diagnostics`, which rewrites only qualifying `Leak`s. |
| `crates/qcore-c-gateway/src/legacy_transfer.rs` | Calls `observation_leak::settle_diagnostics` after rule 111's; a duplicated cleanup tail keeps its observations. |
| `crates/qcore-c-gateway/src/legacy_recursion.rs` | The combined recursion CFG shifts the second half's observations with its nodes. |
| `legacy_condition_leaf_reads.rs`, `legacy_elaboration.rs`, `legacy_handoff_direct.rs`, `legacy_relational_post.rs`, `legacy_relational_refusal.rs`, `legacy_va_condition.rs` | Their own plans carry no observation (`observations: Default::default()`). |
| `legacy_joined_provenance.rs`, `legacy_storage_duration.rs`, `tests/contract_dependencies.rs`, `tests/unit/{arm_obligations,legacy_c,legacy_settled_leak}.rs` | The new CFG field, empty. |
| `crates/qcore-c-gateway/tests/errno_correlation.rs` (new), `tests/locks/errno_correlation.verdicts.lock` (new, 9 cases) | Controls (§5). |
| `proof/QCore/ObservationLeakRefusal.lean`, `proof/AuditObservationLeakRefusal.lean` (new), `proof/QCore.lean` (generated) | Lean parity. |
| `docs/agents/rules/5h.md`, `docs/agents/gateway.md` (generated) | Rule 5h amendment *uncorrelated observations*. |
| `docs/reports/libc-reading-site-evidence/bindings.json` | `scalar-reader` re-pinned: `legacy_condition_desugar.rs` `02c929cf…` -> `d9ce5592…`; its anchor `fn scalar_accessor_condition` is unchanged. |

## 4. Production measurement (Fluent Bit `26af7778b95`)

PENDING: the base and tip runs are queued in the shared audit lane; this
section is completed from `private/repro/run-{base,tip}-*` by a records-only
commit.

## 5. Controls (`tests/errno_correlation.rs`, lock `errno_correlation`)

Synthetic `e_*` contracts (trusted test assumptions) plus the shipped
`libc/errno.qv`. Base column measured by running the suite with the
settle call disabled (`private/repro/base-suite.log`); no line number is
pinned (the keys carry `line N`).

| Case | Base | Tip |
|---|---|---|
| `refused_01_ternary_new_integer_shape` (the `new_integer` shape) | Unsafe `leak` | Unknown, refusal |
| `refused_02_if_else_arms` | Unsafe `leak` | Unknown, refusal |
| `refused_03_unequal_spelling` (`errno != 34` guard) | Unsafe `leak` | Unknown, refusal |
| `kept_01_explicit_store_between` (`errno = 34;` between the reads) | Unsafe `leak` | Unsafe `leak` |
| `kept_02_unguarded_acquisition` | Unsafe `leak` | Unsafe `leak` |
| `kept_03_different_literals` (`== 4` then `== 11`) | Unsafe `leak` | Unsafe `leak` |
| `kept_04_exit_not_reobserved` | Unsafe `leak` | Unsafe `leak` |
| `kept_05_refused_beside_a_real_leak` | Unsafe `leak` | Unsafe `leak` + refusal (per-leak) |
| `safe_01_released_on_the_error_exit` | Safe | Safe |

`kept_03` is the case that motivates reading the literal: with `errno == 4`
false and `errno == 11` true and no store between, the path is a real leak.

## 6. Theorems (`QCore.ObservationLeakRefusal`, 14, audited)

- `no_store_no_disagreement`, `disagreement_needs_a_store_of_K`,
  `one_store_of_K_realises_the_path`: two reads disagree only through a store
  of `K`, and one store realises the path.
- `step_vectors_match` (18 transition vectors, bound in Rust by
  `the_transition_matches_every_lean_vector`), `a_contradiction_is_kept`,
  `a_reference_opens_the_fact`, `a_contradiction_needs_unequal_then_equal`.
- `vectors_match` (8 decision vectors, bound by
  `the_decision_matches_every_lean_vector`), `refusal_needs_every_fact`,
  `an_unreached_leak_is_kept`.
- `a_leak_is_never_safe`, `a_refused_leak_is_unknown`,
  `an_unrefused_leak_stays_unsafe`, `refusal_keeps_the_function_off_safe`.

Not modelled: the CFG, the Clang reading and the Rust correspondence (trust
boundary 28); which calls store into `errno`.

## 7. What stays open

- **`CUSTODY-BREAKAGE-ERRNO-WRITE-SET`** (registered): no `errno` write-set is
  modelled. Consequences: `new_integer` cannot become `Safe` (that needs a
  stated "does not store `ERANGE` on success" for the constructor chain), and
  a genuine leak whose intervening call does store `K` (`strtol`'s `ERANGE`
  between the reads) is refused the same way, `Unknown` rather than `Unsafe`.
- The refusal reads exit nodes at the leak's line; a leak whose line also
  holds an unguarded exit keeps its leaf (fail-closed toward the accusation,
  never toward `Safe`).

## 8. Findings

- The `errno` observation route was already sound for `Safe`; the defect was
  only the accusation. No `Safe` moves.
- Rule 5h's observation leaves the comparison literal unread on purpose; this
  card reads it only to decide whether two observations contradict, never to
  remove a successor.

## 9. Files likely to conflict

`legacy_condition_desugar.rs` (and `bindings.json`'s `scalar-reader` pin),
`legacy_c.rs` (`LegacyCfg` fields), `legacy_transfer.rs` (the settle call
after rule 111's), `legacy_cfg_builder.rs`, `legacy_recursion.rs`, the six
plan builders, `docs/agents/rules/5h.md`, `docs/agents/gateway.md` and
`proof/QCore.lean` (generated).

## 10. Gate

PENDING (filled by the records-only commit).
