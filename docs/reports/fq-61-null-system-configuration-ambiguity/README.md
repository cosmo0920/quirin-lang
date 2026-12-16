# FQ-61: NULL-SYSTEM-CONFIGURATION-AMBIGUITY

Card FQ-61, base `04699617c`. It discharges follow-up
`NULL-SYSTEM-CONFIGURATION-AMBIGUITY` (recorded by NULL-CANDIDATE-TRIAGE,
triaged by FT-3: effort S, area gateway, no dependency).

## Increment paragraph

**FQ-61 (NULL-SYSTEM-CONFIGURATION-AMBIGUITY)** lets the null property's
cross-unit travel (gateway rule 14v) read a name defined in several
configurations of one file. The system route analyses each selected file in
a static and a shared configuration. Before this card, every name there
counted as defined twice, so it exported nothing. Each exported definition
now carries `body_sha256`, the SHA-256 of its own text in the analysed unit.
A name travels when all of these hold:

- every definition is external;
- every definition has one source identity (the unit's library and file and
  the body digest);
- every definition exports the same summary.

Every defining unit is then a home, and a caller in a home gains nothing. A
missing digest, a second identity or a disagreeing summary exports nothing.
Each configuration's unit also owns its own rows: the `k`-th unit of a file
owns the `k`-th row of each of its functions. Before, all of a file's
configurations wrote to its last row. A file whose units and rows do not
correspond one to one fails closed: a travelled clause check goes to every
row of the function, and no cross-unit result proves a candidate in it. The
decision is `qcore_core::null_triage::travel_export`. Its Lean module is
`QCore.NullConfigurationTravel` (9 theorems plus 2 generated vector
theorems), bound by `null_configuration_travel.vectors.json`. The system-route
measurement did not run: the shared audit queue never admitted it in 1 h 56 min.
The follow-up is amended to name only that measurement.

## Check before building

The gap was still open at base `04699617c`. `null_fold.rs` exported a name
only when `([single], 1)` held: exactly one external definition, in one
unit. The fold keyed rows by `(library, file, function)`, so on the system
route the second configuration's row overwrote the first in the index. A
census of the last kept system and slice reports
(`private/kept-from-r123/live-routes-rebaseline/smoke-2/sides/main/`) gives:

| route | units | `(library, file)` keys with two or more units |
| --- | --- | --- |
| system | 15 | 7 |
| tail-pause slice | 16 | 3 |
| pinned corpus | 185 | 0 |

## What changed

- `crates/qcore-c-gateway/src/null_deref/ast.rs`: the AST reader records each
  function definition's byte span (`spans`): the range's begin offset to the
  end token's offset plus `tokLen`. The span is absent when either end is
  missing or lies in a macro expansion.
- `crates/qcore-c-gateway/src/null_deref.rs`: `DefinitionSummary.body_sha256`,
  the digest of that span of the preprocessed text. It is computed once per
  unit and skipped from JSON when absent.
- `crates/qcore-core/src/null_triage.rs`: `TravelExport` and
  `travel_export(definitions, external, one_identity, summaries_agree)`. It
  returns `Internal` when no definition is external. It returns `Exported` for
  a sole definition, or when every definition is external with one identity
  and agreeing summaries. Otherwise it returns `Ambiguous`.
- `crates/qcore-audit/src/null_fold.rs`:
  - Exports come from `travel_export`, with the set of homes.
  - `source_identity` gives a definition's identity.
  - `Configurations` pairs units and rows by ordinal per `(library, file)`.
    Result travel, clause travel and the rule-93 `quant wellformed` travel all
    use it.
  - `travel.exported_from_several_configurations` is written only when
    nonzero, so a run with no such name writes the section it wrote before.
- `crates/qcore-audit/src/linker_parity.rs`: the shared `decision_vectors`
  test module is `pub(crate)`, so `null_fold`'s test reuses it. Loading it
  twice trips `clippy::duplicate_mod`.
- `docs/agents/rules/14v.md`: the rule states the configuration case.
  `gen_rule_docs.py` regenerated `docs/agents/gateway.md` and
  `docs/agents/README.md`.
- `proof/QCore/NullConfigurationTravel.lean`, `proof/AuditNullConfigurationTravel.lean`
  and the generated `proof/QCore/Vectors/NullConfigurationTravelVectors.lean`
  are new. `proof/QCore.lean` was regenerated.
- `crates/qcore-c-gateway/tests/null_candidate_triage.rs`: a new control, plus
  the LLP64 spelling of the shared fixture declarations. `nd_alloc` and
  `nd_xalloc` now take `__SIZE_TYPE__`. The scan had flagged the base spelling
  `unsigned long` at a `usize` contract position.

Nothing changes custody: the fold is null-only ("The custody report never
reads any of this").

## Theorems (`QCore.NullConfigurationTravel`)

The model abstracts a definition to linkage, an optional identity and a
summary value. `exported` is the fold: it returns the first definition's
summary when `travelExport` decides `exported`.

- `travelExport_exported`: an `exported` decision means some definition is
  external, and either there is one definition, or all are external with one
  identity and agreeing summaries.
- `exported_decision`: an export comes from a non-empty list whose decision is
  `exported`.
- `an_exported_summary_is_every_definitions`: when a name exports `s`, every
  definition's summary is `s`. Whichever configuration a caller links
  against, the clause it gains and the result it relies on are that
  configuration's own.
- `an_exported_definition_is_external` and
  `internal_definitions_export_nothing`.
- `disagreeing_summaries_export_nothing` and
  `distinct_identities_export_nothing`, for two or more definitions.
- `a_sole_external_definition_exports` and
  `one_definition_decides_as_before`: rule 14v's earlier decision is kept for
  a name with one definition.
- `travel_export_vectors_hold` and `travel_export_vectors_count` are
  generated from the 10 shared vectors.

Travel itself still never improves a row
(`QCore.NullTriage.travel_never_improves_a_row`). Two things are review
premises (trust boundary 28), pinned by the controls below:

- the digest is taken over the definition's own text;
- the ordinal pairing of units and rows matches the run's order. Both are
  appended in unit order by `record_null`, and `AuditReport::absorb` keeps
  that order.

## Controls

`crates/qcore-audit/src/null_fold.rs` tests (all pass):

- `one_definition_in_two_configurations_travels`: `g` is defined in two
  configurations of `b.c` with agreeing summaries, and the caller `a.c` also
  has two configurations. Each caller row gains its own clause check, at its
  own line (5 and 7). Each row's result candidate is proved, and the rows stay
  `Unknown` (the clause check is a candidate). The run reports
  `exported_from_several_configurations` 2 (`f` and `g`).
- `two_configurations_that_disagree_export_nothing`: the inferred clauses
  differ. The result is 1 ambiguous name, and the candidates stay.
- `two_identities_export_nothing` covers four cases: another file with the
  same digest, the same file with another digest, no digests, and one digest
  missing. Each gives 1 ambiguous name, and nothing travels.
- `unaligned_configurations_fail_closed`: a file with two units but one row
  gets the clause check from both units, and its result candidate is not
  proved. With one unit, the result is proved as before.
- `null_configuration_travel_decision_vectors_hold`: the 10 shared vectors
  decided by the Rust.
- The four base tests pass unchanged, `an_ambiguous_definition_exports_nothing`
  among them.

`crates/qcore-c-gateway/tests/null_candidate_triage.rs`
`an_export_carries_the_digest_of_its_own_text` runs under Clang. The digest is
equal across two configurations that differ only outside the body (an extra
declaration shifts every offset). It differs when a macro changes the
preprocessed body.

Adversarial corpus: the new refusal shapes are run-fold shapes over several
units. `adversarial_never_safe.json` cases are single-unit custody sources, so
none is added. The never-improve property is the Lean theorem above plus the
controls. Rule 14v is not in `rule_entry_points.rs`'s registry (it lists the
switchable rules), and this card adds no rule.

## Measurement

**Not measured.** The system and tail-pause routes were not run to completion,
so no production row movement is claimed.

- The first attempt was the parallel `quirin-audit measure` run described
  under Findings. It was stopped after 14 minutes because it held four audit
  slots.
- The serial replay (`scripts/serial.py`: tip system, tip slice, base system,
  base slice) queued its first route at 12:34 UTC. By 14:30 UTC it was still
  in the audit queue, behind two other cards' audits (held for over 1 h 30
  min) and a third card's draining rust-suite. It was stopped, and no route
  had started.

The binaries are kept for a later run:

- base: `private/base-src/target/release/quirin-audit`, built from
  `git archive 04699617c`;
- tip: `target/release/quirin-audit` at `6743a05f3`. The two later commits
  change only tests and records.

`scripts/compare.py <dir>` compares the two sides' null rows (keyed by
library, file, function and occurrence), their custody unit rows and the
fold's `travel` sections.

**Expected effect, not measured.** These follow from the code:

- Custody is untouched.
- The pinned corpus has no `(library, file)` with two units (table above), so
  its fold takes exactly the base path: every name has one definition or
  several identities.
- On the system and slice routes, a name defined in both configurations of
  one file travels when its two summaries agree. Its callers in other files
  can gain `call-precondition` checks, which never improve a row. Their
  `uncontracted-result` candidates can be proved, which can move a row
  `Unknown -> Safe` only when every check of the row is then discharged.
- Each configuration's row now receives its own unit's travelled checks.
  Before, both configurations' checks went to the last row.

## What stays open

- `NULL-SYSTEM-CONFIGURATION-AMBIGUITY` is **amended**, not retired. The
  implementation, Lean parity and controls are done. What remains is the
  measurement the DISCHARGE names: the system route (and the tail-pause
  slice) at base and tip, one audit slot at a time, with every moved row
  attributed. Each row should be attributed either to a configured export
  (`travel.exported_from_several_configurations`) or to the per-configuration
  row pairing. The measurement should also record how many of the 129 names
  still export nothing because their two configurations' summaries or digests
  differ.
- No new follow-up.

## Findings

- A first measurement attempt used `quirin-audit measure` with two sides and
  two profiles. The plugin runs every side and route at once, which held four
  audit slots, against the card's one-slot limit. It was stopped after 14
  minutes, before any route finished, and is discarded as evidence.
  `scripts/serial.py` replays the same four invocations (the plugin's own
  `invocation.json` command and environment) one at a time, for the later
  measurement.
- The fold's ordinal pairing of units and rows relies on `record_null`
  appending one evidence unit and one row per function per unit, in unit
  order. A unit whose null analysis fails appends rows but no evidence. On a
  file with several configurations, that unit's rows then fail closed, by the
  unaligned rule. A single-configuration file is unaffected.

## Files likely to conflict

`crates/qcore-audit/src/null_fold.rs`,
`crates/qcore-c-gateway/src/null_deref.rs` and `null_deref/ast.rs`,
`crates/qcore-core/src/null_triage.rs`,
`crates/qcore-audit/src/linker_parity.rs` (one line),
`crates/qcore-c-gateway/tests/null_candidate_triage.rs`,
`docs/agents/rules/14v.md`. The generated files are `proof/QCore.lean`,
`docs/agents/gateway.md`, `docs/agents/README.md` and `docs/reports/INDEX.md`.

## Gate

Scoped card gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 04699617c --out private/gate`, at tip `c57a5eac7`. Logs are in the
worktree's `private/gate/`.

| step | exit | counts |
| --- | --- | --- |
| submodules | 0 | `third_party/libevent` d82464a2 |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (`cargo clippy --all-targets -- -D warnings`) | 0 | |
| Lean (`check_lean_audits.py`, full, because `proof/` roots changed) | 0 | 805 targets built, 694 audits passed |
| Python (`unittest discover -s scripts/tests`) | 0 | 938 tests OK |
| rust-suite | **did not run** | queued in the audit lane from 12:47 to 13:47 UTC behind other cards' audits; stopped after an hour of queueing, as the brief directs |

Run outside the gate, all exit 0:

- `cargo test -p qcore-audit --lib null_fold`: 9 passed;
- `cargo test -p qcore-c-gateway --test null_candidate_triage`: 16 passed,
  under Clang;
- the Windows-target Clippy (`cargo clippy -q --workspace --all-targets
  --target x86_64-pc-windows-msvc --keep-going -- -D warnings`, private target
  dir). Its first run failed on `clippy::duplicate_mod`, fixed in `633bca5b2`;
- `gate_lean.py` for the new module and audit: 11 theorems, no axioms beyond
  Lean's standard ones;
- the LLP64 scan over the changed crate files: 0 hazards, after
  `__SIZE_TYPE__`;
- `check_report_hygiene.py`;
- `apply_amendments.py --check`.
