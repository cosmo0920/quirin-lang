# Scoped gate

`scripts/gate_scope.py --base 6cc887374` on `761cfc41f`: exit 0, 8 steps. The
commit after it changes this file only.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy | 0 | |
| lean | 0 | 1 audit (scoped) |
| python | 0 | 939 tests |
| rust-suite | 0 | 837 units, 12,019 passed, 0 failed, 27 ignored, 152 filtered |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

Also exit 0:

- `python3 -m unittest discover -s scripts/tests`, run apart: 939 tests;
- `check_lean_audits.py`: 717 audits, run before the first commit on the same
  `proof/`;
- Clippy with Rust 1.100.0 for Linux and `x86_64-pc-windows-msvc`, all targets of
  `qcore-core`, `qcore-c-gateway`, `quirin-source-analysis` and `qcore-audit`. Its
  first run failed on one needless `format!` in a control, fixed in `761cfc41f`;
- the LLP64 fixture scan: 0 counted;
- [`scripts/mutations.py`](scripts/mutations.py): 45 of 45 caught, then the
  unchanged controls green.

Both databases were read with binaries built from `0f5149385`; no file under
`crates/*/src` changed after it. The full audit was not run. The raw record is
`private/gate/gate.json` in the card's worktree.
