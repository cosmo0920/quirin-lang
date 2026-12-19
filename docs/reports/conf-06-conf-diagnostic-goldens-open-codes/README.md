# CONF-06 / CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES: no open code left in the diagnostic-golden ledger

Card CONF-06, rank 3 of the live conformance queue (rows R09 and R04). Base
`0a17d0991`, implementation commit `acb010d76`. Test and fixture change only: no
verdict, pin, lock, digest or expected outcome moves, nothing under
`crates/*/src` or `compiler/src` changes, and there is no Lean change.

**Increment.** The 38 codes that CONF-03 left `open` in the diagnostic-golden
ledger are all accounted for. Six gain a driver-level golden as the primary
diagnostic: `Q610`, `Q622`, `Q625` and `Q626` on `source.mutex.guard.v1`,
`Q660` on `source.bitfield-concurrency.v1`, and `Q703` through a test verifier
registry. Four are `secondary`: `Q621`, `Q651`, `Q655` and `Q656` are pinned as
non-primary diagnostics, and no source input makes them primary. The other 28
are `model-api-only`. Each names the model test that reaches it, and/or the
tokens whose absence from the driver-path lowering makes it unreachable. The
test checks both. The corpus now pins 128 of the 167 §L21 codes as primary
diagnostics through 140 cases, and pins the 145 (route, code) pairs that its
vectors contain.

## Check before building

The follow-up was still open at base. `goldens.json` listed the same 38 `open`
codes as the tracker text, and no case named any of them as its primary code.

## What changed

| File | Change |
|---|---|
| `compiler/tests/diagnostic_goldens.rs` | Adds a test verifier registry (`alleging-provider`), two ledger classes (`model-api-only` and `secondary`), and their checks. Adds the (route, code) pair census and a self-test of the new readers. |
| `compiler/tests/fixtures/diagnostic_goldens/goldens.json` | Adds 7 cases. Rewrites the 38 `open` entries (32 remain, the other 6 are now golden). Adds `route_code_pairs` (145 entries). |
| `compiler/tests/fixtures/diagnostic_goldens/<case>/*.in` | 7 new inputs. They use the `.in` suffix, as CONF-03's do. |
| this directory | Report, amendments, the ledger script (`scripts/ledger.py`), the mutation harness (`scripts/mutations.py`) and its 13 logs (`mutations/`). |

### New cases

| Case | Route | Primary | Other diagnostics pinned |
|---|---|---|---|
| `Q610-a-guard-reads-a-footprint-its-mutex-does-not-protect` | `source.mutex.guard.v1` | `Q610` UnprotectedFootprint | none |
| `Q622-an-unranked-nested-lock-is-an-unsupported-construct` | `source.mutex.guard.v1` | `Q622` NestedProtectingMutex | none |
| `Q625-a-module-that-ranks-only-some-mutexes-is-refused` | `source.mutex.guard.v1` | `Q625` MixedLockRankDeclaration | `Q600` UnknownMutex |
| `Q626-a-growth-outside-an-open-invariant-is-refused` | `source.mutex.guard.v1` | `Q626` ProtectionGrowthOutsideOpenInvariant | none |
| `Q613-a-child-grows-a-generation-it-did-not-create` | `source.mutex.guard.v1` | `Q613` InvariantOpenAtUnlock | `Q619`, **`Q621`** MutexAuthorityNotConserved, `Q613`, 5 × `Q600` |
| `Q660-two-workers-writing-one-field-overlap` | `source.bitfield-concurrency.v1` | `Q660` OverlappingFootprints | none |
| `Q703-an-unvalidated-provider-allegation-is-named` | the sequential cleanup route | `Q703` | `Q701` |

The `Q703` case names `"registry": "alleging-provider"`. The test defines that
registry: one built-in provider, `example.alleging`, which answers every
evidence-v2 request with `Unsafe` and no evidence. The core turns the
allegation into `QP010` and the scope into `Q703`, and the verdict stays
non-Safe (`Q701`). It is compiled through the public
`compile_files_with_registry`, and an unknown registry name fails the case. A
case without the option still uses the first-party registry, so no existing
case changes.

## Code accounting (167 codes)

- **Golden as primary (128):** CONF-03's 122 plus `Q610`, `Q622`, `Q625`,
  `Q626`, `Q660` and `Q703`.
- **Backstop (7):** unchanged (`Q031`, `Q035`, `Q049`, `Q056`, `Q067`, `Q088`,
  `Q089`).
- **Secondary (4).** Each is pinned in the vector of the case it names, and
  the test checks that.
  - `Q621`: only a growth by a non-creator child reaches it from source. The
    refused growth leaves the child's section open, so the same trace also
    refuses at `Q613`, which sorts first. The checker's diagnostics are a
    `BTreeSet` ordered by variant, and `InvariantOpenAtUnlock` precedes
    `MutexAuthorityNotConserved`. The other `Q621` sites cannot be reached:
    the root holds every share in full and destroys every generation itself.
  - `Q651`, `Q655`, `Q656`: these follow a refused layout contract. They are
    already pinned after `Q657` in CONF-03's `Q657` case. The bit-field route
    builds each allocation from a declared record and each handle from its own
    allocation, so a layout refusal always comes first.
- **Model-API-only (28).** No driver input reaches these codes. The reason is
  measured from the lowering source and cited in each ledger entry:
  - `Q001`: no driver-path call presents an `Index` refusal generically. Every
    `Index` refusal is an explicit `Q016`. Absent token: `SemanticPass::Index`
    in `qcore-verification/src`, `compiler/src` and `whole_program.rs`.
  - `Q307`–`Q309`: both region lowerings admit only `discharge` in a handler.
    Neither sets a fallible destructor nor builds `Defer`,
    `MoveToErrorPayload` or `DropPayload` (absent tokens checked).
  - `Q618` (no source form of `ExtendProtection`) and `Q620` (no
    `TransferCustody`) have their absent tokens checked. `Q623` cannot be
    reached because generations are destroyed only at scope exit. `Q627`
    cannot be reached because `mint_invariant` is strictly increasing.
  - `Q650`, `Q652`–`Q654`, `Q658`, `Q659`, `Q662`, `Q663`, `Q665`–`Q667`: the
    driver reaches `DisjointFootprintsV1` only through the bit-field route
    (one object, generation 1, count 1, element 0) and the socket cell route
    (descriptor aliases only). `source_mutex_footprint.rs` has no driver
    caller. The absent event constructors are checked per file.
  - `Q670`–`Q677`: `qcore_core::region_task_credit` has no caller in any
    driver-path crate. The absent tokens `region_task_credit` and
    `check_region_task_program` are checked in qcore-frontend,
    qcore-verification, compiler and qcore-c-gateway sources.
  - `Q702`: composition raises `QP012`/`QP013` only for conflicting
    assumptions, conflicting claims, or one obligation under two bounds. None
    of these can arise through `verify_dispatch`, whatever the registry:
    - tasks carry empty assumptions, and the core rejects evidence whose
      `assumptions_used` differs from the request's;
    - v2 certificates carry no claims, and every v1 claim must hold;
    - an obligation identifier encodes its capability, and every obligation
      of one capability has one bound.
- **Open (0).**

### What the test now checks

- A `secondary` entry names at least one case, and each named case's pinned
  vector contains the code.
- A `model-api-only` entry names model tests and/or absent tokens. Each test
  named as `PATH::FN` must be a tracked file defining `fn FN(` directly under
  `#[test]`. Each absent token must occur in none of the tracked `.rs` files
  under its paths. Whole comment lines and inline `#[cfg(test)]` modules are
  ignored. A path that names no tracked Rust source fails, so a renamed
  lowering cannot make the check pass vacuously.
- No exempt code other than a `secondary` one appears in any pinned vector. A
  code claimed unreachable that the corpus reaches therefore fails. This also
  binds the 7 backstops.
- Only `model-api-only` entries name tests or tokens, and only `secondary`
  entries name cases.
- `route_code_pairs` equals the set of `ROUTE :: CODE` pairs over every
  diagnostic of every pinned vector.

## The (route, code) pair matrix: scope decision

The discharge condition offers two options: one golden per reachable pair, or
a recorded scope decision. This card records the scope decision. **One golden
per code and at least one per route suffices.** The pairs those goldens reach
are pinned as an exact census, so a pair can neither appear nor disappear
unnoticed. Two reasons stand behind the decision:

- The reachable pair set has no oracle. Which codes a route can emit is decided
  by each route's lowering, and the only way to establish a pair is to
  construct an input for it, as done here code by code.
- The census covers the property the matrix was meant to protect. A route
  change that moves any pinned diagnostic to a different route or code changes
  `route_code_pairs` and fails the test.

The census has 145 pairs over 20 routes and the route-less cases. It is pinned
from the driver's own output, and the test compares it byte for byte.

## Controls

Every new check was mutated once through the manifest, and every mutation was
rejected. Each run used `cargo test -p qcore-compiler --test
diagnostic_goldens` and exited 101. The harness is `scripts/mutations.py`, and
each log under `mutations/` names the failing assertion. The harness restores
the manifest bytes after each mutation and asserts that it did.

| # | Mutation | Rejected by |
|---|---|---|
| m1 | `Q651` reclassified `model-api-only` | "exempt as `model-api-only` but a pinned vector reaches it" |
| m2 | a `Q670` absent token set to `fn ` | "occurs in driver-path source" |
| m3 | `Q623` names a missing model test | "no model test" |
| m4 | `Q307` names a helper fn that is not `#[test]` | "no model test" |
| m5 | `Q621` names a case that lacks it | "does not pin it" |
| m6 | a pair dropped from the census | pair equality |
| m7 | a pair added to the census | pair equality |
| m8 | the `Q703` case loses its registry | golden comparison (`Q700` observed) |
| m9 | an unknown registry name | "unknown test registry" |
| m10 | `Q627` with neither model test nor token | "names its model test or its absent tokens" |
| m11 | an absent-token path that names no file | "names no tracked Rust source" |
| m12 | a backstop names a model test | "only a model-API-only code names model tests" |
| m13 | a new golden code also exempt | "is both golden and exempt" |

`the_table_and_emission_readers_fail_closed` adds checks on the new readers. A
token that occurs only in a doc comment or an inline test module is not seen.
A token in a trailing comment on a code line is still seen. A helper fn and a
missing file are not accepted as model tests.

## Findings

1. **Q309 has no witness at any level.** No model test constructs
   `ErrorRegionError::ResourceInPayloadAndCleanupPack`; only the code maps
   test it. In `error_region` a resource moved to the payload loses its
   cleanup action and cannot be reacquired, so the check reads as defensive.
   This was not proved, and it is registered as `ERROR-REGION-Q309-WITNESS`.
2. **`Q651`, `Q655` and `Q656` were already pinned** by CONF-03's `Q657` case
   as non-primary diagnostics. The CONF-03 ledger listed them as open because
   it accounted for primary codes only.

## Row edits for the integrator

- **R09** `remaining_boundary`: replace "A diagnostic golden corpus pins
  122/167 codes, with all 20 routes exercised, and the §L21 table is checked
  against the emission sites and the Lean model in both directions; 38 codes
  are open (CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES) and 7 are named backstops
  (CONF-03)." with "A diagnostic golden corpus pins 128/167 codes as primary
  diagnostics, with all 20 routes exercised and its 145 (route, code) pairs
  pinned as a census, and the §L21 table is checked against the emission
  sites and the Lean model in both directions; of the other 39, 7 are named
  backstops, 4 are pinned only as secondary diagnostics and 28 are
  model-API-only, each with a checked model test or absent-token witness
  (CONF-03, CONF-06)." Add evidence
  `docs/reports/conf-06-conf-diagnostic-goldens-open-codes/README.md`.
- **R04**: no text change. Its Q500 sentence is unchanged by this card. Remove
  the `CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES` entry from acceptance.json
  `open_followups`, and add a `closed_followups` entry with `closed_by`
  `["CONF-06"]`.

## Still open

- `ERROR-REGION-Q309-WITNESS` (new; finding 1).
- `Q621` cannot be the primary diagnostic of any source input. That is
  measured and recorded, and it is not a follow-up.

## Files likely to conflict

- `compiler/tests/fixtures/diagnostic_goldens/goldens.json` and
  `compiler/tests/diagnostic_goldens.rs`: any card that adds a golden, moves a
  pinned refusal, or adds a source form for a `model-api-only` code. Such a
  card must re-pin, update `route_code_pairs`, and move the code out of the
  ledger. The absent-token check fails until it does.
- `docs/reports/INDEX.md` (generated).

## Gate

Scoped card gate: `sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
python3 scripts/gate_scope.py --base 0a17d0991 --out private/gate`. The
results are in the hand-back.

| Command | Exit | Counts |
|---|---|---|
| `cargo test -p qcore-compiler --test diagnostic_goldens` | 0 | 4 passed |
| `cargo clippy -p qcore-compiler --tests --target x86_64-pc-windows-msvc -- -D warnings` | 0 | no warnings |
| `cargo clippy -p qcore-compiler --test diagnostic_goldens -- -D warnings` | 0 | no warnings |
| `cargo fmt -p qcore-compiler -- --check` (changed file) | 0 | |
| LLP64 fixture scan over the changed paths | 0 | 0 hazards |
| `scripts/mutations.py` | 0 | 13/13 rejected |
