# Scoped gate

`scripts/gate_scope.py --base 68ec4a45e` on `524f979d7`: **exit 0**, 8 of 8 steps
([gate.json](gate.json)). The script chose the full Rust suite itself, because the
change reaches `qcore-c-gateway`. Only this page and `gate.json` were added after it.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean | 0 | 737 audits (736 on the base) |
| python | 0 | 939 tests, 0 failed |
| rust-suite | 0 | 860 units, 12,508 passed, 0 failed, 27 ignored, 152 filtered |
| of which `qcore-c-gateway` | 0 | 380 units, 5,736 passed, 0 failed, 13 ignored, 152 filtered (doc tests counted apart) |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

Also exit 0:

- Clippy for `x86_64-pc-windows-msvc`, all targets of `qcore-c-gateway` only;
- the LLP64 fixture scan: 0 counted;
- [`scripts/mutations.py`](scripts/mutations.py): 11 of 11 caught.

Not run: a full Fluent Bit audit, the landing gate, and the `046accf6` checkout.
