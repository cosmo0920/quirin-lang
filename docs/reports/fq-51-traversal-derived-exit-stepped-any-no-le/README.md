# FQ-51: an `Any`-stepped exit is never published derived

Base `24d4db098` · Branch `card/fq-51-traversal-derived-exit-stepped-any-no-le` ·
Follow-up `TRAVERSAL-DERIVED-EXIT-STEPPED-ANY-NO-LEAN` (retired) · Lean
`QCore.IndexTraversal` · Triage: [FT-2](../ft-2-followup-triage/)

## Increment paragraph

**FQ-51 (2026-12-15).** The W43-INDEX-TRAVERSAL integration added one rule to
`observe_exit`: an exit that escapes a pointer which may sit at its object's
start (`Stepped::Any`) is not reported as `ReturnedValue::Derived`, so an
inferred derived-result summary never publishes it and no caller is accused of
releasing what may be the formal's own allocation
([integration record](../w43-index-traversal/integration/integration-confirmation.md)).
It had test re-pins and no Lean. `QCore.IndexTraversal` now models the rule
and proves that an `Any`-stepped exit is never published derived, that a
`Forward`-stepped exit is published as an interior or a borrowed result (never
an exact one), and that a published interior `Forward` exit lies strictly after
its base's start. The guard moved, unchanged, into its own function, and a
single-source decision-vector file binds it, together with `Derivation::step`
and `Derivation::join_derivations`, to the Lean. Weakening the guard turns the
binding red. No verdict, lock or pinned expectation moves.

## Check before building

- `git log --oneline 24d4db098 --grep TRAVERSAL-DERIVED-EXIT-STEPPED-ANY-NO-LEAN`:
  no commit.
- The follow-up is still in `named_followups`. Its cited site
  (`legacy_c.rs:10191-10194`) has moved: the guard is in
  `crates/qcore-c-gateway/src/legacy_transfer.rs`, in `observe_exit`'s escape
  arm, with the same pattern `stepped: Stepped::No | Stepped::Forward`.
- `IndexTraversal.lean` had no exit or summary term, and
  `DerivedResultInference.lean` had no stepped term. The follow-up was open as
  the triage described it.

## What changed

- `proof/QCore/IndexTraversal.lean`: a new section, *Exits: what a returned
  stepped pointer publishes*. The existing lattice has only the exact and
  interior extents. The exit rule also sees rule 12y's borrowed extent, which a
  step keeps, so the section models the Rust `Derivation` on the fields the
  rule reads:
  - `ExitExtent`, `ExitDerivation` and `Published`;
  - `exitStep` (`Derivation::step`), `exitJoin` (`Derivation::join_derivations`)
    and `publish` (the guard);
  - `wellStepped`, an inductive `Reachable` (identities, declared results,
    which start unstepped, and their steps and joins), `allExit`, and
    `ExitDerivation.toLattice`.
- `proof/AuditIndexTraversal.lean`: audits the 12 new theorems and the 6
  generated vector theorems.
- `crates/qcore-c-gateway/src/legacy_transfer.rs`: **a behaviour-preserving
  extraction.** The derived arm of `observe_exit`'s escape (known, one target,
  `Derived` with `stepped: Stepped::No | Stepped::Forward`) moved, with the
  same pattern, into `published_derived_exit(&AbstractPointer) ->
  Option<ReturnedValue>`. The arm now reads `Some(pointer) if
  published_derived_exit(pointer).is_some()`. It sits in the same position, so
  the arms before and after it see the same pointers as before.
- `crates/qcore-c-gateway/tests/vectors/traversal_exit_publication.vectors.json`
  (new): three tables. `exit_publish` has 44 rows: every derivation, known or
  unknown, one or several targets. `exit_step` has 22 rows and `exit_join` has
  121; both are exhaustive over the 11 derivations.
- `proof/QCore/Vectors/IndexTraversalVectors.lean` (generated) and
  `proof/QCore.lean` (regenerated root).
- `crates/qcore-c-gateway/tests/unit/legacy_c.rs`: the Rust binding
  `traversal_exit_publication::traversal_exit_publication_vectors_hold`.

No rule document changes: the rule's stated behaviour is unchanged.

## Theorems (`QCore.IndexTraversal`)

| Theorem | Statement |
|---|---|
| `an_any_stepped_exit_is_never_published_derived` | `publish u o (.derived e .any) = .notDerived` for every extent, knownness and target count. |
| `a_reachable_stepped_derivation_is_never_exact` | A `Reachable` derivation `.derived e s` with `s ≠ .no` has `e ≠ .exact`. |
| `a_forward_stepped_exit_is_published_interior_or_borrowed` | A known, single-site, reachable `.derived e .forward` is published `.interior` or `.borrowed`. |
| `a_published_forward_interior_exit_lies_after_its_base` | `.derived .interior .forward` is published `.interior`, and every offset that `.derived .interior c .forward` admits in the lattice's offset semantics is positive. |
| `only_a_derived_binding_is_published` | Identity and mixed bindings are never published derived. |
| `an_unresolved_exit_is_never_published` | An unknown binding, or one over several sites, is never published. |
| `reachable_is_well_stepped` | Every `Reachable` derivation is `wellStepped`. |
| `exit_step_keeps_well_stepped_all`, `exit_join_keeps_well_stepped_all` | Step and join preserve `wellStepped`. |
| `exit_step_agrees_with_the_lattice`, `exit_join_agrees_with_the_lattice` | On the exact and interior extents, `exitStep` and `exitJoin` are the existing `step` and `join`, so the loop-soundness theorems above apply to the derivations the exit rule reads. |
| `mem_allExit` | `allExit` lists every `ExitDerivation`. |

The generated module adds `exit_publish_vectors_hold`, `exit_step_vectors_hold`,
`exit_join_vectors_hold` and their three `_count` theorems. All of them use
only `propext`, or no axiom at all.

**What a `Forward`-stepped exit is.** The follow-up asked for a theorem that "a
Forward-stepped derived result is interior after its base". The Rust is more
precise, and so is the proof. A forward step keeps a borrowed binding borrowed
(rule 12y), so a published `Forward` exit is interior **or borrowed**. It is
never exact. When it is interior, it is strictly after its base's start. A
borrowed one is still refused at a release, never accused (rule 12y). This
restates the premise; it is not a gap.

## Rust binding and controls

`traversal_exit_publication_vectors_hold` reads the JSON with `include_str!`.
For `exit_publish`, it builds an `AbstractPointer` (sites `{0}` or `{0, 1}`) and
runs `published_derived_exit`. It checks the returned site and checks that the
copied-through `nullable` and `const_dropped` stay `false`. For `exit_step` and
`exit_join`, it runs `Derivation::step` and `Derivation::join_derivations`.
The Lean side checks the same rows with `decide`. Both sides read one file, so
neither holds a hand-copied constant.

**Mutation check (temporary, not committed).** Replacing the guard's
`stepped: Stepped::No | Stepped::Forward` with `stepped: _` in
`published_derived_exit` made the test fail:

```
decision vector mismatch in `traversal_exit_publication.exit_publish` id `publish_exact_any_known_one`
  left: "exact"
 right: "notDerived"
```

The test exited 101 (`private/t-mutation.log`). The file was then restored, and
the committed guard is unchanged.

**Premises (trust boundary 28).** The rows fix `const_dropped` and `nullable`
to `false`; the guard never reads either. Two things are review premises, not
proofs:

- the arms after the derived arm report no `ReturnedValue::Derived`. Today they
  report `Ambiguous` for every non-identity binding;
- the Rust-to-Lean correspondence beyond the bound rows.

## Verdict movement

None. The extraction is behaviour-preserving, and the guard pattern is
byte-identical. No verdict lock, pinned expectation, contract or lock file is
touched. The scoped gate's Rust suite (below) is the measurement.

## What stays open

Nothing of this follow-up.

**Registered: `TRAVERSAL-ACCUSABLE-GUARD-VECTOR-BINDING`.** The sibling release
guard `derived_release_is_accusable` repeats the
`Stepped::No | Stepped::Forward` pattern. Its Lean `accusable` is proved, but no
vector binds it to the Rust. It is out of this card's scope.

## Findings

- The follow-up's location (`legacy_c.rs:10191-10194`) is stale. The guard now
  lives in `legacy_transfer.rs`.
- The follow-up said "interior after its base". The measured Rust behaviour is
  "interior or borrowed", because of rule 12y; see *What a `Forward`-stepped
  exit is* above. No analysis gap was found, and no behaviour changed.

## Files likely to conflict

- `proof/QCore.lean` (generated root, one import line).
- `proof/AuditIndexTraversal.lean` and the tail of
  `proof/QCore/IndexTraversal.lean`. Both are appended to.
- `crates/qcore-c-gateway/tests/unit/legacy_c.rs`. A module is appended at the
  end.
- `crates/qcore-c-gateway/src/legacy_transfer.rs`. This touches the escape arm
  of `observe_exit`, and a new function is added before
  `derived_release_is_accusable`.
- `docs/reports/INDEX.md` (generated).

## Gate

| Command | Exit | Result | Log |
|---|---|---|---|
| `gate_slot.py lean -- gate_lean.py --module QCore.IndexTraversal --module QCore.Vectors.IndexTraversalVectors --audit AuditIndexTraversal.lean` | 0 | 2 targets built, 1 audit passed | `private/lean2.log` |
| `gate_slot.py build -- cargo test -p qcore-c-gateway --lib -- traversal_exit_publication` | 0 | 1 passed | `private/t1.log` |
| same, with the guard temporarily weakened to `stepped: _` | 101 | 1 failed, as intended | `private/t-mutation.log` |
| `cargo fmt --all -- --check` | 0 | clean | |
| `gate_slot.py build -- cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` | 0 | clean | `private/clippy.log` |
| `gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --all-targets -- -D warnings` | 0 | clean | `private/win-clippy.log` |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | 32 vector files, 32 generated modules | |
| `python3 -m unittest scripts/tests/test_decision_vectors.py` | 0 | 23 tests | |

No C fixture is added, so the LLP64 scan has nothing new to read. 
**Scoped card gate** (on `93d0ac30e`). The command was
`env.sh python3 scripts/gate_scope.py --base 24d4db098 --out <worktree>/private/gate`.
It exited 0 with 8 of 8 steps passed. [gate.json](gate.json) records the
selection. The diff reaches `qcore-c-gateway` as a whole, so the whole Rust
suite ran. The `proof/QCore.lean` root changed, so the whole Lean audit ran.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | clean |
| clippy | 0 | clean |
| lean (`check_lean_audits.py`) | 0 | 668 audits |
| python | 0 | 933 tests |
| rust-suite | 0 | 777 units: 11,255 passed, 0 failed, 25 ignored, 823 summaries |
| probe-reevaluation_probe | 0 | |
| probe-reevaluation_followup | 0 | |

The logs are in `private/gate/` (private).
