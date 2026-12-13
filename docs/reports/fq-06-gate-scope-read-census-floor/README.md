# FQ-06: GATE-SCOPE-READ-CENSUS-FLOOR

Card **FQ-06** discharges follow-up `GATE-SCOPE-READ-CENSUS-FLOOR` (triaged by FT-4 Batch C; source `docs/reports/fb-backlog-accounting/README.md`). Base: `56f0bf31b`. Implementation commit: `f51a7e519`. CI/Python tooling test change only: no analyzer, contract, provider, or Lean change, so no verdict moves and no Lean theorems are added.

## 1. Root cause and findings

Probing `scripts/tests/test_gate_scope_census.py` against `56f0bf31b` revealed two compounding causes behind `test_the_census_covers_the_suite`'s fragile 0.9 floor:

1. **Non-testable targets inflated the denominator.** `unit_ids(model)` documented itself as returning `"Unit id -> crate, for the root workspace's test-run targets"`, but iterated over all `model.targets` without checking `target.test` (`cargo metadata`'s `target["test"]`, already stored on `gate_scope.Target.test`). At `56f0bf31b`, the root workspace has **817** total targets, of which **58** have `target.test == False` (53 `example` targets, 1 `custom-build` script, 1 `test = false` `lib` in `qcore-e2e-contracts`, and 3 `test = false` `bin` targets in `quirin-audit-plugin` / `quirin-audit-plugin-libcurl`). None of those 58 targets is ever built or traced by `cargo test` or `scripts/gate_read_census.py` (0 of 58 appear in `read-census.json`, while all 749 census entries have `target.test == True`). Counting them as "unobserved" permanently consumed 7.1% of the 10% budget, reducing actual coverage of **749 / 759 (98.68%, 10 unobserved)** to **749 / 817 (91.68%)** — and earlier at r77, to 703 / 781 (90.01%), leaving 0.1 unit of margin.
2. **Opaque float ratio with no card-gate excusal.** `assertGreater(len(present), 0.9 * len(self.units))` failed without naming the unobserved units or the packages to re-record, and blocked any card that added a root integration test binary once the base approached the floor.

## 2. What changed

* [test_gate_scope_census.py](../../../scripts/tests/test_gate_scope_census.py):
  * Added `unit_targets(model)` filtering root targets to `target.test == True`, and updated `unit_ids(model)` to delegate to it. Neither `test_every_observed_read_selects_its_unit` nor `test_every_walker_entry_is_walked` changes its observed set, because all 749 units in `read-census.json` have `target.test == True`.
  * Replaced the `0.9` ratio check in `test_the_census_covers_the_suite` with `check_census_coverage(...)`:
    * fails closed if the workspace model yields no testable root units, if the census observes 0 testable units, if unobserved counted units exceed `MAX_UNOBSERVED_UNITS` (`50`), or if unobserved counted units reach half the suite (`len(present) <= len(counted)`);
    * on failure, prints exact counts, every unobserved unit ID (sorted), and the `scripts/gate_read_census.py record --packages ...` command for those packages;
    * on a card gate (`QUIRIN_CARD_GATE_BASE` set and `QUIRIN_LANDING_GATE != "1"`), excuses unobserved targets whose `target.src_path` was added since the card base (`card_added_paths`), so adding a root test binary never blocks a card even if the base is at the cap; on `--landing` (`QUIRIN_LANDING_GATE=1`), nothing is excused.
  * Added `CensusCoverageCheckControls` with 7 positive and negative unit-test controls covering `unit_targets`/`unit_ids` filtering, within-cap pass, card-added excusal at cap, empty-census refusal, over-cap refusal with named units and `--packages` hint, majority-unobserved refusal, and non-excusal of base overflow.
* No changes under `crates/*/src`, `compiler/src`, `providers/`, or `proof/`.

**Selection stays fail-closed.** `scripts/gate_scope.py` never reads `read-census.json`: it selects units from its static model (crate dependency closure, target sources, declared walkers). The census is only evidence that the model is complete, checked by this test file. A unit the census never observed is therefore still selected whenever the model attributes a changed path to it; only this coverage assertion changed. The check is not vacuous: at `56f0bf31b` it counts 10 unobserved testable units against a cap of 50 (stricter than the old floor, which over 759 testable units would tolerate 75), and the controls exercise each refusal.

## 3. Theorems and controls

* **Lean theorems added:** none (no `proof/` or semantic change; `scripts/check_lean_audits.py` was not selected by `gate_scope.py`).
* **Controls:** 12 tests in `scripts/tests/test_gate_scope_census.py` (5 `CensusAgreesWithTheModel` checks against the live workspace and `read-census.json` + 7 `CensusCoverageCheckControls` positive/negative controls), all passing.

## 4. What stays open

* `GATE-READ-CENSUS-REFRESH` remains open for establishing a periodic or per-landing census refresh / per-unit tracer (`docs/reports/gate-scope-precise-selection/README.md`). At `56f0bf31b`, 10 testable root integration-test targets added after `fd602420b` are unobserved (out of 759 testable units; 98.68% observed; 40 units of headroom below `MAX_UNOBSERVED_UNITS = 50`).
* No new follow-ups registered.

## 5. Files likely to conflict

* `scripts/tests/test_gate_scope_census.py` (only if another card edits the census test).
* `docs/reports/INDEX.md` (generated; regenerate with `python3 scripts/build_docs_index.py`).

## 6. Gate

The first headless session started the scoped gate on `f51a7e519`; its Python step (929 tests, OK) and rust-suite step (7 units, 34 passed) ran, but `gate_scope.py` exited without writing `gate.json`, so that run is not counted. The gate below is the rerun on `12d56e17f`, the commit that adds this report.

| Step | Exit | Counts / notes | Log |
|---|---:|---|---|
| `submodules` | 0 | 1 submodule, none moved | `private/gate/submodules.log` |
| `fmt` | 0 | `cargo fmt --all -- --check` | `private/gate/fmt.log` |
| `clippy-quirin-audit-plugin-measure` | 0 | 7 test targets, `-D warnings` | `private/gate/clippy-quirin-audit-plugin-measure.log` |
| `python` | 0 | 929 tests, 0 skipped, OK | `private/gate/python.log` |
| `rust-suite` | 0 | 7 units, 34 passed, 0 failed (3454 s, mostly slot wait) | `private/gate/rust-suite.log` |

Command: `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 56f0bf31b --out <worktree>/private/gate` (scoped, not landing), head `12d56e17f`; `gate_scope: 5 steps passed`, exit 0, `ok: true` in `private/gate/gate.json`. Lean was not planned (no `proof/` change).

Records checks (exit 0 each): `python3 scripts/apply_amendments.py docs/reports/fq-06-gate-scope-read-census-floor/integration-amendments.json --check`; `python3 scripts/check_report_hygiene.py`.

## 7. Increment paragraph

**FQ-06 (GATE-SCOPE-READ-CENSUS-FLOOR).** Fixed `scripts/tests/test_gate_scope_census.py` so `unit_targets`/`unit_ids` filter to cargo test-run targets (`target.test`), removing 58 structurally untraceable root targets (53 examples, 1 custom-build, 1 `test=false` lib, 3 `test=false` bins; 0 in `read-census.json`) that inflated the denominator from 759 to 817 at `56f0bf31b` (749/759 = 98.68% observed, 10 unobserved), and replaced the opaque `0.9` float ratio in `test_the_census_covers_the_suite` with `check_census_coverage`, which fails closed on an empty census, majority unobserved, or >50 unobserved testable units while naming every unobserved unit and its `gate_read_census.py record --packages` command, and excuses test targets whose sources were added since `QUIRIN_CARD_GATE_BASE` on card gates (strict on `--landing`). Added 7 positive and negative controls in `CensusCoverageCheckControls`; no Rust, contract, or Lean changes. Scoped gate (no `--full`) on the card tip: see the report's gate table. Retires `GATE-SCOPE-READ-CENSUS-FLOOR`; `GATE-READ-CENSUS-REFRESH` remains open.
