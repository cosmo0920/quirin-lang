# Delayed `quant variant` C Test Fixtures (Card QV10)

Synthetic C test fixtures and sample `.qv` contracts exercising delayed
return-code testing for `quant variant { ... };` declarations.

All C fixtures are self-contained, include no hosted headers, and avoid plain
`long`/`unsigned long` and `typedef enum` at contract positions so they parse
identically on Linux (LP64) and Windows (LLP64) per
[`docs/development/windows-types.md`](../../../../docs/development/windows-types.md).

## Contract module

- [`contracts.qv`](contracts.qv): defines `qv_alloc`, `qv_free`, `qv_log`, and
  three `quant variant { ... };` callees:
  - `qv_take(ctx, p)`: `eq 0 -> none`, `ne 0 -> custody(p)`
  - `qv_alloc_out(ctx, out_p)`: `eq 0 -> out(out_p, nonnull)`, `ne 0 -> none`
  - `qv_read_val(ctx, out_v)`: `eq 0 -> written(out_v)`, `ne 0 -> none`

## Fixture matrix

| Fixture | Expected verdict | Invariant exercised |
| --- | --- | --- |
| [`positive_delayed_logging.c`](positive_delayed_logging.c) | `Safe` | Neutral borrowed call (`qv_log`) between `qv_take` and `if (rc != 0)` preserves the sealed variant; `ne 0` releases `p`. |
| [`positive_delayed_disjoint_cleanup.c`](positive_delayed_disjoint_cleanup.c) | `Safe` | Releasing a provably disjoint allocation (`qv_free(other)`) while `(rc, p)` is sealed does not interfere with `p`. |
| [`positive_delayed_out_slot.c`](positive_delayed_out_slot.c) | `Safe` | Delayed `if (rc == 0)` test after neutral `qv_log` opens conditional `out(out_p, nonnull)` and frees `buf`. |
| [`positive_delayed_switch.c`](positive_delayed_switch.c) | `Safe` | Delayed `switch (rc)` (`case 0` / `default`) exhaustively opens the sealed variant after neutral `qv_log`. |
| [`negative_alias_touch_while_sealed.c`](negative_alias_touch_while_sealed.c) | `Unknown` (refused) | Touching/releasing subject `p` (`qv_free(p)`) before opening the sealed variant violates sealed-subject non-interference. |
| [`negative_rc_overwrite_while_sealed.c`](negative_rc_overwrite_while_sealed.c) | `Unknown` (refused) | Overwriting the return-code witness (`rc = 0`) before branching invalidates the witness for the sealed variant. |
| [`negative_early_return_while_sealed.c`](negative_early_return_while_sealed.c) | `Unknown` (refused) | Exiting on `if (flag) { return -1; }` leaves the sealed variant unopened along that control-flow path. |
| [`negative_opaque_call_while_sealed.c`](negative_opaque_call_while_sealed.c) | `Unknown` (refused) | Calling an uncontracted callee (`unknown_side_effect()`) while sealed fails closed because non-interference is unproven. |
