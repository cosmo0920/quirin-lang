# R134-5: In-out reallocated buffer slot (gateway rule 117)

## Increment paragraph

**R134-5-INOUT-REALLOC-SLOT** (batch r134, base `7d7f585b2`, gateway rule 117; [report](../../reports/r134-5-inout-realloc-slot/README.md)). Adds in-out reallocated buffer slot lowering and derived slot-move summary publication (`crates/qcore-c-gateway/src/inout_realloc_slot.rs`, `legacy_inout_realloc_slot.rs`, wired into `legacy_summary.rs`, `legacy_c.rs`, `legacy_transfer.rs`, `legacy_slot_move_borrow.rs`, `lib.rs`). A pointer formal `p` (`T **p` or typedef'd buffer pointer such as `flb_sds_t *buffer`) whose body contains between 1 and `MAX_SLOT_REALLOCS` (8, matching `MAX_ALIAS_TARGETS`) `Reallocated` calls at `*p` (`*p = f(*p, ...)` or `tmp = f(*p, ...)`) with no co-actual alias of `p`, and whose only other mentions of `p` are plain `*p = rhs` stores, null tests (`*p == NULL`/`!= NULL`/`!*p`/`if (*p)`, including preprocessed `((void *)0)`), and `Borrowed` reads of `*p`, is lowered to a synthetic tracked local `__qcore_inout_slot_<p>` initialized with a live non-null entry identity `s0`. Every normal exit discharges only a single live non-null identity held nowhere else (`decide_exit`); an empty/NULL exit discharges nothing (reporting `Leak` / `Unsafe` when `s0` remains live after a nullable `Reallocated` failure overwrote `*p` with `NULL`, and refusing fail-closed if no site is live). A validated non-recursive `Safe` body with no returned custody publishes a derived `resource_slot_moved(p, nonnull)` summary (reusing rule 12x's `RetainingContract` and caller-side `&local` transfer; no new `.qv` contract clause is needed because `C04.15` already expresses the caller-side custody contract). Lean `QCore.InOutReallocSlot` (`proof/AuditInOutReallocSlot.lean`, 12 audited theorems, 591/591 audits green) proves formal qualification, exit discharge, leak detection on direct nullable overwrite, obligation preservation on temp-guarded and non-nullable reallocation, caller-side agreement with `QCore.SlotMove`, and the shared Rust/Lean vectors. On `src/flb_json.c` at `1a9b0d532`, `json_append_indent` drops its indirect-access refusal and stays fail-closed `Unknown` under the existing loop-carried `Reallocated` (`targets.len() <= 1`) and empty-slot-on-failure checks, while `json_append_escaped_string` (10 `flb_sds_cat` sites > `MAX_SLOT_REALLOCS = 8`) stays fail-closed `Unknown`; reduced straight-line direct-overwrite fixtures report provisional `Unsafe` (`Leak`), and reduced safe temp-guarded and non-nullable helpers and their `&local` callers move `Unknown` → `Safe`.

## Probe and prediction

- Base probe (`7d7f585b2`): see [PROBE.md](PROBE.md). Single-TU audit of `src/flb_json.c` (shipped providers, receipt `private/gate-slot/20261209T111032Z-2807641-audit.json`) gave `Safe=10 Pending=0 Unknown=51 Unsafe=0`, with `json_append_indent` and `json_append_escaped_string` both `Unknown` (`"indirect memory access is outside the resource projection"` + `UnknownAlias { variable: "buffer" }`).
- Prediction (committed before implementation): see [PREDICTION.md](PREDICTION.md).

## What changed and soundness argument

### Vocabulary choice

No new contract-level `.qv` clause is added. `C04.15` (`resource_slot_moved(slot, nonnull)`) already states the exact caller-side custody effect of a validated in-out reallocated slot helper: the slot `T **s` owns one live object before and after the call, old aliases of `*s` are invalidated, co-actual aliases are refused, and a NULL slot is refused. Rule 117 keeps the extension as a derived W4 summary mode that reuses rule 12x's `RetainingContract` and `SlotMove { slot, nullable: false, result: false }`.

### Soundness argument (and `flb_sds_cat` failure-path audit)

1. **Failure path of `flb_sds_cat` (`src/flb_sds.c:98-141`, `providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv:188-195`):**
   `flb_sds_cat` calls `flb_sds_increase` → `flb_realloc`. On OOM, `flb_realloc` returns `NULL` leaving the input block allocated and still owned (`resource_owned(s, nonnull)` + `resource_return_reallocated(s, nullable)`).
   - Direct overwrite (`*buffer = flb_sds_cat(*buffer, ...); if (*buffer == NULL) return -1;`, as in `json_append_indent` and `json_append_escaped_string`) overwrites `*buffer` with `NULL` while the pre-call identity `s0` remains live. Marking such a body `Safe` would be unsound (a false `Safe` on an OOM resource leak).
   - Temp-guarded reallocation (`tmp = flb_sds_cat(*buffer, ...); if (!tmp) return -1; *buffer = tmp;`, as in `flb_sds_cat_safe`) leaves `*buffer` holding `s0` on failure and replaces it with `s1` (having consumed `s0`) on success.
   - Non-nullable reallocation (`*buffer = xrealloc(*buffer, ...);`) consumes `s0` and stores `s1` unconditionally.
2. **Body lowering (`legacy_inout_realloc_slot.rs`):**
   Every qualifying `*p` is rewritten to `__qcore_inout_slot_<p>`, initialized at entry with a fresh live non-null site `s0` (not in `parameter_sites`). All statements and conditions run through the existing `Reallocated`, `null_condition`, `Alias`, rule 109 co-actual, and `report_leaks` transfer functions.
3. **Exit discharge (`decide_exit`):**
   At every normal exit, `exempt_sites` exempts the slot's target **only** when the slot holds a single live non-null identity-derived tracked site held nowhere else. An empty/NULL slot (`NullOrEmpty`) exempts nothing, so any still-live `s0` is reported as `Leak` (`Unsafe`), and an empty exit with no live site or any `Other` exit emits `inout-realloc-slot-undecided` (`Unknown`).
4. **Summary publication (`decide_publication`):**
   Only a non-recursive body that validates `Safe` with zero diagnostics and `ReturnedValue::None` on every exit publishes `resource_slot_moved(p, nonnull)`. Any `Unsafe`, `Unknown`, or recursive body publishes `Nothing` (never falling through to an ordinary `Borrowed` summary).
5. **Boundedness (`MAX_SLOT_REALLOCS = 8`):**
   Matching `MAX_ALIAS_TARGETS = 8`, formals with more than 8 `Reallocated` sites (such as `json_append_escaped_string` with 10 `flb_sds_cat` calls inside an 8-branch `for` loop) are declined fail-closed before lowering, avoiding worklist blowup on multi-branch loop-generation joins.

## Rule number and Lean theorems

- **Gateway rule:** `117` ([docs/agents/rules/117.md](../../agents/rules/117.md), rendered into `docs/agents/gateway.md` and `docs/agents/README.md`).
- **Lean module:** `QCore.InOutReallocSlot` ([proof/QCore/InOutReallocSlot.lean](../../../proof/QCore/InOutReallocSlot.lean)), audited by [proof/AuditInOutReallocSlot.lean](../../../proof/AuditInOutReallocSlot.lean) (12 theorems, zero placeholders, zero project axioms):
  - `classifyFormal_requires_realloc_and_no_other`
  - `discharge_requires_one_live_unheld`
  - `null_exit_never_discharges`
  - `published_summary_requires_validated_nonrecursive`
  - `published_slot_refuses_null_caller`
  - `direct_nullable_realloc_failure_leaks`
  - `nonnull_direct_realloc_preserves_obligation`
  - `temp_guarded_realloc_preserves_obligation`
  - `temp_guarded_agrees_with_slot_move`
  - `mention_vectors_hold`, `exit_vectors_hold`, `publication_vectors_hold`

## `src/flb_json.c` functions moved and still `Unknown`

Observed on `private/probe-flb-json-final/resource-diagnostics.json` (exit 0, receipt `private/gate-slot/20261209T114853Z-3095658-audit.json`; 31 units, 431 functions: `117 Safe / 0 Pending / 309 Unknown / 5 Unsafe`, identical totals to base; `src/flb_json.c`: `10 Safe / 0 Pending / 51 Unknown / 0 Unsafe` with shipped providers):

- **`json_append_indent` (`src/flb_json.c:161-173`):** diagnostic leaf moved from `"indirect memory access is outside the resource projection"` to rule-117 lowered `UnknownAlias { variable: "__qcore_inout_slot_buffer" }` + `loop re-acquisition` + `inout-realloc-slot-undecided`. Remains `Unknown` (fail-closed) because (a) `*buffer = flb_sds_cat(*buffer, " ", 1); if (*buffer == NULL) return -1;` drops the pre-call buffer on OOM failure and cannot be `Safe`, and (b) the loop back-edge joins `{s0, s1}`, tripping `legacy_transfer.rs:6004` (`targets.len() <= 1`) so settled-leak reporting keeps it `Unknown`.
- **`json_append_escaped_string` (`src/flb_json.c:175-238`):** remains `Unknown` (`10` `flb_sds_cat` calls > `MAX_SLOT_REALLOCS = 8`, same budget boundary as Group E `flb_json_prettify`; also carries the same direct-overwrite OOM leak shape).
- **Recursive `render_*` helpers (`render_msgpack_map`, `render_msgpack_array`, `render_msgpack_object`, `render_mutable_object`, `render_mutable_array`, `render_mutable_value`) and callers (`render_msgpack_document`, `render_mutable_document`, `flb_json_prettify`):** remain `Unknown` (out of scope: recursive renderers, uncontracted callees, alias-set cap).
- **Reduced fixtures (`crates/qcore-c-gateway/tests/slot_move_interior_borrow/inout_realloc_slot.rs`):**
  - `append_safe` (temp-guarded `flb_sds_cat`) and `&buf` caller: `Unknown` → `Safe` (forgetting `flb_sds_destroy(buf)` → `Unsafe` `Leak`).
  - `grow_slot` (non-nullable `xrealloc`) and `&buf` caller: `Unknown` → `Safe`.
  - `append_direct_nullable` (straight-line reduction of `flb_json.c:184-187`): `Unknown` → `Unsafe` (provisional `Leak`; publishes no summary, caller stays `Unknown`).
  - All 8 negative near-miss fixtures (escape `p`, alias `p`, free `*p`, return `*p`, co-actual alias, NULL slot caller, old-alias read after move, recursive helper): stay `Unknown`.

## Gate table

Scoped gate ran on committed tree `d9c8a67d5` (base `7d7f585b2`); not rerun for this records-only commit.

| Check | Command | Exit | Counts / notes | Log / receipt |
|---|---|---|---|---|
| Scoped gate (`submodules`) | `gate_scope.py --base 7d7f585b2 --out private/gate` | `0` | 1 submodule OK | `private/gate/gate.json` |
| Scoped gate (`fmt`) | `cargo fmt --all -- --check` | `0` | clean | `private/gate/slots/fmt.json` |
| Scoped gate (`clippy`) | `cargo clippy --all-targets -- -D warnings` | `101` | pre-existing base `7d7f585b2` error in `tests/contract_dependencies.rs:113` (`LegacyInstruction::ContractCall` missing `characterised_touched`, `member_release_actuals`) | `private/gate/clippy.log` |
| Scoped gate (`rust-suite`) | `run_test_binaries.py` | `101` | blocked by same pre-existing base `7d7f585b2` compile error in `tests/contract_dependencies.rs:113` | `private/gate/rust-suite/summary.json` |
| Scoped gate (`probe-reevaluation_probe`) | `cargo run -p qcore-compiler --example reevaluation_probe` | `0` | pass | `private/gate/slots/probe-reevaluation_probe.json` |
| Scoped gate (`probe-reevaluation_followup`) | `cargo run -p qcore-compiler --example reevaluation_followup` | `0` | pass | `private/gate/slots/probe-reevaluation_followup.json` |
| Scoped gate (`lean`) | `python3 scripts/check_lean_audits.py` | `0` | 591 audits passed (0 placeholders, 0 project axioms) | `private/gate/slots/lean.json` |
| Scoped gate (`python`) | `python3 -m unittest discover -s scripts/tests` | `1` | 859/861 passed; 2 unrelated failures: base `7d7f585b2` undeclared directory literals (`libcurl_user_crate_versions.rs:418`, `composable_provider_settings.rs:221`) and shared-host slot `short/1` vs `short/0` | `private/gate/python.log` |
| Crate lib unit tests | `cargo test -p qcore-c-gateway --lib` | `0` | 1713 passed, 0 failed, 2 ignored (incl. 3 `inout_realloc_slot` vector tests) | `private/gate-slot/20261209T115518Z-3130577-build.json` |
| Slot-move integration tests | `cargo test -p qcore-c-gateway --test slot_move_interior_borrow` | `0` | 45 passed, 0 failed (41 existing + 4 new `inout_realloc_slot` tests) | `private/gate-slot/20261209T114710Z-3075729-build.json` |
| Linux Clippy (touched targets) | `cargo clippy -p qcore-c-gateway --lib --test slot_move_interior_borrow -- -D warnings` | `0` | 0 warnings | `private/gate-slot/20261209T115528Z-3140140-build.json` |
| Windows Clippy (touched targets) | `cargo clippy -p qcore-c-gateway --target x86_64-pc-windows-msvc --lib --test slot_move_interior_borrow -- -D warnings` | `0` | 0 warnings | `private/gate-slot/20261209T113524Z-3002918-build.json` |
| LLP64 fixture scan | `llp64_fixture_scan.py crates/qcore-c-gateway/tests/slot_move_interior_borrow/inout_realloc_slot.rs crates/qcore-c-gateway/tests/slot_move_interior_borrow.rs` | `0` | 0 counted, 0 found | stdout |

## Files likely to conflict

- `docs/agents/gateway.md` and `docs/agents/README.md` (generated by `scripts/gen_rule_docs.py`; resolve by rerunning generator after merging `docs/agents/rules/114.md`..`117.md`).
- `proof/QCore.lean` (generated by `scripts/gen_lean_roots.py`; resolve by rerunning generator).
- `docs/reports/INDEX.md` (generated by `scripts/build_docs_index.py`; resolve by rerunning generator).
- `crates/qcore-c-gateway/src/legacy_summary.rs` (also touched by R134-3 and R134-4; our edit is localized to lines 375–405 beside `slot_move_summary::infer`).
- `crates/qcore-c-gateway/src/lib.rs` and `crates/qcore-c-gateway/src/legacy_c.rs` (small module declarations and one `.or_else(...)` arm in `analyze_defined_function_unscoped`).

## Follow-ups

1. **Recursive `render_*` in-out slot helpers (`render_msgpack_map`, `render_msgpack_array`, `render_msgpack_object`, `render_mutable_object`, `render_mutable_array`, `render_mutable_value`):** require mutual/structural recursion summary support in addition to rule 117 (and also share the direct `*buffer = flb_sds_cat(*buffer, ...)` OOM-leak pattern).
2. **Loop-carried `Reallocated` sites & `MAX_SLOT_REALLOCS` / `MAX_ALIAS_TARGETS` budget (`json_append_indent`, `json_append_escaped_string`, `flb_json_prettify`):** collapsing loop-carried `Reallocated` generations (Group E) would let loop-bearing safe temp-guarded slot reallocation helpers validate `Safe` as well.
3. **Base `7d7f585b2` `tests/contract_dependencies.rs:113`:** pre-existing missing fields `characterised_touched` and `member_release_actuals` on `LegacyInstruction::ContractCall` (needs fixing on `integrate/r134` before the full gate runs).
