# FQ75-OTHER-ADJACENCY-WRITE-READERS

This card covers the matrix follow-up of the same name, registered by
[FQ-75](../fq-75-w47-parenthesised-write-readers/README.md). Base `8d1b6b17a`.
Gateway rules **10o**, **13y** and **72** are amended; the Lean module is
`QCore.OtherAdjacencyWriteReaders`. It is a soundness card: every change
refuses more.

## Increment

Three readers looked for a write of a name only in the token next to it, so
`(x) = v` was not a write to them. All three reached an approval at the base.
Rule 13y kept a callback contract in force on a body that replaces the context
it hands the callback. Rule 72 gave an owned value to an object the caller did
not supply. The loop-owner census derived three immutability or freshness facts
from functions that break them. Each reader now also refuses every
parenthesised write.

Rule 13y's check had a wider hole than the follow-up says. Its body arrives one
token per punctuation character, but the check compared whole operators, so
plain `x += 1`, `x++` and `--x` were missed too. That is fixed here, because
refusing `(x)++` while accepting `x++` would make no sense.

## 1. The three readers

| Reader | What it decides | Base defect, end to end | Now |
|---|---|---|---|
| `legacy_callback_route::rebound` (rule 13y; also read by rule 15w's forward) | a contracted body never rebinds the callback, its actuals or the holder | `(context) = other_context; return cb(reader, 0, context);` left the clause in force and the caller `Safe` | refuses on the old reading, the same reading of the fused tokens, or the group reader |
| `owned_out_member::caller_roots` (rule 72) | a formal, or a local written only from formals, points into the caller's object | `(opts) = other_map.opts;` and `(opts)++;` before `f(&opts->ns)` were `Safe` | a name written in parentheses is no root |
| `loop_owner_coro_plugin::assigned_after` | a member store is the only write on its line; an unread function writes no flag | an owner obligation was `Discharged` with `(ins->p->flags) = FLB_INPUT_CORO;` beside a fresh store, and with `(ins->is_threaded) = on;` in a unit Clang could not read | also reads a write around the member expression, `( b->f ) op …` and `++ b->f` |

The third reader works on members, which `parenthesised_names` never lists: it
reads one bare name. So the census needed a reader of its own,
`member_written_around`. Its freshness test also rests on
`loop_owner_instance::assignments`, the same shape for a bare name:
`made = calloc(…); (made) = live; made->is_threaded = 1;` was a fresh instance.
That function is fixed too. All its callers ask either for no assignment or for
exactly one, which they then read as `name = VALUE`. A parenthesised position
never has that shape, so it can only refuse.

`(cb) = other;` alone was already refused at the base, because rule 13y refuses
any mention of the callback that is not a call.

## 2. Which spellings the shared helper covers

| Spelling | `parenthesised_names` at the base | Now |
|---|---|---|
| `(x) = v`, `((x)) = v`, in a condition, `for` or comma operand too | yes | yes |
| `(x)++`, `--(x)`, `(x) += 1`, `(x) <<= 1`, `&(x)` | yes | yes |
| `if (c) (x)++;`, `if (c) (x) += 1;`, `(void) (x)++;` | **no**: any group after a `)` was an argument list | yes |
| `(p->f) = v` and the other member forms | no, by design | no; `member_written_around` reads them |
| `x += 1`, `x++` | no: the callers' own readings | no |

The third row was a hole in the helper, so it also affected the FQ-75 readers
and the never-bound closure. It is fixed in the helper. An operand after the
two signs (`(f)(p) - -1`) and `>=` keep the old answer.

The helper also takes `if (p) ++q;` for a write of `p`. Rule 10o's readers keep
that over-refusal. This card's readers use `written_in_parentheses`, which
leaves it out, so they do not start refusing such bodies.

## 3. Moved rows

In `tests/fq75_other_adjacency_write_readers.rs` (new, 45 cases, locked).
[Base](artifacts/base-outcomes.txt) was measured with the base sources under
the new suite; [tip](artifacts/tip-outcomes.txt) is this card.

| Row | Base | Tip | The lost approval |
|---|---|---|---|
| `:174` `body_neg_02_actual` | Safe | Unknown | unfounded |
| `:179` `body_neg_03_macro` | Safe | Unknown | unfounded |
| `:184` `body_neg_04_double` | Safe | Unknown | unfounded |
| `:189` `body_neg_05_compound` | Safe | Unknown | unfounded |
| `:194` `body_neg_06_post_step` | Safe | Unknown | unfounded |
| `:199` `body_neg_07_pre_step` | Safe | Unknown | unfounded |
| `:204` `body_neg_08_address` | Safe | Unknown | unfounded |
| `:209` `body_neg_09_step_after_condition` | Safe | Unknown | unfounded |
| `:214` `body_neg_10_step_after_else` | Safe | Unknown | unfounded |
| `:219` `body_neg_11_compound_after_condition` | Safe | Unknown | unfounded |
| `:154` `body_plain_03_compound` | Safe | Unknown | unfounded |
| `:159` `body_plain_04_post_step` | Safe | Unknown | unfounded |
| `:164` `body_plain_05_pre_step` | Safe | Unknown | unfounded |
| `:224` `body_plain_06_step_before_comparison` | Safe | Unknown | unfounded |
| `:244` `reg_neg_01_holder` | Safe | Unknown | unfounded |
| `:254` `reg_neg_02_holder_step` | Safe | Unknown | unfounded |
| `:249` `reg_plain_02_holder_step` | Safe | Unknown | unfounded |
| `:344` `slot_lost_01_second_root_parenthesised` | Safe | Unknown | lost precision: every value written is a caller root |
| `:289` `slot_neg_03_post_step` | Safe | Unknown | unfounded |
| `:324` `slot_neg_07_derived_from_global` | Safe | Unknown | unfounded |

The `slot_neg_*` rows that stay `Unknown` were refused at the base by another
rule (an unread assignment expression). They now carry the refusal of their
plain twin.

In `quirin-source-analysis/tests/loop_owner_coro_plugin.rs`, three new tests
failed at the base: `nc_a_parenthesised_rebinding_makes_no_fresh_instance`,
`nc_a_parenthesised_member_write_beside_a_fresh_store_is_not_derived` and
`nc_a_parenthesised_flag_write_in_an_unread_unit_is_not_derived`. Each holds a
positive control and a plain twin.

**Existing suites.** The whole Rust suite ran, and no existing pin or lock moved.
Five gateway locks and one contract test fail, with the same text on the base
sources ([gate](gate.md)); every lock difference is a contract digest, not a
verdict.

**Fluent Bit.** [`scripts/write_form_census.py`](scripts/write_form_census.py)
reads the sources without expanding macros. On `1a9b0d532`
([artifact](artifacts/fb-1a9b0d532-write-forms.json)), 23 contracts state a
checked callback clause and 21 matching definitions exist in the tree; none
writes a formal its clause names in a missed spelling. No `flags` or
`is_threaded` member is written around its expression. Outside `lib/` no name
is written in parentheses except `mk_utils.c`'s `*(_result) = *p` in a Windows
branch, which writes through the pointer. Trees `046accf6` and `e7117a6d3` give
the same answer. Macro-expanded writes are FQ-75's census, which found no
formal. No audit was run, so this is a static argument.

## 4. Lean

`QCore.OtherAdjacencyWriteReaders` has 16 theorems, and 4 generated vector
theorems bind it. Per reader it states the gap, that the amended reading sees
every write, and that it admits nothing new. The main ones:

- `a_written_callback_validates_nothing`: a body that writes the callback formal
  in any spelling validates no invocation clause (through
  `QCore.CallbackBodyValidation`);
- `a_derived_root_is_written_from_roots_only`;
- `an_admitted_line_has_one_write`;
- `every_group_write_is_seen`.

`other_adjacency_write_readers.vectors.json` (12 + 16 + 16 + 9 rows) binds
`rebound`, `parenthesised_names`, `written_in_parentheses` and
`member_written_around`. Token extraction and the Rust-to-Lean correspondence
stay review premises (trust boundary 28).

## 5. Other readers of the shape

The search covered `qcore-c-gateway/src` and `quirin-source-analysis/src`. The
latter has none. `condvar_census/{last_use,unseen,destroyed}.rs` already strip
parentheses, and the AST readers are not affected. The rest are registered, not
fixed, because each reads members or counts and needs its own controls:

- `FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS`: fail-open in principle;
  reachability was not measured. Lines at this card's tip:
  `legacy_retained_by.rs:365` (`path_stable_with`; it also misses `*=`, `/=`,
  `%=`, `<<=`, `>>=`), `legacy_member_move_out.rs:168` (`stated_admitted`),
  `legacy_counted_users.rs:780` (`counter_write`) and `:1393` (steps),
  `legacy_slot_move_borrow.rs:1157` (`assignments`), `condvar_census.rs:1226`
  and `:1804`, `condvar_census/stop_paths.rs:484`, `:655` and `:723`,
  `loop_owner_holder_opaque.rs:113`, `array_bounds.rs:1965`,
  `:1999` and `:2083`,
  `parallel_race.rs:1362`.
- `LOOP-OWNER-ASSIGNMENTS-PLAIN-STEPS`: `loop_owner_instance::assignments` does
  not list a plain `x++` or `x += n`. `untyped_member` does not read
  `&b->flags`.
- `GROUP-WRITE-READER-OVER-REFUSALS`: precision only. `parenthesised_writes`
  takes `if (p) ++q;`, `(p) >= 1` and `(p) - -1` for writes of `p`; `rebound`
  takes `x == y` for one.

## 6. Files likely to conflict

`lexical_nested_assignment.rs`, `legacy_callback_route.rs`,
`loop_owner_instance.rs`, `loop_owner_coro_plugin.rs`, `owned_out_member.rs`,
`docs/agents/rules/{10o,13y,72}.md`; generated: `docs/agents/gateway.md`,
`proof/QCore.lean`, `docs/reports/INDEX.md`.

## 7. Gate

See [gate.md](gate.md).
