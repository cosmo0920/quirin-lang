# MAY-ALIAS-TYPEDEF-RECORD

This card discharges the soundness follow-up registered by
[UNREAD-MEMBER-SPELLINGS](../unread-member-spellings/README.md). Base
`c750883ee`. Gateway rules **5f** and **11j** are amended; `QCore.MayAlias` gains
the class of a type spelled through typedefs.

## 1. The defect

After `k_free(q)`, a read of `p->n` was `Unknown` for `struct s *p, *q` and
`Safe` for `typedef struct s {…} S; S *p, *q`. A typedef is a synonym (C11
6.7.8p3), so both are one program. At the base, 27 pairs of declarations and
five reads (`p->n`, `(*p).n`, `p[i].n`, `p[0].n`, `(p + i)->n`) gave `Safe` in
all 135 cells: a typedef of a tagged or untagged record, of a pointer, of
another typedef, qualified, with attributes, a parameter of array type, a
redeclared typedef, two typedefs of one record, and a plain `union u *`.

## 2. What decides now

Three readers related records by the text `struct TAG`; the card named two.

1. **The class of a declared name** (`record_pointer_class.rs`, used by
   `may_alias.rs`). Every typedef of the unit is read with its declarators, and
   each parameter and local gets the record its type points to. The key is the
   tag, or the place of the definition when there is no tag. A name with two
   declarations has the class of each.
2. **The record of an expression** (`AggregateFacts::pointed_record`), which says
   whether `p[i]` and `*p` read a record. Clang gives `S *` no desugared type, so
   the name is resolved by the unit's typedef declarations.
3. **A void view** (`view_has_alias_peers`, rule 11j):
   `k = ((S *) v)->n` beside another `S *` was `Safe` and is refused as its
   plain spelling is.

**A type whose record is not read is related to every record pointer.** This
covers `typeof`, `_Atomic(…)`, a name with two meanings in the unit, a name no
typedef declares, and a declaration that is not parsed. A type that is read and
is no record pointer (`int *`, `void *`, `S **`) has no class, as before.

No typed rule reads these answers, so nothing is admitted that was refused.

## 3. Fluent Bit

Full opt-in audit of Fluent Bit `1a9b0d532`, 187 units:

| | Functions | Safe | Unknown | Pending | Unsafe (provisional) |
|---|---:|---:|---:|---:|---:|
| base `c750883ee` | 4,967 | 1,222 | 3,671 | 51 | 23 |
| this card | 4,967 | 1,222 | 3,671 | 51 | 23 |

**No verdict moves; no row leaves `Safe`.** The three groups the card asked for
are empty: (a) a real possible alias, 0; (b) correct C a discharge can settle, 0;
(c) correct C that needs a caller premise, 0. No discharge was added.

### Why the zero is a measurement

An instrumented build recorded, for each function, whether its declarations were
read, its related names, its unread names, and every read that met a released
peer. It also gave classes to the functions whose declarations the reader
refuses. Its verdicts are the card's.

| Question | Count |
|---|---:|
| `Safe` functions whose declarations were read | 1,214 |
| of these, with two related names | 62 |
| of these, that read a peer of a released name | 0 |
| `Safe` functions whose declarations were refused | 8 |
| of these, with two related names | 0 |
| functions with a name of unread type | 11 |
| of these, `Safe` | 0 |

The 62 were checked in the C. 55 release nothing: they are comparison functions,
copies and lookups. Three detach a cJSON item and delete it in one expression.
Four free the entries of a monkey list; the related names are the list cursors,
and the released object is the entry of another type. None releases one name and
reads its peer.

So librdkafka does spell most records through typedefs, but its functions that
release one pointer and then read another of its type were already `Unknown` for
other reasons.

### Rows that gain a diagnostic

23 rows keep their verdict and gain a diagnostic
([list](artifacts/fluent-bit-moved.txt)). Each was read in the C, and each is
correct C:

| Rows | Reading |
|---:|---|
| 14 | Distinct objects released in turn: lists or maps this body made (`rd_kafka_cgrp_handle_assignment_cooperative`, `rd_kafka_cooperative_protocol_adjust_assignment`, `sortPartitions`, `rd_kafka_sticky_assignor_assign_cb`, `rd_kafka_cgrp_modify_subscription`, `rd_kafka_mock_cgrp_consumer_member_next_assignment_can_bump_epoch`, `rd_kafka_ConsumerGroupDescribeResponse_parse`, `rd_kafka_mock_handle_ConsumerGroupHeartbeat`, `rd_kafka_mock_handle_ShareFetch`), two cJSON objects (`rd_kafka_oidc_assertion_create`, `ut_…_process_template_file`), and unit tests (`unittest_set_intersect`, `ut_cgrp_consumer_member_next_assignment0`, `ut_case_acknowledge_multiple_partitions`) |
| 1 | `balance`: `leftoverUnassignedPartitions` *is* `unassignedPartitions` unless a flag says it was copied, and it is freed only under that flag. The names may alias; the release needs the flag's correlation |
| 1 | `ut_sasl_oauthbearer_oidc_with_empty_key`: `parsed_token` is NULL when `json` is deleted |
| 7 | `interior-borrow-ended`: the rule that ends borrows counts the peers of a read as names the statement reads. `topic->err` is reported as a use of `prev`. No object is released (`INTERIOR-BORROW-READS-ALIAS-PEERS`) |

The one provisional `Unsafe` row among them, `ut_…_process_template_file`, was
`Unsafe` before for a leak on a failed test assertion. It is a verdict of the
model, not a defect of the project.

A first version also refused `apply_typed_point_attributes`: an opaque
`struct cfl_arena *` counted as a type that is not read beside a void view. No
definition in the unit has that tag, so it is none of the unit's defined records,
and it now has a class of its own. The row was `Unknown` in both versions.

The instrumented build of the table above was the first version; the final code
moves no verdict against it, and this row's diagnostics are its only difference.
Two functions show the existing provenance discharge at work on typedef'd records
(`rd_kafka_mock_handle_ShareFetch`, `rd_kafka_share_build_response_rko`).

## 4. Movements in the tests

`tests/typedef_record_alias.rs` is new: 258 locked cases, 190 `Unknown` and 68
`Safe` controls. Seven cases join the never-Safe corpus. No case of another
suite moves. A typedef now has its plain spelling's answer, which includes the
plain spelling's precision costs: `p = k_new(); … k_free(p); k = q->n;` is
refused for either spelling (`MAY-ALIAS-RELEASED-HERE`).

The digest of `typed_field_access.rs` in
`docs/reports/libc-reading-site-evidence/bindings.json` is pinned again, as
earlier changes to that file did. The function it pins the file for,
`scalar_pointer_result`, is byte-identical to the base.

## 5. Time

One audit at a time, 16 jobs, none of the card's other programs running:

| Run, in the order run | Wall s | CPU s (user + system) |
|---|---:|---:|
| base `c750883ee` | 950 | 5,501 |
| this card, first version | 935 | 5,439 |
| this card, final code | 955 | 5,528 |
| `67ae26363`, the audit's older baseline | 936 | 5,348 |
| base `c750883ee` again | 934 | 5,406 |

The two base runs differ by 1.8 % CPU. This card's two runs are 0.5 % above their
mean, inside that spread: no cost is measured. (A stray scan of mine used one
core for two minutes of the final-code run.)

The run that cost 12 % more CPU than its baseline was mostly the machine. It used
5,626 s of user time; the base here, which contains that card and a later one,
uses 5,153 and 5,073 s. Against `67ae26363` on the same night, both cards together
cost about 2 %, which is close to the spread.

## 6. Lean

`QCore.MayAlias` defines the shape of a type (`Base`, `Level`, `Shape.pointed`),
the typedefs of a unit (`viaTypedef`, `note`) and the relation (`related`).
Proved: `a_typedef_of_a_record_is_the_record`, `a_pointer_typedef_is_the_pointer`,
`two_typedefs_of_one_record_are_peers`,
`a_pointer_to_a_pointer_typedef_has_no_class`,
`disagreeing_typedefs_are_unread`, `an_agreeing_typedef_keeps_its_meaning`,
`an_unread_type_relates_to_every_class`, `an_undeclared_typedef_is_unread` and
`related_is_symmetric`. The vector tables `pointed` (18 rows) and `related` (9)
tie them to the Rust. No `sorry`, no project axiom. That tokens and Clang's tree
are read rightly is Rust only (trust boundary 28).

## 7. Controls

[`scripts/mutations.py`](scripts/mutations.py) breaks each reader in turn
([results](artifacts/mutations.txt)): all 33 mutations are caught, and a green
run of both groups follows. Four of the Clang reader's survived a first run; six
cells were added for them.

## 8. What stays open

Each is in [the amendments](integration-amendments.json).

- `MAY-ALIAS-FILE-SCOPE-NAME` (**soundness**, `Safe` today):
  `k_free(q); return g->n;` with a file-scope `g`.
- `MAY-ALIAS-LOADED-POINTER` (**soundness**, `Safe` today):
  `k_free(q); return h->m->n;`.
- `MAY-ALIAS-RELEASED-HERE` and `INTERIOR-BORROW-READS-ALIAS-PEERS` (precision).

Both soundness gaps have the same answer for `struct s *` and are older than
this card. `MAY-ALIAS-SCALAR-POINTEE` and `MAY-ALIAS-ELEMENT-INEQUALITY` were not
in scope. The reader still relates nothing in a function whose declarations it
refuses (`C02-P-ALIAS-UNTYPED`); section 3 measures that on Fluent Bit.

## 9. Proposed row sentence

- **W01**, appended to `remaining_boundary`: "Two
  names whose types point to one record are related however the type is spelled
  (MAY-ALIAS-TYPEDEF-RECORD); a file-scope name and a pointer loaded in the same
  expression are not."

`full_conformance` stays false.

## 10. Gate

`scripts/gate_scope.py --base c750883ee`, on `fc0da71cc`; the commit after it
adds this section only.

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (`-D warnings`) | 0 | |
| lean | 0 | 3 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 887 units; 13,049 passed, 0 failed, 28 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

A first run, on `079a1458d`, failed four tests of `libc_reading_site_evidence` and
`reading_site_domain`, all on the digest section 4 names. No other step failed.

Also run: Clippy 1.100.0 on `qcore-c-gateway`, all targets, host and
`x86_64-pc-windows-msvc`, both exit 0; the LLP64 fixture scan, 0 counted. No
Windows or macOS test was run, and the provider gate was not in the card's scope.
