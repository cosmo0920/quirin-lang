# R135-2 prediction (rule 118: bound-untracked roots for scalar member stores and borrowed member-address actuals)

Written after the base probe ([PROBE.md](PROBE.md)), before implementation, on base `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`. This is a prediction, not a measurement.

## What changes

Card R135-2 (gateway rule 118) extends rule 11d's per-path bound-untracked root premise (`eligible_root` + `!state.widened` + `BindingClass::Absent | BindingClass::TargetFree` + no place rooted at `root` bound + `!state.unmodeled`) to two custody-neutral positions, via a dedicated module (`bound_untracked_store_address.rs` / `legacy_bound_untracked_store_address.rs`) with thin hooks in `legacy_classify.rs`, `legacy_transfer.rs`, `indirect_chain_access.rs`, and `typed_access_positions.rs`:

1. **Scalar member stores (`p->field = scalar`):**
   - `LegacyInstruction::ScalarMemberStore` records `root_bound_untracked` (using `bound_untracked::eligible_root` from the Clang AST when available; `false` otherwise) and admits the store at transfer time when either `scalar_member_store_base_resolves` holds or rule 118's bound-untracked premise holds (`!state.widened && premise == Holds`).
   - `indirect_chain_access::scalar_chains` (via `chain_statement`) populates `root_bound_untracked` using `bound_untracked::eligible_root` for scalar member chains instead of hardcoding `false`.
2. **Single-hop `&p->field` at declared `Borrowed` formals:**
   - `ContractCall::aggregate_addresses` (produced solely by `aggregate_store::member_address_actuals` for single-hop `& BASE -> FIELD` on a non-pointer addressable member at a declared `Borrowed` formal) records which owners are eligible for rule 11d and admits them at transfer time when either `resolved_aggregate_owner` holds, `unlinks_published` holds, or rule 118's bound-untracked premise holds.
   - `typed_access_positions::StatementIndex::argument` admits a single-hop `&p->field` (`UnaryOperator("&")` on an arrow `MemberExpr` with one chain having `links.is_empty()` and `dereferenced_root == true`) at a declared `Borrowed` formal when `roots_deferred(&never_bound)` holds, marking `chain.root_untracked_only = true` so `chain_owner` admits only an untracked root and refuses every tracked root.

Never admitted: pointer-valued member stores (`p->ptr = x`); tracked, nullable, widened, rooted, or unmodeled roots; custody positions (`Released`, `Consumed`, `Owned`, `Out`, `Stored`, `Removed`); multi-hop `&p->a->b`; address-taken roots (`&p`).

## Expected movement on `src/flb_task.c` and `src/flb_input.c` (Fluent Bit `1a9b0d532`)

- **`src/flb_task.c`** (`Safe` 9 → **15**, `Unknown` 21 → **15**, `Pending` 0, `Unsafe` 0):
  - `flb_task_route_defer`: `Unknown` → **`Safe`**
  - `flb_task_route_resume`: `Unknown` → **`Safe`**
  - `flb_task_route_cancel_deferred`: `Unknown` → **`Safe`**
  - `flb_task_route_queue`: `Unknown` → **`Safe`**
  - `flb_task_route_complete`: `Unknown` → **`Safe`**
  - `flb_task_route_unqueue`: `Unknown` → **`Safe`**
- **`src/flb_input.c`** (`Safe` 19 → **20**, `Unknown` 59 → **58**, `Pending` 0, `Unsafe` 0):
  - `flb_input_collector_pause`: `Unknown` → **`Safe`**
- **Unchanged (must not move):**
  - `flb_input_collector_destroy`: stays `Unknown` (`coll` is a tracked formal released by `flb_free`).
  - `flb_input_get_instance`: stays `Unknown` (`ins` is uninitialized before list iteration).
  - All other 99 functions across `src/flb_task.c` and `src/flb_input.c`: unchanged (0 `Safe → non-Safe` regressions).

On the published live routes (each `src/*.c` file audited twice, static + shared): **+12 rows** on `fluent-bit-system` (`flb_task.c` ×6 ×2) and **+2 rows** on `fluent-bit-tail-pause` (`flb_input.c` ×1 ×2), for **+14 live-route rows** total.

```measure-prediction
route system
unknown -12
```
