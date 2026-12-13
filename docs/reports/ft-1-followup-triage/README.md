# FT-1: Follow-up triage (indices 0–292)

## Increment paragraph

FT-1 (2026-12-13, base d861b75a6): triaged indices 0–292 (293 entries, `P02-FLAKE` through `W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS`) of `docs/reviews/r0_3/acceptance_matrix.json`'s `named_followups` against current code, rules, providers, proofs, and reports (records-only; no code, test, proof, provider, or STATUS changes). Classified 19 DISCHARGED and 2 SUPERSEDED (retired via `integration-amendments.json`), 15 STALE-WORDING (amended to current paths/counts without narrowing scope), 205 ACTIONABLE (ranked by value, effort, and dependencies with suggested 5-entry batches), 20 USER-GATED, and 32 BOUNDARY. Report, `triage.json`, and `integration-amendments.json` are in `docs/reports/ft-1-followup-triage/`.

## Scope and self-check

- **Base:** `d861b75a6fb07b599aff9cc37798c96e55a09a56`
- **Range:** indices `0..=292` (**293** entries) of `docs/reviews/r0_3/acceptance_matrix.json` `named_followups`
- **First ID:** `P02-FLAKE` (index 0) · **Last ID:** `W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS` (index 292)
- **Self-check:** `len(triage.json) == 293`, `len(set(ids)) == 293`, exact 1-to-1 ordered match with `acceptance_matrix.json[0:293]` verified programmatically.
- **What changed, file by file (records only; no changes under `crates/*/src`, `compiler/src`, `proof/`, `providers/`, or `docs/STATUS.md`):**
  - `docs/reports/ft-1-followup-triage/triage.json`: 293 per-entry triage records.
  - `docs/reports/ft-1-followup-triage/integration-amendments.json`: `quirin-amendments/2` ledger with 21 retirements and 15 amendments.
  - `docs/reports/ft-1-followup-triage/README.md`: this report.
  - `docs/reports/INDEX.md` and `docs/reports/README.md`: regenerated via `python3 scripts/build_docs_index.py`.
- **Theorems added:** none (records-only triage card; Lean audit count unchanged).
- **Rust binding / controls:** none (records-only triage card).

## Counts per class

| Class | Count | Action in `integration-amendments.json` |
|---|---:|---|
| `DISCHARGED` | **19** | `retire` |
| `SUPERSEDED` | **2** | `retire` |
| `STALE-WORDING` | **15** | `amend` |
| `ACTIONABLE` | **205** | none (ranked below) |
| `USER-GATED` | **20** | none (decision list below) |
| `BOUNDARY` | **32** | none (recorded as boundary) |
| **Total** | **293** | **36 ledger operations** |

## Retired entries (`DISCHARGED` and `SUPERSEDED`)

| ID | Class | Evidence |
|---|---|---|
| `T03-CT-REST` | `DISCHARGED` | All three mutex-family CT cases are now mapped: CT33 (wave 11), CT34 (wave 13), and CT46 (docs/reevaluation/ct_manifest.json: CT46 mapping_status='mapped', route='mutex_guard'; docs/STATUS.md:158 records 50/50 CT cases mapped, none unmapped). |
| `wave3-CT` | `DISCHARGED` | CT35/CT36/CT38/CT39 mapped in wave 8 and CT11 mapped in wave 26 (docs/reevaluation/ct_manifest.json: CT11 mapping_status='mapped', route='sequential'); the entry's own title already states 'row closed' (docs/reports/remaining-wave3-ct-integration/README.md). |
| `TRANSFER-DERIVATION` | `DISCHARGED` | QCore.Transferability decides both transferability matrices whole with checked-redundant composition, and its only cited remaining gate (CT46-MUTEX-CAPTURE for CT46) is now mapped and proved (docs/reevaluation/ct_manifest.json: CT46 mapped; docs/STATUS.md:158-160 records 50/50 mapped and 50/50 case-bound proof). |
| `D02-BUCKETS-LABELS` | `DISCHARGED` | HYGIENE-14 derived counts, CT-LABELS derived labels, HYGIENE-16 restored T00 coverage.json closing CT-LABELS-T00-REVERT (proof/QCore/BucketTally.lean), and all 50/50 CT cases are now mapped (docs/reevaluation/ct_manifest.json); remaining CT-LABELS-FLAKE was informational and is covered by constraint 16 (P02-FLAKE). |
| `LEASE-BOUNDARY-MUTATION-COUNT-OVERSTATED` | `DISCHARGED` | Discharged by DOCS-COMPACT-6 (docs/reports/docs-compact-6/README.md §2.2 and §6): docs/agents/rules/15n.md:22 now reads 'and **three of its five tests** were shown non-vacuous by mutating the arm'. |
| `GATEWAY-LEAN-ABSTRACT-NOT-EXTRACTION` | `DISCHARGED` | Discharged by DOCS-COMPACT-6 (docs/reports/docs-compact-6/README.md §2.5 and §6): docs/agents/rules/28.md:15-24 lists faithful C token/type extraction and Lean-model-to-Rust correspondence as trust premises, and docs/development/architecture.md:52 qualifies proof/ gateway modules as abstract rule theorems. |
| `RETURN-POSITION-SOUNDNESS-PREMISE-ELIDED` | `DISCHARGED` | Discharged by DOCS-COMPACT-6 (docs/reports/docs-compact-6/README.md §2.1 and §6): docs/agents/rules/5b.md:27 now states the theorem is '**conditional on TrackedBasesAreBound**' in the Lean module's own words. |
| `LEDGER-CT-ROW-LEASE-ARM-STALE` | `DISCHARGED` | Discharged by DOCS-COMPACT-6 (docs/reports/docs-compact-6/README.md §6): AGENTS.md and docs/STATUS.md no longer carry the stale TRACE-ALPHABET-LEASE-REFUSAL-UNEXERCISED clause. |
| `PROVIDER-CONFORMANCE-UNIX-ONLY` | `DISCHARGED` | Discharged on its first arm by DOCS-COMPACT-6 (docs/reports/docs-compact-6/README.md §8.2 qualified the carried 122 provider figure as Unix), and docs/STATUS.md:253-255 now names Ubuntu Clang 21.1.8 beside the current 224 provider figure. |
| `LEDGER-BINARY-COUNT-CORRECTED-IN-ONE-FILE-ONLY` | `DISCHARGED` | Discharged by DOCS-COMPACT-6 (docs/reports/docs-compact-6/README.md §6 and §7): docs/reports/wave33-close/binary-count-provenance.md was published beside the frozen close artifacts, and docs/development/increments/wave-33.md:37,99,112 all read '216 test executables / 227 result summaries'. |
| `WAVE-33-RECORD-FUSED-PARAGRAPH` | `DISCHARGED` | Discharged by DOCS-COMPACT-6 (docs/reports/docs-compact-6/README.md §6 and §7): docs/development/increments/wave-33.md:46 is now a blank line separating the two increment paragraphs, and the 216/227 binary counts are reconciled. |
| `DANGLING-THEOREM-CITATION-AFTER-LEAN-SWEEP` | `DISCHARGED` | Discharged by DOCS-COMPACT-6 (docs/reports/docs-compact-6/README.md §4 and §6): docs/reports/archive/language-and-tooling/lean-proof-integrity/README.md:59-60 now names both wave19-or-and-lowering/README.md and wave19-if-statement/README.md in its supersession list. |
| `MUTEX-SHARE-CROSS-INTEGRATOR-LIST-UNLANDED` | `DISCHARGED` | All three missing items from MUTEX-SHARE-CROSS's integrator list have landed: standing constraint 15o (docs/agents/rules/15o.md), Q600/Q610-Q627 diagnostics rows (docs/agents/diagnostics.md:131), and constraint 14's census bullet (docs/agents/rules/14.md:72-76). |
| `JPC-LEDGER-44-21-STALE` | `DISCHARGED` | Stale 44/21 joined-provenance figures are no longer present in AGENTS.md, docs/STATUS.md, or docs/development/increments/wave-36.md (verified 0 hits across all three files; wave-36 arbiters landed). |
| `STABILITY-REEVAL-1-RESIDUALS-ORPHANED` | `DISCHARGED` | Both orphaned names (CT10-REASON-ROW and MATRIX-UPDATED-STALE-AT-WAVE-27) were registered (and CT10-REASON-ROW since resolved by CT-REMAINING-IMPLEMENTATION), and docs/agents/operations.md:193-194 now states the close rule: 'Rehome every residual whose sole tracker is retired. Compare --residuals before and after removal.' |
| `FB-PLAN-STALE-RED-ASSERTION` | `DISCHARGED` | Discharged at wave 36 close: docs/plans/fluent-bit-system-coverage/README.md:55-57 now carries 'Historical note on FB-PLAN-GATE-HOST-TIMEOUT' recording the wave-35 poll(2) repair and explicitly states '(FB-PLAN-STALE-RED-ASSERTION resolved at wave 36 close)'. |
| `WAVE-36-CARDS-UNCHARTERED` | `DISCHARGED` | Both wave-36 arbiters (JOINED-PROVENANCE-CALL-FRAMES and W36-CORPUS-CONTRACTS-3) have landed with full reports (docs/reports/joined-provenance-call-frames/README.md, docs/reports/archive/waves-20-39/w36-corpus-contracts-3/README.md) and wave-36 increment records (docs/development/increments/wave-36.md). |
| `RDKAFKA-SORT-WITHDRAWN` | `DISCHARGED` | The inline function-pointer declarator blocker (LOADER-ABI-INLINE-FNPTR-DECLARATOR) was discharged by CG22-INDIRECT-CALLS-AND-CALLBACKS (which moved both callers to Safe), and providers/qcore-provider-librdkafka/contracts/librdkafka/topic_partition.qv:151-178 now declares rd_kafka_topic_partition_list_sort with resource_callback_invoked(cmp, _, _, opaque) under CG22-CALLBACK-REGISTRY-CONTRACT. |
| `GATE-ROW-SUMMARY-COUNT-UNCHECKED` | `SUPERSEDED` | Duplicate of GATE-SUMMARY-COUNT-LOOSE-GREP-ARTIFACT (index 203), which records the exact same 238-vs-240 loose-grep summary-count defect plus the wave-45 recurrence and names the same build_matrix.py --gate + summary.json discharge. |
| `AGENTS-MAP-FIGURES-UNDERIVED` | `DISCHARGED` | Discharged on its first arm: the repository map moved from AGENTS.md to docs/development/architecture.md and no longer carries hand-kept contract-corpus or gateway-module counts (verified docs/development/architecture.md:29-55). |
| `STATUS-SOURCES-CHECKPOINT-VS-LIVE-TRACKER` | `SUPERSEDED` | Exact duplicate of STATUS-SOURCES-CHECKPOINT-DIVERGES (index 212), registered in the same wave (wave 41) for the identical docs-structure-compression/rederive_status.py --check divergence against frozen status-sources.json. |

## Amended entries (`STALE-WORDING`)

| ID | What changed (scope preserved) |
|---|---|
| `D02-BUCKETS-STALE` | D02-B00-LEDGER-SNAPSHOT remains open (acceptance_matrix.json corpus.contract_modules is now 247 while corpus.contract_modules_per_directory and corpus.contract_clause_pin still reflect card B00's frozen 59-module ledger, per constraint 25), whereas the entry cites 69 modules and CT11/CT24/CT47 (CT is now 50/50 mapped, making D02-CTREASONS-ACCEPTANCE moot). |
| `DIFF-TOOL-CONTRACTS` | Successor DIFF-TOOL-CARD-DIFFS remains open, but the fourteen per-card artifact diffs moved from docs/reports/remaining-*/artifacts/ to docs/reports/archive/early-waves/remaining-*/artifacts/. |
| `WORKTREE-SUBMODULE-UNGATED` | scripts/gate_scope.py now checks submodules in its preflight phase before expensive steps, while manual cargo test runs and worktree creation still lack an automatic check (docs/agents/validation.md:65-68 keeps it open). |
| `GATEWAY-CONSERVATIVE-UNATTACHED` | The unattached 'conservative checker' sentence moved from AGENTS.md to README.md:9 ('provides a conservative checker for existing C') and still lacks a pointer to the rule-level abstract-model theorems. |
| `FOREVER-FOR-EXIT-EDGE-UNOWNED` | docs/agents/rules/5c.md:21-33 already narrowed 5c to while(1) and recorded for(;;), and scalar_route_exit_edge.rs:412 pins for(;;) without break; however legacy_c.rs moved to legacy_cfg_builder.rs and the for(;;) with break pin/Lean ownership remain open. |
| `GATE-EXIT-SWALLOWED-BY-PIPE` | scripts/gate_scope.py now captures every step's exit code to gate.json and refuses exit 0 unless all steps exit 0, while manual standing-gate runs remain governed by documentation only (docs/agents/validation.md:65-68). |
| `CORPUS-TOTALS-UNPINNED-BY-ANY-TEST` | Evaluation profiles (contract/evaluations/*/baseline.json, scripts/evaluation_profiles.py, scripts/land.py publish) now pin live corpus totals at publication time, though no cargo test binary asserts them directly and AGENTS.md no longer holds the headline figures (moved to docs/STATUS.md). |
| `INTEGRATOR-HEADLINE-COUNT-HAND-WRITTEN-UNCHECKED` | The hand-written named_followups count moved from AGENTS.md to docs/STATUS.md:164 ('Registered follow-ups \| 1,169') and still lacks a mechanical check tying STATUS.md to acceptance_matrix.json. |
| `POINTER-EMPTY-TARGETS-INVARIANT-UNSTATED` | AbstractPointer moved from legacy_c.rs:5257 to crates/qcore-c-gateway/src/legacy_transfer.rs:35-45 (now with derivation field) and still has no doc comment or debug_assert enforcing targets.is_empty() => (unknown \|\| may_be_null). |
| `ABSTRACT-POINTER-DEFAULT-IS-THE-UNSOUND-TRIPLE` | AbstractPointer moved to crates/qcore-c-gateway/src/legacy_transfer.rs:35-45 and still derives Default (producing the forbidden targets={}, unknown=false, may_be_null=false triple). |
| `Q-SPACE-EXTENSION-TALLY-HAND-KEPT` | The Q-space condition-extension tally moved from AGENTS.md to docs/agents/diagnostics.md and still lacks a mechanical cross-check against the diagnostics table rows. |
| `GATE-ROW-FIGURE-ATTRIBUTION-DRIFT` | The merged-gate row moved from AGENTS.md to docs/STATUS.md ('Latest validated gate'); lean_audits and clang keys are now required in --gate files, while summary/target keys and a check tying docs/STATUS.md to the cited gate.json remain unlanded (see STATUS-LATEST-GATE-STALE in FT-2..4). |
| `GATE-SUMMARY-PARSER-OK-ONLY` | scripts/run_test_binaries.py now parses every test-result summary (ok and FAILED) fail-closed and writes summary.json, superseding ad-hoc ok-only grep parsers; only historical merge messages retain the old defect. |
| `MERGED-GATE-ROW-LEAN-HAND-EDIT` | The merged-gate row moved from AGENTS.md to docs/STATUS.md ('Latest validated gate'), where STATUS-LATEST-GATE-STALE (in FT-2..4) tracks the same missing mechanical check tying STATUS.md prose to the cited gate.json. |
| `W43-LIBC-NAME-LIST-HOST-BOUND` | providers/quirin-provider-libc/libc-names.txt still exists and is host-generated, but scripts/libc_names.py does not exist at scripts/ and provider contracts have migrated from .qcore to .qv. |

## Ranked `ACTIONABLE` entries (S and M first, then L)

Ranked by value (soundness/verdict-moving/unblocking first), then effort (`S` < `M` < `L`), then dependency count.

| Rank | ID | Effort | Area | Depends on | Concrete next step |
|---:|---|---|---|---|---|
| 1 | `AUDITALL-TRIPWIRE-CONTROLS-UNCOMMITTED` | S | `proof` | — | Add committed negative control tests for AuditAll.lean's empty-count tripwires and warningAsError enforcement in scripts/tests/test_check_lean_audits.py. |
| 2 | `BUFFER-UNUSED-BIND-WERROR` | S | `runtime` | — | Either emit explicit (void) discards for unused bindings on plain source.buffer.v1 (as std_string_c_emit does) or refuse unused bindings at check time. |
| 3 | `CALL-FRAMES-FRAME-READER-PREMISE` | S | `gateway` | — | Add a mutation suite over frame_protected_locals' four exclusions driven from the call-frame side (or prove necessity for FrameRespecting). |
| 4 | `CALL-FRAMES-NO-SOURCE-FIXTURE` | S | `gateway` | — | Add a C-source integration test in crates/qcore-c-gateway/tests/ verifying a plain local survives a contracted call while an address-taken twin is poisoned. |
| 5 | `CT07-F02-PREMISE-PIN-IS-ERROR-BLIND` | S | `proof` | — | Strengthen compiler/tests/ct07_proof_leg.rs:606 to assert the exact lease-refusal error variant and index (index: 2) instead of is_err(). |
| 6 | `LEGACY-CFG-NODE-FIXTURES-SPELL-EVERY-FIELD` | S | `gateway` | — | Add LegacyCfgNode::plain(successors) in crates/qcore-c-gateway/src/legacy_c.rs and update test fixtures to use it. |
| 7 | `LOADER-ABI-MODES-CORPUS-PROPERTY` | S | `gateway` | — | Re-run the derivable-comparison census over the current 247-module contract corpus and verify whether all derivable comparisons remain nullability refinements. |
| 8 | `PROOF-GATED-LIVENESS-CHECK-FILE-SCOPED` | S | `tooling` | — | Scope the include_str! check in compiler/tests/ct_corpus.rs to the named test function body and reject #[cfg(...)] unless host-scoped, with mutation controls. |
| 9 | `PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE` | S | `tooling` | — | Reproduce under deliberate load and make the patched run_step recording in test_check_lean_audits.py thread-safe (e.g. Lock-protected list) without lowering worker count. |
| 10 | `RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED` | S | `gateway` | — | Add direct release_site unit tests on hand-built AbstractState for contained, field_links, and conditional_replacements, and instrument all seven disjuncts. |
| 11 | `RETURN-CALL-WHOLE-EXPRESSION-SINGLE-WITNESS` | S | `gateway` | — | Add a second independent test driving whole_expression_call's extent check or correct the docstring in return_position_modeled_call.rs. |
| 12 | `RETURN-POSITION-PREMISE-CONTRACT-ROUTE` | S | `gateway` | — | Audit all Stored/Removed declarations in the current contract corpus against TrackedBasesAreBound and add the contract route to docs/agents/rules/5b.md's trigger list. |
| 13 | `RETURN-REFUSAL-LEAK-REPORT-PREMISE` | S | `docs` | — | Correct the constraint-7 sentence, the two legacy_return_call.rs module notes, and QCore.ReturnPositionEscape's docstring/definition to match report_leaks. |
| 14 | `SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED` | S | `gateway` | — | Run the scalar-route-exit-edge census with branch pruning disabled to measure Safe-verdict dependence, then prove or record the branch-pruning premise. |
| 15 | `STD-BUFFER-EXTENT-REFUSAL-COST` | S | `runtime` | — | Short-circuit before vec![0u8; *extent as usize] in crates/qcore-core/src/std_buffer.rs:2708 (and nested paths) when extent is out of range, with bounded-cost regression tests. |
| 16 | `VERIFIER-HOST-EARLY-ARM-OVERLOAD` | S | `runtime` | — | Derive the early-arm elapsed-time guard in crates/qcore-verifier-host/tests/standalone_host.rs from the declared budget rather than a fixed 1s constant. |
| 17 | `STANDALONE-HOST-CLOSED-INPUT-LOAD` | S | `runtime` | `VERIFIER-HOST-EARLY-ARM-OVERLOAD` | Pin the 1s wall-clock bound against a measured margin or reopen the readiness-loop timing budget (coupled with VERIFIER-HOST-EARLY-ARM-OVERLOAD). |
| 18 | `CT-CTWIN-O` | M | `gateway` | — | Close CTWIN-PUBLISH-SCAN for parenthesised _Atomic(T) specifiers and improve CTWIN-BORROWED-ATTRIBUTION diagnostics. |
| 19 | `JOINED-PROVENANCE-CYCLE-SITES` | M | `gateway` | — | Key loop-created site provenance facts to the current generation and invalidate on generation shift, with Lean parity and re-measurement. |
| 20 | `KAFKA-MEM-FREE-SUMMARY-CONFLICT` | M | `gateway` | — | Propagate the delegate callee's declared release nullability into W4 summary derivation in legacy_summary.rs with Lean parity and re-pin. |
| 21 | `RECORD-BODY-TOTAL-OR-REJECT` | M | `gateway` | — | Extend TypedAccessModel::read_record_body to skip/mark nested aggregates and bitfields per-member rather than rejecting the whole record body, with Lean parity. |
| 22 | `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED` | M | `gateway` | — | Restrict loop-header body-edge deletion in legacy_transfer.rs (or prove it sound under a checked non-volatile premise) with Lean parity and a volatile-flag test. |
| 23 | `W43-COLLECTION-LOOP-SHAPES` | M | `gateway` | — | Add decrementing release sweeps (while(i-- > 0)) and member-bound collection loops, and unify the vacuity-aware zero fact with Lean parity. |
| 24 | `W43-COLLECTION-NAME-STORE` | M | `gateway` | — | Add a collection-store rule retiring p's binding into a refusal-bearing state (or proving p dead) on v[i] = p, with Lean parity and measured re-pin. |
| 25 | `W43-DESCRIPTOR-W4-SUMMARIES` | M | `gateway` | — | Add kinded W4 summary inference (sentinel-validated integer results, kind-preserving release summaries, and integer-formal retention checks) with Lean parity. |
| 26 | `W43-INDEX-TRAVERSAL-COMPUTED-POINTER-ACCESS` | M | `gateway` | — | Admit *(P +/- E) as a typed access through the step's derived binding carrying P's obligation, with Lean parity and measured re-pin. |
| 27 | `W43-INDEX-TRAVERSAL-CONDITION-WRITE` | M | `gateway` | — | Lower pointer-step writes (*p++) inside controlling expressions to read-then-step per successor edge with Lean parity and measured re-pin. |
| 28 | `W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE` | M | `gateway` | — | Exclude custody-carrying descriptor names from TraversalNames::scalars (or prove they always carry a target) with a loop-copied descriptor regression test and Lean parity. |
| 29 | `W43-INDEX-TRAVERSAL-FORMAL-COPY` | M | `gateway` | — | Give W4 summary derivation its own formal-copy binding signal in legacy_summary.rs so stepped formal-copy walks can be admitted as unbound with Lean parity. |
| 30 | `W43-INDEX-TRAVERSAL-FORMAL-STEP` | M | `gateway` | — | Extend formal pointer-step admission beyond discarded self-steps where no out-slot or entry custody is affected, with Lean parity and measured re-pin. |
| 31 | `W43-INDEX-TRAVERSAL-STEP-COMPUTED` | M | `gateway` | — | Admit pointer steps over typed member paths and neutral-call/scalar-access offsets with Lean parity and measured re-pin. |
| 32 | `W43-INDIRECT-PROTECTED-FORMAL-INCREMENT` | M | `gateway` | — | Narrow the formal-mutation gate to writes of the protected formal itself (not its pointee) with a typed route for (*n)++ / p->count++, Lean parity, and measured re-pin. |
| 33 | `W43-INDIRECT-UNTYPED-SINGLE-ACCESS` | M | `gateway` | — | Complete the access-path residual census on the opt-in current route and close remaining shape-admitted single-access blockers (pointer actuals, call-held, null-store owner premise). |
| 34 | `W43-LIBC-OUT-POINTER-ALIAS` | M | `providers/contracts` | — | Add a v1 mode for non-custody pointer-to-pointer outputs (covering backtrace and strto* endptr) with Lean parity, or record backtrace as a permanent refusal. |
| 35 | `W43-RETURN-COMPOUND-CALL` | M | `gateway` | — | Admit scalar casts around contracted call results inside compound return expressions (and declare top uncontracted callees like rd_file_stat/rd_fnv1a). |
| 36 | `RETURN-POSITION-TYPED-MEMBER-REACH` | M | `gateway` | `RETURN-POSITION-ESCAPE-UNREACHABLE` | Measure per-refused-premise reach over the pure field-chain return population before attempting any member-typing widening. |
| 37 | `W43-RETURN-ACCESS-OPERANDS` | M | `gateway` | `RETURN-POSITION-TYPED-MEMBER-REACH` | Address pointer-result return reads (W45-RETURN-POINTER-RESULT-READS) and bound-base return positions with Lean parity. |
| 38 | `BASE-CAUSE-SECOND-DISCOUNT-PARTIAL` | S | `gateway` | — | Stream the candidate record tag for the remaining base-type causes and re-run the second-discount reach census. |
| 39 | `CALL-FRAMES-ALLOWLIST-LOCAL-ONLY` | S | `gateway` | — | Encode the frame-filtered invariant in the type/assertion passed to Facts::step so redundancy is structural, or document it as a local backstop. |
| 40 | `CENSUS-UNEXPLAINED-LEAF` | S | `gateway` | — | Thread the parser's attributed statement line into classify_simple so for-clause leaves match census keys. |
| 41 | `COMPOSED-BODY-BARE-RENDER-INCIDENTAL` | S | `frontend` | — | Claim bare-name renders inside composed for bodies in body_string_use so the refusal is an explicit window rule, and update the pinning test. |
| 42 | `CONSTANT-DO-WHILE-LATENT-REACH` | S | `gateway` | — | Run an instrumented count of how many of the 15,053 do-while(0) expansions contain a tracked-identity release. |
| 43 | `CONSTANT-DO-WHILE-ZERO-SPELLINGS` | S | `gateway` | — | Run a preprocessed census of single-token integer constant do-while conditions across the 185 units and either record the set empty or widen with re-pin. |
| 44 | `CONTRACT-INHERIT-FLB-STRING-ASSUMPTIONS` | S | `providers/contracts` | — | When corpus scope reaches callers of flb_strdup/flb_strndup, attribute the delta against W4 summaries of the inline header bodies and decide whether to keep the contracts. |
| 45 | `CT-COMPOSED-NATIVE-SCRIPT` | S | `runtime` | — | Add a native byte-compared run of a composed-epoch failure-edge script, or record failure edges as a checked-only boundary. |
| 46 | `CT42-ARM-UNREACHABILITY-UNPINNED` | S | `runtime` | — | Add a test asserting derive_cells_of_admitted returns Ok for every admitted program in the std_socket fixture set. |
| 47 | `CT42-CELL-DERIVER-LEAN-PARITY-UNBOUND` | S | `proof` | — | Add a transcription pin or explicit transcription-premise sentence in crates/qcore-core/src/socket_footprint.rs (and align with LEAN-PARITY-TRANSCRIPTION-CENSUS). |
| 48 | `CT42-CONTROLS-NATIVE-UNRUN` | S | `runtime` | — | Add a workspace test compiling and running listener_question.qcore's emitted C under ASan/UBSan with byte comparison against the reference observation. |
| 49 | `CYCLE18-AGGREGATE-POLICY-OBLIGATION-SYNC` | S | `providers/contracts` | — | Feed source-bound discharges into cycle18-composition (updating the provider contract, inventory lock, and packages) or record in the aggregate report that per-obligation status is owned by cycle18-obligations. |
| 50 | `HOST-BACKOFF-FALLBACK-ARMS-UNDRIVEN` | S | `runtime` | — | Add a unit test driving backoff_until_ready's fallback arms with an injected descriptor set, or record them as a measured boundary. |
| 51 | `HOST-PIPE-CAPACITY-UNEXPLAINED` | S | `runtime` | — | Identify the kernel/sysctl/distro cause of the 8 KiB pipe capacity or measure on a second Linux host and record the comparison. |
| 52 | `HOST-ROW-STARVATION-DESCRIPTION` | S | `runtime` | — | Measure closed_input_does_not_mask_descendant_timeout_or_accept_a_partial_request on a quiet host with load average and UID process count recorded. |
| 53 | `JOINED-PROVENANCE-BOUND-COST-UNMEASURED` | S | `gateway` | — | Benchmark an adversarial CFG approaching the proved round bound in legacy_joined_provenance and record its wall-clock cost. |
| 54 | `JPC-CONSUMPTION-ONLY-IN-EXIT-CUSTODY` | S | `gateway` | — | Add a gateway test where a cyclic body's settled release changes a W4 derived parameter mode, or document exit-custody-only consumption. |
| 55 | `JPC-OFF-CYCLE-THEOREM-ACYCLIC-ONLY` | S | `proof` | — | Prove the per-node off-cycle property over Reach for graphs containing cycles elsewhere, or publish a provenance note beside joined-provenance-cycles/README.md. |
| 56 | `JPC-PREMISE-CENSUS-BLIND-TO-CYCLICITY` | S | `gateway` | — | Re-run the joined-provenance premise census emitting function name and cyclicity flag and publish the split. |
| 57 | `LEASE-BOUNDARY-MUTATION-EVIDENCE-UNSHIPPED` | S | `proof` | — | Ship a reproducible mutation script and per-test log beside docs/reports/archive/language-and-tooling/trace-alphabet-lease-boundary/ (without editing the frozen README). |
| 58 | `MUTEX-SHARE-CROSS-EMISSION-CHILD-ERROR-EXIT` | S | `frontend` | — | Measure whether a child ErrorExit inside with lock is reachable from source and either record the arm as a justified backstop or give child error exits join semantics. |
| 59 | `MUTEX-SHARE-CROSS-EMISSION-LOGGED-SEQUENCE` | S | `runtime` | — | Extend the emitted-C adjacency check in mutex_c_emit tests to payload read/write log pairs with mutation controls, or record non-mutex pairs as a measured boundary. |
| 60 | `MUTEX-SHARE-CROSS-UNMODELED-PLACE-UNMEASURED` | S | `frontend` | — | Measure whether any binding of a third sort can reach TransferKind::Unmodeled in lower_declared_share and either test it or prove it unreachable. |
| 61 | `PROOF-LEG-DIGEST-CROSSCHECK-TEXTUAL` | S | `proof` | — | Emit proof-leg digests from Lean elaboration into a checked manifest read by compiler/tests/proof_leg_digests.rs, or document the cross-gate premise in the test header. |
| 62 | `RETURN-CALL-SYNTHETIC-PLACE-PRESENTED` | S | `gateway` | — | Render __qcore_returned_value as 'the value this call returned' at diagnostic presentation sites in qcore-c-gateway. |
| 63 | `RETURN-CALL-W4-REACH-BLOCKED` | S | `gateway` | — | Run a body-refusal census over the Unknown callees appearing in return CALL(...) positions and publish the dominant refusal classes. |
| 64 | `RETURN-POSITION-ACCUSING-UNEXERCISED-IN-CORPUS` | S | `gateway` | — | Add a fixture-level corpus regression case exercising the accusing return-position arm and record it before widening member typing. |
| 65 | `SCALAR-ROUTE-ZERO-SPELLINGS` | S | `gateway` | — | Census single-token integer constant initializer RHS spellings across the 185 units and either record the set empty or widen is_null_constant with re-pin. |
| 66 | `SOCKET-CELL-COUPLING-UNPROVED` | S | `proof` | — | Add peer-coupling theorems to proof/QCore/StdSocket.lean (send admission depends on peer state, close on peer committed bytes) and cite them from socket_footprint.rs. |
| 67 | `W31-SIZE-SIBLINGS-REMAINDER` | S | `providers/contracts` | — | Read the three remaining size-sibling callees and land faithful .qv contracts or record per-callee blockers. |
| 68 | `W43-DESCRIPTOR-ACCUSING-ARMS-UNEXERCISED-IN-CORPUS` | S | `gateway` | — | Add a pinned or held-out real-code fixture exercising KindMismatchedRelease and UseAfterClose on a tracked descriptor or stream. |
| 69 | `W43-INDEX-TRAVERSAL-ACCUSING-UNEXERCISED-IN-CORPUS` | S | `gateway` | — | Add a pinned or held-out real-code fixture exercising invalid_release and use_after_release on a stepped pointer. |
| 70 | `W43-INDIRECT-ACCUSING-UNEXERCISED-IN-CORPUS` | S | `gateway` | — | Add a pinned or held-out real-code fixture exercising use_after_release through a typed indirect scalar access. |
| 71 | `W43-INDIRECT-OTHER-STATEMENTS` | S | `gateway` | — | Stream for-clause and synthetic-condition statements into the statement census and split the 'other' class by concrete shape before cutting an admission card. |
| 72 | `W43-RESULT-ALIAS-ACCUSING-UNEXERCISED-IN-CORPUS` | S | `gateway` | — | Add a pinned or held-out real-code fixture exercising InvalidRelease and UseAfterRelease on a declared derived result. |
| 73 | `CONTRACT-VIEW-TIMEOUT-POLICY-NATIVE-RERUN` | S | `runtime` | `CYCLE18-RETAINED-EVIDENCE-CONTRACT-PATHS` | Re-run quirin-audit timeout-teardown and cycle18-composition natively against canonical provider contracts and publish updated digests beside the frozen report. |
| 74 | `W43-DERIVED-SUMMARY-CONST-DROPPED-FROM-CHAIN` | S | `gateway` | `W43-RESULT-ALIAS-CONST-WRITE` | If W43-RESULT-ALIAS-CONST-WRITE lands a check reading const_dropped, recompute the flag for inferred summaries from the wrapper's declared ABI types (with Lean parity). |
| 75 | `ACQUIRE-NOMINAL-TYPE-UNPUBLISHED` | M | `frontend` | — | Publish a checked nominal result type through a checked acquire operation or callee declaration so explicit own<T> annotations type-check. |
| 76 | `AGGREGATE-VIEW-FIELD` | M | `frontend` | — | Extend last_view_uses to track views stored inside record fields, admit records on the composed string/buffer route, and prove window exactness in Lean. |
| 77 | `C-TYPE-QUERY-O` | M | `gateway` | — | Extend sizeof/_Alignof admission to complete records and fixed arrays with typed extent evidence and VLA refusal. |
| 78 | `CONDITIONAL-RELEASE-BY-LITERAL` | M | `providers/contracts` | — | Add literal-argument-conditioned release mode support (or improve W4 summary inference for unit-internal static helpers with flag parameters). |
| 79 | `CONSTANT-DO-WHILE-OTHER-CONSTANTS` | M | `gateway` | — | Design a separate card for while(1) exit-edge removal with an infinite-trace Lean theorem and measured corpus re-pin. |
| 80 | `CONSTANT-DO-WHILE-SUCCESSOR-ORDER` | M | `gateway` | — | Document which analyses depend on CFG successor order or land a scheduling-neutral pre-pass preserving AbstractState byte-identically. |
| 81 | `CONTRACT-INHERIT-NON-V1-CONSUMERS` | M | `providers/contracts` | — | Add per-consumer reading-equality gates over elaborated contract text for observation/lifecycle consumers that should support inheritance, or record them as refusing. |
| 82 | `CONTRACT-VIEW-BRIDGES-DECLARED` | M | `proof` | — | State the v1 custody semantics in Lean and derive each declared contract-view bridge rule from it. |
| 83 | `CONTRACT-VIEW-ERROR-RESET-RENAMED-EQUIVALENT` | M | `providers/contracts` | — | Retire the Chunk flavour's duplicate contract with archived parity (invariant 3) or add a checked renaming input from error_frame and delete error_state's duplicate declaration. |
| 84 | `CONTRACT-VIEW-SMALL-MODEL-UNPROVED` | M | `proof` | — | Prove the small-model lemma for the equality fragment in proof/QCore/ContractViewProjection.lean. |
| 85 | `CT10-TASK-FAILURE-LIFETIME` | M | `frontend` | — | Compose the generic task custody ledger with the explicit-layout bitfield source profile and test failed second-spawn cleanup with Lean parity. |
| 86 | `CT42-CELL-DUP-SOURCE` | M | `frontend` | — | Design a census-clean source form for duplicating an open descriptor with explicit second-name custody rules and Lean parity. |
| 87 | `E01-F1-O` | M | `gateway` | — | Share the marked -E preprocessor output between legacy_enumeration and gateway_c_location (E01-TAIL-COST-DOUBLE-PP / GATEWAY-LOCATION-SECOND-PREPROCESS). |
| 88 | `G03-F-O` | M | `gateway` | — | Evaluate and either prove preservation or permanently refuse each remaining compiler flag (-fvisibility=hidden, -flto, bare -O). |
| 89 | `HASH-CLAUSE-O` | M | `providers/contracts` | — | Extend literal-argument clause support for call-position and pairing constraints if needed by corpus contracts. |
| 90 | `HASH-CONTRACTS-O` | M | `providers/contracts` | — | Replace the retained-text size-0 directive with a proper contract vocabulary clause (HASH-CONTRACTS-CLAUSE) and evaluate flb_routes_mask_set_by_tag. |
| 91 | `JOINED-PROVENANCE-BOUND-DESCENT-PREMISE` | M | `proof` | — | Prove per-arm monotonicity of Facts::step's four arms and the null-edge exclusion in proof/QCore/JoinedProvenanceRoundBound.lean. |
| 92 | `LEAN-PERF-O` | M | `proof` | — | Profile and reduce Audit*.lean import fan-out (LEAN-PERF-AUDIT-IMPORTS) and CV quadratic build cost. |
| 93 | `LEAN-STATEMENT-SEMANTIC-REVIEW` | M | `proof` | — | Perform a bounded semantic review of every Lean theorem cited as a ground in docs/agents/rules/*.md and record any mismatches. |
| 94 | `LOCAL-ANNOTATION-SURFACE-BOUNDED` | M | `frontend` | — | Connect additional executable source routes' established value types to local annotation checking with reference and C-emission tests. |
| 95 | `LOOP-ON-COMPOSED-ROUTE-BODY-VOCABULARY` | M | `frontend` | — | Extend composed-route loop bodies construct by construct (string views, text lines, len bounds) with view_uses_at_any_depth window proofs. |
| 96 | `LOOP-PER-ITERATION-LOAN` | M | `frontend` | — | Add per-iteration borrow nodes inside the unrolled loop IR with exclusivity proofs against top-level loans in Lean (or record as a permanent boundary). |
| 97 | `LOOP-WINDOW-BODY-CUSTODY` | M | `frontend` | — | Emit LOOP-V1 per-iteration identity gates inside lend-structured and composed-string loop projections and lift the body-custody refusal. |
| 98 | `MK-PRINT-TAIL-ACTUALS` | M | `gateway` | — | Evaluate per-site variadic tail-actual admission alongside W44-TAIL-NAME-ACTUALS or record as a measured boundary. |
| 99 | `MUTEX-SHARE-CROSS-MULTI` | M | `frontend` | — | Extend thread scope share/under to multiple crossings or nested declaring children with measured inheritance rules and Lean parity. |
| 100 | `O03-REACTOR-SRC` | M | `frontend` | — | Derive the (target, errno) pair for reactor close-failure classification from the build profile and source-visible errno. |
| 101 | `OWNED-FIELD-LEND-WINDOW` | M | `frontend` | — | Generalize LendRange owner to a Place path in crates/qcore-core/src/std_buffer.rs, re-prove exclusivity over paths in Lean, and lift the Q051 refusal. |
| 102 | `OWNED-FIELD-LOOP-BODY` | M | `frontend` | — | Extend std_buffer::custody_operations_with_gates's Repeat arm to scope aggregate bindings and field paths per iteration with identity-gate verification. |
| 103 | `PIPE-CHAIN-O` | M | `frontend` | — | Close EXTERN-OUTCOME-WIDTH and SEQ-SCALAR-RESULT across sequential and composed routes. |
| 104 | `PIPE-OPERATOR-O` | M | `frontend` | — | Decide bitwise OR spelling and close remaining pipe-operator syntax residuals. |
| 105 | `PROD-CONTRACTS-O` | M | `providers/contracts` | — | Address CHAINED-TAIL-* residuals or split still-actionable items from deliberate non-declarations. |
| 106 | `RESOURCE-HELPERS-TYPED-ERRORS` | M | `frontend` | — | Add checked per-error-edge cleanup and typed error recovery for resource helper functions with Lean parity. |
| 107 | `RESOURCE-HELPERS-UNCALLED-PROOF` | M | `frontend` | — | Add universal entry-argument obligation checking for public/uncalled resource helpers with Lean parity. |
| 108 | `SLICE-PERMISSIONS-COMPOSED-LEND` | M | `frontend` | — | Define and prove a cross-model overlap rule relating lend byte ranges to borrow_utf8 exact windows, or record the Q077 refusal as a permanent boundary. |
| 109 | `T03-GUARD-JOIN-O` | M | `proof` | — | Key EndBorrow by holder in the concurrency model (B1) and add a guard-local transfer event (B2) with Lean parity. |
| 110 | `T08-SRC-O` | M | `frontend` | — | Connect CheckedRegionTaskCreditV1 to the region source route (CT23-T07-SEAM) or add per-edge error-credit splits (CT23-EDGE-SPLIT). |
| 111 | `TRACE-STDIO-O` | M | `runtime` | — | Promote conflicting_keys into an assemble-time gate (C-EMIT-CONFLICT-GATE) and migrate composed_std_io_c_emit onto merge (C-EMIT-COMPOSED-VIA-MERGE). |
| 112 | `TSAN-ALLOC-FAILURE-ARM-SINGLE-THREADED` | M | `runtime` | — | Add a TSan failure-arm row over an allocation failure occurring while a worker thread is live, or record single-threaded allocation failure as permanent. |
| 113 | `TYPEDEF-ANONYMOUS-AGGREGATE-UNREACHED` | M | `gateway` | — | Add a canonical synthetic tag keyed on typedef name in TypedAccessModel (reproduced across W4 and certificate replay) or record the 158 leaves as a permanent boundary. |
| 114 | `W43-LIBC-DLSYM-HANDLE-LIFETIME` | M | `providers/contracts` | — | When declaring dlopen/dlclose, model dlsym's result as derived from the handle so post-dlclose symbol use flags use_after_release, or record corpus evidence. |
| 115 | `WRITE-LEND-EXERCISE-LOAN-BYTE-READ` | M | `frontend` | — | Define and prove a cross-model rule relating counted read shares to byte ranges and admit byte reads through borrow<Buffer>. |
| 116 | `WRITE-LEND-EXERCISE-OWNER-BYTE-WRITE` | M | `frontend` | — | Add per-byte owner exclusion using ownership::axes_overlap and admit owner byte writes outside active leases with Lean parity. |
| 117 | `WRITE-LEND-RELEND` | M | `frontend` | — | Add narrowing sub-lend support inside the lend-extended cycle-3 ownership IR with exclusivity proofs in Lean. |
| 118 | `CONTRACT-VIEW-CHUNK-CLOSE-BACKEND-COVERAGE` | M | `providers/contracts` | `CHUNK-LIFECYCLE-CLOSE-PATHS-UNCOVERED` | Add a checked view projection from source-checked filesystem/other-backend cio_chunk_close declarations to resource_open_close, or narrow the view with an explicit backend premise. |
| 119 | `GATEWAY-LOCATION-O` | M | `gateway` | `E01-F1-O` | Eliminate the second marked -E preprocess by reusing legacy_enumeration's marked output (GATEWAY-LOCATION-SECOND-PREPROCESS). |
| 120 | `W43-INDEX-TRAVERSAL-CONDITION-UNTYPED` | M | `gateway` | `RECORD-BODY-TOTAL-OR-REJECT`, `TYPEDEF-ANONYMOUS-AGGREGATE-UNREACHED` | Re-measure untyped condition accesses after reader repairs or admit pointer-valued member null tests in conditions with base obligations and Lean parity. |
| 121 | `W43-INDEX-TRAVERSAL-STEP-UNTYPED` | M | `gateway` | `RECORD-BODY-TOTAL-OR-REJECT`, `TYPEDEF-ANONYMOUS-AGGREGATE-UNREACHED` | Re-measure after declaration-reader repairs (RECORD-BODY-TOTAL-OR-REJECT, TYPEDEF-ANONYMOUS-AGGREGATE-UNREACHED) and evaluate void* steps under a byte-arithmetic premise. |
| 122 | `WINDOW-FIELD-PATH-REFUSED-NOT-WINDOWED` | M | `frontend` | `OWNED-FIELD-LEND-WINDOW`, `OWNED-FIELD-LOOP-BODY` | Generalize LendWindow keys and crossed_lend_windows to field paths when lifting OWNED-FIELD-LEND-WINDOW or OWNED-FIELD-LOOP-BODY. |
| 123 | `BASE-TYPE-CENSUS-FILE-SCOPE-APPROXIMATE` | S | `tooling` | — | Compare the file-scope table against a Clang-derived file-scope set or record the split as bounded in the refusing direction. |
| 124 | `CENSUS-DECLARATION-WINDOW-APPROXIMATE` | S | `tooling` | — | Give the Declaration arm its own window in the indirect-access census script or explicitly exclude it from that census axis. |
| 125 | `CENSUS-TWO-PREMISE-READINGS` | S | `docs` | — | Clarify in docs/agents/rules/5.md which admissions read FunctionTypes::may_bind versus UntrackedBases::never_bound (or prove agreement where consulted). |
| 126 | `CLANG-RECORDING-UNBOUND-TO-ITS-RUN` | S | `tooling` | — | Add a run-identity field (commit SHA + run stamp) to clang-version.txt and gate.json and verify agreement in build_matrix.py::clang_recording() with a mutation test. |
| 127 | `CONSTRAINT-14-WORD-COUNT-CASE-FILTERED` | S | `tooling` | — | Add a test in scripts/tests/ deriving the reserved-word count from is_reserved_source_word and failing if docs/agents/rules/14.md disagrees. |
| 128 | `CPROFILES-STRAY-DUPLICATE-TREE` | S | `docs` | — | Record OTEL-PROTO-AUDIT's finding (root lib/cprofiles/cprof_*.c compiled, lib/cprofiles/src/ unused) in the corpus conventions doc and retire this entry. |
| 129 | `CT-COMPOSED-NATIVE-APPLE` | S | `CI` | — | Run cargo test -p qcore-compiler on macOS CI covering the composed-epoch native runner's gated tests and record the result. |
| 130 | `CT-FIXTURE-EXTERNAL-READERS` | S | `tooling` | — | Add a test in compiler/tests/ct_corpus.rs (or scripts/tests/) that asserts every include_str! of fixtures/ct/ outside ct_corpus.rs is explicitly declared. |
| 131 | `CT-UNMAPPED-LABEL-MACHINERY-HAS-NO-LIVE-INSTANCE` | S | `tooling` | — | Add explicit zero-sum and ct_unmapped==0 assertions beside unmapped_labels(ROOT)=={} in scripts/tests/test_ct_stage_summary.py and record scratch-only verification. |
| 132 | `CYCLE18-RETAINED-EVIDENCE-CONTRACT-PATHS` | S | `tooling` | — | Regenerate retained Cycle 18 configs against canonical provider contract paths or add a digest-bound path-relocation input to quirin-audit cycle18-composition. |
| 133 | `D02-DIMENSIONS-FOLLOWUP-COUNT` | S | `tooling` | — | Add derivation checks for requirement_evidence_cells, ct_cells, and unverified_spec_items to scripts/tests/test_build_matrix_sections.py. |
| 134 | `DECISION-ALSO-REGISTERED-AS-FOLLOWUP` | S | `tooling` | — | Define single ownership between reconciliation deferred_decisions and named_followups and enforce a cross-check in scripts/reconciliation_sweep.py. |
| 135 | `DO-WHILE-ACYCLICITY-SCRIPT-PREMISE-STALE` | S | `docs` | — | Add a provenance note beside docs/reports/c-gateway-constant-do-while/scripts/acyclicity.py (constraint 21) noting JOINED-PROVENANCE-CYCLES's re-derivation. |
| 136 | `DOCS-COMPACT-4-TABLE-SYNC` | S | `docs` | — | Audit integrator-addressed items across a recent wave range and record whether reconciliation_sweep.py has closed table-sync loss. |
| 137 | `DOCS-COMPACT-O` | S | `tooling` | — | Add an explicit 'is third_party/libevent initialised?' precondition to the submodule pin check so uninitialised worktrees fail with a clear diagnostic. |
| 138 | `GATE-SUMMARY-COUNT-LOOSE-GREP-ARTIFACT` | S | `tooling` | — | Add a required summaries key in build_matrix.py --gate verified against scripts/run_test_binaries.py's summary.json so hand-summed loose-grep counts are refused. |
| 139 | `INDIRECT-EXCHANGE-PROXY-EXCH-ARM-UNTESTED` | S | `tooling` | — | Validate the census-2 EXCH arm on the next admission card covering a complete census-2 shape and record predicted vs measured outcomes. |
| 140 | `INTEGRATION-TIP-CITATION-UNREACHABLE` | S | `tooling` | — | Require integration/gate.json (and scripts/land.py) to record the in-history merge SHA or state the pre-amendment tip convention explicitly. |
| 141 | `JPC-40-UNARCHIVED` | S | `docs` | — | Add the two reducer scripts and logs under docs/reports/joined-provenance-cycles/ or publish a provenance note restating both numbers as measured-once. |
| 142 | `JPC-TRANSFERSOUND-UNNAMED-PREMISE` | S | `docs` | — | Publish a premise-list addendum beside docs/reports/joined-provenance-cycles/README.md naming TransferSound (or discharge it against the shipped transfer). |
| 143 | `JPC-UNIQUENESS-ENTRY-AGREEMENT-UNSTATED` | S | `docs` | — | State the entry-agreement hypothesis and entry-seed equality wherever acyclic_solution_is_unique is cited. |
| 144 | `LEASE-BOUNDARY-TRANSCRIPTION-PREMISE` | S | `docs` | — | Carry QCore.TaskTraceLeaseBoundary's transcription premise sentence into docs/agents/rules/15n.md (or bind flagshipRun via compiler/tests/proof_leg_digests.rs) and regenerate rule docs. |
| 145 | `LEDGER-TSAN-BOUNDARY-SENTENCES-STALE` | S | `docs` | — | Update compiler/tests/ct07_proof_leg.rs:72 to cite TASK-ROUTE-TSAN / TSAN-ROWS-2 instead of retired TASK-ROUTE-TSAN-SEGV and add an addendum note beside the frozen CT07 report. |
| 146 | `MUTATION-HARNESS-STALE-ARTIFACTS` | S | `tooling` | — | Add a Python test under scripts/tests/ scanning tracked mutation harnesses and failing on mtime-preserving restores (copy2, cp -p, mv without touch). |
| 147 | `MUTEX-SHARE-CROSS-EMISSION-APPLE-RUN` | S | `CI` | — | Run the CT corpus test on macOS CI and record CT46's byte comparison (with detect_leaks=0 noted). |
| 148 | `MUTEX-SHARE-CROSS-EMISSION-WINDOWS-RUN` | S | `CI` | — | Run ct_manifest_and_fixture_set_agree_and_mapped_cases_execute on Windows CI with cl.exe and record CT46's byte comparison. |
| 149 | `RECONCILIATION-VERIFY-CLAIM-PERISHABLE` | S | `tooling` | — | Add a commit-pinned verification mode to scripts/reconciliation_sweep.py --check so frozen close records verify against their own close revision without going permanently red on later compactions. |
| 150 | `REPORT-REGISTERED-CLAIM-UNCHECKED` | S | `tooling` | — | Add a check in scripts/reconciliation_sweep.py flagging backticked follow-up names marked 'registered' that are absent from acceptance_matrix.json, with a mutation test. |
| 151 | `RESIDUAL-DISCOVERY-CHECK-LOST-ARM-OVERBROAD` | S | `docs` | — | Record check_residuals.py as a one-shot migration artifact beside the frozen script (or publish a class-aware companion check). |
| 152 | `RESIDUAL-QUIET-BY-PROSE-MENTION` | S | `tooling` | — | Update scripts/reconciliation_sweep.py --residuals to match against named_followups entry IDs and report prose-only mentions in a separate bucket, with a mutation test. |
| 153 | `RETURN-CALL-PIN-CONTROL-UNANCHORED` | S | `docs` | — | Cite the pre-card commit and archived verdict in neutral_expression_positions.rs's test comment or state the co-movement boundary. |
| 154 | `SINCE-EMPTY-WINDOW-PROPERTY-REHOMED` | S | `tooling` | — | Add a --since empty-window loud-failure test in scripts/tests/test_reconciliation_sweep.py or record --range as the intended home. |
| 155 | `STATUS-SOURCES-CHECKPOINT-DIVERGES` | S | `docs` | — | Publish a provenance note beside docs-structure-compression/status-sources.json clarifying that --check is a frozen checkpoint tool expected to diverge on later waves. |
| 156 | `SWEEP-SEPARATOR-ITEM-ARTIFACT` | S | `tooling` | — | Add a narrow syntactic exclusion in scripts/reconciliation_sweep.py for punctuation-only blocks with a non-vacuity test, or record the artifact as permanent. |
| 157 | `TASK-ROUTE-TSAN-WINDOWS-APPLE-RUN` | S | `CI` | — | Widen cfg for macOS in compiler/tests/task_route_tsan.rs, run on macOS CI, and record which TSan rows reproduce. |
| 158 | `TSAN-DIAGNOSIS-WAS-LOST-THEN-CONTRADICTED` | S | `tooling` | — | Add a prose-marker check (e.g. 'is recorded as open') to scripts/reconciliation_sweep.py or record that only named follow-ups are swept. |
| 159 | `TSAN-FAILURE-ARM-COHORT-SUPPLIED-BY-HAND` | S | `tooling` | — | Derive expected cohort counts from TrySpawn spans preceding the first Join in the checked task IR and assert against SUBJECTS/failure_arms literals. |
| 160 | `UNCARDED-BLIND-TO-MERGE-PROSE` | S | `tooling` | — | Add a git show --cc combined-diff check mode to scripts/reconciliation_sweep.py to surface integrator-authored hunks inside merge commits. |
| 161 | `VERIFIER-HOST-READINESS-APPLE-UNRUN` | S | `CI` | — | Run cargo test -p qcore-verifier-host on macOS CI (including the large-response control) and record the result. |
| 162 | `W37-SUBSTITUTION-SET-EQUALITY-UNARCHIVED` | S | `docs` | — | Publish the position-set equality recomputation beside docs/reports/w37-corpus-contracts-4/ (constraint 21). |
| 163 | `W43-INDIRECT-FORECAST-CENSUS-WINDOW` | S | `tooling` | — | Record whole-statement chains beside the gate's own window in indirect_census::record and re-run forecast validation. |
| 164 | `WINDOWS-COHERENCE-GATES-UNCARDED` | S | `docs` | — | Publish a short retrospective report for commit 37bc9004 documenting the deliberate windows_threads.rs pin sync and the #[cfg(unix)] provider exclusions. |
| 165 | `WRITE-LEND-EXERCISE-WINDOWS-RUN` | S | `CI` | — | Run two_threads_write_disjoint_bytes_of_one_object_sanitized on Windows and macOS CI and record byte-comparison results. |
| 166 | `WRITE-LEND-TASKS-WINDOWS-RUN` | S | `CI` | — | Run the write_lend_tasks native test on Windows CI with cl.exe and record the byte-comparison result. |
| 167 | `WRITE-LEND-WINDOWS-RUN` | S | `CI` | — | Run the write_lend native test on Windows CI with cl.exe and record the byte-comparison result. |
| 168 | `INTEGRATION-GATE-CLANG-CLAIM-BORROWED` | S | `tooling` | `CLANG-RECORDING-UNBOUND-TO-ITS-RUN` | Bind clang-version.txt to its gate run via a shared run identity (commit/timestamp/run dir) checked in docs/reports/remaining-d02/build_matrix.py. |
| 169 | `MATRIX-UPDATED-STALE-AT-WAVE-27` | S | `tooling` | `DECISION-ALSO-REGISTERED-AS-FOLLOWUP` | Read docs/reports/archive/language-and-tooling/stability-reeval-1/README.md's MATRIX-UPDATED-STALE-AT-WAVE-27 finding and either fix or formally decline it. |
| 170 | `PYTHON-EVIDENCE-SUITE-INTERMITTENT-ROW` | S | `tooling` | `PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE` | Reproduce test_check_lean_audits.py under concurrent load with -v and fix the thread-unsafe mock assertion (overlapping with PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE). |
| 171 | `RECONCILE-SWEEP-DIMENSIONS-UNPINNED` | S | `tooling` | `D02-DIMENSIONS-FOLLOWUP-COUNT` | Add a test in scripts/tests/test_build_matrix_sections.py regenerating and asserting equality for every key under dimensions.*. |
| 172 | `CHUNK-LIFECYCLE-COVERAGE-OUTSIDE-THE-PINNED-SIDECAR` | M | `tooling` | — | Emit lifecycle_coverage directly from quirin-audit and verify parity against docs/reports/w43-chunk-source-profile/lifecycle-coverage.json. |
| 173 | `CYCLE18-NATIVE-PLATFORM-MATRIX` | M | `CI` | — | Collect attributable macOS/kqueue and Windows/WIN32+IOCP native Cycle 18 cross-thread activation evidence under CI. |
| 174 | `EXAMPLES-SUITE-O` | M | `tooling` | — | Add examples/records/ and examples/error-region/ families under the examples suite standard and enable Windows coverage. |
| 175 | `PROVIDER-CONFORMANCE-CORE-FIXTURE-PATHS` | M | `tooling` | — | Extract shared fixtures into a publish=false core test-support crate (e.g. crates/qcore-verification-fixtures), replace all 15 #[path] attributes, and verify unchanged test counts. |
| 176 | `QUIRIN-RENAME-O` | M | `tooling` | — | Add CLI support for unsafe-linkage manifests (UNSAFE-LINKAGE-CLI) and decide whether to re-pin the 39 synthetic .qc unit names. |
| 177 | `RETURN-CALL-TESTS-CLANG-GUARDED-GREEN` | M | `tooling` | — | Introduce a shared Clang-availability harness/macro or visible skip accounting so Clang-less test runs do not report unexecuted tests as ok. |
| 178 | `C02-P-ALIAS-O` | L | `gateway` | — | Address C02-P-ALIAS-LEAK-ORDER scheduling sensitivity and remaining may-alias/address-of-member residuals. |
| 179 | `CHUNK-LIFECYCLE-COMPOSITION-FIXTURE-BOUND` | L | `gateway` | — | Build pinned-source body importers for flb_input_chunk_destroy, cio_chunk_open, and flb_input_chunk_create to unblock input_chunk_get lifecycle composition. |
| 180 | `LOADER-ABI-O` | L | `gateway` | — | Close LOADER-ABI-UNDECLARED (require readable C declaration for contracted calls) and widen cross-unit mode agreement where W4 summaries reach. |
| 181 | `RETURN-POSITION-SUBSHAPE-B` | L | `gateway` | — | Design and land a return-position effectful call instruction with ReturnedValue construction, W4 summary validation, and Lean parity. |
| 182 | `W43-DESCRIPTOR-REFUSED-SHAPES` | L | `providers/contracts` | — | Add non-heap pointer kind (unblocking getaddrinfo/freeaddrinfo) and pointer-sentinel/array-out-slot contract clauses with gateway and Lean parity. |
| 183 | `W43-INDIRECT-POINTER-VALUE-STORE` | L | `gateway` | — | Define and prove custody transfer/escape semantics for storing tracked or untracked pointer identities into aggregate fields and slots. |
| 184 | `W43-RESULT-ALIAS-CONDITIONAL-AND-RETAINED` | L | `providers/contracts` | — | Model thread-local retained storage (pthread_setspecific/getspecific/teardown) and value-conditional return modes (realpath) with Lean parity. |
| 185 | `CHUNK-LIFECYCLE-CLOSE-PATHS-UNCOVERED` | L | `gateway` | `CHUNK-LIFECYCLE-COMPOSITION-FIXTURE-BOUND` | Compose cio_chunk_close's filesystem path from pinned cio_file.c/cio_file_unix.c certificates with OS custody resolved. |
| 186 | `O04-ARMS-O` | L | `gateway` | `JOINED-PROVENANCE-RELEASE-NULLABLE` | Close remaining input_chunk_get blockers (indirect actuals for flb_input_chunk_destroy_corrupted and address-taken joined provenance). |
| 187 | `ADD-NAME-COLLISION` | L | `providers/contracts` | — | Add unit-scoped or signature-keyed contract declarations (or rely on W4 summary inference for unit-internal statics). |
| 188 | `AGGREGATES-O` | L | `frontend` | — | Support record declarations in library modules (AGGREGATE-LIBRARY-MODULE) and address poisoned-binding cascades. |
| 189 | `CJSON-DELETE-SIBLING-CHAIN` | L | `providers/contracts` | — | Design a contract vocabulary clause for releasing a reachable linked structure with gateway and Lean parity. |
| 190 | `CONTRACT-VIEW-UNENFORCED-PREMISES` | L | `providers/contracts` | — | Add a v1 premise vocabulary checked at call sites or establish per-premise corpus discharge arguments for each pinned view relation. |
| 191 | `CYCLE18-CALLBACK-TASK-HANDOFF` | L | `runtime` | — | Bind a supported production taskful callback and prove completion-vs-cancel arbitration (CYCLE18-TASK-CANCEL-RACE) with Lean parity. |
| 192 | `EXTERN-CALL-F` | L | `providers/contracts` | — | Split remaining extern_bridge residuals (removed-index, nullable-release, sentinel/errno adapter) into focused cards with Lean parity. |
| 193 | `MONKEY-CALLBACK-CYCLE18-COMPOSITION` | L | `gateway` | — | Inventory production callers of mk_event_loop_create and discharge per-callback obligations (starting with cb_timeout's close-failure branch and caller null handling). |
| 194 | `P03-F-O` | L | `runtime` | — | Add manifest-declared confinement policy and memory/CPU cgroup controller enforcement in qcore-verifier-host. |
| 195 | `P04-NEXT-O` | L | `providers/contracts` | — | Add SourceMatch support to transport nested_memory and nested_cleanup ChunkIO compositions with archived parity. |
| 196 | `P09-ROUTES-O` | L | `gateway` | — | Close each retained route's measured gap (Direct-mode selector default for C, configured counter capability for A) and archive parity before removal. |
| 197 | `REGION-SRC-O` | L | `frontend` | — | Add multi-path region analysis (REGION-NORMAL-EXIT, REGION-MULTIPLE-CATCH) and connect region credits with joins (REGION-CREDIT-WITH-JOINS). |
| 198 | `RESOURCE-HELPERS-GENERAL-ABI` | L | `frontend` | — | Design and implement checked call boundaries and ABI encoding for separately compiled resource-bearing functions. |
| 199 | `STD-MODULES-O` | L | `frontend` | — | Triage and prioritize individual language-route residuals (e.g. STD-LOGGER-ASYNC, HTTP-V1-*, LOOP-*) under the .qr language roadmap. |
| 200 | `UNSAFE-LINKAGE-O` | L | `providers/contracts` | — | Decide whether to pursue contracted native-library HTTP binding (STD-HTTP-NATIVE-ALTERNATIVE) or keep pure-Quirin std.http only. |
| 201 | `W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS` | L | `gateway` | — | Extend indexed resource collections to automatic-array owners (with frame/decay premises) and kind-indexed descriptor/stream elements with Lean parity. |
| 202 | `W43-COLLECTION-CONTRACT-VOCABULARY` | L | `providers/contracts` | — | Design and implement collection-element custody clauses in v1 contracts, gateway, W4 validation, and Lean. |
| 203 | `W43-INDEX-TRAVERSAL-CONDITION-ADDRESS` | L | `gateway` | — | Model intrusive list-iteration walks (non-owning cursor compared against &list->head) with Lean parity and measured corpus re-pin. |
| 204 | `WRITE-LEND-TASKS-EXTENT` | L | `frontend` | — | Allow bytes(N) buffers to cross spawn boundaries with lease bounds checked against extent N and real heap allocation in emitted C. |
| 205 | `RESOURCE-HELPERS-SUBLOANS` | L | `frontend` | `WRITE-LEND-RELEND` | Add checked lifetime and path rules for range subloans, returned borrows, and relending across resource helper calls. |

## Suggested batches of five

Top S/M `ACTIONABLE` entries grouped into focused five-card batches by theme and area:

### Batch 1 — Gateway soundness & precision quick wins (S/M)
- `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED` (M, `gateway`): Restrict loop-header body-edge deletion in legacy_transfer.rs (or prove it sound under a checked non-volatile premise) with Lean parity and a volatile-flag test.
- `W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE` (M, `gateway`): Exclude custody-carrying descriptor names from TraversalNames::scalars (or prove they always carry a target) with a loop-copied descriptor regression test and Lean parity.
- `RETURN-POSITION-PREMISE-CONTRACT-ROUTE` (S, `gateway`): Audit all Stored/Removed declarations in the current contract corpus against TrackedBasesAreBound and add the contract route to docs/agents/rules/5b.md's trigger list.
- `LOADER-ABI-MODES-CORPUS-PROPERTY` (S, `gateway`): Re-run the derivable-comparison census over the current 247-module contract corpus and verify whether all derivable comparisons remain nullability refinements.
- `SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED` (S, `gateway`): Run the scalar-route-exit-edge census with branch pruning disabled to measure Safe-verdict dependence, then prove or record the branch-pruning premise.

### Batch 2 — Gateway verdict-moving & W4 summaries (M)
- `W43-DESCRIPTOR-W4-SUMMARIES` (M, `gateway`): Add kinded W4 summary inference (sentinel-validated integer results, kind-preserving release summaries, and integer-formal retention checks) with Lean parity.
- `KAFKA-MEM-FREE-SUMMARY-CONFLICT` (M, `gateway`): Propagate the delegate callee's declared release nullability into W4 summary derivation in legacy_summary.rs with Lean parity and re-pin.
- `W43-RETURN-COMPOUND-CALL` (M, `gateway`): Admit scalar casts around contracted call results inside compound return expressions (and declare top uncontracted callees like rd_file_stat/rd_fnv1a).
- `W43-INDIRECT-UNTYPED-SINGLE-ACCESS` (M, `gateway`): Complete the access-path residual census on the opt-in current route and close remaining shape-admitted single-access blockers (pointer actuals, call-held, null-store owner premise).
- `W43-INDEX-TRAVERSAL-FORMAL-COPY` (M, `gateway`): Give W4 summary derivation its own formal-copy binding signal in legacy_summary.rs so stepped formal-copy walks can be admitted as unbound with Lean parity.

### Batch 3 — Gateway test & fixture hardening (S)
- `LEGACY-CFG-NODE-FIXTURES-SPELL-EVERY-FIELD` (S, `gateway`): Add LegacyCfgNode::plain(successors) in crates/qcore-c-gateway/src/legacy_c.rs and update test fixtures to use it.
- `RETURN-CALL-WHOLE-EXPRESSION-SINGLE-WITNESS` (S, `gateway`): Add a second independent test driving whole_expression_call's extent check or correct the docstring in return_position_modeled_call.rs.
- `CALL-FRAMES-FRAME-READER-PREMISE` (S, `gateway`): Add a mutation suite over frame_protected_locals' four exclusions driven from the call-frame side (or prove necessity for FrameRespecting).
- `CALL-FRAMES-NO-SOURCE-FIXTURE` (S, `gateway`): Add a C-source integration test in crates/qcore-c-gateway/tests/ verifying a plain local survives a contracted call while an address-taken twin is poisoned.
- `RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED` (S, `gateway`): Add direct release_site unit tests on hand-built AbstractState for contained, field_links, and conditional_replacements, and instrument all seven disjuncts.

### Batch 4 — Proof & CI gate integrity (S)
- `CT07-F02-PREMISE-PIN-IS-ERROR-BLIND` (S, `proof`): Strengthen compiler/tests/ct07_proof_leg.rs:606 to assert the exact lease-refusal error variant and index (index: 2) instead of is_err().
- `AUDITALL-TRIPWIRE-CONTROLS-UNCOMMITTED` (S, `proof`): Add committed negative control tests for AuditAll.lean's empty-count tripwires and warningAsError enforcement in scripts/tests/test_check_lean_audits.py.
- `PROOF-GATED-LIVENESS-CHECK-FILE-SCOPED` (S, `tooling`): Scope the include_str! check in compiler/tests/ct_corpus.rs to the named test function body and reject #[cfg(...)] unless host-scoped, with mutation controls.
- `PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE` (S, `tooling`): Reproduce under deliberate load and make the patched run_step recording in test_check_lean_audits.py thread-safe (e.g. Lock-protected list) without lowering worker count.
- `D02-DIMENSIONS-FOLLOWUP-COUNT` (S, `tooling`): Add derivation checks for requirement_evidence_cells, ct_cells, and unverified_spec_items to scripts/tests/test_build_matrix_sections.py.

### Batch 5 — Runtime & host-budget hygiene (S)
- `STD-BUFFER-EXTENT-REFUSAL-COST` (S, `runtime`): Short-circuit before vec![0u8; *extent as usize] in crates/qcore-core/src/std_buffer.rs:2708 (and nested paths) when extent is out of range, with bounded-cost regression tests.
- `VERIFIER-HOST-EARLY-ARM-OVERLOAD` (S, `runtime`): Derive the early-arm elapsed-time guard in crates/qcore-verifier-host/tests/standalone_host.rs from the declared budget rather than a fixed 1s constant.
- `STANDALONE-HOST-CLOSED-INPUT-LOAD` (S, `runtime`): Pin the 1s wall-clock bound against a measured margin or reopen the readiness-loop timing budget (coupled with VERIFIER-HOST-EARLY-ARM-OVERLOAD).
- `HOST-ROW-STARVATION-DESCRIPTION` (S, `runtime`): Measure closed_input_does_not_mask_descendant_timeout_or_accept_a_partial_request on a quiet host with load average and UID process count recorded.
- `BUFFER-UNUSED-BIND-WERROR` (S, `runtime`): Either emit explicit (void) discards for unused bindings on plain source.buffer.v1 (as std_string_c_emit does) or refuse unused bindings at check time.

### Batch 6 — Reconciliation & matrix tooling hygiene (S)
- `CLANG-RECORDING-UNBOUND-TO-ITS-RUN` (S, `tooling`): Add a run-identity field (commit SHA + run stamp) to clang-version.txt and gate.json and verify agreement in build_matrix.py::clang_recording() with a mutation test.
- `GATE-SUMMARY-COUNT-LOOSE-GREP-ARTIFACT` (S, `tooling`): Add a required summaries key in build_matrix.py --gate verified against scripts/run_test_binaries.py's summary.json so hand-summed loose-grep counts are refused.
- `RESIDUAL-QUIET-BY-PROSE-MENTION` (S, `tooling`): Update scripts/reconciliation_sweep.py --residuals to match against named_followups entry IDs and report prose-only mentions in a separate bucket, with a mutation test.
- `RECONCILIATION-VERIFY-CLAIM-PERISHABLE` (S, `tooling`): Add a commit-pinned verification mode to scripts/reconciliation_sweep.py --check so frozen close records verify against their own close revision without going permanently red on later compactions.
- `UNCARDED-BLIND-TO-MERGE-PROSE` (S, `tooling`): Add a git show --cc combined-diff check mode to scripts/reconciliation_sweep.py to surface integrator-authored hunks inside merge commits.

### Batch 7 — Documentation & premise-note cleanups (S)
- `RETURN-REFUSAL-LEAK-REPORT-PREMISE` (S, `docs`): Correct the constraint-7 sentence, the two legacy_return_call.rs module notes, and QCore.ReturnPositionEscape's docstring/definition to match report_leaks.
- `LEASE-BOUNDARY-TRANSCRIPTION-PREMISE` (S, `docs`): Carry QCore.TaskTraceLeaseBoundary's transcription premise sentence into docs/agents/rules/15n.md (or bind flagshipRun via compiler/tests/proof_leg_digests.rs) and regenerate rule docs.
- `LEDGER-TSAN-BOUNDARY-SENTENCES-STALE` (S, `docs`): Update compiler/tests/ct07_proof_leg.rs:72 to cite TASK-ROUTE-TSAN / TSAN-ROWS-2 instead of retired TASK-ROUTE-TSAN-SEGV and add an addendum note beside the frozen CT07 report.
- `CPROFILES-STRAY-DUPLICATE-TREE` (S, `docs`): Record OTEL-PROTO-AUDIT's finding (root lib/cprofiles/cprof_*.c compiled, lib/cprofiles/src/ unused) in the corpus conventions doc and retire this entry.
- `CENSUS-TWO-PREMISE-READINGS` (S, `docs`): Clarify in docs/agents/rules/5.md which admissions read FunctionTypes::may_bind versus UntrackedBases::never_bound (or prove agreement where consulted).

### Batch 8 — Windows/macOS CI platform verification (S)
- `WRITE-LEND-WINDOWS-RUN` (S, `CI`): Run the write_lend native test on Windows CI with cl.exe and record the byte-comparison result.
- `WRITE-LEND-TASKS-WINDOWS-RUN` (S, `CI`): Run the write_lend_tasks native test on Windows CI with cl.exe and record the byte-comparison result.
- `MUTEX-SHARE-CROSS-EMISSION-WINDOWS-RUN` (S, `CI`): Run ct_manifest_and_fixture_set_agree_and_mapped_cases_execute on Windows CI with cl.exe and record CT46's byte comparison.
- `MUTEX-SHARE-CROSS-EMISSION-APPLE-RUN` (S, `CI`): Run the CT corpus test on macOS CI and record CT46's byte comparison (with detect_leaks=0 noted).
- `TASK-ROUTE-TSAN-WINDOWS-APPLE-RUN` (S, `CI`): Widen cfg for macOS in compiler/tests/task_route_tsan.rs, run on macOS CI, and record which TSan rows reproduce.

## `USER-GATED` entries

| ID | Decision needed |
|---|---|
| `QUIRIN-ARM64-GATE` | Decide whether ARM64 Windows is in standing-gate scope (requiring an ARM64 Windows host/CI runner) or explicitly out of gate scope. |
| `QUIRIN-ARM64-RUN` | Decide whether ARM64 Windows carries a build-only claim or requires native examples-suite execution and byte comparison. |
| `SWEEP-UNCARDED-RULE-APPROXIMATE` | Decide SYNC-RULE-TOOLING-COMMIT-SCOPE (whether tooling reports stay in docs/reports/) or accept --uncarded as a permanent human-eye list. |
| `RETURN-CALL-NULLABLE-WRAPPER` | Decide whether W4 summary derivation should infer Owned{nullable:true} for allocator wrappers (a discharging-direction verdict move). |
| `JOINED-PROVENANCE-RELEASE-NULLABLE` | Decide whether release_site may settle a nullable_sites member when the release is a declared nullable contract (discharging direction under invariant 1). |
| `VERIFIER-HOST-CONTROL-MARGIN-UNPINNED` | Decide whether to add a budget-derived wall-clock margin assertion in standalone_host.rs or explicitly decline wall-clock margin assertions in the test suite. |
| `MUTEX-SHARE-CROSS-TASK-BUFFER` | Decide whether to add a mutex to the task route or permanently keep task-route own<Buffer> and mutex-route protected payloads as distinct kinds. |
| `WORKTREE-AUTOREMOVAL-PRISTINE-TREE` | Decide whether the WIP-commit rule in docs/agents/operations.md is the permanent answer or pursue a harness change outside this repo. |
| `CT-STAGE-TALLY-LITERAL-UNDISCLOSED` | Decide whether a tally literal derived from a disclosed CT mapping count is covered by disclosing the mapping or must be named separately in commit messages. |
| `WRITE-LEND-EXERCISE-BYTE-ORDER` | Decide whether to fix a canonical byte order at the reference/emission boundary or refuse whole-payload access on a buffer with byte-write history. |
| `JOINED-PROVENANCE-DECLINE-ARM-UNREACHABLE` | Decide whether to record fixed_point's declining arm as permanently untestable through derive by construction and kept purely as a fail-closed backstop. |
| `JOINED-PROVENANCE-BOUND-NOT-TIGHT` | Decide whether a tighter proved round bound is worth pursuing or whether the current bound suffices while no CFG approaches it. |
| `MATRIX-RECORDED-BY-ABSENT-67` | Decide MATRIX-RECORDED-BY-DECISION: either make recorded_by formally optional with source as the sole provenance key, or define a back-fill rule and enforce all five keys in the matrix generator. |
| `COPY-BIND-BOUND-TIER` | Decide whether to widen LoweringConstants once for byte reads, field reads, and copy binds together, or permanently keep the lowering bound tier literal-only. |
| `COPY-BIND-ROUTE-SCOPE` | Decide whether to lower copy binds on the sequential route (also exercising OWNED-FIELD-SEQUENTIAL-UNREACHED) or keep value binds route-specific. |
| `CT41-ATTRIBUTION-CLAUSE-SUPERSEDED-FOR-ONE-CASE` | Decide in docs/agents/evidence.md whether CT attribution clause (b) stays token-level with explicit per-case supersessions or becomes mechanism-level generally. |
| `MAIN-ADVANCE-POLICY-ONLY` | Decide whether policy-only enforcement in docs/agents/operations.md is the permanent decision or enable remote branch protection on origin/main. |
| `W43-RESULT-ALIAS-CONST-WRITE` | Decide whether const-correctness on const-dropped derived pointers stays outside the custody property or requires per-parameter read/write modes. |
| `CONTRACT-INHERIT-PERMUTED-PARAMETER-NAMES` | Decide whether C15 should refuse a child parameter carrying a parent parameter's name at a different position or formally keep pure positional binding. |
| `W43-INDIRECT-CONST-DROPPED-WRITE` | Decide together with W43-RESULT-ALIAS-CONST-WRITE whether constness stays outside the custody property or requires propagating argument constness into derived bindings. |

## `BOUNDARY` entries

| ID | Recorded boundary |
|---|---|
| `P02-FLAKE` | Standing load-sensitive test inventory under constraint 16 (docs/agents/rules/16.md); assertions are deliberately not weakened and run in scripts/run_test_binaries.py EXCLUSIVE phase. Broken-pipe/ETXTBSY shapes closed by tests/support/process_fixture.rs; remaining wall-clock rows are a measured host boundary. |
| `C03-NFR-REACH` | Recursion reach measured closed at the sound-admission frontier (CG27-LOOPS-RECURSION-BUDGETS, docs/reports/archive/gateway-and-clang/cg27-loops-recursion-budgets/README.md: 86 recursive components, 82 refused on containment gate's retained instructions; further reach requires new model capability, not admission tuning). |
| `P01-F3-O` | Measured TOCTOU and cost boundary (docs/reports/archive/early-waves/remaining-p01-f3/README.md): P01-F3-FDEXEC (0.5-24ms window proved open in Lean; fdexec refused on interpreted-package and confinement grounds), P01-F3-COST (per-dispatch SHA-256), DeliberatelyUnverified harness newtypes. |
| `E03-B-O1-HOOKS` | Measured vacuity boundary (docs/reports/archive/early-waves/remaining-e03-b-o/README.md): ObservationHooks withholds its inventory when provider is absent under EnvironmentUnavailable because an empty-denominator coverage obligation would be vacuous. |
| `RETURN-POSITION-ESCAPE-UNREACHABLE` | Entry's own discharge states it is a closed measured boundary (the backstop at neutral_position.rs / legacy_c.rs is semantically unreachable while TrackedBasesAreBound holds), reopening only if a future card widens member typing onto a projection-bound place. |
| `CONSTRAINT-NAMED-BOUNDARIES-NOT-OPEN-WORK` | Classification record of nine permanent/measured rule boundaries in docs/agents/rules/ (REGION-JOINS-*, SLICE-PERMISSIONS-*, WRITE-LEND-*); entry explicitly states 'Discharge: none required'. |
| `MUTEX-SHARE-CROSS-ARM-C-REVIVAL` | Backstop arm proved unreachable in QCore.MutexShareCrossArms while ShareUnderMutex protocol is a literal; revival trigger only if a future card adds a second mutex-family protocol (rwlock/recursive mutex). |
| `MUTEX-SHARE-CROSS-ARM-D-REVIVAL` | Backstop arm proved unreachable in QCore.MutexShareCrossArms while ProtectedResource is the unique payload class; tripwire tests guard it until a future card adds a second mutex-bearing kind. |
| `CT42-CELL-PENDING-PHASE` | Latent revival boundary: no route currently admits a surviving pending connect, so the pending-phase {connector, listener} cell/refusal is only triggered if a future card admits one. |
| `CT-PROOF-CONTROL-ARM-TIER` | Disposed at wave 41 by CT-PROOF-LEG-3 as a measured boundary (stage-vocabulary/manifest change above a card; CT12/CT14 now have their own case-bound proofs in 50/50). |
| `JPC-CENSUS-CONTRACT-SET-DEPENDENT` | Measured dependency boundary: joined-provenance population censuses are indexed to the contract corpus in force and must be re-run when contracts grow. |
| `W36-COVER-HIDDEN-BLOCKER` | Measured analytical boundary: a sole-blocker cover computed from emitted leaves is an upper bound on function moves, never a forecast, because hidden refusals surface once an outer refusal clears. |
| `POISON-UNMASK-ON-ADMISSION` | Standing measurement discipline for gateway admission cards: any card admitting an access must separate refusals cleared by modelling from refusals hidden by newly infeasible edges. |
| `W36-CENSUS-FIGURES-PRE-CONTRACT-CARD` | Measured historical checkpoint boundary: C-GATEWAY-INDIRECT-CENSUS-2 figures (18,555/284/833) predate W36-CORPUS-CONTRACTS-3 (18,549/285/835); frozen archives are never edited (constraint 21), and future censuses publish their baseline commit. |
| `SCALAR-ROUTE-UNTRACKED-ARM-DOMINATES` | Standing re-measurement trigger: '0 of 201 loop-header nodes reach deciding arms' is a coverage fact (89.6% untracked) that must be re-measured if a future card adds a scalar type environment to the reduced importer. |
| `TASK-ROUTE-TSAN-PTHREAD-BINDING` | Measured toolchain boundary: glibc/TSan lacks a C11 thrd_create interceptor, so TSan rows run under tests/support/thread_sanitizer.rs's -include pthread binding (a_program_with_no_qcore_in_it_dies_the_same_way acts as tripwire when upstream TSan fixes this). |
| `TASK-ROUTE-TSAN-EXECUTED-SCHEDULES` | Measured evidence boundary: TSan observes executed schedules only (20x across three forced schedules after TSAN-ROWS-2), not a proof of race freedom; failure-arm coverage is tracked separately. |
| `W37-COVER-FRONTIER-IS-STATIC` | Measured corpus boundary: after wave 36, the sole-blocker cover frontier is dominated by unit-internal static/static inline helpers where W4 summary derivation, not external .qv declarations, is the right lever. |
| `MPACK-WRITER-INTERIOR-REALLOC` | Stated boundary of v1 custody projection (providers/qcore-provider-*/contracts/mpack/writer): v1 models parameter custody of mpack_writer_t*, not interior buffer-address stability across growable reallocs. |
| `CT07-PROOF-LEG-F02-PREMISE-PIN` | Deliberate premise pin in compiler/tests/ct07_proof_leg.rs:606 asserting F02 derive refuses CT07's lease run; stays as a tripwire until a future card widens the F02 observable alphabet to carry leases. |
| `OWNED-FIELD-SEQUENTIAL-UNREACHED` | Measured route boundary: the sequential route builds plain-name ownership operations only, so path-extended Q103 variants are unreachable from sequential source until a future card widens aggregates onto the sequential route. |
| `TSAN-FORCED-CATCH-POWER-EQUAL` | Measured TSan boundary (docs/reports/tsan-rows-2/artifacts/catch-rates.json): forced schedules add executed-schedule coverage rather than catch power over unforced runs because TSan is a happens-before detector. |
| `TSAN-FORCED-BODY-OVERLAP-NOT-FORCED` | Measured TSan boundary: Schedule::ForcedTogether forces thread creation/release/liveness overlap without modifying emitted C, so physical store-instruction overlap inside worker bodies is not forced. |
| `TSAN-FORCED-HARNESS-SYNC-INVISIBILITY` | Standing invariant for tests/support/thread_sanitizer.rs: the forcing header must stay uninstrumented (no_sanitize("thread")) with hook_visible_to_tsan mutation remaining red whenever the header changes. |
| `CT50-PROOF-ADDRESS-REUSE-UNPROVED` | PR-NATIVE (2026-12-12) landed QCore.Ct50AddressReuse and explicitly recorded the remainder as PERMANENT BOUNDARY: OS-level mmap(MAP_FIXED_NOREPLACE) address reuse and C-to-Lean correspondence stay Linux native observation and a constraint-28 premise. |
| `AGGREGATE-OWNER-POSITION-UNREACHABLE` | Deliberate fail-closed IR backstop (AggregateAtOwnerPosition, NotAnAggregate unreachable from current source routes); stays as a backstop unless AGGREGATE-ROUTE-WIDENING or OWNED-FIELD-LEND-WINDOW exposes it. |
| `LOOPWINDOWS-BINDING-IS-FINITE` | Measured verification boundary (constraint 28): Rust-to-Lean agreement for LoopWindows is tested on 8 shared vectors (compiler/tests/composed_window_reach.rs), not an extraction. |
| `TSAN-COHORT-TRIGGER-CATCH-COST` | Measured TSan harness boundary: QCORE_FORCED_COHORT catches gate-closed mutations while reducing join-edge-removal catch rates; both triggers are kept and measured separately. |
| `TSAN-VISIBLE-HEADER-ONE-MUTATION-NOT-A-QUANTIFIER` | Measured enforcement boundary: TSan header invisibility is checked via a forbidden-primitive list plus one pthread-mutex mutation witness, not a universal quantifier over all sync designs. |
| `CT41-BOUNDS-ARE-CALLER-DECLARED-PREMISES` | Measured premise boundary (constraint 28): CT41's publisher_invocations=1 and successful_consumer_invocations=1 bounds are caller-declared premises pinned in expected.json, not derived from whole-program call counts. |
| `RESOURCE-HELPERS-C-REFINEMENT` | Trust boundary (constraint 28): Lean models bounded decision rules for resource helpers while parser extraction, graph flattening, and C refinement remain review premises. |
| `CT-FIXTURE-IDENTITY-BYTE-SCOPE` | Measured scope boundary of CT shared-fixture disclosure: checks byte-identical files under compiler/tests/fixtures only (49 distinct artifacts / 9 groups), excluding embedded Rust constants, non-identical #include shims, archived copies, and comment-only diffs. |

## Findings: issues in `acceptance_matrix.json` itself

1. **Missing `source` field on 1 entry:** `wave3-CT` (index 2, now retired as `DISCHARGED`) has keys `(id, recorded_by, title, why)` with no `source` key.
2. **Inconsistent `recorded_by` provenance:** 56 of 293 FT-1 entries omit `recorded_by` (tracked under `MATRIX-RECORDED-BY-ABSENT-67`, `USER-GATED`).
3. **Unparseable / section-annotated `source` paths:** 30 FT-1 entries embed prose or section suffixes inside `source` (e.g., `...README.md SS9.1`, `...README.md section 5`, `AGENTS.md constraint 15h; ...`), preventing mechanical path resolution against tracked files.
4. **Intra-FT-1 duplicate pairs (retired as `SUPERSEDED`):**
   - `GATE-ROW-SUMMARY-COUNT-UNCHECKED` (index 206) duplicates `GATE-SUMMARY-COUNT-LOOSE-GREP-ARTIFACT` (index 203).
   - `STATUS-SOURCES-CHECKPOINT-VS-LIVE-TRACKER` (index 224) duplicates `STATUS-SOURCES-CHECKPOINT-DIVERGES` (index 212).
5. **Cross-range overlaps for the integrator (outside FT-1's edit range):**
   - `MERGED-GATE-ROW-LEAN-HAND-EDIT` (index 201) and `GATE-ROW-FIGURE-ATTRIBUTION-DRIFT` (index 173) overlap with `STATUS-LATEST-GATE-STALE` (index 442, FT-2) now that the merged-gate row lives in `docs/STATUS.md`.
   - `MK-PRINT-TAIL-ACTUALS` (index 140) overlaps with `W44-TAIL-NAME-ACTUALS` (in FT-2..4).
   - `W43-INDIRECT-POINTER-VALUE-STORE` (index 267) and `W43-COLLECTION-NAME-STORE` (index 289) overlap with `CG11-POINTER-VALUED-STORES` / `MEMBER-EFFECT-STORES` (in FT-2..4).
   - `PYTHON-EVIDENCE-SUITE-INTERMITTENT-ROW` (index 71) overlaps on the wave-39 row with `PYTHON-AUDIT-COMMAND-ROW-LOAD-SENSITIVE` (index 76, both in FT-1; kept distinct because index 71 also carries the wave-34 unnamed row).
6. **Stale frozen snapshot beside live corpus count:** `corpus.contract_modules` is `247`, while `corpus.contract_modules_per_directory` and `corpus.contract_clause_pin` still describe card B00's frozen 59-module ledger (`D02-BUCKETS-STALE` / constraint 25).
7. **Six `DOCS-COMPACT-6` discharges never retired:** `DOCS-COMPACT-6` (wave 34) explicitly discharged `LEASE-BOUNDARY-MUTATION-COUNT-OVERSTATED`, `GATEWAY-LEAN-ABSTRACT-NOT-EXTRACTION`, `RETURN-POSITION-SOUNDNESS-PREMISE-ELIDED`, `LEDGER-CT-ROW-LEASE-ARM-STALE`, `PROVIDER-CONFORMANCE-UNIX-ONLY`, `LEDGER-BINARY-COUNT-CORRECTED-IN-ONE-FILE-ONLY`, `WAVE-33-RECORD-FUSED-PARAGRAPH`, and `DANGLING-THEOREM-CITATION-AFTER-LEAN-SWEEP`, yet all eight remained in `named_followups` until this triage.
8. **Quick soundness hygiene pair in `STALE-WORDING`:** `POINTER-EMPTY-TARGETS-INVARIANT-UNSTATED` (index 123) and `ABSTRACT-POINTER-DEFAULT-IS-THE-UNSOUND-TRIPLE` (index 124) are still open in `crates/qcore-c-gateway/src/legacy_transfer.rs:35-45` (moved from `legacy_c.rs:5257`) and are cheap `S`-effort soundness hygiene fixes once amended.

## Files likely to conflict

- `docs/reports/INDEX.md` and `docs/reports/README.md` (generated; resolve by rerunning `python3 scripts/build_docs_index.py`).
- `docs/reviews/r0_3/acceptance_matrix.json` is **not** edited by this card; the integrator applies `integration-amendments.json` in order with FT-2, FT-3, and FT-4.

## Gate table

Records-only card (no code, test, proof, provider, or STATUS edits). Verification commands:

| Command | Exit | Notes |
|---|---:|---|
| `python3 scripts/apply_amendments.py docs/reports/ft-1-followup-triage/integration-amendments.json --check` | `0` | Schema `quirin-amendments/2` valid and applicable on base `d861b75a6` |
| `python3 scripts/check_report_hygiene.py` | `0` | Report hygiene clean |
| `python3 scripts/build_docs_index.py --check` | `0` | `docs/reports/INDEX.md` up to date |
