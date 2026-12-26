# Inline Wrapper & Trait-Configured `quant variant` C Test Fixtures (Card QVI9)

Synthetic C test fixtures and `.qv` contract modules exercising `static inline`
wrapper forwarding, `switch (rc)` dispatch, and trait-configured `quant variant`
contracts (§C04.13.2a, §C04.23).

All C fixtures are self-contained, include no hosted headers, and avoid plain
`long`/`unsigned long` and `typedef enum` at contract positions so they parse
identically on Linux (LP64) and Windows (LLP64) per
[`docs/development/windows-types.md`](../../../../docs/development/windows-types.md).

## Contract modules

- [`contracts.qv`](contracts.qv): canonical inline `quant variant { on_return(OP, K) carries FRAGMENT; ... };`
  contracts for `qv_alloc`, `qv_free`, `qv_log`, `qv_take` (`eq 0 -> none`, `ne 0 -> custody(p)`),
  and `qv_alloc_out` (`eq 0 -> out(out_p, nonnull)`, `ne 0 -> none`).
- [`trait_contracts.qv`](trait_contracts.qv): custody-trait form using
  `trait DelayedConsumeOnZero: quant_variant { ... };`,
  `impl DelayedConsumeOnZero for qv_take { subject = p; };`, and
  `quant #via DelayedConsumeOnZero;` inside `qv_take`'s contract block,
  elaborating to the same `eq 0 -> none` / `ne 0 -> custody(p)` partition.

## Fixture matrix

| Fixture | Expected verdict | Invariant exercised |
| --- | --- | --- |
| [`positive_inline_forward_logging.c`](positive_inline_forward_logging.c) | `Safe` | `static inline` wrapper `wrap_take` calls `qv_take`, runs neutral borrowed `qv_log("wrap")`, and forwards `rc` intact to `subject_inline_forward_logging`, which opens the sealed variant at `if (rc != 0)` and releases `p`. |
| [`positive_inline_forward_out_slot.c`](positive_inline_forward_out_slot.c) | `Safe` | `static inline` wrapper `wrap_alloc_out` calls `qv_alloc_out`, runs neutral `qv_log("alloc")`, and forwards `rc` intact to `subject_inline_forward_out_slot`, which exhaustively opens `out(out_p, nonnull)` via `switch (rc)` (`case 0` / `default`) and frees `buf`. |
| [`negative_inline_alias_touch.c`](negative_inline_alias_touch.c) | `Unknown` (refused) | `static inline` wrapper `wrap_take_touch` touches/releases sealed subject `p` (`qv_free(p)`) before returning `rc`, violating sealed-subject non-interference. |
| [`negative_inline_rc_mutation.c`](negative_inline_rc_mutation.c) | `Unknown` (refused) | `static inline` wrapper `wrap_take_mutate_rc` overwrites `rc` (`rc = 0`) before returning `rc`, invalidating the return-code witness. |
| [`negative_inline_opaque_call.c`](negative_inline_opaque_call.c) | `Unknown` (refused) | `static inline` wrapper `wrap_take_opaque` calls uncontracted `unknown_hook()` before returning `rc`; fails closed because non-interference with the sealed subject is unproven. |
