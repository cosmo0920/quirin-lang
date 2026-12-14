# FQ-15: P0-UNIT-TEST-ASSERTION-PATH-LEAKS

USER DIRECTION 2026-12-13: "Launch a card for the remaining named
followups." Card FQ-15, follow-up `P0-UNIT-TEST-ASSERTION-PATH-LEAKS`
(effort S, area gateway, triaged by FT-4). Base `b5b08dea4`, semantic
commits `2f484c641` (declaration, pins, controls) and `e5c33e4eb` (the
controls' verdict lock). Fluent Bit 046accf6 (prepared tree
`private/fb-046accf6`, read only).

**Increment.** The follow-up names three provisional Unsafe librdkafka unit
tests whose leaks sit on an `RD_UT_ASSERT` failure return, each behind a
condition that calls an uncontracted function, so the failing branch's
feasibility was not validated. Re-measured at base, `ut_testSameSubscriptions`
is already `Unknown` with no leak: SETTLED-LEAK-OTHER-REFUSAL-SCHEDULE's rule
84 found no witness for its four leaks (every path to them passes a refused
hand-on or condition call), so `verifyValidityAndBalance0` needs nothing
here. For the two acknowledge tests the card takes the follow-up's first
discharge, the condition callee's body: `ut_ack_get_type`
(`rdunittest_acknowledge.c:195-221`, `static`) is declared in
`qcore-provider-librdkafka` (`librdkafka/topic_partition_constructors.qv`),
every parameter borrowed, a scalar `i32` result, naming the
`rk_plugin_callback_closure` premise its partition release names. Its body
returns `-99`, which is no enumerator, when the lookup misses, so every
`RD_UT_ASSERT(ut_ack_get_type(...) == T, ...)` can fail: the early
`return 1` is a path of the function, taken exactly when the test fails.
With the declaration the condition is a declared borrowing call, the
analyzer reads the branch on its scalar result, and `ut_case_acknowledge_accept`'s
leak (`:264`) rests on no refused test. The two rows stay provisional `Unsafe`, now validated as
test-failure leaks of the test's own message (the class CURRENT-UNSAFE-TRIAGE
recorded as true positives for `rdhttp.c` and the OIDC tests). Neither is an
upstream defect. No analyser, rule or Lean change, so no Lean parity is due.
Measured unit-scoped (`current --selection`, the two units) at base and
tip: no status moves (6 Safe, 102 Unknown, 2 Unsafe, 2 not projected at
both); 31 refusal leaves leave 11 rows of `rdunittest_acknowledge.c`, every
leak stays (31 = 26 condition refusals and 5 `interior-borrow-ended`
leaves). One finding corrects the follow-up's text:
`ut_case_acknowledge_multiple_partitions`' leaks are not behind
`ut_ack_get_type` but behind `err == RD_KAFKA_RESP_ERR_NO_ERROR` after the
uncontracted `rd_kafka_share_acknowledge_type` (§4), whose body returns
errors, so they are feasible on the same reading.

## 1. Check before building

- `git log --oneline b5b08dea4 --grep P0-UNIT-TEST-ASSERTION-PATH-LEAKS`:
  no commit. The entry is open in `docs/reviews/r0_3/acceptance_matrix.json`.
- `ut_testSameSubscriptions` moved provisional Unsafe -> Unknown after the
  follow-up was written, by SETTLED-LEAK-OTHER-REFUSAL-SCHEDULE
  ([report](../archive/language-and-tooling/settled-leak-other-refusal-schedule/README.md),
  §3): "no witness for its four leaks". The base measurement below
  reproduces that (§4).
- The acknowledge rows were not touched by any later record (`git grep`
  over `docs/` outside the archive finds only the triage and queue rows).

## 2. Why the body, not a scope rule

The follow-up offers two discharges: validate the failing branch's
feasibility from the condition callee's contract or body, or classify
assertion-failure exits of test code as out of the reported scope.

- **Scope.** No mechanism scopes test code today. A gateway rule that
  recognised librdkafka's `RD_UT_ASSERT` expansion (`fprintf`, the
  `rd_unittest_assert_on_failure` arm, `return 1`) would be a
  library-specific reading of preprocessed text, and a rule that dropped
  leaks past any refused condition would change premise P1 (rule 84: "an
  edge no refinement proves infeasible is taken") for every leak in the
  corpus, beside refused statements that P1 keeps. Both are scope or premise
  decisions this card does not take.
- **The body.** `ut_ack_get_type` has a body in the unit, so its result set
  can be read. It returns `-99` at `:208` (no map entry for the key) and
  `:220` (no batch covers `offset`), and otherwise the type the covering
  batch stores. `-99` is none of the enumerators (`-1` to `3`,
  `rdkafka_share_acknowledgement.h:36-43`), so every comparison the tests
  assert can be false. That is the feasibility the follow-up asks for, under
  the analyzer's own path reading: the map's content is not modelled, so
  whether the key was found is not decided. Whole-program, the failing arm
  is taken only when librdkafka's map or the test's setup is wrong, which is
  exactly when the test fails. That is why the leak is a test-failure leak
  and not an upstream claim.

## 3. What changed, file by file

| File | Change |
|---|---|
| `providers/qcore-provider-librdkafka/contracts/librdkafka/topic_partition_constructors.qv` | New section and declaration `ut_ack_get_type` (one trusted assumption, the body read in its comment) |
| `providers/qcore-provider-librdkafka/contracts.lock` | `quirin-audit pin --crate qcore-provider-librdkafka --function ut_ack_get_type` at 046accf6, 1a9b0d532 and 66910c10 (one insertion; 257 pinned, 0 flexible) |
| `providers/qcore-provider-librdkafka/contract-inventory.lock`, `contracts.json` | `providers/contracts.py sync` (module 5 -> 6 declarations, 17 -> 24 clauses; one premise entry) |
| `providers/qcore-provider-librdkafka/src/main.rs` | The crate's premise census 223 -> 224 (`every_premise_is_a_formula`) |
| `crates/qcore-c-gateway/tests/assertion_condition_callee.rs` | New controls (§5) |
| `crates/qcore-c-gateway/tests/locks/assertion_condition_callee.verdicts.lock` | The suite's verdict lock (4 cases), written by `scripts/gateway_verdicts.py sync` |

Nothing under `crates/*/src` or `compiler/src` changes. No rule file, Lean
module or generated document changes.

**The declaration.** `rkshare` and `topic` are borrowed: the key is the
callee's own (`rd_kafka_topic_partition_new` copies `topic`) and is
released before it returns. `RD_MAP_GET` (`rdmap.h:362-365`) writes only the
map's scratch members `key` and `value`, and every typed-map macro writes
them before reading them, so the dangling `key` left after the destroy is
never read and nothing the caller passed is kept or released. `partition`
and `offset` are scalars. The enumeration has the negative enumerator `-1`,
so its type is `int` on both LP64 and LLP64: `i32`. The partition release
may run an rk_conf callback (as `rd_kafka_topic_partition_destroy` states),
so the declaration names `rk_plugin_callback_closure`. The upstream files
read (`rdunittest_acknowledge.c`, `rdkafka_share_acknowledgement.h`,
`rdmap.h`, `rdkafka_partition.c`) are byte-identical at 66910c10,
1a9b0d532 and 046accf6.

**Pins.** The live lock set is tied to Fluent Bit 26af7778, which is on no
tree on this host (the brief's upstream checkout is ce0a03ae). The entry is
reviewed at the three revisions above. An identity is matched by body
digest, so the declaration is in force on 26af7778 if the body is
unchanged there; that revision was not read (§7).

## 4. Measurement

Unit-scoped `quirin-audit current --selection` over Fluent Bit 046accf6
(`private/fb-046accf6`, read only), the two units holding the three rows
([selection](evidence/selection.json)), with the opt-in provider selection of
each side's own tree (`opt_in_providers.py`, user load path) and checkers
built by `providers/package.py checkers`
([run.sh](scripts/run.sh), [rows.py](scripts/rows.py)). Both runs used one
release binary built at base (`8909d609…`; the card changes no Rust the
binary contains, the declaration is read from the side tree's load path),
each on its own `git archive` tree, each through `gate_slot.py audit`.
A first attempt without the checker build was refused before analysis
(`QI014`, checker package not a directory) and is not counted.

| run | tree | started / finished (UTC) | exit | Safe / Unknown / Unsafe / not projected | leak / unknown_alias / unsupported leaves |
|---|---|---|---:|---|---|
| base | `git archive b5b08dea4` | 00:16:00 / 02:26:26 | 0 | 6 / 102 / 2 / 2 | 4 / 89 / 1,275 |
| tip | `git archive 2f484c641` | 00:16:00 / 02:26:31 | 0 | 6 / 102 / 2 / 2 | 4 / 89 / 1,244 |

**The three rows** ([moved-rows.json](evidence/moved-rows.json)):

| Row | Base | Tip | Leaks (exit <- acquisition) | Failing condition |
|---|---|---|---|---|
| `rdunittest_acknowledge.c::ut_case_acknowledge_accept` | Unsafe | Unsafe | `:264` <- `:261` | `ut_ack_get_type(...) == ACQUIRED`: declared now, no refusal (4 leaves removed) |
| `rdunittest_acknowledge.c::ut_case_acknowledge_multiple_partitions` | Unsafe | Unsafe | `:541` <- `:533`, `:541` <- `:534`, `:545` <- `:534` | `err == RD_KAFKA_RESP_ERR_NO_ERROR` after `rd_kafka_share_acknowledge_type` |
| `rdkafka_sticky_assignor.c::ut_testSameSubscriptions` | Unknown, no leak | Unknown, no leak | none | (rule 84 withdrew them before this card) |

`multiple_partitions`' leaks are the messages `msg2` and `msg3` on the first
two `err` assertions (`msg1` is handed to the uncontracted acknowledge call,
which marks it). Their conditions read `err` from
`rd_kafka_share_acknowledge_type` (`rdkafka_share_acknowledgement.c:1012-1041`),
whose body returns `rd_kafka_share_acquire`'s error code, `__INVALID_ARG`
or `__STATE` on its early paths: a non-`NO_ERROR` result is feasible, so
these leaks rest on the same reading as the accept row's, through a refused
statement rather than a refused test (P1 takes both edges of a test on an
unmodelled scalar). The card's declaration removes this row's five
`ut_ack_get_type` condition refusals, and five `interior-borrow-ended`
leaves on `topic1`/`topic2` (the refused condition handed the names, which
borrow `rd_kafka_topic_name`'s result, on; a declared borrowing call keeps
the borrow).

**Every changed row** (11, all `rdunittest_acknowledge.c`, no status
move, no leaf added): `ut_case_acknowledge_accept` (-4),
`ut_case_acknowledge_multiple_partitions` (-10), `ut_case_acknowledge_type_reject` (-1),
`_type_release` (-1), `ut_case_bsearch_boundary_offsets` (-4),
`_first_entry` (-2), `_last_entry` (-2), `_middle_entries` (-2),
`ut_case_error_gap_record` (-1), `ut_case_error_invalid_type` (-1),
`ut_case_reacknowledge_delivered` (-3). Each removed leaf is a
`ut_ack_get_type` condition refusal, except the five borrow leaves above.
The nine Unknown rows keep other refusals (the uncontracted acknowledge
APIs). `ut_ack_get_type`'s own row is unchanged (Unknown: its map and list
reads). No row moved to or from `Safe`, and no row moved to `Unsafe`.

**Against the prediction.** Predicted: no status move, the condition
refusals removed, the leaks kept. As predicted, plus the five borrow
leaves, which were not predicted (explained above).

**Pinned routes** (`quirin-audit measure --declared`) cannot run on this
host (no `build/cycle19` inputs or baselines) and were not run. For the
integrator: the same rows exist in corpus and twelve-home (librdkafka at
66910c10, the file byte-identical); expected no status move and the same
leaf removals.

## 5. Controls

`crates/qcore-c-gateway/tests/assertion_condition_callee.rs` runs the real
Clang-backed gateway on the measured shape of `ut_case_acknowledge_accept`
(an owned test object, a one-line `RD_UT_ASSERT` whose condition calls
`ut_ack_get_type`, then the release), loading the production module:

| Test | Contracts | Expected |
|---|---|---|
| `the_declared_condition_publishes_the_failing_assertion_leak` | object + production module | `Unsafe`, one leak, the leak the only leaf (no refusal naming the callee) |
| `the_undeclared_condition_is_refused` | object only | `Unsafe`, one leak beside ``call to uncontracted function `ut_ack_get_type` in branch condition`` (the base reading) |
| `a_release_before_the_assertion_owes_nothing` (negative) | both | declared: `Safe`, certificate rechecks; undeclared: `Unknown`, the refusal only, no leak |
| `the_declaration_borrows_every_parameter` | text | every parameter `resource_borrowed`, `resource_return_none`, the premise, no release or retention clause |
| `verdict_lock_matches` | | the four analysed cases against `locks/assertion_condition_callee.verdicts.lock` |

The fixture spells the 64-bit offset `long long`; the enumeration has a
negative enumerator, so Clang gives it `int` on both targets (rule 12u).
LLP64 scan: 0 counted.

## 6. Findings

- **A refused condition call and a refused statement read the same value
  differently for an unmarked identity.** `if (u_get(5) != 1) return 1;` and
  `t = u_get(5); if (t != 1) return 1;` both publish the leak of an object
  the call does not touch (a probe at base): P1 takes both edges of a test
  it cannot decide. That is the analyzer's stated premise and this card
  keeps it; it is why a declaration, not a withdrawal, is the discharge.
  Not registered: no verdict is wrong by it.
- **Test-failure leaks stay provisional Unsafe by design.** The acknowledge
  rows join the CURRENT-UNSAFE-TRIAGE class (29 `RD_UT_ASSERT` leaks in
  `rdhttp.c` and the OIDC tests, recorded there as true positives). Scoping
  unit-test failure exits out of the report would be a user decision on the
  verdict's scope; the follow-up offered it only as an alternative to the
  discharge taken here, so nothing is registered for it.

## 7. What stays open

Nothing of the follow-up. The 26af7778 identity of the new pin is not
reviewed on this host (no tree at that revision); the integrator's pin
review at the live revision covers it, as for every insertion.

## 8. Files likely to conflict

`providers/qcore-provider-librdkafka/contracts.lock`,
`contract-inventory.lock`, `contracts.json` and `src/main.rs` (the premise
census) if another card in the batch edits a librdkafka contract;
regenerate with `quirin-audit pin` and `providers/contracts.py sync`.
`topic_partition_constructors.qv` (appended section).

## 9. Gate

Scoped gate `scripts/gate_scope.py --base b5b08dea4 --out private/gate`
(no `--full`, no `--landing`), started on `2f484c641`; logs under the
worktree's `private/gate/` and `private/fq15/` (not committed).

| Step | Exit | Counts / note |
|---|---:|---|
| submodules, fmt, clippy (root and the four scoped crates), provider fmt and clippy | 0 | |
| provider package build, verify-all, verify | 0 | |
| python (in the gate) | 1 | 3 failures: the new gateway suite had no verdict lock yet; fixed by `e5c33e4eb` |
| python, rerun on `34d979228` (`python3 -m unittest discover -s scripts/tests`) | 0 | 922 tests OK |
| rust-suite (45 targets, 7 packages) | 0 | 297 units, 5,428 passed, 0 failed, 12 ignored |
| provider-test (in the gate) | 101 | one failure: the gate's prebuilt packages went stale when `e5c33e4eb`/`34d979228` were committed during the run (`inputs_sha256` mismatch) |
| provider-test, rerun with packages rebuilt on `34d979228` | 0 | 82 summaries, 224 passed, 0 failed (`every_premise_is_a_formula` at 224) |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 | |
| Lean: none planned; `check_lean_audits.py` (lean slot) | 0 | 656 audits |
| Windows-target clippy, `qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc` | 0 | |
| LLP64 fixture scan over the card's tests | 0 | 0 counted |
| `providers/contracts.py sync` / `check` | 0 / 0 | |
| `scripts/gateway_verdicts.py check --base b5b08dea4` | 0 | 12 locks |
| `apply_amendments.py --check`, `check_report_hygiene.py` | 0 / 0 | |
