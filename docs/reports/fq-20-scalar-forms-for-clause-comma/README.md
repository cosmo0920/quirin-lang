# FQ-20 (`SCALAR-FORMS-FOR-CLAUSE-COMMA`): rule 41 reads a `for`-clause comma as its operands in order

Card **FQ-20** (`SCALAR-FORMS-FOR-CLAUSE-COMMA`, base `1e576b48c`, measured
tip `8b2ce9fbb`; commits `4a1de6e1b`, `69fb46efa`, `8b2ce9fbb`). Source follow-up: SCALAR-STATEMENT-FORMS
([report](../archive/language-and-tooling/scalar-statement-forms/README.md));
triage row 71 of [FT-4](../ft-4-followup-triage/README.md) (`S`, `gateway`,
no dependency).

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

`git log --oneline 1e576b48c --grep SCALAR-FORMS-FOR-CLAUSE-COMMA` is empty,
and at the base `scalar_form_clause` answered only a one-instruction reading
(`[one] => Some(one.clone()), _ => None`) while `Statement::For` held one
`increment` instruction. The follow-up was open as stated.

## What changed

- `crates/qcore-c-gateway/src/scalar_statement_forms.rs`: `decide_comma`
  (two or more operands, each a step, compound or plain assignment admitted by
  `decide`; the first refusal in operand order is the clause's; fewer than two
  operands is `mismatched-form`), its single-source vector table
  `crates/qcore-c-gateway/tests/vectors/scalar_statement_forms.vectors.json`
  (TA-3 `decision-vectors/1`, generated Lean
  `proof/QCore/Vectors/ScalarStatementFormsVectors.lean`) and its test,
  `clause_candidate` (a statement candidate or a `,` `BinaryOperator`) and
  `comma_operands` (left-associative flattening, C11 6.5.17; a parenthesised
  operand is not flattened and matches no form). Unit test
  `off_a_comma_clause_keeps_its_refusal`: `Safe` with rule 41, the step refusal
  byte for byte with `QCORE_GATEWAY_RULES_OFF=41`.
- `legacy_scalar_statement_forms.rs`: the clause hook matches with
  `clause_candidate` (statement position keeps `candidate`, so a comma
  statement is unchanged), reads a comma's operands in order
  (`scalar_form_comma`), and returns the clause's instructions.
  `scalar_form_store` is split into `scalar_form_store_read` (classes and the
  reader's plan) and the decision, so the comma uses the same reading per
  operand; single-form behaviour is unchanged.
- `legacy_parenthesised_callee.rs`: `classify_for_clause` returns the clause's
  instructions (one, except an admitted comma).
- `legacy_c.rs`: `Statement::For` gains `init_rest` and `increment_rest`, the
  further operands; a counted loop (W43) is never recognised over a clause
  with a rest. `legacy_list_iteration.rs` sets both empty.
- `legacy_cfg_builder.rs` (`push_clause_rest`) and
  `legacy_condition_desugar.rs` (`compile_planned_for`): the clause's first
  node leads to its further operands' nodes, in order, then to the header (or
  the list step). An empty rest pushes no node, so every other CFG keeps its
  node ids.
- `proof/QCore/ScalarStatementForms.lean`, `proof/AuditScalarStatementForms.lean`,
  generated `proof/QCore/Vectors/ScalarStatementFormsVectors.lean` and
  `proof/QCore.lean`: the comma model below. The table is single-source because
  `test_no_unenrolled_hand_copied_vector_modules` refuses a new hand-copied
  `const *_VECTORS` (the first scoped-gate attempt's one Python failure).
- `docs/reports/libc-reading-site-evidence/bindings.json`: deliberate re-pin
  of the `scalar-reader` digest (`legacy_condition_desugar.rs`, edited in
  `compile_planned_for`; `fn scalar_accessor_condition` unchanged), the same
  kind of re-pin as `720bbc0b0`. Found by the second scoped-gate attempt's
  four Rust failures, all in `libc_reading_site_evidence` and
  `reading_site_domain`.
- `docs/agents/rules/41.md` (regenerated `docs/agents/gateway.md`,
  `docs/agents/README.md`): the clause reading, `decide_comma`,
  `push_clause_rest`, and the two theorems.
- `crates/qcore-c-gateway/tests/scalar_statement_forms.rs`: migrated to
  `locks/scalar_statement_forms.verdicts.lock` (user decision 3) and removed
  from `LEGACY_UNLOCKED_GATEWAY_TESTS` in `scripts/gateway_verdicts.py`, since
  its comma fixture moves; `x_size` is spelled `__SIZE_TYPE__` (the LLP64
  scan's one counted hazard in the file).

## Lean (`QCore.ScalarStatementForms`)

| Theorem | Statement |
|---|---|
| `comma_vectors_hold` (generated, `QCore.Vectors.ScalarStatementFormsVectors`) | `decideCommaOutcome` agrees with the 9 rows of the single-source table the Rust `the_comma_vectors_hold` also reads |
| `comma_outcome_admitted_iff` | the table's `admitted` outcome is exactly `decideComma`'s admission |
| `operands_admitted_each` | an admitted operand list has every operand an expression store `decide` admits |
| `comma_admits_only_admitted_operands` | an admitted comma has at least two operands, each admitted on its own |
| `a_refused_operand_refuses_the_comma` | one refused operand refuses the clause (fail closed) |
| `a_single_operand_is_no_comma` | fewer than two operands is `mismatched` |
| `operand_refines_lowering` | an operand's concrete store is a run of its node (`forget X` or the path write) |
| `comma_is_sequential` | the clause's concrete post-state (operands in order, C11 6.5.17p2) is a run of its nodes in order |
| `comma_preserves_frame` | the clause rebinds no pointer and keeps the owed set |

The audit lists 31 theorems (was 22), axioms only `propext` and `Quot.sound`.
The Rust binding is the shared JSON table (`the_comma_vectors_hold`); the CFG
order is the premise the Lean `Runs` list states (trust boundary 28).

## Controls and verdict movement

Locked suite `scalar_statement_forms`, 22 cases. The one moved pin:

| Case | Base | Tip | Attribution |
|---|---|---|---|
| `a_comma_of_steps_in_a_for_clause_is_its_steps_in_order` (was `…keeps_its_refusal`) | `Unknown` [step refusal] | `Safe` [] | rule 41's comma reading |

New cases: `a_comma_of_three_forms_in_either_clause_is_read_in_order` (`Safe`:
init and increment commas, plain, compound and step forms),
`a_comma_store_through_a_local_record_member_is_a_typed_path` (`Safe`),
`a_comma_with_a_pointer_step_keeps_its_refusal`,
`a_comma_with_a_volatile_operand_keeps_its_refusal`,
`a_parenthesised_comma_operand_keeps_its_refusal` (each `Unknown` with the step
refusal), and two tracked-record cases (`j--, r->count += 1`, live and after
release) that an older route refuses with `unmodeled expression may mutate a
formal resource identity`, a refusal rule 41 never reads, so they stay
`Unknown`. Every other case keeps its base verdict and vector (only the source
digest is new: the suite had no lock).

**Prediction (not measured here).** The integrator's declared measurement may
move `mk_lib.c::chunk_header` (the function the source report found blocked
only by this leaf) from `Unknown` toward `Safe` in the Fluent Bit profiles, and
other functions whose only leaf is a `for`-clause comma of scalar steps. No
pinned corpus row names `chunk_header` (`git grep`).

## What stays open

Nothing of this follow-up. A comma at statement position (`a++, b++;`) is
still refused: the follow-up names the `for` clause only, and the source
census counted no statement-position comma among its five families.

## Findings

- Rule 41 is not asked for a comma whose operand writes through a tracked
  record (`r->count += 1`): an older route refuses the clause with a refusal
  outside rule 41's five families, so the fixture stays `Unknown`. Recorded as
  a pinned control, not a follow-up.

## Files likely to conflict

`crates/qcore-c-gateway/src/legacy_c.rs` (`Statement::For`, the `for`
parser), `legacy_cfg_builder.rs`, `legacy_condition_desugar.rs`,
`scripts/gateway_verdicts.py` (allowlist), generated `docs/agents/gateway.md`
and `docs/agents/README.md`.

## Gate

`python3 scripts/gate_scope.py --base 1e576b48c --out private/gate-3` on
`aedc9bed3` (records-only after the measured tip `8b2ce9fbb`), through
`private/toolchain/env.sh`, exit 0 (`private/gate-3/gate.json`):

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| Clippy (`--all-targets -D warnings`) | 0 | |
| Lean (`check_lean_audits.py`, proof roots changed) | 0 | 657 audits |
| Python suite | 0 | 929 tests |
| Rust suite | 0 | 764 units, 810 summaries; 11,143 passed, 0 failed, 25 ignored |
| `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |

Also: Windows-target Clippy (`--target x86_64-pc-windows-msvc`,
`qcore-c-gateway --all-targets`) exit 0; the LLP64 fixture scan over the
suite exit 0 (0 counted); `gateway_verdicts.py check --base 1e576b48c` exit 0
(14 locks); `apply_amendments.py --check` exit 0.

Earlier attempts: `private/gate` (on `925ab7a14`) stopped after its Python
step failed `test_no_unenrolled_hand_copied_vector_modules` (fixed in
`69fb46efa`); `private/gate-2` (on `1d399abb0`) exited 1 with four Rust
failures, the reading-site digest (fixed in `8b2ce9fbb`); every other step
passed there.
