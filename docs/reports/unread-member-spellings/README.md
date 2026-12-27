# UNREAD-MEMBER-SPELLINGS

This card covers six soundness follow-ups registered by
[PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE](../parenthesised-base-hides-declared-member-write/README.md).
Base `421063b13`. Gateway rules **5f**, **8**, **10e**, **10q** and **38c** are
amended; `QCore.DeclaredMemberAddress` is new and `QCore.MayAlias` and
`QCore.ParallelRace` gain definitions.

## 1. The six gaps

| Follow-up | Accepted at the base | Now | Commit |
|---|---|---|---|
| `DECLARED-MEMBER-WRITTEN-THROUGH-ITS-ADDRESS` | `int *u = &t->users; *u = 5;` `Safe`, also for a guard or cell | `Unknown` | `b89b0bfe5` |
| `DECLARED-MEMBER-WHOLE-RECORD-STORE` | `*t = *o;`, `h->in = *o;`, `c->ch = *p;` `Safe` | `Unknown` | `6f54921e4` |
| `MAY-ALIAS-ELEMENT-MEMBER-BASE` | `k_free(q); return p[i].n;` `Safe` | `Unknown`, as `p->n` | `1fd6bcabc` |
| `PARALLEL-RACE-UNREAD-MEMBER-BASES` | an unlocked worker's `((struct job *) ctx)->count = 1` leaves the report `Safe` | `Unknown` | `fd60859b0` |
| `PARENTHESISED-BASE-HIDES-CONTRACT-CONTRADICTION` | a body that spells `(p)->f` does not contradict its declaration | the plain spelling's answer | `17e39bd05` |
| `CONDVAR-CENSUS-PARENTHESISED-PLACES` | three grouped places read as `Discharged` or not at all | the plain spelling's answer | `e79266fc7` |

## 2. What decides now

1. **An address of a declared member** is accounted for in two uses only: it is
   dereferenced where it stands, or it is an actual at a declared parameter of a
   direct callee with no body here. The second is the stated premise of both
   rules (that callee keeps the protocol), so a lock, a list link or an atomic
   helper with a contract keeps its answer. Every other use undecides the body.
   Clang's tree is read (`legacy_declared_member_address.rs`); without it, the
   tokens are, and refuse more.
2. **An assignment of a whole record** is refused when the record holds a
   declared counter or protocol, in itself or in a record it embeds, or when its
   type is not read. A new object (`struct s x = *o;`) is no such store.
3. **The may-alias obligation** belongs to every access whose first step from a
   name reads the record that name points to: `p->f`, `p[i].f`, `p[i]`, `*p`.
4. **An unread base in the race extractor** (a cast, a call, an element, a
   conditional, a chain) refuses the report where the access could count: in a
   worker entry when the base may be shared, in a helper when an access there is
   checked at all, and in the spawner while a worker that may share it is live.
   A function gives one diagnostic.
5. **A declared body** no summary is derived from is derived once more from the
   stream without redundant parentheses, in caches of its own. An undeclared
   body gains no summary. The loop-lifetime reader reads `(*c).f` as `c->f`.
6. **The condvar census** scans that stream too. An index map moves the marks of
   conditional groups, so every range stays where it was.

In 5 and 6 a pair after `(NAME)` keeps its parentheses: `(f)(p)->x` may be a call.

## 3. Movements

`tests/unread_member_spellings.rs` is new: 171 locked cases, 88 `Unknown` and
83 `Safe` controls. The five open findings of the never-Safe corpus for these
gaps are enforced cases. Movements other than `Safe` to refusal:

- `t->users--; int *u = &t->users; *u += 1;` goes from provisional `Unsafe` to
  `Unknown`: the count is no longer known at the exit. The same holds for
  `t->users++` followed by a kept address.
- Under gap 5 a caller of a contradicted declaration takes the plain spelling's
  answer, whatever it is.
- Under gap 6 a condvar operation with a grouped actual, `Unresolved` before,
  takes the plain spelling's verdict, `Discharged` included.

Correct C that is refused now: a body that only reads through a kept address
(`const int *u = &t->users; k = *u;`), and `sizeof(&t->users)`.

## 4. Fluent Bit

The full opt-in audit of `e79266fc7` (187 units, exit 0; later commits change
tests and documents only) against the recorded audit of `67ae26363`, whose
analyser sources are the base's:

| | Functions | Safe | Unknown | Pending | Unsafe (provisional) |
|---|---:|---:|---:|---:|---:|
| before | 4,967 | 1,222 | 3,671 | 51 | 23 |
| after | 4,967 | 1,222 | 3,671 | 51 | 23 |

**No verdict moves and no `Safe` row is lost**, so nothing in this audit was
published `Safe` because of these gaps. Two rows gain a diagnostic and stay
`Unknown`. Both were read in the C:

| Function | Store | Reading |
|---|---|---|
| `rd_kafka_ConfigEntry_copy` (`rdkafka_admin.c:2807`) | `dst->a = src->a;` | correct C; the member record is unnamed, and holds no counter |
| `rd_kafka_cgrp_propagate_commit_result` (`rdkafka_cgrp.c:4379`) | `rko_reply->rko_u.offset_commit = rko_orig->rko_u.offset_commit;` | the same |

The reader does not resolve a type Clang spells `struct T::(unnamed at …)` and
refuses it: `DECLARED-MEMBER-STORE-UNNAMED-RECORD`.

### The parallel-race route

`quirin-audit parallel-races`, over the compile database: 36 workers, 7,243
functions, verdict provisional `Unsafe` before and after, 5 to 104 diagnostics.
Over `src/` alone: provisional `Unsafe` both times, 16 to 20. Each of the 99 and
4 new rows is one function that gains one `Unknown`
([list](artifacts/race-moved.txt)). The line each new diagnostic names was read in the C; of
the 99:

| Rows | Access |
|---:|---|
| 33 | a plugin's log macro, `ctx->ins->log_level` |
| 27 | a helper of a bundled library (zstd, LuaJIT's `minilua.c`, c-ares, WAMR, SQLite, Onigmo, miniz, msgpack, yyjson), reached through a shared type |
| 17 | a msgpack value, `map.via.map.ptr[i]` |
| 22 | another chain through a context, among them `input_thread`, `output_thread`, `log_worker_collector`, `flb_upstream_conn_get`, `do_reload` and `time_ticker` |

None is claimed to be a race, and none is shown race-free. `time_ticker`
(`filter_throttle`) holds its mutex at the access. The other accesses each row
counts in the same function were not read one by one. A first version gave one
diagnostic per access, 3,353 in all; grouping them by function and the owner-type filter that plain
helper accesses already had brought it to 104. The cost is
`PARALLEL-RACE-UNREAD-BASE-PRECISION`.

### Spellings the sources hold

The one declared counter of the production units is `users` of `struct flb_task`;
a source search of `src`, `include` and `plugins` finds no address taken of it and no store of a whole `flb_task`. No pthread actual and no
member callee is grouped. `(*p).f` stands in one unit,
`lib/monkey/plugins/dirlisting/dirlisting.c`.

## 5. Controls

[`scripts/mutations.py`](scripts/mutations.py) removes each new check in turn
([results](artifacts/mutations.txt)): all 35 are caught and a green run of every
gap follows. Six survived a first run and got a control each.

## 6. Lean

`QCore.DeclaredMemberAddress` (`a_kept_address_escapes`,
`an_escaping_address_is_never_held`, `an_unread_type_is_refused`,
`an_admitted_store_writes_no_declared_member`), `QCore.MayAlias.carries`
(`every_dereference_is_refused_as_the_arrow`,
`the_arrow_reading_missed_an_element`) and `QCore.ParallelRace.unreadRefuses`
(`an_unread_worker_access_is_never_safe`, `an_unread_master_access_is_never_safe`,
`an_unread_access_keeps_unsafe`), each tied to the Rust by shared vectors. Three
audits are new, with no `sorry` and no project axiom. Gaps 5 and 6 reuse
`QCore.GroupedPlace.drops`. These are models of the decisions: that a node or a
token is classified rightly, the second reading of gap 5 and the index map of
gap 6 are Rust only (trust boundary 28).

## 7. What stays open

Each is a named follow-up in [the amendments](integration-amendments.json):
`MAY-ALIAS-SCALAR-POINTEE`, `MAY-ALIAS-ELEMENT-INEQUALITY`,
`DECLARED-MEMBER-FILLED-BY-CALLEE`, `DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE`,
`PARALLEL-RACE-UNREAD-PLAIN-USES` and `DECLARED-BODY-UNREAD-BASE-KEEPS-CONTRACT`
are soundness gaps measured `Safe` today; so is `MAY-ALIAS-TYPEDEF-RECORD`, measured at
the landing: a record spelled through a typedef has no may-alias class at all, before and after
this card. `PARALLEL-RACE-UNREAD-BASE-PRECISION`
and `DECLARED-MEMBER-STORE-UNNAMED-RECORD` are precision. `GROUPED-READ-INFERS-NONNULL-FORMAL` was not part of this card.

## 8. Proposed row sentences

- **R08** and **W01**, appended to `remaining_boundary`: "Taking the address of a
  declared user counter or protocol cell for anything but a declared position,
  and storing a whole record over one, are undecided (UNREAD-MEMBER-SPELLINGS); a
  callee that fills the record and a write through another type are not read."

`full_conformance` stays false.

## 9. Gate

`scripts/gate_scope.py --base 421063b13` ran once, on `5183dfc05`; the commit
after it adds this section only.

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (`-D warnings`) | 0 | |
| lean | 0 | 768 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 886 units; 13,031 passed, 0 failed, 28 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

Also run: Clippy 1.100.0 on `qcore-core`, `qcore-c-gateway` and
`quirin-source-analysis`, all targets, host and `x86_64-pc-windows-msvc`, both
exit 0; the LLP64 fixture scan, 0 counted. No Windows or macOS test was run, and
the provider gate was not in the card's scope.
