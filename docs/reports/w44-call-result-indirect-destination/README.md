# W44-CALL-RESULT-INDIRECT-DESTINATION: an owned call result behind a defining alias

Card for the follow-up of the same name (`p->f = g()`, `a[i].f = g()` refused
at the destination). Base `68ec4a45e`. Gateway rule **68b**, Lean module
`QCore.DefinedAliasMember`. First slice; the entry stays open, amended to what
remains.

## 1. Re-measurement

The newest saved audit (`private/two-cards-audit/after/current`, Fluent Bit
`1a9b0d532`, older than the base) was read again with
[scripts/remeasure.py](scripts/remeasure.py). It is a lexical reading of the
source line at each refused origin, so its classes are approximate.

| | Leaves | Unknown functions | Blocked by this alone |
|---|---|---|---|
| Entry (W46) | 943 | 513 | 28 |
| This reading | 718 | 387 | 29 |

By callee (leaves / functions): a contracted owned pointer 308 / 207; an
uncontracted callee with no row 297 / 172; a run-defined callee that is Unknown
51 / 37. The rest are borrowed or counted results, scalars, `realloc` and
static results.

**The slice the task suggested was already discharged.** A scalar result of a
contracted callee stored into a member or an element is rule 14a's and rule
67's: `r->n = list_len(s)` and `r->rows[r->n].cnt = list_len(s)` are `Safe` on
the unchanged base. The suite pins both with their near-misses.

## 2. Root cause and fix

An owned result needs a field link that a later release can find. The aggregate
store (O04-B08) has that link for `r->f = g()` on a record this body allocated.
It still refused `rd_kafka_DeleteRecords_new` and its siblings, because it asks
whether the member is one pointer, and the declaration reader answers `Opaque`
for `A *f` where `A` is a typedef that **defines** its struct, union or enum
(`typedef struct rd_kafka_topic_partition_list_s { ... }
rd_kafka_topic_partition_list_t;`). The same member spelled `struct TAG *f` was
linked.

Rule 68b answers only that question. An alias naming an object type with no
pointer level (C11 6.7.8p3), under exactly one `*`, with no array and no
`volatile`/`_Atomic`, in a record with one complete non-union definition, is one
pointer **for the aggregate store only**. The shared classifier and every other
consumer keep their answers. The pointee is not named, so storing a variable
still refuses. All flow premises are O04-B08's, unchanged.

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/defined_alias_member.rs` | New: the decision, declaration unit tests, the shared vectors |
| `crates/qcore-c-gateway/src/typed_field_access.rs` | Hook: one member class and its accessor |
| `crates/qcore-c-gateway/src/aggregate_store.rs` | Hook: one term in `admitted_field` |
| `crates/qcore-c-gateway/src/lib.rs` | `mod` line |
| `proof/QCore/DefinedAliasMember.lean`, `proof/AuditDefinedAliasMember.lean` | Lean parity, 9 theorems |
| `crates/qcore-c-gateway/tests/call_result_indirect_destination.rs` and its lock | New suite, 16 locked rows |
| `docs/reports/libc-reading-site-evidence/bindings.json` | Re-pin: the whole-file digest of `typed_field_access.rs`. The edit only adds lines and leaves the pinned `fn scalar_pointer_result` unchanged; a sibling card editing that file needs the merged file's digest |
| `tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Rule enrolled with two never-`Safe` cases |

## 3. Controls

Before the change every `r->list = ...` row below was `Unknown` with "indirect
memory access is outside the resource projection".

| Control | Answer now |
|---|---|
| Owned result linked (struct, enum, union, forward and defining, `const` pointee) | `Safe` |
| Child released through the link, then the record | `Safe` |
| Uncontracted callee | `Unknown`, the callee named |
| Member overwritten while it holds an owned result | `Unsafe`, leak |
| Record released with the result still linked | `Unknown` |
| Callee releases the record (`r->list = g(r)`) | `Unsafe` (leak; plus a custody conflict if `r` is returned) |
| Record released before the statement | `Unknown` |
| Aliased record, local array element, `list_t **` member | `Unknown`, the earlier refusal |
| `r->rows[i].cnt = g(&i)` | `Unknown`, the earlier refusal |

C leaves the evaluation of `r` and the call unsequenced (C11 6.5.16p3), so the
record must be this body's on both sides of the call. The callee-releases rows
check that; each answers exactly as its `struct list_s *` twin does. The
`Unsafe` rows are synthetic fixtures.

Mutations: 9 of 9 caught ([mutations/mutations.log](mutations/mutations.log)).
The completeness guard and the clearing at a second definition cover for each
other, as for every sibling member class; each alone survived a first run, so
they are mutated together.

## 4. Moved rows

The opt-in `current` command ran over the 42 units whose refused stores have a
call-bound local base ([scripts/selection.json](scripts/selection.json), Monkey
excluded), once with the rule's hook disabled and once with it: 2,641
functions, the same set on both sides. This is a narrow comparison, not a
baseline. `Safe` 558 -> 566, `Unknown` 2,058 -> 2,050, `Pending` 24 and `Unsafe`
1 unchanged.

Eight rows moved, all `Unknown` -> `Safe` (`lib/librdkafka-2.15.0/src/`):

| Row | Why |
|---|---|
| `rdkafka_admin.c:3951` `rd_kafka_DeleteRecords_new` | store at 3956 linked |
| `rdkafka_admin.c:4098` `rd_kafka_ListOffsetsResultInfo_new` | store at 4103 linked |
| `rdkafka_admin.c:4110` `rd_kafka_ListOffsetsResultInfo_copy` | its callee is now summarised |
| `rdkafka_admin.c:4120` `rd_kafka_ListOffsetsResultInfo_copy_opaque` | the same |
| `rdkafka_aux.c:341` `rd_kafka_topic_partition_result_new` | stores at 349 and 352 linked |
| `rdkafka_aux.c:389` `rd_kafka_topic_partition_result_copy` | its callee is now summarised |
| `rdkafka_aux.c:396` `rd_kafka_topic_partition_result_copy_opaque` | the same |
| `rdkafka_share_acknowledgement.c:33` `rd_kafka_share_ack_batch_entry_new` | store at 45 linked (enum alias) |

Each was read against its source. Another 22 functions stay `Unknown` with
different diagnostics, usually the next blocker behind the store. Every one is in
[artifacts/rows-before-after.txt](artifacts/rows-before-after.txt).
In these units the class falls from 531 leaves / 288 functions / 18 blocked by
it alone to 509 / 274 / 12. Units outside the selection were not run.

## 5. Evidence and limits

- Added: a source route (gateway rule), and a Lean model with 9 audited
  theorems. The Rust decision is bound to it by 8 shared vectors. The store half
  of the model is fixture-level, not a refinement theorem.
- Not added: a native run, a CT mapping, a contract. No full audit was run.
  `full_conformance` is unchanged.

## 6. What remains

The entry is amended, not retired. Still refused:

- a store on one arm only (`rd_kafka_ElectLeaders_new`, `rdkafka_admin.c:9593`):
  the store is now linked, and rule 11c refuses the escape of a partial link
  (registered as `W44-CALL-RESULT-ONE-ARM-LINK`);
- a member reached through an inline union (`rko->rko_u.err.errstr = ...`,
  `rdkafka_op.c:641`) or a record holding one (registered as
  `W44-CALL-RESULT-UNION-PATH`);
- an element (`ret->topics[i] = ...`), a `realloc` into its own operand, a
  counted result (`rd_kafka_toppar_keep`), and static results
  (`K3-STATIC-RESULT-POINTER-STORES`);
- an uncontracted or Unknown callee, by design.

## 7. Gate

The scoped card gate receipt is [gate/gate.json](gate/gate.json). The suite, the
full Lean audits and Windows-target Clippy of the gateway also ran on their own.
A first gate run failed four reading-site tests on the digest re-pinned above; every
other step passed.
