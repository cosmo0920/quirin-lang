# O00-CHUNK-BACKEND-CONSTRUCTORS, second slice: a published result

Item (1) of the follow-up (row W07, O00 blocker B04, row R16), on base
`7745d77e0`. The [first slice](../o00-chunk-backend-constructors/README.md)
declared `cio_file_open` and held it for review, because resource v1 could not say
that `ch->backend` also holds the result and is left dangling by a failure. It can
now, and the gateway checks the caller.

**The review markers were removed by this card.** Contract specification C06.1
leaves that decision to a human: landing this card is that decision.

## 1. The clause

`ensures normal resource_result_published(ch, cio_chunk.backend, cio_file_close,
cio_memfs_close);` (contract specification C04.34). After a non-null result
`ch->backend` is the result. After a null one it is indeterminate: its old value, or
a pointer to an object `cio_file_open` has already freed. The trailing names are the
functions that free that object while they only borrow `ch`.

The declaration is withheld from the function map, so code that does not know the
clause sees an uncontracted callee.

## 2. The rule

Gateway rule [126](../../agents/rules/126.md) reads the caller's typed body and
admits the call only where, on every path:

1. the result is tested before anything else happens;
2. on the null edge the object is released, and the member is not read before that;
3. on the live edge the caller stores the result into the member, and afterwards uses
   neither the result's name, the member nor a closer.

Everything else is `Unknown` (`published-result-undecided`). The rule accuses
nothing. It also refuses sound code, for example a call to any function between the
null test and the release, or a test after the store.

`QCore.PublishedResult.an_admitted_path_never_faults` proves, for each of the three
ways the call can go, that an admitted path never reads an invalid member, never
releases the object twice and never leaves with either lost. The step table (102
rows) and 18 whole paths are shared with the Rust.

Premises, not proved: the declaration says what the callee does; a declared function
that borrows the object and is not a named closer does not release the member's
object; no other thread reaches the object during the body.

## 3. Controls

`crates/qcore-c-gateway/tests/published_result.rs` holds 41 callers. Four
constructor shapes are `Safe`. Fourteen refused callers are `Safe` when the clause is
taken out of the same declaration, among them the ones that read the member after
null, close it after null, and release the result while the member keeps it.

`o00_premise_recensus.rs` repeats this with the production text: the caller that
reads the freed object and the one that releases it twice are `Safe` without the
clause and refused with it. `cio_chunk_open`'s own bytes are admitted.

Each check was removed in turn; all 30 mutations are caught
([list](mutations.txt)). Two more checks survived their removal and were deleted as
redundant: a separate `volatile` test (the exact pointer-type tests refuse it) and a
loader test for a literal premise (refused already).

## 4. The contract and the census

`cio_file_open` states plain borrowed parameters, `resource_return_owned(nullable)`,
the published result, and `resource_callback_member_invoked` for
`cio_options.log_cb`, which could not stand beside a marker. It still does not claim
that `*err` is written.

| Row | Class | What changed |
|---|---|---|
| R15 | not modeled | nothing; the published result is not what blocks it |
| R16 | modeled | stated by a clause, and the caller is checked. Not `assumed`: the call is still refused at this site, now on `cio_options.log_cb` (section 5) |
| R17 | not modeled | nothing but the text of the refusal at line 170 |

B04 is **closed**. The tally is unchanged: 16 assumed, 8 checked, 4 modeled, 10 not
modeled.

## 5. Moves

Fluent Bit `1a9b0d532`, `quirin-audit current` (one release binary, this card's) on
`cio_chunk.c`, `cio_file.c`, `cio_memfs.c`, `cio_scan.c` and `cio_stream.c`, the base's
contracts against this card's, with the chunkio, libevent, librdkafka, cfl, libc,
mpack, msgpack and Fluent Bit provider modules. The compile database was cut to 22 of
its 1,421 units: ChunkIO's own and every unit that names `cio_options`, so that the
stores into `log_cb` are seen. These files hold every production call of
`cio_file_open`.

89 functions on both sides, 30 `Safe` and 59 `Unknown`. **No verdict moves.** One
diagnostic changes, at `cio_chunk.c:82`: from `awaiting-human-review` to
`callback-uncontracted`, because the `log_cb` functions of `flb_storage.c`,
`flb_fstore.c` and the tests have no contract. With ChunkIO's 13 library units alone,
where no unit stores a named function, line 82 has no diagnostic: rule 126 admits the
production body of `cio_chunk_open`. No full audit was run.


- `o00_premise_recensus.verdicts.lock`: one diagnostic in
  `production-backends/cio_chunk_open`, line 170, from `awaiting-human-review` to
  `callback-member-open`. Both functions stay `Unknown`.
- `contract-inventory.lock`, `contracts.json`: `cio_file.qv` has 73 clauses (was 71),
  and `cio_file_open` moves from `pending_review` to `retaining`.
- `contracts.lock`: `cio_file_open` pinned again at `1a9b0d532`; its site digests are
  unchanged.

## 6. What stays open

- (2) R15 and (3) R17, as the follow-up states them.
- (4), new: `ch->backend = backend` is refused as an indirect access, because the
  member is a `void *`. It is refused with or without the clause; the same store into
  a typed member is admitted.
- (5), new: contracts for the functions stored in `cio_options.log_cb`, without which
  the call at `cio_chunk.c:82` stays refused.
- `O00-BACKEND-CLOSER-CUSTODY`, new: the contracts of `cio_file_close` and
  `cio_memfs_close` state `resource_borrowed(ch)` and do not say that they free the
  object `ch->backend` designates. Rule 126 covers this only after a `cio_file_open`
  call.

## 7. Proposed row sentence

- **W07**, appended to `remaining_boundary`: "O00-CHUNK-BACKEND-CONSTRUCTORS states
  `cio_file_open`'s published result (contract specification C04.34, gateway rule 126)
  and checks `cio_chunk_open` against it, which closes B04. R16 stays modeled, because
  the call is still refused on the functions stored in `cio_options.log_cb`; R15 and R17 stay
  not modeled."

`full_conformance` stays false.

## 8. Gate

The scoped card gate ran once to its end, `scripts/gate_scope.py --base 7745d77e0`, on
81b5fb8ac. **Its own exit was 1.** Two steps failed; both were repaired or rerun as the table
says, and the gate as a whole was not run again.

| Step | Gate run on 81b5fb8ac | After |
|---|---|---|
| submodules, fmt, clippy, provider fmt, provider clippy | exit 0 | clippy of the gateway again on 685d24bb8, host and `x86_64-pc-windows-msvc`: exit 0 |
| provider package build and verify | exit 0, 5 packages | built again on 685d24bb8: exit 0 |
| Lean audits | exit 0, 777 audits | |
| Python suite | exit 0, 939 tests | |
| Rust suite | exit 101: 13,185 passed, 1 failed, 28 ignored | see below |
| provider tests | exit 101: 6 passed, 1 failed | the whole step again on 685d24bb8 with its rebuilt packages: exit 0, 284 passed, 0 failed, 1 ignored |
| reevaluation probes | exit 0, both | |

- The Rust failure was this card's: `without_the_clause_the_same_callers_are_safe` listed 13
  callers and the engine gives 14, `returns-the-call` being the missing one. 685d24bb8 corrects
  the list, and the suite `published_result` then passed, 4 of 4. That commit changes one test
  list and one word of this report; the other Rust suites were not run again after it.
- The provider failure came from that same commit, made while the gate still ran: the packages
  the gate had built no longer matched the source tree, and the check refused them.

An earlier gate attempt was killed at its 16 GB memory cap (exit 137), while the existing module
`proof/QCore/ExecutionCoverage.lean`, about 12.8 GB in one Lean process, built beside the Rust
steps. The LLP64 scan found nothing. Lean 4.35.0 and 4.37.1 both build the new modules.

Not run: a full Fluent Bit audit, the full landing gate, and any test on Windows or macOS.
