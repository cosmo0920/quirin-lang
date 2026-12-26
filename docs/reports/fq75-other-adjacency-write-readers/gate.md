# Gate record

`scripts/gate_scope.py --base 8d1b6b17a7fcf649af8a62b7c3897116d497784b --out
private/gate` at `1cb1275d9`, through `private/toolchain/env.sh`. The code tip
is `836bb19ef`; later commits change only records.

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| lean (all audits) | 0 | **734** audits |
| python | **1** | 939 tests, 4 failures |
| rust-suite (whole workspace) | **101** | 854 units; 12,340 passed, 6 failed, 27 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

**The gate is red on failures the base already has.**

- Python, all four on the batch brief's list of base failures:
  `test_the_census_covers_the_suite` (52 unobserved units against a cap of 50;
  this card's new suite is excused by the test), `test_cli_check_passes`,
  `test_gateway_integration_test_enrollment` and
  `test_g_new_unenrolled_gateway_test_file_refused` (five other suites without
  a lock). They were not rerun on the base.
- Rust, `verdict_lock_matches` in `cg22_callback_open_actuals`,
  `onigmo_user_crate_fixtures`, `openssl_nonnull_argument_premise`,
  `retention_descriptor` and `source_review_unknown_sweep`: on the brief's list.
- Rust, `qcore-contract`'s `bounds_contract`
  `the_reserved_spellings_are_unused_by_tracked_contracts`: **not on the list**.
  `flb_opentelemetry_metrics.qv` uses `result_set`.

The six Rust suites were rerun with `crates/` restored to the base and again at
the tip. Their failure lines are identical, and every lock difference is a
`contracts_sha256`.

Other runs: Windows-target Clippy on `qcore-c-gateway` and
`quirin-source-analysis` (`--all-targets --target x86_64-pc-windows-msvc
-D warnings`), exit 0; the LLP64 fixture scan over this card's test files, 0
counted; `gateway_verdicts.py sync --suite
fq75_other_adjacency_write_readers`, 45 cases; `apply_amendments.py --check`
and `check_report_hygiene.py`, exit 0. Private logs are under `private/`.
