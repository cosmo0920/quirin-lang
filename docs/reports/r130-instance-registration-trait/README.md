# R130-INSTANCE-TRAIT: custody traits, and `flb_output_new` / `flb_filter_new` through `InstanceRegistry`

Card of batch r130, base `9e1ef771a`. It supersedes R130-INSTANCE-SLOTS (which stopped before implementing) and R130-FLB-NEW-PENDING (which stopped on parity). It carries these USER DECISIONS of 2026-12-06:

- "A: impl per function";
- an impl may live in the declaring module;
- a trait may give items defaults, and an impl may override them;
- overriding is closed by default and opened by `quant #overwritable`;
- `#sealed` is valid only after `#overwritable` and re-closes an override, like `final` after `open` (this replaced an earlier, two-level `#sealed` reading);
- an impl that leaves out a required item invalidates the contract and fails the audit;
- a trait or an impl may inject a note or an additional contract clause;
- impl targets extend to built-in types. The user confirmed three rules for them: they opt in per declaration, they carry relations rather than per-body facts, and function-versus-type precedence goes through `#overwritable` / `#sealed`.

## Increment paragraph

**R130-INSTANCE-TRAIT** (USER DECISIONS 2026-12-06: per-function impls; impls in the declaring module; trait defaults with overrides; overriding closed by default, opened by `quant #overwritable` and re-closed by `quant #sealed`; a missing required item invalidates the contract; injected notes and clauses; built-in type targets with opt-in, relations-only, `#overwritable`/`#sealed` precedence; [report](../../reports/r130-instance-registration-trait/README.md)). This card adds custody traits to resource v1 (contract specification C04.23, rule 112). The forms are `trait NAME: resource_registration { ... };`, `impl TRAIT for FUNCTION { ... };` and `quant #via TRAIT;`. The inclusion elaborator resolves each binding to exactly one visible impl and lowers it into plain clauses (owner borrowed, the kept argument `resource_retained_by` the owner, the result `resource_return_interior(owner, nullable)`) plus a registration trace; the provenance is in `ContractInclusionEvidence::trait_bindings`. Every malformed or missing piece refuses the whole load (`QT001`-`QT016`), so the audit exits non-zero. Rule 12t decides the retention unchanged, and the holder's description carries the trace. A built-in type target is read and refused (`QT013`); its layer is designed in C04.23.6. Lean `QCore.CustodyTrait` covers resolution, the layers, injections and soundness over every lawful impl, with `propext` only. `quirin-provider-fluent-bit:fluent_bit/instance_registry.qv` declares `flb_output_new` and `flb_filter_new` through one `InstanceRegistry` trait, each with an impl overriding only the marked items (`list`, `owner_keeper`, `teardown`). They are pinned at `1a9b0d532` (416 pinned, 0 flexible), and `flb_output_new` is also pinned with `--function` at `66910c10`, `046accf6` and `6d12f29c`. Behaviour parity at `046accf6` over the nine defining and calling units (16 configurations) holds: all 418 function and 16 unit verdicts are identical, and only five unit reason counters move. R130-FLB-NEW-PENDING's Unknown -> Pending does not recur. The landed `flb_input_new` is unchanged; its conversion is a follow-up for the user.

## Why the existing forms could not state the registration

R130-INSTANCE-SLOTS's survey (its hand-back is not in the tree; each claim was re-verified here against the spec text and `contract_retained_by.rs`):

- **C04.14 `resource_retained_by(P, H)`.** `H` must be a parameter, `global`, `result` or a holder path rooted at a parameter (`contract_retained_by.rs` `declaration`, `paths_and_removals`). Nothing can say that the *result* is linked into `config->outputs`.
- **C04.14.2 (`result` as holder).** This needs `resource_return_owned(nonnull)` (the loader refuses any other result mode). Both constructors return a nullable instance owned by `config`'s list, not by the caller.
- **C04.14.3 path holders.** `resource_retained_by(config, config.outputs)` is an instance keeping its own owner. It would refuse at every exit as `retention-undecided`, even though it cannot dangle.
- **`resource_return_interior(config, nullable)`.** This keeps the lifetime link to `config` but records no slot and says nothing about `data`.
- **The landed `flb_input_new`** holds exactly these clauses under `resource_review_pending`. That hold is what moved `flb_output` / `flb_filter` Unknown -> Pending in R130-FLB-NEW-PENDING.

## What changed

**Mechanism** (contract specification [C04.23](../../QCORE_CONTRACT_SPEC_r0_3.md#c0423-custody-traits), rule [112](../../agents/gateway.md#constraint-112), Lean `QCore.CustodyTrait`):

- `trait NAME: resource_registration { ENTRY* };` declares a trait. Each item is `NAME: KIND [= DEFAULT];` and may be preceded by `quant #overwritable;`. `quant #sealed;` on a trait item is refused (`QT014`): nothing is open there to close.
- `impl [NS::]TRAIT for TARGET { ENTRY* };` declares one impl per function. It may sit in the declaring module or in a directly included one. Its items are `[quant #sealed;] NAME = VALUE;`. `TARGET` is an extensible sum, `FUNCTION | type TYPE`.
- `quant #via [NS::]TRAIT;` in a contract block binds the trait.
- **Injections**, in a trait or an impl, take two forms:
  - `quant #note "TEXT";` is inert. It goes into the evidence only.
  - `quant #inject CLAUSE;` is appended to the bound contract and loads as a declared clause. A registration clause is never injected (`QT016`).
- **Layers.** A binding applies its layers most general first; this card has one, the function impl. An item is open only when the trait marks it `#overwritable`, and the later layer wins on an open item. A `#sealed` override closes the item to every later layer (`QT015`). `#sealed` on the supply of a required item closes nothing and is refused (`QT014`). Overriding an unopened item is refused (`QT008`).
- **Built-in type targets** are read and refused (`QT013`). Their layer (opt-in, relations only, precedence through the layers) is specified as the extension point C04.23.6, not implemented. **This card took the "extensible sum" option, also for the later closed-prelude decision.** No relation item kind exists yet for a type impl to carry; R130-CONST-REFINES-MUT's carry-over relation is the first. A type impl with nothing to carry would be vacuous.
- Resolution is fail-closed and total-or-reject. Sixteen new loader codes, `QT001`–`QT016`, are listed in [diagnostics](../../agents/diagnostics.md#custody-trait-namespace-qt).
- The inclusion elaborator resolves a binding into plain resource v1 clauses plus a registration trace and the injected clauses. Its provenance is `ContractInclusionEvidence::trait_bindings`: items, supplied items, notes and injected clauses. It replays on recheck.

**The `resource_registration` capability** lowers each binding to:

- owner borrowed, because the instance and the processor it owns keep their own owner and cannot outlive it;
- the kept argument borrowed and `resource_retained_by(KEPT, OWNER)`;
- the result `resource_return_interior(OWNER, nullable)`;
- `resource_registered` and `resource_registered_slot`.

The loader (`contract_registration.rs`) admits the trace only beside exactly that lowering. A route that checks its source assumptions admits it only where the evidence names a binding (`QT012`). The gateway decides the retention with rule 12t's existing table; it adds no new decision. Its only change is the holder's description, which carries the trace (`retained_by::registration_holder_description`).

**Declarations.** `quirin-provider-fluent-bit:fluent_bit/instance_registry.qv` holds one `InstanceRegistry` trait and two impls. Each impl overrides only marked items:

| Item | Trait default | `flb_output_new` | `flb_filter_new` |
|---|---|---|---|
| `owner` (sealed) | `config` | default | default |
| `owner_slot` (sealed) | `config` | default | default |
| `retained` (sealed) | `data` | default | default |
| `retained_slot` (sealed) | `data` | default | default |
| `list` (`#overwritable`) | `inputs` | `outputs` | `filters` |
| `owner_keeper` (`#overwritable`) | `none` | `processor` | default (`none`) |
| `teardown` (`#overwritable`) | `flb_input_exit_all` | `flb_output_exit` | `flb_filter_exit` |

By hand, the declarations state only `output` / `filter` borrowed and `public_only` borrowed. Both carry `quant #view_of fluent_bit/null_deref.qv`. The bodies were read at `1a9b0d532`, and every citation was re-verified against the checkout (module header):

- `flb_output_new`: `config` at `src/flb_output.c:1313`, `data` at `:1365`, `mk_list_add` into `config->outputs` at `:1485`, the processor at `:1488` / `src/flb_processor.c:786`. Six failure arms after the allocation return NULL; none touches `config` or `data`.
- `flb_filter_new`: `config` at `src/flb_filter.c:496`, `data` at `:519`, `config->filters` at `:528`. It has no processor.

**Not claimed:**

- a non-NULL result;
- that the failure arms of `flb_output_new` release every member;
- a non-NULL processor;
- that the list's exit is the only teardown.

**Not changed:** the landed `flb_input_new` (see Follow-ups).

**Four instance kinds** (USER DECISION 2026-12-06: r131 declares `flb_custom_new`, `flb_output_new`, `flb_input_new` and `flb_filter_new` through this trait, converting the landed `flb_input_new`). The trait accommodates all four without a new opening. Bodies read at `1a9b0d532`:

| Constructor | `config` slot | `data` slot | List | Processor (`owner_keeper`) | Teardown | Impl it needs |
|---|---|---|---|---|---|---|
| `flb_input_new` (`src/flb_input.c`) | `:437` | `:525` | `config->inputs` `:707` | yes `:710` | `flb_input_exit_all` `:2219` | `{ owner_keeper = processor; }` |
| `flb_output_new` | `src/flb_output.c:1313` | `:1365` | `config->outputs` `:1485` | yes `:1488` | `flb_output_exit` `:1084` | this card |
| `flb_filter_new` | `src/flb_filter.c:496` | `:519` | `config->filters` `:528` | no | `flb_filter_exit` `:429` | this card |
| `flb_custom_new` (`src/flb_custom.c:157-223`) | `:187` | `:215` | `config->customs` `:220` | no | `flb_custom_exit` `:139` | `{ list = customs; teardown = flb_custom_exit; }` |

The sealed items (`owner`, `owner_slot`, `retained`, `retained_slot`) are the same for all four: `config`, `config`, `data`, `data`. The three marked items cover every difference.

One wording point: `flb_input_new` creates one instance per matching plugin and returns the last. C04.23.4 now says "one or more instances", and the lowering does not depend on the count. The schema doc comment on `qcore_schemas::retained_by::Registration` says the same.

## Omissions

None of the two candidates is omitted. The trait's `teardown` item is recorded and never consulted: a registration lives, for the analyser, until `config` is released. That is never earlier than the library ends it, so it is fail-closed.

## Call sites

[run/probe-call-sites.txt](run/probe-call-sites.txt). Both revisions have the same shape:

- `flb_output_new`: 6 calls in 6 files at `1a9b0d532` and `046accf6`.
- `flb_filter_new`: 5 calls in 5 files at both.

R130-INSTANCE-SLOTS's caller table is confirmed.

## Prediction

[PREDICTION.md](PREDICTION.md) (`3ece0634c`): `route system` / `none`, and identical verdicts on the parity selection.

The prediction held on the parity selection: every verdict is identical. The `system` half rests on the probe; the system route itself was not run (see Behaviour parity).

## Behaviour parity

The standard `quirin-audit current` route ([scripts/run-current.sh](scripts/run-current.sh), under `gate_slot.py audit`) was run on R130-FLB-NEW-PENDING's selection ([run/selection.json](run/selection.json)): the nine files that define or call either function at `046accf6`, all 16 of their configurations from the production compile database (sha256 `e2e24a04...`, [scripts/make_db.py](scripts/make_db.py)). Each side used its own binary, built with `cargo build --release --locked -p qcore-audit`:

- **base:** built from an export of `9e1ef771a` (`private/base-src`), sha256 `c892419c...`;
- **change:** built from the change tree after the pins and syncs, sha256 `57e3b6e1...`.

| Run | Exit | Units (Safe / Pending / prov. Unsafe / Unknown) | Review holds | Contracts pinned (in force at `046accf6`) |
|---|---|---|---|---|
| base | 0 | 0 / 0 / 6 / 10 | 11 declarations, 14 markers; 10 functions, 32 call sites | 1062 (1045) |
| change | 0 | 0 / 0 / 6 / 10 | 11 declarations, 14 markers; 10 functions, 32 call sites | 1064 (1047) |

**Diff** ([run/parity-diff.json](run/parity-diff.json), [scripts/compare_current.py](scripts/compare_current.py), exit 1 on any difference). There are 418 function rows and 16 unit rows. **No function verdict and no unit verdict moved.** The caller and definition rows ([run/base-callers.jsonl](run/base-callers.jsonl), [run/change-callers.jsonl](run/change-callers.jsonl)) are byte-identical. The only differences are five unit reason texts, all in units that call the two functions:

| Unit | Base reason counters | Change reason counters |
|---|---|---|
| `src/flb_lib.c` (both configurations) | 74 unsupported operations, 31 unresolved aliases | 76 unsupported operations, 31 unresolved aliases |
| `src/flb_help.c` (both configurations) | 204 unsupported, 114 unresolved | 202 unsupported, 112 unresolved |
| `plugins/custom_calyptia/calyptia.c` | 55 unresolved aliases | 56 unresolved aliases |

Where those counters come from:

- **`flb_lib.c`:** `flb_output` and `flb_filter` stay Unknown. Their call is now refused as `retention-undecided`: the owner `ctx->config` is not a tracked holder and `data` is a caller formal. Before, it was an uncontracted call. Nothing is held for review, so R130-FLB-NEW-PENDING's Unknown -> Pending does not recur.
- **`flb_help.c`:** the NULL-`data` calls are now accepted, which removes two refusals.
- **`calyptia.c`:** `setup_cloud_output` keeps its verdict. Its refusal now names the registration ("call to `flb_output_new` retains `ctx` in `config (registration via InstanceRegistry: the instance linked into config->outputs keeps it as ->data)`").

The user accepted movement at the call sites, and no verdict moved anywhere.

**Routes not run:**

- **The whole fluent-bit-system route:** it stalls on this host (brief).
- **`measure --declared`:** it cannot run here.
- **`src/fluent-bit.c`:** a gateway Unknown on this route (`-fPIE`), so its calls are never analysed.

The root and provider tests that load the module (`qcore_contract_corpus`, `contract_views`, the provider crate tests) are in the scoped gate below.

## Pin and provider checks

- `contracts.py sync` (first run): exit 1. It asks for the pin, as designed.
- `quirin-audit pin --source-root <1a9b0d532> --crate quirin-provider-fluent-bit`: exit 0. The crate has 416 pinned and 0 flexible; `+ flb_filter_new` and `+ flb_output_new` were added, and the lock change is insertions only.
- **Live revisions.** A read-only `pin --check` exits 1 at each revision, with only "not recorded" / "not in force" lines. `flb_filter_new` is in force at all three through the `1a9b0d532` identity. `flb_output_new` was not in force (source changed). Its body diff ([run/live-revision-bodies.txt](run/live-revision-bodies.txt), [scripts/bodies.py](scripts/bodies.py)) shows only removals:
  - the `ch_events` stores;
  - the `__EMSCRIPTEN__` arms;
  - `tls_crl_file`;
  - the throttle initialisation and its failure arm.

  `flb_processor_create` is identical. Custody is unchanged, so `pin --function flb_output_new` was run at each revision (exit 0, a new identity recorded). After the pins:

  | Revision | Recorded | Through another revision | Not in force | Stale |
  |---|---|---|---|---|
  | `66910c10` | 120 (was 119) | 279 | 17 (was 18) | 0 |
  | `046accf6` | 179 (was 178) | 221 | 16 (was 17) | 0 |
  | `6d12f29c` | 32 (was 31) | 368 | 16 (was 17) | 0 |

- `contracts.py sync` (after the pins): exit 0. `providers/contract-views.lock` went from 75 to 77 multi-module functions and from 79 to 81 relations (`null_deref_beside` 22 -> 24). The fluent-bit `contract-inventory.lock` and `providers/contract-load-path.json` were regenerated.
- `contracts.py check`: exit 0.
- `quirin-audit views --check`: exit 0 (77 functions, 81 relations).
- `cycle19-resource-contracts.json` names the module as `quirin-provider-fluent-bit:fluent_bit/instance_registry.qv`, the reference form every module that needs the load path uses. A path entry is refused with `QI013`, which was measured on the first change run.

## Lean

`proof/QCore/CustodyTrait.lean`, audited by `proof/AuditCustodyTrait.lean`. It needs only `propext` or no axioms, and has no placeholders. Its theorems:

- `resolve_ok_sound`;
- `override_admitted_only_for_marked` and `sealed_override_refused`;
- `required_item_supplied` and `missing_required_item_invalidates`. Soundness is stated only over well-formed impls.
- `marked_default_applies` and `every_resolved_impl_is_lawful`;
- for the layers: `override_needs_an_opening` (no override of an unopened item), `sealed_supply_closes_nothing` and `a_sealed_trait_item_is_refused` (`#sealed` only where something was opened), `no_override_of_a_sealed_item`, `sealed_then_overridden_is_refused`, `the_later_open_layer_wins`;
- for injections: `notes_are_inert`, `injections_keep_the_lowering`, `injected_clause_is_loaded`;
- `soundness_for_every_lawful_impl`, for every lawful assignment, whether built from defaults or overrides;
- `a_safe_path_never_releases_kept_data`, composed with `QCore.RetainedBy.a_safe_path_never_releases_a_held_identity`;
- `registration_controls`;
- the shipped trait's four checks: defaults lawful, both impls resolve, sealed override refused, missing item refused.

## Tests (existing binaries)

- `crates/qcore-contract/tests/contract_inherit.rs` covers:
  - elaboration and evidence;
  - a marked default that applies;
  - an admitted override of a marked item;
  - an override of a sealed item (`QT008`);
  - a missing required item (`QT009`), and that supplying it loads;
  - an unknown or repeated item (`QT006`) and wrong kinds (`QT007`);
  - an ill-formed trait (`QT002`) and an obligation (`QT010`);
  - no impl (`QT004`), an orphan impl (`QT011`), an unknown trait (`QT003`) and a twice-stated `#via` (`QT001`);
  - a trait and impl of an included module, with ambiguity (`QT005`);
  - no load path (`QI013`) and a hand-written registration (`QT012`);
  - malformed registration clauses;
  - a `#sealed` override of a marked item admitted, `#sealed` on a trait item (`QT014`), and a sealed override of an unmarked item (`QT008`);
  - injected clauses loaded and checked (a duplicate mode refuses; a registration injection is `QT016`), and notes inert (the same retaining table with or without them);
  - a built-in type target (`QT013`).
- `crates/qcore-contract/src/contract_trait.rs` unit tests cover the layered resolver: a `#sealed` override followed by another layer's override (`QT015`), the later open layer winning, and `#sealed` with nothing to close (`QT014`). With one layer per binding in this card, sealed-then-overridden is reachable only through the resolver's layer list. It becomes reachable from modules with type targets.
- `qcore_frontend::contract_trait` unit tests cover every form and the malformed ones.
- `crates/qcore-c-gateway/tests/retention_guard.rs` covers:
  - each slot kind: owner slot and processor slot discharge, and so do NULL and literal data;
  - a release of kept data while it is registered (`retention-released-while-held`);
  - registration on one arm only (a release on the NULL arm still refuses);
  - a caller-supplied owner (`retention-undecided`, with the trace);
  - an owner still holding at exit.
- `crates/qcore-audit/tests/contract_inherit_identity.rs` checks that `quirin-audit pin --check` exits non-zero on a missing required item (`QT009`), on an override of an unmarked item (`QT008`) and on `#sealed` with nothing to close (`QT014`), and loads once the impl is complete.

## Files likely to conflict

- `docs/QCORE_CONTRACT_SPEC_r0_3.md`: the new C04.23 section and the C04 intro. R130-CFL-ARENA-EXT also adds a C04 subsection, which may claim the same number.
- `docs/agents/rules/112.md`: a new rule id (renumbered from 111 at integration; R130-CFL-ARENA-EXT kept 111); the generated `docs/agents/gateway.md` and `docs/agents/README.md`; `docs/agents/rules/10j.md`; `docs/agents/diagnostics.md`.
- `crates/qcore-schemas/src/retained_by.rs` (the `registration` field) and `crates/qcore-schemas/src/contract.rs`.
- `crates/qcore-contract/src/contract_loader.rs` and `contract_inclusion.rs`.
- `crates/qcore-c-gateway/src/legacy_retained_by.rs`.
- `proof/QCore.lean`, which is generated.
- `providers/quirin-provider-fluent-bit/src/lib.rs`, `cycle19-resource-contracts.json`, `providers/contract-load-path.json`, `providers/contract-views.lock`, and the fluent-bit `contracts.lock` and `contract-inventory.lock`.
- `docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md` (row #46 only) and `docs/reports/INDEX.md`.

## Follow-ups

- **`flb_input_new` conversion (user decision; not done).** The landed declaration in `fluent_bit/input_instance.qv` would become `quant #via fluent_bit::InstanceRegistry;`, with `#include "quirin-provider-fluent-bit:fluent_bit/instance_registry.qv";` (the module would need publishing) and `impl InstanceRegistry for flb_input_new { owner_keeper = processor; };`. The other items keep their defaults: list `inputs`, teardown `flb_input_exit_all`; `src/flb_input.c:437`, `:525`, `:707`, `:710` at `1a9b0d532`. Its body creates **one instance per matching plugin** in a loop and returns the last. That is still one registration kind per instance on `config->inputs`, so the lowering holds for every instance. The `resource_review_pending` holds would go. `flb_input` in `src/flb_lib.c` would then move from Pending (held) to Unknown (`retention-undecided`, owner `ctx->config`).
- **Built-in type targets (next card, R130-CONST-REFINES-MUT on this tip).** Implement the C04.23.6 layer, as the user decided on 2026-12-06: "Closed prelude" and "enable explicitly per module or per function". R130-CONST-REFINES-MUT listed five needs. What this card provides for each:
  1. **Type targets with lifetime and type variables, and a view-type trait parameter.** Not here. The target sum and its `QT013` refusal are here.
  2. **Items a consumer reads (the `contract_views.rs` relation), not only lowered.** Not here. The capability item schema and the layered resolver are the place to add a relation capability.
  3. **Injection and `note`.** Done: `quant #inject` and `quant #note`.
  4. **Closed provenance with Lean witnesses.** Not here. The designated prelude module, one witness per impl and the refusal of a built-in-type impl elsewhere are specified in C04.23.6.
  5. **Hard failure in `views --check` and `contracts.py check`.** The loader's refusal already fails both, because both load through the elaborator. A relation consumer's own refusal is the next card's.

  Enabling is `quant #use TRAIT;` per module or `quant #via TRAIT;` per declaration. The matching rule is exactly one enabled, lawful impl. The next card must also lift `#via`'s at-most-once rule to once per trait.
- **Relation-trait requirements** (USER DECISION 2026-12-06, the five mathematical-consistency points). They are recorded in C04.23.6 for the card that implements relation traits:
  - one ordering: `V ⊑ M`, with the refining side on the right;
  - variance by role;
  - the refinement-type reading of `borrow const`;
  - propositional relation traits, admitted on at least one derivation, with a preorder proof and a stated chain policy;
  - relation items always sealed, with monotone enabling.

  Nothing in this card contradicts them. `InstanceRegistry` is data-carrying and keeps the exactly-one-impl rule.
- **CFL arena allocator trait.** C04.23.5 records the mapping: a selector item with per-call dispatch on the nullness of `arena`, beside this section's static binding. The integrator unifies it with R130-CFL-ARENA-EXT's mode.
- **`premise_metadata_bridge::inspection_probe`** blanks inclusion forms but not trait forms. No module that uses traits is in its premise-migration set. It would need the same blanking before one is added.
- `flb_output_new`'s failure arms leave instance members unreleased at `1a9b0d532` (R130-FLB-NEW-PENDING's source observation, not a validated defect).

## Gate

| Command | Exit | Counts / notes |
|---|---|---|
| `gate_scope.py --base 9e1ef771a --out private/gate` (first, on `83f4ba490`) | 1 | rust-suite 10822 passed, 3 failed, 25 ignored (733 units). The failures were pinned expectations, now fixed in `1665d23db`: `contract_inherit_parity`, `contract_inherit_qcore_provider` and `contract_inherit_adoption` did not count the custody-trait module among the elaborated manifest modules. Every other step exited 0, including provider-test (190 passed). Its logs were overwritten by the rerun. |
| `gate_scope.py --base 9e1ef771a --out private/gate` (rerun, on `1665d23db`) | **0** | fmt 0, clippy 0. rust-suite 0: 10825 passed, 0 failed, 25 ignored, 733 units. probes 0, 0. lean 0: 583 audits. python 0: 861 tests. provider package build/verify 0. provider-test 0: 190 passed, 1 ignored. provider fmt/clippy 0. Log `private/gate/gate.json`. |
| Windows-target Clippy (`CARGO_TARGET_DIR=private/win-target cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings`, via `gate_slot.py build`) | 0 | `private/winclippy.log` |
| LLP64 fixture scan over the changed test files | 0 | 0 counted |
| Targeted tests before the gate: `contract_inherit` (qcore-contract, 43), `retention_guard` (qcore-c-gateway, 4), `contract_inherit_identity` (qcore-audit, 3), `contract_trait` unit tests (frontend 3, contract 2) | 0 | `private/t*.log` |
| `lake build QCore.CustodyTrait`; axioms of `AuditCustodyTrait.lean` | 0 | `propext` only (24 theorems), the rest none |
| `contracts.py sync` (x3) / `check` | 1 (asks for the pin), 0, 0 / 0 | `private/sync{1,2,3}.log`, `private/check1.log` |
| `quirin-audit views --check` | 0 | 77 functions, 81 relations |
| `pin` at `1a9b0d532`; `pin --function flb_output_new` at three live revisions; `pin --check` there | 0; 0, 0, 0; 1, 1, 1 (only "not recorded" / "not in force") | `private/pin-*.log`, `private/check2-*.log` |
| `current` parity runs (base, change) and `compare_current.py` | 0, 0; 1 (unit reason texts only) | `private/parity/run-{base,change}/` |
| `apply_amendments.py --check`, `check_report_hygiene.py` | 0, 0 | |
