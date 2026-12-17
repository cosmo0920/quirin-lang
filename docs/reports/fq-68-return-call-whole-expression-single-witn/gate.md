# FQ-68 gate (scoped card gate)

Measured at tip `c0ae34d0b` (code commit `840a86221`), base `f1d65b9b5`.
Command: `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base f1d65b9b5 --out private/gate`
(scoped; never `--full`). Lean step: none planned, because the card changes nothing under `proof/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests, 0 skipped |
| clippy qcore-audit / qcore-c-gateway / qcore-compiler / qcore-verification / quirin-audit-plugin-measure | 0 each | |
| rust-suite (13 targets) | 0 | 88 passed, 0 failed, 0 ignored |
| **gate_scope** | **0** | 9 steps passed |

Separately:

| Command | Exit | Counts |
|---|---|---|
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 693 Lean audits passed |
| Windows-target clippy (`cargo clippy -p qcore-c-gateway --test return_position_modeled_call --test adversarial_never_safe --target x86_64-pc-windows-msvc -- -D warnings`) | 0 | |
| LLP64 fixture scan on `return_position_modeled_call.rs` | 0 | 0 found |
| `apply_amendments.py … --check` | 0 | retires 1 |
| `check_report_hygiene.py` | 0 | |
| mutation harness (`mutations/run_mutations.py`) | 0 | see README §3 |

Private logs: `private/gate/gate.json`, `private/gate/rust-suite/summary.json`,
`private/fq68/gate.log`, `private/fq68/lean-audits.log`, `private/fq68/win-clippy.log`.
