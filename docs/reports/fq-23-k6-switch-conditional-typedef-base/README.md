# FQ-23: K6-SWITCH-CONDITIONAL-TYPEDEF-BASE

This card discharges the matrix follow-up `K6-SWITCH-CONDITIONAL-TYPEDEF-BASE`.
K6-DIRECT-POSITION-ACCESS registered it, and FT-4 triaged it (Batch F, row 55,
effort S, area gateway, no `depends_on`). USER DIRECTION 2026-12-13: one card
per remaining named follow-up. Base `31a4bc13c`. Gateway rule **10za**, Lean
module `QCore.SwitchConditional`.

## Increment

**FQ-23 (gateway rule 10za).** librdkafka's `rd_kafka_event_name` spells
`switch (rkev ? rkev->rko_evtype : 0x0)` over a formal
`const rd_kafka_event_t *rkev`. That `?:` was the function's only leaf. No
switch route decided it:

- the lexical switch routes do not read the typedef-spelled base;
- the elaborated condition route (rule 10s) has no value form for `?:`
  (`no value form of this card`);
- rule 10z reads no controlling expression.

The `struct` spelling, and the same expression stored in a temporary
(`int t = rkev ? rkev->rko_evtype : 0x0; switch (t)`), were already decided.

C evaluates a switch's controlling expression exactly once, before the jump
(C11 6.8.4.2p4). So `switch (F) S` performs the events of
`T t = F; switch (t) S` for a fresh temporary whose address is never taken.
Rule 10za runs only after every older switch route has refused. It hands `F`
to rule 10z as a statement position's full expression, which branches on the
deciding operand. Each edge is `F` with only the arm C evaluates there. The
switch then dispatches without a read, and every case entry stays a successor.
Any refused region, deciding operand or edge keeps the switch refusal byte for
byte.

Measured on the probes and the new locked suite: every switch row that moves
lands on the answer of its temporary twin, and nothing else moves. In the
locked suite seven rows move `Unknown -> Safe` and one moves
`Unknown -> Unsafe` (a real leak on a `default` path). The real
`rd_kafka_event_name` unit is measured in §4.

## 1. Re-verification

- `git log --oneline 31a4bc13c --grep K6-SWITCH-CONDITIONAL-TYPEDEF-BASE` is
  empty, and no code names the follow-up. The entry was open in
  `docs/reviews/r0_3/acceptance_matrix.json` and said what the triage says.
- The K6 probe harness (archived at
  `docs/reports/archive/wave-48/k6-direct-position-access/probes/`) was copied
  to a scratch integration test ([artifacts/fq23_probe_scratch.rs.txt](artifacts/fq23_probe_scratch.rs.txt)).
- At `31a4bc13c` it reproduced the source report's answers. The typedef switch
  is `Unknown`, refused as `unmodeled call, aggregate or indirect access in
  switch expression`. The struct switch, the typedef temporary, a typedef `if`
  over the same `?:` and a typedef `switch (rkev->rko_evtype)` are all `Safe`.
- The parity stream names the refusal. The typedef `?:` reaches
  `elaboration-condition`, which answers `no value form of this card`, and no
  later route is asked.

The sibling typedef cards (FQ-12 rule 61a, FQ-21 rule 61b, FQ-22 rule 68a)
were read and not merged. They widen the lexical readers to typedef-spelled
bases. This card reads no typedef: the edges go through the elaborator's
Clang-typed reading and the statement position's older routes, each with its
own cast boundary. So no cast boundary of the `struct TAG *` spelling is
bypassed (§5, `sw09`).

## 2. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/switch_conditional.rs` | New. Holds rule 10za's facts (`SwitchFacts`: older routes refused, regions read, deciding operands decided, edges decided) and the decision `admits`, a conjunction. Unit tests: every fact is needed, and `decision_vectors_hold` binds `admits` to the shared rows. |
| `crates/qcore-c-gateway/src/legacy_value_connective.rs` | A new site `Site::Switch` (parity position `value-connective-switch`) and the hook `connective_switch`. The root is the switch's expression node; edges are lowered as the statement site's are. The outcome is admitted only through `switch_conditional::admits`. Rule 10z's statement and return behaviour is unchanged. |
| `crates/qcore-c-gateway/src/legacy_c.rs` | One delimited hook (`FQ-23 hook`) in the `switch` arm. It is asked only when the lexical gate, the contracted call, the typed access and the call-bearing plan all refused. When it admits, the arm returns `Block[evaluation, Switch { expression_supported: true, .. }]`. |
| `crates/qcore-c-gateway/src/lib.rs` | `mod switch_conditional;`. |
| `crates/qcore-c-gateway/tests/vectors/switch_conditional.vectors.json` | New `decision-vectors/1` table `switch_conditional` (16 rows, every Boolean combination). |
| `crates/qcore-c-gateway/tests/switch_conditional.rs`, `tests/locks/switch_conditional.verdicts.lock` | New locked suite (23 cases, §5). |
| `crates/qcore-c-gateway/tests/unit/legacy_condition_acquisition.rs` | Re-pinned deliberately (§4). |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Rule 10za enrolled with two must-never-be-Safe cases: a read after release, and a descriptor closed on one case only. |
| `docs/agents/rules/10za.md` (new), `docs/agents/rules/10z.md` | The rule, plus one sentence in rule 10z naming the switch position as rule 10za's. `gateway.md` and the router were regenerated. |
| `proof/QCore/SwitchConditional.lean`, `proof/AuditSwitchConditional.lean`, `proof/QCore/Vectors/SwitchConditionalVectors.lean` (generated), `proof/QCore.lean` (generated) | Lean parity (§3). |

Nothing under `crates/*/src` changes behaviour other than through the new
hook. Every other route's answer is unchanged, because the hook is asked only
where the switch was the refusal.

## 3. Theorems (`QCore.SwitchConditional`)

The model imports `QCore.ValueConnectives` (its `VExpr`, `exec`, `cond_yes`,
`cond_no` and `run_reads`).

| Theorem | Statement |
|---|---|
| `switch_is_its_temporary` | On every store, `switch (F)` and `T t = F; switch (t)` select the same target and perform the same events, and those events are `F`'s exactly once. |
| `cond_switch_branches` | For `C ? A : B` the lowered events are `C`'s, then exactly the selected arm's, and the target is selected from that arm's value. |
| `reads_only_control_keeps_store` | A reads-only controlling expression leaves the store unchanged before the dispatch. |
| `firstIndex_lt` | A selected case index is in range. This is the helper for the next theorem. |
| `dispatch_over_approximates` | Every target C can select (a case entry, `default`, or past the switch) is a successor of the CFG's dispatch, so no case is pruned by value. |
| `the_decision_fails_closed` | `admits` holds only when all four facts hold. |
| `older_route_first` | When an older route decided, `admits` is false (hard invariant 3). |
| `any_refusal_keeps_the_switch_refusal` | A refused region reading, deciding operand or edge gives `false`. |
| `switch_conditional_vectors_hold`, `_count` (generated) | The 16 shared rows hold of `admits`. |

All ten are printed in `AuditSwitchConditional.lean`. Their axioms are at most
`propext` and `Quot.sound`. There is no `sorry` and no project axiom, and the
module builds under `-DwarningAsError=true`.

**Rust binding.** The Rust `switch_conditional::admits` is bound to the
`decision-vectors/1` rows by `decision_vectors_hold`. Each lowering's
correspondence with the model rests on rule 10z's own premises and is
maintained by review (trust boundary 28).

## 4. Measured verdict movement

**Probes** ([artifacts/probes.txt](artifacts/probes.txt), 29 bodies over the
K6 harness's generic contracts; [base](artifacts/probes-base-31a4bc13c.txt),
[tip](artifacts/probes-tip-37c8717b3.txt)). Eight rows differ, every one a
typedef-base switch over a value region:

- `?:`, `?:` with a `break`/fall-through body, GNU `?:`, `&&`, a nested `?:`,
  an arm `(*n)++`, and an unchecked base under `c ?` move `Unknown -> Safe`.
  Each is `Safe` in its temporary twin.
- The released base keeps `Unknown`. It loses the switch refusal and keeps
  `unknown_alias:rkev`, which is the twin's answer.
- The other 21 rows are unchanged. They are the struct spelling, the twins,
  the `if` and plain-switch controls, an uncontracted call arm, an acquiring
  arm, the cast arms and the `fd` arms.

**Locked suite at base.** The 23 cases run at `31a4bc13c`
([artifacts/locked-suite-at-base-31a4bc13c.txt](artifacts/locked-suite-at-base-31a4bc13c.txt))
differ from the lock in exactly 9 rows, all `sw` rows:

| Row | Base | Tip (= twin) |
|---|---|---|
| `sw01`, `sw02`, `sw03`, `sw04`, `sw10`, `sw12`, `sw13` | `Unknown` (switch refusal) | `Safe` |
| `sw11_typedef_descriptor_closed_on_one_case` | `Unknown` (switch refusal) | `Unsafe` (`leak`): `fd` is open on the `default` path, a reachable leak in the fixture's C |
| `sw06_released_typedef_base` | `Unknown` (`unknown_alias:rkev` + switch refusal) | `Unknown` (`unknown_alias:rkev`) |

No `tmp` twin and no negative control moves.

**Re-pinned pin.** `legacy_condition_acquisition.rs::every_refusal_arm_is_pinned`
pinned `switch (flag && r_borrow_code(p))` both as answering the desugaring's
`SwitchShape` arm and as keeping the position's refusal.

- The desugaring still answers `SwitchShape`.
- Rule 10za now lowers the switch after it, so the position is no longer the
  refusal.
- The row moved out of the loop and now asserts `SwitchShape` and `!refused`.
  This follows the precedent of rule 63's `ResidualRefused` row just below it.
- Its verdict is locked as `sw13_connective_call_switch`, with its twin
  `tmp13`.
- This is a unit test of the library, not a gateway integration suite under
  the lock allowlist.

**Other pinned expectations.** No other pinned expectation moves:
`gateway_verdicts.py check --base 31a4bc13c` passes (14 locks), and these
suites pass:

- `adversarial_never_safe`;
- `cg06_value_connectives`;
- `cg02_elaboration`;
- `k6_direct_position_access`;
- `access_path_position_residuals`;
- the library tests filtered on `condition_acquisition`,
  `switch_conditional` and `value_connective`.

The scoped gate runs the rest (§7).

**The production row.** The unit is librdkafka 2.15.0's `rdkafka_event.c` from
the prepared Fluent Bit `26af7778` tree, preprocessed `-E -P` from its
`compile_commands.json` entry, SHA-256
`f72d1539db8cc450222e24eb477e7303f41a6daf3664d22d122c99edcc087574`.
`rd_kafka_event_name` was analysed in that unit over the harness's generic
contracts (the K6 card's `unit_probe`, which approximates the unit-scoped run
for refusal reasons only):

At `31a4bc13c` the function's only diagnostic is the switch refusal
(`unmodeled call, aggregate or indirect access in switch expression`); at the
tip (`37c8717b3`) it has none, and its parity row is
`value-connective-switch`, admitted, region `conditional`. The `Unknown` the
probe prints is the whole unit's status over the generic contracts, not the
function's ([artifacts/unit-rd_kafka_event_name.txt](artifacts/unit-rd_kafka_event_name.txt)).

The opt-in `current` route was not run by the card (the shared audit queue).
The expected result is that `rd_kafka_event_name` moves `Unknown -> Safe` on
`current`; it is not measured.

## 5. Controls (`tests/switch_conditional.rs`, locked)

Each `sw` case has a `tmp` twin, which is the same function with
`int t = <control>; switch (t)`. `a_safe_switch_has_a_safe_twin` checks that a
`Safe` switch always has a `Safe` twin.

- **Positive.**
  - `sw01` is the `rd_kafka_event_name` reduction.
  - `sw02` uses GNU `?:`, `sw03` uses `&&`, and `sw04` is a nested `?:`.
  - `sw10` has a fall-through and `break` body.
  - `sw12` closes a descriptor on every case.
  - `sw13` is a connective whose right operand is a contracted call.
  - `sw05` is the `struct` spelling, which an older route decides; rule 10za
    is never asked.
- **Negative.**
  - `sw06`: a base released before the switch keeps `unknown_alias`.
  - `sw07`: an uncontracted call in an arm keeps the switch refusal. The twin
    names the call.
  - `sw08`: an acquisition in an arm keeps the switch refusal. The twin, which
    stores the descriptor, leaks; see Findings.
  - `sw09`: a cast arm `((const ev_t *)p)->rko_evtype` keeps the switch
    refusal, the same as the twin's `indirect memory access` refusal.
  - `sw11`: a descriptor closed on one case is `Unsafe` (`leak`). The
    dispatch prunes no case.
- **Adversarial corpus.** `switch-conditional-read-after-release` and
  `switch-conditional-leak-on-one-case` must never be `Safe`.

## 6. What stays open

Nothing of this follow-up stays open. The follow-up is retired in
[integration-amendments.json](integration-amendments.json). The `current`
route is not measured: the expected result for `rd_kafka_event_name` is
stated in §4, and the integrator's landing measurement covers it.

## Findings

- A switch over `C ? k_open(..) : 0` keeps its refusal (`Unknown`), while the
  temporary twin is `Unsafe` (`leak`). On the switch edge, `k_open(..)`
  becomes a discarded call statement, which the statement routes refuse. This
  is conservative, and the shape is contrived; no follow-up is registered.
- A switch over `?:` in the `struct` spelling is decided by the lexical switch
  route, and rule 10za is never asked. The two spellings now agree on every
  probe row.

## Files likely to conflict

- `crates/qcore-c-gateway/src/lib.rs` (one `mod` line).
- `crates/qcore-c-gateway/src/legacy_value_connective.rs` and
  `crates/qcore-c-gateway/src/legacy_c.rs` (the `switch` arm).
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` and
  `tests/support/rule_entry_points.rs` (appended entries; FQ-12, FQ-21 and
  FQ-22 append there too).
- `docs/agents/rules/10z.md`, plus the generated `docs/agents/gateway.md`,
  `docs/agents/README.md`, `proof/QCore.lean` and `docs/reports/INDEX.md`.

## Gate

Scoped card gate on `ee28c8e90` (base `31a4bc13c`):
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 31a4bc13c --out <worktree>/private/gate`,
exit 0, 8 steps passed. Logs are in the card worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | `third_party/libevent` at `d82464a2` |
| fmt | 0 | |
| clippy | 0 | |
| lean (all; `proof/QCore.lean` changed) | 0 | 658 audits passed |
| python | 0 | 933 tests |
| rust-suite | 0 | 767 units, 11,146 passed, 0 failed, 25 ignored |
| probe `reevaluation_probe` | 0 | |
| probe `reevaluation_followup` | 0 | |

Targeted checks before the gate, all exit 0:

- `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --all-targets -- -D warnings`;
- the LLP64 fixture scan (0 counted);
- `gateway_verdicts.py check --base 31a4bc13c` (14 locks);
- `gen_decision_vectors.py --check` (25 files);
- `apply_amendments.py --check`;
- `check_report_hygiene.py`;
- the scoped Lean build and audit of `QCore.SwitchConditional`.

This records-only commit (the gate record and the `rd_kafka_event_name` unit
result) follows the gated tip, and the gate is not rerun for it.
