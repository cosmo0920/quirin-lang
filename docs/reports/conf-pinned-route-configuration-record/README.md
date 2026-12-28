# CONF-PINNED-ROUTE-CONFIGURATION-RECORD: a pinned run records the configurations it chose

Rows R10 and W05. Base `6db2669db`; the code is `7afb66dd9`. A pinned run now
publishes every configuration declaration it used. **The archived artifacts are
not re-pinned**: the base commit does not reproduce them, so a re-pin would move
verdicts, and that is a decision for the user (section 4). No verdict, lock or
archived byte moves with this card.

**Increment.** The pinned route analyses `src/flb_input_chunk.c` under one of its
two recorded configurations, chosen by a declaration, and until now only the run
log said so. The run's `.contracts.json` sidecar has a new section,
`declared_configurations`: the digest of the declaration file and, for each use,
the library, the file, the object prefix, the number of recorded configurations,
and the working directory and SHA-256 of the command analysed.

## 1. What changed

- `crates/qcore-audit/src/pinned_route/configurations.rs`: `settle` keeps a
  record of each declaration it uses, and `Declarations::record` renders the
  section. It refuses when a declaration has no recorded use, so a published
  section never omits one.
- `crates/qcore-audit/src/pinned_route.rs`: one line adds the section to the
  final sidecar.
- `crates/qcore-audit/tests/vectors/pinned_configuration_selection.vectors.json`:
  a second table, `records_declaration`, with 8 rows.
- `proof/QCore/PinnedConfigurationSelection.lean`, its generated vectors and its
  audit file.
- `crates/qcore-audit/README.md`: the section's description.

| Declaration | Outcome |
|---|---|
| used | recorded, once for each library that selects the file |
| missing, for a file with several configurations | the run is refused at planning (CONF-07) |
| unused | the run is refused at planning (CONF-07), and `record` refuses it too |
| matches no configuration, or several | the run is refused at planning (CONF-07) |

A run without declarations publishes the section with an empty `used` list.

## 2. Theorems (`QCore.PinnedConfigurationSelection`)

- `recorded_is_selected`: a refused choice leaves no record.
- `unrecorded_selection_iff`: a file is analysed without a record exactly when it
  has one configuration and no declaration.
- `many_selected_is_recorded`: a file with several configurations is analysed only
  with a record.
- `record_names_the_choice` and `record_perm`: the record carries the digest of
  the chosen configuration, in any database order.
- `record_identifies_the_choice`: where the digest separates the file's
  configurations, the recorded digest identifies the one analysed. That
  separation is a premise of the theorem; it is not proved for SHA-256.

These are statements about the model. The vectors bind the decision table to
Rust; the digest and the JSON rendering are covered by tests only. The two
modules and the audit file (6 theorems and 2 vector checks added) pass on Lean
4.35.0 and 4.37.1, with no project axioms.

## 3. Controls

- Unit tests: `cargo test -p qcore-audit --lib -- pinned_route`, 21 passed. Two
  are new: a used declaration is recorded with the command it selected in either
  database order, and a declaration without a recorded use yields no section.
- [Mutations](artifacts/mutations.txt): 7 of 7 caught
  ([script](scripts/mutate_record.py)).
- Production run of the changed binary, compared with the base binary
  ([result](artifacts/base-tip.json)). The report, components, chunk contracts,
  source effects and Monkey report are byte-identical and the log is equal but
  for the output directory. The sidecar gains the new section, and one digest key
  over an empty summary is renamed in two places. Two runs of the base binary
  show the same renaming ([control](artifacts/base-base.json)), so this card does
  not cause it.
- [check_record.py](scripts/check_record.py) derives the section again from the
  compile database and the declaration file, without the analyzer: 0 problems on
  the changed binary's run. It fails on the base binary's run, which has no
  section. No unit test covers the line in `pinned_route.rs`, because the pinned
  route needs the real Fluent Bit checkout; this script is its control.

**Scope of the production runs.** They select the library `fluent_bit` only, which
with the Monkey units is 30 of the 185 units and 410 functions. `fluent_bit`
holds the only file with a declaration. Both binaries were built with
`QCORE_AUDIT_BUILD_COMMIT` equal to the base commit, so that the build identity
in every row does not hide other differences. The full 185-unit route was not
run.

## 4. Why the archive is not re-pinned

The archive is
`docs/reports/detach-lookup-membership/artifacts/corpus/after/`, the baseline the
acceptance matrix names. It was measured on 2026-10-19 at `b92688d22`. The card's
rule was to re-pin only if the base commit reproduces the archive's other bytes.
It does not ([comparison](artifacts/archive-base.json),
[script](scripts/compare_archive.py)):

| Compared with the archive | Base commit `6db2669db` |
|---|---|
| units compared | 30, and none is equal in every field |
| unit verdicts | 3 of 30 move, all `Unknown` to provisional `Unsafe` |
| function verdicts | 74 of 410 move |
| contract modules | none has the archived text: 57 changed, 7 are gone, 479 are new |

| Function verdict, archive to base | Functions |
|---|---:|
| `Unknown` to `Safe` | 59 |
| `Unknown` to `Pending` | 8 |
| `Unknown` to provisional `Unsafe` | 4 |
| `Safe` to `Unknown` | 3 |

The three lost `Safe` results are `flb_input_chunk_down`,
`flb_input_chunk_set_up_down` and `mk_channel_release`. The four provisional
`Unsafe` results are `mk_http_request_free_list`, `mk_mimetype_read_config`,
`mk_server_listen_init` and `mk_vhost_read`; none is presented as an upstream
defect. This card did not attribute individual moves.

The runs differ from the archive's in two settings, and neither explains the
result. The archive used a link map; the comparison run was given the same file,
but every unit it names lies in a library that was not selected, so it had no
effect. The selection was narrower. The published full-corpus baseline
(`contract/evaluations/eight-home/baseline.json`, measured at `556460e31`) shows
the same drift without either difference in selection: 1,079 `Safe` functions of
4,834, where the archive has 963.

CONF-07 did not meet this, because it compared its own base run with its own tip
run and never with the archive.

**Decision needed.** Either
1. measure a new full baseline at a chosen commit and let the matrix name it. It
   would carry the new section, and its verdict moves would need review; or
2. keep the archive as the dated record it is, and accept that the section first
   appears in the next baseline that is measured for another reason.

The second needs no extra run and changes no pinned verdict, and is this card's
recommendation. In neither case is the archive edited in place (constraint 21).

## 5. Proposed row text

Not applied; `full_conformance` stays false.

**R10**, `remaining_boundary` in `acceptance.json` and `acceptance_matrix.json`.
Old:

> The declared configuration is not yet recorded in the pinned artifacts (CONF-PINNED-ROUTE-CONFIGURATION-RECORD).

New:

> A pinned run records each declared configuration it used, with the digest of the command analysed, in its contracts sidecar (declared_configurations, QCore.PinnedConfigurationSelection.unrecorded_selection_iff). The archived Cycle 19 artifacts predate that record, and current main does not reproduce them (CONF-PINNED-ROUTE-CONFIGURATION-RECORD).

**W05**, `remaining_boundary` in `acceptance_matrix.json`. Old:

> recording the declaration in the artifacts is CONF-PINNED-ROUTE-CONFIGURATION-RECORD.

New:

> a pinned run now records the declaration it used, and a baseline that carries the record is what remains of CONF-PINNED-ROUTE-CONFIGURATION-RECORD.

## 6. Open

CONF-PINNED-ROUTE-CONFIGURATION-RECORD stays open, amended to the baseline
decision of section 4. No follow-up is retired or added.

## 7. Gate

Scoped gate at `2122bc91d` (`gate_scope.py --base 6db2669db`): 12 steps, all
exit 0. The commit that adds this table changes only this page.

| Step | Result |
|---|---|
| submodules, format, five Clippy steps | exit 0 |
| Lean 4.35.0 | exit 0; 2 modules, 1 audit file |
| Python suite | exit 0; 939 tests, 0 skipped |
| Rust suite | exit 0; 3,318 passed, 0 failed, 9 ignored |
| two probes | exit 0 |

Outside the gate, all exit 0: Clippy 1.100.0 on `qcore-audit` with
`--all-targets -- -D warnings` for Linux and `x86_64-pc-windows-msvc`, and the
Lean modules and audit file on 4.37.1. Not run: the full 185-unit pinned route,
and the full Lean audit set. Logs are under the worktree's `private/gate` and
`private/conf-rec`.
