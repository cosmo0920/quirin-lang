# FQ-82: W48-RETURN-CALL-DECAYED-MEMBER

Card for matrix follow-up `W48-RETURN-CALL-DECAYED-MEMBER` (registered by
[W48-BU-SINGLE-LEAF-BODIES](../w48-bu-single-leaf-bodies/README.md); triaged by
[FT-3](../ft-3-followup-triage/README.md), Batch R, effort S, area gateway).
USER DIRECTION 2026-12-13: one card per remaining named follow-up. Base
`482b74789` (main). Gateway rule [12i](../../agents/gateway.md#constraint-12i)
amended; Lean `QCore.ReturnCallActuals` extended (7 new audited theorems and a
new `decision-vectors/1` table).

## Increment

**FQ-82 (gateway rule 12i, cast form).** The follow-up's own rows were already
discharged: CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 4 (`e9aeaa511`, rule 66
and the `XXH32_finalize`/`XXH64_finalize` declarations) isolated the refusing
route. It was not the whole-return route. Rule 35's element classifier refused
the typedef element `uint32_t[4]`. The sound remainder of the follow-up's
statement, "a decayed scalar array member as the actual of a whole-return call
is not read", is a whole call under a **result cast**, `return (T) f(..., s->arr,
...);`. Family K (W45-RETURN-EXPRESSION-FAMILIES) classifies the bare call,
re-attributes the gate's refusal, and never asks W44. Rule 12i asked W44 only
for the uncast whole call and for B01's scalar form, whose scalar-context test
rejects a cast prefix. So `return (unsigned)f(s->mem32, 1);` stayed `Unknown`
with the access leaf, while `return f(s->mem32, 1);`, `return 1 + f(s->mem32,
1);` and `r = (unsigned)f(s->mem32, 1);` were all `Safe`. Rule 12i gains a third
form. Family K's cast of a whole call with at least one cast, an externally
declared callee, is read as B01's form with the casts as its scalar context: W44
lowers the bare call and only a `None` result is accepted, so the exit escapes
nothing. Every form's acceptance is now one table, `accepts`, bound to
`QCore.ReturnCallActuals.acceptsClass` by `return_call_actuals.vectors.json`.

## 1. Check before building

The entry was open in `docs/reviews/r0_3/acceptance_matrix.json` at
`482b74789`, worded as at triage. Its premise is stale.

- **The rows.** Round 4 of CG10-INDIRECT-ACCESS-SOLE-RESIDUALS (report
  [§3–4](../archive/gateway-and-clang/cg10-indirect-access-sole-residuals-r4/README.md))
  located the refusal with a held-out fixture of this exact statement. With
  the finalizer declared, `return XXH32_finalize(h32, state->mem32, …)` stayed
  refused, while `&state->mem32[0]` and an `unsigned int m[4]` member were
  `Safe`. Rule 35's arm 2 reads only builtin scalar element words, and Clang
  spells `uint32_t mem32[4]` as `uint32_t[4]`. Rule 66 (typedef scalar
  element) and the two declarations moved `XXH32_digest_endian` and
  `XXH64_digest_endian` (and their callers `XXH*_digest`) Unknown → Safe on
  its route. The whole-return route was never the refuser:
  `StatementIndex::argument` is the W44 hook rule 12i's whole-call form already
  reaches.
- **Reproduced at base, this card.** A probe (removed before commit) ran the
  preprocessed `rdxxhash.c` at the pinned Fluent Bit `da48bebbd` through
  `analyze_unrestricted_c11`, with the two finalizers given the borrowed-only
  declaration `lz4_stream.qv` states. `XXH32_digest_endian` and
  `XXH64_digest_endian` carry **no** diagnostic. Fixtures of the shape with a
  one-level and a two-level scalar typedef element (`typedef unsigned int
  __u32; typedef __u32 u32_t;`), whole-call return, statement and condition,
  are all `Safe`.
- **Fresh measurement at the pin** (§5): the `quirin-audit contracts` route on
  `rdxxhash.c` at `da48bebbd` no longer carries the access leaf on either
  function.
- **The remainder.** A shape sweep at base (`return` vs statement, 28 bodies)
  found one return-specific refusal of a decayed member: a result cast over
  the whole call. It also refused every other gate-refused actual under a cast
  (`&s->um[0]`, a typedef scalar member, `(int)s->memsize`). A local record
  value root (`struct st t = *s; … t.mem32`) is refused in the statement form
  too, so it is not return-specific and is out of scope.

So the follow-up's rows are discharged by round 4. This card implements the
remaining return-position gap its title names, and retires the entry.

## 2. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/legacy_return_call_access.rs` | Rule 12i's third form `Form::CastCall` (`form: "cast-call"` in parity rows). It is asked after the whole-call form and before B01's: `family_k_cast_call_span` gives the call's span, an in-unit definition declines, `lowered_call` asks W44 of the bare call, and a contracted call with no destination is accepted when `accepts(CastCall, …)` holds (`None` only). The return lowers through the existing `lowered_return(…, escapes = false)`. New `ResultClass` and `accepts`, the single acceptance table. The whole-call and B01 closures now call it, a behaviour-preserving extraction (same truth table, bound by the vectors). Module note amended. Unit test `return_call_actuals_vectors_hold`. |
| `crates/qcore-c-gateway/src/legacy_return_family.rs` | `Parser::family_k_cast_call_span`: family K's `cast_call` shape, only with at least one cast (parentheses alone stay W4's and B01's), returning the call span. No change to family K's own decision. |
| `crates/qcore-c-gateway/tests/vectors/return_call_actuals.vectors.json` | New `decision-vectors/1` table `accepts`: 3 forms × 5 result classes × derived CFG on/off = 30 rows. |
| `proof/QCore/ReturnCallActuals.lean` | `Form.castCall`; `ResultClass`, `acceptsClass`, `resultClass`; the theorems in §3; the example `decayedUnderACast`. |
| `proof/QCore/Vectors/ReturnCallActualsVectors.lean`, `proof/QCore.lean` | Generated by `scripts/gen_decision_vectors.py`. |
| `proof/AuditReturnCallActuals.lean` | Imports the vectors module and audits the 7 new theorems and `accepts_vectors_hold`. |
| `crates/qcore-c-gateway/tests/literal_decay_readings.rs` | Four rows `fq82_*` (§4) and two test-only declarations (`sl_keep`, a consuming callee with a scalar result; `sl_copy`, a borrowed reader with an owned result). |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` | Four never-Safe cases `return-cast-call-*` (`QCore.ReturnCallActuals`). |
| `crates/qcore-c-gateway/tests/support/rule_entry_points.rs` | Rule `12i` entry (`return-fallback::return_call_argument_access`) naming the four cases. |
| `docs/agents/rules/12i.md` (and generated `docs/agents/gateway.md`, `docs/agents/README.md`) | The amendment paragraph and summary. |

**Under `crates/*/src`**: one semantic change (the cast form, which can move
`Unknown` → `Safe` only through W44's unchanged decision and a `None`
result) and one behaviour-preserving extraction (`accepts`).

## 3. Theorems (`QCore.ReturnCallActuals`, audited in `AuditReturnCallActuals.lean`)

| Theorem | States |
|---|---|
| `accepts_is_the_class_table` | On the result modes the custody model names, the per-form `accepts` equals the class table `acceptsClass`, in either CFG. |
| `the_cast_form_returns_no_custody` | An admitted cast-form return has a `none` result and ends in `exit false`: it escapes nothing. |
| `a_cast_form_takes_only_a_none_result` | Fail-closed: under a cast, every result class but `none` is refused, in either CFG. |
| `an_owned_result_under_a_cast_keeps_the_refusal` | An owned result under a cast lowers to the refusal, whatever W44 decides. |
| `the_cast_form_is_the_scalar_form` | The cast form's lowering is B01's, for every statement and mode: same admission, same block, same exit. |
| `a_decayed_member_under_a_cast_is_read_before_it_is_returned` | Example: the decayed member at a `Borrowed` position under a cast lowers to the typed read, the second obligation, the call, then `exit false`. |
| `a_releasing_return_under_a_cast_keeps_the_refusal` | Example: an actual at a `Released` position under a cast keeps the refusal. |
| `QCore.Vectors.ReturnCallActualsVectors.accepts_vectors_hold` | The 30 shared rows hold of `acceptsClass` (generated, `by decide`). |

The earlier theorems (`a_statement_w44_refuses_keeps_the_refusal`,
`an_uncontracted_callee_keeps_the_refusal`, `a_custody_position_is_never_used`,
`a_reallocated_result_keeps_the_refusal`, …) are stated for every `Form`, so
they now cover the cast form as well. All build with no `sorry`, no project
axioms, and only `propext`/`Quot.sound` (`gate_lean.py`, 21 axiom lines).

**Rust binding.** `legacy_return_call_access::tests::return_call_actuals_vectors_hold`
asserts the same 30 rows of `accepts`, and that rule 71a's `Uncast` form agrees
with `WholeCall` on every row.

## 4. Controls

`crates/qcore-c-gateway/tests/literal_decay_readings.rs`. Base verdicts were
measured by running the new rows against the base source of the two changed
modules.

| Row | Body (abridged) | Base | Tip |
|---|---|---|---|
| `fq82_a_decayed_member_under_a_result_cast_is_read` | `return (unsigned)sl_read(s->um, 1);` | Unknown (access) | **Safe** |
| | `return (sl_u32)sl_read(s->mem32, (int)s->memsize);` (two-level typedef element) | Unknown | **Safe** |
| | `return ((int)(unsigned)sl_read(s->name, 1));` | Unknown | **Safe** |
| | `return (unsigned)sl_read(&s->um[0], 1);` | Unknown | **Safe** |
| `fq82_the_xxh32_digest_endian_shape_is_read_with_and_without_a_cast` | `XXH32_digest_endian`'s body, uncast | Safe | Safe |
| | the same under `(sl_u32)` | Unknown | **Safe** |
| `fq82_the_cast_form_keeps_every_other_refusal` | `(unsigned)sl_keep(s->name)` (consuming position) | not Safe | not Safe |
| | `(unsigned)g(s->um, 1)`, `g` uncontracted | Unknown (access) | Unknown (access) |
| | `(unsigned)h(s->um, 1)`, `h` defined in the unit | not Safe | not Safe |
| | `(char *)sl_copy(s->um, 1)` (owned result) | not Safe | not Safe |
| | `(unsigned)sl_read(s->names, 1)` (`char *names[4]`) | Unknown (access) | Unknown (access) |
| | decayed member of a freed tracked local | not Safe | not Safe |
| `fq82_a_leak_beside_a_cast_return_is_reported` | `void *p = malloc(4); … return (unsigned)sl_read(s->um, 1);` | Unsafe | Unsafe |

Adversarial (`adversarial_corpus_never_safe_default_pipeline`, profile
`clang_gap`): `return-cast-call-released-member-array`,
`return-cast-call-consumed-member-array`, `return-cast-call-leak-beside`,
`return-cast-call-freed-root`. All four are non-Safe at the tip.
`scripts/tests/test_adversarial_enrollment.py` passes (8 tests).

## 5. Measurement

See [measurement.md](measurement.md): the follow-up's two functions at the
Fluent Bit pin `da48bebbd`, BASE and TIP binaries on one slice of units.

## 6. Verdict movement in the pinned suites

No pinned expectation, lock, vector or digest changes. The new rows are
additive in `literal_decay_readings` (an allowlisted unlocked suite, so no lock
is due) and `adversarial_never_safe.json`. The scoped gate (§9) runs every
selected suite.

## 7. Findings and follow-ups

- **Registered `RETURN-CAST-CALL-UNCONTRACTED-ATTRIBUTION`.** Rule 12k names the
  uncontracted callee for a whole-call return (`return g(s->um, 1);` →
  ``call to uncontracted function `g` ``), but not under a result cast:
  `return (unsigned)g(s->um, 1);` keeps the access leaf. This is attribution
  only, with no verdict effect, and is out of this card's scope.
- **Registered `RETURN-CAST-CALL-OWNED-RESULT-ACTUALS`.** Family K admits an
  `Owned` result under pointer casts when the unit declares an object-pointer
  result, but only on its own classification. When W44 must read the actuals,
  the cast form takes a `None` result only. Extending it needs family K's
  declared-ABI premise carried into rule 12i, with its own Lean case.
- The follow-up's rows rest on the trusted declarations of round 4
  (`CG10-R4-NEUTRAL-DECLARATIONS-UNVALIDATED`, open, unchanged).
- A decayed member of a local record **value** (`struct st t = *s; f(t.mem32)`)
  is refused in statement and return forms alike. That refusal is not
  return-specific and is not registered here. It is recorded as a probe
  observation only.

## 8. Files likely to conflict

`crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` (appended
cases), `crates/qcore-c-gateway/tests/support/rule_entry_points.rs`,
`proof/QCore.lean` (generated), `docs/agents/gateway.md` and
`docs/agents/README.md` (generated), `docs/reports/INDEX.md` (generated). FQ-71
and FQ-74 touch the return route in `legacy_return_call.rs`,
`return_position_modeled_call.rs`, `ReturnCallCustody.lean` and
`ReturnPositionEscape.lean`. This card edits none of these, but it reads
`ReturnCallCustody.ResultMode`, which FQ-74 changes only in comments.

## 9. Gate

See [gate.md](gate.md).
