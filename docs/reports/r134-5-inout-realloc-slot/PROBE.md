# R134-5 Probe Notes (base `7d7f585b2`)

## Single-TU probe of `src/flb_json.c`

Command (via `env.sh` + `gate_slot.py audit`):

```
target/release/quirin-audit current \
  --checkout /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source \
  --profile-directory contract/profiles/fluent-bit \
  --compile-database /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-production/compile_commands.json \
  --monkey-database /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/monkey/monkey-build/compile_commands.json \
  --monkey-linked \
  --monkey-source-report private/probe-flb-json/monkey-source.json \
  --report private/probe-flb-json/resource-diagnostics.json \
  --selection private/probe-flb-json/selection.json \
  --library-providers private/probe-flb-json/library-providers.json \
  --function-linker private/probe-flb-json/fragments --verbose
```

Exit: `0` (receipt `private/gate-slot/20261209T111032Z-2807641-audit.json`, report `private/probe-flb-json/resource-diagnostics.json`).
Unit `fluent-bit-core-throttle/src/flb_json.c`: `verdict=Unknown [Safe=10 Pending=0 Unknown=51 Unsafe=0]` (shipped providers; `flb_json_tree_destroy` is the 11th `Safe` when `quirin-provider-yyjson` is loaded).

Target functions on base `7d7f585b2`:

- `json_append_indent` (`src/flb_json.c:161-173`): `Unknown`
  - `Unsupported { description: "indirect memory access is outside the resource projection" }`
  - `UnknownAlias { variable: "buffer" }`
- `json_append_escaped_string` (`src/flb_json.c:175-238`): `Unknown`
  - `Unsupported { description: "indirect memory access is outside the resource projection" }`
  - `UnknownAlias { variable: "buffer" }`
- Recursive `render_*` helpers (`render_msgpack_map`, `render_msgpack_array`, `render_msgpack_object`, `render_mutable_object`, `render_mutable_array`): `Unknown` with the same indirect-access refusal (out of scope for R134-5; recorded as follow-up).

## Failure-path soundness audit (`flb_sds_cat` vs `json_append_*`)

1. `flb_sds_cat` (`src/flb_sds.c:98-141`, declared in `providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv:188-195`):
   - Calls `flb_sds_increase` -> `flb_realloc(head, new_size)`.
   - On `flb_realloc` failure, returns `NULL` **leaving the input `s` live and owned** (`resource_owned(s, nonnull)` + `resource_return_reallocated(s, nullable)`).
   - This is why `flb_sds_cat_safe` (`src/flb_sds.c:204-214`, `sds_lifetime.qv:244-251`) saves the return value in `tmp`, returns `-1` if `!tmp` without overwriting `*buf`, and only assigns `*buf = tmp` on success (`resource_slot_moved(buf, nonnull)`).
2. `json_append_indent` (`src/flb_json.c:166-169`) and `json_append_escaped_string` (`src/flb_json.c:184-235`):
   - Both execute `*buffer = flb_sds_cat(*buffer, ...);` directly without a temporary, followed by `if (*buffer == NULL) { return -1; }`.
   - On the `NULL` failure path of `flb_sds_cat`, the pre-call `*buffer` allocation remains live while `*buffer` is overwritten with `NULL`; no pointer to the original allocation survives in the helper or its caller.
   - Under QCore's fail-closed and verdict-contract invariants, neither function can be marked `Safe`: modeling `*buffer` faithfully against `flb_sds_cat`'s `Reallocated { nullable: true }` contract discharges the success path and reports a provisional `Leak` (`Unsafe`) on the failure path, withholding any W4 summary.
   - By contrast, a safe temp-guarded slot reallocation (`tmp = flb_sds_cat(*buffer, ...); if (!tmp) return -1; *buffer = tmp;`) or a non-nullable `Reallocated` call (`*buffer = xrealloc(*buffer, ...);`) preserves or replaces the slot's single owned object on every return path, validates `Safe`, and publishes a derived `resource_slot_moved(buffer, nonnull)` summary (reusing rule 12x's caller-side transfer).
