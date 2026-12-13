# FQ-11: an identity cast of a returned pointer load (K6-RETURN-IDENTITY-CAST)

Card **FQ-11** (rolling follow-up queue, Batch D, triaged by FT-4), branch
`card/fq-11-k6-return-identity-cast`, base `bfdd25118`. Discharges
`K6-RETURN-IDENTITY-CAST` (registered by K6-DIRECT-POSITION-ACCESS). Gateway
rule 10k (2) amended; Lean `QCore.ReturnCastView` extended.

## Increment paragraph

**FQ-11 K6-RETURN-IDENTITY-CAST** (rolling queue Batch D, base `bfdd25118`;
gateway rule 10k (2) amended, Lean `QCore.ReturnCastView`;
[report](README.md)). Rule 10k (2)'s
typed return reader stripped only implicit `LValueToRValue`/`NoOp`/`BitCast`
conversions, so an explicit cast of a returned load was no value form:
`return (void *)rl->rl_elems[idx];` kept the return refusal although
`return rl->rl_elems[idx];` was decided. A top-level explicit cast of the
returned value that rule 12h classes as `qualifier`, `byte-view` or
`typed-view` (no `volatile`/`_Atomic` result pointee, a result the positive
pointer test admits) is now read as its operand, which must be a pointer read
under the unchanged never-bound, not-`may_bind` root premise; the reader read
no explicit cast of a returned value before, so the reading only answers
returns it refused. A punned view, a function-pointer or function/object
conversion, an integer or null made a pointer, a qualified result and a cast of
a decayed array keep the refusal. `QCore.ReturnCastView` gains
`stripsReturnCast` and seven audited theorems, bound to Rust by the
single-source `return_identity_cast.vectors.json` (generated
`QCore.Vectors.ReturnCastViewVectors`, two more audited theorems). No pinned verdict, lock or expectation moved.
`rd_list_elem` itself stays Unknown: its `likely` guard puts `rl` in a
`__builtin_expect` actual, which rule 5b's closure binds, refusing the uncast
return identically (K5-BUILTIN-EXPECT-ROOT-CLOSURE, amended with the row).

## Check before building

`git log --oneline bfdd25118 --grep K6-RETURN-IDENTITY-CAST` is empty, and the
entry is in `named_followups` as the triage states it. At the base,
`typed_access_positions::strip_pointer_value` reads through implicit casts only
and `Reader::value` has no arm for `CStyleCastExpr`, so every pointer-typed
explicit cast at the top of a return refused there. The follow-up was open.

## What changed, file by file

- `crates/qcore-c-gateway/src/typed_access_positions.rs`: `strips_return_cast`
  (the class decision), `returned_cast_operand` (through parentheses, a
  `CStyleCastExpr` whose result passes `is_pointer`, classified by
  `cast_semantics::classify_node`, no `volatile`/`_Atomic` result pointee) and
  one hook in `StatementIndex::returned`: an admitted cast's operand is read by
  the unchanged `Reader::value` and must be pointer-valued; the root premise
  check after it is unchanged. Two unit tests, one of them the
  `decision-vectors/1` harness over the vector file. The call-actual reader (`argument`) is untouched (rule 12h (3) and
  rule 71a own that position).
- `crates/qcore-c-gateway/tests/vectors/return_identity_cast.vectors.json`
  (14 rows) and the generated `proof/QCore/Vectors/ReturnCastViewVectors.lean`
  and `proof/QCore.lean` (`python3 scripts/gen_decision_vectors.py`).
- `crates/qcore-c-gateway/tests/access_path_positions.rs`: two integration
  tests (below).
- `proof/QCore/ReturnCastView.lean`, `proof/AuditReturnCastView.lean`: the new
  section and its nine `#print axioms` lines (seven module theorems, the
  generated vectors' `_hold` and `_count`) (the existing audit file, so the
  audit-file count is unchanged).
- `docs/agents/rules/10k.md` (amendment paragraph) and the generated
  `docs/agents/gateway.md` (`python3 scripts/gen_rule_docs.py`).

## Theorems added (`QCore.ReturnCastView`)

| Theorem | Statement |
|---|---|
| `Vectors.ReturnCastViewVectors.return_identity_cast_vectors_hold`, `_count` (generated) | `stripsReturnCast` agrees with the 14 rows of `return_identity_cast.vectors.json`, which the Rust harness also checks. |
| `only_identity_classes_are_stripped` | a stripped cast is a `qualifier`, `byteView` or `typedView` conversion. |
| `a_qualified_result_keeps_the_refusal` | a `volatile`/`_Atomic` result pointee is never stripped. |
| `a_non_identity_cast_keeps_the_refusal` | `functionPointer`, `functionObject`, `integerToPointer`, `nullPointer` and `punnedView` are never stripped. |
| `a_stripped_cast_returns_the_same_identity` | for a stripped class, `convert` yields a value carrying the operand's identity (`CastSemantics.view_preserves_identity`): the caller is handed the pointer the uncast return hands it. |
| `a_stripped_cast_is_its_operand` | the reader through a stripped cast is exactly the operand's read, so every refusal of that read stands. |
| `a_kept_cast_refuses` | every other cast reads as a refusal, as before the card. |
| `the_cast_reading_only_adds` | whatever the cast reading admits, the operand's read admits (no new admission beyond the uncast spelling's). |

Correspondence of the Lean model to the Rust is by the shared vectors and
review (trust boundary 28), as for the module's rule-71a section.

## Rust binding and controls

- Unit (`typed_access_positions::tests`): `k6_return_identity_cast_vectors_hold`
  checks every row of the vector file through the `decision-vectors/1` harness; `an_identity_cast_of_a_returned_load_is_the_load`
  admits `(void *)l->elems[i]` (a qualifier), its parenthesised spelling,
  `(struct S *)l->elems[i]` (typed view), `(char *)l->items[i]` (byte view) and
  `(const struct S *)l->items[i]` (qualifier), each refused when the
  pointer-return premise refuses the root `l`; and refuses a punned view, an
  integer-to-pointer, a function-pointer and a function/object conversion, a
  `volatile` result, a cast of a decayed array member and a cast of a plain
  name.
- Integration (`access_path_positions.rs`, complete diagnostic vectors):
  `an_identity_cast_of_a_returned_load_certifies` (five shapes `Safe`, among
  them `rd_list_elem`'s body without its `likely` guard; the two guarded
  spellings, cast and uncast, are both `Unknown` with the one return
  refusal); `a_non_identity_cast_or_a_released_root_keeps_the_return_refusal`
  (a released root through the cast is not `Safe`; an integer, function-pointer,
  function/object and punned cast keep the return refusal, `Unknown`).
- Before/after: with the hook disabled, `an_identity_cast_of_a_returned_load_certifies`
  fails on its first body (`Unknown`, the return refusal), so the fixtures
  exercise the new reading.
- LLP64 scan over the changed test and fixture files: 0 counted, 0 found (the
  integer fixture spells `__INTPTR_TYPE__`).

## Measured movement

No pinned verdict, lock, vector or existing expectation moved (scoped gate
below). The follow-up's production row does **not** move: probing the
`-E -P` spelling K6-DIRECT-POSITION-ACCESS recorded (`probes/probes5.txt`) at
this base,

| Body of `w` (over the unit's `rd_list_t`) | Base | Tip |
|---|---|---|
| `if (idx < rl->rl_cnt) return (void *)rl->rl_elems[idx]; return ((void *)0);` | Unknown (return refusal) | **Safe** |
| `if (__builtin_expect(!!(idx < rl->rl_cnt), 1)) return (void *)rl->rl_elems[idx]; …` | Unknown (return refusal) | Unknown (return refusal) |
| `if (__builtin_expect(!!(idx < rl->rl_cnt), 1)) return rl->rl_elems[idx]; …` | Unknown (return refusal) | Unknown (return refusal) |
| `if (__builtin_expect(!!(idx < 5), 1)) return rl->rl_elems[idx]; …` | Safe | Safe |

The guarded row's remaining refusal is rule 5b's premise: `rl` inside the
`__builtin_expect` actual is bound by the custody closure, which is exactly
`K5-BUILTIN-EXPECT-ROOT-CLOSURE` (registered by K5-LOCAL-ORIGIN-ALIASES for
`rd_kafka_timers_next`). That entry is amended with this row; once it is
discharged, `rd_list_elem` is predicted to need nothing more from this reader.
No corpus re-pin is therefore due from this card.

## What stays open

- `K6-RETURN-IDENTITY-CAST`: discharged and retired.
- `K5-BUILTIN-EXPECT-ROOT-CLOSURE`: amended with the `rd_list_elem` row.
- Out of scope and kept refused on purpose: a `punned-view` return (the
  discharge names qualifier, byte and typed views only), nested explicit casts
  (one top-level cast is read), and casts at a call actual (rules 12h (3), 71a).

## Findings

- The K6 report's "the uncast return is `Safe`" does not hold for the
  production spelling at this base: with the `likely` guard the uncast return
  is refused too, by the `__builtin_expect` root binding. The identity-cast gap
  was real (the unguarded spelling moves) but was not the row's only blocker.

## Files likely to conflict

- `crates/qcore-c-gateway/src/typed_access_positions.rs`,
  `crates/qcore-c-gateway/tests/access_path_positions.rs`
- `proof/QCore/ReturnCastView.lean`, `proof/AuditReturnCastView.lean`, the
  generated `proof/QCore.lean` (rerun `python3 scripts/gen_decision_vectors.py`)
- `docs/agents/rules/10k.md` and the generated `docs/agents/gateway.md`
  (regenerate with `python3 scripts/gen_rule_docs.py`)
- `docs/reports/INDEX.md`, `docs/reports/README.md` (regenerated)

## Gate

Scoped card gate on `da59c93bf` (`sh private/toolchain/env.sh python3
scripts/gate_scope.py --base bfdd25118 --out <worktree>/private/gate`),
[gate.json](gate.json): **exit 0**. Selection: full Rust suite (the diff
reaches `qcore-c-gateway`), the whole Lean audit run (the generated
`proof/QCore.lean` root changed), the Python suite. A first run on
`2e56bb885` exited 1 on one Python row,
`test_no_unenrolled_hand_copied_vector_modules` (the hand-copied
`RETURN_IDENTITY_CAST_VECTORS`; every other step passed, Rust suite 11,079
passed / 0 failed); `da59c93bf` moved the rows to a single-source vector file
and the gate was rerun in full (log `private/gate-run.log`, superseded).

| Command / step | Exit | Counts / notes | Log |
|---|---|---|---|
| `gate_scope.py` — `submodules` | 0 | 1 submodule | `private/gate/submodules.log` |
| `gate_scope.py` — `fmt` | 0 | clean | `private/gate/fmt.log` |
| `gate_scope.py` — `clippy` | 0 | clean | `private/gate/clippy.log` |
| `gate_scope.py` — `lean` | 0 | 653 / 653 audits | `private/gate/lean.log` |
| `gate_scope.py` — `python` | 0 | 922 tests, 0 skipped | `private/gate/python.log` |
| `gate_scope.py` — `rust-suite` | 0 | 760 units; 11,079 passed, 0 failed, 25 ignored | `private/gate/rust-suite.log` |
| `gate_scope.py` — `probe-reevaluation_probe`, `probe-reevaluation_followup` | 0, 0 | clean | `private/gate/probe-*.log` |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` (on `2e56bb885`) | 0 | 653 / 653 | `private/lean-audits.log` |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --all-targets -- -D warnings` (on `da59c93bf`) | 0 | clean | `private/win-clippy2.log` |
| LLP64 fixture scan over the changed tests | 0 | 0 counted, 0 found | stdout |
| `apply_amendments.py … --check`; `check_report_hygiene.py` | 0, 0 | valid; clean | stdout |
