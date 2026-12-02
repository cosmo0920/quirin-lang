# W45-FB-BACKLOG-CIO-RESIDENCY-STATE

Card for matrix follow-up W45-FB-BACKLOG-CIO-RESIDENCY-STATE (registered by
W45-FB-BACKLOG-CIO-RETURN-CODES, r104). USER DECISION 2026-11-30: launch this
card. Base `49f268f62` (r104) with W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH
(`9e180db10`, r105) merged in (`a272c6c18`; the only conflict was the
generated report index, regenerated). Fluent Bit 046accf6
(`private/fb-046accf6`); `lib/chunkio` is byte-identical at 66910c10.

**Status: stopped at the brief's stop condition (deliverable 7).** The probe
is complete. No vocabulary, declaration, gateway rule or Lean module was
added, because no sound residency post-state can be stated per return code
beyond one fact, and nothing in the gateway would read it. The options are
in section 4, with a recommendation; the decision is the user's.

## 1. Probe: the bodies, by return code

Read at 046accf6: `cio_chunk_up_force` (`cio_chunk.c:590-605`),
`cio_chunk_down` (`:556-571`), `chunk_state_sync` (`:538-554`),
`cio_error_{get,set,reset}` (`cio_error.c:40-59`), `_cio_file_up`
(`cio_file.c:816-883`), `mmap_file` (`:345-493`), `munmap_file`
(`:300-339`), `cio_file_down` (`:920-958`), `cio_file_update_size`,
`cio_file_format_check` (`:192-290`), `cio_file_resize` (`:1252-`), and the
POSIX natives (`cio_file_unix.c`: `native_unmap` :47-72, `native_map`
:74-111, `native_open` :396-417, `native_close` :419-440) with the
predicates `cio_file_native_is_open(cf)` = `cf->fd != -1` and
`cio_file_native_is_mapped(cf)` = `cf->map != NULL`
(`cio_file_native.h:33-34`; Windows tests other members, `:28-29`).
`cio_chunk_is_up` is `TRUE` for a memory chunk and `is_open && is_mapped`
for a file chunk.

`cio_chunk_up_force(ch)`: `cio_error_reset(ch)`; for a memory store
`return CIO_OK`; for a file store `ret = _cio_file_up(ch, CIO_FALSE)`, then
`chunk_state_sync(ch)` relinks the chunk by `cio_chunk_is_up`.

| Code | Arms that return it | Residency after (POSIX) | `cio_chunk_is_up` after | `error_n` after |
|---|---|---|---|---|
| `CIO_OK` (0) | memory store; `mmap_file` success | file: descriptor open, valid map, up-counter +1 | `TRUE` | 0 |
| `CIO_ERROR` (-1) | already mapped (:822), descriptor exists (:828): **unchanged**; open fails: unchanged (`fd` stays -1); `cio_file_update_size` fails, `mmap_file`'s size, resize or map failure: **descriptor left open**, no close | unchanged, or open and unmapped (`map == NULL`), or open with `map == MAP_FAILED` (`native_map` stores `mmap`'s result before testing it, :100-105) | any: an up entry stays `TRUE`; a down entry reads `FALSE`, except the map-failure arm, which reads `TRUE` (`MAP_FAILED != NULL`) | 0 (no `CIO_ERROR` arm calls `cio_error_set`) |
| `CIO_RETRY` (-2) | none: `mmap_file` never returns it at 046accf6 (`_cio_file_up`'s comment lists it) | — | — | — |
| `CIO_CORRUPTED` (-3) | `mmap_file`: empty read-only file (:391, never mapped), bad content size (:452), format check (:476, via `cio_file_format_check`'s six `-1` arms) | close **attempted** (`cio_file_native_close`, result ignored): `fd` is -1 unless `close(2)` fails; the map was unmapped unless `munmap(2)` failed (`native_unmap`'s result is ignored on both arms) | `FALSE`, unless both `munmap(2)` and `close(2)` failed on a content or format arm | one of `CIO_ERR_PERMISSION`, `_BAD_LAYOUT`, `_BAD_FILE_SIZE`, `_BAD_CHECKSUM` (nonzero); `ctx->last_chunk_error` too |

`cio_chunk_down(ch)` (for completeness, since a residency vocabulary would
have to cover it): `cio_error_reset(ch)`; a memory store returns `CIO_OK`
and stays up (`is_up` is `TRUE`); a file store returns `cio_file_down`'s
`0` (unmapped, `fd` closed) or `-1` (not mapped: unchanged; `munmap_file`
failure: still mapped; `close(2)` failure: unmapped with the descriptor
open). `error_n` is 0 on every code. So `0` means down for a file chunk
and up for a memory chunk, and the store type is a runtime field
(`ch->st->type`).

Read off the table, the only residency fact that a return code decides is
**`cio_chunk_up_force` returning 0 leaves the chunk up**, for both stores.
`CIO_ERROR` leaves residency undetermined (including a mapped-looking
failure), and `CIO_CORRUPTED` means down only under a premise that
`munmap(2)` and `close(2)` succeed. `error_n` is decided exactly: 0 on
`CIO_OK` and `CIO_ERROR`, one of the four nonzero codes on `CIO_CORRUPTED`.

Recorded, not claimed: the `CIO_ERROR` map-failure arm leaves the chunk
reading as up with an invalid map, and `chunk_state_sync` then links it on
`chunks_up`. That is a reading of the body under a failing `mmap(2)`, outside
the resource projection. It is not a validated reachable violation and is
not presented as an upstream defect.

## 2. Probe: `sb_segregate_chunks` at base

System route (fluent-bit-system, the backlog slice), measured at the card's
base `a272c6c18` from its own `git archive` tree and release binary
(`7e000021…`), admitted through `scripts/gate_slot.py`
([scripts/run-system.sh](scripts/run-system.sh), FB-RETRY-OR6-ELEMENT-IDENTITY's
`system.sh` unchanged). Totals: 120 Safe / 0 Pending / 324 Unknown / 4
provisional Unsafe. Report SHA-256 `205aa496…f245819594`. Raw output is in
`private/m/run-base/system/`. Lines are prepared-file lines.

`plugins/in_storage_backlog/sb.c::sb_segregate_chunks` is **Unknown, 21
leaves**. That is r104's 19, with `cio_chunk_lock`'s uncontracted leaf traded
for r105's open-member refusal, and r105's two new refusals:

| Leaves | Count |
|---|---|
| declared specification of `sb_segregate_chunks` not established (:18050) | 1 |
| uncontracted `sb_allocate_backlogs` (:18065), `sb_append_chunk_to_segregated_backlogs` (:18096) | 2 |
| unresolved `context` (:18069, :18086, :18099, :18116) | 4 |
| indirect access on `context` / branch condition on it (:18086, :18099, :18116) | 3 + 3 |
| unresolved element `chunk` (:18087, :18100, :18104, :18109, :18112) | 5 |
| `callback-member-open` on `cio_options.log_cb` at `cio_chunk_up_force` (:18078), `cio_chunk_lock` (:18117), `cio_chunk_down` (:18118) | 3 |

None of the 21 is a residency or `error_n` leaf. The three ChunkIO leaves
are the open member set (MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL), not
missing state. The brief's "two leaves that concern this subject" are, on
this base, the `cio_chunk_up_force` and `cio_chunk_lock` refusals. A
residency clause would clear neither.

## 3. Why no vocabulary fits (the stop condition)

* **There is one decided fact, and no consumer for it.** A clause family
  would state `0 ⇒ up` and the join for every other code (C04.13's
  untested join is then the whole lattice). No gateway rule reads a chunk's
  residency. The resource projection decides custody, and residency is not
  custody. The bounded Cycle 19 ChunkIO model (`qcore-core::chunk_lifecycle`,
  `ChunkResidency::{Up, Down}`) is a mechanism interpreter whose
  `SetResidency` has no failure codes; it is not a gateway consumer. The
  only reading a consumer could make is to decide a later
  `cio_chunk_is_up(X)` branch. In `sb_segregate_chunks` that test already
  stands after every `cio_chunk_up_force` call, and `X` (`chunk`) is an
  unresolved element identity there, so nothing would be decided. Under C02's
  clause accounting, a clause with no consumer must be scoped out of the
  custody claim. That makes it a premise that buys nothing (O04-ARMS'
  standard, which NEIGHBOURS followed for the undeclared residency family).
* **The existing state forms do not fit the subject.**
  * Descriptor cells (C04.6.2) need a depth-1 member of a borrowed formal
    and one guard pair (`!= -1`/`== -1` or `== 0`/`!= 0`). The descriptor is
    `((struct cio_file *) ch->backend)->fd`, two hops through a `void *`.
    The three live codes need more than one pair, and a `#fresh` cell would
    refuse every caller at exit (`descriptor-cell-escapes`), although
    `cio_chunk_close` closes it.
  * Member-path states (C04.19.6) state custody of pointer members
    (`#released`, `#moved`, `#stale`, `#kept`), with paths that do not cross
    a pointer. A mapping is not a heap object the caller owns.
  * A C04.13 disposition with a new state predicate cannot co-occur with the
    member invocation r105 put on `cio_chunk_up_force`. Invariant 7 admits
    only plain modes, kinds and revision markers beside it, so the clause
    would either reject the module or need rule 11r extended to callback
    composition.
* **What fail-closed does not settle.** Whether residency belongs in the
  resource projection at all (a new property domain, with a premise that
  `munmap(2)`/`close(2)` succeed to say anything about `CIO_CORRUPTED`), or
  whether OB-9 should instead be approached as the per-element end-state
  relation over `stream->chunks`, which needs the element identity first.
  That is a vocabulary decision, which this project takes by user decision.

## 4. Options

* **A. Narrow declared state, no consumer.** Add a `quant state` residency
  clause (or a new C04.13 inner predicate) that states `0 ⇒ up` and
  `error_n` per code, with loader, spec, grammar and a Lean model of the
  partition and join, scoped out of the custody claim under C02. It moves
  no row and decides no leaf. It adds a premise with no reader.
* **B. State domain with an `is_up` branch consumer.** As A, plus a
  per-object residency fact in the gateway, joined over untested codes,
  read only to decide a `cio_chunk_is_up(X)` branch on a tracked `X`. Lean
  covers the transfer and the pruning. This is sound only for `0 ⇒ up`; the
  other codes read as the join. It decides nothing at 046accf6. Every call
  of `cio_chunk_up_force` is refused first by the open `cio_options.log_cb`
  set (MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL), and `sb_segregate_chunks`'
  `chunk` is unresolved (W45-FB-BACKLOG-REFERENCE-VOCABULARY). It also needs
  C04.13 invariant 7 widened to the member invocation, in rule 11r. Large
  Rust and Lean, with zero measured movement now.
* **C (recommended). Amend the entry and sequence it.** Keep
  W45-FB-BACKLOG-CIO-RESIDENCY-STATE open. Rewrite it with this probe:
  * the faithful table;
  * the single decided fact;
  * the `error_n` sets;
  * the prerequisites (element identity, member-set closure, invariant 7).

  Re-point OB-9's remainder at the per-element end-state relation. Then run
  option B once W45-FB-BACKLOG-REFERENCE-VOCABULARY and
  MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL land, when a reader exists. This
  card's [integration-amendments.json](integration-amendments.json) is
  written for C. It does not retire the entry, and nothing is closed as
  records-only.

## 5. OB-9

**Not decided.** No clause states the per-chunk end-state relation. The
per-code residency is not a function of the code beyond `0 ⇒ up`, and
`sb_segregate_chunks` stays Unknown with the leaves in section 2. Nothing is
claimed from fixtures.

## 6. Gate and records

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 49f268f62
--out private/gate` ran at head `9f4fdb832` (the gate scope reads the merged
r105 card's `neighbours.rs` and provider changes; this card changes no code).
The overall exit was 1, on one failure that was this card's own:

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, Clippy (workspace and three crate runs), both probes | 0 | — |
| Rust suite | 0 | 278 units, 3,501 passed, 0 failed, 9 ignored |
| Python suite | 1 | 834 tests, **1 failed** |
| provider package build, verify-all, verify libevent | 0 | — |
| provider tests | 0 | 188 passed, 0 failed, 1 ignored |
| provider fmt, provider Clippy | 0 | — |
| Lean | none selected | — |

The Python failure was `test_real_repository_passes_hygiene_and_index_checks`:
`docs/reports/INDEX.md` was stale, because the probe commit added this report
without regenerating the index. It was fixed by `scripts/build_docs_index.py`
in the next commit, and the Python suite was rerun on that commit
(`private/logs/python-rerun.log`): 834 tests, exit 0.

Also run: the LLP64 fixture scan (0 counted, 0 found; the only changed test
file is r105's `neighbours.rs`), `check_report_hygiene.py`, and
`apply_amendments.py --check --profiles-base 49f268f62` (exit 0).
`gen_rule_docs.py` and `gen_lean_roots.py` wrote no change.
`quirin-audit measure --declared` cannot run on this host (no pinned inputs),
so it was not run and nothing is fabricated. No opt-in current run was made:
no semantic change exists to measure. Logs are in `private/gate/` and
`private/m/`.

## Increment paragraph

In [integration-amendments.json](integration-amendments.json)
(`increment_paragraph`), for the integrator to prepend if the user takes
option C.

## Follow-ups

* Amends W45-FB-BACKLOG-CIO-RESIDENCY-STATE (option C). Retires nothing,
  registers nothing.
