# CROSS-MODULE-POINTER-CENSUS: where a pointer crosses translation units

Card CROSS-MODULE-POINTER-CENSUS, 2026-12-26, base `6812d2c8d`. Measurement only: no analyser, rule,
contract, provider or Lean change, and no verdict moves. "Module" is a C translation unit
([plan](../../plans/fragment-linking/README.md)).

The [other census](../cross-module-pointer-census/README.md) of this plan counts the diagnostics of two
saved audit reports. This one reads the linked units themselves, so the two sets of counts differ.

## Result

Fluent Bit `1a9b0d532`, the 1,210 C units linked into `fluent-bit`:

| Rank | Kind | Crossing places | Also released | Released by a unit that does not store it | Unknown rows it blocks alone (counted / confirmed by hand) |
|---|---|---|---|---|---|
| 1 | record field | 2,360 | 1,273 | 344 | 17 / 10 |
| 2 | out parameter | 374 | 187 | 185 | 2 / 2 |
| 3 | callback user data | 93 | 29 | 6 | 0 / 0 |
| 4 | external global | 20 | 3 | 2 | 0 / 0 |
| – | *for comparison:* function symbol | 7,125 names | – | – | **216** (87 with every callee Safe, directly or in turn) |

**Recommendation.** Take the **record field** first among the pointer kinds. It leads in places, in
releases and in rows. But expect little from it: in the audited libraries, cards 4 to 6 can move about
ten rows. Resolving function symbols (FRAGMENT-PARTIAL-LINK) can reach 216, so do that card first.

Advice for the first field slice:
- Start with a field that one unit both stores and releases and other units only read: 674 places, and
  three of the ten confirmed rows (`rkb_logname`, `rkmb->rktp`, `rkq_fwdq`). A field with one storing
  unit and one *different* releasing unit has 168 places and no confirmed row.
- Refuse general-purpose records: `mk_ptr_t.data`, `rd_chariov_s.ptr` and `mk_list.next` name one field
  of many unrelated objects. Three confirmed rows wait on the first two.

## Audit rows used, and their limit

`private/two-cards-audit/after/current/resource-diagnostics.json` (sha256 `56091e335fb1…`), an opt-in
`current` audit of the same Fluent Bit revision. No audit was run for this card.
- It is older than the base (finished 2026-12-25), so a row may have changed since.
- It covers 187 units: librdkafka, cmetrics, ctraces, chunkio, Monkey and one Fluent Bit file, with
  4,967 functions of which 3,705 are Unknown. **Fluent Bit's own `src/` and `plugins/` are not in it**,
  although 1,021 of the 2,360 field places are declared there. The row counts say nothing about them.

## Method

[census.py](census.py) needs Python and Clang 21 only.
1. **Units.** The link of `fluent-bit-bin` is closed over CMake's `link.txt` files. Left out: 6 objects
   that are not C (assembly, C++) and `libbacktrace.a`. Tests and examples are not linked in.
2. **Undefined symbols.** Each unit is compiled with its own build command and read with `llvm-nm`.
3. **Places.** Clang's JSON AST of each unit gives every store, read, call argument and address-taking
   of a pointer-valued field or external global. All 1,210 units were read without an error.
4. **Releases.** A function releases a parameter if its body passes it to a known deallocator, or to a
   function that does, to a fixed point. The value must have exactly one source in the function;
   other cases are counted as "possibly released", not as releases.

| Kind | Place | Crosses when |
|---|---|---|
| record field | record name, field and declaring line | one unit stores a non-null value and another uses it |
| external global | symbol name | the same |
| out parameter | function and parameter; the body stores a pointer through it, or passes it to a function that does | a caller is in another unit |
| callback user data | a `void *` argument passed beside a function | the receiving function is defined in another unit or library (9 of the 93 go to a library outside the C units) |

A header's inline body counts as one storing or using unit, not once per including unit.

**Blocked alone.** Each diagnostic of an Unknown row is tied, by file, function and statement lines, to
the places that statement uses. An "unresolved resource identity" is tied only if it names the place or
a local loaded from it. A row is blocked alone by a kind when *every* diagnostic it has is a custody
reason tied to a crossing place of that kind and of no other kind.

| Kind | Custody reasons only | Also allowing the analyser's own refusals | Weakest reading |
|---|---|---|---|
| record field | 17 | 142 | 178 |
| out parameter | 2 | 2 | 14 |
| callback user data | 0 | 3 | 5 |
| external global | 0 | 0 | 1 |

The second column adds refusals such as "indirect memory access is outside the resource projection".
Those say that the analyser does not read the statement, so linking alone would not clear them. The
weakest reading also allows a place of another kind on the same statement.

## Undefined symbols

| Defined by | Names | References (unit and symbol) |
|---|---|---|
| a function in another unit | 7,125 | 22,993 |
| data in another unit | 301 | 697 |
| no C unit (system libraries, C++, assembly) | 729 | 9,120 |

Of the 301 data names, 246 are records, 35 scalars and 20 pointers or arrays of pointers. Of the 20,
13 are only ever set by an initialiser (name tables, constants). Twenty function names are defined in
two linked units: 19 `XXH*` functions (cfl and librdkafka) and `re_match` (Monkey and Onigmo). A symbol
table must refuse to resolve those by name.

**Function symbols.** 216 Unknown rows have no diagnostic other than calls to uncontracted functions
that another linked unit defines. In 80 every such callee is already Safe; counting rows that become
resolvable in turn gives 87. This is an upper bound: a Safe callee row is not a summary of its effects.

## Units per kind

| | record field | out parameter | callback | global |
|---|---|---|---|---|
| storing units | 696 | 195 | 150 | 14 |
| reading units | 883 | 453 | 142 | 36 |
| releasing units | 479 | 259 | 37 | 4 |
| places with one storing unit | 1,673 | 374 | 53 | 18 |
| one storing and one releasing unit | 842 | 119 | 11 | 1 |
| of those, two different units | 168 | 117 | 2 | 0 |

The units of every place are in [places.jsonl.gz](places.jsonl.gz), one JSON object per line; all
figures and row names are in [census.json](census.json). Of the field places, 190 also have their
address taken, 70 are union members and 52 are list links. A further 309 crossing places hold function
pointers and are not in the table.

## Rows confirmed by hand

All 19 rows were read against the source.
- **Waiting on a field (10).** `decode_metric_unit`, `get_or_create_metric_metadata_context`,
  `rd_base64_decode`, `rd_base64_encode`, `rd_kafka_broker_set_logname`, `rd_kafka_msgbatch_destroy`,
  `rd_kafka_q_fwd_set0`, `mk_ptr_free`, `cb_stream_iov_extended_free`, `cb_stream_page_finished`.
- **List walks (3).** `cio_chunk_close_stream`, `cio_stream_destroy_all`, `mk_fifo_queue_destroy_all`
  release each element of a list. The place is `mk_list.next`, which a field identity cannot decide.
- **Wrongly tied (4).** `fetch_metadata_string_key`, `rd_kafka_queue_get_consumer`,
  `rd_kafka_queue_get_main`, `rd_kafka_queue_get_sasl`: the reason concerns another value on the line.
- **Waiting on an out parameter (2).** `cio_memfs_content_copy`, `mk_vhost_get`.

## Error rate

**Counted places.** A seeded sample of 50 ([sample.txt](sample.txt), seed 20261226: 20 fields, 10 of
each other kind) was checked against the source.

| Kind | Checked | Wrong |
|---|---|---|
| record field | 20 | 0 |
| external global | 10 | 0 |
| out parameter | 10 | 1: place 36 crosses, but its listed release happens only for another deleter argument |
| callback user data | 10 | 1: place 45, `sqlite3ValueSetStr`, passes a deleter used as a marker |

That is 1 of 50 places that should not be counted and 1 of 50 with a wrong releasing unit. Earlier
samples, drawn while the script was being corrected, showed two more kinds of error that remain:
`sqlite3ParserFree` (an object passed with its deallocator is not user data), and generated protobuf
defaults counted as stores while the real store, made through an offset, is not seen.

**Missed places.** `census.py recall` takes each line of the units' text of the form `…free…(a->b);` or
`…destroy…(a->b);`. 2,631 are recorded and 199 are not compiled in this configuration. The other 17
were read by hand: 15 pass an array or a record, and two name their field through a macro and are
recorded under its real name. None is a missed pointer. This checks one simple form only.

## What the count cannot see

- **Objects.** A place is a field of a type. That one unit stores it and another releases it does not
  show that they handle the same object.
- **Macros.** Expansions are read, but only for this build's configuration, and lines are those of the
  expansion.
- **Casts and offsets.** Access to a record through another type, a byte offset or `memcpy` is missed,
  protobuf-c's unpacking included. The 1,013 whole-record copies are counted but not followed.
- **Unions.** Each member is its own place, so a store through one and a read through another are not
  joined.
- **Function pointers.** The 1,891 calls through a pointer have no callee here, so what they store or
  release is missed. `sqlite3_free` and `ares_free` are listed as deallocators for this reason; other
  allocators behind function pointers (LuaJIT, yyjson) are not.
- **Plugins loaded at run time.** Only the linked executable is read. A loaded plugin can use any field
  declared in a public header.
- **Control flow and threads.** A release is one that may happen, and a store and a use are not ordered.
- **Returned pointers.** A pointer returned to another unit is none of the four kinds. It belongs to the
  function symbol.
- **Record identity.** Records are matched by declaring line, not by compared layout. That check is
  CROSS-MODULE-POINTER-PLACE-IDENTITY.

## Reproduce

```sh
P=<prepared Fluent Bit 1a9b0d532>; O=<private output directory>
python3 census.py extract $P $O --jobs 10      # about two minutes
python3 census.py analyse $P $O --audit <resource-diagnostics.json>
python3 census.py sample  $P $O --seed 20261226 --per-kind 10
python3 census.py recall  $P $O
```

Two `analyse` runs with different hash seeds wrote identical files.

## Follow-ups

Retired: CROSS-MODULE-POINTER-CENSUS. Registered: CROSS-MODULE-POINTER-CENSUS-CORE-ROWS (the same join
on an audit that covers Fluent Bit's own units). Amended with these figures: FRAGMENT-PARTIAL-LINK,
FRAGMENT-SYMBOL-TABLE, CROSS-MODULE-POINTER-LINK.

## Gate

`scripts/gate_scope.py --base 6812d2c8d` at `2555f520a`: exit 0, 3 steps (submodules, fmt, and the Python suite
with 939 tests, none skipped). It selected no crate, provider or Lean work. Record: [gate.json](gate.json).
