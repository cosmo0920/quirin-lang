# CONF-01: the archived probe matrices replay as workspace tests

Card CONF-01 discharges tracker **CONF-PROBE-MATRICES-GATED** (conformance queue
rank 1; [conformance reconciliation](../conformance-reconciliation/README.md)).
Base `243d6bb1b`. Six observation cells of the r0.3 record (R05, R06, R07, R09,
W06, W07) rested on probe logs that no gate re-ran. Every probe behind them now
runs in the Rust suite and pins exit status, stdout and each diagnostic's file,
line, column, code and message. Where the tree no longer reproduces what the
frozen report recorded, the row names the card that moved it. A row that moved
without a named card fails the test, and so does a named card on a row that did
not move.

Nothing under `crates/*/src` or `compiler/src` changed, no verdict, lock,
contract or pinned expectation moved, and no Lean changed (no semantic change).
The frozen reports and their probes are read, never edited (constraint 21).

## What runs

| Matrix | Row | Test | Rows | Reproduce | Moved (attributed) |
|---|---|---|---:|---:|---:|
| V04 axis declarations | R05 | `qcorec` `conformance_probe_matrices::v04_*` | 28 | 11 | 17 |
| V05 source loops | R06 | `…::v05_*` | 4 | 4 | 0 |
| V06 literal CLI rows (A, A2, A3, C) | R07 | `…::v06_signed_literal_cli_rows_replay` | 78 | 47 | 31 |
| V06 task rows, import-adapted | R07 | `…::v06_import_adapted_*` | 28 | 28 | 0 |
| V06 i128 observation (B) | R07 | `…::v06_i128_observation_rows_replay` | 52 | 51 | 1 |
| V07 CLI probes, verbatim | R09 | `…::v07_unchecked_clause_and_binder_probes_replay` | 41 | 15 | 26 |
| V07 probes, import-adapted | R09 | `…::v07_import_adapted_*` | 23 | 14 | 9 |
| D01 attribution replay | W06 | `…::d01_attribution_replay` | 7 | 7 | 0 |
| O00 gateway cases | W07 | `qcore-c-gateway` `o00_gateway_probe_replay` | 8 | 5 | 3 |

Counts are as integrated in batch conf1: the card measured 77 attributed CLI/API drifts alone (V04 12/16, V07 16/25, V07 import-adapted 19/4); integration commit `744ca7b6a` re-pinned eight rows moved by sibling cards CONF-04 and CONF-05, seven of them new drifts, so 84 of the 261 rows now carry one (see [conf1 integration](../conf1-integration/README.md)).

The CLI and API rows (261) are in [`probe-matrices.json`](probe-matrices.json),
read by `crates/qcorec/tests/conformance_probe_matrices.rs`. Each row carries
its `recorded` outcome, its `current` (pinned) outcome and `drift`. Recorded
outcomes come only from frozen evidence: V04's `probe_run.log`, D01's
`probe_log_after.txt` and V07's `probe_log.txt`, parsed in full, and the V05/V06
report tables (exit and first code, emitted constant, or observation outcome
and message fragment). [`scripts/build_probe_manifest.py`](scripts/build_probe_manifest.py)
builds the rows and holds every drift text. Pinned outcomes are what the test
observes (`QUIRIN_CONF_PROBES_OBSERVE=<dir>`, then `--observed <dir>`). The
generator refuses an unattributed move, as the test does. `--check` passes on
the committed file.

Replay details:

- **Sources.** V04, V07 and D01 replay their archived probe files. They are
  copied with CRLF normalised to LF, so a Windows checkout cannot move a byte
  offset or a file-boundary span. V06's sources are its probe scripts'
  templates, and the 52 table-B rows call `check_contract_observation`, the
  public API V06's out-of-workspace probe crate called. **V05 archived no
  sources**, so its four programs are reconstructed from its table: a loop-free
  control of the `examples/cycle12.qr` shape and three `while` probes.
- **Import-adapted rows.** A later requirement (rule 14, `Q015`: concurrency
  syntax needs `#import std.concurrency;` in its file) now stops 23 V07 probes
  and V06's 28 task-route rows before the property they were written for. The
  verbatim rows pin that `Q015`. The `+import` rows replay the same probe with
  that one line prepended to each file that uses concurrency syntax. They are
  compared with the recorded outcome less that one line.
- **Plugins.** V07's `--plugins <enabled qcore.libevent>` rows (a10–a10e) select
  a verified stand-in package carrying the first-party `qcore.libevent`
  manifest, installed as `plugin_packages.rs` installs one. V07 ran a really
  packaged provider. `check` and `emit` verify and select the package without
  launching it, so a10–a10d are faithful. a10e's verify scope does launch it.
  Its spawn failure (`QP006`, text host-dependent and cut by `message_cut`)
  replaces the real provider's `QP016`. Code, span and refusal are unchanged.
- **O00** runs its eight cases through
  `analyze_legacy_c_translation_unit`, as O00 did. The selection is O00's three
  modules, read from their provider crates and published on an in-memory load
  path holding exactly those modules (`resource_memory` includes the libc
  module), plus O00's scratchpad module, reproduced verbatim as
  `crates/qcore-c-gateway/tests/fixtures/o00/o00_intervening.qv`. One
  adaptation is for LLP64: O00's `unsigned long` size parameters are spelled
  `unsigned long long`. On Linux, the verbatim spelling gave identical results
  (measured once).
- **Harness controls.** `the_replay_harness_detects_moves_and_refuses_stray_stderr`
  checks four things. A moved span, code or exit counts as a move. A declared
  added line is subtracted. A Windows path parses. Stderr that is not a
  diagnostic (an I/O error) is refused, not read as a refusal. Also measured
  once by hand: changing one pinned line number in the manifest fails
  `v04_axis_declaration_matrix_replays`. The manifest was restored byte-exactly.

## Probes whose recorded outcome no longer reproduces

Each is pinned at its current outcome and attributed in `drift`. None is
re-pinned silently. None was moved by this card.

| Rows | Recorded | Now | Moved by |
|---|---|---|---|
| V04 3, 4, 11, 12, 14, 16, 18, 19, 21, 22, 23, 25 | `Q016` at `1:1`; parse offsets into the reconstructed source | the offending declaration's own span; the caller's byte offsets | D01 (V04-F1/F2 repair) |
| V04 26, 27 | blamed on argument order (`P25` first) | blamed on `P26`, the offender | D01 |
| V04 8, 10 | accepted | `Q020`: extern `quant<…>` parameter outside §C04.1 | W48-QR-SCALAR-TYPES-R3 ([CORRECTIONS](../remaining-v04/CORRECTIONS.md) already records it) |
| V06 A10, A11, A25 (`-(-1)`, `(1)`, `1 + 1`) | `Q020` | **accepted** | source.scalar-calls.v1 checked arithmetic (`93a95f4c9`); A23/A24, which leave `i32`, still refuse |
| V06 T01–T20, R01–R06, V10, V11 | as V06 tables | `Q015` | rule 14 import requirement; `+import` rows reproduce all 28 |
| V06 B47 (`1e3 == 0`) | Rejected, "unsupported predicate syntax" | Rejected, "unsupported predicate term" | W48-QR-FLOATING-POINT (`921ca2b0c`, exponent literals) |
| V07 b01–b10, c01–c09, a15, d02, a09b, a10c | binder/task-route outcomes | `Q015` | rule 14 import requirement; `+import` rows reproduce 14 of 23 |
| V07 d01 | `d01_boundary_first:2:1` | `d01_boundary_second:1:1` | D01 |
| V07 a10e | `QP016` tail | `QP006` (stand-in launch) | harness substitution, not a tree change |
| V07 c01+import | `1:1` | `1:1` (the added line) | harness: a file-start span does not shift |
| V07 c08+import | "scoped copy tasks (Linux C11)" | "(Linux/macOS/Windows threads)" | `78c565cfb`, `089b6d175` |
| V07 a15+import, d02+import | blamed on `a15_task_second_file_main:11:1` | the second file, `1:1` | D01 (a15+import then also CONF-05, below) |
| V04 20 (integration `744ca7b6a`) | one `Q016` | a second `Q016` for the second unknown dimension `M2` (1:28) | CONF-04 (every invalid declaration named) |
| V07 a07 (integration `744ca7b6a`) | admitted (empty `contract { }` control) | `Q021` at the block | CONF-05 (one code for an unenforced source contract) |
| V07 c05, c06, c07, a09b, a10c, a15 `+import` (integration `744ca7b6a`) | task route `Q020` at the function | `Q021` at the clause or block | CONF-05 |
| O00 O-A (member-read constructor actuals) | Unknown (indirect access; `unknown_alias: chunk`) | **Safe** | C02-P (`12103a8e4`, borrowed pointer-field actuals): O00-B01 gone on this shape |
| O00 O-E (`cio_chunk_close(ic->chunk, del)`) | Unknown (indirect access) | Unknown (`member-release-through-formal`) | MEMBER-EFFECT-SUMMARY step 1 (`8977ba29a`, rule 38i) |
| O00 O-G (`ic->chunk = chunk`, return `ic`) | Unknown (indirect access; `unknown_alias: ic`) | **Safe** | O04-B08 (`2718e6f24`, typed aggregate stores): O00-B08 gone on this shape |

V05's four probes and D01's seven rows reproduce exactly.

## Findings

1. **Base `243d6bb1b` fails `providers/contracts.py check`.**
   `providers/contract-load-path.json` pins
   `fluent_bit/instance_registry.qv` at `816edd28…`. The file at base hashes
   `10e29268…`, so loading through the published load path refuses with
   `QI014`. Last touched by `e8ed92267`; the manifest was not re-synced. Outside
   this card's scope and not repaired: a re-sync would edit shared provider
   locks. Registered as `PROVIDERS-LOAD-PATH-STALE-INSTANCE-REGISTRY`; not registered at integration, because [FIX-WIN-UCRT-GATE](../fix-win-ucrt-gate/README.md) fixed it in the same batch. The O00
   replay avoids the published manifest for that reason.
5. **Base `243d6bb1b` fails three Python suite tests** through its Win32
   additions, independent of this card. The libc placement test refuses 21
   Win32 functions declared under `providers/quirin-provider-libc/contracts/libc/win32/`.
   The gateway verdict-lock enrolment refuses `win32_llp64_contracts.rs`, which
   has no lock (from `fe9087ae6`). Registered as
   `BASE-243D6BB-WIN32-PYTHON-SUITE`; not registered at integration, because
   FIX-WIN-UCRT-GATE fixed it in the same batch. This card's own new gateway suite has
   its lock (`tests/locks/o00_gateway_probe_replay.verdicts.lock`, 8 cases,
   synced with `scripts/gateway_verdicts.py sync`).
2. **R07's boundary sentence "constant arithmetic exists only in the observation
   route" is stale.** The source return route now admits checked `i32`
   arithmetic (rows A10, A11, A25). Amended into `CONF-R07-LITERAL-ROUTES`, and
   corrected by the row edit below.
3. **V07's and V06's concurrency probes no longer reach their property
   verbatim.** The `+import` rows are what now gates them. Every one of them
   reproduces V07's and V06's codes and messages, with spans shifted by the
   added line, apart from the attributed rows above (four at the card's tip; nine after CONF-05's integration).
4. **O-A and O-G now read Safe.** These are earlier cards' landed admissions,
   not this card's. Amended into `CONF-O00-RECENSUS` as measured evidence for
   blockers B01 and B08.

## Records

- [`integration-amendments.json`](integration-amendments.json) retires
  CONF-PROBE-MATRICES-GATED, amends CONF-R07-LITERAL-ROUTES and
  CONF-O00-RECENSUS, and registers
  PROVIDERS-LOAD-PATH-STALE-INSTANCE-REGISTRY and
  BASE-243D6BB-WIN32-PYTHON-SUITE. It makes no STATUS edit. Not
  applied.
- The requirement-row edits, which quirin-amendments/2 has no operation for,
  are in [`scripts/observation_cells.py`](scripts/observation_cells.py). It
  moves the six observation cells from `recorded_not_gated` to `executed`, with
  a test stage and a note naming the adaptations. It also replaces the
  "recorded_not_gated" sentences of R05, R09 and W06, and R07's stale
  arithmetic sentence, in the matrix and in acceptance.json's mirrored
  findings. It closes the rank-1 entry of acceptance.json's queue. Every edit
  asserts what it replaces. Without `--write` it only checks that the edits
  apply, and it exits 0 at this tip. The card did not run `--write`. Full
  conformance stays false and no row becomes full.

## Files

- `crates/qcorec/tests/conformance_probe_matrices.rs`: new, 9 tests.
- `crates/qcore-c-gateway/tests/o00_gateway_probe_replay.rs`: new, 2 tests
  (the replay and `verdict_lock_matches`), plus
  `tests/locks/o00_gateway_probe_replay.verdicts.lock`.
  `tests/fixtures/o00/o00_intervening.qv`: new fixture.
- `docs/reports/conf-01-conf-probe-matrices-gated/`: this report,
  `probe-matrices.json`, `integration-amendments.json`, `scripts/`.
- `docs/reports/INDEX.md`, `docs/reports/README.md`: regenerated.

Likely conflicts: only the generated `docs/reports/INDEX.md` and
`docs/reports/README.md`. A later card that changes a pinned diagnostic message
of any replayed probe must re-observe and attribute it here (constraint 21
keeps the frozen reports unchanged).

## Gate

Scoped card gate, `scripts/gate_scope.py --base 243d6bb1b --out private/gate2`
(never `--full`), at `48322f7ce`. Gate exit 1, caused only by the base Python
failures of finding 5.

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| Clippy (6 affected crates, their test targets) | 0 | |
| rust-suite (16 selected test targets) | 0 | 113 passed, 0 failed, 2 ignored |
| Python suite | 1 | 938 tests, 4 failures, all base (finding 5) |
| Lean | not planned | no `proof/` change |
| provider gate | not planned | no `providers/` change |

An earlier attempt (`private/gate1`, before the verdict lock) had the same base
failures plus this card's then-missing lock; the lock fixed it. A first
invocation refused before running because its `--out` directory existed.
Windows-target Clippy (`cargo clippy --target x86_64-pc-windows-msvc -p qcorec
-p qcore-c-gateway --tests -- -D warnings`) exits 0. The LLP64 fixture scan
over the new test files counts 0.
