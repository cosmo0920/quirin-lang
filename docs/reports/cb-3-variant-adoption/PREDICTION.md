# CB-3 prediction: adoption through `object_from_variant`

Card CB-3 (custody breakage, evaluation row 6; USER DIRECTION 2026-12-14,
"We have some custody breakage paths so we need to fix them."). Base
`31a4bc13c`. Written before the Fluent Bit measurement; the fixture
reproduction below was measured first.

## Reproduction and attribution

- **Site.** `copy_object` (`plugins/processor_fts/fts_logs.c:948-964` at
  Fluent Bit `26af7778b95`; the evaluation's HEAD lines 953 and 963 are the
  same lines there). `v = fts_copy_value(...)` (953, owned nullable, declared in
  `quirin-provider-fluent-bit` `plugins/processor_fts.qv`) is handed to the
  same-unit static helper `object_from_variant` (933-946), which stores it
  with `obj->variant = v` into the object it creates (`cfl_object_create`,
  owned nullable) and returns that object; the caller destroys `v` only on a
  NULL result and returns the object.
- **Route.** The `fluent-bit-plugin` group of the `current` route
  (`contract/profiles/fluent-bit/plugin-selection.json`), unit
  `plugins/processor_fts/fts_logs.c`.
- **Rule that produces the leak leaf.** The W4 derived summary
  (`legacy_summary.rs`, `observations_match_class`). In the helper body
  `obj->variant = v` is an admitted O04-B08 store
  (`aggregate_store::admitted_store`); `v` is a formal the body never binds,
  so `classify_value` returns `StoredValue::Untracked` and the store lowers to
  an identity-free `AggregateStore`. The body validates `Safe`, and W4
  publishes `Borrowed(v)`, `Owned(nullable)` result. At the call in
  `copy_object` the caller therefore keeps `v`'s obligation, and the exit
  `return obj;` (963) reports a leak of the site acquired at 953.
- **Why the transfer is missed.** The store is read as data. Rule 74a says a
  formal stored into a member of the body's own result is not derived and
  every caller sees an uncontracted callee, but that refusal is rule 10v's
  route (`PointerStore`); the B08 `AggregateStore` route admits the same
  store first and never reaches it.
- **Soundness side.** The same summary makes a caller that releases `v`
  after a successful call and then destroys the object `Safe` (a double
  release when the destructor frees the member).
- **Fixture reproduction (base binary of the worktree).** A fixture of the
  same shape (`tests/untracked_member_store.rs`, `adopt_01`) is `Unsafe`
  `[leak, possibly-null resource obj returned under a non-null result mode]`
  at base; the double-release caller (`adopt_02`) is `Safe`.
- **Existing follow-ups.** BODY-SUMMARY-SAME-UNIT-EFFECTS (out stores and
  container releases, not this shape), CMT-MAP-OPTS-CONTRACT-ADOPTION
  (cmetrics map/opts, not this shape), CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT
  (a retention `retained_by(q, result)` reading, which needs a destructor
  premise; the custody adoption is its sibling). None covers the B08 route;
  CUSTODY-BREAKAGE-HELPER-ADOPTION is registered for the positive reading.

## Change

Gateway rule 74aa: a body with an admitted B08 pointer-member store of a
pointer it never binds publishes no derived summary (fail closed, rule 74a
enforced on the B08 route). The positive adoption reading is not made.

## Predicted movement (narrow `current --selection`, units `fts_logs.c`, `labels.c`, `otel_envelope.c`)

- `copy_object`: base provisional `Unsafe` with the leak leaf 963 <- 953 ->
  tip `Unknown`, leaf `call to uncontracted function object_from_variant`.
- `result_object` and `empty_object` (the helper's two other callers): their
  call of `object_from_variant` becomes the uncontracted refusal; each is
  `Unknown` at tip (a leak leaf of the handed variant, if any at base, is
  gone).
- `object_from_variant` itself: unchanged.
- Callers of the three wrappers in `fts_logs.c`: no Safe row expected among
  them; any row that moves is listed with its attribution.
- Controls: `metrics_add_kvlist` (`otel_envelope.c`, leak 223 <- 217) and
  `process_label_modification_kvlist_setting` (`labels.c`, leak 318 <- 305)
  stay provisional `Unsafe` with the same leaf.
- No other row in the three units moves.

The live measure routes (`corpus`, `twelve-home`, `system`, `slice`) hold no
`processor_fts` unit, and a summary of this shape exists only where a body
stores an untracked pointer into a tracked aggregate, so none is predicted to
move; the narrow plugin selection above is measured by base and tip
`current --selection` runs (the `measure` routes do not cover plugins).

```measure-prediction
route corpus
none
route twelve-home
none
route system
none
route slice
none
```
