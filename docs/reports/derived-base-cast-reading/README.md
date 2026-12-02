# DERIVED-BASE-CAST-READING

Card DERIVED-BASE-CAST-READING (user decision 2026-12-01: launch this card).
Gateway rule 12y amended in place (no new rule; reserved id 125 unused).
Base `e1b96cd04` (r106) with C-IDENTITY-SITES-AFTER-UNBALANCED-BODY
`660043859` merged (r112, bringing W44-CALLEE-NO-CORPUS-BODY, r110); merged
base `7d58213a0`. Measured tip `d39fda58c`; `424f8c48e` adds only a test-only
type alias for Clippy. [Prediction](PREDICTION.md), frozen before the tip
measurement.

## Problem

A declared derived result (`resource_return_alias`, `_interior`,
`_borrowed_from`) whose base actual is not a place, a place plus one offset, a
literal or `&NAME` is refused when bound: `derived result of F from an
unmodeled base expression`. C-IDENTITY found the case that matters:
`flb_output_get_property` returns `flb_config_prop_get(key, &ins->properties)`,
a borrowed result over a member address.

## Probe (`probe/`, `scripts/census.py`)

Every `unmodeled base expression` leaf on the merged base, with its call's
actuals and base shape:

| Route | Leaves | Base shapes | Rows blocked alone |
|---|---:|---|---:|
| opt-in current | 6 | call x6 (`get_context_arena(context)` for `cfl_arena_calloc` x3 and `initialize_attribute_list`, `ossl_check_const_*_sk_type(sk)` for `OPENSSL_sk_value` x2) | 0 |
| fluent-bit-system | 2 | member address `&ins->properties` (`flb_output_get_property`, static and shared unit) | 2 |

All eight rows were Unknown on the merged base. No cast base occurs on either
route. A lexical cast reading for exact and interior results was drafted and
withdrawn: the route-G cast vectors hold with it disabled, because the typed
statement fallback (rule 12h, `uncast_value_statement`) already reads an
identity-preserving cast of a place from Clang's conversion class, and a
lexical reader cannot tell a pointer operand from an integer one.

## Change

`crates/qcore-c-gateway/src/legacy_derived_base_reading.rs` (new):
`member_address_pointer` reads `& P -> m` followed only by `.` steps, `P` a
place, as `P`; `widened_derived_base` answers, for a `Borrowed` result only,
a pointer cast of a place (rule 12y's reading before the card) or a member
address as `P` plus an offset. The offset keeps a borrow a borrow
(`interior_extent`), and the borrow's parent is `P`'s root, so rule 12y's
existing ending rules apply unchanged: a store to the member or to any member
of the object, a call reaching `P` or the member, `P`'s release and `P`'s
rebinding end it, and a later read refuses (`interior-borrow-ended`).

Kept refused (fail-closed): an exact or interior result over a member address
(`&p->first` may equal `p`, C11 6.7.2.1p15, so an interior binding would
accuse a release the program may validly make), a member address whose
pointer is not a place (variable subscript, dereference, call) or with a
subscript after the last arrow, a cast of anything but a place, arithmetic
after a cast. The derived out slot's base (rule 12z) is unchanged.

Rule text: [12y](../../agents/rules/12y.md), amended in place.

Lean: `QCore.DerivedBaseReading` (`proof/QCore/DerivedBaseReading.lean`,
audited by `proof/AuditDerivedBaseReading.lean`):
`the_old_readings_are_unchanged`, `a_member_address_reads_only_for_a_borrow`,
`a_member_address_keeps_its_root`, `a_member_address_borrow_stays_borrowed`,
`a_cast_reads_its_place`, `a_cast_is_read_lexically_only_for_a_borrow`,
`an_unresolved_base_stays_refused`, `a_member_store_ends_the_borrow` (composed
with `QCore.InteriorBorrow`), `base_reading_vectors_hold` and
`every_vector_was_unmodeled`, bound to the Rust `BASE_READING_VECTORS` (15
vectors, the same order) by the unit tests `base_reading_vectors_hold` and
`every_vector_is_one_the_old_reader_left_unmodeled`. Axioms: `propext` only.

Route-G tests: `tests/slot_move_interior_borrow/derived_base_reading.rs` (a
module of `slot_move_interior_borrow.rs`): a member-address borrow of a
formal is Safe; of a tracked object, Safe before its release and refused
after it; a store to the member, a store to another member, a call on the
object, a call on the member and a rebinding each end it; a variable
subscript after the member or before the arrow and a dereference before the
arrow keep the refusal. `tests/derived_result.rs`: exact and interior results
over a cast (read by rule 12h) and an interior result over a member address
(still refused). C-IDENTITY's
`prop_get_over_a_member_address_is_refused_not_safe` becomes
`prop_get_over_a_member_address_is_borrowed_from_the_object` (Safe; a
variable subscript before the arrow stays non-Safe). With the card's reader
disabled the two admitting route-G tests and the rewritten C-IDENTITY test
fail, and the cast tests hold.

## Measurement

Opt-in `current --monkey-linked` and the fluent-bit-system route over Fluent
Bit `046accf6` (`private/fb-046accf6`), each side from its own `git archive`
tree and release binary (`scripts/run.sh`, `scripts/compare.sh`); digests in
`measure/digests.txt`, moved rows in `measure/`.

| Route | base `e1b96cd04` | merged base `7d58213a0` | tip `d39fda58c` |
|---|---|---|---|
| opt-in current (S / P / U / Unsafe) | 1217 / 2 / 3578 / 7 | 1221 / 2 / 3574 / 7 | 1221 / 2 / 3574 / 7 |
| fluent-bit-system | 120 / 0 / 324 / 4 | 126 / 0 / 318 / 4 | 128 / 0 / 316 / 4 |

Merged base → tip (this card): opt-in, no row changed status or leaves;
system, exactly the predicted moves:

* `src/flb_output.c::flb_output_get_property` (static unit) Unknown → Safe
* `src/flb_output.c::flb_output_get_property` (shared unit) Unknown → Safe

Justification: the body is `return flb_config_prop_get(key, &ins->properties);`
under the declaration `resource_return_borrowed_from(list, nullable)`
(`fluent_bit/scalar_helpers.qv`, C-IDENTITY). Its only leaf on the merged
base was this card's refusal. The result is borrowed from the object the
formal `ins` designates, through its `properties` member; nothing in the
body releases, rebinds or writes `ins` before the return, so no borrow ends,
the result owns nothing and no obligation is open at the exit. The row rests
on the `flb_config_prop_get` declaration (its tip dependency) and rule 12y's
frame premise P-BORROW-FRAME, both already in force. The tip system census
has no `unmodeled base expression` leaf left; the opt-in one keeps its six
call bases.

Base → tip also carries the merged cards' measured moves (theirs, not this
card's): opt-in `rd_kafka_timers_interrupt`, `mk_user_undo_uidgid`,
`mk_utils_gmt2utime`, `tls_pread` Unknown → Safe (W44); system
`prop_key_check`, `random_uniform`, `backoff_full_jitter`, each in both units,
Unknown → Safe (W44). No Safe lost, no Unsafe added on either route.

Pinned routes (`quirin-audit measure --declared`) cannot run on this host
(no prepared pinned inputs); nothing is recorded for them.

## Increment paragraph

**DERIVED-BASE-CAST-READING** (user decision 2026-12-01; gateway rule 12y
amended, no new rule; Lean `QCore.DerivedBaseReading`;
[report](../../reports/derived-base-cast-reading/README.md)). A borrowed
derived result's base may be a member address `& P -> m` (then only `.`
steps, `P` a place), read as `P` plus an offset: the borrow's parent is
`P`'s root and rule 12y's ending rules apply unchanged. Exact and interior
results over a member address stay refused, and a cast base for them is left
to rule 12h's typed fallback. Measured (Fluent Bit 046accf6, merged base
`7d58213a0` → `d39fda58c`): fluent-bit-system `flb_output_get_property` in
both units Unknown → Safe (126 → 128 Safe); opt-in current unchanged.

## Files likely to conflict

* `crates/qcore-c-gateway/src/legacy_classify.rs`: the derived-base match
  (the `DerivedBase::Unmodeled` arm now calls
  `derived_base_reading::widened_derived_base`).
* `crates/qcore-c-gateway/src/legacy_c.rs`: one `mod derived_base_reading`
  line after `mod token_shapes`.
* `crates/qcore-c-gateway/tests/slot_move_interior_borrow.rs`: one module
  line; `tests/cfl_mpack_external_declarations/c_identity_unbalanced_body.rs`
  (one test rewritten); `tests/derived_result.rs` (one test added).
* `docs/agents/rules/12y.md` and the generated `docs/agents/gateway.md`,
  `docs/agents/README.md`, `proof/QCore.lean`.

## Follow-ups

None new. The six opt-in call bases (`get_context_arena(...)`,
`ossl_check_const_*_sk_type(...)`) are calls, outside this card's shapes; no
row is blocked by them alone.
