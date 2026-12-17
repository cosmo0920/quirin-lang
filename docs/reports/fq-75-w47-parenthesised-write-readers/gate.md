# FQ-75 gate record

The scoped card gate was run as `scripts/gate_scope.py --base 892c0d37b --out
private/gate`, through `private/toolchain/env.sh`, at `c28eae944`. The code
tip is `efc13ad54`, and later commits change only records. `--full` and
`--landing` were not used.

| Step | Exit | Counts / note |
|---|---:|---|
| submodules | 0 | `third_party/libevent` `d82464a2` |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`, scoped crates) | 0 | |
| lean (all: `proof/QCore.lean` changed, so `check_lean_audits.py`) | 0 | **696** audits passed |
| python (`unittest discover -s scripts/tests`) | 0 | **938** tests, OK |
| **rust-suite** | **not run** | After about 56 minutes the step was still at queue position 3 in the shared audit queue. A Fluent Bit audit held the slot, with two other cards' suites ahead. Per the brief, the gate was stopped (17:29–18:25 JST). |
| probes (reevaluation) | not run | They follow the rust-suite. |

**The rust-suite did not run.** Targeted runs instead, each in the `build`
lane at the code tip, all exit 0:

- `cargo test -p qcore-c-gateway --lib -- lexical_nested_assignment list_iteration container_publication logical_and_operand parenthesised_member_operand counted_users`:
  49 passed. This includes `parenthesised_write_readers_vectors_hold` and the
  new unit tests.
- `cargo test -p qcore-c-gateway --test adversarial_never_safe --test fq75_parenthesised_write_readers --test intrusive_list_iteration --test container_root_reach --test lexical_closure_nested_assignment --test sr5_soundness`:
  6 + 5 + 20 + 14 + 4 + 15 passed. `adversarial_never_safe` includes the new
  case, and `fq75_parenthesised_write_readers` includes its verdict lock.
- `gateway_verdicts.py sync --suite fq75_parenthesised_write_readers`: 18
  cases.
- `gate_lean.py` for `QCore.ParenthesisedWriteReaders`, its vectors and
  `AuditParenthesisedWriteReaders.lean`: 15 `#print axioms`, with only
  `propext`, `Quot.sound` and `Classical.choice`.
- Windows target: `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings`.
- The LLP64 fixture scan over the new and changed test and source files: 0
  counted.
- `apply_amendments.py --check`, `check_report_hygiene.py` and
  `build_docs_index.py`.

Private logs are in `private/gate/` and `private/fq75/` of the card worktree.
The integrator's full gate on the merged tip is the arbiter for the Rust
suite.
