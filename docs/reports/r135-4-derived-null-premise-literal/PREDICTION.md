# R135-4 prediction (rule 120: target-free `Derived(Borrowed)` null-deref premise and read-only literal fallback)

Written after the base probe ([PROBE.md](PROBE.md)) and before implementation, on base `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`. This is a prediction, not a measurement.

## What changes

Card R135-4 (gateway rule 120) adds two narrow, fail-closed admissions via a new pure decision module `crates/qcore-c-gateway/src/derived_null_premise_literal.rs` with thin hooks in `legacy_null_premise.rs`, `custody_free_copy.rs`, and `legacy_transfer.rs`:

1. **Target-free `Derived(Borrowed)` null-deref premise (rule 120a):** Extends rule 14n's `legacy_null_premise::premised` from `Derivation::Identity` alone to `Derivation::Identity | Derivation::Derived { extent: DerivedExtent::Borrowed, .. }`, keeping every other condition unchanged (`targets.is_empty() && unknown && may_be_null && !state.widened && !null_join_route::refuses_premise(state, base)`). Every relied-on dereference still records `null-deref:<fn>:<line>:<var>`, `state.pointers` is untouched (the binding stays `may_be_null = true` and `Derived(Borrowed)` for every custody rule), and tracked, `Mixed`, `Exact`, `Interior`, widened, known, and rule-83 null-joined bindings remain refused.
2. **Read-only string-literal formal fallback (rule 120b):** Extends rule 62's `Alias` admission for `source == "__qcore_literal__"` to an unbound single-level object-pointer formal parameter whose every reference in the function is read-only (`NullTest`, `Dereference`, `CallArgument`, or `Rebind` from a `StringLiteral`), never returned, address-taken, written (`++`/`--`/compound), copied into another variable, or stored, and only when `!state.pointers.contains_key(destination)` on the incoming state. Any bound/tracked destination (including a live tracked pointer overwritten by a literal, or a W4-bound formal) stays on the existing path and still accuses `Leak` or refuses.

## Expected movement on Fluent Bit `1a9b0d532`

In our scoped two-file probe (`src/flb_input_chunk.c` and `src/flb_storage.c`):

- **`src/flb_input_chunk.c::flb_input_chunk_get_event_type`** (`src/flb_input_chunk.c:3855-3891`): **`Unknown` → `Safe`** (resting on recorded `null-deref:flb_input_chunk_get_event_type:<line>:buf` premises for the `buf[2]` reads). On the published routes this moves 2 rows in `fluent-bit-system` + 1 row in `eight-home` + 1 row in `twelve-home`.
- **`src/flb_storage.c::sanitize_name_component`** (`src/flb_storage.c:782-798`): **`Unknown` → `Safe`** (the `in = "no-tag";` fallback leaves unbound read-only formal `in` unbound with no `UnknownAlias { variable: "__qcore_literal__" }` diagnostic). On the published routes this moves 2 rows in `fluent-bit-system`.
- Expected two-file probe totals: `Safe` 24 → 26 (`flb_input_chunk.c` 21 → 22, `flb_storage.c` 3 → 4), `Unknown` 62 → 60 (`flb_input_chunk.c` 44 → 43, `flb_storage.c` 18 → 17), `Pending` 0, `Unsafe` 0 (plus any other sole-blocked `Derived(Borrowed)` dereference or read-only formal literal fallback in those two files if present, which must move only `Unknown → Safe` for rule 120's named reason).

```measure-prediction
route fluent-bit-system
unknown-delta -4
```

No pinned verdict elsewhere may move to `Unsafe`, and no `Unknown` may move to `Safe` except under rule 120's two named conditions.
