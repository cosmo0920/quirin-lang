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

@@SECTIONS@@
