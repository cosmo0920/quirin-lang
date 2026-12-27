# PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE

This card covers the soundness follow-up of the same name, registered by
[FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE](../formal-mutation-parenthesised-member-write/README.md).
Base `93f777dc8`. Gateway rules **10e**, **38c**, **41**, **5f**, **5l**,
**12n**, **38k** and **96** are amended; the Lean modules are
`QCore.DeclaredMemberWrite` and `QCore.GroupedPlace`.

## 1. The defect

Two token readers knew a write of a contract-declared member only as
`NAME -> FIELD` beside its operator. A write they did not match was skipped, so
the exit was published `Safe`:

| Statement | Base | Now |
|---|---|---|
| `t->users = 5`, a declared user counter | `Unknown` | `Unknown` |
| `(t)->users = 5` | **`Safe`** | `Unknown` |
| `t->users++` | `Unsafe` (provisional) | same |
| `(t)->users++` | **`Safe`** | `Unsafe` (provisional) |
| `p->on = 1`, a cell protocol's guard | `Unknown` | `Unknown` |
| `(p)->on = 1` | **`Safe`** | `Unknown` |

A macro that parenthesises its argument spells the wrong rows.

## 2. The change

| File (`crates/qcore-c-gateway/src/`) | Change |
|---|---|
| `declared_member_write.rs` | new: finds a write at its operator; the base is one name in any parentheses, or not resolved |
| `legacy_counted_users.rs` | reads writes and zero checks through it; an unresolved base undecides the clauses |
| `legacy_descriptor_cells.rs` | places through parentheses; `+=`, `++` and `--` are stores of an unread value; a store through a name with no known object refuses unless it leaves the guard dead |
| `legacy_cell_write_floor.rs` | new: every write of a protocol member in Clang's tree refuses unless rule 38c recorded its step |
| `legacy_parenthesised_member_write.rs` | `hides_a_declared_member` removed (section 5) |
| `typed_access_path.rs`, `legacy_return_family.rs` | `(*p).f` carries the may-alias obligation of `p->f` |
| `grouped_place.rs`, `parallel_race.rs` | the race extractor reads one spelling of a place |
| `member_handoff.rs`, `registration_by_id.rs`, `legacy_member_move_out.rs`, `legacy_list_iteration.rs` | interference scans read grouped bases |

## 3. Measured base forms

`tests/declared_member_write.rs` is new: 161 cases, locked. For the counter and
for the cell, each of these spellings has the plain spelling's status and
diagnostics: `(p)->f`, `((p))->f`, `(p->f)`, `((p)->f)`, prefix and postfix
steps, compound assignments, a macro expansion, and the same as a value, a
condition, a `for` clause and a `return`. These bases are not one name and end
`Unknown`: a cast, `(*pp)->f`, `(c ? a : b)->f`, `(&s)->f`, `(*p).f`,
`p[0].f`, `(&*p)->f`, a chain, an embedded record, a call, and for cells also a
local bound to another object's pointer. Reads, other members, `p->on = 0`,
undeclared cells and another record's `on` stay `Safe`.

The setter form `((p)->f = v)` beside records rule 41 does not admit can keep an
extra access refusal; both spellings are `Unknown` there.

[`artifacts/moved-cases.txt`](artifacts/moved-cases.txt) lists each case whose
answer differs from the base: 74 go from `Safe` to `Unknown`, 7 from `Safe` to
provisional `Unsafe` and 10 stay `Unknown` with another diagnostic. The other 70
do not move.

Two readings leave this pattern, both to the plain spelling's answer:

- `t->users--; if ((t)->users == 0) …` goes from provisional `Unsafe` to
  `Unknown`: the zero check after the drop is read now.
- In the race extractor a lock or a join spelled with a grouped base is read, so
  a guarded access reported `Unsafe` can become `Safe`.

## 4. Census of the other token readers

Method: every C fixture the gateway's suites analyse was analysed again at the
base with each member access rewritten as `(P)->F`, `(*P).F` and `(P->F)`
(388 suites). A move from non-`Safe` to `Safe` is a lead. The fixed tree was
measured again on the unit tests and every suite with a lead. A whole-body
rewrite cannot show a scan that misses one odd spelling beside plain ones, so
the scans for interfering uses were also read by hand.

| Reader | Grouped spelling missed? | Fails towards | Result |
|---|---|---|---|
| `legacy_counted_users.rs` `counter_write`, zero checks | yes | `Safe` | **fixed** |
| `legacy_descriptor_cells.rs` `member_place` and stores | yes | `Safe` | **fixed**, with the floor |
| `typed_access_path.rs` `record_bases` | `(*p).f` | `Safe`: `k_free(q); return (*p).n;` | **fixed** |
| `legacy_return_family.rs` `arrow_roots` | `(*p).f` | `Safe`: same | **fixed** |
| same two, `p[i].f` | yes | `Safe` | `MAY-ALIAS-ELEMENT-MEMBER-BASE` |
| `parallel_race.rs` | yes, about 15 fixtures `Unsafe` to `Safe` | `Safe` | **fixed** for grouped bases; other bases `PARALLEL-RACE-UNREAD-MEMBER-BASES` |
| `member_handoff.rs` `place_and_formal` | `(p)->F` before the store | acceptance | **fixed** |
| `registration_by_id.rs` `null_test` | `(r)->cb = v`; also `keep(r)` | acceptance | **fixed** |
| `legacy_member_move_out.rs` `stated_admitted` | `&(b)->M`, `&b->x->M`, `(b->M) = v` | acceptance | **fixed** |
| `legacy_list_iteration.rs` link guard | `&(x)->_head`, a grouped list head | acceptance | **fixed** |
| `condvar_census/*` | grouped callee, pointer condvar, result read | `Discharged` | `CONDVAR-CENSUS-PARENTHESISED-PLACES` |
| `loop_lifetime` and `loader_abi_modes` body checks | yes | a contradicted declaration stays | `PARENTHESISED-BASE-HIDES-CONTRACT-CONTRADICTION` |
| inferred formals over a null-joined local | yes | `Safe` under a recorded precondition | `GROUPED-READ-INFERS-NONNULL-FORMAL` |
| `legacy_call_argument_access.rs`, rules 74/71a | yes | two fixtures lose a precision refusal; no wrong `Safe` reproduced | none |
| `legacy_member_release.rs`, `legacy_member_effect.rs` | yes | any other use of the base refuses | closed |
| `legacy_slot_move_borrow.rs`, `legacy_slot_move_summary.rs`, `legacy_retained_by.rs`, `legacy_reference_count.rs`, `realloc_co_actual.rs` | yes | a shape not recognised refuses | closed |
| `legacy_container_publication.rs`, `owned_out_member.rs`, `legacy_callback_route.rs` | writes of the name are read in parentheses (rule 10o) | an unread root refuses | closed |
| `typed_field_access.rs`, `aggregate_store.rs`, `borrowed_actual.rs`, `legacy_classify.rs`, `indirect_chain_access.rs`, `variadic_nested.rs`, `legacy_token_shapes.rs` | yes | the access gate refuses | closed (precision) |
| `thread_entry_census.rs`, `loop_owner_*` | yes | same decisions, other text | closed |
| `array_bounds.rs`, `index_extent.rs`, `null_deref/*` | some | only `Safe` to `Unknown` | closed (precision) |
| `legacy_conditional_embedded_storage.rs`, `readonly_actual_frame.rs`, `legacy_self_link_init.rs` | yes | match a pinned source shape or refuse | closed |

"Closed" rests on the rewrite finding no lead there and, for the scans, on
reading the code; it is not a proof. The rewrite reaches only what a suite
analyses.

Three writes that name no member stay unread, as both rules already state: a
write through a pointer to the member, and a whole-record store. They are open
findings of the never-Safe corpus and named follow-ups.

## 5. Rule 41's refusal

`hides_a_declared_member` is removed. With both readers seeing through the
parentheses, `X_SET(t, users, 5)` and `X_SET(p, on, 1)` reach them and are
refused by the counter's and the protocol's own diagnostics. These two locked
rows of `tests/parenthesised_member_write.rs` stay `Unknown` and change text.

## 6. Fluent Bit

[`scripts/fb_writes.py`](scripts/fb_writes.py) preprocesses each of the 1,563
compile commands of the pinned input (`1a9b0d532`; none failed) and lists every
write of a declared counter or cell name by the spelling of its base. A control
file shows it finds grouped, macro, element and `(*pp)->` bases.

**No production write has a parenthesised base.** Of 72 distinct writes, 68 are
`NAME->`; the other four are object writes (`output.ch_events[1] = …`) in
`tests/internal` ([list](artifacts/fluent-bit-writes.txt)). So the search finds no published `Safe` on Fluent Bit that was
wrong because of this spelling.

[`scripts/unit-route.sh`](scripts/unit-route.sh) ran the opt-in route at the base
and at `6ece821be`, both exit 0, over the 17 production units that write a
declared member. Each report has 930 functions: 349 `Safe`, 11 `Pending`, 564
`Unknown`, 6 provisional `Unsafe`. **No verdict and no diagnostic moves.** Sixteen
functions differ only in path-dependent hashes of the two checkouts.

Not measured on Fluent Bit: the parallel-race route, the condvar census on
grouped places (a source search of `src`, `include`, `plugins` and `tests` finds
no grouped pthread actual and no grouped member callee), and `(*p).f`, which one
unit spells, `lib/monkey/plugins/dirlisting/dirlisting.c`, outside the 17.

## 7. Controls

[`scripts/mutations.py`](scripts/mutations.py) removes each new check in turn
([results](artifacts/mutations.txt)): 28 of 29 are caught, and a green run
follows. The survivor is expected: a body with an unread cell write is already
`Unknown`, so marking its exits unmodeled is a second line of defence.

The adversarial never-Safe corpus gains seven enforced cases and five open
findings (element member, address of a counter and of a cell, whole-record store
over a counter and over a cell).

## 8. Lean

`QCore.DeclaredMemberWrite` models the reading of a write by base and operator
(48 shared vectors) and the floor's decision; `QCore.GroupedPlace` models which
parentheses the race extractor may drop. `AuditDeclaredMemberWrite.lean` has no
`sorry` and no project axiom. These are models of the decisions. That a token or
a Clang node is classified rightly, the interference scans of section 4 and the
`(*p).f` obligation are Rust only, held by fixtures and mutations (trust
boundary 28).

## 9. Proposed row sentences

- **R08** and **W01**, appended to `remaining_boundary`: "A write of a declared
  user counter or protocol cell is read through any parentheses, and a write
  through a base that is no name is undecided
  (PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE); a write through a pointer to
  the member and a whole-record store are not read."

`full_conformance` stays false.

## 10. Gate

`scripts/gate_scope.py --base 93f777dc8` ran once, on `0d1d57179`:

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (`-D warnings`) | 0 | |
| lean | 0 | 755 audits |
| python | **1** | 939 tests, 1 failure |
| rust-suite | 0 | 878 units; 12,913 passed, 0 failed, 28 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

The failure was `test_every_vector_file_is_audited_in_lean`: the audit file
lacked three `#print axioms` lines for vector counts. `c2336ada1` adds them and
changes nothing else. The gate scoped to that file then passed: lean 1 audit,
python 939 tests, the two Rust targets that read `proof/` 6 passed. The full
scope was not run again.

Also run: Clippy 1.100.0 on `qcore-c-gateway`, all targets, host and
`x86_64-pc-windows-msvc`, both exit 0; the LLP64 fixture scan, 0 hits. No
Windows or macOS test and no full Fluent Bit audit was run.
