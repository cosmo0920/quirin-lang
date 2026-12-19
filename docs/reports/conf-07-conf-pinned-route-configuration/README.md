# CONF-07 / CONF-PINNED-ROUTE-CONFIGURATION: the pinned route chooses a configuration only by declaration

Card CONF-07, rank 6 of the [conformance queue](../conformance-reconciliation/queue.json)
(rows R10 and W05). Base `0a17d0991`. The change is to the pinned Cycle 19
compatibility route's unit selection (`crates/qcore-audit/src/pinned_route.rs`
and the new `pinned_route/configurations.rs`), with one new profile declaration
and a new Lean model. The re-measured pinned artifacts carry the same rows, verdicts and counts as
the base; only build and checkout-path digests differ (below). No verdict,
pin or lock moves.

**Increment.** The pinned route used to keep the first compile record of a
source file that the database records under several configurations: Exact
selection took the first record, Recursive selection and the Monkey plan kept
the first after a sort, and TopLevel kept every record. That was a silent
choice by database order, which the configured routes refuse
(`select_profile_units`: "conflicting compilation commands"). Each pinned
selection now settles its records before it merges them. A file with one
configuration (working directory and complete command, `same_configuration`)
keeps the records its mode always kept. A file with several configurations is
analysed only under the one that its declaration in
`contract/profiles/fluent-bit/pinned-configurations.json` selects by
object-output prefix. It is refused when it has no declaration, or when the
declaration selects none or several. A declaration that no selection uses
refuses the run, and a Monkey unit with several configurations is refused
before any audit. The one production case is `src/flb_input_chunk.c`, recorded
for `fluent-bit-static` and `fluent-bit-shared` (`-Dfluent_bit_shared_EXPORTS`).
Its declaration names `fluent-bit-static`, the record the Cycle 19 evidence
analysed, so the choice is now reviewed data, not database order. The Lean
model `QCore.PinnedConfigurationSelection` proves that a choice is made only
when exactly one configuration is admissible, and so never depends on order.

## 1. Check before building

The tracker was still open at base `0a17d0991`:
`select_exact_unit` returned `select_exact(...).next()` (the first record), and
`select_recursive_units` and the Monkey plan ended in
`dedup_by(|l, r| l.file == r.file)`. `select_object_prefix`
(`compile_db.rs`) is the configured route's declared-configuration mechanism.
It narrows the whole database by one object prefix, which cannot serve the
pinned route: the pinned database's library records live in other object
directories. So the pinned route needs a per-file declaration.

Measured over the pinned inputs (`build/cycle19/c-gateway-wave-pin`, Fluent Bit
`66910c10`, 1415 records for 1244 files):

| selection | files | records | files with >1 record | with >1 configuration |
|---|---:|---:|---:|---:|
| cmetrics (top level) | 31 | 31 | 0 | 0 |
| ctraces (top level) | 17 | 17 | 0 | 0 |
| librdkafka (recursive) | 94 | 94 | 0 | 0 |
| chunkio (recursive) | 13 | 13 | 0 | 0 |
| fluent-bit-chunk (exact `src/flb_input_chunk.c`) | 1 | 2 | 1 | 1 |
| monkey-libevent (Monkey database, 142 records) | 29 | 29 | 0 | 0 |

156 + 29 = the 185 units. Only `src/flb_input_chunk.c` carries two
configurations. Its two commands differ only by `-Dfluent_bit_shared_EXPORTS`
and the object path (`CMakeFiles/fluent-bit-static.dir/` first,
`CMakeFiles/fluent-bit-shared.dir/` second). The Monkey database records
`mk_core/deps/libevent/*` four times each, but those files are not Monkey units
(`is_monkey_unit` excludes `mk_core/deps`).

## 2. What changed, file by file

- `crates/qcore-audit/src/pinned_route/configurations.rs` (new):
  - `decide`, the per-file decision bound to Lean;
  - `Declarations` (`load`, `settle`, `refuse_unused`, `used_lines`). The
    declaration file has schema version 1; each entry carries `file`,
    `object_prefix` and a non-empty `reason`, unknown fields are refused, and
    paths must be plain relative paths;
  - six unit tests.
- `crates/qcore-audit/src/pinned_route.rs`:
  - the three selection functions take a `settle` step. It runs on the
    selected records before TopLevel keeps them, before Recursive merges
    repeats and before Exact takes its first record;
  - `plan_library` settles with the run's declarations, and planning refuses
    unused declarations;
  - the Monkey input refuses a multi-configuration unit when it is validated;
  - the run log prints one `declared configuration:` line per declaration used;
  - one new test, `an_undeclared_second_configuration_is_refused_by_every_mode`.
- `crates/qcore-audit/src/compile_db.rs`: `object_output_starts_with`. This is
  `select_object_prefix`'s output match, extracted without changing behaviour
  so that both routes use one matcher.
- `contract/profiles/fluent-bit/pinned-configurations.json` (new): the one
  declaration, with its reason.
- `crates/qcore-audit/tests/vectors/pinned_configuration_selection.vectors.json`
  (new): eight `decision-vectors/1` rows, which generate
  `proof/QCore/Vectors/PinnedConfigurationSelectionVectors.lean`.
- `proof/QCore/PinnedConfigurationSelection.lean` and
  `proof/AuditPinnedConfigurationSelection.lean` (new); `proof/QCore.lean`
  (regenerated).

## 3. Theorems (`QCore.PinnedConfigurationSelection`)

- `decideConfiguration`, the table the Rust `decide` implements (bound by the
  vectors; `decide_configuration_vectors_hold`, `_count` = 8). Its theorems:
  - `selects_iff`: the decision analyses the file exactly when it has one
    configuration and no declaration, or a declaration that matches exactly
    one configuration;
  - `undeclared_many_refuses`, `stale_declaration_refuses` and
    `ambiguous_declaration_refuses`: every other case refuses, and a stale
    declaration never falls back to database order;
  - `single_undeclared_is_kept`: parity for every single-configuration file.
- `choose`, the list model of one file's configurations in database order under
  an optional declaration predicate. Its theorems:
  - `choose_eq_some_iff`: `choose` returns `c` exactly when `c` is the unique
    admissible configuration;
  - `choose_perm`: permuted records choose the same configuration, so
    database order never decides;
  - `undeclared_two_configurations_refuse`: the former first-record choice
    becomes a refusal;
  - `declared_one_of_two_is_chosen`: a declaration admitting one of two
    configurations chooses it in either order.

The audit has no `sorry` and no project axioms. The `choose` theorems use
`propext` and `Quot.sound` only.

## 4. Controls

- Unit tests (`cargo test -p qcore-audit --lib -- pinned_route`, 18 passed):
  - an undeclared two-configuration file is refused in either order, by every
    selection mode;
  - a declaration selects its configuration whatever the database order;
  - a declaration that selects none (including a stale one on a
    single-configuration file) or several is refused;
  - an unused declaration and six malformed declaration files are refused;
  - single-configuration records, repeats included, are kept as before.
- Production negative control: the tip binary over the pinned inputs, with the
  profile tree copied without the declaration (`QCORE_PROFILES`). See §5.
- Production positive control: the tip run of §5, whose rows equal the base
  run's.

## 5. Re-measurement under invariant 3

Both runs used the pinned inputs (`private/live-inputs/build/cycle19`:
`c-gateway-wave-pin` at Fluent Bit `66910c10`, and `provider-packages-wave20`),
`scripts/run_pinned_audit.py --jobs 3` in one audit slot, and the same Clang.
The base binary was built from `git archive 0a17d0991` with a standalone
`third_party/libevent` checkout at the pinned `d82464a27`. The tip binary was
built at `27a75ca8b`. The run records are in `artifacts/base/run.json` and
`artifacts/tip/run.json`; both exited 0, and each took about 3 h 45 min.

| check | result |
|---|---|
| `monkey-source.json`, `resource-diagnostics.chunk-contracts.json` | byte-identical |
| per-library console summaries (cmetrics 31, ctraces 17, librdkafka 94, chunkio 13, fluent-bit-chunk 1, monkey-libevent 29 = 185 units) | identical |
| `audit.log` | differs by the added `declared configuration:` line and the output path only |
| `resource-diagnostics.json` rows (`scripts/verdict_check.py`, `artifacts/verdict-parity.json`) | 185 units and 4834 functions, every field equal (status, reason, counts, diagnostics, coverage); 53 reading-site evidence entries equal as a multiset |
| remaining JSON differences (`scripts/structural_diff.py`, `artifacts/structural.json`) | identity and provenance digests only |

The JSON files are not byte-identical, and the remaining differences come
from where the two binaries were built and run, not from the selection:

- The two binaries' build identities differ. The base tree has no `.git`, so
  it records `evidence_version` `…:unrecorded-build`, and the tip records
  `27a75ca8b`. `build_identity` also digests the process working directory
  (`PINNED-ROWS-BIND-WORKING-DIRECTORY`), and the `assumptions` digest covers
  both. Components carry `provenance.analyzer_revision` and
  `contract_bundles`.
- The reading-site environments embed the absolute paths of the contract
  sources (`…/compiler/../contract/profiles/…`), which differ between the
  base tree and the worktree. Their digests, the evidence `id`s that cite
  them, and the evidence order keyed on those ids therefore differ.
- The same holds for the source-effects import and configuration digests,
  and for the lifetime-protocol summary keys of `contracts.json`.

No verdict, count, diagnostic or coverage figure moved, and no row moved.
`src/flb_input_chunk.c` is still analysed under its `fluent-bit-static`
record: Unknown, 66 source functions, 64 projected. The production negative
control (§4) used the tip binary with the profile tree copied without
`pinned-configurations.json` and `audit.json` narrowed to `fluent_bit`. It
exited 1 at planning with:

> Fluent Bit library audit failed: conflicting compilation commands for …/fluent-bit-clang-source/src/flb_input_chunk.c: the fluent-bit-chunk selection records 2 distinct configurations; the pinned route analyses one only by a declared configuration (pinned-configurations.json)

That record is `artifacts/control-undeclared/`.

A first base attempt failed at the Monkey gate
(`Pin(GitUnavailable { pin: "libevent" })`), because the copied submodule's
relative gitlink did not resolve. Its Fluent Bit console output up to
`fluent-bit-chunk` (1008 lines) equals the tip's. It was replaced by the
standalone checkout and rerun. A second base attempt was stopped to yield the
audit slot to an integration gate, then rerun.

## 6. Row edits for the integrator

These are not expressible in the amendments schema, and are not applied.

**R10** (`acceptance.json` findings R10 `remaining_boundary`, and the same
sentence in `acceptance_matrix.json`). Old:

> The pinned Cycle19 compatibility route keeps CSourceInput::HistoricalStdin and still takes the first compile record per file (crates/qcore-audit/src/pinned_route.rs select_exact_unit), a silent choice among multi-configuration units; the generic configured routes refuse that choice and the current route analyses every configuration (CONF-PINNED-ROUTE-CONFIGURATION).

New:

> The pinned Cycle19 compatibility route keeps CSourceInput::HistoricalStdin; it analyses a multi-configuration unit only under the configuration declared in contract/profiles/fluent-bit/pinned-configurations.json and refuses an undeclared one (CONF-07, QCore.PinnedConfigurationSelection), the generic configured routes refuse that choice and the current route analyses every configuration. The declared configuration is not yet recorded in the pinned artifacts (CONF-PINNED-ROUTE-CONFIGURATION-RECORD).

**W05** (`acceptance_matrix.json` W05 `remaining_boundary`). Old:

> See R10's boundary. G01's census stands for the pinned compatibility route, which still takes the first compile record per file; the generic configured route refuses multi-configuration files and the current route analyses every configuration. Making the pinned route choose explicitly changes which units the pinned audit analyzes and is a deliberate pin update (CONF-PINNED-ROUTE-CONFIGURATION).

New:

> See R10's boundary. The pinned compatibility route chooses among a unit's configurations only by declaration (src/flb_input_chunk.c: fluent-bit-static) and refuses an undeclared choice; the generic configured route refuses multi-configuration files and the current route analyses every configuration. The declared choice is the record the Cycle 19 evidence analysed, so the re-measured 185-unit artifacts keep every row, verdict and count, with only build and path digests differing (docs/reports/conf-07-conf-pinned-route-configuration/README.md); recording the declaration in the artifacts is CONF-PINNED-ROUTE-CONFIGURATION-RECORD.

The W05 `reconciled_2026_12_17.cause` "the pinned route's silent choice stands"
and R10's "the pinned route's configuration choice and stdin transport stand"
become historical. The `open_followups` entry for this tracker (rank 6) retires.

## 7. Still open

- `CONF-PINNED-ROUTE-CONFIGURATION-RECORD` (registered): the pinned artifacts
  name the analysed configuration only through the profile's declaration file
  (which the checkpoint identity digests) and the run log's
  `declared configuration:` line. No row, and no assumptions record, carries
  it, because pinned rows carry no `CompileTaskIdentity`. Recording it
  changes the archived artifacts' bytes, so it is a deliberate re-pin, which
  this card avoided.
- G02's stdin transport stays (`CONF-GATEWAY-FILE-TRANSPORT`), unchanged.

## 8. Findings

- The pinned route's TopLevel mode kept every record of a file, so a
  multi-configuration file there would have been analysed twice under one
  row path. No pinned input has one. Such a file is now refused or declared
  like the others. Repeats of one identical configuration are still kept as
  before (single-configuration parity).
- A refusal during planning does not stop the run early: the run's planning
  failure is published at its sequential position, after the earlier
  libraries are analysed (W44-AUDIT-PARALLEL-UNITS). The negative control
  therefore analyses the four libraries before `fluent-bit-chunk` and then
  fails.

## 9. Files likely to conflict

`crates/qcore-audit/src/pinned_route.rs` (selection functions, `plan_library`
and the planning loop), `crates/qcore-audit/src/compile_db.rs` (next to
`select_object_prefix`), `proof/QCore.lean` (generated),
`docs/reports/INDEX.md` and `docs/reports/README.md` (generated).

## 10. Gate

Scoped card gate on `4492bf4fa` (implementation `27a75ca8b` plus this report),
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 0a17d0991
--out private/gate`. It exited 0 with all 12 steps passing. Logs are in the
worktree's `private/gate/`.

| step | exit | counts |
|---|---:|---|
| submodules | 0 | `third_party/libevent` d82464a27 |
| fmt | 0 | |
| clippy (root, qcore-contract, qcore-verification, qcore-verification lib, quirin-audit-plugin-measure) | 0 | |
| lean (all: `proof/QCore.lean` changed) | 0 | 705 audits |
| python | 0 | 938 tests, 0 skipped |
| rust-suite (6 packages, 43 test targets) | 0 | 294 units, 3596 passed, 0 failed, 10 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0 | |

The rust-suite exit time of 3296.7 s includes about 45 minutes queued behind
other cards' suites.

Also run outside the gate:

- `cargo clippy -p qcore-audit --all-targets -- -D warnings` exited 0, and so
  did the Windows-target run (`CARGO_TARGET_DIR=private/win-target cargo
  clippy -p qcore-audit --all-targets --target x86_64-pc-windows-msvc
  --keep-going -- -D warnings`);
- `scripts/gate_lean.py` for the new module, vectors and audit exited 0;
- the LLP64 fixture scan over the changed files reported 0 counted and 0
  found (no C fixture changed);
- `apply_amendments.py --check` and `check_report_hygiene.py` exited 0.
