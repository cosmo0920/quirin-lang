# Fragment Function-Linker Architecture & Wiring Plan (Card FFL5)

**Scope:** Design and exact wiring specification for closing the three cross-TU evidence gaps in the `--function-linker` pipeline while preserving O(1) TU AST residency, bounded single-SCC Stage 3 residency, rule 110's Stage 1 floor, and rule 40's fail-closed link standing:

- **`LINKER-RUN-MEMBER-FACTS`** (rule 12n `RunMemberFacts` across `.qc` manifests)
- **`LINKER-SYNC-CENSUS`** (rules 10p/10q `RunSyncFacts` across `.qc` manifests)
- **`LINKER-LINK-STANDING`** (rule 40 per-caller `check_cross_unit_link_standing` in Stage 3)

**Inspected sources:**
- `crates/qcore-c-gateway/src/function_fragment.rs`
- `crates/qcore-c-gateway/src/function_linker.rs`
- `crates/qcore-c-gateway/tests/function_linker.rs`
- `crates/qcore-audit/src/current_route.rs` (`run_function_linker_route`)
- Supporting authorities: `crates/qcore-audit/src/linker_parity.rs`, `crates/qcore-audit/src/link_audit.rs`, `crates/qcore-c-gateway/src/member_run_facts.rs`, `crates/qcore-c-gateway/src/sync_run_facts.rs`, `crates/qcore-c-gateway/src/link_call_type.rs`, `crates/qcore-audit/src/cross_unit_links.rs`, `docs/agents/rules/40.md`, `docs/agents/rules/110.md`.

---

## 1. Schema Bump (`FRAGMENT_SCHEMA_VERSION` 14 → 15) and `UnitFragmentManifest` Fields

### 1.1 Version bumps and cache invalidation

1. **`crates/qcore-c-gateway/src/function_fragment.rs:67`:**
   Bump `FRAGMENT_SCHEMA_VERSION`:
   ```rust
   pub const FRAGMENT_SCHEMA_VERSION: u32 = 15;
   ```
   `BinaryFragmentStore::decode_frame` checks `schema != FRAGMENT_SCHEMA_VERSION` fail-closed, so every schema-14 `.qc` manifest, fragment, unit-index, and component verdict is rejected and never reused.
2. **`crates/qcore-c-gateway/src/function_linker.rs:1054` (`component_cache_key`):**
   Bump the component verdict cache tuple tag from `13u32` to `15u32` (or `FRAGMENT_SCHEMA_VERSION`) and fold into the key:
   - the merged `RunMemberFacts` digest (when installed),
   - the merged `RunSyncFacts` digest (when installed),
   - the per-caller link-standing outcome (admitted callee imports + refusal reasons for this SCC's members).
   Without this, a cached component verdict computed with absent run facts or different link standing could be replayed when merged facts or link-standing inputs change.
3. **`crates/qcore-audit/src/linker_parity.rs:51` (`GATE_VERSION`):**
   Bump `GATE_VERSION` from `"rule-110/1"` to `"rule-110/2"` when `extract_gated` begins populating the new manifest fields so task digests never alias pre-v15 extractions.

### 1.2 New fields on `UnitFragmentManifest`

In `crates/qcore-c-gateway/src/function_fragment.rs` (`UnitFragmentManifest`, currently lines 163–175):

```rust
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitFragmentManifest {
    pub unit_identity: UnitIdentity,
    pub preprocessing_error: Option<String>,
    pub unit_contracts_digest: String,
    pub functions: Vec<FunctionManifestEntry>,
    pub unit_gate: Option<UnitGateRecord>,
    /// Per-TU rule 12n callback-member facts extracted in Stage 1 while the
    /// unit's Clang AST is live (`None` on extraction refusal / non-prepared source).
    pub member_facts: Option<RunMemberFacts>,
    /// Per-TU rules 10p/10q sync-census facts extracted in Stage 1
    /// (`None` when no 10p/10q obligation applies or extraction failed).
    pub sync_facts: Option<RunSyncFacts>,
    /// Rule 40 callee export standing for every function defined in this TU,
    /// keyed by C function name.
    pub link_exports: BTreeMap<String, CalleeExportStanding>,
    /// Rule 40 per-caller cross-unit link expectations for external calls made
    /// by functions in this TU, keyed by caller C function name.
    pub caller_expectations: BTreeMap<String, Vec<CallerLinkExpectation>>,
}
```

### 1.3 New standing types (`function_fragment.rs`)

```rust
/// Rule 40 export standing captured in Stage 1 for one defined function.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalleeExportStanding {
    pub linkage: FunctionLinkage,
    /// Compile-task digest / configuration identity of the defining TU.
    pub compile_task_sha256: String,
    pub dialect: String,
    /// Whether the defining configuration is a linked, reproduced configuration
    /// of the target executable (rule 40 conditions 11–13; `None` when no
    /// derived link-resolution artifact was supplied).
    pub home_linked: Option<bool>,
    /// Canonical Clang signature and referenced tagged records (`link_call_type::read`).
    /// `None` if Clang could not type the definition or extraction ran without Clang.
    pub call_type: Option<CallType>,
    /// Canonical Clang record layouts filtered to `call_type.records`
    /// (`link_call_type::record_layouts`).
    pub record_layouts: Layouts,
}

/// Rule 40 per-caller expectation captured in Stage 1 for one external callee
/// referenced by a caller function in this TU.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallerLinkExpectation {
    pub callee: String,
    pub caller_compile_task_sha256: String,
    pub dialect: String,
    /// Whether the caller's configuration is linked and reproduced (rule 40 condition 3;
    /// `None` when no derived link-resolution artifact was supplied).
    pub caller_linked: Option<bool>,
    /// Canonical Clang signature of `callee` in force at file scope in the caller TU.
    pub call_type: Option<CallType>,
    /// Canonical Clang record layouts in the caller TU filtered to `call_type.records`.
    pub record_layouts: Layouts,
}
```

### 1.4 Serialization & `postcard` wire-format prerequisites (critical)

`BinaryFragmentStore::encode_frame` uses `postcard`, which is positional and **fails on `#[serde(skip_serializing_if = ...)]`**. Three concrete prerequisites must be handled:

1. **`RunMemberFacts` (`crates/qcore-c-gateway/src/member_run_facts.rs:51`):**
   - Currently derives only `Debug, Default` and holds lazy cache fields (`prepared: OnceLock<Prepared>`, `named_functions: OnceLock<BTreeSet<String>>`, `closures: Mutex<BTreeMap<String, Closure>>`).
   - Add `Clone`, `PartialEq`, `Eq` (comparing/cloning only `(units, unread, scoped, checked)` and re-initializing empty caches) and `Serialize`, `Deserialize` (with `#[serde(skip)]` on the three cache fields).
   - **Important `postcard` trap:** `MemberFacts::lifetime_source` (`callback_member_closure.rs:412`) carries `#[serde(default, skip_serializing_if = "Option::is_none")]` to keep historical checkpoint JSON unchanged. Therefore `BinaryFragmentStore::write_manifest` / `read_manifest` MUST encode `UnitFragmentManifest` through a `UnitFragmentManifestWire` struct that converts `member_facts` via `BinaryValue::from_json` / `into_json`, mirroring the exact `FunctionFragmentWire` pattern already used for `cfg` and `typed_audit` (`function_fragment.rs:302–330`).
2. **`RunSyncFacts` (`crates/qcore-c-gateway/src/sync_run_facts.rs:48`):**
   - Add `#[derive(Serialize, Deserialize)]` on `RunSyncFacts` and `SiteDecision`.
   - To make Stage 2 cross-manifest merging **fail-closed**, extend `RunSyncFacts` with a `loop_owner_refused: BTreeSet<(String, String)>` and `thread_sync_refused: BTreeSet<(String, String)>` (or retain raw per-site decisions) so that if TU A discharges `(f, g)` and TU B records a `Refused`/`Unresolved` site for `(f, g)`, merging removes `(f, g)` from the discharged set instead of silently taking a union.
3. **`CallType` (`crates/qcore-c-gateway/src/link_call_type.rs:67`):**
   - Add `#[derive(Serialize, Deserialize)]` on `CallType`.
4. **All `UnitFragmentManifest` construction sites to update (7 total):**
   - `crates/qcore-c-gateway/src/function_fragment.rs`: `extract_prepared_unit_gated` (`Err` branch) and `extract_source_with_identity` (`Ok` branch).
   - `crates/qcore-audit/src/current_route.rs`: all 5 error/absent/not-linked manifest literals in `run_function_linker_route` (precondition refusal, `fs::read_to_string` failure, isolated worker failure, `TaskInput::Absent`, `TaskInput::NotLinked`) — each sets `member_facts: None`, `sync_facts: None`, `link_exports: BTreeMap::new()`, `caller_expectations: BTreeMap::new()`.

---

## 2. Stage 1 → Stage 2 → Stage 3 Wiring

### 2.1 Stage 1: Per-TU Extraction with O(1) AST Residency

**Where:** `extract_prepared_unit_gated` (`function_fragment.rs`), `extract_gated` (`linker_parity.rs`), and the isolated worker `run_isolated_unit_extract` (`link_audit.rs`) invoked from `run_function_linker_route` (`current_route.rs`).

While `prepared: PreparedTranslationUnit` is live in the single-TU worker (and before `drop(prepared)` at `function_fragment.rs:902`):

1. **`member_facts` (`LINKER-RUN-MEMBER-FACTS`):**
   - Call `MemberFacts::collect` / `callback_member_closure::read_unit` on `prepared` once (reusing the already-preprocessed TU) to build a single-unit `RunMemberFacts::new(vec![unit_facts], BTreeMap::new())`.
   - If the TU fails preprocessing or Clang AST reading, record it in `unread: BTreeMap::from([(unit_label, reason)])` (or `scoped` for unread C++ units per rule 12n `CALLBACK-MEMBER-NON-C-UNITS`) so Stage 2 merging knows this unit opens affected members instead of silently disappearing!
   - Drop the Clang AST immediately; only the compact `RunMemberFacts` survives into `UnitFragmentManifest`.
2. **`sync_facts` (`LINKER-SYNC-CENSUS`):**
   - When `contracts` declares any `resource_loop_owner` (`10p`) or `resource_thread_sync` (`10q`) obligation, run per-TU site/census extraction over `prepared.raw_source()` (or preprocessed source) and store the resulting `RunSyncFacts` in `manifest.sync_facts`.
   - When neither obligation is declared, store `None`. When extraction fails on a configured unit, store `None` and record a refusal flag so Stage 2 fails closed (never admits partial `10p`/`10q` discharge over an incomplete file set, matching `sync_prepass.rs:144`).
   - Note on `SYNC-PREPASS-WALL-TIME`: whole-program path hops that require cross-TU call graphs can emit per-TU raw census facts into `sync_facts` or fall back to `None` when a per-TU site is unresolved, preserving fail-closed semantics without holding all TUs' ASTs in RAM.
3. **`link_exports` and `caller_expectations` (`LINKER-LINK-STANDING`):**
   - For each defined function in `prepared.inventory().definitions()`:
     - Determine `linkage` (`detect_linkage`), `compile_task_sha256`, `dialect`, and `home_linked` (from `UnitParityContext` when a `DerivedResolution` is active).
     - For `FunctionLinkage::External` definitions (and optionally all definitions so `static` refusals carry explicit linkage), probe `link_call_type::read(preprocessed, &request, dialect, &fn_name)` and filter `link_call_type::record_layouts(...)` (computed at most once per TU via `OnceCell`) to `call_type.records`.
     - Insert into `manifest.link_exports`.
   - For each defined caller function in the TU, for every direct callee in `direct_callees` that is **not** defined in the same TU (and is not a declared base contract if desired, or for all unresolved external callees whose symbol appears in `premise` / external declarations):
     - Probe `link_call_type::read(preprocessed, &request, dialect, callee)` and filter the TU's cached `record_layouts` to `call_type.records`.
     - Push a `CallerLinkExpectation` into `manifest.caller_expectations[caller_fn]`.
   - For `extract_source_unit` (no-Clang/raw source path used in unit tests), populate `link_exports` with `linkage`, `compile_task_sha256`, `dialect`, and `call_type: None` (or allow test helpers / `extract_prepared_unit` to populate full Clang `CallType`).
4. **Drop TU state:** `drop(prepared)` runs at the end of Stage 1. Peak memory stays O(1) TU per worker process.
5. **Isolated worker IPC (`current_route.rs` + `link_audit.rs`):**
   - Extend `UnitParityContext` (in `linker_parity.rs`) with optional `derived_link_standing_digest: Option<String>` and per-unit `unit_linked: Option<bool>` (from `DerivedResolution` / `LinkStanding::caller_linked`), folded into `gate_digest`, so `tmp-req-*.json` passes link standing into the isolated `quirin-audit extract --unit-request` worker without shipping whole-program state.

### 2.2 Stage 2: Manifest-Only Merge in `function_linker.rs`

**Where:** `link_audit_verbose` (and `LinkPlan::from_manifests`) in `crates/qcore-c-gateway/src/function_linker.rs`, reading **only** `manifests: &[UnitFragmentManifest]` (zero `.qc` function bodies loaded).

1. **Merge `RunMemberFacts` (`merge_run_member_facts(manifests, base_contracts)`):**
   - Collect every `manifest.member_facts`:
     - Concatenate all `units: Vec<MemberFacts>`, append `member_run_facts::declarations_unit(base_contracts)` (from `callback_member_fold::declared_stores(base_contracts)`),
     - Union `unread: BTreeMap<String, String>` (any manifest with `preprocessing_error.is_some()` or `member_facts.is_none()` adds `(unit_label, reason)` to `unread` so it fails closed and opens affected members!),
     - Union `scoped` and intersect/validate `checked` tokens per rule 12n (`CALLBACK-MEMBER-NON-C-UNITS`).
   - Wrap in `Option<Arc<RunMemberFacts>>` (installed as `Some(merged)` whenever at least one manifest contributed `member_facts` or `base_contracts` has member-invoking declarations; `None` only when no unit supplied facts and no member declarations exist).
2. **Merge `RunSyncFacts` (`merge_run_sync_facts(manifests)`):**
   - If any manifest has `preprocessing_error.is_some()` or `sync_facts.is_none()` when another manifest has `Some(_)`: fail closed to `None` (incomplete program view must never discharge `10p`/`10q`, matching `sync_prepass.rs`).
   - Otherwise, merge all manifests' `RunSyncFacts`:
     - Union `premises`,
     - A `(caller, callee)` pair stays in `loop_owner_discharged` / `thread_sync_discharged` **iff** it is discharged in at least one manifest and present in **no** manifest's refused/unresolved set.
   - Wrap in `Option<Arc<RunSyncFacts>>`.
3. **Index `link_exports` and `caller_expectations` on `LinkPlan`:**
   - Store `unit_exports: BTreeMap<String, BTreeMap<String, CalleeExportStanding>>` (keyed by `unit_label -> fn_name`) and `caller_expectations: BTreeMap<String, Vec<CallerLinkExpectation>>` (keyed by `qualified_name`) on `LinkPlan`.
   - `LinkPlan::from_manifests` still requires `premise.home_for(callee)` and `FunctionLinkage::External` to add cross-unit call-graph edges, keeping SCC planning O(manifests).

### 2.3 Stage 3: Scoped Facts Installation, Rule 110 Floor, and Rule 40 Per-Caller Gating

**Where:** `audit_single_component` in `crates/qcore-c-gateway/src/function_linker.rs` (lines 688–1034).

#### A. Per-caller Rule 40 gate: `check_cross_unit_link_standing`

Before admitting any cross-unit summary from `inferred_summaries` into `callee_imports` (currently lines 714–736, which check only `member_unit != Some(planned_callee.unit_label)`):

Add a dedicated, fail-closed checker:
```rust
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkStandingRefusal {
    UnpremisedImport,
    StaticCallee,
    MissingExportStanding,
    MissingCallerExpectation,
    CallerNotLinked,
    HomeNotLinked,
    ConfigMismatch { detail: String },
    TypeUnavailable { detail: String },
    TypeDiffers { caller: String, home: String },
}

pub fn check_cross_unit_link_standing(
    premise: &ExternalLinkPremise,
    caller_qname: &str,
    caller_unit: &str,
    callee_name: &str,
    callee_unit: &str,
    export: Option<&CalleeExportStanding>,
    expectation: Option<&CallerLinkExpectation>,
    require_derived_standing: bool,
) -> Result<(), LinkStandingRefusal>
```

Decision order (strictly fail-closed; first failure refuses):
1. **Unpremised import:** `premise.home_for(callee_name) != Some(callee_unit)` → `Err(UnpremisedImport)`.
2. **Missing export standing:** `export.is_none()` → `Err(MissingExportStanding)`.
3. **Static callee:** `export.linkage != FunctionLinkage::External` → `Err(StaticCallee)`.
4. **Derived linkage standing (when `require_derived_standing` or `home_linked`/`caller_linked` is `Some`):**
   - `export.home_linked == Some(false)` → `Err(HomeNotLinked)`.
   - `expectation.is_none()` → `Err(MissingCallerExpectation)`.
   - `expectation.caller_linked == Some(false)` → `Err(CallerNotLinked)`.
5. **Configuration compatibility:** if `expectation.dialect != export.dialect` (or derived config identity mismatches) → `Err(ConfigMismatch { .. })`.
6. **C signature & canonical record layout agreement (rule 40 conditions 14–15):**
   - Both `expectation.call_type` and `export.call_type` must be `Some`; otherwise → `Err(TypeUnavailable { .. })`.
   - Call `link_call_type::agree(caller_ct, home_ct, |r| expectation.record_layouts.get(r).cloned(), |r| export.record_layouts.get(r).cloned())`; on `false` → `Err(TypeDiffers { .. })`.

**Per-caller isolation within an SCC:** If an SCC contains multiple callers from different units, check `check_cross_unit_link_standing` **per caller**. If any caller in a multi-member cross-unit SCC refuses `callee_name` while another admits it, do not leak the admitted summary to the refusing caller (either intersect to fail-closed for the SCC or exclude the refused symbol for that caller). Record every refusal in `LinkAuditReport` (e.g., `cross_unit_link_refusals: BTreeMap<String, Vec<(String, LinkStandingRefusal)>>`).

#### B. Installing `RunMemberFacts` and `RunSyncFacts` in Stage 3 (respecting Rule 110's Stage 1 floor)

1. **Fast-path bypass (`function_linker.rs:777–816`):**
   - Currently, the Stage 3 fast path admits `fragment.typed_audit` directly when `!has_cross_unit_import && !any_consulted_refuted && contracts_digest matches`.
   - When `merged_member_facts.is_some()` or `merged_sync_facts.is_some()`, a Stage 1 `typed_audit` computed *without* run facts is stale for any SCC whose functions consult a member-invoking/result-state declaration or `10p`/`10q` declaration (or conservatively whenever merged facts are present and the Stage 1 `typed_audit` did not record the same merged-facts digest). Bypass the fast path for those SCCs so Stage 3 re-audits them with the merged facts installed.
2. **Scoped installation around Stage 3 SCC re-audit (`function_linker.rs:838`):**
   ```rust
   let analysis = crate::member_run_facts::scoped(merged_member_facts.clone(), || {
       crate::sync_run_facts::scoped(merged_sync_facts.clone(), || {
           analyze_legacy_c_translation_unit_selected_partial(
               &scc_source,
               &entry,
               &local_contracts,
               Some(&selected_names),
               (CCompilerDialect::C11, None),
           )
       })
   });
   ```
3. **Rule 110 Stage 1 floor (non-negotiable invariant):**
   - At `function_linker.rs:854–860`, keep the existing monotone join intact:
     ```rust
     let floor = fragment
         .typed_audit
         .as_ref()
         .map_or(Verdict::Safe, |typed| typed.verdict);
     let verdict = status_to_verdict(summary.status).join(floor);
     ```
   - **Semantics under Rule 110:**
     - On **ungated** `extract` + `link_audit` (no `UnitGate` / no `gate_from_row` demotion), Stage 1 `typed_audit` is absent or unfloored, so installing `merged_member_facts` / `merged_sync_facts` in Stage 3 allows full `12n` / `10p` / `10q` discharge AND fail-closed demotion when another TU opens a member or introduces an unsafe callback.
     - On the **gated `current --function-linker` route**, `linker_parity::gate_from_row` sets the Stage 1 floor. Stage 3 re-audit with merged facts can **demote** (e.g. `Safe.join(Unsafe) = Unsafe` or `Safe.join(Unknown) = Unknown`), and **never promotes** above the Stage 1 floor (`QCore.FunctionLinkerParity.relink_never_promotes`).
     - *(Follow-on note)*: Promoting `callback-member-open` or `10p`/`10q` rows on `current --function-linker` itself (to reach full parity with the standard route's pre-pass) requires passing the merged Stage 2 facts back into a gated Stage 1 pass (just as `current_route.rs:1994–2008` already runs a second phase for `refutation_table`) and updating `linker_parity::gate_from_row` + `AuditFunctionLinkerParity.lean`. Stage 3 alone must **never** bypass `floor`.

### 2.4 `current_route.rs` (`run_function_linker_route`) Wiring

In `crates/qcore-audit/src/current_route.rs`:
1. Pass `derived: Option<&crate::cross_unit_links::Derived>` (currently computed at lines 680–731 and dropped before line 782!) into `run_function_linker_route`.
2. When `derived` is `Some(found)`:
   - Populate `UnitParityContext::unit_linked = Some(found.standing.caller_linked(&ConfigurationIdentity::of(entry)))` and `derived_link_standing_digest = Some(found.artifact_sha256.clone())`.
   - Pass `require_derived_standing = true` into `link_audit_verbose` (or an options struct `LinkAuditOptions { premise, require_derived_standing, verbose }`) so Stage 3 enforces rule 40's `caller_linked`, `home_linked`, and Clang signature/layout equality on every cross-unit import.
   - If `link_refused` is `Some(_)` (artifact failed rule 40 conditions 1–2), pass an empty `ExternalLinkPremise` and record the refusal in the published `audit-result.json` sidecar.
3. Preserve the existing two-phase W45 refutation rerun (`current_route.rs:1994–2008`): on phase 2, re-extraction under the refutation table regenerates schema-15 manifests (including refreshed `member_facts`, `sync_facts`, `link_exports`, `caller_expectations`), and Stage 2 re-merges them before Stage 3 relinking.

---

## 3. Exact Test Matrix (`crates/qcore-c-gateway/tests/function_linker.rs`)

> **Windows LLP64 hygiene (`docs/development/windows-types.md`):** Every synthetic C fixture below must spell `size_t` as `__SIZE_TYPE__`, avoid plain `long`/`unsigned long` at contract positions, and use `unsigned int` typedefs for enums.

### 3.1 Schema & Cache Hygiene (Foundational)

| # | Test name | Setup | Expected assertion |
|---|-----------|-------|--------------------|
| S1 | `schema_v14_manifest_and_fragment_are_refused_fail_closed` | Patch header bytes `[9..13]` of a valid v15 manifest `.qc` and fragment `.qc` to `14u32.to_le_bytes()`. | `store.read_manifest` and `store.read_function` both return `Err` mentioning unsupported schema version `14`. |
| S2 | `manifest_round_trip_preserves_member_sync_and_link_standing_fields` | Extract a prepared TU with `member_facts`, `sync_facts`, `link_exports`, and `caller_expectations` (including `MemberFacts::lifetime_source = Some(...)` to exercise `BinaryValue` wire encoding). | `store.read_manifest` round-trips all 4 fields identically; `postcard` does not fail on `skip_serializing_if`. |
| S3 | `component_cache_invalidates_when_merged_run_facts_or_standing_change` | Run `link_audit` twice with identical fragments but (a) modified `member_facts` in another TU's manifest, (b) modified `sync_facts`, (c) flipped `CalleeExportStanding.home_linked`. | `stats.cached_components == 0` on each changed run; verdict updates accordingly. |

### 3.2 Card `LINKER-RUN-MEMBER-FACTS` (Rule 12n)

| # | Test name | Setup | Expected assertion |
|---|-----------|-------|--------------------|
| M1 | `linker_merges_member_facts_across_units_and_discharges_closed_callback` | TU1 (`reg.c`) stores a safe callback `cb_ok` into `struct ops.cb`; TU2 (`invoker.c`) calls a member-invoking contract (`resource_callback_member_invoked(o, ops.cb)`). Extract both via `extract_prepared_unit`, run `link_audit`. | Stage 2 merges `member_facts`; Stage 3 installs `member_run_facts::scoped`; `invoker.c::run` resolves `cb_ok` and reaches `Verdict::Safe` with `peak_loaded_fragments == 1`. |
| M2 | `linker_member_facts_demotes_when_second_unit_stores_unsafe_or_open_callback` | Same as M1, plus TU3 (`bad_reg.c`) stores a leaking callback `cb_leak` (or an opaque/function-pointer-param store) into `struct ops.cb`. | Merged `RunMemberFacts` includes TU3's store; `invoker.c::run` is demoted (`Unsafe` or `Unknown`, never `Safe`). |
| M3 | `linker_member_facts_fails_closed_when_any_unit_is_unread_or_missing_facts` | TU1 + TU2 from M1, plus TU3 with `preprocessing_error: Some(...)` and `member_facts: None`. | Stage 2 records TU3 in `unread`; member closure opens; `invoker.c::run` is `Verdict::Unknown` (fail-closed). |
| M4 | `linker_member_facts_respects_rule_110_stage_1_floor` | Same as M1, but TU2's fragment carries a Stage 1 `typed_audit` floored at `Verdict::Unknown` (simulating `gate_from_row`). | Even with merged `RunMemberFacts` installed in Stage 3, `invoker.c::run` stays `Verdict::Unknown` and exports no `inferred_summary`. |

### 3.3 Card `LINKER-SYNC-CENSUS` (Rules 10p / 10q)

| # | Test name | Setup | Expected assertion |
|---|-----------|-------|--------------------|
| Y1 | `linker_installs_merged_sync_facts_and_discharges_10p_and_10q_calls` | Two TUs calling `resource_loop_owner` (`10p`) and `resource_thread_sync` (`10q`) contracts, with manifests carrying `Discharged` `RunSyncFacts` for both `(caller, callee)` pairs. | Stage 2 merges `sync_facts`; Stage 3 installs `sync_run_facts::scoped`; both callers discharge to `Verdict::Safe`. |
| Y2 | `linker_sync_facts_fails_closed_on_single_refused_or_unresolved_site` | TU1 has `Discharged` for `(f, g)`; TU2 has `Refused` (or `Unresolved`) for `(f, g)`. | Merged `RunSyncFacts` does **not** admit `(f, g)`; caller stays `Verdict::Unknown`. |
| Y3 | `linker_sync_facts_fails_closed_when_any_manifest_lacks_sync_facts` | TU1 has `sync_facts: Some(...)`; TU2 has `sync_facts: None` (e.g. failed extraction). | Stage 2 merges to `None` (incomplete program); Stage 3 installs `None`; `10p`/`10q` caller stays `Verdict::Unknown`. |
| Y4 | `linker_sync_facts_respects_rule_110_stage_1_floor` | TU1 has `Discharged` `sync_facts` and a Stage 1 `typed_audit` floored at `Verdict::Unknown`. | Stage 3 keeps `Verdict::Unknown` (never promotes above Stage 1 floor). |

### 3.4 Card `LINKER-LINK-STANDING` (Rule 40)

| # | Test name | Setup | Expected assertion |
|---|-----------|-------|--------------------|
| L1 | `link_standing_admits_external_matching_signature_with_premise` | `helper.c` defines `void *ext_make(__SIZE_TYPE__ n)` (`External`, `home_linked: Some(true)`); `caller.c` declares the identical prototype (`caller_linked: Some(true)`), calls `ext_make(32)` and frees result; explicit `ExternalLinkPremise` maps `ext_make -> helper.c`. | `check_cross_unit_link_standing` returns `Ok(())`; `caller.c::use_ext` imports summary and reaches `Verdict::Safe`. |
| L2 | `link_standing_refuses_static_callee_even_with_premise` | `helper.c` defines `static void *ext_make(__SIZE_TYPE__ n)` (`FunctionLinkage::Internal`); `ExternalLinkPremise` names `ext_make -> helper.c`. | Refused (`StaticCallee`); `caller.c::use_ext` stays `Verdict::Unknown`. |
| L3 | `link_standing_refuses_unpremised_import` | Same as L1, but `ExternalLinkPremise::default()` (empty `homes`). | Refused (`UnpremisedImport`); `caller.c::use_ext` stays `Verdict::Unknown`. |
| L4 | `link_standing_refuses_unlinked_caller_or_home_and_dialect_mismatch` | Three subcases on L1: (a) `caller_linked: Some(false)` → `CallerNotLinked`; (b) `home_linked: Some(false)` → `HomeNotLinked`; (c) caller dialect `"C99"` vs home `"C11"` → `ConfigMismatch`. | All three refuse summary import; `caller.c::use_ext` stays `Verdict::Unknown` and refusal is recorded in `cross_unit_link_refusals`. |
| L5 | `link_standing_refuses_missing_or_mismatched_c_signature` | Two subcases on L1: (a) `caller.c` has no prototype (`call_type: None`) → `TypeUnavailable`; (b) `caller.c` declares `void *ext_make(int n)` while `helper.c` defines `void *ext_make(__SIZE_TYPE__ n)` (or differing `struct` canonical layout) → `TypeDiffers`. | Both refuse summary import; `caller.c::use_ext` stays `Verdict::Unknown` with the exact refusal reason. |
| L6 | `link_standing_is_checked_per_caller_not_globally` | `helper.c` exports `ext_make`; `good_caller.c` has matching signature + `caller_linked: Some(true)`; `bad_caller.c` has mismatched signature (or `caller_linked: Some(false)`). | `good_caller.c::use_good` is `Verdict::Safe`; `bad_caller.c::use_bad` is `Verdict::Unknown` with a recorded refusal; no cross-leakage. |

---

## 4. Implementation Checklist & Invariant Summary

- [ ] Bump `FRAGMENT_SCHEMA_VERSION` 14 → 15 (`function_fragment.rs`), `component_cache_key` tag (`function_linker.rs`), and `GATE_VERSION` (`linker_parity.rs`).
- [ ] Add `Clone`/`PartialEq`/`Eq`/`Serialize`/`Deserialize` to `RunMemberFacts` (`#[serde(skip)]` on lazy caches), `Serialize`/`Deserialize` + refusal tracking to `RunSyncFacts`, and `Serialize`/`Deserialize` to `CallType`.
- [ ] Encode `UnitFragmentManifest` via `UnitFragmentManifestWire` (`BinaryValue` for `member_facts`) to avoid `postcard` breakage on `MemberFacts::lifetime_source`'s `skip_serializing_if`.
- [ ] Populate `member_facts`, `sync_facts`, `link_exports`, and `caller_expectations` in Stage 1 while `PreparedTranslationUnit` is live, then `drop(prepared)`.
- [ ] Merge `member_facts` and `sync_facts` fail-closed across manifests in Stage 2; install via `member_run_facts::scoped` and `sync_run_facts::scoped` in Stage 3 while keeping `status_to_verdict(summary.status).join(floor)` (rule 110).
- [ ] Gate every cross-unit import per caller in Stage 3 via `check_cross_unit_link_standing` (rule 40) and thread `Derived` standing through `run_function_linker_route` (`current_route.rs`).
- [ ] Land all 17 tests (S1–S3, M1–M4, Y1–Y4, L1–L6) in `crates/qcore-c-gateway/tests/function_linker.rs`.
