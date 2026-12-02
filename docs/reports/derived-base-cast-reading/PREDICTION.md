# DERIVED-BASE-CAST-READING: prediction

Frozen before any tip measurement. Measurement base `e1b96cd04` (r106); the
card branch merges C-IDENTITY-SITES-AFTER-UNBALANCED-BODY `660043859` (r112,
bringing W44-CALLEE-NO-CORPUS-BODY, r110) on top of it, so those cards'
measured moves are part of base → tip and are listed as theirs. The merged
base `7d58213a0` is measured too, to separate this card's moves.

**Disclosure.** The member-address reader
(`crates/qcore-c-gateway/src/legacy_derived_base_reading.rs`), its hook, the
route-G fixtures and `QCore.DerivedBaseReading` were drafted in the worktree
before this file was committed, and run only through the unit and
integration tests and the Lean build. A draft that also read a cast base
lexically for exact and interior results was withdrawn: the same fixtures
hold with it disabled (rule 12h's typed fallback reads them), so the reader
stays `Borrowed`-only. No tip measurement was taken. The system-route census
of the merged base was still running when this was frozen; the prediction
for that route rests on C-IDENTITY's measured census (two system rows, each
blocked by this refusal alone).

## Probe (committed: `probe/`, `scripts/census.py`)

* Opt-in current, merged base: 6 `unmodeled base expression` leaves, every
  base a call (`cfl_arena_calloc(get_context_arena(context), ...)` x3 and
  `initialize_attribute_list(get_context_arena(context), ...)` in
  `cmt_encode_opentelemetry.c::append_sample_to_metric`;
  `OPENSSL_sk_value(ossl_check_const_*_sk_type(sk), i)` in two
  `rdkafka_ssl.c` functions), none blocking its row alone, all rows Unknown.
  No member-address or cast base.
* Fluent-bit-system (C-IDENTITY's report): `flb_output_get_property`, static
  and shared unit, `flb_config_prop_get(key, &ins->properties)`, each blocked
  by this refusal alone.

## Predicted moves (this card)

* Opt-in current: none (no member-address base; the call bases stay
  refused).
* Fluent-bit-system: `src/flb_output.c::flb_output_get_property` Unknown →
  Safe in both units. Its result is borrowed from the formal `ins`'s object
  through `&ins->properties` and returned; nothing in the body mutates `ins`.
  No caller of it is in the system selection, so no further move.
* No Safe lost, no Unsafe added, on either route.
* Base → tip also carries W44's and C-IDENTITY's measured moves (theirs).
* Pinned routes (`measure --declared`): cannot run on this host; not
  predicted.

```measure-prediction
route system
move src/flb_output.c::flb_output_get_property Unknown -> Safe
delta Safe +2
```
