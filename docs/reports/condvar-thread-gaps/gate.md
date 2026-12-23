# Scoped gate

`scripts/gate_scope.py --base 61766de60` on `71117c574`: exit 0, 8 steps. The
commit after it changes this file only.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy | 0 | |
| lean | 0 | 1 audit (scoped) |
| python | 0 | 939 tests |
| rust-suite | 0 | 836 units, 11,964 passed, 0 failed, 27 ignored |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

Also exit 0:

- `python3 -m unittest discover -s scripts/tests`, run apart: 939 tests;
- `check_lean_audits.py`: 717 audits, on `c542c7490`, whose `proof/` is the same;
- Clippy with Rust 1.100.0 for Linux and `x86_64-pc-windows-msvc`, all targets of
  `qcore-c-gateway`, `quirin-source-analysis` and `qcore-audit`;
- the LLP64 fixture scan: 0 counted.

Both databases were read on `c542c7490`. The raw record is
`private/gate/gate.json` in the card's worktree.
