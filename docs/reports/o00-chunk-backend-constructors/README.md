# O00-CHUNK-BACKEND-CONSTRUCTORS

First slice of the follow-up registered by
[CONF-20](../conf-20-conf-o00-recensus/README.md) (row W07, O00 rows R15-R18,
blocker B04). Base `6db2669db`. `cio_file_open` now has a production contract,
and the contract does not hide that a failed call can leave `ch->backend`
pointing to freed memory. No verdict moves, and no analysis code changed.

## 1. What the C does

`cio_file_open` (`lib/chunkio/src/cio_file.c:921-1067`, Fluent Bit `1a9b0d532`)
stores the new object with `ch->backend = cf` before it knows its result.

| Exit | `ch->backend` afterwards |
|---|---|
| success, and the resource-limit arm (no descriptor, no map) | the returned object |
| name check, path composition or `calloc` fails | unchanged |
| open, size update, ACL or `mmap_file` fails | **dangling**: `path` and `cf` were freed |

A caller that gets NULL cannot tell the last two rows apart. The only caller,
`cio_chunk_open`, unlinks and frees `ch` after NULL without reading
`ch->backend`, so nothing here alleges a defect in Fluent Bit.

`cio_memfs_open` stores nothing into `ch`. The follow-up's claim that no module
declares it is out of date: card Z7 declared it on 2026-12-26. Its review is now
also recorded at `1a9b0d532`, where the body is the same as at `da48bebbd`.

The O04 fixture pins `90a010910`. `cio_chunk_open` is byte-identical at
`90a010910`, `da48bebbd` and `1a9b0d532`. The two constructors' bodies are
identical at the last two and differ at `90a010910`, so the pins do not cover that
revision; the fixture uses only their prototypes.

## 2. The contract

`providers/qcore-provider-chunkio/contracts/chunkio/cio_file.qv` declares
`cio_file_open`. Resource v1 has no clause for "this member holds the result, and
is invalid after NULL". Three clauses are therefore wrapped in
`resource_review_pending(…, rewrite_before_acceptance)`, each with its reason:

- `ch`: the member is left dangling, and must not be read after NULL;
- the result: it is not sole custody, because `ch->backend` holds it too;
- `ctx`: the call can run `cio_options.log_cb`. The loader does not accept that
  clause beside a review marker, so the marker names it.

Every call is held (`awaiting-human-review`), whatever the caller does. `*err` is
not claimed as written: three failure arms return without writing it.

## 3. The control

`the_held_constructor_does_not_hide_the_dangling_backend`
(`crates/qcore-c-gateway/tests/o00_premise_recensus.rs`) analyses two callers
that are wrong in C:

| Caller | Clauses unheld | Production text |
|---|---|---|
| reads `ch->backend` after NULL, then the object | `Safe` | not `Safe`, held |
| frees the result, then closes the chunk | `Safe` | not `Safe`, held |

The first column shows what an ordinary custody contract would have hidden. If a
later change makes that column refuse, the test fails and the hold can be read
again.

## 4. The census

A third premise set, `production-backends`, adds both constructors to
`production-lists`.

| Row | Before | Now | Why |
|---|---|---|---|
| R15 | not modeled | not modeled | lines 185 and 188 still refuse on `ch` |
| R16 (B04) | not modeled | **modeled** | stated in the review markers; applied nowhere, not checked against the body |
| R17 | not modeled | not modeled | no clause states the hand-off of `path` into `cf->path` |
| R18 | not modeled | **assumed** | `cio_memfs_open` is a trusted declaration and line 174 is admitted |

Tally: 16 assumed, 8 checked, 4 modeled, 10 not modeled (was 15, 8, 3, 12). B04
stays **open**.

In `cio_chunk_open`, with the new set against `production-lists`: line 170 reads
`awaiting-human-review` in place of `uncontracted`, line 174 is admitted, and the
other nine diagnostics are the same. Both functions stay `Unknown`.

The missing declarations were not what blocks R15. A temporary probe put every
clause in force as written: `backend` is still unresolved at line 176, because two
constructors assign it (with one constructor it resolves); lines 178 and 182
refuse as indirect accesses after `ch` is linked; and `ch` is unresolved after that.

## 5. Moves

Fluent Bit `1a9b0d532`, `quirin-audit current` on `cio_chunk.c`, `cio_file.c` and
`cio_memfs.c` with the profile's own modules, the base's contracts against this
card's, same binary: 78 functions, 27 `Safe` and 51 `Unknown` on both sides. One
diagnostic changes, in `cio_chunk_open`: the call to `cio_file_open` is held for
review instead of uncontracted. These three files hold every call of both
constructors in the checkout; the other units were not run.


- `o00_premise_recensus.verdicts.lock`: two cases added, both `Unknown`; the four
  earlier cases are unchanged.
- `contracts.lock`: `cio_file_open` pinned; `cio_memfs_open` gains the review at
  `1a9b0d532`. `contract-inventory.lock` and `contracts.json`: `cio_file.qv` has 14
  declarations and 71 clauses (was 13 and 63).

## 6. What stays open

The follow-up is amended to three parts: a clause, gateway rule and Lean statement
for a member that is invalid after NULL (B04, R16); the three refusals of section 4
(R15); and the `path` hand-off (R17). No Lean file changed, because no analysis
rule did.

An observation in the C, not a claim about upstream: the ACL failure arm passes a
composed message to `cio_log_error(ctx, error_message)` as the format string.

## 7. Proposed row sentence

- **W07**, appended to `remaining_boundary`: "O00-CHUNK-BACKEND-CONSTRUCTORS
  re-measured R15-R18 with both backend constructors declared: 16 assumed, 8
  checked, 4 modeled, 10 not modeled. `cio_file_open` is held for review, because
  it can leave `ch->backend` dangling, and B04 stays open."

`full_conformance` stays false.

## 8. Gate

`scripts/gate_scope.py --base 6db2669db`, on `9e7e547c6`; the commit after it adds
this section only. 18 steps passed, no Lean step was planned.

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (`-D warnings`) | 0 | |
| python | 0 | 939 tests |
| rust-suite | 0 | 339 units; 6,394 passed, 0 failed, 14 ignored |
| provider package build, verify, fmt, clippy | 0 | 5 packages verified |
| provider-test | 0 | 283 passed, 0 failed, 1 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

Also run: Clippy 1.100.0 on `qcore-c-gateway`, all targets, host and
`x86_64-pc-windows-msvc`, both exit 0; `providers/contracts.py sync`, exit 0 and no
further change; the LLP64 fixture scan, 0 counted. No Windows or macOS test and no
full Fluent Bit audit was run.
