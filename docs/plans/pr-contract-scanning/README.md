# PR contract scanning and incremental differential audit

> [!NOTE]
> **Current status (Model 1 landed; Models 2 and 4 open as prospective cards).**
> Model 1 (`--contract-scan-mode strict|signature|loose`) is implemented in
> `crates/qcore-audit/src/contract_revision.rs`, `current.rs`,
> `current_route.rs`, `current_cli.rs`, and `prepare.rs`. Models 2 and 4 below
> record the next implementation cards for revision-free, sound PR auditing
> against Fluent Bit pull requests.

## 1. Queue overview

| Order | Card ID | Model | Status | Goal |
|---|---|---|---|---|
| **M1** | `PR-CONTRACT-SCAN-MODES` | Model 1: Tiered contract matching | **Landed** | `--contract-scan-mode strict|signature|loose` with explicit `assumptions.scan_mode` and `drifted_callees` reporting; default `strict` remains byte-identical. |
| **M2** | `PR-CUSTODY-FINGERPRINT` | Model 2: Semantic custody-fingerprint matching | **Open (prospective)** | Replace brittle C-token `body_sha256` matching with a Stage-1 custody-summary hash so non-semantic PR edits stay in force without manual re-pinning while real ownership/lifecycle changes still fail closed. |
| **M4** | `PR-INCREMENTAL-DIFF-GATE` | Model 4: Incremental differential PR gate | **Open (prospective)** | Reuse cached `master` `.qc` fragments, re-extract only PR-modified units and reverse-dependency SCCs, and emit a structured `PrDiffReport` (`new_unsafe`, `verdict_regressions`, `drifted_callees`). |

---

## 2. Card specifications

### `PR-CUSTODY-FINGERPRINT` (Model 2 — open)

- **Problem**: Under `strict` pin mode, `c_identity::SourceSite` hashes raw
  normalized C tokens (`c-tokens-v1`) of each callee body. Any non-semantic PR
  change inside a contracted callee (logging, local variable rename, code move)
  triggers `PinMismatchReason::SourceChanged` and drops every caller to
  `Pending (contract-pin-mismatch)`. Conversely, `signature` mode ignores the
  body completely and relies on an explicit run assumption.
- **Data structures**:
  - `CustodyFingerprint` recorded alongside or in place of `body_sha256`:
    ```rust
    pub struct CustodyFingerprint {
        pub declaration_sha256: String,
        pub effect_summary_sha256: String,
    }
    ```
  - `effect_summary_sha256`: canonical SHA-256 of the callee's Stage-1
    extracted custody summary (`acquire`, `release`, `borrow`, `out_init`,
    `return_disposition`, and `@ENUM` site digests) produced by the
    `--function-linker` extractor.
- **Operation model**:
  1. When a callee's `declaration_sha256` matches and its `body_sha256`
     differs, extract the callee's Stage-1 custody summary and compute
     `effect_summary_sha256`.
  2. If `effect_summary_sha256` equals the reviewed fingerprint, keep the
     contract in force with **no** assumption weakening and **no** manual
     re-pinning.
  3. If `effect_summary_sha256` differs (or the callee body is unavailable /
     unsupported), fail closed (`PinMismatchReason::SourceChanged` → `Pending`)
     and surface the exact summary diff to the PR reviewer.
- **Acceptance criteria**:
  - Adding a `flb_plg_debug(...)` call or renaming a local inside a contracted
    callee preserves `effect_summary_sha256` and keeps callers `Safe`.
  - Removing a `flb_free(...)`, changing an error-return disposition, or
    dropping an out-parameter write changes `effect_summary_sha256` and fails
    closed (`Pending` / `SourceChanged`).
  - Zero `Unknown` → `Safe` flips on existing fixtures; default `strict` mode
    remains byte-identical.

---

### `PR-INCREMENTAL-DIFF-GATE` (Model 4 — open)

- **Problem**: Auditing an entire Fluent Bit checkout from scratch on every PR
  is too slow for CI feedback loops, and raw absolute counts hide whether a PR
  introduced a regression versus pre-existing `Unknown`s.
- **Data structures**:
  - `PrDiffReport`:
    ```rust
    pub struct PrDiffReport {
        pub base_revision: String,
        pub head_revision: String,
        pub contract_scan_mode: ContractScanMode,
        pub changed_units: Vec<String>,
        pub affected_sccs: Vec<String>,
        pub new_unsafe: Vec<VerdictDelta>,
        pub verdict_regressions: Vec<VerdictDelta>,
        pub drifted_callees: Vec<DriftedCallee>,
    }
    ```
  - Backed by the existing `--function-linker` binary `.qc` fragment store
    (`function-fragments/`) keyed by per-unit compile-task identity.
- **Operation model**:
  1. Warm/cache `.qc` fragments and baseline verdicts on the target base branch
     (e.g., Fluent Bit `master`).
  2. On a PR head, diff `compile_commands.json` + changed `.c`/`.h` inputs to
     identify `changed_units`.
  3. Re-extract only `changed_units` into `.qc` fragments, compute the
     reverse-callgraph SCC closure (`affected_sccs`), and re-link only those
     SCCs against the cached base fragments.
  4. Compare base vs. head verdicts using the 4-value lattice
     (`Safe < Pending < Unknown < Unsafe`) and emit `PrDiffReport`:
     - Hard fail on any `new_unsafe` (provisional `Unsafe` introduced by PR),
     - Flag `verdict_regressions` (`Safe → Pending/Unknown`),
     - Surface `drifted_callees` from `ContractScanMode::Signature` / Model 2.
- **Acceptance criteria**:
  - Single-file PR change re-extracts only affected TUs and produces identical
    verdicts to a cold full `--function-linker` run on the PR head.
  - Emits machine-readable JSON (`pr-diff-report.json`) + concise CI summary
    with exit status non-zero on `new_unsafe`.
  - Respects `AGENTS.md` hard invariants: unknowns remain in the denominator;
    provisional `Unsafe` is never claimed as a confirmed upstream defect
    without validation.
