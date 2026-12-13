# FT-2: Follow-up triage (indices 293–585)

## Increment paragraph

Card FT-2 (follow-up triage, indices 293-585 of docs/reviews/r0_3/acceptance_matrix.json on base d861b75a6) triaged all 293 entries from W43-COLLECTION-ACCUSING-UNEXERCISED-IN-CORPUS through W48-QR-FLOAT-NAN-BYTE-VIEW: 3 DISCHARGED, 7 SUPERSEDED, 5 STALE-WORDING, 251 ACTIONABLE, 17 USER-GATED, and 10 BOUNDARY. Records only (no code, test, proof, provider or STATUS change); retires 10 entries and amends 5 stale-wording entries in docs/reports/ft-2-followup-triage/integration-amendments.json.

## Range and self-check

- **Branch:** `card/ft-2`
- **Base:** `d861b75a6` (`d861b75a6fb07b599aff9cc37798c96e55a09a56`)
- **Owned slice:** `docs/reviews/r0_3/acceptance_matrix.json` `named_followups[293..=585]` (**293** entries)
- **First id (index 293):** `W43-COLLECTION-ACCUSING-UNEXERCISED-IN-CORPUS`
- **Last id (index 585):** `W48-QR-FLOAT-NAN-BYTE-VIEW`
- **Self-check:** `triage.json` holds **293** objects, exact 1-to-1 match with `named_followups[293:586]` in file order (0 missing, 0 extra, 0 duplicates).

## Counts per class

| Class | Count | Amendment action |
|---|---:|---|
| `DISCHARGED` | 3 | retire |
| `SUPERSEDED` | 7 | retire |
| `STALE-WORDING` | 5 | amend |
| `ACTIONABLE` | 251 | keep |
| `USER-GATED` | 17 | keep |
| `BOUNDARY` | 10 | keep |
| **Total** | **293** | **10 retires, 5 amends** |

**ACTIONABLE breakdown (251):** effort S=83, M=129, L=39; gateway=112, tooling=42, providers/contracts=31, frontend=28, runtime=15, proof=9, CI=8, docs=6.

## Retires (`DISCHARGED` and `SUPERSEDED`)

| ID | Class | Evidence |
|---|---|---|
| `W43-DESC-FLB-CONFIG-DATA-PIPE-ZERO-GUARD` | `DISCHARGED` | Discharged via the 'or a recorded decision' arm: docs/reports/cell-result-set-alignment/README.md records USER DECISION 2026-11-04 ('Accept the leak') for the > 0 guard leaving fd 0 unclosed; remaining analyzer policy is tracked separately under CELL-RESULT-SET-DESCRIPTOR-ZERO-POLICY. |
| `W44-CONDITION-CALL-ERRNO-RESIDUAL` | `DISCHARGED` | Discharged by commit bb6c2b0c3 (W48-BOTTOM-UP-BATCH3): crates/qcore-c-gateway/src/scalar_accessor_condition.rs (eligible, callee), crates/qcore-c-gateway/src/legacy_condition_desugar.rs:630 (scalar_accessor_condition), proof/QCore/ScalarAccessorCondition.lean, and __errno_location declared in providers/quirin-provider-libc/. |
| `W44-CLANG-IDENTITY-RECAPTURE` | `DISCHARGED` | Discharged by commit fd07ab8b7: crates/qcore-c-gateway/src/clang.rs:253 (captured_once) caches ClangIdentity::capture once per ResolutionKey (QCORE_CLANG/PATH), re-captures on change, never caches errors, and is pinned by unit tests at crates/qcore-c-gateway/src/clang.rs:528-586. |
| `W46-EXTERNAL-RESIDUAL-RANKING` | `SUPERSEDED` | Superseded by W47-EXTERNAL-RESIDUAL-RANKING-R2 (index 472, docs/reports/archive/waves-40-47/w47-callee-closure-r2/README.md), which carries all 30 functions in the same classes plus the 53-function one-other-blocker tier and subsequent W48 updates. |
| `CG10-COMMON-TYPED-PLACE` | `SUPERSEDED` | Candidate card landed as gateway rule 10t (crates/qcore-c-gateway/src/typed_place.rs, proof/QCore/TypedPlace.lean); remaining work is superseded by CG10-TYPED-PLACE-RESIDUALS (index 537) and the separately open absorbed entries (W44-CHAIN-NESTED-AGGREGATE, W43-INDIRECT-UNTYPED-SINGLE-ACCESS, REFUSED-HANDON-LINE-GRANULARITY); CG10-BOUND-UNTRACKED-ROOTS landed and retired as rule 11d. |
| `CG11-POINTER-VALUED-STORES` | `SUPERSEDED` | Candidate card landed as gateway rule 10v (proof/QCore/PointerStore.lean); remaining work is superseded by CG11-UNRESOLVED-OWNER-POINTER-STORES (540), CG11-POINTER-STORE-SUMMARY-MODE (541), CG11-UNREAD-POINTER-PLACES (543), W45-SUB-OBJECT-STORE-FORMAL-VALUE (361), W45-SUB-OBJECT-STORE-OWNED-VALUE (362), W44-CALL-RESULT-INDIRECT-DESTINATION (341), and CG13-UNION-LEAVES-OTHER-CAUSES (545). |
| `CG12-VOID-VIEW-READBACK` | `SUPERSEDED` | Candidate card landed as gateway rule 11j (proof/QCore/VoidViewReadback.lean); remaining work is superseded by CG12-READBACK-NO-STORE-BASE (612), CG12-VIEW-RESIDUAL-FORMS (613), and W47-FIELDS-BY-MEMBER-VOID-ESCAPES (515). |
| `CG14-AGGREGATE-VALUES-AND-INITIALIZERS` | `SUPERSEDED` | Candidate card landed as gateway rule 11f (proof/QCore/AggregateValue.lean); remaining work is superseded by CG14-POINTER-BEARING-COPIES-AND-INITIAL-ALIASES (603), CG14-AGGREGATE-VALUE-POSITIONS (604), CG14-DECLARATION-FORMS (605), and CG01-T-CONSUMER-ADMISSIONS (532) for route T. |
| `CG16-INDEX-AND-OFFSET-EXTENTS` | `SUPERSEDED` | Candidate card landed as gateway rule 11s (crates/qcore-core/src/index_extent.rs, proof/QCore/IndexExtent.lean); its remaining discharge clauses are explicitly superseded by CG16-BOUNDS-CONTRACT-TRANSPORT (635), CG16-BOUNDS-POINTER-EXTENTS (636), CG16-BOUNDS-UNSUPPORTED-FORMS (637), and CG16-BOUNDS-SYMBOLIC-RANGES (638). |
| `CG27-LOOPS-RECURSION-BUDGETS` | `SUPERSEDED` | Candidate card landed as gateway rule 11x (proof/QCore/LoopInvariants.lean); its remaining work is explicitly superseded by CG27-LOOP-RECURSION-RESIDUALS (630). |

## Amends (`STALE-WORDING`)

| ID | Evidence |
|---|---|
| `W45-FB-BACKLOG-REFERENCE-VOCABULARY` | providers/quirin-provider-fluent-bit/contracts/fluent_bit/storage_backlog.qcore no longer exists; moved/renamed to providers/quirin-provider-fluent-bit/contracts/fluent_bit/plugins/storage_backlog.qv. |
| `W45-CONTAINER-CLAUSE-BODY-CHECK` | providers/qcore-provider-libevent/contracts/monkey/intrusive_list.qcore was renamed to providers/qcore-provider-libevent/contracts/monkey/intrusive_list.qv (and cfl/intrusive_list.qv also carries container clauses). |
| `W46-FLUENT-TLS-RETAINED-RESULT` | Entry states flb_output_thread_instance_get 'stays undeclared', but FB-RETRY-LIFECYCLE-CONTRACTS declared it in providers/quirin-provider-fluent-bit/contracts/fluent_bit/retry_lifecycle.qv:87. |
| `W47-FB-PIN-EXPORT-IDENTITIES` | providers/quirin-provider-fluent-bit/contracts.lock currently contains 0 entries for 90978ac6 (voided/dropped in later lock updates including 0b537ce48 and R131-INSTANCE-CONSTRUCTORS), making '13 recorded, 51 in force' stale. |
| `CG00-G-CORRECTION-RESIDUALS` | E14 (char c = 'a') was flipped to Safe by AG2 rule 62 (crates/qcore-c-gateway/tests/clang_gap_phase1.rs:178-181) and N14 (_BitInt) is now refused by name under CG30 rule 11y (crates/qcore-c-gateway/tests/clang_gap_phase4.rs:691-701); C11 (cleanup attribute) and C12 (inline asm) remain. |

## Suggested batches of five (high-value S and M)

### Batch 1 — Gateway & audit fail-closed / soundness quick wins (all S)
1. `W44-B02-RESIDUAL-DESCRIPTOR-READ` — apply `value_carries_descriptor` in `legacy_condition_routes.rs:146`.
2. `CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED` — compose phase 1 to a temp path in `checkpoint_run.rs`, rename only after final phase.
3. `REFUTED-TABLE-FIXPOINT-UNCHECKED` — assert phase-2 refutations are a subset of the applied table in `refuted_contracts.rs`.
4. `W45-SUBCOMMAND-HOST-REPORT-TRUST` — bind `--audit-report` host verdicts to a verified `.qo` or invocation digest chain.
5. `W47-CONFIGURED-READING-MULTI-COMMAND-OWNED` — use union (not intersection) of per-file `-D` sets for owned `FLB_` macros in `thread_entry_census.rs`.

### Batch 2 — Lean parity & frontend fail-closed quick wins (all S)
1. `TRAVERSAL-DERIVED-EXIT-STEPPED-ANY-NO-LEAN` — prove `Stepped.any` exit never publishes derived in `IndexTraversal.lean` / `DerivedResultInference.lean`.
2. `W48-QR-FLOAT-TOINT-BOOL-TARGET` — refuse `.bool` in `proof/QCore/FloatTypes.lean:196` `toInt` with vector row.
3. `LOOPWINDOWS-LEND-CLASS-MAPPING-UNCHECKED` — add `Lend`/`Load`/`Extent`/`Release` leaves to `composed_window_reach.rs` shared grammar.
4. `W48-SEQUENTIAL-UNREAD-EFFECT-NAMES` — reject unknown or repeated effect-row names on sequential cleanup route.
5. `W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION` — refuse unread record declarations on `source.extern.v1`.

### Batch 3 — Gateway classification & verdict-moving quick wins (all S)
1. `W44-FIRST-EQUAL-IS-A-COMPARISON` — replace first `=` scan at `legacy_classify.rs:874` with top-level simple assignment scan.
2. `CG11-FUNCTION-POINTER-PARAMETER-CLOSURE` — parse function-pointer declarators as one formal in formal reader.
3. `W47-PARENTHESISED-WRITE-READERS` — switch remaining token-adjacency write readers to `lexical_nested_assignment::written_names`.
4. `W47-PUBLICATION-NESTED-STORE-READER` — route `publication.rs` member-store scan through `lexical_nested_assignment`.
5. `W47-ALIAS-NONNULL-ALLOCATOR-RESULTS` — add W4-checked non-null contracts for `rd_malloc`, `rd_strndup`, `rd_realloc`.

### Batch 4 — Audit & tooling hygiene / test-arm coverage (all S)
1. `CHECKPOINT-TWO-PHASE-RESUME-NEVER-REUSES` — phase-qualify `.qo` paths so resumed two-phase runs reuse phase-2 seals.
2. `REFUTED-TWO-PHASE-ROUTE-UNTESTED` — add `qcore-audit` two-phase integration test (jobs 1 vs N, whole vs checkpointed).
3. `W45-REVIEW-CONFIG-ROUTE-SECTION` — wire `pending_review::section` into configured route in `crates/qcore-audit/src/lib.rs`.
4. `W45-JSON-TEXT-DUPLICATE` — remove `prepare_json.rs` in favour of `quirin_audit_plugin::json_text::JsonText`.
5. `STATUS-LATEST-GATE-STALE` — add Python test verifying `docs/STATUS.md` latest-gate figures match the cited `gate.json`.

### Batch 5 — High-value gateway verdict movers (all M)
1. `W47-COUNTED-USER-MEMBER-NAME-MATCH` — key `legacy_counted_users.rs::counter_write` by record type as well as field name.
2. `CG13-UNION-PUNNING-FLOW-INSENSITIVE` — add dominating tag-test/store live-member reading for guarded OpenTelemetry oneofs.
3. `W44-CALL-ARGUMENT-UNTYPED-ACTUAL` — admit casts and `sizeof(*v)` in typed call actuals.
4. `W45-RETURN-POINTER-RESULT-READS` — distinguish pointer loads from interior addresses in return position.
5. `CG05-UNCONTRACTED-INNER-CALLEES` — declare/summarize top uncontracted inner callees (`rd_kafka_err2str`, `XXH_readLE64_align`).

## Ranked `ACTIONABLE` entries (all 251)

Ordered by value tier (soundness/fail-closed, then verdict movement/unblocking, then coverage/language, then tooling/runtime/CI/docs), then effort (`S` → `M` → `L`), then dependency count.

| Rank | ID | Tier | Effort | Area | Depends on | Concrete next step |
|---:|---|---|---|---|---|---|
| 1 | `CHECKOUT-CRLF-DIGEST-ACCEPTANCE-UNSCOPED` | Soundness / fail-closed | S | tooling | — | Unify CRLF digest relaxation host scope across bundle.rs, pinned_lifecycle.rs and native_platform_matrix.rs with a CR-rejection control. |
| 2 | `CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED` | Soundness / fail-closed | S | tooling | — | Compose phase 1 to a temporary path in checkpoint_run.rs and rename into place only after the final phase succeeds, with a test. |
| 3 | `LOOPWINDOWS-LEND-CLASS-MAPPING-UNCHECKED` | Soundness / fail-closed | S | proof | — | Extend compiler/tests/composed_window_reach.rs shared grammar to build Lend, Load, Extent and Release events (or a checked mapping table). |
| 4 | `REFUTED-TABLE-FIXPOINT-UNCHECKED` | Soundness / fail-closed | S | tooling | — | Assert phase-2 published refutations are a subset of the applied table in refuted_contracts.rs (iterating boundedly or refusing), with a test. |
| 5 | `TRAVERSAL-DERIVED-EXIT-STEPPED-ANY-NO-LEAN` | Soundness / fail-closed | S | proof | — | Add Lean theorem in IndexTraversal.lean / DerivedResultInference.lean proving Any-stepped exits are never published derived and Forward-stepped are interior. |
| 6 | `W44-B02-RESIDUAL-DESCRIPTOR-READ` | Soundness / fail-closed | S | gateway | — | Apply descriptor_custody::value_carries_descriptor to B02/B03 residual in legacy_condition_routes.rs:146 with tests. |
| 7 | `W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED` | Soundness / fail-closed | S | providers/contracts | — | Classify non-resource vocabulary vs malformed resource module in loader and make providers/contracts.py fail on malformed modules. |
| 8 | `W45-SR5-PENDING-INVENTORY-ARM-UNDRIVEN` | Soundness / fail-closed | S | tooling | — | Add a fixture in crates/qcore-audit/tests/sr5_pending_gates.rs with an undecided conditional group beside a held call to drive the Pending inventory arm. |
| 9 | `W45-SUBCOMMAND-HOST-REPORT-TRUST` | Soundness / fail-closed | S | tooling | — | Bind --audit-report host verdicts to a verified .qo or invocation digest chain, failing closed to Unknown on unbound/tampered reports. |
| 10 | `W45-TSAN-QUIET-WAIT-ENFORCED-BEHAVIOURALLY` | Soundness / fail-closed | S | CI | — | Add a static shape test over SCHEDULE_FORCING and PTHREAD_BINDING rejecting calls or release-ordered atomics inside sched_yield loops. |
| 11 | `W47-CONDVAR-JOIN-RESPAWN-COLLAPSE` | Soundness / fail-closed | S | gateway | — | Mark per-spawn-site identity or unresolved when condvar/join path reader sees a live entry respawned. |
| 12 | `W47-CONFIGURED-READING-MULTI-COMMAND-OWNED` | Soundness / fail-closed | S | gateway | — | Use union (not intersection) of per-file compile commands' -D sets before deciding an owned FLB_ macro undefined in thread_entry_census.rs. |
| 13 | `W47-PARENTHESISED-WRITE-READERS` | Soundness / fail-closed | S | gateway | — | Switch token-adjacency write readers (container_publication, list_iteration, member_release, return/sub-object) to lexical_nested_assignment::written_names. |
| 14 | `W47-PUBLICATION-NESTED-STORE-READER` | Soundness / fail-closed | S | gateway | — | Route publication.rs member-store scan through lexical_nested_assignment so nested static stores fail closed. |
| 15 | `W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION` | Soundness / fail-closed | S | frontend | — | Refuse unread record type declarations on source.extern.v1 (and other non-record routes) at each route's error code. |
| 16 | `W48-QR-EXTERN-TARGET-WIDTH-OUTCOME` | Soundness / fail-closed | S | frontend | — | Refuse or narrowest-width-check isize/usize declared outcomes when no recorded target is present after fixture census. |
| 17 | `W48-QR-FLOAT-TOINT-BOOL-TARGET` | Soundness / fail-closed | S | proof | — | Update proof/QCore/FloatTypes.lean:196 toInt to refuse .bool (matching QCore.Ieee754.toInt and Rust) with a .bool vector row. |
| 18 | `W48-SEQUENTIAL-UNREAD-EFFECT-NAMES` | Soundness / fail-closed | S | frontend | — | Validate effect-row names on the sequential cleanup route, refusing unknown or repeated effect names. |
| 19 | `GATEWAY-W45-REFUSAL-ARMS-UNREACHED` | Soundness / fail-closed | M | gateway | — | Add fixtures driving each listed undriven 10d/10e/5l refusal arm and rename/re-aim tests/refused_call_hand_on.rs:113. |
| 20 | `PENDING-UNTYPED-OUTSIDE-REASONEDVERDICT` | Soundness / fail-closed | M | gateway | — | Carry typed PendingReason on held diagnostics and require a human-resolvable reason code on all Pending read-back paths. |
| 21 | `REFUSED-OPERAND-MEMBER-VALUE-READ` | Soundness / fail-closed | M | gateway | — | Add typed member-value check to refused hand-on reader for self-referencing members (e.g. p->head.next) with Lean parity. |
| 22 | `W45-PRODUCTION-WALKS-READ-WORKING-TREE` | Soundness / fail-closed | M | tooling | — | Switch repository generators and package scripts (9 listed readers) to tracked-file discovery and record loader policy. |
| 23 | `W45-SR5-DECLARED-RELEASE-DOES-NOT-CASCADE` | Soundness / fail-closed | M | gateway | — | Add a contract clause stating member-release cascade (or none) on declared releases and check it in rule 5k. |
| 24 | `W47-COUNTED-USER-MEMBER-NAME-MATCH` | Soundness / fail-closed | M | gateway | — | Key legacy_counted_users.rs::counter_write by record type as well as member name with QCore.CountedUsers parity. |
| 25 | `LEAN-MODELS-TAKE-RECOGNISER-OUTPUT-AS-PREMISE` | Soundness / fail-closed | L | proof | — | Census Lean modules taking Bool/enum recogniser flags and add token-level models or shared token-vector tables for Unknown->Safe rules. |
| 26 | `LEAN-PARITY-TRANSCRIPTION-CENSUS` | Soundness / fail-closed | L | proof | — | Add mechanical vector/digest bindings for remaining transcription Lean modules or disclose review-maintained correspondence in gateway verdict assumptions. |
| 27 | `W45-UNCHECKED-DECLARATIONS-TRUSTED` | Soundness / fail-closed | L | providers/contracts | — | Establish or move behind resource_body_checked the 22+ unchecked declarations with analysed bodies (or flag them on Safe rows). |
| 28 | `CG11-FUNCTION-POINTER-PARAMETER-CLOSURE` | Verdict movement / unblocking | S | gateway | — | Teach formal reader to parse function-pointer declarators as one formal so other formals stay eligible for never-bound closure. |
| 29 | `W44-FIRST-EQUAL-IS-A-COMPARISON` | Verdict movement / unblocking | S | gateway | — | Replace texts.iter().position(|t| *t == '=') at crates/qcore-c-gateway/src/legacy_classify.rs:874 with top-level simple assignment scan. |
| 30 | `W45-FB-CROSS-UNIT-USER-PREMISES` | Verdict movement / unblocking | S | providers/contracts | — | Add flb_output_thread.c to a selection and declare/derive neutrality of flb_sched_request_invalidate and flb_task_clear_route_retry_context. |
| 31 | `W45-FB-OR7-FLUSH-CREATE-OPAQUE` | Verdict movement / unblocking | S | providers/contracts | — | Declare neutral user effect of flb_processor_is_active (and callees reached by flb_output_flush_create) to decide OR-7's -1 clause. |
| 32 | `W47-ALIAS-NONNULL-ALLOCATOR-RESULTS` | Verdict movement / unblocking | S | providers/contracts | — | Add W4-checked non-null result contracts for remaining abort-on-OOM wrappers (rd_malloc, rd_strndup, rd_realloc) with abort premise. |
| 33 | `W47-CONDVAR-JOIN-SELF-IDENTIFIER` | Verdict movement / unblocking | S | gateway | — | Apply configured reading to condvar census file set (excluding Windows-only winpthreads.c) and close evthread_pthread.c paths. |
| 34 | `W47-STRICT-PAIR-CALLER-CANDIDATES` | Verdict movement / unblocking | S | gateway | — | Add acutest TEST_ASSERT abort entry to lifecycle census binding table to eliminate core_internal_logger.c:177 reader artifact. |
| 35 | `CG02-FOR-CLAUSE-SEQUENCES` | Verdict movement / unblocking | M | gateway | — | Represent For init/increment as clause blocks and lower them through CG02 elaborator (109 leaves over 71 functions). |
| 36 | `CG05-CALL-ROOTED-PLACES` | Verdict movement / unblocking | M | gateway | — | Support typed places rooted at a call result (binding result to a reserved place before CG10 hops) for the 223 leaves. |
| 37 | `CG05-UNCONTRACTED-INNER-CALLEES` | Verdict movement / unblocking | M | providers/contracts | — | Declare or summarize top uncontracted inner callees (rd_kafka_err2str, XXH_readLE64_align, rd_kafka_msgq_len) for nested calls. |
| 38 | `CG08-CAST-AND-QUERY-RESIDUALS` | Verdict movement / unblocking | M | gateway | — | Close remaining CG08 residuals (explicit (bool)p null refinement, Monkey SizeOf Clang constant, data-only pointer-int comparison, sizeof/cast leaves). |
| 39 | `CG11-POINTER-STORE-SUMMARY-MODE` | Verdict movement / unblocking | M | gateway | — | Add inferred/validated summary mode recording formal slots overwritten with identity-free values with Lean parity. |
| 40 | `CG11-UNRESOLVED-OWNER-POINTER-STORES` | Verdict movement / unblocking | M | gateway | — | Close remaining unresolved-owner identity-free pointer stores and K3 acquired-record/formal-member store residuals. |
| 41 | `CG13-UNION-PUNNING-FLOW-INSENSITIVE` | Verdict movement / unblocking | M | gateway | — | Add dominating tag-test/store live-member reading for union pointer reads (123 guarded OpenTelemetry oneof sites) with Lean parity. |
| 42 | `W44-CALL-ARGUMENT-UNTYPED-ACTUAL` | Verdict movement / unblocking | M | gateway | — | Admit casts and sizeof(*v) unevaluated operands in typed call actuals (remaining 5 freed-alone functions after K1 rule 75). |
| 43 | `W44-CHAIN-INCOMPLETE-RECORD` | Verdict movement / unblocking | M | gateway | — | Narrow lexical whole-record refusals for bit-field, nested-aggregate and two-definition records across typed routes. |
| 44 | `W44-CHAIN-NESTED-AGGREGATE` | Verdict movement / unblocking | M | gateway | — | Type record-valued members in the lexical declaration reader with Lean parity and re-measure opt-in current. |
| 45 | `W44-CHAIN-SUBSCRIPT` | Verdict movement / unblocking | M | gateway | — | Admit scalar-indexed array-of-record elements as chain links with base dereference obligations and Lean parity. |
| 46 | `W44-CHAIN-TYPEDEF-ROOT` | Verdict movement / unblocking | M | gateway | — | Resolve typedef struct T T_t / T_t * in TypedAccessModel::classify_specifiers with Lean parity and re-measure. |
| 47 | `W44-COLLECTION-ARRAYS-STILL-UNRESOLVED` | Verdict movement / unblocking | M | gateway | — | Ensure non-null narrowing/element lowering resolves an admitted T ** collection array in corpus arbiter. |
| 48 | `W45-MEMBER-RELEASE-PREMISES` | Verdict movement / unblocking | M | gateway | — | Extend member-release rules beyond 5k/38j to loop releases, element releases A[i], non-null releases and copied bases. |
| 49 | `W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS` | Verdict movement / unblocking | M | gateway | — | Resolve unreadable declarations and typedef pointer bases/members in shared TypedAccessModel across non-release positions. |
| 50 | `W45-RETURN-POINTER-RESULT-READS` | Verdict movement / unblocking | M | gateway | — | Distinguish pointer loads from interior addresses by member typing in return position with Lean parity. |
| 51 | `W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED` | Verdict movement / unblocking | M | gateway | — | Add per-member record reader / enum-typedef scalar reading for lexical scalar sub-object stores with Lean parity. |
| 52 | `W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED` | Verdict movement / unblocking | M | gateway | — | Add synthetic untagged-struct tags and pointer-typedef roots for lexical scalar sub-object stores with Lean parity. |
| 53 | `W46-LEXICAL-GATE-NON-ACCESS` | Verdict movement / unblocking | M | gateway | — | Close remaining K2 no-typed-access leaves (cast-address actuals, initialized multi-declarators, _Generic strchr) after rule 79. |
| 54 | `W47-ACCESS-PATH-POSITION-RESIDUALS` | Verdict movement / unblocking | M | gateway | — | Close remaining K6 direct-position residuals (identity cast return, call-actual root pointer returns, typedef switch ?:, _Generic condition). |
| 55 | `W47-ALIAS-TYPED-SCALAR-NAMES` | Verdict movement / unblocking | M | gateway | — | Read Clang non-pointer types for remaining K5 non-pointer-name leaves (automatic byte arrays, static const tables, struct stat copies, formals). |
| 56 | `W47-JOIN-AST-CONSERVATIVE-CLASSES` | Verdict movement / unblocking | M | gateway | — | Have AST never-bound closure recognize rule 5l container_of elements and rule 5i sub-object stores with Lean parity. |
| 57 | `W44-CALL-ARGUMENT-NON-STATEMENT` | Verdict movement / unblocking | M | gateway | `W44-CALL-ARGUMENT-UNTYPED-ACTUAL` | Close remaining condition/for/return call-actual residuals (function-pointer actuals, pointer ?: returns, calls through formals). |
| 58 | `W44-CALLEE-NO-CORPUS-BODY` | Verdict movement / unblocking | L | providers/contracts | — | Declare remaining uncontracted no-body callees in their owning provider/plugin crates (Fluent Bit, libc, OpenSSL, zlib/zstd/SASL). |
| 59 | `W45-FB-OR6-ELEMENT-IDENTITY` | Verdict movement / unblocking | L | gateway | — | Support ElementsReleased summaries on mutually recursive components so flush_one/flush_next publish OR-6. |
| 60 | `W47-ALIAS-FLOW-RESIDUALS` | Verdict movement / unblocking | L | gateway | — | Close remaining K5 local-origin alias residuals (call-result base loads, __builtin_expect root closure, loop-carried loaded derefs). |
| 61 | `W47-ARENA-POOL-RESULT-MODE` | Verdict movement / unblocking | L | gateway | — | Design and implement pool/arena resource kind in C04 invalidated by destroy/reset, with Lean parity and cfl_arena_* contracts. |
| 62 | `W45-CALLEE-CASCADE-RESIDUAL` | Verdict movement / unblocking | L | providers/contracts | `W44-CALLEE-NO-CORPUS-BODY` | Work remaining 26 multi-caller callees in W48-CALLEE-DECISION-TABLE classes and re-run cascade rank. |
| 63 | `W47-ALIAS-CALLEE-BORROWED-CLOSURE` | Verdict movement / unblocking | L | gateway | `W44-CALLEE-NO-CORPUS-BODY` | Discharge K4 formal-handed-uncontracted leaves via bottom-up callee closure and Borrowed-position/member-read closure rules with Lean parity. |
| 64 | `CG04-UNCONSULTED-CONDITION-LEAVES` | Coverage / language | S | gateway | — | Emit a consultation parity row for every refused controlling expression to classify the 129 unconsulted leaves. |
| 65 | `REFUSED-HANDON-UNKNOWN-ALIAS-SHIFT` | Coverage / language | S | gateway | — | Localise the 3 unknown_alias removals in rd_string_render to a specific transfer and pin a reduced fixture. |
| 66 | `W45-HELD-UNIT-REASON-CODE-NAMES-HOLD-FIRST` | Coverage / language | S | gateway | — | Count standing reasons separately in unit summary and emit human-resolvable reason_code only for Pending units. |
| 67 | `W45-PLUGIN-LINK-CFG-PREMISE` | Coverage / language | S | gateway | — | Record applied contracts on each function's gateway summary (or prove every applied contract lowers to ContractCall) with per-route tests. |
| 68 | `W45-REFUTED-HOLD-UNIT-REASON` | Coverage / language | S | gateway | — | Add a summary component for refuted and mode-withdrawn holds ahead of source categories in ReasonCategory::classify. |
| 69 | `W45-REVIEW-INHERIT-OWN-MARKER` | Coverage / language | S | providers/contracts | — | Allow a contract-level review marker after 'contract inherit PARENT' in C15/G05a with Lean propagation parity. |
| 70 | `W45-REVISION-LOCK-NOT-PACKAGED` | Coverage / language | S | providers/contracts | — | Package contracts.lock with SHA-256 pin in provider packages and verify in providers/package.py verify when packaged loading is added. |
| 71 | `W46-MONKEY-BACKEND-QUERY-ARMS` | Coverage / language | S | providers/contracts | — | Review all five Monkey _mk_event_backend implementations and static-result mode before adding a pinned declaration. |
| 72 | `W47-EXTERN-ROUTE-REVIEW-CATEGORY` | Coverage / language | S | providers/contracts | — | Include marker clause, reason and category in qcore_contract::extern_bridge::pending_review_refusal (Q023) and update tests. |
| 73 | `W47-INSTANCE-CONTRACT-REASONS-AFTER-PREMISES` | Coverage / language | S | providers/contracts | — | Reword stale P-FRESH-CONTEXT/P-REGISTERED-DESCRIPTORS/P-HEAD-INSTANCE reasons in fluent_bit/input_instance.qv and re-pin. |
| 74 | `W48-QR-CLOSURE-FIRST-REFUSAL-ORDER` | Coverage / language | S | frontend | — | Collect closure spawn-site environment without aborting on earlier enclosing refusals so worker-first refusal order matches twin, or document rule. |
| 75 | `W48-QR-CLOSURE-ROUTES` | Coverage / language | S | frontend | — | Lower closure capture lists on source.bitfield-concurrency.v1 preserving DisjointFootprintsV1 certificates. |
| 76 | `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD` | Coverage / language | S | frontend | — | Carry checked header SHA-256 into build verification and normalize certificate header identity to relative paths. |
| 77 | `W48-QR-FLOAT-NAN-BYTE-VIEW` | Coverage / language | S | frontend | — | Canonicalise NaN bit patterns on typed float Buffer writes/allocations in Rust reference and emitted C for byte-exact native runs. |
| 78 | `W48-QR-RECORD-FIELD-WHOLE-WRITE` | Coverage / language | S | frontend | — | Admit whole sub-record field writes (copy for scalar records, leaf-wise refill for owned records) on buffer and task routes. |
| 79 | `W48-QR-RECORD-THROWS-RESULT` | Coverage / language | S | frontend | — | Emit struct out-parameter for throwing functions returning a record and bind record slots in Result::Ok arms. |
| 80 | `W48-QR-RECORD-WHOLE-MOVE` | Coverage / language | S | frontend | — | Add explicit whole-record move syntax (let g = move f;) re-keying leaf slots with use-after-move refusal and Lean parity. |
| 81 | `W48-QR-SCALAR-CALLS-FIELD-WRITE` | Coverage / language | S | frontend | — | Admit mut effect (or local-record write rule) on source.scalar-calls.v1 to allow p.x = e field writes. |
| 82 | `W48-QR-TASK-LEAF-SHARE-BOUNDS` | Coverage / language | S | frontend | — | Relax global read-share and share-beside-lease bounds to per-resource in frontend ledger, updating read_loans/read_shares tests and Lean. |
| 83 | `W48-QR-TASK-RECORD-ARM-MERGE` | Coverage / language | S | frontend | — | Join disagreeing scalar leaf slot maps across continuing match arms on the scoped-task route. |
| 84 | `W48-QR-TASK-RECORD-BYTE-ACCESS` | Coverage / language | S | frontend | — | Resolve record field paths in qcore_buffer_read(r.buf, i) and raise E::V(r.buf) on the scoped-task route. |
| 85 | `W48-QR-TASK-RECORD-F02` | Coverage / language | S | proof | — | Add ObservedOutcome::Record over leaf outcomes to F02 trace parser with CT03 conservativity proof. |
| 86 | `W47-ARENA-INTERIOR-READING` | Coverage / language | S | providers/contracts | `W47-ARENA-POOL-RESULT-MODE` | Retire interim interior reading of cfl_arena_calloc once W47-ARENA-POOL-RESULT-MODE lands. |
| 87 | `CG02-COMMA-OPERAND-RESIDUALS` | Coverage / language | M | gateway | — | Admit pointer-valued member stores and value ?: regions under comma returns (67 nanopb PB_RETURN_ERROR leaves). |
| 88 | `CG03-RETURN-OPERAND-RESIDUALS` | Coverage / language | M | gateway | — | Close remaining 71 scalar return-operand consultations across CG06, uncontracted callees, and typed actuals. |
| 89 | `CG03-TYPED-SUBSTITUTION-RESIDUALS` | Coverage / language | M | gateway | — | Admit offset-pointer actuals (with CG16 extents) and scalar out-pointer derivations for the 18 refused typed substitutions. |
| 90 | `CG11-UNREAD-POINTER-PLACES` | Coverage / language | M | gateway | — | Admit cast, array, call and volatile roots in typed_place::read_place so rule 10v can decide their pointer stores. |
| 91 | `CG13-UNION-LEAVES-OTHER-CAUSES` | Coverage / language | M | gateway | — | Close remaining union-co-occurring leaves (union member address actuals, calls, pointer stores) across owning cards. |
| 92 | `LOOP-GENERATION-COUNTER-CORRELATION` | Coverage / language | M | gateway | — | Add counted-loop pass == k guard correlation with Lean parity to resolve remaining snappy.c/rd_gz_decompress pass-guarded acquisitions. |
| 93 | `REFUSED-HANDON-LINE-GRANULARITY` | Coverage / language | M | gateway | — | Key refused hand-on tables by statement-granular typed_place_origin and refine union join with Lean parity. |
| 94 | `W44-CALL-ARGUMENT-PROBE-REFUSED` | Coverage / language | M | gateway | — | Resolve the 52 remaining probe-refused call-argument statements via their owning refusal cards and re-measure. |
| 95 | `W44-CALLEE-EXTERNAL-INLINE-DEFINITION` | Coverage / language | M | gateway | — | Add link-identity check for C99 external inline definitions or declare remaining mpack inline callees. |
| 96 | `W44-CHAIN-NON-SCALAR-MEMBER` | Coverage / language | M | gateway | — | Extend member-link machinery past first selection for chains ending in pointer/array/aggregate members. |
| 97 | `W44-CHAIN-UNDECLARED-ROOT` | Coverage / language | M | gateway | — | Type unshadowed file-scope record pointers under CTWIN-PUBLISH premise or narrow unreadable-declaration refusals. |
| 98 | `W44-CONDITION-CALL-ASSIGNMENT` | Coverage / language | M | gateway | — | Route condition assignment destinations through typed statement store classifier with Lean parity. |
| 99 | `W44-CONDITION-CALL-RECURSIVE-LOCAL` | Coverage / language | M | proof | — | Extend QCore.NeutralPrefixPreservation to desugared ContractCall nodes and admit post-publication recursive callees. |
| 100 | `W44-CONDITION-CALL-REFUSED-SHAPES` | Coverage / language | M | gateway | — | Admit remaining K2 condition shapes (negated direct calls, nested calls, function pointers, loop macros) by shape. |
| 101 | `W44-TAIL-NAME-ACTUALS` | Coverage / language | M | gateway | — | Admit live tracked identity as borrowed data tail read (unblocking cb_debug_chunk_complete) with Lean parity. |
| 102 | `W45-CALLEE-EXPRESSION-FORMS` | Coverage / language | M | gateway | — | Admit (&f)(x), function-pointer cast callees and conditional callee desugaring with Lean parity. |
| 103 | `W45-CONTAINER-ROOT-REACH` | Coverage / language | M | gateway | — | Add owner-child nested-container publication relation with Lean parity for the 8 remaining corpus sites in 5 functions. |
| 104 | `W45-FB-BACKLOG-MAP-ARMS` | Coverage / language | M | gateway | — | Add per-arm disposition or caller-side relation for NULL pointer returns with Lean parity to decide flb_input_chunk_map OB-4/OB-5. |
| 105 | `W45-FB-BACKLOG-PUBLICATION-BLOCKED` | Coverage / language | M | gateway | — | Admit backlog->ins->fs_backlog_chunks_size chain read and add membership-uniqueness clause to decide OB-1. |
| 106 | `W45-FB-BACKLOG-REACHABLE-RELEASE` | Coverage / language | M | gateway | — | Add declared form of ElementsReleased (and member-reachable release clause) with Lean parity for backlog/chunk/retry teardown callees. |
| 107 | `W45-FB-USERS-RELEASE-CHECK` | Coverage / language | M | gateway | — | Add may-destroy custody mode for borrowed formals with Lean parity, then declare flb_task_users_release and flb_task_users_dec(FLB_TRUE). |
| 108 | `W45-FOR-CLAUSE-ORIGINAL-SPELLING` | Coverage / language | M | gateway | — | Classify for-loop init/increment clauses from original token spelling instead of split_for_clauses, retiring rule 10c(3). |
| 109 | `W45-FOREIGN-UNLINK-RESIDUAL-SHAPES` | Coverage / language | M | gateway | — | Admit remaining 6 foreign-unlink shapes (static-duration container returns, initialised element names, embedded elements, unlinked members). |
| 110 | `W45-FORMAL-ENTRY-UNLINK` | Coverage / language | M | gateway | — | Add 'unlinks then releases' summary vocabulary for formal-entry destructors (cio_chunk_close, flb_input_chunk_destroy) with Lean parity. |
| 111 | `W45-ILI-PREMISES` | Coverage / language | M | gateway | — | Refine intrusive-list iteration callee-frame/guard premises and admit remaining 43 element + 34 header leaves. |
| 112 | `W45-MEMBER-RELEASE-CHAINS` | Coverage / language | M | gateway | — | Admit member-chain actuals (a->b->c) at nullable Released positions with chain obligations and 5k premises. |
| 113 | `W45-PLUGIN-OBLIGATION-PROPERTY` | Coverage / language | M | providers/contracts | — | Replace generic parameter_mode_respected on remaining v1 user binding claims with a dedicated checked-claim obligation property. |
| 114 | `W45-RETURN-BOUND-BASE-POSITIONS` | Coverage / language | M | gateway | — | Desugar short-circuit dereferences and admit chained/record-object scalar returns on bound bases. |
| 115 | `W45-REVIEW-HELD-DIAGNOSTIC-CATEGORY` | Coverage / language | M | gateway | — | Add dedicated LegacyDiagnosticKind and report category for held/withdrawn calls with deliberate baseline re-pin. |
| 116 | `W45-REVIEW-POSITION-PRECISE-HOLD` | Coverage / language | M | gateway | — | Add partial-application semantics for clause-level review markers when deferred positions carry no tracked identity, with Lean proof. |
| 117 | `W45-SUB-OBJECT-STORE-CHAIN` | Coverage / language | M | gateway | — | Admit scalar sub-object stores through nested aggregates and chains with Lean parity. |
| 118 | `W45-SUB-OBJECT-STORE-PREFIX` | Coverage / language | M | gateway | — | Admit cast roots in lexical sub-object store route and (*PP)->f roots through T ** bases with Lean parity. |
| 119 | `W45-SUB-OBJECT-STORE-VALUE-SHAPES` | Coverage / language | M | gateway | — | Admit typed pointer reads, other-object addresses and arithmetic as sub-object store values with Lean parity. |
| 120 | `W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT` | Coverage / language | M | providers/contracts | — | Support non-parameter member-invocation objects and variadic-tail callback clauses so flb_log_print states its cmt.log_cb reach. |
| 121 | `W46-FLUENT-METADATA-CALLBACK-EFFECT` | Coverage / language | M | providers/contracts | — | Key cross-unit static log_cb definitions in member closure, add view-lifetime reading for metadata views, and revisit fstore_storage.qv. |
| 122 | `W46-HEADER-INLINE-DECLARED-UNCHECKED` | Coverage / language | M | providers/contracts | — | Measure and lift W4 body refusals for unchecked static-inline declarations (mk_utils_libc_error, rd_atomic*, rd_file_read, header_inlines.qv) or record their permanent refusals. |
| 123 | `W46-LIBEVENT-DEBUG-GETTER-CALLBACKS` | Coverage / language | M | providers/contracts | — | Add source-profile callback-exclusion premise or callback-effect clause for Libevent debug/count getters and pin body variants. |
| 124 | `W46-METRIC-TRACE-CALLBACK-PREMISES` | Coverage / language | M | providers/contracts | — | Close S3-PREPASS-UNREAD-GRAPH-ISOLATION and VARIADIC-TAIL-BESIDE-CALLBACK-CLAUSES for cmt_log_print and state ctr_mpack_consume_* callback premises. |
| 125 | `W46-METRIC-TRACE-REACHABLE-OWNERSHIP` | Coverage / language | M | providers/contracts | — | Add member-owner lifetime/replacement relation with Lean parity to declare ctr_id_get_buf, ctr_id_set and trace setters. |
| 126 | `W47-CONDVAR-JOIN-CENSUS-READING-GAPS` | Coverage / language | M | gateway | — | Add pre-spawn caller-object phase, nested-base keys and CFG goto/switch reading to condvar/join census. |
| 127 | `W47-CONDVAR-JOIN-INSTANCE-IDENTITY` | Coverage / language | M | gateway | — | Derive flb_create allocation freshness for chunk-trace pipeline contexts and read the 3 remaining join identities. |
| 128 | `W47-FIELDS-BY-MEMBER-VOID-ESCAPES` | Coverage / language | M | gateway | — | Follow the 18 non-discard void* instance escapes across functions to typed readbacks or releases and tie in_blob.c:761 to non-instance. |
| 129 | `W47-LIFECYCLE-CREATOR-CONTRACT` | Coverage / language | M | providers/contracts | — | Add result-side lifecycle creator clause checked against creator body to replace FLUENT_BIT_LIFECYCLE_CREATORS table. |
| 130 | `W47-LIFECYCLE-PATH-FEASIBILITY` | Coverage / language | M | gateway | — | Track helper NULL returns into caller guards in lifecycle census to prune infeasible undetermined continuations. |
| 131 | `W47-P-INSTANCE-CONTEXT` | Coverage / language | M | gateway | — | Add data-flow derivation of ctx->ins through ins->context (flb_input_set_context) for the 128 plugin-context collector sites. |
| 132 | `W47-PREDEFINED-VALUE-COMPARISONS` | Coverage / language | M | gateway | — | Evaluate predefined macro integer comparisons (#if __GNUC__ >= 4) from recorded -dM values with Lean parity. |
| 133 | `W47-PREMISES-CREATIONS-SUCCEED` | Coverage / language | M | gateway | — | Condition fixed-test discharge on flb_create/flb_input creation success or derive collector callback unreachable on failure. |
| 134 | `W47-PREMISES-CURRENT-HANDLE` | Coverage / language | M | gateway | — | Derive per flb_coro_get/co_active site (25 sites) that the published handle is resumed only on its own thread's loop after yield. |
| 135 | `W47-PREMISES-PLUGIN-DIR-UNDERIVED-REGISTRATIONS` | Coverage / language | M | gateway | — | Key ne.c:157 cb_init dispatch by record type and track context-field instance stores for the 27 underived plugin registrations. |
| 136 | `W47-PREMISES-THREADED-SET-BEFORE-START` | Coverage / language | M | gateway | — | Derive for the 6 remaining is_threaded write sites that each precedes flb_input_instance_init on every path. |
| 137 | `W47-STRICT-PAIR-BODY-RESIDUALS` | Coverage / language | M | gateway | — | Read mk_utils_worker_spawn return against pthread_create to put L7 in force and resolve flb_start restart policy. |
| 138 | `W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL` | Coverage / language | M | gateway | — | Add argument-conditional nullness (result NULL when param k is NULL) to inferred W4 summaries with Lean parity. |
| 139 | `W47-TAIL-PAUSE-BINDING-RESIDUALS` | Coverage / language | M | providers/contracts | — | Bind or formally scope out residuals R1, R3, R4, R5, R6 of the in_tail pause/resume census. |
| 140 | `W48-QR-ERROR-VARIANT-INSPECTION` | Coverage / language | M | frontend | — | Add ArithmeticError variant pattern matching / rendering on scalar and task routes with Lean parity and native runs. |
| 141 | `W48-QR-EXTERN-VALUE-BRANCHES` | Coverage / language | M | frontend | — | Admit G02i if-branches over extern bool values with both arms checked against custody ledger and native runs. |
| 142 | `W48-QR-F02-TYPED-PAYLOADS` | Coverage / language | M | proof | — | Add typed Buffer payload variants (including float NaN rule) to F02 ObservedEvent and prove conservativity in QCore.TaskTraceFixedOutcomes. |
| 143 | `W48-QR-FFI-LAYOUT-ATTRIBUTES` | Coverage / language | M | frontend | — | Read Clang-reported packed/aligned/bit-field layouts in ffi_layout with well-defined emitted C read proof or record permanent refusal. |
| 144 | `W48-QR-FFI-MUT-POINTER` | Coverage / language | M | frontend | — | Support ptr<mut, STRUCT> FFI calls via declared post-state or listed-field havoc reusing W48-QR-USABLE-RECORDS field writes. |
| 145 | `W48-QR-FFI-NESTED-AND-ARRAY-FIELDS` | Coverage / language | M | frontend | — | Support nested imported structs and fixed-length G02t scalar arrays in source.ffi.v1 with recursive layout/offsetof assertions. |
| 146 | `W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF` | Coverage / language | M | proof | — | Prove Dragon4 dec renderer round-trip and shortest-digit properties against QCore.Ieee754.round and bind Rust vectors. |
| 147 | `W48-QR-NESTED-OWNED-SUBRECORD-MOVE` | Coverage / language | M | frontend | — | Add MoveOutRecord IR op re-keying owned sub-record leaves and leaving drop-tolerated holes with Lean parity. |
| 148 | `W48-QR-TASK-RECORD-EPOCH` | Coverage / language | M | frontend | — | Derive epoch allocation/credit/recovery shape over record leaf captures and owned record results with QCore.ScalarEpochTasks parity. |
| 149 | `W48-QR-TYPED-ERROR-CONTINUING-ARMS` | Coverage / language | M | frontend | — | Add slot-map join for continuing match arms on source.scalar-calls.v1 with C if/else emission and Lean parity. |
| 150 | `W48-QR-TYPES-ERROR-PAYLOAD` | Coverage / language | M | frontend | — | Extend TaskFunction::error_payloads and ErrorType to carry typed own<Buffer<T>> payloads with Lean parity and native runs. |
| 151 | `W48-QR-VALUE-STATEMENT-EXPRESSIONS` | Coverage / language | M | frontend | — | Reuse scalar expression parser/bidirectional typing for nested value expressions across extern, task and buffer routes. |
| 152 | `CG06-VALUE-CONNECTIVE-RESIDUALS` | Coverage / language | M | gateway | `CG05-UNCONTRACTED-INNER-CALLEES` | Close remaining rule 10z/11m value-connective residuals (I04 run identity, leaf cap, uncontracted siblings, _Generic conditions). |
| 153 | `W43-COLLECTION-ACCUSING-UNEXERCISED-IN-CORPUS` | Coverage / language | M | gateway | `W44-COLLECTION-ARRAYS-STILL-UNRESOLVED` | Attribute element-collection accusing leaves in the first arbiter where a corpus collection array resolves. |
| 154 | `W44-CHAIN-CALL` | Coverage / language | M | gateway | `W44-CALL-ARGUMENT-UNTYPED-ACTUAL` | Compose chain reader and per-link obligations inside modeled call arguments with Lean parity. |
| 155 | `W44-CONDITION-CALL-FREE-OPERAND` | Coverage / language | M | gateway | `CG08-CAST-AND-QUERY-RESIDUALS` | Admit remaining 63 call-free condition operands (array sizeof queries and __builtin_expect) via elaborator. |
| 156 | `W44-CONDITION-CALL-INDIRECT-ARGUMENT` | Coverage / language | M | gateway | `W44-CALL-ARGUMENT-UNTYPED-ACTUAL` | Re-measure call-indirect-argument condition leaves after K1/CG10/W48 lifts and admit remaining safe actual shapes. |
| 157 | `W44-PRINTF-NESTED-INNER-CALLEES` | Coverage / language | M | providers/contracts | `CG05-UNCONTRACTED-INNER-CALLEES` | Contract/summarize remaining 61 uncontracted printf inner callees and resolve the 2 remaining non-footprint leaves. |
| 158 | `W45-FB-OR1-FLUSH-ONE-UNATTRIBUTED` | Coverage / language | M | gateway | `W45-FB-OR6-ELEMENT-IDENTITY` | Add element-aware exit clause for flb_output_task_queue_flush_one once OR-6 publishes. |
| 159 | `W46-ROUTING-QUERY-EXTENTS` | Coverage / language | M | providers/contracts | `CG16-BOUNDS-CONTRACT-TRANSPORT` | Author reviewed bounds v1 extent declarations for input_chunk_has_magic_bytes/flb_routes_mask_is_empty and wire bounds transport. |
| 160 | `W47-LOOP-OWNER-COROUTINE-POST-YIELD` | Coverage / language | M | gateway | `W47-PREMISES-CURRENT-HANDLE` | Derive post-yield coroutine resumer from thread-local flb_engine_evl_set/get bindings for the remaining 5 plugin sites. |
| 161 | `W47-LOOP-OWNER-UNDECLARABLE-OPERATIONS` | Coverage / language | M | providers/contracts | `W47-LOOP-OWNER-AUDIT-ROUTE` | Add requires resource_loop_owner(...) to the 7 declared collector-registration and Monkey event-loop contracts and check via census. |
| 162 | `W48-QR-FFI-ROUTE-SCOPE` | Coverage / language | M | frontend | `W48-QR-FFI-NESTED-AND-ARRAY-FIELDS` | Compose source.ffi.v1 unsafe-FFI assumption with value statements, branches, loops, buffers and library-mode modules. |
| 163 | `CG01-T-CONSUMER-ADMISSIONS` | Coverage / language | L | gateway | — | Audit and extend NodeAdmission/ControlAdmission across the 19 LEGACY route-T import sites as new profile functions demand them. |
| 164 | `CG10-TYPED-PLACE-RESIDUALS` | Coverage / language | L | gateway | — | Emit per-statement refusal rows splitting the 6,354 unread M01 statements and add occurrence identity for position operands. |
| 165 | `CG30-DIALECTS-FLAGS-TYPES` | Coverage / language | L | gateway | — | Adopt demanded C23/C2y features, non-LP64 targets keyed on CTargetIdentity, and CTypeId-based reader admissions with Lean parity. |
| 166 | `LEAK-PATH-SCALAR-CORRELATION` | Coverage / language | L | gateway | — | Add bounded scalar-flag/pass-counter branch correlation with Lean parity to decide the 7 infeasible leak witnesses. |
| 167 | `REFUSED-HANDOFF-WITHDRAWN-ACCUSATIONS` | Coverage / language | L | gateway | — | Contract or model refused statements withdrawing the 128 validated leak leaves and re-attribute returning accusations. |
| 168 | `W44-CALL-ARGUMENT-CUSTODY-POSITION` | Coverage / language | L | gateway | — | Extend projection to name member- and element-held identities at custody-taking call positions with Lean parity. |
| 169 | `W44-CALL-RESULT-INDIRECT-DESTINATION` | Coverage / language | L | gateway | — | Admit call-result stores into formal parents, nested members, elements, pointer-typedef members and one-arm stores with Lean parity. |
| 170 | `W44-CALLEE-CROSS-UNIT-SUMMARY` | Coverage / language | L | gateway | — | Close remaining cross-unit link standing and Unknown home-body blockers on the scaled cross-unit summary route. |
| 171 | `W44-CALLEE-DESTRUCTOR-SUMMARY` | Coverage / language | L | gateway | — | Model list-walk and member-release shapes in destructor bodies so W4 validates Released summaries. |
| 172 | `W44-CHAIN-BOUND-ROOT` | Coverage / language | L | gateway | — | Replace syntactic UntrackedBases::never_bound with flow-sensitive containment facts and Lean parity. |
| 173 | `W45-FB-SYSTEM-SLICE-RESIDUALS` | Coverage / language | L | providers/contracts | — | Close remaining W45-FB-SYNC-PREMISES, source candidates (BC-1, BX-1/2, N1-N3), and P1 slice blockers on fluent-bit-system. |
| 174 | `W45-SUB-OBJECT-STORE-FORMAL-VALUE` | Coverage / language | L | gateway | — | Add derived Stored (and removal inverse) summary mode for storing one formal into another formal's record with Lean parity. |
| 175 | `W45-SUB-OBJECT-STORE-OWNED-VALUE` | Coverage / language | L | gateway | — | Add inferred/validated summary mode for storing an owned value into a formal's record with Lean parity. |
| 176 | `W46-ACCESS-PATH-PARITY` | Coverage / language | L | gateway | — | Define semantic equivalence across legacy and typed access-plan vocabularies and resolve scalar/chain disagreements before retiring any route. |
| 177 | `W46-FLUENT-FLUSH-LIFECYCLE-BOUNDARY` | Coverage / language | L | providers/contracts | — | State and check flush create/destroy/finished/dispatch lifecycle effects with Lean parity while preserving OR-1/OR-7 refutations. |
| 178 | `W47-CONDVAR-JOIN-DESCENDANT-JOINS` | Coverage / language | L | gateway | — | Add CFG goto reading and raise/resolve nesting/hop limits in condvar/join census so engine-thread descendant joins derive within budget. |
| 179 | `W47-CONDVAR-JOIN-PREMISES` | Coverage / language | L | gateway | — | Add points-to/data-flow derivation for P-SYNC-INSTANCE, P-JOIN-IDENTITY, P-RETAIN and P-LIFECYCLE-INSTANCE in condvar census. |
| 180 | `W47-EXTERNAL-RESIDUAL-RANKING-R2` | Coverage / language | L | providers/contracts | — | Work remaining W48-CALLEE-DECISION-TABLE classes and transparent-union accept4/bind reader gaps and re-rank. |
| 181 | `W47-LOOP-OWNER-FIELD-KEYED-V-AND-F` | Coverage / language | L | gateway | — | Add instance-sensitive vtable dispatch and threaded-flag configuration flow to the loop-owner census. |
| 182 | `W48-QR-CLOSURE-VALUES` | Coverage / language | L | frontend | — | Add affine closure value types to the scoped-task route with creation-time capture transferability and QCore.Closures parity. |
| 183 | `W48-QR-OWNED-RECORD-ACROSS-CALL` | Coverage / language | L | frontend | — | Add own<R>/borrow<R> record parameters and move/borrow arguments on source.resource-calls.v1 with Lean parity and ASan/LSan runs. |
| 184 | `W44-CALL-ARGUMENT-UNCONTRACTED` | Coverage / language | L | providers/contracts | `W44-CALLEE-NO-CORPUS-BODY` | Contract or summarize run-defined uncontracted callees behind K1 statement/condition call-actual leaves. |
| 185 | `W44-CONDITION-CALL-UNCONTRACTED` | Coverage / language | L | providers/contracts | `W44-CALLEE-NO-CORPUS-BODY` | Contract or summarize the 298 uncontracted callees named in AG3 condition leaves (top: rd_list_elem, rd_kafka_conf_is_modified). |
| 186 | `W48-QR-TASK-FFI-STRUCT-WORKER` | Coverage / language | L | frontend | `W48-QR-FFI-ROUTE-SCOPE` | Compose source.ffi.v1 with scoped-task route so imported structs (and closures capturing them) cross spawns under AssumedVerdict. |
| 187 | `W47-LOOP-OWNER-INSTANCE-FLOW` | Coverage / language | L | gateway | `W47-P-INSTANCE-CONTEXT`, `W47-PREMISES-THREADED-SET-BEFORE-START` | Derive general P-INSTANCE, immutable threaded flag and engine-thread config identity in loop-owner census. |
| 188 | `CARD-TIP-CITATION-SQUASHED-WIP` | Tooling / runtime / CI / docs | S | docs | — | Append an erratum note to w45-user-contract-plugins/README.md correcting 'test-only clippy fix' and require reachable refs/tree digests. |
| 189 | `CHECKPOINT-TWO-PHASE-RESUME-NEVER-REUSES` | Tooling / runtime / CI / docs | S | tooling | — | Use phase-qualified .qo paths in checkpoint_run.rs so resumed two-phase runs reuse phase-2 groups, with a test. |
| 190 | `EP-CENSUS-PREMISE-ON-UNDECIDED-OBLIGATION` | Tooling / runtime / CI / docs | S | docs | — | Append a note/overlay to the engine loop census marking premise PW (OB-3) undecided until OB-3 is decided. |
| 191 | `FB-AUDIT-03-CROSS-OUTPUT-EVICTION` | Tooling / runtime / CI / docs | S | runtime | — | Run pinned two-output eviction trace confirming sb_release_output_queue_space wrapper removal and single chunk close. |
| 192 | `FB-AUDIT-03-LEDGER-BOUND` | Tooling / runtime / CI / docs | S | runtime | — | Run pinned native Fluent Bit ledger boundary trace at F+B+P=L and L+1 testing SIZE_MAX and ssize_t cast. |
| 193 | `FB-PLAN-CARDS-UNTRACKED` | Tooling / runtime / CI / docs | S | docs | — | Update docs/plans/fluent-bit-system-coverage/README.md status cells and register FB-SYSTEM-EXTENSIONS / FB-BACKLOG-ACCOUNTING if still prospective. |
| 194 | `FEATURE-GATED-SINK-GUARD-OUTSIDE-STANDING-GATE` | Tooling / runtime / CI / docs | S | CI | — | Add `cargo test -p qcore-c-gateway --features indirect-census --lib` to the standing gate / runner or document CI-only policy. |
| 195 | `NATIVE-OBSERVATION-UPSTREAM-WORDING` | Tooling / runtime / CI / docs | S | docs | — | Append an observed-local erratum note beside w43-descriptor-native-check/README.md:71 and wave-45.md:28. |
| 196 | `PIN-NOT-IN-LOCK-ARM-UNREACHED` | Tooling / runtime / CI / docs | S | tooling | — | Add fixtures driving empty-identities lock entry, pin --check stale arms, and audit-route unknown lock_version. |
| 197 | `REFUTED-TWO-PHASE-ROUTE-UNTESTED` | Tooling / runtime / CI / docs | S | tooling | — | Add a qcore-audit integration test with a self-refuting body and cross-unit caller checking two phases, jobs 1 vs N, and whole vs checkpointed. |
| 198 | `STATUS-LATEST-GATE-STALE` | Tooling / runtime / CI / docs | S | tooling | — | Add a Python test verifying docs/STATUS.md's 'Latest validated gate' figures match the cited integration/gate.json. |
| 199 | `SUBCOMMAND-FAILURE-ARMS-UNREACHED` | Tooling / runtime / CI / docs | S | tooling | — | Add host-level tests in subcommand_plugins.rs driving plugin-spawn, plugin-escaped-descendant and exit-0 plugin-reported-failure. |
| 200 | `W44-CALL-ARGUMENT-FAMILY-WINDOW` | Tooling / runtime / CI / docs | S | tooling | — | Update census residual scripts to read the call stream before W43's shape classifier. |
| 201 | `W44-CHAIN-CLASS-NOT-A-CHAIN` | Tooling / runtime / CI / docs | S | tooling | — | Run ACCESS-PATH-RESIDUAL-CENSUS corrected classifiers on the opt-in current route and retire this measurement correction. |
| 202 | `W45-CHECKPOINT-RESUME-PREPARATION-DUPLICATE` | Tooling / runtime / CI / docs | S | tooling | — | Extract one shared unit preparation helper used by both current.rs evaluate_entry_into and checkpoint_run::fingerprint_task with a test. |
| 203 | `W45-DOCS-PRESERVATION-VERIFIER-DECAYED` | Tooling / runtime / CI / docs | S | tooling | — | Replace the decayed preservation verify.py with a live Python check over the 59 still-preserved blocks or formally retire the pin. |
| 204 | `W45-FB-BACKLOG-EXIT-WRAPPERS` | Tooling / runtime / CI / docs | S | runtime | — | Run ASan exit-time trace on a fan-out fixture to check whether sb_destroy_backlogs leaks its own queue wrappers. |
| 205 | `W45-FB-CIO-MAP-FAILED-STATE` | Tooling / runtime / CI / docs | S | runtime | — | Run native trace forcing one real mmap failure on a backlog chunk to observe cio_chunk_is_up and next access. |
| 206 | `W45-FB-RING-BUFFER-DRAIN-UNBOUNDED` | Tooling / runtime / CI / docs | S | runtime | — | Run native Fluent Bit trace with a threaded producer at/above drain rate vs quiescent control to bound EP-L047. |
| 207 | `W45-FB-SCHED-RANDOM-RANGE` | Tooling / runtime / CI / docs | S | runtime | — | Run native trace with scheduler.cap = scheduler.base - 1 vs default control to record EP-L096 outcome. |
| 208 | `W45-FB-SYNCHRONOUS-PREMISE-UNEVIDENCED` | Tooling / runtime / CI / docs | S | docs | — | Archive the grep command, exit code and matches verifying no in-tree plugin sets FLB_OUTPUT_SYNCHRONOUS at 046accf6 and 864c3d97. |
| 209 | `W45-JSON-TEXT-DUPLICATE` | Tooling / runtime / CI / docs | S | tooling | — | Replace crates/qcore-audit/src/prepare_json.rs (PyJson) with quirin_audit_plugin::json_text::JsonText and delete prepare_json.rs. |
| 210 | `W45-PLUGIN-EXECUTION-PROFILE` | Tooling / runtime / CI / docs | S | runtime | — | Add configurable execution-profile/confinement selection for inline and repository bindings, failing closed when unenforced. |
| 211 | `W45-RECONCILIATION-SUBSTRING-CLAIMS` | Tooling / runtime / CI / docs | S | tooling | — | Anchor reconciliation_sweep.py --check substring assertions to tokens/fields (or mark the three historical claims) so '281' cannot match inside '17,281'. |
| 212 | `W45-REVIEW-CONFIG-ROUTE-SECTION` | Tooling / runtime / CI / docs | S | tooling | — | Wire qcore_audit::pending_review::section and console tally into configured route in crates/qcore-audit/src/lib.rs with a test. |
| 213 | `W45-REVIEW-HELD-CALL-SITE-COUNT` | Tooling / runtime / CI / docs | S | tooling | — | Count textual call sites rewritten by review_hold::hold_call_sites per unit and publish beside recorded refusals. |
| 214 | `W45-REVISION-COMPARE-MATCHED-IDENTITY` | Tooling / runtime / CI / docs | S | tooling | — | Extend quirin-audit compare to report pinned contracts whose matched_reviewed_at identity changed, with a two-revision fixture test. |
| 215 | `W45-REVISION-PIN-ROUTES` | Tooling / runtime / CI / docs | S | tooling | — | Inventory all verdict-publishing routes and make non-audit routes evaluate pins or refuse pinned contracts with tests. |
| 216 | `W47-REGION-MACRO-FACTS-FILE-LIST` | Tooling / runtime / CI / docs | S | tooling | — | Emit region part files from the census example and read them in region_facts.py instead of hardcoding REGION_FILES. |
| 217 | `W48-QR-FFI-CLI-CONTRACT-SELECTION` | Tooling / runtime / CI / docs | S | tooling | — | Add a total-or-reject extern-contract selection flag to quirin check/emit CLI so examples/ffi/header_sum.qr runs from CLI. |
| 218 | `W48-QR-FLOAT-MSVC-NATIVE` | Tooling / runtime / CI / docs | S | CI | — | Run W48 float boundary/renderer/payload native suites on Windows/MSVC (/fp:strict) and macOS/arm64 (-ffp-contract=off). |
| 219 | `WAVE-45-RECORD-ERRATA` | Tooling / runtime / CI / docs | S | docs | — | Append errata notes beside the 6 listed frozen wave-45 records and cross-reference FB-AUDIT-03-ZERO-PROGRESS / W45-FB-BACKLOG-TRANSIENT-STICKY-ERROR. |
| 220 | `WINDOWS-F02-RUN-REVISION-UNBOUND` | Tooling / runtime / CI / docs | S | CI | — | Re-record the Windows F02 run logs with commit SHA and tree digest beside docs/reports/archive/language-and-tooling/windows-test-portability/. |
| 221 | `W47-FLB-CREATE-STOP-UNSTARTED` | Tooling / runtime / CI / docs | S | runtime | `W47-LIFECYCLE-CREATOR-CONTRACT` | Run fault-injected native trace on mk_event_channel_create failure in flb_create or derive creator local via W47-LIFECYCLE-CREATOR-CONTRACT. |
| 222 | `W45-REVISION-HOLD-REPORTING` | Tooling / runtime / CI / docs | S | tooling | `W45-REVIEW-HELD-CALL-SITE-COUNT`, `W45-REVIEW-HELD-DIAGNOSTIC-CATEGORY` | Apply held-call textual count and dedicated diagnostic category to contract-pin-mismatch holds. |
| 223 | `AUDIT-ROW-ASSUMPTIONS-UNRECORDED` | Tooling / runtime / CI / docs | M | tooling | — | Record declared-contract premises on per-function/per-unit audit rows (or linked row-keyed sidecar) beside rule_obligations. |
| 224 | `CHECKPOINT-REFUTED-DIGEST-MISMATCH-UNDRIVEN` | Tooling / runtime / CI / docs | M | tooling | — | Add checkpoint_cli.rs fixtures driving phase-1/phase-2 refuted-table digest mismatch and every listed resume/compose refusal arm. |
| 225 | `MACOS-GATE-FAILURES-UNTRACKED` | Tooling / runtime / CI / docs | M | CI | — | Classify the 13 Rust and 15 Python macOS gate failures in docs/development/platform-evidence.md and repair fixture assumptions. |
| 226 | `W43-DESC-NATIVE-COVERAGE-GAPS` | Tooling / runtime / CI / docs | M | runtime | — | Add pinned Fluent Bit native scenarios for unobserved descriptor callees or record a declared shared-library boundary. |
| 227 | `W44-NO-BUILD-GENERATED-CONFIGURATION` | Tooling / runtime / CI / docs | M | tooling | — | Add a declared, digest-bound generated-header/definitions configuration input for quirin-audit contracts. |
| 228 | `W44-NO-BUILD-HEADER-PROVENANCE` | Tooling / runtime / CI / docs | M | tooling | — | Record per-unit included header paths and SHA-256 digests from preprocessed line markers in quirin-audit contracts. |
| 229 | `W44-PROVIDER-SUITE-SERIAL` | Tooling / runtime / CI / docs | M | CI | — | Time provider workspace test binaries individually and extend scripts/run_test_binaries.py EXCLUSIVE audit if non-provider binaries dominate. |
| 230 | `W44-TEST-CRITICAL-PATH-ROUTE-PARITY` | Tooling / runtime / CI / docs | M | CI | — | Share retained-backend fixture in compiler/tests/unsupported_close_route_parity.rs:180 and gate heavy parity binaries on route seams. |
| 231 | `W45-CHECKPOINT-CERTIFICATE-BODIES` | Tooling / runtime / CI / docs | M | tooling | — | Make LegacySafetyCertificate and callee summaries serializable and add checkpoint schema v2 sections for them. |
| 232 | `W45-CHECKPOINT-CONTRACTS-AND-CONFIGURED-ROUTES` | Tooling / runtime / CI / docs | M | tooling | — | Wire group-by-group --checkpoint-dir sealing, resume and compose into no_build.rs and run_config_with_jobs with byte-identity tests. |
| 233 | `W45-CHECKPOINT-GROUPS-IN-FLIGHT` | Tooling / runtime / CI / docs | M | tooling | — | Add --max-groups-in-flight M to checkpoint_run so groups overlap while sealing in plan order, measured at 1/4/16 jobs. |
| 234 | `W45-CHECKPOINT-JOBS-MEMORY` | Tooling / runtime / CI / docs | M | tooling | — | Add memory-aware unit admission (RSS or per-unit weight budget) in checkpointed runs and remeasure corpus RSS. |
| 235 | `W45-FB-ENGINE-REVISITS-UNEXERCISED` | Tooling / runtime / CI / docs | M | runtime | — | Run native fault-injected traces with controls for cross-invocation revisit sites EP-V2, EP-V3 and EP-V4. |
| 236 | `W45-REVIEW-HOLD-CROSS-UNIT-REFUTATION` | Tooling / runtime / CI / docs | M | tooling | — | Compute first-phase cross-unit refutation table from held-declaration second analyses as well and include its digest in run identity. |
| 237 | `W45-REVISION-SCANNER-LEXICAL` | Tooling / runtime / CI / docs | M | tooling | — | Bind pinned-source identity to preprocessed definitions seen by analysed units and measure false-mismatch delta vs c_identity.rs. |
| 238 | `W45-SUBCOMMAND-CONFINEMENT` | Tooling / runtime / CI / docs | M | runtime | — | Run external quirin-audit subcommands under linux-confined-v1 with tests refusing outside writes and escaping descendants. |
| 239 | `W45-SUBCOMMAND-NON-UNIX` | Tooling / runtime / CI / docs | M | runtime | — | Implement Windows job-object containment with quotas for external subcommands and run integration tests on Windows CI. |
| 240 | `W47-CLOSURE-MACRO-CALLS-NAME-KEYED` | Tooling / runtime / CI / docs | M | tooling | — | Extend token-dump macro-call extraction to every compile command reached by widened closure to retire name-keyed fallback. |
| 241 | `W47-ENGINE-THREAD-JOIN-CANDIDATES` | Tooling / runtime / CI / docs | M | runtime | — | Run TSan/fault-injection native observations for remaining candidates (ii) unsynchronised ctx->status read and (iv) output pool skipped join. |
| 242 | `W47-LOOP-OWNER-UNTYPED-SITES` | Tooling / runtime / CI / docs | M | tooling | — | Type untyped field-dispatch sites (including mk_http.c:746 and generated-header units) or prove excluded plugins outside program. |
| 243 | `W47-PIN-MISMATCH-ROW-REASON` | Tooling / runtime / CI / docs | M | tooling | — | Publish pin_holds (withheld declaration and mismatch reason) on every function row holding a contract-pin-mismatch call with Lean parity. |
| 244 | `W47-PREDEFINED-FACTS-UNGENERATED-SOURCES` | Tooling / runtime / CI / docs | M | tooling | — | Run predefined-macro derivation on a prepared build that generates all 34 bison/flex/luajit sources so census headers decide. |
| 245 | `W47-TAIL-PAUSE-TEST-UNIT` | Tooling / runtime / CI / docs | M | tooling | — | Add a pinned FLB_TESTS_RUNTIME prepare variant and acutest profile or record test-harness exclusion boundary. |
| 246 | `W48-QR-TYPES-MSVC-NATIVE` | Tooling / runtime / CI / docs | M | CI | — | Build and run the W48 fixed-width, FFI, record and task native test suites under MSVC /W4 /WX on Windows CI. |
| 247 | `W44-AUDIT-CRITICAL-UNIT` | Tooling / runtime / CI / docs | L | tooling | — | Parallelise per-function analysis within a unit or cut per-unit cost of rdkafka_admin.c and rdkafka_mock_handlers.c. |
| 248 | `W45-PLUGIN-COUNTEREXAMPLE-CHECKER` | Tooling / runtime / CI / docs | L | runtime | — | Implement a trusted-core CounterexampleChecker validating plugin Unsafe witnesses against core obligations with mutation tests. |
| 249 | `W45-SUBCOMMAND-CERTIFICATE-ROUTE` | Tooling / runtime / CI / docs | L | runtime | — | Implement a versioned trusted-core certificate checker for subcommand plugin claims (e.g. OpenSSL/libcurl check records) issuing CoreCertificate. |
| 250 | `W47-LOOP-OWNER-AUDIT-ROUTE` | Tooling / runtime / CI / docs | L | tooling | — | Wire whole-program loop-owner census results into per-unit audit routes with digest-bound inputs. |
| 251 | `W47-CONDVAR-JOIN-AUDIT-ROUTE` | Tooling / runtime / CI / docs | L | tooling | `W47-LOOP-OWNER-AUDIT-ROUTE` | Wire whole-program condvar/join census results into per-unit audit routes beside W47-LOOP-OWNER-AUDIT-ROUTE. |

## `USER-GATED` entries (17)

| ID | Decision needed |
|---|---|
| `W43-COLLECTION-UNREACHED-ELEMENT-NODE` | Decide whether an unreached modelled element node needs no firewall containment or must be rejected when it has no settled incoming state. |
| `W43-DESC-FLB-CONFIG-CHANNEL-DOUBLE-CLOSE` | Decide whether to report the flb_config_exit ch_event.fd / ch_manager[0] double-close upstream to Fluent Bit or leave it unreported. |
| `W43-DESC-FLB-SCHED-TIMER-DOUBLE-CLOSE` | Decide whether to report the flb_sched_destroy timer_fd double-close upstream to Fluent Bit or leave it unreported. |
| `W43-DESC-FLB-STORAGE-SCAN-DOUBLE-FREE` | Decide whether to route the flb_storage_destroy ChunkIO double-free finding upstream to Fluent Bit or leave it unreported. |
| `W43-DESC-MONKEY-BIND-FAILURE-LEAK` | Decide whether to route the mk_socket_server bind/listen-failure socket leak upstream to Monkey or leave it unreported. |
| `W43-DESC-FLB-PROXY-HANDLE-UNRELEASED` | Decide whether to route the unreleased proxy dl handle upstream or accept the process-lifetime handle as intended. |
| `W43-DESC-CTR-RANDOM-ZERO-DESCRIPTOR` | Decide whether to route the ctr_random_get fd > 0 (descriptor 0 leak) finding upstream to ctraces or leave it unreported. |
| `W44-CONDITION-DISCARDED-DERIVED-RESULT` | Decide whether a discarded derived call result in a condition stays lowered as a discarded None or must bind a synthetic temporary. |
| `W44-CALL-ARGUMENT-ACCUSING-UNEXERCISED-IN-CORPUS` | Decide whether unit/fixture tests and Lean proof suffice for the unexercised-in-corpus use_after_release arm or whether to wait for a corpus witness. |
| `W44-CONTRACT-MANIFEST-ORDER-DIGEST` | Decide whether to reorder cycle19-resource-contracts.json to load-path order (deliberately moving the manifest digest) or accept order-sensitivity by design. |
| `PROVISIONAL-UNSAFE-VALIDATION-STANDARD-UNSTATED` | Define in spec §L20 or docs/agents/operations.md what 'validated' means for a provisional Unsafe (projection path under named premises vs proved branch feasibility). |
| `W47-LIB-ENGINE-THREAD-REVIEW` | Human reviewer must settle the custody clauses for flb_start, flb_stop, flb_destroy, flb_input_thread_instance_exit, flb_output_thread_pool_destroy, and flb_downstream_worker_runtime_stop (remove markers, rewrite, or delete). |
| `W47-INSTANCE-FLOW-CONTRACT-REVIEW` | Human reviewer must settle the 5 remaining held clauses on flb_create, flb_input, flb_service_set, and flb_config_set_property (flb_input data marker still rewrite_before_acceptance). |
| `W47-PREMISES-CORO-PLUGIN-CONTRACTS` | Decide whether to add review-held provider declarations for flb_coro_get and flb_input_set_property in fluent_bit/, accepting the Unknown -> Pending verdict movement on corpus/system/slice. |
| `CG03-RECURSIVE-COMPONENT-ADMISSIONS` | Decide whether a recursive-component provisional summary is admission evidence outside the statement fixed point or whether older consumers should adopt rule 10u's refusal. |
| `W48-QR-CLOSURE-EPOCH` | Choose the language syntax for an epoch plan entry accounting for a lifted closure (position-keyed vs inline plan clause beside the closure). |
| `W48-QR-CLOSURE-MUTEX` | Decide whether a closure on source.mutex.guard.v1 is a lexical child scope with a capture list (moving share ... under M into it) or a spawned worker. |

## `BOUNDARY` entries (10)

| ID | Measured / permanent boundary |
|---|---|
| `W43-DESC-OBSERVER-ORDERING-BOUNDARY` | docs/reports/archive/waves-40-47/w43-descriptor-native-check/README.md; fundamental boundary of native call interposition (multithreaded ordering race and reused-fd generation identity, parallel to CT50-PROOF-ADDRESS-REUSE-UNPROVED). |
| `W44-CALLEE-BODY-DOES-NOT-VALIDATE` | docs/reports/archive/waves-40-47/w44-corpus-callee-summaries/README.md & w48-bottom-up-callee-bodies/README.md; measured consequence of constraint 4's fail-closed summary premise ('Discharge condition: none by a summary route'; moves only as other cards model callee bodies). |
| `FB-AUDIT-03-ZERO-PROGRESS` | docs/reports/archive/waves-40-47/w45-fb-backlog-fault-injection/README.md; investigation question discharged observed-local under gdb fault injection; unforced production claim explicitly out of scope and FB-ENGINE-PROGRESS tracked separately. |
| `FB-AUDIT-03-PARTIAL-FANOUT` | docs/reports/archive/waves-40-47/w45-fb-backlog-fault-injection/README.md; investigation question discharged observed-local (ASan UAF under forced flb_calloc failure); semantic card FB-BACKLOG-CUSTODY tracked separately. |
| `FB-RETRY-TIMER-ALLOC-FAULT` | docs/reports/archive/waves-40-47/w45-fb-retry-fault-injection/README.md; C1 investigation discharged observed-local under gdb fault injection (timer reclaimed at teardown); semantic card FB-RETRY-LIFETIME tracked separately. |
| `FB-SINGLEPLEX-QUEUE-ALLOC-FAULT` | docs/reports/archive/waves-40-47/w45-fb-retry-fault-injection/README.md; C2 investigation discharged observed-local under simulated FLB_OUTPUT_SYNCHRONOUS flag; semantic card FB-RETRY-LIFETIME tracked separately. |
| `FB-SINGLEPLEX-RETRY-FLUSH-FAULT` | docs/reports/archive/waves-40-47/w45-fb-retry-fault-injection/README.md; C3 investigation discharged observed-local under simulated flag at 864c3d97 (code changed at 046accf6 per WAVE-45-RECORD-ERRATA); semantic card FB-RETRY-LIFETIME tracked separately. |
| `W45-FB-BACKLOG-TRANSIENT-STICKY-ERROR` | docs/reports/archive/waves-40-47/w45-fb-engine-progress/README.md; E2 investigation discharged observed-local under gdb fault injection; unforced trigger outside scope and semantic bound tracked separately. |
| `W45-FB-RETRY-UNSPENT-RESCHEDULE` | docs/reports/archive/waves-40-47/w45-fb-engine-progress/README.md; E3 observation discharged observed-local (source comment at flb_engine_dispatch.c:116-123 states reschedule is intended). |
| `W47-TAIL-REQUEST-CONTROL-API` | docs/reports/archive/waves-40-47/w47-tail-pause-bindings/README.md; no cross-thread request/ack control API exists in Fluent Bit at 90978ac6 to bind (upstream Fluent Bit design dependency outside Quirin). |

## Matrix findings (for integrator)

- **No duplicate IDs** in `acceptance_matrix.json` (all 1,169 IDs unique) and **0 broken `source` paths** in indices 293–585.
- **Landed candidate-card parent entries left open:** six `CG*` entries (`CG10-COMMON-TYPED-PLACE`, `CG11-POINTER-VALUED-STORES`, `CG12-VOID-VIEW-READBACK`, `CG14-AGGREGATE-VALUES-AND-INITIALIZERS`, `CG16-INDEX-AND-OFFSET-EXTENTS`, `CG27-LOOPS-RECURSION-BUDGETS`) kept their `"Candidate implementation card: ... Not dispatched"` framing even after landing and registering dedicated residual entries (several of those residual entries live in FT-3's range, indices 603–638: `CG12-READBACK-NO-STORE-BASE`, `CG12-VIEW-RESIDUAL-FORMS`, `CG14-*`, `CG16-BOUNDS-*`, `CG27-LOOP-RECURSION-RESIDUALS`). FT-2 retires the six parent entries as `SUPERSEDED` while leaving every residual entry intact.
- **Cross-range references:** `W47-EXTERNAL-RESIDUAL-RANKING-R2` (472) overlaps with `W48-CALLEE-DECISION-TABLE` (602, FT-3), and `W44-CALLEE-NO-CORPUS-BODY` (316) / `W45-CALLEE-CASCADE-RESIDUAL` (357) reference `W48-CALLEE-DECISION-TABLE` (602). Kept distinct here because 472/316/357 still track non-decision-table callees.
- **Broken internal paths in `why`:** `storage_backlog.qcore` and `intrusive_list.qcore` were renamed to `.qv` (amended in FT-2); `w44-leak-pin-audit/handoff-classification.json` and `w44-test-suite-wall-time/evidence/per-binary.json` are absent from the archived reports (pruned or renamed); several `scripts/*.py` references inside `why` are report-local relative paths rather than repo-root paths.
- **Stale `90978ac6` export counts:** `providers/quirin-provider-fluent-bit/contracts.lock` now carries 0 `90978ac6` identities (amended on `W47-FB-PIN-EXPORT-IDENTITIES`); FT-3/FT-4 may encounter similar `90978ac6` references.

## Changes, theorems, bindings, conflicts and checks

- **Changed files:**
  - `docs/reports/ft-2-followup-triage/triage.json` (new: 293 triaged entries)
  - `docs/reports/ft-2-followup-triage/integration-amendments.json` (new: `quirin-amendments/2`, 10 retires, 5 amends)
  - `docs/reports/ft-2-followup-triage/README.md` (new: this report)
  - `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`)
- **Code / test / proof / provider / STATUS changes:** none (records-only card).
- **Theorems added:** none (records-only card).
- **Rust binding / controls:** none (records-only card).
- **Files likely to conflict:** `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated; resolve by rerunning `python3 scripts/build_docs_index.py`). At integration, applying `integration-amendments.json` touches `docs/reviews/r0_3/acceptance_matrix.json` and `docs/development/increments/wave-48-part14.md` (disjoint index range 293–585 from FT-1, FT-3, FT-4).

### Validation checks

| Command | Exit | Result |
|---|---:|---|
| `python3 scripts/apply_amendments.py docs/reports/ft-2-followup-triage/integration-amendments.json --check` | 0 | `FT-2: valid` (10 retires, 5 amends) |
| `python3 scripts/check_report_hygiene.py` | 0 | Clean |
| `python3 scripts/build_docs_index.py --check` | 0 | Index up to date |
