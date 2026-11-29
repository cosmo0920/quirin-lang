# W45-FB-BACKLOG-CIO-RETURN-CODES

Card for matrix follow-up W45-FB-BACKLOG-CIO-RETURN-CODES (registered by
W45-FB-BACKLOG-CUSTODY). USER DECISION 2026-11-29: launched to write more
contracts. Base `1c948fa14`. Fluent Bit 046accf6 (`private/fb-046accf6`).
No gateway rule, no vocabulary, no Lean change.

## 1. Probe

**Bodies.** `lib/chunkio/src` and `lib/chunkio/include` are byte-identical
at 046accf6 and 66910c10 (`diff -r` against a `git archive` of 66910c10). The
bodies read:

| Function | Body | Custody of `ch` | Reaches a log callback |
|---|---|---|---|
| `cio_error_get` | `cio_error.c:40-43`, `return ch->error_n;` | borrowed | no |
| `cio_chunk_get_real_size` | `cio_chunk.c:336-361`; `cio_file_real_size` (`cio_file.c:576-588`) calls the declared `cio_file_native_get_size` | borrowed | no |
| `cio_chunk_lock` | `cio_chunk.c:384-399`; `cio_chunk_sync` (`:229-242`) returns `cio_file_sync` (`cio_file.c:1147-1250`) | borrowed | **yes**: `cio_log_error` (resize failure) and `cio_log_debug` (success exit) |
| `cio_chunk_up_force` | `cio_chunk.c:590-605`; `_cio_file_up` (`cio_file.c:816-883`) | borrowed on every code | yes: `cio_log_error` on its refusal arms (existing declaration) |

`cio_chunk_up_force` returns `CIO_OK` (0), `CIO_ERROR` (-1), `CIO_RETRY` (-2)
or `CIO_CORRUPTED` (-3) (`chunkio.h:50-53`). On the last two `_cio_file_up`
closes the descriptor it opened. No code frees, stores or hands on `ch`.

**Staleness of the entry.** The brief says none of the four functions is
declared. `cio_chunk_up_force` has been declared `resource_borrowed(ch)` in
`chunkio/chunk_residency.qv` since card NEIGHBOURS, and `cio_chunk_unlock`
and `cio_chunk_down` are declared too. The other three were undeclared, as
the entry says.

**Base rows.** System route, `1c948fa14` (124 / 0 / 320 / 4; rows in
[base/system-rows.json](base/system-rows.json)). This is also the backlog
slice: `system-selection.json` holds `sb.c`, so there is no separate slice
route.

* `sb_segregate_chunks`: Unknown, 20 leaves. They are the declared
  specification not established; uncontracted `sb_allocate_backlogs`,
  `cio_error_get` (:415), `sb_append_chunk_to_segregated_backlogs` and
  `cio_chunk_lock` (:480); `context` unresolved ×4 and its indirect
  accesses/branch conditions ×3 each; and element `chunk` unresolved ×5.
* `sb_append_chunk_to_segregated_backlogs`: Unknown, 8 leaves, including
  uncontracted `cio_chunk_get_real_size` (:317).
* `flb_input_chunk_get_real_size` (static and shared): Unknown, 2 leaves
  (`cio_chunk_get_real_size` :772, `cio_meta_size`).
* `flb_input_chunk_flush` and `input_chunk_append_raw`: Unknown; their
  `cio_chunk_lock` leaves stay.
* No `cio_chunk_up_force` caller has an uncontracted leaf for it.

## 2. Declarations and refusals

Landed in qcore-provider-chunkio, both `resource_borrowed(ch)` +
`resource_return_none()`, each with its body reading in the module:

* `cio_error_get` in `chunkio/chunk_residency.qv`;
* `cio_chunk_get_real_size` in `chunkio/chunk_sizes.qv`. This revisits that
  module's "stays undeclared" note for this one name, because the system
  slice calls it directly.

Pinned by `quirin-audit pin` at 046accf6 ([scripts/pin.sh](scripts/pin.sh)):
pin 0, `--check` at 046accf6 0, `--verify-contracts` 0. `--check --revision
66910c10` exits 1 by design: both entries are reported "in force through the
identity reviewed at 046accf6; 66910c10 not recorded". The lock set is tied
to 046accf6, so no 66910c10 identity is written, as for the earlier cards on
this host. `providers/contracts.py sync` regenerated
`contract-inventory.lock`: chunk_residency 5→6 declarations, 18→21 clauses;
chunk_sizes 3→4, 10→13. `contracts.json` digests and `contracts.lock` are in
the same commit.

**`cio_chunk_lock` is not declared.** Its custody effect is nil, but its
body reaches `cio_log_print`'s configurable `log_cb` through
`cio_file_sync`. A borrowed-only declaration is applied as user-neutral in
every unit that does not define the body. That makes it the unconditional
neutral contract W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT and
W46-FLUENT-METADATA-CALLBACK-EFFECT refuse for that reach, and this card does
not re-admit it. Its three callers keep `call to uncontracted function`.

**`cio_chunk_up_force` gets no return-code disposition.** Every code leaves
`ch` borrowed. A C04.13 disposition whose classes all say
`resource_borrowed(ch)` is rejected by invariant 5 ("if all exit classes
produce the exact same contract, the module is rejected"). Under rule 11r
the join would in any case make every untested caller `relational-untested`.
The existing plain declaration is the only admissible statement of its
custody, and it already states it. The test
`a_uniform_return_code_disposition_for_up_force_is_rejected` pins the
rejection.

**Vocabulary: none needed for custody.** What varies with the code is the
chunk's residency (mapped or not) and its `error_n`. That is state, not
custody, and no resource-v1 clause states it. OB-9's relation ("each chunk
ends the pass in exactly one state") is a per-element relation over
`stream->chunks`, and no clause states that either. A residency-state
vocabulary has no consumer in the gateway today. Building one, with spec,
parser, gateway and Lean, would decide nothing while the row keeps its other
leaves. It is registered as `W45-FB-BACKLOG-CIO-RESIDENCY-STATE` instead.

**Finding: the existing up/down declarations predate the W46 refusal.**
`cio_chunk_up_force`, `cio_chunk_down` and `_cio_file_up` are declared
borrowed although `_cio_file_up` and `cio_file_down` log through `cio_log_*`.
That is the reach the later W46 cards refuse a neutral contract for. This
card does not change them (withdrawing them is a fail-closed move outside the
brief's scope). It records `W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH` for a
decision.

## 3. OB-9

**Not decided.** OB-9's single leg is `sb_segregate_chunks`, and an
obligation is decided only when its legs are and a clause states its relation
(W45-FB-BACKLOG-CUSTODY's `ob_table.py`). At the tip the row is Unknown with
19 leaves (20 minus `cio_error_get`). The obligations still open:

1. element `chunk` (an untracked element of `stream->chunks`), unresolved at
   five sites, among them the three `cio_chunk_close` arms (W45-FB-BACKLOG-REFERENCE-VOCABULARY);
2. `context` (`sb_get_context`'s result), unresolved ×4, with indirect
   accesses and branch conditions on `context->ins` and the config flags
   (×3 each);
3. uncontracted `sb_allocate_backlogs` and
   `sb_append_chunk_to_segregated_backlogs` (their own rows are Unknown);
4. uncontracted `cio_chunk_lock` (the W46 log-callback refusal above);
5. the declared specification of `sb_segregate_chunks` not established;
6. no clause states the per-chunk end-state relation, and no clause states
   `cio_chunk_up_force`'s residency post-state per code
   (`W45-FB-BACKLOG-CIO-RESIDENCY-STATE`).

The leaf that remains for this card's subject is (4) plus (6). Nothing here
is claimed from fixtures.

## 4. Tests

`crates/qcore-c-gateway/tests/neighbours.rs` (an existing target; no new test
binary), three tests over the production module text, with the card's
section cut off for base:

* `the_card_declares_two_neutral_readers_and_leaves_the_lock_undeclared`;
* `a_uniform_return_code_disposition_for_up_force_is_rejected`;
* `the_error_and_size_reads_are_decided_and_the_lock_stays_uncontracted`.
  At base the sb.c shapes refuse both reads as uncontracted. At the tip they
  carry no refusal, and `cio_chunk_lock` stays uncontracted. The prelude
  spells `ssize_t` as `__PTRDIFF_TYPE__`.

## 5. Measurement

Base `1c948fa14` against tip `09f493dd7`, each from its own `git archive`
tree and release binary (base `8f4c5f89…`, tip `6b7914f3…`). Scripts:
FB-RETRY-OR6-ELEMENT-IDENTITY's `system.sh`, and its `opt-in-current.sh`
with the moved `opt_in_providers.py` path. The tip tree is byte-identical to
`09f493dd7` in `providers/` and `crates/` (it was archived from a
`git stash create` object of the same content). `quirin-audit measure
--declared` cannot run on this host (no pinned inputs), so it was not run and
nothing is fabricated.

**System route (also the backlog slice).** 124 / 0 / 320 / 4 on both sides,
**no status move**, as predicted. Four leaves leave four rows, with no
trade:

| Row | Leaf removed |
|---|---|
| `sb.c::sb_segregate_chunks` | `call to uncontracted function `cio_error_get`` (:415) |
| `sb.c::sb_append_chunk_to_segregated_backlogs` | `… `cio_chunk_get_real_size`` (:317) |
| `flb_input_chunk.c::flb_input_chunk_get_real_size` (static) | `… `cio_chunk_get_real_size`` (:772) |
| `flb_input_chunk.c::flb_input_chunk_get_real_size` (shared) | same |

`changed_rows.py`/`moved.py` key rows by (file, function, occurrence) within
a unit, so the two `flb_input_chunk.c` variants collapse into one line.
`scripts/rows.py` lists both.

**Opt-in current.** OPTIN_RESULT

Unknown→Safe moves: none, so none needs justifying.

Raw outputs: `private/m/run-{base,tip}/{system,optin}/` (base system report
SHA-256 `f17e69cf…`). The first base opt-in attempt
(`private/m/run-base/optin-failed-script-path/`) exited 1 before analysis:
the copied script still named `opt_in_providers.py`'s pre-archive path, so no
provider was selected. It is retained and discarded as evidence.

## 6. Gate

GATE_RESULT

## Increment paragraph

INCREMENT
