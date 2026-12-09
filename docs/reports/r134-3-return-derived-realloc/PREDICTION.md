# R134-3 prediction (rule 115: reallocated-result return-call wrappers)

Written after the probe (`PROBE.md`) and before the implementation commit, on
base `7d7f585b2ba26fed6e52f8a8e599d289f6f8dfc9`. This is a prediction, not a
measurement.

## What changes

Rule 115 adds a bounded W4 summary-inference and defining-row route for
`return f(args);` wrappers whose callee `f` carries
`ResourceReturnMode::Reallocated { parameter, nullable: true }`:

- Ordinary CFGs (`admit_reallocated_returns = false`) keep refusing
  `Reallocated` return calls through `escapes_only_fresh_custody`.
- Only a dedicated reallocated-return CFG (`admit_reallocated_returns = true`)
  desugars `return f(args);` for a `Reallocated { parameter, nullable: true }`
  callee, and only when the replaced argument at `parameter` is a bare formal
  of the wrapper (no cast, no expression, no local variable).
- The W4 wrapper route publishes a `ResourceReturnMode::Reallocated { parameter: P, nullable: true }`
  summary (with `P` `Owned { nullable: false }` and all other formals `Borrowed`)
  only when no other custody event precedes the return, `P` is never reassigned
  or stored, every exit matches `Reallocated`, and the candidate re-validates
  under `observations_match_contract` and `validates_under_reported_premises`.
- `analyze_defined_function_unscoped` and `legacy_declared_entry_check` use the
  reallocated-return CFG only when the function's contract in force has
  `ResourceReturnMode::Reallocated { .. }` (falling back to the ordinary CFG on
  any validation failure).

`Derived` return-call wrappers are already implemented by `W43-RESULT-ALIAS-RETURNED`.

## Expected movement in `src/flb_json.c` (Fluent Bit `1a9b0d532`)

- **`flb_json_yyjson_realloc` (`flb_json.c:117-124`)**: `Unknown` → **`Safe`**,
  publishing validated W4 summary `([Borrowed, Owned(false), Borrowed, Borrowed] -> Reallocated(1, nullable: true))`.
- **`mutable_value_to_yyjson` (`flb_json.c:515-542`)**: stays **`Unknown`**
  (blocked by anonymous-union member actuals `value->data.{string,boolean,sint,uint,real}`,
  out of scope for R134-3).
- **`msgpack_to_yyjson_mut` (`flb_json.c:442-507`)**: stays **`Unknown`**
  (blocked by anonymous-union member actuals `object->via.*`, self-recursion,
  and nested `yyjson_mut_strncpy`, out of scope for R134-3).
- All other 58 functions in `src/flb_json.c`: **unchanged** (`Safe` 11 → 12,
  `Unknown` 50 → 49, `Pending` 0, `Unsafe` 0).

```measure-prediction
route system
none
```

No pinned verdict elsewhere may move to `Unsafe`, and no `Unknown` may move to
`Safe` except a pure `Reallocated` return-call wrapper that validates a
re-targeted `Reallocated` summary under rule 115.
