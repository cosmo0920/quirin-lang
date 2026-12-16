# SOURCE-REVIEW-GUARD-WITNESS-ALIAS: correlated guards key on a protected witness

Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS. The follow-up was registered by
SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (branch
`card/source-review-status-witness`, not on main when this card started).
Base `06e2c6c07`. This card extends gateway rule **11rb** with clause (3) and
extends the Lean module `QCore.SourceReviewStatusWitness`.

## Increment

**SOURCE-REVIEW-GUARD-WITNESS-ALIAS (gateway rule 11rb, clause 3).** The
source review's must-initialize walk records, after `if (g) { x = 1; }`, that
`x` is initialised whenever a later edge tests the same guard `g` with the
same truth value. It keyed that guard on any variable or member path, and it
forgot the guard only at assignments. A file-scope, `static`, `volatile` or
address-taken guard could change between the two tests. So could a pointee
such as `c->on`, a guard rewritten by `++`, `--` or a compound assignment,
and a guard that a loop rewrites before its next pass. Each of these left `x`
discharged on the review row. Now a guard is keyed only when its base is a
local or parameter that `status_witness::admitted` accepts (automatic, not
`volatile`, never address-taken) and no member of the path is reached
through `->`. Every named write to the base forgets the guard. On loop entry,
the walk drops every guard whose base the loop may write. The rule only
narrows, and the source review is never an input to a custody verdict. In the
locked suite, all 11 controls move from `Safe` to `Unknown`, and all 8 honest
shapes stay `Safe`. At Fluent Bit `26af7778b`, a Clang-AST pre-filter over
741 units flags 106. Over those units, one review row moves from `Safe` to
`Unknown`: `flb_storage_quarantine_chunk`, whose guard is
`ctx->storage_rejected_limit`. No custody verdict moves.

## 1. Check before building

`SOURCE-REVIEW-GUARD-WITNESS-ALIAS` is registered only in
`docs/reports/source-review-status-witness/integration-amendments.json` on
the base, and it is not in main's matrix. The gap is live at the base. In
`index_extent/source_observations.rs`, `extract_guard` and `guard_path` key on
any `DeclRefExpr` or `MemberExpr` chain. `invalidate_guard_base` runs only in
the `=` arm and at a `&x` call argument, and the loop arms leave
`guarded_init` intact. Under the base walk, all 19 cases of the new locked
suite are `Safe`, including the 11 controls (§4, base column, measured by
emitting the suite at the base sources, `private/measure/base-emit.json`).

## 2. What changed

| File | Change |
| --- | --- |
| `crates/qcore-c-gateway/src/status_witness.rs` | `guard_admitted(decl, through_pointer)`, `guard_reads(decl, through_pointer, written_in_loop)`; the `guard_reads` vector table bound in `decision_vectors_hold`; unit test `only_a_protected_direct_unrewritten_guard_is_read`. |
| `crates/qcore-c-gateway/src/index_extent/source_observations.rs` | `local_decls(params, body)` factored out of `protected_witnesses`, which still filters it through `admitted` and keeps its behaviour. `guard_decls` adds the function's `ParmVarDecl`s as automatic objects. `GuardKey.through_pointer` is set from `MemberExpr.isArrow`, and an absent flag counts as `->`. `Review::keyed_guard` filters `extract_guard` through `guard_admitted`, at the `IfStmt` that records a guard and at `on_edge`, which reads it. The `++`/`--`/compound-assignment arm now calls `invalidate_guard_base`. `drop_loop_written_statuses` also drops `guarded_init` entries whose base the loop may write. The unit test's `correlated_ok` now tests a local copy of `c->limit`, and the original `c->limit` form is asserted `Unknown` (`correlated_through_pointer`); see §6. |
| `crates/qcore-c-gateway/tests/source_review_guard_witness.rs`, `tests/locks/source_review_guard_witness.verdicts.lock` (new) | Locked suite: 8 honest shapes and 11 controls (§4). |
| `crates/qcore-c-gateway/tests/vectors/status_witness.vectors.json`, generated `proof/QCore/Vectors/SourceReviewStatusWitnessVectors.lean` | New table `guard_reads`: 32 rows, the whole input space. |
| `proof/QCore/SourceReviewStatusWitness.lean`, `proof/AuditSourceReviewStatusWitness.lean` | Guard model and theorems (§3). |
| `docs/agents/rules/11rb.md`, generated `docs/agents/gateway.md`, `docs/agents/README.md` | Clause (3). |
| `tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Rule 11rb enrols `file-scope-correlated-guard` and `pointer-member-correlated-guard`; custody stays non-`Safe` on both. |

No contract, provider, digest or other lock changes. No existing pinned case
moves.

## 3. Theorems (`QCore.SourceReviewStatusWitness`, guard section)

The guard model reuses the module's `Write`, `possible`, `valueAfter`,
`statusAfter` and `passes`. The walk forgets a guard at every named write it
reads, exactly as it forgets a status. `guardObject d tp` is the object the
guard path reaches. For `g` and `g.f` it is the witness `d` itself. For a
path through `->` it is a pointee the function does not own, modelled as a
non-automatic, address-taken object.

- `admitted_guard_value_is_stable`: for an admitted guard (`guardAdmitted d tp`),
  if the walk still holds the guard after any sequence of writes C allows on
  its object, the object's value at the second test is the value `g` that the
  first test saw.
- `admitted_guard_test_agrees`: as a consequence, both tests take the same
  branch (`(valueAfter g ws != 0) = (g != 0)`).
- `admitted_guard_holds_on_every_pass`: a guard that survives loop entry has
  the first test's value at the start of every pass.
- Necessity: `pointer_guard_misreads`, `static_guard_misreads`,
  `volatile_guard_misreads` and `address_taken_guard_misreads`. Each
  exhibits allowed writes under which the walk still holds the guard while
  the value differs.
- Fail-closed: `pointer_guard_is_refused`, `unadmitted_guard_is_refused`,
  `loop_written_guard_is_dropped`.
- `guard_rule_only_narrows`: a keyed guard is admitted, reached without a
  pointer, and not written by an enclosing loop.
- `the_honest_guard_is_read` (non-vacuity). Helpers: `guardReadsArgs_sound`,
  `guardObject_admitted`.
- Generated: `guard_reads_vectors_hold` (32 rows), bound to Rust by
  `status_witness::tests::decision_vectors_hold`.

That is 14 theorems plus 1 generated vector theorem. The module now has 34
theorems plus 2 vector theorems. Each depends only on `propext`,
`Classical.choice` and `Quot.sound`, or on no axioms
(`gate_lean.py` on the module, its vectors and its audit, exit 0,
`private/measure/lean1.log`). Premises, stated but not proved:

- faithful Clang extraction of the declaration (storage class, qualifiers,
  every `&`, `isArrow`) and of every statement naming the base (trust
  boundary 28);
- that the walk forgets the guard at every named write. The Rust side
  discharges this with `invalidate_guard_base` in the `=` arm, the
  `++`/`--`/compound arm (new) and the `&x` call-argument arm; the locked
  controls exercise each one.

A parameter counts as `automatic = true`: it is an object of the activation
with automatic storage duration.

## 4. Controls (locked suite `tests/source_review_guard_witness.rs`)

Sinks `use_int(int)`, `mutate(void)`, `cond(void)`, `lookup(void)`, and a
file-scope `int g_flag`. Each row is the source review's row for `subject`.
`Unknown` rows carry the observation `argument 1 of use_int: initialization
of automatic x is unproved`.

| Case | Base walk | Card |
| --- | --- | --- |
| honest `local_guard` (`int f = c; if (f) x = 1; mutate(); if (f) use(x)`) | Safe | Safe |
| honest `local_negated_guard` (`!f` / `f == 0`) | Safe | Safe |
| honest `parameter_guard` | Safe | Safe |
| honest `local_pointer_guard` (`char *p = lookup(); if (p) … if (p != 0)`) | Safe | Safe |
| honest `local_struct_member_guard` (`s.on`) | Safe | Safe |
| honest `loop_not_writing_guard` | Safe | Safe |
| honest `guard_inside_loop_body` | Safe | Safe |
| honest `short_circuit_local_guard` (`if (f && d)`) | Safe | Safe |
| control `file_scope_guard` (`g_flag`, `mutate()` between) | **Safe** | Unknown |
| control `static_guard` | **Safe** | Unknown |
| control `volatile_guard` | **Safe** | Unknown |
| control `address_taken_guard` (`*p = 1` between) | **Safe** | Unknown |
| control `address_taken_parameter_guard` | **Safe** | Unknown |
| control `pointer_member_guard` (`c->on`, `mutate()` between) | **Safe** | Unknown |
| control `increment_rewrites_guard` (`f++`) | **Safe** | Unknown |
| control `compound_assignment_rewrites_guard` (`f |= d`) | **Safe** | Unknown |
| control `while_body_rewrites_guard` | **Safe** | Unknown |
| control `do_body_rewrites_guard` | **Safe** | Unknown |
| control `for_body_rewrites_guard` (write in the body; independent of SOURCE-REVIEW-FOR-INCREMENT-ORDER) | **Safe** | Unknown |

The parent suite `source_review_status_witness` keeps its lock unchanged
(4 passed).

## 5. Measured verdict movement

**Units.** The guard path runs in every function the source review reads, so
the universe is every production unit of a profile library in the compile
database at Fluent Bit `26af7778b`. That is 741 `.c` files under `src/`,
`plugins/`, `lib/cmetrics/src`, `lib/ctraces/src`, librdkafka, chunkio and
monkey, excluding tests, examples and benchmarks. They come from a fresh
`quirin-audit prepare` checkout, `private/fb-26af7778b`, cloned from the
read-only checkout.

**Pre-filter.** `private/measure/prefilter.py` (SHA-256 `fd1438bd…`) streams
`clang -ast-dump=json` with each unit's production compile command. It reads
only `FunctionDecl` chunks and records each one's file. A function is flagged
when all of these hold:

- an `if` on guard `K` has a branch that writes an uninitialised automatic
  scalar or pointer local `x`;
- a later condition tests the same `K`;
- a call passes `x` as an argument after that test;
- `K` is a guard the card no longer keys or now forgets. Its base is
  non-automatic, `volatile` or address-taken; or the path uses `->`; or the
  base is rewritten by `++`, `--` or `op=`; or it is written by a loop that
  is entered after the recording `if` and contains a later test of `K`.

This over-approximates every row the card can move: the review reports a
missing local only as a call argument. All 741 units scanned (0 errors).
Flagged: 105 units and 134 functions defined in the unit's own file
(`fluent_bit` 85, librdkafka 12, cmetrics 5, monkey 2, chunkio 1;
`private/measure/prefilter.json`, `06ae159f…`). Reasons: address-taken 97,
`->` 95, loop-written 50, read-modify-write 15, non-automatic 9. The header
inline `flb_output_flush_create` (`flb_output.h`) is also flagged, in 412
units; `src/flb_router.c` stands in for it. `ne_sockstat_linux.c` is reached
through `ne_sockstat.c`. The 2 monkey units are dropped, because the
profile's library-provider scope does not declare `monkey`; the audit
refused them (attempt kept in `private/measure/attempt-monkey-refused`).
That leaves 106 units (`private/measure/selection-narrow.json`, `5ef2a17f…`).

Earlier pre-filter attempts are discarded as evidence:

- a non-streaming version exceeded the short lane's memory budget;
- a version without the call-argument condition flagged 252 units;
- a version that read `includedFrom` as the current file attributed header
  inlines to the unit.

Their outputs are kept beside the final one.

**Before and after.** `providers/package.py checkers` ran first (exit 0).
Both runs used `quirin-audit current` (release, one audit slot, 7168 MiB)
over the 106 units. The base binary was built from `06e2c6c07`'s
`source_observations.rs` and `status_witness.rs`, swapped into this tree and
then restored (round trip checked with `git status`). Its SHA-256 is
`4f31b841…`. The tip binary was built at `a0f1e883d`, SHA-256 `e88acd47…`.

| Figure | Base | Card |
| --- | --- | --- |
| Units / functions | 106 / 3020 `[Safe=580 Pending=13 Unknown=2400 Unsafe=27]` | same |
| Source-review observations | 1192 | 1195 |
| Functions carrying one | 254 | 255 |
| Review rows moved | | **1** (`Safe -> Unknown`) |
| Custody verdicts moved | | **0** |

Reports: base `68c76374…`, tip `65983b7f…`
(`private/measure/n-{base,tip}/diag.json`; comparison
`private/measure/compare.txt`).

The one moved row is `fluent_bit/src/flb_storage.c::flb_storage_quarantine_chunk`,
which goes from `Safe` to `Unknown`. It gains three observations:
`flb_log_print` arguments `current_size` and `max_size` at line 934, and
`max_size` at line 944. The function tests `ctx->storage_rejected_limit` at
line 896, where it sets `max_size` and `current_size`. It tests the same
field again at lines 933 and 941. Between the tests it calls
`cio_chunk_up_force`, `sanitize_name_component`, `snprintf` and
`cio_chunk_get_content_copy`, and no proof shows that these calls leave
`ctx->storage_rejected_limit` unchanged. This is the `pointer_member_guard`
shape. It is the same shape as the unit test's former `correlated_ok`. The
row is now an unproved initialisation (`Unknown`), not a defect claim: in the
real program no callee is known to write that field.

The header inline `flb_output_flush_create` does not move in
`src/flb_router.c`.

Limitations:

- The pre-filter matches guards syntactically. A guard keyed through a
  macro-expanded path, or a use of `x` that is not a direct call argument,
  is outside its condition, and the review reports neither.
- The 2 monkey units are unmeasured.

## 6. Findings

- **The existing unit test depended on the gap.** In
  `correlated_guard_and_short_circuit_prove_init_only_when_guard_unmutated`,
  `correlated_ok` tested `c->limit` (a pointee) twice, with the call
  `sink(other)` between the tests. `sink` may rewrite `c->limit`, so the
  `Safe` row was the fail-open gap itself. As written, it does not hold under
  any sound rule. The function now tests a local copy of the guard, which
  keeps the test's intent (correlated guards, short-circuit) and stays clean.
  The original form is kept as `correlated_through_pointer` and asserted
  `Unknown`.
- **Named read-modify-writes did not forget a guard.** `f++`, `f--` and
  `f op= e` forgot a status but not a guard. This card fixes it, because
  theorem `admitted_guard_value_is_stable` needs the walk to forget at every
  named write.
- Parameters are admitted as guard bases. They are not admitted as rule
  11rb(1) status witnesses, and that clause is unchanged. Admitting them
  there would widen 11rb(1), which is out of scope.

## 7. Files likely to conflict

- `crates/qcore-c-gateway/src/index_extent/source_observations.rs`. The
  sibling SOURCE-REVIEW-FOR-INCREMENT-ORDER changes the generic `for` arm.
  This card does not touch that arm. It edits `collect`, `protected_witnesses`
  (refactored into `local_decls`), `drop_loop_written_statuses` (body only,
  same signature and call sites), `GuardKey`, `guard_path`, the `++`/compound
  arm, the `IfStmt` guard line, `on_edge`'s guard line, `Review` and the unit
  test.
- Also `crates/qcore-c-gateway/src/status_witness.rs`,
  `tests/vectors/status_witness.vectors.json`,
  `tests/fixtures/adversarial_never_safe.json`,
  `tests/support/rule_entry_points.rs` and `docs/agents/rules/11rb.md`
  (additive), and the generated `docs/agents/gateway.md`,
  `docs/agents/README.md`, the vectors Lean file and `docs/reports/INDEX.md`.

- `integration-amendments.json` registers and retires the follow-up, because
  it is registered only in the parent's amendments, which are not yet on main.
  If SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS is applied first, drop this
  file's `register` entry and keep the `retire`.

## 8. Gates

Scoped card gate on `d33a9fc1b` (`sh …/private/toolchain/env.sh python3
scripts/gate_scope.py --base 06e2c6c07 --out …/private/gate`), exit 0
(logs `private/gate/`, record [gate.json](gate.json)):

| Step | Exit | Counts |
| --- | ---: | --- |
| submodules | 0 | 1 checked |
| fmt / clippy | 0 / 0 | |
| rust-suite | 0 | 792 units, 11,386 passed, 0 failed, 25 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |
| lean (scoped) | 0 | 1 audit |
| python | 0 | 938 tests OK |

Further checks:

- `check_lean_audits.py` under the `lean` slot: 0, 683 audits
  (`private/measure/lean-all.log`).
- `gate_lean.py` on the module, its vectors and its audit: 0.
- `cargo test -p qcore-c-gateway --lib -- status_witness source_observations`:
  6 passed.
- `--test source_review_guard_witness --test source_review_status_witness
  --test adversarial_never_safe`: 4 + 4 + 6 passed.
- `--test function_linker`: 7 passed.
- Host Clippy, and Windows-target Clippy (`--target x86_64-pc-windows-msvc
  -p qcore-c-gateway --lib --test source_review_guard_witness --test
  adversarial_never_safe -- -D warnings`): 0 / 0.
- LLP64 scan (`git diff --name-only 06e2c6c07...HEAD -- '*tests*'`):
  `0 counted, 0 found`.
- `gen_decision_vectors.py --check`, `gen_rule_docs.py --check` (322 rule
  files), and `gateway_verdicts.py check --base 06e2c6c07` (42 locks): 0 / 0 /
  0.
- `test_adversarial_enrollment`: 8 OK.
- `apply_amendments.py --check`, `check_report_hygiene.py`: 0 / 0.

The measurement commit that follows the gate is records-only.
