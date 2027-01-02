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
# Declared Member-Effect Form for Bodiless Callees (card `MEMBER-EFFECT-DECLARED-FORM`)

Formalizes the G05d declared member-path state form
(`quant live #P: TAG.PATH |-> #released | #moved | #stale | #kept | {V, #kept};`)
for bodiless callees, the soundness of caller-side member effect application,
body-to-declaration coverage (`declared_member_paths_cover` in
`crates/qcore-c-gateway/src/legacy_member_effect.rs`), and fail-closed refusal
on undeclared, withdrawn, guarded/maybe, non-plain, or conflicting member
effects (`crates/qcore-contract/src/contract_member_path.rs`,
`crates/qcore-schemas/src/member_path.rs`,
`crates/qcore-c-gateway/src/legacy_member_path_route.rs`,
`crates/qcore-c-gateway/src/legacy_callback_route.rs`).

Zero `sorry`, zero project axioms.
-/

namespace QCore.MemberEffectDeclaredForm

/-- Parameter custody mode on a declared contract. -/
inductive ParamMode where
  | borrowed
  | released
  | owned
  deriving DecidableEq, Repr

/-- Declared G05d member-path fate (`qcore_schemas::member_path::Fate`). -/
inductive Fate where
  | released
  | moved
  | stale
  | kept
  deriving DecidableEq, Repr

/-- Declared G05d path state (`qcore_schemas::member_path::PathState`):
    either a definite fate (`maybe = false`) or `{fate, #kept}` (`maybe = true`). -/
structure PathState where
  fate : Fate
  maybe : Bool
  deriving DecidableEq, Repr

/-- A dotted member path represented as a list of field segments. -/
abbrev MemberPath := List String

/-- Strict prefix test: `p` is a strict prefix of `q` (`p.…` contains `q`). -/
def isStrictPrefix : MemberPath → MemberPath → Bool
  | [], _ :: _ => true
  | x :: xs, y :: ys => x == y && isStrictPrefix xs ys
  | _, _ => false

/-- Two paths overlap strictly when one is a strict prefix of the other. -/
def pathsOverlap (a b : MemberPath) : Bool :=
  isStrictPrefix a b || isStrictPrefix b a

/-- One declared `quant live #P: TAG.PATH |-> STATE [when ...];` clause. -/
structure DeclaredMemberPath where
  parameter : Nat
  path : MemberPath
  state : PathState
  unguarded : Bool
  deriving DecidableEq, Repr

/-- A bodiless (or declared) callee's retaining contract projection relevant
    to direct-call member-effect application. -/
structure DeclaredContract where
  paramMode : Nat → Option ParamMode
  memberPaths : List DeclaredMemberPath
  withdrawn : Bool
  hasHandoff : Bool
  isPlain : Bool

/-- Lookup of a queried `(parameter, path)` in a list of declared member-path
    states (mirroring `qcore_schemas::member_path::state_at`).
    Returns `none` if any declared state for `parameter` strictly overlaps
    `path`; otherwise returns the exact matching state or `some ⟨.kept, false⟩`. -/
def stateAt (states : List DeclaredMemberPath) (param : Nat) (path : MemberPath) :
    Option PathState :=
  let relevant := states.filter (fun st => st.parameter == param)
  if relevant.any (fun st => pathsOverlap st.path path) then
    none
  else
    match relevant.find? (fun st => st.path == path) with
    | some st => some st.state
    | none => some ⟨.kept, false⟩

/-- Direct-call refusal reasons (`member_path_route`). -/
inductive Refusal where
  | direct
  | unstated
  | undecided
  | doubleRelease
  deriving DecidableEq, Repr

/-- Direct-call outcome on one linked member (`qcore_schemas::member_path::DirectOutcome`). -/
inductive DirectOutcome where
  | gone
  | stays
  | taken
  | refused (r : Refusal)
  deriving DecidableEq, Repr

/-- Compose one looked-up `Option PathState` at a direct call (`compose_direct`). -/
def composeDirect : Option PathState → DirectOutcome
  | none => .refused .unstated
  | some ⟨.kept, _⟩ => .stays
  | some ⟨.released, false⟩ => .gone
  | some ⟨.moved, false⟩ => .gone
  | some ⟨.stale, false⟩ => .taken
  | some ⟨_, true⟩ => .refused .undecided

/-- Abstract custody state of a caller-linked member object. -/
inductive ResourceState where
  | live
  | released
  deriving DecidableEq, Repr

/-- Caller's abstract state for a single linked member slot. -/
structure MemberSlot where
  resource : ResourceState
  linked : Bool
  takenStale : Bool
  deriving DecidableEq, Repr

/-- Result of applying a bodiless callee's declared member effect to a caller's
    linked member slot (`legacy_callback_route` + `legacy_member_path_route::apply_direct`). -/
inductive ApplyResult where
  | updated (slot : MemberSlot) (outcome : DirectOutcome)
  | refused (r : Refusal)
  deriving DecidableEq, Repr

/-- Apply a declared contract's member-path effect at a direct call to a
    caller-linked member slot at `(param, path)`.
    `singleTarget` records whether the base pointer resolves to a single
    unambiguous target (`!pointer.unknown && pointer.targets.len() == 1`). -/
def applyDeclaredEffect
    (decl : DeclaredContract)
    (param : Nat)
    (path : MemberPath)
    (singleTarget : Bool)
    (slot : MemberSlot) : ApplyResult :=
  if decl.hasHandoff || !decl.isPlain then
    .refused .direct
  else if decl.withdrawn then
    .refused .unstated
  else
    match composeDirect (stateAt decl.memberPaths param path) with
    | .stays => .updated slot .stays
    | .gone =>
        if singleTarget && (slot.resource == .live) then
          .updated { resource := .released, linked := false, takenStale := slot.takenStale } .gone
        else
          .refused .undecided
    | .taken =>
        if singleTarget && (slot.resource == .live) then
          .updated { resource := .released, linked := slot.linked, takenStale := true } .taken
        else
          .refused .undecided
    | .refused r => .refused r

/-- Caller-side explicit release of a member object (`refuse_release_of_taken` +
    standard double-release check). -/
def callerRelease (slot : MemberSlot) : ApplyResult :=
  if slot.takenStale then
    .refused .doubleRelease
  else if slot.resource == .live then
    .updated { resource := .released, linked := false, takenStale := false } .gone
  else
    .refused .doubleRelease

/-! ### Fail-closed refusal theorems for bodiless callees -/

/-- A declaration with a hand-off always refuses at a direct call (`member-path-direct`). -/
theorem handoff_decl_refuses
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot : MemberSlot)
    (h : decl.hasHandoff = true) :
    applyDeclaredEffect decl param path single slot = .refused .direct := by
  unfold applyDeclaredEffect
  simp [h]

/-- A non-plain declaration (carrying incompatible side clauses) always refuses at a direct call. -/
theorem non_plain_decl_refuses
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot : MemberSlot)
    (h : decl.isPlain = false) :
    applyDeclaredEffect decl param path single slot = .refused .direct := by
  unfold applyDeclaredEffect
  simp [h]

/-- A withdrawn member-path declaration always refuses fail-closed (`member-path-unstated`). -/
theorem withdrawn_decl_refuses
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot : MemberSlot)
    (hp : decl.hasHandoff = false) (hplain : decl.isPlain = true)
    (hw : decl.withdrawn = true) :
    applyDeclaredEffect decl param path single slot = .refused .unstated := by
  unfold applyDeclaredEffect
  simp [hp, hplain, hw]

/-- Any `{V, #kept}` maybe-set (`V ≠ #kept`) refuses at a direct call (`member-path-undecided`). -/
theorem maybe_state_refuses (f : Fate) (hf : f ≠ .kept) :
    composeDirect (some ⟨f, true⟩) = .refused .undecided := by
  cases f with
  | released => rfl
  | moved => rfl
  | stale => rfl
  | kept => exact absurd rfl hf

/-- An overlapping (strict prefix or suffix) declared path makes `stateAt` return `none`. -/
theorem overlapping_path_returns_none
    (states : List DeclaredMemberPath) (param : Nat) (path : MemberPath)
    (st : DeclaredMemberPath)
    (hmem : st ∈ states)
    (hparam : st.parameter = param)
    (hov : pathsOverlap st.path path = true) :
    stateAt states param path = none := by
  unfold stateAt
  have hrel : st ∈ states.filter (fun s => s.parameter == param) := by
    rw [List.mem_filter]
    exact ⟨hmem, by simp [hparam]⟩
  have hany : (states.filter (fun s => s.parameter == param)).any
      (fun s => pathsOverlap s.path path) = true :=
    List.any_eq_true.mpr ⟨st, hrel, hov⟩
  simp [hany]

/-- An overlapping declared path fails closed (`member-path-unstated`) at a direct call. -/
theorem overlapping_path_refuses
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot : MemberSlot)
    (hp : decl.hasHandoff = false) (hplain : decl.isPlain = true)
    (hw : decl.withdrawn = false)
    (st : DeclaredMemberPath) (hmem : st ∈ decl.memberPaths)
    (hparam : st.parameter = param) (hov : pathsOverlap st.path path = true) :
    applyDeclaredEffect decl param path single slot = .refused .unstated := by
  unfold applyDeclaredEffect
  rw [overlapping_path_returns_none decl.memberPaths param path st hmem hparam hov]
  simp [hp, hplain, hw, composeDirect]

/-- An ambiguous base pointer (`singleTarget = false`) refuses whenever the
    declared effect would release or take the member. -/
theorem ambiguous_target_refuses
    (decl : DeclaredContract) (param : Nat) (path : MemberPath) (slot : MemberSlot)
    (hp : decl.hasHandoff = false) (hplain : decl.isPlain = true)
    (hw : decl.withdrawn = false)
    (hact : composeDirect (stateAt decl.memberPaths param path) = .gone ∨
            composeDirect (stateAt decl.memberPaths param path) = .taken) :
    applyDeclaredEffect decl param path false slot = .refused .undecided := by
  unfold applyDeclaredEffect
  simp only [hp, hplain, hw, Bool.not_true, Bool.or_self, Bool.false_eq_true, ↓reduceIte]
  rcases hact with h | h <;> simp [h]

/-- A non-live (already released) member slot refuses whenever the declared
    effect would release or take it again. -/
theorem non_live_target_refuses
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot : MemberSlot)
    (hp : decl.hasHandoff = false) (hplain : decl.isPlain = true)
    (hw : decl.withdrawn = false)
    (hrel : slot.resource = .released)
    (hact : composeDirect (stateAt decl.memberPaths param path) = .gone ∨
            composeDirect (stateAt decl.memberPaths param path) = .taken) :
    applyDeclaredEffect decl param path single slot = .refused .undecided := by
  unfold applyDeclaredEffect
  simp only [hp, hplain, hw, Bool.not_true, Bool.or_self, Bool.false_eq_true, ↓reduceIte]
  rcases hact with h | h <;> simp [h, hrel]

/-! ### Soundness of caller-side member effect application -/

/-- When `applyDeclaredEffect` succeeds with `.gone`, the slot was previously
    `.live`, becomes `.released`, and is unlinked (`linked = false`). -/
theorem gone_releases_once_and_unlinks
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot slot' : MemberSlot)
    (h : applyDeclaredEffect decl param path single slot = .updated slot' .gone) :
    single = true ∧ slot.resource = .live ∧ slot'.resource = .released ∧ slot'.linked = false := by
  unfold applyDeclaredEffect at h
  split at h
  · cases h
  · split at h
    · cases h
    · cases hcomp : composeDirect (stateAt decl.memberPaths param path) with
      | stays => simp [hcomp] at h
      | refused r => simp [hcomp] at h
      | taken =>
          simp only [hcomp] at h
          split at h <;> cases h
      | gone =>
          simp only [hcomp] at h
          split at h
          · rename_i hcond
            simp only [Bool.and_eq_true, beq_iff_eq] at hcond
            injection h with hslot _
            subst hslot
            exact ⟨hcond.1, hcond.2, rfl, rfl⟩
          · cases h

/-- When `applyDeclaredEffect` succeeds with `.taken` (`#stale`), the slot was
    previously `.live`, becomes `.released`, remains linked, and records
    `takenStale = true`. -/
theorem taken_releases_once_and_marks_stale
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot slot' : MemberSlot)
    (h : applyDeclaredEffect decl param path single slot = .updated slot' .taken) :
    single = true ∧ slot.resource = .live ∧ slot'.resource = .released ∧
      slot'.linked = slot.linked ∧ slot'.takenStale = true := by
  unfold applyDeclaredEffect at h
  split at h
  · cases h
  · split at h
    · cases h
    · cases hcomp : composeDirect (stateAt decl.memberPaths param path) with
      | stays => simp [hcomp] at h
      | refused r => simp [hcomp] at h
      | gone =>
          simp only [hcomp] at h
          split at h <;> cases h
      | taken =>
          simp only [hcomp] at h
          split at h
          · rename_i hcond
            simp only [Bool.and_eq_true, beq_iff_eq] at hcond
            injection h with hslot _
            subst hslot
            exact ⟨hcond.1, hcond.2, rfl, rfl, rfl⟩
          · cases h

/-- Any caller-side explicit release after a `.taken` (`#stale`) direct call
    fails closed with `.doubleRelease`. -/
theorem release_after_taken_refuses
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot slot' : MemberSlot)
    (h : applyDeclaredEffect decl param path single slot = .updated slot' .taken) :
    callerRelease slot' = .refused .doubleRelease := by
  have ⟨_, _, _, _, hstale⟩ := taken_releases_once_and_marks_stale decl param path single slot slot' h
  unfold callerRelease
  simp [hstale]

/-- A second direct call that would release or take the same member after
    `.taken` fails closed (`.undecided`), preventing double release. -/
theorem second_call_after_taken_refuses
    (decl1 decl2 : DeclaredContract) (param1 param2 : Nat) (path1 path2 : MemberPath)
    (single1 single2 : Bool) (slot slot' : MemberSlot)
    (h1 : applyDeclaredEffect decl1 param1 path1 single1 slot = .updated slot' .taken)
    (hp2 : decl2.hasHandoff = false) (hplain2 : decl2.isPlain = true)
    (hw2 : decl2.withdrawn = false)
    (hact2 : composeDirect (stateAt decl2.memberPaths param2 path2) = .gone ∨
             composeDirect (stateAt decl2.memberPaths param2 path2) = .taken) :
    applyDeclaredEffect decl2 param2 path2 single2 slot' = .refused .undecided := by
  have ⟨_, _, hrel, _, _⟩ :=
    taken_releases_once_and_marks_stale decl1 param1 path1 single1 slot slot' h1
  exact non_live_target_refuses decl2 param2 path2 single2 slot' hp2 hplain2 hw2 hrel hact2

/-- An unmentioned, non-overlapping path on a plain non-withdrawn declaration
    stays untouched (`stays`), preserving the caller's custody obligation. -/
theorem undeclared_member_stays
    (decl : DeclaredContract) (param : Nat) (path : MemberPath)
    (single : Bool) (slot : MemberSlot)
    (hp : decl.hasHandoff = false) (hplain : decl.isPlain = true)
    (hw : decl.withdrawn = false)
    (hno : ∀ st ∈ decl.memberPaths, st.parameter = param →
      st.path ≠ path ∧ pathsOverlap st.path path = false) :
    applyDeclaredEffect decl param path single slot = .updated slot .stays := by
  have hstate : stateAt decl.memberPaths param path = some ⟨.kept, false⟩ := by
    unfold stateAt
    have hany : (decl.memberPaths.filter (fun s => s.parameter == param)).any
        (fun s => pathsOverlap s.path path) = false := by
      cases h : (decl.memberPaths.filter (fun s => s.parameter == param)).any
          (fun s => pathsOverlap s.path path) with
      | false => rfl
      | true =>
        exfalso
        rcases List.any_eq_true.mp h with ⟨st, hrel, hov⟩
        rw [List.mem_filter] at hrel
        have hparam : st.parameter = param := by simpa using hrel.2
        have ⟨_, hnotov⟩ := hno st hrel.1 hparam
        rw [hnotov] at hov
        cases hov
    have hfind : (decl.memberPaths.filter (fun s => s.parameter == param)).find?
        (fun s => s.path == path) = none := by
      cases h : (decl.memberPaths.filter (fun s => s.parameter == param)).find?
          (fun s => s.path == path) with
      | none => rfl
      | some st =>
        exfalso
        have hmem := List.mem_of_find?_eq_some h
        have hpred := List.find?_some h
        rw [List.mem_filter] at hmem
        have hparam : st.parameter = param := by simpa using hmem.2
        have hpeq : st.path = path := by simpa using hpred
        exact (hno st hmem.1 hparam).1 hpeq
    simp [hany, hfind]
  unfold applyDeclaredEffect
  simp [hp, hplain, hw, hstate, composeDirect]

/-! ### Body-to-declaration coverage (`declared_member_paths_cover`) -/

/-- Fate of a body-derived kept-formal member release (`MemberFate`). -/
inductive BodyFate where
  | cleared
  | stale
  deriving DecidableEq, Repr

/-- One body-derived kept-formal member release. -/
structure BodyRelease where
  parameter : Nat
  path : MemberPath
  fate : BodyFate
  deriving DecidableEq, Repr

/-- Whether a definite declared `Fate` soundly covers a `BodyFate`. -/
def fateCovers (body : BodyFate) (decl : Fate) : Bool :=
  match body, decl with
  | .cleared, .released => true
  | .cleared, .stale => true
  | .stale, .stale => true
  | _, _ => false

/-- Exact model of `legacy_member_effect.rs::declared_member_paths_cover`,
    including the fail-closed guards against withdrawn declarations, hand-off
    declarations, and `maybe` sets. -/
def declaredCoversBody (decl : DeclaredContract) (releases : List BodyRelease) : Bool :=
  if decl.withdrawn || decl.hasHandoff then
    false
  else
    releases.all (fun rel =>
      (decl.paramMode rel.parameter == some .borrowed) &&
      decl.memberPaths.any (fun st =>
        st.parameter == rel.parameter &&
        st.path == rel.path &&
        st.unguarded &&
        !st.state.maybe &&
        fateCovers rel.fate st.state.fate))

/-- A withdrawn declaration never covers a body's member releases. -/
theorem cover_requires_non_withdrawn
    (decl : DeclaredContract) (releases : List BodyRelease)
    (hw : decl.withdrawn = true) :
    declaredCoversBody decl releases = false := by
  unfold declaredCoversBody
  simp [hw]

/-- A hand-off declaration never covers a body's member releases. -/
theorem cover_requires_no_handoff
    (decl : DeclaredContract) (releases : List BodyRelease)
    (hh : decl.hasHandoff = true) :
    declaredCoversBody decl releases = false := by
  unfold declaredCoversBody
  simp [hh]

/-- A `stale` body release is never covered by `#released`. -/
theorem cover_refuses_stale_by_released :
    fateCovers .stale .released = false := rfl

/-- If `declaredCoversBody` holds, the declaration is neither withdrawn nor
    a hand-off, and every body release is backed by a `borrowed` formal and an
    unguarded, non-`maybe` declared path state with sound fate coverage. -/
theorem cover_sound
    (decl : DeclaredContract) (releases : List BodyRelease)
    (h : declaredCoversBody decl releases = true) :
    decl.withdrawn = false ∧
    decl.hasHandoff = false ∧
    ∀ rel ∈ releases,
      decl.paramMode rel.parameter = some .borrowed ∧
      ∃ st ∈ decl.memberPaths,
        st.parameter = rel.parameter ∧
        st.path = rel.path ∧
        st.unguarded = true ∧
        st.state.maybe = false ∧
        fateCovers rel.fate st.state.fate = true := by
  unfold declaredCoversBody at h
  cases hw : decl.withdrawn with
  | true => simp [hw] at h
  | false =>
    cases hh : decl.hasHandoff with
    | true => simp [hw, hh] at h
    | false =>
      simp only [hw, hh, Bool.or_self, Bool.false_eq_true, ↓reduceIte] at h
      refine ⟨rfl, rfl, ?_⟩
      intro rel hmem
      have hall := List.all_eq_true.mp h rel hmem
      simp only [Bool.and_eq_true, beq_iff_eq, List.any_eq_true, Bool.not_eq_true'] at hall
      rcases hall with ⟨hpm, st, hstMem, ⟨⟨⟨⟨hpos, hpath⟩, hung⟩, hnotmaybe⟩, hfate⟩⟩
      exact ⟨hpm, st, hstMem, hpos, hpath, hung, hnotmaybe, hfate⟩

/-- A `maybe` set (`{#released, #kept}` or `{#stale, #kept}`) never covers a
    body release when no definite matching clause exists. -/
theorem cover_refuses_maybe_only
    (decl : DeclaredContract) (releases : List BodyRelease) (rel : BodyRelease)
    (hmem : rel ∈ releases)
    (hmaybe : ∀ st ∈ decl.memberPaths,
      st.parameter = rel.parameter → st.path = rel.path → st.state.maybe = true) :
    declaredCoversBody decl releases = false := by
  cases h : declaredCoversBody decl releases with
  | false => rfl
  | true =>
    exfalso
    have ⟨_, _, hcov⟩ := cover_sound decl releases h
    rcases hcov rel hmem with ⟨_, st, hstMem, hpos, hpath, _, hnotmaybe, _⟩
    have hm := hmaybe st hstMem hpos hpath
    rw [hm] at hnotmaybe
    cases hnotmaybe

end QCore.MemberEffectDeclaredForm
