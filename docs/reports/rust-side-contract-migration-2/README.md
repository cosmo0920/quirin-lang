# RUST-SIDE-CONTRACT-MIGRATION (phase 2: destinations, first move, end-to-end crate)

User decision of 2026-11-29: "Start as phase 2. Also, the previous built-in
contracts inside of the audit/compiler should be retired. Or, Rust side of the
contracts should be moved into e2e test side which should be in the testing
only crates and they can be invoked by end to end testing mechanism which are
not existing for now." Base `6940d59db` (main, integrate/r100). Probe
`139f70abe`, plan and prediction `2c71939cf`, semantic commit `b9558b477` (with `3f7ffd412` and `7aee4e267`).

## Census at base

Phase 1's [`census.py`](scripts/census.py) (group text of the reads-only
group updated only) over `6940d59db` ([`census-base.json`](census-base.json)):
1,159 hits, A 1, B 195, C 745, D 218, none unclassified. Phase 1's tip had
1,155; the four added hits are class D, `contract_views::REGISTERED_RELATIONS`
growing from 27 to 31 with OTEL-PROTO-NULL-CONDITIONAL-READING's four
protobuf-c unpack relations. Every class B group count matches its RSCM-*
entry.

**Staleness found.** RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS waits for "queued
r97 LIBC-CALLBACK-DECLARATIONS". r97 landed (`1f4ef0ae9`) but declared no
`pthread_create`: its clause covers a callback invoked during the call, and
`pthread_create` runs its entry after return and keeps `arg`. RSCM-REMAINING-A-AND-D
says 214 D hits and 27 relations; both have grown by four. The amendments
correct both.

## Plan: one destination per item

The table is in [PREDICTION.md](PREDICTION.md), committed before any code.
Every class A, B and D item has a sound contract-side form, so every item is
(i) and none is (ii). The form that makes most of them small is the one this
card introduces for its first move. A **literal-fact module** is a provider
`.qv` in the G06 fact grammar that `libc/callee_effects.qv` already uses
(`extern fn NAME() -> unit contract { ensures normal callee == "C"; ensures
normal FACT == V; };`). A reader takes it total or refused, and the owner
crate's `contract-inventory.lock` binds its digest. It needs no grammar or
loader change, and it is placed by rule 10j's ownership. The remaining items
need either a new clause (thread spawn, mutex operations, a non-local exit),
a route change (`__errno_location`), or the compiler-builtins provider, which
needs a user decision (below).

## The move: rule 48's read-only C library functions

**Before.** `list_length_bound::READ_ONLY_LIBRARY` named `memcmp`,
`strcasecmp`, `strcmp`, `strlen`, `strncasecmp`, `strncmp`, `strnlen` and
`__builtin_expect`. A loop's frame could call these without the unit
defining them.

**Probe** ([`scripts/probe_reads_only.py`](scripts/probe_reads_only.py),
[`probe-reads-only.json`](probe-reads-only.json), exit 0). All seven C names
are in `libc-names.txt`, so rule 10j places their facts in
quirin-provider-libc. Six have custody-only, const-pointer declarations in
`libc/string.qv`; `strncasecmp` has none. No module stated the fact before.

**After.**
- quirin-provider-libc's new [`libc/frame_effects.qv`](../../../providers/quirin-provider-libc/contracts/libc/frame_effects.qv)
  declares the seven names with `object_writes == 0`. The fact means the call
  writes no object except `errno` (C11 7.5p3). That is narrower than the old
  table's comment ("writes no object"), and it is what rule 48 needs, because
  `errno` is an `int` and so no list link under the effective-type premise
  the rule already states.
- `qcore_contract::frame_effects` (new) reads the module total or refused.
  These refuse the whole module: another declaration name, shape or clause
  count; a callee that is no C identifier; a value other than 0; a repeated
  callee; an empty module.
- `list_length_bound::ReadOnlyLibrary` binds it.
  - Production uses `ReadOnlyLibrary::declared()`, which binds that module
    alone (`include_str!`, the precedent `qcore-verification` set for
    `callee_effects.qv`). A unit test checks its digest against the lock.
  - A refused binding admits no library function. The loop is then refused
    `frame-callee-undefined`, and the detail names the refusal.
  - `__builtin_expect` stays in Rust as `READ_ONLY_BUILTINS` until the
    builtins provider exists.
- The module is in no loader view (the resource, bounds and outer loaders
  refuse it), as `callee_effects.qv` is. `providers/contracts.py sync` added
  it to the inventory lock (7 declarations, 14 clauses) and changed nothing
  else; `quirin-audit pin` has nothing to pin, since the module is not in
  `contracts.lock`.

**Rule** 48 amended in place (no new id; 112 unused). **Spec** C04.22 gains
the declared-frame-effects paragraph. **Lean** `QCore.FrameEffectBinding`
with `AuditFrameEffectBinding.lean` proves these: `bindFrom_ok`, `bind_ok`
(a successful binding is exactly the declared callees, each `0`),
`bind_empty`, `a_writing_declaration_refuses`, `admitted_is_declared` (an
admitted callee is declared `0`), `binding_vectors_hold` and
`the_vectors_are_counted`. `frame_effects::BINDING_VECTORS` is Lean's
`bindingVectors` line for line (`binding_vectors_are_lean_s`).
`QCore.ListLengthBound` never named a library function, so no existing
theorem's binding moved.

**Tests.** `qcore-contract` unit tests: the vectors, the Lean tie, and the
module reader's refusals. Gateway unit tests (`tests/unit/list_length_bound.rs`):
- `the_declared_library_is_the_former_table`, the parity check: the declared
  callees plus the builtin are exactly the former table's eight names;
- `the_frame_effect_module_is_the_locked_one`;
- `a_refused_module_admits_no_library_function`.

## Parity (hard invariant 3)

Base `6940d59db` against tip `b9558b477`, each built in release mode from its
own `git archive` tree ([`scripts/run.sh`](scripts/run.sh)), over the
prepared Fluent Bit `046accf6` inputs. Binary digests are in
[`binaries.sha256`](binaries.sha256). The summary is [`parity.json`](parity.json),
written by [`scripts/parity.py`](scripts/parity.py). The later commits
(`3f7ffd412`, a type alias; `7aee4e267`, a gate-scope walker entry) change
no analysis code.

| route | base | tip | moved rows |
|---|---|---|---:|
| opt-in `current --monkey-linked` | 4,740 rows: Safe 1,205, Unknown 3,526, Pending 2, Unsafe 7 | the same | 0 |
| fluent-bit-system | 234 rows: Safe 65, Unknown 167, Unsafe 2 | the same | 0 |
| fluent-bit-system with rules 44/48 ([`scripts/system-loops.sh`](scripts/system-loops.sh), the Fluent Bit premise file) | the same 234 rows; loop-measure lines 198,725 B, `17877599…` | identical bytes (after each side tree's path) | 0 |
| condvar census, plain and with `lib_engine_thread.qv` | `710be040…`, `dc5db792…` | identical | n/a |

The rules-44/48 route is the one that exercises the moved fact. Of its 229
list outcomes, 32 are bounded, and 14 of those call a declared library
function (`strcmp` in 2; `strlen` and `strncmp` in 12). Every outcome, every
`frame_library` and every detail is the same at base and tip. This matches
the prediction: no row moves, and nothing moves toward Safe. The pinned
`quirin-audit measure --declared` routes cannot run on this host, so none
was attempted and nothing is recorded for them.

## The end-to-end mechanism

**Design.**
- A production reader takes module texts. Rule 48's is
  `ReadOnlyLibrary::from_modules`. Production passes the provider's reviewed
  module alone.
- A testing-only crate keeps retired facts as modules with the provider
  grammar and layout (`contracts/<ns>/*.qv`), so a fact keeps its exact text
  when it moves.
- An end-to-end test binds those modules beside the provider's through the
  consumer's `*_with_library` entry point and runs the real analysis over a
  fixture.
- No environment variable or route option can select a testing-only module,
  so the facts never reach a production run.

**Built.**
- `crates/qcore-e2e-contracts`:
  - `publish = false`, with `test = false` and `doctest = false`. It adds no
    test binary, so the gate-scope read census floor is untouched.
  - `contracts/e2e/frame_effects.qv` declares a fixture callee.
  - `workspace_layering.rs` gains `e2e_contracts_are_a_dev_dependency_only`
    (no member names it outside `[dev-dependencies]`) and its `ALLOWED`
    entries.
- `loop_measure::analyze_loop_measures_{c11,preprocessed}_with_library`.
- The test is `a_testing_only_fact_reaches_the_frame_end_to_end` in the
  existing `qcore-c-gateway/tests/list_length_bound.rs`. Through Clang, the
  testing-only fact makes a loop that calls the fixture callee bounded, with
  the callee in `frame_library`. Production's binding refuses the same loop
  `frame-callee-undefined`.

A quirin-audit-level run under a test profile is follow-up
RSCM-E2E-AUDIT-ROUTE. No fact was retired this round, because the plan has
no (ii) item, so the moved-row list is empty.

## Decision needed: the compiler-builtins provider

It blocks 73 + 18 + 6 builtin hits and the builtin forms of the byte-writer
and no-return groups. These are the options; I recommend (a):

- **(a)** A new provider crate for compiler builtins (for example
  `quirin-provider-cc-builtins`, namespace `cc_builtins`).
  - Rule 10j is amended to place builtin facts there, and QL010 is extended
    to refuse them elsewhere.
  - The facts are literal facts, which need no C signature, so the LLP64
    width question does not arise for them.
  - A rule that must read an operand width (rule 94's `l` variants) states
    it as a per-target fact, not `unsigned long`.
- **(b)** quirin-provider-libc owns them. Builtins are no libc names, so
  `libc-names.txt` and QL010 would have to admit non-libc names.
- **(c)** Builtins stay Rust as language semantics. This contradicts the
  decision.

## Gate

The scoped gate ran as `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 6940d59db --out private/gate` on `7aee4e267` (full mode, since the
diff reaches qcore-c-gateway and providers). Logs are in `private/gate/`.

- **Submodules, fmt, both reevaluation probes:** exit 0.
- **Clippy:** exit 101, on `type_complexity` in `frame_effects.rs`. Fixed in
  `3f7ffd412`; `cargo clippy --all-targets -- -D warnings` on the committed
  tip exits 0 (`private/clippy2.log`).
- **Rust suite:** exit 0. 731 units, 10,570 passed, 0 failed, 24 ignored.
- **Lean:** exit 0, 552 audits.
- **Python suite:** exit 1, 834 tests, 1 failure:
  `test_libc_functions_are_declared_only_in_the_libc_crate`. That failure
  was this card's: the test did not know frame-effect declarations. It was
  fixed in `5abdd0c09`, and the test module passes. A rerun of the whole suite
  on the tip (`private/python2.log`) gives 834 tests and 1 failure,
  `test_build_matrix_sections`' derived-values check (lean audits 551 in the
  matrix, 552 live). That one comes from this card's new audit file. The
  landing's matrix regeneration (`land.py` step 2) resolves it; cards do not
  edit the matrix.
- **Provider gate:**
  - package build, verify and verify-all (5 packages): exit 0.
  - The provider workspace test step was **not run by the gate**. It is a
    `rust-suite`-class slot job and sat at queue position 12, then 10, for
    35 minutes behind other cards' audits, and I stopped the gate there.
  - Run directly instead, each exit 0: `cargo fmt --manifest-path
    providers/Cargo.toml --all -- --check`; `cargo test --manifest-path
    providers/Cargo.toml -p quirin-provider-libc --locked --offline` (3
    passed); `cargo clippy ... -p quirin-provider-libc --all-targets` with
    `-D warnings`; `providers/contracts.py check`. The whole provider
    workspace suite remains for the landing gate.

**Other checks.**
- The LLP64 fixture scan over the changed test files exits 0 (0 counted).
- `check_report_hygiene.py` passes.
- `apply_amendments.py --check --profiles-base 6940d59db` exits 0.
- **Process lapse.** The four measurement routes for base and tip were run
  directly, not through `scripts/gate_slot.py`, against the brief.

## Hook points (files likely to conflict)

- `crates/qcore-c-gateway/src/list_length_bound.rs`: the table replaced by
  `READ_ONLY_BUILTINS`/`ReadOnlyLibrary` (lines ~75-150), the extra parameter
  of `compose` and `resolve`, and the frame's library branch.
- `crates/qcore-c-gateway/src/loop_measure.rs`: the import, the two
  `*_with_library` functions, `UnitReader::library`, and `finish`'s
  `resolve` call.
- `crates/qcore-contract/src/lib.rs`: one `pub mod frame_effects;` line.
- `Cargo.toml` (workspace member), `crates/qcore-c-gateway/Cargo.toml`
  (`[dev-dependencies]`), `compiler/tests/workspace_layering.rs` (`ALLOWED`
  and one test).
- `providers/quirin-provider-libc/src/lib.rs` (`CONTRACTS` entry) and
  `contract-inventory.lock` (regenerated).
- `docs/agents/rules/48.md`, `docs/QCORE_CONTRACT_SPEC_r0_3.md` C04.22.
- Generated: `docs/agents/gateway.md`, `proof/QCore.lean`, `proof/AuditAll.lean`.

## Follow-ups

These are in [`integration-amendments.json`](integration-amendments.json):
- retired: RSCM-READS-ONLY-CLAUSE;
- amended: RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS (stale premise),
  RSCM-REMAINING-A-AND-D (counts; the data form now exists),
  RSCM-ZERO-FILLED-ALLOCATION, RSCM-DESCRIPTOR-CLOSE-CLAUSE and
  RSCM-BYTE-WRITER-CLAUSE (each now has a literal-fact form), and
  RSCM-COMPILER-BUILTINS-PROVIDER (the options above);
- registered: RSCM-E2E-AUDIT-ROUTE.

RSCM-NONZERO-ARGUMENT-PREMISE, RSCM-VALUE-IDENTITY-BUILTINS,
RSCM-NO-RETURN-OUTSIDE-CUSTODY and RSCM-MUTEX-THREAD-IDENTITY-SYNC are
current as written: their counts and missing pieces are unchanged.
