# Gate record

`scripts/gate_scope.py --base 68ec4a45e --out private/gate` at `e2e14a711`,
through `private/toolchain/env.sh`, with 3 build jobs and 3 test runners. The
script chose the whole workspace itself, because the diff reaches
`qcore-c-gateway`. Later commits change only records.

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| lean | 0 | 737 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 860 units; 12,516 passed, 0 failed, 27 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

Of the Rust suite, `qcore-c-gateway` is 380 units: 5,744 passed, 0 failed,
13 ignored.

An earlier gate at `13e419dae` failed one Python test,
`test_committed_tables_equal_generated`: the generated rule registry had been
edited by hand. `e2e14a711` changes its source, `registry.toml`. That gate was
stopped before its Rust suite.

Also run, outside the gate: Windows-target Clippy, `cargo clippy -p
qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings`,
exit 0. No Windows or macOS test was run.
