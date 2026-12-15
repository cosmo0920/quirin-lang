# FQ-38: CG21-NORETURN-TYPED-ACTUAL-STATEMENTS

USER DIRECTION 2026-12-13: "Launch a card for the remaining named
followups." Card FQ-38 (Batch I; triaged by
[FT-3](../ft-3-followup-triage/README.md), effort S, area gateway), follow-up
`CG21-NORETURN-TYPED-ACTUAL-STATEMENTS`. Base `004c14071`; branch
`card/fq-38-cg21-noreturn-typed-actual-statements`.

**Increment.** **FQ-38** retires `CG21-NORETURN-TYPED-ACTUAL-STATEMENTS`
because it was already discharged. CONTRACT-NORETURN-AND-BORROWED-TAILS
(`554588b99`) registered it: 34 `rd_kafka_crash` statements in 26
librdkafka functions pass a member chain as `rk`. Rule 10k(3)'s typed
call-actual reader admits them, not rule 11o's statement hook, so they kept
their continuation. Rule 15y (GAPO-RETURN-CORRECTNESS, `539117e78`, a
descendant of the registering commit) closes that gap at every lowering.
After the CFG is built, `Parser::settle_no_return_nodes` reads every node
that still has a successor and calls a declared `resource_no_return()`
callee. A discarded whole call takes rule 11o's decision (`call_exits::decide`
over this body's Clang resolution). Every other such node is refused. This
card adds the follow-up's missing control: two route-G controls for an
`rd_kafka_crash`-shaped statement whose `rk` actual is a parenthesised member
chain of one or two links. With rule 15y disabled, both controls were
`Unsafe`, which shows the statement hook does not end these paths. The card
also re-measured the arbiter (section 3). It changes no analyser code, Lean
module, contract, lock or verdict.

## 1. Check before building

- `git log --oneline 004c14071 --grep CG21-NORETURN-TYPED-ACTUAL-STATEMENTS`
  finds only `554588b99`, the registering commit.
- The registering commit is an ancestor of `539117e78`
  (GAPO-RETURN-CORRECTNESS task B, rule 15y).
- [Rule 15y](../../agents/rules/15y.md) amends rule 11o's statement hook,
  which read only `classify_simple`'s and rule 12h's instruction. "Every CFG
  node that still has a successor and whose instruction calls a callee the
  environment declares `resource_no_return()` … is settled". That is the
  follow-up's DISCHARGE line: "the path-end hook consulted for a declared
  call statement whichever route admits its actuals (rule 11o's Clang
  noreturn resolution unchanged)". Rule 11o's own text now says so too
  ("amended by rule 15y").
- `legacy_no_return_paths.rs::called` matches every `LegacyInstruction`
  variant. A call admitted by any route, including rule 10k(3)'s typed
  actual reader, is therefore seen.
- GAPO's measurement settled 119 `rd_kafka_crash` nodes in 29 functions, all
  `PathEnd`/`NoReturn`. It kept no per-function rows (its parity JSON was
  pruned), so it could not show that the 26 functions of this follow-up are
  among them. Section 3 shows it.

So the follow-up was discharged by the code but not by its stated evidence.
The card supplies the control and the measurement.

## 2. What changed

| file | change |
|---|---|
| `crates/qcore-c-gateway/tests/gapo_return_correctness.rs` | two route-G controls (below) |
| `crates/qcore-c-gateway/tests/fixtures/contracts/gapo_return_correctness.qv` | `gr_crash`, a synthetic declaration with `rd_kafka_crash`'s signature and clauses (all actuals `resource_borrowed`, `resource_return_none()`, `resource_no_return()`), without the librdkafka premise |
| `docs/reports/fq-38-cg21-noreturn-typed-actual-statements/` | this report, `integration-amendments.json`, `scripts/crash_path_ends.py`, `artifacts/` |

No change under `crates/*/src`, `compiler/src`, `proof/` or `providers/`.

Controls (`if (n > 0) { q_free(q); CALL } q_free(q);`, with `CALL` either
`gr_crash("f.c", 1, "subject", (b->rk), "assert: n");` or the two-link
`(p->b->rk)`):

- `a_no_return_call_with_a_member_chain_actual_ends_its_path`. With a
  `noreturn` Clang declaration the result is `Safe`, and the `gr_crash` node
  has no successor and is not an exit.
- `an_unestablished_no_return_call_with_a_member_chain_actual_is_refused`.
  With a plain declaration the result is `Unknown`, with no `gr_crash` node,
  and the refusal names "no-return contract of `gr_crash`". The contract
  alone ends no path, and the call does not continue.

BEFORE check: with the call to `settle_no_return_nodes` commented out in
this worktree (not committed), both new controls failed with `Unsafe`
(`DoubleRelease` at the second `q_free`). GAPO's two existing later-lowered
controls failed the same way, and the other four tests passed. The edit was
then reverted (`git checkout` of `legacy_c.rs`). So a member-chain actual
reaches the CFG by a route other than rule 11o's hook, and rule 15y is what
ends its path.

The suite is in `LEGACY_UNLOCKED_GATEWAY_TESTS`. No pinned expectation
changes; two tests are added. `gateway_verdicts.py check --base 004c14071`
passes.

No Lean change is due: no rule's behaviour changes. `QCore.ReturnCorrectness`
(`settled_path_end_only_when_established`, `settled_ends_or_refuses`,
`no_return_never_continues`) already states the settlement over
`QCore.CallExits.decide`.

## 3. Arbiter re-measured

This is the pinned corpus arbiter, Fluent Bit `66910c10`. It ran with
`run_pinned_audit.py --jobs 3 --inputs-root
/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs/build/cycle19`,
under `gate_slot.py audit`, with `QCORE_TYPED_PATH_PARITY` set. It ran after
`providers/package.py checkers` (exit 0) and `cargo build --release -p
qcore-audit --bin quirin-audit` (exit 0). The binary's sha256 is `4b146b23…`
([binary.sha256](artifacts/binary.sha256)). The card changes no analyser
source, so this binary is the base's analyser. Run exit 0, wall about 2 h
04 m (02:04 to 04:09 UTC, on a shared host).
[scripts/crash_path_ends.py](scripts/crash_path_ends.py) reads the stream.
It de-duplicates rows by unit digest, function and line, and compares them
with the registering card's arbiter output, `moved_but_not_holding` of
[path-ends-corpus.txt](../archive/contracts-and-premises/contract-noreturn-and-borrowed-tails/artifacts/after/path-ends-corpus.txt).
That list holds the 26 functions whose crash statements the statement hook
never saw. Result: [crash-path-ends-corpus.json](artifacts/crash-path-ends-corpus.json),
exit 0.

| measure | value |
|---|---|
| rule 11o statement-hook rows naming `rd_kafka_crash` | 67 lines in 44 functions, all `PathEnd`/`NoReturn` |
| rule 15y `no-return-node` rows naming `rd_kafka_crash` | 38 lines in 29 functions (406 raw rows across repeated CFG builds), all `PathEnd`/`NoReturn`, every one a whole discarded call |
| the follow-up's 26 functions with a rule 15y row | **26 / 26**, holding **34** settled lines: exactly the follow-up's 34 statements |
| settled outside those 26 | 3 functions (`rd_kafka_broker_op_serve`, `rd_kafka_msgset_writer_compress`, `rd_kafka_send`), 4 lines |
| refused (`Refused`) or embedded settlements | 0 |
| corpus function totals ([totals-corpus.txt](artifacts/totals-corpus.txt)) | 1,142 Safe / 27 Unsafe / 3,662 Unknown / 3 Pending, report sha256 `f8b14804…` |

So every crash statement of the follow-up now ends its path. Rule 15y reached
it, under rule 11o's own decision over Clang's `noreturn` resolution. None
keeps its continuation, and none is refused. The 38 lines in 29 functions
match GAPO-RETURN-CORRECTNESS's "38 lines of 29 functions" (its "119 nodes"
counts CFG nodes, not lines). The totals are the base analyser's: this card
changes no source, so no verdict can move, and none is claimed to. The
settled rows are archived in
[no-return-node-rows-corpus.jsonl](artifacts/no-return-node-rows-corpus.jsonl).

## 4. What stays open

Nothing from this follow-up.

## 5. Findings

- The follow-up was stale: it was registered before rule 15y landed, and
  rule 15y's measurement named the same callee but not the same functions.
  The retirement records the link between them.

## 6. Files likely to conflict

`crates/qcore-c-gateway/tests/gapo_return_correctness.rs` and its fixture
(appended sections only).

## 7. Gate

| command | exit | notes |
|---|---|---|
| `gate_slot.py build -- cargo test -p qcore-c-gateway --test gapo_return_correctness` | 0 | 8 passed (6 before + 2 new) |
| the same, with `settle_no_return_nodes` disabled (BEFORE probe, not committed) | 101 | 4 failed (both new controls, both GAPO later-lowered controls), all `Unsafe` |
| `python3 scripts/gateway_verdicts.py check --base 004c14071` | 0 | 20 locks, 317 top-level gateway tests |
| `cargo fmt --all -- --check` | 0 | |
| LLP64 scan over changed test files | 0 | 0 counted |
| `providers/package.py checkers` | 0 | |
| `run_pinned_audit.py` corpus `66910c10` (section 3) | 0 | |
| `python3 scripts/apply_amendments.py … --check` | 0 | |
| `python3 scripts/check_report_hygiene.py` | 0 | |
| scoped gate `gate_scope.py --base 004c14071 --out private/gate` (tip `3a9430743`) | 0 | 9 steps: submodules, fmt, 5 scoped Clippy runs, Python (933 tests, 0 skipped), Rust suite (15 targets incl. `gapo_return_correctness`; 108 passed, 0 failed, 2 ignored; 1,722 s) |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 663 Lean audits passed (no `proof/` change) |

Logs are private, in the card worktree: `private/gate/gate.json`, `private/gate/*.log`, `private/fq38/{corpus,lean,gate}.log`. Windows-target Clippy: `gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --test gapo_return_correctness -- -D warnings`, exit 0.
