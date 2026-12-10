# R134-2 base probe (`7d7f585b2`)

Card R134-2 (`card/r134-2-return-ternary`, gateway rule 114). Base: `7d7f585b2ba26fed6e52f8a8e599d289f6f8dfc9`.

## 1. Live single-unit probe of `src/flb_json.c` at Fluent Bit `1a9b0d532`

Ran `quirin-audit current` (via `gate_slot.py audit`) with a single-file selection containing `src/flb_json.c` under `contract/profiles/fluent-bit/core-library-providers.json` and `--function-linker` (report: `private/probe-base/resource-diagnostics.json`, receipt: `private/gate-slot/20261209T111546Z-2815231-audit.json`, exit 0):

- `unit fluent-bit-core-throttle/src/flb_json.c: verdict=Unknown [Safe=11 Pending=0 Unknown=50 Unsafe=0]` (unchanged from `98c8c6651`).
- The three Group C2 ternary-return functions all report `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }`:
  - `flb_json_doc_get_root` (`src/flb_json.c:1208-1211`, preprocessed line 22434): `return (document != NULL) ? &document->root : NULL;`
  - `flb_json_mut_obj` (`src/flb_json.c:1567-1570`, preprocessed line 22710): `return (document != NULL) ? mut_value_create(document, FLB_JSON_MUT_OBJECT) : NULL;`
  - `flb_json_mut_arr` (`src/flb_json.c:1572-1575`, preprocessed line 22714): `return (document != NULL) ? mut_value_create(document, FLB_JSON_MUT_ARRAY) : NULL;`

## 2. Gateway mechanism probe on base `7d7f585b2`

Probed reduced fixtures through `qcore-c-gateway` (`cg06_value_connectives` and `derived_result_returned` harnesses, with Clang):

| Fixture | Ternary form (`return C ? E1 : E2;`) | Hand-desugared (`if (C) return E1; else return E2;`) | Finding |
|---|---|---|---|
| Contracted `Owned` call + `NULL`: `return (doc != ((void *)0)) ? r_wrap(doc) : ((void *)0);` | `Safe` | `Safe` | Already admitted by rule 10z (`legacy_value_connective.rs::connective_return`) when Clang AST is present. |
| Contracted `Derived` call + `NULL`: `return (s != ((void *)0)) ? d_chr(s, 1) : ((void *)0);` | `Derived(Interior, nullable)` summary | `Derived(Interior, nullable)` summary | Already inferred via rule 10z under `build_derived_return_cfg` when Clang AST is present. |
| Owned local + null refinement: `void *p = q_alloc(); return (p != ((void *)0)) ? p : ((void *)0);` | **`Unsafe` (`Leak`)** | **`Safe`** | **Gap / bug on base**: `supported_neutral_expression` does not reject `?`, so `return_statement` accepts the ternary as `strict = true` with `returned_place = None` (`NoOp`), never escaping `p` and never consulting rule 10z. |
| Exact formal + null refinement: `char *helper(char *s) { return (s != ((void *)0)) ? s : ((void *)0); }` | **Summary `result: None`** | **Summary `Derived(Exact, nullable)`** | **Soundness gap on base**: same `NoOp` bypass in `return_statement` erases the returned alias of `s` instead of publishing `Derived(Exact, nullable)`. |
| Uncontracted call: `return (doc != ((void *)0)) ? uncontracted(doc, 1) : ((void *)0);` | `Unknown` (return expression refusal) | `Unknown` (`call to uncontracted function`) | Rule 10z declines any arm that refuses (`!refuses(statement)`), reverting to the generic return-expression refusal. Matches `flb_json_mut_obj` / `flb_json_mut_arr` while `mut_value_create` is uncontracted (Group B1). |
| Interior address: `return (doc != ((void *)0)) ? &doc->in : ((void *)0);` | `Unknown` (return expression refusal) | `Unknown` (return expression refusal) | `&doc->in` is not an admitted return expression in any return route today; matches `flb_json_doc_get_root` (out of scope for R134-2; card 3 / derived-return territory). |
| Leak on one arm: `void *p = q_alloc(); return c ? p : ((void *)0);` | `Unsafe` (`Leak`) | `Unsafe` (`Leak`) | Both accuse leak. |

## 3. Conclusions for R134-2 (Rule 114)

1. `supported_neutral_expression` / `return_statement` currently lets call-free, access-free `return C ? E1 : E2;` bypass both return-place escape and rule 10z, turning them into `NoOp` — causing both a false `Unsafe (Leak)` on `return (p != NULL) ? p : NULL;` and an unsound `result: None` summary on `return (s != NULL) ? s : NULL;`.
2. Rule 10z (`connective_return`) requires Clang's `typed_positions_index()` and `elaboration_node` match and runs only after `return_statement` refuses.
3. A direct, bounded, fail-closed top-level `return C ? E1 : E2;` -> `if (C) return E1; else return E2;` desugaring (Rule 114) in the parser's `return` arm:
   - Closes the `NoOp` bypass for place/formal/null-refined ternary returns (`return (p != NULL) ? p : NULL;`, `return (s != NULL) ? s : NULL;`), carrying `C`'s exact `if`-branch refinements (`null_condition`, `distinct_condition`, etc.) into each arm;
   - Desugars top-level `return C ? E1 : E2;` for any pure branch-admitted condition `C` and any pair of return-admitted arms `E1`, `E2` (including contracted calls and null constants), without depending on Clang AST matching;
   - Keeps today's refusal (restoring `probe_state()` byte for byte) whenever `C` has side effects or is unmodeled, or either arm is refused (uncontracted call, `&doc->root`, `Reallocated` call, etc.).
4. In `src/flb_json.c` itself at `1a9b0d532`, `flb_json_doc_get_root` (`&document->root`), `flb_json_mut_obj` (`mut_value_create`), and `flb_json_mut_arr` (`mut_value_create`) all have an unmodeled `then` arm today, so their `flb_json.c` verdicts will remain `Unknown` until their upstream arm blockers (`&document->root` derived return and `mut_value_create` Group B1) are resolved; the reduced fixtures prove equivalence with the hand-desugared `if` form.
