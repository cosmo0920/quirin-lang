# FQ-81 (`W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION`): every route reads or refuses a record declaration

Card **FQ-81** (`W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION`, base
`482b74789`, measured tip `63762b0c4`). Source follow-up: W48-QR-USABLE-RECORDS
([report](../w48-qr-usable-records/README.md), its survey cell
`extern_move.qr`); triaged by [FT-2](../ft-2-followup-triage/README.md)
(row 15: `S`, `frontend`, no dependency).

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

`git log --oneline 482b74789 --grep W48-QR-EXTERN-ROUTE-UNREAD` was empty, and
at the base `compiler/tests/usable_records_survey.rs` still pinned
`("extern_move.qr", None)`: the survey cell declaring
`type F { tag: i32, buf: bytes }` beside an extern entry that never names `F`
was admitted on `ExternCallsV1`. The follow-up was open as stated. (The
follow-up calls the route `source.extern.v1`; its table name is
`source.extern-call.v1`.)

The follow-up's discharge line asks for every route that does not model
records, so the card first measured which routes those are.

## The probe (base `482b74789`)

`compiler/tests/unread_record_declarations.rs` started as this probe: an
admitted module of each route selected above `source.buffer.v1`, compiled
with nothing appended, with `type QprobeUnread { tag: i32 }` appended and with
`type QprobeUnread { tag: i32, buf: bytes }` appended. Every route below the
buffer route is never reached by a module declaring a record, because the
buffer route's selector holds for every such module
(`has_source_record`); four of those rows were probed too, and each module
moved to the buffer route.

| Row | Route | Probe module | Base, scalar record | Base, `bytes` record |
|---|---|---|---|---|
| 0 | `source.quant-variant.v1` | `fixtures/quant_variant/delayed.qr` | `Q020` (unsupported declaration) | `Q020` |
| 1 | `source.ffi.v1` | survey `ffi_construct.qr` | `Q026` (a declaration the route does not model) | `Q026` |
| 2 | `source.bitfield-concurrency.v1` | `fixtures/bitfield_concurrency/addressable.qr` | `Q600` (every record needs a layout) | `Q600` |
| 3 | `source.epoch.tasks.v1` | `epoch_tasks_source.rs`'s composed module | `Q500` (`W48-QR-TASK-RECORD-EPOCH`) | `Q500` |
| 4 | `source.epoch.bound.v1` | `fixtures/ct/CT35/case.qr` | `Q600` (one entry only) | `Q600` |
| 5 | `source.mutex.guard.v1` | `checked_mutex_guards.rs`'s `GUARDED` | `Q600` (one entry only) | `Q600` |
| 6 | `source.std-io-tasks.v1` | `examples/threads/two_workers.qr` | admitted (record read) | `Q500` (read: `bytes` field) |
| 7 | the scoped-task route | the same module without its epoch plan | admitted (record read) | `Q500` (read) |
| 8 | `source.std-io-extern.v1` | `examples/unsafe-linkage/unchecked_calls.qr` | **admitted unread** | **admitted unread** |
| 9 | `source.extern-call.v1` | survey `extern_move.qr` | **admitted unread** | **admitted unread** |
| 10 | `source.socket.v1` (with events) | `examples/events/socket_server.qr` | **admitted unread** | **admitted unread** |
| 11 | `source.event.v1` | `examples/events/self_pipe.qr` | **admitted unread** | **admitted unread** |
| 12 | `source.string.v1` (bridge) | `examples/strings/computed_length.qr` | **admitted unread** | **admitted unread** |
| 13 | `source.resource-calls.v1` | `fixtures/resource_helpers/round_trip.qr` | **admitted unread** | **admitted unread** |
| 14 | `source.scalar-calls.v1` (records) | `examples/scalar/calls.qr` | admitted (record read) | `Q020` (read: `bytes` field) |
| 15 | `source.rc.v1` | `examples/rc/shared_counter.qr` | admitted (record read) | `Q051` (read: `bytes` needs `std.buffer`) |
| 16 | `source.buffer.v1` | `examples/records/point.qr` | admitted (record read) | admitted (record read) |

A route reads a record declaration when its lowering parses and checks each
one: `source_record::record_declarations_admitting_floats` (buffer and
scalar-call routes), the task route's record table (`source_tasks/records.rs`,
which the composed std-io task route lowers), the field-footprint route's
layout table, and `source_std_rc::lower_source_rc`'s record parser. The six
bold rows read none: a `bytes` field without `#import std.buffer;`, refused
wherever a record is read, is admitted there.

So six routes admitted a declaration unread, not one. No result was wrong —
nothing on those routes can name the record (every record statement refuses,
and a record in an `extern fn` signature refuses at the ABI table) — but each
declaration was admitted without being read, against the specification's
conformance rule 1 (§L14.0, "validate every declared type … even when
unused").

## What changed

- `crates/qcore-verification/src/driver/source_routes.rs`: each
  `SourceRoute` row carries a new field `records: RecordRule` —
  `Reads` (the lowering parses and checks every record declaration) or
  `Refuses { code, pass }`. Rows 2, 6, 7, 14, 15, 16, 20 and 22 read; every
  other row refuses at its own code and pass: `Q020`/`OrdinaryTypes`
  (quant-variant, resource-calls, sequential), `Q026`/`ExternCall` (FFI,
  extern-call), `Q500`/`CEmission` (epoch tasks), `Q600`/`Concurrency`
  (epoch bound, mutex), `Q043`/`ComposedStdIo`, `Q080`/`StandardSocket`,
  `Q058`/`Event`, `Q068`/`StandardString`, `Q090`/`StandardHttp`,
  `Q030`/`StandardIo`. The rows below the buffer route are unreachable for a
  record module and refuse as a backstop. New unit tests:
  `record_rules_follow_the_table` (the rules pinned row for row, as in Lean)
  and `the_buffer_route_selects_every_record_module`.
- `crates/qcore-verification/src/driver.rs`: `compile_elaborated_source`
  applies `refuse_unread_records` to the selected row's lowering result. On a
  refusing row, an **admitted** module declaring a record is refused with one
  diagnostic per record declaration, at that declaration's span:
  ``` `ROUTE` models no record type; the record `NAME` is declared but this route never reads it, so it is refused rather than admitted unread (W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION)```.
  A module the lowering refused keeps its refusal byte for byte, and a module
  declaring no record is returned unchanged. This is a new refusal (toward
  refusal only); no existing code is reassigned to another pass
  (constraint 1).
- `compiler/tests/unread_record_declarations.rs` (new): the controls below.
- `compiler/tests/usable_records_survey.rs`: the pinned cell
  `extern_move.qr` moves from admitted to `Q026` — the follow-up's own
  subject, commented in place.
- `proof/QCore/RouteSelection.lean`, `proof/AuditRouteSelection.lean`: the
  record-rule model and eight theorems (below).
- `docs/agents/rules/15v.md` (regenerated `docs/agents/source-routes.md`,
  `docs/agents/README.md`): rule 15v names the record rule and says not to
  mark a row as reading records unless its lowering parses every declaration.
- `docs/QCORE_SPEC_r0_3.md`: §L14.0's declaration-validation list gains the
  record rule; the `Q026` entry names the extern route's record refusal.

## Theorems (`QCore.RouteSelection`)

- `record_admitted_only_where_read`: after `afterLowering`, a module declaring
  a record is admitted only on a row whose rule is `reads` (fail-closed).
- `record_free_module_unmoved`: a module declaring no record keeps its
  lowering's outcome.
- `refused_lowering_unmoved`: a refusal from the lowering is kept.
- `refusing_row_refuses_at_its_code`: on a refusing row an admitted record
  module is refused at that row's code.
- `driver_record_rules_length`: `driverRecordRules` is row-aligned with
  `driverTable` (24 rows).
- `driver_record_readers`: the readers are exactly the field-footprint, the
  two scoped-task, the three scalar-call, the `std.rc` and the buffer rows.
- `driver_formerly_unread_rows`: rows 8–13 are the six formerly-unread routes,
  with codes `Q043`, `Q026`, `Q080`, `Q058`, `Q068`, `Q020`.
- `extern_route_refuses_unread_record`: the finding's vector — an admitted
  extern-route module declaring a record is refused at `Q026`.

Premise (trust boundary 28): the Rust rules are `driverRecordRules`, row for
row (`record_rules_follow_the_table`), and a row marked `reads` does parse
and check every declaration (measured by the controls below, not proved).
No `sorry`, no project axioms; the audit lists `propext`/`Quot.sound` only.

## Controls (`compiler/tests/unread_record_declarations.rs`)

| Test | Base | Tip |
|---|---|---|
| `each_route_that_read_no_record_refuses_one_at_its_own_code`: rows 8–13, each control (no record) admitted on its profile; with either record | admitted unread | refused at `Q043`/`Q026`/`Q080`/`Q058`/`Q068`/`Q020`, one diagnostic, naming the route and `QprobeUnread` |
| `the_survey_cell_is_refused_naming_its_record` (`extern_move.qr` as tracked) | admitted `ExternCallsV1` | `Q026`, naming `F` |
| `every_unread_declaration_is_named` (two records on the event route) | admitted | two `Q058`, one per record |
| `the_routes_that_read_records_are_unmoved` (rows 6, 7, 14 twice, 15, 16 twice, scalar record) | admitted | admitted, same profile |
| `the_routes_that_refused_records_keep_their_refusal` (rows 0–5) | refused | the same code and message; no new diagnostic |

## Verdict movement

This is a source-frontend refusal; no gateway or audit verdict, lock or
production row is involved, and no Fluent Bit measurement was taken. The one
pinned outcome that moves is `usable_records_survey.rs`'s `extern_move.qr`
(admitted → `Q026`), the follow-up's own subject, toward refusal.
Before committing, `cargo test -p qcore-compiler -p qcore-verification
--no-fail-fast` (build lane) passed every one of its 210 test binaries: no
other pinned outcome, census or example moved.

## Not enrolled

`adversarial_never_safe.json` and `tests/support/rule_entry_points.rs` hold
C-gateway shapes; a `.qr` route refusal is not a gateway verdict shape, so
nothing is enrolled there.

## What stays open

Nothing of this follow-up. It is retired.

## Files likely to conflict

`crates/qcore-verification/src/driver/source_routes.rs` (every row gains a
`records` line: any card adding or editing a row conflicts, and must state
its row's rule), `crates/qcore-verification/src/driver.rs` (the tail of
`compile_elaborated_source`), `proof/QCore/RouteSelection.lean` (appended
section), `proof/AuditRouteSelection.lean`, `docs/agents/rules/15v.md`,
`docs/QCORE_SPEC_r0_3.md` (§L14.0 list, `Q026` entry),
`compiler/tests/usable_records_survey.rs`.

## Gate

Scoped gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 482b74789 --out private/gate`
on `bcb233df0` (the implementation `63762b0c4` plus these records). Logs under
the worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (7 packages, `--all-targets -D warnings`) | 0 | |
| clippy `quirin-audit-plugin-measure` | 0 | |
| lean (`QCore.RouteSelection`, `AuditRouteSelection.lean`) | 0 | 1 audit |
| python (`scripts/tests`) | 0 | 938 tests |
| rust-suite | 101 | 300 units; 3675 passed, **1 failed**, 10 ignored |
| probe `reevaluation_probe` / `reevaluation_followup` | 0 / 0 | |
| gate | 1 | |

The one rust-suite failure is
`qcore-audit::no_build_cli::the_call_boundary_acceptance_fixtures_read_as_recorded`,
panicking at the debug assertion in
`crates/qcore-c-gateway/src/legacy_joined_leak_witness.rs:461` — one of the
seven failures main's `fa88eb594` causes at the base, fixed by a separate
card; it does not touch source routes. Every other unit passed, including
`compiler/tests/unread_record_declarations.rs`,
`usable_records_survey.rs` and `source_routes::tests`.

Also run: `gate_slot.py lean -- python3 scripts/check_lean_audits.py`, exit
0, 696 audits passed; Windows-target Clippy
(`cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler -p qcore-verification --all-targets -- -D warnings`),
exit 0; LLP64 fixture scan over the changed files, exit 0 (0 counted, no
C fixture added).
