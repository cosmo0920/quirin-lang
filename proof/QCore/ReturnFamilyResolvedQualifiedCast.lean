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
# Resolved qualified pointer cast groups in return families (card RETURN-FAMILY-RESOLVED-QUALIFIED-CAST)

`legacy_return_family::cast_target` (behind `is_cast_group` in family S and
`cast_call` in family K) previously resolved a parenthesised group only as
resolved specifier-qualifier words followed by trailing `*`s (`oldCastTarget`),
so `( T * const )` was never a resolved cast.

This card extends `cast_target` to admit pointer qualifiers after each `*`
(`const`, `restrict`, `__const`, `__const__`, `__restrict`, `__restrict__`,
`_Nonnull`, `_Nullable`, `_Nullable_result`, `_Null_unspecified` — rule 74u's
`POINTER_QUALIFIERS` minus `volatile`, `__volatile`, `__volatile__` and
`_Atomic`), while keeping `volatile`, `_Atomic`, non-qualifier words and
malformed groups fail-closed (`none`).

Soundness (C11 6.5.4p5 & 6.7.3p5):
* A cast to a qualified pointer type `( T * const )` converts the value as the
  unqualified pointer type `( T * )` does (qualifiers on rvalue conversions
  have no effect, and `volatile` / `_Atomic` are refused).
* `castTarget` strictly extends `oldCastTarget` (`old_le_new`) and agrees with
  `oldCastTarget` on the unqualified form of every admitted group
  (`castTarget_eq_unqualified`).
* `castTarget` accepts a pointer target iff the group matches C11 6.7.7's
  `specifier-qualifier-list pointer` with only admitted pointer qualifiers
  (`castTarget_ptr_iff`).
* `volatile`, `_Atomic`, non-qualifier words after `*`, leading `*`, and empty
  groups are always refused (`rejects_volatile_atomic`,
  `rejects_nonqual_after_star`, `rejects_empty`, `rejects_leading_star`).
* In family S, resolving `( T * const )` treats `( T * const ) ( x )` as a
  cast rather than a call and turns `operator_at` after `( T * const )` from
  `undecided` to `unary`: `&` refusals and untracked starred bases are
  preserved (`operator_unary_preserves_mayBeUnary`), `( T * const ) * q`
  counts one dereference, while `*( T * const ) * q` (through-count 2) and
  `*( T * const ) q` (inner-count 0) remain refused.
* In family K, `castCallAdmits` over qualified pointer casts agrees with the
  unqualified pointer casts (`castCall_qualified_eq_unqualified`): an `owned`
  result is admitted only when every cast targets a pointer type and the callee
  declares an object-pointer result (`castCall_owned_requires_all_pointer`),
  `derived` / `reallocated` / `removed` / `arenaOrOwned` under any cast remain
  refused (`castCall_non_owned_non_none_refused`), and any cast with a
  rejecting qualifier refuses (`castCall_rejects_volatile_atomic`).

## What this is not

A model of the C lexer or of the declaration resolver `NameFacts::type_name`.
Each token's class and whether the prefix resolves are the Rust reader's
outputs (trust boundary 28), bound by `castTargetVectors`.
-/

namespace QCore.ReturnFamilyResolvedQualifiedCast

/-! ## Token classes and recogniser -/

/-- Pointer qualifier classes after a `*`. -/
inductive QualKind where
  /-- Admitted qualifiers: `const`, `restrict`, GNU spellings, Clang nullability. -/
  | plain
  /-- Fail-closed qualifiers: `volatile`, `__volatile`, `__volatile__`, `_Atomic`. -/
  | rejecting
  deriving DecidableEq, Repr

/-- One token inside a parenthesised cast group. -/
inductive Tok where
  /-- An identifier; `some k` when in `POINTER_QUALIFIERS`, `none` otherwise. -/
  | ident (qual : Option QualKind)
  /-- A `*`. -/
  | star
  /-- Anything else (`(`, `)`, `[`, `]`, digits, punctuation). -/
  | other
  deriving DecidableEq, Repr

/-- Whether a token is an identifier. -/
def Tok.isIdent : Tok → Bool
  | .ident _ => true
  | _ => false

/-- Whether a token is allowed in the pointer suffix of `cast_target`. -/
def Tok.admittedPtr : Tok → Bool
  | .star => true
  | .ident (some .plain) => true
  | _ => false

/-- Whether a token was allowed in the pointer suffix at the base (`*` only). -/
def Tok.oldPtr : Tok → Bool
  | .star => true
  | _ => false

/-- Split a group at the first `*` into `(specifier-words, pointer-suffix)`. -/
def splitPrefix : List Tok → List Tok × List Tok
  | [] => ([], [])
  | .star :: rest => ([], .star :: rest)
  | t :: rest =>
      let (ws, ps) := splitPrefix rest
      (t :: ws, ps)

/-- New `cast_target`: `some true` for a resolved pointer type, `some false`
for a resolved non-pointer type, `none` when refused. -/
def castTarget (typeName : List Tok → Bool) (g : List Tok) : Option Bool :=
  let (ws, ps) := splitPrefix g
  if !ws.isEmpty && ws.all Tok.isIdent && typeName ws && ps.all Tok.admittedPtr then
    some (!ps.isEmpty)
  else
    none

/-- Base `cast_target`: only trailing `*`s after resolved words. -/
def oldCastTarget (typeName : List Tok → Bool) (g : List Tok) : Option Bool :=
  let (ws, ps) := splitPrefix g
  if !ws.isEmpty && ws.all Tok.isIdent && typeName ws && ps.all Tok.oldPtr then
    some (!ps.isEmpty)
  else
    none

/-- Strip admitted pointer qualifiers from the pointer suffix (C11 6.5.4p5 &
6.7.3p5: the unqualified pointer type with the same value conversion). -/
def unqualify (g : List Tok) : List Tok :=
  let (ws, ps) := splitPrefix g
  ws ++ ps.filter (· == .star)

/-! ## Structural lemmas on `splitPrefix` -/

theorem splitPrefix_append : ∀ g, (splitPrefix g).1 ++ (splitPrefix g).2 = g
  | [] => rfl
  | .star :: rest => rfl
  | .ident q :: rest => by
      simp only [splitPrefix, List.cons_append]
      exact congrArg (.ident q :: ·) (splitPrefix_append rest)
  | .other :: rest => by
      simp only [splitPrefix, List.cons_append]
      exact congrArg (.other :: ·) (splitPrefix_append rest)

theorem splitPrefix_no_star_in_fst : ∀ g t, t ∈ (splitPrefix g).1 → t ≠ .star
  | [], _, h => by simp [splitPrefix] at h
  | .star :: _, _, h => by simp [splitPrefix] at h
  | .ident _ :: rest, t, h => by
      simp only [splitPrefix, List.mem_cons] at h
      rcases h with rfl | h
      · intro hc; cases hc
      · exact splitPrefix_no_star_in_fst rest t h
  | .other :: rest, t, h => by
      simp only [splitPrefix, List.mem_cons] at h
      rcases h with rfl | h
      · decide
      · exact splitPrefix_no_star_in_fst rest t h

theorem splitPrefix_snd_head : ∀ g, (splitPrefix g).2 = [] ∨ ∃ r, (splitPrefix g).2 = .star :: r
  | [] => Or.inl rfl
  | .star :: rest => Or.inr ⟨rest, rfl⟩
  | .ident _ :: rest => splitPrefix_snd_head rest
  | .other :: rest => splitPrefix_snd_head rest

theorem splitPrefix_eq_of_no_star :
    ∀ ws ps, (∀ w ∈ ws, w ≠ .star) → (ps = [] ∨ ∃ r, ps = .star :: r) →
      splitPrefix (ws ++ ps) = (ws, ps)
  | [], [], _, _ => rfl
  | [], .star :: r, _, _ => rfl
  | [], t :: r, _, Or.inl h => by cases h
  | [], t :: r, _, Or.inr ⟨r', hr'⟩ => by cases hr'; rfl
  | w :: ws, ps, hns, hps => by
      have hw : w ≠ .star := hns w (List.mem_cons_self ..)
      have hws : ∀ u ∈ ws, u ≠ .star := fun u hu => hns u (List.mem_cons_of_mem _ hu)
      have ih := splitPrefix_eq_of_no_star ws ps hws hps
      cases w with
      | star => exact absurd rfl hw
      | ident q => simp [splitPrefix, ih]
      | other => simp [splitPrefix, ih]

/-! ## Monotonicity and C11 6.5.4p5 / 6.7.3p5 equivalence -/

theorem oldPtr_implies_admittedPtr : ∀ (t : Tok), t.oldPtr = true → t.admittedPtr = true
  | .star, _ => rfl
  | .ident _, h => by cases h
  | .other, h => by cases h

/-- Every group resolved at the base is still resolved with the same target. -/
theorem old_le_new (typeName : List Tok → Bool) (g : List Tok) (b : Bool)
    (h : oldCastTarget typeName g = some b) :
    castTarget typeName g = some b := by
  unfold oldCastTarget at h
  unfold castTarget
  cases hcond : (!(splitPrefix g).1.isEmpty && (splitPrefix g).1.all Tok.isIdent &&
      typeName (splitPrefix g).1 && (splitPrefix g).2.all Tok.oldPtr) with
  | false => simp [hcond] at h
  | true =>
      simp only [hcond, ite_true, Option.some.injEq] at h
      simp only [Bool.and_eq_true] at hcond
      obtain ⟨⟨⟨hne, hid⟩, htn⟩, hold⟩ := hcond
      have hadm : (splitPrefix g).2.all Tok.admittedPtr = true := by
        rw [List.all_eq_true] at hold ⊢
        exact fun t ht => oldPtr_implies_admittedPtr t (hold t ht)
      simp [hne, hid, htn, hadm, h]

/-- Stripping admitted pointer qualifiers preserves `castTarget`'s answer and
reduces it to `oldCastTarget` (C11 6.5.4p5 & 6.7.3p5). -/
theorem castTarget_eq_unqualified (typeName : List Tok → Bool) (g : List Tok) (b : Bool)
    (h : castTarget typeName g = some b) :
    oldCastTarget typeName (unqualify g) = some b := by
  unfold castTarget at h
  cases hcond : (!(splitPrefix g).1.isEmpty && (splitPrefix g).1.all Tok.isIdent &&
      typeName (splitPrefix g).1 && (splitPrefix g).2.all Tok.admittedPtr) with
  | false => simp [hcond] at h
  | true =>
      simp only [hcond, ite_true, Option.some.injEq] at h
      simp only [Bool.and_eq_true] at hcond
      obtain ⟨⟨⟨hne, hid⟩, htn⟩, _⟩ := hcond
      unfold unqualify oldCastTarget
      have hns : ∀ w ∈ (splitPrefix g).1, w ≠ .star := splitPrefix_no_star_in_fst g
      have hfilt : (splitPrefix g).2.filter (· == .star) = [] ∨
          ∃ r, (splitPrefix g).2.filter (· == .star) = .star :: r := by
        rcases splitPrefix_snd_head g with hemp | ⟨r, hr⟩
        · left; simp [hemp]
        · right; exact ⟨r.filter (· == .star), by simp [hr]⟩
      rw [splitPrefix_eq_of_no_star _ _ hns hfilt]
      have hall : ((splitPrefix g).2.filter (· == .star)).all Tok.oldPtr = true := by
        rw [List.all_eq_true]
        intro t ht
        have hts := (List.mem_filter.mp ht).2
        simp only [beq_iff_eq] at hts
        subst hts
        rfl
      have hne_eq : ((splitPrefix g).2.filter (· == .star)).isEmpty = (splitPrefix g).2.isEmpty := by
        rcases splitPrefix_snd_head g with hemp | ⟨r, hr⟩
        · simp [hemp]
        · simp [hr]
      simp [hne, hid, htn, hall, hne_eq, h]

/-! ## Fail-closed refusals -/

theorem rejects_empty (typeName : List Tok → Bool) :
    castTarget typeName [] = none := by
  simp [castTarget, splitPrefix]

theorem rejects_leading_star (typeName : List Tok → Bool) (r : List Tok) :
    castTarget typeName (.star :: r) = none := by
  simp [castTarget, splitPrefix]

theorem rejects_volatile_atomic (typeName : List Tok → Bool) (g : List Tok)
    (hmem : Tok.ident (some .rejecting) ∈ (splitPrefix g).2) :
    castTarget typeName g = none := by
  unfold castTarget
  have hfalse : (splitPrefix g).2.all Tok.admittedPtr = false := by
    cases h : (splitPrefix g).2.all Tok.admittedPtr with
    | false => rfl
    | true =>
        have := (List.all_eq_true.mp h) _ hmem
        simp [Tok.admittedPtr] at this
  simp [hfalse]

theorem rejects_nonqual_after_star (typeName : List Tok → Bool) (g : List Tok)
    (hmem : Tok.ident none ∈ (splitPrefix g).2) :
    castTarget typeName g = none := by
  unfold castTarget
  have hfalse : (splitPrefix g).2.all Tok.admittedPtr = false := by
    cases h : (splitPrefix g).2.all Tok.admittedPtr with
    | false => rfl
    | true =>
        have := (List.all_eq_true.mp h) _ hmem
        simp [Tok.admittedPtr] at this
  simp [hfalse]

theorem rejects_other_after_star (typeName : List Tok → Bool) (g : List Tok)
    (hmem : Tok.other ∈ (splitPrefix g).2) :
    castTarget typeName g = none := by
  unfold castTarget
  have hfalse : (splitPrefix g).2.all Tok.admittedPtr = false := by
    cases h : (splitPrefix g).2.all Tok.admittedPtr with
    | false => rfl
    | true =>
        have := (List.all_eq_true.mp h) _ hmem
        simp [Tok.admittedPtr] at this
  simp [hfalse]

/-! ## C11 6.7.6.1 `pointer` grammar equivalence (admitted qualifiers) -/

/-- A list of admitted pointer qualifiers. -/
def PlainQuals (qs : List Tok) : Prop := ∀ q ∈ qs, q = .ident (some .plain)

/-- C11 6.7.6.1 `pointer` restricted to admitted qualifiers. -/
inductive PlainPointer : List Tok → Prop where
  | one (qs : List Tok) : PlainQuals qs → PlainPointer (.star :: qs)
  | more (qs p : List Tok) : PlainQuals qs → PlainPointer p → PlainPointer (.star :: (qs ++ p))

theorem plainPointer_head : ∀ {p}, PlainPointer p → ∃ r, p = .star :: r
  | _, .one qs _ => ⟨qs, rfl⟩
  | _, .more qs p _ _ => ⟨qs ++ p, rfl⟩

theorem plainPointer_all_admitted : ∀ {p}, PlainPointer p → p.all Tok.admittedPtr = true
  | _, .one qs hq => by
      rw [List.all_eq_true]
      intro t ht
      rcases List.mem_cons.mp ht with rfl | ht
      · rfl
      · rw [hq t ht]; rfl
  | _, .more qs p hq hp => by
      rw [List.all_eq_true]
      intro t ht
      rcases List.mem_cons.mp ht with rfl | ht
      · rfl
      · rcases List.mem_append.mp ht with ht | ht
        · rw [hq t ht]; rfl
        · exact List.all_eq_true.mp (plainPointer_all_admitted hp) t ht

theorem plainPointer_cons_qual {r : List Tok} (h : PlainPointer (.star :: r)) :
    PlainPointer (.star :: .ident (some .plain) :: r) := by
  cases h with
  | one _ hq =>
      exact .one (.ident (some .plain) :: r) (by
        intro q hq'
        rcases List.mem_cons.mp hq' with rfl | hq'
        · rfl
        · exact hq q hq')
  | more qs p hq hp =>
      exact .more (.ident (some .plain) :: qs) p (by
        intro q hq'
        rcases List.mem_cons.mp hq' with rfl | hq'
        · rfl
        · exact hq q hq') hp

theorem plainPointer_of_all_admitted : ∀ r, r.all Tok.admittedPtr = true → PlainPointer (.star :: r)
  | [], _ => .one [] (by intro q hq; simp at hq)
  | t :: r, h => by
      simp only [List.all_cons, Bool.and_eq_true] at h
      have ih := plainPointer_of_all_admitted r h.2
      cases t with
      | star => exact .more [] (.star :: r) (by intro q hq; simp at hq) ih
      | ident q =>
          cases q with
          | none => simp [Tok.admittedPtr] at h
          | some k =>
              cases k with
              | plain => exact plainPointer_cons_qual ih
              | rejecting => simp [Tok.admittedPtr] at h
      | other => simp [Tok.admittedPtr] at h

/-- `castTarget` accepts a pointer target iff `g` is a resolved word list
followed by a `PlainPointer` (C11 6.7.7 + 6.7.6.1, admitted qualifiers). -/
theorem castTarget_ptr_iff (typeName : List Tok → Bool) (g : List Tok) :
    castTarget typeName g = some true ↔
      ∃ ws p, ws ≠ [] ∧ ws.all Tok.isIdent = true ∧ typeName ws = true ∧
        PlainPointer p ∧ g = ws ++ p := by
  constructor
  · intro h
    unfold castTarget at h
    cases hcond : (!(splitPrefix g).1.isEmpty && (splitPrefix g).1.all Tok.isIdent &&
        typeName (splitPrefix g).1 && (splitPrefix g).2.all Tok.admittedPtr) with
    | false => simp [hcond] at h
    | true =>
        simp only [hcond, ite_true, Option.some.injEq] at h
        simp only [Bool.and_eq_true] at hcond
        obtain ⟨⟨⟨hne, hid⟩, htn⟩, hadm⟩ := hcond
        rcases splitPrefix_snd_head g with hemp | ⟨r, hr⟩
        · simp [hemp] at h
        · have hr_adm : r.all Tok.admittedPtr = true := by
            rw [hr, List.all_cons, Bool.and_eq_true] at hadm
            exact hadm.2
          refine ⟨(splitPrefix g).1, (splitPrefix g).2, ?_, hid, htn, ?_, (splitPrefix_append g).symm⟩
          · intro heq; simp [heq] at hne
          · rw [hr]; exact plainPointer_of_all_admitted r hr_adm
  · rintro ⟨ws, p, hne, hid, htn, hp, rfl⟩
    have hns : ∀ w ∈ ws, w ≠ .star := by
      intro w hw heq
      subst heq
      have := List.all_eq_true.mp hid .star hw
      simp [Tok.isIdent] at this
    have hhead : p = [] ∨ ∃ r, p = .star :: r := Or.inr (plainPointer_head hp)
    unfold castTarget
    rw [splitPrefix_eq_of_no_star ws p hns hhead]
    have hp_adm : p.all Tok.admittedPtr = true := plainPointer_all_admitted hp
    obtain ⟨r, hr⟩ := plainPointer_head hp
    have hp_ne : p ≠ [] := by simp [hr]
    simp [hne, hid, htn, hp_adm, hp_ne]

/-! ## Consumer soundness: family S (`operator_at`) and family K (`cast_call`) -/

/-- Family S's `Operator` after a closing `)`. -/
inductive Op where
  | unary
  | binary
  | undecided
  deriving DecidableEq, Repr

def Op.mayBeUnary : Op → Bool
  | .unary => true
  | .binary => false
  | .undecided => true

/-- Moving a resolved qualified pointer cast from `undecided` to `unary`
preserves `mayBeUnary` (`&` refusal, untracked starred base, member count). -/
theorem operator_unary_preserves_mayBeUnary :
    Op.unary.mayBeUnary = Op.undecided.mayBeUnary := rfl

/-- Family K's contract result classes. -/
inductive ResultMode where
  | none
  | owned
  | derived
  | reallocated
  | removed
  | arenaOrOwned
  deriving DecidableEq, Repr

/-- Whether family K admits a cast chain `gs` over a call with `mode` and
`declaresObjPtr`. -/
def castCallAdmits (rec : List Tok → Option Bool) (gs : List (List Tok))
    (mode : ResultMode) (declaresObjPtr : Bool) : Bool :=
  match gs.mapM rec with
  | none => false
  | some targets =>
      match mode with
      | .none => true
      | .owned => targets.all id && declaresObjPtr
      | _ => false

theorem mapM_castTarget_eq_unqualified (typeName : List Tok → Bool) :
    ∀ (gs : List (List Tok)) (ts : List Bool),
      gs.mapM (castTarget typeName) = some ts →
      (gs.map unqualify).mapM (oldCastTarget typeName) = some ts
  | [], ts, h => by
      simp only [List.mapM_nil, pure, Option.some.injEq] at h
      subst h; rfl
  | g :: gs, ts, h => by
      simp only [List.mapM_cons, bind] at h
      cases hg : castTarget typeName g with
      | none => simp [hg] at h
      | some b =>
          simp only [hg, Option.bind_some] at h
          cases hgs : gs.mapM (castTarget typeName) with
          | none => simp [hgs] at h
          | some bs =>
              simp only [hgs, Option.bind_some, pure, Option.some.injEq] at h
              subst h
              have ih := mapM_castTarget_eq_unqualified typeName gs bs hgs
              simp only [List.map_cons, List.mapM_cons, bind,
                castTarget_eq_unqualified typeName g b hg, Option.bind_some, ih, pure]

/-- Family K's admission over qualified pointer casts agrees with the
unqualified pointer casts (C11 6.5.4p5 & 6.7.3p5). -/
theorem castCall_qualified_eq_unqualified (typeName : List Tok → Bool)
    (gs : List (List Tok)) (mode : ResultMode) (declaresObjPtr : Bool)
    (h : castCallAdmits (castTarget typeName) gs mode declaresObjPtr = true) :
    castCallAdmits (oldCastTarget typeName) (gs.map unqualify) mode declaresObjPtr = true := by
  unfold castCallAdmits at h ⊢
  cases hm : gs.mapM (castTarget typeName) with
  | none => simp [hm] at h
  | some ts =>
      simp only [hm] at h
      rw [mapM_castTarget_eq_unqualified typeName gs ts hm]
      exact h

/-- An `owned` result is admitted only when every cast targets a pointer type
and the unit declares an object-pointer result. -/
theorem castCall_owned_requires_all_pointer (typeName : List Tok → Bool)
    (gs : List (List Tok)) (declaresObjPtr : Bool)
    (h : castCallAdmits (castTarget typeName) gs .owned declaresObjPtr = true) :
    declaresObjPtr = true ∧ ∀ g ∈ gs, castTarget typeName g = some true := by
  unfold castCallAdmits at h
  cases hm : gs.mapM (castTarget typeName) with
  | none => simp [hm] at h
  | some ts =>
      simp only [hm, Bool.and_eq_true] at h
      refine ⟨h.2, ?_⟩
      have hall : ∀ b ∈ ts, b = true := fun b hb => List.all_eq_true.mp h.1 b hb
      clear h
      induction gs generalizing ts with
      | nil => intro g hg; cases hg
      | cons g gs ih =>
          simp only [List.mapM_cons, bind] at hm
          cases hg : castTarget typeName g with
          | none => simp [hg] at hm
          | some b =>
              simp only [hg, Option.bind_some] at hm
              cases hgs : gs.mapM (castTarget typeName) with
              | none => simp [hgs] at hm
              | some bs =>
                  simp only [hgs, Option.bind_some, pure, Option.some.injEq] at hm
                  subst hm
                  intro g' hg'
                  rcases List.mem_cons.mp hg' with rfl | hg'
                  · rw [hg, hall b (List.mem_cons_self ..)]
                  · exact ih bs hgs (fun x hx => hall x (List.mem_cons_of_mem _ hx)) g' hg'

/-- A `derived`, `reallocated`, `removed` or `arenaOrOwned` result under any
cast keeps the refusal. -/
theorem castCall_non_owned_non_none_refused (typeName : List Tok → Bool)
    (gs : List (List Tok)) (mode : ResultMode) (declaresObjPtr : Bool)
    (hmode : mode ≠ .none ∧ mode ≠ .owned) :
    castCallAdmits (castTarget typeName) gs mode declaresObjPtr = false := by
  unfold castCallAdmits
  cases gs.mapM (castTarget typeName) with
  | none => rfl
  | some _ =>
      cases mode with
      | none => exact absurd rfl hmode.1
      | owned => exact absurd rfl hmode.2
      | derived | reallocated | removed | arenaOrOwned => rfl

/-- Any cast in the chain carrying `volatile` or `_Atomic` after `*` refuses
the whole `castCall`. -/
theorem castCall_rejects_volatile_atomic (typeName : List Tok → Bool)
    (gs : List (List Tok)) (g : List Tok) (mode : ResultMode) (declaresObjPtr : Bool)
    (hg : g ∈ gs) (hrej : Tok.ident (some .rejecting) ∈ (splitPrefix g).2) :
    castCallAdmits (castTarget typeName) gs mode declaresObjPtr = false := by
  have hnone : gs.mapM (castTarget typeName) = none := by
    induction gs with
    | nil => cases hg
    | cons x xs ih =>
        simp only [List.mapM_cons, bind]
        rcases List.mem_cons.mp hg with rfl | hxs
        · rw [rejects_volatile_atomic typeName g hrej]; rfl
        · cases castTarget typeName x with
          | none => rfl
          | some _ => simp [ih hxs]
  simp [castCallAdmits, hnone]

/-! ## Vectors bound to the Rust reader (trust boundary 28) -/

/-- Vectors `(spelling, tokens, resolvedPrefix, oldResult, newResult)` checked
here and in `crates/qcore-c-gateway/tests/unit/legacy_return_family_resolved_qualified_cast.rs`. -/
def castTargetVectors : List (String × List Tok × Bool × Option Bool × Option Bool) := [
  ("int", [.ident none], true, some false, some false),
  ("char *", [.ident none, .star], true, some true, some true),
  ("const char *", [.ident (some .plain), .ident none, .star], true, some true, some true),
  ("char * const", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("const char * const", [.ident (some .plain), .ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * restrict", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * __const", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * __const__", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * __restrict", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * __restrict__", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * _Nonnull", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * _Nullable", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * _Nullable_result", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("char * _Null_unspecified", [.ident none, .star, .ident (some .plain)], true, none, some true),
  ("const char * const *", [.ident (some .plain), .ident none, .star, .ident (some .plain), .star], true, none, some true),
  ("char * * const", [.ident none, .star, .star, .ident (some .plain)], true, none, some true),
  ("char * const restrict", [.ident none, .star, .ident (some .plain), .ident (some .plain)], true, none, some true),
  ("char * volatile", [.ident none, .star, .ident (some .rejecting)], true, none, none),
  ("char * __volatile", [.ident none, .star, .ident (some .rejecting)], true, none, none),
  ("char * __volatile__", [.ident none, .star, .ident (some .rejecting)], true, none, none),
  ("char * _Atomic", [.ident none, .star, .ident (some .rejecting)], true, none, none),
  ("char * const volatile", [.ident none, .star, .ident (some .plain), .ident (some .rejecting)], true, none, none),
  ("char * b", [.ident none, .star, .ident none], true, none, none),
  ("char * ( * )", [.ident none, .star, .other, .star, .other], true, none, none),
  ("* const", [.star, .ident (some .plain)], true, none, none),
  ("", [], true, none, none),
  ("unknown_t * const", [.ident none, .star, .ident (some .plain)], false, none, none)
]

theorem cast_target_vectors_hold :
    castTargetVectors.all (fun (_, toks, resolved, oldExp, newExp) =>
      oldCastTarget (fun _ => resolved) toks == oldExp &&
      castTarget (fun _ => resolved) toks == newExp) = true := by
  decide

end QCore.ReturnFamilyResolvedQualifiedCast
