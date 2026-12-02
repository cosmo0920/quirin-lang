# CROSS-UNIT-OBLIGATION-CARRY: a home row's residual obligations cross one import

Card CROSS-UNIT-OBLIGATION-CARRY (ATS2 review first wave; the supplied review
[§3 and acceptance case 3](../../reviews/ats2-composable-contracts-2026-12-01/README.md)).
Base `af33ab17f` (r108) plus the review branch `b19d4e728`. Gateway rule
**4c amended in place** (no new rule id; 132 stays unused). Lean
`QCore.CrossUnitObligationCarry`. Commits:

| Commit | What |
|---|---|
| `b9458f099` | probe: the base verdicts pinned |
| `be5ea82d7` | [prediction](PREDICTION.md) and measurement scripts |
| `4fbf082c1` | semantic change (the measured tip) |
| `dc9db83d2` | census script |
| `4caedabbf` | LLP64 spelling of a touched fixture (test only) |

## Headline

* **Carried, not dropped.** The W4 exporter used to withhold a `Safe` home row
  that rested on a rule-package premise, because the import had no slot for
  it (card ARM-OBLIGATIONS). Now the export carries the row's named premises,
  and the caller's environment holds them per import. The certificate check
  compares them exactly with the replayed home. Each caller row whose
  derivation reaches the import lists them among its assumptions. A dropped,
  added or changed premise refuses the import, as a stale home or a different
  link identity already did. One hop only.
* **The pilot chain is blocked by something else.** In acceptance case 3
  (CFL -> CTraces -> span setter), the wrapper `ctr_span_set_attribute_array`
  has a `Safe` home row with **no** obligation. Its summary is rule 12s's
  relational disposition, which is not a W4 record, so there is nothing to
  export. The review's reading that this chain stops at the obligation slot
  does not hold at this base for this chain. It stops at the missing
  relational import channel (new follow-up CROSS-UNIT-RELATIONAL-IMPORT). The
  direct and local-wrapper variants agree, and the wrapper's `nonnull`
  requirement holds in both.
* **Measured:** no row moves on either route this host can run, as predicted.
  On the opt-in current route, no link map is selected, so no home is
  requested. On the fluent-bit-system route, none of the eight linked homes
  has a definition in the route's 15 units, so nothing is exported at base or
  tip. Neither route withholds any row for an obligation. Section 4 has the
  population that a link map naming these rows could now export.

## 1. Probe (commit `b9458f099`)

[`tests/cross_unit_summary/obligation_carry.rs`](../../../crates/qcore-c-gateway/tests/cross_unit_summary/obligation_carry.rs)
uses one environment and one set of build inputs per case.

**Acceptance case 3.** The environment holds the pinned provider
declarations: `cfl_kvlist_insert_array` (`value` consumed on 0, owned
otherwise, both `nullable`), `ctr_attributes_set_array` (the same split, both
`nonnull`), and `cfl_array_create`/`_destroy`. The wrapper is `ctr_span.c`'s
body as written at both audited revisions. The caller creates an array, calls
the setter and destroys the array on a nonzero result.

| Variant | Array checked for NULL | Array unchecked |
|---|---|---|
| direct (wrapper body inlined) | `Safe`, no premise | `Unknown`: `nullable resource 'array' used by a non-null contract` |
| local wrapper (same unit) | caller `Safe`, wrapper `Safe`, no premise | caller `Unknown`, same leaf; wrapper `Safe` |
| cross-unit (wrapper in a home unit) | no export: the home row is `Safe` without obligations, but no W4 record exists for it; the caller's call stays uncontracted, `Unknown` | the same |

The unchecked column is the review's "do not widen nullable input until its
branch is checked". The base declaration (`cfl_kvlist_insert_array`) permits a
null `value`. The wrapper's in-force declaration requires `nonnull`, and no
variant widens it.

**Declared versus summarised** (verified at this base, not read from the
review): `cfl_kvlist_insert_array` is declared in quirin-provider-cfl
`sds_lifetime.qv`, and `ctr_attributes_set_array` in qcore-provider-ctraces
`context_lifetime.qv`. Rule 12s checks the latter in its own unit.
`ctr_span_set_attribute_array` is declared nowhere. It is summarised only in
`ctr_span.c`, by the forwarding route (`legacy_summary.rs`,
`relational_forwarding::infer_forwarded` -> `insert_relational`). Its one
production caller, `plugins/in_event_type/event_type.c`, is not in the
eight-home link map.

**An obligation-bearing home.** The fixture uses rule 37's checked `rd_strdup`
under the real provider manifest (`cycle19-resource-contracts.json`).
`dup_name` forwards it. At base the home row is `Safe` with
`37:asserted_allocation`, `export_cross_unit_homes` returns nothing, and a
caller `use_name` in another unit is `Unknown` (uncontracted call).

## 2. Change (commit `4fbf082c1`)

| Step | Where | Rule |
|---|---|---|
| Export | `legacy_cross_unit.rs::export_homes`, via `cross_unit_carry::residual` | A `Safe`, diagnostic-free row with no open obligation crosses. Its named premises go in `CrossUnitExport::obligations`. A row with an open obligation is not `Safe` and still does not cross. |
| Slot | `ResourceContracts::cross_unit_import_obligations` (qcore-schemas, additive; absent when empty) | Held per imported name. `LinkMap::select` sets it, and `restrict_environment` restricts it with the import. It enters `restricted_sha256` and `Debug` only when held, so every other environment serializes, digests and formats as before. `carried_import_obligations` records a named read, never a whole-map read. |
| Check | `legacy_cross_unit.rs::check_imports` (`cross_unit_carry::agrees`) | The replay reads each held home's residual premises. The slot must equal them exactly, otherwise the import is refused with "cross-unit imported obligations differ from replayed homes". A home environment holding an import obligation is refused as an imported-home dependency (one hop). |
| Carriage | `legacy_c.rs::analyze_translation_unit_under_holds`, after `Frame::open` | `Frame::carry_declarations(cross_unit_carry::carried(contracts))` attributes each import's premises to its name. ARM-OBLIGATIONS-UNIT-GRAIN's `reaching` then gives them to every row reaching the import. |
| Publication | `current.rs::note_residual_obligations` | The run's `cross_unit_link_resolution.imported` entry names `residual_obligations` for a home that has any, and lists the others as before. The row publishes them in its `rule_obligations`, folded into its verdict-contract assumptions as for any other premise. |

**Evidence format.** No decision was needed. A carried premise is published
as the same `{rule, name}` a caller row would list if the premised callee
were in its own unit. ARM-OBLIGATIONS-UNIT-GRAIN already publishes a premise
reached through an in-unit callee that way, without naming the path. The
import's provenance is in the run's import assumption and the caller's
contract dependencies.

**Fixture results at the tip.** The home exports with
`{37:asserted_allocation}`. The caller `use_name` is `Safe` and lists
`37:asserted_allocation`. A function in the same unit that does not reach the
import (`answer`) lists nothing. The certificate replays both units. The
following are withdrawn:

* a slot that drops, adds or changes the premise, both at analysis and in
  the certificate check;
* a stale home (changed preprocessed source);
* a different link identity;
* an export from a home environment that holds an import obligation;
* a certificate whose home environment holds one.

Acceptance case 3 is unchanged: still no export.

**Not done.** The importer does not replay a premise in the caller's context.
It only carries it. A premise names a fact about the home's body or its
deployment, such as `asserted_allocation`'s deployed assertion, so the caller
has nothing of its own to check it against.

## 3. Lean

`proof/QCore/CrossUnitObligationCarry.lean`, audited by
`proof/AuditCrossUnitObligationCarry.lean` (14 theorems, no `sorry`, no
project axioms). It reuses `QCore.ArmObligations`' `rowGrain`.

* `an_open_obligation_never_crosses` and
  `an_unsafe_or_unclean_home_never_crosses`: what does not cross.
* `every_premise_crosses` and `an_accepted_slot_is_the_replay`: what crosses
  and what the check accepts.
* `a_carried_obligation_is_never_dropped`: every premise of an accepted
  import's replayed home reaches every caller row that reaches the imported
  name.
* `a_mismatched_slot_is_refused`, `a_mismatched_link_is_refused`,
  `a_stale_home_is_refused` and `a_refuted_home_is_refused`: the
  withdrawals.
* `the_carriage_keeps_the_verdict`: premises alone never move a verdict.

`exportVectors` and `checkVectors` are read textually by
`crates/qcore-c-gateway/tests/unit/cross_unit_carry.rs`. That test also runs
the Rust decisions on the same rows.

## 4. Census and measurement

Base `af33ab17f` against tip `4fbf082c1`. Each side ran from its own
`git archive` tree and its own release `quirin-audit`, over this host's
046accf6 preparation (`private/fb-046accf6`). The scripts are
[build.sh](scripts/build.sh), [measure.sh](scripts/measure.sh) and
[opt-in-current.sh](scripts/opt-in-current.sh). The last is
FB-RETRY-OR6-ELEMENT-IDENTITY's copy, changed only to read the archived
`opt_in_providers.py`. The first base attempt of the opt-in route used the old
path, refused (`a contract load path is given but no provider is selected`,
exit 1), and was discarded; it is kept privately as
`run-base/current-failed-attempt1`. The system route is FB-RETRY-OR6's
`system.sh`. The census is [census.py](scripts/census.py), and the
[artifacts](artifacts/) hold its outputs and the SHA-256 digests of every raw
report, both binaries and both archives.

**Withheld for obligations (the census the brief asks for).**

| Route | Homes requested | Homes exported, base / tip | Withheld for an obligation at base |
|---|---|---|---|
| opt-in current (`--monkey-linked`, 181 units) | 0 (no link map) | 0 / 0 | 0 |
| fluent-bit-system (eight-home map, 15 units) | 8 | 0 / 0: no home has a row in the route's units | 0 |

**Population a link map could now export** (`Safe` rows carrying a
rule-package premise, equal at base and tip):

| Route | Rows | Premises |
|---|---|---|
| opt-in current | 65 | rule 37 `asserted_allocation` 41; rule 90 `static-call-sites-closed` 12; rule 38k `mes_caller_slot` 11; rule 94 `bit-count-entry-nonzero` 2 (`find_lsb_set_non_zero`, `_64`); rule 11r `effective-type` 2 |
| fluent-bit-system | 2 | rule 38k `mes_caller_slot` (`flb_output_net_default`, both configurations) |

Before this card, a link map naming any of these rows withheld it. Now such
a row crosses with its premises, provided it has a W4 record and meets rule
4c's other conditions (a unique external definition, no declaration in
force).

**Totals and moves** (FB-RETRY-OR6's `moved.py`):

| Route | Base Safe / Pending / Unknown / Unsafe | Tip | Moved rows |
|---|---|---|---|
| opt-in current | 1,217 / 2 / 3,578 / 7 | the same | **0** |
| fluent-bit-system custody | 120 / 0 / 324 / 4 | the same | **0** |

Every row's `rule_obligations` is equal at base and tip on both routes. On
the system route, every null-property row's `null` and `combined` are equal.
No Unknown -> Safe move exists to justify.

Raw report bytes differ in three ways, and none of them is a verdict:

* the `evidence_version` and `build_identity` labels name the worktree
  revision each binary was built under;
* the assumption digests that fold those labels in differ with them;
* the reading-site environment texts spell each side tree's own lock path.

**Prediction against measured.** The [prediction](PREDICTION.md) was no
status move and the same home export count on the system route; the measured
result is no move and 0 exports on both sides. It also predicted no move and
no `rule_obligations` change on the opt-in current route, and none was
measured. The slice and corpus routes, and the pinned routes (`quirin-audit
measure --declared`), need inputs this host does not have. They were not
run, and nothing is claimed for them.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base af33ab17f
--out private/gate` ran at `4caedabbf`, with the code and tests of the measured
tip and the LLP64 fixture fix, before the records commit. Logs and
`gate.json` are under the worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| rust suite (`run_test_binaries.py`, 25 packages) | 0 | 731 units, 10,624 passed, 0 failed, 24 ignored, 152 filtered |
| `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |
| `check_lean_audits.py` | 0 | 558 audits |
| `python3 -m unittest discover -s scripts/tests` | 1 | 834 tests; 1 failure, `test_report_hygiene...test_real_repository_passes_hygiene_and_index_checks`: `docs/reports/INDEX.md` was stale for this card's then-uncommitted report directory (this card's own; fixed in the records commit, rerun below) |

No base failure was seen. A first gate attempt was stopped by this card while
still queued, before it ran anything, to fix the LLP64 hazard. It is kept
privately as `private/gate-stopped-attempt1`. The provider gate was not run,
because `providers/` is unchanged.

LLP64 scan (`git diff --name-only af33ab17f...HEAD -- '*tests*' |
llp64_fixture_scan.py --stdin`): exit 0 after `4caedabbf`. Before that commit
it exited 1 on the touched file's pre-existing `unsigned long` at line 70.

After the records commit `0d12f88e5`:

* `python3 -m unittest discover -s scripts/tests`, run in a short slot with
  `QUIRIN_CARD_GATE_BASE=af33ab17f` as the gate sets it: exit 0, 834 tests OK.
  The same run without that variable has exit 1 on
  `test_the_derived_facts_are_recomputed_rather_than_carried`. The committed
  matrix counts 557 Lean audits, and this card adds the 558th. The matrix is
  regenerated at landing, which is the case that test's card-gate branch
  allows.
* `check_report_hygiene.py`: exit 0.
* `apply_amendments.py integration-amendments.json --check --profiles-base
  af33ab17f`: exit 0.
* `gen_rule_docs.py`, `gen_lean_roots.py` and `build_docs_index.py`: no
  diff.

## 6. Hook points (likely conflicts)

* `crates/qcore-c-gateway/src/legacy_c.rs`: three lines after
  `crate::arm_obligations::Frame::open()` in
  `analyze_translation_unit_under_holds`.
* `crates/qcore-c-gateway/src/lib.rs`: `mod cross_unit_carry;` after
  `pub mod arm_obligations;`.
* `crates/qcore-c-gateway/src/legacy_cross_unit.rs`:
  * `CrossUnitExport::obligations`;
  * the export loop's condition;
  * the base-environment and home-environment checks;
  * `Replayed::Valid::obligations` and the replay's row reading;
  * the final slot comparison;
  * `restrict_environment`.
* `crates/qcore-schemas/src/contract.rs`:
  * `CrossUnitObligation`;
  * the new field;
  * `Debug`, `restricted_sha256`, `holds_name`, `new` and
    `carry_cross_unit_imports`;
  * three accessors.
* `crates/qcore-audit/src/cross_unit_links.rs` (`LinkMap::select`) and
  `crates/qcore-audit/src/current.rs` (`note_residual_obligations`).
* `crates/qcore-c-gateway/tests/cross_unit_summary.rs`: one `mod` line, and
  line 70's `__SIZE_TYPE__`.
* `docs/agents/rules/4c.md` (appended paragraph) and generated
  `docs/agents/gateway.md`, `proof/QCore.lean`.

## 7. Follow-ups

* **ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS**, amended: the cross-unit half
  is discharged for one hop. Threads remain open. Multi-hop also remains:
  an imported home whose own environment holds an import is still refused,
  until a caller can replay its whole dependency chain within a stated
  budget.
* **CROSS-UNIT-RELATIONAL-IMPORT** (new): a home whose summary is a
  relational disposition has no import channel. This covers rule 11r's
  exit-specific summary and rule 12s's forwarding summary, and so acceptance
  case 3's `ctr_span_set_attribute_array`. The channel would carry the
  replayed relational contract, with its standing dependence on the base
  declaration (`ctr_attributes_set_array`), and check it like the W4 import.
  A relational row read with rule 11r(7)'s premise would then cross with
  that premise through this card's slot.
