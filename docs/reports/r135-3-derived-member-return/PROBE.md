# R135-3 base probe (`6ac9abc02`)

Card R135-3 (`card/r135-3-derived-member-return`, gateway rule 119). Base: `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`.

## 1. Live scoped 3-file probe at Fluent Bit `1a9b0d532`

Ran `quirin-audit current` via `gate_slot.py audit` over the 3-file selection `private/probe-base/selection.json` (`src/flb_output.c`, `src/flb_input_chunk.c`, `src/flb_input.c`) under `contract/profiles/fluent-bit/library-providers.json` with `--function-linker` (report: `private/probe-base/diag.json`, receipt: `private/gate-slot/20261210T051148Z-378056-audit.json`, exit 0):

- Total: `functions=193 [Safe=60 Pending=0 Unknown=133 Unsafe=0]`
  - `src/flb_output.c`: `Safe=20 Pending=0 Unknown=30 Unsafe=0`
  - `src/flb_input_chunk.c`: `Safe=21 Pending=0 Unknown=44 Unsafe=0`
  - `src/flb_input.c`: `Safe=19 Pending=0 Unknown=59 Unsafe=0`

## 2. Target functions on base `6ac9abc02`

All five target functions are the sole return-expression `Unknown`s across the three files:

| File | Function | Base verdict | Diagnostics (`Unsupported`: unmodeled return expression) | C return shapes |
|---|---|---|---|---|
| `src/flb_output.c` | `flb_output_name` (`:1856-1863`) | `Unknown` | line 19134 (1) | `return ins->alias;` (`char *`) and `return ins->name;` (`char[64]` array decay); declared `resource_return_borrowed_from(ins, nullable)` |
| `src/flb_input_chunk.c` | `get_input_chunk_source_name` (`:508-521`) | `Unknown` | lines 18415, 18418 (2) | `chunk = (struct cio_chunk *) input_chunk->chunk; ... return chunk->st->name;` (2-hop member of local read from formal) and `return flb_input_name(input_chunk->in);` (derived-result call on formal member) |
| `src/flb_input.c` | `flb_input_name` (`:1173-1180`) | `Unknown` | line 18888 (1) | `return ins->alias;` (`char *`) and `return ins->name;` (`char[64]` array decay); declared `resource_return_borrowed_from(ins, nullable)` |
| `src/flb_input.c` | `flb_input_event_loop_get` (`:813-823`) | `Unknown` | line 18569 (1) | `thi = ins->thi; return thi->evl;` (`local->m` from formal member) and `return ins->config->evl;` (`F->m->n`) |
| `src/flb_input.c` | `flb_input_collector_get_event` (`:3054-3066`) | `Unknown` | line 20233 (1) | `collector = get_collector(coll_id, ins); if (collector == NULL) return NULL; return &collector->event;` (`&local->m` where `local` is `Derived(Borrowed)` from `ins`) |

## 3. Root-cause findings on base `6ac9abc02`

1. **Derived-return CFG (`build_derived_return_cfg`, `admit_derived_returns = true`)** already exists for `W43-RESULT-ALIAS-RETURNED` and rule 36 (`ExactFormalReturn`), and `analyze_defined_function_unscoped` already uses it whenever a function's contract in force has `ResourceReturnMode::Derived { .. }` (such as `flb_output_name` and `flb_input_name`).
2. **Return expressions**: `return_statement` / `return_expression_instruction` has no derived-CFG route for returning `p->m` (pointer or decayed fixed-size scalar array member), `p->a->b` (2-hop pointer member chain), or `&local->m` (address of a member of a `Derived(Borrowed)` local), and `body_calls_derived_result` does not pre-filter bodies that return derived member paths without calling a derived callee.
3. **Derived-base propagation across read-only member accesses**: When `EntryCustody::seed_derived_base` seeds formal `F` with a name-only site `s_F` (`targets = {s_F}`, not in `state.resources`, `may_be_null = true`):
   - Read-only `IndirectScalarAccess` (`frame == None`) currently rejects `F` in `indirect_scalar_base_resolves` / `chain_owner` because `s_F` is not in `state.resources` and `may_be_null` is `true` (whereas unseeded borrowed `F` was unbound and resolved).
   - A borrowed-destination member read `local = F->m` (or `local = (T *) F->m`, e.g. `thi = ins->thi;` or `chunk = (struct cio_chunk *) input_chunk->chunk;`) drops `s_F` and inserts `unknown: true, targets: {}`, losing the link to `F`.
   - A derived-result call passing a member of `F` (`flb_input_name(input_chunk->in)`) calls `derive_pointer` with `state.pointers.get("input_chunk->in") == None`, losing `s_F`.
