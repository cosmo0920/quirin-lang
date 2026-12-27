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

import QCore.SourceValidation

namespace QCore.AxisDeclarationCases

open QCore.SourceValidation

/-! Card `AXIS-DECLARATION-VECTORS` (row R05): every declaration list of at most
four declarations, as a finite family of cases for `SourceValidation.collectErrors`.

A case numbers names instead of spelling them. `code` is the stated encoding:
dimension name `d` is the string `D`*d*, axis name `x` is `X`*x*, and every
`Count` nominal is `N`. The shared vectors evaluate `collectErrors` itself on the
coded strings and read the names back with `decode`.

`every_short_list_is_a_case` says why the family is enough on the Lean side. The
errors of any list of at most four declarations, whatever its names are, are the
errors of one case of `cases` with the names put back. The proof goes through
`collectErrors_rename`: only equality between dimension names and equality
between axis names matter. Nothing here is about the Rust function. -/

/-- One declaration with numbered names. -/
inductive Shape where
  | dim (d : Nat)
  | named (x d : Nat)
  | count (x : Nat)
  deriving DecidableEq, Repr

/-- One collected error with a numbered name and its declaration index. -/
inductive CodedError where
  | duplicateDimension (d index : Nat)
  | unknownDimension (d index : Nat)
  | duplicateAxis (x index : Nat)
  deriving DecidableEq, Repr

def dimName : Nat → String
  | 0 => "D0" | 1 => "D1" | 2 => "D2" | 3 => "D3" | _ => "D"

def axisName : Nat → String
  | 0 => "X0" | 1 => "X1" | 2 => "X2" | 3 => "X3" | _ => "X"

/-- The number of a coded dimension name; 4 for any other string. -/
def dimIndex (s : String) : Nat :=
  if s = "D0" then 0 else if s = "D1" then 1 else if s = "D2" then 2
  else if s = "D3" then 3 else 4

def axisIndex (s : String) : Nat :=
  if s = "X0" then 0 else if s = "X1" then 1 else if s = "X2" then 2
  else if s = "X3" then 3 else 4

theorem dimIndex_dimName {d : Nat} (h : d < 4) : dimIndex (dimName d) = d := by
  match d, h with
  | 0, _ | 1, _ | 2, _ | 3, _ => decide

theorem axisIndex_axisName {x : Nat} (h : x < 4) : axisIndex (axisName x) = x := by
  match x, h with
  | 0, _ | 1, _ | 2, _ | 3, _ => decide

/-- A shape with names put in: dimension names from `f`, axis names from `g`. -/
def place (f g : Nat → String) : Shape → Decl
  | .dim d => .dimension (f d)
  | .named x d => .axis ⟨g x, .named (f d)⟩
  | .count x => .axis ⟨g x, .count "N"⟩

def code : Shape → Decl := place dimName axisName

def decode : DeclError → CodedError
  | .duplicateDimension name index => .duplicateDimension (dimIndex name) index
  | .unknownDimension name index => .unknownDimension (dimIndex name) index
  | .duplicateAxis name index => .duplicateAxis (axisIndex name) index

def placeError (f g : Nat → String) : CodedError → DeclError
  | .duplicateDimension d index => .duplicateDimension (f d) index
  | .unknownDimension d index => .unknownDimension (f d) index
  | .duplicateAxis x index => .duplicateAxis (g x) index

/-- The function the shared vectors evaluate. -/
def errorsOf (shapes : List Shape) : List CodedError :=
  (collectErrors (shapes.map code)).map decode

/-! ### The family -/

/-- Every list of `n` shapes whose dimension numbers and axis numbers are each
given out in order of first use, when `ds` and `xs` numbers are in use already. -/
def shapes : Nat → Nat → Nat → List (List Shape)
  | 0, _, _ => [[]]
  | n + 1, ds, xs =>
      (List.range (ds + 1)).flatMap (fun d =>
        (shapes n (max ds (d + 1)) xs).map (.dim d :: ·)) ++
      ((List.range (xs + 1)).flatMap (fun x => (List.range (ds + 1)).flatMap (fun d =>
        (shapes n (max ds (d + 1)) (max xs (x + 1))).map (.named x d :: ·))) ++
      (List.range (xs + 1)).flatMap (fun x =>
        (shapes n ds (max xs (x + 1))).map (.count x :: ·)))

/-- Every list of at most `bound` shapes, shortest first. -/
def cases (bound : Nat) : List (List Shape) :=
  (List.range (bound + 1)).flatMap (fun n => shapes n 0 0)

/-! ### Only equality of names matters -/

def renameDecl (f g : String → String) : Decl → Decl
  | .dimension name => .dimension (f name)
  | .axis ⟨name, .named dimension⟩ => .axis ⟨g name, .named (f dimension)⟩
  | .axis ⟨name, .count nominal⟩ => .axis ⟨g name, .count nominal⟩

def renameError (f g : String → String) : DeclError → DeclError
  | .duplicateDimension name index => .duplicateDimension (f name) index
  | .unknownDimension name index => .unknownDimension (f name) index
  | .duplicateAxis name index => .duplicateAxis (g name) index

def InjectiveOn (f : String → String) (P : String → Prop) : Prop :=
  ∀ a b, P a → P b → f a = f b → a = b

/-- The dimension names of a declaration satisfy `P` and its axis name `Q`. -/
def NamesIn (P Q : String → Prop) : Decl → Prop
  | .dimension name => P name
  | .axis ⟨name, .named dimension⟩ => Q name ∧ P dimension
  | .axis ⟨name, .count _⟩ => Q name

theorem mem_map_iff_of_injectiveOn {f : String → String} {P : String → Prop}
    (inj : InjectiveOn f P) {a : String} {seen : List String} (ha : P a)
    (hs : ∀ s ∈ seen, P s) : f a ∈ seen.map f ↔ a ∈ seen := by
  constructor
  · intro h
    obtain ⟨b, hb, heq⟩ := List.mem_map.mp h
    exact inj b a (hs b hb) ha heq ▸ hb
  · exact fun h => List.mem_map.mpr ⟨a, h, rfl⟩

theorem dimensionErrors_rename {f g : String → String} {P Q : String → Prop}
    (inj : InjectiveOn f P) (decls : List Decl) (index : Nat) (seen : List String)
    (names : ∀ decl ∈ decls, NamesIn P Q decl) (hs : ∀ s ∈ seen, P s) :
    dimensionErrors (decls.map (renameDecl f g)) index (seen.map f) =
      (dimensionErrors decls index seen).map (renameError f g) := by
  induction decls generalizing index seen with
  | nil => rfl
  | cons decl rest ih =>
      have hrest : ∀ decl ∈ rest, NamesIn P Q decl :=
        fun d hd => names d (List.mem_cons_of_mem _ hd)
      have hdecl := names decl List.mem_cons_self
      match decl, hdecl with
      | .dimension name, hname =>
          have step := ih (index + 1) (name :: seen) hrest
            (fun s h => (List.mem_cons.mp h).elim (fun e => e ▸ hname) (hs s))
          rw [List.map_cons] at step
          have hmem := mem_map_iff_of_injectiveOn inj hname hs
          by_cases h : name ∈ seen
          · simp [dimensionErrors, renameDecl, renameError, step, h, hmem.mpr h]
          · have h' : f name ∉ seen.map f := fun c => h (hmem.mp c)
            simp only [List.map_cons, renameDecl, dimensionErrors, ite_eq_right h, ite_eq_right h',
              List.nil_append, step]
      | .axis ⟨_, .named _⟩, _ => exact ih (index + 1) seen hrest hs
      | .axis ⟨_, .count _⟩, _ => exact ih (index + 1) seen hrest hs

theorem axisErrors_rename {f g : String → String} {P Q : String → Prop}
    (injf : InjectiveOn f P) (injg : InjectiveOn g Q) (dimensions : List String)
    (hd : ∀ s ∈ dimensions, P s) (decls : List Decl) (index : Nat) (seen : List String)
    (names : ∀ decl ∈ decls, NamesIn P Q decl) (hs : ∀ s ∈ seen, Q s) :
    axisErrors (dimensions.map f) (decls.map (renameDecl f g)) index (seen.map g) =
      (axisErrors dimensions decls index seen).map (renameError f g) := by
  induction decls generalizing index seen with
  | nil => rfl
  | cons decl rest ih =>
      have hrest : ∀ decl ∈ rest, NamesIn P Q decl :=
        fun d hd => names d (List.mem_cons_of_mem _ hd)
      have hdecl := names decl List.mem_cons_self
      have duplicate : ∀ name, Q name →
          (if g name ∈ seen.map g then [DeclError.duplicateAxis (g name) index] else []) =
            (if name ∈ seen then [DeclError.duplicateAxis name index] else []).map
              (renameError f g) := by
        intro name hname
        have hmem := mem_map_iff_of_injectiveOn injg hname hs
        by_cases h : name ∈ seen
        · rw [ite_eq_left h, ite_eq_left (hmem.mpr h)]; rfl
        · rw [ite_eq_right h, ite_eq_right (fun c => h (hmem.mp c))]; rfl
      have step : ∀ name, Q name →
          axisErrors (dimensions.map f) (rest.map (renameDecl f g)) (index + 1)
              (g name :: seen.map g) =
            (axisErrors dimensions rest (index + 1) (name :: seen)).map (renameError f g) := by
        intro name hname
        have := ih (index + 1) (name :: seen) hrest
          (fun s h => (List.mem_cons.mp h).elim (fun e => e ▸ hname) (hs s))
        rwa [List.map_cons] at this
      match decl, hdecl with
      | .dimension _, _ => exact ih (index + 1) seen hrest hs
      | .axis ⟨name, .count _⟩, hname =>
          simp only [List.map_cons, renameDecl, axisErrors, unknownErrors, List.nil_append,
            List.map_append, step name hname, duplicate name hname]
      | .axis ⟨name, .named dimension⟩, ⟨hname, hdim⟩ =>
          have unknown : unknownErrors (dimensions.map f) index (.named (f dimension)) =
              (unknownErrors dimensions index (.named dimension)).map (renameError f g) := by
            have hmem := mem_map_iff_of_injectiveOn injf hdim hd
            by_cases h : dimension ∈ dimensions
            · simp only [unknownErrors, ite_eq_left h, ite_eq_left (hmem.mpr h)]; rfl
            · simp only [unknownErrors, ite_eq_right h, ite_eq_right (fun c => h (hmem.mp c))]; rfl
          simp only [List.map_cons, renameDecl, axisErrors, List.map_append,
            step name hname, duplicate name hname, unknown]

theorem dimensionNames_rename (f g : String → String) (decls : List Decl) :
    dimensionNames (decls.map (renameDecl f g)) = (dimensionNames decls).map f := by
  induction decls with
  | nil => rfl
  | cons decl rest ih =>
      have cons : ∀ decl, dimensionNames (decl :: rest) =
          (declDimension decl).toList ++ dimensionNames rest := by
        intro decl; cases decl <;> rfl
      match decl with
      | .dimension name =>
          change f name :: dimensionNames (rest.map (renameDecl f g)) = _
          rw [ih, cons]; rfl
      | .axis ⟨_, .named _⟩ => exact ih
      | .axis ⟨_, .count _⟩ => exact ih

/-- Renaming the dimension names by `f` and the axis names by `g`, each
injective on the names that occur, renames the collected errors and changes
nothing else: not their kinds, their number, their order or their indices. An
axis name and a dimension name may collide after renaming. -/
theorem collectErrors_rename {f g : String → String} {P Q : String → Prop}
    (injf : InjectiveOn f P) (injg : InjectiveOn g Q) (decls : List Decl)
    (names : ∀ decl ∈ decls, NamesIn P Q decl) :
    collectErrors (decls.map (renameDecl f g)) =
      (collectErrors decls).map (renameError f g) := by
  have hdims : ∀ s ∈ dimensionNames decls, P s := by
    intro s hs
    obtain ⟨decl, hmem, hname⟩ := List.mem_filterMap.mp hs
    match decl, hname, names decl hmem with
    | .dimension name, hname, hp => exact Option.some.inj hname ▸ hp
  have first := dimensionErrors_rename (g := g) injf decls 0 [] names (by simp)
  have second := axisErrors_rename injf injg (dimensionNames decls) hdims decls 0 [] names
    (by simp)
  rw [List.map_nil] at first second
  rw [collectErrors, collectErrors, dimensionNames_rename, first, second, List.map_append]

/-- A declaration with the nominal of a `Count` dimension forgotten. -/
def blank : Decl → Decl
  | .axis ⟨name, .count _⟩ => .axis ⟨name, .count "N"⟩
  | decl => decl

/-- `Count` nominals never reach an error. -/
theorem collectErrors_blank (decls : List Decl) :
    collectErrors (decls.map blank) = collectErrors decls := by
  have dims : ∀ index seen, dimensionErrors (decls.map blank) index seen =
      dimensionErrors decls index seen := by
    induction decls with
    | nil => intros; rfl
    | cons decl rest ih =>
        intro index seen
        match decl with
        | .dimension _ => simp [blank, dimensionErrors, ih]
        | .axis ⟨_, .named _⟩ => exact ih _ _
        | .axis ⟨_, .count _⟩ => exact ih _ _
  have axes : ∀ dimensions index seen, axisErrors dimensions (decls.map blank) index seen =
      axisErrors dimensions decls index seen := by
    intro dimensions
    clear dims
    induction decls with
    | nil => intros; rfl
    | cons decl rest ih =>
        intro index seen
        match decl with
        | .dimension _ => exact ih _ _
        | .axis ⟨_, .named _⟩ => simp [blank, axisErrors, ih]
        | .axis ⟨_, .count _⟩ => simp [blank, axisErrors, unknownErrors, ih]
  have names : dimensionNames (decls.map blank) = dimensionNames decls := by
    clear dims axes
    induction decls with
    | nil => rfl
    | cons decl rest ih =>
        match decl with
        | .dimension name => exact congrArg (name :: ·) ih
        | .axis ⟨_, .named _⟩ => exact ih
        | .axis ⟨_, .count _⟩ => exact ih
  rw [collectErrors, collectErrors, dims, axes, names]

/-! ### Numbering the names of a list -/

/-- The names in use after `name` is used. -/
def use (seen : List String) (name : String) : List String :=
  if name ∈ seen then seen else seen ++ [name]

def useDims (ds : List String) : Decl → List String
  | .dimension name => use ds name
  | .axis ⟨_, .named dimension⟩ => use ds dimension
  | .axis ⟨_, .count _⟩ => ds

def useAxes (xs : List String) : Decl → List String
  | .dimension _ => xs
  | .axis axis => use xs axis.name

/-- The shape of one declaration, given the names already numbered. A new name
gets the next number. -/
def numberOf (ds xs : List String) : Decl → Shape
  | .dimension name => .dim (ds.idxOf name)
  | .axis ⟨name, .named dimension⟩ => .named (xs.idxOf name) (ds.idxOf dimension)
  | .axis ⟨name, .count _⟩ => .count (xs.idxOf name)

/-- The case of a list, given the names already numbered. -/
def shapeOf : List Decl → List String → List String → List Shape
  | [], _, _ => []
  | decl :: rest, ds, xs =>
      numberOf ds xs decl :: shapeOf rest (useDims ds decl) (useAxes xs decl)

theorem use_length (seen : List String) (name : String) :
    (use seen name).length = max seen.length (seen.idxOf name + 1) := by
  unfold use
  by_cases h : name ∈ seen
  · have := List.idxOf_lt_length_of_mem h
    rw [ite_eq_left h]; omega
  · have := List.idxOf_eq_length h
    rw [ite_eq_right h, List.length_append, List.length_singleton]; omega

theorem use_nodup {seen : List String} {name : String} (h : seen.Nodup) :
    (use seen name).Nodup := by
  unfold use
  by_cases hm : name ∈ seen
  · rwa [ite_eq_left hm]
  · rw [ite_eq_right hm, List.nodup_append]
    refine ⟨h, by simp, ?_⟩
    intro a ha b hb heq
    rw [List.mem_singleton] at hb
    exact hm (hb ▸ heq ▸ ha)

theorem use_prefix (seen : List String) (name : String) : seen <+: use seen name := by
  unfold use
  by_cases h : name ∈ seen
  · rw [ite_eq_left h]; exact List.prefix_rfl
  · rw [ite_eq_right h]; exact List.prefix_append _ _

theorem use_getElem? (seen : List String) (name : String) :
    (use seen name)[seen.idxOf name]? = some name := by
  unfold use
  by_cases h : name ∈ seen
  · rw [ite_eq_left h]
    have hlt := List.idxOf_lt_length_of_mem h
    rw [List.getElem?_eq_getElem hlt, List.getElem_idxOf hlt]
  · rw [ite_eq_right h, List.idxOf_eq_length h]
    simp

theorem shapeOf_mem (decls : List Decl) (ds xs : List String) :
    shapeOf decls ds xs ∈ shapes decls.length ds.length xs.length := by
  induction decls generalizing ds xs with
  | nil => simp [shapeOf, shapes]
  | cons decl rest ih =>
      have bound : ∀ (seen : List String) (name : String),
          seen.idxOf name ∈ List.range (seen.length + 1) := by
        intro seen name
        exact List.mem_range.mpr (Nat.lt_succ_of_le List.idxOf_le_length)
      have h := ih (useDims ds decl) (useAxes xs decl)
      rw [List.length_cons, shapes, List.mem_append, List.mem_append]
      match decl, h with
      | .dimension name, h =>
          rw [useDims, useAxes, use_length] at h
          exact .inl (List.mem_flatMap.mpr ⟨_, bound ds name, List.mem_map.mpr ⟨_, h, rfl⟩⟩)
      | .axis ⟨name, .named dimension⟩, h =>
          rw [useDims, useAxes, use_length, use_length] at h
          exact .inr (.inl (List.mem_flatMap.mpr ⟨_, bound xs name, List.mem_flatMap.mpr
            ⟨_, bound ds dimension, List.mem_map.mpr ⟨_, h, rfl⟩⟩⟩))
      | .axis ⟨name, .count _⟩, h =>
          rw [useDims, useAxes, use_length] at h
          exact .inr (.inr (List.mem_flatMap.mpr ⟨_, bound xs name, List.mem_map.mpr
            ⟨_, h, rfl⟩⟩))

def lookup (names : List String) (index : Nat) : String := names[index]?.getD ""

theorem lookup_of_prefix {first last : List String} (h : first <+: last) {index : Nat}
    {name : String} (at_index : first[index]? = some name) : lookup last index = name := by
  obtain ⟨tail, rfl⟩ := h
  have hlt := (List.getElem?_eq_some_iff.mp at_index).1
  rw [lookup, List.getElem?_append_left hlt, at_index]
  rfl

theorem useDims_prefix (ds : List String) (decl : Decl) : ds <+: useDims ds decl := by
  match decl with
  | .dimension _ => exact use_prefix _ _
  | .axis ⟨_, .named _⟩ => exact use_prefix _ _
  | .axis ⟨_, .count _⟩ => exact List.prefix_rfl

theorem useAxes_prefix (xs : List String) (decl : Decl) : xs <+: useAxes xs decl := by
  match decl with
  | .dimension _ => exact List.prefix_rfl
  | .axis _ => exact use_prefix _ _

theorem foldl_prefix (step : List String → Decl → List String)
    (grows : ∀ seen decl, seen <+: step seen decl) (decls : List Decl) (seen : List String) :
    seen <+: decls.foldl step seen := by
  induction decls generalizing seen with
  | nil => exact List.prefix_rfl
  | cons decl rest ih => exact (grows seen decl).trans (ih _)

/-- A list is its case with its own names put back, `Count` nominals aside. -/
theorem blank_eq_place (decls : List Decl) (ds xs : List String) :
    decls.map blank = (shapeOf decls ds xs).map
      (place (lookup (decls.foldl useDims ds)) (lookup (decls.foldl useAxes xs))) := by
  induction decls generalizing ds xs with
  | nil => rfl
  | cons decl rest ih =>
      rw [List.map_cons, shapeOf, List.map_cons, List.foldl_cons, List.foldl_cons, ← ih]
      congr 1
      have hd := foldl_prefix useDims useDims_prefix rest (useDims ds decl)
      have hx := foldl_prefix useAxes useAxes_prefix rest (useAxes xs decl)
      match decl, hd, hx with
      | .dimension name, hd, _ =>
          simp only [blank, numberOf, place]
          rw [lookup_of_prefix hd (use_getElem? ds name)]
      | .axis ⟨name, .named dimension⟩, hd, hx =>
          simp only [blank, numberOf, place]
          rw [lookup_of_prefix hd (use_getElem? ds dimension),
            lookup_of_prefix hx (use_getElem? xs name)]
      | .axis ⟨name, .count _⟩, _, hx =>
          simp only [blank, numberOf, place]
          rw [lookup_of_prefix hx (use_getElem? xs name)]

theorem useDims_facts (decls : List Decl) (seen : List String) (h : seen.Nodup) :
    (decls.foldl useDims seen).Nodup ∧
      (decls.foldl useDims seen).length ≤ seen.length + decls.length := by
  induction decls generalizing seen with
  | nil => exact ⟨h, Nat.le_refl _⟩
  | cons decl rest ih =>
      have one : (useDims seen decl).Nodup ∧ (useDims seen decl).length ≤ seen.length + 1 := by
        have len : ∀ name, (use seen name).length ≤ seen.length + 1 := by
          intro name
          have : seen.idxOf name ≤ seen.length := List.idxOf_le_length
          rw [use_length]; omega
        match decl with
        | .dimension name => exact ⟨use_nodup h, len name⟩
        | .axis ⟨_, .named name⟩ => exact ⟨use_nodup h, len name⟩
        | .axis ⟨_, .count _⟩ => exact ⟨h, Nat.le_succ _⟩
      have := ih _ one.1
      rw [List.foldl_cons, List.length_cons]
      exact ⟨this.1, by omega⟩

theorem useAxes_facts (decls : List Decl) (seen : List String) (h : seen.Nodup) :
    (decls.foldl useAxes seen).Nodup ∧
      (decls.foldl useAxes seen).length ≤ seen.length + decls.length := by
  induction decls generalizing seen with
  | nil => exact ⟨h, Nat.le_refl _⟩
  | cons decl rest ih =>
      have one : (useAxes seen decl).Nodup ∧ (useAxes seen decl).length ≤ seen.length + 1 := by
        match decl with
        | .dimension _ => exact ⟨h, Nat.le_succ _⟩
        | .axis axis =>
            refine ⟨use_nodup h, ?_⟩
            have : seen.idxOf axis.name ≤ seen.length := List.idxOf_le_length
            rw [useAxes, use_length]; omega
      have := ih _ one.1
      rw [List.foldl_cons, List.length_cons]
      exact ⟨this.1, by omega⟩

/-! ### The numbers of a case stay below the number of names in use -/

def Below (d x : Nat) : Shape → Prop
  | .dim i => i < d
  | .named j i => j < x ∧ i < d
  | .count j => j < x

theorem shapeOf_below (decls : List Decl) (ds xs : List String) :
    ∀ shape ∈ shapeOf decls ds xs,
      Below (decls.foldl useDims ds).length (decls.foldl useAxes xs).length shape := by
  induction decls generalizing ds xs with
  | nil => intro shape h; exact absurd h List.not_mem_nil
  | cons decl rest ih =>
      intro shape h
      rw [List.foldl_cons, List.foldl_cons]
      rw [shapeOf] at h
      rcases List.mem_cons.mp h with rfl | h
      · have hd := (foldl_prefix useDims useDims_prefix rest (useDims ds decl)).length_le
        have hx := (foldl_prefix useAxes useAxes_prefix rest (useAxes xs decl)).length_le
        match decl, hd, hx with
        | .dimension name, hd, _ =>
            simp only [useDims, use_length] at hd
            simp only [numberOf, Below, useDims]
            omega
        | .axis ⟨name, .named dimension⟩, hd, hx =>
            simp only [useDims, use_length] at hd
            simp only [useAxes, use_length] at hx
            simp only [numberOf, Below, useDims, useAxes]
            exact ⟨by omega, by omega⟩
        | .axis ⟨name, .count _⟩, _, hx =>
            simp only [useAxes, use_length] at hx
            simp only [numberOf, Below, useAxes]
            omega
      · exact ih _ _ shape h

theorem lookup_injective {names : List String} (nodup : names.Nodup) {i j : Nat}
    (hi : i < names.length) (hj : j < names.length) (h : lookup names i = lookup names j) :
    i = j := by
  simp only [lookup, List.getElem?_eq_getElem hi, List.getElem?_eq_getElem hj,
    Option.getD_some] at h
  exact (List.Nodup.getElem_inj nodup).mp h

/-- Putting names back commutes with collecting errors, for at most four
dimension names and four axis names. -/
theorem collectErrors_place (dims axes : List String) (hd : dims.Nodup) (hx : axes.Nodup)
    (ld : dims.length ≤ 4) (lx : axes.length ≤ 4) (row : List Shape)
    (below : ∀ shape ∈ row, Below dims.length axes.length shape) :
    collectErrors (row.map (place (lookup dims) (lookup axes))) =
      (errorsOf row).map (placeError (lookup dims) (lookup axes)) := by
  let f := fun s => lookup dims (dimIndex s)
  let g := fun s => lookup axes (axisIndex s)
  let P := fun s => ∃ i, i < dims.length ∧ s = dimName i
  let Q := fun s => ∃ i, i < axes.length ∧ s = axisName i
  have injf : InjectiveOn f P := by
    rintro _ _ ⟨i, hi, rfl⟩ ⟨j, hj, rfl⟩ h
    simp only [f, dimIndex_dimName (show i < 4 by omega),
      dimIndex_dimName (show j < 4 by omega)] at h
    rw [lookup_injective hd hi hj h]
  have injg : InjectiveOn g Q := by
    rintro _ _ ⟨i, hi, rfl⟩ ⟨j, hj, rfl⟩ h
    simp only [g, axisIndex_axisName (show i < 4 by omega),
      axisIndex_axisName (show j < 4 by omega)] at h
    rw [lookup_injective hx hi hj h]
  have names : ∀ decl ∈ row.map code, NamesIn P Q decl := by
    intro decl h
    obtain ⟨shape, hmem, rfl⟩ := List.mem_map.mp h
    have hb := below shape hmem
    match shape, hb with
    | .dim i, hb => exact ⟨i, hb, rfl⟩
    | .named j i, hb => exact ⟨⟨j, hb.1, rfl⟩, ⟨i, hb.2, rfl⟩⟩
    | .count j, hb => exact ⟨j, hb, rfl⟩
  have coded : row.map (place (lookup dims) (lookup axes)) =
      (row.map code).map (renameDecl f g) := by
    rw [List.map_map]
    refine List.map_congr_left fun shape hmem => ?_
    have hb := below shape hmem
    match shape, hb with
    | .dim i, hb =>
        have : i < 4 := Nat.lt_of_lt_of_le hb ld
        simp [place, code, renameDecl, f, dimIndex_dimName this]
    | .named j i, hb =>
        have hj : j < 4 := Nat.lt_of_lt_of_le hb.1 lx
        have hi : i < 4 := Nat.lt_of_lt_of_le hb.2 ld
        simp [place, code, renameDecl, f, g, dimIndex_dimName hi, axisIndex_axisName hj]
    | .count j, hb =>
        have hj : j < 4 := Nat.lt_of_lt_of_le hb lx
        simp [place, code, renameDecl, g, axisIndex_axisName hj]
  rw [coded, collectErrors_rename injf injg _ names, errorsOf, List.map_map]
  refine List.map_congr_left fun error _ => ?_
  cases error <;> rfl

/-- Every declaration list of at most four declarations is a case of the
family with its own names put back (`Count` nominals aside), and its collected
errors are the errors of that case with the same names put back. -/
theorem every_short_list_is_a_case (decls : List Decl) (short : decls.length ≤ 4) :
    ∃ row ∈ cases 4, ∃ dims axes : List String,
      decls.map blank = row.map (place (lookup dims) (lookup axes)) ∧
      collectErrors decls = (errorsOf row).map (placeError (lookup dims) (lookup axes)) := by
  have hd := useDims_facts decls [] List.nodup_nil
  have hx := useAxes_facts decls [] List.nodup_nil
  have placed := blank_eq_place decls [] []
  simp only [List.length_nil, Nat.zero_add] at hd hx
  refine ⟨shapeOf decls [] [], ?_, _, _, placed, ?_⟩
  · exact List.mem_flatMap.mpr ⟨decls.length, List.mem_range.mpr (by omega),
      shapeOf_mem decls [] []⟩
  · rw [← collectErrors_blank, placed]
    exact collectErrors_place _ _ hd.1 hx.1 (by omega) (by omega) _ (shapeOf_below decls [] [])

/-- What four declarations are needed for: all three error kinds in one list. -/
example : errorsOf [.named 0 0, .dim 1, .named 0 0, .dim 1] =
    [.duplicateDimension 1 3, .unknownDimension 0 0, .unknownDimension 0 2,
      .duplicateAxis 0 2] := by decide

end QCore.AxisDeclarationCases
