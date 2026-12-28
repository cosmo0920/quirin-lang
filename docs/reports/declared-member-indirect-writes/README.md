# DECLARED-MEMBER-INDIRECT-WRITES

This card covers two soundness follow-ups registered by
[UNREAD-MEMBER-SPELLINGS](../unread-member-spellings/README.md), each in commits
of its own. Base `6db2669db`. Gateway rules **10e** and **38c** are amended;
`QCore.DeclaredMemberFill` and `QCore.DeclaredMemberView` are new.

## 1. The two gaps

A *declared member* is a user counter (rule 10e) or the guard or a cell of a
descriptor protocol (rule 38c).

| Follow-up | Accepted at the base | Now | Commits |
|---|---|---|---|
| `DECLARED-MEMBER-FILLED-BY-CALLEE` | `memset(&t->users, 0, sizeof(int))`, `memset(t, 0, sizeof(*t))`, `memcpy(t, o, sizeof(*t))` `Safe` | `Unknown` | `259efbdf1`, `af1e4be5b` |
| `DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE` | `int *u = (int *) t; *u = 5;` and, beside the counter in a union, `t->raw = 5` `Safe` | `Unknown` | `7cdafbe90` |

The second commits build on the first: a conversion handed to a callee without a
body here is settled by the first rule.

## 2. What decides now

1. **A callee that is handed the storage.** UC-FRAME, "a callee that says nothing
   of the count keeps it", now covers only a callee that can know the record. A
   call of a declared function without a body here, handed storage that holds a
   declared member, undecides the protocol unless one of these holds: its
   declaration states the effect at that position; it releases the object; the
   parameter points to `const`; the parameter's own type holds the member and no
   store through it is declared; or the object is new. `memset` is refused by
   its `void *`, not by its name. No list of names is kept.
2. **A new object.** `t = malloc(sizeof(*t)); if (!t) return -1; memset(t, 0,
   sizeof(*t));` stays readable. The order of the statements proves it: `t` is a
   local or formal whose address is never taken; it got the result of a function
   C declares with the attribute `malloc` (or `alloc_size` and no pointer
   parameter) whose contract returns custody, or is a record declared there; it
   is only compared with null between that statement and the fill; and no label,
   loop or `switch` comes between. Where the member is a cell, the call is
   handed no other pointer: a copied descriptor has two names.
3. **A conversion of the record's pointer** to another type undecides the
   protocol, unless its value is discarded, compared, dereferenced where it stands
   and only read, handed to a callee that rule 1 settles, or handed to one that
   releases the object.
4. **A union member** that shares storage with a declared member, or with a
   record that holds one: a store to it, its address and a fill of it are read as
   the declared member's. A member of an unnamed struct or union is its record's
   own (C11 6.7.2.1p13), so `(*v).live = 1` is read as `v->live = 1`.
5. **A typedef declared twice** (C11 6.7p3) is read when all its declarations
   give one record, whichever is in scope.

## 3. Movements

`tests/declared_member_fill.rs` (102 locked cases) and
`tests/declared_member_view.rs` (77) are new, and the never-Safe corpus gains
five cases. In `unread_member_spellings`, seven rows that hand a counter's address
to a declared `void *` parameter go from `Safe` to `Unknown`. The fixtures of
`descriptor_cell_protocols` and `cell_protocol_close_actual` declared a logging
helper `void *` and now declare the record it takes; the verdicts stand. No movement is anything but `Safe` to `Unknown`.

Correct C that is refused now: a body that only reads through a kept view
(`const void *u = t;`), a comparator that takes `const void *` and has its body in
the unit, and a pointer stored in an opaque `void *` member.

## 4. Fluent Bit

Full opt-in audits of Fluent Bit `1a9b0d532` (187 units, exit 0 each). The
baseline is the recorded audit of
[MAY-ALIAS-TYPEDEF-RECORD](../may-alias-typedef-record/README.md), whose analyser
differs from this card's base in `qcore-frontend/src/frontend.rs` and one line of
`may_alias.rs`; fix 1 is
`af1e4be5b` and fix 2, which contains fix 1, is `7cdafbe90`. Later commits change
tests and documents only.

| | Functions | Safe | Unknown | Pending | Unsafe (provisional) | Rows with a new diagnostic |
|---|---:|---:|---:|---:|---:|---:|
| baseline | 4,967 | 1,222 | 3,671 | 51 | 23 | |
| fix 1 | 4,967 | 1,222 | 3,671 | 51 | 23 | 3 |
| fix 2, on fix 1 | 4,967 | 1,222 | 3,671 | 51 | 23 | 11 |

**No verdict moves and no `Safe` row is lost by either fix**, so nothing in this
audit was published `Safe` because of these gaps. The 14 rows were `Unknown`
before. Each was read in the C, and none writes a declared member: in all of them
the type of the record is not read, and a type that is not read may hold one.

| Fix | Function | Statement | Type not read |
|---|---|---|---|
| 1 | `rd_kafka_mock_cluster_io_del` | `memmove(&mcluster->handlers[i], ...)` | unnamed struct |
| 1 | `rd_kafka_msg_new0` | `memset(&rkm->rkm_u.producer, 0, ...)` | unnamed struct |
| 1 | `rd_kafka_ssl_ctx_load_providers` | `rd_list_add(..., prov)` | OpenSSL's opaque provider |
| 2 | `rd_kafka_broker_active_toppar_add`, `rd_kafka_broker_active_toppar_del`, `rd_kafka_broker_add`, `rd_kafka_broker_produce_toppars`, `can_use_topic_ids`, `rd_kafka_broker_fetch_toppars` | the head pointer conversion of the `CIRCLEQ` macros | unnamed struct |
| 2 | `rd_kafka_mock_cluster_io_add` | `rd_realloc(mcluster->handlers, ...)` | unnamed struct |
| 2 | `rd_kafka_cert_new`, `rd_kafka_ssl_set_certs` | `sk_X509_new_null()` and `sk_X509_NAME_new_null()` | OpenSSL's opaque stack |
| 2 | `rd_kafka_sasl_scram_conf_validate` | `scram_evp = EVP_sha1()` and two more | OpenSSL's opaque digest |
| 2 | `apply_typed_point_attributes` | `allocator.allocator_data = arena` | opaque `struct cfl_arena` |

A prototype of both fixes lost three `Safe` rows (`rd_kafka_Node_destroy`,
`rd_kafka_mock_request_destroy`, `rd_kafkap_leader_discovery_metadata_init`) and
gave 55 others a diagnostic. All three are correct C whose record type has a
typedef declared twice; point 5 of section 2 won them back.

**Time.** User CPU was 5,187 s for the baseline, 4,937 s for fix 1 and 4,711 s for
fix 2. Wall time, 955 s, 2,405 s and 2,125 s, is not comparable: the later runs were
held to a memory budget of 7 GiB and shared the machine with other cards, and the
baseline peaked at 14 GiB.

## 5. Controls

[`scripts/mutations.py`](scripts/mutations.py) removes each new check in turn
([results](artifacts/mutations.txt)): all 31 are caught and a green run of both
gaps follows. Four survived a first run and got a control each.

## 6. Lean

- `QCore.DeclaredMemberFill`: `an_admitted_fill_is_accounted_for`,
  `an_escaping_fill_is_never_held`,
  `a_newborn_object_is_fresh_and_unshared` and
  `filling_a_newborn_object_keeps_every_older_count`, over a heap in which objects
  are never reused; `a_used_name_may_be_an_older_object` shows why the null-test
  condition is needed.
- `QCore.DeclaredMemberView`: `an_escaping_view_is_never_held`, and over a layout
  of structs and unions `an_admitted_store_is_disjoint_from_every_declared_member`;
  `the_named_reading_missed_a_union_member` shows the gap.

Four tables are shared with Rust. Both audits hold on Lean 4.35.0 and 4.37.1 with
no `sorry` and no project axiom. These are models of the decisions: that a node of
Clang's tree is classified rightly is Rust only (trust boundary 28).

## 7. What stays open

Each is in [the amendments](integration-amendments.json).
`NEW-RECORD-CELL-GUARD-NOT-CHECKED` and `DECLARED-MEMBER-FILL-EXTENT` are soundness
gaps measured `Safe` before and after this card;
`DECLARED-MEMBER-READING-VIEW` and `DECLARED-MEMBER-UNREAD-POINTEE` are precision. A pointer that arrives as `void *`
designates no record in the body that receives it: the conversion that made it one
is refused where it is written.

## 8. Proposed row sentences

- **R08** and **W01**: in the sentence UNREAD-MEMBER-SPELLINGS added to
  `remaining_boundary`, replace "a callee that fills the record and a write
  through another type are not read" with "so are a callee that may fill the
  record, a kept conversion of its pointer and a store to a union member beside
  one (DECLARED-MEMBER-INDIRECT-WRITES); the extent of a write and the guard of a
  new record are not read."

`full_conformance` stays false.

## 9. Gate

`scripts/gate_scope.py --base 6db2669db` passed once, started on `80a8f277c`; the
commits after it change this report and its amendments only.

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (`-D warnings`) | 0 | |
| lean | 0 | 771 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 890 units; 13,074 passed, 0 failed, 28 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

A first start was killed by its 16 GiB memory cap while the Lean library built
cold; the modules were then built on their own. Also run: Clippy 1.100.0 on
`qcore-c-gateway`, all targets, host and `x86_64-pc-windows-msvc`, both exit 0; the
LLP64 fixture scan, 0 counted. No Windows or macOS test was run, and the provider
gate was not in the card's scope.
