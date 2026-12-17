# CONFORMANCE-RECONCILIATION: the r0.3 acceptance record, re-read on 2026-12-17

Records card. Base `f1d65b9b5`. The r0.3 conformance record
([acceptance.json](../../reviews/r0_3/acceptance.json)) and the requirement rows
of the [acceptance matrix](../../reviews/r0_3/acceptance_matrix.json) had not
been reconciled since 2026-09-07; only R04 had been touched since (2026-09-28).
This card re-reads every requirement row and every open follow-up area against
the current tree and restates them. **Full conformance stays false and no row is
full.** Projection coverage is not safety coverage, Unknowns stay in the
denominator, and no corpus figure here is a new measurement.

What changed:

- [`scripts/reconcile.py`](scripts/reconcile.py) rewrote the hand-maintained
  requirement rows (`remaining_boundary`, the named support cells, evidence, and a
  `reconciled_2026_12_17` cause per row). It also rewrote acceptance.json's
  `findings` (mirrored from the rows), `open_followups` (now the ranked queue
  below), the new `closed_followups`, the run-metadata mirror (`validation`,
  `schema_versions.provider_packages`, `latest_verified_implementation_revision`
  `2e11d7902`, the fq15 landing gate) and a `reconciliation_2026_12_17` block.
  Each edit asserts what it replaces. The script touches no derived field:
  `scripts/ct_stage_summary.py --check` exits 0, and `build_matrix.py` carries the
  new rows verbatim. A regeneration without `--gate` differs only in
  `validation`, as it already did at base.
- One test, `compiler/tests/source_tasks.rs::checked_task_scalar_operand_refuses_literals_one_past_the_i32_extrema`,
  pins the refusing half of V06 route (a3). That message is unique to
  `source_tasks.rs::scalar_operand`. No other test reached it. This is the only
  code-adjacent change, and nothing changed under `crates/*/src`.
- [`queue.json`](queue.json) holds the ranked conformance queue.
  [`integration-amendments.json`](integration-amendments.json) registers its
  sixteen new trackers and amends two existing ones. Neither STATUS nor the
  amendments were applied.

Evidence was gathered by reading code, tests, Lean audits and reports. Three
read-only census passes covered the rows, and their load-bearing citations were
spot-checked: test and function names, the refusal sites, the audit counts and
the CT manifest stages. Nothing was re-measured. ChunkIO, CMetrics and the
configured Libevent profile are frozen profiles, so their figures are carried,
not re-checked.

## 1. Follow-up areas (13 before)

| Area | Before | After | Evidence | Residual tracker |
|---|---|---|---|---|
| unrestricted_c_indirect_access | typed access evidence open | **narrowed, open**. C02, C02-P, AG1, CG10 r1–r4 and W42–W44 landed. The opt-in route still has 2,154 Unknown rows with the indirect-access reason, 222 sole-blocked | [CG10 r4](../archive/gateway-and-clang/cg10-indirect-access-sole-residuals-r4/README.md) | CG10-INDIRECT-ACCESS-SOLE-RESIDUALS, W44-CALL-ARGUMENT-UNCONTRACTED, W43-INDIRECT-UNTYPED-SINGLE-ACCESS, CG10-BOUND-ROOT-NULLABLE-OR-TRACKED |
| unrestricted_c_custody_transfers | ten false-Safe patterns repaired; relational alias open | **narrowed, open**. The v1 may-alias rule, ALIAS-LOCALS, BORROW-LIVENESS, AG2 and K4/K5 landed. There is still no relational alias domain (7,440 corpus `unknown_alias` leaves at the W47 baseline) | [W47 alias census](../archive/waves-40-47/w47-alias-residuals-census/README.md) | C02-P-ALIAS-O, W47-ALIAS-FLOW-RESIDUALS, W47-ALIAS-CALLEE-BORROWED-CLOSURE |
| CORPUS-REPIN | re-measure the 185-unit corpus | **closed**. Re-pinned 2026-09-08, again in wave 9, and now measured by the live landing baselines | [corpus-repin](../corpus-repin/README.md), [wave9-corpus](../archive/early-waves/wave9-corpus/README.md) | none |
| E01-F1 | macro-expanded and K&R enumeration | **closed**. `legacy_enumeration.rs`; `e01_source_enumeration.rs` (`knr_definition_with_declarations_is_enumerated_but_not_analysed`); `AuditSourceEnumeration.lean`; denominator 4,775 → 4,921 | [E01-F1](../archive/early-waves/remaining-e01-f1/README.md), [E01-F1-RAW](../archive/early-waves/remaining-e01-f1-raw/README.md) | E01-F1-O |
| C02-P | borrowed pointer-field actuals | **closed**. `borrowed_actual.rs`; `borrowed_field_actuals.rs`; `QCore.BorrowedActual` in `AuditW4.lean` | [C02-P](../archive/early-waves/remaining-c02-p/README.md) | C02-P-ALIAS-O |
| O04 | per-arm discharge on four early-return arms | **closed and exceeded**. `o04_constructor_caller.rs`, `o04_arms.rs`, `o04_trace.rs`. STATUS last records `flb_input_chunk_create` function-level Unknown (W45-FB-RETRY-LIFETIME) | [O04](../archive/early-waves/remaining-o04/README.md), [O04-ARMS](../archive/early-waves/remaining-o04-arms/README.md), [O04-TRACE](../archive/early-waves/remaining-o04-trace/README.md) | O04-ARMS-O |
| T03 | source lowering for the mutex profile | **closed**. `source_mutex.rs`; `source_mutex.rs` tests (75); `checked_mutex_guards.rs` (7); all 11 mutex CT cases mapped and proof-bound | [T03](../remaining-t03/README.md), [T03-F](../archive/early-waves/remaining-t03-f/README.md), [CTP-3](../ctp-3-mutex-guard/README.md) | T03-GUARD-JOIN-O, MUTEX-SHARE-CROSS-TASK-BUFFER, CONF-MUTEX-SYNC-KINDS |
| P03 | filesystem and network confinement | **closed**. `confinement.rs`; `confined_process_execution.rs`; the cgroup pids quota is `execution_quota.rs::a_declared_quota_bounds_a_fork_storm_in_this_execution_only` | [P03](../archive/early-waves/remaining-p03/README.md), [P03-F](../archive/early-waves/remaining-p03-f/README.md) | P03-F-O |
| P01-F2 | bind manifests to the embedded template | **closed**. `embedded_template.rs`; `package_identity.rs::a_differently_templated_but_valid_package_is_refused_at_spawn` | [P01-F2](../archive/early-waves/remaining-p01-f2/README.md) | P01-F3-O |
| G03-F1 | checkout-root source sets | **closed**. `PROFILE_MANIFEST_VERSION` 2; `root_source_set.rs::a_checkout_root_source_set_audits_from_configuration_alone`; `AuditSourceRootAdmission.lean` | [G03-F](../archive/early-waves/remaining-g03-f/README.md) | none |
| G03-F2 | a second real CMake database | **closed (bounded)**. `libevent-core` reads Libevent's unmodified database, narrowed by a declared object prefix | [G03-F](../archive/early-waves/remaining-g03-f/README.md) | G03-F-O |
| REASON-CODES | implement the L21.1 vocabulary | **closed**. `reason.rs` (now 14 categories) on both carriers and bound into the task digest; `reason_codes.rs`; `AuditReasonCategory.lean`, `AuditReasonCarrier.lean`; GEN-REASON closed B2, the reachable B1 surface and B3 | [REASON-CODES](../archive/early-waves/remaining-reason-codes/README.md), [GEN-REASON](../archive/early-waves/wave9-gen-reason/README.md) | none for coverage. REASON-CODES-B1-CHANNELS is a reported-row-neutral error-channel item |
| T00-CT-SCHEMA | stage-derived CT manifest (T00.1–T00.9) | **closed for its schema scope**. `ct_acceptance_summary_is_derived_from_the_manifest`; T00.7 (proof) is now 50/50 through the CT proof-leg cards | [T00-CT-SCHEMA](../archive/early-waves/remaining-t00-ct-schema/README.md), [CTP-8](../ctp-8-ct24-proof/README.md) | T00.1/.2/.6/.8 were named open with **no ledger entry** and are now CONF-CT-SANITIZED-GATING |

Totals: 11 closed, 2 narrowed and still open, 18 new open areas. Two of those
are existing trackers (MUTEX-SHARE-CROSS-TASK-BUFFER and P03-F-O). Sixteen are
newly registered CONF-* trackers, which make up the ranked queue with the two
narrowed areas.

## 2. Requirement rows (17)

The **Cells** column shows a cell's status change. "Text" means only the cell's
test-stage or note text was corrected.

| Row | Status before → after | Cells | What changed in the boundary | Why still not full |
|---|---|---|---|---|
| R01 | repaired_model (=) | mechanized text | F01's finite-domain Rust/Lean correspondence (`lifetime_correspondence.rs`, `AuditLifetimeCorrespondence.lean`) is cited | no source lowering into `check_concurrent`, no native liveness observation, no refinement |
| R02 | repaired_model (=) | observation, mechanized text | T00's "no proof or gated sanitized evidence" is superseded: 50/50 proof legs; 4 task cases gated sanitized, 5 recorded_not_gated, 4 without. Loans, leases, error payloads and worker-error loans (CT03/07/17/16) are mapped | refinement, nested workers, loops in task scopes, no ScopedTaskLedger×mutex composition |
| R03 | checked_profile_added_model_only → **checked_profile_source_lowered_bounded** | source absent→**executed**, observation absent→**executed**, mechanized text | source route (T03/T03-F/T03-GUARD-JOIN/MUTEX-SHARE-CROSS); 11 mutex CT cases mapped and proof-bound; CT26/CT34/CT46 gated sanitized | no deadlock freedom (CT33 ranks only order locks), condvar/rwlock/try-lock refused, no task-ledger composition, two premises, refinement |
| R04 | partially_repaired (=) | observation text (renamed test) | the "only i32 and unit" sentence is restricted to the base sequential route. Scalar, float, record and buffer results are typed on the newer profiles. Runtime branches and record call values are admitted | recursion, closure values, mutation, cross-profile composition, unpinned Q500-1..4, V03 B-1/B-2, no soundness theorem |
| R05 | repaired_source (=) | mechanized absent→**executed** | `AuditSourceValidation.lean` reduced model cited | V04-F3 (first error only), probe matrix ungated, no refinement |
| R06 | repaired_model (=) | source note | `source.loop.v1` exists but unrolls constant bounds and never reaches the Exact/AtMost vocabulary | no source program reaches this vocabulary; no AtMost inference or identity discharge |
| R07 | repaired_consumers (=) | source text, mechanized absent→**executed** | route (a3) pinned both ways (V06 missed the acceptance test; this card adds the refusal test); reduced Lean range model | new literal routes not inventoried, probe rows ungated, no refinement |
| R08 | validated_bounded_consumers (=) | none | E01-B1, G03-F1 and G03-F2 are closed | E01-F2/F3/F4 and E02-F1/F2/F3 audits never done (now tracked); theorem proving and caller preconditions |
| R09 | reconciled (=) | none | the reason-code vocabulary is implemented | no diagnostic golden corpus, Q020/Q021 split, probes ungated |
| R10 | hardened_bounded_evidence (=) | none | P01-F2 closed; confinement (P03, P03-F, linux-admitted-v1 with seccomp); CORPUS-REPIN closed; Clang driver required on the current route | the pinned route's first-record configuration choice, stdin transport, opt-in confinement, trusted provenance |
| W01 | implemented_bounded (=) | source text (14 tests) | the artifacts were re-measured; C02-P landed | the two assumed premises, the hand-written reader, C02-P-ALIAS-O |
| W02 | implemented_bounded (=) | none | P01-F2 and P03 are closed; Pending for user-attached claims; publisher signatures for admitted releases | P03-F-O, legacy default, P01-F3-O |
| W03 | demonstrated_bounded (=) | none | G03-F1 and G03-F2 are closed | G03-F-O flags; Unknown-heavy, frozen profiles |
| W04 | audited_bounded (=) | none | E01-B1 is closed | the other capability audits |
| W05 | implemented_bounded (=) | none | the current route analyses every configuration | the pinned route's silent choice |
| W06 | implemented_bounded (=) | none | reason codes are implemented | V04-F3, Q020/Q021, ungated probe replay |
| W07 | discovery_only (=) | source absent→**executed** | O00-B01 superseded by O04 and its successors | the inventory was never re-censused; no model or mechanized inventory |

Summary: all 17 boundaries were restated. One status word changed (R03). Five
support cells moved from absent to executed (R03 source and observation, R05 and
R07 mechanized, W07 source). The other cell edits correct test names and counts.

The W rows are bounded-capability rows. Each of them reaches "full" only when
its recorded scope boundary is accepted as that requirement's scope. That is an
integrator decision, and this card does not make it.

## 3. Ranked conformance queue

Ranking: the number of requirement rows or evidence cells whose stated non-full
reason one deliverable card removes. A ranking is discounted where the work
cannot be one card. Source-to-trace refinement is the common terminal blocker of
six rows, but it has to be split, so it ranks after the single-card items. Full
entries, with the rows each one moves, are in [`queue.json`](queue.json).

1. **CONF-PROBE-MATRICES-GATED** (R05, R06, R07, R09, W06, W07). DISCHARGE: V04's
   28-row axis matrix, V05's loop probes, V06's literal rows, V07's 41 CLI
   probes, D01's attribution replay and O00's gateway probe cases run as
   workspace tests asserting code, message and span, so those six observation
   cells read executed. A probe whose recorded outcome no longer reproduces is
   reported, not silently re-pinned.
2. **CONF-CT-SANITIZED-GATING** (R02). DISCHARGE: CT14, CT16, CT20, CT37 and CT50
   join `SANITIZED_GATED_CASES`, or each records its host reason. CT01, CT12,
   CT13 and CT15 gain gated sanitized runs. CT02 and CT19 gain harness-checked
   native negative controls (T00.1/T00.2). T00.6 and T00.8 are closed or
   re-scoped with a reason. The manifest's recorded_not_gated count reaches 0.
3. **CONF-DIAGNOSTIC-GOLDENS** (R09, R04). DISCHARGE: a golden corpus pins (code,
   message, primary span) for at least one input per emitted Q code on every
   source route, including V03 Q500-1..4. A test refuses any emitted code absent
   from the §L21 table, and any table code that nothing emits.
4. **CONF-R05-ALL-AXIS-ERRORS** (R05, W06). DISCHARGE: validation reports every
   invalid axis declaration with its own span, with the accepted set
   byte-identical (differential over V04's matrix). The Lean model states the
   collected set, and V04-F3 is retired.
5. **CONF-Q020-Q021-SPLIT** (R09, W06). DISCHARGE: one code for the same refusal on
   every route, with identical coverage (the empty `contract { }` decided
   explicitly). Alternatively, a source-contract consumer lands and §L21
   records why the split remains.
6. **CONF-PINNED-ROUTE-CONFIGURATION** (R10, W05). DISCHARGE: `pinned_route.rs`
   selects a multi-configuration unit only by a declared configuration, or
   refuses it. The pinned artifacts are re-measured under invariant 3 with the
   diff archived.
7. **CONF-GATEWAY-FILE-TRANSPORT** (R10). DISCHARGE: the syntax and typed-AST
   phases read the declared file or a digest-bound copy, so
   `__builtin_FILE`/`__builtin_FILE_NAME` are answered from the compile-task
   identity. Pinned identities stay unchanged, or are re-pinned with the diff
   archived.
8. **CONF-OBLIGATION-AUDITS** (R08, W04). DISCHARGE: each of E01-F2/F3/F4 and
   E02-F1/F2/F3 receives the E01/E02 treatment (inventory completeness, a
   replay/cache mutation matrix with zero accepted mutations), or is recorded
   out of scope with a reason.
9. **MUTEX-SHARE-CROSS-TASK-BUFFER** (R02, R03). DISCHARGE: a task-route
   `own<Buffer>` crosses under a checked mutex with both ledgers checking one
   trace, `MUTEX_SHARING_GAP` is true, and a mapped CT case carries it with a
   proof leg.
10. **CONF-MUTEX-SYNC-KINDS** (R03). DISCHARGE: each `UnsupportedSynchronization`
    kind is either admitted (source form, checker rule, Lean theorem, sanitized
    run) or kept refused with the reason in §L16. Deadlock freedom is either
    scoped out or proved under the rank discipline.

Items 11–20: CONF-SOURCE-LOOP-BOUNDS (R06), CONF-NESTED-WORKERS (R02),
CONF-SCALAR-CALL-RECURSION (R04, with W48-QR-SCALAR-CALLS-FIELD-WRITE and
W48-QR-CLOSURE-VALUES), CONF-R07-LITERAL-ROUTES (R07), CONF-O00-RECENSUS (W07),
P03-F-O (R10, W02), CONF-LIFETIME-SOURCE-LOWERING (R01),
CONF-SOURCE-TRACE-REFINEMENT (R01–R05, R07; split per route, task route first),
then the two unrestricted-C areas, which their existing census trackers carry.

## 4. Boundaries of this card

- Closures cite landed code, tests and Lean, not mentions. A residual of a closed
  area stays in `named_followups`.
- T00.1/.2/.6/.8 and E01-F2/F3/F4 / E02-F1/F2/F3 were open without any ledger
  entry. That is the "a rule mention is not tracking" defect, and the new
  trackers repair it.
- CT-PROOF-NATIVE-REFINEMENT exists only in report follow-on lists. It is
  subsumed by CONF-SOURCE-TRACE-REFINEMENT, which registers the same work in the
  ledger.
- STATUS's "Registered follow-ups 1,169" was not edited. Applying the amendments
  adds 16 entries, and the integrator re-derives the figure at landing.
- Several `entry_points` line numbers (R05 `frontend.rs:1645-1671`, R07
  `driver.rs:1007` and others) have drifted. They were left as recorded; the
  boundary text names the current functions.
