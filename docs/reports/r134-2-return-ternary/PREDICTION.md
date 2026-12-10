# R134-2 prediction (`return c ? a : b;`, rule 114)

Written after the base probe ([PROBE.md](PROBE.md)), before implementation. Base `7d7f585b2`. A prediction, not a measurement.

## What changes

Card R134-2 (gateway rule 114) adds direct, bounded, fail-closed CFG desugaring of top-level `return C ? E1 : E2;` into `if (C) { return E1; } else { return E2; }` when:

1. `C` is a side-effect-free condition admitted by the `if` branch route (carrying `null_condition`, `distinct_condition`, `supported_expression`, `condition_access`, `element_condition`, or `planned_condition` into the branch node exactly as an explicit `if (C)` does);
2. each arm `E1`, `E2` is itself an admitted return expression (via the existing `return` route, with no refusal);
3. there are no side effects outside the arms (no calls, assignments, increments/decrements, commas, or braces in `C`; no GNU omitted-middle `X ?: B`).

Anything outside these premises restores `probe_state()` and falls through unchanged, keeping today's refusal or letting rule 10z (`connective_return`) decide embedded/call-bearing connectives.

## Expected effect on `src/flb_json.c` (`fluent-bit-core-throttle` at `1a9b0d532`)

In `src/flb_json.c`, the three Group C2 functions all have an unmodeled `then` arm on base `7d7f585b2`:

- `flb_json_doc_get_root` (`flb_json.c:1210`): `return (document != NULL) ? &document->root : NULL;` — stays `Unknown` (`unmodeled call, aggregate or indirect access in return expression`), because `&document->root` is not an admitted return expression (out of scope for R134-2).
- `flb_json_mut_obj` (`flb_json.c:1569`) and `flb_json_mut_arr` (`flb_json.c:1574`): `return (document != NULL) ? mut_value_create(document, K) : NULL;` — stay `Unknown` (`unmodeled call, aggregate or indirect access in return expression`), because `mut_value_create` is currently uncontracted (Group B1, outside batch r134) and rule 114 requires both arms to be admitted return expressions.
- All other 58 functions in `src/flb_json.c`: unchanged (`Safe=11 Pending=0 Unknown=50 Unsafe=0`).

## Expected effect on reduced fixtures

- `return (document != NULL) ? contracted_owned(document, K) : NULL;`: `Safe` (with and without Clang AST), matching hand-desugared `if`.
- `return (document != NULL) ? contracted_derived(document, K) : NULL;`: W4 infers `Derived(Interior, nullable)` summary, matching hand-desugared `if`.
- `void *p = q_alloc(); return (p != NULL) ? p : NULL;`: moves from false `Unsafe (Leak)` to `Safe`, matching hand-desugared `if` (closes the `supported_neutral_expression` `NoOp` bypass).
- `char *helper(char *s) { return (s != NULL) ? s : NULL; }`: W4 summary moves from unsound `result: None` to `Derived(Exact, nullable)`, matching hand-desugared `if`.
- Negative controls (uncontracted arm, `&doc->root` arm, side-effecting `C`, unmodeled `C`, `Reallocated` arm): stay `Unknown` (or `Unsafe` for genuine leaks such as `return c ? p : NULL;`).

```measure-prediction
route system
none
```
