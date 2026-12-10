# R134-1 prediction (`flb_json_mut_strncpy`)

Written after the base `7d7f585b2` probe ([probe.md](probe.md)), before the contract change. A prediction, not a measurement.

## Planned change

Add one `extern fn` declaration for `flb_json_mut_strncpy` to `providers/quirin-provider-fluent-bit/contracts/fluent_bit/json_mut.qv`, pinned at Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e` (and verified/pinned at live revisions `66910c10`, `046accf6`, and `6d12f29c` if needed):

- `document`: `resource_borrowed(document)`
- `value`: `resource_borrowed(value)`
- `length`: `resource_borrowed(length)`
- return: `resource_return_borrowed_from(document, nullable)`

No analyser code, gateway rule, or Lean change.

## Expected movement

### Live routes (`system`, `slice`)

Neither `src/flb_json.c` nor `src/opentelemetry/flb_opentelemetry_otlp_json.c` is in the `system` or `slice` live routes.

```measure-prediction
route system
none
route slice
none
```

### `fluent-bit-core-throttle` (`src/flb_json.c` at `1a9b0d532`)

In the single-unit `src/flb_json.c` audit (`contracts-only`, `providers/contract-load-path.json`):

- `flb_json_mut_arr_add_strncpy`: `Unknown` → `Safe` (its only remaining callee `flb_json_mut_arr_add_val` is already contracted in `json_mut.qv`).
- `flb_json_mut_obj_add_strncpy`: `Unknown` → `Safe` (its only remaining callee `flb_json_mut_obj_add_val` is already contracted in `json_mut.qv`).
- `flb_json_mut_strncpy`: stays `Unknown` (`call to uncontracted function mut_value_create`).
- Unit totals under `contract-load-path.json`: `Safe=10, Unknown=51` → `Safe=12, Unknown=49` (and under `core-library-providers.json` with `quirin-provider-yyjson`: `Safe=11, Unknown=50` → `Safe=13, Unknown=48`).
- No other `flb_json.c` function is expected to move.
