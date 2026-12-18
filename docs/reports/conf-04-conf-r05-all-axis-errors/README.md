# CONF-04: axis validation names every invalid declaration (V04-F3)

Implementation card for the follow-up `CONF-R05-ALL-AXIS-ERRORS` (conformance
queue rank 4, rows R05 and W06). Base `243d6bb1b`.

**Increment.** `StaticEnvironment::check_all` collects every
`DuplicateDimension`, `UnknownDimension` and `DuplicateAxis` in a module, each
with the index of the declaration it names. `elaborate_source` now emits one
`Q016` per collected error, each at that declaration's own span; before, it
emitted only the first. The accepted set does not move. `check_all` is `Ok`
exactly when the base first-error check is `Ok`, with the same environment, and
its first error is exactly the base error. A differential test checks this over
V04's 28-row matrix plus its three multi-file pairings, and the Lean
`SourceValidation` model states the collected set. No diagnostic code changed,
and no verdict, lock or pinned expectation moved.

## Check before building

The gap was still open at base. `check_located` returned on the first
`CheckError` (`crates/qcore-frontend/src/check.rs`). `remaining-d01` §"V04-F3"
had documented the choice and left the code unchanged. R05's and W06's
`remaining_boundary` both still cite F3. No other card had touched it.

## What changed, file by file

- `crates/qcore-frontend/src/check.rs`. New
  `StaticEnvironment::check_all(program) -> Result<Self, Vec<(CheckError,
  usize)>>`. Its order matches the base loops: every duplicate dimension in
  declaration order, then the axes in order. For each axis, an undeclared named
  dimension is reported first, then a name that an earlier axis declaration
  already used (that earlier axis may be valid or not). One axis can therefore
  report both errors. `check_located` is now the first element of `check_all`,
  and `check` is unchanged.
- `crates/qcore-frontend/src/frontend.rs`. The unconditional declaration pass
  calls `check_all` and pushes one `Q016` (`SemanticPass::Index`) per error. Each
  error's span is looked up through D01's slice map. On failure,
  `index_environment` stays at its default, as before. That keeps the
  downstream quant-index diagnostics (for example `unknown quant axis`)
  byte-identical.
- `crates/qcore-frontend/tests/unit/check.rs`.
  `collects_every_invalid_declaration_with_its_own_index` covers V04 P20, a
  seven-declaration case with every kind of error (the same row as the Lean
  `example`), a third duplicate, and a single-error case. Each row asserts the
  following:
  - the collected list;
  - that `check_located` and `check` return its head;
  - that a valid source gets the same environment from `check` and `check_all`.
- `crates/qcore-frontend/tests/unit/frontend.rs`.
  `axis_validation_collects_every_error_over_the_v04_matrix` is the
  differential. `first_error_reference` keeps the base revision's
  `check_located` body verbatim. For each of V04's 28 probe sources (read with
  `include_str!` from `docs/reports/remaining-v04/probes`), and for the pairings
  P25+P26, P26+P25 and P25+P27 combined the way the driver combines files, the
  test reconstructs the declaration buffer exactly as `elaborate_source` does.
  It then asserts that `check_all` and the reference either both accept with
  equal environments, or both reject with the reference error as the collected
  head. 28 of the 31 inputs reach the check. The three parse-path rows (P16,
  P23, P28) never reach it, and the test asserts that count. Next, every row
  goes through `elaborate_source`. The test pins acceptance against V04's
  recorded exit and pins the declaration-validation `Q016` list as (message,
  source text of the span). P20 is the only row whose list has more than one
  entry.
- `proof/QCore/SourceValidation.lean` and `proof/AuditSourceValidation.lean`.
  These hold the collected-set model and six audited theorems (below).
- `docs/QCORE_SPEC_r0_3.md`. The R05 bullet now says every invalid declaration
  is reported at its own span and the accepted set is unchanged.
- `docs/reports/conf-04-conf-r05-all-axis-errors/probes/`. This holds the CLI
  log at the tip (`probe_log_tip.txt`) and one mixed-error source.

Nothing changed in any other crate. The only `crates/*/src` changes are the two
files above, and both are behaviour-preserving for acceptance. The one
observable change is extra `Q016` lines on sources that have more than one
invalid declaration.

## Theorems (proof/QCore/SourceValidation.lean)

The model is a single interleaved `List Decl` whose indices are the
declaration indices, so dimensions and axes share one index space, as in Rust.
`collectErrors` is `dimensionErrors ++ axisErrors`, and each is a forward
recursion that mirrors one Rust loop. `firstError` is the base early-return
check. Each item below names a theorem and says what it states.

- `collected_head_is_first_error`. The head of `collectErrors decls` is
  `firstError decls`: the collected check reports the base error first.
- `collected_empty_iff_valid`. `collectErrors decls = []` holds exactly when the
  existing reduced rule `declarationsValid (dimensionNames decls) (axisList
  decls)` holds. This is the accepted set, tied to the model D01 and R05 already
  cite.
- `collected_empty_iff_accepted`. The same statement through
  `validateDeclarations`, for any quantitative-type uses.
- `first_error_none_iff_valid`. The base first-error check accepts the same
  set.
- `collected_reports_every_invalid_declaration`. Completeness. Each of the
  following is in the collected list at the declaration's own index:
  - a dimension whose name an earlier dimension declared;
  - an axis whose named dimension is undeclared;
  - an axis whose name an earlier axis used.
- `collected_errors_are_invalid_declarations`. Soundness of attribution. Every
  collected error names, at its index, a declaration that really is invalid for
  that reason.

Together, the last two state the collected set exactly. Supporting lemmas:
`dimensionErrors_head`, `axisErrors_head`, `dimensionErrors_nil_iff`,
`axisErrors_nil_iff`, `unknownErrors_nil_iff`, `dimensionErrors_sound`,
`axisErrors_sound`, `dimensionErrors_reports_duplicate`,
`axisErrors_reports_unknown` and `axisErrors_reports_duplicate`.

The Rust binding is by rows. The Lean `example`s for P20 and for the
seven-declaration mixed row are the exact rows of the Rust unit test, and both
the collected list and the head are decided. `decision-vectors/1` cannot carry
a list-of-declarations input, so no vector table was added. No `sorry`, no
`admit` and no project axiom. The module compiles with `lean` under the lean
slot, with zero warnings.

## Controls

| Input | Base | Tip |
|---|---|---|
| V04 P20 (two bad axes) | one `Q016` (`M1`), exit 1 | two `Q016` (`M1` at 1:1, `M2` at 1:28), exit 1 |
| mixed-errors.qr (unknown `Missing`, unknown `Gone`, duplicate `x`) | one `Q016` (`Missing`), exit 1 | three `Q016` at lines 1, 3, 3, exit 1 |
| V04 P03, P11, P14, P21, P22 and the other single-error rows | one `Q016` | the same one `Q016`, same span |
| V04 accepting rows (P05–P10, P15, P24, P25, P25+P27) | accepted | accepted |
| V04 parse-path rows (P16, P23, P28) | parse `Q016` | unchanged (the check is not reached) |

The base column for P20 is V04's archived `probe_run.log`. The mixed row's base
follows from `first_error_reference` (the differential test asserts that the
head equals it). The tip column is
[`probes/probe_log_tip.txt`](probes/probe_log_tip.txt).

## Verdict movement

None. This is a frontend diagnostic-completeness change. Rejecting inputs stay
rejected and accepting inputs stay accepted (proved, and tested differentially).
No `Unknown` moves, and no lock, vector, digest or production row is touched.
No Fluent Bit audit was needed or run.

## Row edits for the integrator (not applied)

`quirin-amendments/2` has no field for requirement rows, so these edits are
stated here for the integrator to make. They cover the matrix rows in
`docs/reviews/r0_3/acceptance_matrix.json` `requirements`, their mirrors in
acceptance.json `findings`, and acceptance.json `open_followups` (the
`CONF-R05-ALL-AXIS-ERRORS` area, rank 4, which leaves the queue).

- **R05 `remaining_boundary`.** Replace "V04's F1 and F2 are repaired by D01;
  V04's F3 (StaticEnvironment::check_located returns on the first CheckError,
  so a second bad axis is not named) is retained by decision as fail-closed."
  with "V04's F1 and F2 are repaired by D01; V04's F3 is repaired by CONF-04
  (StaticEnvironment::check_all names every invalid declaration at its own span;
  accepted set unchanged, proved in SourceValidation.lean and tested
  differentially over V04's matrix)."
- **R05 `support.source.test_stage`.** Append "; --lib
  check::collects_every_invalid_declaration_with_its_own_index,
  frontend::axis_validation_collects_every_error_over_the_v04_matrix".
- **R05 `support.mechanized.note`.** Replace "reduced model of declaration
  validation; no Rust/parser correspondence." with "reduced model of
  declaration validation, including the collected error set (CONF-04); bound
  to Rust by matching example rows, not a parser refinement."
- **W06 `remaining_boundary`.** Delete the sentence "V04-F3 (first-error-only
  reporting) is retained."
- **R05 and W06 entry points.** Add `crates/qcore-frontend/src/check.rs::StaticEnvironment::check_all`.

R05's other reasons for being non-full remain: the closed index and profile
limits, the reduced model that is not a parser refinement, and the 28-row
observation matrix that no gate re-runs (`CONF-PROBE-MATRICES-GATED`). This
card's differential test runs V04's sources as a workspace test and asserts
their acceptance and declaration-validation `Q016` messages and spans. It does
not replay the CLI transcripts, so it does not by itself discharge that
tracker.

## Findings

- None outside scope. The parse-path `Q016` (`expected axis mode …`) still
  reports one error per module because the declaration buffer fails to parse as
  a whole. That is parser recovery, not F3, and it is unchanged.

## Files likely to conflict

- `crates/qcore-frontend/tests/unit/frontend.rs` (appended at the end).
- `docs/QCORE_SPEC_r0_3.md` (the R05 bullet). CONF-Q020-Q021-SPLIT may also edit
  W06-related prose.
- `docs/reports/INDEX.md` and `README.md` (generated).
- `CONF-PROBE-MATRICES-GATED` may also read V04's probe sources. This card
  only reads them.

## Gate

Scoped card gate: `scripts/gate_scope.py --base 243d6bb1b` on `741f4c37a`
(log `private/gate/gate.json` in the card worktree). Overall exit 1.

| Step | Exit | Counts / note |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (11 packages, all targets) | 101 | `clippy::type_complexity` on this card's `V04_MATRIX` test constant; fixed in the follow-up commit with a `V04Row` alias, and the same clippy command then exits 0 |
| clippy quirin-audit-plugin-measure | 0 | |
| lean (`QCore.SourceValidation`, `AuditSourceValidation.lean`) | 0 | 1 audit |
| python (`scripts/tests`) | 1 | 938 tests; 4 failures, all pre-existing at base (below) |
| rust-suite | 101 | 765 units, 10019 passed, 104 failed, 26 ignored; every failure pre-existing at base (below); qcore-frontend all pass |
| reevaluation_probe / reevaluation_followup | 0 / 0 | |

The failures are base breakage that this card does not touch. At `243d6bb1b`,
`providers/contracts.py check` reports "stale contract load-path manifest"
(`fluent_bit/instance_registry.qv` differs from its pinned SHA-256, QI014). All
30 failing rust units fail on that QI014 load-path check or on the UCRT ABI,
clang-cl and Win32 libc changes of `243d6bb1b`: `__stdcall` admission
(loader_abi), ILP32 refusal wording (cg30), and the getaddrinfo/freeaddrinfo
contracts (libc_gap_declarations, descriptor_contract_binding). The four python failures have the same causes:
`test_libc_functions_are_declared_only_in_the_libc_crate` names the Win32
functions, and three `test_gateway_verdicts` tests check gateway-test
enrollment. This branch changes no file under `providers/`, `contract/` or
`crates/qcore-c-gateway`.

After the fix commit:

- `cargo fmt --check` exits 0.
- The scoped clippy command exits 0.
- `cargo test -p qcore-frontend --lib` exits 0 (73 passed).
- `cargo test -p qcore-compiler --lib --test quant_index_contracts` exits 0
  (66 + 10 passed).
- Windows-target clippy (`-p qcore-frontend --all-targets --target
  x86_64-pc-windows-msvc`) exits 0.
- `check_lean_audits.py` exits 0 (702 audits).
- The LLP64 scan finds 0.
- `apply_amendments.py --check` exits 0.
- `check_report_hygiene.py` exits 0.
