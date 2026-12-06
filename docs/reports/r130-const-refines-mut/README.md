# R130-CONST-REFINES-MUT (held: probe, base parity and design only)

USER DECISION 2026-12-06: "Teach const-refines-mut" for `cio_chunk_is_locked`,
after R130-CIO-MODELS held back its `const` -> `mut` model change. Base
`9e1ef771a`.

While the card was probing, three further user decisions redirected it
(verbatim):

1. "Also, in this case, we can use trait model which can inject a note or an
   additional contract which is attaching via trait on contract mode. This
   will be more flexible to handle the constraints."
2. The integrator's direction: use the trait-injected contract, not a built-in
   const ⊑ mut rule in `contract_views.rs`; build on R130-INSTANCE-TRAIT's
   mechanism (not landed), not on a second one.
3. "So, we must permit to add trait based built-in types extensions in
   contracts."

So this card commits **no Rust, Lean, spec, rule or contract change**. It
records the probe, the base half of the parity evidence and the design for
the implementation, which is to land on a tip that includes the trait
mechanism.

## Increment

**R130-CONST-REFINES-MUT** (USER DECISIONS 2026-12-06; batch r130; held; [report](README.md)). No semantic change. The probe re-reads `cio_chunk_is_locked` (`int cio_chunk_is_locked(struct cio_chunk *ch) { return ch->lock; }`, `lib/chunkio/src/cio_chunk.c:512` at `1a9b0d532`, `:413` at `66910c10`, `046accf6` and `6d12f29c`; two production call sites at each) and finds it declared only in `chunkio/lock_state.qv`. The base half of the parity evidence (the standard `current` route over R130-CIO-MODELS's four `046accf6` units, and the tests that load the model) is archived under `run/`. Three designs for letting a `borrow<'call, const, Chunk>` model agree with a `ptr<mut, u8>` C-typed projection are compared below: a built-in rule, a per-function trait impl that injects a checked contract, and a trait implemented for built-in types. The card recommends the built-in-type trait with a closed, Lean-witnessed set of impls, and lists what it needs from R130-INSTANCE-TRAIT.

## Probe

[scripts/probe.sh](scripts/probe.sh) -> [run/probe.txt](run/probe.txt).

- The body is the same at all four revisions: it returns `ch->lock`, writes
  nothing, frees nothing, stores nothing, calls nothing and reaches no
  `cio_log_*`. `ch` is dereferenced unconditionally (nullability not claimed).
- Production call sites: 2 at each revision (`src/flb_input_chunk.c`, the
  `ic->busy == FLB_TRUE || cio_chunk_is_locked(ic->chunk)` test in
  `input_chunk_get`'s scan; `lib/chunkio/src/cio_chunk.c`, `cio_chunk_tx_begin`).
  The other hits are chunkio's tests and benchmarks.
- It is a real function (definition plus `cio_chunk.h:87` / `:73` prototype).
  Its only declaration in the corpus is the model in
  `providers/qcore-provider-chunkio/contracts/chunkio/lock_state.qv`. It is
  not declared in resource v1.
- Why the plain projection is refused today: `views --check` compares the two
  declarations through `check_signature_agreement`
  (`crates/qcore-contract/src/contract_views.rs:1094`), which requires equal
  ABI categories at every position. The model's `borrow<'call, const, Chunk>`
  is `ptr<const,_>` and the view's `ptr<mut, u8>` is `ptr<mut,_>`.
- Why the model keeps `const`: `lock_state.qv` is also the chunk-source
  profile's bound contract
  (`contract/profiles/fluent-bit/source-contracts.json`), and
  `crates/qcore-contract/src/chunk_contract.rs:324-332` reads `const` as the
  checked claim that the C body writes no field. R130-CIO-MODELS showed that
  dropping it moves two test verdicts (a writing body Unknown -> Safe).
- The source-shape check already admits the direction in question:
  `c_agrees` (`contract_views.rs:2482-2497`) lets a C non-const pointer be
  borrowed `const`, and refuses a C const pointer declared mutable. Lean
  states the same in `positionAgrees`
  (`proof/QCore/ContractViewProjection.lean`,
  `a_const_pointer_declared_mutable_is_refused`). The lifecycle-profiles
  relation has no such allowance.
- The views lock at base: 75 multi-module functions, 79 relations
  (`lifecycle_profiles` 40, `null_deref_beside` 22, `projection` 11,
  `renamed_equivalent` 1, `source_shape` 5). Every one of them already has
  equal categories, so none depends on an allowance.

## Behaviour parity: the base half

The routes are the ones the brief names. Each is run on the base now and is
to be run on the change with the same inputs.

| Route | Base run | Result |
|---|---|---|
| Standard `current` route, `046accf6`, the four units of R130-CIO-MODELS's [selection](run/selection.json) (`src/flb_input_chunk.c` in two configurations, `lib/chunkio/src/cio_chunk.c`, `lib/chunkio/src/cio_scan.c`), database restricted to those entries; binary `quirin-audit` built at `9e1ef771a` in this worktree (SHA-256 in [run/base-binary.sha256](run/base-binary.sha256)) | [scripts/parity_run.sh](scripts/parity_run.sh), [scripts/summarize.py](scripts/summarize.py) | Exit 0. 4 units Unknown; 161 functions, 67 Safe / 94 Unknown, 4 not projected ([run/base-summary.json](run/base-summary.json), [run/base-run.log](run/base-run.log), host paths elided). Byte-identical to R130-CIO-MODELS's base summary (its own binary, same base), so the selection reproduces |
| The tests that load `lock_state.qv`, `resource_lifecycle.qv` or the view relation (R130-CIO-MODELS's list) | [scripts/tests.sh](scripts/tests.sh) | Every step exit 0: 90 passed, 0 failed ([run/base-tests.txt](run/base-tests.txt)), including the two tests R130-CIO-MODELS's withheld change moved |
| Pinned corpus route (`66910c10`) | not run | `measure --declared` cannot run on this host (brief) |
| Whole fluent-bit-system route | not run | Stalls on this host (brief) |

The change half is owed by the implementation. Parity then needs identical
unit and function verdicts, diagnostics and pinned counts, except that
`input_chunk_get` (`flb_input_chunk.c:2862`) may change its blocker reason
while staying Unknown (R130-CIO-MODELS measured it).

## The design question

The view `extern fn cio_chunk_is_locked(ch: ptr<mut, u8>) -> i32` (borrows
`ch`, no custody result, `quant #view_of chunkio/lock_state.qv`) must be
accepted against the model `cio_chunk_is_locked(chunk: borrow<'call, const,
Chunk> use one) -> i32`. The model's `const` is stronger than anything the
view carries: the view's custody facts (`resource_borrowed(ch)`,
`resource_return_none()`) say nothing about writes, and a caller analysed
under a `mut` spelling assumes the callee may write. So the view is sound
under the model. The reverse (a `mut` model under a `const` view) would
claim a no-write the model does not have, and must stay refused.

What is open is where that allowance lives.

### Design A: a built-in rule (the original card)

- **Change.** In `contract_views.rs`, give `RelationCheck::LifecycleProfiles`
  (declared and registered) a directional comparison: at a parameter
  position, a detailed `borrow<_, const, T>` (ABI `ptr<const,_>`) agrees with
  a view `ptr<mut,_>`. Everything else stays exact: results,
  pointer-to-pointer positions, `own<_>`, raw `ptr<const,_>` models, and the
  `projection` and `null_deref_beside` relations.
- **Lean.** In `ContractViewProjection.lean`, a `positionRefines` relation
  with theorems that `const borrow ⊑ ptr mut` holds for every custody fact
  the view carries, that the reverse is refused, and that equality implies
  refinement.
- **Tests.** In `crates/qcore-contract/tests/contract_views.rs`: accepted
  forward, refused reverse, refused result, refused pointer-to-pointer.
- **Cost.** It is the smallest change. But it is a hard-coded special case,
  which decision 2 rules out, and it cannot express other constraints.

### Design B: a per-function impl that injects a checked contract

- **Trait.** One trait in a shared module, say
  `contract/traits/view_constraints.qv`:

  ```
  trait CViewConstraint {
      // Required: the view positions whose C spelling is weaker than the
      // model's claim. No default.
      item unwritten: params;
      // Sealed default: the claim is discharged against the model, never
      // assumed.
      item discharge: obligation = model_borrow_const(unwritten);
  }
  ```

- **Impl.** It goes in the declaring module (decision of R130-INSTANCE-TRAIT:
  an impl may live beside the declaration it binds):

  ```
  impl CViewConstraint for cio_chunk_is_locked { unwritten = ch; }

  extern fn cio_chunk_is_locked(ch: ptr<mut, u8>) -> i32
  contract {
      requires resource_contract_v1;
      quant #view_of chunkio/lock_state.qv;
      quant #via CViewConstraint;
      ensures normal resource_borrowed(ch);
      ensures normal resource_return_none();
  };
  ```

- **How the relation reads it.** The loader elaborates the impl into an
  injected **contract-mode** clause attached to the view declaration (not a
  resource v1 clause): "no write through `ch`". The views checker treats it
  as an obligation, not a premise. It must be entailed by the detailed
  declaration (the model types the same position `borrow<_, const, _>`), or
  the relation refuses. Once discharged, the view position's effective
  mutability is `const`, and the ordinary equal-category comparison runs and
  agrees. A missing `unwritten`, a name that is not a parameter, a pointer
  position the model does not borrow `const`, or a second impl makes the
  module invalid: the load refuses, and `views --check`, `contracts.py check`
  and the corpus tests exit non-zero (Addendum 2 of R130-INSTANCE-TRAIT).
- **Notes.** A trait may also inject a note, for example "C spelling is
  `struct cio_chunk *`; the model's `const` is the chunk-source checker's
  no-write claim". In the integrator's reading, which this card shares, a
  note is documentation only: it is kept in the evidence, never discharges
  an obligation and never changes a verdict.
- **Consumers.** The resource gateway ignores the injected clause, as it
  ignores every non-resource-v1 channel today. A future consumer may use it
  only once it is discharged.
- **Lean.** State that an injected obligation is discharged by the model,
  that a view with a discharged no-write obligation is entailed by the model
  for the custody facts it carries, and that an undischarged one refuses.
- **Cost.** Each such function needs an impl, and a constraint the model
  does not discharge is refused, so the impl adds no trust. But the pattern
  is about the pair of types, not the function. Every future `const` model
  under a C-typed view would repeat the same impl.

### Design C: a trait implemented for built-in types (recommended)

Decision 3 permits trait-based extensions of built-in types. The allowance
becomes a property of the type pair, stated once:

```
// contract/traits/view_refinement.qv (closed prelude)
trait RefinesView<V> {
    // Sealed: every custody fact of a view typed V is implied by the same
    // fact at a position typed Self.
    item custody_facts: obligation = forall fact in resource_v1_custody { fact(Self) => fact(V) };
    // Sealed: what the detailed position claims beyond V; recorded as
    // relation evidence, never read as a premise of the view.
    item stronger: note;
}

impl<'a, T, U> RefinesView<ptr<mut, U>> for borrow<'a, const, T> {
    stronger = "no write through the pointer (the model's checked const)";
}
```

- **How the relation reads it.** `check_signature_agreement` stays exact for
  equal categories. At a position where they differ, the lifecycle-profiles
  check looks up `RefinesView<view type>` for the detailed type on the load
  path. Exactly one matching impl accepts the position and records the impl
  identity and its `stronger` note in the relation evidence. No impl or more
  than one is a refusal, not a degraded verdict: the multi-module guard
  already makes an unrelated pair an error. Results, `projection` and
  `null_deref_beside` keep the exact comparison until a card extends them.
- **Closure (the soundness point).** Any module could write an impl for a
  built-in type, including the unsound reverse `impl RefinesView<ptr<const,
  U>> for borrow<'a, mut, T>`. So impls for built-in types are admitted only
  from one closed prelude module, each pinned to a named Lean theorem that
  proves it lawful. This mirrors how `REGISTERED_RELATIONS` bridges are
  registered. An impl outside the prelude, or one without its witness, makes
  the load refuse with a diagnostic. Provider modules may not add impls for
  built-in types.
- **The impl for `cio_chunk_is_locked`.** None is needed. The view is the
  plain projection with `quant #view_of chunkio/lock_state.qv`. The
  relation's evidence names the prelude impl that accepted position 0.
- **Lean.**
  - Add to `ContractViewProjection.lean`, or to a new
    `QCore/ViewRefinement.lean` with its own `AuditViewRefinement.lean`:
    - a `lawful` predicate over (detailed type, view type) pairs: every
      custody fact the view can state at that position holds whenever the
      detailed position's facts hold;
    - `const_borrow_refines_mut_ptr : lawful (borrow const T) (ptr mut U)`;
    - `mut_borrow_does_not_refine_const_ptr : ¬ lawful (borrow mut T) (ptr const U)`;
    - `equal_types_are_lawful`;
    - the relation soundness theorem, quantified over every lawful impl: if
      every position is equal or carries a lawful impl, the model entails
      the view's custody facts.
  - It must be placeholder-free, with no project axioms.
- **Tests.** In existing binaries only:
  - `crates/qcore-contract/tests/contract_views.rs`:
    - the forward pair is accepted and its evidence names the impl;
    - the reverse pair is refused;
    - a provider-module impl for a built-in type is refused;
    - a duplicate prelude impl is refused;
    - an impl with a missing required item is refused (hard failure);
    - a result-position difference is still refused.
  - `compiler/tests/qcore_contract_corpus.rs`: the real corpus loads, with
    the new relation in the lock.
  - The two chunk-source tests R130-CIO-MODELS named are unchanged
    (`lock_state.qv` is not edited).
- **Cost.** It needs type targets and a closed-provenance rule from the trait
  mechanism. In return, there is no per-function boilerplate and no special
  case in Rust, and the next pair (for example `own<T>` under a `ptr<mut,_>`
  borrowed view) is a new prelude impl with its own theorem.

### Comparison

| | A built-in rule | B per-function impl | C built-in-type trait |
|---|---|---|---|
| Matches decisions 1 to 3 | no (decision 2) | yes (1, 2) | yes (1, 2, 3) |
| Where the trust sits | Rust code plus Lean | the model discharges each injected clause | closed prelude impls, each with a Lean witness |
| Per-function text | none | one impl each | none |
| Fail-closed on misuse | n/a | refuse undischarged or missing items | refuse non-prelude or duplicate impls, missing items |
| Needs from R130-INSTANCE-TRAIT | nothing | contract-mode injection items | type targets, generic parameters, closed provenance |
| Effect on the chunk-source certificate | none | none | none |

Recommendation: **C**, with B's injected contract kept as the route for
constraints that are per function rather than per type pair. Under C,
`cio_chunk_is_locked` becomes an ordinary projection. The allowance is
stated once and proved once in Lean. A misdirected impl cannot enter,
because built-in-type impls are closed. Under every design the model
`lock_state.qv` keeps `const`, so the chunk-source certificate and its two
tests cannot move.

## What this needs from R130-INSTANCE-TRAIT

Seen on its branch (`worktree-agent-a0f92a5151f27d651`; only its probe and
PREDICTION.md are committed): traits refining the built-in
`resource_registration` capability, function-keyed `impl`s, sealed defaults
with `quant #overwritable`, `quant #via TRAIT;`, and elaboration into plain
resource v1 clauses plus a registration trace. Not visible there, and needed:

1. **Type targets.** `impl … for <built-in type>`, with lifetime and type
   variables (`borrow<'a, const, T>`), and a trait parameter for the view
   type (`RefinesView<V>`) or an equivalent associated type.
2. **A consumer other than the resource gateway.** Items whose elaboration
   target is the contract-view relation (an obligation the views checker
   discharges), not resource v1 clauses.
3. **Contract-mode injection and notes.**
   - An item kind that attaches a checked contract clause to a declaration,
     outside the resource v1 vocabulary (design B).
   - A `note` item kind, kept as evidence and never read as a premise.
4. **Closed provenance for built-in-type impls.** A prelude module, and a
   loader rule that refuses impls for built-in types anywhere else. Each
   prelude impl is pinned to a Lean theorem name (design C).
5. **Hard failure** for a missing required item, an unknown item or a
   duplicate impl, in `views --check` and `contracts.py check` as well as the
   loader (Addendum 2).

## Implementation steps, once the mechanism lands

1. Run `PREDICTION.md` (`route system` / `none`: the system route's only
   call site is `input_chunk_get`, which stays Unknown).
2. Add the prelude trait and impl (C), the views-checker lookup, the Lean
   module and audit, and the spec text. Today the multi-module relation is
   described only in the views checker's comments and the rule docs. The
   implementation should add the description to the contract specification
   beside the trait subsection. Then rerun `gen_rule_docs.py` and
   `gen_lean_roots.py`.
3. Add `cio_chunk_is_locked` to `chunkio/resource_lifecycle.qv`:
   `ch: ptr<mut, u8>`, `quant #view_of chunkio/lock_state.qv`,
   `resource_borrowed(ch)`, `resource_return_none()`, with no callback clause
   (no logging path). Replace the module header's omission paragraph with
   the audit citation.
4. Run `quirin-audit pin` at `1a9b0d532`, `views --sync` / `--check`,
   `contracts.py sync` / `check`, and `pin --check` at the three live
   revisions. The body is identical there, so the declaration is in force
   through the `1a9b0d532` identity.
5. Do the change half of the parity runs above with the same inputs, then
   Windows-target Clippy and the LLP64 scan.

## Files likely to conflict

None, since no source changes. The implementation will touch:
- `crates/qcore-contract/src/contract_views.rs`;
- `proof/QCore/ContractViewProjection.lean`;
- `docs/QCORE_CONTRACT_SPEC_r0_3.md` (C04, beside R130-INSTANCE-TRAIT's
  subsection);
- `providers/qcore-provider-chunkio/contracts/chunkio/resource_lifecycle.qv`
  (R130-CIO-MODELS adds `cio_chunk_delete` there);
- `providers/contract-views.lock`;
- the chunkio locks.

## Follow-ups

- Implement design C (or the chosen one) on the tip that includes
  R130-INSTANCE-TRAIT, then project `cio_chunk_is_locked` (user decision
  pending on the design choice).

## Gate

No semantic change, so no scoped gate was run (brief: no gate for a
records-only change). Logs are under the worktree's `private/ccm/`.

| Step | Exit | Counts |
|---|---|---|
| `gate_slot.py build -- cargo build --release --locked -p qcore-audit` | 0 | |
| Base parity run (`scripts/parity_run.sh base`) | 0 | |
| Base referring tests (`scripts/tests.sh base`) | 0 each | |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

The queue's ChunkIO bullet is not edited: it still records
`cio_chunk_is_locked` as omitted, which stays true, and R130-CIO-MODELS
edits that bullet in this batch.
