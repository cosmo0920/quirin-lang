# PARALLEL-RACE-UNREAD-PLAIN-USES

This card covers the soundness follow-up registered by
[UNREAD-MEMBER-SPELLINGS](../unread-member-spellings/README.md). Base
`6db2669db`. It changes `c.parallel.race.v1` only: the extractor
(`crates/qcore-c-gateway/src/parallel_race.rs`), the report
(`crates/qcore-core/src/parallel_race.rs`) and `QCore.ParallelRace`.

## 1. The gap

A worker that holds no lock was `Safe` with each of these; `count` and `buf` are
declared `guarded_by` a lock.

| Use | At the base | Without the lock | Under the lock |
|---|---|---|---|
| `if (y && ctx->count)`, `y & ctx->count` | nothing recorded | `Unsafe` | `Safe` |
| `ctx->buf[0] = 1` | nothing or a read | `Unsafe` | `Safe` |
| `*(&ctx->count) = 1` | nothing recorded | `Unsafe` | `Safe` |
| `int *u = &ctx->count; *u = 1` | nothing recorded | `Unknown` | `Unknown` |
| `work(&ctx->count)` | nothing recorded | `Unknown` | `Safe` |
| `flb_pipe_w(ch, &x, ctx->count)` | nothing recorded | `Unsafe` | `Safe` |

A kept address is refused under the lock too: nothing says when it is used.
The `Unsafe` of this route is provisional.

## 2. What decides now

Each selection of a member of a named root has one use:

1. **Read** or **write**, which includes a member after `&&` or a binary `&`, and
   `*&p->f`.
2. **Write through**: `p->buf[i] = v`, `*p->buf = v`. The member is read; it is
   written only if it is an array. The type is not read, so without a lock it is
   `Unknown` for an `immutable` member or one no discipline names, and `Unsafe`
   for a `guarded_by` one, which is touched either way. `*p->buf = v` was a
   write of the member itself at the base; an `immutable` pointer written
   through goes from provisional `Unsafe` to `Unknown`.
3. **Passed address**: `f(&p->count)`. `Unknown` without a lock. That the callee
   keeps no address after its return is a premise.
4. **Unread**: a kept address, and `(name) & p->f`, which may be a cast.

An address that is only compared, or stands in `sizeof`, is no access. The
address of a chain (`&p->a->f`) is refused as the chain itself is. Modelled
calls (channels, locks, spawns, releases) had their arguments skipped; the ones
without a role are now read. A function still gives one `Unknown`.

## 3. Pins and evidence that move

- **No lock, corpus row or acceptance verdict moves.** The route has no verdict lock.
- One expectation in `parallel_race.rs`:
  `a_member_through_an_unread_base_refuses_the_report` had `work(&ctx[0].count)`
  as `Safe`; it is `Unknown`, because the callee may write there.
- `parallel_unread_access.vectors.json` gains five tables; its 16 rows are unchanged.
- [race-moved.txt](../unread-member-spellings/artifacts/race-moved.txt) and the
  counts 104 and 20 of that report are of its own checkpoint and are not edited.
  The same runs now give 114 and 21.

## 4. Fluent Bit

`quirin-audit parallel-races` on `1a9b0d532`, the units of the earlier report:

| Route | Workers, functions | Verdict | Diagnostics before | after |
|---|---|---|---:|---:|
| compile database | 36, 7,243 | provisional `Unsafe` both times | 104 | 114 |
| `src/` | 8, 1,044 | provisional `Unsafe` both times | 20 | 21 |

**No report leaves `Safe`**: neither was `Safe`. No diagnostic is lost and no
`Unsafe` is new. The new rows are functions that gain their one `Unknown`
([list](artifacts/race-moved.txt)):

| Function | Use |
|---|---|
| `flb_upstream_is_async`, `flb_upstream_queue_get`, `create_conn`, `add_host_and_content_length` | `flb_stream_*(&u->base)`; the flag readers only read |
| `test_downstream_worker_stop_waits_for_foreach` | `pthread_cond_destroy(&stop_context.condition)` after the joins |
| `flb_ra__flush_buffer` | flex's `b->yy_ch_buf[0] = 0` |
| `ares_sockaddr_addr_eq`, `luaD_precall`, `lua_getinfo`, `deleteTable` | the address of a chain |
| `downstream_worker_thread` (`src/` only) | `MK_EVENT_NEW(&worker->control_event)` |

The line each row names was read in the C. None is claimed to be a race, and
none is shown race-free. Twenty functions on the first route and three on the
second keep their row with another count. Two counts fall by one
(`log_worker_collector`, `mk_lib_worker`): `mk_event_foreach` selects two
members named `data` on one line, which one reason now covers.

## 5. Controls

`every_use_of_a_shared_member_is_recorded` has 40 bodies, each with and without
the lock; `an_indirect_write_of_an_immutable_or_undeclared_member_is_unknown`
has 22 bodies and 8 pairs of a worker and a spawner.
[`scripts/mutations.py`](scripts/mutations.py) removes each new check in turn
([results](artifacts/mutations.txt)): all 26 are caught and a
green run follows. Three survived a first run and got a control each.

## 6. Lean

`QCore.ParallelRace.MemberUse` gives each use its writes under what the reader
does not know (the member's type, the callee). `a_safe_conflict_never_races` and
`an_unsafe_conflict_always_races` quantify over that;
`a_safe_immutable_use_never_writes`, `an_unsafe_immutable_use_always_writes`,
`a_guarded_use_without_the_lock_is_never_safe`,
`an_unsafe_guarded_use_always_touches`, `a_confined_use_is_never_safe` and
`a_safe_uncovered_use_is_direct` cover the single uses. Five vector tables (56
rows) bind the Rust functions. The existing audit is extended; it has no `sorry`
and no project axiom, and was run on Lean 4.35.0 and 4.37.1. That a token
sequence is given the right use is Rust only (trust boundary 28).

## 7. What stays open

In [the amendments](integration-amendments.json), all measured:

- `PARALLEL-RACE-ARRAY-MEMBER-DECAY` (soundness): `memcpy(ctx->buf, x, 4)` and
  `int *q = ctx->buf` are reads of `buf`.
- `PARALLEL-RACE-WHOLE-OBJECT-WRITES` (soundness): `*ctx = other`,
  `memset(ctx, ..)` and a callee with no body that takes `ctx` record nothing.
- `PARALLEL-RACE-ADDRESS-TAKING-CALLEES` (precision): `pthread_cond_signal`,
  atomics and callees that only read.

`PARALLEL-RACE-UNREAD-BASE-PRECISION` was not in scope. No conformance row's
claim depends on this follow-up, so no row text is proposed; `full_conformance`
stays false.

## 8. The exemption of `304450012`

That commit, on `main` after this base, exempts a read through an unread base
when no unit writes a member of that name. The premise "no writer" counts only
recorded plain writes. Measured with binaries of both commits: a worker that reads
`ctx->a->f` beside a spawner that does one of the following is `Unknown` at this
card's base and `Safe` with the exemption.

| What the spawner does (`b` is `ctx->a`) | `304450012` |
|---|---|
| `ctx->a->f = 1` | `Unknown` |
| `b->f[0] = 1`, `ctx->a->f[0] = 1` | `Safe` |
| `*(&b->f) = 1` | `Safe` |
| `int *u = &b->f; *u = 1`, `int *u = &ctx->a->f; *u = 1` | `Safe` |
| `set(&b->f)`, `set(&ctx->a->f)` | `Safe` |
| `*b = other`, `memset(b, 0, sizeof(*b))` | `Safe` |

So is a worker that writes `ctx->a->f[0] = 1` or `ctx->a->f <<= 1` beside a
spawner that reads the member. All are `Unknown` on this card, as is the case the
exemption is meant for, a member nobody writes.

On Fluent Bit it removes no diagnostic: 104 and 20 before and after; seven
functions of the first route keep their row with a lower count.

- The recorded uses of this card repair part of the premise: a writer is any
  access with `may_write()`, any unread access whose cause is not `Base`, and any
  unread base whose own use, taken from `member_use` and not from
  `is_write_context`, may write.
- The rest is not repaired by it: whole-object writes and array members used as
  values are the two soundness follow-ups above, and they name no member.

So the exemption is not sound together with this card either, until both are
discharged. Taking this card's side of the three files and leaving the exemption
out loses nothing measured.

**Decision (2026-12-28).** The user chose to remove the exemption: the landing
reverts `304450012` before it merges this card. The table's programs are the test
`a_read_through_an_unread_base_is_refused_whoever_writes_the_member`.

**Merge with `4c7857b93` (2026-12-28).** Main's rules for detached threads,
global mutexes and file-scope globals are kept as they landed. An unread access
carries both its `cause` and a `kind`; `kind` is `Write` only where the member's
own storage is written whatever its type is. A detached thread's write through a
member or through a passed address is therefore `Unknown`, not `Unsafe`
(`a_detached_write_is_unsafe_only_where_the_member_itself_is_written`).

## 9. Gate

`scripts/gate_scope.py --base 6db2669db` ran once, on `d4388020f`; the commit after it
adds this section only.

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (`-D warnings`) | 0 | |
| lean | 0 | 2 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 888 units; 13,055 passed, 0 failed, 28 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

Also run: Clippy 1.100.0 on `qcore-core` and `qcore-c-gateway`, all targets,
host and `x86_64-pc-windows-msvc`, both exit 0; the LLP64 fixture scan, 0
counted. Not run: a full Fluent Bit audit, any Windows or macOS test, the
provider gate, and a merge with `304450012`.
