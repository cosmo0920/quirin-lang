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

import QCore.TypeGroupNestedDeclarator
import QCore.ReturnFamilyUntrackedDerefCast

/-!
# Type words and conditional cast arms of a nested declarator group (card CAST-TYPE-WORD-NESTED-DECLARATOR)

FQ-29 (rule 74ua, `QCore.TypeGroupNestedDeclarator`) extended
`cast_semantics::type_group_open` to read nested abstract declarator groups
such as `( T * ( * ) [ 4 ] )` and `( T * ( * const ) [ 4 ] )`. However,
rule 74r's `cast_type_word` only recognised flat groups of names and `*`s,
so the words inside a nested declarator group (`T`, `long`, `const`) were
read as roots of family S's expression, and rule 74x's `arm_roots` kept
nested cast arms refused (`!nested_group`).

This module proves the soundness of both discharges, sharing
`QCore.TypeGroupNestedDeclarator`'s single parser (never a second detector):

1. **Nested type-word tracking (`nestedTypeWordAt`).**
   `specsHit`, `afterStarsHit`, `pointerHit` and `declaratorHit` run the
   exact same parser as `specs`, `afterStars`, `pointer` and `declarator`
   (`specsHit_fst`, `afterStarsHit_fst`, `pointerHit_fst`, `declaratorHit_fst`)
   while recording whether a given token offset `target` is consumed as a
   specifier word, pointer qualifier, `_Atomic`, `typeof` or attribute
   keyword. Expression regions skipped by `closeGroup` (`[ … ]` array
   dimensions, `typeof ( … )` operands, `__attribute__ ( ( … ) )` arguments,
   and `( … )` parameter suffixes) are never marked.
   * `nestedTypeWordAt_implies_accepts`: every marked position lies inside a
     non-flat group that `accepts` reads as a type.
   * `flat_has_no_nestedTypeWord`: flat groups are untouched.
   * `rejected_group_has_no_nestedTypeWord`: expression-shaped groups
     (`( f ( x ) )`, `( a [ 0 ] )`, `( a * ( b ) )`) never mark any word.
   * `vla_and_expr_operands_are_not_type_words`: witnesses that `p` in
     `( T * ( * ) [ * p ] )`, `p` in `( __typeof__ ( p ) )` and `n` in
     `( long * __attribute__ ( ( aligned ( n ) ) ) )` are NOT type words
     (fail-closed for evaluated VLA dimensions and operands).
   * `typeWord_skip_preserves_value_roots`: skipping positions marked by
     `nestedTypeWordAt` preserves every genuine value root's base and
     may-bind refusal.
2. **Rule 74x's cast arm through a nested group (`armCastNested`).**
   `armCastNested g operand := armCast accepts g operand` reads through any
   group `accepts` accepts (both flat and nested).
   * `armCastNested_preserves_flat`: flat groups keep rule 74u's exact
     reading.
   * `armCastNested_refuses_unclassified_operand`: an unclassifiable operand
     under a nested cast still refuses (`none`).
   * `armCastNested_refuses_non_type_group`: a group `accepts` rejects
     (including every expression-shaped group) still refuses (`none`).
   * `armCastNested_preserves_operand_roots`: when `accepts g = true` and
     the operand classifies to `some roots`, all operand roots are
     preserved as bases of the conditional access.

## What this is not

A model of C's full expression grammar or the flow check. Token classes and
the enclosing-parenthesis scan in `cast_semantics::nested_type_word` are
trust boundary 28's, pinned by the Rust unit and end-to-end suites.
-/

namespace QCore.CastTypeWordNestedDeclarator

open QCore.TypeGroupNestedDeclarator

/-! ## Shared parser with type-word offset tracking -/

/-- `after_pointer`'s loop with type-word offset tracking. -/
def afterStarsHit (fuel groupLen target : Nat) (l : List NTok) (hit : Bool) :
    List NTok × Bool :=
  match fuel, l with
  | 0, l => (l, hit)
  | n + 1, .star :: r => afterStarsHit n groupLen target r hit
  | n + 1, .qual :: r =>
      let pos := groupLen - (r.length + 1)
      afterStarsHit n groupLen target r (hit || pos == target)
  | n + 1, .atomic :: r =>
      let pos := groupLen - (r.length + 1)
      afterStarsHit n groupLen target r (hit || pos == target)
  | n + 1, .attr :: r =>
      match attrGroup n r with
      | some rest =>
          let pos := groupLen - (r.length + 1)
          afterStarsHit n groupLen target rest (hit || pos == target)
      | none => (.attr :: r, hit)
  | _ + 1, l => (l, hit)
termination_by structural fuel

/-- `after_pointer` with type-word offset tracking. -/
def pointerHit (n groupLen target : Nat) (l : List NTok) (hit : Bool) : List NTok × Bool :=
  match l with
  | .star :: r => afterStarsHit n groupLen target r hit
  | l => (l, hit)

/-- `after_declarator` with type-word offset tracking. Tokens inside `[ … ]`
and `( … )` suffixes are skipped by `closeGroup` / `suffixes` and never set
`hit`. -/
def declaratorHit (fuel groupLen target : Nat) (l : List NTok) (hit : Bool) :
    Option (List NTok × Bool) :=
  match fuel, l with
  | 0, _ => none
  | n + 1, l =>
      let pointered := match l with
        | .star :: _ => true
        | _ => false
      let (afterPtr, hit1) := pointerHit n groupLen target l hit
      match afterPtr with
      | .lpar :: .rpar :: _ => none
      | .lpar :: inner =>
          match declaratorHit n groupLen target inner hit1 with
          | some (.rpar :: rest, hit2) =>
              (suffixes n rest).map (fun r => (r, hit2))
          | _ => none
      | .lbrack :: inner =>
          if pointered then
            ((closeGroup n [false] inner).bind (suffixes n)).map (fun r => (r, hit1))
          else some (.lbrack :: inner, hit1)
      | rest => some (rest, hit1)
termination_by structural fuel

/-- `after_specifiers` with type-word offset tracking. Tokens inside
`typeof ( … )` and `__attribute__ ( ( … ) )` are skipped by `closeGroup` /
`attrGroup` and never set `hit`. -/
def specsHit (fuel groupLen target : Nat) (l : List NTok) (hit : Bool) :
    Option (List NTok × Bool) :=
  match fuel, l with
  | 0, _ => none
  | n + 1, .atomic :: .lpar :: r =>
      let pos := groupLen - (r.length + 2)
      let hit1 := hit || pos == target
      match r with
      | t :: _ =>
          if isWord t then
            match specsHit n groupLen target r hit1 with
            | some (rs, hit2) =>
                match declaratorHit n groupLen target rs hit2 with
                | some (.rpar :: rest, hit3) => specsHit n groupLen target rest hit3
                | _ => none
            | none => none
          else none
      | [] => none
  | _ + 1, .typeof :: .lpar :: .rpar :: _ => none
  | n + 1, .typeof :: .lpar :: r =>
      let pos := groupLen - (r.length + 2)
      let hit1 := hit || pos == target
      (closeGroup n [true] r).bind (fun rest => specsHit n groupLen target rest hit1)
  | n + 1, .attr :: r =>
      let pos := groupLen - (r.length + 1)
      let hit1 := hit || pos == target
      (attrGroup n r).bind (fun rest => specsHit n groupLen target rest hit1)
  | n + 1, t :: r =>
      if isWord t then
        let pos := groupLen - (r.length + 1)
        specsHit n groupLen target r (hit || pos == target)
      else some (t :: r, hit)
  | _ + 1, [] => some ([], hit)
termination_by structural fuel

/-- Whether offset `target` in `g` is a type-word position of a non-flat
group accepted by `nested`. -/
def nestedTypeWordAt (g : List NTok) (target : Nat) : Bool :=
  if flat g then false
  else
    match g with
    | t :: _ =>
        isWord t &&
          (match specsHit (g.length + 1) g.length target g false with
           | some (rs, hit1) =>
               match declaratorHit (g.length + 1) g.length target rs hit1 with
               | some ([], hit2) => hit2
               | _ => false
           | none => false)
    | [] => false

/-! ## Exact agreement with `QCore.TypeGroupNestedDeclarator` (single detector) -/

theorem afterStarsHit_fst (fuel groupLen target : Nat) :
    ∀ l hit, (afterStarsHit fuel groupLen target l hit).1 = afterStars fuel l := by
  induction fuel with
  | zero => intro l hit; rfl
  | succ n ih =>
      intro l hit
      match l with
      | [] => rfl
      | .star :: r => simpa [afterStarsHit, afterStars] using ih r hit
      | .qual :: r => simpa [afterStarsHit, afterStars] using ih r _
      | .atomic :: r => simpa [afterStarsHit, afterStars] using ih r _
      | .attr :: r =>
          simp only [afterStarsHit, afterStars]
          cases attrGroup n r with
          | none => rfl
          | some rest => simpa using ih rest _
      | .plain :: r => rfl
      | .typeof :: r => rfl
      | .lpar :: r => rfl
      | .rpar :: r => rfl
      | .lbrack :: r => rfl
      | .rbrack :: r => rfl
      | .brace :: r => rfl
      | .other :: r => rfl

theorem pointerHit_fst (n groupLen target : Nat) (l : List NTok) (hit : Bool) :
    (pointerHit n groupLen target l hit).1 = pointer n l := by
  cases l with
  | nil => rfl
  | cons t r =>
      cases t <;> simp [pointerHit, pointer, afterStarsHit_fst]

private theorem map_fst_pair {α β : Type} (o : Option α) (b : β) :
    (o.map (fun a => (a, b))).map Prod.fst = o := by
  cases o <;> rfl

theorem declaratorHit_fst (fuel groupLen target : Nat) :
    ∀ l hit, (declaratorHit fuel groupLen target l hit).map Prod.fst = declarator fuel l := by
  induction fuel with
  | zero => intro l hit; rfl
  | succ n ih =>
      intro l hit
      simp only [declaratorHit, declarator]
      have hptr := pointerHit_fst n groupLen target l hit
      cases hp : pointerHit n groupLen target l hit with
      | mk afterPtr hit1 =>
          simp only [hp] at hptr
          rw [← hptr]
          match afterPtr with
          | .lpar :: .rpar :: _ => rfl
          | .lpar :: [] =>
              simp only []
              have hd := ih [] hit1
              cases hdh : declaratorHit n groupLen target [] hit1 with
              | none =>
                  simp only [hdh, Option.map_none] at hd
                  simp [← hd]
              | some p =>
                  cases p with
                  | mk r2 h2 =>
                      simp only [hdh, Option.map_some] at hd
                      simp only [← hd]
                      cases r2 with
                      | nil => rfl
                      | cons t rest =>
                          cases t <;> try rfl
                          exact map_fst_pair (suffixes n rest) h2
          | .lpar :: (u :: us) =>
              have hd := ih (u :: us) hit1
              cases hdh : declaratorHit n groupLen target (u :: us) hit1 with
              | none =>
                  cases u <;> try rfl
                  all_goals (simp only [hdh, Option.map_none] at hd; simp [hdh, ← hd])
              | some p =>
                  cases p with
                  | mk r2 h2 =>
                      cases u <;> try rfl
                      all_goals
                        (simp only [hdh, Option.map_some] at hd
                         simp only [hdh, ← hd]
                         cases r2 with
                         | nil => rfl
                         | cons t rest =>
                             cases t <;> try rfl
                             exact map_fst_pair (suffixes n rest) h2)
          | .lbrack :: inner =>
              cases l with
              | nil => rfl
              | cons t _ =>
                  cases t <;> try rfl
                  exact map_fst_pair ((closeGroup n [false] inner).bind (suffixes n)) hit1
          | [] => rfl
          | .plain :: _ => rfl
          | .qual :: _ => rfl
          | .atomic :: _ => rfl
          | .typeof :: _ => rfl
          | .attr :: _ => rfl
          | .star :: _ => rfl
          | .rpar :: _ => rfl
          | .rbrack :: _ => rfl
          | .brace :: _ => rfl
          | .other :: _ => rfl

private theorem specsHit_atomic_lpar {n groupLen target : Nat}
    (ih : ∀ l hit, (specsHit n groupLen target l hit).map Prod.fst = specs n l)
    (r : List NTok) (hit : Bool) :
    (specsHit (n + 1) groupLen target (.atomic :: .lpar :: r) hit).map Prod.fst =
      specs (n + 1) (.atomic :: .lpar :: r) := by
  simp only [specsHit, specs]
  cases r with
  | nil => rfl
  | cons t rs =>
      cases ht : isWord t with
      | false => simp [ht]
      | true =>
          simp only [ht, ite_true]
          have hs := ih (t :: rs) (hit || groupLen - ((t :: rs).length + 2) == target)
          cases hsh : specsHit n groupLen target (t :: rs)
              (hit || groupLen - ((t :: rs).length + 2) == target) with
          | none =>
              simp only [hsh, Option.map_none] at hs
              simp [← hs]
          | some p =>
              cases p with
              | mk rs1 hit2 =>
                  simp only [hsh, Option.map_some] at hs
                  simp only [← hs]
                  have hd := declaratorHit_fst n groupLen target rs1 hit2
                  cases hdh : declaratorHit n groupLen target rs1 hit2 with
                  | none =>
                      simp only [hdh, Option.map_none] at hd
                      simp [← hd]
                  | some q =>
                      cases q with
                      | mk rs2 hit3 =>
                          simp only [hdh, Option.map_some] at hd
                          simp only [← hd]
                          cases rs2 with
                          | nil => rfl
                          | cons u rest =>
                              cases u with
                              | rpar => exact ih rest hit3
                              | _ => rfl

theorem specsHit_fst (fuel groupLen target : Nat) :
    ∀ l hit, (specsHit fuel groupLen target l hit).map Prod.fst = specs fuel l := by
  induction fuel with
  | zero => intro l hit; rfl
  | succ n ih =>
      intro l hit
      match l with
      | [] => rfl
      | .atomic :: .lpar :: r => exact specsHit_atomic_lpar ih r hit
      | .typeof :: .lpar :: .rpar :: _ => rfl
      | .typeof :: .lpar :: [] =>
          simp only [specsHit, specs]
          cases closeGroup n [true] [] with
          | none => rfl
          | some rest => exact ih rest _
      | .typeof :: .lpar :: (u :: us) =>
          cases u with
          | rpar => rfl
          | _ =>
              simp only [specsHit, specs]
              cases closeGroup n [true] (_ :: us) with
              | none => rfl
              | some rest => exact ih rest _
      | .attr :: r =>
          simp only [specsHit, specs]
          cases attrGroup n r with
          | none => rfl
          | some rest => exact ih rest _
      | .atomic :: [] =>
          simp only [specsHit, specs, isWord, ite_true]
          exact ih [] _
      | .atomic :: (u :: us) =>
          cases u with
          | lpar => exact specsHit_atomic_lpar ih us hit
          | _ =>
              simp only [specsHit, specs, isWord, ite_true]
              exact ih (_ :: us) _
      | .typeof :: [] =>
          simp only [specsHit, specs, isWord, ite_true]
          exact ih [] _
      | .typeof :: (u :: us) =>
          cases u with
          | lpar =>
              cases us with
              | nil =>
                  simp only [specsHit, specs]
                  cases closeGroup n [true] [] with
                  | none => rfl
                  | some rest => exact ih rest _
              | cons v vs =>
                  cases v with
                  | rpar => rfl
                  | _ =>
                      simp only [specsHit, specs]
                      cases closeGroup n [true] (_ :: vs) with
                      | none => rfl
                      | some rest => exact ih rest _
          | _ =>
              simp only [specsHit, specs, isWord, ite_true]
              exact ih (_ :: us) _
      | .plain :: r =>
          simp only [specsHit, specs, isWord, ite_true]
          exact ih r _
      | .qual :: r =>
          simp only [specsHit, specs, isWord, ite_true]
          exact ih r _
      | .star :: r => rfl
      | .lpar :: r => rfl
      | .rpar :: r => rfl
      | .lbrack :: r => rfl
      | .rbrack :: r => rfl
      | .brace :: r => rfl
      | .other :: r => rfl

/-- Any position marked by `nestedTypeWordAt` lies in a non-flat group that
`accepts` reads as a type. -/
theorem nestedTypeWordAt_implies_accepts (g : List NTok) (target : Nat)
    (h : nestedTypeWordAt g target = true) :
    flat g = false ∧ nested g = true ∧ accepts g = true := by
  unfold nestedTypeWordAt at h
  cases hf : flat g with
  | true => simp [hf] at h
  | false =>
      simp only [hf, Bool.false_eq_true, ite_false] at h
      cases g with
      | nil => simp at h
      | cons t r =>
          simp only [Bool.and_eq_true] at h
          obtain ⟨hw, hparse⟩ := h
          have hs := specsHit_fst ((t :: r).length + 1) (t :: r).length target (t :: r) false
          simp only [List.length_cons] at hparse hs
          cases hsh : specsHit (r.length + 1 + 1) (r.length + 1) target (t :: r) false with
          | none => simp [hsh] at hparse
          | some p =>
              cases p with
              | mk rs hit1 =>
                  simp only [hsh, Option.map_some] at hparse hs
                  have hd := declaratorHit_fst ((t :: r).length + 1) (t :: r).length target rs hit1
                  simp only [List.length_cons] at hd
                  cases hdh : declaratorHit (r.length + 1 + 1) (r.length + 1) target rs hit1 with
                  | none => simp [hdh] at hparse
                  | some q =>
                      cases q with
                      | mk rem hit2 =>
                          simp only [hdh, Option.map_some] at hparse hd
                          cases rem with
                          | cons _ _ => simp at hparse
                          | nil =>
                              have hnested : nested (t :: r) = true := by
                                unfold nested
                                simp only [List.length_cons, hw, Bool.true_and]
                                rw [← hs, Option.bind_some, ← hd]
                              exact ⟨rfl, hnested, by simp [accepts, hf, hnested]⟩

/-- Flat groups never have any nested type word (rule 74u's flat groups keep
their existing reading). -/
theorem flat_has_no_nestedTypeWord (g : List NTok) (target : Nat) (hf : flat g = true) :
    nestedTypeWordAt g target = false := by
  simp [nestedTypeWordAt, hf]

/-- A group that `accepts` rejects (such as `( f ( x ) )`, `( a [ 0 ] )` or
`( a * ( b ) )`) never has any nested type word. -/
theorem rejected_group_has_no_nestedTypeWord (g : List NTok) (target : Nat)
    (hr : accepts g = false) : nestedTypeWordAt g target = false := by
  cases h : nestedTypeWordAt g target with
  | false => rfl
  | true =>
      have ⟨_, _, ha⟩ := nestedTypeWordAt_implies_accepts g target h
      simp [hr] at ha

/-! ## Concrete witnesses (positive and fail-closed negative) -/

/-- `T` (offset 0) in `T * ( * ) [ 4 ]`, `T` (offset 0) and `const` (offset 4)
in `T * ( * const ) [ 4 ]`, and `long` (offset 2) in `_Atomic ( long ) *`
are nested type words. -/
theorem nested_declarator_words_are_marked :
    nestedTypeWordAt [.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack] 0 = true ∧
      nestedTypeWordAt [.plain, .star, .lpar, .star, .qual, .rpar, .lbrack, .other, .rbrack] 0 = true ∧
      nestedTypeWordAt [.plain, .star, .lpar, .star, .qual, .rpar, .lbrack, .other, .rbrack] 4 = true ∧
      nestedTypeWordAt [.atomic, .lpar, .plain, .rpar, .star] 2 = true := by
  decide

/-- Fail-closed negative witnesses: expression operands inside `[ * p ]`,
`typeof ( p )`, `__attribute__ ( ( aligned ( n ) ) )`, and expression-shaped
groups `( f ( x ) )`, `( a [ 0 ] )`, `( a * ( b ) )` are NEVER marked as
nested type words. -/
theorem vla_and_expr_operands_are_not_type_words :
    -- `p` at offset 7 in `T * ( * ) [ * p ]` (VLA dimension expression)
    nestedTypeWordAt [.plain, .star, .lpar, .star, .rpar, .lbrack, .star, .plain, .rbrack] 7 = false ∧
      -- `p` at offset 2 in `__typeof__ ( p )`
      nestedTypeWordAt [.typeof, .lpar, .plain, .rpar] 2 = false ∧
      -- `n` at offset 7 in `long * __attribute__ ( ( aligned ( n ) ) )`
      nestedTypeWordAt
        [.plain, .star, .attr, .lpar, .lpar, .plain, .lpar, .plain, .rpar, .rpar, .rpar] 7 = false ∧
      -- `x` in `f ( x )`, `a` in `a [ 0 ]`, `b` in `a * ( b )`
      nestedTypeWordAt [.plain, .lpar, .plain, .rpar] 2 = false ∧
      nestedTypeWordAt [.plain, .lbrack, .other, .rbrack] 0 = false ∧
      nestedTypeWordAt [.plain, .star, .lpar, .plain, .rpar] 3 = false := by
  decide

/-! ## Soundness of skipping nested type words in family S -/

/-- A token scanned by `scalar_read` is either a type word inside a nested
declarator type name (never an evaluated C expression root) or a genuine
expression root with its base / may-bind obligation. -/
inductive TokRole where
  | typeWord
  | valueRoot
  deriving DecidableEq, Repr

/-- Skipping positions where `isNestedTypeWord` holds preserves every
`valueRoot` whenever `isNestedTypeWord` never marks a `valueRoot`. -/
theorem typeWord_skip_preserves_value_roots {α : Type}
    (isNestedTypeWord : α → Bool) (role : α → TokRole)
    (hsound : ∀ x, role x = .valueRoot → isNestedTypeWord x = false)
    (xs : List α) (x : α) (hx : x ∈ xs) (hr : role x = .valueRoot) :
    x ∈ xs.filter (fun y => !isNestedTypeWord y) := by
  rw [List.mem_filter]
  exact ⟨hx, by simp [hsound x hr]⟩

/-- `* * ( T * ( * const ) [ 4 ] ) p`: `T` (0) and `const` (4) are skipped as
nested type words while `p` remains a starred base. -/
theorem deref_through_nested_keeps_operand_base :
    nestedTypeWordAt [.plain, .star, .lpar, .star, .qual, .rpar, .lbrack, .other, .rbrack] 0 = true ∧
      nestedTypeWordAt [.plain, .star, .lpar, .star, .qual, .rpar, .lbrack, .other, .rbrack] 4 = true ∧
      through accepts
        [.close [.plain, .star, .lpar, .star, .qual, .rpar, .lbrack, .other, .rbrack],
          .star true] = true := by
  decide

/-! ## Soundness of rule 74x's cast arm through a nested group -/

/-- Rule 74x's cast arm now reads through any group `accepts` accepts (both
flat and nested abstract declarators). -/
def armCastNested (g : List NTok) (operand : Option (List Nat)) : Option (List Nat) :=
  armCast accepts g operand

/-- Flat groups keep rule 74u's exact cast-arm reading. -/
theorem armCastNested_preserves_flat (g : List NTok) (hf : flat g = true)
    (operand : Option (List Nat)) :
    armCastNested g operand = armCast oldAccepts g operand := by
  simp [armCastNested, armCast, flat_reads_as_before g hf]

/-- An unclassifiable operand under a nested cast arm still refuses. -/
theorem armCastNested_refuses_unclassified_operand (g : List NTok) :
    armCastNested g none = none := by
  simp [armCastNested, armCast]

/-- A group `accepts` rejects (including every expression-shaped group) still
refuses as a cast arm. -/
theorem armCastNested_refuses_non_type_group (g : List NTok) (hr : accepts g = false)
    (operand : Option (List Nat)) :
    armCastNested g operand = none := by
  simp [armCastNested, armCast, hr]

/-- When `accepts g = true` and the operand classifies to `some roots`,
reading through the cast arm preserves every operand root as a base. -/
theorem armCastNested_preserves_operand_roots (g : List NTok) (ha : accepts g = true)
    (roots : List Nat) :
    armCastNested g (some roots) = some roots := by
  simp [armCastNested, armCast, ha]

/-- Witness: `( T * ( * ) [ 4 ] ) p` in a conditional arm yields `[p]`, while
`( f ( x ) ) p` stays refused (`none`). -/
theorem armCastNested_witnesses :
    armCastNested [.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack] (some [12]) =
        some [12] ∧
      armCastNested [.plain, .lpar, .plain, .rpar] (some [5]) = none ∧
      armCastNested [.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack] none = none := by
  decide

end QCore.CastTypeWordNestedDeclarator
