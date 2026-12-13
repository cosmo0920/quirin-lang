# FL-04: PREMISE-FLOW-PRODUCTION-DISCHARGE (first slice)

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `56f0bf31b`, branch `card/fl-04-premise-flow-production-discharge`.
Follow-up `PREMISE-FLOW-PRODUCTION-DISCHARGE` (source
[premise-flow-operators](../premise-flow-operators/README.md); triage FT-3,
effort L, area gateway, no `depends_on`). It is the dependency of
`CJSON-REPRESENTATION-PROSE-AND-SOURCE-BINDING`,
`LIBC-READING-PREMISES-TYPED-DISCHARGE` and `PLUGIN-PREMISE-SOURCE-BINDING`.

## Increment paragraph

**FL-04 PREMISE-FLOW-PRODUCTION-DISCHARGE, first slice** (2026-12-13; base
`56f0bf31b`). A total-or-reject checked consumer for one frozen production
obligation: `cJSON_DetachItemViaPointer`'s resource-view premise
`detach_list_representation` (flow entry `decompose_detach_list_representation`,
nine atoms; inline guarded entry `detach_guarded`, 17 symbols). It replays the
whole source, the hypothesis graph, the legacy contract/premise/ABI load, the
flow-v1 entries and the guarded decomposition, requires complete
exact-Context `Warrant::Observed` evidence, classifies `Discharged`, `Open` or
`Refuted`, and invalidates by strictly advancing epoch with transitive recheck.
Held evidence is not source truth: a `Discharged` outcome contributes `Safe`
only with a sealed `SourceCorrespondence` for the same discharge digest and
Context, and nothing produces one yet, so every contribution is `Unknown`.
`QCore.PremiseFlowConsumer` (24 theorems, plus 4 generated vector theorems; 28 audited, no project axioms) is bound
to Rust by 42 decision vectors. No verdict, lock or pinned expectation moves.
The follow-up is amended to the correspondence producer, route adoption,
wider scope and lifecycle lowering.

## 1. Check before building

The entry was still open at base with the text the triage quoted: no
production semantic consumer existed (`grep -rn premise_flow_consumer` found
none at `56f0bf31b`); `guarded_decomposition::evaluate_proposed` and
`premise_flow::evaluate_proposed` return proposed evaluations only.

## 2. Review of the earlier session's commit `3ca1509cf`

An earlier headless session committed the consumer, its Lean model and
controls, then stopped on a quota limit without a report. Kept: the frozen
target, every admission check in `consume`, the sealed `CheckedDischarge` and
`InvalidationReceipt`, `invalidate`, the gateway dependency test and the Lean
refusal theorems.

**Unsound, fixed in `7c46d8250`.** `verdict_contribution` returned `Safe` for
any `Discharged` outcome in the exact Context and epoch. A `Discharged`
outcome rests only on `CheckedAtomEvidence` and `CheckedGuardedEvidence`,
plain structs with public fields that any caller fills with
`Warrant::Observed` (the tests did so with `observed://gateway/...`
references). Nothing checks that evidence against the C source, the cJSON
prose, the environment or every feasible path. That makes a finite fixture
universal source truth, which the follow-up forbids, and it breaks hard
invariant 2 (Safe only after all obligations discharge). The fix:

- `SourceCorrespondence` is a sealed receipt (private fields, no
  `Deserialize`, no constructor, `compile_fail` doc-test). It is the only path
  to `Safe`, and it has no producer in this slice.
- `verdict_contribution` and `compose_verdict` take
  `Option<&SourceCorrespondence>`. They contribute `Safe` only when the
  receipt names this discharge's digest and Context and every earlier
  condition holds. Otherwise they contribute `Unknown`, never `Unsafe`.
- Also fixed: `eval_flow_expr` indexed `entries[flow]`, which panics on an
  unresolved reference. It now evaluates such a reference to `Open`.
  `premise_flow::dependencies` already refuses one before evaluation.
- Lean parity was only stated: no vectors bound the Lean model to Rust. The
  pure decisions are now extracted and bound (section 4).

## 3. What changed, file by file

- `crates/qcore-contract/src/premise_flow_consumer.rs` (from `3ca1509cf`,
  amended): adds `SourceCorrespondence`, `safe_admitted` and
  `classify_outcome`, which `consume` now calls. `verdict_contribution` and
  `compose_verdict` take the correspondence. Unresolved flow references fail
  closed. The authority boundary is in the module documentation.
- `crates/qcore-contract/src/lib.rs`: `pub mod premise_flow_consumer;`.
- `crates/qcore-contract/tests/premise_flow_consumer.rs`: positive, negative,
  nine-coordinate, refutation and invalidation controls. The positive control
  now expects `Unknown` without correspondence, and a Safe caller is demoted.
  New `premise_flow_consumer_decision_vectors_hold`.
- `crates/qcore-contract/tests/vectors/premise_flow_consumer.vectors.json`
  (new): `safe_admission` (10 rows: all admitted, each condition flipped, none,
  all-true-but-revoked) and `classify` (all 32 flag combinations).
- `crates/qcore-c-gateway/tests/premise_flow_dependencies.rs`: the production
  binding test. The gateway's actual consultations of
  `cJSON_DetachItemViaPointer` close over all nine atoms in `direct` and
  `caller`, and over none in `unrelated`. The consumer discharges, the
  contribution is `Unknown`, invalidation reopens the discharge, and the
  gateway summary is unchanged.
- `proof/QCore/PremiseFlowConsumer.lean`, `proof/AuditPremiseFlowConsumer.lean`
  (new), `proof/QCore/Vectors/PremiseFlowConsumerVectors.lean` (generated),
  `proof/QCore.lean` (generated roots).

No other `crates/*/src` file changes, and no analyzer route calls the consumer.

## 4. Theorems (QCore.PremiseFlowConsumer 24, vectors 4; AuditPremiseFlowConsumer prints 28)

Admission refusals (`consume = none`): `zero_epoch_refuses`,
`out_of_scope_refuses`, `stale_identity_refuses`, `erased_legacy_refuses`,
`incomplete_context_refuses`, `foreign_context_refuses`,
`inadmissible_guarded_refuses`, `non_observed_atom_warrant_refuses`,
`non_observed_guarded_warrant_refuses`, `foreign_atom_context_refuses`.

Classification: `classify_refuted_wins` (a refuted flag always yields
`refuted`). `classifyFlags_discharged_all`: `discharged` implies nothing
refuted and flow, guards, alternatives and terminals all discharged.
`classifyFlags_discharged_flow` is its flow projection.
`discharged_implies_flow_supported`: a discharged `consume` has a supported
flow.

Verdict: `verdict_contribution_never_unsafe`.
`open_or_refuted_contributes_unknown`. `uncorresponded_contributes_unknown`
(new): without correspondence the contribution is `unknown`, whatever the
outcome. `revoked_or_stale_epoch_contributes_unknown`.
`safe_contribution_requires_all` (new): `safe` implies discharged,
corresponded, positive active epoch, equal epochs, complete expected Context,
equal Contexts and not revoked. `discharged_cannot_rescue_non_safe`.

Invalidation: `invalidation_foreign_context_refuses`,
`invalidation_non_advancing_epoch_refuses`,
`invalidation_returns_open_not_refuted` and
`invalidation_retains_downstream_recheck`, through
`GuardedDecomposition.dependency_is_marked_for_recheck`.

The generated vectors module adds `safe_admission_vectors_hold`,
`classify_vectors_hold` and their two count theorems, all by `decide`.

**Binding.** Rust `safe_admitted` and `classify_outcome` are the exact
decisions inside `verdict_contribution` and `consume`. The vector test runs
them over the same rows Lean checks. The Lean `consume` models the replay
checks (source, graph, legacy, flow, guarded) as Boolean premises, so their
Rust implementation is covered by the controls, not by the vectors.

## 5. Verdict movement

None. The consumer is not called by any analysis route. Every contribution
is `Unknown` because no `SourceCorrespondence` exists. No verdict lock,
contract, contract lock or pinned expectation changes.

## 6. What stays open (amended into the follow-up)

1. A producer of `SourceCorrespondence` for this target. It must be the only
   constructor, total-or-reject, with matching Lean and controls. It must
   establish exact C source, model, prose and environment correspondence for
   each of the nine atoms and 17 guarded symbols, over every feasible program
   path at the call site, in a nine-coordinate Context, with refutation
   controls. This is the natural home of
   `CJSON-REPRESENTATION-PROSE-AND-SOURCE-BINDING`, which can now target this
   consumer's discharge digest.
2. Adoption by a standing or provider route, with all-route parity and
   validated intentional verdict movement. The committed-matrix acceptance is
   the integrator's.
3. Declarations and views beyond the frozen `cJSON_DetachItemViaPointer`
   resource slice: the other proposed production flows (169 recorded by PREMISE-SYMBOLIC-ADOPTION), the bounds and
   model views, and the libc and plugin premise families.
4. Checked lifecycle lowering: fresh allocation identities, source-bound
   creation and release events, ownership and alias effects, lifetime and
   linear-use judgments, and versioned hypothesis retirement with complete
   dependent invalidation. The active production hypotheses stay unretired
   and Open.

## 7. Findings

- The `3ca1509cf` Safe path (section 2) was reachable only from tests, so it
  moved no verdict. It would have become a Safe-from-fixture route as soon as
  a caller adopted it.
- The first scoped gate (`private/gate-2`, tip `7c46d8250`) failed one Python
  test, `test_every_vector_file_is_audited_in_lean`: the audit must import the
  generated vectors module and print its theorems' axioms. Fixed in
  `b8360bf79` (audit 24 -> 28 theorems); the gate was rerun.
- The old gate output directory `private/gate` from the earlier session made
  `gate_scope.py --out` refuse (it creates the directory exclusively). This
  gate used `private/gate-2`.

## 8. Files likely to conflict

`proof/QCore.lean` (generated roots) and `crates/qcore-contract/src/lib.rs`
(one `pub mod` line). Regenerate the first; the second is additive.

## 9. Gate

All commands ran through `private/toolchain/env.sh`. The targeted rows ran on `7c46d8250`; the final scoped gate ran on `23abb10f3`.
Logs are under the worktree's `private/`.

| Command | Exit | Result |
|---|---|---|
| `gate_slot.py build -- cargo test -p qcore-contract --test premise_flow_consumer` | 0 | 6 passed |
| `cargo test -p qcore-c-gateway --test premise_flow_dependencies`; `cargo test -p qcore-contract --doc premise_flow_consumer` | 0 | 2 passed; 3 compile_fail passed |
| `gate_lean.py --module QCore.PremiseFlowConsumer --module QCore.Vectors.PremiseFlowConsumerVectors --audit AuditPremiseFlowConsumer.lean` | 0 | 24 theorems (before the vector audit fix), no project axioms |
| `cargo clippy -p qcore-contract -p qcore-c-gateway --all-targets -D warnings`, then `cargo fmt` | 0 | clean |
| `cargo clippy ... --target x86_64-pc-windows-msvc --keep-going -D warnings` | 0 | clean |
| `gen_decision_vectors.py --check` | 0 | 23 vector files |
| `llp64_fixture_scan.py --stdin` (changed tests) | 0 | 0 counted |
| `gate_scope.py --base 56f0bf31b --out private/gate-2` (tip `7c46d8250`) | 1 | Python 922, 1 failed (vector audit, fixed in `b8360bf79`); fmt, Clippy, Lean 653 audits, Rust suite 11,080 passed / 0 failed / 25 ignored (761 units), both probes exit 0 |
| `gate_scope.py --base 56f0bf31b --out private/gate-3` (tip `23abb10f3`) | 0 | fmt 0, Clippy 0, Lean 653 audits 0, Python 922 tests 0, Rust suite 761 units, 11,080 passed, 0 failed, 25 ignored, both reevaluation probes 0 |
| `check_lean_audits.py` (the gate's Lean step, through `gate_slot.py lean`) | 0 | 653 audits |
