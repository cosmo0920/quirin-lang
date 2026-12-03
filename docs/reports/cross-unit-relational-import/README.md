# CROSS-UNIT-RELATIONAL-IMPORT: a home's relational disposition crosses one import

Card CROSS-UNIT-RELATIONAL-IMPORT, which also discharges
CROSS-UNIT-DISPOSITION-CARRY (USER DECISION 2026-12-03: both follow-ups as one
card). Source: the ATS2 review's
[acceptance case 3](../../reviews/ats2-composable-contracts-2026-12-01/README.md)
(CFL -> CTraces -> span setter), the
[call-boundary design](../../development/call-boundary-relation.md)'s rule V3, and
[CROSS-UNIT-OBLIGATION-CARRY](../cross-unit-obligation-carry/README.md)'s probe.
Base `28c7684c6` (r121). Gateway rule **4c amended in place** (reserved id
135 not used). Lean `QCore.CrossUnitRelationalImport`.

| Commit | What |
|---|---|
| `82f7c062d` | probe: base verdicts pinned; census plumbing (off-by-default feature) and scripts |
| `afb60de31` | [prediction](PREDICTION.md) |
| `090f05406` | semantic change (the measured tip) |

## Headline

* **Acceptance case 3 now crosses.** `ctr_span_set_attribute_array`'s summary is
  rule 12s's forwarding disposition, not a W4 record, so before this card
  `export_homes` had nothing to export and its caller in another unit was
  uncontracted. The export now carries the whole disposition. In the
  three-variant comparison, under one environment and one set of build
  inputs, the cross-unit caller decides exactly as the local and direct
  ones: a checked array is `Safe`, and an unchecked array is `Unknown` at the
  wrapper's `nonnull` requirement. The import is never widened.
* **Rule 11r homes too**, including a relation read under rule 11r(7)'s
  `effective-type:` premise. That premise crosses in
  CROSS-UNIT-OBLIGATION-CARRY's obligation slot, and the caller row lists it.
* **Measured: no row moves**, as predicted. No measured link map names a
  relational home. The opt-in current route has no map. The eight-home
  map's homes have no definition in the system route's units. So the
  fixture comparison is the evidence for the channel. The census
  (section 4) lists the 9 relational homes a link map could now export.

## 1. Probe (commit `82f7c062d`)

[`relational_import.rs`](../../../crates/qcore-c-gateway/tests/cross_unit_summary/relational_import.rs)
pins three homes. Each has a local variant (the home in the caller's unit)
and a cross-unit variant (only its prototype there). The direct variant of
case 3 is CROSS-UNIT-OBLIGATION-CARRY's probe, which is unchanged.

| Home | Route | Home row | Export at base | Local caller | Cross-unit caller, base | Cross-unit caller, tip |
|---|---|---|---|---|---|---|
| `ctr_span_set_attribute_array` (case 3) | 12s forwarding | `Safe`, no premise, no W4 record | none | checked `Safe`; unchecked `Unknown` (`nullable resource 'array' used by a non-null contract`) | `Unknown` (uncontracted), both | the same as local, both |
| `ctr_release_if` | 11r exit-specific | `Safe`, no W4 record | none | `Safe` | `Unknown` | `Safe` |
| `x_read` | 11r(7) premised out slot | `Safe` with `11r:effective-type: ...` | none | `Safe` with the premise | `Unknown` | `Safe` with the premise |

The fixtures are model-independent. Sizes are spelled `__SIZE_TYPE__`. The
one scalar out formal is `unsigned int`, which is 32 bits under both LP64
and LLP64. No `long` appears at a contract position. Rule 11r(7) reads a line
that holds exactly one write, so the premised home puts each statement on its
own line. A first draft put the body on one line, the premise did not
apply, and the home was `Unknown`.

## 2. Change (commit `090f05406`)

| Step | Where | What |
|---|---|---|
| Read | `cross_unit_relational::inferred`, hooked after the frame closes in `legacy_c.rs::analyze_translation_unit_under_holds` (`PartialTranslationUnitAnalysis::relational`) | The dispositions the unit's own derivation inferred and validated. A declared or withdrawn disposition is not read. Each comes with the premises the frame attributed to its name. |
| Export | `legacy_cross_unit.rs::export_homes` -> `cross_unit_relational::exported` | Conditions: a requested, externally linked, selected definition with no W4 record; a `Safe`, clean row with no open obligation (`cross_unit_carry::residual`); and no open obligation on its name. The export (`CrossUnitExport::relational`) carries every class with its entry requirements. It also carries the standing in the home's environment (ordinary contract and declared disposition) of every declaration its row calls, so for case 3 the forwarded base `ctr_attributes_set_array`. Its premises are the row's and the name's, in the existing obligation slot. |
| Slot | `ResourceContracts::cross_unit_relational_imports` (qcore-schemas; additive and absent when empty) with `CrossUnitRelationalImport` and `CrossUnitBaseStanding` | The table is held per imported name and kept apart from the W4 imports. `LinkMap::select` fills it, and `restrict_environment` restricts it to the held homes. It enters `Debug` and `restricted_sha256` only when held. `held_relational_imports` records named reads only. |
| Check | `legacy_cross_unit.rs::check_imports` (`Replayed::Relational`) -> `cross_unit_relational::standing` / `decide` | The replay re-derives the home's record and premises. The record is compared whole, per home and as a table, and the premises are compared with every other import's. |
| In force | `cross_unit_relational::in_force`, hooked at the start of `analyze_translation_unit_under_holds` | Each held import is installed as an in-force disposition under its own name, unless the caller declares the name. Rule 11r's tested reading and rule 12s's forwarding then read the home's classes verbatim. |
| Publication | `current.rs::note_residual_obligations` | The run's import assumption names a relational import's class count and bases. Every other home is listed as before. |

**Refusals, in order** (`decide`, `QCore.CrossUnitRelationalImport.decideImport`):

1. a different link identity;
2. a stale home;
3. a home whose environment holds any import (one hop);
4. a caller declaration of the name (a declaration in force wins; `LinkMap::select` also skips such a home);
5. a record that differs from the replay, or a replay that no longer infers it;
6. a caller refutation table that is not the home's;
7. a refuted home body (rule 10g);
8. a refuted base;
9. a base the caller holds differently;
10. a premise neither replayed nor carried.

Each refusal leaves the call uncontracted (fail-closed). The fixture tests
exercise each refusal at analysis or at the certificate check:

* a dropped class or base;
* an import dropped while its home is held;
* a stale home;
* a different link;
* a base widened to `nullable`;
* a withdrawn base;
* a caller-declared setter;
* an import-holding home environment, both at export and at check;
* a refuted base (`cfl_array_destroy`), which differs from the home's table;
* a premise slot with the premise dropped, an extra premise added, or the premise changed.

**Evidence format.** No decision was needed. A relational import's provenance
uses the existing import assumption with one added key, and its premises use
CROSS-UNIT-OBLIGATION-CARRY's `{rule, name}` slot.

## 3. Lean

`proof/QCore/CrossUnitRelationalImport.lean` is audited by
`AuditCrossUnitRelationalImport.lean`: 23 theorems, no `sorry`, no project
axioms (`#print axioms` shows standard axioms only). It reuses
`QCore.CrossUnitSummary.lookup`, `QCore.RelationalPost.select` and
`QCore.CrossUnitObligationCarry.frameEntry` with `QCore.ArmObligations.rowGrain`.

* `an_imported_relation_is_the_replay` and
  `an_imported_edge_selects_the_home_class`: on every edge, an admitted
  import selects exactly the home's class, so nothing is widened.
* `an_admitted_base_stands`: every base of an admitted import stands in the
  caller as in the home, and none is refuted.
* One withdrawal theorem per mismatch: `a_different_link_withdraws`,
  `a_stale_home_withdraws`, `an_imported_home_withdraws`,
  `a_caller_declaration_withdraws`, `a_different_replay_withdraws`,
  `a_changed_table_withdraws`, `a_refuted_body_withdraws`,
  `a_refuted_base_withdraws`, `a_changed_base_withdraws` and
  `an_uncarried_premise_withdraws`.
* `no_carried_premise_is_dropped`: every premise of the replayed row and of
  the name is in the admitted slot, and reaches every caller row that reaches
  the name.
* `a_declared_disposition_wins`.

The gateway unit test
[`tests/unit/cross_unit_relational.rs`](../../../crates/qcore-c-gateway/tests/unit/cross_unit_relational.rs)
reads `exportVectors` (8 rows) and `checkVectors` (11 rows) textually, row for
row, and runs the Rust decisions on the same rows.

## 4. Census and measurement

Base `28c7684c6` and tip `090f05406` each ran from their own `git archive`
tree and their own release `quirin-audit`, over this host's 046accf6
preparation. The scripts are [build.sh](scripts/build.sh),
[measure.sh](scripts/measure.sh) and [opt-in-current.sh](scripts/opt-in-current.sh)
(CROSS-UNIT-OBLIGATION-CARRY's copies), plus FB-RETRY-OR6's `system.sh`,
`moved.py` and `totals.py`. [obligations.py](scripts/obligations.py) diffs
each row's status and `rule_obligations` and lists the imports. The census
ran from the probe commit, built with `--features
qcore-c-gateway/relational-home-census` and run over both routes;
[census.py](scripts/census.py) reads it. The census code is in the probe
commit, and the tip leaves inference unchanged, so the census population is
the base's. [Artifacts](artifacts/) hold the census outputs and the SHA-256
digests of every raw report, census stream, binary and archive.

**Relational homes a link map could now export** (each a `Safe`, clean,
externally linked row; a link map must still name it and its definition
must be unique):

| Route | Dispositions | Exportable | Names |
|---|---|---|---|
| opt-in current | 9 (7 forwarded, 2 exit-specific) | 9 | forwarded: `cJSON_AddItemToArray`, `cJSON_ReplaceItemInObject`, `cJSON_ReplaceItemInObjectCaseSensitive`, `ctr_span_set_attribute_array`, `ctr_span_set_attribute_kvlist`, `ctr_span_event_set_attribute_array`, `ctr_span_event_set_attribute_kvlist`; exit-specific, both carrying `11r:effective-type:`: `cio_utils_read_file`, `cio_memfs_content_copy` |
| fluent-bit-system | 1 (exit-specific) | 0 | `flb_output_task_queue_enqueue` is withheld for internal linkage |

**Totals and moves**:

| Route | Base Safe / Pending / Unknown / Unsafe | Tip | Moved rows | Rows whose `rule_obligations` changed | Imports base / tip |
|---|---|---|---|---|---|
| opt-in current (`--monkey-linked`, no link map) | 1,223 / 2 / 3,571 / 8 | the same | **0** | 0 of 4,740 | 0 / 0 |
| fluent-bit-system (eight-home map) | 128 / 0 / 316 / 4 | the same | **0** | 0 of 234 | 0 / 0 |

Every run exited 0. No Unknown -> Safe move exists to justify.

**Prediction against measured.** The [prediction](PREDICTION.md) was no move
on either route; none was measured. No measured link map exports a
relational home, so the fixtures' three-variant comparison is the evidence
for the channel. The slice and corpus routes, and the pinned routes
(`quirin-audit measure --declared`), need inputs this host does not have.
They were not run, and nothing is claimed for them.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 28c7684c6
--out private/gate` ran at `090f05406` (`private/gate.console.log`,
`private/gate/gate.json`). Exit 0, 9 steps:

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| rust suite (`run_test_binaries.py`, 25 packages) | 0 | 731 units, 10,745 passed, 0 failed, 25 ignored, 152 filtered |
| provider lock (`cargo metadata --locked`) | 0 | |
| `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |
| `check_lean_audits.py` | 0 | 575 audits |
| `python3 -m unittest discover -s scripts/tests` | 0 | 844 tests |

No base failure was seen. The provider gate did not run because
`providers/` is unchanged.

* **Windows-target Clippy**: `CARGO_TARGET_DIR=private/win-target cargo
  clippy --workspace --all-targets --target x86_64-pc-windows-msvc
  --keep-going -- -D warnings`, run through `gate_slot`, exited 0
  (`private/winclippy.log`).
* **Windows simulation**: run with a `QCORE_CLANG` wrapper adding
  `--target=x86_64-pc-windows-msvc`, and `Model::HOST` forced to `Llp64` as
  an uncommitted mutation, reverted and checked clean. `cross_unit_summary`
  passed 11 of 12 tests, including all four of this card's
  (`private/winsim.log`). The one failure is
  `obligation_carry::a_premised_home_crosses_with_its_premise`: under the MSVC
  target, `'assert.h' file not found`. That test is CROSS-UNIT-OBLIGATION-CARRY's
  and is gated `#[cfg(all(target_os = "linux", target_env = "gnu"))]`, so it
  is compiled out on Windows. It is a known simulation false positive.
* **LLP64 scan** over the changed test files: exit 0.

## 6. Hook points (likely conflicts)

* `crates/qcore-c-gateway/src/legacy_c.rs`, in
  `analyze_translation_unit_under_holds`:
  * two lines at the start (`in_force`);
  * the `relational` read after the frame closes, with the census call;
  * the new `PartialTranslationUnitAnalysis::relational` field.
* `crates/qcore-c-gateway/src/legacy_cross_unit.rs`:
  * `CrossUnitExport::relational`;
  * the export's shared home evidence and its relational loop;
  * the base- and home-environment checks;
  * `Replayed::Relational` and its replay reading;
  * the final table comparison;
  * `restrict_environment`.
* `crates/qcore-c-gateway/src/lib.rs`: one `mod` line.
* `crates/qcore-c-gateway/Cargo.toml`: the `relational-home-census` feature.
* `crates/qcore-schemas/src/contract.rs`:
  * two structs and one field;
  * `Debug`, `restricted_sha256`, `holds_name`, `new` and `carry_cross_unit_imports`;
  * four accessors.
* `crates/qcore-audit/src/cross_unit_links.rs` (`LinkMap::select`) and
  `crates/qcore-audit/src/current.rs` (`note_residual_obligations`).
* `crates/qcore-c-gateway/tests/cross_unit_summary.rs`: one `mod` line.
* `crates/qcore-c-gateway/tests/cross_unit_summary/obligation_carry.rs`:
  * helper visibility;
  * the cross-unit case-3 test now expects one relational export.
* `docs/agents/rules/4c.md` and the generated `docs/agents/gateway.md`,
  `proof/QCore.lean` and `docs/reports/INDEX.md`.

## 7. Follow-ons

* **Multi-hop** is still refused: a home whose environment holds any import,
  relational ones included. It stays under
  ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS's remaining item (2).
* **A native measurement** of the channel needs a link map that names a
  census home and its cross-unit callers. Examples are
  `ctr_span_set_attribute_array` with `plugins/in_event_type/event_type.c`,
  and the chunkio readers. No such map exists in the repository. The brief
  accepts the fixture comparison, so no follow-up is registered.
* **Staleness found:** CROSS-UNIT-DISPOSITION-CARRY's ordering note ("after
  CALL-BOUNDARY-ACCOUNT-RECORD") was not needed. The channel uses the
  existing import assumption and needs no account record.
