# R135-2 base probe (`6ac9abc02`)

Card R135-2 (`card/r135-2-bound-untracked-store-address`, gateway rule 118). Base: `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`.

## 1. Live scoped probe of `src/flb_task.c` and `src/flb_input.c` at Fluent Bit `1a9b0d532`

Built `target/release/quirin-audit` on base `6ac9abc02` (`gate_slot.py build`, exit 0, receipt `private/gate-slot/20261210T050944Z-375185-build.json`) and ran `quirin-audit current` (`gate_slot.py audit`, exit 0, receipt `private/gate-slot/20261210T051224Z-378265-audit.json`, report `private/probe-base/task-input-diag.json`) on a two-file selection (`private/probe-base/selection-task-input.json`) covering `src/flb_task.c` and `src/flb_input.c` under `contract/profiles/fluent-bit/library-providers.json` and `--function-linker`:

- `unit r135-2-probe/src/flb_task.c`: `verdict=Unknown [Safe=9 Pending=0 Unknown=21 Unsafe=0]`
- `unit r135-2-probe/src/flb_input.c`: `verdict=Unknown [Safe=19 Pending=0 Unknown=59 Unsafe=0]`
- Total: `108 functions [Safe=28 Pending=0 Unknown=80 Unsafe=0]`

### Target functions on base `6ac9abc02`

Every one of the 7 target functions is `Unknown` with **only** `UnknownAlias` diagnostics on `route` (`src/flb_task.c`) or `coll` (`src/flb_input.c`), and zero parser-level `indirect memory access` refusals:

| Function | File | Verdict | Base diagnostics (preprocessed lines) |
|---|---|---|---|
| `flb_task_route_defer` | `src/flb_task.c:1042-1079` | `Unknown` | L18437 (`route->dispatch_state = ...`), L18438 (`mk_list_add(&route->_deferred_head, ...)`) — `UnknownAlias { variable: "route" }` ×2 |
| `flb_task_route_resume` | `src/flb_task.c:1081-1102` | `Unknown` | L18458 (`mk_list_del(&route->_deferred_head)`), L18459 (`mk_list_init(&route->_deferred_head)`), L18462 (`route->dispatch_state = ...`) — `UnknownAlias { variable: "route" }` ×3 |
| `flb_task_route_cancel_deferred` | `src/flb_task.c:1104-1122` | `Unknown` | L18474 (`mk_list_del(&route->_deferred_head)`), L18475 (`mk_list_init(&route->_deferred_head)`), L18478 (`route->dispatch_state = ...`) — `UnknownAlias { variable: "route" }` ×3 |
| `flb_task_route_queue` | `src/flb_task.c:1124-1139` | `Unknown` | L18492 (`route->dispatch_state = ...`) — `UnknownAlias { variable: "route" }` ×1 |
| `flb_task_route_complete` | `src/flb_task.c:1141-1154` | `Unknown` | L18504 (`route->dispatch_state = ...`) — `UnknownAlias { variable: "route" }` ×1 |
| `flb_task_route_unqueue` | `src/flb_task.c:1156-1171` | `Unknown` | L18517 (`route->dispatch_state = ...`) — `UnknownAlias { variable: "route" }` ×1 |
| `flb_input_collector_pause` | `src/flb_input.c:3249-3286` | `Unknown` | L20372 (`coll->fd_timer = -1`), L20373 (`mk_event_timeout_destroy(coll->evl, &coll->event)`), L20376 (`ret = mk_event_del(coll->evl, &coll->event)`), L20382 (`coll->running = FLB_FALSE`) — `UnknownAlias { variable: "coll" }` ×4 |

Other `UnknownAlias`-only functions in these two files (out of scope, must not move):
- `flb_input_collector_destroy` (`src/flb_input.c:3231-3247`): releases formal `coll` via `flb_free(coll)` (tracked formal, not bound-untracked).
- `flb_input_get_instance` (`src/flb_input.c:732-751`): reads uninitialized `ins` when list is empty (genuine C UB; must stay `Unknown`).

## 2. Root-cause diagnosis in `qcore-c-gateway` on base `6ac9abc02`

Code inspection shows that all 14 diagnostics across the 7 target functions occur at **transfer time** (not parser time), across two existing lowered instruction forms, plus two companion chain/Clang paths:

1. **Direct scalar member stores (`LegacyInstruction::ScalarMemberStore`):**
   - `legacy_classify.rs:997-1011` lowers `route->dispatch_state = ...`, `coll->fd_timer = -1`, and `coll->running = FLB_FALSE` to `LegacyInstruction::ScalarMemberStore { base, .. }`.
   - `legacy_transfer.rs:4403` checks only `scalar_member_store_base_resolves(&state, base)` (`legacy_transfer.rs:5700-5740`), which returns `false` for `Absent` bindings (such as locals assigned from neutral `resource_return_none()` list-lookup helpers `flb_task_route_get` and `get_collector`) and for non-`Derived(Borrowed)` `TargetFree` bindings, without consulting rule 11d (`bound_untracked`).
2. **Single-hop `&p->field` at `Borrowed` formals (`ContractCall::aggregate_addresses`):**
   - `aggregate_store::member_address_actuals` (`aggregate_store.rs:739-803`, called at `legacy_classify.rs:1130`) already admits `&route->_deferred_head` and `&coll->event` at declared `Borrowed` formals (for single-hop `& BASE -> FIELD` on a non-pointer addressable member), placing `"route"` / `"coll"` into `ContractCall::aggregate_addresses`.
   - `legacy_transfer.rs:4308-4323` checks only `resolved_aggregate_owner(&state, owner, &context.caller_sites)` (requiring a tracked live site) and `container_publication::unlinks_published`, never consulting rule 11d (`bound_untracked`).
3. **Companion multi-hop scalar chain and Clang address-actual paths:**
   - `indirect_chain_access.rs:403` (`scalar_chains`, called from `chain_statement`) hardcodes `root_bound_untracked: false`.
   - `typed_access_positions.rs:447-459` refuses `address` (`&p->field`) on deferred bound-untracked roots (`if address || !reader.roots_deferred(&never_bound) { return None; }`) when `member_address_actuals` does not match (e.g. a formal parameter not in `store_bases`).
