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

/-!
# Transitive archive-member closure and external undefined references

Card **W48-QRLIB-STATIC-REFERENCES**: models the static archive transitive
closure (`crates/qcore-c-gateway/src/linkage/artifact.rs`,
`static_external_undefined`) and fail-closed premise verification
(`crates/qcore-c-gateway/src/linkage/generate.rs`,
`crates/qcore-c-gateway/src/linkage/link.rs`).

## What is proved

* **Transitive closure soundness and completeness.** A member is in
  `pullClosure members bound` if and only if it is reachable from a bound
  symbol via archive-internal undefined-to-indexed-defined edges
  (`pullClosure_iff_reachable`, `seed_mem_pullClosure`,
  `pullClosure_closed_under_internal_edges`).
* **Exclusion of unreachable archive members.** Any member not reachable from
  `bound` is excluded from `pullClosure` (`unreachable_member_excluded`), and
  any undefined symbol referenced only by unreachable members is excluded from
  `externalUndefined` (`unreachable_undefined_excluded`).
* **Exact external-undefined characterization.** A symbol appears in
  `externalUndefined members bound` if and only if some pulled member
  references it as undefined and no pulled member defines it
  (`mem_externalUndefined_iff`).
* **Fail-closed verification.** Omitting a required external undefined premise
  (`missing_premise_rejected`) or declaring an extra/mismatched premise
  (`extra_premise_rejected`) makes `checkStaticReferences` return `false`,
  while the exact external undefined list is accepted
  (`exact_premises_accepted`).
-/

namespace QCore.QrlibStaticReferences

/-- One object member of a static archive. -/
structure StaticMember where
  origin : String
  defined : List String
  indexedDefined : List String
  undefined : List String
  deriving DecidableEq, Repr

/-- Members directly pulled by the bound symbols through the archive's index. -/
def seedPulled (members : List StaticMember) (bound : List String) : List StaticMember :=
  members.filter (fun m => bound.any (fun s => m.indexedDefined.contains s))

/-- One step of archive-internal undefined-to-indexed-defined closure. -/
def pullStep (members : List StaticMember) (pulled : List StaticMember) : List StaticMember :=
  members.filter (fun m =>
    pulled.contains m ||
      pulled.any (fun p => p.undefined.any (fun u => m.indexedDefined.contains u)))

/-- Fuel-bounded fixed-point iteration of `pullStep`. -/
def pullClosureAux (members : List StaticMember) : Nat → List StaticMember → List StaticMember
  | 0, pulled => pulled
  | n + 1, pulled => pullClosureAux members n (pullStep members pulled)

/-- Transitive closure of archive members pulled in by `bound`. -/
def pullClosure (members : List StaticMember) (bound : List String) : List StaticMember :=
  pullClosureAux members members.length (seedPulled members bound)

/-- Every defined symbol across `pulled`. -/
def allDefined (pulled : List StaticMember) : List String :=
  pulled.flatMap (fun m => m.defined)

/-- Every undefined symbol referenced across `pulled`. -/
def allUndefined (pulled : List StaticMember) : List String :=
  pulled.flatMap (fun m => m.undefined)

/-- External undefined references of the transitively pulled members. -/
def externalUndefined (members : List StaticMember) (bound : List String) : List String :=
  let pulled := pullClosure members bound
  let defs := allDefined pulled
  (allUndefined pulled).filter (fun s => !defs.contains s)

/-- Fail-closed check that `declared` matches `externalUndefined` exactly as a set. -/
def checkStaticReferences (members : List StaticMember) (bound : List String)
    (declared : List String) : Bool :=
  let expected := externalUndefined members bound
  expected.all (fun s => declared.contains s) &&
    declared.all (fun s => expected.contains s)

/-- Inductive reachability of an archive member from `bound`. -/
inductive Reachable (members : List StaticMember) (bound : List String) : StaticMember → Prop where
  | base {m : StaticMember} {s : String}
      (hm : m ∈ members) (hs : s ∈ bound) (hidx : s ∈ m.indexedDefined) :
      Reachable members bound m
  | step {p m : StaticMember} {u : String}
      (hp : Reachable members bound p) (hu : u ∈ p.undefined)
      (hm : m ∈ members) (hidx : u ∈ m.indexedDefined) :
      Reachable members bound m

private theorem mem_seedPulled_iff (members : List StaticMember) (bound : List String)
    (m : StaticMember) :
    m ∈ seedPulled members bound ↔
      m ∈ members ∧ ∃ s ∈ bound, s ∈ m.indexedDefined := by
  simp [seedPulled]

private theorem mem_pullStep_iff (members pulled : List StaticMember) (m : StaticMember) :
    m ∈ pullStep members pulled ↔
      m ∈ members ∧
        (m ∈ pulled ∨ ∃ p ∈ pulled, ∃ u ∈ p.undefined, u ∈ m.indexedDefined) := by
  simp [pullStep]

private theorem pullStep_subset_members (members pulled : List StaticMember) :
    ∀ m ∈ pullStep members pulled, m ∈ members := by
  intro m hm
  exact (mem_pullStep_iff members pulled m).mp hm |>.1

private theorem pullStep_mono_mem (members pulled : List StaticMember)
    (hsub : ∀ x ∈ pulled, x ∈ members) :
    ∀ m ∈ pulled, m ∈ pullStep members pulled := by
  intro m hm
  exact (mem_pullStep_iff members pulled m).mpr ⟨hsub m hm, Or.inl hm⟩

private theorem pullClosureAux_subset_members (members : List StaticMember) :
    ∀ (k : Nat) (pulled : List StaticMember),
      (∀ x ∈ pulled, x ∈ members) →
      ∀ m ∈ pullClosureAux members k pulled, m ∈ members := by
  intro k
  induction k with
  | zero =>
    intro pulled hsub m hm
    exact hsub m hm
  | succ k ih =>
    intro pulled _ m hm
    exact ih (pullStep members pulled) (pullStep_subset_members members pulled) m hm

private theorem pullClosureAux_mono_mem (members : List StaticMember) :
    ∀ (k : Nat) (pulled : List StaticMember),
      (∀ x ∈ pulled, x ∈ members) →
      ∀ m ∈ pulled, m ∈ pullClosureAux members k pulled := by
  intro k
  induction k with
  | zero =>
    intro pulled _ m hm
    exact hm
  | succ k ih =>
    intro pulled hsub m hm
    exact ih (pullStep members pulled) (pullStep_subset_members members pulled) m
      (pullStep_mono_mem members pulled hsub m hm)

private theorem length_filter_le_of_imp {α : Type} (l : List α) (p q : α → Bool)
    (h : ∀ x ∈ l, p x = true → q x = true) :
    (l.filter p).length ≤ (l.filter q).length := by
  induction l with
  | nil => simp
  | cons a t ih =>
    have iht := ih (fun x hx => h x (List.mem_cons_of_mem a hx))
    cases hp : p a
    · cases hq : q a <;> simp [List.filter, hp, hq] <;> omega
    · have hq : q a = true := h a (List.mem_cons_self ..) hp
      simp [List.filter, hp, hq]
      omega

private theorem length_filter_lt_of_imp_strict {α : Type} (l : List α) (p q : α → Bool)
    (h : ∀ x ∈ l, p x = true → q x = true)
    (x : α) (hx : x ∈ l) (hpx : p x = false) (hqx : q x = true) :
    (l.filter p).length < (l.filter q).length := by
  induction l with
  | nil => simp at hx
  | cons a t ih =>
    have htail : ∀ y ∈ t, p y = true → q y = true :=
      fun y hy => h y (List.mem_cons_of_mem a hy)
    simp only [List.mem_cons] at hx
    rcases hx with rfl | hxt
    · simp [List.filter, hpx, hqx]
      have hle := length_filter_le_of_imp t p q htail
      omega
    · have hlt := ih htail hxt
      cases hp : p a
      · cases hq : q a <;> simp [List.filter, hp, hq] <;> omega
      · have hq : q a = true := h a (List.mem_cons_self ..) hp
        simp [List.filter, hp, hq]
        omega

private def pulledCount (members pulled : List StaticMember) : Nat :=
  (members.filter (fun m => pulled.contains m)).length

private theorem pulledCount_le (members pulled : List StaticMember) :
    pulledCount members pulled ≤ members.length := by
  unfold pulledCount
  exact List.length_filter_le _ _

private theorem pullStep_idempotent_of_no_new (members pulled : List StaticMember)
    (hsub : ∀ x ∈ pulled, x ∈ members)
    (hnonew : ∀ m ∈ members, m ∈ pullStep members pulled → m ∈ pulled) :
    pullStep members (pullStep members pulled) = pullStep members pulled := by
  have hiff : ∀ m, m ∈ pullStep members pulled ↔ m ∈ pulled := by
    intro m
    constructor
    · intro hm
      exact hnonew m (pullStep_subset_members members pulled m hm) hm
    · intro hm
      exact pullStep_mono_mem members pulled hsub m hm
  have hcontains : ∀ m, (pullStep members pulled).contains m = pulled.contains m := by
    intro m
    cases h1 : (pullStep members pulled).contains m <;> cases h2 : pulled.contains m
    · rfl
    · exfalso
      have hm1 : m ∈ pulled := by simpa using h2
      have hm2 : m ∈ pullStep members pulled := (hiff m).mpr hm1
      have : (pullStep members pulled).contains m = true := by simpa using hm2
      rw [h1] at this; simp at this
    · exfalso
      have hm1 : m ∈ pullStep members pulled := by simpa using h1
      have hm2 : m ∈ pulled := (hiff m).mp hm1
      have : pulled.contains m = true := by simpa using hm2
      rw [h2] at this; simp at this
    · rfl
  have hany : ∀ m : StaticMember,
      (pullStep members pulled).any (fun p => p.undefined.any (fun u => m.indexedDefined.contains u)) =
      pulled.any (fun p => p.undefined.any (fun u => m.indexedDefined.contains u)) := by
    intro m
    apply Bool.eq_iff_iff.mpr
    simp only [List.any_eq_true]
    constructor
    · rintro ⟨p, hp, hu⟩
      exact ⟨p, (hiff p).mp hp, hu⟩
    · rintro ⟨p, hp, hu⟩
      exact ⟨p, (hiff p).mpr hp, hu⟩
  show List.filter (fun m => (pullStep members pulled).contains m ||
        (pullStep members pulled).any (fun p => p.undefined.any (fun u => m.indexedDefined.contains u))) members =
      List.filter (fun m => pulled.contains m ||
        pulled.any (fun p => p.undefined.any (fun u => m.indexedDefined.contains u))) members
  apply List.filter_congr
  intro m _
  rw [hcontains m, hany m]

private theorem pullClosureAux_of_fixed (members : List StaticMember) :
    ∀ (k : Nat) (pulled : List StaticMember),
      pullStep members pulled = pulled →
      pullClosureAux members k pulled = pulled := by
  intro k
  induction k with
  | zero => intro _ _; rfl
  | succ k ih =>
    intro pulled hfix
    simp only [pullClosureAux, hfix]
    exact ih pulled hfix

private theorem pullClosureAux_is_fixed (members : List StaticMember) :
    ∀ (k : Nat) (pulled : List StaticMember),
      (∀ x ∈ pulled, x ∈ members) →
      members.length - pulledCount members pulled ≤ k →
      ∀ m ∈ members, m ∈ pullStep members (pullClosureAux members k pulled) →
        m ∈ pullClosureAux members k pulled := by
  intro k
  induction k with
  | zero =>
    intro pulled hsub hle m hm hstep
    simp only [pullClosureAux] at hstep ⊢
    have hfull : pulledCount members pulled = members.length := by
      have hbound := pulledCount_le members pulled
      omega
    if hmem : m ∈ pulled then
      exact hmem
    else
      exfalso
      have hlt : pulledCount members pulled < pulledCount members (pullStep members pulled) := by
        unfold pulledCount
        apply length_filter_lt_of_imp_strict members
          (fun x => pulled.contains x)
          (fun x => (pullStep members pulled).contains x)
        · intro x _ hxp
          have hxm : x ∈ pulled := by simpa using hxp
          have hxs : x ∈ pullStep members pulled := pullStep_mono_mem members pulled hsub x hxm
          simpa using hxs
        · exact hm
        · cases hc : pulled.contains m
          · rfl
          · exfalso; exact hmem (by simpa using hc)
        · simpa using hstep
      have hbound2 := pulledCount_le members (pullStep members pulled)
      omega
  | succ k ih =>
    intro pulled hsub hle m hm hstep
    if hall : (pullStep members pulled).all (fun x => pulled.contains x) = true then
      have hnonew : ∀ x ∈ members, x ∈ pullStep members pulled → x ∈ pulled := by
        intro x _ hxs
        have := List.all_eq_true.mp hall x hxs
        simpa using this
      have hfix2 : pullStep members (pullStep members pulled) = pullStep members pulled :=
        pullStep_idempotent_of_no_new members pulled hsub hnonew
      simp only [pullClosureAux] at hstep ⊢
      rw [pullClosureAux_of_fixed members k (pullStep members pulled) hfix2] at hstep ⊢
      rw [hfix2] at hstep
      exact hstep
    else
      have hfalse : (pullStep members pulled).all (fun x => pulled.contains x) = false := by
        cases h : (pullStep members pulled).all (fun x => pulled.contains x)
        · rfl
        · exfalso; exact hall h
      obtain ⟨x, hxs, hxc⟩ := List.all_eq_false.mp hfalse
      have hxm : x ∈ members := pullStep_subset_members members pulled x hxs
      have hlt : pulledCount members pulled < pulledCount members (pullStep members pulled) := by
        unfold pulledCount
        apply length_filter_lt_of_imp_strict members
          (fun y => pulled.contains y)
          (fun y => (pullStep members pulled).contains y)
        · intro y _ hyp
          have hym : y ∈ pulled := by simpa using hyp
          have hys : y ∈ pullStep members pulled := pullStep_mono_mem members pulled hsub y hym
          simpa using hys
        · exact hxm
        · simpa using hxc
        · simpa using hxs
      have hle' : members.length - pulledCount members (pullStep members pulled) ≤ k := by
        omega
      simp only [pullClosureAux] at hstep ⊢
      exact ih (pullStep members pulled) (pullStep_subset_members members pulled) hle' m hm hstep

/-- Every member defining and indexing a bound symbol is in `pullClosure`. -/
theorem seed_mem_pullClosure (members : List StaticMember) (bound : List String)
    (m : StaticMember) (s : String)
    (hm : m ∈ members) (hs : s ∈ bound) (hidx : s ∈ m.indexedDefined) :
    m ∈ pullClosure members bound := by
  unfold pullClosure
  apply pullClosureAux_mono_mem members members.length (seedPulled members bound)
  · intro x hx
    exact (mem_seedPulled_iff members bound x).mp hx |>.1
  · exact (mem_seedPulled_iff members bound m).mpr ⟨hm, s, hs, hidx⟩

/-- `pullClosure` is closed under archive-internal undefined-to-indexed-defined edges. -/
theorem pullClosure_closed_under_internal_edges (members : List StaticMember) (bound : List String)
    (p m : StaticMember) (u : String)
    (hp : p ∈ pullClosure members bound) (hu : u ∈ p.undefined)
    (hm : m ∈ members) (hidx : u ∈ m.indexedDefined) :
    m ∈ pullClosure members bound := by
  unfold pullClosure at hp ⊢
  apply pullClosureAux_is_fixed members members.length (seedPulled members bound)
  · intro x hx
    exact (mem_seedPulled_iff members bound x).mp hx |>.1
  · omega
  · exact hm
  · exact (mem_pullStep_iff members _ m).mpr ⟨hm, Or.inr ⟨p, hp, u, hu, hidx⟩⟩

private theorem pullClosureAux_reachable (members : List StaticMember) (bound : List String) :
    ∀ (k : Nat) (pulled : List StaticMember),
      (∀ x ∈ pulled, Reachable members bound x) →
      ∀ m ∈ pullClosureAux members k pulled, Reachable members bound m := by
  intro k
  induction k with
  | zero =>
    intro pulled hreach m hm
    exact hreach m hm
  | succ k ih =>
    intro pulled hreach m hm
    apply ih (pullStep members pulled)
    · intro x hx
      obtain ⟨hxm, hcase⟩ := (mem_pullStep_iff members pulled x).mp hx
      rcases hcase with hxp | ⟨p, hp, u, hu, hidx⟩
      · exact hreach x hxp
      · exact Reachable.step (hreach p hp) hu hxm hidx
    · exact hm

/-- Exact characterization: a member is pulled iff it is reachable from `bound`. -/
theorem pullClosure_iff_reachable (members : List StaticMember) (bound : List String)
    (m : StaticMember) :
    m ∈ pullClosure members bound ↔ Reachable members bound m := by
  constructor
  · intro hm
    unfold pullClosure at hm
    apply pullClosureAux_reachable members bound members.length (seedPulled members bound)
    · intro x hx
      obtain ⟨hxm, s, hs, hidx⟩ := (mem_seedPulled_iff members bound x).mp hx
      exact Reachable.base hxm hs hidx
    · exact hm
  · intro hreach
    induction hreach with
    | base hm hs hidx =>
      exact seed_mem_pullClosure members bound _ _ hm hs hidx
    | step _ hu hm hidx ih =>
      exact pullClosure_closed_under_internal_edges members bound _ _ _ ih hu hm hidx

/-- Unreachable archive members are excluded from `pullClosure`. -/
theorem unreachable_member_excluded (members : List StaticMember) (bound : List String)
    (m : StaticMember) (hunreach : ¬ Reachable members bound m) :
    m ∉ pullClosure members bound := by
  intro hm
  exact hunreach ((pullClosure_iff_reachable members bound m).mp hm)

/-- Exact characterization of `externalUndefined`: referenced by some pulled
member and defined by no pulled member. -/
theorem mem_externalUndefined_iff (members : List StaticMember) (bound : List String)
    (s : String) :
    s ∈ externalUndefined members bound ↔
      (∃ m ∈ pullClosure members bound, s ∈ m.undefined) ∧
        (∀ m ∈ pullClosure members bound, s ∉ m.defined) := by
  unfold externalUndefined allUndefined allDefined
  simp only [List.mem_filter, List.mem_flatMap, Bool.not_eq_true']
  constructor
  · rintro ⟨⟨m, hm, hsu⟩, hndef⟩
    refine ⟨⟨m, hm, hsu⟩, ?_⟩
    intro m' hm' hsd
    have hmem : s ∈ (pullClosure members bound).flatMap (fun m => m.defined) :=
      List.mem_flatMap.mpr ⟨m', hm', hsd⟩
    have htrue : ((pullClosure members bound).flatMap (fun m => m.defined)).contains s = true := by
      simpa using hmem
    rw [hndef] at htrue
    simp at htrue
  · rintro ⟨⟨m, hm, hsu⟩, hndef⟩
    refine ⟨⟨m, hm, hsu⟩, ?_⟩
    cases hc : ((pullClosure members bound).flatMap (fun m => m.defined)).contains s
    · rfl
    · exfalso
      have hmem : s ∈ (pullClosure members bound).flatMap (fun m => m.defined) := by
        simpa using hc
      obtain ⟨m', hm', hsd⟩ := List.mem_flatMap.mp hmem
      exact hndef m' hm' hsd

/-- An undefined symbol referenced only by unreachable archive members is never
included in `externalUndefined`. -/
theorem unreachable_undefined_excluded (members : List StaticMember) (bound : List String)
    (s : String)
    (honly : ∀ m ∈ members, s ∈ m.undefined → ¬ Reachable members bound m) :
    s ∉ externalUndefined members bound := by
  intro hs
  obtain ⟨⟨m, hm, hsu⟩, _⟩ := (mem_externalUndefined_iff members bound s).mp hs
  have hmem : m ∈ members :=
    pullClosureAux_subset_members members members.length (seedPulled members bound)
      (fun x hx => (mem_seedPulled_iff members bound x).mp hx |>.1) m hm
  have hreach : Reachable members bound m := (pullClosure_iff_reachable members bound m).mp hm
  exact honly m hmem hsu hreach

/-- Fail-closed: omitting any required external undefined reference is rejected. -/
theorem missing_premise_rejected (members : List StaticMember) (bound declared : List String)
    (s : String) (hreq : s ∈ externalUndefined members bound) (hmiss : s ∉ declared) :
    checkStaticReferences members bound declared = false := by
  unfold checkStaticReferences
  dsimp only
  have hall : (externalUndefined members bound).all (fun x => declared.contains x) = false := by
    rw [List.all_eq_false]
    refine ⟨s, hreq, ?_⟩
    cases hc : declared.contains s
    · simp
    · exfalso; exact hmiss (by simpa using hc)
  rw [hall]
  rfl

/-- Fail-closed: declaring any extra/mismatched reference not in
`externalUndefined` is rejected. -/
theorem extra_premise_rejected (members : List StaticMember) (bound declared : List String)
    (s : String) (hdecl : s ∈ declared) (hnot : s ∉ externalUndefined members bound) :
    checkStaticReferences members bound declared = false := by
  unfold checkStaticReferences
  dsimp only
  have hall : declared.all (fun x => (externalUndefined members bound).contains x) = false := by
    rw [List.all_eq_false]
    refine ⟨s, hdecl, ?_⟩
    cases hc : (externalUndefined members bound).contains s
    · simp
    · exfalso; exact hnot (by simpa using hc)
  rw [hall]
  simp

/-- Exact external undefined premises are accepted. -/
theorem exact_premises_accepted (members : List StaticMember) (bound : List String) :
    checkStaticReferences members bound (externalUndefined members bound) = true := by
  unfold checkStaticReferences
  simp

/-! ### Non-vacuity witnesses -/

def sampleArchive : List StaticMember :=
  [⟨"libx.a(api.o)", ["api_fn"], ["api_fn"], ["helper_fn"]⟩,
   ⟨"libx.a(helper.o)", ["helper_fn"], ["helper_fn"], ["ext_dep"]⟩,
   ⟨"libx.a(unused.o)", ["unused_fn"], ["unused_fn"], ["ext_unreachable"]⟩]

def selfContainedArchive : List StaticMember :=
  [⟨"libself.a(self.o)", ["self_add"], ["self_add"], []⟩]

theorem sample_transitive_closure_extracts_ext_dep_only :
    externalUndefined sampleArchive ["api_fn"] = ["ext_dep"] := by
  decide

theorem sample_tampering_rejected_and_exact_accepted :
    checkStaticReferences sampleArchive ["api_fn"] ["ext_dep"] = true ∧
      checkStaticReferences sampleArchive ["api_fn"] [] = false ∧
      checkStaticReferences sampleArchive ["api_fn"] ["ext_dep", "ext_unreachable"] = false := by
  decide

theorem self_contained_archive_has_empty_premises :
    externalUndefined selfContainedArchive ["self_add"] = [] ∧
      checkStaticReferences selfContainedArchive ["self_add"] [] = true := by
  decide

end QCore.QrlibStaticReferences
