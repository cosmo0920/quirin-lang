# FQ-27: LOOP-NULL-STORE-AFTER-RELEASE

Card FQ-27 of the rolling follow-up queue (Batch G; triaged by FT-4 row 39,
effort M, area gateway). Base `7990ad584`, implementation `4ad6fa0fd`.

**Increment.** A release and then a null store of the same name inside a loop
(`for (...) { k_free(p); p = NULL; }`) no longer accuses the next
iteration's release of a double release. `legacy_released_binding::release_status`
reads a release whose contract accepts null, made through a maybe-null binding
`p -> {site}`, with `RELEASED` stripped from the status, provided no path on
which `site` is `RELEASED` binds `p` to it. On those paths `p` is null and the
release does nothing. Lean parity is in `QCore.ReleasedBindingCorrelation`
(nine new audited theorems), and the new locked suite
`loop_null_store_after_release` holds the fixtures and controls.

## 1. Check before building

The follow-up was registered by BUILTIN-EXPECT-NULL-TEST (`1db8e7da1`,
2026-11-07). `git log 7990ad584 --grep LOOP-NULL-STORE-AFTER-RELEASE` finds
only that registration. On 2026-12-07, after the registration, `fdb042981`
added the released-binding correlation (`legacy_released_binding.rs`,
`QCore.ReleasedBindingCorrelation`). It refines the **non-null edge** of a
test: on `p != 0`, `RELEASED` is stripped when no `RELEASED` path binds `p`
to the site.

The follow-up's shapes were re-measured at base: the analyser at
`7990ad584`, through this card's suite with the change reverted
(`private/base-rows.log`).

| shape | base | follow-up text |
|---|---|---|
| `while (p != 0) { k_free(p); p = 0; }` | Safe | double release |
| `for (i = 0; i < 2; i++) { if (p != 0) { k_free(p); p = 0; } }` | Unsafe: one leak at the exit, no double release | double release and a leak |
| `k_free(p); p = 0; if (p != 0) k_free(p);` | Safe | Safe |
| `for (...) { k_free(p); p = 0; }` (no test) | Unsafe: double release and a leak | not stated |
| `do { k_free(p); p = 0; i++; } while (i < 2);` | Unsafe: double release | not stated |
| `for (...) { if (p != 0) { k_free(p); p = 0; } } k_free(p);` | Unsafe: double release at the trailing release | not stated |

`fdb042981` therefore discharged the tested shapes. A **release with no test
in front of it** still accused: the refinement runs only on a test's edge,
and an untested `k_free(p)` read the joined `LIVE | RELEASED` status whole.
The follow-up's title ("the loop accuses a double release") still held for
that shape. This card implements it.

The leak that remains in the follow-up's `for` form is not the null store's.
Section 4 shows it is the loop's zero-iteration exit.

## 2. Census

[`scripts/census.py`](scripts/census.py) scans the C source of every unit in
the prepared Fluent Bit `046accf6` compile database
(`private/fb-046accf6/fluent-bit-clang-production/compile_commands.json`,
1,222 `.c` units). It looks for a loop body (`for`, `while`, `do`, or a macro
loop named `*foreach*`) that calls a declared release `R(NAME)` with one
plain-name argument and, later in the same body, stores null into `NAME`.
The declared releases are the `extern fn`s of `providers/` whose first
parameter carries `resource_released(..)`, including those reached through
`contract inherit`: 189 of them. This is a source-text census and an
under-count: releases and loops that only exist after macro expansion are not
seen.

| | count |
|---|---:|
| sites | 202 |
| units with a site | 43 |
| null-accepting release (`nullable`) | 193 |
| non-null release (`nonnull`, outside this change) | 9 |
| loop kind: `while` / `for` / macro / `do` | 100 / 91 / 9 / 2 |

Callees: `flb_free` 85, `flb_sds_destroy` 51, `cfl_sds_destroy` 17, `rd_free`
15, `otlp_any_value_destroy` 7, `flb_ra_key_value_destroy` 5, and 14 others.
Most sites are under `src/opentelemetry` (70) and `plugins/in_elasticsearch`
(20). The rows are in [census.json](census.json).

Many of these sites re-acquire the name in each iteration. There the site is a
loop generation, and a summary generation is excluded from the reading. Only
the measurement (section 5) says which sites move.

## 3. What changed

- **`crates/qcore-c-gateway/src/legacy_released_binding.rs`.** Adds
  `release_strips(nullable, escape, may_be_null, refine_strips)`, the decision,
  and `RELEASE_VECTORS`, its 16-row table. Adds
  `release_status(state, source, pointer, site, status, nullable, escape)`.
  It returns `status & !RELEASED` only when all of these hold:
  - the binding is known, has identity derivation and has the single target
    `site`;
  - the action is a release, not an escape, under a contract that accepts
    null;
  - the binding may be null;
  - `strips_released` holds: the site is not a summary generation, no
    `(source, site)` pair is recorded, and the status carries `RELEASED` and
    some other bit.

  Otherwise it returns `status` unchanged. The module documentation states
  the case split.
- **`crates/qcore-c-gateway/src/legacy_transfer.rs`.** `resource_action` now
  reads each target's status through `release_status` before its checks. The
  loop iterates over a clone of the target set so that the binding stays
  available. Nothing else changes.

  The status written after the release is
  `(status & !(LIVE | CONTAINED)) | RELEASED`, which is the same with or
  without the strip. The post-transfer hook still re-marks every binding to
  the newly released site, because `newly_released` sees `LIVE | RELEASED`
  become `RELEASED`. The escape, retention, registry and taken-path refusals
  read the site rather than this status. **So the only effect of the change is
  to withdraw a `DoubleRelease` accusation. It adds no diagnostic and no
  `Safe` premise, and the abstract state after the release is unchanged.**
- **`proof/QCore/ReleasedBindingCorrelation.lean`.** Adds `releaseStrips`,
  `releaseAccuses`, `concreteDoubleRelease`, the theorems below and
  `releaseVectors`.
- **`proof/AuditReleasedBindingCorrelation.lean`.** Adds the nine new
  `#print axioms` lines.
- **`crates/qcore-c-gateway/tests/unit/legacy_released_binding.rs`.** Adds
  `release_vectors_match_lean_row_for_row`, which binds `RELEASE_VECTORS` to
  the Lean `releaseVectors` row by row and evaluates `release_strips` on each
  row. Adds `a_null_accepting_release_after_a_back_edge_store_reads_through_null`,
  which builds the loop-head join and checks the strip and each excluded case:
  a non-null contract, an escape, a binding that is never null, a recorded
  pair, an alias `q` with its own pair, a site released on every path, and a
  summary generation.
- **`crates/qcore-c-gateway/tests/loop_null_store_after_release.rs`.** New
  Clang-backed suite over the synthetic `k_*` surface
  (`resource_kinds_generic.qv`). Its 16 rows are pinned by
  `tests/locks/loop_null_store_after_release.verdicts.lock`.

No file under `crates/*/src` changed except the two above. No contract, lock
other than the new one, rule document or digest-pinned file changed. Neither
touched file appears in `docs/reports/libc-reading-site-evidence/bindings.json`.
The route has no `docs/agents/rules/<id>.md` of its own, because `fdb042981`
registered none, so no rule document is amended.

## 4. Theorems

New in `QCore.ReleasedBindingCorrelation`. A path is `PathFact`
(`bound`, `released`, `otherStatus`), and the join is `joinPaths`.
`concreteDoubleRelease paths` holds when some path has `bound && released`:
under a null-accepting contract, only such a path releases the object twice.

| theorem | statement |
|---|---|
| `release_accuses_every_reachable_double_release` | **Soundness.** If some reaching path double-releases, `releaseAccuses` holds for every contract nullability, action, binding nullness and summary flag. |
| `release_accusation_has_a_witness_path` | Take a null-accepting release, not an escape, through a maybe-null binding of a non-summary site that some path holds with another status. If it accuses, some reaching path double-releases. |
| `back_edge_null_store_is_not_accused` | The entry path `⟨bound, live⟩` joined with the back-edge path `⟨cleared, released⟩` is not accused. |
| `back_edge_without_store_is_accused` | Control: with the back-edge path still bound (no store), it is accused. |
| `non_nullable_release_keeps_released` | Fail-closed: a contract that refuses null reads `hasReleased` whole. |
| `escape_keeps_released` | Fail-closed: an escape reads it whole. |
| `non_null_binding_keeps_released` | Fail-closed: a binding that is never null reads it whole. |
| `summary_release_keeps_released` | Fail-closed: a summary generation reads it whole. |
| `release_vectors_hold` | The 16 rows of `releaseVectors` agree with `releaseStrips`. |

`lake env lean proof/AuditReleasedBindingCorrelation.lean` under
`gate_lean.py` reports only `propext` and `Quot.sound` (13 theorems in the
audit, 9 of them new). There is no `sorry`, no project axiom and no reserved
name. As constraint 28 states, the correspondence between the Lean model and
the Rust is kept by review and by the vector binding; it is not proved.

## 5. Fixtures, verdict movement and measurement

### Locked suite

`loop_null_store_after_release` has 16 rows, all new. The base column is the
base analyser over the same fixture text.

| row | base | tip |
|---|---|---|
| `while_tested_store` | Safe | Safe |
| `while_truth_store` (`p = (void *)0`) | Safe | Safe |
| `straight_line_store` | Safe | Safe |
| `for_guarded_store` (the follow-up's `for` form) | Unsafe: leak at exit | Unsafe: leak at exit |
| `for_untested_store` | Unsafe: double release and leak | **Unsafe: leak at exit** |
| `for_untested_store_then_release` | Unsafe: double release | **Safe** |
| `for_guarded_store_then_release` | Unsafe: double release | **Safe** |
| `do_untested_store` | Unsafe: double release | **Safe** |
| `do_guarded_store` | Safe | Safe |
| `for_no_store` (control) | Unsafe: double release and leak | the same |
| `do_no_store` (control) | Unsafe: double release | the same |
| `do_conditional_store` (`if (c) p = 0;`, control) | Unsafe: double release | the same |
| `do_alias_release` (`k_free(q); p = 0;`, control) | Unsafe: double release | the same |
| `for_store_then_alias_release` (`k_free(q)` after the loop, control) | Unsafe: double release | the same |
| `do_non_null_no_store` (`if (!p) return;`, control) | Unsafe: double release | the same |
| `do_non_null_contract_store` (`k_dlclose`, non-null contract, control) | Unknown: `UnknownAlias h`, non-null contract refusal | the same |

Four rows move from Unsafe to Safe, and one loses its double release and
stays Unsafe on its leak. Each move is this change, a withdrawn double
release. No control moved. The tests
`a_null_store_after_a_release_reaches_the_back_edge` and
`a_second_release_of_the_object_is_still_accused` assert these rows.

**The `for` forms' leak** is at the function's end (line 0). It is present
with or without the change. It disappears when a `k_free(p)` follows the loop
or when the same body is written as a `do … while (i < 2)` loop. It is
therefore the counted loop's zero-iteration exit (the exit edge is taken as
feasible before `0 < 2` is evaluated), not the null store. It is registered
as `COUNTED-LOOP-CONSTANT-FIRST-ITERATION`.

### Pinned expectations

`gateway_verdicts.py check --base 7990ad584` passes with 17 locks and 316
top-level gateway tests. The other suites with a release-then-store loop
fixture, `builtin_expect_null_test` (5 passed, 1 ignored) and
`parenthesised_callee` (23 passed), pass unchanged. Every other suite is run
by the scoped gate (section 7).

### Fluent Bit measurement

Prediction, written before the runs. Section 3 shows the change can only
withdraw `DoubleRelease`. So on the opt-in `current` route over Fluent Bit
`046accf6` (FQ-12's route and prepared inputs), a row can move only if it
carries a double-release leaf at a null-accepting release through a maybe-null
binding. Such a row moves from Unsafe to Safe, or stays Unknown or Unsafe with
one leaf fewer. No Safe, Pending or Unknown row gets worse, and no new leaf
appears.

The runs are FQ-12's [run.sh](scripts/run.sh) and
[opt-in-current.sh](scripts/opt-in-current.sh) with this card's paths. Each
side is a `git archive` of its revision (base `7990ad584`, tip `4ad6fa0fd`)
with its own `cargo build --release -p qcore-audit --bin quirin-audit`.
Totals, moved rows and changed rows come from FQ-12's
[totals.py](scripts/totals.py), [moved.py](scripts/moved.py) and
[changed_rows.py](scripts/changed_rows.py), copied unchanged.

Result ([evidence/](evidence/)). Raw reports are in this worktree's
`private/measure/run-{base,tip}/` and are not committed.

| side | tree | binary sha256 | started / finished (UTC, 2026-12-14) | exit | Safe / Pending / Unknown / Unsafe | access rows / alone / leaves | report sha256 |
|---|---|---|---|---:|---|---|---|
| base | `7990ad584` | `65565ab1…` | 12:55:18 / 14:47:35 | 0 | 1,171 / 7 / 3,605 / 21 | 2,068 / 225 / 8,700 | `e44cb23e…` |
| tip | `4ad6fa0fd` | `bc377936…` | 12:55:18 / 14:47:28 | 0 | 1,171 / 7 / 3,605 / 21 | 2,068 / 225 / 8,700 | `950c7849…` |

**No row moved and no row changed.**
[moved-rows-base-tip.jsonl](evidence/moved-rows-base-tip.jsonl) is
`{"moves": {}}`, and
[changed-rows-base-tip.txt](evidence/changed-rows-base-tip.txt) is empty.
Both reports have the same 4,804 function rows, and each row has the same
status and diagnostics on both sides. Only two identity-bearing fields differ:
`plugin_links` (55 rows) and `reading_site_evidence` (23 rows), plus the
build identities in `hypothesis_context`. Each side reports exactly one
`double_release` leaf, `decode_statsd_message` at `cmt_decode_statsd.c:490`.
That is straight-line code with no loop and no null store, the census does
not list it, and it stays.

So the prediction holds with no movement. Of the 202 census sites, none
reaches the reading in an accusing position on this route: no other row
carries a double-release leaf at base. The change is a precision fix that is
justified by the fixtures and theorems, and it has no measured effect on
Fluent Bit `046accf6`. Pinned-route parity (`quirin-audit measure
--declared`) was not run; the card measured on the opt-in route FQ-12 used.

## 6. What stays open

- `LOOP-NULL-STORE-AFTER-RELEASE` is retired in
  [integration-amendments.json](integration-amendments.json).
- `COUNTED-LOOP-CONSTANT-FIRST-ITERATION` (registered): the zero-iteration
  exit leak above.
- `LOOP-NULL-STORE-ESCAPE` (registered): `release_strips` excludes an escape.
  A probe outside the committed suite used an inline `k_take` contract with
  `resource_consumed(p, nullable)`. In it,
  `do { k_take(p); p = 0; i++; } while (i < 2);` reports a custody conflict at
  the consumption and a leak at the exit, the same as the control without the
  store. The straight-line `k_take(p);` is Safe. The case was not sized on the
  runs.

## 7. Findings

- The follow-up's premise was half stale. `fdb042981`'s non-null edge
  refinement had already decided both tested shapes. What still accused was
  the untested release, and the follow-up's remaining leak was not the null
  store's.
- The change can only withdraw `DoubleRelease`, so it cannot move a row to a
  worse status. A row can move only from Unsafe to Safe, or to Unknown when
  another leaf remains. On Fluent Bit `046accf6` it moves nothing: the run
  has a single double-release leaf, and that leaf is not in a loop.

## 8. Files likely to conflict

`crates/qcore-c-gateway/src/legacy_transfer.rs` (one hunk in
`resource_action`), `crates/qcore-c-gateway/src/legacy_released_binding.rs`,
`proof/QCore/ReleasedBindingCorrelation.lean` and
`proof/AuditReleasedBindingCorrelation.lean`. The generated files
(`docs/reports/INDEX.md`, `proof/QCore.lean`) are regenerated by the
integrator.

## 9. Gate

The scoped gate ran on `4be1b3c4e` (the implementation plus this report), as
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 7990ad584
--out private/gate`, and exited 0 with 8 steps passed. The log is
`private/gate.log` and the summary is `private/gate/gate.json` in the
worktree.

| step | command | exit | result |
|---|---|---:|---|
| submodules | `git submodule status --recursive` | 0 | 1 submodule |
| fmt | `cargo fmt --all -- --check` | 0 | |
| clippy | `cargo clippy --all-targets -- -D warnings` | 0 | |
| lean | `gate_lean.py --module QCore.ReleasedBindingCorrelation --audit AuditReleasedBindingCorrelation.lean` | 0 | 1 audit |
| python | `python3 -m unittest discover -s scripts/tests` | 0 | 933 tests |
| rust-suite | `run_test_binaries.py` | 0 | 771 units, 11,184 passed, 0 failed, 25 ignored (18,175 s, most of it waiting in the shared queue) |
| probes | `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |

Run separately:

| command | exit | result |
|---|---:|---|
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 660 Lean audits passed |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --all-targets -- -D warnings` | 0 | |
| `cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` | 0 | |
| `python3 scripts/gateway_verdicts.py check --base 7990ad584` | 0 | 17 locks, 316 top-level gateway tests |
| `cargo test -p qcore-c-gateway --lib released_binding` | 0 | 4 passed |
| `cargo test -p qcore-c-gateway --test builtin_expect_null_test --test parenthesised_callee --test loop_null_store_after_release` | 0 | 5 passed (1 ignored), 23 passed, 4 passed |
| LLP64 fixture scan over the changed tests | 0 | 0 counted |
| `python3 scripts/apply_amendments.py <amendments> --check` | 0 | |
| `python3 scripts/check_report_hygiene.py` | 0 | |
