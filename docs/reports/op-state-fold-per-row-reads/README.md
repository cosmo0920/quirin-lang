# OP-STATE-FOLD-PER-ROW-READS

This card covers the matrix follow-up of the same name, registered by
[OP-CONSTRUCTOR-DECLARATIONS](../archive/language-and-tooling/op-constructor-declarations/README.md).
Base `93f777dc8`. Gateway rule **14e** is amended; the Lean module is
`QCore.ConstructedStateReads`. It is a precision card for rows R08 and W01,
with one soundness repair (section 6).

## 1. The defect

A constructor's contract can state what a member of its result holds:
`rd_kafka_op_new0` leaves `rko_op_cb` null. A later call may read that state on
the path. The state only holds if no store in the run breaks it, so a run-wide
fold checks the stores of every unit and demotes rows to `Unknown`.

The fold could not tell which rows had read a state. It demoted every `Safe` or
`Pending` row that depended on the constructor.

## 2. The change

Each unit records, per function, the stated states its work read: the
constructor's declaration and the member. The fold demotes a row only when it
read a member the run does not keep.

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/legacy_held_states.rs` | new: the per-path states, private, with the methods that read them |
| `crates/qcore-c-gateway/src/contract_dependencies.rs` | `state_read`, the unit-level bucket, `state_reads_reaching`, `RowDependencies.state_reads` |
| `crates/qcore-schemas/src/contract_consultation.rs` | `StateRead`, `DecidedValues`, reads kept across a rollback |
| `crates/qcore-audit/src/callback_member_fold.rs` | the narrowed fold (`state_reads`, `NeededState::stands`) |
| `crates/qcore-audit/src/contract_dependencies.rs` | the row key `state_reads` |
| `legacy_constructed_route.rs`, `legacy_callback_route.rs`, `legacy_member_path_route.rs`, `legacy_member_move_out.rs`, `legacy_correlated_guard.rs`, `legacy_transfer.rs`, `legacy_c.rs` | use the new type; no change of decision |

**The row key.** `contract_dependencies.state_reads` is a list of
`{"declaration", "member"}`, written even when empty on every row that names a
constructor stating a state. A null member means every member the constructor
states. A discriminant's read adds `decided`: the values it was decided over and
the reader's mask.

**A record that is missing means "read everything".** The fold treats a row
with no list, or with an entry it cannot parse, as a row that read every state
of every constructor it names. Older reports therefore keep the old, wider
demotion.

## 3. Why the list of read sites is complete

The states live in `HeldStates`, whose field is private to
`legacy_held_states.rs`. Code elsewhere can learn a state only by calling one of
three methods, and each records the read before it answers:

| Method | Reader |
|---|---|
| `read_member` | the callback registered in a member (rules 13w, 14e) |
| `read_discriminant` | the arms a discriminant decides (rule 12o) |
| `take_owned_member` | an owned member moved out (rule 96); recorded as every member |

The other methods build, join, drop, or ask only whether a state is present.

Two tests keep it that way. `every_method_is_classified` fails when the type
gets a method that is not listed as reading or silent.
`a_state_is_named_only_where_it_is_stated_or_read` fails when another gateway
file names the state type or the recording function.

A read also has to survive until the row is written:

- a rolled-back, hypothetical or unrecorded analysis keeps its reads;
- a reused CFG build and a cross-unit replay hand their reads on;
- `function_reading_reuse` and `clang_reuse` cache only syntax readings, which
  hold no per-path state;
- a row takes the reads of every in-unit body it rests on, whichever table the
  helper's result was installed in;
- a read by work that belongs to no row goes to every row depending on that
  constructor;
- a row resting on work with no record at all publishes no list.

These are properties of the Rust code held by tests and mutations, not by a
proof.

## 4. Lean

`QCore.ConstructedStateReads` has 12 theorems and two vector tables shared with
the Rust fold, `fold` (44 rows) and `values` (40 rows). The audit prints 16
theorems. There is no `sorry` and no project axiom.

- A row that reads no state is unaffected by the member's stability:
  `a_row_reading_no_state_is_unaffected`, `an_unread_member_changes_nothing`.
- A row that reads an open member is demoted:
  `a_read_of_an_open_member_demotes`, `a_read_of_every_member_demotes`,
  `a_kept_row_never_needed_an_open_state`.
- A helper's read is its caller's: `a_helpers_read_is_its_callers`.
- A missing record reads everything, and reading it as nothing would give a
  false `Safe`: `an_unrecorded_row_reads_every_state`,
  `a_missing_record_is_a_false_safe`.
- A decision over a discriminant's values stands while the run's stores stay
  inside them: `a_covered_decision_stands`.

This models the fold's decision. It does not prove that the gateway records
every read.

## 5. Moved rows

[`scripts/unit-route.sh`](scripts/unit-route.sh) ran the opt-in route (Fluent
Bit `1a9b0d532`) at the base and at `f0907a842`, both exit 0, over `rdkafka.c`,
`rdkafka_broker.c`, `rdkafka_cgrp.c`, `rdkafka_op.c` and
`rdkafka_sasl_oauthbearer.c`. Each report has 864 functions.

| | `Safe` | `Pending` | `Unknown` | provisional `Unsafe` |
|---|---:|---:|---:|---:|
| base | 210 | 4 | 644 | 6 |
| tip | 213 | 4 | 641 | 6 |

Three rows of `rdkafka_broker.c` go from `Unknown` to `Safe`
([every row](artifacts/unit-moves.txt)). No other verdict or diagnostic moves.
Read by hand in the C:

| Function | Why `Safe` is right |
|---|---|
| `rd_kafka_broker_wakeup` | allocates an op, sets its priority, hands it to `rd_kafka_q_enq`, then only logs |
| `rd_kafka_broker_schedule_connection` | allocates an op, sets its priority, hands it to `rd_kafka_q_enq` |
| `rd_kafka_broker_start_reauth_cb` | allocates an op and hands it to `rd_kafka_q_enq` |

`rd_kafka_op_new0` asserts its allocation, so the op is never null.
`rd_kafka_q_enq` either queues the op or, when the queue is disabled, replies
and destroys it. Its declared contract consumes the op in both cases, and none
of the three touches the op afterwards. None reads `rko_op_cb` or `rko_type`,
and the consumption clause names neither. These verdicts rest on the declared
contracts of both functions, as before.

**The run's stores.** In this run the fold reports all five stated members as
not kept, including `rko_op_cb` and `rko_type`. The reason is one unit with no
facts, `lib/monkey/tls/tls_stub.c`, not a store that was found. So any row that
read a state would have been demoted. 53 rows name a constructor that states a
member; all 53 publish a list, and all 53 lists are empty.

An empty list everywhere could also mean lost records. The five units give no
positive example, so that is checked on fixtures instead:
`a_prepared_unit_publishes_the_same_reads` runs the projection the configured
audit uses and finds the reads.

**Other bytes.** Each of the 53 rows gains `state_reads`. The `meaning` text of
`constructed_states` in the contracts sidecar changes. The other differences
between the two reports are commit and package identities. No lock or pinned
artifact is re-pinned.

## 6. Finding: a wrong `Safe` the wide demotion could hide

A unit decides a discriminant's arms over the values its own stores can make.
Another unit can rewrite the value: with `case 1: o->type = 4;` elsewhere, a row
that decided the arm for `1` stayed `Safe` at the base, because the fold counts
such a rewrite as keeping the member. The same store in the row's own unit
gives `Unknown`.

The wide demotion could hide this when another member of the constructor was
open, so narrowing the fold would have exposed it. The fold now compares the
run's values with the ones the row decided over, and demotes the row when a new
one appears. This can only demote. No row of the five units moves for it.

## 7. Controls

`crates/qcore-audit/tests/unit/constructed_state_reads.rs` projects each case
and folds it beside a unit that opens the callback, one that opens the
discriminant, and one that opens neither.

| Row | Result |
|---|---|
| hands the op on, reads nothing | kept |
| reads the member directly, on one branch, or in a registered callback's body | demoted |
| reads it through a helper, or a helper's helper | demoted |
| reads it through an alias | demoted |
| moves an owned member out | demoted |
| decided a discriminant another unit rewrites or flags outside the mask | demoted |
| the same with a rewrite of another value, or a flag inside the mask | kept |
| no list, or an unreadable one | demoted |

[`scripts/mutations.py`](scripts/mutations.py) removes each recording site, each
carrier of a record and each check of the fold ([results](artifacts/mutations.txt)):
25 of 25 are caught. On the first run one survived (`other-kind-unrecorded`, a
discriminant read of a member that holds something else); a control was added.

## 8. Proposed row sentences

- **R08**, appended to `remaining_boundary`: "The run fold of constructor-stated
  states (rule 14e) demotes the rows whose recorded `state_reads` name a member
  the run does not keep, or a discriminant the run takes to a value the row did
  not decide over; a missing record reads every state
  (OP-STATE-FOLD-PER-ROW-READS). That the gateway records every read is held by
  tests, not by a proof."
- **W01**: no change. No access form is added.

`full_conformance` stays false.

## 9. Follow-ups

- `OP-STATE-FOLD-PER-ROW-READS`: discharged.
- `MEMBER-FOLD-UNLINKED-UNIT-NO-FACTS` (new, precision): under
  `--monkey-linked`, `tls_stub.c` is not linked into Fluent Bit and not
  analysed, yet its missing facts open every stated member.

Files likely to conflict: `legacy_callback_route.rs`,
`legacy_constructed_route.rs`, `legacy_transfer.rs`,
`qcore-c-gateway/src/contract_dependencies.rs`, `callback_member_fold.rs`,
`docs/agents/rules/14e.md`, and the generated `docs/agents/gateway.md`,
`docs/agents/README.md`, `proof/QCore.lean` and `proof/AuditAll.lean`.

## 10. Gate

`scripts/gate_scope.py --base 93f777dc8 --out private/gate` at `ddc799e5f`; the
later commit changes only this record. The unit route was measured at
`f0907a842`; the commits after it change only tests and records.

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (`-D warnings`) | 0 | |
| lean (all, a proof root changed) | 0 | 755 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 877 units; 12,902 passed, 0 failed, 28 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

Also run: Clippy with Rust 1.100.0 on `qcore-schemas`, `qcore-c-gateway` and
`qcore-audit`, `--all-targets -- -D warnings`, for the host and for
`x86_64-pc-windows-msvc`, both exit 0; and the LLP64 fixture scan, 0 hits. No
Windows or macOS test was run, and no full Fluent Bit audit.
