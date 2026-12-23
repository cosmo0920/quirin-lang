# Scoped gate

`scripts/gate_scope.py --base f569fb9c4` on `503c3c9e6`: exit 0, 13 steps. The
commit after it changes this file only.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| python | 0 | 939 tests |
| rust-suite | 0 | 837 units, 11,989 passed, 0 failed, 27 ignored |
| provider package build, verify-all, verify, fmt, clippy | 0 | 5 packages |
| provider-test | 0 | 243 passed, 0 failed, 1 ignored |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

Also exit 0:

- the new tests in a clean clone: `qcore-contract` and `qcore-audit` library
  tests, `current_cli`, `named_contract_providers`. A first clone without
  `third_party/libevent` failed one existing test
  (`configured_all_unknown_gap_report_is_valid`), which reads that submodule;
- `python3 -m unittest discover -s scripts/tests`, run apart;
- `check_lean_audits.py`: 717 audits;
- Clippy with Rust 1.100.0 for Linux and `x86_64-pc-windows-msvc`, whole
  workspace, all targets;
- `providers/contracts.py check`; `unittest discover -s providers/tests` (46
  tests); `providers/package.py checkers`; `providers/check_sdk_release.py`
  with CI's arguments (a first call without them was a usage error);
- the LLP64 fixture scan: 0 counted.

The raw record is `private/gate/gate.json` in the card's worktree.
