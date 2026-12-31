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

import QCore.NullJoinDischarge

/-!
# Loop-carried loaded dereference under a correlated value guard (card K5-LOOP-CARRIED-LOADED-DEREFERENCE)

Models the `pack_header` (`cmt_encode_msgpack.c`) pattern where a local pointer
`summary` is initialized to `NULL`, loaded from `map->parent` only under a
correlated value guard `G` (`map->type == CMT_SUMMARY`), joined with the
`NULL`-constant else branch, and later dereferenced under the same guard `G`
both before and inside a `for` loop.

* **Soundness.** `holds_on_side_sound`, `join_sound_left`, `join_sound_right`,
  `refine_guard_true_sound`, `refine_guard_false_sound`, and
  `admitted_implies_from_loaded` prove that clearing `nullOnPath` on `G`'s true
  edge preserves the concretization `gamma` and every admitted dereference
  rests on a loaded (non-`NULL`-constant) binding.
* **Loop-carried invariance (induction on `n : Nat`).**
  `loop_preserve_invariant` and `pack_header_loop_admitted_for_all_iterations`
  prove by induction on iteration count `n` that when the loop body writes
  neither `summary` nor the guard `G`, the correlated loaded binding stays
  admitted at every loop iteration.
* **Fail-closed counterexamples.** `unguarded_after_first_if_stays_refused`,
  `write_binding_breaks_invariant_and_refuses`,
  `write_guard_breaks_invariant_and_refuses`, and
  `widened_never_clears_null_on_path` prove that omitting the guard, writing
  `summary` inside the loop, writing `map`/`map->type` inside the loop, or
  widening all break the invariant and stay refused (`admitted = false`).
-/

namespace QCore.LoopCarriedLoadedDeref

open QCore.NullJoinDischarge

/-- Concrete state for one guarded loaded local `var` and one value guard `G`.
`guardHolds = true` means `G` holds (`map->type == K`); `fromLoaded = true`
means `var` holds the loaded pointer rather than the `NULL` constant. -/
structure Concrete where
  guardHolds : Bool
  fromLoaded : Bool
  deriving DecidableEq, Repr

/-- Abstract state mirroring the value-guard fields of
`crates/qcore-c-gateway/src/legacy_null_join.rs`. -/
structure State where
  binding : Option Shape
  nullOnPath : Bool
  guardActive : Bool
  guardNegated : Bool
  correlated : Bool
  guardClearedNull : Bool
  widened : Bool
  deriving DecidableEq, Repr

/-- Target-free unknown loaded binding (`legacy_null_join::loaded_target_free`). -/
def loadedTargetFree : Option Shape → Bool
  | some s => s.unknown
  | none => false

/-- Target-free binding already proved non-null. -/
def provedNonNull : Option Shape → Bool
  | some s => s.unknown && !s.mayBeNull
  | none => false

/-- Whether `var` is admitted for rule-14n / rule-120a premised dereference. -/
def admitted (a : State) : Bool :=
  loadedTargetFree a.binding && !a.nullOnPath && !a.widened

/-- Concretization `γ`: concrete states `σ` admitted by abstract state `a`. -/
def gamma (a : State) (σ : Concrete) : Prop :=
  (a.binding ≠ some ⟨false, false⟩) ∧
  (definitelyNull a.binding = true → σ.fromLoaded = false) ∧
  (provedNonNull a.binding = true → σ.fromLoaded = true) ∧
  (a.guardActive = true → σ.guardHolds = true) ∧
  (a.guardNegated = true → σ.guardHolds = false) ∧
  (a.correlated = true → σ.guardHolds = true → σ.fromLoaded = true) ∧
  ((loadedTargetFree a.binding = true ∧ a.nullOnPath = false) → σ.fromLoaded = true)

/-- `legacy_null_join::value_guard_correlation_holds_on_side`. -/
def holdsOnSide (a : State) : Bool :=
  a.correlated ||
  provedNonNull a.binding ||
  (definitelyNull a.binding && a.guardNegated)

/-- Pointer join on `Option Shape` (matching `AbstractState::join`). -/
def joinBinding : Option Shape → Option Shape → Option Shape
  | some a, some b => some ⟨a.unknown || b.unknown, a.mayBeNull || b.mayBeNull⟩
  | some _, none => some ⟨true, true⟩
  | none, some _ => some ⟨true, true⟩
  | none, none => none

/-- Abstract join (`legacy_null_join::join`). -/
def join (a b : State) : State :=
  let jb := joinBinding a.binding b.binding
  let bound := jb.isSome
  { binding := jb
    nullOnPath :=
      bound && (a.nullOnPath || b.nullOnPath ||
                definitelyNull a.binding || definitelyNull b.binding)
    guardActive := a.guardActive && b.guardActive
    guardNegated := a.guardNegated && b.guardNegated
    correlated := (a.correlated || b.correlated) && holdsOnSide a && holdsOnSide b
    guardClearedNull := a.guardClearedNull && b.guardClearedNull
    widened := a.widened || b.widened }

/-- Value-guard branch edge refinement (`legacy_null_join::refine_value_guard_edge`). -/
def refineGuardEdge (a : State) (holds : Bool) : State :=
  if holds then
    let clear := !a.widened && a.correlated && loadedTargetFree a.binding && a.nullOnPath
    { a with
      guardNegated := false
      guardActive := true
      nullOnPath := if clear then false else a.nullOnPath
      guardClearedNull := a.guardClearedNull || clear }
  else
    { a with
      guardActive := false
      guardNegated := true }

/-- Abstract effect of a loop body on `(var, G)`. -/
inductive BodyEffect
  | preserve
  | writeBinding
  | writeGuard
  | writeBoth
  deriving DecidableEq, Repr

/-- Transfer of a loop body (`legacy_null_join::transfer_value_guards`). -/
def stepBody (eff : BodyEffect) (a : State) : State :=
  match eff with
  | .preserve => a
  | .writeBinding =>
    { a with
      correlated := false
      guardClearedNull := false
      nullOnPath := a.nullOnPath || (a.guardClearedNull && a.binding.isSome) }
  | .writeGuard =>
    { a with
      guardActive := false
      guardNegated := false
      correlated := false
      guardClearedNull := false
      nullOnPath := a.nullOnPath || (a.guardClearedNull && a.binding.isSome) }
  | .writeBoth =>
    { a with
      guardActive := false
      guardNegated := false
      correlated := false
      guardClearedNull := false
      nullOnPath := a.nullOnPath || (a.guardClearedNull && a.binding.isSome) }

/-- `n` iterations of loop-head join with loop body effect `eff`. -/
def loopIterate (eff : BodyEffect) : Nat → State → State
  | 0, a => a
  | n + 1, a =>
    let cur := loopIterate eff n a
    join cur (stepBody eff cur)

/-! ### Helper lemmas -/

private theorem joinBinding_ne_ff (a b : Option Shape)
    (ha : a ≠ some ⟨false, false⟩) (hb : b ≠ some ⟨false, false⟩) :
    joinBinding a b ≠ some ⟨false, false⟩ := by
  cases a with
  | none =>
    cases b with
    | none => simp [joinBinding]
    | some sb => simp [joinBinding]
  | some sa =>
    cases b with
    | none => simp [joinBinding]
    | some sb =>
      cases sa with | mk ua ma =>
      cases sb with | mk ub mb =>
      cases ua <;> cases ma <;> cases ub <;> cases mb <;> simp_all [joinBinding]

private theorem joinBinding_defNull_left (a b : Option Shape)
    (ha : a ≠ some ⟨false, false⟩) :
    definitelyNull (joinBinding a b) = true → definitelyNull a = true := by
  cases a with
  | none =>
    cases b <;> simp [joinBinding, definitelyNull]
  | some sa =>
    cases b with
    | none => simp [joinBinding, definitelyNull]
    | some sb =>
      cases sa with | mk ua ma =>
      cases sb with | mk ub mb =>
      cases ua <;> cases ma <;> cases ub <;> cases mb <;> simp_all [joinBinding, definitelyNull]

private theorem joinBinding_defNull_right (a b : Option Shape)
    (hb : b ≠ some ⟨false, false⟩) :
    definitelyNull (joinBinding a b) = true → definitelyNull b = true := by
  cases a with
  | none =>
    cases b <;> simp [joinBinding, definitelyNull]
  | some sa =>
    cases b with
    | none => simp [joinBinding, definitelyNull]
    | some sb =>
      cases sa with | mk ua ma =>
      cases sb with | mk ub mb =>
      cases ua <;> cases ma <;> cases ub <;> cases mb <;> simp_all [joinBinding, definitelyNull]

private theorem joinBinding_provedNonNull_left (a b : Option Shape)
    (ha : a ≠ some ⟨false, false⟩) :
    provedNonNull (joinBinding a b) = true → provedNonNull a = true := by
  cases a with
  | none =>
    cases b <;> simp [joinBinding, provedNonNull]
  | some sa =>
    cases b with
    | none => simp [joinBinding, provedNonNull]
    | some sb =>
      cases sa with | mk ua ma =>
      cases sb with | mk ub mb =>
      cases ua <;> cases ma <;> cases ub <;> cases mb <;> simp_all [joinBinding, provedNonNull]

private theorem joinBinding_provedNonNull_right (a b : Option Shape)
    (hb : b ≠ some ⟨false, false⟩) :
    provedNonNull (joinBinding a b) = true → provedNonNull b = true := by
  cases a with
  | none =>
    cases b <;> simp [joinBinding, provedNonNull]
  | some sa =>
    cases b with
    | none => simp [joinBinding, provedNonNull]
    | some sb =>
      cases sa with | mk ua ma =>
      cases sb with | mk ub mb =>
      cases ua <;> cases ma <;> cases ub <;> cases mb <;> simp_all [joinBinding, provedNonNull]

private theorem loadedTargetFree_isSome (x : Option Shape) :
    loadedTargetFree x = true → x.isSome = true := by
  cases x <;> simp [loadedTargetFree]

private theorem loaded_from_left_when_not_defNull (a b : Option Shape)
    (ha : a ≠ some ⟨false, false⟩)
    (hload : loadedTargetFree (joinBinding a b) = true)
    (hnd : definitelyNull a = false) :
    loadedTargetFree a = true ∨ a = none := by
  cases a with
  | none => right; rfl
  | some sa =>
    cases sa with | mk ua ma =>
    cases ua <;> cases ma <;> simp_all [loadedTargetFree, definitelyNull]

/-! ### Soundness theorems -/

theorem holds_on_side_sound (a : State) (σ : Concrete)
    (hγ : gamma a σ) (hside : holdsOnSide a = true) (hg : σ.guardHolds = true) :
    σ.fromLoaded = true := by
  rcases hγ with ⟨_, _, hpn, _, hneg, hcorr, _⟩
  simp only [holdsOnSide, Bool.or_eq_true, Bool.and_eq_true] at hside
  rcases hside with (hc | hp) | ⟨_, hn⟩
  · exact hcorr hc hg
  · exact hpn hp
  · have := hneg hn
    rw [hg] at this
    exact Bool.noConfusion this

theorem join_sound_left (a b : State) (σ : Concrete)
    (hγa : gamma a σ) (hb : b.binding ≠ some ⟨false, false⟩)
    (hab : a.binding = none → loadedTargetFree (joinBinding a.binding b.binding) = true →
           (join a b).nullOnPath = false → σ.fromLoaded = true) :
    gamma (join a b) σ := by
  rcases hγa with ⟨ha_ff, ha_dn, ha_pn, ha_act, ha_neg, ha_corr, ha_ld⟩
  refine ⟨joinBinding_ne_ff a.binding b.binding ha_ff hb, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro hdn
    exact ha_dn (joinBinding_defNull_left a.binding b.binding ha_ff hdn)
  · intro hpn
    exact ha_pn (joinBinding_provedNonNull_left a.binding b.binding ha_ff hpn)
  · intro hact
    simp only [join, Bool.and_eq_true] at hact
    exact ha_act hact.1
  · intro hneg
    simp only [join, Bool.and_eq_true] at hneg
    exact ha_neg hneg.1
  · intro hcorr hg
    simp only [join, Bool.and_eq_true] at hcorr
    exact holds_on_side_sound a σ ⟨ha_ff, ha_dn, ha_pn, ha_act, ha_neg, ha_corr, ha_ld⟩
      hcorr.1.2 hg
  · rintro ⟨hld, hnop⟩
    have hisSome : (joinBinding a.binding b.binding).isSome = true :=
      loadedTargetFree_isSome _ hld
    have hnop_parts : a.nullOnPath = false ∧ definitelyNull a.binding = false := by
      simp only [join, hisSome, Bool.true_and, Bool.or_eq_false_iff] at hnop
      exact ⟨hnop.1.1.1, hnop.1.2⟩
    rcases loaded_from_left_when_not_defNull a.binding b.binding ha_ff hld hnop_parts.2 with
      hald | hanone
    · exact ha_ld ⟨hald, hnop_parts.1⟩
    · exact hab hanone hld hnop

theorem join_sound_right (a b : State) (σ : Concrete)
    (hγb : gamma b σ) (ha : a.binding ≠ some ⟨false, false⟩)
    (hba : b.binding = none → loadedTargetFree (joinBinding a.binding b.binding) = true →
           (join a b).nullOnPath = false → σ.fromLoaded = true) :
    gamma (join a b) σ := by
  rcases hγb with ⟨hb_ff, hb_dn, hb_pn, hb_act, hb_neg, hb_corr, hb_ld⟩
  refine ⟨joinBinding_ne_ff a.binding b.binding ha hb_ff, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro hdn
    exact hb_dn (joinBinding_defNull_right a.binding b.binding hb_ff hdn)
  · intro hpn
    exact hb_pn (joinBinding_provedNonNull_right a.binding b.binding hb_ff hpn)
  · intro hact
    simp only [join, Bool.and_eq_true] at hact
    exact hb_act hact.2
  · intro hneg
    simp only [join, Bool.and_eq_true] at hneg
    exact hb_neg hneg.2
  · intro hcorr hg
    simp only [join, Bool.and_eq_true] at hcorr
    exact holds_on_side_sound b σ ⟨hb_ff, hb_dn, hb_pn, hb_act, hb_neg, hb_corr, hb_ld⟩
      hcorr.2 hg
  · rintro ⟨hld, hnop⟩
    have hisSome : (joinBinding a.binding b.binding).isSome = true :=
      loadedTargetFree_isSome _ hld
    have hnop_parts : b.nullOnPath = false ∧ definitelyNull b.binding = false := by
      simp only [join, hisSome, Bool.true_and, Bool.or_eq_false_iff] at hnop
      exact ⟨hnop.1.1.2, hnop.2⟩
    have hld_comm : loadedTargetFree (joinBinding b.binding a.binding) = true := by
      simp only [join] at hld
      cases ha_b : a.binding <;> cases hb_b : b.binding <;>
        simp_all [joinBinding, loadedTargetFree, Bool.or_comm]
    rcases loaded_from_left_when_not_defNull b.binding a.binding hb_ff hld_comm hnop_parts.2 with
      hbld | hbnone
    · exact hb_ld ⟨hbld, hnop_parts.1⟩
    · exact hba hbnone hld hnop

theorem refine_guard_true_sound (a : State) (σ : Concrete)
    (hγ : gamma a σ) (hg : σ.guardHolds = true) :
    gamma (refineGuardEdge a true) σ := by
  rcases hγ with ⟨hff, hdn, hpn, _, _, hcorr, hld⟩
  simp only [refineGuardEdge, ↓reduceIte]
  refine ⟨hff, hdn, hpn, fun _ => hg, fun h => Bool.noConfusion h, hcorr, ?_⟩
  rintro ⟨hload, hnop⟩
  by_cases hclear : (!a.widened && a.correlated && loadedTargetFree a.binding && a.nullOnPath) = true
  · simp only [Bool.and_eq_true] at hclear
    exact hcorr hclear.1.1.2 hg
  · simp only [hclear] at hnop
    exact hld ⟨hload, hnop⟩

theorem refine_guard_false_sound (a : State) (σ : Concrete)
    (hγ : gamma a σ) (hg : σ.guardHolds = false) :
    gamma (refineGuardEdge a false) σ := by
  rcases hγ with ⟨hff, hdn, hpn, _, _, hcorr, hld⟩
  simp only [refineGuardEdge, Bool.false_eq_true, ↓reduceIte]
  exact ⟨hff, hdn, hpn, fun h => Bool.noConfusion h, fun _ => hg, hcorr, hld⟩

theorem admitted_implies_from_loaded (a : State) (σ : Concrete)
    (hγ : gamma a σ) (hadm : admitted a = true) :
    σ.fromLoaded = true := by
  simp only [admitted, Bool.and_eq_true, Bool.not_eq_true'] at hadm
  exact hγ.2.2.2.2.2.2 ⟨hadm.1.1, hadm.1.2⟩

/-! ### Loop-carried invariance by induction on iteration count -/

/-- The loop-head invariant for a correlated, guard-cleared loaded binding. -/
def loopInvariant (a : State) : Prop :=
  a.binding = some ⟨true, true⟩ ∧
  a.nullOnPath = false ∧
  a.guardActive = true ∧
  a.guardNegated = false ∧
  a.correlated = true ∧
  a.guardClearedNull = true ∧
  a.widened = false

theorem join_self_invariant (a : State) (hinv : loopInvariant a) :
    join a a = a := by
  rcases a with ⟨b, nop, act, neg, corr, clr, wid⟩
  rcases hinv with ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩
  rfl

/-- Main loop-carried theorem: when the loop body writes neither the binding
nor its guard (`BodyEffect.preserve`), the loop state is invariant at every
iteration `n : Nat` (by induction on `n`), so the dereference stays admitted. -/
theorem loop_preserve_invariant (a : State) (hinv : loopInvariant a) :
    ∀ n : Nat, loopIterate .preserve n a = a := by
  intro n
  induction n with
  | zero => rfl
  | succ k ih =>
    simp only [loopIterate, stepBody, ih]
    exact join_self_invariant a hinv

theorem loop_preserve_admitted_all_iterations (a : State) (hinv : loopInvariant a) (n : Nat) :
    admitted (loopIterate .preserve n a) = true := by
  rw [loop_preserve_invariant a hinv n]
  rcases hinv with ⟨hb, hnop, _, _, _, _, hwid⟩
  simp [admitted, loadedTargetFree, hb, hnop, hwid]

/-! ### Concrete `pack_header` workflow and fail-closed counterexamples -/

/-- `then` arm of `if (map->type == CMT_SUMMARY) { summary = map->parent; }`. -/
def packHeaderThen : State :=
  { binding := some ⟨true, true⟩
    nullOnPath := false
    guardActive := true
    guardNegated := false
    correlated := true
    guardClearedNull := false
    widened := false }

/-- `else` arm of `if (map->type == CMT_SUMMARY)` where `summary = NULL`. -/
def packHeaderElse : State :=
  { binding := some ⟨false, true⟩
    nullOnPath := false
    guardActive := false
    guardNegated := true
    correlated := false
    guardClearedNull := false
    widened := false }

/-- State after the first `if (map->type == CMT_SUMMARY)`. -/
def packHeaderAfterFirstIf : State :=
  join packHeaderThen packHeaderElse

/-- State upon entering the second `if (map->type == CMT_SUMMARY)`. -/
def packHeaderGuarded : State :=
  refineGuardEdge packHeaderAfterFirstIf true

theorem pack_header_guarded_satisfies_invariant :
    loopInvariant packHeaderGuarded :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- Positive control: in `pack_header`, the correlated loaded binding stays
admitted at every loop iteration `n : Nat` when the loop body writes neither
`summary` nor `map`/`map->type`. -/
theorem pack_header_loop_admitted_for_all_iterations (n : Nat) :
    admitted (loopIterate .preserve n packHeaderGuarded) = true :=
  loop_preserve_admitted_all_iterations packHeaderGuarded pack_header_guarded_satisfies_invariant n

/-- Fail-closed negative control 1: dereferencing `summary` outside the second
`map->type == CMT_SUMMARY` guard is refused (`admitted = false`). -/
theorem unguarded_after_first_if_stays_refused :
    admitted packHeaderAfterFirstIf = false := by
  decide

/-- Fail-closed negative control 2: writing `summary` inside the loop body
breaks the invariant on the first back-edge join and stays refused. -/
theorem write_binding_breaks_invariant_and_refuses :
    admitted (loopIterate .writeBinding 1 packHeaderGuarded) = false ∧
    (loopIterate .writeBinding 1 packHeaderGuarded).nullOnPath = true := by
  decide

/-- Fail-closed negative control 3: writing `map` / `map->type` inside the loop
body breaks the invariant on the first back-edge join and stays refused. -/
theorem write_guard_breaks_invariant_and_refuses :
    admitted (loopIterate .writeGuard 1 packHeaderGuarded) = false ∧
    (loopIterate .writeGuard 1 packHeaderGuarded).nullOnPath = true := by
  decide

/-- Fail-closed negative control 4: writing both `summary` and the guard inside
the loop body breaks the invariant and stays refused. -/
theorem write_both_breaks_invariant_and_refuses :
    admitted (loopIterate .writeBoth 1 packHeaderGuarded) = false ∧
    (loopIterate .writeBoth 1 packHeaderGuarded).nullOnPath = true := by
  decide

/-- Fail-closed negative control 5: once `nullOnPath` is re-poisoned by a write
in the loop body, it stays refused for all subsequent iterations `n : Nat`. -/
theorem refused_after_write_stays_refused (eff : BodyEffect) (a : State)
    (hb : a.binding = some ⟨true, true⟩) (hnop : a.nullOnPath = true) :
    ∀ n : Nat, (loopIterate eff n a).binding = some ⟨true, true⟩ ∧
               (loopIterate eff n a).nullOnPath = true := by
  intro n
  induction n with
  | zero => exact ⟨hb, hnop⟩
  | succ k ih =>
    rcases ih with ⟨ihb, ihnop⟩
    simp only [loopIterate]
    cases eff <;> simp [stepBody, join, joinBinding, ihb, ihnop]

/-- Fail-closed negative control 6: a widened state never clears `nullOnPath`. -/
theorem widened_never_clears_null_on_path (a : State) (hw : a.widened = true) :
    (refineGuardEdge a true).nullOnPath = a.nullOnPath := by
  simp [refineGuardEdge, hw]

/-! ### When a member guard survives the code between two tests

A member `base->field` is one cell of memory. A store changes it whenever its
address is that cell, whatever name spells the address, so the body is quiet
only when it holds no store and no call that could perform one
(`crates/qcore-c-gateway/src/value_guard_frame.rs`). -/

/-- One step of a body. `store` goes through any pointer; `call` carries whether
its callee is contracted with no definition in the unit and whether every actual
is a scalar or a pointer to `const`. -/
inductive Step
  | frameWrite
  | store (address value : Nat)
  | call (contracted readOnlyActuals : Bool) (effect : Option (Nat × Nat))
  | unknown (effect : Option (Nat × Nat))
  deriving DecidableEq, Repr

/-- `value_guard_frame::quiet`, on one step. -/
def Step.quiet : Step → Bool
  | .frameWrite => true
  | .store _ _ => false
  | .call contracted readOnlyActuals _ => contracted && readOnlyActuals
  | .unknown _ => false

/-- The contract premise: a contracted callee handed nothing writable writes
no memory the body can test. -/
def Step.contractHolds : Step → Prop
  | .call true true effect => effect = none
  | _ => True

def write (memory : Nat → Nat) : Option (Nat × Nat) → Nat → Nat
  | none => memory
  | some (address, value) => fun cell => if cell = address then value else memory cell

def Step.run (memory : Nat → Nat) : Step → Nat → Nat
  | .frameWrite => memory
  | .store address value => write memory (some (address, value))
  | .call _ _ effect => write memory effect
  | .unknown effect => write memory effect

def runBody (memory : Nat → Nat) (body : List Step) : Nat → Nat :=
  body.foldl Step.run memory

/-- A quiet body leaves the tested member as it was, so its second test answers
as its first. -/
theorem quiet_body_keeps_member (body : List Step) :
    ∀ (memory : Nat → Nat) (member : Nat),
      (∀ step ∈ body, step.contractHolds) → body.all Step.quiet = true →
      runBody memory body member = memory member := by
  induction body with
  | nil => intros; rfl
  | cons step rest ih =>
    intro memory member contracts allQuiet
    simp only [List.all_cons, Bool.and_eq_true] at allQuiet
    have here : step.run memory = memory := by
      have premise := contracts step List.mem_cons_self
      cases step with
      | frameWrite => rfl
      | store address value => simp [Step.quiet] at allQuiet
      | unknown effect => simp [Step.quiet] at allQuiet
      | call contracted readOnlyActuals effect =>
        cases contracted <;> cases readOnlyActuals <;> simp [Step.quiet] at allQuiet
        simp only [Step.contractHolds] at premise
        subst premise
        rfl
    show runBody (step.run memory) rest member = memory member
    rw [here]
    exact ih memory member (fun s m => contracts s (List.mem_cons_of_mem _ m)) allQuiet.2

/-- Why the spelling decides nothing: a store through any pointer holding the
member's address makes the second test answer otherwise. -/
theorem aliased_store_changes_member (memory : Nat → Nat) (member value : Nat)
    (changed : value ≠ memory member) :
    runBody memory [.store member value] member ≠ memory member ∧
      [Step.store member value].all Step.quiet = false := by
  constructor
  · simpa [runBody, Step.run, write] using changed
  · rfl

/-- A call is quiet only when contracted and handed nothing writable. -/
theorem call_quiet_iff (contracted readOnlyActuals : Bool) (effect : Option (Nat × Nat)) :
    (Step.call contracted readOnlyActuals effect).quiet = true ↔
      contracted = true ∧ readOnlyActuals = true := by
  simp [Step.quiet]

end QCore.LoopCarriedLoadedDeref
