# R135-5 Prediction (Rule 121: Borrowed-Actual Scalar Array Decay and Void-Cast Scalar Address)

Written after the base probe ([PROBE.md](PROBE.md)), before implementation. Base `6ac9abc02`. A prediction, not a measurement.

## What changes

Card R135-5 (gateway rule 121) adds a pure decision module (`crates/qcore-c-gateway/src/borrowed_actual_decay_cast.rs`) with thin hooks in `typed_access_positions.rs`, `variadic_tail.rs`, and `legacy_variadics.rs` (keeping SHA-256-pinned `legacy_condition_desugar.rs`, `variadic_nested.rs`, and `typed_field_access.rs` byte-identical):

1. **Decayed fixed-size scalar array member on a `bound_untracked` root** (`p->arr` where `arr` is a 1D scalar array admitted by rules 35/66) at `Borrowed` and `resource_variadic_data_tail()` positions (including branch-condition calls), setting `root_untracked_only = true` on every deferred root chain so the flow requires `bound_untracked(state, root) == Premise::Holds` (`TargetFree`, non-null, non-widened, no rooted places, `!state.unmodeled`).
2. **Explicit `(void *)&scalar_local` and `(const void *)&scalar_local` casts** at variadic data-tail / borrowed-tail positions (extending rule 11w's T7) and `Borrowed` positions, admitted only when `scalar_local` is a declared non-descriptor, non-protected scalar local (never a pointer, record, union, or array), forgetting scalar facts on `scalar_local` (`ForgetScalar`) after the call.
3. **Scalar-typed casts of admitted scalar member chains** (e.g. `(uint64_t) tm.tm.tv_sec`) and **constant-index scalar array element members** (e.g. `p->ch_notif[1]`) at `Borrowed` and variadic data-tail positions: explicitly verified by Rule 121's positive and negative fixtures.

## Expected effect on Fluent Bit `1a9b0d532` (standalone card branch on `6ac9abc02`)

- `src/flb_input_chunk.c::flb_input_chunk_has_overlimit_routes`: **`Unknown -> Safe`** (both L18897 `FS_CHUNK_SIZE_DEBUG(o_ins)` and L18900 `flb_trace(..., o_ins->name)` clear once `o_ins->name` admits `bound_untracked` roots with `root_untracked_only = true`).
- `src/flb_input.c::flb_input_name_exists`: **`Unknown -> Safe`** (L18551 `if (strcmp(ins->name, name) == 0)` clears via the same `bound_untracked` decayed scalar array member admission).
- `src/flb_input_chunk.c::generate_chunk_name`: stays **`Unknown`** on standalone `6ac9abc02` because `getpid()` is uncontracted until R135-1 merges; moves **`Unknown -> Safe`** in the reduced fixture that declares `getpid` locally (and expected to move `Unknown -> Safe` on `integrate/r135` with R135-1).
- `src/flb_engine.c::flb_engine_failed`: stays **`Unknown`** by design — L20141 (`write(config->ch_notif[1], &val, sizeof(uint64_t))`) already passes on `6ac9abc02`, while the sole diagnostic at L20145 is `close(config->ch_notif[1])` at a `Released` (descriptor custody) position, which Rule 121 must refuse fail-closed.
- `src/flb_output.c::flb_output_task_flush_error`: stays **`Unknown`** on standalone `6ac9abc02` — L18319 (`write(out_ins->ch_events[1], (void *) &val, sizeof(val))`) already passes on `6ac9abc02`, while the sole diagnostic at L18310 is `flb_log_print(..., flb_input_chunk_get_name(task->ic), ..., flb_input_name(task->i_ins), flb_output_name(out_ins), ...)` (blocked by R135-3 and nested-call member actuals).

## Expected effect on reduced fixtures

- Positive fixtures (all `Safe`):
  1. `mk_list_entry`-bound `o_ins->name` (`char[64]`) at variadic tail (`flb_log_print` with and without sibling nested call) and in branch-condition `Borrowed` call (`if (strcmp(ins->name, name) == 0)`).
  2. `generate_chunk_name` shape with local `getpid` contract and `(uint64_t) tm.tm.tv_sec`, `(uint64_t) tm.tm.tv_nsec` at variadic tail.
  3. Constant-index scalar array element member `p->ch_notif[1]` (never-bound and bound-untracked) at `Borrowed` and variadic tail positions.
  4. `(void *)&scalar_local` and `(const void *)&scalar_local` at `Borrowed` and variadic data-tail positions, verifying scalar facts on `scalar_local` are forgotten.
- Negative fixtures (all stay `Unknown` / refused):
  1. Array of pointers (`char *ptrs[4]`) decaying at `Borrowed` or variadic tail.
  2. `(void *)&tracked_ptr` and `(void *)&struct_with_ptr` at `Borrowed` and variadic data-tail positions.
  3. Non-constant unmodeled index (`p->ch[get_idx()]`) at `Borrowed` position.
  4. Decayed scalar array member or `p->ch_notif[1]` at custody positions (`Released`, `Out`), and decayed scalar array member on a tracked (`q_alloc()`) or unguarded nullable root.

```measure-prediction
route system
move flb_input_chunk_has_overlimit_routes Unknown -> Safe
route tail-pause
move flb_input_name_exists Unknown -> Safe
```
