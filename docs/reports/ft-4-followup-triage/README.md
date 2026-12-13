# FT-4: Follow-up Triage (Indices 879–1168)

## Increment paragraph

**FT-4** (records-only follow-up triage, base `d861b75a6`; [report](README.md)): triaged all 290 `named_followups` entries at indices 879–1168 (`CXX-LIFETIME-UNMODELED` through `LIBC-PTHREAD-TRYLOCK-CUSTODY`) against current code, tests, rules, providers, and reports. Counts: 241 ACTIONABLE (119 S, 103 M, 19 L), 29 USER-GATED, 8 STALE-WORDING (amended), 6 DISCHARGED (retired), 3 SUPERSEDED (retired), 3 BOUNDARY. No code, test, proof, provider, or STATUS change.

## Self-check

- Base revision: `d861b75a6` (`docs/reviews/r0_3/acceptance_matrix.json`, 1,169 total `named_followups`).
- Owned range: indices **879–1168** inclusive (**290** entries).
- First id: `CXX-LIFETIME-UNMODELED` (index 879); last id: `LIBC-PTHREAD-TRYLOCK-CUSTODY` (index 1168).
- `triage.json` entry count: **290**; unique ids: **290**; exact 1:1 order match with `acceptance_matrix.json[879:1169]`: **PASS**.
- `integration-amendments.json` ledger operations: **9** `retire` (6 `DISCHARGED`, 3 `SUPERSEDED`), **8** `amend` (`STALE-WORDING`).

## Counts per class

| Class | Count | Matrix action |
|---|---:|---|
| `ACTIONABLE` | 241 | Leave as is (119 S, 103 M, 19 L) |
| `USER-GATED` | 29 | Leave as is (needs user decision) |
| `STALE-WORDING` | 8 | `amend` in `integration-amendments.json` |
| `DISCHARGED` | 6 | `retire` in `integration-amendments.json` |
| `SUPERSEDED` | 3 | `retire` in `integration-amendments.json` |
| `BOUNDARY` | 3 | Leave as is |
| **Total** | **290** | **17 ledger ops (9 retire, 8 amend)** |

`ACTIONABLE` by area: `gateway` 125, `providers/contracts` 55, `tooling` 54, `proof` 4, `CI` 2, `runtime` 1.

## Retired entries (`DISCHARGED` and `SUPERSEDED`)

| ID | Class | Evidence |
|---|---|---|
| `LIBCURL-VERSION-TEST-SYSTEM-HEADER` | `DISCHARGED` | Discharged by commit 76928689d ('Make the libcurl version test's unreadable steps independent of host headers', integrate/r123): crates/qcore-audit/tests/libcurl_user_crate_versions.rs:332-360 now writes an unversioned include/curl/curlver.h shadowing any host header via -isystem include and guards the absent-header step with host_resolves('curl/curlver.h'). |
| `LIBCURL-USER-CRATE-VERSIONS-UNREADABLE-HEADER` | `DISCHARGED` | Discharged by commit 76928689d (integrate/r123): crates/qcore-audit/tests/libcurl_user_crate_versions.rs:332-360 fixed the host-header interference hermetically (duplicate of LIBCURL-VERSION-TEST-SYSTEM-HEADER). |
| `SP2-SHIPPED-PROVIDER-PROSE-BAN` | `DISCHARGED` | Discharged by SP5-GLOBAL-PROSE-PREMISE-BAN (docs/reports/sp5-global-prose-premise-ban/README.md and integration-amendments.json, missed at matrix application): crates/qcore-contract/src/contract_loader.rs:4701 refuses string premises unconditionally with QF001 across every crate, verified by compiler/tests/contract_inherit_qcore_provider.rs:857. |
| `SP5-GLOBAL-PROSE-PREMISE-BAN` | `DISCHARGED` | Discharged by SP5-GLOBAL-PROSE-PREMISE-BAN (docs/reports/sp5-global-prose-premise-ban/README.md and integration-amendments.json, missed at matrix application): qcore_frontend::premise_formula::premise_clause and crates/qcore-contract/src/contract_loader.rs:4701 refuse string premises everywhere with QF001, with audited Lean QCore.PremiseFormula. |
| `OTEL-PROTO-PHASE-B` | `DISCHARGED` | Discharged by OTEL-PROTO-PHASE-B1 (B1), OTEL-PROTO-NULL-CONDITIONAL-READING (B2+B3), and its completed landing measurement in docs/reports/otel-proto-null-conditional-reading/integration/README.md (integrate/r43, base 431700364 -> tip 2f9bbaa66, native-comparison.json.gz, 13 predicted null rows + request_data_point_count Unknown -> Safe). |
| `OTEL-PROTO-STALE-PPROFEXTENDED` | `DISCHARGED` | Discharged by OTEL-PROTO-PHASE-B1: providers/quirin-provider-fluent-otel-proto/protocol-identity.json:92-93 explicitly excludes pprofextended.pb-c.{c,h}, scripts/generate.py:52 skips STALE, and src/lib.rs:226-240 asserts the exclusion. |
| `CROSS-UNIT-MEMBER-CLOSURE-SCOPE` | `SUPERSEDED` | Superseded by CROSS-UNIT-MEMBER-NAMED-SCOPE-PER-UNIT (docs/reports/archive/language-and-tooling/link-standing-import-limiters/README.md), which narrowed derived-run imports to token-referenced names and tracks the exact remaining per-caller member-closure scoping with Lean parity in QCore.CrossUnitReplayBudget. |
| `CROSS-UNIT-REPLAY-RELABELS-CALLER-DEPENDENCIES` | `SUPERSEDED` | Superseded by CROSS-UNIT-REPLAY-DEPENDENCY-ATTRIBUTION (docs/reports/cg22-callback-candidate-link-premise/README.md), which covers the exact same rule-4c/13f home-replay attribution defect (both declaration withdrawal relabeling and summary attribution) with a strictly stronger discharge test. |
| `GATE-SCOPE-READ-CENSUS-COVERAGE-EDGE` | `SUPERSEDED` | Superseded by GATE-SCOPE-READ-CENSUS-FLOOR (docs/reports/fb-backlog-accounting/README.md), which tracks the exact same scripts/tests/test_gate_scope_census.py::test_the_census_covers_the_suite 0.9 coverage floor with updated unit counts (703/781 vs 671/745) and is the active ID referenced across 9 test/report files. |

## Amended entries (`STALE-WORDING`)

| ID | Current tree evidence |
|---|---|
| `LIBRARY-PROVIDERS-LINKED-MONKEY-SCOPE` | contract/profiles/fluent-bit/library-providers.json still scopes only monkey-libevent (no monkey entry), but its wording says 'until an OpenSSL provider exists' whereas providers/quirin-provider-openssl/ now exists. |
| `REFERENCE-DROP-NULL-ACCEPTING-CANDIDATES` | X509_STORE_free is now declared in providers/quirin-provider-openssl/contracts/openssl/x509_store.qv:88 (non-nullable resource_reference_dropped(xs)); wording still says OPENSSL-PROVIDER-PLUGIN did not declare it, while checking NULL-accepting docs and stack frees remain open. |
| `MEMBER-PREPASS-UNREADABLE-TOKEN-UNIT` | crates/qcore-c-gateway/src/callback_member_closure.rs:1963 now parses via crate::deep_unit_ast::from_reader::<FactsRoot> (ADMITTED_DEPTH = 256, twice serde_json's default 128), but the bound remains finite and wasm_loader.c has not been re-measured. |
| `K3-STATIC-RESULT-POINTER-STORES` | EVP_sha256 and EVP_sha512 are now declared in providers/quirin-provider-openssl/contracts/openssl/evp_digest.qv:32,42 with resource_return_none(); EVP_sha1 remains undeclared, and a static-storage result clause plus rule 10v reading remain open. |
| `ONIGMO-FLUENT-BIT-WRAPPER-ROWS` | Four flb_regex_* wrappers (flb_regex_create, flb_regex_destroy, flb_regex_match in ra_decoder_regex.qv:150-164 and flb_regex_do in mp_array_json_regex.qv:95) are now declared; flb_regex_init, flb_regex_exit, and the src/flb_regex.c / src/flb_router.c Onigmo callers remain open. |
| `FB-CHUNK-LIFECYCLE-OUT-OF-FILE-CALLEES` | 19 of the 24 named callees (cio_chunk_get_real_size, cio_chunk_lock, cio_error_get, flb_time_get, flb_hash_table_{get,del}_ptr, flb_routes_mask_clear_bit, flb_metrics_sum, flb_mp_count{_log_records}, flb_mp_validate_{log,metric}_chunk, flb_chunk_trace_destroy, flb_ring_buffer_{read,write,mark_flushed}, flb_input_rate_update, flb_utils_{size_to_bytes,bytes_to_human_readable_size}) are now declared in providers/; 5 named core callees (flb_chunk_trace_{do_input,pre_output}, flb_filter_do, flb_input_log_append_processed, flb_input_set_context) plus remaining ChunkIO callees stay open. |
| `FB-FILTER-PROCESSOR-CUSTOM-LIFECYCLE` | 5 of the 16 named functions (flb_filter_new, flb_filter_set_property, flb_filter_instance_destroy, flb_custom_new, flb_custom_instance_destroy) are now declared in providers/quirin-provider-fluent-bit/contracts/fluent_bit/{instance_registry,ingest_filter_task_sqldb,plugin_instance_throttle}.qv; the remaining 11 and route selection stay open. |
| `FB-CHUNK-APPEND-TASK-DISPATCH-CONTRACTS` | flb_router_match is now declared in providers/quirin-provider-fluent-bit/contracts/fluent_bit/engine_sched_router.qv:101; the other 15 named callees and flb_task_route_* remain undeclared. |

## Recorded boundaries (`BOUNDARY`)

| ID | Boundary evidence |
|---|---|
| `LICENCE-HEADER-PINNED-INPUT-EXCLUSIONS` | docs/reports/archive/language-and-tooling/licence-header-test-repair/README.md; 21 tracked Lean/Rust/contract files remain excluded from Apache-2.0 header insertion because frozen evidence digests pin their exact bytes. |
| `OTEL-PROTO-SPAN-TYPE-ABSENT` | docs/reports/otel-proto-phase-b1/integration-amendments.json:19 and providers/quirin-provider-fluent-otel-proto/protocol-identity.json; upstream vendored v1.10.0 generated code omits Span.type (field 17), permanently recorded as not decodable on the adopted vendored basis. |
| `OTEL-PROTO-PROCESSCONTEXT-ABSENT` | docs/reports/otel-proto-phase-b1/integration-amendments.json:19 and providers/quirin-provider-fluent-otel-proto/protocol-identity.json; upstream vendored v1.10.0 generated code omits ProcessContext, permanently recorded as not decodable on the adopted vendored basis. |

## Suggested batches of five

Cohesive 5-card batches drawn from the highest-ranked `S`/`M` `ACTIONABLE` entries (soundness gaps first, then unblockers and false-Unsafe fixes, then high-yield verdict movers):

### Batch A — Immediate soundness & verdict-contract fixes (all S)

1. **`FLB-INPUT-DOWNSTREAM-SET-RETENTION`** (`S`, `providers/contracts`): Withdraw the unsound plain-borrow declaration of flb_input_downstream_set from http_common_downstream.qv (fail-closed) or restate its conditional retention, and resync locks.
2. **`CALLBACK-CANDIDATE-OBLIGATION-PREMISE`** (`S`, `gateway`): Extend LiteralPremises::withdraws_candidate to loop_owner, thread_sync, and lifecycle sets with fixtures in callback_literal_premise.rs and Lean QCore.CallbackCandidatePremise.
3. **`CONSTRUCTOR-PARAMETER-REGISTRATION-RUN-STORE`** (`S`, `gateway`): Emit a DeclaredStore for each MemberValue::Callback registration in callback_member_fold::declared_stores with fixture and Lean beside QCore.AppRkCallbacks.
4. **`LERI-PUBLISHED-ARM-LINK-MEMBER`** (`S`, `gateway`): Record the published member on rule 10d's published site and refuse an element destroyer naming a different member, with Lean parity.
5. **`LERI-PLAIN-UNLINK-MEMBER`** (`S`, `gateway`): Compare the unlinked member F in rule 10f(2) against Foreign::members (as rule 46 does for destroyers), with Lean parity.

### Batch B — Remaining soundness & certificate-identity fixes (S/M)

1. **`G1-WM-CERTIFICATE-MODEL-IDENTITY`** (`S`, `runtime`): Add memory model standard, fragment, and checker version fields to C11ExecutionCertificate and propagate them into published verdicts with tests.
2. **`G1-WM-MIXED-SIZE-ROUTE-CONTROL`** (`S`, `gateway`): Add executed C-source refusal controls for mixed-size union, char-pointer, and bit-field accesses to atomic objects (and fix any wrongly admitted case).
3. **`MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION`** (`S`, `gateway`): Walk Clang `previousDecl` in MemberFacts::internal to recognize definitions with internal linkage from a prior `static` declaration, with fixture and measurement.
4. **`RETURN-AST-ROUTE-REVERSED-SUBSCRIPT-DEREF`** (`S`, `gateway`): Locate the typed route admitting `n[q[0]]`, verify it tracks pointer operand and `q[0]` custody or refuse it, and pin end-to-end.
5. **`RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT`** (`M`, `gateway`): Attach family S's base obligation to borrowed_actual.rs dereferenced never-bound roots so possibly-null roots refuse with unknown_alias, with end-to-end pins and Lean parity.

### Batch C — CI, tooling & measurement unblockers (all S)

1. **`GATE-SCOPE-READ-CENSUS-FLOOR`** (`S`, `CI`): Re-record docs/reports/gate-scope-precise-selection/read-census.json via scripts/gate_read_census.py (or replace the 0.9 ratio with an explicit unobserved-units check).
2. **`AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS`** (`S`, `tooling`): Run the timing-device base-vs-tip comparison at 8 and 16 jobs, verify byte-identity against base-j16-digests.txt, record tip unit-phase time and peak RSS, and retire.
3. **`LIBEVENT-CORE-PROFILE-CONTRACT-SPELLING`** (`S`, `providers/contracts`): Fix contract/profiles/libevent-core/contracts.json to `libevent_memory.qv`, update any pin/test reading it, and rerun the route.
4. **`USER-LOAD-PATH-CHECKER-ORDER`** (`S`, `tooling`): Sort checker bindings by crate in `quirin-plugin load-path` (or compare as sets in contracts.py check) with an unsorted-argument test.
5. **`AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS`** (`S`, `tooling`): Emit periodic heartbeat updates to gate_slot's `--progress-file` during long single-threaded pre-passes (or retire with SYNC-PREPASS-WALL-TIME).

### Batch D — High-leverage chain unblockers & false-Unsafe triage (S/M)

1. **`K6-RETURN-IDENTITY-CAST`** (`S`, `gateway`): Strip rule-12h QUALIFIER/identity pointer casts in typed_access_positions::value with released-root/fnptr/int-cast refusal fixtures and Lean parity.
2. **`CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL`** (`S`, `gateway`): Add defining-typedef base resolution (as in rule 61) to W44's member-actual reader with Lean parity and re-measure the 3 compressor rows.
3. **`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`** (`S`, `gateway`): Read `&NAME` for unshadowed file-scope static-storage variables as Retained::Static in rule 12t with fixtures and QCore.RetainedBy parity.
4. **`OTEL-PROTO-PHASE-B1-CALLER-PREDICTION`** (`S`, `tooling`): Run a native or witness check on the two provisional Unsafe allocation-failure leaks in ctraces set_spans and set_scope_spans.
5. **`P0-UNIT-TEST-ASSERTION-PATH-LEAKS`** (`S`, `gateway`): Validate the failing assertion callees' feasibility (ut_ack_get_type, verifyValidityAndBalance0) or scope assertion-failure test exits cleanly with a fixture.

### Batch E — Quick high-yield gateway & provider verdict movers (all S)

1. **`RK-OP-ERR-DESTROY-CONTRACT`** (`S`, `providers/contracts`): Declare and pin rd_kafka_op_err_destroy (resource_released(rko, nullable), scalar result) in qcore-provider-librdkafka with provider gate.
2. **`K3-SELF-OR-LITERAL-ERRMSG-STORE`** (`S`, `gateway`): Admit `(place = place ? place : literal), constant` in rule 10v and return expressions with Lean parity.
3. **`AG3-ERRNO-RETURN`** (`S`, `gateway`): Extend the `__errno_location` scalar accessor route to scalar-result returns with reading-site evidence, fixtures, and Lean parity.
4. **`TOKENIZER-NEGATIVE-OPERAND-DECREMENT`** (`S`, `gateway`): Preserve token adjacency for `++`/`--` (or read Clang UnaryOperator) in legacy_classify.rs with `x - -1` and `x--` fixtures.
5. **`SCALAR-FORMS-FOR-CLAUSE-COMMA`** (`S`, `gateway`): Lower a comma of rule-41 scalar steps in a `for` increment clause as a sequenced CFG node list, with fixture.

### Batch F — Gateway typedef/cast/condition S-tier movers (all S)

1. **`K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS`** (`S`, `gateway`): Add rule 61's complete non-union struct typedef resolution to W44's lexical recogniser, keeping per-base flow obligations and Lean parity.
2. **`K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC`** (`S`, `gateway`): Locate the reader distinguishing typedef'd pointer formals from spelled `char *`, desugar via C11 6.7.8p3 as in rule 62, and pin with a fixture pair.
3. **`K6-SWITCH-CONDITIONAL-TYPEDEF-BASE`** (`S`, `gateway`): Lower a switch controlling `?:` through a fresh scalar temporary (as rule 10z does) with fixtures and Lean parity.
4. **`K5-BUILTIN-EXPECT-ROOT-CLOSURE`** (`S`, `gateway`): Unwrap `__builtin_expect(E, K)` to `E` in rule 5b's custody closure (matching rule 5h) with Lean parity.
5. **`OWNED-NULLABLE-NULL-CONSTANT-ACTUAL`** (`S`, `gateway`): Admit C04.5.1 null pointer constant spellings at resource_owned(p, nullable) positions as no object, with fixture and Lean parity.

### Batch G — False provisional Unsafe & soundness M-tier gateway fixes (all M)

1. **`BARE-CONNECTIVE-NULL-LEAF-REFINEMENT`** (`M`, `gateway`): Census bare call-free connectives/ternaries with null leaves and lower them through rule 5h's edges (or refuse) with fixtures and Lean parity.
2. **`LOOP-NULL-STORE-AFTER-RELEASE`** (`M`, `gateway`): Census release-then-null-store loops and propagate the null fact across the loop back-edge (or refuse) with fixtures and Lean parity.
3. **`PASS-CORRELATED-LOOP-ALLOCATION`** (`M`, `gateway`): Add counted-loop pass correlation (or name uncorrelated re-acquisition as Unknown instead of provisional leak) and re-pin chained_assignment.rs.
4. **`TYPE-GROUP-NESTED-DECLARATOR`** (`M`, `gateway`): Parse balanced C11 6.7.7 direct abstract declarators, `_Atomic(T)`, and attributes in `cast_semantics::type_group_open`, preserving the only-refuses-more Lean invariant.
5. **`OUT-SLOT-CALL-GLOBAL-REACH`** (`M`, `gateway`): Census Safe rows with out slots live across global-writing calls and either poison the slot or state P-BORROW-FRAME for out slots in rule 11r(8) and row assumptions.

### Batch H — OpenSSL provider quick wins (all S)

1. **`OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS`** (`S`, `providers/contracts`): State x509_lookup_method_st.lookup_meth_get_by_subject on the four handshake/I/O calls, widen openssl_builtin_lookup_methods, and drop that kind from openssl_unstated_callback_slots.
2. **`OPENSSL-CT-VALIDATION-LIBRARY-WRITER`** (`S`, `providers/contracts`): Add a library-written slot candidate reading (or premise), declare the CT setters/invocations, add Lean beside QCore.OpensslHandshakeSlots, and narrow openssl_unstated_callback_slots.
3. **`OPENSSL-CLIENT-CERT-ENGINE-SETTER`** (`S`, `providers/contracts`): Declare ENGINE_set_init_function and source-derived SSL_CTX_set_client_cert_engine (with retention, init/finish invocations, and built-in engine init premise).
4. **`OPENSSL-DESCRIPTOR-RETENTION`** (`S`, `providers/contracts`): Extend resource_retained_by to descriptor-kind integer parameters (with Lean parity) and declare SSL_set_fd.
5. **`OPENSSL-NONNULL-ARGUMENT-PREMISE`** (`S`, `providers/contracts`): Add a non-null pointer argument premise (array or address) to C04.5 and declare X509_NAME_oneline's non-null arm.

## Ranked `ACTIONABLE` entries (all 241)

Ordered by: `S`/`M` before `L`, then value tier (1 = Soundness / verdict-contract, 2 = Unblocker / false-Unsafe / infra, 3 = Verdict mover, 4 = Precision / hygiene / metadata), then effort (`S < M < L`), then dependency count.

| Rank | ID | Tier | Effort | Area | Depends on | Next step |
|---:|---|---:|---|---|---|
| 1 | `CALLBACK-CANDIDATE-OBLIGATION-PREMISE` | T1 | S | gateway | — | Extend LiteralPremises::withdraws_candidate to loop_owner, thread_sync, and lifecycle sets with fixtures in callback_literal_premise.rs and Lean QCore.CallbackCandidatePremise. |
| 2 | `CONSTRUCTOR-PARAMETER-REGISTRATION-RUN-STORE` | T1 | S | gateway | — | Emit a DeclaredStore for each MemberValue::Callback registration in callback_member_fold::declared_stores with fixture and Lean beside QCore.AppRkCallbacks. |
| 3 | `FB-LEDGER-SIGNEDNESS-SITES` | T1 | S | gateway | — | Add checked readings of the store-type premise (sb.c:317) and positive required_space caller precondition (flb_input_chunk.c:1127) against the pinned bodies. |
| 4 | `FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT` | T1 | S | providers/contracts | — | Confirm declared-ABI withdrawal at 1a9b0d532 and re-declare/re-pin flb_output_thread_pool_flush for the current signature with provider lock sync. |
| 5 | `FLB-INPUT-DOWNSTREAM-SET-RETENTION` | T1 | S | providers/contracts | — | Withdraw the unsound plain-borrow declaration of flb_input_downstream_set from http_common_downstream.qv (fail-closed) or restate its conditional retention, and resync locks. |
| 6 | `G1-WM-CERTIFICATE-MODEL-IDENTITY` | T1 | S | runtime | — | Add memory model standard, fragment, and checker version fields to C11ExecutionCertificate and propagate them into published verdicts with tests. |
| 7 | `G1-WM-MIXED-SIZE-ROUTE-CONTROL` | T1 | S | gateway | — | Add executed C-source refusal controls for mixed-size union, char-pointer, and bit-field accesses to atomic objects (and fix any wrongly admitted case). |
| 8 | `LERI-PLAIN-UNLINK-MEMBER` | T1 | S | gateway | — | Compare the unlinked member F in rule 10f(2) against Foreign::members (as rule 46 does for destroyers), with Lean parity. |
| 9 | `LERI-PUBLISHED-ARM-LINK-MEMBER` | T1 | S | gateway | — | Record the published member on rule 10d's published site and refuse an element destroyer naming a different member, with Lean parity. |
| 10 | `MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION` | T1 | S | gateway | — | Walk Clang `previousDecl` in MemberFacts::internal to recognize definitions with internal linkage from a prior `static` declaration, with fixture and measurement. |
| 11 | `RETURN-AST-ROUTE-REVERSED-SUBSCRIPT-DEREF` | T1 | S | gateway | — | Locate the typed route admitting `n[q[0]]`, verify it tracks pointer operand and `q[0]` custody or refuse it, and pin end-to-end. |
| 12 | `BUILTIN-EXPECT-OPERAND-CONVERSION` | T1 | M | gateway | — | Read __builtin_expect's implicit conversion from Clang AST, accept integral <= long or boolean, refuse float/__int128 with fixtures and Lean parity. |
| 13 | `LERI-CALLER-PUBLISHED-PREMISE` | T1 | M | gateway | — | Track link-state membership exclusion on held objects so ElementsReleased checks P-LERI-CALLER-PUBLISHED rather than assuming it, with Lean parity. |
| 14 | `LINK-STANDING-INDIRECT-RECORD-IDENTITY` | T1 | M | gateway | — | Extend rule 40's call-type check to transitive record layouts and enum constants (or DWARF subprogram cross-check) with Lean parity. |
| 15 | `LINK-STANDING-MEMBER-CALL-TYPE` | T1 | M | gateway | — | Compare the invoked member's canonical pointee type with the home definition's type for member-fact candidates, with Lean parity in QCore.CrossUnitSummary. |
| 16 | `ONIGMO-RELEASER-KIND` | T1 | M | providers/contracts | — | Add dedicated pointer-carried resource kinds for Onigmo regex and region objects (C04.6) with Lean parity in QCore.KindedCustody. |
| 17 | `OUT-SLOT-CALL-GLOBAL-REACH` | T1 | M | gateway | — | Census Safe rows with out slots live across global-writing calls and either poison the slot or state P-BORROW-FRAME for out slots in rule 11r(8) and row assumptions. |
| 18 | `P0-NULL-SUMMARY-DECLARED-ASSUMPTION` | T1 | M | gateway | — | Propagate a callee summary's declared-result assumptions into the summary record and every caller row using it, with fixture and Lean parity. |
| 19 | `RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT` | T1 | M | gateway | — | Attach family S's base obligation to borrowed_actual.rs dereferenced never-bound roots so possibly-null roots refuse with unknown_alias, with end-to-end pins and Lean parity. |
| 20 | `TYPE-GROUP-NESTED-DECLARATOR` | T1 | M | gateway | — | Parse balanced C11 6.7.7 direct abstract declarators, `_Atomic(T)`, and attributes in `cast_semantics::type_group_open`, preserving the only-refuses-more Lean invariant. |
| 21 | `AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS` | T2 | S | tooling | — | Run the timing-device base-vs-tip comparison at 8 and 16 jobs, verify byte-identity against base-j16-digests.txt, record tip unit-phase time and peak RSS, and retire. |
| 22 | `AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS` | T2 | S | tooling | — | Emit periodic heartbeat updates to gate_slot's `--progress-file` during long single-threaded pre-passes (or retire with SYNC-PREPASS-WALL-TIME). |
| 23 | `CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL` | T2 | S | gateway | — | Add defining-typedef base resolution (as in rule 61) to W44's member-actual reader with Lean parity and re-measure the 3 compressor rows. |
| 24 | `CONNECT-SDK-LOAD-PATH-DEPENDENCIES` | T2 | S | tooling | — | Unify contract_dependencies generation between `quirin-plugin load-path` and `quirin-audit plugin views --write` (or document and check the two-step workflow). |
| 25 | `CTX-C7-TLS-TEARDOWN-PREMISE` | T2 | S | gateway | — | State rule-level premise P-TLS-TEARDOWN (analogous to P-CRR-STATIC), attach it to dependent rows, and prove Lean parity. |
| 26 | `GATE-SCOPE-READ-CENSUS-FLOOR` | T2 | S | CI | — | Re-record docs/reports/gate-scope-precise-selection/read-census.json via scripts/gate_read_census.py (or replace the 0.9 ratio with an explicit unobserved-units check). |
| 27 | `K6-RETURN-IDENTITY-CAST` | T2 | S | gateway | — | Strip rule-12h QUALIFIER/identity pointer casts in typed_access_positions::value with released-root/fnptr/int-cast refusal fixtures and Lean parity. |
| 28 | `LIBEVENT-CORE-PROFILE-CONTRACT-SPELLING` | T2 | S | providers/contracts | — | Fix contract/profiles/libevent-core/contracts.json to `libevent_memory.qv`, update any pin/test reading it, and rerun the route. |
| 29 | `OTEL-PROTO-PHASE-B1-CALLER-PREDICTION` | T2 | S | tooling | — | Run a native or witness check on the two provisional Unsafe allocation-failure leaks in ctraces set_spans and set_scope_spans. |
| 30 | `P0-UNIT-TEST-ASSERTION-PATH-LEAKS` | T2 | S | gateway | — | Validate the failing assertion callees' feasibility (ut_ack_get_type, verifyValidityAndBalance0) or scope assertion-failure test exits cleanly with a fixture. |
| 31 | `PLUGIN-CHECKER-TRANSPORT-SHARED` | T2 | S | tooling | — | Verify wire parity and replace the duplicate transport in crates/quirin-audit-plugin-libcurl/src/provider.rs with providers/quirin-plugin-runtime. |
| 32 | `RETENTION-FILE-SCOPE-OBJECT-ADDRESS` | T2 | S | gateway | — | Read `&NAME` for unshadowed file-scope static-storage variables as Retained::Static in rule 12t with fixtures and QCore.RetainedBy parity. |
| 33 | `USER-LOAD-PATH-CHECKER-ORDER` | T2 | S | tooling | — | Sort checker bindings by crate in `quirin-plugin load-path` (or compare as sets in contracts.py check) with an unsorted-argument test. |
| 34 | `W48-PLUGIN-SDK-SHARED-HELPERS` | T2 | S | tooling | — | Extract shared process, PATH lookup, and file digest helpers into the plugin SDK and migrate all four plugins with byte-identical outputs. |
| 35 | `BARE-CONNECTIVE-NULL-LEAF-REFINEMENT` | T2 | M | gateway | — | Census bare call-free connectives/ternaries with null leaves and lower them through rule 5h's edges (or refuse) with fixtures and Lean parity. |
| 36 | `CHECKPOINT-COMPOSITION-OMITS-PRODUCTS` | T2 | M | tooling | — | Compose `.components.json` and `callback_members.lifetime_protocols` from checkpoints (or fail closed) with a fresh-vs-checkpointed byte-identity test over all artifacts. |
| 37 | `CHECKPOINT-RESUME-REPAYS-PREPASSES` | T2 | M | tooling | — | Checkpoint member_prepass and sync_prepass products keyed by DB and contract digests so `--resume` skips them with byte-identical reports. |
| 38 | `LIBRARY-VERSION-PROBE-UNIT-SCOPE` | T2 | M | tooling | — | Scope rule 53 library-version probing to configurations of units calling a ranged function (or including its header), keeping whole-database fallback and tests. |
| 39 | `LOOP-NULL-STORE-AFTER-RELEASE` | T2 | M | gateway | — | Census release-then-null-store loops and propagate the null fact across the loop back-edge (or refuse) with fixtures and Lean parity. |
| 40 | `PASS-CORRELATED-LOOP-ALLOCATION` | T2 | M | gateway | — | Add counted-loop pass correlation (or name uncorrelated re-acquisition as Unknown instead of provisional leak) and re-pin chained_assignment.rs. |
| 41 | `PINNED-PRODUCTION-TEST-GROUP` | T2 | M | CI | — | Split the pinned Fluent Bit 046accf6 gateway unit tests into a dedicated feature-gated test target and CI step without dropping them from the landing gate. |
| 42 | `AG1-POINTER-TYPEDEF-MEMBER` | T3 | S | gateway | — | Extend rule 68's member class to pointers to defining-typedef enums with fixtures and Lean parity. |
| 43 | `AG2-LITERAL-OR-CONSTANT-INTO-FORMAL` | T3 | S | gateway | — | Admit rebinding of an unbound scalar formal to a literal/enumerator (matching rule 41's protected-formal exclusion) with Lean parity and fixtures. |
| 44 | `AG3-CONDITION-LEAF-READS-CONNECTIVES` | T3 | S | gateway | — | Move the scalar reader out of pinned legacy_condition_desugar.rs (or rebind its digest) and apply rule 63(1) per leaf inside rule 5h's leaf_plan. |
| 45 | `AG3-ERRNO-RETURN` | T3 | S | gateway | — | Extend the `__errno_location` scalar accessor route to scalar-result returns with reading-site evidence, fixtures, and Lean parity. |
| 46 | `AG3-FUNCTION-POINTER-MEMBER-TEST` | T3 | S | gateway | — | Add a function-pointer field class for truth/NULL tests in conditions with base dereference obligations, fixtures, and Lean parity. |
| 47 | `CG10-UNCAST-VIEW-CONST-TYPEDEF-BASE` | T3 | S | gateway | — | Diagnose and fix the const-typedef base mismatch in rule 71a's view/uncast reader with Lean parity and update tests/small_bundle.rs. |
| 48 | `K1-RECORD-ARRAY-DECAY-ACTUAL` | T3 | S | gateway | — | Extend rule 14c's array-decay arm to arrays of pointer-free/fnptr-free records with Lean parity and pointer-member near-miss fixtures. |
| 49 | `K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS` | T3 | S | gateway | — | Add rule 61's complete non-union struct typedef resolution to W44's lexical recogniser, keeping per-base flow obligations and Lean parity. |
| 50 | `K3-DERIVED-STORE-LOCAL-COPY` | T3 | S | gateway | — | Extend rule 10v to a local initialized once from the destination place, never rebound, with no intervening write to the place/object, with Lean parity. |
| 51 | `K3-SELF-OR-LITERAL-ERRMSG-STORE` | T3 | S | gateway | — | Admit `(place = place ? place : literal), constant` in rule 10v and return expressions with Lean parity. |
| 52 | `K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC` | T3 | S | gateway | — | Locate the reader distinguishing typedef'd pointer formals from spelled `char *`, desugar via C11 6.7.8p3 as in rule 62, and pin with a fixture pair. |
| 53 | `K5-BUILTIN-EXPECT-ROOT-CLOSURE` | T3 | S | gateway | — | Unwrap `__builtin_expect(E, K)` to `E` in rule 5b's custody closure (matching rule 5h) with Lean parity. |
| 54 | `K6-POINTER-DIFFERENCE-SCALAR` | T3 | S | gateway | — | Read `P - Q` of two pointer loads as a scalar (with each load's per-hop obligation and identity-loss check) with Lean parity, or record refusal. |
| 55 | `K6-SWITCH-CONDITIONAL-TYPEDEF-BASE` | T3 | S | gateway | — | Lower a switch controlling `?:` through a fresh scalar temporary (as rule 10z does) with fixtures and Lean parity. |
| 56 | `K7-CALL-IN-SUBSCRIPT-INDEX` | T3 | S | gateway | — | Lower an identity-summary scalar call in a return subscript index before the subscript read (rule 63 ordering) with Lean parity. |
| 57 | `K7-UNION-MEMBER-ADDRESS-ACTUAL` | T3 | S | gateway | — | Admit interior union-member address actuals at borrowed formals under rule 10w's punning check with Lean parity. |
| 58 | `LIBC-PTHREAD-TRYLOCK-CUSTODY` | T3 | S | providers/contracts | — | Amend C04.10, constraint 27, and rule 10q to admit a custody-only pthread_mutex_trylock declaration (no lock-state claim), declare/pin it in quirin-provider-libc, and verify census parity. |
| 59 | `OPENSSL-ALLOCATOR-KIND` | T3 | S | providers/contracts | — | Add an OpenSSL allocator resource kind (C04.6) and declare CRYPTO_free/OPENSSL_free alongside an allocating result (e.g. X509_NAME_oneline NULL arm). |
| 60 | `OPENSSL-CLIENT-CERT-ENGINE-SETTER` | T3 | S | providers/contracts | — | Declare ENGINE_set_init_function and source-derived SSL_CTX_set_client_cert_engine (with retention, init/finish invocations, and built-in engine init premise). |
| 61 | `OPENSSL-CT-VALIDATION-LIBRARY-WRITER` | T3 | S | providers/contracts | — | Add a library-written slot candidate reading (or premise), declare the CT setters/invocations, add Lean beside QCore.OpensslHandshakeSlots, and narrow openssl_unstated_callback_slots. |
| 62 | `OPENSSL-DESCRIPTOR-RETENTION` | T3 | S | providers/contracts | — | Extend resource_retained_by to descriptor-kind integer parameters (with Lean parity) and declare SSL_set_fd. |
| 63 | `OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS` | T3 | S | providers/contracts | — | State x509_lookup_method_st.lookup_meth_get_by_subject on the four handshake/I/O calls, widen openssl_builtin_lookup_methods, and drop that kind from openssl_unstated_callback_slots. |
| 64 | `OPENSSL-NONNULL-ARGUMENT-PREMISE` | T3 | S | providers/contracts | — | Add a non-null pointer argument premise (array or address) to C04.5 and declare X509_NAME_oneline's non-null arm. |
| 65 | `OPENSSL-QUEUE-OUT-SLOTS` | T3 | S | providers/contracts | — | Add a global-holder borrowed out-slot form to C04.16 and declare ERR_peek_last_error_all. |
| 66 | `OTEL-NULL-SHORT-CIRCUIT-FORMAL` | T3 | S | gateway | — | Add constant-prefix loop-peeling or local integer-constant tracking in the null walk (gated cleanly) to decide clone_array and clone_kvlist. |
| 67 | `OWNED-NULLABLE-NULL-CONSTANT-ACTUAL` | T3 | S | gateway | — | Admit C04.5.1 null pointer constant spellings at resource_owned(p, nullable) positions as no object, with fixture and Lean parity. |
| 68 | `RDKAFKA-PASSWD-CB-CONTRACTS` | T3 | S | providers/contracts | — | Declare an identity contract in force for rd_kafka_transport_ssl_passwd_cb and re-measure the opt-in PEM callback callers. |
| 69 | `RETAINING-OUT-SLOT-NULL-REFINEMENT` | T3 | S | gateway | — | Apply null-test refinement to identities bound by route G through a retaining declaration's out slot, with fixtures. |
| 70 | `RK-OP-ERR-DESTROY-CONTRACT` | T3 | S | providers/contracts | — | Declare and pin rd_kafka_op_err_destroy (resource_released(rko, nullable), scalar result) in qcore-provider-librdkafka with provider gate. |
| 71 | `SCALAR-FORMS-FOR-CLAUSE-COMMA` | T3 | S | gateway | — | Lower a comma of rule-41 scalar steps in a `for` increment clause as a sequenced CFG node list, with fixture. |
| 72 | `SELECTION-TEARDOWN-STORAGE-DRAIN-NOT-EXPORTED` | T3 | S | gateway | — | Diagnose which rule 4c export condition flb_storage_input_destroy fails with a minimal fixture, and either export its summary or record why not. |
| 73 | `STD-MODULES-C11-THRD-JOIN` | T3 | S | providers/contracts | — | Extend the rule 10q census binding to C11 `thrd_join`, state its int result write, and declare it under resource_thread_sync(thread, join). |
| 74 | `TOKENIZER-NEGATIVE-OPERAND-DECREMENT` | T3 | S | gateway | — | Preserve token adjacency for `++`/`--` (or read Clang UnaryOperator) in legacy_classify.rs with `x - -1` and `x--` fixtures. |
| 75 | `UNCONTRACTED-ARM-JOIN-NULLABLE-LEAF` | T3 | S | providers/contracts | — | Declare rd_kafka_topic_partition_list_intersection_by_id and rd_kafka_buf_read_topic_partitions as owned results in qcore-provider-librdkafka and re-measure. |
| 76 | `W45-FB-LIST-HEAD-MEMBER-CHAIN` | T3 | S | gateway | — | Extend rule 48 to `&R->F1->...->M` heads when no frame write reaches an intermediate pointer field, with Lean parity. |
| 77 | `AG3-RD-LIST-ELEM-CALLEE` | T3 | S | providers/contracts | `K6-RETURN-IDENTITY-CAST` | Declare/summarize rd_list_elem (Borrowed from list, or after K6-RETURN-IDENTITY-CAST) and rd_kafka_conf_is_modified to unblock RD_LIST_FOREACH conditions. |
| 78 | `CG10-OWNED-OUT-PARAMETER-MEMBER-SLOT` | T3 | S | gateway | `CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL` | After CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL lands, re-measure rd_kafka_msgset_writer_compress_{gzip,lz4,snappy} under rule 72. |
| 79 | `LINKER-SYNC-CENSUS` | T3 | S | tooling | `SYNC-PREPASS-WALL-TIME` | Once SYNC-PREPASS-WALL-TIME makes sync_prepass affordable, compute RunSyncFacts once per linker run and pass the three string sets to workers. |
| 80 | `SCALAR-FORMS-ADDRESS-DEREF-PLACE` | T3 | S | gateway | `SCALAR-FORMS-LOCAL-ADDRESS-POINTER` | Lower `*(&X)` (parentheses/qualifier conversions only) as place X in the typed reader with Lean parity. |
| 81 | `AG1-TWO-BORROWED-CALLS` | T3 | M | gateway | — | Extend rule 67 to nested all-Borrowed None-result scalar calls (e.g. cmt_atomic_store(&dst->f, cmt_atomic_load(&src->f)), pack_static_labels) with Lean parity. |
| 82 | `AG3-RETURN-MEMBER-ADDRESS-DERIVED` | T3 | M | gateway | — | Lower returned member/element addresses `&p->f` as Derived(parameter, Interior/Borrowed) pointer steps under rule 12y with caller-release fixtures and Lean parity. |
| 83 | `CXX-LIFETIME-UNMODELED` | T3 | M | gateway | — | Add cxx-lifetime-unmodeled reason class and count, re-attribute unread C++ unit refusals with fixtures and Lean parity. |
| 84 | `DOWNSTREAM-CONN-CALLBACK-EFFECTS` | T3 | M | providers/contracts | — | Add a callback-effect premise (or declare plugin drop_notification_callback wrappers) and declare the three downstream connection functions. |
| 85 | `FB-RETURN-LINKED-ELEMENT` | T3 | M | gateway | — | Add a result mode for an owned result already published into a formal's container (with gateway and Lean parity) and declare flb_sched_timer_create. |
| 86 | `K1-FUNCTION-POINTER-ACTUAL-BESIDE-ACCESS` | T3 | M | providers/contracts | — | Declare or validate callback-position contracts for rd_list_init/copy_to, rd_kafka_timer_start0, rd_kafka_q_serve_maybe_consume, and rd_map_init. |
| 87 | `K1-LOG-MACRO-ACTUALS` | T3 | M | gateway | — | Run a unit census of call-argument refusals at rd_kafka_dbg/rd_kafka_log/rd_rkb_dbg sites and implement the named readers while keeping rd_kafka_log0's premises. |
| 88 | `K2-BUILTIN-BIT-COUNTS` | T3 | M | gateway | — | Strip `__builtin_expect` in rule 94's guard reader and admit pure-reader/load callees in xor-of-unequal (plus literal nonzero actuals / `x == K`), with Lean parity. |
| 89 | `K3-ACQUIRED-RECORD-CALL-RESULT-STORES` | T3 | M | gateway | — | Run a parity census of which B08/rule-61 premise the 9 librdkafka constructors fail on current, then lift the narrow gap with Lean parity. |
| 90 | `K5-CALL-RESULT-BASE-LOADS` | T3 | M | gateway | — | Add a rule-77 root class for locals bound only to return_none or borrowed_from contracted/summarized calls, with fixtures and Lean parity. |
| 91 | `K5-LOOP-CARRIED-LOADED-DEREFERENCE` | T3 | M | gateway | — | Diagnose why the loop dereference refuses the premised binding (rule 14n/11d) and admit it where the per-iteration premise holds, with Lean parity. |
| 92 | `K7-CTYPE-TABLE-READS` | T3 | M | providers/contracts | — | Declare `__ctype_b_loc` in quirin-provider-libc with a static-table result and admit scalar element reads `(*__ctype_b_loc())[c]` with Lean parity. |
| 93 | `K7-OWN-ARRAY-ELEMENT-PLACES` | T3 | M | gateway | — | Admit no-hop `.` and `[]` places on block-scope automatic (and premised static) arrays without a root premise (as rule 12j does for records), with Lean parity. |
| 94 | `LINKER-RUN-MEMBER-FACTS` | T3 | M | tooling | — | Serialize RunMemberFacts computed once within the linker's memory bound and pass them to isolated function-linker workers. |
| 95 | `OPENSSL-CTRL-COMMAND-ARMS` | T3 | M | providers/contracts | — | Add integer-guarded mode arms to resource-v1 and declare the SSL_CTX_ctrl / SSL_ctrl / SSL_CTX_callback_ctrl arms from pinned headers. |
| 96 | `OPENSSL-DISPATCH-TABLE-SLOT-REGISTRATION` | T3 | M | gateway | — | Extend C04.19.3 and rule 12n (with Lean parity) to read OSSL_DISPATCH initializer registrations, declare SSL_set_quic_tls_cbs, and narrow SSL_free's premise. |
| 97 | `OPENSSL-NULLABLE-RESULT-HOLDER` | T3 | M | providers/contracts | — | Allow nullable result holders in C04.14.2 (NULL edge retains nothing; loader, rule 13e, Lean QCore.ReferenceResult) and declare BIO_new_mem_buf. |
| 98 | `OPENSSL-SLOT-REGISTRATION-INTO-RESULT` | T3 | M | gateway | — | Extend C04.19.3 and rule 12n (with Lean parity) to allow slot registration into `result`, declare X509_CRL_METHOD_new, state crl_meth_free on frees, and drop the remaining premise. |
| 99 | `OPENSSL-STACK-POP-FREE-CALLBACK` | T3 | M | providers/contracts | — | Add synchronous element-release/drop callback invocation over a holder's elements (composed with OPENSSL_sk_push) and declare OPENSSL_sk_pop_free. |
| 100 | `OTEL-NULL-STRING-BYTES-FACTS` | T3 | M | gateway | — | Propagate otp_string_nonnull and otp_bytes_data_iff_length through rule 93's well-formed mark in the null walk with Lean parity. |
| 101 | `OUT-PARAMETER-BORROWED-SLOT` | T3 | M | gateway | — | Infer borrowed out-slot summaries (parent extent as in rule 12z) validated on bodies with Lean parity. |
| 102 | `OUT-PARAMETER-ENUM-RESULT-CLASSES` | T3 | M | gateway | — | Extend rule 11r(4) exit-specific classes to enum-typed results returning enumerator constants and match consumer tests, with Lean parity. |
| 103 | `OUT-SLOT-SCALAR-CALL-VALUE` | T3 | M | gateway | — | Admit scalar stores whose RHS is a single scalar-result borrowed call in rule 10k(5) with the call's obligations. |
| 104 | `RK-TOPIC-PARTITION-LIST-ADD-ELEMENT-POINTER` | T3 | M | providers/contracts | — | Add a borrowed-until-mutation result form (or invalidate element borrows on container mutation) and declare rd_kafka_topic_partition_list_add. |
| 105 | `RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS` | T3 | M | providers/contracts | — | Add a spawned-entry clause (spec, grammar, loader, Lean), declare pthread_create in libc/threads.qv, and migrate the 4 census modules with parity. |
| 106 | `SCALAR-FORMS-LOCAL-ADDRESS-POINTER` | T3 | M | gateway | — | Add a rule binding a non-escaping pointer local initialized from &scalar_local to that frame-local scalar place, with Lean parity. |
| 107 | `SCALAR-FORMS-NESTED-STEP` | T3 | M | gateway | — | Lower scalar post/pre-steps nested in admitted stores or call actuals as sequenced rule-10s pieces with fixtures. |
| 108 | `W45-FB-LIST-UNLINK-CURRENT-FRAME` | T3 | M | gateway | — | Admit safe-traversal frames whose only link write unlinks the current cursor/element in rule 48, with Lean parity and slice re-measurement. |
| 109 | `W48-LIBCURL-TYPECHECK-STUBS` | T3 | M | gateway | — | Add a gateway reading (with Lean) for static empty-asm / Clang-dead warning stubs, or record a decision to configure routes with CURL_DISABLE_TYPECHECK. |
| 110 | `CTX-C2-STATIC-HEAP-ROOT` | T3 | M | gateway | `CTX-C7-TLS-TEARDOWN-PREMISE` | Widen rule 10f to &G->F under P-CRR-STATIC-HEAP with refusals for other roots and Lean parity. |
| 111 | `CTX-C3-WHOLE-CONTAINER-DESTROY` | T3 | M | gateway | `CTX-C2-STATIC-HEAP-ROOT` | Implement whole-container destroy reading (release elements without unlink, then release head owner) with __builtin_offsetof reading and Lean parity. |
| 112 | `CTX-C6-FREE-SLOT-INVARIANT` | T3 | M | gateway | `CTX-C4-NEXT-CHAIN-FAMILY` | Implement body census for the free-slot invariant (fd == -1 implies ssl == NULL) plus caller premise P-FD-NONNEG with Lean parity. |
| 113 | `DOWNSTREAM-TLS-CONDITIONAL-MODES` | T3 | M | providers/contracts | `FLB-OBJECT-FLAG-CUSTODY` | Add a constructor-flag premise, state-conditional release form, or transport-indexed result mode and declare the three functions. |
| 114 | `FB-STORAGE-LIFECYCLE-CONTRACTS` | T3 | M | providers/contracts | `FB-PLUGIN-CB-INIT-EXIT-CUSTODY` | Read and declare custody contracts for flb_storage_{create,destroy,input_create,input_destroy} and (after FB-PLUGIN-CB-INIT-EXIT-CUSTODY) cb_sb_{init,exit}. |
| 115 | `W48-OPENSSL-CALLER-COMPOSITION` | T3 | M | tooling | `SUBCOMMAND-CLAIMS-INTO-AUDIT-ROWS` | Wire OpenSSL plugin binding verdicts into callers via SUBCOMMAND-CLAIMS-INTO-AUDIT-ROWS (or user-plugin checker route) with fail-closed pin checks and arbiter measurement. |
| 116 | `CTX-C5-INTERIOR-RESULT-MODE` | T3 | M | gateway | `CTX-C1-KEYED-SLOT-RETENTION`, `CTX-C4-NEXT-CHAIN-FAMILY` | Add interior result mode (schema + caller reading + Lean parity) for a borrowed element or member of a held element. |
| 117 | `BUILTIN-EXPECT-LITERAL-HINT-SPELLINGS` | T4 | S | gateway | — | Move or rebind the __builtin_expect hint reader to admit suffixed/prefixed integer literals (0L, 0x0, etc.) and update QCore.BuiltinExpectCondition. |
| 118 | `CALLBACK-REQUIREMENT-BESIDE-DROP` | T4 | S | gateway | — | Check candidate requirements on the dropped formal against the reference family before the drop instead of rewriting custody mode, with test and Lean. |
| 119 | `CALLEE-EFFECT-OWNER-GENERAL` | T4 | S | providers/contracts | — | Generalize QL010 using a callee-to-owner-crate map so non-libc effect declarations are enforced in their owning crates too. |
| 120 | `CG10-OPT-IN-PREPARED-INPUT-PATHS` | T4 | S | tooling | — | Re-prepare private/fb-046accf6 in place or rewrite its compile databases with the rewrite recorded in prepare.json. |
| 121 | `CG10-UNPARENTHESISED-LOGICAL-AND-SEED` | T4 | S | gateway | — | Apply rule 71's operand-end test in borrowed_actual::seed_addresses_and_writes with Lean parity and a census of affected rows. |
| 122 | `CG25-THREAD-KEY-SETTER-PLACE` | T4 | S | gateway | — | Carry the key's place at a kinded by-value use position in rule 12t's retention route and apply rule 11v(7)'s certified-use check. |
| 123 | `CONNECT-BASELINE-SIDE-IDENTITY` | T4 | S | tooling | — | Copy verified baseline manifest binary SHA-256, bundles, and inputs into `measure`'s side records so `measure chain` joins through baselines. |
| 124 | `CONNECT-CHAIN-FIGURE-CHECKPOINTS` | T4 | S | tooling | — | Accept non-joining equal-input landing records as intermediate figure/row checkpoints in `measure chain` to surface cancelling moves. |
| 125 | `CONNECT-CHAIN-SHARED-TIP-COMPARISONS` | T4 | S | tooling | — | Add optional reversed-step syntax (`--step RECORD#common->tip~`) to `measure chain` with fixture and Lean reversal parity. |
| 126 | `CONNECT-COMPOSE-CURRENT-DIGESTS` | T4 | S | tooling | — | Emit current normalized declaration digests in the host bundle/inventory record and read them in `measure compose`. |
| 127 | `CONNECT-DECLARED-REVISION-BLOCKS` | T4 | S | tooling | — | Define a revision-block selection rule in `measure chain --declared`, add source labels to derived unit attributions, and set a slot memory budget for chains. |
| 128 | `CONNECT-DEPENDENCY-OTHER-VIEWS` | T4 | S | providers/contracts | — | Support declared contract dependencies in bounds-v1 and outer-v1 loaders using the shared reader and resolver. |
| 129 | `CONNECT-RESOLVER-ITERATION-PARITY` | T4 | S | proof | — | Model the fueled fixed-point iteration in QCore.MeasureConnect, prove equivalence with `Held`, and bind Rust decision vectors. |
| 130 | `CROSS-UNIT-REPLAY-DEPENDENCY-ATTRIBUTION` | T4 | S | gateway | — | Isolate cross-unit home replay dependency records from the caller's own row attribution and add a test that adding a home only changes rows consulting it. |
| 131 | `CURRENT-CENSUS-UNIT-STREAM-GAP` | T4 | S | tooling | — | Locate the unhooked unit-analysis entry point and emit QCORE_ACCESS_PATH_CENSUS stream records there. |
| 132 | `CURRENT-RUN-RSS-ABOVE-ADMISSION` | T4 | S | tooling | — | Remeasure quirin-audit current peak RSS after a3b06d3ef and either confirm <= 7 GiB or record a measured ROUTE_ADMISSION_MIB entry. |
| 133 | `FB-RETRY-CONTRACT-FIXTURES` | T4 | S | providers/contracts | — | Add positive and violating-body fixtures against production contract text for the 15 declarations in an existing test target. |
| 134 | `FLUENT-BIT-TLS-UNITS-UNANALYSED` | T4 | S | tooling | — | Add an audit selection covering Fluent Bit's own TLS/crypto units with the OpenSSL user load path and measure. |
| 135 | `GATE-SLOT-DRAIN-BLOCKERS-POLL-LOCKS` | T4 | S | tooling | — | Apply slot_hold_is_poll filtering inside Gate.audit_holders and add a test freezing a probe during a drain give-up. |
| 136 | `GATE-SLOT-LANE-PARTIAL-TREE` | T4 | S | tooling | — | Audit prepare and other short-lane commands to ensure completion records are written last atomically so a wall-stopped run never reads as complete. |
| 137 | `GATE-SLOT-LEAN-BESIDE-EXCLUSIVE` | T4 | S | tooling | — | Either close `lean` admission during rust-suite's EXCLUSIVE phase (matching BuildClosure) or record a measurement proving load-sensitive rows hold beside Lean builds. |
| 138 | `GATE-SLOT-QUEUE-OLD-CLIENT-RETIREMENT` | T4 | S | tooling | — | Once all live worktrees are rebased past GATE-SLOT-BUILDS-UNSLOTTED, remove the three legacy gate_slot fixtures, their tests, and 'not queued' wording. |
| 139 | `K1-SCALAR-PRODUCT-CALL-OPERAND` | T4 | S | gateway | — | Recognize binary `*` after an operand end as multiplication in the lexical call classifier (matching rule 74g) with fixtures. |
| 140 | `K7-OFFSET-RESIDUAL-FORMS` | T4 | S | gateway | — | Extend rule 78 to offsets under `->`, nested offsets, and compound assignments with fixtures and Lean parity when needed. |
| 141 | `LANDING-GATE-RECORD-UNSTRUCTURED` | T4 | S | tooling | — | Emit a structured `landing: {label, cards, merge_rev}` object in new landing gate.json files and read it in land.py unpublished (keeping free-text fallback for historical records). |
| 142 | `LERI-SLICE-EXPORT-PIN-IDENTITY` | T4 | S | providers/contracts | — | Run `quirin-audit pin --check` and the slice route on the published 34155955 preparation and re-pin any of the seven destroyers not in force. |
| 143 | `LIBRARY-VERSION-PROBE-CONTRACTS-ROUTE-INCLUDES` | T4 | S | tooling | — | Pass `quirin-audit contracts`'s explicit -I flags to the library-version probe via a ProbeDatabases variant with a bundled-header precedence test. |
| 144 | `LINK-STANDING-NO-PROTOTYPE-ZERO-PARAMETERS` | T4 | S | gateway | — | Admit FunctionNoProtoType in link_call_type when return types match, home has 0 parameters, and caller uses it only as a 0-arg call, with Lean parity. |
| 145 | `LINKAGE-PREMISES-BLOCK-RERENDER` | T4 | S | providers/contracts | — | Add a fixture per non-resource vocabulary exercising a `premises { ... };` block of its own clauses (or explicitly refuse by name). |
| 146 | `LIVE-ROUTE-MOVES-BETWEEN-MEASURED-LANDINGS` | T4 | S | tooling | — | Run and commit `quirin-audit measure` comparisons across 8e190aa83->36b2cf931 and 5c824e443->a9c6dcf44 (or formally accept PRIORITY0-ATTRIBUTION's chain attribution). |
| 147 | `MEMBER-PATH-DIRECT-INVOCATIONS-TEXT-PIN` | T4 | S | gateway | — | Add a fixture with member invocations beside a guarded member-path state pinning member-path-direct's wording (or prove the arm unreachable). |
| 148 | `MK-THREAD-DESTROY-UCONTEXT-IDENTITY` | T4 | S | providers/contracts | — | Support per-configuration definition-site pin identities (or per-variant declarations) for mk_thread_destroy, or record that no route compiles ucontext. |
| 149 | `ONIGMO-DOCUMENTED-SERIES-HISTORY` | T4 | S | providers/contracts | — | Inspect older upstream Onigmo/Oniguruma doc/API tags, record digests in doc-snapshots.json, and lower version bounds accordingly. |
| 150 | `ONIGMO-REGION-FREE-ARRAYS-ARM` | T4 | S | providers/contracts | — | Add a second literal-argument arm (or interior-release clause) for onig_region_free(r, 0) with Lean parity in QCore.OnigmoContractPlugin. |
| 151 | `OPENSSL-INNER-FREES-BIO-EX-DATA` | T4 | S | providers/contracts | — | Add BIO (and SSL state-machine note on SSL_shutdown) to EX_DATA_AUDIT class metadata for the five temporary-BIO OpenSSL calls. |
| 152 | `OPENSSL-INNER-FREES-OTHER-CLASSES` | T4 | S | providers/contracts | — | Audit ENGINE_by_id, OPENSSL_init_ssl, SSL_CTX_new, SSL_new, and SSL_set_accept_state against OpenSSL 3.5.5 sources and widen INNER_FREE_CLASSES metadata. |
| 153 | `OTEL-SITES-ARRAY-WITHOUT-COUNT` | T4 | S | tooling | — | Extend scripts/otel_proto_sites.py to read callee-side bounds (NULL-terminated or separately passed length) for the 15 encoder sites. |
| 154 | `OTEL-SITES-BYTES-TO-CALLEE` | T4 | S | tooling | — | Audit each of the 13 callees' handling of `(NULL, 0)` (flagging C17 memcpy/memcmp UB sites) and classify them in scripts/otel_proto_sites.py. |
| 155 | `OTEL-SITES-CALLEE-CHAINS` | T4 | S | tooling | — | Extend scripts/otel_proto_sites.py's interprocedural reader for parameter copies and deeper chains and reclassify the 17 sites. |
| 156 | `OTEL-SITES-CROSS-UNIT-CALLEE` | T4 | S | tooling | — | Extend scripts/otel_proto_sites.py to read or declare the cross-unit callees for the 11 sites. |
| 157 | `OTEL-SITES-ENUM-TO-CALLEE` | T4 | S | tooling | — | Audit ctr_span_kind_set, ctr_span_set_status, and msgpack_pack_uint64 for unnamed int32 enum values and classify the 3 sites. |
| 158 | `OWNED-RESULT-ELEMENT-STORE-READ-AS-DISCARD` | T4 | S | gateway | — | Name the element-destination refusal distinctly in legacy_classify.rs (keeping rows Unknown) instead of falling through to discarded-owned-result. |
| 159 | `PREPARE-CONFIGURE-CONVERGENCE` | T4 | S | tooling | — | Run CMake configure in quirin-audit prepare until compile_commands.json stabilizes (or fix pass count) and record pass count in prepare.json. |
| 160 | `REALLOC-CO-ACTUAL-TOLERANT-CALLEES` | T4 | S | gateway | — | Add a declared evaluation-order/scalar-value clause read by rule 109 (with Lean parity) when an audited route hits a co-actual realloc call. |
| 161 | `REGISTRY-UNDECIDED-CALL-POISONS-EVERY-BINDING` | T4 | S | gateway | — | Apply rule 10a's sparing frame when a contract call refuses with callback-registry-undecided, keeping the refusal itself, and re-measure. |
| 162 | `RETURN-FAMILY-CONDITIONAL-GROUP-WALK-NESTED` | T4 | S | gateway | — | Apply rule 82's outer-arm crossing logic to rule 74x's `conditional_group_access` in legacy_return_family.rs with Lean parity. |
| 163 | `RETURN-FAMILY-RESOLVED-QUALIFIED-CAST` | T4 | S | gateway | — | Admit `POINTER_QUALIFIERS` after `*` in `legacy_return_family::cast_target` with a soundness proof (C11 6.5.4p5/6.7.3p5) and end-to-end pins. |
| 164 | `RETURN-FAMILY-UNTAKEN-ARM-DIRECT-BASES` | T4 | S | gateway | — | Prune unevaluated constant-condition arm token ranges in family S's older direct/walk/may-bind tests with Lean parity. |
| 165 | `SP10-NATIVE-RECEIPT-INTERPRETATION-PROSE` | T4 | S | tooling | — | Replace English interpretation strings in cjson_local_binding's native-domain receipt with typed term references and migrate the receipt digest. |
| 166 | `SP10-RETIRE-HISTORICAL-BINDING-PRODUCERS` | T4 | S | tooling | — | Remove the two historical binding producer examples (or retarget them to typed formula inputs with a replay test). |
| 167 | `TOKEN-CAST-READERS-QUALIFIED-POINTER` | T4 | S | gateway | — | Route the four token cast readers (`cast_place`, `strip_pointer_cast`, `uncast`, `cast_of_operand`) through rule 74u's `POINTER_QUALIFIERS` helper with direction checks. |
| 168 | `W45-FB-ENGINE-PROGRESS-MEASURE-SLICE-RUN` | T4 | S | tooling | — | Run QCORE_LOOP_MEASURE_PROPERTY on fluent-bit-system and the declared arbiter for w45-fb-engine-progress-measure/PREDICTION.md on a host with prepared inputs. |
| 169 | `W48-LIBCURL-DISTRIBUTION-PATCHES` | T4 | S | providers/contracts | — | Pin the distribution's libcurl source package (.dsc/tarballs) and check read files of both, or record upstream pin as the scope. |
| 170 | `CHECKPOINT-COMPONENT-SIDECAR` | T4 | S | tooling | `CHECKPOINT-COMPOSITION-OMITS-PRODUCTS` | Emit byte-identical <report>.components.json in checkpoint compose and checkpointed current runs, tested on a plugin-bound checkpoint fixture. |
| 171 | `ONIGMO-OUT-SLOT-HOLDER` | T4 | S | providers/contracts | `RETENTION-FILE-SCOPE-OBJECT-ADDRESS` | Discharge via RETENTION-FILE-SCOPE-OBJECT-ADDRESS (for static &OnigEncodingUTF_8/&OnigSyntaxRuby) or add an out-slot retention holder to C04.14. |
| 172 | `AUDIT-MEMORY-PERFORMANCE-FOLLOW-ONS` | T4 | M | tooling | — | Profile per-function Boolean-importer Clang parsing, CFG typed-access caching, and buffered Clang stdout/final products on current, then implement worthwhile wins with parity. |
| 173 | `CALLBACK-SUPPLIED-OUTPUT-OBLIGATION` | T4 | M | gateway | — | Add a supplied-output marker for callback out-pointers requiring matching candidate retention/hand-off contracts, with Lean beside QCore.CallbackContracts. |
| 174 | `CALLBACK-UNSET-ARGUMENT-NULL` | T4 | M | gateway | — | Derive callback user-arg nullability from the run's closed set of setter actuals (nullable unless every registration passes non-null) with Lean beside QCore.CallbackSuppliedNull. |
| 175 | `CALLEE-EFFECT-RESOURCE-VOCABULARY` | T4 | M | providers/contracts | — | Add a `resource_task_effect(none)` predicate to resource-v1 (spec, grammar, loader, Lean) and migrate libc/callee_effects.qv so dependents can link via linkage_contract_v1. |
| 176 | `CG10-CALLED-FUNCTION-POINTER-FORMALS` | T4 | M | gateway | — | Lower calls through function-pointer formals as C04.19 callback invocations in W4 summaries with Lean parity. |
| 177 | `CG10-OOM-DECLARATIONS-UNVALIDATED` | T4 | M | providers/contracts | — | Declare the mpack/zlib/snappy/LZ4F callees needed so the 5 out-slot disposition bodies validate (or census caller dependence on the unwritten class). |
| 178 | `CG10-OWNED-OUT-MEMBER-TRACKED-OWNER` | T4 | M | gateway | — | Create a CG11 owned-field link when a plain or decided-class out-slot delivers into a tracked record's member, with Lean parity. |
| 179 | `CG10-R4-NEUTRAL-DECLARATIONS-UNVALIDATED` | T4 | M | gateway | — | Validate rd_jitter (rd_rand thread-local seed) and XXH32/64_finalize (borrowed pointer tail walk) so the three neutral declarations become checked. |
| 180 | `CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT` | T4 | M | gateway | — | Check the result destructor's member effect at callers and track per-identity result retention records in rule 74a, with Lean parity. |
| 181 | `CG22-COMPARATOR-CALLER-RESIDUALS` | T4 | M | gateway | — | Resolve the remaining bsearch return-call and argument-mismatch leaves on the five comparator callers and measure under twelve-home. |
| 182 | `CONNECT-CHAIN-NULL-PROPERTY` | T4 | M | tooling | — | Extend `measure chain` to reconcile and attribute every published property (including `c.null.deref.v1`) and check-outcome changes. |
| 183 | `CONNECT-PUBLICATION-CONSUMES-CHAINS` | T4 | M | tooling | — | Teach `land.py publish` and `evaluation_profiles.py check --history` to consume `quirin-measure-chain/1` records, refusing incomplete chains and unattributed Safes. |
| 184 | `CROSS-UNIT-MEMBER-NAMED-SCOPE-PER-UNIT` | T4 | M | gateway | — | Scope member-named cross-unit homes per caller to members it can invoke (spelled fields and callback clauses, transitively) with Lean parity in QCore.CrossUnitReplayBudget. |
| 185 | `EVALUATION-PROFILES-ADDED-PROFILE` | T4 | M | tooling | — | Add a profile-binding operation to apply_amendments.py and single-route rev:<prior> bootstrap support to land.py publish, with tests. |
| 186 | `FB-LEDGER-RECOMPUTED-CHARGE` | T4 | M | proof | — | Prove that flb_input_chunk_update_output_instances diffs telescope to flb_input_chunk_get_real_size at removal (or track per-chunk charged size) with a native control. |
| 187 | `FLAG-CORRELATED-RELEASE` | T4 | M | gateway | — | Add path correlation between a boolean local and a binding written on the same arm (neither overwritten after) with Lean parity. |
| 188 | `FLB-SDS-CAT-ESC-CONSUMED-FAILURE` | T4 | M | providers/contracts | — | Add a resource-v1 vocabulary form for failure-that-may-consume (or wait for upstream fix) and declare flb_sds_cat_esc with Lean parity. |
| 189 | `G1-EXCLUDED-EMPTY-SCOPE-ARGUMENT` | T4 | M | proof | — | Design and implement a core-derived, independently checked no-obligations argument for genuinely empty scopes (refusing provider-asserted ones) with Lean parity. |
| 190 | `HELPER-STATES-BELOW-A-LINKED-OBJECT` | T4 | M | gateway | — | Track a link below a linked object and test rule 51's composed takes and double-release refusals at a consumer, with Lean parity. |
| 191 | `KEEP-OR-DELIVER-OWN-ROW` | T4 | M | gateway | — | Decide keep-or-deliver callees' own rows under their two validated entries with a re-derivable certificate (or record Unknown as final). |
| 192 | `LATER-DECLARATOR-PIECE-CLANG-NODE` | T4 | M | gateway | — | Attach each split declarator's Clang VarDecl node (or synthetic single-DeclStmt), lift the cast/non-literal declines, and extend splitting to `for` clauses. |
| 193 | `LERI-ELEMENTS-RELEASED-DECLARED-FORM` | T4 | M | providers/contracts | — | Add declared `resource_elements_released(p)` clause (grammar, loader, body check, Lean) and declare the six unbodied list-entry teardowns. |
| 194 | `LERI-HELD-FORMAL-LINK-OBLIGATION` | T4 | M | gateway | — | Clear the remaining census blockers (unmodelled stores/uncontracted calls/in_tail pin mismatch) or extend rule 46's kill policy for scalar-typed name actuals with typed declaration facts. |
| 195 | `LINK-STANDING-UNNAMED-RECORD-LAYOUT` | T4 | M | gateway | — | Render untagged records by canonical complete layout and untagged enums by constants in link_call_type (refusing member pointers to untagged records), with Lean parity. |
| 196 | `LINKER-LINK-STANDING` | T4 | M | tooling | — | Propagate rule-40 per-caller link standing into function-linker cross-unit imports so the linker reproduces standard-route cross-unit promotions. |
| 197 | `MEASURE-REUSE-NAMESPACE-HOSTS` | T4 | M | tooling | — | Add a preflight check for userns before building rev: sides (or a namespace-free fixed path) and run `--reuse-contract-only --verify-reuse` on a release host. |
| 198 | `MEMBER-EFFECT-STORES-BORROWED-USE-AFTER` | T4 | M | gateway | — | Admit borrowed uses of a rule-38k handed-off member after the store when no intervening call can release/rebind it, with Lean parity. |
| 199 | `MEMBER-EFFECT-STORES-HOP-AND-ALIAS-ROOTS` | T4 | M | gateway | — | Add an owner premise for element hops and single-init non-escaping local aliases of formals in rule 38k, with Lean parity. |
| 200 | `MEMBER-PATH-HELPER-AS-CANDIDATE` | T4 | M | gateway | — | Compose helper destroyers' invocations then member-path states in C04.19.7 candidate composition, with Lean parity. |
| 201 | `NULL-JOIN-CORRELATED-GUARD` | T4 | M | gateway | — | Narrow a joined target-free binding on a guard of the name it was copied from (or allow target-free unknown null-test narrowing) with Lean parity and pins. |
| 202 | `OPENSSL-CALLBACKS-OUTSIDE-CALLS` | T4 | M | providers/contracts | — | Define an asynchronous-callback obligation/premise and non-QUIC bound (or `_` cross-connection actuals) with Lean beside QCore.OpensslRemainingSetters. |
| 203 | `OTEL-ROUTE-COVERAGE` | T4 | M | tooling | — | Add a selection/route covering Fluent Bit's OTel modules and measure their coverage. |
| 204 | `OTEL-SITES-ENCODER-CONSTRUCTION` | T4 | M | tooling | — | Extend scripts/otel_proto_sites.py with a construction-aware reader across unit calls and reclassify the 173 encoder sites. |
| 205 | `OUT-SLOT-CALL-WRITE-FRESH-ACTUAL` | T4 | M | gateway | — | Extend rule 11r(9) to non-releasing writes into clean fresh buffers (e.g. memcpy(data, src, n)) with fixtures and Lean parity. |
| 206 | `P0-EVIDENCE-ONLY-UNATTRIBUTED` | T4 | M | tooling | — | Run pinned-route measure comparisons across the unmeasured r41-r73 landing gaps to attribute the 495 evidence-only row-steps. |
| 207 | `RK-TOPIC-PARTITION-CONSTRUCTORS-UNVALIDATED` | T4 | M | gateway | — | Validate rd_kafka_topic_partition_list_{new,copy} and rd_kafka_topic_partition_copy (member realloc, element copy, toppar ref) or record their permanent refusal. |
| 208 | `RSCM-E2E-AUDIT-ROUTE` | T4 | M | tooling | — | Add an audit-level end-to-end test running `quirin-audit` with a test-only load path including qcore-e2e-contracts without exposing it on production routes. |
| 209 | `RSCM-MUTEX-THREAD-IDENTITY-SYNC` | T4 | M | providers/contracts | — | Add mutex/thread-identity operations to resource_thread_sync (keeping broadcast refused per constraint 27) and migrate ProgramSyncTables with byte-identical census output. |
| 210 | `RULE50-NONEMPTY-RUN-SET` | T4 | M | gateway | — | Compose each candidate's C04.19.7 declaration in force inside rule 50 for closed non-empty invocation sets, with Lean parity. |
| 211 | `SLOT-NULL-TEST-ORDINARY-BUILDS` | T4 | M | gateway | — | Allow `*NAME` null tests to refine an Out-slot formal's binding in ordinary/W4 builds (with slot-pointer deref premise) with Lean parity. |
| 212 | `THREAD-LOCAL-READ-BORROWED-USES` | T4 | M | gateway | — | Extend rule 54 to admit Borrowed call positions and member reads (keeping stores/releases/transfers refused), with Lean parity and fixtures. |
| 213 | `UNKNOWN-ALIAS-REFUSAL-HAND-ON-CENSUS` | T4 | M | gateway | — | Census all early-return UnknownAlias branches in legacy_transfer.rs, extend rule 5l's refused-hand-on to effect-withholding branches with fixtures and Lean parity. |
| 214 | `W45-FB-MEASURE-ESCAPED-BOUND-PREMISE` | T4 | M | gateway | — | Add a checked non-retaining out-parameter premise for counted-loop bounds whose address is passed once before the loop, with Lean parity. |
| 215 | `W45-FB-MEASURE-SHIFT-PRECONDITION` | T4 | M | gateway | — | Add a right-shift loop measure rule conditioned on a checked `exp >= 0` caller precondition, with Lean parity. |
| 216 | `W48-OPENSSL-DISTRIBUTION-BUILD` | T4 | M | providers/contracts | — | Pin and prepare the distribution's OpenSSL source package (.dsc/tarballs/patches) and verify checked definitions match or recheck them, failing closed on version mismatch. |
| 217 | `CG10-MEMBER-STORE-RETAINED-BY` | T4 | M | gateway | `CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT` | Close the remaining non-formal-into-formal retention shapes (result-holder retention via CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT, fnptr spellings, and by-value record returns). |
| 218 | `CONFIGURED-ROUTE-LOOKUP-REUSE` | T4 | M | tooling | `GATEWAY-WHOLE-TABLE-READS` | After GATEWAY-WHOLE-TABLE-READS, seal per-unit lookup records in current-route checkpoints and verify byte-identical composed system/slice runs. |
| 219 | `MEMBER-EFFECT-STORES-REALLOC-SELF` | T4 | M | providers/contracts | `LIBC-REALLOC-SIZE-ZERO` | Establish a rule-37 checked non-null rd_realloc contract (with LIBC-REALLOC-SIZE-ZERO settled) and admit self-realloc in rule 38k with Lean parity. |
| 220 | `PINNED-RUN-IDENTITY-PIN-EVALUATION` | T4 | M | tooling | `GATEWAY-WHOLE-TABLE-READS` | Key pin evaluation per corpus group on the pinned functions its units read so unrelated module edits reuse unaffected groups. |
| 221 | `RSCM-NO-RETURN-OUTSIDE-CUSTODY` | T4 | M | gateway | `RSCM-COMPILER-BUILTINS-PROVIDER` | Read declared `resource_no_return()` from the contract environment in null_deref and condvar_census, and design exit vocabulary for non-local/builtin exits. |
| 222 | `RSCM-NONZERO-ARGUMENT-PREMISE` | T4 | M | providers/contracts | `RSCM-COMPILER-BUILTINS-PROVIDER` | After RSCM-COMPILER-BUILTINS-PROVIDER, add a nonzero-argument site premise clause and migrate rule 94's bit-count table to provider declarations. |
| 223 | `CTX-C1-KEYED-SLOT-RETENTION` | T2 | L | gateway | — | Implement internal-linkage pthread key slot-protocol pass, C04.14 keyed-retention clause in libc/threads.qv, Lean parity, and fixtures. |
| 224 | `GATEWAY-WHOLE-TABLE-READS` | T2 | L | gateway | — | Narrow the 22 whole-table contract reads and row assumption digests to named lookups per unit so corpus groups seal `restricted` and reuse on contract-only diffs. |
| 225 | `SUBCOMMAND-CLAIMS-INTO-AUDIT-ROWS` | T2 | L | tooling | — | Design and implement a C11.3 host composition route (or checker binding) joining subcommand plugin claims into audit rows with end-to-end tests. |
| 226 | `SYNC-PREPASS-WALL-TIME` | T2 | L | tooling | — | Bound condvar_join_census's C5 path reader memory/steps over tests/internal roots, parallelize/cache sync_prepass by DB+contract digests, and verify byte-identical RunSyncFacts. |
| 227 | `FB-RETRY-LIFECYCLE-BODY-BLOCKERS` | T3 | L | gateway | — | Work down the top body-blocker leaves from fb-retry-lifecycle-contracts/CENSUS.md so W4 summaries or checked declarations resolve their callers. |
| 228 | `FLB-OBJECT-FLAG-CUSTODY` | T3 | L | providers/contracts | — | Design a constructor-origin kind/premise or caller-side flag correlation for `releasable`/`dynamically_allocated` destructors with Lean parity. |
| 229 | `MEMBER-EFFECT-STORES-CALLER-HALF` | T3 | L | gateway | — | Add a member-handoff summary form read at direct calls (creating CG11 field links for tracked parents, checking custody-free old values for untracked) with Lean parity. |
| 230 | `W45-FB-LIST-EXTERNAL-CALLEE-FRAMES` | T3 | L | gateway | — | Export list-frame summaries from defining units and compose them bottom-up across the cross-unit link map with Lean parity. |
| 231 | `W48-LIBCURL-UNCONTRACTED-CALLEES` | T3 | L | providers/contracts | — | Extend resource-v1 vocabulary (option-indexed variadic setopt/getinfo, callback-running perform/cleanup, kinded curl handle) and checker obligations for the 7 libcurl callees. |
| 232 | `W48-OPENSSL-UNCHECKED-CLASSES` | T3 | L | providers/contracts | — | Implement sound inter-procedural checker rules per OpenSSL contract class (refcounted-release, constructor, configuration, etc.) with Lean premises and positive/negative tests. |
| 233 | `CTX-C4-NEXT-CHAIN-FAMILY` | T3 | L | gateway | `CTX-C1-KEYED-SLOT-RETENTION` | Implement singly-linked `_next` chain traversal, head insert, whole-chain destroyer, and member release rules with Lean parity. |
| 234 | `CALL-BOUNDARY-ACCOUNT-RECORD` | T4 | L | gateway | — | Publish evidence-only `call_boundaries` from route G on both `current` and `contracts` routes (with Lean stripping theorem) and re-record the acceptance harness. |
| 235 | `CHUNK-LIFECYCLE-COMPOSITION-ON-ROUTES` | T4 | L | tooling | — | Wire qcore_verification::chunk_lifecycle_coverage into an audit route so the nine-leg chunk lifecycle composition is computed and published on live inputs. |
| 236 | `G1-EXCLUDED-CAPABILITIES-WITHOUT-CHECKER` | T4 | L | proof | — | Implement a trusted-core WitnessChecker, core-derived inventory, positive/negative verify_v2 controls, and Lean parity for each excluded capability (or record uncertifiable). |
| 237 | `LIBC-SIGACTION-ASYNC-HANDLER` | T4 | L | providers/contracts | — | Design an asynchronous/exit-time handler effect class (requiring async-signal-safe custody-neutral handlers) with Lean parity, or record as a permanent boundary. |
| 238 | `OPENSSL-EX-DATA-CLASS-REGISTRY` | T4 | L | providers/contracts | — | Add literal-keyed class-registry slot registrations/invocations (with supplied_nullable args) to C04.19 and narrow openssl_ex_data_callbacks, with Lean parity. |
| 239 | `RSCM-REMAINING-A-AND-D` | T4 | L | providers/contracts | — | Migrate the 6 remaining class D Rust tables (Fluent Bit census, chunkio LIFECYCLE_API, caller_frame, descriptor_observation, REGISTERED_RELATIONS, libcurl bindings) to owner literal-fact modules. |
| 240 | `RSCM-BYTE-WRITER-CLAUSE` | T4 | L | providers/contracts | `RSCM-COMPILER-BUILTINS-PROVIDER` | Declare per-reading literal facts (copies_into_argument, fills_argument, writes_bytes_argument) in libc/builtins providers and migrate the 7 gateway lists with parity. |
| 241 | `RSCM-VALUE-IDENTITY-BUILTINS` | T4 | L | gateway | `RSCM-COMPILER-BUILTINS-PROVIDER` | After RSCM-COMPILER-BUILTINS-PROVIDER, add a value-identity result clause and replace the 11 hardcoded `__builtin_expect` checks with one shared reader. |

## `USER-GATED` entries (29)

| ID | Decision needed |
|---|---|
| `GATE-SLOT-QUEUE-DEFAULTS-REVIEW` | Review a period of gate_slot receipts and decide whether to keep or change the 10-minute queue lapse and 7-day overall wall bound. |
| `PLUGIN-QUOTAS-OLD-SDK-REQUEST` | Decide whether to version the plugin Quotas protocol for slot_wait_limit_ms/wall_limit_ms or record that plugins are always rebuilt with the host. |
| `OUT-PARAMETER-NULLABLE-SITE` | Decide whether Out(nullable) may describe a possibly-null fresh site (requiring caller null-test before use) or remain refused. |
| `SCALAR-FORMS-VOLATILE-LOCAL` | Decide under rule 11h whether an automatic volatile scalar with no address taken may be lowered as ForgetScalar (keeping no value fact) or remain refused. |
| `LINK-PREPARE-PINNED-ROUTE-INPUTS` | Decide whether to prepare linked inputs and move the live corpus/system/slice evaluation profiles from the stated eight-home map to rule-40 derived link resolution. |
| `MONKEY-LINKED-NON-ROUTE-UNITS` | Decide whether the current route should analyze linked lib/monkey/deps/{flb_libco,rbtree,regex} units (new group) or keep them excluded with a recorded reason. |
| `GATE-SLOT-LANE-DEFAULTS-REVIEW` | Review a period of short-lane receipts and decide whether to keep or adjust the lane's bounds and whether workspace cargo builds qualify. |
| `GATE-SLOT-LANE-DURING-SUITE-RUN` | Decide whether short-lane jobs should continue waiting for the entire rust-suite run or run beside it outside the EXCLUSIVE phase. |
| `SYSTEM-TEARDOWN-LIVE-PROFILE` | Decide whether to promote system-teardown (or fluent-bit-system under rule 40) to a live evaluation profile with a published linked preparation and baseline, or keep it card-local. |
| `GATE-SLOT-BUILD-DRAIN-REVIEW` | Review a period of gate_slot receipts and decide whether to keep/change the 30-minute EXCLUSIVE build drain bound and whether side builds should declare their wait. |
| `STATIC-POINTER-OBJECT-READ` | Decide (together with AG2-STATIC-OBJECT-COPY) whether rule 54's boundary should be widened to static-duration pointer objects and what cross-function write account is required. |
| `LIBCURL-CONTRACTS-TWO-HOMES` | Decide the single owner for libcurl's six contracts (e.g., `libcurl install` emits providers/quirin-provider-libcurl, or the plugin checker checks that crate directly). |
| `OPENSSL-UNDOCUMENTED-CALLEES` | Decide whether to admit pinned OpenSSL 3.5.5 source as contract evidence for these five undocumented/underspecified callees (as done for handshake/free callbacks) or leave them undeclared. |
| `OPENSSL-UNDOCUMENTED-HANDSHAKE-SETTERS` | Decide whether to admit pinned OpenSSL 3.5.5 source as evidence for these three undocumented handshake setters (same source-evidence decision as OPENSSL-UNDOCUMENTED-CALLEES). |
| `AG1-FORMAL-ARRAY-ELEMENTS-RELEASED` | Decide whether to introduce an elements-released summary effect over a formal array and count (applied by callers to their array elements) or keep rule 5k's refusal. |
| `AG2-STATIC-OBJECT-COPY` | Decide whether to widen rule 54/62/77 to read scalar static objects, static pointer objects (with cross-function write accounting), and/or file-scope array decays. |
| `OPENSSL-ALLOCATOR-FREE-HOOK` | Decide whether to model CRYPTO_set_mem_functions as a run-wide callback registration or add a named premise on every allocating/freeing OpenSSL declaration. |
| `K1-CALL-THROUGH-FORMAL-POINTER` | Decide whether to introduce a comparator-class contract on formal function pointers or record that calls through open formal function pointers stay Unknown. |
| `K4-RELEASE-BEFORE-NO-RETURN-SUMMARY` | Decide whether a body with no normal exit may be decided under `Released ∧ no_return` (and what callers read) or remain Unknown. |
| `ONIGMO-END-PROTOCOL` | Decide whether to add a library-end invalidation clause/premise term and consumer for onig_end, or leave it as an observation/undeclared boundary. |
| `ONIGMO-RESULT-SETS` | Decide whether to admit pin-time body-derived result_set clauses on user-crate declarations (starting with quirin-provider-onigmo) or keep C09.4 libc-only. |
| `K6-FILE-SCOPE-RECORD-SCALAR-STORE` | Decide whether to lift rule 12j's automatic-storage boundary for scalar member stores under rule 11h(3)-(4) (value carries no identity). |
| `FB-LEDGER-ADVISORY-LIMITS` | Decide whether to certify bounds for max_chunks_up (with cio_chunk_up_force) and storage.backlog.mem_limit's batch overshoot, or keep them permanently uncertified. |
| `OTEL-NULL-UNPACKED-NO-WRITE-PREMISE` | Decide whether to implement an in-unit transitive protocol-record write summary to check rule 93's no-write premise across callees, or record it as a standing premise. |
| `FB-MBL-APPEND-REGION-IMPORT` | Decide how to handle indeterminate out-parameter reads in route T (options: read LP64 scalars/pointers as marked indeterminate symbols [recommended], add a callee-success premise, or keep the refusal). |
| `RSCM-COMPILER-BUILTINS-PROVIDER` | Decide where compiler builtin facts live: (a) new `quirin-provider-cc-builtins` provider crate (recommended), (b) quirin-provider-libc, or (c) keep builtins in Rust. |
| `W45-FB-BACKLOG-CIO-RESIDENCY-STATE` | Once prerequisites land, decide whether ChunkIO residency state enters the resource projection (as a state fact with a cio_chunk_is_up branch reader stating 0 => up and join elsewhere). |
| `STD-MODULES-WINDOWS-API-CONTRACTS` | Decide whether to create a Windows API provider crate for the 20 standard-module calls or record that Windows arms stay outside the audit. |
| `FB-PLUGIN-CB-INIT-EXIT-CUSTODY` | Decide what a plugin's cb_exit may do to a context pointer the caller still holds (instance list, flb_*_instance_exit/destroy) before declaring set_context/cb_exit. |

## Matrix & process findings

1. **Missed retirements from landed `integration-amendments.json`:** `SP2-SHIPPED-PROVIDER-PROSE-BAN` (index 1024) and `SP5-GLOBAL-PROSE-PREMISE-BAN` (index 1025) were both marked `"operation": "retire"` in `docs/reports/sp5-global-prose-premise-ban/integration-amendments.json`, and their code/tests/Lean proofs are landed on `d861b75a6`, yet neither was retired from `acceptance_matrix.json`. Both are retired here.
2. **Completed entries never retired:** `OTEL-PROTO-PHASE-B` (1111) stated its sole remaining discharge was the landing measurement of `OTEL-PROTO-NULL-CONDITIONAL-READING` (completed at `integrate/r43`), `OTEL-PROTO-STALE-PPROFEXTENDED` (1114) was excluded in `protocol-identity.json` by `OTEL-PROTO-PHASE-B1`, and both `LIBCURL-VERSION-TEST-SYSTEM-HEADER` (998) and `LIBCURL-USER-CRATE-VERSIONS-UNREADABLE-HEADER` (1004) were fixed by commit `76928689d`.
3. **Within-range duplicates:**
   - `LIBCURL-VERSION-TEST-SYSTEM-HEADER` (998) and `LIBCURL-USER-CRATE-VERSIONS-UNREADABLE-HEADER` (1004): exact duplicates (both discharged by `76928689d`).
   - `GATE-SCOPE-READ-CENSUS-COVERAGE-EDGE` (1094) superseded by `GATE-SCOPE-READ-CENSUS-FLOOR` (1103).
   - `CROSS-UNIT-REPLAY-RELABELS-CALLER-DEPENDENCIES` (928) superseded by `CROSS-UNIT-REPLAY-DEPENDENCY-ATTRIBUTION` (977).
   - `CROSS-UNIT-MEMBER-CLOSURE-SCOPE` (881) superseded by `CROSS-UNIT-MEMBER-NAMED-SCOPE-PER-UNIT` (957).
   - Close overlaps kept separate for safety (integrator may merge): `CHECKPOINT-COMPONENT-SIDECAR` (938) overlaps `CHECKPOINT-COMPOSITION-OMITS-PRODUCTS` (1152); `STATIC-POINTER-OBJECT-READ` (949) is a subset of `AG2-STATIC-OBJECT-COPY` (996).
4. **Cross-range overlaps for the integrator (outside FT-4's range, untouched):**
   - `864:GATE-SLOT-DRAIN-DEFAULTS-REVIEW` (FT-3) is the sibling receipt-review entry to `884:GATE-SLOT-QUEUE-DEFAULTS-REVIEW`, `907:GATE-SLOT-LANE-DEFAULTS-REVIEW`, and `936:GATE-SLOT-BUILD-DRAIN-REVIEW` — all four can be answered in one receipt-review decision.
   - `859:MEMBER-EFFECT-STORES` (FT-3) is the store-half partner of `1055:MEMBER-EFFECT-STORES-CALLER-HALF`.
5. **Stale titles that `amend` cannot rewrite:** `apply_amendments.py` `amend` appends only to `why` and cannot update `title`. Notably, `K2-BUILTIN-BIT-COUNTS` (1071) still has the title *"`__builtin_clz`/`__builtin_ctz` calls stay refused: `LZ4_NbCommonBytes`, `log2_floor`, 2 sole-blocker rows on current; needs a user decision"* even though the user decision was made and `log2_floor`, `find_lsb_set_non_zero{,64}`, and `LZ4_NbCommonBytes` were all discharged across three subsequent cards (only `snappy.c::find_match_length` and secondary guard forms remain in `why`).

## Records & implementation summary

- **What changed, file by file:**
  - `docs/reports/ft-4-followup-triage/triage.json` — machine-readable triage of all 290 entries (indices 879–1168).
  - `docs/reports/ft-4-followup-triage/integration-amendments.json` — `quirin-amendments/2` ledger with 9 `retire` and 8 `amend` operations.
  - `docs/reports/ft-4-followup-triage/README.md` — this report.
  - `docs/reports/INDEX.md` (and `docs/reports/README.md` if updated by `build_docs_index.py`) — regenerated report index.
- **Theorems added / Rust binding:** none (records-only triage card; no changes under `crates/`, `compiler/`, `proof/`, `providers/`, or `docs/STATUS.md`).
- **What stays open:** 241 `ACTIONABLE`, 29 `USER-GATED`, 8 `STALE-WORDING` (amended, still open), and 3 `BOUNDARY` entries in indices 879–1168.
- **Files likely to conflict on merge:** `docs/reports/INDEX.md` (generated; resolve by rerunning `python3 scripts/build_docs_index.py`).

## Validation gate table

| Command | Exit | Notes |
|---|---:|---|
| `python3 scripts/apply_amendments.py docs/reports/ft-4-followup-triage/integration-amendments.json --check` | 0 | Valid `quirin-amendments/2`; 9 retires, 8 amends applicable to `d861b75a6` |
| `python3 scripts/check_report_hygiene.py` | 0 | Verified after report creation |
| `python3 scripts/build_docs_index.py --check` | 0 | Verified after index regeneration |
