# R135-5: Borrowed-Actual Scalar Array Decay, Scalar-Member Casts, and `(void *)&scalar_local` (Gateway Rule 121)

Card **R135-5** (`card/r135-5-borrowed-actual-decay-cast`), base `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`, measured tip `9c46941cc`.

## Increment Paragraph

**R135-5-BORROWED-ACTUAL-DECAY-CAST** (batch r135, base `6ac9abc02`, gateway rule 121; [report](../../reports/r135-5-borrowed-actual-decay-cast/README.md)). Adds pure decision module `crates/qcore-c-gateway/src/borrowed_actual_decay_cast.rs` (`admit_deferred_root`, `admit_void_cast_scalar_address`, `admit_scalar_cast_or_element`, `parse_void_cast_address`, and three shared `*_VECTORS` tables) with thin hooks in `typed_access_positions.rs`, `legacy_typed_positions.rs`, `variadic_tail.rs`, `legacy_variadics.rs`, and `legacy_c.rs` (keeping SHA-256-pinned `legacy_condition_desugar.rs`, `variadic_nested.rs`, and `typed_field_access.rs` byte-identical). At declared `Borrowed` and `resource_variadic_data_tail()` actuals only (never custody positions), fixed-size 1D scalar array-member decay (`decayed_address`, rules 35/66) defers an ineligible-for-never-bound root to rule 11d's per-path `bound_untracked` premise with `root_untracked_only = true` (including in branch-condition calls), while protected-formal/tracked roots keep the lexical gate refusal directly; `(void *)&scalar_local` and `(const void *)&scalar_local` of a declared non-descriptor, non-protected scalar local are admitted at `Borrowed` and variadic data-tail positions and emit `ForgetScalar` on `scalar_local` after the call (matching rule 11w's T7); arrays of pointers, `&pointer_local`, `&struct_local`, non-constant unmodeled indices, and custody positions stay refused. Scoped 4-file Fluent Bit probe at `1a9b0d532` (`src/flb_input_chunk.c`, `src/flb_engine.c`, `src/flb_output.c`, `src/flb_input.c`) moves `flb_input_chunk_has_overlimit_routes` and `flb_input_name_exists` `Unknown -> Safe` (`74 -> 76 Safe`, `154 -> 152 Unknown`, 0 regressions, plus `flb_input_chunk_place_new_chunk` drops from 3 to 2 diagnostics); `generate_chunk_name` certifies `Safe` in a reduced fixture with local `getpid` (waiting on R135-1 in live source). Lean `QCore.BorrowedActualArrayDecayAndScalarCast` (`proof/AuditBorrowedActualArrayDecayAndScalarCast.lean`, 14 audited theorems, 596/596 audits green) proves position/object-kind/index/cast refusals and the three shared vector tables.

## Probe and Prediction

- Base probe: [PROBE.md](PROBE.md) (commit `21b71b382`).
- Pre-change prediction: [PREDICTION.md](PREDICTION.md) (commit `0ded86e01`).
- Prediction matched observed verdict movements 100% (2/2 predicted moves, 0 unexpected moves, 0 regressions).

## What Changed and Soundness Argument

- **Pure decision module:** `crates/qcore-c-gateway/src/borrowed_actual_decay_cast.rs`
  - `admit_deferred_root`: admits `PointerActualKind::DecayedScalarArray` (alongside existing `MemberRead`) at `ActualPosition::Borrowed | ActualPosition::VariadicDataTail` when `roots_deferred` holds, refusing `ActualPosition::Custody` and `PointerActualKind::OtherAddress`.
  - `parse_void_cast_address` / `admit_void_cast_scalar_address`: admits `(void *)&name` / `(const void *)&name` / `(void const *)&name` at `Borrowed | VariadicDataTail` only when `types_readable`, `object_kind == LocalObjectKind::Scalar`, `!holds_identity`, and `!protected`, requiring `ForgetScalar` on `name`.
  - `admit_scalar_cast_or_element`: models scalar-typed casts of admitted scalar member chains and constant-index scalar array element members, refusing non-scalar elements (arrays of pointers), unmodeled indices, pointer casts, invalid roots, and custody positions.
- **Thin hooks:**
  - `crates/qcore-c-gateway/src/typed_access_positions.rs`: tracks `PointerActualKind::DecayedScalarArray` in `StatementIndex::argument`, calls `admit_deferred_root`, and sets `chain.root_untracked_only = true` on every deferred root chain.
  - `crates/qcore-c-gateway/src/legacy_typed_positions.rs`: rejects `decayed_scalar_array` plans whose deferred root is in `self.protected_formals`, preserving the exact lexical-gate refusal (`INDIRECT`) on tracked/freed allocations.
  - `crates/qcore-c-gateway/src/variadic_tail.rs`: extends `widened_actual` with `admitted_void_cast_scalar_address` at `VariadicDataTail` (emitting `ForgetScalar` via existing `legacy_variadics.rs`).
  - `crates/qcore-c-gateway/src/legacy_variadics.rs` & `crates/qcore-c-gateway/src/legacy_c.rs`: adds `forget_void_cast_scalar_actuals` so `(void *)&scalar_local` at a declared `Borrowed` actual also emits `ForgetScalar` after the call.
- **Soundness argument:**
  1. **No custody positions:** `StatementIndex::argument` is only called when `Position::of(...)` is `Borrowed | Tail`. `admit_deferred_root`, `admit_void_cast_scalar_address`, and `admit_scalar_cast_or_element` all unconditionally refuse `ActualPosition::Custody`.
  2. **No pointer-bearing arrays or tracked roots:** `decayed_address` (rules 35/66) admits only 1D arrays of builtin or agreeing-typedef scalars (neither `volatile` nor `_Atomic`). Setting `root_untracked_only = true` forces `chain_owner` in `indirect_chain_access.rs` to verify `bound_untracked(state, root) == Premise::Holds` (`TargetFree`, non-null, non-widened, no rooted places, `!state.unmodeled`), so tracked allocations and unguarded nullable roots stay refused.
  3. **No stale scalar facts or pointer-local aliasing:** `(void *)&x` / `(const void *)&x` requires `x` to be a declared non-descriptor, non-protected scalar local (refusing pointers, structs, unions, arrays, descriptors, and protected formals/tracked locals) and appends `ForgetScalar { destination: x }` after the call so any callee write through `(void *)&x` cannot leave a stale scalar branch fact.

## Rule Identity and Lean Parity

- **Gateway rule:** `121` (`docs/agents/rules/121.md`, rendered into `docs/agents/gateway.md#constraint-121` and `docs/agents/README.md`).
- **Lean module:** `proof/QCore/BorrowedActualArrayDecayAndScalarCast.lean`
- **Audit file:** `proof/AuditBorrowedActualArrayDecayAndScalarCast.lean`
- **Audited theorems (14, 0 project axioms, 0 placeholders):**
  - `deferred_root_refuses_custody`, `deferred_root_refuses_other_address`, `deferred_root_requires_eligible_root`, `deferred_root_vectors_hold`
  - `void_cast_refuses_non_scalar`, `void_cast_refuses_custody`, `void_cast_refuses_identity_or_protected`, `void_cast_admit_requires_all_premises`, `void_cast_vectors_hold`
  - `scalar_cast_element_refuses_non_scalar`, `scalar_cast_element_refuses_unmodeled_index`, `scalar_cast_element_refuses_custody`, `scalar_cast_element_refuses_pointer_cast`, `scalar_cast_element_vectors_hold`

## Target Functions Measured (`1a9b0d532`, 4-file scoped audit)

Base (`6ac9abc02`, `private/probe-base/r135-5-diag.json`) vs. Rule 121 (`9c46941cc`, `private/probe-after/r135-5-diag.json`):
`units=4 functions=228`: **`Safe=74 -> 76` (+2), `Unknown=154 -> 152` (-2), `Pending=0`, `Unsafe=0`** (0 regressions).

| Function | File | Before | After | Notes |
|---|---|---|---|---|
| `flb_input_chunk_has_overlimit_routes` | `src/flb_input_chunk.c` | `Unknown` | **`Safe`** | Both `FS_CHUNK_SIZE_DEBUG(o_ins)` (L18897) and `flb_trace(..., o_ins->name)` (L18900) cleared. |
| `flb_input_name_exists` | `src/flb_input.c` | `Unknown` | **`Safe`** | `if (strcmp(ins->name, name) == 0)` (L18551) cleared. |
| `generate_chunk_name` | `src/flb_input_chunk.c` | `Unknown` | `Unknown` | Waiting on R135-1's `getpid` contract in live source; reduced fixture with local `getpid` certifies **`Safe`**. |
| `flb_engine_failed` | `src/flb_engine.c` | `Unknown` | `Unknown` | `write(config->ch_notif[1], &val, sizeof(uint64_t))` (L20141) already passed on base; sole diagnostic is `close(config->ch_notif[1])` (L20145) at a `Released` (descriptor custody) position, refused fail-closed by design. |
| `flb_output_task_flush_error` | `src/flb_output.c` | `Unknown` | `Unknown` | `write(out_ins->ch_events[1], (void *) &val, sizeof(val))` (L18319) already passed on base; sole diagnostic is `flb_log_print(..., flb_input_chunk_get_name(task->ic), ..., flb_input_name(task->i_ins), flb_output_name(out_ins), ...)` (L18310), waiting on R135-3 and nested-call member actuals (`variadic_nested.rs` is SHA-256-pinned). |

Additional leaf drop: `src/flb_input_chunk.c::flb_input_chunk_place_new_chunk` diagnostics `3 -> 2`.

## Tests Added

- **Unit tests** (`crates/qcore-c-gateway/src/borrowed_actual_decay_cast.rs`): 4 tests (`deferred_root_vectors_hold`, `void_cast_vectors_hold`, `scalar_cast_element_vectors_hold`, `parse_void_cast_address_shapes`).
- **Integration tests** (added to existing root binary `crates/qcore-c-gateway/tests/borrowed_field_actuals.rs` via submodule `r135_5_borrowed_actual_decay_cast.rs`; 0 new root test binaries):
  - **6 positive fixtures:** decayed `char[64]` on bound-untracked root at variadic tail (with & without sibling nested call), decayed `char[64]` in branch-condition `strcmp`, `generate_chunk_name` shape with local `getpid` + `(r_u64) tm.tm.tv_sec`/`tv_nsec`, `p->ch_notif[1]` on never-bound and bound-untracked roots at `Borrowed` and tail, `(void *)&val` / `(const void *)&val` at `Borrowed` and tail, and `ForgetScalar` verification on `(void *)&flag`.
  - **6 negative fixtures:** pointer array member decay (`char *ptrs[4]`), `(void *)&tracked_ptr` at `Borrowed` and tail, `(void *)&struct_with_ptr` at tail, non-constant unmodeled index `cfg->ch_notif[r_unmodeled_idx()]`, custody positions (`r_close_fd(cfg->ch_notif[1])`, `r_free(o_ins->name)`, `r_out((void **)o_ins->name)`), and decayed scalar array on tracked (`r_alloc()`) or unguarded nullable (`r_get_item_nullable()`) roots.

## Files Likely to Conflict

- `crates/qcore-c-gateway/src/legacy_c.rs` (6-line thin hook at end of `expression_statement`; R135-3 touches derived-return routes in a different region).
- `crates/qcore-c-gateway/src/lib.rs` (4-line module declaration).
- Generated files (`docs/agents/gateway.md`, `docs/agents/README.md`, `proof/QCore.lean`, `docs/reports/INDEX.md`): resolve by rerunning `gen_rule_docs.py`, `gen_lean_roots.py`, and `build_docs_index.py`.
- Note: `typed_access_path.rs` was **not** modified (no overlap with R135-2).

## Follow-Ups

- `src/flb_engine.c::flb_engine_failed` (`close(config->ch_notif[1])` at L20145): requires descriptor-cell protocol declaration for `flb_config.ch_notif` (rule 38d), outside R135-5's `Borrowed`-only scope.
- `src/flb_output.c::flb_output_task_flush_error` (`flb_log_print(..., flb_input_chunk_get_name(task->ic), ..., flb_input_name(task->i_ins), flb_output_name(out_ins), ...)` at L18310): needs R135-3 summaries for `flb_output_name`/`flb_input_name` plus member-access actuals inside nested calls (note `variadic_nested.rs` is SHA-256-pinned by `docs/reports/libc-reading-site-evidence/bindings.json`).

## Gate Table (run on `9c46941cc`)

| Check | Command | Exit | Counts / Summary | Log / Receipt |
|---|---|---:|---|---|
| Scoped gate | `sh .../env.sh python3 scripts/gate_scope.py --base 6ac9abc02 --out .../private/gate` | 0 | 8/8 steps passed (`submodules`, `fmt`, `clippy`, `rust-suite`: 739 units / 10,946 passed / 0 failed / 25 ignored, `probe-reevaluation_probe`, `probe-reevaluation_followup`, `lean`: 596 audits, `python`: 861 passed / 0 failed) | `private/gate/gate.json` |
| Targeted tests | `cargo test -p qcore-c-gateway --test borrowed_field_actuals --test literal_decay_readings` | 0 | 25 + 6 passed, 0 failed | `private/gate-slot/20261210T052746Z-502954-build.json` |
| Unit tests | `cargo test -p qcore-c-gateway --lib borrowed_actual_decay_cast` | 0 | 4 passed, 0 failed | `private/gate-slot/20261210T052559Z-472258-build.json` |
| Windows Clippy | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --test borrowed_field_actuals -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261210T061239Z-1035555-build.json` |
| LLP64 fixture scan | `python3 .../llp64_fixture_scan.py crates/qcore-c-gateway/tests/borrowed_field_actuals/r135_5_borrowed_actual_decay_cast.rs` | 0 | `0 counted, 0 found` | inline stdout |
| Lean audits | `sh .../env.sh python3 scripts/check_lean_audits.py` | 0 | 596/596 audits passed | `private/gate/slots/lean.json` |
| Base probe (4 files) | `quirin-audit current ... --selection private/probe-base/r135-5-selection.json` | 0 | `Safe=74 Pending=0 Unknown=154 Unsafe=0` | `private/probe-base/r135-5-diag.json` |
| After probe (4 files) | `quirin-audit current ... --selection private/probe-base/r135-5-selection.json` | 0 | `Safe=76 Pending=0 Unknown=152 Unsafe=0` (+2 Safe, 0 regressions) | `private/probe-after/r135-5-diag.json` |
