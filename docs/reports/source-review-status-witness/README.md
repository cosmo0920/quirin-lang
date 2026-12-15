# SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS: a protected status witness

Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS, follow-up of the same id,
registered by OUT-PARAM-ON-RETURN-INIT (branch `card/out-param-on-return-init`,
not on main when this card started). Base `a93db4269`. Gateway rule **11rb**,
Lean module `QCore.SourceReviewStatusWitness`.

## Increment

**SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (gateway rule 11rb).** The source
review's must-initialize walk discharged a C04.13 `resource_out` slot on a
branch edge through any named status. It accepted a `static`, file-scope,
`volatile` or address-taken variable. It also kept a status recorded before a
loop that a later statement of the loop rewrites, because the walk reads a
loop body once from the incoming state. So `r = f(&x); while (…) { if (r ==
0) use(x); r = g(); }` passed the review, although the second pass tests
`g()`'s result. Now a named status is read only through an automatic,
non-`volatile`, never-address-taken local. On entry to a `while`, `do` or
`for` loop, the walk drops every status whose witness the loop may write. A
call tested where it stands stays its own witness. The rule only narrows and
moves no custody verdict. In the locked suite, 7 of 8 controls move from
`Safe` to `Unknown` on the review row, and all 6 honest shapes stay `Safe`.
Measured at Fluent Bit `26af7778b`, no review row and no custody verdict
moves. A Clang-AST pre-filter over the 125 units that call a C04.13 out-slot
callee found no `static`, `volatile`, address-taken or parameter witness. It
found loop-rewritten statuses in 18 units, and the base and tip reports over
those units are byte-identical. The gap is closed without a measured
Fluent Bit row having depended on it.

## 1. Check before building

The follow-up is not in main's matrix (`named_followups` at `a93db4269` has
no `SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS`). The sibling registered it in
`docs/reports/out-param-on-return-init/integration-amendments.json`. This card
registers and retires it in its own amendments file (§7). The gap is live on
main. `on_edge` in `index_extent/source_observations.rs` took
`state.statuses.get(id)` for any `DeclRefExpr`. `save_status` recorded any
`NAME = CALL`, a file-scope or `static` `NAME` included. The loop arms walked
the body from the incoming state with its statuses intact. Under the base
walk, the locked suite's static, file-scope, volatile, address-taken,
`while`-body, `while`-condition and `do`-body controls were all `Safe` (§4).

The sibling's rule 123 carries the same two protections for its
return-correlated writes: `protected_witnesses`, and loop entry dropping a
loop-written witness's written facts. This card does not depend on rule 123's
types. It mirrors that design on main's code with the same helper names and
shapes (`protected_witnesses`, `assigned_ids`), so the integrator can unify
them. The sibling's `kill_loop_witnesses` clears only `status.written`; this
card's `drop_loop_written_statuses` removes the whole status, which subsumes
it (§8).

## 2. What changed

| File | Change |
| --- | --- |
| `crates/qcore-c-gateway/src/status_witness.rs` (new) | The pure decision: `WitnessDecl`, `admitted`, `survives_loop_entry`, `edge_reads`; vector binding and unit tests. |
| `crates/qcore-c-gateway/src/lib.rs` | `pub mod status_witness`. |
| `crates/qcore-c-gateway/src/index_extent/source_observations.rs` | `protected_witnesses(body)` (locals `admitted` keeps); `assigned_ids`; `drop_loop_written_statuses` on entry to `while`, `do` and, after the initializer, `for` (the generic loop arm, `switch` excluded); `on_edge` reads a named status only for a protected witness. `Review.witnesses` per body. |
| `crates/qcore-c-gateway/tests/source_review_status_witness.rs`, `tests/locks/source_review_status_witness.verdicts.lock` | Locked suite: 6 honest shapes, 8 controls (§4). |
| `crates/qcore-c-gateway/tests/vectors/status_witness.vectors.json`, `proof/QCore/Vectors/SourceReviewStatusWitnessVectors.lean` (generated) | 32 rows, the whole input space of `edge_reads`. |
| `proof/QCore/SourceReviewStatusWitness.lean`, `proof/AuditSourceReviewStatusWitness.lean` | Model and audit (§3). |
| `docs/agents/rules/11rb.md`, generated `docs/agents/gateway.md`, `docs/agents/README.md` | Rule 11rb. |
| `tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Rule 11rb enrolled: `relational-static-status-witness`, `relational-loop-rewritten-status` (custody stays non-`Safe`). |
| `proof/QCore.lean` | Regenerated root. |

No contract, provider, lock of another suite or digest changes. No file this
card edits is pinned in `docs/reports/libc-reading-site-evidence/bindings.json`.

## 3. Theorems (`QCore.SourceReviewStatusWitness`)

The model has three kinds of write that can reach the witness `r` after the
call stores its result. `Write.named` is a statement naming `r`; the walk
reads it and forgets the status. `Write.alias` is a store through a pointer,
possible only when the address is taken. `Write.external` is a write by
another activation or by the environment, possible for a non-automatic or
`volatile` object. `possible d w` says which writes C allows for declaration
`d`, `valueAfter` is the object's value, and `statusAfter` is the walk's
recorded status.

- `admitted_status_is_the_return`: for an admitted witness, a status `r'` the
  walk still holds after any allowed writes satisfies `r' = r`, and the
  object's value is `r`, the call's return.
- `read_edge_tests_the_return`: an edge that reads a named witness
  (`edgeReads false d lw`) tests exactly the call's return.
- `loop_entry_status_holds_on_every_pass`: if a status survives loop entry
  (no statement of the loop writes the witness), the witness's value at the
  start of every pass `k` is that status (`passes body k`).
- Necessity: `static_witness_misreads`, `volatile_witness_misreads`,
  `address_taken_witness_misreads` and `loop_without_drop_misreads`. Each
  exhibits allowed writes under which the walk would keep the status `r` while
  the value differs.
- Fail-closed: `unadmitted_is_refused`, `static_is_refused`,
  `volatile_is_refused`, `address_taken_is_refused`,
  `loop_written_status_is_dropped`.
- `the_rule_only_narrows`: a read edge is a direct test, or an admitted
  witness not rewritten by a loop.
- `direct_is_read` and `the_honest_witness_is_read` (non-vacuity).
- Helpers: `edgeReadsArgs_sound`, `statusAfter_none`, `admitted_only_named`,
  `passes_nil`, `unwritten_loop_is_empty`. The generated
  `edge_reads_vectors_hold` checks 32 rows, bound to Rust by
  `status_witness::tests::decision_vectors_hold`.

That is 20 theorems plus 1 generated vector theorem. Each depends only on
`propext`, `Classical.choice` and `Quot.sound` (scoped Lean step, §6).
Faithful Clang extraction of the declaration (storage class, qualifiers, every
`&`) and of each statement naming the witness is a premise (trust boundary
28). That the walk forgets the status at every named write it reads is the
Rust side's obligation; the existing `forget_status` calls discharge it, and
the locked controls exercise it.

## 4. Controls (locked suite)

Callee `rp_open_list` from `tests/fixtures/contracts/relational_post.qv`
(`resource_out(out)` on `eq 0`, borrowed otherwise), sink `use_list(l)`. Each
row is the source review's row for `subject`: `Safe` with no observation,
otherwise `Unknown` with every message pinned.

| Case | Base walk | Card |
| --- | --- | --- |
| honest `local_tested` (`int r = f(&l); if (r == 0) use(l)`) | Safe | Safe |
| honest `direct_condition` | Safe | Safe |
| honest `assignment_in_condition` (`(r = f(&l)) == 0`) | Safe | Safe |
| honest `early_return_on_failure` | Safe | Safe |
| honest `status_inside_loop_body` (status recorded after loop entry) | Safe | Safe |
| honest `loop_not_writing_witness` | Safe | Safe |
| control `static_witness` | **Safe** | Unknown |
| control `file_scope_witness` | **Safe** | Unknown |
| control `volatile_witness` | **Safe** | Unknown |
| control `address_taken_witness` (`*pr = 0` between call and test) | **Safe** | Unknown |
| control `loop_body_rewrites_witness` (`while`) | **Safe** | Unknown |
| control `loop_condition_after_rewrite` (`while (r == 0 && …)`) | **Safe** | Unknown |
| control `do_body_rewrites_witness` | **Safe** | Unknown |
| control `for_increment_rewrites_witness` | Unknown | Unknown |

The "base walk" column was measured by emitting the suite with
`source_observations.rs` at `a93db4269` swapped in, then restoring the card's
bytes and checking the round trip (`private/measure/base-walk-emit.json`).
`for_increment_rewrites_witness` was already `Unknown` at base, for an
unrelated reason: the generic `for` arm walks the increment before the body
(§7, SOURCE-REVIEW-FOR-INCREMENT-ORDER). It stays locked, so the shape remains
covered when that order is fixed.

## 5. Measured verdict movement

**Units.** The C04.13 source-review path acts only at a call to a callee with
a return-code disposition that gives an out slot `resource_out`. There are 44
such callees in `providers/*/contracts`. A `git grep` at `26af7778b` in the
read-only checkout, excluding tests, benchmarks and examples, finds 125
calling units in the compile database and in a profile library
(`private/measure/selection.json`: `fluent_bit` 117, `cmetrics` 3, `ctraces`
2, `librdkafka` 3). Ten units are left out: 7 are absent from the production
compile database, and the 3 `lib/cprofiles` units belong to no profile
library. A first `quirin-audit current` over all 125 units, with the base
binary, ran 72 minutes without finishing. It held the only audit slot ahead
of queued gates, so I stopped it; it is discarded as evidence.

**Pre-filter.** `private/measure/prefilter.json` holds the scan, from a script
kept outside the tree. It ran `clang -ast-dump=json` with each unit's
production compile command. For every function defined in the unit's main
file, it records each variable assigned a C04.13 out-slot callee's result.
It flags a variable that is not a local with no storage class, is
`volatile`, has its address taken, or is written by a loop that does not
contain the recording. That over-approximates every shape rule 11rb narrows.
Result: 0 errors over 125 units. No `static`, file-scope, `volatile`,
address-taken or parameter status occurs. 18 units (19 functions) hold a
status that a later loop rewrites (`private/measure/selection-narrow.json`:
`fluent_bit` 16, `cmetrics` 1, `ctraces` 1).

**Before and after.** Both runs used `quirin-audit current` (release) over
those 18 units of a fresh `quirin-audit prepare` checkout at `26af7778b`
(`private/fb-26af7778b`). The checker packages were built by
`providers/package.py checkers` from this tree; no provider changes here.
"Before" is the binary built at the base `a93db4269`
(`private/measure/bin-base`, SHA-256 `2adb09b5…`), and "after" is the one
built at `77da7debb` (`private/measure/bin-tip`, `b6c05958…`).

| Figure | Base | Card |
| --- | --- | --- |
| Functions | 537 `[Safe=107 Pending=5 Unknown=419 Unsafe=6]` | same |
| Source-review observations | 283 | 283 |
| Functions carrying one | 65 | 65 |
| Review rows moved | | **0** |
| Custody verdicts moved | | **0** |

The two `diag.json` reports are byte-identical, SHA-256
`972fee0433afd8e840d64d05b2ea9dd0883aa965bb26633ebe56bbcf0c1d39a7`;
selection `978388505af95518d2f591a3f9e3f3c06c9f0c5f8af9f70e578226f176b7c8ab`.
The 19 flagged functions keep identical rows: 4 carry no observation before
or after, and 15 keep their existing observations. So in these units no
loop-entry edge read a dropped status to discharge a slot that was otherwise
missing. The flagged statuses (for example `ret = flb_pack_json(…)`, `ret =
cmt_mpack_consume_string_tag(…)`) were discharged, if at all, on edges before
the rewriting loop, which this card leaves alone. That explanation was not
checked function by function; the measured fact is the identical report.
Limitation: callees whose disposition the unit derives
by rule 12s forwarding, and callers reached only through them, are outside
the grep's name list.

## 6. Gates

Scoped card gate on `34aa5ad22` (`sh …/private/toolchain/env.sh python3
scripts/gate_scope.py --base a93db4269 --out …/private/gate`), exit 0
([gate.json](gate.json); logs `private/gate/`):

| Step | Exit | Counts |
| --- | ---: | --- |
| submodules | 0 | 1 checked |
| fmt / clippy | 0 / 0 | |
| lean (all; proof root changed) | 0 | 683 audits |
| python | 0 | 938 tests OK |
| rust-suite | 0 | 791 units, 11,381 passed, 0 failed, 25 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |

The rust-suite waited 58m45s for its slot, partly behind this card's own
full-selection audit (§5), which was then stopped. Targeted checks before the
gate:

- `cargo test -p qcore-c-gateway --lib -- status_witness source_observations`:
  5 passed.
- `--test source_review_status_witness --test adversarial_never_safe`: 4 + 6
  passed.
- `gate_lean.py` on the new module and audit: 0, 1 audit file.
- Host Clippy, and Windows-target Clippy (`cargo clippy --target
  x86_64-pc-windows-msvc -p qcore-c-gateway --lib --test
  source_review_status_witness --test adversarial_never_safe -- -D
  warnings`): 0 / 0.
- LLP64 scan over the changed test paths: `0 counted, 0 found`.
- `gen_decision_vectors.py --check`, `gen_rule_docs.py --check` (322 rule
  files) and `gateway_verdicts.py check --base a93db4269` (41 locks): 0 / 0 /
  0.
- `test_adversarial_enrollment`: 8 OK.
- `apply_amendments.py --check`, `check_report_hygiene.py`: 0 / 0.

## 7. Findings and follow-ups

- **SOURCE-REVIEW-FOR-INCREMENT-ORDER (registered).** The generic loop arm
  walks a `for` statement's children in AST order, so the increment is walked
  before the body. `int x; for (i = 0; i < n; x = 1) { use(x); i++; }` is
  `Safe` on the review row, although the first pass reads `x` uninitialised
  (probe, `private/measure/probe.log`).
- **SOURCE-REVIEW-GUARD-WITNESS-ALIAS (registered).** The correlated-guard
  path (`guarded_init`, `extract_guard`) keys on any variable, and it
  invalidates a guard only at writes it reads. A file-scope guard that a
  callee rewrites, as in `if (g) x = 1; mutate(); if (g) use(x);`, and an
  address-taken guard rewritten through a pointer, as in `p = &f; if (f) x =
  1; *p = 1; if (f) use(x);`, both stay `Safe` (probes). This is the same
  witness question as this card's, for a different path, so it is out of
  scope.
- The follow-up was registered by the sibling, not on main. If
  OUT-PARAM-ON-RETURN-INIT lands first, its `register` of this id precedes
  this card's: drop this card's `register` entry and keep the `retire`.

## 8. Files likely to conflict

`crates/qcore-c-gateway/src/index_extent/source_observations.rs`. The sibling
OUT-PARAM-ON-RETURN-INIT adds `protected_witnesses`, `assigned_ids`,
`kill_loop_witnesses` and `CallStatus` in the same places. When merging, keep
one `protected_witnesses` and one `assigned_ids`; they are identical except
that this card's `protected_witnesses` decides through
`status_witness::admitted`. Keep this card's `drop_loop_written_statuses`,
which removes the whole status (`outputs` and `written` alike), in place of
`kill_loop_witnesses`. In `on_edge`, the sibling's `(result, witness)` match
already gates `written` on `self.protected`; also gate the relational
`outputs` on it, or keep this card's filter before `state.statuses.get`.
Also `crates/qcore-c-gateway/src/lib.rs`,
`tests/fixtures/adversarial_never_safe.json` and
`tests/support/rule_entry_points.rs` (additive), and the generated
`docs/agents/gateway.md`, `docs/agents/README.md`, `proof/QCore.lean` and
`docs/reports/INDEX.md`.
