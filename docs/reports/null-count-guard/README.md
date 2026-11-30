# NULL-COUNT-GUARD

USER DECISION 2026-11-29: "rework rule 105 as a narrow general count guard
on top of rule 93. Don't drop." Round 1 ran as OTEL-PROTO-NULL-CONDITIONAL-READING
on base `1c948fa14`, before rule 93 existed ([round1/](round1/README.md)).
Meanwhile another session landed that card on main as **rule 93**
(`6940d59db`), the protobuf-c conditional reading through a well-formed
mark, and retired its follow-up. This round is base `6940d59db`.

Commits on the card branch since the merge: merge `b9d254da2`, probe
`7aca35429`, [prediction](PREDICTION.md) `933d8e826`, rework `51100529c`
(the measured tip), then this report.

## Headline

* **Rule 105 is kept, narrowed** ([text](../../agents/rules/105.md)): a count
  guard on unsigned, never-address-taken counts and tracked pointers. A
  pointer carrying a rule 93 well-formed mark is rule 93's alone. Rule 105
  never derives a non-null for it, so no check is proved by both rules.
  Everywhere else it reads `if (n > 0 && p == NULL) return;` (or
  `if (n) { if (!p) return; }`) followed by a positive count (`n > 0`,
  `n != 0`, `n`, or `e < n` compared unsigned), in every walk. Rule 93
  records its facts only in walks that can hold a mark.
* **Measured** (base `6940d59db` against tip `51100529c`, null property on):
  no verdict moves on any route, exactly as predicted. Rule 105 adds five discharged checks in three rows that stay `Unknown` because of other open checks: cmetrics `decode_histogram_time_series` and librdkafka's `rd_kafka_assignment_serve_pending` and `rd_kafka_q_serve0`. On the OTLP units no row and no check changes: rule 93
  holds every fact that rule 105 read there in round 1. The fluent-bit-system
  route does not change.
* **Lean** `QCore.NullCountGuard` gains `rules_disjoint` and `rule_93_first`
  (no pointer is proved by both rules; rule 105 is silent on a marked
  pointer) and the overlap vectors.

## 1. Merge and overlap

`b9d254da2` merges `6940d59db`. In `walk.rs` both rules' state, join,
store, declaration and `widen_all` hooks are kept. Round 1's rule 105 hook
returned from `condition` before the condition's own reading, which would
have bypassed rule 93's `cond_compare`/`cond_truth` on every count
comparison. The merge makes it a wrapper instead: `condition` runs
`condition_arms` (the old body, rule 93 included), then states rule 105's
count facts on the arms. This card's report moved from the shared
`otel-proto-null-conditional-reading/` directory, where main's report is now
taken as is, to this directory.

**Probe at the merge** (`7aca35429`, `rule_93_overlap` in
`crates/qcore-c-gateway/tests/fluent_otel_proto_contracts.rs`) uses a
guarded `T **` array formal below its count formal:

* when the caller hands it an unpacked message's array, rule 93 infers
  `quant wellformed #items[#count]` and marks `items`. Rule 105's refinement
  at the test proved the element base first, with proofs `tested:10` and
  `tested:11` only and no well-formed premise: the same fact by two routes.
* when the caller passes an array it built, there is no mark, and rule 105
  alone proves the base (unconditional, `Safe`).

**Base rows** (`6940d59db`, OTLP selection): rule 93 holds every fact rule
105 moved in round 1. `ctr_span_set_links`, `span_set_events` and
`convert_otel_attrs` are already null `Safe` at base, as are the four
cmetrics data-point lists' element reads. NULL-TESTED-ELEMENT-IDENTITY,
which round 1 drafted for those element reads, is therefore not registered:
rule 93's marked elements cover the rows that motivated it.

## 2. The rework

`51100529c`, `null_deref/count_guard.rs`: `Counts::state` skips a pointer
whose value carries a mark (`Val::mark`), and the same skip applies to every
copy sharing its identity. Nothing else changed: the counts are unsigned and
never address-taken, the guard is kept by a join only when every joined side
entails it, a write forgets, a backward label or an asm forgets all, and a
signed comparison, `<=`, a count read from memory or an address-taken count
states nothing.

The fixture `a_marked_base_is_rule_93s` checks the marked case: the check is
proved, the row lists rule 93's `wellformed:` premise, and the proofs are not
rule 105's alone. `an_unmarked_base_is_proved_by_rule_105` checks the built
case. Round 1's `rule_105_*` fixtures carry no protoc-c record, so they are
unmarked and unchanged.

**Boundary, deliberately conservative.** A marked pointer that rule 93
cannot prove (a guard counting a local that is not the mark's count place)
gets nothing from rule 105 either. It stays a candidate.

**Lean** ([module](../../../proof/QCore/NullCountGuard.lean),
[audit](../../../proof/AuditNullCountGuard.lean)):

* round 1's `entails_sound`, `join_sound_left`, `join_sound_right`,
  `derive_sound`, `forget_sound`, `unsigned_bound_positive`,
  `signed_bound_not_positive`, `at_most_not_positive` and `vectors_hold`;
* `proves105 marked = !marked && proves` and
  `proves93 marked fact = marked && fact`, with `rules_disjoint` and
  `rule_93_first`;
* `overlap_vectors_hold` for the two `rule_93_overlap` fixtures.

Only `propext` and `Quot.sound` are used.

## 3. Measurement

Each side ran from its own archive tree and its own release `quirin-audit`
(base `f63b683d6ac64125…`, tip `1125b843da8f5851…`) through
`scripts/gate_slot.py audit`, over `private/fb-046accf6`
([scripts/run.sh](scripts/run.sh) sides `base2`/`tip2`). Totals and every
change are in [evidence/moved-rows.json](evidence/moved-rows.json)
([scripts/moves.py](scripts/moves.py)).

| route | side | started / finished (UTC) | exit | custody S/P/U/Unsafe | null S/U/Unsafe | combined S/U/Unsafe |
|---|---|---|---:|---|---|---|
| otel (5 OTLP units, plus linked Monkey) | base | 14:47:52 / 14:56:48 | 0 | 163 / 1 / 450 / 2 | 314 / 306 / 9 | 127 / 491 / 11 |
| otel | tip | 17:22:59 / 17:28:55 | 0 | 163 / 1 / 450 / 2 | 314 / 306 / 9 | 127 / 491 / 11 |
| fluent-bit-system | base | 14:56:48 / 15:06:18 | 0 | 124 / 0 / 320 / 4 | 211 / 243 / 0 | 80 / 370 / 4 |
| fluent-bit-system | tip | 17:28:55 / 17:35:52 | 0 | 124 / 0 / 320 / 4 | 211 / 243 / 0 | 80 / 370 / 4 |
| opt-in current (whole) | base | 15:09:08 / 16:37:39 | 0 | 1,223 / 2 / 3,572 / 7 | 2,557 / 2,329 / 12 | 1,026 / 3,853 / 19 |
| opt-in current | tip | 17:37:40 / 18:36:40 | 0 | 1,223 / 2 / 3,572 / 7 | 2,557 / 2,329 / 12 | 1,026 / 3,853 / 19 |

Custody rows and leaves: `changed_rows.py` finds no difference on any
route. **Moved rows: none.** No `Unknown -> Safe` needs justifying.

**What rule 105 still adds beside rule 93** (opt-in route; open checks
discharged, verdicts unchanged):

| row | check discharged | proof | what still holds the row |
|---|---|---|---|
| `cmt_decode_prometheus_remote_write.c#decode_histogram_time_series` | `ts` (:652) | `tested:6917`, moved to check 5 | its other open checks (`ts->histograms`, ...) |
| `rdkafka_assignment.c#rd_kafka_assignment_serve_pending` | `partitions_to_query` at :638 and as a cross-unit clause actual at :593 | the `rd_bool_t` flag `can_query_offsets` tested non-zero, with the declared non-null result of `rd_kafka_topic_partition_list_new` | its other open checks |
| `rdkafka_queue.c#rd_kafka_q_serve0` | `rk` at the two `rd_kafka_app_polled` calls (:609, :645) | the `rd_bool_t` flag `can_q_contain_fetched_msgs` tested non-zero, moved to its dereference at check 15 | its other open checks |

`rd_bool_t` is `uint8_t`, so a flag tested non-zero is a positive count. None
of these pointers carries a mark, and none is in a walk where rule 93 records
facts. They are the same five checks round 1 discharged outside the OTLP
units. Round 1's OTLP checks are rule 93's at base.

On the OTLP rows the proofs at the tip are rule 93's (`result:wellformed:array`
for `links`, `otel_attr`, `data_point_list`), the same as at base: rule 105
proves none of them.

**Against the prediction:** exact (no move on any route). **Pinned routes**
(`quirin-audit measure --declared`) cannot run on this host. Nothing is
reported for them.

## 4. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 6940d59db
--out <worktree>/private/gate2`, at head `51100529c` (the measured tip; later
commits change only this report). `gate.json` and the logs are in the
worktree's `private/gate2/`. Exit 0:

| step | exit | counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| Rust suite | 0 | 731 units, 10,570 passed, 0 failed, 24 ignored |
| Lean audits | 0 | 552 |
| Python suite | 0 | 834 tests |

Also run:

* the LLP64 scan over the changed test files: exit 0, 0 counted;
* `scripts/check_report_hygiene.py`: passed;
* `scripts/build_docs_index.py --check`: passed;
* `scripts/apply_amendments.py integration-amendments.json --check
  --profiles-base 6940d59db`: exit 0.

No provider file changed, so the provider gate was not run.

## 5. Ledger, hook points and follow-ups

[integration-amendments.json](integration-amendments.json) records this
landing. OTEL-PROTO-NULL-CONDITIONAL-READING is retired on main and is not
touched. NULL-TESTED-ELEMENT-IDENTITY is not registered (section 1). No new
follow-up.

Files likely to conflict:

* `crates/qcore-c-gateway/src/null_deref/walk.rs`: `State.counts`, its join
  and `dead`, the entry state, `Walker.counts` (computed in `walk`), the
  `condition` wrapper over `condition_arms`, `store`, the declaration
  statement, and `widen_all`;
* `crates/qcore-c-gateway/src/null_deref.rs`: one `mod` line;
* the generated `docs/agents/gateway.md`, `docs/agents/README.md`,
  `proof/QCore.lean` and the report index.
