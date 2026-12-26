# Scoped gate

`scripts/gate_scope.py --base 8d1b6b17a` on `954b1d40d`: **exit 1**. One failure was
this card's and is fixed in `68d8b5334`; the other ten are the base's.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean | 0 | 1 audit (scoped) |
| python | 1 | 939 tests, 4 failed |
| rust-suite | 101 | 853 units, 12,336 passed, 7 failed, 27 ignored, 152 filtered |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

**This card's.** `qcore-audit::test::sync_prepass_retention`: its fixture never
initialised the condvar it destroys, which is the defect. The fixture now does. The
test was rerun alone: 1 passed. The whole gate was not run again after that one
line and this report.

**The base's.**

- `verdict_lock_matches` in `cg22_callback_open_actuals`,
  `onigmo_user_crate_fixtures`, `openssl_nonnull_argument_premise`,
  `retention_descriptor` and `source_review_unknown_sweep`: known on the base.
- `the_reserved_spellings_are_unused_by_tracked_contracts` in
  `qcore-contract::test::bounds_contract`: not on the card brief's list. It reads
  only tracked contracts, and a comment in `flb_opentelemetry_metrics.qv` says
  `result_set`. That file, the test and `crates/qcore-contract` are the base's,
  byte for byte. It was not run in a checkout of the base.
- Python: `test_the_census_covers_the_suite` and three tests of
  `test_gateway_verdicts` (five suites with no verdict lock): known on the base.

Also exit 0:

- `check_lean_audits.py`: 733 audits, on the same `proof/`;
- Clippy 1.100.0 for Linux and `x86_64-pc-windows-msvc`, all targets of
  `qcore-core`, `qcore-c-gateway`, `quirin-source-analysis` and `qcore-audit`;
- the LLP64 fixture scan: 0 counted;
- [`scripts/mutations.py`](scripts/mutations.py): 64 of 64 caught, run on a copy of
  `5d4e2828d`.

Both databases were read with binaries built from the base and from `5d4e2828d`; no
file under `crates/*/src` changed after it. The full audit and the full gate were not
run. The raw record is `private/gate/gate.json` in the card's worktree.
