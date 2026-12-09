# R134-3 probe notes (`flb_json.c` on base `7d7f585b2`)

- **Base:** `7d7f585b2ba26fed6e52f8a8e599d289f6f8dfc9`
- **Target checkout:** Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e` (`src/flb_json.c`, `FLB_HAVE_YYJSON` enabled)
- **Probe command:** `quirin-audit current --function-linker` on a single-file selection (`src/flb_json.c`) with the `fluent-bit-core-throttle` provider set and pinned `contracts.lock` files (`private/probe/base-report-pinned.json`, exit 0, 1m 7s).

## Unit verdict on base `7d7f585b2`

`flb-json-probe/src/flb_json.c`: `verdict=Unknown [Safe=11 Pending=0 Unknown=50 Unsafe=0]`.

This matches the baseline counts recorded in `findings.md` (at `98c8c6651`).

## Target C1 functions

1. **`flb_json_yyjson_realloc` (`flb_json.c:117-124`)** — `Unknown`, 1 diagnostic:
   - `line 21532`: `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }`
   - Body: `(void) ctx; (void) old_size; return flb_realloc(ptr, size);`
   - Cause: `flb_realloc` carries `ResourceReturnMode::Reallocated { parameter: 0, nullable: true }`. `legacy_return_call::escapes_only_fresh_custody` deliberately refuses `Reallocated` on ordinary CFGs, and unlike `Derived` (`build_derived_return_cfg` / `admit_derived_returns`), there is no reallocated-return CFG route or dedicated reallocated return-call wrapper summary route. Existing `legacy_summary.rs` already implements `reallocated_contract`, `reallocation_exit`, and `result_matches` for `ResourceReturnMode::Reallocated { parameter, nullable: true }` (exercised by `void *r = flb_realloc(p, n); return r;`), but `return flb_realloc(p, n);` never reaches W4.

2. **`mutable_value_to_yyjson` (`flb_json.c:515-542`)** — `Unknown`, 8 diagnostics:
   - `lines 21867, 21869, 21881` (`yyjson_mut_obj`, `yyjson_mut_arr`, `yyjson_mut_null`): `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }`
   - `lines 21871, 21873, 21875, 21877, 21879` (`yyjson_mut_strcpy/bool/sint/uint/real(document, value->data.*)`): `Unsupported { description: "indirect memory access is outside the resource projection" }`
   - Cause: **`Derived` return-call wrappers are already implemented and propagated to the defining row** by card `W43-RESULT-ALIAS-RETURNED` (`legacy_derived_summary.rs`, `build_derived_return_cfg`, `legacy_c.rs:3912-3920`, `QCore.DerivedResultInference`). `infer_derived_result_summary` *does* admit `return yyjson_mut_obj/arr/null(document);`, but fails `DerivedRefusal::BodyNotModeled` because `value->data.{string,boolean,sint,uint,real}` reads members of an anonymous `union` inside `struct flb_json_mut_val`, which `W44-INDIRECT-CALL-ARGUMENT-ACCESS` refuses as `"indirect memory access is outside the resource projection"`. When W4 publishes no summary, `analyze_defined_function_unscoped` falls back to the ordinary CFG (`admit_derived_returns = false`), which then also reports the return-expression refusal on `yyjson_mut_obj/arr/null`.

3. **`msgpack_to_yyjson_mut` (`flb_json.c:442-507`)** — `Unknown`, 13 diagnostics:
   - Same anonymous-union member actuals (`object->via.*`) on `lines 21811..21820`, plus self-recursion (`:473, 488`), nested `yyjson_mut_strncpy` inside `yyjson_mut_obj_add` (`:494-498`), and `UnknownAlias` on `result`/`key` — all explicitly out of scope for R134-3.

## Gap closed by R134-3 (rule 115)

- `Derived` direct-call return wrappers are already closed on `7d7f585b2` (with `W43-RESULT-ALIAS-RETURNED` + `QCore.DerivedResultInference`); `mutable_value_to_yyjson` is blocked by union-member call-argument access (a separate follow-up), not by `Derived` return admission.
- `Reallocated` direct-call return wrappers (`return f(args);` where `f` has `ResourceReturnMode::Reallocated { parameter, nullable: true }`) are genuinely missing and are the mechanism rule 115 closes.
