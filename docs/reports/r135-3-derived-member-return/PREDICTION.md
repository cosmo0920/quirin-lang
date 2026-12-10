# R135-3 prediction (rule 119: derived pointer-member, array-member decay, and `&local->field` returns)

Written after the base probe (`PROBE.md`) and before the implementation commit, on base `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`. This is a prediction, not a measurement.

## What changes

Rule 119 adds a bounded derived-return route (`crates/qcore-c-gateway/src/derived_member_return.rs`) wired into the existing derived-return CFG (`build_derived_return_cfg`, `admit_derived_returns = true`) and W4 derived-result summary inference (`legacy_derived_summary.rs`, `legacy_summary.rs`):

- Ordinary CFGs (`admit_derived_returns = false`) are unchanged.
- On the derived-return CFG (`admit_derived_returns = true`), `return_statement` admits three source- and Clang-AST-confirmed return shapes through a new `LegacyInstruction::DerivedMemberReturn` variant:
  1. `return base->field;` where `field` is a non-union pointer member or fixed-size scalar array member decaying to `T *`;
  2. `return base->field1->field2;` (2-hop non-union pointer member chain);
  3. `return &base->field;` where `base` is a non-null `Derived(Borrowed)` local (or non-null derived-base formal).
- During derived-result analysis (`!context.derived_bases.is_empty()`), clean name-only derived bases (never in `state.resources`, no invalidation/unresolved effect/field links) are:
  - read transparently in read-only `IndirectScalarAccess` (`frame.is_none()`);
  - propagated into `borrowed_destination` member reads (`thi = ins->thi;`, `chunk = (struct cio_chunk *) input_chunk->chunk;`) and `mk_list_entry` list-head reads (`coll = mk_list_entry(head, ...)` over `&in->collectors`) as `Derived(Borrowed, nullable: true)`;
  - resolved as the owner of a member actual passed to a `Derived(Borrowed)` callee (`flb_input_name(input_chunk->in)`).
- Every non-NULL exit must trace to the same single formal parameter `F` (multi-formal returns, tracked local allocations, `&stack_local.x`, union members, and unguarded `&local->field` stay refused).
- Validated summaries publish `ResourceReturnMode::Derived { parameter: F, extent: DerivedExtent::Borrowed, nullable: true, const_dropped: false }` (never `Owned`), so callers attempting to free the result are refused.

## Expected movement in `src/flb_output.c`, `src/flb_input_chunk.c`, and `src/flb_input.c` (Fluent Bit `1a9b0d532`)

All five target functions are predicted to move **`Unknown` → `Safe`**:

- `src/flb_output.c`: `flb_output_name` (`Unknown` → **`Safe`**; validates declared `resource_return_borrowed_from(ins, nullable)`).
- `src/flb_input_chunk.c`: `get_input_chunk_source_name` (`Unknown` → **`Safe`**; publishes `Derived(Borrowed, nullable)` from formal 0).
- `src/flb_input.c`:
  - `flb_input_name` (`Unknown` → **`Safe`**; validates declared `resource_return_borrowed_from(ins, nullable)`).
  - `flb_input_event_loop_get` (`Unknown` → **`Safe`**; publishes `Derived(Borrowed, nullable)` from formal 0).
  - `flb_input_collector_get_event` (`Unknown` → **`Safe`**; publishes `Derived(Borrowed, nullable)` from formal 1 via `get_collector`'s refined `Derived(Borrowed, nullable)` summary).

Scoped 3-file totals predicted: `Safe` 60 → 65 (`+5`), `Unknown` 133 → 128 (`-5`), `Pending` 0, `Unsafe` 0.

```measure-prediction
route fluent-bit-system
unknown -4
route fluent-bit-tail-pause
unknown -6
```

No pinned verdict elsewhere may move to `Unsafe`, and no `Unknown` may move to `Safe` except through a validated `Derived` member/array-decay/`&local->field` return summary under rule 119.
