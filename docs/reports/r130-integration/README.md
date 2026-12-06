# R130-INTEGRATION: integration decisions for batch r130

This page records what the integrator changed while assembling
`integrate/r130`, beyond merging the cards. The landing gate record is added
when the batch lands.

## Contents

On main `9e1ef771a` (no later main commit to merge), seven cards. The five
batch cards plus two vocabulary-extension cards the user added during the batch
(USER DECISIONS 2026-12-06):

- [R130-REFILL](../missing-contracts-queue-refill-r130/README.md): rows
  #47–#61 of
  [missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md),
  measured at `1a9b0d532`;
- [R130-RDKAFKA](../missing-contracts-librdkafka-projections/README.md):
  records only. All six librdkafka projection candidates are omitted
  fail-closed (macros and static inlines, a function that does not exist, a
  conditional free with a refcount);
- [R130-CIO-MODELS](../r130-cio-models/README.md): `cio_chunk_delete`'s model
  corrected to the C signature and projected, with identical behaviour parity.
  The `cio_chunk_is_locked` change was held back because it moved two test
  verdicts;
- [R130-FLB-NEW-PENDING](../r130-flb-new-pending/README.md): records only.
  Behaviour parity failed (`flb_output` and `flb_filter` in `src/flb_lib.c`
  moved Unknown → Pending), so the review-pending change was withheld on branch
  `r130-flb-new-pending-withheld` (`f7bd1a709`). R130-INSTANCE-TRAIT
  supersedes it;
- [R130-CONST-REFINES-MUT](../r130-const-refines-mut/README.md): docs only
  (probe, base parity, design comparison). It is held for r131, where it
  resumes on the trait mechanism (USER DECISION 2026-12-06);
- [R130-CFL-ARENA-EXT](../r130-cfl-arena-custody/README.md): the new result
  mode `resource_return_owned_unless(p, n)` (contract spec C04.3.7, gateway
  rule 111), with nine CFL `*_in` constructors declared;
- [R130-INSTANCE-TRAIT](../r130-instance-registration-trait/README.md): custody
  traits (contract spec C04.23, gateway rule **112**), with `flb_output_new` and
  `flb_filter_new` declared through `InstanceRegistry`.

USER DECISION 2026-12-04: the queue is worked five rows per batch, merged onto
one tip and evaluated by one full gate on that tip. No card ran the full gate.

## Decisions

- **Rule number.** Both vocabulary cards took gateway rule 111. R130-CFL-ARENA-EXT
  keeps 111, because its code comments cite it in about thirty places.
  R130-INSTANCE-TRAIT's rule is renumbered to 112 in `docs/agents/rules/112.md`.
  Its references are renumbered too: the C04.23 provenance link, rule 10j's
  amendment note, `contract_inherit_identity.rs`, and the card's report and
  increment paragraph. `gen_rule_docs.py` and `gen_lean_roots.py` regenerated
  `docs/agents/gateway.md`, `docs/agents/README.md`, `proof/QCore.lean` and
  `proof/AuditAll.lean`.
- **Queue row #46** keeps both cards' text: R130-FLB-NEW-PENDING's parity-stop
  note, followed by R130-INSTANCE-TRAIT's landed-pending declaration. Rows
  #47–#61 come from R130-REFILL. Every other card row came from its card.
- **Parity.** Every card that changed an existing model or declared a
  referenced function archived a base-against-change `current` run at
  `046accf6`:
  - R130-CIO-MODELS: identical.
  - R130-CFL-ARENA-EXT: only `cfl_array_create` and `cfl_kvlist_create` move,
    Unknown → Safe. Both pass a literal NULL arena and take the heap arm, as
    predicted. The extra run at `1a9b0d532` moves the same two.
  - R130-INSTANCE-TRAIT: all 418 function and 16 unit verdicts identical; only
    five unit reason counters move.
  - R130-FLB-NEW-PENDING's failure is why its change is withheld.
- **Held over to r131** (USER DECISION 2026-12-06):
  - branch `worktree-agent-a1a0851f2d70fe75a`: the const-refines-mut
    implementation;
  - branch `r130-flb-new-pending-withheld`;
  - the instance-constructor card (`flb_custom_new`, plus converting
    `flb_input_new` from `resource_review_pending` to the trait form).
  Both branches are kept after landing.
- **No withdrawals** (USER DECISION 2026-12-05) still hold. `flb_input_new` is
  unchanged. The omission comment in `cfl/cfl_constructors.qv` still lists the
  six `_in` constructors that R130-CFL-ARENA-EXT now declares in
  `cfl/cfl_arena_constructors.qv`. It is a stale comment on a landed module,
  left for a follow-up.
- **Pin locks** merged without conflict. Totals against main:

  | Crate | Entries |
  |---|---|
  | `quirin-provider-fluent-bit` | 414 → 416 (+2 R130-INSTANCE-TRAIT) |
  | `quirin-provider-cfl` | 61 → 70 (+9 R130-CFL-ARENA-EXT) |
  | `qcore-provider-chunkio` | 48 → 49 (+1 R130-CIO-MODELS) |
  | `qcore-provider-cmetrics`, `qcore-provider-librdkafka` | unchanged |

- **Generated files.** `contract-inventory.lock`, `contract-load-path.json`
  and `providers/contract-views.lock` were regenerated on the merged tree with
  `providers/contracts.py sync` and `quirin-audit views --sync`. The views lock
  goes from 75 to 78 multi-module functions and from 79 to 82 checked
  relations (+1 R130-CIO-MODELS, +2 R130-INSTANCE-TRAIT). The report index was
  regenerated.
- **Hand-maintained lists.** `cycle19-resource-contracts.json` goes from 138
  to 140 modules, and each crate's own list keeps every card's lines.
- **Scoped gates.**
  - R130-CFL-ARENA-EXT's run on `c7ed089a1` exited 1 on one root test
    (`production_contracts_preserve_the_previous_resource_modes`). The test was
    fixed in `d012ea72f` and only the affected binaries were rerun.
  - R130-INSTANCE-TRAIT's first run failed three pinned `contract_inherit_*`
    expectations, which were updated in `1665d23db`. The rerun exited 0.

  The full gate on this tip is the evidence.

## Live-revision checks on the merged tip

`providers/contracts.py sync`: exit 0. `quirin-audit views --sync`: exit 0
(78 functions, 82 relations).

`quirin-audit pin --check` (logs in the integrator's `private/r130/`) exits 1
at every revision. Every listed entry is "not recorded" or a withheld entry,
and none is stale:

| Revision | fluent-bit not in force | cfl | ctraces | cmetrics | chunkio | librdkafka |
|---|---|---|---|---|---|---|
| `66910c10` | 17 | 0 | 3 | 0 | 0 | 0 |
| `046accf6` | 16 | 0 | 0 | 0 | 0 | 0 |
| `6d12f29c` | 16 | 0 | 0 | 0 | 0 | 0 |

These are the same counts as r129. None of the 12 functions this batch
declares is out of force at any live revision:

- `flb_output_new` is pinned with `--function` at all three revisions;
- `cfl_array_create_in` and `cfl_kvlist_create_in` are likewise pinned with
  `--function` at all three;
- the other nine are in force through the `1a9b0d532` identity.

## Open decisions raised by the batch

Carried from r129 and still open: withdrawing `flb_lua_tomsgpack`; one rule
for thread-local getters; FB-PLUGIN-CB-INIT-EXIT-CUSTODY.

New:

- **Built-in type targets for custody traits** (R130-CONST-REFINES-MUT, r131).
  C04.23.6 records the closed prelude, the per-module and per-declaration
  enabling, and the five refinement-consistency requirements.
- **`cio_chunk_is_locked`.** The const-model / mut-view mismatch waits on that
  relation layer.
- **CFL.**
  - `cfl_variant_create_from_array_in` and `_kvlist_in` hand over ownership
    depending on whether the result is NULL (CFL-RESULT-NULLNESS-HANDOFF).
  - The retaining arm (`referenced != 0`) of `_string_s_in` and `_bytes_in`.
  - Member-arena actuals (`list->arena`), which the arm classifier refuses.
- **Body checks.** Owned-unless declarations and trait impls are trusted
  assumptions that no body check validates.
