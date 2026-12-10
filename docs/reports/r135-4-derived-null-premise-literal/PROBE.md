# R135-4 base probe (`6ac9abc02`)

Card R135-4 (`card/r135-4-derived-null-premise-literal`, gateway rule 120). Base: `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`.

## 1. Scoped two-file probe of `src/flb_input_chunk.c` and `src/flb_storage.c` at Fluent Bit `1a9b0d532`

Built `target/release/quirin-audit` on `6ac9abc02` via `gate_slot.py build` (exit 0, receipt `private/gate-slot/20261210T050824Z-369980-build.json`), then ran `quirin-audit current` via `gate_slot.py audit` over `private/probe-base/selection.json` (`src/flb_input_chunk.c`, `src/flb_storage.c`) with `contract/profiles/fluent-bit/library-providers.json` and `--function-linker private/probe-base/fragments` (exit 0, receipt `private/gate-slot/20261210T051027Z-376884-audit.json`, report `private/probe-base/diag.json`):

- Overall (2 units, 86 functions): `Safe=24 Pending=0 Unknown=62 Unsafe=0`
  - `fluent-bit-system/src/flb_input_chunk.c`: `Safe=21 Pending=0 Unknown=44 Unsafe=0`
  - `fluent-bit-system/src/flb_storage.c`: `Safe=3 Pending=0 Unknown=18 Unsafe=0`

### Target function verdicts on base `6ac9abc02`

1. `fluent-bit-system/src/flb_input_chunk.c::flb_input_chunk_get_event_type` (`src/flb_input_chunk.c:3855-3891`):
   - Verdict: `Unknown`
   - Diagnostics (5): `UnknownAlias { variable: "buf" }` at preprocessed lines `20872`, `20875`, `20878`, `20881`, `20884` (the five `buf[2] == ...` reads after `cio_meta_read(ic->chunk, &buf, &len)`).
   - Mechanism confirmed: `cio_meta_read` writes a target-free `Derivation::Derived { extent: DerivedExtent::Borrowed, nullable: true, .. }` binding (`unknown = true`, `may_be_null = true`, `targets = {}`) into `buf`. At `buf[2]`, `legacy_null_premise::premised` (`crates/qcore-c-gateway/src/legacy_null_premise.rs:44-58`) refuses solely because it checks `pointer.derivation.is_identity()`.
2. `fluent-bit-system/src/flb_storage.c::sanitize_name_component` (`src/flb_storage.c:782-798`):
   - Verdict: `Unknown`
   - Diagnostics (1): `UnknownAlias { variable: "__qcore_literal__" }` at preprocessed line `19272` (`if (!in) { in = "no-tag"; }`).
   - Mechanism confirmed: `in` is a single-level object-pointer formal parameter (`const char *in`), not an automatic local. In `custody_free_copy.rs`, `CustodyFreeCopies::admits` requires `self.locals.contains(destination)` for `Reading::Literal`, so formal destinations are excluded and `legacy_transfer.rs:4830-4841` falls through to the generic `Alias` arm reporting `UnknownAlias { variable: "__qcore_literal__" }`. In `refine_pointer_null` (`legacy_transfer.rs:7347-7351`), `if (!in)` leaves an unbound formal absent from `state.pointers`.

## 2. Existing pinned tests to watch

- `crates/qcore-c-gateway/tests/ag2_unresolved_alias.rs::a_literal_into_a_formal_is_not_read` currently asserts that `x_size w(const char *s) { s = "a"; return x_len(s); }` is `Unknown` (`unknown_alias:__qcore_literal__`) because rule 62 required an automatic local destination. Under rule 120, a read-only unbound pointer formal receiving a string literal moves `Unknown → Safe`, while non-read-only formal destinations (returned, freed, address-taken, written, stored) and enum-constant formal destinations stay refused.
- `crates/qcore-c-gateway/src/null_premise.rs::tests::premised_vectors_hold_and_are_the_lean_vectors` pins `null_premise::premised_shape` to `QCore.NullDeref.premisedVectors`, so rule 120's extended predicate will live alongside it rather than mutating rule 14n's vector table.
