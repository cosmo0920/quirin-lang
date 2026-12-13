# FL-02: bounds checkpoint transport and G05a inclusion (CG16-BOUNDS-CONTRACT-TRANSPORT)

Card FL-02, base `56f0bf31b`, branch `card/fl-02-cg16-bounds-contract-transport`.
Follow-up `CG16-BOUNDS-CONTRACT-TRANSPORT`, gateway rule
[14j](../../agents/gateway.md#constraint-14j). Selected because four other
follow-ups name it as their blocker; triaged effort M by
[FT-3](../ft-3-followup-triage/README.md).

## Increment paragraph

**FL-02 (2026-12-13).** The card discharges `CG16-BOUNDS-CONTRACT-TRANSPORT`.
Its last DISCHARGE line named two mechanisms, and both have landed. (1) `.qo`
checkpoints move to schema 6 and carry the bounds selection. The run identity
gains the bounds environment digest and the bounds refutation table digest. The
global section gains the selection record and each declaration's metadata. Each
unit's contracts section gains its bounds rows and body evidence. A checkpoint
is reused, and two checkpoints compose, only when the selection, the table
digest and the environment digest all match. The checkpointed route runs its
second phase when either the custody or the bounds table is not empty.
Composing a bounds selection from checkpoints recorded without one is refused.
A composed or resumed run writes the bounds rows, the summary and
`.contracts.json` byte for byte as the whole run writes them. (2) Published
bounds modules may now use G05a `#include` and `contract inherit`. An inherited
declaration must load as bounds v1 and agree with its parent under positional
renaming. The agreement covers quant-check predicates, counts, frames, derived
relations and review markers. Custody trait bindings are refused. The inclusion
evidence is retained in the selection record and replayed. The path-less loader
refuses inclusion with `QI013`. An inherited review marker holds the child, and
a changed parent takes the child out of its pin (`contract-changed`).
QCore.BoundsTransport replaces two refusal theorems with 14 theorems, now 26 in
total, and the audit stays free of placeholders. No verdict moves: no
production bounds module uses G05a, and a parity test shows that the published
loader reads every production bounds view as the earlier loader did, with the
same declarations, module digests and environment digest. Before this card, no
bounds run could be checkpointed. The pinned route's checkpoints still refuse
the selection (`CORPUS-CHECKPOINT-BOUNDS-SELECTION`, unchanged).

## What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-contract/src/bounds_contract.rs` | `load_published_bounds_contracts` elaborates each selected module through the shared `Elaborator` against the load path. The bounds-v1 agreement gate (`bounds_declarations_agree`, over a positional form of every clause, review markers and flexibility) runs for every inherited declaration, and custody trait bindings are refused (`QI012`). Evidence is retained in `BoundsContracts::inclusion_evidence` and replayed by `verify_bounds_inclusion_evidence` (`QI016` when the evidence does not replay against the elaborated source, or names a module absent from the environment). `load_bounds_contract_sources` refuses an unresolved inclusion (`QI013`) and keeps each module's elaborated text (`source_assumptions`). A module without inclusion elaborates to its own text, so its digests do not change. |
| `crates/qcore-audit/src/bounds_selection.rs` | `load_views` and `select_for_route` use the published loader. The selection record gains `inclusion_evidence` only when some module used inclusion, so a run without inclusion keeps its bytes. |
| `crates/qcore-audit/src/providers.rs` | `probe_resource_views` probes the bounds view with the published loader, so a valid inheriting bounds module enters `bounds_view` and an invalid one enters no view. |
| `crates/qcore-audit/src/checkpoint.rs` | `SCHEMA_VERSION` 6. New fields: `RunIdentity.bounds_environment_sha256` and `bounds_refuted_table_sha256`, `GlobalSection.bounds_selection`, and `ContractsSection.bounds_rows` and `bounds_evidence`. The test module is now `pub(crate)` so it can share the checkpoint vectors. |
| `crates/qcore-audit/src/checkpoint_run.rs` | Removes the refusal of `QCORE_BOUNDS_PROPERTY`. The path variable is an output and stays outside `environment`; the bounds environment and table are digested instead. The global section carries the record and the declaration specs. The group builder collects the bounds rows and evidence, and `run_difference` names `bounds selection`, `bounds refutation table` and `bounds environment`. `run` returns the composed bounds refutations. Adds the unit test `checkpoint_vectors_match_lean`. |
| `crates/qcore-audit/src/compose.rs` | `disagreement` gains the same three bounds checks. The totals collect the bounds rows and evidence. With the selection set, the composer refuses checkpoints that carry no bounds selection and otherwise writes the bounds files. `ComposeSummary.bounds_refutations` is new. Adds the unit test `checkpoint_vectors_match_lean`. |
| `crates/qcore-audit/src/current_route.rs` | The checkpointed route resets both tables in phase one, and runs phase two under both when either is not empty. |
| `crates/qcore-audit/src/report.rs` | Moves the bounds writer into `write_bounds_selection_files`, which the whole run and the composer share. Its output bytes are unchanged; it now also creates a missing parent directory. |
| `crates/qcore-audit/src/bounds_evidence.rs` | Adds `BoundsDeclarationSpec` and `specs_of`. `section_from_specs` builds `body_evidence` from specs, so the composer needs no contract files. `section` delegates to it, with identical output. |
| `crates/qcore-contract/tests/bounds_contract.rs` | Adds the G05a loader controls listed under "Controls" below. |
| `crates/qcore-audit/tests/bounds_transport.rs` | Replaces the refusal control with an end-to-end G05a control and adds the production parity test. |
| `crates/qcore-audit/tests/checkpoint_cli.rs` | Replaces the refusal control with the transport and staleness controls. |
| `proof/QCore/BoundsTransport.lean`, `proof/AuditBoundsTransport.lean` | Replace the two refusal theorems with 14 theorems and print their axioms. |
| `docs/agents/rules/14j.md` (generated `gateway.md` and `README.md`) | Rule 14j now states transport and inclusion instead of refusal. |
| `docs/development/audit-checkpoints.md`, `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`, `docs/QCORE_CONTRACT_SPEC_r0_3.md` | Record schema 6 and bounds G05a, and drop both mechanisms from C09.1's open residuals. |

The change sits under `crates/*/src`. It is a behaviour change: two refusals
are lifted, each in favour of a sound mechanism. Outside a checkpointed bounds
run and a bounds module that uses G05a, the bytes are unchanged.

## Theorems (`QCore.BoundsTransport`)

| Theorem | Statement |
|---|---|
| `checkpoint_reused_iff_identity_equal` | The bounds identity check reports no mismatch iff the recorded and current bounds identities are equal. |
| `changed_bounds_env_refuses_reuse` | Same table, different environment digest: `boundsEnvironment`. |
| `changed_bounds_table_refuses_reuse` | Different table digest: `boundsRefutationTable`, whatever the environment. |
| `selection_mismatch_refuses_reuse` | One side selected and the other not: `boundsSelection`, both ways. |
| `composition_refuses_bounds_without_carried_selection` | A bounds request over checkpoints without a selection is refused. |
| `composition_admits_bounds_when_carried` | It is admitted when the checkpoints carry one. |
| `agreement_preserves_review_hold` | An agreeing child is review-held iff its parent is. |
| `inherited_review_marker_holds_child` | A child agreeing with a review-held parent is `held` under every pin outcome. |
| `changed_parent_invalidates_child_pin` | When the child's elaborated digest differs from the pinned one, the child is `held`. |
| `disagreeing_quant_pred_refused`, `disagreeing_count_refused`, `dropped_review_marker_refused` | The agreement gate refuses a changed predicate, a changed count and a dropped review marker. |
| `checkpoint_vectors_hold`, `checkpoint_vectors_count` | The seven shared vectors. |

The two removed theorems, `a_composition_would_omit_the_requested_rows` and
`a_bounds_run_is_never_composed_from_checkpoints`, stated the refusal this card
lifts.

## Rust binding and controls

- **Vectors.** `checkpointVectors` is bound by `checkpoint_vectors_match_lean`
  in `checkpoint_run.rs` (on `run_difference`) and in `compose.rs` (on
  `disagreement`), over the real `RunIdentity`. The earlier session had a
  re-implementation in the integration test; it is replaced, because it bound
  nothing.
- **Checkpoint transport, positive.**
  `a_checkpointed_run_transports_bounds_and_resumes_identically`: a `.qo` run,
  the whole run and a resumed run write the same `bounds.jsonl`,
  `summary.json`, `contracts.json` and report bytes, and the resume reuses
  every group.
- **Checkpoint transport, negative.** Composing with the selection set over
  plain checkpoints refuses and writes no bounds file.
- **Stale checkpoint.**
  `a_stale_bounds_checkpoint_recomputes_on_environment_or_refutation_change`:
  a declaration rewritten to the same indices in other text recomputes with
  `bounds environment` named and holds the caller (`Safe` to `Pending`,
  `contract-changed`). Composing a checkpoint from before the change with one
  from after it refuses (`bounds environment`). A body that comes to refute its
  declaration recomputes with `bounds refutation table` named and withdraws it
  from its caller in another unit (`Safe` to `Unknown`). The checkpointed bytes
  equal the whole two-phase run's.
- **G05a loader.** `g05a_bounds_inclusion_inheritance_agreement_and_replay`
  covers a path-less `QI013`, inheritance with renamed formals and the quant
  predicate loading, evidence replay (a tampered elaborated source fails replay, `QI016`), and the
  gate refusing a changed predicate and a changed count.
  `g05a_bounds_inherited_review_marker_holds_child` shows that a parent's
  marker holds the child and that a dropped marker disagrees.
- **G05a on the routes.** `g05a_bounds_inclusion_and_inheritance_end_to_end`:
  the probe admits a valid child and leaves out an invalid one (`QI018`). An
  inherited review marker gives `Pending` with body standing `held`. Resolved
  and pinned, the child is `Safe`/`validated` and the record carries
  `inclusion_evidence`. A changed parent gives `contract-changed`, `Pending`
  and `held`.
- **Parity.** `production_bounds_views_load_unchanged_through_the_published_loader`:
  on `providers/contract-load-path.json`, the published loader and the
  path-less loader give equal declarations, sources and environment digest,
  with no inclusion evidence. `providers/contracts.py check` exits 0, so the
  generated bounds views are unchanged.

## Verdict movement

None. No pinned lock, vector or expected outcome was re-pinned. The
bounds-selected corpus was not re-run. Its inputs are unchanged by
construction, and the parity test measures that: the same loaded environment
and digest, and the same selection record bytes, since `inclusion_evidence` is
absent. Before this card, a checkpointed bounds run did not exist.

## What stays open

Nothing of `CG16-BOUNDS-CONTRACT-TRANSPORT` remains, so it is retired. These
stay open:

- `CORPUS-CHECKPOINT-BOUNDS-SELECTION` (pinned-route checkpoints), which is
  separately registered and not in this card's scope.
- The dependants named by the triage (`CG16-BOUNDS-POINTER-EXTENTS`,
  `CG16-BOUNDS-SYMBOLIC-RANGES`, `CG24-CALLBACK-SPANNING-RELATIONS`,
  `W46-ROUTING-QUERY-EXTENTS`). They are no longer blocked on transport, and
  each keeps its own DISCHARGE.

## Findings

- The earlier session left a Lean-vector "binding" that re-implemented the
  decision inside the test. It is replaced by tests of the real functions.
- `write_bounds_selection_files` creates a missing parent directory. The whole
  run previously failed in that case. No successful output changes.

## Files likely to conflict

`docs/agents/gateway.md` and `docs/agents/README.md` (generated),
`crates/qcore-audit/src/checkpoint.rs` (schema version; another card bumping
the schema conflicts), `checkpoint_run.rs`, `compose.rs`, `report.rs`,
`docs/development/audit-checkpoints.md`, and
`docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`.

## Gate

Measured on tip `f85c60f15`, base `56f0bf31b`. Logs are under the worktree's
`private/gate/` and `private/logs/`.

| Command | Exit | Result |
|---|---:|---|
| `env.sh python3 scripts/gate_scope.py --base 56f0bf31b --out private/gate` (scoped) | 0 | 8 steps passed. submodules 1; fmt; Clippy `--all-targets -D warnings`; Lean QCore.BoundsTransport (1 audit); Python 922 tests OK; Rust suite 760 units / 806 summaries, 11,076 passed, 0 failed, 25 ignored, 152 filtered; both reevaluation probes |
| `env.sh gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 652 Lean audits passed, none placeholder |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-contract -p qcore-audit --all-targets -- -D warnings` | 0 | clean |
| `python3 providers/contracts.py check` | 0 | generated views unchanged |
| LLP64 fixture scan over the changed tests | 0 | 0 counted |
| `python3 scripts/apply_amendments.py .../integration-amendments.json --check` | 0 | valid; retires `CG16-BOUNDS-CONTRACT-TRANSPORT` |
| `python3 scripts/check_report_hygiene.py` | 0 | passed |
