# Cross-Module Fragment & Pointer Linking — Specification and Test Plan (`FPL-E2E`)

Standalone specification and test-plan report covering Cards 3–6 of the
[fragment linking plan](../../plans/fragment-linking/README.md) and their Lean
parity proof. This document defines the module boundaries, exact fail-closed
invariants, integration points with binary `.qc` schema v15
(`function_fragment.rs` / `function_linker.rs`), remaining queued cards
(Cards 1–2), and verification matrix.

> [!NOTE]
> **Evidence boundary.** This report records the architecture, invariants, and
> test plan for the core engines and Lean model of Cards 3–6. It does not claim
> Fluent Bit corpus verdict movement; corpus census (Card 1) and persisted
> fragment symbol tables (Card 2) remain prerequisites before any end-to-end
> corpus measurement is published.

## 1. Delivered Modules and Lean Proof

| Card | Name | Artifact | Scope | Verdict movement |
|---|---|---|---|---|
| 3 | `FRAGMENT-PARTIAL-LINK` | `crates/qcore-c-gateway/src/fragment_partial_link.rs` | `ld -r`-style partial link over function symbols, state transitions (`undefined` → `resolved` → `discharged`), order-independent merge, `--no-undefined` final close-out | Only rows waiting exclusively for a resolved callee (when opted in) |
| 4 | `CROSS-MODULE-POINTER-PLACE-IDENTITY` | `crates/qcore-c-gateway/src/cross_module_place.rs` | Canonical cross-TU identity for global pointer objects and record-field places (`T.f`) under target, layout, and type equality | None (identity layer) |
| 5 | `CROSS-MODULE-POINTER-USE-SUMMARY` | `crates/qcore-c-gateway/src/cross_module_use_summary.rs` | Per-fragment, per-place summary of stores, reads, borrows, releases, and escapes with an absorbing `Open` element | None (summary layer) |
| 6 | `CROSS-MODULE-POINTER-LINK` | `crates/qcore-c-gateway/src/cross_module_pointer_link.rs` | Closed-world place linker across a complete TU set; initial discharge for a field place with one storing owner and one releasing unit | Only rows waiting for a discharged place (when opted in) |
| Lean | Cross-module link parity | `proof/QCore/CrossModulePointerLink.lean` | Mechanized model and theorems over `QCore.VerdictSemigroup.V` (§L21.2): partial-link order independence, `Open` absorption, refusal monotonicity, selective discharge soundness, no cross-unit `Unsafe` promotion | Formal parity (zero placeholders, zero project axioms) |

## 2. Module Specifications

### 2.1 `fragment_partial_link.rs` (`FRAGMENT-PARTIAL-LINK`)

Implements linker-style partial resolution (`ld -r`) and final close-out
(`--no-undefined`) for function symbols and their waiting obligations:

- **Obligation lifecycle:** Every waiting obligation transitions strictly
  along `undefined` → `resolved` → `discharged`, or terminates in `refused`
  (which publishes `Unknown` with a named refusal reason).
- **Resolution requires link standing, not name matching:** A definition
  resolves a use only when backed by explicit link facts (rule 40 / derived
  `prepare --link` `quirin-link-resolution/1` or explicit
  `ExternalLinkPremise`), compatible canonical C signatures, equal target and
  compile/macro configuration, and verified fragment digests.
- **Linked means well-defined, not `Safe`:** Moving an obligation from
  `undefined` to `resolved` supplies the callee fact; the waiting obligation
  must still be re-decided against that fact to reach `discharged`.
- **Selective discharge vs. `relink_never_promotes`:** A row may reach `Safe`
  after linking only when *every* waiting obligation is `discharged` and every
  non-waiting part of the row is already `Safe`. All non-waiting portions retain
  the existing `QCore.FunctionLinkerParity.relink_never_promotes` floor.
- **Partial vs. final link:** A partial link records resolved definitions,
  refusals, and remaining named undefined symbols without ever publishing
  `Safe` for a row that still waits. Final `--no-undefined` close-out maps any
  remaining `undefined` or `refused` obligation to `Unknown`.

### 2.2 `cross_module_place.rs` (`CROSS-MODULE-POINTER-PLACE-IDENTITY`)

Defines a canonical, layout-checked identity for pointer-bearing places that
cross translation units:

- **Supported place kinds:**
  1. External-linkage global pointer objects (`Global`).
  2. Struct record-field places (`RecordField`, written `T.f`).
- **Equality preconditions:** Two units refer to the same place identity only
  when target triple/ABI, compile/macro configuration identity, canonical type
  spelling, and verified record layout (struct size, alignment, field offset,
  field size/type) agree exactly.
- **Field-vs-object discipline:** `T.f` identifies a *place schema* across
  instances of `T`, never a single runtime allocation. Linking `T.f` relates
  operations on that field across units without proving alias equality between
  two distinct `T` objects.

### 2.3 `cross_module_use_summary.rs` (`CROSS-MODULE-POINTER-USE-SUMMARY`)

Summarizes each fragment's pointer actions per canonical place into a
mergeable lattice with an absorbing top element:

- **Tracked actions:** Per-place counts/sets of `store` (ownership/value
  install), `read`, `borrow`, `release` (free/teardown), and `escape`
  (address-taken or opaque handoff).
- **Absorbing `Open` summary:** Any unmodeled access, write through an unread
  access path, indirect/aliased mutation, opaque callback escape, or missing
  CFG collapses the place summary to `Open`. Merging `Open` with any concrete
  summary yields `Open`.

### 2.4 `cross_module_pointer_link.rs` (`CROSS-MODULE-POINTER-LINK`)

Aggregates per-fragment use summaries across a closed set of translation units
to decide cross-unit pointer-place obligations:

- **Closed-world precondition:** Every translation unit in the linked binary's
  closure must be present, manifest-verified, and free of open dynamic
  boundaries (`dlopen`, unresolved shared objects, or missing units).
- **Initial discharge rule (single owner / single releaser):** A record-field
  place `T.f` is eligible for cross-unit discharge only when, across the closed
  unit set:
  1. Place identity checks pass across all participating units (no layout,
     target, union, bit-field, or cast refusals).
  2. No unit contributes an `Open` summary or opaque escape for the place.
  3. Exactly one storing owner unit defines/populates the place and exactly
     one releasing unit tears it down (with all other units restricted to
     non-escaping reads/borrows).
  4. The place is not used across threads outside the existing race and mutex
     checks (`RunSyncFacts` / `10p`–`10q`).
  5. Re-deciding the waiting obligation against the linked place facts succeeds.
- **Fail-closed fallback:** Any violation of (1)–(5) leaves the waiting
  obligation `Unknown` with its specific refusal reason.

### 2.5 `proof/QCore/CrossModulePointerLink.lean`

Formalizes the cross-module fragment and pointer-link state machines over
`QCore.VerdictSemigroup.V` (§L21.2):

- **Partial-link algebra:** Merge of partial-link states is associative and
  commutative (order-independent `ld -r`), and conflicts/refusals are monotone
  (a refusal can never be erased by merging another unit).
- **`Open` absorption:** Merging `Open` with any place use summary yields
  `Open` on both sides, blocking closed-world discharge.
- **Main discharge theorem:** A linked `Safe` verdict holds only if every
  waiting obligation is `discharged` and the non-waiting baseline is `Safe`;
  any `undefined`, `refused`, `Open`, or missing-unit state yields at least
  `Unknown`.
- **No cross-unit `Unsafe` promotion:** Cross-module link resolution never
  escalates a `Safe`, `Pending`, or `Unknown` obligation into `Unsafe`.
- **Audit hygiene:** Registered in `Audit*` with zero `sorry`/placeholders and
  zero project axioms.

## 3. Exact Invariants Enforced

Every card (3–6) and its Lean model enforces the following eight invariants:

1. **Order-independent `ld -r` partial link.** Combining partial links in any
   permutation or tree grouping produces the identical symbol/place table,
   refusal set, undefined set, and final verdicts. Mutually dependent (cyclic)
   fragments start `undefined`, never assumed `Safe`, and a partial link never
   publishes `Safe` for a row with remaining waiting obligations.
2. **Duplicate, weak, common, interposed, layout, macro-config, and target refusal.**
   Duplicate definitions, weak/common/interposed bindings, mismatched targets,
   mismatched compile/macro configurations, mismatched signatures, or differing
   record layouts are refused fail-closed (`Unknown`) with an explicit reason.
   A C symbol name alone never resolves a cross-unit reference.
3. **Union, bit-field, and record-cast refusal.** Any place whose access path
   traverses a C `union`, a bit-field member, or a record type cast is refused
   fail-closed and excluded from cross-unit place identity and discharge.
4. **Absorbing `Open` use summaries.** `Open ⊔ s = s ⊔ Open = Open`. Any write
   through an unread access, unmodeled CFG construct, indirect alias mutation,
   or opaque escape marks the place `Open` and prevents discharge across the
   entire link.
5. **Closed-world single-owner / single-releaser discharge.** Initial pointer
   place discharge applies only to a verified closed set of units where the
   place has one storing owner, one releasing unit, no `Open` summaries, and no
   unverified cross-thread sharing (places shared across threads remain under
   the race and mutex checks).
6. **`dlopen` / shared-object / missing-unit refusal.** Any `dlopen` boundary,
   unresolved shared object, or missing translation unit marks every symbol or
   place it can define or use as open and refuses closed-world discharge to
   `Unknown`.
7. **No cross-unit `Unsafe` accusations.** Cross-unit linking never produces an
   `Unsafe` verdict from cross-module ambiguity or conflict; cross-unit
   accusations stay `Unknown` until a single validated reachable path and a
   single concrete object are established.
8. **Opt-in and byte-identical when off.** Cross-module partial linking and
   pointer-place linking are strictly opt-in. With the feature disabled,
   `quirin-audit extract`, `link-audit`, and `current --function-linker` are
   byte-identical to baseline.

## 4. Connection to Schema v15 (`function_fragment.rs` / `function_linker.rs`) and Remaining Cards

### 4.1 Integration with Existing Pipeline (Schema v15)

Cards 3–6 layer directly onto the existing v2/v15 fragmented function linker
without altering default behavior:

- **`crates/qcore-c-gateway/src/function_fragment.rs`** (binary container
  `BINARY_FORMAT_VERSION = 2`, `FRAGMENT_SCHEMA_VERSION = 15`):
  - Supplies `UnitIdentity` (unit label, raw/preprocessed source SHA-256,
    compile-task SHA-256, dialect) used for target/config/digest identity checks.
  - Supplies `UnitFragmentManifest` carrying `unit_contracts_digest`,
    `unit_gate` (rule 110 floor), `member_facts` (`RunMemberFacts`),
    `sync_facts` (`RunSyncFacts` for `10p`/`10q` thread/mutex guards),
    `link_exports` (`CalleeExportStanding`), and `caller_expectations`
    (`CallerLinkExpectation`).
- **`crates/qcore-c-gateway/src/fragment_link_standing.rs`** (rule 40):
  - `check_cross_unit_link_standing` provides the canonical signature,
    external-linkage, and compile-configuration standing checks reused by
    `fragment_partial_link.rs`.
- **`crates/qcore-c-gateway/src/function_linker.rs`**:
  - `LinkPlan`, `ExternalLinkPremise`, SCC scheduling, and surgical relinking
    remain the execution driver. When opted in, `fragment_partial_link.rs`
    extends the linker's `--link-map` premise input with derived executable
    link facts (`prepare --link`, `quirin-link-resolution/1`) and selective
    waiting-obligation discharge, while `QCore.FunctionLinkerParity`
    (`relink_never_promotes`) continues to floor every non-waiting obligation.

### 4.2 Remaining Queued Cards and Prerequisites

| Card / Prerequisite | Relationship to Cards 3–6 |
|---|---|
| Card 1: `CROSS-MODULE-POINTER-CENSUS` | Measures undefined symbols and cross-unit pointer places on Fluent Bit `1a9b0d532` by kind, and identifies rows blocked alone, establishing the pre-implementation prediction baseline before any corpus verdicts move. |
| Card 2: `FRAGMENT-SYMBOL-TABLE` | Persists defined/undefined symbols and relocation use sites (CFG node, operand, waiting obligation) in every `.qc` fragment and manifest (requiring a deliberate schema bump above v15) and teaches `link-audit` to list remaining undefined symbols. |
| Prerequisite: `FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET` | Needed before wiring Card 3 into full `link-audit` runs so component reads carry explicit target identity rather than targetless manifests. |

## 5. Test Plan and Verification Matrix

| Area | Verification Case | Expected Outcome |
|---|---|---|
| Partial-link order independence | Merge partial links `[A, B, C]` across all 6 permutations and both `(A+B)+C` / `A+(B+C)` groupings | Identical resolved map, undefined set, refusal set, and final verdicts |
| Partial-link cycle handling | Mutually dependent fragments `f <-> g` linked partially and finally | Start `undefined`; never assumed `Safe`; partial link never publishes `Safe` |
| Link-standing refusals | Duplicate external defs, weak/common/interposed defs, mismatched target/config/layout/signature, name-only match without premise | Refused fail-closed to `Unknown` with specific refusal reason |
| Place-identity refusals | `union` member place, bit-field place, struct-cast place, mismatched field offset/size across TUs | Refused fail-closed; never unified across units |
| `Open` summary absorption | Combine `Open` with store/read/borrow/release in both orders; trigger unread-access write and opaque escape | Result is `Open`; closed-world discharge refused (`Unknown`) |
| Closed-world pointer link | 2–3 TU closed set with 1 storing owner, 1 releaser, ≥0 read/borrow units, no `Open`, single-threaded | Waiting place obligation transitions `undefined` → `resolved` → `discharged` |
| Open-world / multi-owner refusals | Add second storing owner, second releaser, `dlopen` marker, shared-object open boundary, or omit a TU | Closed-world discharge refused (`Unknown`); never `Safe` and never `Unsafe` |
| No cross-unit `Unsafe` | Conflicting definitions, missing owner, or ambiguous cross-unit release | Stays `Unknown` (never promoted to `Unsafe`) |
| Opt-in byte-identity | Run default `extract` / `link-audit` / `current --function-linker` with cross-module linking off | Byte-identical output to pre-change baseline |
| Lean parity & audit | `lake build` on `QCore.CrossModulePointerLink` and `Audit*` | Exits 0; zero `sorry`, zero project axioms |
| Report & plan hygiene | `python3 scripts/check_report_hygiene.py` | Exits 0 |
