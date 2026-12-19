# CONF-09: the remaining E01/E02 capability audits

**Card:** CONF-09 (`CONF-OBLIGATION-AUDITS`, conformance queue rank 8, rows R08
and W04). **Base:** `0a17d0991`. **Branch:** `card/conf-09-conf-obligation-audits`.
**Date:** 2026-12-19.

## Increment

The six named audit units E01-F2/F3/F4 and E02-F1/F2/F3 have now been carried
out. E01 and E02 audited one capability: ChunkIO's Boolean-field contract (`…v2`).
This card applies the same treatment to three more capabilities:

- the CMetrics unit-result contract (`qcore.c_boolean_field_contract.v3`),
- chunk lifecycle (`qcore.chunk_lifecycle.v1`, `ChunkLifecycleReplay`),
- observation hooks (`qcore.observation_hooks.v1`, `ContractObservationReplay`).

For each capability it checks that the obligation inventory is complete and runs
a replay/cache mutation matrix. It also adds an out-of-process transport
variant. [`matrix.json`](matrix.json) lists 172 rows.

At base, four rows were **accepted mutations**, all in the two W3 replay
checkers:

- **Chunk lifecycle.** `ChunkLifecycleReplay` did not bind the task it was handed
  to the inventory it was built over. Take two units that derive the same five
  obligations. Unit X's schedule then certified unit Y's task, even though the
  trusted model refuses Y's own schedule.
- **Observation hooks.** `ContractObservationReplay` likewise certified another
  provider's coverage claim over the same hooks.
- **Re-filed tasks.** Both checkers certified a derived task re-filed under
  another translation unit.

Each inventory now carries the obligations derived with it, and each replay
refuses any task whose obligations differ or whose identifiers no longer
recompute. With that repair, **0 accepted mutations** remain.

Every other `WitnessChecker` in the tree already compared the task with its own
(`task != &self.task`), so these two were the only checkers without that binding.
Lean `QCore.VerifierEvidenceV2` gains six theorems for the binding.

**No pinned verdict, lock or expectation moved.** Production always pairs an
inventory with its own task, because both come from one `derive_task` call. The
chunk-lifecycle capability also carries an unconditional `DerivationIncomplete`
marker, so it never reached `Safe`. The repair closes a checker-level
acceptance, not a reachable production `Safe`.

## Check before building

The tracker was still open at base. E01 and E02 audited only the `…v2`
capability (`remaining-e01/README.md` §4 and `remaining-e02/README.md` §8 name
the six units as follow-ons). Before this card, coverage of the other three
capabilities was partial:

- `source_effect.rs` held four v3 tests;
- `unit/witness_replay.rs` held one mutation corpus per W3 checker;
- `w3_evidence_v2.rs` held observation firewall rows;
- `unit/obligation_derivation.rs` held lifecycle marker rows.

None of these was an inventory-completeness audit or a full matrix, and none
exercised task/inventory pairing. The rows they already pin are cited in the
matrix rather than duplicated.

## Results by unit

| Unit | Capability | Rows | Accepted at base | Accepted at tip | Test |
|---|---|---|---|---|---|
| E01-F2 | CMetrics unit-result (`…v3`) inventory | 23 | 0 | 0 | `unit_result_audit.rs` |
| E02-F1 | CMetrics unit-result mutation matrix | 47 | 0 | 0 | `unit_result_audit.rs`, `qcore-audit/tests/unit_result_checker_gate.rs` |
| E01-F3 | chunk-lifecycle inventory | 22 | 0 | 0 | `lifecycle_observation_audit.rs` |
| E02-F2 | chunk-lifecycle matrix | 29 | 2 | 0 | `lifecycle_observation_audit.rs` |
| E01-F4 | observation-hook inventory | 11 | 0 | 0 | `lifecycle_observation_audit.rs` |
| E02-F2 | observation-hook matrix | 25 | 2 | 0 | `lifecycle_observation_audit.rs` |
| E02-F3 | out-of-process transport | 15 | 0 | 0 | `compiler/tests/w3_transport_audit.rs` |

### E01-F2: CMetrics unit-result inventory

The fixture is imported exactly as the configured route imports it. That means:

- the `cmetrics-counter` profile, whose Boolean model is `cmt_counter.allow_reset`;
- the shipped `counter_reset.qv`;
- the shared source-projection rules;
- the route's own fixture body.

The import yields one unit-result summary with `schema_version` 3 and
`return_value` 0 on both paths. It derives exactly one `BooleanFieldContract`
obligation, scoped to the function, with `BoundedPaths { paths: 2 }`. The v3
assumption set replaces `busy`/`lock_is_boolean` with `field_is_boolean`.

A call in each of the E01 positions, an indirect call through a file-scope
pointer, a call through a record callback field, a loop and a non-Boolean write
are each a residual `Unknown` row. None of them is a summary. The measured
reasons are pinned in the test:

| Position | Reason |
|---|---|
| discarded call statement | `helper signature or parameter binding mismatch` |
| if condition, assignment right-hand side, unary operand, binary operand | `unmodeled expression CallExpr` |
| declaration initializer | `unmodeled statement DeclStmt` |
| file-scope function pointer | `helper signature or parameter binding mismatch` |
| record callback field | `missing helper identity` |
| loop | `unmodeled statement WhileStmt` |
| non-Boolean write | `field assignment leaves the Boolean lifecycle domain` |

Modeled dead code after `return;` is imported, not erased. Unmodeled dead code
refuses the function. An unsupported sibling definition gets its own `Unknown`
row beside the checked one. The two deletions behave as follows:

- Deleting the guard retires the task, and each task refuses the other's witness.
- Deleting every field access leaves an `Unknown` row.

A provider cannot omit, substitute or pad the obligation (`QP009`). E02-B2
therefore still holds on v3: `check` returns the whole coverage set, which is
sound only because the derivation emits exactly one obligation, and row 1.2 pins
that count.

The return position from the E01 table has no unit-result analogue: a `void`
function cannot return a call's value. The discarded-call row covers it.

### E02-F1: CMetrics unit-result matrix

Each of the following retires the task in both directions:

- changed source bytes,
- an added preprocessor definition,
- an added sibling definition,
- a changed contract.

A unit-result summary cannot be filed under the v2 profile, and an `i32`
summary cannot be filed under v3. With two checked functions in one unit, each
of these is refused:

| Mutation | Code |
|---|---|
| foreign obligation vector | `QP001` |
| substituted obligation identifier | `QP001` |
| substituted source projection | `QP001` |
| the other function's coverage | `QP009` |
| the other function's witness | `QP009` |
| one witness claiming both obligations | `QP009` |
| the same certificate twice at composition | `QP011` |

Spliced donor paths are refused by both checkers, whether the witness is bound
to this task, to the donor's task or to an invented digest. Every envelope,
version, assumption, result-kind, degenerate and oversized row is refused with
the code the matrix records. Protocol v1 stays non-certifying (`QP009`/`QP010`),
and the same task certifies over v2.

The unit-result certificate-checker gate in `SourceContractRegistry::verify` had
no test. `unit_result_checker_gate.rs` now pins it. A package naming
`qcore.boolean_field_contract.v1` loads, because the load gate admits v1 and v2.
Its unit-result summary is then refused at the gate ("unit-result source
requires Boolean witness checker v2") before any dispatch. The v2 package passes
the gate and reaches dispatch.

No cache exists on this route. The importer and firewall are E02's, and three
behavioural rows pin that for v3.

### E01-F3: chunk-lifecycle inventory

This capability carries an unconditional marker: "source lifecycle effect/ABI
import is unavailable". It cannot reach `Safe` through the registry: row 4.1
returns `QP016` before the provider is asked.

The inventory rule read out of `derive_chunk_lifecycle` is that every statement
of every function body is either one lifecycle site or a derivation gap that
names the function. The test checks this statement by statement, and asserts
that every site lies inside one statement.

The supported unit accounts 8 of 8 statements. Its obligations are one each per
context, stream, chunk and transacted chunk, plus `LifecycleProgramComplete`.
Each of the following positions is a named gap that contributes no site:

- a nested argument or a returned call,
- an unknown callee,
- an arity mismatch or an expression argument,
- an unbound constructor,
- a wrong or undeclared entity,
- a shadowed identity,
- a plain assignment or a literal binding,
- an `if` or `while` block,
- an operation after `return`.

A call reached through a helper becomes "unknown call effect `close`". Sites in
two functions get an order-bound gap, and every entity keeps its obligation.

Deleting the chunk close produces a new task with the same obligation count, and
the stale schedule is refused. The new unit's own schedule certifies, because
`cio_ctx_destroy` cascades through the open chunk in the trusted model.
Deleting the context teardown is refused by the model. Deleting every call
leaves zero obligations, which the checker refuses and the registry refuses with
`QP016`.

Boundary: only `Function` bodies are scanned, and no other declaration kind has
a body. Lifecycle effects are recognised by spelling against the 13-entry API
table, which is why the unconditional marker exists.

### E02-F2: lifecycle and observation matrices

**Lifecycle.** The probe lifts the marker on a copy of the task; production never
builds that copy. Under the probe, the honest schedule certifies, so the layers
beneath the marker are not vacuous. Each of 18 envelope, binding and schedule
mutations is then refused. Per-obligation attribution is exercised with the new
binding stripped, through a re-bound copy of the inventory. An obligation about
an uncreated entity, or a property paired with the wrong subject kind, is "not
discharged". An open transaction is refused by the model.

The binding rows (4.25 and 4.26) are the two lifecycle mutations accepted at
base. Unit X's honest schedule certified the task of unit Y, which begins a
second transaction instead of committing; Y's own schedule is refused by the
model. The derived task re-filed under another translation unit was also
certified. Both are now refused: `TASK_NOT_DERIVED_WITH_INVENTORY` at the
checker, and `QP009` through the registry.

**Observation.** A witness that satisfies one hook never covers another, and no
partial coverage is ever returned (rows 6.1 – 6.7). A checker refuses a task
whose obligations name a hook its inventory did not require, and a task whose
contract text changed.

Rows 6.10 and 6.11 are the two observation mutations accepted at base:

- **Another provider's task** over the same hooks. The claim was semantically
  identical, but E03-B3 makes the two providers' coverage obligations distinct,
  so one certificate must not discharge the other's.
- **The derived task re-filed** under another unit.

Both are now refused. Ten registry mutations are refused with `QP009`, and
composition over the core inventory stays `Unknown`.

No derivation or replay state survives a changed input on either capability.
Derivation is a pure function, and each checker holds only a borrowed inventory.
`obligation_derivation.rs`, `witness_replay.rs` and `verify_dispatch.rs` have no
`OnceLock`, no `static` and no digest-keyed map.

### E01-F4: observation-hook inventory

The denominator is the manifest's `required_observation_hooks`, matched against
the `extern fn` contracts in the trusted sources. Each resolved hook derives one
`ObservationChecked`, and the hook set derives one provider-keyed
`ObservationCoverageComplete`. An unrequired contract derives nothing. Each of
the following is a named gap, never a dropped hook:

- a required hook with no contract,
- an `extern fn` without a contract,
- a defined `fn` with the hook's name,
- an unparseable trusted module,
- a duplicated contract.

The coverage identifier differs per provider and per hook set. An empty
required set derives zero obligations and is refused with `QP016`. Deleting a
contract leaves a gap and retires the task.

Boundary: the denominator is declared by the provider by design. The claim is
scoped to that provider, bounded to observed runs and conditional on
`observations_trusted`.

### E02-F3: out-of-process transport

The standalone schemas-only provider (`compiler/tests/fixtures/w3/provider`)
gained a `response-mode` switch. Its default answer is byte-identical to the
earlier one, and `w3_evidence_v2.rs` still passes unchanged. One package, with
`output_bytes` set to 1 MiB and `timeout_ms` to 3,000, is spawned once per row.

| Mode | Outcome |
|---|---|
| honest (control) | `Safe` |
| bad postcondition | `QP009` observed contract violation |
| 5,000 invented coverage ids | `QP009` coverage is not the core's inventory |
| empty task digest | `QP009` bound to a different task |
| 512 runs, one violating | `QP009` observed contract violation |
| 50,000 ids (over `output_bytes`) | `QP006` output limit |
| header length `u32::MAX` | `QP006` output limit |
| truncated frame | `QP006` invalid frame length |
| trailing byte after a valid frame | `QP006` invalid frame length |
| unknown response field | `QP006` unknown field |
| non-JSON payload | `QP006` |
| no output | `QP006` truncated frame header |
| valid frame, exit 3 | `QP006` exited unsuccessfully |
| sleep past the deadline | `QP006` timed out |
| 1 MiB stderr, then a valid frame | `QP006` output limit (the 64 KiB stderr bound refuses; it never truncates) |

Out of scope, with reason: the Windows transport. Process providers refuse
there by construction ("bounded process providers require Unix process
groups"), so the test is `cfg(unix)`, and Windows has no process transport to
audit.

## What changed, file by file

- `crates/qcore-verification/src/obligation_derivation.rs`:
  - `LifecycleInventory` and `ObservationInventory` gain `obligations`.
  - `derive_task` fills `obligations` with the capability's obligations after the
    final sort.
- `crates/qcore-verification/src/witness_replay.rs`:
  - `TASK_NOT_DERIVED_WITH_INVENTORY` and `task_matches_inventory` are new.
    `task_matches_inventory` requires the task's obligations for the capability
    to equal the derived list. It also requires every unkeyed identifier to
    recompute from the presented task.
  - Both checkers call it first.

  This is a fail-closed tightening. It can only turn an acceptance into a
  refusal.
- `proof/QCore/VerifierEvidenceV2.lean`: the binding section (below).
  `proof/AuditCycle20.lean` gains six `#print axioms` lines. No audit file was
  added, so the audit count is unchanged.
- `crates/qcore-verification/tests/unit_result_audit.rs` (11 tests),
  `crates/qcore-verification/tests/lifecycle_observation_audit.rs` (16),
  `crates/qcore-audit/tests/unit_result_checker_gate.rs` (1) and
  `compiler/tests/w3_transport_audit.rs` (1, unix) are new.
- `compiler/tests/fixtures/w3/provider/src/main.rs`: the `response-mode`
  switch. With no mode file, its behaviour is unchanged.

## Theorems (`QCore.VerifierEvidenceV2`)

`boundCheck derived presented recomputed check` abstracts the Rust order:
binding first, then the capability's own replay.

- `bound_check_has_the_derived_obligations`: acceptance implies that the
  presented obligations equal the derived ones.
- `bound_check_has_recomputed_identifiers`: acceptance implies that the
  identifiers recompute.
- `bound_check_refines_the_replay`: acceptance implies that the underlying
  replay accepted.
- `mispaired_task_rejects`: a presented list different from the derived one is
  refused.
- `refiled_task_rejects`: identifiers that do not recompute are refused.
- `bound_replay_keeps_the_replay_guarantees`: the observation instance keeps the
  earlier complete, nonempty inventory guarantees.

All six depend only on `propext`. `gate_lean.py --module QCore.VerifierEvidenceV2
--audit AuditCycle20.lean` passed. The Rust binding is in the controls: each
binding row asserts the refusal and, through the re-bound inventory, the base
acceptance it closes, and each honest pairing still certifies.

## Never-Safe enrolment

This card adds no C-source shape. The repair is an evidence-v2 checker refusal,
not a gateway rule. `adversarial_never_safe.json` and `rule_entry_points.rs`
enrol gateway C fixtures, so neither changes. The never-Safe controls for the
binding are rows 4.25, 4.26, 6.10 and 6.11.

## Verdicts

No pinned verdict, vector, lock or expected outcome moves. This was checked by
re-running the suites that touch the two checkers:

- `qcore-verification`: lib, `composition_relation`, the new tests;
- `qcore-compiler`: `w3_evidence_v2`, lib.

No production audit was measured: the change is not reachable from a production
`Safe`. Production pairs each inventory with its own derivation, and lifecycle
is marker-blocked.

## Row edits for the integrator (not applied)

**R08** `remaining_boundary`, old:

> E02-B2/B3/B4 and E01-F2/F3/F4 still name capabilities that need their own audit (CONF-OBLIGATION-AUDITS).

New:

> E01-F2/F3/F4 and E02-F1/F2/F3 are audited by CONF-09 (docs/reports/conf-09-conf-obligation-audits/README.md: 172 rows over the v3 unit-result, chunk-lifecycle and observation-hook capabilities and the process transport; 4 accepted mutations at base, all task/inventory mispairings in the W3 replay checkers, repaired; 0 at tip). E02-B2 holds for v3 (exactly one obligation per function, pinned). E02-B3 is unchanged.

Append to R08 `wave_evidence`: `docs/reports/conf-09-conf-obligation-audits/README.md`.

**W04** `remaining_boundary`, old:

> Scoped to one capability.

New:

> Scoped to the four audited capabilities (v2 ChunkIO by E01/E02; v3 CMetrics unit-result, chunk lifecycle and observation hooks by CONF-09) and the unix process transport.

Old:

> E01-F2/F3/F4 and E02-F1/F2/F3 name the capabilities and transports still to be audited (CONF-OBLIGATION-AUDITS).

New:

> CONF-09 audited E01-F2/F3/F4 and E02-F1/F2/F3 (172 rows, 0 accepted mutations at tip; the chunk-lifecycle capability stays marker-blocked, the observation-hook denominator is provider-declared by design, and Windows has no process transport).

W04 `implemented_profile`: append ", qcore.c_boolean_field_contract.v3, qcore.chunk_lifecycle.v1, qcore.observation_hooks.v1". `mechanized` changes from `not_applicable` to `executed` with test_stage `proof/AuditCycle20.lean (QCore.VerifierEvidenceV2 binding theorems)`. Append to `wave_evidence`: this report.

acceptance.json: move the `CONF-OBLIGATION-AUDITS` entry from `open_followups` to `closed_followups`, and mirror the R08 finding text.

## What stays open

None of the six units. The named boundaries are recorded and are not defects:

- lifecycle stays marker-blocked;
- the observation denominator is provider-declared;
- Windows has no process transport;
- E02-B1 and E02-B3 are unchanged.

## Findings

1. **Task/inventory binding.** At base, the two W3 replay checkers were the only
   `WitnessChecker`s without a task binding. They certified a mispaired task.
   This is repaired. Production was not affected, because it always pairs each
   inventory with its own derivation.
2. **Stderr bound.** A provider that writes more than 64 KiB of stderr is refused
   (`QP006`) even with a valid frame. This is fail-closed, and it is recorded
   because E02 had not measured it.
3. **Lifecycle cascade.** In the trusted model, `cio_ctx_destroy` discharges an
   open chunk. Deleting a chunk close is therefore a new task, not a refusal.
   Deleting the context teardown is a refusal.

## Files likely to conflict

These are additive-only new test files: `crates/qcore-verification/tests/`,
`crates/qcore-audit/tests/` and `compiler/tests/`. Other files may conflict:

- `crates/qcore-verification/src/{obligation_derivation,witness_replay}.rs`
  (small additions);
- `proof/QCore/VerifierEvidenceV2.lean` (appended section);
- `proof/AuditCycle20.lean` (six lines);
- `compiler/tests/fixtures/w3/provider/src/main.rs`;
- the generated `docs/reports/INDEX.md`.

## Gate

Scoped card gate, `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 0a17d0991`
on tip `f3050c3a1` (logs under the worktree's `private/gate/`): **9 steps passed, exit 0**.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (7 packages, all targets, `-D warnings`) | 0 | |
| clippy quirin-audit-plugin-measure (7 test targets) | 0 | |
| lean (`QCore.VerifierEvidenceV2`, `AuditCycle20.lean`) | 0 | 1 audit |
| python (`scripts/tests`) | 0 | 938 tests, 0 skipped |
| rust-suite (qcore-audit, qcore-compiler, qcore-verification, qcorec, two audit plugins, quirin-source-analysis, measure tests) | 0 | 309 units, 3,741 passed, 0 failed, 10 ignored |
| probe reevaluation_probe | 0 | |
| probe reevaluation_followup | 0 | |

Also run:

- `gate_slot.py lean -- python3 scripts/check_lean_audits.py`: 704 Lean audits
  passed, exit 0 (unchanged count: no audit file added).
- Windows-target clippy (`--target x86_64-pc-windows-msvc`, qcore-verification,
  qcore-compiler, qcore-audit, all targets, `-D warnings`): exit 0.
- The LLP64 fixture scan over the four new test files and the provider fixture:
  0 counted, 0 found.
- `apply_amendments.py --check`: valid. `check_report_hygiene.py`: passed.
