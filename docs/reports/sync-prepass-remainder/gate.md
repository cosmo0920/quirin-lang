# Scoped gate

`scripts/gate_scope.py --base 9cf85bf70` on `45d7499fd`: exit 0, 8 steps. Later
commits change records only.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy | 0 | |
| lean | 0 | 715 audits |
| python | 0 | 938 tests |
| rust-suite | 0 | 833 units, 11,893 passed, 0 failed, 27 ignored |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

Also exit 0: Windows-target Clippy (`x86_64-pc-windows-msvc`, the three changed
crates, on `e0b828bd7`, whose Rust is the same) and the LLP64 fixture scan
(0 counted).

An earlier gate on `e0b828bd7` failed one Python test: the generated decision
vectors were not audited in `AuditCondvarJoin.lean`. `45d7499fd` adds them; that
gate was stopped before its Rust suite ended. The raw record is
`private/gate/gate.json` in the card's worktree.
