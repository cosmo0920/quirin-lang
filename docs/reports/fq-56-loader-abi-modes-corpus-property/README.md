# FQ-56: LOADER-ABI-MODES-CORPUS-PROPERTY

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `24d4db098`, branch `card/fq-56-loader-abi-modes-corpus-property`.
Follow-up `LOADER-ABI-MODES-CORPUS-PROPERTY` (source
[stability-reeval-2](../archive/language-and-tooling/stability-reeval-2/README.md);
triage FT-1 Batch M, effort S, area gateway, no `depends_on`).

## Increment paragraph

**FQ-56 LOADER-ABI-MODES-CORPUS-PROPERTY** (2026-12-15; base `24d4db098`). Constraint 8's mode gate admitted every refinement inside one custody duty because every derivable comparison in the pinned corpus measured a nullability refinement. A re-run census over the current corpus finds that property **broken today** (preliminary: see §2). The gate now decides it: `mode_withdrawal` withdraws with `mode-refinement-contradiction` on any parameter or result mode difference that survives erasing nullability, and admits a nullability-only difference as before. Lean `QCore.DeclaredModeAgreement.an_admitted_pair_differs_in_nullability_only` proves the corpus premise of the decision. ([report](../../reports/fq-56-loader-abi-modes-corpus-property/README.md))

## 1. Check before building

`git log --oneline 24d4db098 --grep LOADER-ABI-MODES-CORPUS-PROPERTY` is
empty, and the entry was open in `docs/reviews/r0_3/acceptance_matrix.json`
`named_followups` with the triage's text. At base, constraint 8
(`docs/agents/rules/8.md`) said the mode gate "deliberately does **not**
withdraw on a refinement inside one duty ... because every derivable
comparison in the pinned corpus is a nullability refinement", and the code
agreed: `ModeAgreement::read` in
`crates/qcore-c-gateway/src/legacy_declared_modes.rs` withdrew only on
`mode_contradiction` (the duty inequality) and filed every other difference as
`ModeOutcome::Disagreed`. The last published census of that property was card
LOADER-ABI-MODES's (185 pinned units, 12 modules, 31 declarations: 113
`disagreed` rows, all `rd_free`/`mk_mem_free`/`flb_free` nullability). The
contract corpus has grown since (166 manifest modules, 22 provider crates), so
the property was unmeasured, not discharged. The follow-up was open and in
scope.

## 2. The census, stated before any verdict was measured

Census in progress at this commit; the final records commit replaces this section.

## 3. What changed: the corpus property is now the gate's decision

The census settles today's corpus. It does not stop the next contract card
from adding a declaration whose derived summary is, say, a `Stored` with a
different owner index, which the base gate would have admitted silently. The
card therefore turns the property into an enforced check, in the loader
itself (the brief's preferred form, since it moves no current verdict — §2).

**Rust** (`crates/qcore-c-gateway/src/legacy_declared_modes.rs`).

- `ModeRefusal::RefinementContradiction` (`mode-refinement-contradiction`,
  token `refinement`, `StaleEvidence`) joins the closed vocabulary
  (`ALL` has three members).
- `mode_refinement(declared, derived)` erases nullability from every
  parameter and result mode (`without_nullability`,
  `result_without_nullability`: a `Derived` result keeps its base, extent and
  `const_dropped`; `Stored`/`Removed` keep their owner index;
  `Reallocated`/`Removed` results keep their parameter) and reports any
  difference that survives. The parameter half decides nothing across an
  arity difference, like the duty relation's; the result half is always
  decided.
- `mode_withdrawal(declared, derived)` is the gate's whole decision:
  `mode_contradiction` first (its keys and its pinned checksum are
  unchanged), else `RefinementContradiction` when `mode_refinement` holds,
  else nothing. `ModeAgreement::read` now calls it, so a non-nullability
  refinement is withdrawn at every call site in the unit exactly as a duty
  contradiction is (`qcore_mode_withdrawn__refinement__NAME`, an `Unknown`
  call with the reason "... withdrawn against the summary derived from its
  body in this translation unit (mode-refinement-contradiction)"), and the
  defining function keeps its `SummaryConflict`.
- `ModeOutcome::Disagreed` now means a nullability-only difference in the
  modes (or a difference only in a clause beside them).
- `ModeAgreementRow` carries `derived` (the validated summary compared
  against, measurement only) so the census can print both mode vectors.

Only the parameter and result **modes** are compared, as before; the
auxiliary clauses a contract carries beside them (kinds, container effects,
counted users, confined writes, ...) stay outside the relation and a
difference there stays `Disagreed`. The cross-unit refutation table (C06.4,
`legacy_refuted_contract::refutations`) still reads the duty relation only;
registered as `REFUTATION-MODE-REFINEMENT` (§7).

`crates/qcore-c-gateway/src/legacy_c.rs` re-exports `mode_refinement` and
`mode_withdrawal`. `crates/qcore-c-gateway/examples/declared_mode_census.rs`
prints, for every compared row, `modes-equal`/`modes-differ` and both mode
vectors.

**This is a behaviour change under `crates/*/src`**, in the refusing
direction only: a declaration the gate used to admit can now be withdrawn,
and a withdrawal is monotone towards `Unknown` (the existing
`a_withdrawal_never_moves_a_verdict_towards_safe` and Lean
`withdrawal_only_removes` keep holding). Nothing that was withdrawn is
admitted.

**Records.** `docs/agents/rules/8.md` (regenerated into
`docs/agents/gateway.md`) and the contract specification's C04.1 mode-gate
paragraph state the new arm.

## 4. Lean parity (`QCore.DeclaredModeAgreement`)

The model gains `ResultMode.removed` and `ResultMode.derived` (the production
vocabulary's other two results; `resultDuty` maps them to `produced` and
`absent`), `Refusal.refinement`, `eraseParameter`, `eraseResult`,
`refinementAxis` and `decision` (`mode_withdrawal`). `withdrawal` now reads
`decision`. `contradiction` and every theorem about it are unchanged, as is
the duty checksum `1502 + 1000 * 36`.

Theorems added (all audited in `proof/AuditDeclaredModeAgreement.lean`; no
`sorry`, no project axioms, `propext` only):

| theorem | states |
|---|---|
| `parametersContradict_self` | the duty relation is irreflexive on a vector (extracted lemma) |
| `equality_never_withdraws` | `decision k k = none` for every contract |
| `decision_of_contradiction` | the gate refuses at least what the duty relation refuses, with the same key |
| `parameterDuty_eraseParameter`, `resultDuty_eraseResult` | erasing nullability keeps the duty |
| `parametersContradict_map_erase` | the duty relation reads a vector only through its duties |
| `a_nullability_only_difference_never_withdraws` | contracts equal after erasure are admitted (the `rd_kafka_mem_free` precedent, as a theorem) |
| **`an_admitted_pair_differs_in_nullability_only`** | every admitted pair of equal arity is equal after erasing nullability — constraint 8's corpus premise, now a property of the decision |
| `an_owner_index_refinement_withdraws` | an owner index is no duty contradiction, yet the gate withdraws it |
| `a_same_duty_mode_change_withdraws` | `Borrowed`/`Owned`, `Released`/`Consumed`, `Released`/`Stored` withdraw |
| `a_result_refinement_withdraws` | `Owned`/`Reallocated`, a replaced parameter, `None`/`Derived` withdraw |
| `nullability_never_withdraws` | nullability in either direction, at a parameter, at an owned result and at a derived result, is admitted |
| `an_arity_difference_decides_no_parameter_refinement` | the parameter half decides nothing across arity; the result half still does |
| `refinementAxis_symm`, `the_decision_is_symmetric` | the decision is about a pair, not a side |
| `the_gate_domain_is_the_size_it_claims`, `the_gate_checksum_is_pinned` | 144 parameter and 81 result pairs, each coded by refusal key, reduce to `12303 + 100000 * 6674` |

`the_refusal_vocabulary_has_two_members` became
`the_refusal_vocabulary_has_three_members`, and `every_refusal_is_reachable`
now reads `decision` with a third (owner-index) witness. Dependent module
`QCore.MetricTraceContractGaps` builds unchanged.

**Binding.** `the_gate_domain_checksum_matches_the_lean_decision`
(`crates/qcore-c-gateway/tests/loader_abi_modes.rs`) computes the same
checksum from `mode_withdrawal` over the same domain in the same order; the
existing `the_duty_domain_checksum_matches_the_lean_decision` still pins the
duty relation.

## 5. Controls (`crates/qcore-c-gateway/tests/loader_abi_modes.rs`)

- `only_a_nullability_refinement_is_admitted`: nullability pairs at `Owned`,
  `Consumed`, `Out`, `Stored`, `Removed`, an owned result and a derived result
  are admitted; `Borrowed`/`Owned`, `Released`/`Consumed`,
  `Consumed`/`Stored`, `Owned`/`Reallocated`, a replaced parameter,
  `None`/`Derived`, a derived extent and a `const_dropped` mark withdraw with
  `RefinementContradiction`; a duty contradiction keeps its own key in
  preference; an arity difference decides no parameter refinement.
- `a_refinement_inside_one_duty_is_not_a_contradiction` (existing) now also
  asserts the gate withdraws the owner-index pairs and admits the nullability
  pair.
- `a_non_nullability_refinement_is_withdrawn` (positive, end to end): a
  `resource_released(p, nonnull)` declaration whose body hands `p` to a
  `resource_consumed` callee is censused
  `Contradicted(RefinementContradiction)`, the caller's call refuses with
  `mode-refinement-contradiction` and the caller is no longer `Safe`, and
  `m_sink` keeps its `SummaryConflict`.
- `the_faithful_consumed_declaration_is_admitted` (negative): the same body
  declared `resource_consumed(p, nonnull)` is compared and admitted, and the
  caller carries no withdrawal.
- `a_nullability_refinement_is_reported_and_not_withdrawn` (existing) still
  passes: the nullability arm is unchanged.

The fixture constant `AMBIENT_C`'s LP64 arm is now a `concat!` whose
`unsigned long` line carries a reviewed `llp64-scan: allow` (the arm is
`cfg`-gated to non-Windows 64-bit; the raw-token reader these fixtures use does
not expand `__SIZE_TYPE__`). Its bytes are unchanged.

## 6. Verdict movement

Pending the final census; see the final records commit.

## 7. What stays open

- `REFUTATION-MODE-REFINEMENT` (registered): the cross-unit refutation table
  (C06.4) still files only a duty contradiction as a refutation, so a
  declaration withdrawn in its defining unit on a non-nullability refinement
  is still applied at call sites in *other* units. Fail-closed in the
  defining unit; the cross-unit half is the same open shape the refinement
  arm closed in-unit.

## 8. Findings

Pending the final census.

## 9. Files likely to conflict

`docs/agents/gateway.md` (generated; regenerate), `docs/reports/INDEX.md`
(generated), `docs/QCORE_CONTRACT_SPEC_r0_3.md` (one C04.1 sentence),
`proof/QCore/DeclaredModeAgreement.lean`, `crates/qcore-c-gateway/tests/loader_abi_modes.rs`.

## 10. Gates

Pending.
