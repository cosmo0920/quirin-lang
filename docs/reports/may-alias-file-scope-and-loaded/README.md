# MAY-ALIAS-FILE-SCOPE-NAME and MAY-ALIAS-LOADED-POINTER

This card discharges two soundness follow-ups registered by
[MAY-ALIAS-TYPEDEF-RECORD](../may-alias-typedef-record/README.md). Base
`6db2669db`. Gateway rule **5f** is amended; `QCore.MayAlias` gains the relation.
Each fix has its own commit and its own Fluent Bit audit.

## 1. The defects

After `k_free(q)`, with every name a pointer to the same record:

| Read | At the base | Now | Fix |
|---|---|---|---|
| `g->n`, `g` a file-scope name | `Safe` | `Unknown` | F |
| `p->n` after `k_free(g)` | no refusal of its own | refused as `p/g` | F |
| `h->m->n`, `h->a[i]->n`, `(*pp)->n`, `get()->n` | `Safe` | `Unknown` | L |
| `((struct s *) v)->n`, `h->m->n` with `h` of the released record | `Safe` | `Unknown` | L |

The typed rules put the obligation on the first step from a parameter or a
local, so a read that starts elsewhere had none.

## 2. What decides now

`legacy_source_record_reads.rs` reads Clang's tree of a function that releases a
name. It finds every read of a record through a pointer, with the record's
class and the way the pointer is reached, and places the read at the nodes of
its statement. `may_alias::source_read_obliges` says which reads are related to
which released names:

- **F**: a read through a file-scope name, to every release of its record; and a
  read through a name of the body, to a release of a file-scope name.
- **L**: a read through a pointer with no name, to every release of its record;
  and the read of the name that pointer is loaded through.
- A plain read through a name of the body stays with the typed rules.

A read is refused where a related name may have been released before it. Two
facts the gateway already had discharge it: the name was assigned a fresh object
(provenance), or a test showed the two pointers unequal. No inequality of a
file-scope name counts, because a callee can assign one.

A read is before a release on its own lines only when its statement ends before
the call, or it is an operand of that call, and no loop on those lines repeats
the release. The order of the text inside one expression is not used. A release
in a block that only `return` leaves (`if (!b) { k_free(it); return; }`) never
precedes a read outside that block.

It fails closed: a record type that is not read is related to every record, a
read whose statement has no node is placed at every node, and a function whose
tree is not read is refused at every node when a certificate is analysed. A unit
nested too deep for an index is the one exception: its function's own definition
is read, and it is let through only when no expression there may point to a
record. The reader only adds refusals; it admits nothing.

## 3. Fluent Bit

Full opt-in audit of Fluent Bit `1a9b0d532`, 187 units, one binary per commit.
F was measured alone; L was measured on top of F, as the commits are stacked.

| | Functions | Safe | Unknown | Pending | Unsafe (provisional) |
|---|---:|---:|---:|---:|---:|
| base | 4,967 | 1,222 | 3,671 | 51 | 23 |
| F | 4,967 | 1,222 | 3,671 | 51 | 23 |
| F and L | 4,967 | 1,222 | 3,671 | 51 | 23 |
| final code | 4,967 | 1,222 | 3,671 | 51 | 23 |

The final code adds the two readings of section 4's last paragraph to F and L; its
audit equals theirs row for row, diagnostics included.

The base figures are the archived audit of MAY-ALIAS-TYPEDEF-RECORD's tip, not a
new run. **No verdict moves with either fix, and no row leaves `Safe`**, so there
is no lost row to give a reason for and no discharge was added.

An instrumented prototype asked why. 831 functions release a plain name; 97 of
them are `Safe`, and those destroy or free one object. The functions that also
read a related record were already `Unknown`.

Rows that keep their verdict and gain an `unknown_alias` diagnostic
([list](artifacts/fluent-bit-moved.txt)); none loses one:

| Fix | Rows | What they are |
|---|---:|---|
| F | 19 | 17 librdkafka unit tests whose assertions print to `stderr` after an op or a broker was destroyed (`stderr/rko`): the typedef is declared twice, so its record is unread and related to `FILE`. One test closes a temporary `FILE` and prints to `stderr`: one record, two objects. `mk_utils_set_daemon` closes `stderr`, then `stdout` |
| L | 44 | Loops that unlink and destroy list entries (`errstack->link.tqe_next`), lists held in `rkcg` and `rko` beside a released list, and rows where an unread type (an op, an OpenSSL type) is related to everything |

One row is in both, so 62 rows differ from the base: 61 `Unknown` and one
provisional `Unsafe`, which was `Unsafe` before. The 19 rows of F come from three
sources, read in the C. For L the flagged lines of 33 of the 44 rows were read; no
use of a released object was seen. The other 11 were not read.

No cost in time was measured: the host was shared, and the runs used 4,898 s (F),
3,988 s (F and L) and 4,094 s (final code) of CPU, a spread larger than any effect
to look for.

## 4. Movements in the tests

- `tests/file_scope_record_alias.rs` (new): 156 locked cases, 136 `Unknown`, 20
  `Safe` controls.
- `tests/loaded_pointer_alias.rs` (new): 304 locked cases, 280 `Unknown`, 24
  `Safe` controls.
- Five cases join the never-Safe corpus.
- One earlier `Safe` case moves to `Unknown`: `removed_chain_control` of
  `tests/return_position_contract_route.rs`. It frees an object the body acquired
  and then reads `other->head->next` through a formal of the same record. It is
  correct C. The plain spelling `other->n` is refused at the base for the same
  reason, which is registered: `MAY-ALIAS-RELEASED-HERE`.
- Ten earlier `Unknown` cases stay `Unknown` and name one more pair: three in
  `typedef_record_alias`, two in `indirect_chain_access`, two in
  `ag2_unresolved_alias`, one each in `typedef_alias_actual`,
  `borrow_residuals_boundary` and `reach_gate_positions`.
- Every mutation of the new checks is caught by a named test
  ([results](artifacts/mutations.txt)).

The first full run of the crate's suites found what the card's own tests had not:
`Safe` cases with the whole body on one line, and two of a unit too deep to index,
had become `Unknown`. The returning block and the reading of a single definition
in section 2 settle them; those tests pass unchanged.

## 5. Lean

`QCore.MayAlias` defines the relation (`sourceReadObliges`, `sourcePeer`) and the
refusal (`refusesSource`); its statements are listed in
`proof/AuditRecordAccessObligation.lean`, and the table `source_read` of the
shared vectors ties `source_read_obliges` to the Lean function. Lean 4.35.0 and
4.37.1 both check it, with no axiom beyond `propext`, `Classical.choice` and
`Quot.sound`. `a_block_that_ends_in_return_is_left_by_return` is the statement
behind the returning block, and `a_jump_leaves_the_block_without_returning` shows
that its premise is needed. The model starts from the reads and their classes. That the reader
finds every read, and places it at the right nodes, is tested and not proved.

## 6. What stays open

- `MAY-ALIAS-POINTER-MEMBER-TEST` (soundness): `k_free(q); if (p->next)` is `Safe`.
- `MAY-ALIAS-RELEASED-PLACE` (soundness): `k_free(h->m); return q->n;` is `Safe`.
- `MAY-ALIAS-REPEATED-TYPEDEF-UNREAD` (precision): a repeated or opaque typedef is
  related to every record.
- A `void *` that is released or read has no class and is related to nothing.
- `MAY-ALIAS-SCALAR-POINTEE`, `MAY-ALIAS-ELEMENT-INEQUALITY` and
  `MAY-ALIAS-RELEASED-HERE` are untouched.

`full_conformance` stays false. Proposed text for the last sentence of row W01's
`remaining_boundary`, for the integrator:

> Two names whose types point to one record are related however the type is
> spelled (MAY-ALIAS-TYPEDEF-RECORD), and so are a file-scope name and a pointer
> with no name (MAY-ALIAS-FILE-SCOPE-NAME, MAY-ALIAS-LOADED-POINTER); a test of a
> pointer member and a release of a loaded pointer are not
> (MAY-ALIAS-POINTER-MEMBER-TEST, MAY-ALIAS-RELEASED-PLACE).
