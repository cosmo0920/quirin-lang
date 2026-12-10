# R135-5 Base Probe (`6ac9abc02`)

Card R135-5 (`card/r135-5-borrowed-actual-decay-cast`, gateway rule 121).
Base: `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`.

## 1. Scoped live probe at Fluent Bit `1a9b0d532`

Built release `quirin-audit` via `gate_slot.py build` (exit 0, receipt
`private/gate-slot/20261210T050851Z-371969-build.json`) and ran a 4-file
scoped audit (`src/flb_input_chunk.c`, `src/flb_engine.c`, `src/flb_output.c`,
`src/flb_input.c`) via `gate_slot.py audit` (exit 0, receipt
`private/gate-slot/20261210T051124Z-377733-audit.json`, report
`private/probe-base/r135-5-diag.json`):

- Total: `units=4 functions=228 [Safe=74 Pending=0 Unknown=154 Unsafe=0]`
  - `src/flb_input_chunk.c`: `Safe=21 Pending=0 Unknown=44 Unsafe=0`
  - `src/flb_engine.c`: `Safe=14 Pending=0 Unknown=21 Unsafe=0`
  - `src/flb_output.c`: `Safe=20 Pending=0 Unknown=30 Unsafe=0`
  - `src/flb_input.c`: `Safe=19 Pending=0 Unknown=59 Unsafe=0`

## 2. Per-function base diagnostics (preprocessed `-E -P` lines)

| Function | File | Base verdict | Preprocessed line(s) & exact diagnostic | Exact statement & root cause |
|---|---|---|---|---|
| `flb_input_chunk_has_overlimit_routes` | `src/flb_input_chunk.c` | `Unknown` | L18897, L18900: `indirect memory access is outside the resource projection` | `FS_CHUNK_SIZE_DEBUG(o_ins)` (`flb_log_print(..., o_ins->name, o_ins->fs_chunks_size)`) and `flb_trace(..., flb_input_chunk_get_name(ic), chunk_size, available_space, o_ins->name)`. `o_ins` is bound by `mk_list_entry` (rule 11d `bound_untracked`, not `never_bound`) and `o_ins->name` is `char[64]` decaying to `char *`. `typed_access_positions.rs:437` sets `address = true` for `decayed_address`, which refuses rule 11d's `roots_deferred` at `:448`. |
| `flb_input_name_exists` | `src/flb_input.c` | `Unknown` | L18551: `unmodeled call, aggregate or indirect access in branch condition` | `if (strcmp(ins->name, name) == 0)` where `ins` is bound by `mk_list_entry` and `ins->name` is `char[64]`. Line 18555 right below (`if (strcmp(ins->alias, name) == 0)`, `char *`) already passes. Same `address = true` refusal in `typed_access_positions.rs:437,448`. |
| `generate_chunk_name` | `src/flb_input_chunk.c` | `Unknown` | L18572: `indirect memory access is outside the resource projection` | `snprintf(out_buf, buf_size - 1, "%i-%lu.%04lu.flb", getpid(), (uint64_t) tm.tm.tv_sec, (uint64_t) tm.tm.tv_nsec);`. Blocked by uncontracted `getpid()` (R135-1) while `(uint64_t) tm.tm.tv_sec` / `(uint64_t) tm.tm.tv_nsec` are scalar-typed casts of scalar member chains on automatic struct `tm`. |
| `flb_engine_failed` | `src/flb_engine.c` | `Unknown` | L20145: `indirect memory access is outside the resource projection` | **Correction to review.md:** L20141 (`ret = write(config->ch_notif[1], &val, sizeof(uint64_t));`) already passes on base `6ac9abc02` (and `flb_engine_started` right above it is already `Safe`). L20145 is `close(config->ch_notif[1]);`, which passes `config->ch_notif[1]` to a **`Released` (descriptor custody)** position. Under fail-closed and R135-5's non-goal ("Never admit: custody positions"), `flb_engine_failed` must remain `Unknown`. |
| `flb_output_task_flush_error` | `src/flb_output.c` | `Unknown` | L18310: `indirect memory access is outside the resource projection` | **Correction to review.md:** L18319 (`n = write(out_ins->ch_events[1], (void *) &val, sizeof(val));`) already passes on base `6ac9abc02`. L18310 is `flb_log_print(..., flb_input_chunk_get_name(task->ic), task->id, flb_input_name(task->i_ins), flb_output_name(out_ins), out_ins->id);`, blocked by unsummarized `flb_output_name`/`flb_input_name` (R135-3) and member-access actuals inside nested calls (`variadic_nested.rs` is SHA-256-pinned by `docs/reports/libc-reading-site-evidence/bindings.json`). |

## 3. Pinned-file boundary check

Checked `docs/reports/libc-reading-site-evidence/bindings.json`:
- `crates/qcore-c-gateway/src/legacy_condition_desugar.rs`
- `crates/qcore-c-gateway/src/variadic_nested.rs`
- `crates/qcore-c-gateway/src/typed_field_access.rs`

All three have pinned whole-file SHA-256 digests and must remain byte-identical.

## 4. Scope of Rule 121

1. **Decayed fixed-size scalar array member on a `bound_untracked` root** (`p->arr` where `arr` is a 1D scalar array admitted by rules 35/66) at `Borrowed` and `resource_variadic_data_tail()` positions (including branch-condition calls), setting `root_untracked_only = true` so the flow requires `bound_untracked(state, root) == Premise::Holds` (`TargetFree`, non-null, non-widened, no rooted places, `!state.unmodeled`).
2. **Explicit `(void *)&scalar_local` and `(const void *)&scalar_local` casts** at `Borrowed` and variadic data-tail positions, admitted only when `scalar_local` is a declared non-descriptor, non-protected scalar local (never a pointer, record, union, or array), and forgetting scalar facts on `scalar_local` (`ForgetScalar`) just as rule 11w's T7 does.
3. **Scalar-typed casts of admitted scalar member chains** (e.g. `(uint64_t) tm.tm.tv_sec`) and **constant-index scalar array element members** (e.g. `p->ch_notif[1]`) at `Borrowed` and variadic data-tail positions: explicitly verified and covered by Rule 121's positive and negative fixtures (including refusal of arrays of pointers, non-constant unmodeled indices, `&pointer_local`, `&struct_with_ptr`, and custody positions).
