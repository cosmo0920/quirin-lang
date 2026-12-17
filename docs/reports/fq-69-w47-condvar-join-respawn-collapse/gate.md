# FQ-69 gate

The scoped card gate was run on the records commit `3b921c94d`, whose code
equals the measured tip `c8d19d089`, with:

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base f1d65b9b5 --out private/gate`

The gate exited **1**. Logs are in the worktree's private `private/gate/`
and `private/m/gate.log`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (`cargo clippy --all-targets -- -D warnings`) | 0 | |
| lean (`gate_lean.py --module QCore.CondvarJoin --audit AuditCondvarJoin.lean`) | 0 | 1 module, 1 audit |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests |
| rust-suite (`run_test_binaries.py`) | 101 | 801 units, 11519 passed, **2 failed**, 27 ignored |
| probe `reevaluation_probe` | 0 | |
| probe `reevaluation_followup` | 0 | |

## The two rust-suite failures are inherited from the base

- `qcore-audit::lib` `no_build::tests::unknown_flags_repeats_and_bad_settings_refuse`
  (`crates/qcore-audit/src/no_build.rs:1521`) still asserts that
  `AssumedConfiguration::new(Some(("c99", ...)))` is an error.
- `qcore-audit::test::clang_gap_flags`
  `i01_dialects_outside_the_seven_are_refused`
  (`crates/qcore-audit/tests/clang_gap_flags.rs:75`) still expects `-std=c99`
  to be refused.

The base commit `f1d65b9b5` ("admit `CCompilerDialect::C99` (-std=c99)")
made c99 admitted. It changed `no_build.rs` but not these two tests. This
card does not touch `crates/qcore-audit` (`git diff --stat f1d65b9b5 HEAD --
crates/qcore-audit` is empty). Both tests concern dialect parsing, not the
rule 10q census, and both fail at the base whatever this card changes.
Fixing them is outside this card's scope, so they are not fixed here.

## Other checks

| Command | Exit | Counts |
|---|---|---|
| `cargo test -p quirin-source-analysis --test condvar_join_census --test condvar_join_lifecycle --test condvar_join_stop_paths` | 0 | 18, 14 and 8 passed |
| the same tests with the mark disabled (base behaviour) | 101 | the 2 new negative controls fail (`Discharged`) |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway -p quirin-source-analysis --all-targets -- -D warnings` | 0 | |
| LLP64 fixture scan over the diff | 0 | 0 counted, 0 found |
| `apply_amendments.py --check` | 0 | 1 retired, 1 registered |
| `check_report_hygiene.py` | 0 | |
| `check_lean_audits.py` (lean lane, full) | 0 | 693 audits passed |
