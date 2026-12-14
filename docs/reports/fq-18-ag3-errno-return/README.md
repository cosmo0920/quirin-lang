# FQ-18: `return errno;` as a scalar accessor return

Base `b5b08dea4` · Branch `card/fq-18-ag3-errno-return` · Implementation
`c9b4b4a5b` · Follow-up `AG3-ERRNO-RETURN` (amended, not retired) · Gateway
rule [10u](../../agents/rules/10u.md) · Lean `QCore.ScalarAccessorReturn`

## Increment paragraph

**FQ-18 (2026-12-14).** Rule 10u's scalar `return` fallback now reads
`return errno;` as glibc preprocesses it, `return (*__errno_location ());`.
When the single-leaf plan refuses, an operand that is exactly `*F()` or
`(*F())` is admitted under W48-BOTTOM-UP-BATCH3's scalar accessor admission
plus the enclosing scalar result. That admission requires no local body, an
in-force zero-parameter contract with result None and no container effect, a
one-level scalar pointer declaration, and an identity instantiation. The
checked call is kept before an exit that escapes nothing, and the returned
scalar decides nothing. Lean `QCore.ScalarAccessorReturn` has 10 audited
theorems and 64 shared vectors. Reading-site capture uses a new
`scalar-return` route. The frozen binding manifest does not bind that route,
so its observation is omitted and counted, not published. No pinned verdict
moves. No corpus re-measure was run, so the follow-up is amended, not retired.

## Check before building

`git log --oneline b5b08dea4 --grep AG3-ERRNO-RETURN` returns nothing. The
follow-up is still in `named_followups`. A probe at the base reproduced it:
`int rd_errno(void) { return (*__errno_location ()); }` was `Unknown`
("unmodeled call, aggregate or indirect access in return expression"). The
same accessor in `if ((*__errno_location ()) == 4)` was `Safe`.

The upstream checkout named in the common brief
(`private/live-inputs/upstream/fluent-bit`) is not present on this host. The
production shape is therefore taken from the follow-up's own record
(`return (*__errno_location ());`), not re-read from upstream source.

## What changed

- `crates/qcore-c-gateway/src/scalar_accessor_return.rs` (new, pure):
  - `callee` accepts exactly `* F ( )`, with redundant whole-operand
    parentheses allowed. It refuses any other token in the operand (an
    actual, arithmetic, a cast, a second `*`, `&`, a comparison, a comma or a
    subscript).
  - `eligible` is the scalar result conjoined with
    `scalar_accessor_condition::eligible`.
  - Unit tests bind all 64 vectors to the Lean `vectors` line and run 19
    shape rows.
- `crates/qcore-c-gateway/src/legacy_scalar_accessor_return.rs` (new): the
  `Parser::scalar_accessor_return` hook.
  - It runs the condition route's checks in the same order: shape, contract
    lookup, eligibility, then the ordinary `instantiate_call` with
    `ResultUse::Tested`.
  - The instantiated call must be `is_identity_call`.
  - A decline restores the probe state (`Parser::probe`).
  - For `__errno_location` it captures a reading-site observation with route
    `ScalarReturn` and 8 named checked predicates.
- `crates/qcore-c-gateway/src/legacy_call_instantiation.rs`:
  `instantiated_return` asks the hook only in the `Err` arm of its existing
  single-leaf plan. It first restores the state saved before that plan. Every
  return the fallback admitted before is lowered byte for byte as before. The
  parity row keeps the original refusal text when the hook also declines.
- `crates/qcore-c-gateway/src/reading_site_evidence.rs`:
  - New `Route::ScalarReturn` (serialized `scalar-return`), with model id
    `QCore.ScalarAccessorReturn.admission_needs_every_fact`.
  - New `route_bound`: a route is bound only when every proposition of the
    declaration in the frozen manifest has `local_predicate_ids` for it.
    `capture` omits an unbound route and counts
    `route-unbound-in-binding-manifest`.
  - The existing captures (`scalar-condition` for `__errno_location`,
    `nested-argument` for `__errno_location` and `strerror`) are all bound, so
    they are unchanged. A unit test pins this.
- `crates/qcore-c-gateway/src/legacy_c.rs`, `lib.rs`: module wiring only.
- `proof/QCore/ScalarAccessorReturn.lean`, `proof/AuditScalarAccessorReturn.lean`
  (new) and `proof/QCore.lean` (one import, a generated file).
- `docs/agents/rules/10u.md`: an amendment paragraph.
  `docs/agents/gateway.md` was regenerated.
- `crates/qcore-c-gateway/tests/fq_18_scalar_accessor_return.rs` (new): the
  controls.

These files are kept byte-identical on purpose, because they are pinned
artifacts of the libc reading-site evidence (`bindings.json`):
`legacy_condition_desugar.rs`, `proof/QCore/ScalarAccessorCondition.lean`,
`LibcReadingPremises.lean`, `LibcReadingSiteEvidence.lean` and `bindings.json`
itself. The manifest digest `7ca8f2c1…` is pinned by `formal-leaves.json` and
by every published receipt. Precedent: BUILTIN-EXPECT-NULL-TEST and
MK-EVENT-CELL-CROSS-FUNCTION. No provider or contract file changed.

## Theorems (`QCore.ScalarAccessorReturn`)

| Theorem | Statement |
|---|---|
| `vectors_match` | the 64 evaluated admission vectors equal the pinned `vectors` (bound in Rust) |
| `admission_needs_every_fact` | admission implies all six facts |
| `admission_is_the_condition_admission` | with a scalar result, admission is exactly `ScalarAccessorCondition.eligible` |
| `a_pointer_result_function_refuses` | no scalar result, no admission |
| `an_unread_pointee_refuses` | no one-level scalar declaration, no admission |
| `a_custody_result_refuses` | a result other than None, no admission |
| `a_local_body_refuses` | a callee with a local body, no admission |
| `call_errors_and_state_survive` | a refused ordinary call keeps its state and diagnostics through the exit |
| `the_exit_keeps_the_complete_post_call_state` | the exit's state is the post-call state |
| `the_value_decides_nothing` | the exit is the same for every returned scalar value |

Faithful source and type extraction, contract truth and Rust/Lean
correspondence remain trust-boundary-28 premises.

## Controls (`tests/fq_18_scalar_accessor_return.rs`)

- **Positive.** Each of these is `Safe` with no diagnostic:
  - `return (*__errno_location ());`
  - `return ((*__errno_location ()));`
  - `return (*q_slot ());`
  - the same return after a branch.
- **Neighbour.** An owned resource left live beside the admitted return still
  reports its `Leak` and is never `Safe`.
- **Negative.** Each of these stays non-`Safe` with its refusal:
  - `+ 1`, unary `-` and an `(int)` cast around the accessor;
  - `**F()` over `int **`;
  - a `volatile int *` pointee;
  - an owned result;
  - a parameter;
  - a callee with a local body;
  - a contracted callee with no unit declaration;
  - a pointer-result enclosing function.

  The exact refusal text is pinned for `+ 1`.
- **Measured boundary.** The bare `return *__errno_location ();` stays refused
  (`AG3-ERRNO-RETURN-BARE-SPELLING`).
- **Evidence.** The return route records no reading site, and counts
  `route-unbound-in-binding-manifest`. The condition route still captures, and
  does not count that omission.

## Verdict movement

Only the new fixtures move (`Unknown` to `Safe` for the admitted shape). No
existing lock, vector, digest or pinned expectation changed. The scoped gate
below runs the root suite.

## What stays open

- `AG3-ERRNO-RETURN` (amended):
  1. the corpus re-measure of rd_kafka_errno on the user's current run;
  2. `cmt_errno()` as an actual of the cross-unit cmt_errno_print in
     cmt_labels_create, a different position;
  3. published return-position reading evidence;
  4. the bare spelling.
- `AG3-ERRNO-RETURN-READING-BINDING` (new): bind `scalar-return` in the
  manifest and re-issue `formal-leaves.json` and the receipts in one reviewed
  change.
- `AG3-ERRNO-RETURN-BARE-SPELLING` (new): at the base, the parser's
  environment has no `__errno_location` contract when the fallback sees the
  bare spelling. The cause is not established. The declared-ABI reader
  treating `* F ( )` as a declaration is a suspicion only.

## Findings

- The bare-spelling environment gap above.
- Rule 119's derived-return views are not touched: the route places no flow
  obligation on any base.

## Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_call_instantiation.rs` (one arm of
  `instantiated_return`).
- `crates/qcore-c-gateway/src/reading_site_evidence.rs`.
- `crates/qcore-c-gateway/src/legacy_c.rs` and `lib.rs` (module lines).
- The generated `proof/QCore.lean` and `docs/agents/gateway.md`.

## Gate

See [gate](#gate-results) below; filled in after the scoped run.

### Gate results

Pending.
