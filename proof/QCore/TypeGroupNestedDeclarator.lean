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

import QCore.TypeGroupQualifiedPointer
import QCore.ReturnFamilyUntrackedMemberCast

/-!
# A nested abstract declarator is a type group (card TYPE-GROUP-NESTED-DECLARATOR, rule 74ua)

`cast_semantics::type_group_open` decides whether the parenthesised group
closing at a `)` is a type name, so that family S of `legacy_return_family`
reads through it. At the base (rule 74u, `QCore.TypeGroupQualifiedPointer`)
it took the nearest `(` and read words then `*`s with qualifiers, so a group
holding parentheses or brackets was never one: `( long * ( * ) [ 4 ] )`
found the inner `( * )`, which is no type name, and every reader stopped
there. `* * ( T * ( * ) [ 4 ] ) p` for an untracked `p` made no base of `p`
and `* ( T * ( * ) [ 4 ] ) q - > f` admitted a may-bind `q` with a count of
zero, the admitting direction rule 74u closed for qualifiers.

Rule 74ua takes the matching `(` and, for a group holding a parenthesis,
bracket or brace, reads C11 6.7.7's `specifier-qualifier-list
abstract-declarator_opt` (`nested`): `_Atomic ( type-name )`, a `typeof`
specifier and a GNU attribute among the specifiers, attributes among a
`*`'s qualifiers, and a direct abstract declarator whose head is a
parenthesised non-empty abstract declarator or, after a `pointer`, a
`[ … ]`, followed by balanced `[ … ]` and `( … )` suffixes. A group with none
of those tokens keeps rule 74u's reading exactly (`flat_reads_as_before`),
so every group the base read is read (`old_le_new`).

Every reader only refuses more through more groups:

* rule 12h(4)'s member count, rule 74m's starred count and rule 74r's
  starred base, as rule 74u proved them, restated over any token alphabet
  (`count_mono`, `through_mono`, `the_fix_only_refuses_more`);
* rule 74t's walk back through groups crosses more opening parentheses, and
  an access that followed fewer closing ones follows the same ones
  (`opened_mono`, `accessed_mono`, over rule 74t's `closeRun_stable`);
* rule 74w's, 74x's and 74y's widening walks: a group they cannot read ends
  the walk with no access (a `)` stands before the span), and past a group
  they read the span's follower is unchanged, so their result only rises in
  `none < base < refuse` (`walk_mono`);
* rule 74x's cast arm, the one reading through a group that admits more
  (an unread cast arm is unclassified and refuses), reads only through a
  flat group, so it reads exactly as at the base (`the_arm_reads_as_before`).

`nested_only_refuses_more` instantiates the first with the base and tip
recognisers.

## What this is not

A model of the token scan, of C's expression grammar or of the flow check.
Each token's class and each step a walk takes are the Rust reader's output
(trust boundary 28), bound by
`crates/qcore-c-gateway/tests/vectors/type_group_nested_declarator.vectors.json`.
That no group the parser accepts with a parenthesis or bracket is also a C
expression (its head is a keyword-led group, a `( * … )` or `( ( … ) )` that
holds no operand, or a `* [`) is argued in the report, not proved; no reader
relies on it, since each reader only refuses more through more groups and
rule 74x's arm keeps rule 74u's groups.
-/

namespace QCore.TypeGroupNestedDeclarator

open QCore.TypeGroupQualifiedPointer (Tok)

/-! ## Tokens -/

/-- One token inside a group's parentheses, as the Rust reader classes it. -/
inductive NTok where
  /-- An identifier no other class names. -/
  | plain
  /-- One of `POINTER_QUALIFIERS` other than `_Atomic`. -/
  | qual
  /-- `_Atomic`: a qualifier, or the `_Atomic ( T )` specifier. -/
  | atomic
  /-- One of `TYPEOF_SPECIFIERS`. -/
  | typeof
  /-- One of `ATTRIBUTE_KEYWORDS`. -/
  | attr
  /-- A `*`. -/
  | star
  /-- A `(`. -/
  | lpar
  /-- A `)`. -/
  | rpar
  /-- A `[`. -/
  | lbrack
  /-- A `]`. -/
  | rbrack
  /-- A `{` or `}`. -/
  | brace
  /-- Anything else. -/
  | other
  deriving DecidableEq, Repr

/-- An identifier of any class. -/
def isWord : NTok → Bool
  | .plain | .qual | .atomic | .typeof | .attr => true
  | _ => false

/-- Rule 74u's token class of a token. -/
def proj : NTok → Tok
  | .plain | .typeof | .attr => .ident false
  | .qual | .atomic => .ident true
  | .star => .star
  | _ => .other

/-- A group holding no parenthesis, bracket or brace. -/
def flat (g : List NTok) : Bool :=
  g.all fun t => match t with
    | .lpar | .rpar | .lbrack | .rbrack | .brace => false
    | _ => true

/-! ## The parser (`cast_semantics::nested_type_name`)

Each function reads a prefix and returns what follows it, as the Rust
functions of the same role do over slices. The first argument is fuel; the
vectors give each group its length plus one. -/

/-- `after_group`: the tokens after the closer matching the openers on the
stack (`true` a `(`, `false` a `[`); a brace, a mismatched closer or no
closer is `none`. -/
def closeGroup (fuel : Nat) (stack : List Bool) (l : List NTok) : Option (List NTok) :=
  match fuel, stack, l with
  | _, [], l => some l
  | 0, _ :: _, _ => none
  | _ + 1, _ :: _, [] => none
  | n + 1, s, .lpar :: r => closeGroup n (true :: s) r
  | n + 1, s, .lbrack :: r => closeGroup n (false :: s) r
  | n + 1, true :: s, .rpar :: r => closeGroup n s r
  | n + 1, false :: s, .rbrack :: r => closeGroup n s r
  | _ + 1, _, .rpar :: _ => none
  | _ + 1, _, .rbrack :: _ => none
  | _ + 1, _, .brace :: _ => none
  | n + 1, s, _ :: r => closeGroup n s r
termination_by structural fuel

/-- `after_attribute`: `( ( … ) )` after an attribute keyword. -/
def attrGroup (n : Nat) : List NTok → Option (List NTok)
  | .lpar :: .lpar :: r =>
      match closeGroup n [true] r with
      | some (.rpar :: rest) => some rest
      | _ => none
  | _ => none

/-- `after_pointer`'s loop after the first `*`: `*`s, qualifiers and
attributes. -/
def afterStars (fuel : Nat) (l : List NTok) : List NTok :=
  match fuel, l with
  | 0, l => l
  | n + 1, .star :: r => afterStars n r
  | n + 1, .qual :: r => afterStars n r
  | n + 1, .atomic :: r => afterStars n r
  | n + 1, .attr :: r =>
      match attrGroup n r with
      | some rest => afterStars n rest
      | none => .attr :: r
  | _ + 1, l => l
termination_by structural fuel

/-- `after_pointer`: C11 6.7.6.1's `pointer`, or nothing. -/
def pointer (n : Nat) : List NTok → List NTok
  | .star :: r => afterStars n r
  | l => l

/-- The suffix loop of `after_declarator`: balanced `( … )` and `[ … ]`. -/
def suffixes (fuel : Nat) (l : List NTok) : Option (List NTok) :=
  match fuel, l with
  | 0, _ => none
  | n + 1, .lpar :: r => (closeGroup n [true] r).bind (suffixes n)
  | n + 1, .lbrack :: r => (closeGroup n [false] r).bind (suffixes n)
  | _ + 1, l => some l
termination_by structural fuel

/-- `after_declarator`: C11 6.7.7's abstract declarator, possibly empty. The
head of the direct declarator is a parenthesised non-empty declarator, or a
`[ … ]` after a `pointer`. -/
def declarator (fuel : Nat) (l : List NTok) : Option (List NTok) :=
  match fuel, l with
  | 0, _ => none
  | n + 1, l =>
      let pointered := match l with
        | .star :: _ => true
        | _ => false
      match pointer n l with
      | .lpar :: .rpar :: _ => none
      | .lpar :: inner =>
          match declarator n inner with
          | some (.rpar :: rest) => suffixes n rest
          | _ => none
      | .lbrack :: inner =>
          if pointered then (closeGroup n [false] inner).bind (suffixes n)
          else some (.lbrack :: inner)
      | rest => some rest
termination_by structural fuel

/-- `after_specifiers`: words, `_Atomic ( type-name )`, a `typeof`
specifier over a non-empty balanced group, and an attribute. -/
def specs (fuel : Nat) (l : List NTok) : Option (List NTok) :=
  match fuel, l with
  | 0, _ => none
  | n + 1, .atomic :: .lpar :: r =>
      match r with
      | t :: _ =>
          if isWord t then
            match specs n r with
            | some rs =>
                match declarator n rs with
                | some (.rpar :: rest) => specs n rest
                | _ => none
            | none => none
          else none
      | [] => none
  | _ + 1, .typeof :: .lpar :: .rpar :: _ => none
  | n + 1, .typeof :: .lpar :: r => (closeGroup n [true] r).bind (specs n)
  | n + 1, .attr :: r => (attrGroup n r).bind (specs n)
  | n + 1, t :: r => if isWord t then specs n r else some (t :: r)
  | _ + 1, [] => some []
termination_by structural fuel

/-- `nested_type_name`: the specifiers then the declarator read the whole
group, whose first token is a word. -/
def nested (g : List NTok) : Bool :=
  match g with
  | t :: _ =>
      isWord t &&
        (match (specs (g.length + 1) g).bind (declarator (g.length + 1)) with
          | some [] => true
          | _ => false)
  | [] => false

/-! ## The recogniser -/

/-- Rule 74u's recogniser over this alphabet (the base). -/
def oldAccepts (g : List NTok) : Bool :=
  QCore.TypeGroupQualifiedPointer.accepts (g.map proj)

/-- Rule 74ua's `type_group`: rule 74u's reading for a flat group, the
parser's otherwise. -/
def accepts (g : List NTok) : Bool :=
  if flat g then oldAccepts g else nested g

theorem ptrs_no_other :
    ∀ l, QCore.TypeGroupQualifiedPointer.ptrs l = true → Tok.other ∉ l
  | [], _ => by simp
  | .star :: r, h => by
      simp only [QCore.TypeGroupQualifiedPointer.ptrs] at h
      have := ptrs_no_other r h
      simp [this]
  | .ident true :: r, h => by
      simp only [QCore.TypeGroupQualifiedPointer.ptrs] at h
      have := ptrs_no_other r h
      simp [this]
  | .ident false :: _, h => by simp [QCore.TypeGroupQualifiedPointer.ptrs] at h
  | .other :: _, h => by simp [QCore.TypeGroupQualifiedPointer.ptrs] at h

theorem specs_no_other :
    ∀ l, QCore.TypeGroupQualifiedPointer.specs l = true → Tok.other ∉ l
  | [], _ => by simp
  | .ident b :: r, h => by
      simp only [QCore.TypeGroupQualifiedPointer.specs] at h
      have := specs_no_other r h
      simp [this]
  | .star :: r, h => by
      simp only [QCore.TypeGroupQualifiedPointer.specs] at h
      have := ptrs_no_other r h
      simp [this]
  | .other :: _, h => by simp [QCore.TypeGroupQualifiedPointer.specs] at h

theorem accepts_no_other (l : List Tok)
    (h : QCore.TypeGroupQualifiedPointer.accepts l = true) : Tok.other ∉ l := by
  match l, h with
  | .ident b :: r, h =>
      simp only [QCore.TypeGroupQualifiedPointer.accepts] at h
      have := specs_no_other r h
      simp [this]

/-- A group rule 74u read holds no parenthesis, bracket or brace. -/
theorem old_is_flat (g : List NTok) (h : oldAccepts g = true) : flat g = true := by
  have hno := accepts_no_other _ h
  unfold flat
  rw [List.all_eq_true]
  intro t ht
  have hp : proj t ∈ g.map proj := List.mem_map_of_mem ht
  cases t <;> first | rfl | exact absurd hp hno

/-- A flat group is read exactly as rule 74u read it. -/
theorem flat_reads_as_before (g : List NTok) (h : flat g = true) :
    accepts g = oldAccepts g := by
  simp [accepts, h]

/-- Every group the base read is read. -/
theorem old_le_new (g : List NTok) (h : oldAccepts g = true) : accepts g = true := by
  rw [flat_reads_as_before g (old_is_flat g h)]
  exact h

/-! ## Witnesses -/

/-- `( long * ( * ) [ 4 ] )`: a type group now, none at the base. -/
theorem the_pointer_to_an_array_is_new :
    accepts [.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack] = true ∧
      oldAccepts [.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack] = false := by
  decide

/-- `( void ( * ) ( void ) )`, `( _Atomic ( long ) * )`, `( __typeof__ ( p ) )`
and `( long * __attribute__ ( ( aligned ( 8 ) ) ) )` are type groups. -/
theorem the_other_forms_are_read :
    accepts [.plain, .lpar, .star, .rpar, .lpar, .plain, .rpar] = true ∧
      accepts [.atomic, .lpar, .plain, .rpar, .star] = true ∧
      accepts [.typeof, .lpar, .plain, .rpar] = true ∧
      accepts [.plain, .star, .attr, .lpar, .lpar, .plain, .lpar, .other, .rpar, .rpar,
        .rpar] = true := by
  decide

/-- A call `( f ( x ) )`, a subscript `( a [ 0 ] )`, a product `( a * ( b ) )`
and an empty call `( f ( ) )` are no type group: each is also an expression. -/
theorem an_expression_is_no_group :
    accepts [.plain, .lpar, .plain, .rpar] = false ∧
      accepts [.plain, .lbrack, .other, .rbrack] = false ∧
      accepts [.plain, .star, .lpar, .plain, .rpar] = false ∧
      accepts [.plain, .lpar, .rpar] = false := by
  decide

/-! ## The readers of `type_group_open`, over any recogniser -/

section Readers

variable {α : Type}

/-- A recogniser that accepts at least what another does. -/
def Le (rec rec' : List α → Bool) : Prop := ∀ g, rec g = true → rec' g = true

/-- One step back from a root, nearest first (rule 74u's `Item`, over any
alphabet). -/
inductive Item (α : Type) where
  | star (unary : Bool)
  | opening
  | close (g : List α)
  | other

/-- `stars_before` (rule 74u's `count`). -/
def count (rec : List α → Bool) (closing : Nat) : Nat → List (Item α) → Nat
  | _, [] => 0
  | opened, .star true :: rest =>
      if closing < opened then 0 else count rec closing opened rest + 1
  | _, .star false :: _ => 0
  | opened, .opening :: rest => count rec closing (opened + 1) rest
  | opened, .close g :: rest => if rec g then count rec closing opened rest else 0
  | _, .other :: _ => 0

theorem count_mono {rec rec' : List α → Bool} (h : Le rec rec') (closing : Nat) :
    ∀ opened items, count rec closing opened items ≤ count rec' closing opened items
  | _, [] => Nat.le_refl _
  | opened, .star true :: rest => by
      simp only [count]
      split
      · exact Nat.le_refl _
      · exact Nat.succ_le_succ (count_mono h closing opened rest)
  | _, .star false :: _ => Nat.le_refl _
  | opened, .opening :: rest => by
      simp only [count]; exact count_mono h closing (opened + 1) rest
  | opened, .close g :: rest => by
      simp only [count]
      cases hg : rec g with
      | false => simp
      | true =>
          simp only [h g hg, ite_true]
          exact count_mono h closing opened rest
  | _, .other :: _ => Nat.le_refl _

/-- Rule 74r's reading back to a `*` (rule 74u's `through`). -/
def through (rec : List α → Bool) : List (Item α) → Bool
  | [] => false
  | .star u :: _ => u
  | .opening :: rest => through rec rest
  | .close g :: rest => rec g && through rec rest
  | .other :: _ => false

theorem through_mono {rec rec' : List α → Bool} (h : Le rec rec') :
    ∀ items, through rec items = true → through rec' items = true
  | [], hi => hi
  | .star _ :: _, hi => hi
  | .opening :: rest, hi => through_mono h rest hi
  | .close g :: rest, hi => by
      simp only [through, Bool.and_eq_true] at hi ⊢
      exact ⟨h g hi.1, through_mono h rest hi.2⟩
  | .other :: _, hi => hi

/-- A root of a `return` expression family S reads (rule 74u's `Root`). -/
inductive Root (α : Type) where
  | untracked (old : Bool) (items : List (Item α))
  | starred (closing : Nat) (readings : List (List (Item α)))
  | member (bound : Nat) (items : List (Item α))

/-- The recogniser accepting nothing (no `through`). -/
def noGroup : List α → Bool := fun _ => false

/-- Family S's admission under a recogniser (rule 74u's `Admits`). -/
def Admits (rec : List α → Bool) (ok : Root α → Prop) (roots : List (Root α)) : Prop :=
  ∀ r ∈ roots, match r with
    | .untracked old items => (old || through rec items) = true → ok r
    | .starred closing readings =>
        (∀ items ∈ readings,
          count noGroup closing 0 items = 1 ∧ count rec closing 0 items = 1) ∧ ok r
    | .member bound items => count rec bound 0 items = 0 ∧ ok r

/-- Recognising more groups only refuses more. -/
theorem the_fix_only_refuses_more {rec rec' : List α → Bool} (h : Le rec rec')
    (ok : Root α → Prop) (roots : List (Root α)) (ha : Admits rec' ok roots) :
    Admits rec ok roots := by
  intro r hr
  have := ha r hr
  match r, this with
  | .untracked old items, hu =>
      intro hb
      apply hu
      simp only [Bool.or_eq_true] at hb ⊢
      exact hb.imp id (through_mono h items)
  | .starred closing readings, ⟨hs, hok⟩ =>
      refine ⟨fun items hi => ?_, hok⟩
      obtain ⟨hinner, hthrough⟩ := hs items hi
      refine ⟨hinner, ?_⟩
      have lo := count_mono (rec := noGroup) (rec' := rec) (fun _ hg => by simp [noGroup] at hg)
        closing 0 items
      have hi' := count_mono h closing 0 items
      omega
  | .member bound items, ⟨hm, hok⟩ =>
      have hle := count_mono h bound 0 items
      exact ⟨by omega, hok⟩

/-! ### Rule 74t: the walk back through groups, then forward through `)`s -/

/-- One step back from the untracked root. -/
inductive Back (α : Type) where
  | opening
  | close (g : List α)
  | other

/-- The opening parentheses `accessed_through_groups` crosses. -/
def opened (rec : List α → Bool) : List (Back α) → Nat
  | .opening :: rest => opened rec rest + 1
  | .close g :: rest => if rec g then opened rec rest else 0
  | _ => 0

theorem opened_mono {rec rec' : List α → Bool} (h : Le rec rec') :
    ∀ b : List (Back α), opened rec b ≤ opened rec' b
  | [] => by simp [opened]
  | .opening :: rest => by
      have := opened_mono h rest
      simp [opened]
      omega
  | .close g :: rest => by
      simp only [opened]
      cases hg : rec g with
      | false => simp
      | true =>
          simp only [h g hg, ite_true]
          exact opened_mono h rest
  | .other :: _ => by simp [opened]

open QCore.ReturnFamilyUntrackedMemberCast (Fwd closeRun access closeRun_stable) in
/-- Rule 74t's test under a recogniser. -/
def accessed (rec : List α → Bool) (b : List (Back α)) (f : List Fwd) : Option Bool :=
  if (closeRun (opened rec b) f).1 = 0 then Option.none
  else access (closeRun (opened rec b) f).2

open QCore.ReturnFamilyUntrackedMemberCast (Fwd closeRun access closeRun_stable) in
/-- Rule 74t reads every access it read through fewer groups. -/
theorem accessed_mono {rec rec' : List α → Bool} (h : Le rec rec') (b : List (Back α))
    (f : List Fwd) (x : Bool) (hx : accessed rec b f = some x) : accessed rec' b f = some x := by
  unfold accessed at *
  by_cases hz : (closeRun (opened rec b) f).1 = 0
  · simp [hz] at hx
  · simp only [hz, ite_false] at hx
    have hs := closeRun_stable (opened rec b) (opened rec' b) f (opened_mono h b)
      (by simp [hx])
    rw [hs]
    simp [hz, hx]

/-! ### Rules 74w, 74x and 74y: the widening walks -/

/-- What a widening walk yields for its root: nothing, a base (an
obligation), or the expression's refusal. -/
inductive Res where
  | none
  | base
  | refuse
  deriving DecidableEq, Repr

/-- `none < base < refuse`. -/
def Res.rank : Res → Nat
  | .none => 0
  | .base => 1
  | .refuse => 2

/-- One step outward from the span. -/
inductive Step (α : Type) where
  /-- A group before the span: the walk reads through it when the
  recogniser accepts it, and stops otherwise, with a `)` before the span. -/
  | group (g : List α)
  /-- A widening through `( … )` or a parenthesised additive group: whether
  it stays classified, and whether an access follows the new span. -/
  | widen (classified access : Bool)
  /-- The walk ends: whether a `*` that may be unary stands before it. -/
  | finish (star : Bool)

/-- The walk's result where it stops. -/
def result (crossed classified access star : Bool) : Res :=
  if crossed && (access || star) then (if classified then .base else .refuse) else .none

/-- The widening walk (`accessed_through_arithmetic`, `conditional_group_access`,
`subscript_index`): `crossed` starts `false` for rule 74w, `true` for 74x and
74y. A group the recogniser rejects ends the walk with no `*` before it. -/
def walk (rec : List α → Bool) (crossed classified access : Bool) : List (Step α) → Res
  | [] => result crossed classified access false
  | .finish star :: _ => result crossed classified access star
  | .group g :: rest =>
      if rec g then walk rec crossed classified access rest
      else result crossed classified access false
  | .widen k a :: rest => walk rec true (classified && k) a rest

/-- The token premise: a span followed by `->` or `[` is never widened (the
walk widens only past a `)` or an additive operator on its right). -/
def Wf : Bool → List (Step α) → Prop
  | _, [] => True
  | _, .finish _ :: _ => True
  | access, .group _ :: rest => Wf access rest
  | access, .widen _ a :: rest => access = false ∧ Wf a rest

theorem result_star_mono (c k a : Bool) (s : Bool) :
    (result c k a false).rank ≤ (result c k a s).rank := by
  cases c <;> cases k <;> cases a <;> cases s <;> decide

/-- Where a walk stops at a rejected group, continuing never yields less. -/
theorem stop_le_walk (rec : List α → Bool) :
    ∀ (c k a : Bool) (l : List (Step α)), Wf a l →
      (result c k a false).rank ≤ (walk rec c k a l).rank
  | c, k, a, [], _ => by simp [walk]
  | c, k, a, .finish s :: _, _ => by simpa [walk] using result_star_mono c k a s
  | c, k, a, .group g :: rest, hw => by
      simp only [walk]
      split
      · exact stop_le_walk rec c k a rest hw
      · exact Nat.le_refl _
  | c, k, a, .widen k' a' :: rest, hw => by
      obtain ⟨ha, _⟩ := hw
      subst ha
      cases c <;> cases k <;> simp [result, Res.rank]

/-- Reading through more groups never lowers a widening walk's result: a base
the base made is made, and a refusal stays one. -/
theorem walk_mono {rec rec' : List α → Bool} (h : Le rec rec') :
    ∀ (c k a : Bool) (l : List (Step α)), Wf a l →
      (walk rec c k a l).rank ≤ (walk rec' c k a l).rank
  | c, k, a, [], _ => Nat.le_refl _
  | c, k, a, .finish _ :: _, _ => Nat.le_refl _
  | c, k, a, .group g :: rest, hw => by
      simp only [walk]
      cases hg : rec g with
      | true =>
          simp only [h g hg, ite_true]
          exact walk_mono h c k a rest hw
      | false =>
          simp only [Bool.false_eq_true, ite_false]
          split
          · exact stop_le_walk rec' c k a rest hw
          · exact Nat.le_refl _
  | c, k, a, .widen k' a' :: rest, hw => by
      simp only [walk]
      exact walk_mono h true (k && k') a' rest hw.2

/-! ### Rule 74x's cast arm -/

/-- `arm_roots` on `( g ) operand`: the operand's roots when the recogniser
reads `g` as a type, otherwise the arm is unclassified (`Option.none`, a
refusal). -/
def armCast (rec : List α → Bool) (g : List α) (operand : Option (List Nat)) :
    Option (List Nat) :=
  if rec g then operand else Option.none

end Readers

/-! ## The card's instances -/

/-- Whatever the tip admits, the base admitted. No `Unknown` moves to
`Safe` through rule 12h(4), 74m or 74r. -/
theorem nested_only_refuses_more (ok : Root NTok → Prop) (roots : List (Root NTok))
    (ha : Admits accepts ok roots) : Admits oldAccepts ok roots :=
  the_fix_only_refuses_more old_le_new ok roots ha

/-- Rule 74t: every access the base read is read. -/
theorem nested_keeps_74t_accesses (b : List (Back NTok))
    (f : List QCore.ReturnFamilyUntrackedMemberCast.Fwd) (x : Bool)
    (hx : accessed oldAccepts b f = some x) : accessed accepts b f = some x :=
  accessed_mono old_le_new b f x hx

/-- Rules 74w, 74x, 74y: no widening walk yields less than at the base. -/
theorem nested_raises_widening_walks (c k a : Bool) (l : List (Step NTok)) (hw : Wf a l) :
    (walk oldAccepts c k a l).rank ≤ (walk accepts c k a l).rank :=
  walk_mono old_le_new c k a l hw

/-- Rule 74x's arm reads through a group only when it is flat and a type
group (`arm_roots` asks `!nested_group` beside `type_group_open`). -/
def armAccepts (g : List NTok) : Bool := flat g && accepts g

/-- That is exactly rule 74u's reading. -/
theorem armAccepts_eq_old (g : List NTok) : armAccepts g = oldAccepts g := by
  unfold armAccepts
  cases hf : flat g with
  | true => simp [flat_reads_as_before g hf]
  | false =>
      cases ho : oldAccepts g with
      | false => rfl
      | true => simp [old_is_flat g ho] at hf

/-- Rule 74x reads every cast arm exactly as at the base: the one reader
whose reading through a group admits more is kept at rule 74u's groups. -/
theorem the_arm_reads_as_before (g : List NTok) (operand : Option (List Nat)) :
    armCast armAccepts g operand = armCast oldAccepts g operand := by
  simp [armCast, armAccepts_eq_old]

/-- `* * ( T * ( * ) [ 4 ] ) p` for an untracked `p`: no base at the base, a
base at the tip. -/
theorem old_misses_the_nested_group :
    through oldAccepts
        [.close [NTok.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack],
          .star true] = false ∧
      through accepts
        [.close [NTok.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack],
          .star true] = true := by
  decide

/-- `* ( T * ( * ) [ 4 ] ) q - > f` for a may-bind `q`: rule 12h(4)'s count is
zero at the base and one at the tip, so the member root now refuses. -/
theorem a_member_root_through_the_nested_group_refuses :
    count oldAccepts 1000 0
        [.close [NTok.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack],
          .star true] = 0 ∧
      count accepts 1000 0
        [.close [NTok.plain, .star, .lpar, .star, .rpar, .lbrack, .other, .rbrack],
          .star true] = 1 := by
  decide

/-! ## The vectors' reading -/

/-- How the base and the tip read one group. -/
inductive Reading where
  /-- Both read it. -/
  | both
  /-- The tip reads it, the base did not. -/
  | added
  /-- Neither reads it. -/
  | neither
  /-- The base read it, the tip does not (never: `old_le_new`). -/
  | dropped
  deriving DecidableEq, Repr

/-- The reading of a vector row; the spelling is the Rust side's input. -/
def reading (_spelling : String) (g : List NTok) : Reading :=
  match oldAccepts g, accepts g with
  | true, true => .both
  | false, true => .added
  | false, false => .neither
  | true, false => .dropped

/-- No group is dropped. -/
theorem no_group_is_dropped (s : String) (g : List NTok) : reading s g ≠ .dropped := by
  unfold reading
  cases ho : oldAccepts g with
  | false => cases accepts g <;> simp
  | true => simp [old_le_new g ho]

end QCore.TypeGroupNestedDeclarator
