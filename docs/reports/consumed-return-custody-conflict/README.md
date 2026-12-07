# Consumed-return custody conflict (`cmt_otlp_metadata.c::legacy_child`)

## Problem

On the Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e` audit (`quirin-audit-all-3.log`),
`cmetrics/lib/cmetrics/src/cmt_otlp_metadata.c::legacy_child` reported provisional `Unsafe`:

- line 7523 (source line 534): `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }` (`return value->data.as_kvlist;`)
- line 7536 (source line 547): `CustodyConflict { acquisition_line: 7528 }` (`return child;`)

In `legacy_child` (`lib/cmetrics/src/cmt_otlp_metadata.c:527-548`):

1. `child = cfl_kvlist_create();` (line 539 / pp 7528) acquires a fresh `LIVE` site.
2. `cfl_kvlist_insert_kvlist(parent, (char *) key, child) == 0` (`cfl/sds_lifetime.qv:423-431`) applies `resource_on_return(eq, 0, resource_consumed(value, nullable))`, transitioning `child` to `ESCAPED`.
3. `return child;` (line 547 / pp 7536) lowers to `LegacyInstruction::EscapeIfOwned`, which unconditionally called `apply_resource_action(..., escape = true)`. Because `status == ESCAPED != LIVE`, `resource_action` emitted `CustodyConflict` (`Unsafe`).

Semantically, `legacy_child` is an insert-and-return-borrowed-handle helper: line 534 returns `value->data.as_kvlist` borrowed from `parent`, line 547 returns the newly inserted `child` (now owned by `parent`), and all five callers in `cmt_otlp_metadata.c` treat the result as borrowed from `parent`. Without a declared return-ownership contract on `legacy_child`, returning a callee-consumed (`ESCAPED`) pointer is not a validated custody violation.

## Change

- **Gateway (`crates/qcore-c-gateway/src/legacy_transfer.rs`)**: Added `refuse_return_of_consumed`, invoked only in `LegacyInstruction::EscapeIfOwned` (return statements, never `resource_consumed` call arguments). When the returned binding is a single resolved, identity-derived site with `status == ESCAPED` that is neither `published` nor `forget_marked` (by `ElementsReleased`), it refuses fail-closed with `LegacyDiagnosticKind::Unsupported` (`"return of \`<source>\`, which a callee already consumed; non-owning return is unmodeled"`), marks unresolved effect, and sets `state.unmodeled = true`.
- **Preserved `Unsafe` / `Safe` boundaries**:
  - `resource_consumed` call-argument double-consumption (`q_transfer(p); q_transfer(p);`) stays `Unsafe` (`CustodyConflict`).
  - Returning a `RELEASED` pointer (`q_free(p); return p;`) stays `Unsafe` (`CustodyConflict`).
  - Returning a forget-marked / drained pointer (`forget_marked_use.rs::RETURNED`) stays `Unsafe` (`CustodyConflict`).
  - Published-container escapes keep their existing `refuse_escape_of_published` refusal.
  - Returning a `LIVE` pointer stays `Safe`.
- **Lean parity**: `proof/QCore/ConsumedReturnRefusal.lean` and `proof/AuditConsumedReturnRefusal.lean` (registered in `proof/QCore.lean` and `proof/AuditAll.lean` via `scripts/gen_lean_roots.py`) prove `consumed_return_refuses_not_accuses`, `escaped_never_transfers_safe`, `forget_marked_return_accuses`, `released_return_accuses`, `consumed_arg_double_consume_accuses`, `published_keeps_publication_refusal`, and `live_transfers_safe`.
- **Tests**: `crates/qcore-c-gateway/tests/unit/legacy_summary.rs` (`returning_a_consumed_resource_refuses_unknown_instead_of_custody_conflict` and `returning_a_released_resource_still_accuses_custody_conflict`).

## Evidence boundary

`legacy_child` moves from provisional `Unsafe` to `Unknown` (fail-closed refusal); it is not certified `Safe` because non-owning return of a callee-consumed pointer remains unmodeled.
