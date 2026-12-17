# FQ-82 scoped card gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 482b74789`
on tip `181f46e86` (code at `464b17e23`). The log is
`private/gate.log` and the steps are under `private/gate/` in the card worktree.
Scope: 25 Rust packages, the whole Lean step (a proof root changed) and the
Python suite. The provider gate was not reached.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| lean (`check_lean_audits.py`) | 0 | 696 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests |
| rust-suite (`run_test_binaries.py`) | 101 | 802 units, 11,558 passed, **7 failed**, 27 ignored |
| probe reevaluation_probe / reevaluation_followup | 0 / 0 | |
| **gate** | **1** | |

**The 7 failures were already on main** (commit `fa88eb594`), and no change of
this card causes them. Each one is the debug assertion in
`legacy_joined_leak_witness.rs:461` (`settle`), or in `no_build_cli`'s case its
consequence:

- `contextual_recursion`: `nondecreasing_or_unsupported_recursive_contexts_never_become_safe`
  and `unsupported_countdowns_and_invalid_resource_steps_never_publish`;
- `handoff_direct_call`: `the_other_shapes_stay_refused_without_a_leak`;
- `nullable_lazy_constructor`: `an_initialized_declaration_tested_next_reads_as_the_assignment`;
- `parenthesised_callee`: `a_for_clause_call_is_never_a_no_op`;
- `relational_postconditions`: `a_stored_result_branched_later_is_decided_only_where_read`;
- `qcore-audit::no_build_cli`: `the_call_boundary_acceptance_fixtures_read_as_recorded`.

The supervisor named exactly this set as pre-existing; a separate card is
fixing it. Every other unit passed, among them `literal_decay_readings`,
`adversarial_never_safe`, `indirect_access_sole_blockers` and the gateway
library's `return_call_actuals_vectors_hold`.

Additional checks:

- `cargo clippy --locked --target x86_64-pc-windows-msvc -p qcore-c-gateway
  --all-targets -- -D warnings`: exit 0.
- `gate_lean.py` on `QCore.ReturnCallActuals` and its vectors with
  `AuditReturnCallActuals.lean`: exit 0, 21 axiom lines, only `propext` and
  `Quot.sound`.
- The LLP64 fixture scan over the two changed fixture files: exit 0.
- `apply_amendments.py --check`: exit 0.
- `check_report_hygiene.py`: passed.
