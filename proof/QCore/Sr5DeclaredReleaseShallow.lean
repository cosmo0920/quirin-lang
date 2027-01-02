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

import QCore.MemberReleaseCallee

/-!
# Shallow-release premise (P-B08-SHALLOW) vs in-unit cascade inspection

Card **W45-SR5-DECLARED-RELEASE-DOES-NOT-CASCADE**
(`crates/qcore-c-gateway/src/legacy_member_release.rs`, `member_effect` and
`admissible_places`).

Rule 5k admits `R0(B->F); … R(B);` when `R` releases its only parameter.
Every `R(B)` is resolved against the translation unit:

1. **Bodiless declaration** (`CalleeDef.bodilessDeclared`): no body is defined
   in this unit; `member_effect` returns `none`, and rule 5k relies on the
   explicit premise **`P-B08-SHALLOW`** (the declared release releases only `B`,
   not `B->F`).
2. **In-unit definition** (`CalleeDef.defined body`): `member_effect` inspects
   the body regardless of whether `R` also carries a shallow declaration in the
   contract environment. Direct cascades, conditional cascades, helper-mediated
   cascades, and opaque/aliased/cyclic bodies are all caught and refused
   (`DoubleRelease` or `Unknown`, never `Safe`).

## What is proved

* **Resolution soundness under `P-B08-SHALLOW`** (`admitted_no_double_release_under_shallow_premise`):
  if every bodiless declared callee satisfies `P-B08-SHALLOW` (its concrete
  runtime execution releases no member `f`) and every in-unit body's effect
  soundly over-approximates its concrete runtime member releases, then any
  place admitted by rule 5k is never released a second time by any `R(B)`.
* **Declaration never hides an in-unit body** (`declaration_does_not_hide_local_body`):
  marking a locally defined cascading destructor as declared does not change
  its resolved effect or admit the place.
* **Direct cascade refused and reported** (`direct_cascade_refused`,
  `direct_cascade_reported`).
* **Conditional cascade refused and reported** (`conditional_cascade_refused`,
  `conditional_cascade_reported`).
* **Helper-mediated cascade in the same TU refused and reported**
  (`helper_cascade_refused`, `helper_cascade_reported`).
* **Opaque / aliased / cyclic local body refused (fail-closed)**
  (`opaque_body_refused`).
* **Non-cascading local shallow destructor admitted** (`local_shallow_admitted`),
  and **bodiless declared shallow release admitted under `P-B08-SHALLOW`**
  (`bodiless_declared_admitted`).
-/

namespace QCore.Sr5DeclaredReleaseShallow

open QCore.MemberReleaseCallee

/-- Abstract syntax of an in-unit unary destructor body over its single formal
`p`, matching `characterise` in `legacy_member_release.rs`. -/
inductive LocalBody where
  /-- Shallow release of the formal only (e.g., `x_free(n);`). -/
  | releaseFormal
  /-- Direct member release `x_free(n->f);` followed by `rest`. -/
  | releaseMember (f : Nat) (rest : LocalBody)
  /-- Conditional branch `if (cond) thenBranch else elseBranch` (e.g.
  `if (n->buf) x_free(n->buf);`). -/
  | branch (thenBranch elseBranch : LocalBody)
  /-- Sequential call to another in-unit unary helper `helper(n);` followed by
  `rest`. -/
  | callLocal (helper : LocalBody) (rest : LocalBody)
  /-- Opaque use of the formal or member (alias `void *b = n->buf`, base copy
  `struct node *m = n`, multi-arg helper, recursion cycle, or uncontracted
  external call). -/
  | opaqueBody
  deriving DecidableEq, Repr

/-- Resolution of a callee `R(B)` in the translation unit: either a bodiless
declaration governed by `P-B08-SHALLOW`, or a locally defined body (which may
also carry a declaration in contracts; `hasDeclaration` records that flag). -/
inductive CalleeDef where
  | bodilessDeclared
  | defined (hasDeclaration : Bool) (body : LocalBody)
  deriving DecidableEq, Repr

/-- Concrete runtime member-release relation for an in-unit body: `ConcreteReleases b f`
holds when some execution path of `b` releases member `f` of its formal. -/
inductive ConcreteReleases : LocalBody → Nat → Prop where
  | releaseHere (f : Nat) (rest : LocalBody) :
      ConcreteReleases (.releaseMember f rest) f
  | releaseLater (g f : Nat) (rest : LocalBody) :
      ConcreteReleases rest f → ConcreteReleases (.releaseMember g rest) f
  | branchThen (t e : LocalBody) (f : Nat) :
      ConcreteReleases t f → ConcreteReleases (.branch t e) f
  | branchElse (t e : LocalBody) (f : Nat) :
      ConcreteReleases e f → ConcreteReleases (.branch t e) f
  | callHelper (h rest : LocalBody) (f : Nat) :
      ConcreteReleases h f → ConcreteReleases (.callLocal h rest) f
  | callAfter (h rest : LocalBody) (f : Nat) :
      ConcreteReleases rest f → ConcreteReleases (.callLocal h rest) f
  | opaqueAny (f : Nat) :
      ConcreteReleases .opaqueBody f

/-- Static effect computation mirroring `characterise` in
`legacy_member_release.rs`. -/
def bodyEffect : LocalBody → Effect
  | .releaseFormal => .characterised [] []
  | .releaseMember f rest => compose (.characterised [f] [f]) (bodyEffect rest)
  | .branch t e => compose (bodyEffect t) (bodyEffect e)
  | .callLocal h rest => compose (bodyEffect h) (bodyEffect rest)
  | .opaqueBody => .unknown

/-- Resolve a callee in the translation unit to `Option Effect` (`none` iff
bodiless, matching `member_effect` returning `None`). Note that `hasDeclaration`
is ignored when a body is defined: a declaration never hides an in-unit body. -/
def resolveCallee : CalleeDef → Option Effect
  | .bodilessDeclared => none
  | .defined _ body => some (bodyEffect body)

/-- Rule 5k admission verdict for releasing `B->f` before calling `callees`. -/
def rule5kAdmits (callees : List CalleeDef) (f : Nat) : Bool :=
  admissible (callees.map resolveCallee) f

/-- Rule 5k double-release report for releasing `B->f` before calling `callees`. -/
def rule5kReportsDoubleRelease (callees : List CalleeDef) (f : Nat) : Bool :=
  reported (callees.map resolveCallee) f

/-- **Explicit premise `P-B08-SHALLOW`** for a concrete semantics `extReleases`
of bodiless declared callees: a bodiless declared release does not release any
member `f` of its formal. -/
def ShallowReleasePremise (extReleases : Nat → Prop) : Prop :=
  ∀ f, ¬ extReleases f

/-- Concrete runtime member-release relation for any `CalleeDef`, parameterized
by the external semantics `extReleases` of bodiless declared callees. -/
def CalleeConcreteReleases (extReleases : Nat → Prop) : CalleeDef → Nat → Prop
  | .bodilessDeclared, f => extReleases f
  | .defined _ body, f => ConcreteReleases body f

/-- `bodyEffect` always produces a well-formed `Effect` (`released ⊆ touched`). -/
theorem bodyEffect_wellFormed (b : LocalBody) : WellFormed (bodyEffect b) := by
  induction b with
  | releaseFormal =>
    intro f hf
    exact hf
  | releaseMember g rest ih =>
    apply compose_well_formed
    · intro f hf
      exact hf
    · exact ih
  | branch t e iht ihe =>
    exact compose_well_formed _ _ iht ihe
  | callLocal h rest ihh ihr =>
    exact compose_well_formed _ _ ihh ihr
  | opaqueBody =>
    trivial

/-- Soundness of `bodyEffect`: if `bodyEffect b` is characterised as
`(touched, released)`, then every member `f` that `b` can concretely release
along any path is contained in `released` (and therefore in `touched`). -/
theorem bodyEffect_sound (b : LocalBody) (f : Nat) (hrel : ConcreteReleases b f) :
    ∀ t r, bodyEffect b = .characterised t r → f ∈ r := by
  induction hrel with
  | releaseHere g rest =>
    intro t r heq
    simp only [bodyEffect] at heq
    cases hr : bodyEffect rest with
    | unknown =>
      rw [hr] at heq
      simp [compose] at heq
    | characterised t' r' =>
      rw [hr] at heq
      simp only [compose, Effect.characterised.injEq] at heq
      rcases heq with ⟨_, rfl⟩
      simp
  | releaseLater g f rest _ ih =>
    intro t r heq
    simp only [bodyEffect] at heq
    cases hr : bodyEffect rest with
    | unknown =>
      rw [hr] at heq
      simp [compose] at heq
    | characterised t' r' =>
      rw [hr] at heq
      simp only [compose, Effect.characterised.injEq] at heq
      rcases heq with ⟨_, rfl⟩
      exact List.mem_cons_of_mem g (ih t' r' hr)
  | branchThen tb eb f _ ih =>
    intro t r heq
    simp only [bodyEffect] at heq
    cases ht : bodyEffect tb with
    | unknown =>
      rw [ht] at heq
      simp [compose] at heq
    | characterised t1 r1 =>
      cases he : bodyEffect eb with
      | unknown =>
        rw [ht, he] at heq
        simp [compose] at heq
      | characterised t2 r2 =>
        rw [ht, he] at heq
        simp only [compose, Effect.characterised.injEq] at heq
        rcases heq with ⟨_, rfl⟩
        exact List.mem_append_left r2 (ih t1 r1 ht)
  | branchElse tb eb f _ ih =>
    intro t r heq
    simp only [bodyEffect] at heq
    cases ht : bodyEffect tb with
    | unknown =>
      rw [ht] at heq
      simp [compose] at heq
    | characterised t1 r1 =>
      cases he : bodyEffect eb with
      | unknown =>
        rw [ht, he] at heq
        simp [compose] at heq
      | characterised t2 r2 =>
        rw [ht, he] at heq
        simp only [compose, Effect.characterised.injEq] at heq
        rcases heq with ⟨_, rfl⟩
        exact List.mem_append_right r1 (ih t2 r2 he)
  | callHelper hb rest f _ ih =>
    intro t r heq
    simp only [bodyEffect] at heq
    cases hh : bodyEffect hb with
    | unknown =>
      rw [hh] at heq
      simp [compose] at heq
    | characterised t1 r1 =>
      cases hr : bodyEffect rest with
      | unknown =>
        rw [hh, hr] at heq
        simp [compose] at heq
      | characterised t2 r2 =>
        rw [hh, hr] at heq
        simp only [compose, Effect.characterised.injEq] at heq
        rcases heq with ⟨_, rfl⟩
        exact List.mem_append_left r2 (ih t1 r1 hh)
  | callAfter hb rest f _ ih =>
    intro t r heq
    simp only [bodyEffect] at heq
    cases hh : bodyEffect hb with
    | unknown =>
      rw [hh] at heq
      simp [compose] at heq
    | characterised t1 r1 =>
      cases hr : bodyEffect rest with
      | unknown =>
        rw [hh, hr] at heq
        simp [compose] at heq
      | characterised t2 r2 =>
        rw [hh, hr] at heq
        simp only [compose, Effect.characterised.injEq] at heq
        rcases heq with ⟨_, rfl⟩
        exact List.mem_append_right r1 (ih t2 r2 hr)
  | opaqueAny f =>
    intro t r heq
    simp [bodyEffect] at heq

/-- **Main soundness theorem under `P-B08-SHALLOW`**: assuming bodiless declared
callees satisfy `ShallowReleasePremise`, no callee in a rule-5k-admitted list
can concretely release member `f` a second time. -/
theorem admitted_no_double_release_under_shallow_premise
    (extReleases : Nat → Prop)
    (hShallow : ShallowReleasePremise extReleases)
    (callees : List CalleeDef) (f : Nat)
    (hAdmit : rule5kAdmits callees f = true) :
    ∀ c ∈ callees, ¬ CalleeConcreteReleases extReleases c f := by
  intro c hc hrel
  have hAll : ∀ e ∈ callees.map resolveCallee, admitsAfter e f = true :=
    List.all_eq_true.mp hAdmit
  have hAdmitC : admitsAfter (resolveCallee c) f = true :=
    hAll (resolveCallee c) (List.mem_map_of_mem hc)
  cases c with
  | bodilessDeclared =>
    exact hShallow f hrel
  | defined _ body =>
    simp only [resolveCallee] at hAdmitC
    cases heff : bodyEffect body with
    | unknown =>
      rw [heff] at hAdmitC
      simp [admitsAfter] at hAdmitC
    | characterised touched released =>
      rw [heff] at hAdmitC
      simp only [admitsAfter, Bool.not_eq_true'] at hAdmitC
      have hMemR : f ∈ released := bodyEffect_sound body f hrel touched released heff
      have hWf : WellFormed (bodyEffect body) := bodyEffect_wellFormed body
      rw [heff] at hWf
      have hMemT : f ∈ touched := hWf f hMemR
      have hContains : touched.contains f = true := by simpa using hMemT
      rw [hContains] at hAdmitC
      exact absurd hAdmitC (by decide)

/-- **A declaration never hides a locally defined body**: `resolveCallee` is
independent of `hasDeclaration`. -/
theorem declaration_does_not_hide_local_body (body : LocalBody) :
    resolveCallee (.defined true body) = resolveCallee (.defined false body) := rfl

/-- **Any local body that can concretely release `f` is never admitted by rule 5k.** -/
theorem local_cascade_never_admitted (hasDecl : Bool) (body : LocalBody) (f : Nat)
    (hrel : ConcreteReleases body f) :
    rule5kAdmits [.defined hasDecl body] f = false := by
  cases hadm : rule5kAdmits [.defined hasDecl body] f with
  | false => rfl
  | true =>
    have hno := admitted_no_double_release_under_shallow_premise
      (fun _ => False) (fun _ h => h) [.defined hasDecl body] f hadm
      (.defined hasDecl body) (by simp)
    exact absurd hrel hno

/-- **Opaque local body is always refused (fail-closed).** -/
theorem opaque_body_refused (hasDecl : Bool) (f : Nat) :
    rule5kAdmits [.defined hasDecl .opaqueBody] f = false := by
  simp [rule5kAdmits, admissible, resolveCallee, bodyEffect, admitsAfter]

/-- **Bodiless declared shallow release is admitted (under `P-B08-SHALLOW`).** -/
theorem bodiless_declared_admitted (f : Nat) :
    rule5kAdmits [.bodilessDeclared] f = true := by
  simp [rule5kAdmits, admissible, resolveCallee, admitsAfter]

/-- **Locally defined non-cascading shallow destructor is admitted.** -/
theorem local_shallow_admitted (hasDecl : Bool) (f : Nat) :
    rule5kAdmits [.defined hasDecl .releaseFormal] f = true := by
  simp [rule5kAdmits, admissible, resolveCallee, bodyEffect, admitsAfter]

/-! ## Concrete conformance witnesses

Member `0` is `buf`, member `1` is `side`. -/

/-- `void local_destroy(struct node *n) { x_free(n->buf); x_free(n); }` -/
def localDirectCascade : LocalBody :=
  .releaseMember 0 .releaseFormal

/-- `void local_cond_destroy(struct node *n) { if (n->buf) x_free(n->buf); x_free(n); }` -/
def localConditionalCascade : LocalBody :=
  .branch (.releaseMember 0 .releaseFormal) .releaseFormal

/-- `void local_via_helper(struct node *n) { helper_free_buf(n); x_free(n); }` -/
def localHelperCascade : LocalBody :=
  .callLocal (.releaseMember 0 .releaseFormal) .releaseFormal

/-- `void local_other_member(struct node *n) { if (n->side) x_free(n->side); x_free(n); }` -/
def localOtherMember : LocalBody :=
  .branch (.releaseMember 1 .releaseFormal) .releaseFormal

theorem direct_cascade_refused (hasDecl : Bool) :
    rule5kAdmits [.defined hasDecl localDirectCascade] 0 = false := by
  cases hasDecl <;> decide

theorem direct_cascade_reported (hasDecl : Bool) :
    rule5kReportsDoubleRelease [.defined hasDecl localDirectCascade] 0 = true := by
  cases hasDecl <;> decide

theorem conditional_cascade_refused (hasDecl : Bool) :
    rule5kAdmits [.defined hasDecl localConditionalCascade] 0 = false := by
  cases hasDecl <;> decide

theorem conditional_cascade_reported (hasDecl : Bool) :
    rule5kReportsDoubleRelease [.defined hasDecl localConditionalCascade] 0 = true := by
  cases hasDecl <;> decide

theorem helper_cascade_refused (hasDecl : Bool) :
    rule5kAdmits [.defined hasDecl localHelperCascade] 0 = false := by
  cases hasDecl <;> decide

theorem helper_cascade_reported (hasDecl : Bool) :
    rule5kReportsDoubleRelease [.defined hasDecl localHelperCascade] 0 = true := by
  cases hasDecl <;> decide

theorem other_member_destructor_admitted (hasDecl : Bool) :
    rule5kAdmits [.defined hasDecl localOtherMember] 0 = true := by
  cases hasDecl <;> decide

end QCore.Sr5DeclaredReleaseShallow
