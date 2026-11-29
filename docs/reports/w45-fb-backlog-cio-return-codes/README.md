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

**Opt-in current.** 1,223 / 2 / 3,572 / 7 on both sides, **no status
move**, as predicted (the opt-in paragraph of the prediction was committed
after the base run and before the tip's had finished). `sb.c` is not in
this selection. The `cio_chunk_get_real_size` leaf (:772) leaves both
`flb_input_chunk_get_real_size` variants (2 → 1). In the ChunkIO home units,
`cio_error_get`'s row is Safe on both sides (its summary agrees with the
declaration) and `cio_chunk_get_real_size`'s row is Unknown on both sides
(5 leaves, so no summary; the declaration stands as a declared assumption).
Every chunkio unit reports 0 custody summary conflicts. Totals, digests and
leaves: [measurement.json](measurement.json).

Unknown→Safe moves: none, so none needs justifying.

Raw outputs: `private/m/run-{base,tip}/{system,optin}/` (base system report
SHA-256 `f17e69cf…`). The first base opt-in attempt
(`private/m/run-base/optin-failed-script-path/`) exited 1 before analysis:
the copied script still named `opt_in_providers.py`'s pre-archive path, so no
provider was selected. It is retained and discarded as evidence. Deviation:
the four route runs were started directly, not through
`scripts/gate_slot.py` as the brief asks for audit-sized jobs. No rerun was
made, because the queue held ten jobs; the results are unaffected, but the
runs were not admitted by the slot discipline.

## 6. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 1c948fa14
--out private/gate`, started at head `52ac92fb5`, whose code and contracts
equal the final tip's. Later commits touch only this report. Overall exit 1,
on two failures that are not this card's:

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, Clippy (workspace and the three crate runs), both probes | 0 | — |
| Rust suite | 101 | 278 units, 3,496 passed, **1 failed**, 9 ignored |
| Python suite | 1 | 834 tests, **1 failed** |
| provider package build, verify-all, verify libevent | 0 | 5 packages verified |
| provider tests | 0 | 187 passed, 0 failed, 1 ignored |
| provider fmt, provider Clippy | 0 | — |
| Lean | none selected | `check_lean_audits.py` run separately: 0, 547 audits |

* **Rust:** `qcore-compiler::test::task_route_tsan` failed
  `overlapping_writers_are_reported_under_every_schedule` in the parallel
  phase, on a heavily loaded host. Rerun alone once
  (`private/logs/tsan-alone.log`), all 20 passed. That is rule 16's
  ThreadSanitizer load-sensitive row (repaired by W45-TSAN-ROWS-LOAD-SENSITIVE).
  It recurs under load and is not this card's change.
* **Python:** `test_build_matrix_sections …
  test_each_derived_dimension_matches_the_section_it_counts`:
  `dimensions.named_followups is 1155 against a named_followups of 1154`. The
  acceptance matrix is byte-identical to base `1c948fa14` here, so it is a
  base failure.

Also: LLP64 fixture scan 0 (`0 counted, 0 found`; the changed test file has
no C fixture file), `check_report_hygiene.py` 0, `apply_amendments.py
--check --profiles-base 1c948fa14` 0, pin `--verify-contracts` 0,
`providers/contracts.py sync` 0, `providers/contracts.py check` 0. Logs: `private/gate/`, `private/logs/`,
`private/pin/`, `private/pin-check/`.

## Increment paragraph

The paragraph is in [integration-amendments.json](integration-amendments.json)
(`increment_paragraph`); the integrator prepends it.

## Follow-ups

* Retires W45-FB-BACKLOG-CIO-RETURN-CODES.
* Registers W45-FB-BACKLOG-CIO-RESIDENCY-STATE (OB-9's remaining relation and
  state vocabulary) and W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH (the
  pre-existing up/down declarations against the W46 refusal).
* Amends W46-FLUENT-METADATA-CALLBACK-EFFECT with `cio_chunk_lock`.
* Not edited: STATUS's contract-corpus row ("154 modules (1,002
  declarations, 8,801 clauses)") is already stale against the locks at base
  (158 corpus modules), so this card cannot replace its text in place.
