# Scoped gate

`scripts/gate_scope.py --base 6cc887374` on `e39de484e`: exit 0, 13 steps. The
commit after it changes this file only.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| python | 0 | 939 tests |
| rust-suite | 0 | 838 units, 12,025 passed, 0 failed, 27 ignored |
| provider package build, verify-all, verify, fmt, clippy | 0 | |
| provider-test | 0 | 243 passed, 0 failed, 1 ignored |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

A first run, on `c871f9fa1`, exited 1: `test_report_hygiene` found a stale
report index, because this report was added to the tree while the gate ran. Its
other 12 steps passed.

Also exit 0:

- the new and changed test targets in a clean clone (`qcore-contract` and
  `qcore-audit` library tests, `local_provider_roots`,
  `named_contract_providers`, `no_build_cli`, `current_cli`);
- `python3 -m unittest discover -s scripts/tests`, run apart: 939 tests;
- `check_lean_audits.py`: 717 audits;
- Clippy with Rust 1.100.0 for Linux and `x86_64-pc-windows-msvc`, whole
  workspace, all targets;
- `providers/contracts.py check`; `unittest discover -s providers/tests` (46
  tests); `providers/package.py checkers`; `providers/check_sdk_release.py`;
- the LLP64 fixture scan of the changed Rust files: 0 counted. A first call fed
  it a diff instead of paths and was discarded.

The raw records are `private/gate/gate.json` (first run) and
`private/gate2/gate.json` in the card's worktree.
