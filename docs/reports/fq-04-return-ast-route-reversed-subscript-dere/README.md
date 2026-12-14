# FQ-04 (`RETURN-AST-ROUTE-REVERSED-SUBSCRIPT-DEREF`): `return n[q[0]];` is admitted by family S's untracked branch, not an older Clang-AST route

Card **FQ-04** (`RETURN-AST-ROUTE-REVERSED-SUBSCRIPT-DEREF`, base `56f0bf31b`,
measured tip `b9ed4674b`; commits `2c4be3a8e`, `b9ed4674b`).

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## 1. Admitting route and root cause

`RETURN-FAMILY-UNTRACKED-REVERSED-SUBSCRIPT` (rule 74y,
[source report](../archive/gateway-and-clang/return-family-untracked-reversed-subscript/README.md))
observed `long w(long **q, long n) { return n[q[0]]; }` `Safe` at its base and
tip and conjectured that an older typed (Clang-AST) route admitted it before
family S was asked, because rule 74y's unit test pinned `n [ q [ 0 ] ]` as
refused.

Tracing `Parser::return_statement` (`crates/qcore-c-gateway/src/legacy_c.rs`),
`Parser::return_expression_instruction`
(`crates/qcore-c-gateway/src/legacy_return_routes.rs`), and the Clang JSON AST
for `long w(long **q, long n) { return n[q[0]]; }` shows:

1. **No older route admits `return n[q[0]];`.**
   - `supported_expression` (`legacy_condition_routes.rs:79`) refuses `[` in
     both `supported_neutral_expression` and `neutral_position`.
   - `return_call_instruction`, B01 (`direct_member_read == 0`), and
     `lowers_refused_whole_call` all decline.
2. **No Clang-AST route admits `return n[q[0]];`.**
   - In Clang's JSON AST (`clang -Xclang -ast-dump=json`), `ArraySubscriptExpr`
     emits `inner` in source order `[LHS, RHS]`, so `inner[0]` is `n` (`long`)
     and `inner[1]` is `q[0]` (`long *`).
   - `typed_return_instruction` (`typed_access_path.rs:1900`) checks
     `if pair.len() != 2 || !self.scalar(&pair[1]) { return None; }`, which
     refuses `n[q[0]]` because `pair[1]` has pointer type `long *`.
   - The return fallbacks (`elaborated_return`: `holds_value_form == false`;
     `scalar_return_value`: `typed_access` requires `types.scalar_element("n")`)
     also decline.
3. **The admitting route is family S itself
   (`legacy_return_family.rs::scalar_read` via
   `Parser::return_family_instruction`), in its untracked branch.**
   - Rule 74y's unit test (`tests/unit/legacy_return_family_untracked_reversed_subscript.rs`)
     hardcoded `Names::untracked("q") = false` (may-bind), where rule 74y's
     `inside_undecided_subscript` refuses `n [ q [ 0 ] ]`.
   - End to end, `protected_resource_formals_under` (`legacy_c.rs:5125`)
     conservatively inserts a formal `f` into `protected_formals` whenever
     `* f` appears in the body (to catch `*formal = ...` out-parameter writes).
     In `long w(long **q, long n) { return n[*q]; }`, `* q` puts `q` in
     `protected_formals` (`never_bound("q") == false`), sending `q` to family
     S's may-bind branch where `inside_undecided_subscript` refuses it.
   - In `long w(long **q, long n) { return n[q[0]]; }`, `* q` does not appear
     in the body, so `q` is not in `protected_formals` and is never assigned,
     address-taken, or passed to a custody-taking call (`never_bound("q") ==
     true`). Family S therefore takes the untracked branch for both `n` and `q`,
     emitting `IndirectScalarAccess` with `q` among its `bases`.
     Because `q` is an unbound formal, transfer discharges the read as `Safe`
     under the same premises as `q[0][n]`.
   - Bound at unit level by
     `an_untracked_subscripted_root_inside_scalar_brackets_is_a_base`
     (`tests/unit/legacy_return_family_untracked_reversed_subscript.rs`): with
     an untracked root the reader gives `n [ p [ 0 ] ]` bases `["p"]`, equal to
     `p [ 0 ] [ n ]`; `0 [ p [ 0 ] ]` and `n [ 0 [ p ] ]` also carry `p`, while
     the may-bind `n [ q [ 0 ] ]` still refuses.

## 2. Soundness and custody check

No `crates/*/src/` code change is required. Family S's reading of `n[q[0]]`
already preserves every custody and null-dereference obligation, matching the
C11-equivalent non-reversed form `q[0][n]` (`C11 6.5.2.1p2`):

| Case | Body (`w`) | Verdict | Diagnostics | Why |
|---|---|---|---|---|
| Untracked formal reversed | `return n[q[0]];`, `0[q[0]]`, `n[q[0] + 1]`, `n[0[q]]` | `Safe` | `[]` | `never_bound("q") == true` (C02-P premises 3 & 4); `q` is in `bases`, same obligations as `q[0][n]` |
| Untracked formal normal control | `return q[0][n];` | `Safe` | `[]` | Family S untracked branch (`bases: ["q"]`) |
| Null untracked `q` | `long **q = 0; return n[q[0]];` / `n[0[q]]` / `q[0][n]` | `Unknown` | `["unknown_alias:q"]` | `q` is in `bases`, caught by transfer |
| Local scalar `n = 0` | `long n = 0; return n[q[0]];` | `Unknown` | `["unknown_alias:n"]` | `n` is conservatively in `bases` (fail-closed) |
| Protected formal `*q` | `return n[*q];` | `Unknown` | return refusal | `*q` puts `q` in `protected_formals` -> may-bind -> rule 74y refuses |
| Protected formal freed on branch | `if (n > 10) { k_free(q); return 0; } return n[q[0]];` | `Unknown` | `unknown_alias:q` + return refusal | `k_free(q)` puts `q` in `protected_formals` -> may-bind -> rule 74y refuses |
| May-bind freed local `q` | `long **q = k_alloc(8); if (!q) return 0; k_free(q); return 0[q[0]];` | `Unknown` | return refusal | `q` is risky -> may-bind -> rule 74y refuses (same as `q[0][0]`) |
| Written `q[0]` / braced array | `q[0] = 0;`, `q[0] = p; k_free(p);`, `long *a[2] = { p, 0 };` | `Unknown` | store / initializer refusal | Statement classifier refuses before `return` |
| Freed slot `q[0]` | `k_free(q[0]); return n[q[0]];` and `q[0][n]` | `Unknown` | indirect access outside projection + return refusal | identical on both spellings |
| Slot copied out and freed | `long *p = q[0]; k_free(p); return n[q[0]];` and `q[0][n]` | `Unknown` | `unknown_alias:p` | identical on both spellings |
| Local freed through `&p` | `long **q = &p; k_free(p); return n[q[0]];` and `q[0][n]` | `Unknown` | `unknown_alias:p`, assignment + return refusals | identical on both spellings |

So the reading knows which operand is the pointer only in the conservative
sense that every root of the expression is a base, and the custody of `q[0]`
is decided before the return: any statement that frees, writes, aliases or
copies the slot refuses or leaves the alias unknown, on the reversed and the
non-reversed spelling alike. No measured case puts `n[q[0]]` above `q[0][n]`.

## 3. Changes (file by file)

- `crates/qcore-c-gateway/tests/return_reversed_subscript_deref.rs`: new locked
  end-to-end integration test suite (22 cases covering untracked formal, null
  untracked `q`, local scalar `n = 0`, protected/may-bind `q` refusals,
  written-slot and braced-initializer refusals, three `q[0]` custody
  counterexamples, and `q[0][n]` controls). Uses
  `__SIZE_TYPE__` per `docs/development/windows-types.md` (`llp64_fixture_scan`:
  0 counted).
- `crates/qcore-c-gateway/tests/locks/return_reversed_subscript_deref.verdicts.lock`:
  canonical verdict lock generated by `scripts/gateway_verdicts.py sync --suite
  return_reversed_subscript_deref` (22 cases).
- `crates/qcore-c-gateway/tests/unit/legacy_return_family_untracked_reversed_subscript.rs`:
  one added unit test (above); no existing pin changed.
- `docs/reports/fq-04-return-ast-route-reversed-subscript-dere/README.md`,
  `integration-amendments.json`: card report and amendments.

No pinned verdict moved: every existing lock and pin is unchanged; the new
lock only adds cases.

No file under `crates/*/src/`, `compiler/src/`, `proof/`, or `providers/` was
changed.

## 4. Lean

No Lean module or theorem was added or changed (no semantic or gateway-source
change). `QCore.ReturnFamilyUntrackedReversedSubscript` already models rule
74y's untracked and may-bind readings, including
`an_inside_pointer_is_never_missed`, which is the property this card observes
end to end. Audit count: see section 7.

## 5. Findings and follow-ups

- **Retired:** `RETURN-AST-ROUTE-REVERSED-SUBSCRIPT-DEREF` (discharged by this
  card).
- **Registered (out of scope):** `ELABORATION-PATH-REVERSED-SUBSCRIPT`. While
  inspecting Clang-AST `ArraySubscriptExpr` handling, we observed that
  `crates/qcore-c-gateway/src/elaboration.rs:2034` (`path_place`) unconditionally
  sets `cursor = children(cursor).first()` without checking whether `inner[0]`
  is the pointer or the integer, so a reversed subscript's place would be
  rooted at the integer operand and miss the pointer. Plain
  `return n[q[0]];` never reaches the elaborator (`holds_value_form == false`),
  and top-level `path()` also consults `context.place()` ->
  `typed_access_path::path` (which checks `self.scalar(&pair[1])`), but
  `path_place` is also called on `address_reads` (`elaboration.rs:1093`). Left
  unfixed per card scope and registered in `integration-amendments.json`.

## 6. Files likely to conflict

- `docs/reports/INDEX.md` (generated; the integrator regenerates it).
- `crates/qcore-c-gateway/tests/unit/legacy_return_family_untracked_reversed_subscript.rs`
  (one test appended at the end).
- No source, rule, contract or Lean file is touched.

## 7. Gate and checks

Scoped card gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 56f0bf31b --out private/gate-2` at head `865ae761f` (logs in this
worktree's `private/gate-2/`). Its Python step failed only on
`test_real_repository_passes_hygiene_and_index_checks` (stale
`docs/reports/INDEX.md`, because the report was new); the index was then
regenerated and committed, and `python3 -m unittest discover -s scripts/tests`
was rerun on the committed tree.

| step | exit | result |
|---|---:|---|
| submodules | 0 | 1 submodule |
| `cargo fmt --all -- --check` | 0 | |
| scoped Clippy (6 targets, `-D warnings`) | 0 | |
| `run_test_binaries.py` (rust-suite) | 0 | 13 units; 1,836 passed, 0 failed, 2 ignored |
| python (gate run) | 1 | 922 tests, 1 failure: stale `docs/reports/INDEX.md` |
| python (rerun after index commit) | 0 | 922 tests, 0 failures, 0 skipped (at `b215e8da1`) |
| `gate_slot.py lean -- check_lean_audits.py` | 0 | 652 audits |
| Windows Clippy, `-p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -D warnings` | 0 | |
| LLP64 fixture scan over changed tests | 0 | 0 counted, 80 found |
| `apply_amendments.py --check` | 0 | retire 1, register 1 |
| `check_report_hygiene.py` | 0 | |
