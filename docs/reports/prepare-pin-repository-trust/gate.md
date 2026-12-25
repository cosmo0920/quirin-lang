# Scoped gate

`scripts/gate_scope.py --base 8d1b6b17a` on `5d12a043b`: exit 1. Four steps
failed. Every failing test, and the format difference, was also run on a clean
clone of the base and fails there in the same way. The commit after it changes
this file only.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy (4 steps) | 0 | |
| python | 1 | 939 tests, 4 failed |
| rust-suite | 101 | 271 units, 3,174 passed, 1 failed, 9 ignored |
| provider package build, verify-all, verify, provider-clippy | 0 | |
| provider-fmt | 1 | |
| provider-test | 101 | 112 passed, 2 failed; stopped there |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

## Failing on the base too

- python: `test_cli_check_passes`, `test_gateway_integration_test_enrollment`,
  `test_g_new_unenrolled_gateway_test_file_refused`,
  `test_the_census_covers_the_suite` (52 unobserved units on both, cap 50).
- rust-suite: `qcore-contract` `bounds_contract`,
  `the_reserved_spellings_are_unused_by_tracked_contracts`
  (`flb_opentelemetry_metrics.qv` uses `result_set`).
- provider-fmt: `providers/quirin-provider-openssl/src/documented.rs`.
- provider-test: `quirin-provider-onigmo` `user_crate`, two tests (duplicate
  checker bindings).

`provider-test` stops at the first failing binary. The six packages it did not
reach were run apart with `--no-fail-fast`: 130 passed, 1 failed, 1 ignored, and
the same on the base. The failure is `quirin-provider-openssl` `user_crate`,
`the_crate_reads_as_a_user_crate_and_lists_in_a_user_load_path`.

## Also run

- `check_lean_audits.py`: exit 0, 733 audits. No Lean file changed.
- Clippy for `x86_64-pc-windows-msvc`, whole workspace, all targets: exit 0.
- The LLP64 fixture scan of the changed Rust files: 0 counted.
