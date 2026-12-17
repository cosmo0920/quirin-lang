# FQ-78 gate record

The scoped card gate ran as `scripts/gate_scope.py --base 892c0d37b --out
private/gate`, through `private/toolchain/env.sh`, at `ab149c897` (the code
tip; later commits change records only). `--full` and `--landing` were not
used. The tool chose its full mode because the diff reaches
`qcore-c-gateway`. The rust-suite waited about 50 minutes in the shared queue
and then ran.

| Step | Exit | Counts / note |
|---|---:|---|
| submodules | 0 | `third_party/libevent` `d82464a2` |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| lean (`check_lean_audits.py`, a proof root changed) | 0 | **696** audits |
| python (`unittest discover -s scripts/tests`) | 0 | **938** tests, OK |
| **rust-suite** (`run_test_binaries.py`) | **101** | 802 units, 848 summaries; **11,549 passed, 7 failed**, 27 ignored, 152 filtered |
| probes (`reevaluation_probe`, `reevaluation_followup`) | 0, 0 | |

**All seven failures predate this card.** The card branch sits on
`origin/main`'s `fa88eb594`. Each failure is the
`legacy_joined_leak_witness::settle` debug assertion ("the replay must
reproduce the custody work list"):

- `contextual_recursion` (2 tests);
- `handoff_direct_call`, `nullable_lazy_constructor`, `parenthesised_callee`
  and `relational_postconditions` (1 test each);
- `qcore-audit` `no_build_cli::the_call_boundary_acceptance_fixtures_read_as_recorded`.

At `fa88eb594` without this card's change (a `git archive` built in private
scratch space), the six gateway failures reproduce identically, and the
`qcore-audit` test fails with the same assertion. The four gateway binaries
re-run at `892c0d37b` and `bf3bc6e91` pass. Registered as
`FQ78-SCALAR-FLAG-LOOP-REPLAY-ASSERT`.

An earlier attempt at `e03a80933` was stopped before its rust-suite ran. Its
Python step had failed on the missing verdict lock for the new suite, which
`ab149c897` adds.

Also run, each exit 0:

- Windows target: `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings`.
- `cargo clippy -p qcore-c-gateway --all-targets -- -D warnings`.
- Targeted tests: `adversarial_never_safe` (6), `fq78_publication_nested_store_reader` (8, including the lock), `publication_custody` (37), `lexical_closure_nested_assignment` (4), `refused_store_hand_on` (7), `leak_pin_audit` (16).
- Gateway lib tests filtered to `publication` and `lexical_nested_assignment`: 60.
- `gate_lean.py` for the new module, its vectors and its audit: 14 `#print axioms`, using only `propext`, `Quot.sound` and `Classical.choice`.
- `gateway_verdicts.py check`: 56 locks.
- `gen_decision_vectors.py --check`, `apply_amendments.py --check`, `check_report_hygiene.py` and `build_docs_index.py`.
- The LLP64 fixture scan over the changed test and source files: 0 counted.

Logs are in `private/gate/` of the card worktree.
