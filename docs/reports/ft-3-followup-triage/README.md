# FT-3: Follow-up triage (indices 586–878)

## Increment paragraph

**FT-3 (follow-up triage, indices 586–878).** Records-only triage of the 293 `named_followups` entries from `W48-QRLIB-WINDOWS-RUN` (index 586) through `CXX-C-ABI-BRIDGES` (index 878) on base `d861b75a6` against current code, tests, rules, providers, and reports: 5 DISCHARGED, 3 SUPERSEDED, 1 STALE-WORDING, 264 ACTIONABLE (93 S, 121 M, 50 L), 18 USER-GATED, and 2 BOUNDARY. Retires 8 entries (5 discharged: `G-TYPED-AST-INDEX-DEPTH-LIMIT`, `GATE-SCOPED-RUN-UNEXERCISED`, `CARD-BRIEF-AMENDMENTS-SHAPE`, `CONTRIBUTION-LEDGERS-REGISTRY-BINDING`, `CONTRIBUTION-LEDGER-RULE-36`; 3 superseded: `PREPASS-CLOCK-DEPENDENT-KEY`, `MEASURE-CORPUS-SIDE-CWD-IN-BUILD-IDENTITY`, `PROVIDER-TESTS-BOUNDS-VIEW-PIN-STALE`) and amends 1 stale wording (`W48-QRLIB-CLI-CONTRACTS`, where commit `bb270fd11` already wired `--contracts` into `quirin check`/`emit` leaving only the CLI test open). No code, test, proof, provider, or `docs/STATUS.md` change; report and machine-readable `triage.json` under `docs/reports/ft-3-followup-triage/`.

## Scope and self-check

- **Base**: `d861b75a6` (`docs/reviews/r0_3/acceptance_matrix.json`, 1,169 `named_followups` total).
- **Owned range**: indices **586–878** (0-based, file order), **293 entries**.
- **Boundary check**: first id `W48-QRLIB-WINDOWS-RUN` (586), last id `CXX-C-ABI-BRIDGES` (878).
- **Self-check**: `triage.json` holds exactly **293** objects; the ordered list of `id` fields in `triage.json` is byte-for-byte identical to `[e["id"] for e in named_followups[586:879]]` (0 missing, 0 extra, 0 duplicates).
- **Scope limit**: records-only card; no code, test, proof, provider, or `docs/STATUS.md` edits. No theorems added; no Rust binding added.

## Counts per class

| Class | Count | Amendment action |
|---|---:|---|
| `DISCHARGED` | 5 | `retire` in `integration-amendments.json` |
| `SUPERSEDED` | 3 | `retire` in `integration-amendments.json` |
| `STALE-WORDING` | 1 | `amend` in `integration-amendments.json` |
| `ACTIONABLE` | 264 | kept open; ranked below |
| `USER-GATED` | 18 | kept open; decision quoted below |
| `BOUNDARY` | 2 | kept as is |
| **Total** | **293** | **8 retires, 1 amend** |

Actionable effort breakdown: **S** = 93, **M** = 121, **L** = 50.

Actionable area breakdown: `gateway` = 163, `tooling` = 45, `providers/contracts` = 26, `runtime` = 9, `CI` = 8, `proof` = 7, `frontend` = 4, `docs` = 2.

## Discharged, superseded, and stale-wording entries (amendments)

| Id | Class | Op | One-step verifiable evidence |
|---|---|---|---|
| `W48-QRLIB-CLI-CONTRACTS` | `STALE-WORDING` | `amend` | Commit bb270fd11 added `--contracts` to `quirin check` and `quirin emit` in crates/qcorec/src/main.rs:85-93,267-271 using `qrlib::contracts(&contract_paths)` identically to `build`; only the CLI test in crates/qcorec/tests/ remains open. |
| `G-TYPED-AST-INDEX-DEPTH-LIMIT` | `DISCHARGED` | `retire` | Card RDHTTP-HEADER-SUMMARY-GAP (docs/reports/archive/language-and-tooling/rdhttp-header-summary-gap/README.md, gateway rules 13o/13p, QCore.DeepUnitAst) wired `crates/qcore-c-gateway/src/deep_unit_ast.rs::from_reader` (`ADMITTED_DEPTH = 256` on a dedicated stack) into `crates/qcore-c-gateway/src/typed_access_path.rs:648`, decoding `rdhttp.c` (224 levels) and attributing every moving corpus function. |
| `GATE-SCOPED-RUN-UNEXERCISED` | `DISCHARGED` | `retire` | Multiple cards have since landed on `scripts/gate_scope.py` in `mode: scoped` with `scripts/gate_lean.py` under slots and published receipts, e.g. `docs/reports/pr2-ct16-loans/README.md:195-204` (`mode: scoped`, 9/9 steps exit 0, `gate_lean.py` 2 scoped Lean audits under `slots/lean.json`, `run_test_binaries.py` 17 scoped targets / 121 passed under `slots/rust-suite.json`). |
| `PREPASS-CLOCK-DEPENDENT-KEY` | `SUPERSEDED` | `retire` | Fully superseded by `LIFETIME-SOURCE-IDENTITY-TIME-MACROS` (index 799), which tracks the exact same `lib/monkey/mk_bin/monkey.c` `__DATE__`/`__TIME__` clock-dependent key in `qcore_c_gateway::loop_lifetime_source::read_unit` with a stricter discharge (in-analyzer fix + unit test preprocessing twice). |
| `CARD-BRIEF-AMENDMENTS-SHAPE` | `DISCHARGED` | `retire` | `docs/agents/operations.md:111-113` ('Card briefs and delegation') requires `integration-amendments.json` in schema `quirin-amendments/2` with `python3 scripts/apply_amendments.py <file> --check` exiting 0, and dozens of landed cards validate and apply without `--legacy` (e.g. `docs/reports/status-regrowth-by-prepend/integration-amendments.json`, `docs/reports/test-arch-1-adversarial-corpus/integration-amendments.json`). |
| `CONTRIBUTION-LEDGERS-REGISTRY-BINDING` | `DISCHARGED` | `retire` | `crates/gateway-rules/registry.toml` exists with `[[rule]]` `id` rows in consultation order; `scripts/contribution_ledgers.py:386` (`registry_ids`) reads it; `scripts/tests/test_contribution_ledgers.py:366` (`RealRepository::test_committed_ledgers_check_and_are_consistent`) validates the real repository's registry and `contract/contributions/{33,34,35,36,37}/`. |
| `CONTRIBUTION-LEDGER-RULE-36` | `DISCHARGED` | `retire` | Card `RULE36-PILOT` (`docs/reports/rule36-pilot/README.md`) migrated rule 36 (`crates/gateway-rules/rule-36-exact-formal-return`), measured `--rules-off 36` on the three live profiles, and committed `contract/contributions/36/{eight-home,fluent-bit-system,fluent-bit-tail-pause}.json` (checked by `scripts/tests/test_contribution_ledgers.py::RealRepository`). |
| `MEASURE-CORPUS-SIDE-CWD-IN-BUILD-IDENTITY` | `SUPERSEDED` | `retire` | Fully superseded by `PINNED-ROWS-BIND-WORKING-DIRECTORY` (index 872), which tracks both `projection.rs::hypothesis_context` and `boolean_source.rs`, and records the `MEASURE-CONTRACT-ONLY-SIDE-WIRING` `<mount root>/work` fix for `rev:` sides while keeping checkout/binary sides open. |
| `PROVIDER-TESTS-BOUNDS-VIEW-PIN-STALE` | `SUPERSEDED` | `retire` | The stale literal table was already updated at `providers/tests/test_contract_load_path.py:774-783` (now includes `qcore-provider-libevent: ["monkey/result_range.qv"]` and `fluent_bit/result_range.qv`); the remaining discharge ('put providers/tests into a gate step') is fully covered by `PROVIDER-PYTHON-TESTS-UNGATED` (index 787). |

## Suggested batches of five (top S and M actionable entries)

Ordered by value tier (soundness gaps, verdict movers, and cross-card unblockers first), then effort (`S` before `M`), then zero-dependency items first.

### Batch 1

- **`CG21-NORETURN-TYPED-ACTUAL-STATEMENTS`** (`S`, `gateway`): Consult rule 11o's path-end hook for declared no-return call statements regardless of which route admitted their actuals, with controls and corpus measurement.
- **`RETENTION-UNDECIDED-PENDING`** (`S`, `gateway`): Add a `retention-undecided` held-call reason code in `qcore_schemas::reason`, classify it as Pending in `legacy_verdict.rs`, and wire `review_holds` reporting.
- **`ABI-DUPLICATE-TYPEDEF-READING`** (`S`, `gateway`): Compose duplicate typedefs of one name when their resolved readings agree (still refusing disagreements and shadowing) and re-measure `rd_kafka_error_new_v` callers.
- **`BORROW-CREATED-INSERTED-CHILD`** (`S`, `gateway`): Extend rule 13a's structural body check to admit a child created and inserted via a rule-12s custody-taking insert, then declare `get_or_create_external_metadata_kvlist`.
- **`UNBOUNDED-DEPTH-AST-READERS`** (`S`, `gateway`): Apply rule 13o's `ADMITTED_DEPTH` (256) bound to `typed_dispatch_census` and `index_extent` (or prove stack cost bounds) and re-measure.

### Batch 2

- **`TOKEN-ROUTE-ELSE-IF-RECURSION-STACK`** (`S`, `gateway`): Measure release-worker overflow depth for `else if` chains and convert the legacy token parser's `else if` loop from recursive to iterative.
- **`CG22-CALLBACK-OPEN-ACTUALS`** (`S`, `gateway`): Add declared null-callback defaults and compatible-function-type BitCast stripping in rule 11p with Lean parity and measure.
- **`NULL-SYSTEM-CONFIGURATION-AMBIGUITY`** (`S`, `gateway`): Key exported null definitions by source identity (file + body digest) and export whenever all configurations' summaries agree, then re-measure system route.
- **`NULL-MEMBER-WHOLE-OBJECT-WRITES`** (`S`, `gateway`): Extend rule 14t's store check to record attributable whole-object writes (as rule 14x does) and size untyped writes.
- **`BORROWED-RESULT-SUMMARY-CONFLICT`** (`S`, `gateway`): Infer borrowed results through member-read + offset in C04.3.2 (or exempt 13a-validated declarations from less-precise W4 conflict) and declare `cio_file_hash`.

### Batch 3

- **`GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS`** (`S`, `gateway`): Consult rule 12h's H-U0 on every admitted statement re-classification (W44, 10y, 11w, elaborated pieces) or decline hidden-place casts, with corpus measurement.
- **`MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED`** (`S`, `gateway`): Record candidate dependencies via `contract_consultation::note_relied` in rule 13w's `apply` and rule 14e's `decide_member` with tests and measurement.
- **`HANDOFF-INVOKER-CONVERTED-RESULT`** (`S`, `gateway`): Make rule 12m's `check_path` refuse any site where `Site::result_converted` is true, with a negative control test and Lean parity.
- **`NULL-MEMBER-COPY-TEST-PATH`** (`S`, `gateway`): Track local-equals-member-path equalities in `null_deref/walk.rs` (invalidated on write/call for non-stable members) with Lean parity beside `QCore.NullMemberScope`.
- **`W48-RETURN-CALL-DECAYED-MEMBER`** (`S`, `gateway`): Extend rule 35's decayed scalar-array member admission to whole-return call actuals with audited Lean, fixture, and BASE/TIP measurement.

### Batch 4

- **`PROVIDER-PYTHON-TESTS-UNGATED`** (`S`, `CI`): Add `python3 -m unittest discover -s providers/tests` and `providers/contracts.py check` to the provider gate in `docs/agents/validation.md` and `scripts/gate_scope.py`.
- **`LIFETIME-SOURCE-IDENTITY-TIME-MACROS`** (`S`, `gateway`): Fix or normalize `__DATE__`/`__TIME__` in `loop_lifetime_source::read_unit` and add a test preprocessing a unit using both macros twice with identical keys.
- **`MEASURE-TOOL-PROCESS-TREE-CANCELLATION`** (`S`, `tooling`): Put spawned plugin/route children in a process group and terminate/reap the whole tree and release slot locks on host cancellation (SIGINT/SIGTERM), with a test.
- **`PIN-CHECK-STAMP-HISTORY`** (`S`, `tooling`): Add `--base <rev>` stamp-monotonicity checking to `pin --check` (or `providers/contracts.py check`) refusing non-increasing stamps on changed entries, with a test.
- **`GATEWAY-RULES-PRODUCTION-SOURCE-SCANS`** (`S`, `tooling`): Update `production_sources()` and any other `crates/*/src` scans to include `crates/gateway-rules/*/src` and assert rule 35's package is scanned.

### Batch 5

- **`MEASURE-BASELINE-ROUTE-SPELLING`** (`S`, `tooling`): Compute route digests from input content digests (or unify `live.json` and `--profile` spellings) and validate baseline compatibility before running any side, with a test.
- **`CELL-PROTOCOL-NONCELL-ACTUAL-REACHES-RECORD`** (`S`, `gateway`): Restrict rule 38c's `operand_protocols` to actuals naming a protocol member with Lean parity, then declare `flb_sched` and `flb_config` protocols and measure.
- **`CELL-PROTOCOL-HOLDING-REACH-NARROWING`** (`S`, `gateway`): Treat any pointer-bearing call as reaching a holding protocol record (forgetting its fact unless a frame clause covers it) and measure row changes.
- **`GATEWAY-TESTS-CROSS-TREE-INCLUDES`** (`S`, `tooling`): Move remaining crate-wide `proof/` and `providers/` text-correspondence checks out of `FULL_CRATES` into a leaf test target and verify scoped probes.
- **`VARIADIC-TAIL-BESIDE-CALLBACK-CLAUSES`** (`S`, `gateway`): Admit variadic tail clauses beside member/synchronous callback invocations in `contract_loader.rs` and `legacy_retained_by.rs` with Lean parity and re-pin `cmt_log_print`/`cio_log_print`.

### Batch 6

- **`NULL-LOOKUP-SOURCE-DEPENDENCY`** (`S`, `gateway`): Record `declared:NAME` dependencies whenever a null candidate source or finding relies on a resource contract, with fixtures and measured dependency diffs.
- **`MEMBER-PREPASS-NOT-TEXTUAL-SKIP`** (`S`, `gateway`): Apply `member_prepass::scoped_cxx`'s non-textual-unit guard to every unit's token skip test with fixtures and Lean parity.
- **`W48-QRLIB-STATIC-REFERENCES`** (`M`, `gateway`): Extend linkage::generate to collect transitive undefined symbols of pulled static archive members and pin defining files or emit named premises.
- **`W48-QRLIB-HEADER-DECLARATIONS`** (`M`, `gateway`): Read each bound function declaration from manifest headers via the ffi_layout typed AST transport and refuse signature mismatches.
- **`CG07-GENERIC-TOKEN-AST-MATCH`** (`M`, `gateway`): Apply route-1/route-2 `_Generic` selection lowering to Clang node tokens during AST node matching with Lean parity and re-measure `rd_kafka_conf_validate_single`.

### Batch 7

- **`CG14-AGGREGATE-VALUE-POSITIONS`** (`M`, `gateway`): Admit custody-free record values and compound literals at borrowed/data call actuals, returns, and conditions under rule 10u/decide_literal with Lean parity.
- **`CG17-FLEXIBLE-EXTENT-UNESTABLISHED`** (`M`, `gateway`): Establish allocation byte sizes at malloc-family acquisitions under C09.1 and feed them into `layout_extents::flexible_extent` with Lean parity.
- **`CG17-CONTAINER-OF-LIST-LOOKUPS`** (`M`, `gateway`): Connect rule 10f foreign-unlink element identities (`P-CRR-MEMBER`) to Clang-typed enclosing `container_of` objects with Lean parity.
- **`CG25-IN-PLACE-RESIDUAL-PAIRS`** (`M`, `providers/contracts`): Add member/formal storage class support for in-place kinds (prioritizing `pthread_mutex_init/destroy` and `pthread_attr_init/destroy`) with Lean parity and provider locks.
- **`W48-POINTER-RETURN-THROUGH-CALL-ACTUAL-ROOT`** (`M`, `gateway`): Add validated read-only callee summary support for pointer-return root premises (covering `rd_list_cnt` and `cJSON_IsString`) with Lean parity.

### Batch 8

- **`RETENTION-SUMMARY-FORWARDING`** (`M`, `gateway`): Forward `retained_by(src, state)` in W4 inferred summaries with summary validation and Lean parity, then re-measure the 7 LZ4 wrappers.
- **`RETAINED-BY-BODY-CHECK`** (`M`, `gateway`): Add structural body-checking for `resource_retained_by` clauses (verifying only the stated pointer is retained and withdrawing contradictions) with Lean parity.
- **`CLASS1-UNDECLARABLE-RETAINERS`** (`M`, `gateway`): Implement retention-beside-disposition for `add_item_to_object` (order 4 of call-boundary-relation-design) and declare `cJSON_ParseWithLengthOpts` with Lean parity.
- **`SLOT-MOVE-FIELD-SLOT`** (`M`, `gateway`): Design and implement a field-slot reallocation clause naming parent+member with alias invalidation and Lean parity, then declare `flb_config_task_map_grow`.
- **`REFCOUNT-PLAIN-COUNTER-DECLARATION`** (`M`, `gateway`): Add a plain-counter clause gated on Clang's non-`rd_refcnt_t` operand type (and reference reading on `rd_refcnt_t`) with Lean parity.

### Batch 9

- **`REFCOUNT-MEMBER-REFERENCE-DROP`** (`M`, `gateway`): Extend member-release / C04.17 rules to reference keeps and drops at member paths (including block-scope macro copies) with Lean parity.
- **`CG22-MSGPACK-PACK-INVOCATIONS`** (`M`, `providers/contracts`): Declare `resource_callback_registry_invoked` for the `msgpack_pack_*` family checked against inline bodies with frame packer holder and measure.
- **`NULL-CLAUSE-COVERAGE`** (`M`, `gateway`): Admit floating/slot parameters in null-only bounds v1 declarations (unblocking cmetrics setters) and add function-pointer null checks at indirect calls.
- **`NULL-TRAVEL-CALLER-REINFERENCE`** (`M`, `gateway`): Run a second null inference pass with exported cross-unit clauses in callers' environments (or count confirmed external actuals as dereferences) and re-measure the 212 rows.
- **`NULL-TRAVELLED-CHECK-TRIAGE`** (`M`, `gateway`): Record per-call path-search evidence during the unit walk or re-run search on travelled checks during the fold and re-measure the 40 candidates.

### Batch 10

- **`NULL-MEMBER-SCOPE-ENTRY-INFERENCE`** (`M`, `gateway`): Infer `nonnull_member_scope` entries in-unit for stable members (analogous to rule 14p) with cross-unit travel and address-actual member paths.
- **`NULL-MEMBER-STABLE-CENSUS`** (`M`, `providers/contracts`): Audit stores at both revisions for the top candidate members and declare/pin the stable ones (or record disqualifying exit stores).
- **`CALLBACK-STORED-IN-FRAME-MAP`** (`M`, `gateway`): Add a rule-13y body check for callbacks stored into a non-escaping frame object and invoked through it with Lean parity, then declare the 3 callees.
- **`FB-EVENT-LOOP-RETENTION-AND-REGISTRATION`** (`M`, `gateway`): Add out-slot linked-record registration and `#id`-to-record resolution for Fluent Bit scheduler timers and collectors with Lean parity.
- **`FB-TEARDOWN-RELEASE-ACTUAL-IDENTITIES`** (`M`, `gateway`): Resolve remaining formal/local/member-read identities at declared Fluent Bit destroyers (starting with `flb_tail_config_create`'s `ctx` local) and re-measure system/slice.

## All ACTIONABLE entries (ranked)

Total: **264** entries. Ranked by value tier (1 = verdict/soundness/unblocker, 2 = precision/coverage/reliability, 3 = low-impact/0-corpus/cleanup), then effort (`S` < `M` < `L`), then dependency count.

| Rank | Id | Tier | Effort | Area | Depends on | Concrete next step |
|---:|---|---:|---|---|---|---|
| 1 | `CG21-NORETURN-TYPED-ACTUAL-STATEMENTS` | 1 | S | `gateway` | — | Consult rule 11o's path-end hook for declared no-return call statements regardless of which route admitted their actuals, with controls and corpus measurement. |
| 2 | `RETENTION-UNDECIDED-PENDING` | 1 | S | `gateway` | — | Add a `retention-undecided` held-call reason code in `qcore_schemas::reason`, classify it as Pending in `legacy_verdict.rs`, and wire `review_holds` reporting. |
| 3 | `ABI-DUPLICATE-TYPEDEF-READING` | 1 | S | `gateway` | — | Compose duplicate typedefs of one name when their resolved readings agree (still refusing disagreements and shadowing) and re-measure `rd_kafka_error_new_v` callers. |
| 4 | `BORROW-CREATED-INSERTED-CHILD` | 1 | S | `gateway` | — | Extend rule 13a's structural body check to admit a child created and inserted via a rule-12s custody-taking insert, then declare `get_or_create_external_metadata_kvlist`. |
| 5 | `UNBOUNDED-DEPTH-AST-READERS` | 1 | S | `gateway` | — | Apply rule 13o's `ADMITTED_DEPTH` (256) bound to `typed_dispatch_census` and `index_extent` (or prove stack cost bounds) and re-measure. |
| 6 | `TOKEN-ROUTE-ELSE-IF-RECURSION-STACK` | 1 | S | `gateway` | — | Measure release-worker overflow depth for `else if` chains and convert the legacy token parser's `else if` loop from recursive to iterative. |
| 7 | `CG22-CALLBACK-OPEN-ACTUALS` | 1 | S | `gateway` | — | Add declared null-callback defaults and compatible-function-type BitCast stripping in rule 11p with Lean parity and measure. |
| 8 | `NULL-SYSTEM-CONFIGURATION-AMBIGUITY` | 1 | S | `gateway` | — | Key exported null definitions by source identity (file + body digest) and export whenever all configurations' summaries agree, then re-measure system route. |
| 9 | `NULL-MEMBER-WHOLE-OBJECT-WRITES` | 1 | S | `gateway` | — | Extend rule 14t's store check to record attributable whole-object writes (as rule 14x does) and size untyped writes. |
| 10 | `BORROWED-RESULT-SUMMARY-CONFLICT` | 1 | S | `gateway` | — | Infer borrowed results through member-read + offset in C04.3.2 (or exempt 13a-validated declarations from less-precise W4 conflict) and declare `cio_file_hash`. |
| 11 | `GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS` | 1 | S | `gateway` | — | Consult rule 12h's H-U0 on every admitted statement re-classification (W44, 10y, 11w, elaborated pieces) or decline hidden-place casts, with corpus measurement. |
| 12 | `MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED` | 1 | S | `gateway` | — | Record candidate dependencies via `contract_consultation::note_relied` in rule 13w's `apply` and rule 14e's `decide_member` with tests and measurement. |
| 13 | `HANDOFF-INVOKER-CONVERTED-RESULT` | 1 | S | `gateway` | — | Make rule 12m's `check_path` refuse any site where `Site::result_converted` is true, with a negative control test and Lean parity. |
| 14 | `NULL-MEMBER-COPY-TEST-PATH` | 1 | S | `gateway` | — | Track local-equals-member-path equalities in `null_deref/walk.rs` (invalidated on write/call for non-stable members) with Lean parity beside `QCore.NullMemberScope`. |
| 15 | `W48-RETURN-CALL-DECAYED-MEMBER` | 1 | S | `gateway` | — | Extend rule 35's decayed scalar-array member admission to whole-return call actuals with audited Lean, fixture, and BASE/TIP measurement. |
| 16 | `PROVIDER-PYTHON-TESTS-UNGATED` | 1 | S | `CI` | — | Add `python3 -m unittest discover -s providers/tests` and `providers/contracts.py check` to the provider gate in `docs/agents/validation.md` and `scripts/gate_scope.py`. |
| 17 | `LIFETIME-SOURCE-IDENTITY-TIME-MACROS` | 1 | S | `gateway` | — | Fix or normalize `__DATE__`/`__TIME__` in `loop_lifetime_source::read_unit` and add a test preprocessing a unit using both macros twice with identical keys. |
| 18 | `MEASURE-TOOL-PROCESS-TREE-CANCELLATION` | 1 | S | `tooling` | — | Put spawned plugin/route children in a process group and terminate/reap the whole tree and release slot locks on host cancellation (SIGINT/SIGTERM), with a test. |
| 19 | `PIN-CHECK-STAMP-HISTORY` | 1 | S | `tooling` | — | Add `--base <rev>` stamp-monotonicity checking to `pin --check` (or `providers/contracts.py check`) refusing non-increasing stamps on changed entries, with a test. |
| 20 | `GATEWAY-RULES-PRODUCTION-SOURCE-SCANS` | 1 | S | `tooling` | — | Update `production_sources()` and any other `crates/*/src` scans to include `crates/gateway-rules/*/src` and assert rule 35's package is scanned. |
| 21 | `MEASURE-BASELINE-ROUTE-SPELLING` | 1 | S | `tooling` | — | Compute route digests from input content digests (or unify `live.json` and `--profile` spellings) and validate baseline compatibility before running any side, with a test. |
| 22 | `CELL-PROTOCOL-NONCELL-ACTUAL-REACHES-RECORD` | 1 | S | `gateway` | — | Restrict rule 38c's `operand_protocols` to actuals naming a protocol member with Lean parity, then declare `flb_sched` and `flb_config` protocols and measure. |
| 23 | `CELL-PROTOCOL-HOLDING-REACH-NARROWING` | 1 | S | `gateway` | — | Treat any pointer-bearing call as reaching a holding protocol record (forgetting its fact unless a frame clause covers it) and measure row changes. |
| 24 | `GATEWAY-TESTS-CROSS-TREE-INCLUDES` | 1 | S | `tooling` | — | Move remaining crate-wide `proof/` and `providers/` text-correspondence checks out of `FULL_CRATES` into a leaf test target and verify scoped probes. |
| 25 | `VARIADIC-TAIL-BESIDE-CALLBACK-CLAUSES` | 1 | S | `gateway` | — | Admit variadic tail clauses beside member/synchronous callback invocations in `contract_loader.rs` and `legacy_retained_by.rs` with Lean parity and re-pin `cmt_log_print`/`cio_log_print`. |
| 26 | `NULL-LOOKUP-SOURCE-DEPENDENCY` | 1 | S | `gateway` | — | Record `declared:NAME` dependencies whenever a null candidate source or finding relies on a resource contract, with fixtures and measured dependency diffs. |
| 27 | `MEMBER-PREPASS-NOT-TEXTUAL-SKIP` | 1 | S | `gateway` | — | Apply `member_prepass::scoped_cxx`'s non-textual-unit guard to every unit's token skip test with fixtures and Lean parity. |
| 28 | `W48-QRLIB-STATIC-REFERENCES` | 1 | M | `gateway` | — | Extend linkage::generate to collect transitive undefined symbols of pulled static archive members and pin defining files or emit named premises. |
| 29 | `W48-QRLIB-HEADER-DECLARATIONS` | 1 | M | `gateway` | — | Read each bound function declaration from manifest headers via the ffi_layout typed AST transport and refuse signature mismatches. |
| 30 | `CG07-GENERIC-TOKEN-AST-MATCH` | 1 | M | `gateway` | — | Apply route-1/route-2 `_Generic` selection lowering to Clang node tokens during AST node matching with Lean parity and re-measure `rd_kafka_conf_validate_single`. |
| 31 | `CG14-AGGREGATE-VALUE-POSITIONS` | 1 | M | `gateway` | — | Admit custody-free record values and compound literals at borrowed/data call actuals, returns, and conditions under rule 10u/decide_literal with Lean parity. |
| 32 | `CG17-FLEXIBLE-EXTENT-UNESTABLISHED` | 1 | M | `gateway` | — | Establish allocation byte sizes at malloc-family acquisitions under C09.1 and feed them into `layout_extents::flexible_extent` with Lean parity. |
| 33 | `CG17-CONTAINER-OF-LIST-LOOKUPS` | 1 | M | `gateway` | — | Connect rule 10f foreign-unlink element identities (`P-CRR-MEMBER`) to Clang-typed enclosing `container_of` objects with Lean parity. |
| 34 | `CG25-IN-PLACE-RESIDUAL-PAIRS` | 1 | M | `providers/contracts` | — | Add member/formal storage class support for in-place kinds (prioritizing `pthread_mutex_init/destroy` and `pthread_attr_init/destroy`) with Lean parity and provider locks. |
| 35 | `W48-POINTER-RETURN-THROUGH-CALL-ACTUAL-ROOT` | 1 | M | `gateway` | — | Add validated read-only callee summary support for pointer-return root premises (covering `rd_list_cnt` and `cJSON_IsString`) with Lean parity. |
| 36 | `RETENTION-SUMMARY-FORWARDING` | 1 | M | `gateway` | — | Forward `retained_by(src, state)` in W4 inferred summaries with summary validation and Lean parity, then re-measure the 7 LZ4 wrappers. |
| 37 | `RETAINED-BY-BODY-CHECK` | 1 | M | `gateway` | — | Add structural body-checking for `resource_retained_by` clauses (verifying only the stated pointer is retained and withdrawing contradictions) with Lean parity. |
| 38 | `CLASS1-UNDECLARABLE-RETAINERS` | 1 | M | `gateway` | — | Implement retention-beside-disposition for `add_item_to_object` (order 4 of call-boundary-relation-design) and declare `cJSON_ParseWithLengthOpts` with Lean parity. |
| 39 | `SLOT-MOVE-FIELD-SLOT` | 1 | M | `gateway` | — | Design and implement a field-slot reallocation clause naming parent+member with alias invalidation and Lean parity, then declare `flb_config_task_map_grow`. |
| 40 | `REFCOUNT-PLAIN-COUNTER-DECLARATION` | 1 | M | `gateway` | — | Add a plain-counter clause gated on Clang's non-`rd_refcnt_t` operand type (and reference reading on `rd_refcnt_t`) with Lean parity. |
| 41 | `REFCOUNT-MEMBER-REFERENCE-DROP` | 1 | M | `gateway` | — | Extend member-release / C04.17 rules to reference keeps and drops at member paths (including block-scope macro copies) with Lean parity. |
| 42 | `CG22-MSGPACK-PACK-INVOCATIONS` | 1 | M | `providers/contracts` | — | Declare `resource_callback_registry_invoked` for the `msgpack_pack_*` family checked against inline bodies with frame packer holder and measure. |
| 43 | `NULL-CLAUSE-COVERAGE` | 1 | M | `gateway` | — | Admit floating/slot parameters in null-only bounds v1 declarations (unblocking cmetrics setters) and add function-pointer null checks at indirect calls. |
| 44 | `NULL-TRAVEL-CALLER-REINFERENCE` | 1 | M | `gateway` | — | Run a second null inference pass with exported cross-unit clauses in callers' environments (or count confirmed external actuals as dereferences) and re-measure the 212 rows. |
| 45 | `NULL-TRAVELLED-CHECK-TRIAGE` | 1 | M | `gateway` | — | Record per-call path-search evidence during the unit walk or re-run search on travelled checks during the fold and re-measure the 40 candidates. |
| 46 | `NULL-MEMBER-SCOPE-ENTRY-INFERENCE` | 1 | M | `gateway` | — | Infer `nonnull_member_scope` entries in-unit for stable members (analogous to rule 14p) with cross-unit travel and address-actual member paths. |
| 47 | `NULL-MEMBER-STABLE-CENSUS` | 1 | M | `providers/contracts` | — | Audit stores at both revisions for the top candidate members and declare/pin the stable ones (or record disqualifying exit stores). |
| 48 | `CALLBACK-STORED-IN-FRAME-MAP` | 1 | M | `gateway` | — | Add a rule-13y body check for callbacks stored into a non-escaping frame object and invoked through it with Lean parity, then declare the 3 callees. |
| 49 | `FB-EVENT-LOOP-RETENTION-AND-REGISTRATION` | 1 | M | `gateway` | — | Add out-slot linked-record registration and `#id`-to-record resolution for Fluent Bit scheduler timers and collectors with Lean parity. |
| 50 | `FB-TEARDOWN-RELEASE-ACTUAL-IDENTITIES` | 1 | M | `gateway` | — | Resolve remaining formal/local/member-read identities at declared Fluent Bit destroyers (starting with `flb_tail_config_create`'s `ctx` local) and re-measure system/slice. |
| 51 | `RETENTION-PATH-LOOP-DESTROY-ADMISSION` | 1 | M | `gateway` | — | Admit `mk_event_loop_destroy` at a member path as ending that path's retention records (preserving member custody refusal) bound to `Event::Destroy` in Lean. |
| 52 | `SCHED-CLEANUP-CALLER-DRAIN` | 1 | M | `gateway` | — | Add a checked container-drain summary effect (forgetting published sites in the caller's list) with schema, audited Lean, and measurement on both callers. |
| 53 | `SCHED-CLEANUP-NULL-TRAVERSAL` | 1 | M | `gateway` | — | Add a checked circular-list successor reading (or named null premise) and non-NULL borrowed-chain reading with Lean parity and measure null projection. |
| 54 | `ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS` | 1 | M | `gateway` | — | Pass an obligation frame handle into spawned worker threads and add bounded multi-hop cross-unit replay with tests. |
| 55 | `CELL-GUARD-RESULT-RANGE-CORPUS-MONKEY-IDENTITY` | 1 | M | `providers/contracts` | — | Key pin-derived ranges and written sets to the build configuration/tree they were derived from (holding them for mismatched standalone Monkey units) and re-measure corpus. |
| 56 | `FLB-PIPE-CREATE-CELL-DECLARATION` | 1 | M | `gateway` | — | Add per-element slot place syntax (`pipefd[0]`, `pipefd[1]`) in G05d and declare `flb_pipe_create`/`flb_pipe_destroy` cells with Lean parity and measurement. |
| 57 | `CFL-RESULT-NULLNESS-HANDOFF` | 1 | M | `gateway` | — | Add pointer-result NULL/non-NULL dispositions (mirroring C04.13 integer classes) with gateway and Lean parity, then declare both `cfl_variant_create_from_*` functions. |
| 58 | `MPACK-STRUCT-RESULT-BY-VALUE` | 1 | M | `gateway` | — | Add a custody-free by-value aggregate result projection in C04.1 with ABI check and Lean parity, then declare `mpack_read_tag` and `mpack_peek_tag`. |
| 59 | `MEMBER-CUSTODY-THROUGH-FORMAL-PARENT` | 1 | M | `gateway` | — | Run `member-access-projection/scripts/run_current_census.py` and extend member-effect summaries to formal-array element releases (`*_destroy_array`) with Lean parity. |
| 60 | `GATE-READ-CENSUS-REFRESH` | 1 | M | `tooling` | — | Re-run `scripts/gate_read_census.py` on current main (including reverse-dependency widening and lock readers) and establish a refresh cadence or per-card tracer check. |
| 61 | `BODY-SUMMARY-SAME-UNIT-EFFECTS` | 1 | M | `gateway` | — | Run a two-unit `QCORE_TYPED_PATH_PARITY` probe to confirm refusal causes, then add W4 summary support for borrowed derived result + scalar out store with Lean parity. |
| 62 | `PINNED-CHECKPOINT-PEAK-MEMORY` | 1 | M | `tooling` | — | Drop stage-1 in-memory group records once written (reloading only on import-stage refusal) and measure peak RSS <= 11 GiB. |
| 63 | `PINNED-ROWS-BIND-WORKING-DIRECTORY` | 1 | M | `tooling` | — | Bind `hypothesis_context.build_identity` and `boolean_source.rs` to the unit's compile record instead of `std::env::current_dir()` and deliberately re-pin baselines. |
| 64 | `MEMBER-PREPASS-ASSEMBLY-UNITS` | 1 | M | `gateway` | — | Add an evidenced external-symbol/entry-point reading for assembly units (or open every member fail-closed for every assembly unit) with Lean parity and all-route measurement. |
| 65 | `DETACH-RESULT-WRAPPER-COMPOSITION` | 1 | M | `gateway` | `DETACH-LOOKUP-MEMBERSHIP` | Transport Removed identity through the 4 object detach/delete wrappers once `DETACH-LOOKUP-MEMBERSHIP` supplies a checked keyed-lookup frame. |
| 66 | `MEMBER-EFFECT-STORES` | 1 | M | `gateway` | `MEMBER-EFFECT-STORES-CALLER-HALF` | Implement the caller half (`MEMBER-EFFECT-STORES-CALLER-HALF`) so `flb_event_chunk_update` and rule-38k hand-off stores apply at call sites, then re-measure. |
| 67 | `CG22-OPEN-INDIRECT-CALLS` | 1 | L | `gateway` | — | Add closed-configuration premises for vtable members, interprocedural candidate sets for formals, and signature-preserving cast-local resolution with Lean parity. |
| 68 | `SUP01-C03-CENSUS-INERTNESS-PROOF` | 1 | L | `proof` | — | Port `QCore.NeutralFrameCensus` onto `legacy_census.rs` with shared vectors and register in `Audit*.lean`. |
| 69 | `W48-BOTTOM-UP-RESIDUAL-PLAN` | 1 | L | `gateway` | — | Execute next bottom-up callee closure wave over top sole-blocking callees (logger, scheduler, string-keyed membership, richer summaries) with Lean parity. |
| 70 | `CG22-REGISTRY-OUTSIDE-THE-FRAME` | 1 | L | `gateway` | — | Add caller-object registration preconditions (summary or type-level invariant) checked against `callback_trace` with Lean parity. |
| 71 | `NULL-MEMBER-EXIT-STORE-OBJECT-IDENTITY` | 1 | L | `gateway` | — | Develop an object-identity ownership/linked-node reading proving exit resets cannot target a live scoped object, with Lean parity. |
| 72 | `DETACH-LOOKUP-MEMBERSHIP` | 1 | L | `gateway` | — | Build a checked keyed-lookup frame for `get_object_item` (closing its 2 loop conditions and 2 cursors) and non-literal index support with Lean parity. |
| 73 | `PREMISE-FLOW-PRODUCTION-DISCHARGE` | 1 | L | `gateway` | — | Select one bounded production declaration/predicate family and implement a total-or-reject checked semantic consumer with 9-coordinate evidence and Lean parity. |
| 74 | `CMT-MAP-OPTS-CONTRACT-ADOPTION` | 1 | L | `gateway` | — | Build generic checked consumers with audited Rust/Lean for CMetrics map/opts/setter declared-model effects and adopt with reviewed pins. |
| 75 | `DECLARED-NAMES-RESOURCE-V1-PROJECTIONS` | 1 | L | `providers/contracts` | — | Author truthful resource-v1 declarations from bodies at all 3 revisions for top-ranked callees (`rd_kafka_broker_destroy_final`, `rd_kafka_op_throttle_time`, Monkey wrappers), pin, and measure. |
| 76 | `CG10-BOUND-ROOT-PATH-REFUSED` | 1 | L | `gateway` | `W48-BOTTOM-UP-RESIDUAL-PLAN` | Advance P4 callee closure or implement a per-root bound-root premise with alias proof and Lean parity, then re-measure K6. |
| 77 | `CG16-BOUNDS-POINTER-EXTENTS` | 1 | L | `providers/contracts` | `CG16-BOUNDS-CONTRACT-TRANSPORT` | Author reviewed bounds declarations and validated in-unit bounds summaries for external/parameter/member extents and re-measure. |
| 78 | `CG10-INDIRECT-ACCESS-SOLE-RESIDUALS` | 1 | L | `gateway` | `W48-BOTTOM-UP-RESIDUAL-PLAN` | Work down remaining top sole-blocked indirect-access families (uncontracted callees, pointer stores, custody positions) with Lean parity. |
| 79 | `CG22-CALLBACK-CANDIDATE-CONTRACTS` | 1 | L | `gateway` | `W48-BOTTOM-UP-RESIDUAL-PLAN` | Work bottom-up through the 41 Unknown callback candidates (starting with `rd_kafka_group_member_cmp` and decoder leaves) and re-measure. |
| 80 | `FB-EVENT-LOOP-CROSS-FUNCTION-LIFETIME` | 1 | L | `gateway` | `CELL-PROTOCOL-NONCELL-ACTUAL-REACHES-RECORD` | Close `flb_config`'s per-end protocol (`CELL-PROTOCOL-NONCELL-ACTUAL-REACHES-RECORD`) and threaded teardown correlation with Lean parity. |
| 81 | `S3-PREPASS-UNREAD-GRAPH-ISOLATION` | 1 | L | `tooling` | `MEMBER-SCOPE-RECHECK-RAW-TEXT` | Make the 34 ungenerated units readable (or prove noninterference with include/layout/alias evidence) so S3 pre-pass no longer opens unrelated closures like `rko_op_cb`. |
| 82 | `MEASURE-INCREMENTAL-BASELINE-COMPOSITION` | 1 | L | `tooling` | `PINNED-ROWS-BIND-WORKING-DIRECTORY` | Complete `PINNED-RUN-IDENTITY-PIN-EVALUATION` and `GATEWAY-WHOLE-TABLE-READS` so `--reuse-contract-only` skips unchanged corpus groups and verify equality with full runs. |
| 83 | `W48-QRLIB-WINDOWS-RUN` | 2 | S | `CI` | — | Inspect a green windows-2022 msvc-core CI log on main, record the chosen ntdll.dll function and exit status, or fix any failure. |
| 84 | `W48-QRLIB-LONG-SPELLING` | 2 | S | `frontend` | — | Add a target-projected `c_long`/`c_ulong` spelling to contract and .qrlib vocabularies and link `lrint` on Linux and macOS. |
| 85 | `W48-QRLIB-MACOS-CI-RUN` | 2 | S | `CI` | — | Read the first green GitHub-hosted `macos-15` CI run on main and record its SDK slice/results, or fix any refusal. |
| 86 | `CG20-NUMERIC-CORPUS-CENSUS` | 2 | S | `tooling` | — | Run `c_numeric_obligations::analyze_numeric_obligations` across the corpus arbiter's units and publish Safe/Unknown/fault counts beside custody figures. |
| 87 | `CG22-DESIGNATOR-ACTUAL-ELABORATION` | 2 | S | `gateway` | — | Classify `FunctionToPointerDecay` designator actuals as identity-free values and builtins through CG21's boundary in `elaboration.rs`. |
| 88 | `TIP-NOTICE-ROUTES-UNDRIVEN` | 2 | S | `tooling` | — | Add integration tests driving tip notices and sidecar `tip_notices` on `current`, configured, and checkpoint-composed routes. |
| 89 | `TIP-REPOSITORY-HOST-LOCATION` | 2 | S | `CI` | — | Configure `QUIRIN_TIP_REPOSITORIES=monkey=PATH` in CI/host docs or re-pin `monkey/vhost_set.qv` to a released Monkey revision with `--untrack-tip`. |
| 90 | `GAPO-ROUTE-ORDER-FINDINGS` | 2 | S | `gateway` | — | Clean up the three route-order discrepancies (or document each as intended in `docs/agents/gateway.md`) with a byte-identity run. |
| 91 | `RELATIONAL-BODY-CHECK-EXACT-NULLABILITY` | 2 | S | `gateway` | — | Align rule 11r(5) and `QCore.RelationalPost.check` with C04.1's duty-refinement nullability comparison and re-measure. |
| 92 | `ABI-ENUM-UNIT-FRONTEND-FLAGS` | 2 | S | `gateway` | — | Pass CG30's `CTargetIdentity` flags to the rule-12u enumeration probe or refuse enumeration readings when a unit carries target-altering flags. |
| 93 | `REFCOUNT-DROP-OWN-BODY-TRANSFER` | 2 | S | `gateway` | — | Analyze a declared reference-drop's own body with its formal bound to one held reference of the caller's object, with Lean parity. |
| 94 | `CORPUS-DISPATCH-BY-SOURCE-SIZE` | 2 | S | `tooling` | — | Weight pinned-route dispatch by preprocessed/cached cost (or pin known heavy units first) and verify shorter corpus wall time with byte-identical outputs. |
| 95 | `ELABORATION-NODE-PER-HOOK-WALKS` | 2 | S | `gateway` | — | Cache `elaboration_node` walk answers per statement across hooks (keyed by predicate, line, tokens) and verify byte-identical outputs on all three routes. |
| 96 | `NULL-RESULT-BODY-UNPROVED` | 2 | S | `gateway` | — | Follow dominating dereferences inside called inline helpers (or atomic refcount ops) in the null walk and re-measure `rd_kafka_topic_keep` standing. |
| 97 | `ROUTE-TABLE-CLOSURE-GENERAL-RULE-UNDRIVEN` | 2 | S | `proof` | — | Prove or test that every parser-lifted closure satisfies `source_tasks::has_source_tasks` (documenting rows 7–21 unreachable by construction), or add a fixture reaching it. |
| 98 | `GAPO-DECLINED-PROBE-CONSULTATIONS` | 2 | S | `gateway` | — | Wrap each classification probe in a rollback-able consultation scope dropped on decline (or record over-approximation policy) and measure shrunk dependency sets. |
| 99 | `HOST-PRE-SPAWN-PROTOCOL-RECORD-NAMES-LIMITS` | 2 | S | `runtime` | — | Validate timeout clock range in `enforced_limits` and classify pre-spawn failures distinctly from post-spawn `Protocol` in `qcore-verifier-host` with a test. |
| 100 | `OP-CONSTRUCTORS-UNDECLARED-RESIDUAL` | 2 | S | `providers/contracts` | — | Read the 3 op constructor bodies at 66910c10 and 046accf6, declare owned results (and validated member states) in librdkafka provider, pin, and measure. |
| 101 | `OP-STATE-FOLD-PER-ROW-READS` | 2 | S | `gateway` | — | Record per-row state reads (by declaration and member) and narrow the rule-14e fold to demote only rows that read an unstable member, with Lean parity. |
| 102 | `TASK-CONTEXT-GATE-ROLES` | 2 | S | `tooling` | — | Label each extracted ```sh block in `scripts/task_context.py` with its `validation.md` heading (or filter by `--role card\|landing`) and add a unit test. |
| 103 | `LEGACY-GATE-LOCK-INTERLOCK` | 2 | S | `tooling` | — | Confirm no active brief references the legacy flock path, then remove `LEGACY_LOCK` interlock from `scripts/gate_slot.py`, its tests, and `docs/agents/validation.md`. |
| 104 | `MEMBER-PREPASS-MIXED-SPELLING` | 2 | S | `tooling` | — | Deduplicate and order pre-pass evidence files by located path (`crates/qcore-audit/src/input_paths.rs`) while keeping spelled paths for publication, with an identity control. |
| 105 | `COMPOSITION-CONTRACT-LOADER-WIRING` | 2 | S | `tooling` | — | Record per-provider-bundle digests in `Provenance.contract_bundles` in `contract_loader` and `report_components` with an identity run. |
| 106 | `COMPOSITION-ANALYZER-IDENTITY` | 2 | S | `tooling` | — | Include the analyzer binary's SHA-256 (or mandatory build commit) in `Provenance` and add a test that two distinct binaries never share a provenance key. |
| 107 | `EVALUATION-PROFILES-MATRIX-ROWS` | 2 | S | `tooling` | — | Emit each bound row's profile name, policy, and live `baseline.json` figures directly in `scripts/build_matrix.py` with tests. |
| 108 | `GATEWAY-RULE-API-UNREPLACED-ARMS` | 2 | S | `gateway` | — | Replace `10n` and `ENUM_ARM` compile-time constants with registry-backed switches and verify with an identity run. |
| 109 | `SUPERSESSION-OTHER-CONSUMERS` | 2 | S | `frontend` | — | Surface `contract-conflict` reason for withheld callees in `qcore_verification::driver` and other environment consumers with per-route tests. |
| 110 | `PIN-TRACK-TIP-WRITE-ATOMICITY` | 2 | S | `tooling` | — | Compute all locks and validate all named functions in `contract_pin.rs`'s `--track-tip` branch before writing any lock file, with a multi-target refusal test. |
| 111 | `WINDOWS-BATCHED-SUITE-FIRST-RUN` | 2 | S | `CI` | — | Read the next green Windows `msvc-clang-analysis` CI run, compare its test totals against Linux, and record `deleted_bytes` from `summary.json`. |
| 112 | `CONTRIBUTION-LEDGER-WRITE-SHARED-RECORD` | 2 | S | `tooling` | — | Add a `--rule` filter to `contribution_ledgers.py write` and let `check_contribution` accept a card's subset when the remaining group ledgers are committed (or document single-writer procedure in `operations.md`). |
| 113 | `GATEWAY-RULE-API-BODY-REWRITE-POSITION` | 2 | S | `gateway` | — | Add non-hold `BodyRewrite` and `DerivationRow` variants to `Position` and the route map, move rules 33 and 37 there, and verify with an identity run. |
| 114 | `RETAINING-CALL-MINTED-NAME-LIFETIME-SUMMARIES` | 2 | S | `gateway` | — | Mint W44-admitted Borrowed actuals for `lifetime_summary` callees under rule 38b's conditions with fixtures and a declared measurement. |
| 115 | `FLB-PATCH-WIN64-INT-SLOT-HAZARD` | 2 | S | `runtime` | — | Build and trace the user's patch on Win64 to confirm or refute the `intptr_t` vs `int *` upper-half truncation hazard. |
| 116 | `TEST-WRITES-INTO-CHECKOUT` | 2 | S | `tooling` | — | Point `cycle19_current_command`'s retained-products dir at `CARGO_TARGET_TMPDIR` or a cleaned tempdir and assert nothing is written under `crates/qcore-audit/private/`. |
| 117 | `CYCLE19-MANIFEST-FROM-VIEWS` | 2 | S | `providers/contracts` | — | Generate `cycle19-resource-contracts.json` from provider resource views (or read the all-loaded selection directly) with deliberate digest re-pinning. |
| 118 | `GATE-SLOT-DEADLINE-OVERRIDE-THROUGH-MEASURE` | 2 | S | `tooling` | — | Forward `QUIRIN_GATE_STALL_TIMEOUT` and `QUIRIN_GATE_DEADLINE` (or CLI flags) through `sides.rs` into `gate_slot.py` and record them in `run.json`, with a test. |
| 119 | `CORPUS-CHECKPOINT-BOUNDS-SELECTION` | 2 | S | `tooling` | — | Checkpoint, resume, and byte-compare a bounds-selected corpus run against a whole run, then lift the `QCORE_BOUNDS_PROPERTY` refusal. |
| 120 | `W48-QRLIB-API-SETS` | 2 | S | `gateway` | `W48-QRLIB-WINDOWS-RUN` | Resolve Windows API-set DLL names through the image API-set schema (or refuse them by name) with a Windows CI test. |
| 121 | `HOST-REQUEST-PROBE-OFF-LINUX-UNEXECUTED` | 2 | S | `CI` | `W48-QRLIB-MACOS-CI-RUN` | Run `qcore-verifier-host` process rows and `tests/request_consumption.rs` on a macOS host (or macOS CI job) and record results. |
| 122 | `W48-QRLIB-V1-RETIREMENT` | 2 | M | `frontend` | — | Rebuild extern-route fixtures through `quirin qrlib generate`, refuse v1 .qrlib on every route, and attribute fixture moves. |
| 123 | `W48-QRLIB-READER-SHAPES` | 2 | M | `gateway` | — | Implement readers with fixtures and unit tests for each shape (starting with PT_DYNAMIC ELF and fat Mach-O) or record explicit per-shape refusal policy. |
| 124 | `W48-MACOS-GATE-HARNESS` | 2 | M | `tooling` | — | Canonicalize temp paths in Python tests, filter Apple env vars in run_test_binaries tests, surface package.py verify stderr, and add macOS process-group check in qcore-audit. |
| 125 | `CG07-STATEMENT-EXPRESSION-POSITIONS` | 2 | M | `gateway` | — | Add operand-position hoisting (via elaborator commutation), controlling-expression lowering, and path-destination lowering for GNU statement expressions with Lean parity. |
| 126 | `CG14-DECLARATION-FORMS` | 2 | M | `gateway` | — | Add per-declarator lowering for initialized multi-declarator statements in rule 11f with Lean parity and corpus measurement. |
| 127 | `CG15-STATIC-TABLE-RESIDUALS` | 2 | M | `gateway` | — | Synthesize RecordDecl-id tags for untagged static tables in typed_access_path and connect static-buffer offsets to CG16 extents with Lean parity. |
| 128 | `CG12-VIEW-RESIDUAL-FORMS` | 2 | M | `gateway` | — | Close remaining M05 void* view forms in their owner routes (CG16 arithmetic, CG05/CG06 call operands) and re-measure M05 leaf count. |
| 129 | `CG18-CROSS-OBJECT-PATH-PAIRS` | 2 | M | `gateway` | — | Emit per-verdict `P-DISTINCT-ALLOCATIONS-DISJOINT` assumptions for distinct live fresh allocations in the elaborator with Lean parity and re-measure the 5 corpus functions. |
| 130 | `CG17-ALIGNMENT-UNDECIDED` | 2 | M | `gateway` | — | Add allocator (`max_align_t`) and member-address base alignments to `layout_extents` and wire `layout.alignment.v1` into `quirin-audit` with Lean parity. |
| 131 | `CG20-SWITCH-AND-CORRELATION-PRECISION` | 2 | M | `gateway` | — | Refine switch case edges by rule 11q integer intervals and correlate branch predicates with Lean parity, turning C04/C05 controls to AFTER. |
| 132 | `CG25-KINDED-WRAPPER-RESULTS` | 2 | M | `providers/contracts` | — | Declare kinded contracts for `mk_plugin_load_dynamic` and `rd_dl_open0` (or infer nullable kinded summaries with Lean parity) and re-measure. |
| 133 | `CG25-DLSYM-SYMBOL-LIFETIME` | 2 | M | `gateway` | — | Add a borrowed-handle-to-non-owning-result lifetime relation in contract vocabulary and gateway with Lean parity, then update `dlsym`. |
| 134 | `CG26-VA-PROTOCOL-PRECISION` | 2 | M | `gateway` | — | Handle constant-false do-while(0), inner-block `va_list` scope exits, conditional va events, and scalar `va_arg` stores in `QCore.Variadics` and route G. |
| 135 | `CG16-BOUNDS-CONTRACT-TRANSPORT` | 2 | M | `providers/contracts` | — | Add bounds sections/environment digests to `.qo` checkpoints and implement G05a bounds inclusion/inheritance with negative controls. |
| 136 | `CG16-BOUNDS-UNSUPPORTED-FORMS` | 2 | M | `gateway` | — | Extend the bounds consumer (`index_extent.rs`) to walk evaluated operands of GNU statement expressions, `_Generic`, `va_arg`, and atomics. |
| 137 | `CG23-DISPOSITION-TEST-POSITIONS` | 2 | M | `gateway` | — | Extend return-code disposition test lowerings to loops, `&&`/`\|\|`, `switch`, and typedef/unsigned init-declarators with Lean parity. |
| 138 | `CG22-CALLBACK-REGISTRY-CONTRACT` | 2 | M | `gateway` | — | Implement structural body-checks in rule 13y for the 8 remaining declared-assumption callback clauses and re-measure. |
| 139 | `SUP02-MSVC-LLP64-WINDOWS-RUN` | 2 | M | `CI` | — | Run CG20/CG30 LLP64 controls and MSVC ABI reader fixtures on native Windows and record evidence per `docs/development/platform-evidence.md`. |
| 140 | `SUP04-VARIADIC-UPSTREAM-CANDIDATES` | 2 | M | `runtime` | — | Validate `rd_kafka_cgrp_rejoin` against pinned 66910c10 via native trace/sanitizer and record as validated defect or refuted reading (do not file upstream without user decision). |
| 141 | `SUP05-PREDICTION-BEFORE-CODE` | 2 | M | `tooling` | — | Add a git-history check verifying `PREDICTION.md` precedes implementation commits, measure over wave-48 reports, and link it in `docs/agents/operations.md`. |
| 142 | `TIP-VENDORED-PATH-PREFIX` | 2 | M | `providers/contracts` | — | Add a fail-closed one-to-one path-prefix mapping for tip identities with `QCore.ContractTipMode` parity and controls (or record reviewed-pin-only policy). |
| 143 | `MONKEY-DOCUMENTROOT-OVERWRITE-CANDIDATE` | 2 | M | `runtime` | — | Run LSan/valgrind drivers against Monkey 21a2c190 and master for both candidates and record validated leak or refuted reading (filing upstream stays user-gated). |
| 144 | `GAPO-REMAINING-REDERIVATIONS` | 2 | M | `gateway` | — | Optimize the top re-derivation hotspots (starting with per-CFG whole-unit token passes and `ClangIdentity::capture` caching) with byte-identity measurements. |
| 145 | `GAPO-DISPATCHER-COVERAGE` | 2 | M | `gateway` | — | Move condition routes and `classify_simple`'s internal fallback chain into generated registry tables with byte-identity measurements. |
| 146 | `BORROW-ENDING-PRECISION` | 2 | M | `gateway` | — | Add a read-only (non-mutating) parameter/frame reading so rule 12y preserves borrows across non-mutating calls, with Lean parity. |
| 147 | `REFCOUNT-KEEP-INTO-PLACE` | 2 | M | `gateway` | — | Link a reference keep stored into a tracked owner's member as a rule-13b field-link hand-off with Lean parity. |
| 148 | `REFCOUNT-CONTAINER-REFERENCE-SET` | 2 | M | `gateway` | — | Add a container reference-set drop clause (or record container references outside projection) with Lean parity and declare `rd_kafka_txn_clear_partitions_flag`. |
| 149 | `REFCOUNT-REFERENCE-RESULT-BODY-SHAPES` | 2 | M | `gateway` | — | Add path-sensitive validation for conditional keeps and list-walk keeps in rule 13d with Lean parity, then declare those lookups. |
| 150 | `REFCOUNT-FAMILY-NON-CALLEE-BREAKERS` | 2 | M | `gateway` | — | Re-run `scripts/withdrawers.py` on current base to quantify post-rule-38b withdrawers and target remaining lock-macro/unresolved-identity blockers. |
| 151 | `VERDICT-STRUCTURAL-DECLARATION-CUSTODY-CLAUSES` | 2 | M | `gateway` | — | Add an evidence-only, zero-parity-emission body reading for `resource_borrowed` and plain results of structurally checked declarations with Lean parity. |
| 152 | `VERDICT-COUNTED-USER-CLAUSE-EVIDENCE` | 2 | M | `gateway` | — | Record exact per-clause body evidence from `legacy_counted_users.rs` (distinguishing UC-FRAME premise from proved clauses) with Lean parity. |
| 153 | `VERDICT-PREMISES-NON-RESOURCE-CONTRACTS` | 2 | M | `providers/contracts` | — | Add a machine-readable premise form to lifecycle/source-frame/composition contract families and attach the 15 premises with zero verdict movement. |
| 154 | `BOUNDS-BODY-EVIDENCE-UNCOVERED-CLAUSES` | 2 | M | `gateway` | — | Add body checks for derived/return/preserved bounds clauses and byte-view frame walks with Lean parity. |
| 155 | `NULL-GRADE-WALK-CORRESPONDENCE` | 2 | M | `gateway` | — | Compute entry `qcore_core::usage::Usage` beside `First` in `null_deref/walk.rs` and assert agreement across corpus, system, and slice (or record permanent boundary at stability review). |
| 156 | `NULL-TRIAGE-CALL-RESULT-ACHIEVABILITY` | 2 | M | `gateway` | — | Add an achievability contract or body-validated return-value set for integer callees (never widening to type range) and re-run null triage. |
| 157 | `OP-NEW-CB-RK-RETENTION` | 2 | M | `providers/contracts` | — | State and check the client-outlives-ops premise (draining op queues before `rd_kafka_destroy`) or per-caller proof and measure on the 7 callers. |
| 158 | `MEMBER-PREPASS-WALL-TIME` | 2 | M | `tooling` | — | Bootstrap the member pre-pass by reading declared records' defining units first (or reusing analyzed unit facts) and verify byte-identical closures. |
| 159 | `RL-FREE-CB-CAST-AND-ELEMENT-SHIFT` | 2 | M | `gateway` | — | Read casts of function designators as those designators and whole-element `memcpy`/`memmove` of same-record arrays as value-preserving copies in rule 12n with Lean parity. |
| 160 | `MEMBER-PATH-STATES-THROUGH-INDIRECT-AND-EXTERNAL-CALLS` | 2 | M | `gateway` | — | Follow closed indirect-call candidate sets and checked `rd_list_move` summary in rule 30's member-path body check and re-measure. |
| 161 | `CHECKPOINT-COMPOSER-DEMOTING-FOLD-REFUSES` | 2 | M | `tooling` | — | Apply fold demotions to streamed rows, tallies, and diagnostic counts in `compose.rs` and test equality with whole-run output. |
| 162 | `RKO-U-SHARED-BYTES-CANDIDATES` | 2 | M | `providers/contracts` | — | Declare the 4 candidates (`rd_kafka_offset_broker_commit_cb`, `rd_kafka_decommissioned_broker_thread_join`, `rd_kafka_coord_rkb_monitor_cb`, `rd_kafka_txn_coord_monitor_cb`) at both revisions or separate arms via `RKO-U-ARMS-BY-DISCRIMINANT`. |
| 163 | `FB-PROCESSOR-NULL-ROWS-OFF-ROUTE` | 2 | M | `runtime` | — | Add `src/flb_processor.c` to a measured selection, validate `flb_processor_instance_create` failure paths and `flb_processor_run` callers' `type` values before any upstream report. |
| 164 | `FB-UNJOINED-TEARDOWN-READINGS` | 2 | M | `runtime` | — | Decide R1 and R4 through rule 10q's join census on slice/system routes or validate natively before any defect claim. |
| 165 | `OUTER-PROJECTION-CHECKPOINT-ROUTE` | 2 | M | `tooling` | — | Store outer environment identity and per-loader reach in checkpoints and project composed rows in `compose.rs`, tested equal to whole-run output. |
| 166 | `S3-RUNTIME-PROTOCOL-ENVELOPE-IDENTITY` | 2 | M | `providers/contracts` | — | Define a reviewable source-bound outer identity/envelope surface for S3 protocol prerequisites with per-loader reach and Lean parity. |
| 167 | `RK-OUTER-LOADER-REACH-PRECISION` | 2 | M | `gateway` | — | Derive loader-specific reachability using callback, opaque-context, shared-state, and alias evidence with Lean parity and re-measure all routes. |
| 168 | `P-RK-LOG-ENQUEUE-NO-EVENT-CALLBACK` | 2 | M | `providers/contracts` | — | Prove closed-world absence of `rd_kafka_q_cb_event_enable` registrations on the log queue forward chain (plus outer contract for loaded code) with Lean parity. |
| 169 | `W48-EXACT-RETURN-WITNESS-PRECISION` | 2 | M | `gateway` | — | Implement checked generic witness transport for ignored derived results / allocation-base splitting with audited Lean and positive/negative controls. |
| 170 | `RULE-AMENDMENTS-OUTSIDE-RULE-FILES` | 2 | M | `docs` | — | Fold each trailing topic-page amendment section into its `docs/agents/rules/<id>.md` file (or register new rule files) and regenerate with `scripts/gen_rule_docs.py`. |
| 171 | `COMPOSITION-PROPERTY-AND-CHECKPOINT-ROWS` | 2 | M | `tooling` | — | Derive null, bounds, outer-projection, and `compose.rs` checkpoint reports from `ComponentSidecar`, verifying checkpoint sidecar byte-equality with whole runs. |
| 172 | `CONTRIBUTION-LEDGER-RULE-32-32A` | 2 | M | `gateway` | — | Register rule 32 with a refusing switch in `crates/gateway-rules/registry.toml`, measure `--rules-off 32` on live profiles, and write ledgers with `contribution_ledgers.py write`. |
| 173 | `SUPERSESSION-BOUNDS-OUTER-VIEWS` | 2 | M | `providers/contracts` | — | Route duplicate bounds and outer declarations through `contract_supersession::decide` with `contract-conflict` holds, tests, and an identity run. |
| 174 | `SUPERSESSION-INCLUSION-MODULES` | 2 | M | `providers/contracts` | — | Apply supersession cuts before elaboration (or replay cuts in inclusion evidence check) and add an `#include`/`inherit` supersession test. |
| 175 | `PIN-LOCK-ARCHIVED-SET-SELECTION` | 2 | M | `tooling` | — | Add a retained-lock-set selector to audit routes and `quirin-audit measure`, refusing retired sets and recording set digests in `contract_revision`, with tests. |
| 176 | `CELL-GUARD-DESCRIPTOR-ZERO-READ-AS-ABSENT` | 2 | M | `runtime` | — | Validate the 6 `[1, MAX]`-wrong guards (`flb_config.c:607`, `flb_engine.c:1497/:1563`, `flb_input.c:3145`, `flb_sp.c:670`, `mk_server.c:585`) natively before any upstream report. |
| 177 | `RULE-38-VALIDITY-READING-RESULT-SET` | 2 | M | `providers/contracts` | — | Regenerate `libc-names.txt` over a `<sys/timerfd.h>` build, declare `timerfd_create`, derive `mk_event_timeout_create`'s result set, and route rule 38's witness check through rule 38e. |
| 178 | `MPACK-GROWABLE-WRITER-DEFERRED-OUT-SLOT` | 2 | M | `gateway` | — | Add a deferred status-conditioned writer-holder out-slot clause with gateway and Lean parity, then declare `mpack_writer_init_growable`/`mpack_writer_destroy`. |
| 179 | `MPACK-READER-REFERENCED-BUFFER-RESULT` | 2 | M | `gateway` | — | Declare `mpack_reader_init_data` retaining its buffer and add a derived-from-retained-storage result/out-slot mode (or NULL-constant premise) with Lean parity. |
| 180 | `PINNED-RESUME-FIXED-COSTS` | 2 | M | `tooling` | — | Profile and checkpoint the uncheckpointed whole-run steps (starting with member pre-pass and pin evaluation) under their own identities, or record the floor. |
| 181 | `CXX-C-ABI-BRIDGES` | 2 | M | `providers/contracts` | — | Add header-derived C ABI bridge contracts in `quirin-provider-fluent-bit` (`providers/contracts.py sync`), select `tda.c` and `flb_unicode.c` into a measured route, and measure. |
| 182 | `W48-QR-FLOAT-APPLE-TSAN` | 2 | M | `runtime` | `W48-QRLIB-MACOS-CI-RUN` | Port tests/support/thread_sanitizer.rs to Apple clang arm64 TSan using c11_threads_compat.h and run float TSan rows green on macOS. |
| 183 | `REFCOUNT-Q-POP-OWNED-OP` | 2 | M | `gateway` | `CG20-SWITCH-AND-CORRELATION-PRECISION` | Add constant-test branch correlation (for `rd_kafka_metadata`) and then re-declare `rd_kafka_q_pop` with measurement. |
| 184 | `NULL-DEREF-FROM-INDEX-ZERO-BOUNDS` | 2 | M | `gateway` | `CG16-BOUNDS-POINTER-EXTENTS` | Wire discharged index-0 bounds checks and source-established extents >= 1 into the null property as non-NULL proofs, bound to `checks_zero_entails_null_deref`. |
| 185 | `HOST-REQUEST-HOLDERS-OFF-LINUX-UNOBSERVABLE` | 2 | M | `runtime` | `HOST-REQUEST-PROBE-OFF-LINUX-UNEXECUTED` | Replace pipe with an off-Linux observable peer-close transport (e.g. `socketpair`) for verifier-host requests and verify on macOS. |
| 186 | `OP-CALLBACK-CANDIDATES-APP-CALLBACKS` | 2 | M | `providers/contracts` | `RKO-U-SHARED-BYTES-CANDIDATES` | Contract `rd_kafka_toppar_op_serve` once its 4 `offset_commit.cb` union candidates (or discriminant separation) are closed and re-measure. |
| 187 | `HANDOFF-THROUGH-A-HANDING-INVOKER` | 2 | M | `gateway` | `RKO-U-SHARED-BYTES-CANDIDATES` | Treat functions with no recorded site as non-naming and admit invokers whose own declared hand-off matches the returned class in rule 12m with Lean parity. |
| 188 | `HANDOFF-MEMBER-OBJECT-BELOW-INVOKER` | 2 | M | `gateway` | `OP-CALLBACK-CANDIDATES-APP-CALLBACKS` | Extend rule 12m's path search to follow a supplied object into the direct callee that creates it, with Lean parity. |
| 189 | `BOUNDS-ALLOCATION-SIZED-BY-ANOTHER-TYPE` | 2 | M | `gateway` | `CG17-FLEXIBLE-EXTENT-UNESTABLISHED` | Establish byte sizes on `flb_calloc`/`calloc`/`malloc` results and check `offset + width <= size` at `void * -> T *` conversions with Lean parity. |
| 190 | `FB-PLUGIN-DESCRIPTOR-RESIDUAL-READERS` | 2 | M | `gateway` | `NULL-MEMBER-SCOPE-ENTRY-INFERENCE` | Add container-element stable-member facts and member-base (`ctx->ins->p`) tracking to rule 14y/14z and re-measure system/slice. |
| 191 | `RETENTION-DERIVED-LOOP-PATH-EQUALITIES` | 2 | M | `gateway` | `FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS` | Derive single-store guarded loop-path equalities in the run-wide pre-pass and apply them at removal/destroy in rule 12t with Lean parity. |
| 192 | `LIBRDKAFKA-HEADER-INLINES-RESIDUAL` | 2 | M | `providers/contracts` | `MPACK-STRUCT-RESULT-BY-VALUE` | Add symbolic premise metadata for the 12 `librdkafka/header_inlines.qv` declarations and measure `rd_tmpabuf_write0`/`_write_str0` W4 inference; move by-value structs under `MPACK-STRUCT-RESULT-BY-VALUE`. |
| 193 | `CG10-BOUND-ROOT-NULLABLE-OR-TRACKED` | 2 | L | `gateway` | — | Add null-refinement of borrowed aliases through condition routes and field-link evidence for tracked places with Lean parity. |
| 194 | `CG14-POINTER-BEARING-COPIES-AND-INITIAL-ALIASES` | 2 | L | `gateway` | — | Implement field-wise alias transfer for pointer-bearing record copies and initial-alias place bindings with Lean parity. |
| 195 | `CG12-READBACK-NO-STORE-BASE` | 2 | L | `gateway` | — | Add caller-held record owner identities (owned-field model or derived Stored summary mode) and void* readback across summaries with Lean parity. |
| 196 | `CG18-FOOTPRINT-CONSUMERS` | 2 | L | `gateway` | — | Wire gateway source consumers for core footprint events (starting with CG12 `DeriveView` and `P-EFFECTIVE-TYPE`) with Lean parity. |
| 197 | `CG27-LOOP-RECURSION-RESIDUALS` | 2 | L | `gateway` | — | Add structural/length rank support for `cio_os_mkpath` and `flb_output_task_singleplex_flush_next` (or stated loop invariants) with Lean parity. |
| 198 | `CG16-BOUNDS-SYMBOLIC-RANGES` | 2 | L | `gateway` | — | Re-point `index_extent.rs` at `c_numeric.rs` intervals, extend `QCore.IndexQuant` to symbolic ends, and add content-read length facts with alias invalidation. |
| 199 | `CAST-FORMALIZATION-RESIDUAL-CENSUS` | 2 | L | `gateway` | — | Close value-position identity-preserving casts of member paths/calls and layout-checked first-member views (never punning) with Lean parity. |
| 200 | `NULL-TRIAGE-UNRESOLVED-PATHS` | 2 | L | `gateway` | — | Wire frame/non-write summaries for correlated conditions and CG16 same-object ordered pointer comparisons into the null path search. |
| 201 | `RKO-U-ARMS-BY-DISCRIMINANT` | 2 | L | `gateway` | — | Add a discriminant-keyed (`rko_type`) union arm map checked over all function-pointer writes with Lean parity to separate `rko_u` arms target-independently. |
| 202 | `MEMBER-SCOPE-RECHECK-RAW-TEXT` | 2 | L | `tooling` | — | Produce or stub the generated headers/sources for the 88 excluded units so rule 12n preprocesses them normally (or record a user-approved text-level premise). |
| 203 | `RK-INTERCEPTOR-STATIC-LIST-CLOSURE` | 2 | L | `gateway` | — | Implement source-derived list/element/union-arm closure over all interceptor registration and invocation sites with candidate effect composition and Lean parity. |
| 204 | `LOCAL-CONDITION-STRUCTURED-EFFECT-CONSUMERS` | 2 | L | `gateway` | — | Build guard-aware body, caller, and replay consumers for conditional callback/reference/handoff mixtures with audited Lean and controls. |
| 205 | `DETACH-LIST-REPRESENTATION-CLOSURE` | 2 | L | `proof` | — | Independently establish concrete cJSON list coherence, alias/lifetime validity, and no-concurrent-writer or build a covering runtime envelope. |
| 206 | `SCHED-DESTROYER-PREMISES` | 2 | L | `providers/contracts` | — | Discharge or close the remaining 7 `mk_http_thread_destroy` premises (starting with parent embedding, valid membership, and borrowed chain) with Lean parity. |
| 207 | `P-RK-LOG-ENQUEUE-FORWARD-NOT-LAST` | 2 | L | `proof` | — | Prove the queue-lock and forward-link reference discipline in `rd_kafka_q_fwd_set0`/`rd_kafka_q_destroy` under the concurrency model with audited Lean. |
| 208 | `W48-CMT-SELF-INIT-DISJOINT-FRAMES` | 2 | L | `gateway` | — | Extend disjoint-frame preservation across checked self-initializers to containment/member/collection custody relations with audited Rust/Lean. |
| 209 | `CORPUS-ROUTES-OUT-OF-HOST` | 2 | L | `tooling` | — | Move corpus routes into an out-of-process `quirin-audit` subcommand plugin once `W45-SUBCOMMAND-CERTIFICATE-ROUTE` and `W45-SUBCOMMAND-HOST-REPORT-TRUST` close, archiving 3-profile parity first. |
| 210 | `NULL-LOOKUP-STATE-INVARIANTS` | 2 | L | `gateway` | — | Add checked invariant contracts (or body-derived arithmetic) with build-configuration dependence for `rd_tmpabuf` and `rkmq` invariants with Lean parity. |
| 211 | `CG05-ELABORATOR-FOOTPRINTLESS-CALLS` | 2 | L | `gateway` | `W48-BOTTOM-UP-RESIDUAL-PLAN` | Close footprintless calls via callee contracts/summaries (no elaborator change needed for contracted callees) and add return/condition lowering if measured worthwhile. |
| 212 | `CG23-EXIT-SPECIFIC-BLOCKED-HELPERS` | 2 | L | `gateway` | `W48-BOTTOM-UP-RESIDUAL-PLAN` | Lift own-body refusals of top-ranked literal-return `int` helpers (starting with `append_context`, `ctr_mpack_consume_*_tag`) and re-measure. |
| 213 | `CG24-FRAME-AND-SLOT-PRECISION` | 2 | L | `gateway` | `CG16-BOUNDS-CONTRACT-TRANSPORT` | Implement validated bounds frame summaries, frame-aware loop entry, slot-move extent clauses, and closed-frame global-write checks with Lean parity. |
| 214 | `REFCOUNT-BY-VALUE-AGGREGATE-ABI` | 2 | L | `gateway` | `CG14-AGGREGATE-VALUE-POSITIONS` | Add by-value aggregate ABI projection and a contract reading for a reference carried inside a by-value struct (`rd_kafka_replyq_t`) with Lean parity. |
| 215 | `DECLARED-ASSUMPTION-BODY-CHECK-RESIDUALS` | 2 | L | `gateway` | `W48-BOTTOM-UP-RESIDUAL-PLAN` | Close remaining declared-assumption body checks class-by-class (header bodies via builtin contracts, cross-unit bodies via summaries, Unknown bodies via own blockers). |
| 216 | `FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS` | 2 | L | `gateway` | `RETENTION-PATH-LOOP-DESTROY-ADMISSION` | Clear top blocking classes on chains R1–R6 (logging macros, member releases, `RETENTION-PATH-LOOP-DESTROY-ADMISSION`) and re-measure system/slice. |
| 217 | `CJSON-REPRESENTATION-PROSE-AND-SOURCE-BINDING` | 2 | L | `proof` | `PREMISE-FLOW-PRODUCTION-DISCHARGE` | Establish typed semantic consumer and scoped heap/trace bindings for `detach_list_representation` under `PREMISE-FLOW-PRODUCTION-DISCHARGE`. |
| 218 | `LIBC-READING-PREMISES-TYPED-DISCHARGE` | 2 | L | `proof` | `PREMISE-FLOW-PRODUCTION-DISCHARGE` | Complete the guarded-reading universe census and wire a checked typed consumer for `__errno_location`/`strerror` nested-call premises. |
| 219 | `PLUGIN-PREMISE-SOURCE-BINDING` | 2 | L | `providers/contracts` | `PREMISE-FLOW-PRODUCTION-DISCHARGE` | Capture deployment artifact inventories and loader/registration completeness evidence over exact 9-coordinate property contexts. |
| 220 | `PLUGIN-PREMISE-OUTER-TRUTH` | 2 | L | `providers/contracts` | `PLUGIN-PREMISE-SOURCE-BINDING`, `RK-INTERCEPTOR-STATIC-LIST-CLOSURE` | Establish deployed callback domain closure and transitive lifetime/unload proofs for `rk_plugin_library` and `flb_external_plugin`. |
| 221 | `CG19-ENUMERATOR-ORDER-UNEVALUATED-IN-G-AND-T` | 3 | S | `gateway` | — | Reuse the publication extractor's canonical `memory_order` enumerator resolver in G's StatementIndex and T's import with Lean parity. |
| 222 | `CG19-ATOMIC-FORMAL-VALUE-STORE-OUT-PARAMETER` | 3 | S | `gateway` | — | Add an `_Atomic(T)`-pointee arm to `typed_access_path::is_pointer_type` (or route through rule 11i) with controls. |
| 223 | `CG26-POINTER-VA-ARG` | 3 | S | `gateway` | — | Emit `resource_variadic_borrowed_tail` in derived summaries of Safe variadic definitions justified by `never_owned_is_never_released`, with Lean parity. |
| 224 | `CG28-LEGACY-SYNC-BUILTINS` | 3 | S | `gateway` | — | Map documented GCC/Clang `__sync_*` builtins (including sized spellings) to C11 events/orders in `QCore.AtomicSourceRoute` or record permanent refusal. |
| 225 | `CG21-NORETURN-OPERAND-POSITIONS` | 3 | S | `gateway` | — | Propagate path-end edges for declared no-return calls in rule 10x/10z condition and value-connective plans with Lean parity. |
| 226 | `CG22-INLINE-FNPTR-LOCAL-DECLARATION` | 3 | S | `gateway` | — | Read inline function-pointer local declarations from Clang AST as identity-free rule-10v values with a unit control. |
| 227 | `CG26-TAIL-IDENTITY-CONDITIONALS` | 3 | S | `gateway` | — | Add per-arm conditional reading for trailing variadic actuals joined like rule 10z with `QCore.VariadicTailActuals` parity. |
| 228 | `CG26-TAIL-UNMATCHED-STATEMENTS` | 3 | S | `gateway` | — | Diagnose why rules 11w/12g find no Clang node for the 6 `rdhttp.c` variadic-tail statements (likely fixed or narrowed since rule 13o) and repair or record boundary. |
| 229 | `NATIVE-HEADER-ABI-ENUM-CONST-PP` | 3 | S | `frontend` | — | Widen `native_library_header` pointer projection for `const T **` and `__extension__`, and supply Clang enum/transparent-union answers (or record narrower scope). |
| 230 | `SLOT-MOVE-RETURN-CODE-SPLIT` | 3 | S | `gateway` | — | Admit `resource_slot_moved` inside `resource_on_return` in contract loader, rule 11r edge application, and Lean when a member needs it. |
| 231 | `SYSTEM-SLICE-WALL-TIME-AFTER-READING-REUSE` | 3 | S | `tooling` | — | Run interleaved quiet-host per-unit CPU measurements to attribute or rule out the 5% system/slice delta. |
| 232 | `PROVIDER-PACKAGE-PY-WRITES-EXECUTABLE-IN-PROCESS` | 3 | S | `tooling` | — | Install provider executables via an out-of-process writer in `providers/package.py` (or enforce a checked single-threaded contract). |
| 233 | `PREPARE-COPY-KEEPS-EXECUTABLE-MODE-IN-PROCESS` | 3 | S | `tooling` | — | Copy non-executed Monkey scripts without execute bits (or via out-of-process writer) in `prepare.rs::copy_with_times`. |
| 234 | `ANONYMOUS-RECORD-POINTER-ROOT-KEYS` | 3 | S | `gateway` | — | Key anonymous-record pointer roots by their declared holder path (or restrict as unread within holder) with unit tests and Lean parity. |
| 235 | `HANDOFF-DIRECT-LATER-BRANCH` | 3 | S | `gateway` | — | Carry rule 12m's direct-call hand-off split across unwritten statements and init-declarators to the body's result test with Lean parity. |
| 236 | `NATIVE-PLATFORM-MATRIX-MANAGED-WORKTREE-GIT-DIR` | 3 | S | `CI` | — | Run `native_platform_matrix` in a normal (non-worktree) clone with the pinned `third_party/libevent` submodule and record the passing receipt. |
| 237 | `RULE36-SOURCEHOST-TYPEDHOST-UNIFY` | 3 | S | `gateway` | — | Extend `TypedHost` in `qcore-gateway-rule-api` with `node_field`/`pointer_type`, remove `SourceHost`, and rebind rule 36's package with tests. |
| 238 | `GATEWAY-RULE-API-RETURN-QUERY-FIRST-ROUTE` | 3 | S | `gateway` | — | Make `ReturnQuery::origin` optional and split or optionalize `decided` for first-route return queries, removing placeholders in rule 36's host. |
| 239 | `ARM-OBLIGATIONS-HOST-ATTRIBUTION` | 3 | S | `gateway` | — | When a host package first emits an obligation, attribute it to active function scopes (`contract_dependencies`) with a non-reuse census and test. |
| 240 | `ARM-OBLIGATIONS-UNIT-GRAIN-WALL-TIME` | 3 | S | `tooling` | — | Run interleaved BASE/TIP wall-time medians over the 54 carrying units and optimize if measurable (or record negligible cost). |
| 241 | `EVENT-LOOP-QV-ANALYSED-CONFIGURATION-COMMENT` | 3 | S | `docs` | — | Fix the comment in `providers/qcore-provider-libevent/contracts/monkey/event_loop.qv:37`, run `providers/contracts.py sync`, and confirm pins unchanged via `pin --check`. |
| 242 | `CELL-FRAME-REVIEW-REPORTING` | 3 | S | `tooling` | — | Include held rule-38g callee frames in the audit's `pending_human_review` section and per-row `review_holds` list with a test. |
| 243 | `SLOT-WAIT-DECLARED-BY-PLUGIN` | 3 | S | `tooling` | — | Have the subcommand host verify slot-wait state directly (e.g. via `gate_slot.py` ticket files) instead of trusting stdout markers, or record the wall-limit bound as permanent. |
| 244 | `GATE-SLOT-DRAIN-DEFAULTS-REVIEW` | 3 | S | `tooling` | — | Aggregate a period of `private/gate-slot/` receipts (stalls, abandoned drains, rust-suite wait times) and keep or tune defaults with a recorded decision. |
| 245 | `GATE-SLOT-STATUS-UNLOCKED-WAITERS` | 3 | S | `tooling` | — | Acquire a per-job status lock/ticket before waiting on the legacy lock (held until exit) so `gate_slot.py status` lists every waiter and nested job, with a test. |
| 246 | `GATE-SLOT-DEADLINES-WITHOUT-PROC` | 3 | S | `tooling` | — | Add macOS process-tree/RSS readings (scaling `ru_maxrss` on Darwin) or record Linux-only scope for `gate_slot.py`. |
| 247 | `PINNED-CHECKPOINT-INSPECTION` | 3 | S | `tooling` | — | Extend `checkpoint verify\|decompose\|recompose` to pinned group checkpoints (or record `--resume` as the sole reader). |
| 248 | `FIELD-LINK-ESCAPE-PATH-CORRELATION` | 3 | M | `gateway` | — | Track per-link child status with partial triples in field-link joins so released-arm escapes succeed without refusing, with Lean parity. |
| 249 | `CG09-CONTROL-SHAPE-RESIDUALS` | 3 | M | `gateway` | — | Admit needed route-T control shapes with scope/lifetime premises, refusal controls, and `QCore.TypedSourceControl` extensions. |
| 250 | `CG26-ROUTE-T-VARIADICS` | 3 | M | `gateway` | — | Wire `va_list_protocol::check` and borrowed-tail reading into route T (`typed_source.rs`) with Lean parity when a route-T consumer needs variadics. |
| 251 | `CG28-UNREAD-ATOMIC-OPERAND-SHAPES` | 3 | M | `gateway` | — | Add route-G custody lowerings for named `_Atomic` RMWs and `__atomic_test_and_set` BitCast stripping with controls. |
| 252 | `CG21-CLEANUP-SCOPE-EXITS` | 3 | M | `gateway` | — | Add block-scope exit placement and `*v` release vocabulary for `__attribute__((cleanup(f)))` with Lean parity. |
| 253 | `CARRIED-CHILD-TEARDOWN-AFTER-UNLINK` | 3 | M | `gateway` | — | Admit bound member reads of field-linked children at release positions after unlink hand-back with `QCore.CarriedPublication` parity. |
| 254 | `GAPO-CLANG-CROSS-RUN-CACHE` | 3 | M | `tooling` | — | Re-check Clang's share in current wall-time profiles and either implement an opt-in content-addressed cache covering all included files or record as not worth it. |
| 255 | `GUARDED-CLAUSE-WIDENING` | 3 | M | `gateway` | — | When a measured callee switches custody mode on an argument value, widen guarded clauses to parameter/result modes and resets with Lean parity. |
| 256 | `REFCOUNT-INFERRED-REFERENCE-RESULT` | 3 | M | `gateway` | — | Allow W4 derived summaries to publish an owned reference result validated against family balance with Lean parity when a member needs it. |
| 257 | `QUANT-LIVE-CUSTODY-READING` | 3 | M | `gateway` | — | Add a must-live custody reading at Borrowed actuals for `quant live #B` with Lean parity, or record the checked-restatement design as permanent in C09.3. |
| 258 | `CONTRACT-REQUIRE-BUNDLE-SHORTHAND` | 3 | M | `providers/contracts` | — | Implement syntax-level provider requirement bundles with parser/formatter, Lean definitions/theorems, inventory/load-path pins, and refusal mutation controls. |
| 259 | `CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD` | 3 | L | `gateway` | — | Derive candidate executions for additional publication shapes (RMW/CAS/fence pairs, pointer payloads) with Lean parity or record single-shape scope. |
| 260 | `CG29-ARITHMETIC-RMW-VALUE-DOMAIN` | 3 | L | `proof` | — | Prove `domain_closed` over mo-ordered RMW chains in `QCore.ExecutionCoverage`, add RMW instructions with wraparound semantics, and bind shared vectors. |
| 261 | `CG29-SOURCE-FRAGMENT-EXTRACTION` | 3 | L | `gateway` | — | Add C source fragment extraction for a chosen concurrency property (bounded loops or lock/join fragments) with Lean parity. |
| 262 | `CG29-RECLAMATION-SOURCE-ROUTE` | 3 | L | `gateway` | — | When a library using hazard-pointer/epoch reclamation is targeted, add provider contracts and a C source route deriving reclamation traces. |
| 263 | `LEXICAL-TYPED-TAIL-APPEND-ACTUAL-IDENTITY` | 3 | L | `gateway` | — | Trace `file` identity and preceding `flb_hash_table_add` literal-argument premises in `flb_tail_file_append` with Lean parity, or document refusal boundary. |
| 264 | `CG24-CALLBACK-SPANNING-RELATIONS` | 3 | L | `gateway` | `CG16-BOUNDS-CONTRACT-TRANSPORT` | Add callback-scoped borrow/extent relation clauses applied at CG22 candidate callees with Rust/Lean parity. |

## USER-GATED entries (18)

| Id | Decision needed |
|---|---|
| `W48-CALLEE-DECISION-TABLE` | Per-class product/vocabulary decisions for remaining undeclared callee classes: class 3 keep-into-owner clause, class 6 compiler builtins owning crate vs twin reading, class 7 Monkey backend-selected static inlines, cJSON_DetachItemViaPointer/rd_kafka_destroy_app shapes. |
| `CG15-STATIC-REGISTRY-CONTRACT` | Product decision on whether to introduce a static-registry contract form (naming static object, release protocol, discharge point) or keep static publication permanently refused. |
| `SUP06-CONFIRMED-VERDICT-STATUS` | User decisions on `Confirmed` verdict semantics: producing evidence, place in lattice/join order, Safe-equivalence rules, relation to Pending, and cross-route reporting. |
| `NULL-CUSTODY-PREMISE-RESIDUALS` | Decision on whether custody's pre-existing unbound-name dereference reading lists a null premise (affecting 37+ custody Safe rows) and whether an offset of a moved alias keeps the premise in custody. |
| `SERVE0-CALLBACK-HAND-ON-WITHDRAWN` | User decision on whether rule 15w may read a recursive exact callback forward coinductively (stronger than the current least fixed point) alongside declaring `rd_kafka_op_handle`. |
| `FLB-LIB-HOST-OUTER-CALLER` | Decide whether the outer contract vocabulary states an outer caller hosted on `flb_create`/`flb_output_set_callback` or treats the library-mode build as a separate profile. |
| `PROVIDER-CONFORMANCE-CORE-DEPS-UNGATED` | Decide whether a core-only diff reaching a provider member through Cargo dependencies should run the provider gate (in scoped and/or landing gates) and record the policy in `docs/agents/validation.md`. |
| `MEASURE-TOOL-LANDING-PUBLISH` | Host policy decision (sysctl or AppArmor profile) allowing unprivileged user namespaces on the landing host so `land.py publish --bootstrap` can run `rev:` sides and re-record the four live baselines. |
| `RULE37-W4-ASSERT-PREMISE-VISIBILITY` | Decide whether a W4-inferred summary resting on a terminating assertion must emit a named `asserted_allocation` premise or continues to rest on the standing analysed-build assumption. |
| `CELL-RESULT-SET-DESCRIPTOR-ZERO-POLICY` | User decision to either revisit the `[1, MAX]` live-descriptor policy back to POSIX `[0, MAX]` or adopt a pinned Fluent Bit tree that provably reserves descriptors 0–2 at startup. |
| `LIBC-REALLOC-SIZE-ZERO` | User decision among options (A, recommended) `requires resource_argument(size, != 0)` C23-aligned precondition, (B) declared policy excluding size 0, (C) cautious failure arm, or (D) keep `realloc` undeclared. |
| `BUILTIN-FRAME-STORAGE` | User decision to adopt the frame-storage reading for `__builtin_alloca` (no release obligation, release is `invalid_release`, escape is `frame-storage-escapes`, `QCore.FrameStorage`) or keep it refused. |
| `MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL` | User decision on keying contracts/summaries by definition for same-name static callback candidates (`log_cb` in `flb_storage.c`, `flb_fstore.c`, `cio.c`): cross-unit W4 summaries keyed by unit identity (recommended) vs per-definition source-path-qualified contracts. |
| `MEMBER-EFFECT-DECLARED-FORM` | User decision among options (1, recommended) reuse G05d `quant live #P: TAG.PATH \|-> #released\|#stale` as the declared member-effect form, (2) introduce a separate resource clause, or (3) no declared form. |
| `NULL-LOOKUP-TIE-INFEASIBILITY` | User decision permitting rule 39's lookup tie to return the cached non-null value for rule 15t infeasibility proofs (turning `rd_kafka_msgq_allow_wakeup_at` Safe, resting on the inline body). |
| `CALLBACK-MEMBER-CXX-AST-STORES` | User decision to un-postpone C++ AST store reading for `flb_simdutf_connector.cpp` (option (b) design already documented in report) alongside `SIMDUTF-CXX-CALLBACKS`. |
| `RIPSER-CXX-CALLBACKS` | User decision to un-postpone C++ callback and lifetime modeling for Ripser (`flb_ripser_wrapper.cpp`, `ripser.cpp`). |
| `SIMDUTF-CXX-CALLBACKS` | User decision to un-postpone C++ callback and lifetime modeling for simdutf (`flb_simdutf_connector.cpp`, `simdutf.cpp`). |

## BOUNDARY entries (2)

| Id | Recorded boundary |
|---|---|
| `CG21-OPAQUE-BOUNDARIES` | Inline assembly (57 consultations, 7 corpus leaves, 1 system), `asm goto`, SEH, computed goto, label addresses, and `setjmp`/`longjmp` are explicit fail-closed opaque boundaries (rule 11o, unbounded writes / non-local exits). |
| `REBASE-CORPUS` | Recurring standing maintenance cadence (user decision 2 of 2026-10-24): re-base live evaluation profiles onto newer Fluent Bit revisions every 1–2 months; no single card permanently closes it. |

## Matrix findings and integrator notes

1. **Duplicate / overlapping pairs retired inside FT-3**:
   - `PREPASS-CLOCK-DEPENDENT-KEY` (795) and `LIFETIME-SOURCE-IDENTITY-TIME-MACROS` (799) track the exact same `lib/monkey/mk_bin/monkey.c` `__DATE__`/`__TIME__` issue in `loop_lifetime_source::read_unit`; 795 is retired as superseded by 799.
   - `MEASURE-CORPUS-SIDE-CWD-IN-BUILD-IDENTITY` (809) and `PINNED-ROWS-BIND-WORKING-DIRECTORY` (872) track the exact same `current_dir()` digest in `projection.rs::hypothesis_context`; 809 is retired as superseded by 872.
   - `PROVIDER-TESTS-BOUNDS-VIEW-PIN-STALE` (852)'s stale table pin was already fixed (`providers/tests/test_contract_load_path.py:774-783`), and its remaining gate-inclusion clause duplicates `PROVIDER-PYTHON-TESTS-UNGATED` (787); 852 is retired as superseded by 787.
2. **Cross-range overlap for the integrator**:
   - `MEMBER-EFFECT-STORES` (859, FT-3) is the parent tracker whose body half landed (rule 38k) and whose remaining work is split into `MEMBER-EFFECT-STORES-CALLER-HALF` (1055, FT-4) and its three sub-shape entries in FT-4. Kept `ACTIONABLE` in FT-3 with `depends_on: ["MEMBER-EFFECT-STORES-CALLER-HALF"]` rather than retiring across ranges; the integrator may merge or retire 859 once FT-4 is applied.
   - `W48-CALLEE-DECISION-TABLE` (602) has accreted to **25.3 KiB** of inline amendment history in `acceptance_matrix.json`, and `CG10-INDIRECT-ACCESS-SOLE-RESIDUALS` (666) to **14.5 KiB**; compacting both into structured summary tables would noticeably shrink the matrix.
3. **Pruned report artifacts referenced in matrix `why` text**:
   - `VERDICT-PREMISES-NON-RESOURCE-CONTRACTS` (696) cites `sweep.json`, `CELL-GUARD-DESCRIPTOR-ZERO-READ-AS-ABSENT` (830) cites `census/census.json`, and `DECLARED-NAMES-RESOURCE-V1-PROJECTIONS` (837) cites `census/census.json`; each was pruned under `pruned-artifacts.json` (not stale wording, kept as historical provenance).
4. **Unretired discharged entries**:
   - Five entries were discharged by later landings without being retired in those landings' `integration-amendments.json` (`G-TYPED-AST-INDEX-DEPTH-LIMIT`, `GATE-SCOPED-RUN-UNEXERCISED`, `CARD-BRIEF-AMENDMENTS-SHAPE`, `CONTRIBUTION-LEDGERS-REGISTRY-BINDING`, `CONTRIBUTION-LEDGER-RULE-36`), and `W48-QRLIB-CLI-CONTRACTS` had its `--contracts` flag wired in `bb270fd11` without amending the entry.

## What changed, file by file

- `docs/reports/ft-3-followup-triage/triage.json`: machine-readable triage of all 293 entries (indices 586–878).
- `docs/reports/ft-3-followup-triage/integration-amendments.json`: `quirin-amendments/2` record retiring 8 entries (5 `DISCHARGED`, 3 `SUPERSEDED`) and amending 1 (`STALE-WORDING`).
- `docs/reports/ft-3-followup-triage/README.md`: this triage report.
- `docs/reports/INDEX.md` and `docs/reports/README.md`: regenerated by `python3 scripts/build_docs_index.py`.

No changes under `crates/*/src`, `compiler/src`, `proof/`, `providers/`, or `docs/STATUS.md`.

## What stays open

- 264 `ACTIONABLE`, 18 `USER-GATED`, 1 `STALE-WORDING` (amended), and 2 `BOUNDARY` entries remain in `acceptance_matrix.json`.

## Files likely to conflict

- `docs/reports/INDEX.md` and `docs/reports/README.md` (generated; resolve by rerunning `python3 scripts/build_docs_index.py`).

## Gate table

| Command | Exit | Notes |
|---|---:|---|
| `python3 scripts/apply_amendments.py docs/reports/ft-3-followup-triage/integration-amendments.json --check` | 0 | Validates `quirin-amendments/2` schema and applicability of all 8 retires + 1 amend |
| `python3 scripts/check_report_hygiene.py` | 0 | Checks report size, forbidden raw dumps, and hygiene |
| `python3 scripts/build_docs_index.py --check` | 0 | Verifies `docs/reports/INDEX.md` is current |
