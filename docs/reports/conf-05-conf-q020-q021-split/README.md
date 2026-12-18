# CONF-05 — One code for an unenforced source contract on every route

**Card:** CONF-05 (`CONF-Q020-Q021-SPLIT`, conformance queue rank 5, rows R09
and W06). **Base:** `243d6bb1b`. **Branch:** `card/conf-05-conf-q020-q021-split`.
**Date:** 2026-12-18.

## Increment

No route consumes an inline `contract { … }` block on a source function, so
every such block, the empty `contract { }` included, now refuses at `Q021` on
every route. The driver applies one gate
(`qcore_frontend::source_contract_gate::module_refusals`) after route
selection and before the selected route lowers the module, so the refusal and
its coverage are identical across all 24 rows of `SOURCE_ROUTES`. The
frontend entry points that refused a block themselves now use the same helper,
so they report the same code when they are called without the driver. Lean
`QCore.SourceContractGate` proves that the refusal does not depend on the
route and that the gate only removes admissions. Its decision table is bound
to Rust by single-source decision vectors. `QCore.WholeProgram` now
distinguishes a block from its clause count.

The tracker offered two ways to discharge it. This card takes the first: "one
code is emitted for the same refusal on every route with identical rejection
coverage (the task route's empty `contract { }` refusal decided explicitly)".
The second needs a source-contract consumer, and none exists.

## The measurement that changed the scope

The tracker describes a split between two routes. A per-route probe at base
(`probes/base_probe_rows.txt`) shows a wider problem. It takes an admitted
module from each route and adds a block to one of its source functions, first
`contract { }` and then `contract { ensures normal true; }`:

| Route (control profile) | `contract { }` at base | one clause at base | tip (both) |
|---|---|---|---|
| `source.quant-variant.v1` (`QuantVariantV1`, block on `run`) | `Q020` expected LeftBrace | `Q020` expected LeftBrace | `Q021` |
| `source.ffi.v1` (`FfiV1`) | **admitted** | **admitted** | `Q021` |
| `source.bitfield-concurrency.v1` | **admitted** | **admitted** | `Q021` |
| `source.epoch.bound.v1` (CT35) | `Q600` | `Q600` | `Q021` |
| `source.mutex.guard.v1` (tip test only) | `Q600` (frontend) | `Q600` (frontend) | `Q021` |
| `source.std-io-tasks.v1` (`two_workers.qr`) | `Q020` | `Q020` | `Q021` |
| the scoped-task route (tip test, entry and worker) | `Q020` | `Q020` | `Q021` |
| `source.std-io-extern.v1` | admitted | `Q021` | `Q021` |
| `source.extern-call.v1` (survey cell) | `Q026` (its record) | `Q021` | `Q021` (record removed in the tip control) |
| `source.socket.v1` | **admitted** | **admitted** | `Q021` |
| `source.event.v1` | **admitted** | **admitted** | `Q021` |
| `source.string.v1` | **admitted** | **admitted** | `Q021` |
| `source.resource-calls.v1` | `Q020` | `Q021` | `Q021` |
| `source.scalar-calls.v1` | admitted | `Q021` | `Q021` |
| `source.rc.v1` | **admitted** | **admitted** | `Q021` |
| `source.buffer.v1` (`point.qr`) | **admitted** | **admitted** | `Q021` |
| `source.http.v1` | **admitted** | **admitted** | `Q021` |
| `source.std-io.v1` | **admitted** | **admitted** | `Q021` |
| the sequential cleanup route (`cycle12.qr`) | admitted | `Q021` | `Q021` |

Nine routes admitted a **nonempty** block without reading it (bold), which is
the hazard `Q021` was created to close ("refusing unchecked contract"). The
admitted module was compiled and observed as though the clause did not exist,
and nothing checked the claim the clause made. This is a soundness repair, and
every move goes toward refusal: **no module is admitted at tip that was refused
at base** (`gate_admits_nothing_new`). Twelve route rows move from admission
to refusal: the nine bold rows for both forms, and `source.std-io-extern.v1`,
`source.scalar-calls.v1` and the sequential route for `contract { }` only. Six
rows kept refusing and only change code (`source.quant-variant.v1`, the epoch
and mutex profiles, both scoped-task routes, and the empty block on
`source.resource-calls.v1`).

## Decision: the empty block refuses

At base the routes disagreed on the empty block. The task, resource-call,
mutex, epoch and both extern routes refused it, through `Q020`, `Q600` or, for
an `extern fn`, `Q027`/`Q034`. The sequential and scalar routes, and every
route that read no block at all, admitted it. The card decides **refusal**,
for three reasons:

1. An empty `contract { }` still declares that the function has a contract.
   That contract may be vacuous, or it may carry the restrictive "no premise,
   no resource effect, no failure" reading that a clause-free
   `extern fn … contract { };` has in a contract module. Only a consumer that
   checks the body against the contract can say which, and none exists.
   Admitting the block would let an unchecked contract stand on the function.
2. Refusal is the fail-closed direction. It moves no program toward a result,
   and a future consumer can admit the block once it states and checks what
   the block means.
3. Most routes already refused it: every route that looked at a block at all,
   except the sequential and scalar routes.

The tracker's other wording also had to be decided: for every route,
"identical rejection coverage" means identical refusal of the block. A
module's other defects may still be reported by its route once the block is
gone.

## What changed, file by file

- `crates/qcore-frontend/src/source_contract_gate.rs` (new). This holds
  `ContractBlock` (`Absent`/`Empty`/`Clauses`, `of`, `admits`), `refusals`,
  `first_refusal`, `module_refusals` and the two messages. A clause refuses at
  the clause and keeps the sequential gate's message byte for byte. An empty
  block refuses once, at the block.
- `crates/qcore-frontend/src/lib.rs` declares the module.
- `crates/qcore-verification/src/driver.rs`: `compile_elaborated_source`
  applies `module_refusals` after `Selection::Refused` and before
  `(route.lower)`. One diagnostic is reported per refusal, mapped to its own
  file.
- `crates/qcore-frontend/src/whole_program.rs` now uses the shared helper for
  the per-clause loop, so `contract {}` refuses.
- `source_scalar_calls.rs`: every block refuses through the helper, where
  before only a nonempty one did.
- `source_resource_calls.rs`: the empty block refuses at `Q021` (it was `Q020`).
- `source_tasks.rs`: `Q021` (it was `Q020`).
- `source_mutex.rs`, `source_epoch.rs`: `Q021` (it was `Q600`).
- `crates/qcore-verification/src/lib.rs` adds the test-only module that
  includes the TA-3 decision-vector harness and the binding test.
- `crates/qcore-verification/tests/vectors/source_contract_gate.vectors.json`
  (new) holds 3 rows, generated into
  `proof/QCore/Vectors/SourceContractGateVectors.lean`.
- `crates/qcore-verification/tests/unit/source_contract_gate.rs` (new) is the
  vector binding. It parses each row's source with the real parser, so the
  table reads `function_contract` through `ContractBlock::of`. It also checks
  that the refusals agree with the decision.
- `compiler/tests/source_contract_gate.rs` (new) holds the per-route
  controls:
  - every route refuses: 20 rows (the 17 probe modules, the inline mutex
    module, and the scoped-task module with the block on `main` and on
    `worker`). Each control is admitted on its pinned profile. `contract { }`
    gives exactly one `Q021` with the empty-block message, and two clauses
    give exactly two `Q021` with the clause message;
  - a multi-file case: the empty block in a second file is attributed to that
    file at 1:18;
  - an `extern fn`'s inline block keeps its own non-`Q021` code.
- Re-pinned tests, each moved deliberately by the decision above:
  - `compiler/tests/unit/driver.rs`
    `refuses_unchecked_source_contracts_in_every_input_file`: its last line
    admitted `contract {}`; it now asserts `Q021`, and the bare `fn main` is
    the admitted control.
  - `crates/qcore-frontend/tests/unit/whole_program.rs`
    `source_contract_clauses_cannot_be_bypassed_by_supplied_semantics`: the
    `contract {}` arm now asserts `Q021` at the block, still with a supplied
    semantic bundle.
  - `compiler/tests/source_scalar_calls.rs`
    `unit_calls_and_empty_annotations_are_explicit`: the admitted control
    drops `contract {}`, a new refusal asserts it, and the clause refusal's
    needle is now the shared message.
- `proof/QCore/SourceContractGate.lean` (new) and
  `proof/AuditSourceContractGate.lean` (new).
- `proof/QCore/WholeProgram.lean` adds the `sourceContractBlock` field,
  required to be `false`, and two theorems. `proof/AuditCycle11.lean` audits
  them.
- `proof/QCore.lean` is regenerated.
- Specs:
  - `docs/QCORE_SPEC_r0_3.md`: the `exec12` synthesis boundary, the scalar
    `contract` sentence, the resource-helper modes, the §L21 ownership row and
    the §L21 §3.3 note. The note says why the old split existed, records its
    retirement, and states the gate. The `Q020` bullets lose their
    contract-block items, `Q021` is restated, and the resource-helper table
    is updated.
  - `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`: G02 excluded forms and G02r.
  - `docs/QCORE_CONTRACT_SPEC_r0_3.md`: the ordinary source-checker boundary.
- Rules:
  - `docs/agents/rules/2.md` (constraint 2) is restated: one code, empty
    block included.
  - `docs/agents/rules/15v.md` gains the gate as a route-independent arm, with
    the reason the frontend refusals stay.
  - `docs/agents/diagnostics.md`: the ownership row and two amendments.
  - The router is regenerated (`gen_rule_docs.py`).

No `crates/*/src` or `compiler/src` change is a refactor. The change under
`crates/qcore-frontend/src` and `crates/qcore-verification/src` is the
semantic change described here. `compiler/src` is untouched.

## Theorems

`QCore.SourceContractGate` (audited in `AuditSourceContractGate.lean`, 12
`#print axioms`, standard axioms only):

- `admits_iff_absent`: the gate admits exactly a function without a block.
- `empty_block_refuses`, `clauses_refuse`: the decision, including the empty
  block made explicit.
- `gateRefuses_iff`: the gate refuses a module iff some source function has a
  block.
- `refuses_at_unenforced_code`, `empty_block_refuses_on_every_route`: for any
  route lowering, a module with a block is `.refused "Q021"`.
- `refusal_is_route_independent`, `identical_rejection_coverage`: two
  arbitrary routes give the same refusal. The refused set is `gateRefuses`,
  which takes no route.
- `admitted_module_has_no_block`: an admitted module has no block on any
  source function.
- `gate_admits_nothing_new`: fail-closed. An admission through the gate is
  the route's own admission with the same result.
- `no_block_reaches_the_route`: a module without a block reaches its route
  unchanged.
- `QCore.Vectors.SourceContractGateVectors.admission_vectors_hold`: the three
  rows.

`QCore.WholeProgram` (audited in `AuditCycle11.lean`):
`accepted_function_has_no_source_contract_block` and
`empty_source_contract_block_rejects`. The existing clause theorems are kept;
only one projection index moves.

Trust boundary: the model abstracts each route's lowering as an arbitrary
function. That `function_contract` is `Some` exactly when the source spells a
block, and that the driver calls `module_refusals` before every `route.lower`,
is the Rust code and its tests (`every_route_refuses_every_source_contract_block_at_q021`).

## Controls and verdicts

These are source-route admissions, not production verdicts. No Fluent Bit
audit, pinned corpus, contract lock or provider file is touched or measured:
the gate reads `.qr` source functions only, and the C gateway never reaches
it. Base and tip behaviour for each route is in the table above. Every
control module is admitted on the same profile at tip as at base.

The adversarial never-Safe catalogue
(`crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`) holds
C-gateway cases (`c_source`, `entry`, `contracts`) and has no `.qr` source-route
schema. The never-admit shapes of this card are pinned by the per-route test
instead.

## What stays open

Nothing of `CONF-Q020-Q021-SPLIT`. A source-contract consumer (one that checks
a body against its source block) remains future work under its existing
trackers. When it lands, it admits a block only for the clauses it checks.

## Findings

1. **Nine routes admitted an unenforced nonempty source contract unread**
   (`source.ffi.v1`, `source.bitfield-concurrency.v1`, `source.socket.v1`,
   `source.event.v1`, `source.string.v1`, `source.rc.v1`,
   `source.buffer.v1`, `source.http.v1`, `source.std-io.v1`). This card
   repairs it. V07 (2026-09-07) probed only the sequential and task routes,
   so its "no bypass" conclusion did not cover these routes.
2. `source.quant-variant.v1` refused a source function's block only through
   a header parse error (`expected LeftBrace`, `Q020`). It now refuses
   through the gate, before that parse.
3. V07's archived probe `a07_empty_contract_control.qr` and the
   resource-boundaries review probe `qcore-resource-empty-contract.qr` record
   base behaviour (accept, and `Q020`). They are frozen archives (constraint
   21) and are not edited; at tip, a07 refuses at `Q021` and the review
   probe refuses at `Q021`.

4. **Base defect, outside this card (`LOAD-PATH-CRLF-PINNED-DIGEST`).** At
   base `243d6bb1b`, `cargo test -p qcore-compiler` fails 27 tests, all with
   `QI014: quirin-provider-fluent-bit: published module
   fluent_bit/instance_registry.qv differs from its pinned SHA-256`. Main
   commit `fe9087ae6` repinned that digest in
   `providers/contract-load-path.json` to `816edd28…`, which is the SHA-256
   of the committed LF text converted to CRLF; the committed blob hashes to
   `10e29268…`. This card touches no provider file and does not repin it.

## Integrator actions (acceptance rows; not applied by this card)

The amendments schema has no operation for requirement rows, so the R09 and
W06 boundary edits are listed here, following the precedent of CONF-04:

- **R09 `remaining_boundary`:** replace "The Q020/Q021 split for an
  unenforced source contract is retained deliberately (spec §L21) until a
  source-contract consumer lands, because the gates do not have the same
  rejection coverage." with "An unenforced source contract refuses at Q021 on
  every route, the empty `contract { }` included (CONF-05, spec §L21, Lean
  QCore.SourceContractGate)."
- **W06 `remaining_boundary`:** drop the V07 sentence ("V07's separate finding
  stands unrepaired by decision - the task route rejects an unenforced source
  contract with Q020 where the sequential route uses Q021, and it also
  refuses an empty `contract { }`; both directions are conservative.").
- `docs/reports/conformance-reconciliation/queue.json` rank 5 is discharged.

## Files likely to conflict

- `docs/QCORE_SPEC_r0_3.md`: CONF-04 also edits it, in other sections.
- `docs/agents/diagnostics.md`, `docs/agents/README.md` (generated) and
  `proof/QCore.lean` (generated).
- `compiler/tests/unit/driver.rs`, if CONF-03 (diagnostic goldens) pins the
  same probes. CONF-03's golden corpus should expect `Q021` for every source
  block, including the empty one.
- `crates/qcore-verification/src/lib.rs` (appended test modules).

## Gate

Scoped card gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 243d6bb1b --out private/gate` on tip `9d4feb9f6` (implementation
commit). Overall exit **1**, from the base defects below and from nothing this
card changed.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (scoped packages, `-D warnings`) | 0 | |
| clippy quirin-audit-plugin-measure | 0 | |
| lean (all; `check_lean_audits.py`) | 0 | 703 audits |
| python (`unittest discover -s scripts/tests`) | 1 | 938 tests, 4 failures, all Windows-commit base defects (`WIN32-CONTRACTS-PYTHON-GATE`) |
| rust-suite | 101 | 766 units, 10,022 passed, 104 failed, 26 ignored. 94 failed tests are `QI014` (`LOAD-PATH-CRLF-PINNED-DIGEST`); 9 are C-gateway/contract/audit tests attributed to main's Windows/UCRT commits (`BASE-243D6BB1B-GATEWAY-RUST-FAILURES`); no failing log mentions `Q021` or a source route |
| probe reevaluation_probe / reevaluation_followup | 0 / 0 | |

Separately: `cargo clippy --target x86_64-pc-windows-msvc -p qcore-frontend
-p qcore-verification -p qcore-compiler --all-targets -- -D warnings` exit 0.
Before the gate: `cargo test -p qcore-frontend -p qcore-verification` exit 0
(80 test binaries, every one passing), and `cargo test -p qcore-compiler` gave
2,235 passed, 27 failed and 4 ignored. All 27 failures were `QI014`, and
`source_contract_gate` (3/3), `source_scalar_calls`,
`resource_helper_functions`, `unread_record_declarations` and the `driver`
unit tests passed.

The 104 failures were not re-run on a base checkout. They are attributed by
their messages: each names a provider pin, a Win32/UCRT declaration or a
`__stdcall` convention, none of which this card's diff touches. That
attribution is the measured evidence for treating them as base defects, not
a proof.
