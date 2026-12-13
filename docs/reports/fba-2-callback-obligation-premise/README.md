# FBA-2: CALLBACK-CANDIDATE-OBLIGATION-PREMISE

Base `56f0bf31b` (main), branch `card/fba-2`, implementation commit `187f3b723`.
Discharges named follow-up `CALLBACK-CANDIDATE-OBLIGATION-PREMISE` (recorded by
`CALLBACK-CANDIDATE-LITERAL-PREMISE`, batch FB-A).

## Increment paragraph

**FBA-2: CALLBACK-CANDIDATE-OBLIGATION-PREMISE (2026-12-13).** Discharges
`CALLBACK-CANDIDATE-OBLIGATION-PREMISE` (batch FB-A, base `56f0bf31b`, gateway
rule 57 amended in place, contract specification C04.5/C04.9–C04.11;
[report](../../reports/fba-2-callback-obligation-premise/README.md)). Extends
`LiteralPremises::withdraws_candidate` in
`crates/qcore-c-gateway/src/legacy_literal_premise.rs` to also withdraw any
callback candidate carrying a declared loop-owner (rule 10p),
thread-synchronization, or lifecycle obligation (rule 10q), so
`Parser::candidate_withdrawn` and `Parser::candidate_contract` treat it as
having no contract in force on every candidate path (invocation, composition,
registry, constructed member). Adds positive and negative fixture controls
across all three obligations plus registry and constructed-member paths in
`crates/qcore-c-gateway/tests/callback_literal_premise.rs`
(`an_obligation_carrying_candidate_has_no_contract_in_force`, LLP64-clean) and
unit test `an_obligation_carrying_declaration_withdraws_a_callback_candidate` in
`legacy_literal_premise.rs`. Extends Lean `QCore.CallbackCandidatePremise`
(`CandidateEnvironment`, `hasObligation`, `withdrawn`) and
`proof/AuditCallbackCandidatePremise.lean` with 12 new audited theorems (30
total, axioms within `propext` and `Quot.sound`). No verdict lock or corpus
expectation moved.

## What changed, file by file

- `crates/qcore-c-gateway/src/legacy_literal_premise.rs`: extended
  `LiteralPremises::withdraws_candidate` to return `true` when `function` is in
  `self.loop_owner`, `self.thread_sync`, or `self.lifecycle` (in addition to
  `self.malformed.is_some()` and `!self.declared(function).is_empty()`). Added
  unit test `an_obligation_carrying_declaration_withdraws_a_callback_candidate`.
- `crates/qcore-c-gateway/src/legacy_callback_route.rs`: updated the doc comment
  on `Parser::candidate_withdrawn` (which already delegates to
  `self.literal_premises.withdraws_candidate` and is called on every candidate
  path: `classified_in` and `candidate_contract` for registry and constructed
  member registrations).
- `crates/qcore-c-gateway/tests/callback_literal_premise.rs`: added synthetic
  declarations `q_loop` (`requires resource_loop_owner(t, read)`), `q_sync`
  (`requires resource_thread_sync(t, cond_signal)`), `q_life`
  (`requires resource_lifecycle(t, start)`), and `q_life_drop`
  (`requires resource_lifecycle(p, destroy)` beside `resource_released`), with
  negative controls (`each_loop`, `each_sync`, `each_life`, `list_life`,
  `op_loop`) and positive controls (`each_plain`, `list_plain`, `op_plain`) in
  `an_obligation_carrying_candidate_has_no_contract_in_force`.
- `proof/QCore/CallbackCandidatePremise.lean`: introduced `CandidateEnvironment`
  extending `Environment` with `loopOwner`, `threadSync`, and `lifecycle`;
  defined `hasObligation`; extended `withdrawn` to include `hasObligation e n`;
  updated the existing 18 theorems to the extended guard and added 12 new
  theorems.
- `proof/AuditCallbackCandidatePremise.lean`: registered all 12 new theorems in
  the axiom audit (30 audited theorems total).
- `docs/agents/rules/57.md`: amended rule 57 in place with the obligation
  withdrawal and its Lean/Rust bindings; regenerated `docs/agents/gateway.md`
  and `docs/agents/README.md` via `python3 scripts/gen_rule_docs.py`.
- `docs/QCORE_CONTRACT_SPEC_r0_3.md`: updated §C04.5 ("When the declared
  function is passed as a callback candidate") to include `resource_loop_owner`
  (C04.9), `resource_thread_sync` (C04.10), and `resource_lifecycle` (C04.11).

## Theorems added (`QCore.CallbackCandidatePremise`)

12 new theorems added and audited in `proof/AuditCallbackCandidatePremise.lean`
(30 audited theorems in the module, all within `propext` and `Quot.sound`; zero
`sorry`, zero `admit`, zero project axioms):

- `a_loop_owner_candidate_is_missing`: a candidate with `e.loopOwner n = true`
  is classified `.missing` by `guarded`.
- `a_thread_sync_candidate_is_missing`: a candidate with `e.threadSync n = true`
  is classified `.missing` by `guarded`.
- `a_lifecycle_candidate_is_missing`: a candidate with `e.lifecycle n = true`
  is classified `.missing` by `guarded`.
- `no_obligation_means_each_set_false`: `hasObligation e n = false` implies all
  three obligation predicates (`loopOwner`, `threadSync`, `lifecycle`) are
  `false`.
- `cand_loop_owner_was_applied` / `cand_loop_owner_refuses`: vector for
  `flb_input_collector_running`'s loop-owner identity shape (applied before,
  refused after).
- `cand_thread_sync_was_applied` / `cand_thread_sync_refuses`: vector for
  `pthread_cond_signal`'s thread-sync identity shape (applied before, refused
  after).
- `cand_lifecycle_was_applied` / `cand_lifecycle_refuses`: vector for
  `flb_start`/`flb_stop`'s lifecycle identity shape (applied before, refused
  after).
- `cand_lifecycle_releasing_was_releasing` /
  `cand_lifecycle_releasing_refuses`: vector for `flb_destroy`'s lifecycle
  releasing shape (releasing registry before, refused after).

The existing 18 theorems (`a_contracted_class_has_no_premise`,
`applied_only_over_premise_free_identities`,
`releasing_only_over_premise_free_candidates`,
`the_guarded_decision_applies_only_where_the_old_did`,
`the_guarded_registry_releases_only_where_the_old_did`, etc.) were tightened
to require/conclude `hasObligation e _ = false` as well.

## Rust binding and controls

- **Binding:** `LiteralPremises::withdraws_candidate` in
  `crates/qcore-c-gateway/src/legacy_literal_premise.rs` checks
  `self.malformed.is_some() || !self.declared(function).is_empty() || self.loop_owner.contains(function) || self.thread_sync.contains(function) || self.lifecycle.contains(function)`.
  `Parser::candidate_withdrawn` reads it first in `classified_in`, and
  `Parser::candidate_contract` reads it for both registry registrations (rule
  13w) and constructed member registrations (rule 12o).
- **Unit control:**
  `legacy_c::literal_premise::tests::an_obligation_carrying_declaration_withdraws_a_callback_candidate`
  verifies withdrawal for `loop_op`, `sync_op`, and `life_op`, and admission
  for `plain` and `undeclared`.
- **Integration controls:**
  `an_obligation_carrying_candidate_has_no_contract_in_force` in
  `crates/qcore-c-gateway/tests/callback_literal_premise.rs` verifies:
  - negative controls `each_loop` (`q_loop`), `each_sync` (`q_sync`),
    `each_life` (`q_life`) refuse with `callback-uncontracted` naming the
    callee;
  - negative control `list_life` (`q_life_drop`) refuses as a non-releasing
    registry (`callback-`);
  - negative control `op_loop` (`q_loop` via `q_op_new` without run facts)
    refuses with `callback-uncontracted` naming `q_loop`;
  - positive controls `each_plain`, `list_plain`, and `op_plain` remain `Safe`.
- **LLP64 hygiene:** `llp64_fixture_scan.py` (default and `--strict`) reports
  `0 counted, 0 found` on `crates/qcore-c-gateway/tests/callback_literal_premise.rs`.

## What stays open

Nothing for `CALLBACK-CANDIDATE-OBLIGATION-PREMISE`: the follow-up is fully
discharged and retired in `integration-amendments.json`.

## Findings

No verdict lock, pinned expectation or corpus lock moved (the scoped gate's
Rust suite and Python suite pass with no lock file in the diff); all 13 shipped
obligation-carrying declarations (`flb_start`, `flb_stop`, `flb_destroy`,
`flb_input_collector_{running,pause,resume,delete}`,
`pthread_cond_{init,destroy,signal,wait,timedwait}`, `pthread_join`) are now
withdrawn whenever met as callback candidates.

## Files likely to conflict

- `crates/qcore-c-gateway/tests/callback_literal_premise.rs` (FBA-3 also
  touches `q_op_new` / `q_op_destroy` in this file; our edits are additive at
  the end of each section)
- `docs/agents/gateway.md` and `docs/agents/README.md` (generated by
  `scripts/gen_rule_docs.py`)
- `docs/reports/INDEX.md` and `docs/reports/README.md` (generated by
  `scripts/build_docs_index.py`)

## Gate table

Host toolchain: `Ubuntu clang version 21.1.8 (6ubuntu1)`, Lean `4.35.0`.
Implementation commit measured: `187f3b723`.

| Command | Exit | Counts | Log / receipt |
|---|---:|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 56f0bf31b --out private/gate` (scoped, head `187f3b723`) | 0 (`ok: true`) | submodules 0; fmt 0; clippy 0; rust-suite 760 units, 11072 passed, 0 failed, 25 ignored, 152 filtered; probe-reevaluation_probe 0; probe-reevaluation_followup 0; lean 0 (1 audit module); python 922 tests, 0 skipped | `private/gate/gate.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 652 Lean audits (733 build jobs) | `private/gate-slot/20261213T065519Z-253070-lean.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --all-targets -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261213T065344Z-219615-build.json` |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py --strict crates/qcore-c-gateway/tests/callback_literal_premise.rs` | 0 | 0 counted, 0 found | stdout |
| `python3 scripts/apply_amendments.py docs/reports/fba-2-callback-obligation-premise/integration-amendments.json --check` | 0 | valid, retires `CALLBACK-CANDIDATE-OBLIGATION-PREMISE` | stdout |
