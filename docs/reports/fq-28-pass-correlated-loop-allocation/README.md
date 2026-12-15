# FQ-28: PASS-CORRELATED-LOOP-ALLOCATION

Card for matrix follow-up `PASS-CORRELATED-LOOP-ALLOCATION` (registered by
LATER-DECLARATOR-INITIALISER-UNREAD, measured by PRIORITY0-ATTRIBUTION;
triaged by FT-4, Batch G, row 40, effort M, area gateway). USER DIRECTION
2026-12-13: one card per remaining named follow-up. Base `7990ad584`. Gateway
rule **11aa**, Lean module `QCore.PassCorrelatedLoop`.

## Increment

**FQ-28 (gateway rule 11aa).** Rule 11a's flow does not relate a test on a
loop counter to the pass, so in
`for (pass = 0; pass < 2; pass++) { … if (pass == 0) d = safe = alloc(); }`
(librdkafka `rd_kafka_sasl_safe_string`, `rdkafka_sasl_scram.c:214-249`, the
chained-assignment scram fixture) the abstract second pass re-acquired the
site over a live generation that only the bindings `safe` and `d` held, rule
11a shifted without refusing, and the overwritten bindings reported a
provisional leak at the allocation that no execution has. The card takes the
DISCHARGE's second branch: such a re-acquisition is now **named** as the
refusal `loop re-acquisition: only the counted loop's first pass runs the
acquisition, and the passes are not correlated`, and rule 42 withdraws the
earlier generation's leak under it. The premises (all positive): the `for`
header is `V = 0; V < N; V++` with a literal `N <= 127`; `V` is
frame-protected and unwritten in the body; the loop is inside no other loop;
the body spells no `goto`, `setjmp` family name, `volatile` or `asm`; the site
is produced in the true arm of `V == 0`, `0 == V` or `!V` with no loop between.
The rule only refuses: the scram shape goes provisional `Unsafe` (a leak) to
`Unknown`, no case becomes `Safe`, and every control keeps its verdict.

## 1. Re-verification

The entry was open at `7990ad584` and said what the triage says:
`git log --oneline 7990ad584 --grep PASS-CORRELATED-LOOP-ALLOCATION` is empty,
and the only code mention is the fixture's own comment
(`tests/chained_assignment.rs:115`). Measured at the base with a probe (not
committed): the scram shape is `Unsafe` with `Leak { acquisition_line: 28 }`
(the chain's line), as is the minimal shape
`for (pass = 0; pass < 2; pass++) { if (pass == 0) safe = q_alloc(); } q_free(safe);`.
No `depends_on`. The related, wider follow-up
`LOOP-GENERATION-COUNTER-CORRELATION` (a counted-loop fact that decides a
`pass == k` guard per iteration, snappy's `for (pass = 1; pass <= 2; pass++)`)
stays open; this card neither needs nor implements it.

**Sibling CB-2 (rule 11qc, branch `card/cb-2-correlated-member-store`, not on
main).** Read with `git show`, not merged. Rule 11qc drops identities on a
second test's false edge for two `if`s of the outermost block and explicitly
declines tests inside a loop; this card's mechanism is different (a refusal
at rule 11a's shift, no identity removed, no edge refined), so it does not
duplicate 11qc's `refine`/`drop_site`. Both add a field to `Parser` (11qc to
`Statement::If`, this card to the parser and `LegacyCfg`), so the integrator
should expect textual conflicts only (§6).

## 2. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/pass_correlated_loop.rs` (new) | The pure rule: `pass_header`, `first_pass_test`, `body_admits`, `Premises`/`guarded`, `uncorrelated`, `refuses`, `PASS_UNCORRELATED`, `MAX_LITERAL_BOUND`. |
| `crates/qcore-c-gateway/src/legacy_pass_correlated_loop.rs` (new) | The parser half: `PassLoops` (loop depth, active first-pass index, tentative and nested site ranges, admitted sites), `Parser::parse_loop_body`, `enter_pass_loop`/`leave_pass_loop`, `is_pass_test`/`note_pass_test`. Sites are numbered by the parser in source order, so an arm's sites are the range `next_site` advanced over. |
| `crates/qcore-c-gateway/src/legacy_c.rs` | Module registration; `Parser::pass_loops`; `LegacyCfg::pass_guarded_sites` (serde default, skipped when empty, so serialised IR is unchanged wherever the rule admits nothing); the `if` arm records a first-pass test's arm; the `for` arm enters and leaves the pass loop around its body; `while`/`do` bodies go through `parse_loop_body`; the built CFG takes the admitted sites. |
| `crates/qcore-c-gateway/src/legacy_list_iteration.rs` | A list iteration's body goes through `parse_loop_body` (one loop deeper). |
| `crates/qcore-c-gateway/src/legacy_loop_generations.rs` | `shift` takes the function's first-pass sites and, where rule 11a does not refuse and `uncorrelated` holds, reports `PASS_UNCORRELATED` and marks the possibly-live generation (under its shifted identity) unresolved; `refused_reacquisitions` reads the combined `refuses`. |
| `crates/qcore-c-gateway/src/legacy_loop_reacquisition_leak.rs` | Rule 42's reported-at test accepts either refusal description. |
| `crates/qcore-c-gateway/src/legacy_transfer.rs`, `legacy_leak_witness.rs`, `legacy_joined_leak_witness.rs` | The four `shift` calls pass `&cfg.pass_guarded_sites`. |
| `crates/qcore-c-gateway/src/legacy_recursion.rs` | `combine` keeps both halves' first-pass sites, the nonzero half's under its site offset. |
| `crates/qcore-c-gateway/src/legacy_probe_state.rs` | `pass_loops` classified `MonotoneFact` (balanced around loop bodies like `list_frames`; a declined probe's recorded site only adds a refusal). |
| `crates/qcore-c-gateway/src/lib.rs` | `mod pass_correlated_loop`. |
| `legacy_cfg_builder.rs`, `legacy_storage_duration.rs`, `legacy_joined_provenance.rs`, `tests/contract_dependencies.rs`, `tests/unit/{arm_obligations,legacy_c,legacy_settled_leak,legacy_probe_state}.rs` | The new fields threaded through constructors (empty); the probe-state test's pinned monotone list gains `pass_loops`. |
| `crates/qcore-c-gateway/tests/unit/pass_correlated_loop.rs` (new) | The single-source vectors, the exhaustive "off the premises it is rule 11a" check over all 256 inputs, and the token readers' controls. |
| `crates/qcore-c-gateway/tests/unit/legacy_loop_generations.rs` | `a_first_pass_site_names_the_uncorrelated_reacquisition` (the shift arm, its unguarded and released controls). |
| `crates/qcore-c-gateway/tests/vectors/pass_correlated_loop.vectors.json` (new) | `uncorrelated` (16), `refuses` (16) and `guarded` (9) rows. |
| `crates/qcore-c-gateway/tests/pass_correlated_loop.rs` (new), `tests/locks/pass_correlated_loop.verdicts.lock` (new) | 8 admitted cases and 14 controls end to end, pinned by a 22-case verdict lock. |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Rule 11aa enrolled (entry point `pass_correlated_loop::uncorrelated`) with three must-never-be-Safe cases: a first-pass allocation never released, an outer loop that reruns the first pass, and a body that writes the index back. |
| `crates/qcore-c-gateway/tests/chained_assignment.rs` | The scram fixture re-pinned: it now also asserts the rule 11aa refusal and no leak (its existing assertions, `!safe`, the two spellings equal, the old reading's refusal, are unchanged and still hold). |
| `proof/QCore/PassCorrelatedLoop.lean`, `proof/AuditPassCorrelatedLoop.lean` (new), `proof/QCore/Vectors/PassCorrelatedLoopVectors.lean` (generated), `proof/QCore.lean` (generated) | Lean parity. |
| `docs/agents/rules/11aa.md` (new), `docs/agents/rules/42.md` (amended), `docs/agents/gateway.md`, `docs/agents/README.md` (generated) | Rule text. |

Every change under `crates/*/src` is a behaviour change of rule 11aa (refusing
only) or the plumbing it needs; none is presented as an extraction.

## 3. Theorems (`QCore.PassCorrelatedLoop`, 12, all audited)

| Theorem | Statement |
|---|---|
| `guarded_iff_every_premise` | `guarded` holds exactly when all seven premises hold. |
| `first_pass_runs_eq` | on a counted loop `V = 0; V < n; V++` whose body never writes `V` (pass `k` runs with `V = k`), the passes with `V == 0` are `[]` for `n = 0` and `[0]` otherwise. |
| `the_first_pass_test_runs_at_most_once` | hence a first-pass arm runs at most once per execution of the loop. |
| `the_increment_never_wraps` | with a literal bound `n <= 127` and `v < n`, `v + 1 <= 127`: representable in `signed char` and wider, so `V` never returns to `0`. |
| `an_unguarded_site_is_rule_11a` | off the premises `refuses` is rule 11a's `decide = shiftRefused`. |
| `the_rule_only_adds_refusals` | every rule-11a refusal is still a refusal. |
| `a_fresh_acquisition_is_never_refused` | a first acquisition (site not present) is never refused. |
| `a_released_earlier_generation_is_not_refused` | with no possibly-live generation there is no refusal (`if (pass == 0) { p = alloc(); free(p); }` keeps `Safe`). |
| `a_guarded_live_reacquisition_is_refused` | on the premises, any possibly-live generation (current, previous or older) is refused. |
| `refuses_iff` | the combined refusal as a formula positive in every input. |
| `the_refusal_is_monotone` | more liveness, holders, unresolved effects or premises never withdraw a refusal: the settled state decides as every iterate did, the premise rule 42 reads `refused_reacquisitions` under. |
| `the_scram_shape_is_refused` | at the measured shape's second pass rule 11a shifts, rule 11aa refuses, and off the premises nothing is refused. |

`QCore.Vectors.PassCorrelatedLoopVectors` (generated from the JSON) adds
`uncorrelated_vectors_hold`, `refuses_vectors_hold`, `guarded_vectors_hold`.
No `sorry`, no axiom; `the_refusal_is_monotone` and `refuses_iff` are finite
case splits.

**What is not proved** (trust boundary 28): the token readers (header, test,
write reader), the parser's loop depth and site ranges, that `shift` is
handed the function's first-pass sites, and that a declined parser probe's
recorded sites can only add refusals.

## 4. Rust binding, controls and verdicts

* `tests/unit/pass_correlated_loop.rs::decision_vectors_hold` runs the three
  JSON tables against the Rust `uncorrelated`, `refuses` and `guarded`;
  `an_unguarded_site_is_rule_11a` checks the unguarded identity on all 256
  inputs; reader tests cover `pass_header` (bound 128, name bound, start 1,
  `--`, `<=` refused), `first_pass_test` (`pass == 1`, `!=`, conjunction,
  another name, `( pass ) == ( 0 )` refused) and `body_admits`.
* `tests/unit/legacy_loop_generations.rs::a_first_pass_site_names_the_uncorrelated_reacquisition`:
  the shift arm on a synthetic state, with the unguarded and released controls.
* `tests/pass_correlated_loop.rs` (verdict lock, 22 cases):

| Case | Verdict | Reading |
|---|---|---|
| `admitted_scram_shape`, `admitted_scram_shape_one_per_statement` | `Unknown` | rule 11aa refusal, no leak; the possibly-null `return safe` refusal stays. |
| `admitted_pass_equals_zero`, `_zero_equals_pass`, `_not_pass`, `_parenthesised_test`, `_arm_block`, `_declared_index` | `Unknown` | rule 11aa refusal, no leak. |
| `control_unguarded_allocation` | `Unsafe` | every pass allocates: the real leak stays. |
| `control_invariant_guard`, `_second_pass_test`, `_index_written`, `_bound_past_127`, `_name_bound`, `_start_one`, `_outer_loop`, `_loop_between_loop_and_test`, `_loop_inside_the_arm`, `_goto_in_body`, `_address_taken_index` | `Unsafe` | a premise withdrawn: no first-pass site, the base reading (leak) stays. |
| `control_volatile_index` | `Unknown` | no first-pass site; the base reading. |
| `control_released_on_the_first_pass` | `Safe` | a first-pass site with no live earlier generation: no refusal, `Safe` kept. |

### Verdict movement

| Lock or pin | Moved |
|---|---|
| `locks/pass_correlated_loop.verdicts.lock` | new (22 cases). |
| `tests/chained_assignment.rs` (unlocked legacy suite) | no pinned assertion flips: the scram test asserted `!safe` and not `Unsafe`; the card adds the refusal and no-leak assertions. Its run moves provisional `Unsafe` (leak at the chain) to `Unknown` (rule 11aa refusal), the move this follow-up asks for. |
| every other lock (`gateway_verdicts.py check --base 7990ad584`) | none. |

Route rows (not measured here; the audit slot queue held nine jobs): the
follow-up's own row, librdkafka `rdkafka_sasl_scram.c`
`rd_kafka_sasl_safe_string` and its unit on the corpus and twelve-home
routes, is predicted to go provisional `Unsafe` to `Unknown` (the upstream
function at Fluent Bit 046accf6, `lib/librdkafka-2.15.0`, meets every
premise: `int pass`, `for (pass = 0; pass < 2; pass++)`, `if (pass == 0) d =
safe = rd_malloc(len + 1);`, no `goto`). The corpus `Unsafe` figure is
predicted to return 13 -> 12; no STATUS edit is made, because the row was
not measured.

## 5. What stays open

* `LOOP-GENERATION-COUNTER-CORRELATION` (amended): following the one object
  precisely (a counted-loop fact that decides `pass == k` per iteration, so the
  re-acquisition is infeasible rather than refused) and snappy's
  `for (pass = 1; pass <= 2; pass++) { … if (pass == 1) … }` shape, whose start
  and bound this card's premises decline.

## 6. Findings, conflicts

* Rule 11a's `decide` reads only the previous and older generations, so at a
  re-acquisition the generation about to be overwritten (the current one)
  never enters its decision; rule 11aa therefore reads the current
  generation's liveness itself (`current_live`). Without it the first
  abstract re-acquisition of the scram shape would not be refused.
* Files likely to conflict: `legacy_c.rs` (the `Parser` struct and
  initialiser, the `if`/`for`/`while`/`do` parse arms, `LegacyCfg`),
  `legacy_probe_state.rs` (`PARSER_FIELDS`, the destructuring),
  `tests/unit/legacy_probe_state.rs`, `legacy_loop_generations.rs`,
  `legacy_cfg_builder.rs` and every `LegacyCfg` literal (CB-2 adds
  `correlated_guards` beside them), `legacy_recursion.rs::combine`, and the
  generated `proof/QCore.lean`, `docs/agents/gateway.md`,
  `docs/agents/README.md`, `docs/reports/INDEX.md`.

## 7. Gate

See [gate.json](gate.json) for the scoped gate's steps and exits.

Scoped gate (`gate_scope.py --base 7990ad584`, never `--full`/`--landing`) at
tip `e3e79e742`, logs in `private/gate/` of the worktree: **exit 0, 8 steps
passed**. submodules 0; fmt 0; clippy 0; Lean (whole `check_lean_audits.py`,
a proof root changed) 0, **661 audits passed**; Python 0, 933 tests OK;
rust-suite 0, 771 units, 11,188 passed, 0 failed, 25 ignored; both
reevaluation probes 0. The first run (tip `1649001ac`) failed its Python step
on three tests (rule 11aa unenrolled in the adversarial corpus and
`rule_entry_points.rs`; the generated vector theorems missing from the
audit), fixed in `e3e79e742` and stopped before its Rust suite.


| Command | Exit | Counts / log |
|---|---|---|
| `gate_slot.py lean -- gate_lean.py --module QCore.PassCorrelatedLoop --module QCore.Vectors.PassCorrelatedLoopVectors --audit AuditPassCorrelatedLoop.lean` | 0 | 2 targets, 1 audit; `private/log/lean3.log` |
| `cargo test -p qcore-c-gateway --lib -- pass_correlated_loop probe_state loop_generations loop_reacquisition recursion joined_provenance settled_leak` | 0 | 59 passed; `private/log/unit1.log` |
| `cargo test -p qcore-c-gateway` on 11 loop suites (chained_assignment, pass_correlated_loop, loop_reacquisition_leak, loop_site_generations, later_declarator_initialiser, settled_leak_joined, settled_leak_other_refusal, loop_switch_condition_calls, loops_recursion_budgets, va_loop_pointer_arg, loop_measure) | 0 | 85 passed; `private/log/targeted2.log` |
| `cargo test -p qcore-c-gateway` on 6 suites with first-pass-like fixtures | 0 | 121 passed; `private/log/targeted3.log` |
| `gateway_verdicts.py sync --suite pass_correlated_loop` | 0 | 22 cases |
| `gateway_verdicts.py check --base 7990ad584` | 0 | 17 locks, 316 suites |
| `cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` (Linux, Windows `x86_64-pc-windows-msvc`) | 0, 0 | `private/log/clippy1.log`, `private/log/clippy-win.log` |
| LLP64 fixture scan over the changed tests | 0 | 0 counted |
| `gen_rule_docs.py --check`, `gen_decision_vectors.py --check` | 0, 0 | |
