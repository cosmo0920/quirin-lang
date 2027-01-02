-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

import QCore.DerivedResult
import QCore.CallInstantiation

/-!
# Discarded derived call result in a condition (card W44-CONDITION-DISCARDED-DERIVED-RESULT)

Formalizes and verifies the lowering rule shared by `legacy_condition_desugar.rs`
(card W44-BRANCH-CONDITION-CALLS), `legacy_condition_routes.rs` (B02/B03), and
`legacy_classify.rs` (card W43-LIBC-RESULT-ALIAS):

> A discarded derived call result in a controlling expression (such as
> `if (strchr(s, ':') != NULL)` or `while (flag && strchr(s, ':') != NULL)`)
> is lowered as a discarded `None` (`destination = none`, `produced_sites = []`),
> not bound to a fresh synthetic temporary.

## What is proved

1. **Equivalence to temporary-bound-then-discarded (`discarded_derived_equiv_temp`).**
   Because a derived result owns no resource (it allocates no site and changes no
   resource status), lowering a discarded derived call as a borrowed use of its
   base (`discardedAsNone`) produces the exact same resource statuses, bindings,
   diagnostics, delivered sites, exit leak list (`close`), and verdict
   (`classify`) as binding the result to a fresh temporary `tmp`, optionally
   testing `tmp` for null, and discarding `tmp` at the end of the expression
   (`boundToFreshTempThenDiscarded`).
2. **No phantom temporary leak (`discarded_derived_live_source_is_safe`).**
   Evaluating a discarded derived call over a live base leaves resource statuses
   unchanged, so releasing the base afterward certifies `.safe`.
3. **Preservation of source-base liveness obligations.**
   - A freed derived source still accuses `.useAfterRelease` (`.defect`, never `.safe`).
   - A freed identity source still records `.unknown` (never `.safe`).
   - Testing a discarded derived result never narrows or removes the base's live
     resource site, so an unreleased base still yields `.leak` (`.defect`).
4. **Custody-use controls (`QCore.CallInstantiation` alignment).**
   - `ResultClass.derived` under `ResultUse.tested` is accepted for non-recursive
     callees (`tested_derived_accepted`), whereas `ResultClass.owned` and
     `ResultClass.reallocated` are always refused (`tested_owned_refused`,
     `tested_reallocated_refused`).
   - Binding a derived result and passing it to `release` is accused (`.invalidRelease`)
     or refused (`.unknown`), never `.safe`.
-/

namespace QCore.ConditionDiscardedDerivedResult

open QCore.DerivedResult
open QCore.CallInstantiation

/-- Remove a synthetic temporary binding when it goes out of scope. -/
def dropBinding (s : State) (tmp : Nat) : State :=
  { s with binding := update s.binding tmp none }

/-- Lowering a discarded derived call `f(base, ...)` in a condition as a
discarded `None`: it still performs the borrowed use of `base` (preserving
liveness checks), allocates no resource site, and binds no destination. -/
def discardedAsNone (s : State) (base : Nat) : State :=
  transfer s (.use base)

/-- The alternative lowering: check the borrowed use of `base`, bind the
derived result to a fresh synthetic temporary `tmp`, test `tmp` against null
(choosing edge `isNull`), and discard `tmp` at the end of the leaf. -/
def boundToFreshTempThenDiscarded (s : State) (tmp base : Nat)
    (e : Extent) (c : Bool) (isNull : Bool) : State :=
  let s1 := transfer s (.use base)
  let s2 := transfer s1 (.derive tmp base e c)
  let s3 := transfer s2 (.nullTest tmp isNull)
  dropBinding s3 tmp

/-- Pointwise state equivalence (avoids needing function extensionality). -/
structure StateEquiv (s₁ s₂ : State) : Prop where
  status_eq : ∀ site, s₁.status site = s₂.status site
  binding_eq : ∀ v, s₁.binding v = s₂.binding v
  diagnostics_eq : s₁.diagnostics = s₂.diagnostics
  delivered_eq : s₁.delivered = s₂.delivered

/-! ### Helper lemmas on `transfer` and `derive` -/

private theorem use_preserves_binding (s : State) (base v : Nat) :
    (transfer s (.use base)).binding v = s.binding v := by
  cases hb : s.binding base with
  | none => simp [transfer, transferBase, hb]
  | some b =>
      obtain ⟨t, d⟩ := b
      cases d with
      | identity =>
          cases t with
          | none => simp [transfer, transferBase, hb]
          | some site =>
              simp only [transfer, transferBase, hb]
              split <;> rfl
      | derived e c =>
          cases t with
          | none => simp [transfer, transferBase, hb]
          | some site =>
              simp only [transfer, hb]
              split <;> rfl
      | mixed =>
          cases t with
          | none => simp [transfer, transferBase, hb]
          | some site =>
              simp only [transfer, transferBase, hb]
              split <;> rfl

private theorem derive_binding_is_derived (s : State) (tmp base : Nat)
    (e : Extent) (c : Bool) :
    ∃ t d, (transfer s (.derive tmp base e c)).binding tmp = some ⟨t, d⟩ ∧
      (d = .mixed ∨ ∃ e' c', d = .derived e' c') := by
  cases hb : s.binding base with
  | none =>
      refine ⟨none, .derived e c, ?_, Or.inr ⟨e, c, rfl⟩⟩
      simp [transfer, update, hb]
  | some b =>
      obtain ⟨t, bd⟩ := b
      cases bd with
      | identity =>
          refine ⟨t, .derived e c, ?_, Or.inr ⟨e, c, rfl⟩⟩
          simp [transfer, update, hb, deriveFrom]
      | derived e0 c0 =>
          refine ⟨t, deriveFrom (.derived e0 c0) e c, ?_, Or.inr ⟨_, _, rfl⟩⟩
          simp [transfer, update, hb]
      | mixed =>
          refine ⟨t, .mixed, ?_, Or.inl rfl⟩
          simp [transfer, update, hb, deriveFrom]

/-- When `base` is not `mixed`, `derive tmp base e c` binds `tmp` to a `.derived`
derivation (never `.identity`, never `.mixed`). -/
private theorem derive_non_mixed_is_derived (s : State) (tmp base : Nat)
    (e : Extent) (c : Bool)
    (hnm : ∀ t, s.binding base ≠ some ⟨t, .mixed⟩) :
    ∃ t e' c', (transfer s (.derive tmp base e c)).binding tmp = some ⟨t, .derived e' c'⟩ := by
  cases hb : s.binding base with
  | none =>
      exact ⟨none, e, c, by simp [transfer, update, hb]⟩
  | some b =>
      obtain ⟨t, bd⟩ := b
      cases bd with
      | identity =>
          exact ⟨t, e, c, by simp [transfer, update, hb, deriveFrom]⟩
      | derived e0 c0 =>
          exact ⟨t, if e0 = .exact ∧ e = .exact then .exact else .interior, c0 || c,
            by simp [transfer, update, hb, deriveFrom]⟩
      | mixed =>
          exact absurd hb (hnm t)

/-! ### Core equivalence: discarded-derived-as-None vs temporary-bound-then-discarded -/

private theorem derived_null_test_preserves_diagnostics (s : State) (x : Nat)
    (t : Option Nat) (e : Extent) (c : Bool) (isNull : Bool)
    (hb : s.binding x = some ⟨t, .derived e c⟩) :
    (transfer s (.nullTest x isNull)).diagnostics = s.diagnostics := by
  cases isNull <;> simp [transfer, hb]

private theorem derived_null_test_preserves_delivered (s : State) (x : Nat)
    (t : Option Nat) (e : Extent) (c : Bool) (isNull : Bool)
    (hb : s.binding x = some ⟨t, .derived e c⟩) :
    (transfer s (.nullTest x isNull)).delivered = s.delivered := by
  cases isNull <;> simp [transfer, hb]

/-- **Equivalence theorem.** For any fresh temporary `tmp` (`s.binding tmp = none`)
and non-mixed `base`, lowering a discarded derived call as a discarded `None`
(`discardedAsNone`) is observationally identical to binding the result to `tmp`,
testing `tmp` against null, and discarding `tmp` (`boundToFreshTempThenDiscarded`). -/
theorem discarded_derived_equiv_temp (s : State) (tmp base : Nat)
    (e : Extent) (c : Bool) (isNull : Bool)
    (hfresh : s.binding tmp = none)
    (hnm : ∀ t, s.binding base ≠ some ⟨t, .mixed⟩) :
    StateEquiv (boundToFreshTempThenDiscarded s tmp base e c isNull)
               (discardedAsNone s base) := by
  have hnm1 : ∀ t, (transfer s (.use base)).binding base ≠ some ⟨t, .mixed⟩ := by
    intro t ht
    rw [use_preserves_binding] at ht
    exact hnm t ht
  obtain ⟨t, e', c', hbind⟩ :=
    derive_non_mixed_is_derived (transfer s (.use base)) tmp base e c hnm1
  have hstatus :
      (boundToFreshTempThenDiscarded s tmp base e c isNull).status =
        (transfer s (.use base)).status := by
    simp only [boundToFreshTempThenDiscarded, dropBinding]
    rw [a_derived_null_test_keeps_every_status _ tmp t e' c' hbind isNull]
    exact deriving_changes_no_status (transfer s (.use base)) tmp base e c
  have hdiag :
      (boundToFreshTempThenDiscarded s tmp base e c isNull).diagnostics =
        (transfer s (.use base)).diagnostics := by
    simp only [boundToFreshTempThenDiscarded, dropBinding]
    rw [derived_null_test_preserves_diagnostics _ tmp t e' c' isNull hbind]
    simp only [transfer]
  have hdeliv :
      (boundToFreshTempThenDiscarded s tmp base e c isNull).delivered =
        (transfer s (.use base)).delivered := by
    simp only [boundToFreshTempThenDiscarded, dropBinding]
    rw [derived_null_test_preserves_delivered _ tmp t e' c' isNull hbind]
    simp only [transfer]
  refine ⟨?_, ?_, hdiag, hdeliv⟩
  · intro site
    exact congrFun hstatus site
  · intro v
    simp only [boundToFreshTempThenDiscarded, dropBinding, update]
    by_cases hv : v = tmp
    · subst hv
      simp only [↓reduceIte, discardedAsNone]
      rw [use_preserves_binding]
      exact hfresh.symm
    · simp only [hv, ↓reduceIte, discardedAsNone]
      rw [a_derived_null_test_keeps_every_other_binding _ tmp v t e' c' hbind isNull hv]
      exact (deriving_binds_only_its_destination (transfer s (.use base)) tmp base e c v hv).1

/-- Both lowerings yield the exact same closed diagnostic list (including leak
detection) and therefore the exact same verdict. -/
theorem discarded_derived_close_and_classify_eq_temp (s : State) (tmp base : Nat)
    (e : Extent) (c : Bool) (isNull : Bool) (sites : List Nat)
    (hfresh : s.binding tmp = none)
    (hnm : ∀ t, s.binding base ≠ some ⟨t, .mixed⟩) :
    close (boundToFreshTempThenDiscarded s tmp base e c isNull) sites =
      close (discardedAsNone s base) sites ∧
    classify (close (boundToFreshTempThenDiscarded s tmp base e c isNull) sites) =
      classify (close (discardedAsNone s base) sites) := by
  have heq := discarded_derived_equiv_temp s tmp base e c isNull hfresh hnm
  have hclose :
      close (boundToFreshTempThenDiscarded s tmp base e c isNull) sites =
        close (discardedAsNone s base) sites := by
    unfold close
    have hfm :
        sites.filterMap (fun site =>
          if (boundToFreshTempThenDiscarded s tmp base e c isNull).status site = some .live
          then some (Diagnostic.leak site) else none) =
        sites.filterMap (fun site =>
          if (discardedAsNone s base).status site = some .live
          then some (Diagnostic.leak site) else none) := by
      induction sites with
      | nil => rfl
      | cons hd tl ih => simp [List.filterMap, heq.status_eq hd, ih]
    rw [hfm, heq.diagnostics_eq]
  exact ⟨hclose, congrArg classify hclose⟩

/-! ### Preservation of source-base liveness obligations -/

/-- A discarded derived call in a condition over a **derived** pointer whose
base has been released still accuses `useAfterRelease` and is never `Safe`. -/
theorem discarded_derived_freed_derived_source_accuses_uaf (s : State)
    (base site : Nat) (e : Extent) (c : Bool)
    (hb : s.binding base = some ⟨some site, .derived e c⟩)
    (hr : s.status site = some .released) :
    (discardedAsNone s base).diagnostics = .useAfterRelease site :: s.diagnostics ∧
    classify (discardedAsNone s base).diagnostics ≠ .safe := by
  have hd : (discardedAsNone s base).diagnostics = .useAfterRelease site :: s.diagnostics :=
    a_use_after_the_base_is_released_is_a_candidate s base site e c hb hr
  refine ⟨hd, ?_⟩
  apply a_candidate_is_never_safe _ site
  exact Or.inr (by rw [hd]; exact List.mem_cons_self ..)

/-- A discarded derived call in a condition over an **identity** pointer whose
site has been released still records `.unknown` (fail-closed refusal) and is
never `Safe`. -/
theorem discarded_derived_freed_identity_source_refuses (s : State)
    (base site : Nat)
    (hb : s.binding base = some ⟨some site, .identity⟩)
    (hr : s.status site = some .released) :
    (discardedAsNone s base).diagnostics = .unknown :: s.diagnostics ∧
    classify (discardedAsNone s base).diagnostics ≠ .safe := by
  have hd : (discardedAsNone s base).diagnostics = .unknown :: s.diagnostics := by
    simp [discardedAsNone, transfer, transferBase, hb, hr]
  refine ⟨hd, ?_⟩
  apply a_refusal_is_never_safe
  rw [hd]
  exact List.mem_cons_self ..

/-- A discarded derived call in a condition never changes any resource status,
so it can neither fabricate a leak (no phantom temporary) nor erase an existing
live resource's obligation. -/
theorem discarded_derived_preserves_all_statuses (s : State) (base : Nat) :
    (discardedAsNone s base).status = s.status := by
  cases hb : s.binding base with
  | none => simp [discardedAsNone, transfer, transferBase, hb]
  | some b =>
      obtain ⟨t, d⟩ := b
      cases d with
      | identity =>
          cases t with
          | none => simp [discardedAsNone, transfer, transferBase, hb]
          | some site =>
              simp only [discardedAsNone, transfer, transferBase, hb]
              split <;> rfl
      | derived e c =>
          cases t with
          | none => simp [discardedAsNone, transfer, transferBase, hb]
          | some site =>
              simp only [discardedAsNone, transfer, hb]
              split <;> rfl
      | mixed =>
          cases t with
          | none => simp [discardedAsNone, transfer, transferBase, hb]
          | some site =>
              simp only [discardedAsNone, transfer, transferBase, hb]
              split <;> rfl

/-- Over a live base, a discarded derived call is a complete no-op on the
abstract state (no diagnostics, no status change, no phantom temporary). -/
theorem discarded_derived_live_source_is_noop (s : State) (base site : Nat)
    (d : Derivation) (hb : s.binding base = some ⟨some site, d⟩)
    (hl : s.status site = some .live) :
    discardedAsNone s base = s := by
  cases d <;> simp [discardedAsNone, transfer, transferBase, hb, hl]

/-! ### Alignment with `QCore.CallInstantiation` custody controls -/

/-- A discarded/tested derived result is accepted for any non-recursive callee. -/
theorem tested_derived_accepted (standing : Standing) (identity : Bool)
    (h : standing ≠ .recursive) :
    accept standing .derived identity .tested = .accept := by
  cases standing with
  | declared => rfl
  | validated => rfl
  | recursive => exact absurd rfl h

/-- An owned result tested (discarded) in a condition is always refused. -/
theorem tested_owned_refused (standing : Standing) (identity : Bool) :
    accept standing .owned identity .tested ≠ .accept := by
  cases standing <;> simp [accept, ResultClass.resourceFree]

/-- A reallocated result tested (discarded) in a condition is always refused. -/
theorem tested_reallocated_refused (standing : Standing) (identity : Bool) :
    accept standing .reallocated identity .tested ≠ .accept := by
  cases standing <;> simp [accept, ResultClass.resourceFree]

/-- If a derived result IS bound to a variable and passed to `release` (custody
use), the verdict is never `.safe` (interior is accused, exact/mixed is refused). -/
theorem derived_result_passed_to_release_is_never_safe (s : State) (x : Nat)
    (b : Binding) (hb : s.binding x = some b) (hd : b.derivation ≠ .identity) :
    classify (transfer s (.release x)).diagnostics ≠ .safe := by
  obtain ⟨t, d⟩ := b
  cases d with
  | identity => exact absurd rfl hd
  | mixed =>
      apply a_refusal_is_never_safe
      cases t <;> simp [transfer, hb]
  | derived e c =>
      cases t with
      | none =>
          apply a_refusal_is_never_safe
          simp [transfer, hb]
      | some site =>
          cases e with
          | interior =>
              simp only [transfer, hb]
              split
              · exact a_candidate_is_never_safe _ site (Or.inr (List.mem_cons_self ..))
              · exact a_candidate_is_never_safe _ site (Or.inl (List.mem_cons_self ..))
          | exact =>
              simp only [transfer, hb]
              split
              · exact a_candidate_is_never_safe _ site (Or.inr (List.mem_cons_self ..))
              · exact a_refusal_is_never_safe _ (List.mem_cons_self ..)

/-! ### Non-vacuity concrete witnesses -/

/-- `b = alloc(); p = strchr(b, ':'); free(b); if (strchr(p, '.') != NULL) {}`
still accuses `useAfterRelease 0` (`.defect`). -/
theorem witness_freed_derived_source_in_condition_is_use_after_release :
    let s := run [.acquire 0 0, .derive 1 0 .interior true, .release 0]
    (discardedAsNone s 1).diagnostics = [.useAfterRelease 0] ∧
    classify (close (discardedAsNone s 1) [0]) = .defect := by
  decide

/-- `b = alloc(); free(b); if (strchr(b, ':') != NULL) {}`
still refuses with `.unknown` (`.indeterminate`, never `.safe`). -/
theorem witness_freed_identity_source_in_condition_is_refused :
    let s := run [.acquire 0 0, .release 0]
    (discardedAsNone s 0).diagnostics = [.unknown] ∧
    classify (close (discardedAsNone s 0) [0]) = .indeterminate := by
  decide

/-- `b = alloc(); if (strchr(b, ':') != NULL) {} free(b);`
certifies `.safe` with no phantom temporary leak. -/
theorem witness_live_source_in_condition_certifies_safe :
    let s0 := run [.acquire 0 0]
    let s1 := discardedAsNone s0 0
    let s2 := transfer s1 (.release 0)
    close s2 [0] = [] ∧ classify (close s2 [0]) = .safe := by
  decide

/-- `b = alloc(); if (!strchr(b, ':')) return;`
still detects `.leak 0` on the early-return path. -/
theorem witness_discarded_derived_condition_does_not_hide_base_leak :
    let s0 := run [.acquire 0 0]
    let s1 := discardedAsNone s0 0
    close s1 [0] = [.leak 0] ∧ classify (close s1 [0]) = .defect := by
  decide

end QCore.ConditionDiscardedDerivedResult
