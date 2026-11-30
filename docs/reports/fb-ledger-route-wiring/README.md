# FB-LEDGER-ROUTE-WIRING: a declared route for rule 92

Card FB-LEDGER-ROUTE-WIRING, 2026-11-29, the follow-up FB-BACKLOG-ACCOUNTING
(r82) registered. USER DECISION 2026-11-29: launch this card. Base
`0da0e95c9` (integrate/r101), with r102 (`dcc3dbd8d`, FB-MBL path budget)
and r103 (`84780ab6a`, FB-LEDGER-LOOP-SITES) merged on the card branch
(`1c3fcf154`, `305bc1c14`). Commits: prediction `fb4a4a912` (with the
probe), semantic `381c4cef8` (the measured tip), records after.

## 1. Merges

* `dcc3dbd8d`: one conflict, `docs/reports/README.md`'s generated report
  count; resolved by rerunning `scripts/build_docs_index.py`.
* `84780ab6a`: generated conflicts in `docs/agents/README.md` (rule 92's
  router row) and `docs/reports/README.md`, resolved by rerunning
  `gen_rule_docs.py`, `gen_lean_roots.py` and `build_docs_index.py`; rule
  92's text and the ledger tests merged without conflict, both sides kept.
  One source conflict, `crates/qcore-c-gateway/src/typed_source.rs`'s module
  declarations (r102's `budget`, r103's `list_iteration`): both kept, one
  after the other. The merged tree builds and every ledger test passes
  (section 6).

## 2. Probe

Recorded in [PREDICTION.md](PREDICTION.md) before any change:

* Every non-custody property is selected by an environment variable naming
  its output (`QCORE_BOUNDS_PROPERTY`, `QCORE_NULL_PROPERTY`,
  `QCORE_LOOP_MEASURE_PROPERTY` with `QCORE_LIST_FINITENESS_PREMISES`,
  `QCORE_OUTER_PROJECTION`), written once in the route's `finish`.
* No route reached rule 92: nothing outside `ledger_transition.rs`,
  `ledger_loop.rs` and their unit tests named the checker, and the
  `mem_buf_limit` step readings lived only in the unit-test module.
* No partial wiring and nothing stale: STATUS said rule 92 is reported by
  no route, true at the base; the matrix entry's discharge is current.
* The pinned source has exactly four functions writing `fs_chunks_size` or
  `fs_backlog_chunks_size` directly.

## 3. The route

* **Declaration** (`contract/profiles/fluent-bit/ledgers.json`, schema
  `quirin-ledger-declarations/1`, parsed total-or-reject by
  `ledger_route::parse_declarations`): the two ledgers (field, type
  `unsigned long`, maximum `18446744073709551615`; the backlog paired with
  `mk_list_add` / `mk_list_del`) and six sites, each with its reading,
  records, `sizeof` types, signature and call vocabulary, getter-body unit
  and, for `flb_input_chunk_set_limits` only, the path budget 525 that
  rule 92's tests prove exact (a qcore-audit unit test pins that no other
  site is budgeted). The profile digest covers `profile.json` only, so the
  new file changes no existing row's assumptions.
* **Selection**: `QCORE_LEDGER_PROPERTY=<out.jsonl>`. After the current
  route's `finish` (both the plain and the checkpoint paths, so every
  `--selection` route too), `ledger_selection::write_selection` reads each
  site from every configuration of its unit in the run's selection, with
  the getter-body units' configurations from the route's whole compile
  database. A site configuration is certified only when every combination
  of body configurations certifies the same reading. Unset, the function
  returns before reading anything.
* **Readings** (`qcore_c_gateway::ledger_route::read_site`): `transitions`
  (`import_ledger_functions[_budgeted]` then `check_ledger_transitions`),
  `list_iteration` (`import_ledger_iteration` then
  `check_ledger_iteration`), `mem_buf_protect` and `mem_buf_resume` (the
  unit tests' protect and resume row readings, copied into production and
  checked against `QCore.MemBufLimitBound`'s tables row for row and
  against `protectPausesMem` / `resumes`).
* **Rows**: one per site configuration, with the verdict contract:
  artifact (revision, file, function, raw SHA-256, configuration
  directory and command digest), property `ledger-transition.v1`,
  semantic profile, scope, bounds (path budget, the loop reading),
  assumptions, evidence version (model `rule92-ledger-route.v1`, gateway
  version, declaration digest), and the reading or the exact refusal. A
  summary (`<out>.summary.json`) counts verdicts and names every certified
  site configuration.

## 4. What `Safe` means

`Safe` exactly when the reading is certified, `Unknown` with rule 92's
exact refusal otherwise, never `Pending` or `Unsafe` (`QCore.LedgerRoute`).
It is per function and configuration, conditional on the row's
`assumptions`:

* `transitions` / `list_iteration`: every ledger write on every path (every
  region path) is one of rule 92's four saturating transitions, paired per
  path (per iteration) with the declared list operations, and the loop
  changes the ledger at most once. Assumptions P-LEDGER-EXCLUSIVE,
  P-LEDGER-CALLEES, P-LEDGER-ABI, trust boundary 28, and for the loop
  P-ILI-BODY (checked).
* `mem_buf_protect` / `mem_buf_resume`: the function's paths give the
  protect or resume step table row for row. Assumptions: all ten P-MBL
  premises and trust boundary 28.

Each row also lists what it does **not** claim: conservation, the clamps'
unreachability (P-LEDGER-PHYSICAL), P-LEDGER-RECOMPUTED-CHARGE,
P-LEDGER-STORE-TYPE, and the `mem_buf_limit` bound itself, whose append
step has no checked reading (FB-MBL-APPEND-REGION-IMPORT). A clamp arm is
named, never a defect. Publishing the reading as premise-conditioned `Safe`
follows the null property's conditional `Safe`; fail-closed settled every
other choice, so no user decision was needed.

## 5. Lean

`QCore.LedgerRoute` (`proof/AuditLedgerRoute.lean`): `safe_iff_certified`,
`never_unsafe`, `never_pending`, `refused_unknown`, `verdict_vectors` (the
Rust mapping); `combine`, `combine_nil`, `combine_certified`,
`combine_refused_of_mem`, `combine_disagree` (the getter-body
configurations); `join_safe_iff`, `joinAll_safe_iff`,
`joinAll_never_unsafe`, `joinAll_unknown_of_refused` (composition over a
run's rows by §L21.2's join). No `sorry`, no project axiom.

## 6. Tests

* `qcore-c-gateway` `ledger_route::tests` (six): the verdict mapping; a
  declaration is total or rejected (schema, unknown field, undeclared or
  missing ledger, a ledger on a step reading, a duplicate site, a budget on
  the list iteration or out of range); the helper certified and its
  wrapping mutant refused with rule 92's text, and the base refusal without
  the getter body; r103's pinned iteration certified and its `break`-less
  mutant refused; the verbatim `mem_buf_limit` bodies certified (protect 8
  paths, set_limits 525) with the 64-path refusal unbudgeted and two
  mutation controls refused; the step tables agree with their model
  functions.
* `qcore-audit` `ledger_selection::tests` (three): the Fluent Bit
  declaration parses and budgets only `set_limits` at 525; unselected, the
  property does nothing; a refused row is `Unknown` and carries the seven
  contract fields.

## 7. Measurement

Base `0da0e95c9` against tip `381c4cef8`, each from its own `git archive`
tree and release `quirin-audit`, over this host's `046accf6` preparation
(read only), every run through `gate_slot.py audit`
([scripts/](scripts/): `run.sh`, `launch.sh`, `opt-in-current.sh` and
`system.sh` with a ledger switch, `totals.py`, `moved.py`,
`changed_rows.py`, `cmp_props.py`). Raw outputs are in this worktree's
`private/m/`; digests and the run table in
[artifacts/measurement.json](artifacts/measurement.json).

| Route | Base S/P/U/Unsafe | Tip off | Tip on | Status moves | Rows with changed leaves |
|---|---|---|---|---|---|
| opt-in current (`--monkey-linked`) | 1,223 / 2 / 3,572 / 7 | same | same | 0 | 0 |
| fluent-bit-system | 126 / 0 / 318 / 4 | same | same | 0 | 0 |

* Tip off against tip on: the custody report is byte-identical on both
  routes (same SHA-256), and every other artifact (contracts, components,
  chunk contracts, source effects, Monkey source; the system route's 454
  null rows and outer projection) is identical once `cmp_props.py`
  normalises the side-tree path and the hypothesis contexts' run identity.
  With the property off no ledger file is written.
* Base against tip: no row moves and no leaf changes; the documents differ
  only in run identity (analyzer revision, checker package digest,
  contract-bundle digest, hypothesis evidence versions).
* So the prediction's `none` on every route held: no Unknown->Safe move to
  justify.

**Ledger rows** (the new output; [artifacts/](artifacts/) holds both
files and summaries):

| Route | Site configurations | Safe | Unknown |
|---|---|---|---|
| fluent-bit-system | 10 | 10 | 0 |
| opt-in current | 10 | 8 | 2 |

Certified functions (each `flb_input_chunk.c` site has two configurations,
the static and shared library objects; `sb.c` has one):

* `flb_input_chunk_output_size_subtract`: 3 paths, `UnderflowClamp`,
  `UnderflowClamp`, `Discharge`;
* `input_chunk_output_size_add`: 3 paths, `OverflowClamp`,
  `OverflowClamp`, `Charge`;
* `sb_append_chunk_to_segregated_backlog` (system only): 4 paths, the
  charge and its two clamps each paired with `mk_list_add`, and the
  allocation-failure path with neither;
* `sb_remove_chunk_from_segregated_backlog` (system only): 7 region paths
  (6 leaving), outcomes `[[], [UnderflowClamp], [Discharge]]`;
* `flb_input_chunk_protect`: 8 paths, `protect_vectors` row for row;
* `flb_input_chunk_set_limits`: 525 paths under its budget,
  `resume_vectors` row for row.

The two opt-in Unknown rows are both `sb.c` sites, refused with "ledger
site unit `plugins/in_storage_backlog/sb.c` has no configuration in the
run's selection": the profile's `audit.json` selection does not hold
`sb.c`, and the route reads only the run's units.

**Against the prediction**: the custody, null and bounds prediction held.
Two ledger predictions missed: `sb_append_chunk_to_segregated_backlog` is
certified on the real unit (its `flb_errno()` argument is one call operand
with nothing unsequenced beside it, so route T reads it), and `sb.c` is not
in the opt-in selection, so its two sites are Unknown there. Every
certified row is a reading rule 92's tests already certify on the verbatim
text, now taken from the real units.

**Discarded attempts** (kept in `private/m/failed/`): the first tip opt-in
pair was admitted together and raced on the shared side tree's checker
install (exit 1, QI014), so the two were rerun one after the other; the
second "on" run did not select the property because `opt-in-current.sh`'s
`set --` reset its fifth argument (an extra off run with identical rows),
fixed by reading the argument first.

The pinned routes (`quirin-audit measure --declared`) cannot run on this
host (the measure plugin is not on the plugin path and the pinned inputs are
absent); no pinned figure is claimed.

## 8. Gate

`python3 scripts/gate_scope.py --base 0da0e95c9 --out private/gate` through
`private/toolchain/env.sh` on `381c4cef8` exited **1** on the Python suite:

* submodules 0, fmt 0, clippy 0 (`--all-targets -D warnings`);
* rust-suite 0: 731 units, 10,597 passed, 0 failed, 24 ignored;
* both reevaluation probes 0; Lean 0 (`check_lean_audits.py`, 555 audits);
* Python suite 1: 834 tests, 3 failures:
  * `test_build_matrix_sections ... test_each_derived_dimension_matches_the_section_it_counts`
    (`dimensions.named_followups` 1166 against 1168): **fails at base**
    `0da0e95c9` too (run in the base side tree), not this card's;
  * `test_gate_scope_census ... test_every_directory_literal_is_declared`:
    this card's test named the profile directory; fixed in `3633d5889` (it
    names the declaration file);
  * `test_report_hygiene ... test_real_repository_passes_hygiene_and_index_checks`:
    the report index, regenerated in the records commit.

  After the fixes the two card failures pass
  (`python3 -m unittest scripts.tests.test_report_hygiene
  scripts.tests.test_gate_scope_census`: 10 tests OK). Logs:
  `private/gate/` (`gate.json`, `python.log`, `rust-suite/summary.json`).

LLP64 scan of the changed test files: exit 0 (0 counted, 8 found).

## 9. Hook points

* `crates/qcore-c-gateway/src/lib.rs`: one `pub mod ledger_route;` line.
* `crates/qcore-audit/src/lib.rs`: one `pub mod ledger_selection;` line.
* `crates/qcore-audit/src/current_route.rs`: one call after each of the two
  `audit.finish(...)` sites, and the helper `write_ledger_selection`.
* `docs/agents/rules/92.md`: summary sentence and the amendment paragraph.
* New: `contract/profiles/fluent-bit/ledgers.json`, `ledger_route.rs`,
  `tests/unit/ledger_route.rs`, `ledger_selection.rs`,
  `proof/QCore/LedgerRoute.lean`, `proof/AuditLedgerRoute.lean`.

## 10. Follow-ons

* The `mem_buf_limit` row readings now exist twice: in `ledger_route.rs`
  and in `ledger_transition::tests::mem_buf_limit`. The tests could call the
  production readings; left alone here to keep sibling cards' test files
  untouched.
* `sb.c` is outside the profile's `audit.json` selection, so the opt-in
  current route reports its two sites as refused; selecting it is a profile
  decision, not this card's.
* `input_chunk_append_raw` (the bound's third step) is not declared: it has
  no checked reading (FB-MBL-APPEND-REGION-IMPORT).
* Only the current route (and its `--selection` routes) runs the property;
  the no-build and pinned routes do not.

## Increment

See `increment_paragraph` in
[integration-amendments.json](integration-amendments.json).
