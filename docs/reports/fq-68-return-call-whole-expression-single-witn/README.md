# FQ-68: RETURN-CALL-WHOLE-EXPRESSION-SINGLE-WITNESS

Card for matrix follow-up `RETURN-CALL-WHOLE-EXPRESSION-SINGLE-WITNESS`
(registered by STABILITY-REEVAL-2; triaged by FT-1, Batch O, effort S, area
gateway). USER DIRECTION 2026-12-13: one card per remaining named follow-up.
Base `f1d65b9b5`. Tests and records only: no change under `crates/*/src`, no
verdict moves, no Lean change.

## Increment

**FQ-68 (C-GATEWAY-RETURN-CALL-W4's whole-expression premise).** The extent
check in `return_call::whole_expression_call` (the closing parenthesis must be
the expression's last token) had a single soundness witness,
`a_tail_after_the_call_cannot_launder_the_produced_site`, whose two bodies both
put an untracked local after the call. The five-shape row
`a_call_that_is_not_the_whole_return_expression_is_refused` was documented as
the premise's evidence, but none of its shapes became a false `Safe` with the
check removed. A new row,
`a_tail_that_is_not_an_untracked_value_cannot_launder_the_produced_site`,
drives the check on four bodies whose tail is a null pointer constant, a
comparison with a constant, a formal parameter and a tracked local. With the
check removed at `f1d65b9b5`, three of these were `Safe` and certified and the
fourth was `Unsafe` with its leak charged to the wrong site. Its non-vacuity
control, `return q_alloc();`, is `Safe`. The row goes red under the mutation
even when the earlier witness is skipped. The four bodies are enrolled in
`adversarial_never_safe.json` (`QCore.ReturnCallCustody`). The mutation makes
the default pipeline return `Safe` for three of them. The five-shape row's
docstring now states what that row witnesses and names the two soundness
witnesses.

## 1. Re-verification

The entry was open at `f1d65b9b5`. Its line numbers are stale: the extent check
is now `legacy_return_call.rs:212`, the five-shape row is at
`return_position_modeled_call.rs:408` and the sole witness at `:582`. Its
premise holds with one correction, measured below. The five-shape row no longer
stays **green** under the mutation. Its condition-leaf shape
`return r_release_code(p) & 1;` is sent to `classify_simple`, whose guard
refuses it ("resource call with a formal embedded in an unmodeled expression"),
where the base admits it under rule 10u. That failure is a loss of precision
and fails closed. None of the row's shapes becomes a false `Safe`, so the
row is still not soundness evidence for the premise. Before this card, one test
with two bodies was the only thing standing between the tree and a false
`Safe`, as the follow-up says.

## 2. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/tests/return_position_modeled_call.rs` | New row `a_tail_that_is_not_an_untracked_value_cannot_launder_the_produced_site`: four bodies, each asserting that the return refusal is kept, the status is not `Safe` and the result is uncertified, plus a whole-call non-vacuity control (`Safe`, certified). The five-shape row's docstring was rewritten (its old text, "a call whose result may carry custody, a nested call and the comma operator keep the refusal", was stale after rules 10s/10u/10z/W43/W45). |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` | Four cases `return-call-tail-{null-constant,constant-comparison,formal,tracked-local}`, `rule_refs: ["QCore.ReturnCallCustody"]` (the W4 Lean module; W4 has no numbered rule file, so no `rule_entry_points.rs` entry applies). |
| `docs/reports/fq-68-…/mutations/run_mutations.py`, `mutations/logs/` | The mutation harness, its per-mutation logs and the per-body probe (`probes.txt`; the temporary probe test was removed before commit). |

`return_position_modeled_call` stays in `LEGACY_UNLOCKED_GATEWAY_TESTS`. The
card adds a row and flips no pinned expectation, so no lock migration is due.

## 3. Mutation evidence (harness shipped)

`mutations/run_mutations.py` replaces `(close == texts.len() - 1).then_some(name)`
with `Some(name)`, runs the named test binary and records which tests fail. It
then rewrites the original bytes and asserts the round trip. The green baselines
run last. It ran under `gate_slot.py build` at `f1d65b9b5` with this card's tests
applied (`mutations/logs/summary.txt`):

| Run | Result | Tests that failed |
|---|---|---|
| `extent-off` | 17 passed, 3 failed | five-shape row (precision only), the earlier witness, **the new row** |
| `extent-off-without-sole-witness` (`--skip` the earlier witness) | 17 passed, 2 failed | five-shape row, **the new row** |
| `extent-off-adversarial` | 5 passed, 1 failed | `adversarial_corpus_never_safe_default_pipeline`: SOUNDNESS REGRESSION on `return-call-tail-null-constant`, `-constant-comparison`, `-formal` (each `Safe`) |
| `baseline` | 20 passed, 0 failed | none |
| `baseline-adversarial` | 6 passed, 0 failed | none |

Per-body verdicts (`probes.txt`):

| Body | Unmutated | Extent check removed |
|---|---|---|
| `void *subject(void) { return q_alloc(), (void *) 0; }` | Unknown (return refusal) | **Safe, certified** |
| `int subject(void) { return q_alloc() == 0; }` | Unknown | **Safe, certified** |
| `void *subject(void *p) { return q_alloc(), p; }` | Unknown | **Safe, certified** |
| `void *subject(void) { void *p = q_alloc(); return q_alloc(), p; }` | Unknown | Unsafe, one leak charged to `p`'s site, which is the site the C returns |
| `return q_alloc();` (control) | Safe, certified | Safe, certified |

The tracked-local body is not `Safe` under the mutation. It fails the row
because the return refusal disappears. The mutated analysis would publish an
`Unsafe` accusation computed on the wrong C, which is not a validated
violation. That is why the row asserts the refusal itself and not only
"not `Safe`".

## 4. Theorems

None added. The change adds test evidence and corrects a docstring. No semantics
change, so Lean parity (hard invariant 6) is not engaged. The premise's formal
side is `QCore.ReturnCallCustody.the_lowering_is_the_desugaring`, which is
stated for a whole call, and the new adversarial cases cite that module.

## 5. Verdict movement

None. No lock, pinned expectation, digest or corpus verdict moves. The 20 rows
of `return_position_modeled_call` and the six tests of
`adversarial_never_safe` pass at the tip.

## 6. Findings and what stays open

- The five-shape row is now sensitive to the premise, but only in the
  precision direction (§1). This is recorded here and needs no follow-up,
  because fail-closed loss of precision under a mutation is the intended
  direction.
- No new follow-ups.

## 7. Files likely to conflict

`crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` (cases are
appended at the end, and other cards append there too) and
`crates/qcore-c-gateway/tests/return_position_modeled_call.rs`.

## 8. Gate

See `gate.md` in this directory (scoped card gate, `--base f1d65b9b5`).
