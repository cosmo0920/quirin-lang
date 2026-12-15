# FQ-24: K5-BUILTIN-EXPECT-ROOT-CLOSURE

This card covers matrix follow-up `K5-BUILTIN-EXPECT-ROOT-CLOSURE`. It was
registered by K5-LOCAL-ORIGIN-ALIASES and triaged by FT-4 (Batch F, row 53,
effort S, area gateway). USER DIRECTION 2026-12-13: one card per remaining
named follow-up. Base `31a4bc13c`. Gateway rule **5b** (amended), Lean module
`QCore.BuiltinExpectRootClosure`.

## Increment

**FQ-24 (gateway rule 5b amended).** Rule 5b's return premise needs a
root that the custody closures never bind and that no `may_bind` names.
Three closures answer it:

- the lexical closure, `borrowed_actual::untracked_bases`;
- the lexical `may_bind`, `typed_field_access::bound_names`;
- rule 10l's AST closure, `typed_root_declarations::Walk`.

All three read `__builtin_expect` as an uncontracted callee. So
`likely((rtmr = TAILQ_FIRST(&rkts->rkts_timers)) != NULL)` put `rkts` in
`may_bind`. Rule 77 then did not take `rkts` as a root, and the null test of
`rtmr` stayed `unknown_alias:rtmr`.

The new module `builtin_expect_root.rs` changes this. It reads
`__builtin_expect(E, K)` as `E` itself when:

- the call has exactly two actuals;
- through parentheses, the hint is one token of ASCII digits (the token
  readers, the same spelling rule 5h admits);
- or, for the AST reader, the hint is an `IntegerLiteral` through parentheses
  and implicit casts.

The module is hooked into the three closures. The wrapper's own actuals then
seed no custody actual and no `may_bind` name. Every call, write, address or
assignment inside `E` is still read as it is in the bare `( E )`. Any other
spelling keeps the call reading: a named, suffixed or effectful hint, a third
actual, or `__builtin_expect_with_probability`.

The change only removes bindings. Five new fixtures move from `Unknown` to
`Safe`, each matching the bare form that was already `Safe` at base. No
existing lock or pinned expectation moved in the targeted runs. The follow-up
is retired.

## 1. Re-verification

`git log --oneline 31a4bc13c --grep K5-BUILTIN-EXPECT-ROOT-CLOSURE` is empty.
Before this card, the only code that unwrapped `__builtin_expect` was rule
5h's condition reader (`legacy_condition_desugar::parse`) and the leaf
readers. The three closures did not.

A probe at base showed the follow-up's shape is still live:

- the follow-up's body,
  `if (__builtin_expect(((rtmr = (&rkts->timers)->tqh_first) != 0), 1)) return rtmr->n;`,
  is `Unknown` with `unknown_alias:rtmr`;
- the bare `if ((rtmr = (&rkts->timers)->tqh_first) != 0)` is `Safe`.

The entry has no `depends_on`.

## 2. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/builtin_expect_root.rs` (new) | `literal_hint_tokens` (token form: the index of the wrapper's `)`), `literal_hint_spelling`, `literal_hint_call` / `literal_hint_node` (AST form). Unit tests: `decision_vectors_hold`, plus controls for each refused spelling and call shape. |
| `crates/qcore-c-gateway/tests/vectors/builtin_expect_root.vectors.json` (new) | Single-source decision vectors (`decision-vectors/1`): tables `hint_spelling` (5 rows) and `hint_node` (4 rows). |
| `crates/qcore-c-gateway/src/lib.rs` | `mod builtin_expect_root;`, between `FQ-24 hook` comments. |
| `crates/qcore-c-gateway/src/typed_field_access.rs` | `bound_names`: a literal-hint wrapper does not open an argument depth. Its tokens read as a parenthesised `E`. |
| `crates/qcore-c-gateway/src/borrowed_actual.rs` | `seed_call_arguments` skips the wrapper's actuals. `closure_reasons` (census only) does the same, so the census does not list reasons the closure no longer binds. |
| `crates/qcore-c-gateway/src/typed_root_declarations.rs` | `Walk::call` returns early for the wrapper. The walk still descends into `E`, so the events inside it are read. |
| `crates/qcore-c-gateway/tests/k5_builtin_expect_root_closure.rs` (new) | End-to-end controls and the 14-case verdict lock (§4). |
| `crates/qcore-c-gateway/tests/locks/k5_builtin_expect_root_closure.verdicts.lock` (new) | 14 cases. |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` | Two must-never-be-Safe cases: `builtin-expect-root-released-after` and `builtin-expect-root-handed-on-inside`. |
| `proof/QCore/BuiltinExpectRootClosure.lean`, `proof/AuditBuiltinExpectRootClosure.lean`, `proof/QCore/Vectors/BuiltinExpectRootClosureVectors.lean` (generated), `proof/QCore.lean` | Lean parity module, its audit, the generated vector module, and the generated imports. |
| `docs/agents/rules/5b.md`, `docs/agents/gateway.md` | The amendment paragraph, and its generated topic entry. |
| `docs/reports/libc-reading-site-evidence/bindings.json` | The `declaration-reader` digest is re-pinned, because `typed_field_access.rs` changed. `fn scalar_pointer_result` is unchanged. `libc_reading_site_evidence` (6 passed) and `reading_site_domain` (1 passed). |

Every change under `crates/*/src` is a behaviour change of rule 5b's
closures. It only removes the wrapper's own bindings. None of it is an
extraction.

## 3. Theorems (`QCore.BuiltinExpectRootClosure`, 17, plus 2 generated vector theorems, all audited)

The model is expressions carrying `QCore.TypedRootDeclarations.BindingEvent`
events and `may_bind` names. Each is read two ways: the call reading
(`amended = false`) and the amended reading.

| Theorem | Statement |
|---|---|
| `a_literal_wrapper_reads_as_its_operand` | `events true (expect e lit) = events true e`, and the same for `mayBind` |
| `a_literal_wrapper_evaluates_as_its_operand` | `evalW` of `expect e []` equals `evalW` of `e`, in either argument order (C agrees, over `QCore.BuiltinExpectCondition`) |
| `events_within`, `mayBind_within` | every amended event or name is one the call reading produced |
| `bound_mono` | `Bound` is monotone in the event list |
| `the_reading_binds_within_the_call_reading` | over a body, a name the amended closure binds, the call reading bound |
| `the_reading_may_bind_within_the_call_reading` | the same for `may_bind` |
| `a_non_literal_hint_keeps_the_call_reading` | a non-literal hint gives exactly the call reading's events and names |
| `a_non_literal_hint_binds_the_operand_roots` | so every root of its operand is `Bound` |
| `a_call_inside_the_operand_still_binds` | an uncontracted call inside a literal-hint wrapper still binds its roots |
| `an_assignment_inside_the_operand_still_binds` | an opaque assignment inside it still binds its destination |
| `admitted_nodes_are_literals`, `nodeVectors_match` | the admitted AST hint kind is exactly the integer literal, which has no event |
| `admitted_tokens_are_literals` | an admitted token spelling has no event (rule 5h's `admitted_spellings_are_literals`) |
| `the_token_spellings_are_rule_5h` | the token spellings reuse `BuiltinExpectCondition.vectors` |
| `the_timers_next_root_is_served` | on the follow-up's shape, `rkts` is in no `may_bind` and no `Bound`, and `rtmr` is still bound |
| `the_call_reading_named_the_root` | the call reading named `rkts` in `may_bind` |

**Binding.** `tests/vectors/builtin_expect_root.vectors.json` is the single
source. `scripts/gen_decision_vectors.py` generates
`QCore.Vectors.BuiltinExpectRootClosureVectors`, whose
`hint_spelling_vectors_hold` (5 rows, `tokenAdmitted`) and
`hint_node_vectors_hold` (4 rows, `nodeAdmitted`) are audited. The unit test
`builtin_expect_root::tests::decision_vectors_hold` runs the Rust classifiers
`literal_hint_spelling` and `literal_hint_node` on a representative of each
row.

**Premises stated, not proved (trust boundary 28):**

- faithful Clang token and AST extraction;
- the Rust-to-Lean correspondence of the three hooks.

The soundness argument is that the builtin has no custody effect: its value
is `E` and its events are `E`'s (`BuiltinExpectCondition`). The model takes
that as the meaning of the wrapper. It is not derived from C.

## 4. End-to-end controls

`tests/k5_builtin_expect_root_closure.rs` uses the generic `k_*` surface of
`fixtures/contracts/descriptor_generic.qv`. It has two record types: `struct
s`, with an embedded `timers` head, and `struct t`. The "Base" column was
measured by restoring the three base readers at `31a4bc13c` with the new suite
in place. That build was temporary and is not committed.

| Case | Base | Tip |
|---|---|---|
| `admit_01_timers_next_shape` (the follow-up's body) | Unknown `unknown_alias:rtmr` | Safe |
| `admit_02_timers_next_bare` (the bare `if ((…))`) | Safe | Safe |
| `admit_03_unlikely_null_test` (`!!(…) == 0`, hint 0) | Unknown `unknown_alias:n` | Safe |
| `admit_04_parenthesised_hint` (`(1)`) | Unknown `unknown_alias:n` | Safe |
| `admit_05_returned_loaded_local` (rule 77's return) | Unknown `unknown_alias:rtmr` | Safe |
| `admit_06_wrapper_inside_a_borrowed_actual` | Unknown `unknown_alias:n` | Safe |
| `keep_01_named_hint`, `keep_02_suffixed_hint` (`1L`), `keep_03_effectful_hint`, `keep_04_with_probability` | Unknown (branch-condition refusal) | unchanged |
| `keep_05_uncontracted_call_inside` | Unknown (`k_other` in branch condition) | unchanged |
| `keep_06_root_rebound_inside` | Unknown (branch-condition refusal) | unchanged |
| `keep_07_root_released_after` | Unknown `unknown_alias:n`, `n/r`, `r` | unchanged |
| `keep_08_root_handed_on_before` | Unknown `unknown_alias:n`, `r`, `k_other` | unchanged |

Every `Safe` rechecks its certificate. The lock was written by
`gateway_verdicts.py sync --suite k5_builtin_expect_root_closure`.
`gateway_verdicts.py check --base 31a4bc13c` exits 0.

The suffixed hint `1L` keeps the token readers' refusal. The AST reader would
admit `1L` as an `IntegerLiteral`. The lexical `may_bind` is consulted in
every arm of rule 5b, so it still binds, and the served answer is the
conservative one. Both readings are sound: `1L` has no event.

## 5. Verdict movement

The only movement is the five `admit_*` rows above, from `Unknown` to `Safe`.
They are new fixtures, so no existing pin moves.

Targeted runs at the tip passed with no other move:

- the crate's unit tests (1,784 passed at `5174957e7`);
- every gateway suite that spells `__builtin_expect` or `likely`:
  `builtin_expect_null_test`, `clang_gap_phase4`, `condition_call_desugar`,
  `condition_leaf_reads`, `contract_noreturn_borrowed_tails`,
  `loop_reacquisition_leak`, `null_safety_property`,
  `written_set_derivation`;
- the closure suites `k5_local_origin_aliases`, `typed_root_declarations` and
  `lexical_closure_nested_assignment`.

The scoped gate's Rust suite is the measurement for every other pin (§7).

**Measured re-pin (DISCHARGE).** No repository pin names
`rd_kafka_timers_next`. Its row exists only in the user's 2026-11-24 `current`
run. The re-pin of that row is the integrator's `quirin-audit measure` on the
landing tip. The prediction: the row leaves `unknown_alias:rtmr`, which was
its only blocker. The pinned corpus has no row for it in the repository.

## 6. What stays open

Nothing of this follow-up. Two boundaries are kept on purpose and are not
registered, because they are fail-closed refusals with no measured demand:

- an assignment whose value is a wrapper, such as
  `x = __builtin_expect(r->n, 0)`, still makes `x` opaque. Every closure's
  `opaque` test sees a call there;
- `__builtin_expect_with_probability` and suffixed hints keep the call
  reading.

## 7. Gate

The scoped gate ran on the tip `870143ab5`. It was not run with `--full` or
`--landing`. Logs are under `private/gate-2/`, which is untracked.

| Command | Exit | Counts |
|---|---|---|
| `env.sh python3 scripts/gate_scope.py --base 31a4bc13c --out private/gate-2`, all 8 steps | 0 | |
| submodules / fmt / clippy (`-D warnings`) | 0 / 0 / 0 | |
| lean (`check_lean_audits.py`, the full run, because a proof root changed) | 0 | 658 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 933 tests, 0 skipped |
| rust-suite (`run_test_binaries.py`) | 0 | 767 units, 11,146 passed, 0 failed, 25 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |
| Windows Clippy: `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings` (at `697eac421`) | 0 | |
| `gateway_verdicts.py check --base 31a4bc13c` | 0 | 13 locks |
| `gen_decision_vectors.py --check`, `gen_rule_docs.py --check` | 0 / 0 | 25 vector files |
| LLP64 scan over the new test and module | 0 | 0 counted |
| `apply_amendments.py … --check`, `check_report_hygiene.py` | 0 / 0 | |

An earlier gate on `cbc128807` (`private/gate/`) was stopped by this card
after its Python step failed: 1 of 933 tests,
`test_no_unenrolled_hand_copied_vector_modules`. The first version declared
hand-copied `HINT_VECTORS` and `NODE_VECTORS` constants, which that test
refuses. Commit `697eac421` moved them to single-source decision vectors. The
fmt, clippy and Lean steps of that run had passed (658 audits). Its Rust suite
had not started.

## 8. Findings

- A gateway module may not declare hand-copied `const *_VECTORS`. New Lean
  bindings go through `tests/vectors/*.vectors.json` and
  `gen_decision_vectors.py`. Older modules such as `borrowed_path_local.rs`
  still use the hand-copied pattern.
- The lexical `may_bind` (`bound_names`) is consulted in both arms of rule
  5b's `position_pointer_root` (lexical-answers and AST-answers). Unwrapping
  only the AST closure would not have moved the follow-up's row.
- `borrowed_actual::root_names` lists a member name that follows `->` as a
  root, for example `timers` in `( & rkts -> timers )`, because it checks
  only the next token. That makes the closure more conservative, never less,
  so it is not a soundness gap, and nothing here depends on it. Recorded, not
  registered.

## 9. Files likely to conflict

`crates/qcore-c-gateway/src/lib.rs` (module list),
`tests/fixtures/adversarial_never_safe.json`, `docs/agents/rules/5b.md`, and
the generated `proof/QCore.lean`, `docs/agents/gateway.md` and
`docs/reports/INDEX.md`.

## Integration fix (FQ6)

The FQ6 landing gate on `c4f0c4720` failed
`access_path_positions::an_identity_cast_of_a_returned_load_certifies`. FQ-11
pinned `rd_list_elem`'s `__builtin_expect`-guarded loop there as
`unknown(&[RETURN])`, and named this follow-up as the cause. This card
discharges that follow-up, so the two rows moved by design:

| Returned spelling, under `if (__builtin_expect(!!(idx < rl->rl_cnt), 1))` | Base | Now |
|---|---|---|
| `(void *)rl->rl_elems[idx]` | Unknown (`unmodeled call, aggregate or indirect access in return expression`) | Safe, no diagnostics |
| `rl->rl_elems[idx]` | Unknown (same) | Safe, no diagnostics |

- **Why Safe is sound.** Measured at the merged tip, the same bodies give
  `Safe` with no diagnostics, and the certificate rechecks, under the guards
  `idx < rl->rl_cnt` and `!!(idx < rl->rl_cnt)`, with and without the cast.
  Rule 5b reads a literal-hint `__builtin_expect(E, K)` as `E`
  (`a_literal_wrapper_reads_as_its_operand`,
  `a_literal_wrapper_evaluates_as_its_operand`). The reading binds only roots
  the call reading binds (`the_reading_binds_within_the_call_reading`). So the
  guarded form now agrees with its unguarded control. No rule or Lean change
  was needed.
- **The suite is now locked.** `access_path_positions` was an unlocked legacy
  suite, so its pin could not flip in place. Commit `364a26373`
  (branch `fq6/access-path-positions-lock`, from main) migrated the suite to
  `locks/access_path_positions.verdicts.lock` at main's behaviour. That is
  52 cases, using FL-05's replay through `outcome`, and the suite is removed
  from `LEGACY_UNLOCKED_GATEWAY_TESTS`. The integration branch then re-pins
  the two rows (`#07`, `#08`) with `gateway_verdicts.py sync --suite
  access_path_positions --rule 5b`. Their source digests are unchanged and
  every other case is unchanged.
- **Records.** FQ-11's comment in the test now records the move.
