# CALL-BOUNDARY-ACCEPTANCE-HARNESS: fixtures and a recorded run

USER DECISION 2026-12-03: "launch #1 and #2 cards after r121 lands"; this is
#2, order 1 in [CALL-BOUNDARY-RELATION-DESIGN](../call-boundary-relation-design/README.md)'s
plan. Base main `28c7684c6` (integrate/r121). Source: the
[design](../../development/call-boundary-relation.md#acceptance-harness) and
the [ATS2 review](../../reviews/ats2-composable-contracts-2026-12-01/README.md),
acceptance cases 1 and 2. The card measures; it changes no analyser crate,
rule, contract, provider or Lean definition, and takes no rule id.

## What the card adds

* **Fixtures** under `contract/acceptance/call-boundary/fixtures/`: 44 C
  units, one `caller` each, in two case directories.
  * `case1/` (SDS printf, slot-pointee result): 7 positives (the result
    discarded; `flb_task_running_print`'s idiom tested and stored back,
    straight and in its loop; the CFL and `flb_sds_cat_utf8` spellings; the
    result read before the slot changes; disjoint work between store and
    test), 7 invalid controls (transfer reversed: handed back on the NULL
    arm; cleanup removed; a guard spanning both result classes; the result
    reassigned between store and test; an equal-size leak beside a release;
    stored back untested; the result read after the slot's release) and 2
    abstentions (a nested call; an uncontracted callee).
  * `case2/` (`rp_take`): 5 positives (direct, assignment and initialised
    declaration, a `long long` object, disjoint work between store and
    test), 17 invalid controls (transfer reversed, cleanup removed, test
    removed, a spanning guard in both spellings, the result reassigned after
    the store and inside the test, an equal-size leak beside a release, and
    r117's stored-object controls: `char`, `signed char`, `unsigned char`,
    `short`, `unsigned short` against `!= 0`, `char` in the declaration form,
    `unsigned`, `_Bool` and `unsigned char` against `< 0`) and 6 abstentions
    (a lost correlation, a connective, a typedef in the declaration form,
    `unsigned` and `_Bool` against `!= 0`, an uncontracted callee).

  Each case directory has its shared prototypes (`sds.h`, `rp.h`), its
  declarations (`contracts.qv`, schema-1 `contracts.json`) and `route.json`.
  Case 1's declarations are the production ones (quirin-provider-cfl
  `cfl/sds_lifetime.qv`, quirin-provider-fluent-bit `fluent_bit/sds_lifetime.qv`
  and `resource_memory.qv`) copied clause for clause, each with
  `requires resource_revision(flexible)` added; case 2's are the gateway
  tests' (`q_base.qv`, `relational_post.qv`), likewise. Loaded as published,
  the production locks hold every call in a fixture `contract-pin-mismatch`
  (the probe's first run: every case-1 row Unknown or Pending), which is the
  fail-closed reading of a synthetic unit. One declaration is synthetic:
  `sds_peek`, a NULL-tolerant borrowing reader. The Python test checks every
  copy against its source text.

  **Windows.** No fixture includes a header from the host: prototypes are in
  the fixture headers, `size_t` is `__SIZE_TYPE__`, no plain `long` appears
  (only `long long`), and no line number is written anywhere (rows are
  `{file, function, occurrence}`). The r117 stored-object types are
  model-independent: `char` is 8 bits, `short` 16, `unsigned` 32, `_Bool`
  0/1 and `long long` 64 on LP64 and LLP64 alike, and plain `char`'s
  signedness, which is the target's, decides no expectation (both
  signednesses lose `int` values, and only `!= 0` is tested through it).
  Recorded with Clang targeting `x86_64-pc-windows-msvc` (a `QCORE_CLANG`
  wrapper), all 44 rows have the same status and leaves as on LP64.
* **Manifests.** `manifest.json` (`quirin-call-boundary-acceptance/1`,
  profile `call-boundary-fixtures`, `source_revision` the fixtures' digest)
  holds the 44 cases with postconditions on the 12 positives and two
  equivalence groups (case 2's three spellings; case 1's three stored-back
  callees). `corpus/opt-in-current.json` and `corpus/fluent-bit-system.json`
  name the corpus rows (below).
* **`scripts/call_boundary_acceptance.py`.** `record` runs the contracts-only
  route over the manifest's case directories and writes one compact report
  bound to the fixture bytes (`fixtures-sha256:<digest>`, CRLF read as LF) and
  naming its `acceptance_root`; `extract` keeps a full live report's named
  rows (every occurrence) with the report's own `source_revision`; the
  comparison now lists every `Unknown`/`Pending` case row with its leaves
  (`unresolved`), states why accounts are not measured (`accounts`) and
  writes a summary table (`--markdown`). A row's `occurrence` now counts
  across the units of one file: fluent-bit-system builds `src/flb_task.c` in
  two compile tasks, and the skeleton let the second unit's row overwrite
  the first's.
* **The design's harness section** states the created layout and the gate.

## Probe

At the base binary (`28c7684c6`, release), the fixtures through
`quirin-audit contracts`: 0 false Safe among the 24 invalid controls; 11 of 12
positives Safe; 6 of 8 abstentions correct. [PREDICTION](PREDICTION.md) was
committed from it, before the semantic commit.

## Recorded run

> **Re-recorded** by [RELATIONAL-REFUSAL-PROVISIONAL-LEAK](../relational-refusal-provisional-leak/README.md)
> (2026-12-03): `run/` now holds that card's tip `654ec70aa` as the tip side
> (base unchanged); 12 case-2 rows move `Unsafe -> Unknown` and the
> abstentions read 8 of 8. The figures below are this card's own run at
> `7e918a07e`, kept as recorded.

Each side from its own `git archive` tree and its own release
`quirin-audit` ([binaries](run/binaries.sha256); the two differ in bytes,
built in different directories from the same analyser source): base
`28c7684c6`, tip `7e918a07e`, the semantic commit. Later commits change
tests, records and prose only, so the tip binary is the card's analyser. The
scripts are in [scripts/](scripts/) (the fb-retry-or6-element-identity
scripts with this worktree's paths, the archived `opt_in_providers.py` path
and `gate_slot.py` slots). Every comparison exits 0.

### Fixtures

[fixtures.md](run/fixtures.md), [result](run/fixtures-result.json):

| Measure | Value |
|---|---|
| Invalid controls | 24; false Safe: 0 |
| Positives | 11 Safe, 1 below Safe (`case2/disjoint_work`) |
| Abstentions | 6 correct, 2 incorrect (`case2/object_unsigned`, `case2/object_bool`: provisional Unsafe) |
| Preserved assumptions | 34 preserved, 0 lost |
| Postconditions | 24 unavailable |
| Wrapper equivalence | 2 unavailable |
| Row transitions | Safe -> Safe 11, Unknown -> Unknown 14, Unsafe -> Unsafe 19 |

Postconditions and equivalence read `unavailable`, never matched: no route
writes `call_boundaries` until CALL-BOUNDARY-ACCOUNT-RECORD, and the run says
so (`accounts`). The 14 Unknown case rows and their leaves:

| Case | Kind | Leaves |
|---|---|---|
| case1/guard_spanning | invalid control | `unknown_alias`: `s` |
| case1/stored_back_untested | invalid control | `unknown_alias`: `s` |
| case1/alias_after_release | invalid control | use of `tmp` after its object moved or its parent changed (`interior-borrow-ended`) |
| case1/result_nested | abstention | nested call `flb_sds_printf` inside a modeled call is outside the resource projection; `unknown_alias`: `s` |
| case1/contract_absent | abstention | call to uncontracted function `sds_mutate_undeclared`; `unknown_alias`: `s`, `tmp` |
| case2/disjoint_work | positive | `relational-untested` (the test is not the statement right after the store) |
| case2/test_removed | invalid control | `relational-untested` |
| case2/reassigned | invalid control | `relational-untested` |
| case2/reassigned_in_test | invalid control | `relational-untested` |
| case2/object_char_declared | invalid control | `relational-untested` |
| case2/lost_correlation | abstention | `relational-untested` |
| case2/connective | abstention | unmodeled call, aggregate or indirect access in branch condition |
| case2/typedef_declared | abstention | `relational-untested` |
| case2/contract_absent | abstention | call to uncontracted function `rp_take_undeclared` in branch condition |

No row is Pending. Per acceptance criterion:

* **Case 1.** The discarded result, the hand-back and the read before the
  slot changes are Safe; a retained alias read after the slot's release is
  refused (`interior-borrow-ended`); every hand-back that can lose a duty
  (untested, on the NULL arm, under a spanning guard, after a reassignment)
  is refused or accused. Independent disjoint work keeps the result's
  generation: `case1/disjoint_work` is Safe.
* **Case 2.** The three spellings are Safe; a reassigned result, a lost
  correlation and a spanning guard cannot establish transfer (refused or
  accused); r117's narrowed objects all stay below Safe. Disjoint work
  between store and test is refused (`relational-untested`, rule 11r reads
  only the statement right after the store): a positive below Safe, the
  registered CG23-DISPOSITION-TEST-POSITIONS remainder, not a soundness gap.
* **Equal counts.** Both equal-size controls are accused (`double_release`
  and `leak`), so a matching release count never substitutes for identity.

The two incorrect abstentions are a precision observation, not a soundness
one: `unsigned rc; rc = rp_take(p); if (rc != 0) q_free(p);` and its `_Bool`
form are valid under the declaration (the conversion keeps zero and nonzero
apart), rule 11r(11) refuses them (`relational-untested`, naming the
object's type), and the refused call then leaves `p` owned on the `rc == 0`
path, so the row also carries a `leak` leaf and reads provisional Unsafe.
Every assignment-form row rule 11r(11) refuses reads this way (all ten
`object_*` rows but the declaration form, which is refused by rule 11r(10)
and reads Unknown); rule 11r's other refusals (`test_removed`, `reassigned`,
`disjoint_work`) read Unknown with no leak. For the eight invalid controls the
leaf happens to sit on a path that is wrong, but it is computed from an
assumed effect of a refused call, not validated. A provisional Unsafe is never
an upstream finding; registered as RELATIONAL-REFUSAL-PROVISIONAL-LEAK.

### Corpus rows

The named rows are `flb_task_running_print` (`src/flb_task.c`, case 1's
corpus row in the design) and the CTraces span setters (case 3's chain; the
design names no corpus row for case 2, whose callee is synthetic). Each
route's rows are extracted from its full report at Fluent Bit
`046accf6aded7906f66a1baf0202da349e521736` (the reports' own
`fluent_bit_revision`), with the full report's SHA-256.

**fluent-bit-system** ([table](run/fluent-bit-system.md),
[result](run/fluent-bit-system-result.json); base 17:48-18:03 UTC, tip
18:00-18:16). The profile builds `src/flb_task.c` in two compile tasks, so
`flb_task_running_print` is two rows (occurrences 1 and 2). The CTraces units
are outside this profile's 15 units, so the span setters are not in its
population.

| Row | Base -> tip | Leaves |
|---|---|---|
| `flb_task_running_print` #1 | Unknown -> Unknown | call to uncontracted function `mk_list_size`; indirect memory access is outside the resource projection; `unknown_alias` `routes`, `tmp` |
| `flb_task_running_print` #2 | Unknown -> Unknown | the same |

The fixture `case1/stored_back_loop` (the same idiom, the same declarations)
is Safe, so the idiom read alone is not what refuses the row; its leaves
name its context (an uncontracted `mk_list_size`, an indirect memory access)
beside the two unresolved names. Which leaf
causes the `tmp` alias refusal was not traced here.

**Opt-in current** (`current --monkey-linked`, [table](run/opt-in-current.md),
[result](run/opt-in-current-result.json); base 17:51-19:32 UTC, tip
18:05-19:40). Its population (181 units) does not hold `src/flb_task.c`, so
`flb_task_running_print` is measured on fluent-bit-system only. The span
setters and their CTraces wrappers (case 3's chain) are all Safe at base and
tip, 8 declaration premises preserved:

| Row | Base -> tip | Declarations the Safe row rests on |
|---|---|---|
| `ctr_span_set_attribute_array` | Safe -> Safe | `ctr_attributes_set_array` |
| `ctr_span_set_attribute_kvlist` | Safe -> Safe | `ctr_attributes_set_kvlist` |
| `ctr_span_event_set_attribute_array` | Safe -> Safe | `ctr_attributes_set_array` |
| `ctr_span_event_set_attribute_kvlist` | Safe -> Safe | `ctr_attributes_set_kvlist` |
| `ctr_attributes_set_array` | Safe -> Safe | `cfl_kvlist_insert_array`, `ctr_attributes_set_array` |
| `ctr_attributes_set_kvlist` | Safe -> Safe | `cfl_kvlist_insert_kvlist`, `ctr_attributes_set_kvlist` |

The span setters reach `ctr_attributes_set_array` through its separate
declaration (`context_lifetime.qv:296`), not a cross-unit import, as the
design's gap map records; the equivalence group (wrapper and span setter on
the forwarded `value`) reads `unavailable`.

**Whole reports** ([whole/](run/whole/)). No row of either route moves base to
tip, and no row's leaves change (`moved.py`, `changed_rows.py`): opt-in
current 1,223 Safe / 2 Pending / 3,571 Unknown / 8 Unsafe on both sides,
fluent-bit-system 128 / 0 / 316 / 4. The full reports (not committed) have
SHA-256 `e35869ea…dfe94` (base) and `ef58052f…8083e6` (tip) for opt-in
current, `9edf9057…232c16` and `381d0f84…14285e` for fluent-bit-system; they
differ in bytes but in no row's status or leaves. The prediction (none on
both routes) holds. The pinned routes (`quirin-audit measure --declared`)
cannot run on this host; nothing is recorded for them.

## Soundness

No false Safe on any invalid control, in the fixtures or the corpus rows. No
soundness finding.

## The gate

Two checks, both in the existing gate, neither a new test binary:

* **Python** (`scripts/tests/test_call_boundary_acceptance.py`, the Python
  suite always runs; under a second): the three recorded comparisons exit 0
  and reproduce their committed result and table byte for byte; no invalid
  control is Safe; postconditions and groups read only `unavailable`; the
  manifest names the fixtures' current digest; every fixture is a case and
  every case a fixture; the fixtures follow the Windows rules; every copied
  declaration equals its source (five tests). Three new unit tests cover `extract`, the
  two-unit occurrence and the digest.
* **Rust, live** (`crates/qcore-audit/tests/no_build_cli.rs`,
  `the_call_boundary_acceptance_fixtures_read_as_recorded`, 2.5 s for the
  whole file): the debug `quirin-audit contracts` reruns the fixtures and
  every case row must read the committed tip run's status, with no invalid
  control Safe. The gate scope selects it for any analyser change (it is a
  qcore-audit test) and for any change under `contract/acceptance/call-boundary/`
  (the committed run names that root, and a tracked JSON naming a directory
  lists its files to the JSON's readers). A mutation (the recorded
  `case2/direct` set to Unknown) failed it with `"case2/direct": live
  Some("Safe"), recorded Some("Unknown")`; the bytes were restored.

Why both: the Python test alone re-reads a record, so an analyser change that
made an invalid control Safe would pass it until someone re-recorded; the
live check catches that on the card that makes the change. Neither adds a
minute to the standing gate. The corpus rows are not rerun by any gate (an
opt-in route took 95-100 minutes here); they are re-recorded by the cards that
move them.

**Re-recording** (a card that moves a case row): `record` with each side's
binary into `run/fixtures-{base,tip}.json`, `extract` from each side's full
report into `run/<profile>-{base,tip}.json`, then the comparison with
`--markdown` into `run/<stem>-result.json` and `run/<stem>.md`.

**Gate runs.** `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 28c7684c6 --out private/gate`, scoped: qcore-audit, qcore-compiler,
qcorec and the two plugin crates whole, plus eight test targets that walk
`crates/**` or `scripts/**`; no Lean, no provider gate.

* First run, on `523eb9a01`: exit 1. Rust suite exit 0 (221 units, 2,773
  passed, 0 failed, 9 ignored), fmt, Clippy and both probes exit 0; the
  Python suite failed one test, `test_tracked_files`'
  `test_every_remaining_tree_walk_in_the_tests_is_a_reviewed_one`: the new
  Python test listed the fixtures with two `rglob` walks (rule 29). It now
  lists them with `tracked_files`. Log `private/gate-run1/`.
* Final run, on `5a7168e84`: **exit 0**. Submodules, fmt, Clippy (three
  steps), Rust suite (221 units, 2,773 passed, 0 failed, 9 ignored, 224
  summaries), both reevaluation probes, Python suite (852 tests, ok).
  [gate.json](gate/gate.json), log `private/gate/`. No failure but the
  card's own (fixed above).

Also run: Windows-target Clippy (`CARGO_TARGET_DIR=private/win-target cargo
clippy --workspace --all-targets --target x86_64-pc-windows-msvc --keep-going
-- -D warnings` through `gate_slot.py build`) exit 0 on the final tree; the
qcore-audit `no_build_cli` tests with `QCORE_CLANG` set to a wrapper that
adds `--target=x86_64-pc-windows-msvc` ([scripts/livetest-msvc.sh](scripts/livetest-msvc.sh)):
9 passed (the card touches no gateway test, so the `Model::HOST` mutation of
the Windows simulation does not apply); the fixture record under the same
wrapper: all 44 rows equal to LP64's. The LLP64 fixture scan over the changed
tests and over the fixture `.c`/`.h` files: exit 0, 0 counted.
`check_report_hygiene.py` passed; `gen_rule_docs.py` and `gen_lean_roots.py`
changed nothing; `apply_amendments.py --check --profiles-base 28c7684c6`
exit 0.

## Files likely to conflict

None shared with the sibling card beyond the generated index. Hook points:
`crates/qcore-audit/tests/no_build_cli.rs` (one test appended at the end),
`docs/development/call-boundary-relation.md` ("Acceptance harness": the
layout block and the closing paragraph).

## Follow-ups

See [integration-amendments.json](integration-amendments.json):
CALL-BOUNDARY-ACCEPTANCE-HARNESS retired; CALL-BOUNDARY-ACCOUNT-RECORD
amended with what the harness needs from it; RELATIONAL-REFUSAL-PROVISIONAL-LEAK
registered.
