# R135-2: Bound-untracked roots for scalar member stores and borrowed member-address actuals (gateway rule 118)

- **Branch:** `card/r135-2-bound-untracked-store-address`
- **Base:** `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`
- **Implementation tip:** `77a9efdef` (scoped gate ran on `163e001d9`, then the 2 test-parity fixes were verified directly on `77a9efdef`; not rerun for this records-only commit)
- **Rule:** gateway rule **118** ([docs/agents/rules/118.md](../../agents/rules/118.md), rendered into `docs/agents/gateway.md#constraint-118` and `docs/agents/README.md`)
- **Lean module:** `QCore.BoundUntrackedStoreAndAddress` ([proof/QCore/BoundUntrackedStoreAndAddress.lean](../../../proof/QCore/BoundUntrackedStoreAndAddress.lean), audited by [proof/AuditBoundUntrackedStoreAndAddress.lean](../../../proof/AuditBoundUntrackedStoreAndAddress.lean))

## Increment paragraph

**R135-2** (batch r135, Fluent Bit input/output control core; gateway rule 118; [report](../../reports/r135-2-bound-untracked-store-address/README.md)). Extends rule 11d's per-path bound-untracked root premise (`bound_untracked::eligible_root`, `BindingClass::Absent | BindingClass::TargetFree`, no bound place rooted at the root, `!state.unmodeled`, and explicit `!state.widened`) to scalar member stores (`LegacyInstruction::ScalarMemberStore`, scalar-field B08 `LegacyInstruction::AggregateStore`, and `indirect_chain_access::chain_statement` / `scalar_chains`), single-hop borrowed member-address actuals (`&p->field` on a non-pointer addressable member at a declared `Borrowed` formal in `ContractCall::aggregate_addresses`), and non-consumed borrowed member reads (`ContractCall::aggregate_reads`) via `crates/qcore-c-gateway/src/bound_untracked_store_address.rs` and `legacy_bound_untracked_store_address.rs` (thin hooks in `legacy_c.rs`, `legacy_classify.rs`, `legacy_transfer.rs`, `aggregate_store.rs`, `lib.rs`; `typed_access_path.rs` and `typed_access_positions.rs` untouched). Pointer-valued member stores, tracked/nullable/widened/rooted/unmodeled roots, custody positions (`Released`, `Consumed`, `Owned`, `Out`, `Stored`, `Removed`), and multi-hop `&p->a->b` stay refused. Lean `QCore.BoundUntrackedStoreAndAddress` (`AuditBoundUntrackedStoreAndAddress.lean`, 13 audited theorems, 596/596 Lean audits pass with 0 project axioms) proves the decision equivalences, shared Rust/Lean vectors (`STORE_VECTORS`, `ADDRESS_VECTORS`), refusal of pointer stores, custody positions, multi-hop addresses, bound/widened/rooted/refused/ineligible roots, and tracked-custody frame preservation. On Fluent Bit `1a9b0d532` (`src/flb_task.c` and `src/flb_input.c`), 5 of 7 target functions move `Unknown` → `Safe` (`flb_task_route_defer`, `flb_task_route_queue`, `flb_task_route_complete`, `flb_task_route_unqueue` in `src/flb_task.c`: `Safe` 9 → 13; `flb_input_collector_pause` in `src/flb_input.c`: `Safe` 19 → 20; 0 regressions; +10 live-route rows across `fluent-bit-system` and `fluent-bit-tail-pause`), while `flb_task_route_resume` and `flb_task_route_cancel_deferred` clear their `&route->_deferred_head` `UnknownAlias` blocker and surface the independent container-publication unlink refusal (`"unlink by mk_list_del of route, which this function has not published"`).

## Probe and prediction

- Base probe: [PROBE.md](PROBE.md) (committed at `7ebb279eb`).
- Prediction: [PREDICTION.md](PREDICTION.md) (committed at `6453fcd44`, before implementation).

On base `6ac9abc02`, a scoped two-file `quirin-audit current` run (`src/flb_task.c` and `src/flb_input.c` at Fluent Bit `1a9b0d532`, `private/probe-base/task-input-diag.json`, receipt `private/gate-slot/20261210T051224Z-378265-audit.json`) gave `Safe=28 Pending=0 Unknown=80 Unsafe=0` (`flb_task.c`: 9 Safe / 21 Unknown; `flb_input.c`: 19 Safe / 59 Unknown). All 7 target functions reported only `UnknownAlias { variable: "route" }` or `UnknownAlias { variable: "coll" }`.

## What changed and soundness argument

- **New modules:**
  - `crates/qcore-c-gateway/src/bound_untracked_store_address.rs`: pure decisions (`premise_holds`, `admit_scalar_store`, `admit_borrowed_address`, `eligible_root_by_name`, `STORE_VECTORS`, `ADDRESS_VECTORS`).
  - `crates/qcore-c-gateway/src/legacy_bound_untracked_store_address.rs`: flow adapter (`settle`, `mark_scalar_chains`, `scalar_member_store_admitted`, `borrowed_member_address_admitted`).
- **Thin hooks:**
  - `crates/qcore-c-gateway/src/lib.rs`: module declaration.
  - `crates/qcore-c-gateway/src/legacy_c.rs`: `bound_untracked_roots: BTreeSet<String>` on `LegacyCfg` (`#[serde(default, skip_serializing_if = "BTreeSet::is_empty")]`) and 1-line `bound_untracked_store_address_route::settle(&mut cfg, &parser)` call in `build_function_cfg_with` (lazily invokes Clang only when a candidate node exists).
  - `crates/qcore-c-gateway/src/legacy_classify.rs`: 1-line `mark_scalar_chains` call after `indirect_chain_access::chain_statement`.
  - `crates/qcore-c-gateway/src/legacy_transfer.rs`: `bound_untracked_roots` on `TransferContext`, plus thin hooks at `ContractCall::aggregate_reads` (non-consumed only), `ContractCall::aggregate_addresses`, `ScalarMemberStore`, and scalar-field `AggregateStore`.
  - `crates/qcore-c-gateway/src/aggregate_store.rs`: made `AggregateStoreBases::base_tag` `pub(crate)`.
  - `crates/qcore-c-gateway/tests/bound_untracked_roots.rs`: added `rule118_bound_untracked_scalar_store_and_borrowed_member_address_positive` and `rule118_bound_untracked_store_and_address_negative_controls`.
  - `crates/qcore-c-gateway/tests/indirect_chain_access.rs`: updated `a_prefix_decrement_marks_its_root_as_bound_and_refuses` (`--b->item->leaf->weight;`, `(*b).item->count = 3;`, `y = (*b).item->count + 1;` deliberately move `Unknown` → `Safe` under rule 118 because `chain_statement` / `scalar_chains` now populates `root_bound_untracked` via `eligible_root`).

### Soundness argument

1. **Premise (`premise_holds`):** Requires rule 11d's `bound_untracked::decide(eligible, binding, rooted, path_refused) == Premise::Holds` **and** `!state.widened`. Every `Tracked`, `Nullable`, or `Unresolved` binding, every widened state, every state with a bound place rooted at the root, every post-refusal (`state.unmodeled`) path, and every ineligible root (address-taken `&p`, shadowed, static/extern, non-pointer) is refused fail-closed.
2. **Scalar member stores (`p->field = scalar`):** Both `ScalarMemberStore` and scalar-field `AggregateStore` (gated on `model.record_definition_is_complete(tag) && model.scalar_field(tag, field)`, stored as `"owner->field"` in `cfg.bound_untracked_roots` so pointer fields on the same root never qualify) write only a scalar field from a scalar/untracked RHS and alter no tracked custody site, pointer binding, or field link.
3. **Single-hop borrowed member-address and borrowed member-read actuals:** `ContractCall::aggregate_addresses` is produced exclusively by `aggregate_store::member_address_actuals`, which already enforces `ResourceParameterMode::Borrowed`, exact single-hop `& BASE -> FIELD` (never `&p->a->b`), and `model.addressable_field(tag, field)` (no `*` in member declaration). Non-consumed `ContractCall::aggregate_reads` (`!aggregate_consumed.contains(place)`) are strictly `Borrowed` member reads on an untracked root with no bound rooted places. Custody positions (`Released`, `Consumed`, `Owned`, `Out`, `Stored`, `Removed`) never consult rule 118.

## Rule number and Lean theorems

- **Gateway rule:** `118` ([docs/agents/rules/118.md](../../agents/rules/118.md)).
- **Lean (`proof/QCore/BoundUntrackedStoreAndAddress.lean`, `proof/AuditBoundUntrackedStoreAndAddress.lean`, 13 audited theorems, 0 placeholders, 0 project axioms):**
  - `store_vectors_hold`, `address_vectors_hold`
  - `premiseHolds_iff`, `admitScalarStore_iff`, `admitBorrowedAddress_iff`
  - `pointer_store_never_admitted`, `custody_position_never_admitted`, `multi_hop_address_never_admitted`
  - `bound_binding_never_admitted`, `widened_rooted_refused_or_ineligible_never_admitted`
  - `deferred_address_refuses_tracked_root`, `deferred_address_resolves_only_untracked`
  - `scalar_store_preserves_tracked_custody`

## Target functions: predicted vs observed (`1a9b0d532`)

Measured via scoped two-file `quirin-audit current` (`private/probe-base/task-input-diag.json` vs `private/probe-after-2/task-input-diag.json`, receipt `private/gate-slot/20261210T055023Z-766689-audit.json`):

- **`src/flb_task.c`**: `Safe 9 → 13` (+4), `Unknown 21 → 17` (-4), `Pending 0`, `Unsafe 0`.
- **`src/flb_input.c`**: `Safe 19 → 20` (+1), `Unknown 59 → 58` (-1), `Pending 0`, `Unsafe 0`.
- **Total:** `Safe 28 → 33` (+5 distinct functions = **+10 live-route rows** across `fluent-bit-system` and `fluent-bit-tail-pause`), **0 regressions**.

| Function | File | Predicted | Observed | Notes |
|---|---|---|---|---|
| `flb_task_route_defer` | `src/flb_task.c` | `Safe` | **`Safe`** | Moved `Unknown → Safe` (+2 `fluent-bit-system` rows) |
| `flb_task_route_queue` | `src/flb_task.c` | `Safe` | **`Safe`** | Moved `Unknown → Safe` (+2 `fluent-bit-system` rows) |
| `flb_task_route_complete` | `src/flb_task.c` | `Safe` | **`Safe`** | Moved `Unknown → Safe` (+2 `fluent-bit-system` rows) |
| `flb_task_route_unqueue` | `src/flb_task.c` | `Safe` | **`Safe`** | Moved `Unknown → Safe` (+2 `fluent-bit-system` rows) |
| `flb_input_collector_pause` | `src/flb_input.c` | `Safe` | **`Safe`** | Moved `Unknown → Safe` (+2 `fluent-bit-tail-pause` rows) |
| `flb_task_route_resume` | `src/flb_task.c` | `Safe` | `Unknown` | Cleared `&route->_deferred_head` `UnknownAlias`; now blocked by container-publication unlink (`"unlink by mk_list_del of route, which this function has not published"` at `legacy_container_publication.rs:1015`), which sets `state.unmodeled = true` |
| `flb_task_route_cancel_deferred` | `src/flb_task.c` | `Safe` | `Unknown` | Same independent `mk_list_del` container-publication unlink blocker |

Out-of-scope controls (`flb_input_collector_destroy`, `flb_input_get_instance`, and all other 99 functions): unchanged.

## Gate table

Scoped gate (`gate_scope.py`, without `--full`/`--landing`) ran on committed tree `163e001d9`; the 2 test-parity fixes (reverting the unnecessary `typed_access_positions.rs` edit and updating `indirect_chain_access.rs`) were then committed as `77a9efdef` and verified directly with all 3 affected test binaries, `fmt`, Linux & Windows Clippy, and `llp64_fixture_scan.py`.

| Check | Command | Exit | Counts / notes | Log / receipt |
|---|---|---|---|---|
| Scoped gate (`submodules`) on `163e001d9` | `gate_scope.py --base 6ac9abc02 --out .../private/gate-3` | `0` | 1 submodule OK | `private/gate-3/gate.json` |
| Scoped gate (`fmt`) on `163e001d9` | `cargo fmt --all -- --check` | `0` | clean | `private/gate-3/slots/fmt.json` |
| Scoped gate (`clippy`) on `163e001d9` | `cargo clippy --all-targets -- -D warnings` | `0` | 0 warnings | `private/gate-3/slots/clippy.json` |
| Scoped gate (`rust-suite`) on `163e001d9` | `run_test_binaries.py` | `101` | 10,932 passed, 2 failed (`access_path_position_residuals`, `indirect_chain_access`), 25 ignored; both fixed on `77a9efdef` below | `private/gate-3/rust-suite/summary.json` |
| Scoped gate (`probe-reevaluation_probe`) on `163e001d9` | `cargo run -p qcore-compiler --example reevaluation_probe` | `0` | pass | `private/gate-3/slots/probe-reevaluation_probe.json` |
| Scoped gate (`probe-reevaluation_followup`) on `163e001d9` | `cargo run -p qcore-compiler --example reevaluation_followup` | `0` | pass | `private/gate-3/slots/probe-reevaluation_followup.json` |
| Scoped gate (`lean`) on `163e001d9` | `python3 scripts/check_lean_audits.py` | `0` | 596/596 Lean audits passed (0 placeholders, 0 project axioms) | `private/gate-3/slots/lean.json` |
| Scoped gate (`python`) on `163e001d9` | `python3 -m unittest discover -s scripts/tests` | `0` | 861/861 passed, 0 skipped | `private/gate-3/gate.json` |
| Gateway lib unit tests | `cargo test -p qcore-c-gateway --lib` | `0` | 1,728 passed, 0 failed, 2 ignored | `private/gate-slot/20261210T052106Z-431650-build.json` |
| Affected integration tests on `77a9efdef` | `cargo test -p qcore-c-gateway --test bound_untracked_roots --test access_path_position_residuals --test indirect_chain_access` | `0` | 8 + 11 + 15 = 34 passed, 0 failed | `private/gate-slot/20261210T063245Z-1366248-build.json` |
| Rustfmt check on `77a9efdef` | `cargo fmt --all -- --check` | `0` | clean | stdout |
| Linux Clippy on `77a9efdef` | `cargo clippy -p qcore-c-gateway --lib --test bound_untracked_roots --test access_path_position_residuals --test indirect_chain_access -- -D warnings` | `0` | 0 warnings | `private/gate-slot/20261210T063305Z-1367924-build.json` |
| Windows-target Clippy on `77a9efdef` | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --test bound_untracked_roots --test access_path_position_residuals --test indirect_chain_access -- -D warnings` | `0` | 0 warnings | `private/gate-slot/20261210T063310Z-1367970-build.json` |
| LLP64 fixture scan on `77a9efdef` | `llp64_fixture_scan.py crates/qcore-c-gateway/tests/bound_untracked_roots.rs crates/qcore-c-gateway/tests/indirect_chain_access.rs` | `0` | 0 counted, 1 found | stdout |
| Base probe (`6ac9abc02`) | `quirin-audit current ... --selection private/probe-base/selection-task-input.json` | `0` | 28 Safe / 80 Unknown / 0 Unsafe | `private/probe-base/task-input-diag.json` |
| Post-change probe (`163e001d9`) | `quirin-audit current ... --selection private/probe-base/selection-task-input.json` | `0` | 33 Safe / 75 Unknown / 0 Unsafe (+5 Safe, 0 regressions) | `private/probe-after-2/task-input-diag.json` |

## Files likely to conflict on `integrate/r135`

- `crates/qcore-c-gateway/src/legacy_transfer.rs` (also touched by R135-4; our edits are thin hooks at `TransferContext`, `:4301` `aggregate_reads`/`aggregate_addresses`, `:4420` `ScalarMemberStore`, and `:4720` `AggregateStore`, disjoint from R135-4's `:4830-4842`).
- `crates/qcore-c-gateway/src/legacy_c.rs` (also touched by R135-3 and R135-5; only 3 small additive hunks: module declaration, `LegacyCfg::bound_untracked_roots`, and 1-line `settle` call).
- `crates/qcore-c-gateway/src/legacy_classify.rs` (also touched by R135-5; 1-line `mark_scalar_chains` call at `:263`).
- `crates/qcore-c-gateway/src/typed_access_path.rs` and `typed_access_positions.rs`: **untouched** (zero conflict with R135-5).
- Generated files (resolve by rerunning generators): `docs/agents/gateway.md`, `docs/agents/README.md` (`gen_rule_docs.py`), `proof/QCore.lean` (`gen_lean_roots.py`), `docs/reports/INDEX.md` (`build_docs_index.py`).

## Follow-ups

1. **Cross-function list-unlink of caller-published / untracked elements (`flb_task_route_resume` and `flb_task_route_cancel_deferred`):** `mk_list_del(&route->_deferred_head)` now clears rule 118's `UnknownAlias` check and surfaces `legacy_container_publication.rs:1015` (`"unlink by mk_list_del of route, which this function has not published"`), because `flb_task_route_defer` published `route` in a separate function. Admitting `mk_list_del` on a bound-untracked list element requires a separate container-publication soundness argument (out of scope for rule 118).
