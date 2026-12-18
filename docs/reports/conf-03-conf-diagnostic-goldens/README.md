# CONF-03 / CONF-DIAGNOSTIC-GOLDENS: a code-level diagnostic golden corpus and the §L21 ownership check

Card CONF-03, rank 3 of the [conformance queue](../conformance-reconciliation/queue.json)
(rows R09 and R04). Base `243d6bb1b`. Test, fixture and Lean change only: no
verdict, pin, lock, digest or expected outcome moves, and the one change under
`crates/*/src` is a read-only accessor (below).

**Increment.** `compiler/tests/diagnostic_goldens.rs` pins 133 refusals through
the public driver (`compile_files`), each with its whole diagnostic vector
(code, file, line, column, message) and the source route the driver selects.
They cover 122 of the 167 `Q` codes the spec §L21 master table allocates and
all 20 named source routes. A second test requires the codes named at emission
sites, the §L21 table and the new Lean model `QCore.DiagnosticOwnership` to be
one set with one owner per code. It fails on an emitted code the table does not
list and on a table code that nothing emits. The remaining 45 table codes are
listed in the manifest's `not_golden` ledger, each with a reason: 7 are
self-certificate backstops and 38 are open. V03's four `Q500`-only rows are now
pinned, and three of them **no longer refuse at `Q500`** (finding 1).

## What changed

| File | Change |
|---|---|
| `compiler/tests/diagnostic_goldens.rs` | New. Four tests: the golden comparison, the ownership check, the code/route accounting, and a self-test of the readers. |
| `compiler/tests/fixtures/diagnostic_goldens/goldens.json` | New manifest (`qcore-diagnostic-goldens/1`): 133 cases, the `not_golden` ledger (45 codes) and `routes_not_golden` (empty). |
| `compiler/tests/fixtures/diagnostic_goldens/<case>/*.in` | New. 130 input files. Inputs that are byte-identical to an existing tracked fixture reference it instead (31 references, e.g. `../ct/CT23/case.qr`). The `.in` suffix keeps the golden inputs out of the `.qr`/`.qcore` censuses (`qr_lexical_selector_census`, `qr_print_route_census`, `std_socket_inet`). Those censuses never saw these inputs, which were inline strings in Rust tests, so the suffix keeps them as they were. |
| `crates/qcore-verification/src/driver.rs` | **Behaviour-preserving addition.** `selected_source_route(&[SourceFile]) -> Option<&'static str>` repeats the compile path's staging, mode and first-match `source_routes::select`, and returns the route name. `source_route_names()` lists the distinct names of `SOURCE_ROUTES`. Neither function lowers, checks or publishes anything, and no existing function changed. |
| `proof/QCore/DiagnosticOwnership.lean`, `proof/AuditDiagnosticOwnership.lean` | New Lean model of the §L21 table and its audit. |
| `proof/QCore.lean` | Regenerated (`gen_lean_roots.py`). |
| this directory | Report, mutation harness (`scripts/mutations.py`) and its 11 per-mutation logs (`mutations/`), amendments. |

## How the corpus was built

The inputs were not invented. A temporary hook in the driver (never committed)
recorded every refusal that `cargo test -p qcore-compiler -p qcore-verification`
produced: 6,368 refusals. For each primary code the smallest input was kept. It
had to use relative paths, snapshot loading and no target. Option-dependent
codes (`extern_contracts`, `native_libraries`, `native_library_headers`) were
then re-harvested with their options recorded. Each case's `note` names the
workspace test it came from. Seven cases were added so that four routes the
smallest-input rule missed are each exercised: `source.quant-variant.v1`,
`source.ffi.v1`, `source.epoch.tasks.v1` and `source.resource-calls.v1`. The
pinned vectors are what the driver at this tree emits; the test compares them
byte for byte.

Scope reading of the discharge condition: "at least one input per emitted Q code
on every source route" is implemented as one golden per source-reachable code,
**and** every route exercised by at least one golden. It is not one golden per
(route, code) pair. A pair matrix would be several hundred cases, and most
pairs cannot be reached at all. That remainder is recorded in the successor
follow-up.

## Theorems (`QCore.DiagnosticOwnership`)

| Theorem | Statement |
|---|---|
| `table_lists_167_codes` | The table's bands list 167 codes. |
| `every_table_code_has_one_owner` | Every listed code lies in exactly one band, so no code is owned twice (diagnostics constraint 1). |
| `every_band_is_well_formed` | `lo ≤ hi` for every band. |
| `unlisted_codes_have_no_owner` | `owner?` is `none` for `Q712` (revision 0.2's superseded table), `Q101`, `Q301`, `Q402` and `Q704`. This is the fail-closed reading. |
| `sample_owners` | The owners of `Q500`, `Q020`, `Q021`, `Q100`, `Q103`, `Q202`, `Q074` and `Q677`, including both halves of the two-pass rows. |
| `listed_code_owner_contains` | When `owner?` names a pass, a band of that pass contains the code. |

Audit: `AuditDiagnosticOwnership.lean` passes under `gate_lean.py`. Each theorem
depends on no axioms or only on `propext`/`Quot.sound`; there is no `sorry` and
no project axiom.

**Rust binding.** `emitted_codes_are_exactly_the_section_l21_table_and_the_lean_model`
parses the Lean `bands` block between its `bands:start`/`bands:end` markers and
requires it to equal the spec table code for code and owner for owner. The spec
table is read from the `### 2. Master Pass Ownership Summary Table` section; a
row naming two passes assigns its bands in order. The test also requires the
set of `"Qnnn"` literals in the tracked non-test source of `qcore-core`,
`qcore-frontend`, `qcore-verification` and `compiler/src` to equal that set.
Inline `#[cfg(test)]` module bodies are stripped first.

## Controls

Every check was mutated once and every mutation was rejected (measured once).
The harness is `scripts/mutations.py`; its per-mutation logs are under
`mutations/`. Each mutation rewrote the input's bytes and restored them, and the
round trip was asserted.

| # | Mutation | Rejected by |
|---|---|---|
| m1 | an expected column + 1 | golden comparison |
| m2 | an expected message + one space | golden comparison |
| m3 | a pinned route changed | route comparison |
| m4 | `Q500` both golden and exempt | accounting |
| m5 | `Q001` dropped from `not_golden` | accounting ("neither golden nor exempt") |
| m6 | the V03 `Q500-3` case removed | accounting ("V03 row Q500-3 has no golden") |
| m7 | Lean `Q103` owner changed to `usage` | Lean/spec equality |
| m8 | Lean band `700..704` | Lean/spec equality |
| m9 | spec band `Q700`–`Q704` | "table codes neither golden nor exempt: Q704" |
| m10 | spec `Q500` row renamed `Q501` | "emitted codes absent from the spec §L21 ownership table: Q500" |
| m11 | a route both exercised and exempt | route accounting |

`the_table_and_emission_readers_fail_closed` adds three checks. Unowned codes
are not in the table. A code named only inside an inline test module, with a
`"}"` string literal in it, is not counted as emitted. A `;`-terminated
`#[cfg(test)] mod x;` keeps the code that follows it.

## Code accounting (167 codes)

- **Golden (122).** Every code with a driver-level input in the workspace
  suites.
- **Backstop (7):** `Q031`, `Q035`, `Q049`, `Q056`, `Q067`, `Q088`, `Q089`. Each
  fires only when the driver's own freshly derived certificate fails
  rederivation, when a premise tripwire trips, or when the reference
  interpreter or backend disagrees with the checker. No source input reaches
  them without a checker defect. The manifest names the site of each.
- **Open (38):** `Q001`, `Q307`–`Q309`, nine `CheckedMutexInvariantV1` codes
  (`Q610`, `Q618`, `Q620`–`Q623`, `Q625`–`Q627`), fifteen `DisjointFootprintsV1`
  codes (`Q650`–`Q667`, less those reached), eight region/task-credit codes
  (`Q670`–`Q677`), and `Q702`/`Q703`. No driver-level input in the workspace
  suites reaches them. Most are exercised by their model's own unit tests. A
  source input has not been constructed. These codes are the successor
  follow-up `CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES`.

## Findings

1. **V03's `Q500`-only rows have moved.** The V03 probes, run verbatim or as
   the stated CT01 edits, now give:

   | Row | Probe | V03 recorded | Now (pinned) | Route |
   |---|---|---|---|---|
   | Q500-1 | S10 | `Q500` `let` must use `qcore_acquire(...)` | `Q020` `source.scalar-calls.v1: immutable locals require i32` | `source.scalar-calls.v1` |
   | Q500-2 | S21 | `Q500` structured control flow … | `Q044` one arm returns and the other falls through … (`IF-ARM-RETURN-NESTED`) | the sequential cleanup route |
   | Q500-3 | T17 | `Q500` unsupported task local type | `Q500` unsupported task local type (unchanged) | the scoped-task route |
   | Q500-4 | T20 | `Q500` only copy i32 and move own<Buffer> … | `Q600` the transferability judgment refuses this capture … | the scoped-task route |

   Three of the four rows are now refused by a precise pass-owned code: the
   scalar-calls route, the branch pass and the transferability judgment
   respectively. Only Q500-3 is still `Q500`-only. All four probes are still
   refused, and every one is now pinned. This is a conformance observation for
   R04, not a verdict change.
2. **Base defect, outside scope.** At `243d6bb1b`, `providers/contracts.py check`
   reports "stale contract load-path manifest". Five `qcore_contract_corpus`
   tests and the `contract_inherit_*` suites fail with `QI014`
   (`fluent_bit/instance_registry.qv` differs from its pinned SHA-256).
   `fe9087ae6` changed that file's pinned digest in
   `providers/contract-load-path.json` without changing the file. These tests
   fail identically before and after this card. Registered as
   `LOAD-PATH-INSTANCE-REGISTRY-DIGEST`.

## Acceptance rows (for the integrator; not applied)

- **R09**: "no diagnostic golden corpus" is replaced by "a diagnostic golden
  corpus pins 122/167 codes, with all 20 routes exercised, and the §L21 table is
  checked against the emission sites and the Lean model in both directions;
  38 codes are open (`CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES`) and 7 are named
  backstops". Q020/Q021 and the ungated probes still stand.
- **R04**: "unpinned Q500-1..4" is replaced by "Q500-1..4 pinned; only Q500-3
  remains `Q500`-only (Q500-1 → `Q020`, Q500-2 → `Q044`, Q500-4 → `Q600`)".
  acceptance.json's text "Four Q500-only rows remain … and no test pins their
  messages" is stale.

## Interaction with CONF-05 (read, not measured)

CONF-05 (`card/conf-05-conf-q020-q021-split`, tip `7fd084937`) adds a
driver gate (`qcore_frontend::source_contract_gate::module_refusals`). It runs
after route selection and refuses every `contract { … }` block on a **source
function** at `Q021`. It was read against this corpus, not run against it.

- No golden pins `Q020` for a source-contract block, and none pins the
  admission of `contract { }`: every golden is a refusal.
- `Q021-explicit-registry-…` (sequential cleanup route, one clause) is the only
  golden on the changed path. The gate emits the same code with the same
  message text, and per-clause at `clause.span`, which is the span the base
  emitted from `whole_program.rs`. The golden should therefore reproduce
  unchanged after the merge.
- `Q034-an-inline-contract-on-a-waived-declaration-refuses` and
  `route-qv1-Q023` carry `contract` blocks on **extern** declarations. The gate
  filters to `DeclarationKind::Function`, so these two are not on its path.
- CONF-05's §L21 edit changes only the responsibility text of the `Q020`,
  `Q021` row, not its bands, so the ownership test and the Lean bands are
  unaffected.

If any of these rows moves after the merge, re-pin it in `goldens.json` and
state why.

## Still open

`CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES` covers two things. First, the 38 open
codes need source inputs, or a measured statement that a code is
model-API-only. The `PluginVerification` pair needs a test verifier registry.
Second, the (route, code) pair matrix is not pinned.

## Files likely to conflict

`crates/qcore-verification/src/driver.rs` (additive functions placed before
`compile_files_with_registry_inner`), `proof/QCore.lean` (generated) and
`docs/reports/INDEX.md` (generated). Any card that adds or renumbers a `Q`
code, or edits the §L21 master table, must update
`QCore.DiagnosticOwnership.bands` and the golden ledger.
A card that changes a pinned refusal's message, span or route must re-pin
`goldens.json` and say why.

## Gate

Scoped gate (`scripts/gate_scope.py --base 243d6bb1b`, run on `bb60c8b28`,
log `private/gate/`), exit 1:

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt, clippy, clippy-quirin-audit-plugin-measure | 0 | |
| lean (all; a proof root changed) | 0 | 703 audits |
| python | 1 | 938 tests, 5 failures. Four are base failures from main's Windows commits (libc win32 names, an unlocked `win32_llp64_contracts` gateway test). The fifth, `test_gate_scope_census`, was this card's undeclared directory walk, fixed in `772eeeed1`; the module now passes 12/12. |
| rust-suite | 101 | 303 units, 3,624 passed, 72 failed. Every failing unit is in the contract load-path or provider domain (QI014 `instance_registry.qv`, finding 2, and the base's Windows commits). No failing unit reads this card's files. `diagnostic_goldens` passes 4/4, and `ct_corpus`, both censuses and `std_socket_inet` pass. |
| probes (reevaluation_probe, reevaluation_followup) | 0 | |

Measured before the gate:
`cargo test -p qcore-compiler --test diagnostic_goldens` passes 4 of 4; the
census tests (`qr_lexical_selector_census`, `qr_print_route_census`,
`std_socket_inet`, `ct_corpus`, `examples_suite`, `tracked_inputs`,
`first_party_discovery`, `usable_records_survey`, `proof_leg_digests`) all
pass; clippy `-D warnings` passes for the host and for `x86_64-pc-windows-msvc`;
the LLP64 scan finds 0.
