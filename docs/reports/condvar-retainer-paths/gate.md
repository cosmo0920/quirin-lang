# Scoped gate

`scripts/gate_scope.py --base 2e342f495` on `16d6da334`: exit 0, 8 steps. Later
commits change records only.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy | 0 | |
| lean | 0 | 1 audit (scoped) |
| python | 0 | 938 tests |
| rust-suite | 0 | 835 units, 11,923 passed, 0 failed, 27 ignored |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

Also exit 0:

- `check_lean_audits.py`: 716 audits, on `8bb122a2f`, whose `proof/` is the same;
- Clippy with Rust 1.100.0 for Linux and `x86_64-pc-windows-msvc`, all targets of
  the four changed crates;
- the LLP64 fixture scan: 0 counted.

An earlier gate on `8bb122a2f` was stopped while its Rust suite waited for a
slot, because review found that an untagged `struct` could unbalance the
confined-thread reader's scopes. `1416da1f3` refuses that shape. Both databases
were read again on it, and the moved rows are identical. The raw record is
`private/gate/gate.json` in the card's worktree.
