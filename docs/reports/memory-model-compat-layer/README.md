# MEMORY-MODEL-COMPAT-LAYER

USER DECISION 2026-12-01: "We need to fix the failures ASAP." and "we must
provide a compatibility layer to absorb that kind of issue. So, we need to
have a fragment to absorb the differences of memory model: LP64 vs LLP64."

An urgent hotfix for the Windows CI failures on main at r107 (`e578b8b21`).
Windows CI uses `x86_64-pc-windows-msvc`, an LLP64 target. Base `e578b8b21`,
prediction `1e2d0dbbe`, change `ca65207a0`. The change touches only tests,
the test runner, the LLP64 fixture scan and records. No `src/` file of any
crate changes, nor any provider, rule or Lean module.

## Causes, confirmed against the code

The integrator's reading of the CI log was correct for group 1's symptom.
The cause of each group differs from that reading.

| Group | Integrator's reading | Confirmed cause |
|---|---|---|
| 1. `built a unit no test target names: qcore-e2e-contracts::lib::qcore_e2e_contracts` | the crate's library has no `test = false` | It already has `test = false` and `doctest = false`. Only Windows CI runs `run_test_binaries.py --batch-size 32`. A batch passes `--lib` explicitly, and cargo builds and runs an explicitly selected library even under `test = false` (checked on a two-crate scratch workspace). `test_targets` did not expect that unit. |
| 2. Seven `ledger_transition` tests: `unresolved scalar result typedef` | glibc typedef chains in the pinned text | The pinned prelude already spells `size_t` as `__SIZE_TYPE__`. Under the MSVC target, Clang declares an implicit builtin `size_t` typedef (`isImplicit`) beside the fixture's. `typed_source::normalize_result_type` finds two `TypedefDecl`s named `size_t` and refuses, fail-closed. The seven tests are the ones that import a function returning `size_t`: `set_limits`, or the synthetic MBL `set_limits`. |
| 3. `cross_unit_elements_released`: lines 21 to 24 reported as 16 to 19 | a cfg-branched prelude | The prelude has no cfg branch. It includes `<stddef.h>`, and Clang's own `<stddef.h>` is target-branched: `max_align_t` is a 6-line struct on LP64 Linux and `typedef double max_align_t;` under MSVC. The analysis numbers the lines of the plain (`-E -P`) preprocessed text, so every later line moves up by 5. With `clang -E -P`, the marker line is 21 on Linux and 16 under MSVC. |

## The fragment: `crates/qcore-c-gateway/tests/support/memory_model.rs`

- **`model_types!(...)`.** Import it with `use memory_model::model_types;`.
  It takes `size_t`, `ssize_t`, `ptrdiff_t`, `off_t`, `uint64_t`, `int64_t`,
  `enum NAME` and `offsetof`, and emits each as exactly one line:
  - the sizes as `__SIZE_TYPE__` and `__PTRDIFF_TYPE__`;
  - the 64-bit types as `long long`;
  - `enum NAME` as `typedef unsigned int NAME;`;
  - `offsetof` as Clang's `__builtin_offsetof`, so no header is needed.

  The text is byte-identical on every model and contains no cfg branch.
- **`Model::{Lp64, Llp64}`.** `size_type()` and `ptrdiff_type()` give
  Clang's spellings for signature constraints. `Model::HOST` is the only
  host branch, and it is in Rust.
- **`FB_046ACCF6_TARGET` and `recorded_target(record)`.** These read the
  sibling record `tests/fixtures/fb_046accf6/TARGET` (`x86_64-pc-linux-gnu`).
  The record must be exactly one word on one line (a CRLF end is accepted).
  Anything else refuses, so a damaged record cannot read as "no target".
- **`under_fb_046accf6_target(unit)`**, in `tests/unit/ledger_transition.rs`,
  parses the record with the existing closed vocabulary
  (`CTargetTriple::parse`). It asserts that the data model is LP64 and pushes
  `CFrontendFlag::Target`. The gateway admits an explicit target only under
  LP64 (`CTargetIdentity::admit`), and Clang must accept it. Otherwise the
  import fails and the test panics: it never falls back to the host's target.
  A pinned text with no record is not read through this helper. The scan's
  `pinned-target` hazard flags such a reader.

`host_abi.rs`'s `size_t_declaration!` stays as it is. It serves the lexical
ABI reader, which does not expand `__SIZE_TYPE__`.

`scripts/target_record.py` checks that the record is right. It asks the
pinned production build's own compiler, with its own target selections
(none), for its effective triple. For `src/flb_input_chunk.c` and
`plugins/in_storage_backlog/sb.c`, the answer is `x86_64-pc-linux-gnu`
(`/usr/lib/llvm-21/bin/clang`), which matches the record, exit 0.

## Tests migrated

- **`tests/cross_unit_elements_released.rs`.** `PRELUDE` drops
  `#include <stddef.h>` for `model_types!(offsetof)`. The new helper
  `body_line(k)` computes the line the analysis gives to the body's `k`-th
  line. It places a marker declaration where the body goes and finds where
  the marker lands in the gateway's own preprocessed text (once per process).
  The tip's prelude puts the marker on line 11 under both targets. Line
  numbers are no longer written as constants in:
  - `mark_leafless.rs` (`reason()`);
  - `forget_published.rs` (`release_after_escape()`, `use_after_drain(k)`;
    `expected` now returns owned rows);
  - `forget_marked_use.rs` (`refused(.., body_line(k))`,
    `release_after_escape()`, `custody_conflict()`).
- **`tests/unit/ledger_transition.rs`:**
  - `SIZE_T` comes from `Model::HOST`, and `FB_SIZE_T` is LP64's spelling.
  - In `mem_buf_limit`, every unit (the MBL reduction and the pinned bodies)
    is read under the recorded target, with `SIZE_T = FB_SIZE_T`. The `MBL`
    and pinned `PRELUDE` typedefs come from `model_types!`.
  - The pinned `PRELUDE` is now the only copy.
- **`tests/unit/ledger_log_order.rs`.** It reads that `PRELUDE`. Its pinned
  imports (`import_pinned_at_base`, `import_pinned_ordered`,
  `import_set_limits_budgeted`, with the `flb_input_name` body unit) go
  through `pinned_unit` under the recorded target, with `FB_SIZE_T`.
- **`tests/unit/ledger_loop_sites.rs`.** Every unit (the pinned
  `sb_remove_chunk.c` and its reductions) is read under the recorded target,
  with the prelude's `size_t` from `model_types!`. No test there failed on
  Windows. The change keeps every reader of pinned text on its target, which
  the scan now enforces.

A census of the gateway tests for other written line numbers next to a
target-branched prelude walked each test binary's `#[path]` family for
`#include <` or a host cfg plus a written line. At base, it finds only the
`cross_unit_elements_released` family. Its two other hits share no cause:
`e01_raw_cond.rs`'s `#line 42` is a directive under test, and
`legacy_relational_summary.rs`'s `line: 1` is a struct field.

## Group 1: the runner

`test_targets` now adds every selected member's untested library unit to
the expected set whenever it passes `--lib`. A new unit test,
`test_an_explicit_lib_filter_expects_untested_libraries_too`, covers this;
`test_run_test_binaries` runs 25 tests, all OK. Keeping `test = false` and
fixing the runner is consistent with the other crates: none registers a
test binary for a library with no tests. It also adds no test target to the
non-batched suite, so the read-census floor (GATE-SCOPE-READ-CENSUS-FLOOR)
is untouched.

## The scan: `llp64_fixture_scan.py`

The scan gains two counted hazards:

- **`line-pin`.** A line number written into an expected diagnostic
  (`_line: N`, `at line N`, `line N`, but not `#line`). It is counted when
  the test's `#[path]` family's fixture text includes a header or branches on
  a host cfg.
- **`pinned-target`.** A test `include_str!`s a file on the reviewed
  `PINNED_VERBATIM` list without calling that record's target reader, or the
  record is missing.

The listed files are exempt from the spelling hazards, because their bytes
are their identity. The scan cannot see a line computed by a helper (for
example `refused("x", 24)`), so it lists hazards and is not a proof. At
base it counts 6 hazards (3 `line-pin` in the cross-unit family, 3
`pinned-target`), exit 1. At the tip it counts 0, exit 0.
`docs/development/windows-types.md` routes the fragment and the new
hazards. Gateway rules 11q and 12u are unchanged, because their text does
not change.

## Windows reproduction

Windows CI cannot be run from this host. Windows is simulated by pointing
`QCORE_CLANG` at a wrapper that adds `--target=x86_64-pc-windows-msvc`,
which is round 2's method. Each test binary was built once at base and once
at the tip. Logs are in `private/repro-base/` and `private/repro-tip/`.

| Group | Test | LP64 base | LP64 tip | LLP64 sim, base | LLP64 sim, tip |
|---|---|---|---|---|---|
| 1 | batched runner, `--packages qcore-e2e-contracts,qcore-gateway-rule-api --batch-size 32 --jobs 1` | exit 101, CI's error | exit 0, 2 units, 19 passed | (host-independent) | (host-independent) |
| 2 | `log_order::set_limits_gets_past_the_log_arguments_to_the_path_bound` | ok | ok | FAILED, unresolved scalar result typedef | ok |
| 2 | `log_order::set_limits_reads_whole_under_a_budget_and_matches_resume_vectors_row_for_row` | ok | ok | FAILED, same | ok |
| 2 | `log_order::a_mutated_whole_set_limits_reads_other_rows` | ok | ok | FAILED, same | ok |
| 2 | `log_order::probe_route_t_refuses_every_real_log_site_at_base` | ok | ok | FAILED (simulation artifact, below) | FAILED (same artifact) |
| 2 | `mem_buf_limit::pinned::route_t_refuses_each_pinned_body_whole_by_name` | ok | ok | FAILED, unresolved scalar result typedef | ok |
| 2 | `mem_buf_limit::pinned::behind_the_log_arguments_set_limits_meets_the_path_bound_and_protect_reads_whole` | ok | ok | FAILED, same | ok |
| 2 | `mem_buf_limit::set_limits_snapshots_the_total_and_resumes_only_below_the_limit` | ok | ok | FAILED, same | ok |
| 3 | `mark_leafless::both_orders_of_a_leafless_mark_decide_the_same` | ok | ok | FAILED, lines 16+ | ok |
| 3 | `forget_published::forget_published_rows_in_both_orders` | ok | ok | FAILED, lines 16+ | ok |
| 3 | `forget_marked_use::forget_marked_use_rows` | ok | ok | FAILED, lines 16+ | ok |

Totals for the `ledger_transition` filter (33 tests): LP64 33/0 at base and
at the tip. Under the simulation, 6/27 at base and 21/12 at the tip. For
`cross_unit_elements_released` (11 tests): LP64 11/0 at base and at the
tip. Under the simulation, 8/3 at base and 11/0 at the tip.

**What the simulation cannot reproduce.** The simulation cannot flip
`cfg!(windows)`, so `Model::HOST` (formerly the cfg-branched `SIZE_T`)
stays LP64's `unsigned long` while the simulated Clang says
`unsigned long long`. The 12 tip failures, and 21 of the 27 base failures,
are tests that read host-target synthetic fixtures. `probe_route_t...` is
counted in both. They fail only in the
simulation, with `callback parameter type outside selected Unix profile` or
`ledger type other than the declared ledger type`. On Windows CI these tests
pass, because there `SIZE_T` is the MSVC spelling. `probe_route_t...` is
one of them. Under the simulation it stops at its host-target helper
fixtures before it reaches the pinned bodies. On CI it reached the pinned
`set_limits` and failed there. That pinned import is the same path the six
tests above exercise, and it passes at the tip. So this report does not
claim a Windows pass for `probe_route_t...`, or for any test. Only Windows
CI on main can confirm the fix.

**Prelude line count.** With `clang -E -P` of each prelude plus a marker,
the marker lands on these lines:

| Prelude | LP64 | MSVC |
|---|---|---|
| base (`<stddef.h>`) | 21 | 16 |
| tip (`model_types!(offsetof)`) | 11 | 11 |

The tip prelude has 18 source lines, the same as the base prelude.

## No verdict change

No product source changed. `git diff --stat e578b8b21 ca65207a0` touches only
`crates/qcore-c-gateway/tests/`, `scripts/`, and `docs/`. The opt-in current
and fluent-bit-system runs, base against tip (`scripts/run.sh`), are recorded
under [Measurement](#measurement).

## Measurement

Base `e578b8b21` against tip `ca65207a0`, each run from its own
`git archive` tree with its own release `quirin-audit` (`scripts/run.sh`;
build, checkers and runs all exit 0). Inputs are this host's `046accf6`
preparation. As predicted, no row moved. Comparisons are in
`artifacts/measurement-{system,optin}.txt`.

| Route | Function rows (base / tip) | Status totals (both sides) | Units | Status moves |
|---|---|---|---|---|
| fluent-bit-system | 234 / 234 | 63 Safe, 2 Unsafe, 169 Unknown | 8, 0 unit moves | 0 |
| opt-in current `--monkey-linked` | 4,740 / 4,740 | 1,201 Safe, 7 Unsafe, 2 Pending, 3,530 Unknown | 180, 0 unit moves | 0 |

The system null summary is byte-identical. A field-by-field comparison
blanks the identity digests (`evidence_version`,
`hypothesis_context.build_identity` and `assumptions`). After that, the only
remaining differences come from each side tree's own location:

- **System route.** The `review_holds[].module` paths name `side-base`
  versus `side-tip` (4 fields in 2 rows).
- **Opt-in route** (69 rows):
  - the plugin package digests built in each side tree;
  - `reading_site_evidence` ids and environment digests;
  - byte offsets, which shift by the one-character difference between the
    two tree paths.

No status, leaf or diagnostic field differs. The pinned routes
(`quirin-audit measure --declared`) were not run, because they cannot run on
this host.

## Gate

Scoped gate (`gate_scope.py --base e578b8b21`, through `gate_slot.py`) on
`eb8602eee`, which has the same code as `ca65207a0` plus the records: all 7
steps exit 0.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy `--all-targets -D warnings` | 0 | |
| Rust suite | 0 | 731 units, 10,609 passed, 0 failed, 24 ignored |
| `reevaluation_probe` | 0 | |
| `reevaluation_followup` | 0 | |
| Python suite | 0 | 835 tests |

Lean was not in scope (`lean: none`), and no Lean module changed. The
provider gate does not apply, because `providers/` is unchanged. The log is
in `private/gate/` (`gate.json`).

Other checks:

- The LLP64 scan over `git diff --name-only e578b8b21...HEAD -- '*tests*'`:
  0 counted, 3 found (not counted), exit 0.
- `check_report_hygiene.py`: passed.
- `apply_amendments.py --check --profiles-base e578b8b21`: exit 0.
- `gen_rule_docs.py` and `gen_lean_roots.py`: no change.
- `build_docs_index.py`: regenerated.

## Follow-ups

- Amended: `WINDOWS-BATCHED-SUITE-FIRST-RUN`. The first Windows run of the
  batched runner failed one plan check, which this card fixes. Its totals
  were not compared with Linux here.
- None registered. All three groups are fixed. An observation, not opened as
  work: route T refuses a typedef'd `size_t` result under an MSVC default
  target, because of the implicit builtin typedef. That is fail-closed, and
  readers keep their LP64 premise (rules 11q and 11y). Revisit it with
  `SUP02-MSVC-LLP64-WINDOWS-RUN` if a native Windows target is ever admitted.
