# FQ16-INTEGRATION: FQ-61, FQ-62, FQ-63, FQ-65 and the log-buffer overrun witness

This page records what the integrator did while assembling `integrate/fq16`,
beyond merging the cards, and the landing gate.

## Contents

Five branches merged with `--no-ff` onto main `85a2d7578`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-62](../fq-62-python-audit-command-row-load-sensitive/README.md) | `PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE` | The parallel Lean-audit test records its calls under its own lock; the thread-safety hypothesis was refuted and the row was not reproduced |
| [FQ-63](../fq-63-w45-subcommand-host-report-trust/README.md) | `W45-SUBCOMMAND-HOST-REPORT-TRUST` | Reports are bound by `report_sha256` in their invocation record or row for row by the `.qo` checkpoints; registers `HOST-REPORT-AUTHENTICATION` and `SUBCOMMAND-HOST-REPORT-SCOPE` |
| [FQ-61](../fq-61-null-system-configuration-ambiguity/README.md) | `NULL-SYSTEM-CONFIGURATION-AMBIGUITY` | Rule 14v travel across a file's configurations by source identity and body digest; its measurement did not run, so the follow-up stays open with its REMAINING text |
| [FQ-65](../fq-65-release-site-premises-partially-instrume/README.md) | `RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED` | `site_premise_blockers` splits the seven release-site premises; an off-by-default census records every blocker set |
| [LOG-VSNPRINTF-OVERRUN-WITNESS](../log-vsnprintf-overrun-witness/README.md) | — | ASan witness of the cmetrics/ctraces log-buffer overrun under a non-NULL `log_cb`; no verdict moves; registers `LOG-VSNPRINTF-RET-OVERRUN-ROUTE` |

USER DIRECTION 2026-12-13 (recorded by FQ-63): "launch one card per remaining
named follow-up". USER DECISION 2026-12-15 (recorded by the witness card):
"Yup, we inject both two census and implementation cards to the current
cycle. launch them."

## Decisions

- **Merges.** Every conflict was in the generated report index
  (`docs/reports/INDEX.md`) and the active-report count of
  `docs/reports/README.md`; both were regenerated. No source conflict and no
  integration fix commit.
- **Amendments.** All five `integration-amendments.json` files applied in
  merge order with `--profiles-base origin/main`, unfiltered: no register
  duplicated an id already registered or retired. Three follow-ups retired
  (`PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE`,
  `W45-SUBCOMMAND-HOST-REPORT-TRUST`,
  `RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED`), three registered
  (`HOST-REPORT-AUTHENTICATION`, `SUBCOMMAND-HOST-REPORT-SCOPE`,
  `LOG-VSNPRINTF-RET-OVERRUN-ROUTE`) and `NULL-SYSTEM-CONFIGURATION-AMBIGUITY`
  amended in place; the matrix holds 1,129 follow-ups before and after.
- **Lean count.** 693 → 695 (`QCore.NullConfigurationTravel`,
  `QCore.ReleaseSitePremises`); the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `548ba39e8`:

- Rust: 801 units, 11,537 passed, 0 failed, 27 ignored.
- fmt, Clippy, both reevaluation examples and the submodule check exit 0.
- Lean: 695 audits.
- Provider fmt, Clippy, package build, verify-all and verify exit 0.
- Provider tests exit 101: one failure,
  `artifact_dependencies_are_only_schemas_and_serialization`
  (`providers/conformance/tests/packages.rs`). It is not caused by this
  batch: no fq16 card touches `providers/`. Main's own commit `85a2d7578`
  (every provider now depends on `quirin-provider-plugin`) broke it, and main
  fixed it in `b8630d7a5`, which this branch does not contain; the test is
  not changed here. Cargo stopped at that failing binary (17 test binaries
  run, 39 passed, 1 failed), so the provider binaries after it did not run in
  this gate and no full provider count is recorded.
- Python: 938 tests, 1 failure: the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved). After the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/fq16-gates/full/gate.json`. `land.py publish` is owed.
