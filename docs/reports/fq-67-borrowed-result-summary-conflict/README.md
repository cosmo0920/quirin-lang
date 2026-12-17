# FQ-67: BORROWED-RESULT-SUMMARY-CONFLICT

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `f1d65b9b5`, branch `card/fq-67-borrowed-result-summary-conflict`.
Follow-up `BORROWED-RESULT-SUMMARY-CONFLICT` (source
[w45-callee-cascade-residual-r3](../archive/waves-40-47/w45-callee-cascade-residual-r3/README.md);
triage FT-3 Batch O, effort S, area gateway, no `depends_on`).

## Increment paragraph

**FQ-67 BORROWED-RESULT-SUMMARY-CONFLICT** (2026-12-17; base `f1d65b9b5`). A declared parent-borrowed result over a body whose ordinary W4 summary is neutral (a member read carries no custody) turned the body's own row `Unknown` with a `SummaryConflict`: W4 compared the declaration with the R135-3 suppression of rule 36, not with the body, while card FQ-56 had already made the mode gate read the validated derived-result route for the same pair. The defining row's conflict is now decided against that same compared summary (`summary_conflicts`), still an equality with nullability included, so it clears exactly when the route states the declared `Derived` result itself; and rule 119 gains a fourth Clang-confirmed shape, `base->field + K` for a decimal literal `K` (`MemberOffset`, classified as `Member1`), so the route publishes the borrowed result rule 13a admits for ChunkIO's `cio_file_hash` (`return (cf->map + 2);`), now declared `resource_return_borrowed_from(cf, nullable)` in `chunkio/chunk_residency.qv` and pinned at five revisions. Lean `QCore.DeclaredModeAgreement.summaryConflict` with `a_cleared_conflict_is_the_matching_derived_arm`, `a_duty_contradiction_always_conflicts` and `no_conflict_means_no_withdrawal`, tied to Rust by `the_conflict_checksum_is_pinned` (290043), and `QCore.DerivedMemberReturn.member_offset_classifies_as_member1` with three offset refusals; 693 Lean audits pass. One pinned expectation moves, as intended: `flb_output_name`'s own row in `retry_lifetime` `Unknown` (`SummaryConflict`) → `Safe`. On `quirin-audit current` at Fluent Bit `da48bebb` over the five defining and calling units (221 rows) one row moves: `cio_chunk_hash` Unknown → Safe, now resolving the declared `cio_file_hash`; nothing moves towards non-Safe. ([report](../../reports/fq-67-borrowed-result-summary-conflict/README.md))

## 1. The follow-up, re-verified at base

The entry: `cio_file_hash(cf)` (`return (cf->map + 2);`) declared
`resource_return_borrowed_from(cf, nullable)` moved its own row
Safe → Unknown, because W4's ordinary summary is `{[Borrowed], None}` and
`derive_custody_summaries` reports any difference from the declaration as a
`SummaryConflict`. Both halves of its DISCHARGE still held at `f1d65b9b5`:

* **The defining row.** Card FQ-56 (landed) made the *mode gate* compare a
  declared `Derived` result over an ordinary `None` against the validated
  derived-result route (`compared_summary`,
  `legacy_summary::derived_result_refinement`), so callers keep a faithful
  declaration. It left W4's own conflict alone ("the defining function keeps
  its `SummaryConflict`", FQ-56 §3a). Measured at base with a held-out
  fixture: `char *m_hash(struct m_file *ins) { if (ins->name) return
  ins->name; return ins->map; }` under the same declaration has its own row
  `Unknown` with that one `SummaryConflict` while its caller is `Safe`; the
  pinned `retry_lifetime` test asserted exactly this for `flb_output_name`.
* **The offset.** Rule 119's three Clang-confirmed shapes (`base->field`,
  `base->f1->f2`, `&base->field`) do not include `base->field + K`, so the
  route publishes nothing for `cio_file_hash` and FQ-56's comparison cannot
  help it: at base the fixture `return (ins->map + 2);` gives own row
  `Unknown` (`SummaryConflict`) and caller `Unknown`
  (`mode-refinement-contradiction`).

So this card does both halves the DISCHARGE names: the derived-result
inference publishes the borrowed result rule 13a admits (a), and the
declaration is compared with that validated result rather than with the less
precise neutral summary (b, in the form FQ-56 already proved sound for the
mode gate). It then declares `cio_file_hash` and measures.

## 2. What changed

**This is a behaviour change under `crates/*/src`.** It can move a row
towards `Safe` only where a validated derivation states the declared custody
exactly (§3), and it moves nothing towards `Safe` otherwise.

- `crates/qcore-c-gateway/src/legacy_declared_modes.rs`:
  `summary_conflicts(declared, derived, alternative)` — the defining row's
  conflict decision: `declared.custody_projection() !=
  compared_summary(declared, derived, alternative).custody_projection()`.
  Still an **equality**, nullability included; it differs from W4's old test
  on the declared-`Derived`-over-ordinary-`None` arm only.
  `conflict_alternative(...)` consults the route on that arm only, never for a
  self-dependent record (U7), under `contract_dependencies::unrecorded`, as the
  mode gate's `refined_summary` does. Re-exported from `legacy_c`.
- `crates/qcore-c-gateway/src/legacy_summary.rs` (`derive_custody_summaries`,
  the ordinary-summary arm): a declaration whose custody projection differs
  from the ordinary summary records the conflict only when
  `summary_conflicts` holds; otherwise the unit's inferred summary is the
  compared one (equal to the declaration's custody projection), so rule 13g
  records `W4` evidence and `records()` publishes the declaration's own
  custody rather than the neutral reading. The R135-3 guard in
  `infer_validated_summary` (a declared `None` is never overridden) is
  unchanged. The recursive-component test is the U7 one
  (`planned.is_recursive() && component has a declaration`).
- `crates/qcore-c-gateway/src/derived_member_return.rs` (rule 119): a fourth
  shape `MemberOffset`, `base->field + K` with `K` a bare decimal literal.
  Lexically `[base, -, >, field, +, K]` (outer parentheses stripped); the
  Clang AST must show a pointer-typed `BinaryOperator("+")` whose left operand
  is exactly the `Member1` shape (non-union `->` member, pointer or decayed
  fixed-size scalar array, of the named base) and whose right operand is an
  `IntegerLiteral`. It classifies exactly as `Member1`. The new enum variant
  is appended (serialized names unchanged); the local-assignment route of
  `legacy_classify.rs` still matches `Member1` only. Unit test
  `parses_a_literal_member_offset_and_refuses_others` (variable, suffixed,
  negative, subtracted, reversed, two-hop, address-of and chained offsets
  refused).
- `providers/qcore-provider-chunkio/contracts/chunkio/chunk_residency.qv`:
  declares `cio_file_hash(cf)` `resource_borrowed(cf)` +
  `resource_return_borrowed_from(cf, nullable)`, read at `da48bebb`
  (`lib/chunkio/src/cio_file.c:1651-1654`; the body is byte-identical at
  `046accf6`, `1a9b0d532`, `26af7778`, `66910c10`). `providers/contracts.py
  sync` regenerated `contract-inventory.lock` (15 declarations / 59 clauses,
  was 14 / 56) and `contracts.json`; `quirin-audit pin --crate
  qcore-provider-chunkio --function cio_file_hash` at the five revisions
  (a `git clone --shared` scratch clone, checked out per revision) added one
  `contracts.lock` entry (53 → 54 pinned). `sync` and `check` then exit 0.
- `proof/QCore/DeclaredModeAgreement.lean`, `proof/QCore/DerivedMemberReturn.lean`
  and their audits (§3).
- Tests: `crates/qcore-c-gateway/tests/borrowed_result_summary_conflict.rs`
  (new, §4) with its verdict lock
  `tests/locks/borrowed_result_summary_conflict.verdicts.lock` (16 rows:
  each control's defining row and caller); `tests/retry_lifetime.rs`
  re-pinned (§5) and, because a pinned verdict of an allowlisted suite moved,
  **migrated to a verdict lock** as docs/agents/validation.md requires:
  `verdict_lock_matches` replays all 28 tests and records every analysed row
  (`tests/locks/retry_lifetime.verdicts.lock`, 51 rows: 25 Safe, 15 Unknown,
  11 Unsafe), the module's tests became `pub(super)`, and `retry_lifetime`
  left `LEGACY_UNLOCKED_GATEWAY_TESTS` in `scripts/gateway_verdicts.py`.
  Inline assertions unchanged except the re-pin;
  `tests/fixtures/adversarial_never_safe.json` +2 cases and
  `tests/support/rule_entry_points.rs` (rule 119's entry lists them).
- Records: `docs/agents/rules/8.md` and `119.md` amendments (regenerated into
  `docs/agents/gateway.md`), and the C04.1 mode-gate paragraph of
  `docs/QCORE_CONTRACT_SPEC_r0_3.md`.

## 3. Lean parity

`QCore.DeclaredModeAgreement` (14 new audited items):

- `summaryConflict d s a := !decide (compared d s a = d)` — the Rust
  `summary_conflicts`.
- `compared_none`, `summaryConflict_without_alternative`: without a route
  result the decision is W4's unrefined equality.
- `an_equal_summary_never_conflicts`.
- `a_cleared_conflict_is_the_matching_derived_arm`: if `s ≠ d` and the
  conflict is cleared, then `s.result = absent`, `s.parameters =
  d.parameters`, and `d.result = derived p e n c` with the route's result
  exactly `some (derived p e n c)` — same base, extent, nullability and
  `const` mark. Absence of a route result is never agreement.
- `a_duty_contradiction_always_conflicts`: a duty contradiction conflicts
  whatever the route says.
- `no_conflict_means_no_withdrawal`: a row without a conflict is one whose
  declaration the mode gate keeps (the two decisions agree).
- `the_borrowed_offset_accessor_row_is_cleared` (non-vacuity, `cio_file_hash`;
  also that a `nonnull` declaration over the route's nullable result keeps
  its conflict).
- `the_conflict_domain_is_the_size_it_claims` (810) and
  `the_conflict_checksum_is_pinned` (290043), the two-sided tie: the Rust test
  `the_conflict_domain_checksum_matches_the_lean_decision` computes the same
  checksum from `summary_conflicts` over the same (declared, ordinary,
  alternative) domain in the same order, and asserts the four facts above
  row by row.

`QCore.DerivedMemberReturn` (5 new audited theorems): `memberOffset` in
`MemberReturnKind` and `confirmsOffsetAst`;
`offset_confirmation_needs_member_confirmation`,
`non_literal_offset_refused`, `non_addition_offset_refused`,
`ordinary_cfg_refuses_member_offset` and
`member_offset_classifies_as_member1` (every refusal of `member1` — tracked
allocation, null join, unclean base — is a refusal of the offset). The
existing universally quantified theorems (`tracked_allocation_never_clean`,
`null_joined_refused`, `published_summary_is_borrowed_never_owned`) now cover
the new constructor. That module has no decision vectors; the Rust/Lean
correspondence of the AST predicate is premise 28, by review, as for its
three older shapes. No `sorry`, no project axiom; 693 Lean audits pass.

## 4. Controls (`tests/borrowed_result_summary_conflict.rs`)

Held-out `m_*` family, analysed through Clang (`analyze_unrestricted_c11`).
Base and tip measured with the same probe (`private/fq67/probe-{base,tip}.log`):

| control | body | base own / caller | tip own / caller |
|---|---|---|---|
| literal offset (the `cio_file_hash` shape) | `return (ins->map + 2);` and without parentheses | Unknown (`SummaryConflict`) / Unknown (withdrawn) | **Safe / Safe** |
| offset of a decayed scalar array | `return ins->buf + 4;` | Unknown (no conflict; not lowered) / Safe | **Safe / Safe** |
| member reads (FQ-56's accessor) | `if (ins->name) return ins->name; return ins->map;` | Unknown (`SummaryConflict`) / Safe | **Safe / Safe** |
| NULL-only body | `(void) ins; return 0;` | Unknown (`SummaryConflict`) / Unknown (withdrawn) | same |
| `nonnull` declaration over the nullable route | `return (ins->map + 2);` | Unknown (`SummaryConflict`) / Unknown (withdrawn) | Unknown (`SummaryConflict`) / Safe (see §7) |
| fresh allocation plus offset | `c = m_alloc(8); ... return c + 2;` | Unsafe / Unknown | same (never `Safe`) |
| undeclared offset accessor | `return (ins->map + 2);` | Safe / Safe | same |

Plus the checksum test (§3). The adversarial corpus gains two never-`Safe`
cases under rule 119: `member-offset-result-released` (a caller releasing an
offset accessor's result) and `member-offset-multi-formal-join-released` (the
accessor joins two formals before the offset); both are refused (6/6 corpus
tests pass).

## 5. Verdict movement

**Pinned expectations.** One moved, in the intended direction, re-pinned in
the implementation commit: `retry_lifetime::retry_lifecycle_contracts::
the_task_helpers_and_the_name_accessor_hold_and_their_caller_resolves`
asserted that `flb_output_name`'s own row is `Unknown` with exactly one
`SummaryConflict` ("the W4 summary cannot state a derived result"). That is
this follow-up's defect; the row is now `Safe` with no diagnostic, justified
by `a_cleared_conflict_is_the_matching_derived_arm` (the route states the
declared `Derived(ins, Borrowed, nullable)` exactly). Its caller stays `Safe`.
Every other `qcore-c-gateway` test passed unchanged before the re-pin (368
test binaries, one failure: this one).

**Production.** `quirin-audit current --selection` at Fluent Bit `da48bebb`
(a checkout prepared under this worktree's `private/fb-da48bebb`, read only)
over the five units that define `cio_file_hash` and `flb_input_name`/
`flb_output_name`/`flb_filter_name` and call `cio_file_hash`
([selection](evidence/selection.json)), with the opt-in provider selection of
each side's own `git archive` tree and its checkers
(`providers/package.py checkers`, exit 0 on both), one audit slot, release
binaries built at base (`f1d65b9b5`, sha256 `4f3afda6…`) and at the
implementation commit (`80c982b71`, sha256 `c1c446b0…`)
([run.sh](scripts/run.sh), [rows.py](scripts/rows.py), [rows](evidence/rows.txt)):

| run | started / finished (UTC) | exit | Safe / Unknown (221 rows) |
|---|---|---:|---|
| base | 06:06:57 / 06:40:17 | 0 | 74 / 147 |
| tip | 06:43:40 / 08:10:05 (queued ~75 min) | 0 | 75 / 146 |

**One row moved: `cio_chunk_hash` (`cio_chunk.c`) Unknown → Safe.** Its one
base diagnostic was "call to uncontracted function `cio_file_hash`"
(`return cio_file_hash(ch->backend);`); it now resolves through the new
declaration. Attribution: the declaration this card adds, which the card that
registered the follow-up withdrew because the defining row regressed. The
`Safe` rests on that declared assumption across units (the declaration is
validated in its own unit only); within `cio_file.c` the defining row of
`cio_file_hash` is `Safe` at base (undeclared, inferred) and stays `Safe`
under the declaration with no `SummaryConflict`, which is exactly the
regression the follow-up recorded, now absent. `flb_input_name`,
`flb_output_name` and `flb_filter_name` are `Safe` on both sides in this
route (FQ-56 measured the same for the first two at `26af7778`); the
fixture-level conflict this card removes did not surface on these production
rows, so their production movement is none. No row moved towards
non-`Safe`, and no row moved that the card does not explain.

## 6. What stays open

Nothing of `BORROWED-RESULT-SUMMARY-CONFLICT`: both halves of its DISCHARGE
are implemented and `cio_file_hash` is declared and measured. It is retired.

No new follow-up is registered.

## 7. Findings

- **The defining row of every faithful declared accessor was `Unknown`.**
  Not only `cio_file_hash`: any declared `Derived` result whose ordinary W4
  summary is `None` (a member read carries no custody) reported a
  `SummaryConflict` on its own row, even after FQ-56 admitted its callers.
  `flb_output_name`'s pinned test recorded it as expected behaviour.
- **A `nonnull` declaration over a nullable route now admits its callers.**
  At base the route published nothing for an offset, so the mode gate
  withdrew such a declaration on the refinement arm. With the route
  publishing `Derived(…, nullable)`, the difference is a nullability-only
  refinement, which FQ-56's gate deliberately does not withdraw (it keeps the
  `SummaryConflict` as its only report, constraint 8). The defining row stays
  `Unknown`. This is FQ-56's stated design, not a change of it; no production
  declaration has this shape (`cio_file_hash` is declared `nullable`).
- **Two base failures in the rust suite, outside this card.** Base
  `f1d65b9b5` ("admit CCompilerDialect::C99") admits `-std=c99` but left two
  tests expecting its refusal: `qcore-audit::test::clang_gap_flags::
  i01_dialects_outside_the_seven_are_refused` (`-std=c99` in the refused
  list) and `qcore-audit` lib `no_build::tests::
  unknown_flags_repeats_and_bad_settings_refuse` (`AssumedConfiguration::new`
  with `c99` expected to be an error). This card touches no `qcore-audit`
  file. Not fixed here (scope); the integrator should land the base fix.
- **Incident, cleaned up.** Running `quirin-audit prepare` without arguments
  to read its usage started a default prepare that cloned Fluent Bit
  `11b1abf9` into the primary checkout's `build/cycle19/` (created by that
  command at 14:54 JST; `build/` did not exist before). The tree was removed
  at once (`build/` no longer exists); the Fluent Bit checkout was only read
  (`git status` clean). The measurement checkout was then prepared under this
  worktree's `private/fb-da48bebb`.

## 8. Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_summary.rs` (the ordinary-summary arm of
  `derive_custody_summaries`), `legacy_declared_modes.rs`,
  `derived_member_return.rs`, `legacy_c.rs` (one re-export line).
- `proof/QCore/DeclaredModeAgreement.lean` and
  `proof/AuditDeclaredModeAgreement.lean` (appended at the end),
  `proof/QCore/DerivedMemberReturn.lean`, `proof/AuditDerivedMemberReturn.lean`.
- `providers/qcore-provider-chunkio/{contracts.lock,contract-inventory.lock,contracts.json}`
  and `chunk_residency.qv`: any chunkio contract card; on a conflict rerun
  `providers/contracts.py sync` and the pin.
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` and
  `tests/support/rule_entry_points.rs` (appended entries).
- `docs/agents/rules/8.md`, `119.md` and the generated `docs/agents/gateway.md`;
  `docs/QCORE_CONTRACT_SPEC_r0_3.md` C04.1.

## 9. Gates

Logs are under this worktree's `private/`.

| Command | Exit | Counts / log |
|---|---|---|
| `env.sh python3 scripts/gate_scope.py --base f1d65b9b5 --out private/gate3` at `d5035b8dd` (scoped) | stopped | fmt, clippy, provider fmt/clippy/package build, Lean (changed modules) 0; Python 938 tests OK; **rust suite 802 units, 11,528 passed, 2 failed, 27 ignored** (exit 101; the two failures are base defects, §7); provider test queued about an hour behind the audit lane and **did not run**, so the gate was stopped there; `private/gate3/` |
| same, `private/gate` at `5510f43fc`, then `private/gate2` at `40fc83058` | stopped | Python: the new suite had no verdict lock (fixed in `40fc83058`), then `retry_lifetime` needed migration (fixed in `d5035b8dd`); each stopped before its rust suite ran |
| `env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 693 Lean audits passed; `private/fq67/lean-audits.log` |
| `gate_lean.py` for `QCore.DeclaredModeAgreement`, `QCore.DerivedMemberReturn` and their audits | 0 | 2 built, 2 audits; `private/fq67/lean1.log` |
| `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | `private/fq67/clippy-win.log` |
| `cargo test -p qcore-c-gateway --no-fail-fast` (before the re-pin) | 101 | 368 targets ok, 1 failure: the re-pinned `retry_lifetime` row (§5); `/tmp/…/gw-suite.log` |
| `cargo test -p qcore-c-gateway --test adversarial_never_safe --test retry_lifetime --test borrowed_result_summary_conflict --test loader_abi_modes` | 0 | 6 + 30 + 9 + 28 passed (after migration); `private/fq67/targeted2.log` |
| `python3 scripts/gateway_verdicts.py sync --suite borrowed_result_summary_conflict --rule 119`, `--suite retry_lifetime --rule 8`; `check --base f1d65b9b5` | 0 / 0 / 0 | 16 and 51 cases; 57 locks, 346 gateway tests |
| `providers/contracts.py sync` (before the pin / after) and `check` | 1 / 0 / 0 | `cio_file_hash` not pinned (expected), then clean; `private/fq67/sync2.log`, `contracts-check.log` |
| `quirin-audit pin --crate qcore-provider-chunkio --function cio_file_hash` at 046accf6, 1a9b0d532, 26af7778, 66910c10, da48bebb | 0 each | 54 pinned; `private/fq67/pin-*.log` |
| `cargo test --manifest-path providers/qcore-provider-chunkio/Cargo.toml` | 0 | `private/fq67/provider-chunkio.log` |
| `quirin-audit current --selection` base / tip (§5) | 0 / 0 | `private/fq67/run-{base,tip}/` |
| LLP64 fixture scan over the changed fixtures | 0 | 0 counted; `private/fq67/llp64.log` |
| `apply_amendments.py --check`; `check_report_hygiene.py`; `build_docs_index.py` | 0 / 0 / 0 | |

**The card is not gate-complete**: the scoped gate's rust suite ran and
failed only on the two base defects below, and its provider-test step never
started.
