# R131-CONST-REFINES-MUT

USER DECISIONS 2026-12-06: "Teach const-refines-mut"; traits may be
implemented for built-in contract types; refinement types are implemented by
(type) traits in a closed prelude, enabled explicitly per module or per
function; refinement must be mathematically consistent (the five points of
contract specification C04.23.6). Held over from r130
(R130-CONST-REFINES-MUT: probe, base parity, design C). Batch r131. Base
`79563be2f`. Gateway rule 113.

## Increment

**R131-CONST-REFINES-MUT** (USER DECISIONS 2026-12-06, "Teach const-refines-mut", traits for built-in contract types, a closed refinement prelude enabled explicitly per module or per function, the five points of C04.23.6; batch r131, held over from r130; [report](README.md)). Built-in type targets land as a closed, Lean-witnessed refinement prelude (`qcore_contract::view_refinement`; contract spec C04.23.6 and a new C04.23.7; gateway rule 113): the one relation trait `RefinesView<V>: refinement` with sealed `relation` items, and one impl `impl<'a, T, U> RefinesView<ptr<mut, U>> for type borrow<'a, const, T>` (role `parameter`, witness `const_borrow_refines_mut_ptr`). A type impl elsewhere still refuses (`QT013`); an opened or written relation item, or a relation impl outside the prelude, refuses (new `QT017`); a missing or unknown witness refuses (new `QT018`). A declaration enables the relation with `quant #via RefinesView;` (a plain contract clause, once per declaration, no load path) or its module with `quant #use RefinesView;` (elaborated into each declaration). The lifecycle-profiles view relation then admits a category difference on at least one enabled derivation of `view ⊑ detailed` at the position's role, labelled `lifecycle_profiles_refined`; without enabling, nothing changes. Lean `QCore.ViewRefinement` (29 audited theorems) proves the ordering a preorder, role variance, the refinement-type reading, prelude lawfulness, soundness of every accepted signature, that the generated relation is a preorder inside the semantic one while the lookup composes no chains, and monotone enabling. `chunkio/resource_lifecycle.qv` projects `cio_chunk_is_locked` (`ch: ptr<mut, u8>`, `#view_of chunkio/lock_state.qv`, `#via RefinesView`, `ch` borrowed, no custody result; body re-read at `1a9b0d532`); `lock_state.qv` keeps its `const`. Pinned 49 -> 50 with 0 flexible, in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity; views lock 82 -> 83 relations. Parity: the standard `current` route on R130-CIO-MODELS's four `046accf6` units publishes identical unit and function verdicts (67 Safe / 94 Unknown / 4 not projected); only `src/flb_input_chunk.c`'s reason counts move (one unsupported operation fewer, one unresolved alias more), and the 90 referring tests pass on both sides, including the two R130-CIO-MODELS named.

## What changed

**The prelude** (`crates/qcore-contract/src/view_refinement.rs`). The
checker ships one module, `PRELUDE_SOURCE`, the only place an impl for a
built-in type may stand:

```qv
trait RefinesView<V>: refinement {
    refines: relation;
};

impl<'a, T, U> RefinesView<ptr<mut, U>> for type borrow<'a, const, T> {
    quant #role parameter;
    quant #witness const_borrow_refines_mut_ptr;
    quant #note "no write through the pointer during the call (the model's const)";
};
```

`check_prelude` refuses: a relation trait of another capability, name or
arity, or with a data item (`QT002`); `quant #overwritable` on a relation
item, or an impl that writes one (`QT017`); an impl with no witness, or a
witness that is not in `WITNESSES` (`QT018`); an exact duplicate impl
(`QT005`); an injected clause (`QT016`); an impl with no role, or patterns
naming an undeclared lifetime (`QT007`). The shipped prelude is checked once;
a failure refuses every lookup. A test reads `proof/QCore/ViewRefinement.lean`
and requires each witness to be a `theorem` there.

**Matching** (`Prelude::derivations`). A derivation of `view ⊑ model` at a
role is one prelude impl of that role whose target pattern matches the model
type and whose trait argument matches the view type, with consistent
bindings. A type variable binds only a non-pointer (a scalar or a nominal),
so a pointer-to-pointer position never matches, and a raw `ptr<const, _>`
model is not a `borrow const`. All derivations are returned; the consumer
admits on at least one.

**Enabling.** `quant #via RefinesView;` in a declaration's contract is a
plain contract clause (`SourceContractClauseKind::QuantViaRelation`), at most
once per declaration (`relation-via-once`). It needs no load path, so
`chunkio/resource_lifecycle.qv` stays a file-path module and no manifest
changes; the resource loader skips the clause like `quant #view_of`.
`quant #use RefinesView;` at module scope is a trait form: the elaborator
(`contract_inclusion.rs`, `resolve_uses`) removes it and writes `quant #via
RefinesView;` into every `extern fn` contract that does not already state it
(`QT003` unknown trait; `QT001` misplaced, repeated, or in a module with
`contract inherit`). A data-carrying trait still binds at most once per
declaration; a relation trait's `#via` stands beside it.

**Outside the prelude** (`resolve_traits`, `check_trait`). A type impl still
refuses (`QT013`). Any impl of a prelude relation trait, a function impl
included, refuses (`QT017`). A module trait with a prelude trait's name or
the `refinement` capability refuses (`QT002`), and so do generics, trait
arguments, `#witness` and `#role` on a module impl (`QT001`).

**The consumer** (`contract_views.rs`, `check_lifecycle_profiles`,
`agree_signatures`). The lifecycle-profiles relation compares each
position's ABI category as before. Where they differ and the *view*
declaration enables `RefinesView`, it asks the prelude for a derivation at
that position's role (`parameter` for a parameter, `result` for the
result), records `parameter 0: ptr<mut,u8> ⊑ borrow<'call,const,Chunk> by
impl<'a, T, U> RefinesView<ptr<mut, U>> for type borrow<'a, const, T>
[const_borrow_refines_mut_ptr]` in the evidence, and labels the pair
`lifecycle_profiles_refined` in the views lock. Without enabling, the
refusal text is byte-identical to the base's. The projection,
null-deref-beside and source-shape relations keep the exact comparison.

**The projection** (`providers/qcore-provider-chunkio/contracts/chunkio/
resource_lifecycle.qv`). `cio_chunk_is_locked(ch: ptr<mut, u8>) -> i32`:
`requires resource_contract_v1; quant #view_of chunkio/lock_state.qv; quant
#via RefinesView; ensures normal resource_borrowed(ch); ensures normal
resource_return_none();`. Re-read at `1a9b0d532` ([run/probe.txt](run/probe.txt)):
`int cio_chunk_is_locked(struct cio_chunk *ch) { return ch->lock; }`
(`lib/chunkio/src/cio_chunk.c:512-515`, prototype `cio_chunk.h:87`); one
field read, nothing written, freed, stored or called, no `cio_log_*` path,
so no callback clause. The header's omission paragraph is replaced by the
audit citation and a NOT CLAIMED entry (nullability, the lock value and
write-freedom, thread safety). `lock_state.qv` is not edited.

**Lean** (`proof/QCore/ViewRefinement.lean`, `proof/AuditViewRefinement.lean`,
29 audited theorems, no `sorry`, no project axiom). See the module header for
the transcription; the main statements are listed in rule 113.

**Docs.** Contract specification C04.23.1 (target, binding, reserved words),
C04.23.6 (status, matching rule, coherence, the implemented layer) and a new
C04.23.7 (the multi-module view relation and its refinement); rule 113 (new)
and rule 112 (the type-target sentence); `docs/agents/diagnostics.md`
(`QT013` text, `QT016` extended, `QT017`, `QT018`).

## The five points, and one reading recorded

| Point (C04.23.6) | How it holds |
|---|---|
| 1. One ordering | `V ⊑ M` iff `P_V ⇒ P_M` and `Q_M ⇒ Q_V`, the model on the right, everywhere: the prelude comment, the matcher (`derivations(…, model, view)`), the evidence string, Lean `Refines`/`refinesAt`. The existing `#view_of` relation already reads the view as the weaker side (`RegisteredRelation`: "stronger/detailed" vs "weaker view"), and `c_agrees` already lets a C non-const pointer be borrowed `const`: no contradiction, no stop |
| 2. Variance by role | Each impl states `quant #role`; the consumer asks for `parameter` at parameters and `result` at the result. Lean `const_borrow_does_not_refine_mut_ptr_at_result`; test `a_parameter_relation_at_the_result_is_refused` |
| 3. Refinement-type reading | Lean `borrow_const_reading`: `den (borrow const) w ↔ den (ptr mut) w ∧ w.wrote = false`; `borrow_const_implies_ptr_mut` |
| 4. Propositional, preorder, chain policy | Admission on at least one derivation (test: two overlapping prelude impls give two derivations, admitted). Lean `chain_preorder` and `chain_sound`: the generated relation is a preorder inside the semantic refinement. **The lookup does not compose chains** (`lookup_is_incomplete`: `ptr<mut> ⊑ borrow<const>` and `borrow<const>` shares `ptr<const>`'s category, yet a raw `ptr<const>` model is refused) |
| 5. Sealed, monotone | `QT017` for `#overwritable` on a relation item, an impl writing one, and any impl outside the prelude; Lean `overwritable_relation_item_refused`, `not_enabled_is_exact`, `enabling_monotone`, `enabling_flag_monotone` |

**Recorded reading (matching rule vs point 4).** The brief and C04.23.6's
earlier "Matching rule" bullet say "exactly one enabled lawful impl … two
enabled impls refused", while point 4 (a hard requirement, approved later
the same day) says "several derivations of the same proposition are not
ambiguous" and its test list says "two derivations of one relation are
admitted". The card reads them together: an **exact duplicate** prelude impl
is a malformed prelude and refuses (`QT005`, test
`a_duplicate_impl_is_refused_and_two_derivations_are_admitted`), and two
**distinct** overlapping impls are two derivations, admitted. The spec
bullet now says so. If the integrator or the user wants "several impls
refuse" literally, the change is one line in `Prelude::derivations`'s
caller (`agree_signatures`: refuse when `derivations.len() > 1`), but it
would contradict point 4.

## Behaviour parity

Base side: an export of `79563be2f` under the worktree's `private/`, made a
git repository so the tests' tracked-file guards read it, with
`quirin-audit` built there. Change side: the card worktree at `9051160b0`
with its own binary ([run/binaries.sha256](run/binaries.sha256)). Scripts:
[scripts/parity_run.sh](scripts/parity_run.sh),
[scripts/tests.sh](scripts/tests.sh), [scripts/compare.py](scripts/compare.py).

| Route | Base | Change | Result |
|---|---|---|---|
| Standard `current`, `046accf6`, R130-CIO-MODELS's 4 units ([selection](../r130-const-refines-mut/run/selection.json)) | exit 0; 4 units Unknown; 67 Safe / 94 Unknown / 4 not projected ([run/base-summary.json](run/base-summary.json)), byte-identical to R130-CONST-REFINES-MUT's base summary | exit 0; same ([run/change-summary.json](run/change-summary.json)) | 0 moved verdicts ([run/parity-compare.txt](run/parity-compare.txt)). Both `src/flb_input_chunk.c` configurations keep Unknown; their reason goes from 251 unsupported operations / 137 unresolved aliases to 250 / 138 (the call is now contracted). `input_chunk_get` stays Unknown, as the brief allows. `cio_chunk_tx_begin` stays Safe |
| Referring tests (R130-CIO-MODELS's list) | every step exit 0, 90 passed ([run/base-tests.txt](run/base-tests.txt)) | every step exit 0, 96 passed (the 90 plus 6 new `refines_view` tests in `contract_views`) ([run/change-tests.txt](run/change-tests.txt)) | `const_contract_rejects_even_an_idempotent_c_write` and `real_package_proposes_source_effects_without_admitting_false_contracts` ok on both sides |

A first base test attempt on the plain export failed 4 steps on the
tracked-file guard (`git tracks no file under …`, W45-TEST-HYGIENE), not on
contracts; it is kept under `private/ccm/tests-base-attempt1-untracked/` and
discarded as evidence.

## Call sites

At `1a9b0d532`: `input_chunk_get`'s scan (`src/flb_input_chunk.c:2801`) and
`cio_chunk_tx_begin` (`lib/chunkio/src/cio_chunk.c:530`); at `046accf6`
`:2862` and `:431`. The other hits are chunkio's tests and a benchmark
([run/probe.txt](run/probe.txt)).

## Prediction

[PREDICTION.md](PREDICTION.md): `route system` / `none`. Not measured by
`quirin-audit measure --declared` (it cannot run on this host); the parity
selection above covers the only fluent-bit-system unit that calls the
function.

## Pin and provider checks

- `quirin-audit pin --source-root <1a9b0d532 checkout> --crate
  qcore-provider-chunkio`: exit 0; 50 pinned, 0 flexible; one insertion
  (`+ cio_chunk_is_locked`), no existing entry changed.
- `pin --check` at the live revisions ([scripts/pin_check.sh](scripts/pin_check.sh)):
  exit 1 / 1 / 1 with only "not recorded" lines, as designed.
  `66910c10`: 11 recorded, 39 in force through another revision;
  `046accf6`: 21 / 29; `6d12f29c`: 3 / 47; 0 not in force, 0 stale at each.
  `cio_chunk_is_locked` is in force at all three through the `1a9b0d532`
  identity (the body is identical there), so no `--function` pin was needed.
- `quirin-audit views --sync` / `--check`: exit 0 / 0; 79 multi-module
  functions, 83 relations (`lifecycle_profiles_refined` 1 new).
- `providers/contracts.py sync` / `check`: exit 0 / 0 (chunkio
  `contract-inventory.lock`, `contracts.json`, `contracts.lock` regenerated;
  the load path round-trips unchanged).
- No manifest change: `resource_lifecycle.qv` uses no load-path form, so
  `cycle19-resource-contracts.json` still lists it by file path.

## Files likely to conflict

- `providers/qcore-provider-chunkio/contracts/chunkio/resource_lifecycle.qv`,
  `providers/qcore-provider-chunkio/contracts.lock`,
  `providers/contract-views.lock` and the regenerated provider locks (any
  card touching chunkio or a view pair).
- `crates/qcore-frontend/src/contract_trait.rs`,
  `crates/qcore-contract/src/{contract_trait,contract_inclusion,contract_views}.rs`
  (R131-INSTANCE-CONSTRUCTORS changes only provider declarations, so none
  expected).
- `docs/QCORE_CONTRACT_SPEC_r0_3.md` (C04.23), `docs/agents/diagnostics.md`,
  `docs/agents/rules/112.md`, generated `docs/agents/gateway.md`,
  `docs/agents/README.md`, `proof/QCore.lean`.
- `docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md` (the
  ChunkIO bullet).

## Follow-ups

- The queue note's "In flight in batch r130" list still names
  `cio_chunk_is_locked` (R130-CIO-MODELS); not this card's row, left as is.
- Further prelude impls (for example an `own<T>` model under a `ptr<mut, _>`
  borrowed view) are each a new impl with its own Lean witness; none is
  added here.
- Chain composition is deliberately absent (sound, incomplete). A card that
  needs it can compose over categories, which `chain_sound` already covers.

## Gate

Scoped gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 79563be2f --out <worktree>/private/gate` on tree `9051160b0` (the
change commit; the records were uncommitted files beside it). The scope
resolved to mode full (the diff reaches `qcore-contract`). Exit 0, 14 of 14
steps passed. Logs are under the worktree's `private/gate/` and
`private/logs/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Rust suite (`run_test_binaries.py`) | 0 | 733 units / 779 summaries; 10855 passed, 0 failed, 25 ignored (2937 s) |
| `reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |
| `check_lean_audits.py` | 0 | 585 audits |
| Python suite | 0 | 861 tests |
| provider package build / verify-all / verify libevent | 0 / 0 / 0 | |
| provider workspace tests | 0 | 190 passed, 0 failed, 1 ignored (26770 s) |
| provider fmt / Clippy | 0 / 0 | |
| Windows-target Clippy (`CARGO_TARGET_DIR=private/win-target cargo clippy --locked --offline --workspace --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings`) | 0 | no warning |
| LLP64 scan over the changed test files | 0 | 0 counted (1 uncounted, pre-existing line 314 of `contract_views.rs`) |
| `cargo test -p qcore-frontend --lib contract_trait`; `-p qcore-contract --lib view_refinement`; `--test contract_views`; `--test contract_inherit` | 0 each | 3; 2; 23; 52 passed |
| `quirin-audit views --sync` / `--check` | 0 / 0 | 79 functions, 83 relations |
| `providers/contracts.py sync` / `check` | 0 / 0 | |
| `quirin-audit pin` (1a9b0d532) / `pin --check` at 3 live revisions | 0 / 1, 1, 1 | as designed: 0 not in force, 0 stale |
| Parity `current` base / change | 0 / 0 | 0 moved verdicts |
| Referring tests base / change | 0 each | 90 / 96 passed |
| `apply_amendments.py --check`, `check_report_hygiene.py`, `build_docs_index.py`, `gen_rule_docs.py`, `gen_lean_roots.py` | 0 each | the last two wrote the rule pages, router and `proof/QCore.lean` (committed with the change) |

The full gate was not run (a card never runs it). The Lean audit count is
585, one more than main's 584: the landing's matrix regeneration owes that
(the Python card step skips the exact count).
