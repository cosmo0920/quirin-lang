# R135-4: Target-free `Derived(Borrowed)` null-deref premise and read-only string-literal formal fallback (gateway rule 120)

- **Branch:** `card/r135-4-derived-null-premise-literal`
- **Base:** `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`
- **Gated tree (implementation commit):** `bf3c7153d`
- **Gateway rule:** `120` ([docs/agents/rules/120.md](../../agents/rules/120.md))
- **Lean module:** `QCore.DerivedNullPremiseAndLiteralFallback` ([proof/QCore/DerivedNullPremiseAndLiteralFallback.lean](../../../proof/QCore/DerivedNullPremiseAndLiteralFallback.lean), audited by [proof/AuditDerivedNullPremiseAndLiteralFallback.lean](../../../proof/AuditDerivedNullPremiseAndLiteralFallback.lean))

## Increment paragraph

**R135-4** (batch r135, Fluent Bit input/output control core; gateway rule 120; [report](../../reports/r135-4-derived-null-premise-literal/README.md)). Adds `crates/qcore-c-gateway/src/derived_null_premise_literal.rs` with thin hooks in `legacy_null_premise.rs`, `custody_free_copy.rs`, and `legacy_transfer.rs` for two fail-closed admissions: (1) rule 120a extends rule 14n's `premised` check from `Derivation::Identity` alone to `Derivation::Identity | Derivation::Derived { extent: DerivedExtent::Borrowed, .. }`, preserving every other guard (`targets.is_empty() && unknown && may_be_null && !state.widened && !null_join_route::refuses_premise(state, base)`), recording `null-deref:<fn>:<line>:<var>` on every relied-on dereference, and leaving `state.pointers` untouched so custody rules still see the binding as nullable `Derived(Borrowed)`; (2) rule 120b extends rule 62's `Alias` admission for `source == "__qcore_literal__"` to a single-level object-pointer formal parameter that has at least one `StringLiteral` assignment and whose every reference in the function is read-only (`NullTest`, `Dereference`, or `LiteralRebind` — never `CallArgument`, `Return`, `Write`, `Address`, `CopyToLocal`, `InitLocal`, `NonLiteralRebind`, or `Other`), firing only when both `source` and `destination` are unbound on the incoming state (`!state.pointers.contains_key(destination)`). Lean `QCore.DerivedNullPremiseAndLiteralFallback` (13 audited theorems in `AuditDerivedNullPremiseAndLiteralFallback.lean`, 596/596 Lean audits pass with zero project axioms) proves premise recording, exclusion of tracked/`Exact`/`Interior`/`Mixed`/known/widened/null-joined bindings, agreement with rule 14n on `Identity`, non-read-only withholding, obligation preservation, and preservation of `oldAlias` on any bound destination, with both decision tables bound by shared Rust–Lean vector tests. On Fluent Bit `1a9b0d532` (scoped two-file probe of `src/flb_input_chunk.c` and `src/flb_storage.c`), `flb_input_chunk_get_event_type` and `sanitize_name_component` both move `Unknown → Safe` (`Safe` 24 → 26, `Unknown` 62 → 60, `Pending` 0, `Unsafe` 0, zero regressions), matching [PREDICTION.md](PREDICTION.md).

## Probe and prediction

- Base probe notes: [PROBE.md](PROBE.md) (commit `6a328ed1f`).
- Pre-implementation prediction: [PREDICTION.md](PREDICTION.md) (commit `105674f2e`).

## What changed and soundness argument

1. **Pure decision module (`crates/qcore-c-gateway/src/derived_null_premise_literal.rs`):**
   - `PremisedDerivation` (`Identity`, `DerivedBorrowed`, `DerivedExact`, `DerivedInterior`, `Mixed`) and `premised_shape(targets_empty, unknown, may_be_null, derivation, widened, null_on_path)`.
   - `LiteralFallbackUse`, `decide_literal_fallback`, `is_string_literal_expr`, `read_literal_fallback_formals`, and `admits_transfer(source_bound, destination_bound, static_admitted)`.
   - Unit tests binding `PREMISED_VECTORS` and `FALLBACK_USE_VECTORS` byte-for-byte to `proof/QCore/DerivedNullPremiseAndLiteralFallback.lean`.
2. **Thin hooks:**
   - `crates/qcore-c-gateway/src/legacy_null_premise.rs` (`premised`): delegates to `derived_null_premise_literal::premised_shape`, keeping `null_premise::premised_shape` and its `QCore.NullDeref` vector table untouched.
   - `crates/qcore-c-gateway/src/custody_free_copy.rs`: adds `literal_fallback_formals: BTreeSet<String>` and `admits_literal_fallback(destination, source)`, populated by `read_literal_fallback_formals`.
   - `crates/qcore-c-gateway/src/legacy_transfer.rs`: adds one `LegacyInstruction::Alias` arm right after rule 62's arm, gated by `derived_null_premise_literal::admits_transfer(state.pointers.contains_key(source), state.pointers.contains_key(destination), context.traversal.custody_free.admits_literal_fallback(destination, source))`.

### Soundness argument

- **Rule 120a (target-free `Derived(Borrowed)` null-deref premise):** A target-free (`targets.is_empty()`), `unknown`, `may_be_null`, unwidened `Derived { extent: Borrowed, .. }` binding owns no tracked resource site (e.g., `cio_meta_read`'s borrowed out-slot from an untracked parent). Its sole remaining obligation at a scalar dereference (`IndirectScalarAccess` base or chain root) is whether the pointer is non-null. Moving that obligation to `c.null.deref.v1` under an explicitly recorded `null-deref:<fn>:<line>:<var>` premise is sound because: (a) the combined verdict is `Safe` only when `c.null.deref.v1` discharges the check (`QCore.NullDeref.combined_safe_needs_null_safe`); (b) `state.pointers` is never mutated, so the binding stays `may_be_null = true` and `Derived(Borrowed)` for every custody rule (`q_free(buf)` remains refused); and (c) tracked (`!targets.is_empty()`), `Exact`, `Interior`, `Mixed`, known (`!unknown`), widened (`state.widened`), and rule-83 `null_on_path` bindings are all excluded.
- **Rule 120b (read-only string-literal formal fallback):** A C string literal (`__qcore_literal__`) is a static-storage array (C11 §6.4.5p6) carrying no resource identity. Assigning a string literal to a single-level object-pointer formal `F` whose every reference in the function is `NullTest`, `Dereference`, or `LiteralRebind` (never `CallArgument`, `Return`, `Write`, `Address`, `CopyToLocal`, `InitLocal`, `NonLiteralRebind`, or `Other`) cannot create, transfer, release, or hide any custody obligation. Requiring `!state.pointers.contains_key(destination)` on the incoming abstract state guarantees that any live tracked pointer or W4-bound formal never takes the arm and retains its `Leak` accusation or refusal. Because `CallArgument` is withheld, no existing pinned test in `ag2_unresolved_alias.rs` changes.

## Lean parity (`QCore.DerivedNullPremiseAndLiteralFallback`)

All 13 theorems audited in `proof/AuditDerivedNullPremiseAndLiteralFallback.lean` (no placeholders, no project axioms):

- `relied_on_derived_borrowed_premise_is_listed`
- `tracked_binding_is_never_premised`
- `non_borrowed_derived_or_mixed_is_never_premised`
- `widened_known_or_null_joined_is_never_premised`
- `identity_agrees_with_rule_14n`
- `premised_vectors_hold`
- `non_readonly_use_withholds_fallback`
- `ambiguous_literal_withholds_fallback`
- `literal_fallback_requires_literal_rebind`
- `literal_fallback_changes_no_obligation`
- `bound_destination_keeps_old_transfer`
- `unbound_admitted_fallback_leaves_unbound_and_silent`
- `fallback_use_vectors_hold`

## Target function movement (Fluent Bit `1a9b0d532`)

Measured with `quirin-audit current` over `private/probe-base/selection.json` (`src/flb_input_chunk.c`, `src/flb_storage.c`) with `contract/profiles/fluent-bit/library-providers.json` and `--function-linker`:

| Function | File | Base (`6ac9abc02`) | After (`bf3c7153d`) | Notes |
|---|---|---|---|---|
| `flb_input_chunk_get_event_type` | `src/flb_input_chunk.c` | `Unknown` (5× `UnknownAlias { variable: "buf" }`) | **`Safe`** | Rule 120a discharges `buf[2]` under recorded `null-deref` premises |
| `sanitize_name_component` | `src/flb_storage.c` | `Unknown` (1× `UnknownAlias { variable: "__qcore_literal__" }`) | **`Safe`** | Rule 120b admits `if (!in) in = "no-tag";` on unbound read-only formal `in` |
| All other 84 functions in the two files | both | `24 Safe / 60 Unknown` | `24 Safe / 60 Unknown` | 0 regressions; remaining 60 Unknowns belong to other blockers/cards (e.g. `cio_stats_get` R135-1, `get_input_chunk_source_name` R135-3, `flb_input_chunk_has_overlimit_routes` / `generate_chunk_name` R135-5, `cio_options.log_cb` member-facts pre-pass) |

- Base probe: `private/probe-base/diag.json` (`Safe=24 Pending=0 Unknown=62 Unsafe=0`; receipt `private/gate-slot/20261210T051027Z-376884-audit.json`, exit 0).
- Post-change probe: `private/probe-after/diag.json` (`Safe=26 Pending=0 Unknown=60 Unsafe=0`; receipt `private/gate-slot/20261210T054728Z-763790-audit.json`, exit 0).

## Tests added

- Unit tests in `crates/qcore-c-gateway/src/derived_null_premise_literal.rs`: `premised_vectors_hold_and_match_lean`, `fallback_use_vectors_hold_and_match_lean`, `transfer_guard_rejects_bound_destination_or_source`.
- Integration tests in `crates/qcore-c-gateway/tests/null_premise_custody.rs`:
  - Positive: `target_free_derived_borrowed_deref_rests_on_a_named_premise` (`cio_meta_read`-shaped `resource_out_derived` + direct `resource_return_borrowed_from(..., nullable)`).
  - Negative: `derived_borrowed_premise_refuses_tracked_non_borrowed_mixed_null_join_and_free` (tracked `Derived(Borrowed)`, `Derived(Exact)`, `Derived(Interior)`, `Derivation::Mixed`, rule-83 literal-`NULL` join, `q_free(buf)`).
- Integration tests in `crates/qcore-c-gateway/tests/ag2_unresolved_alias.rs`:
  - Positive + negative: `a_readonly_literal_fallback_formal_is_admitted_under_rule_120` (reduced `sanitize_name_component`, simple read-only formal fallback; negatives: returned formal, formal passed to `x_free` after reachable fallback, formal overwritten by live `x_fresh` then literal accusing `Leak`, address-taken formal `&s`, stepped formal `s++`).

## Gate table (ran on tree `bf3c7153d`)

| Check | Command | Exit | Counts / Result | Log / Receipt |
|---|---|---:|---|---|
| Scoped card gate (`gate_scope.py`) | `sh .../env.sh python3 scripts/gate_scope.py --base 6ac9abc02 --out private/gate` | 0 | 8/8 steps passed (`submodules`: 1; `fmt`: ok; `clippy`: ok; `rust-suite`: 739 units, 10936 passed, 0 failed, 25 ignored; `reevaluation_probe`: ok; `reevaluation_followup`: ok; `lean`: 596 audits; `python`: 861 passed, 0 skipped) | `private/gate/gate.json` |
| Targeted rule-120 integration tests | `cargo test -p qcore-c-gateway --test ag2_unresolved_alias --test null_premise_custody --test untracked_base_null_join` | 0 | 15 + 5 + 4 passed, 0 failed | `private/gate-slot/20261210T052259Z-456845-build.json` |
| Targeted rule-120 unit tests | `cargo test -p qcore-c-gateway --lib derived_null_premise_literal` | 0 | 3 passed, 0 failed | inline |
| Windows-target Clippy | `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261210T054753Z-763915-build.json` |
| LLP64 fixture scan | `python3 .../llp64_fixture_scan.py crates/qcore-c-gateway/tests/null_premise_custody.rs crates/qcore-c-gateway/tests/ag2_unresolved_alias.rs` | 0 | 0 counted, 6 found | inline |

## Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_transfer.rs` (overlaps `R135-2` in a separate region; R135-4 adds one 19-line `Alias` arm right after rule 62's hook).
- `crates/qcore-c-gateway/src/lib.rs` (one `pub mod derived_null_premise_literal;` declaration).
- Generated files (`docs/agents/gateway.md`, `docs/agents/README.md`, `proof/QCore.lean`, `docs/reports/INDEX.md`): resolve by rerunning `gen_rule_docs.py`, `gen_lean_roots.py`, and `build_docs_index.py`.

## Follow-ups

- Full live-route measurement (`fluent-bit-system`, `eight-home`, `twelve-home`) on the merged `integrate/r135` tip is left to the integrator.
- Rule 120b currently withholds `CallArgument` on formal literal fallbacks (`x_size w(const char *s) { s = "a"; return x_len(s); }`) to avoid any interaction with W4's non-null retry on custody-taking calls; if a future corpus target needs `Borrowed`-only call arguments on a literal-fallback formal, that can be gated on declared `Borrowed` positions in a follow-up rule.
