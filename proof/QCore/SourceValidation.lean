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

namespace QCore.SourceValidation

/-! Reduced r0.3 model of the executable result gate, signed literal boundary,
and unconditional axis declaration validation. This models the Rust boundary
rules; it is not a parser refinement or a theorem about arbitrary result ABIs. -/

inductive ResultType where
  | i32 | unit | unsupported
  deriving DecidableEq, Repr

inductive ReturnValue where
  | literal (value : Int)
  | bare
  | unsupported
  deriving DecidableEq, Repr

def InSignedRange (limit : Nat) (value : Int) : Prop :=
  -(Int.ofNat limit) ≤ value ∧ value < Int.ofNat limit

instance (limit : Nat) (value : Int) : Decidable (InSignedRange limit value) := by
  unfold InSignedRange
  infer_instance

def admitReturn : ResultType → ReturnValue → Option Int
  | .i32, .literal value => if InSignedRange 2147483648 value then some value else none
  | .unit, .bare => some 0
  | _, _ => none

theorem admitted_return_has_declared_shape {result : ResultType} {input : ReturnValue}
    {value : Int} (accepted : admitReturn result input = some value) :
    (result = .i32 ∧ input = .literal value ∧ InSignedRange 2147483648 value) ∨
    (result = .unit ∧ input = .bare ∧ value = 0) := by
  cases result <;> cases input <;> simp [admitReturn] at accepted ⊢
  · exact ⟨accepted.2, accepted.2 ▸ accepted.1⟩
  · exact accepted.symm

theorem unsupported_result_rejected (input : ReturnValue) :
    admitReturn .unsupported input = none := by cases input <;> rfl

theorem integer_cannot_satisfy_unit (value : Int) :
    admitReturn .unit (.literal value) = none := rfl

theorem bare_cannot_satisfy_integer : admitReturn .i32 .bare = none := rfl

/-- Custody is a separate identity-ledger input; the scalar gate never
claims to establish its owned-result type or lifetime invariant. -/
def recordReturn (result : ResultType) (input : ReturnValue) (custody : List Nat) :
    Option (Int × List Nat) :=
  (admitReturn result input).map (fun value => (value, custody))

theorem scalar_check_preserves_separate_custody {result : ResultType} {input : ReturnValue}
    {custody : List Nat} {output : Int × List Nat}
    (accepted : recordReturn result input custody = some output) : output.2 = custody := by
  unfold recordReturn at accepted
  cases h : admitReturn result input <;> simp [h] at accepted
  cases accepted
  rfl

def signedLiteral (limit : Nat) (negative : Bool) (magnitude : Nat) : Option Int :=
  let value := if negative then -(Int.ofNat magnitude) else Int.ofNat magnitude
  if InSignedRange limit value then some value else none

theorem signed_literal_is_in_range {limit magnitude : Nat} {negative : Bool}
    {value : Int} (accepted : signedLiteral limit negative magnitude = some value) :
    InSignedRange limit value := by
  cases negative <;> simp [signedLiteral] at accepted
  · exact accepted.2 ▸ accepted.1
  · exact accepted.2 ▸ accepted.1

example : admitReturn .i32 (.literal (-2147483648)) = some (-2147483648) := by decide
example : signedLiteral 2147483648 true 2147483648 = some (-2147483648) := by decide
example : signedLiteral 2147483648 false 2147483648 = none := by decide
example : signedLiteral 2147483648 true 2147483649 = none := by decide
example : signedLiteral 170141183460469231731687303715884105728 true
    170141183460469231731687303715884105728 =
    some (-170141183460469231731687303715884105728) := by decide

inductive Dimension where
  | named (name : String)
  | count (nominal : String)
  deriving DecidableEq, Repr

structure Axis where
  name : String
  dimension : Dimension
  deriving DecidableEq, Repr

def dimensionValid (dimensions : List String) : Dimension → Bool
  | .named name => dimensions.contains name
  | .count _ => true

def declarationsValid (dimensions : List String) (axes : List Axis) : Prop :=
  dimensions.Nodup ∧ (axes.map Axis.name).Nodup ∧
  axes.all (fun axis => dimensionValid dimensions axis.dimension) = true

instance (dimensions : List String) (axes : List Axis) :
    Decidable (declarationsValid dimensions axes) := by
  unfold declarationsValid
  infer_instance

def validateDeclarations (dimensions : List String) (axes : List Axis)
    (_quantitativeTypeUses : List String) : Bool := decide (declarationsValid dimensions axes)

theorem declaration_validation_independent_of_uses
    (dimensions : List String) (axes : List Axis) (first second : List String) :
    validateDeclarations dimensions axes first = validateDeclarations dimensions axes second := rfl

theorem accepted_declarations_are_valid {dimensions : List String} {axes : List Axis}
    {uses : List String} (accepted : validateDeclarations dimensions axes uses = true) :
    declarationsValid dimensions axes := of_decide_eq_true accepted

example : validateDeclarations [] [⟨"bad", .named "Missing"⟩] [] = false := by decide
example : validateDeclarations [] [⟨"objects", .count "Nominal"⟩] [] = true := by decide

/-! Card `CONF-04` (V04-F3): the collected declaration check.

`StaticEnvironment::check_all` walks the whole declaration list (dimensions and
axes interleaved, indices into that list) and names every invalid declaration
at its own index: every duplicate dimension in order, then the axes in order,
an axis reporting an unknown named dimension before a duplicate name. The
first-error check it replaces (`check_located`) returns the first of these.
The theorems below state that the collected list is empty exactly when the
existing `declarationsValid` holds (the accepted set does not move), that its
head is the first-error result, and which errors it contains. -/

inductive Decl where
  | dimension (name : String)
  | axis (axis : Axis)
  deriving DecidableEq, Repr

inductive DeclError where
  | duplicateDimension (name : String) (index : Nat)
  | unknownDimension (name : String) (index : Nat)
  | duplicateAxis (name : String) (index : Nat)
  deriving DecidableEq, Repr

def declDimension : Decl → Option String
  | .dimension name => some name
  | .axis _ => none

def declAxis : Decl → Option Axis
  | .dimension _ => none
  | .axis axis => some axis

def dimensionNames (decls : List Decl) : List String := decls.filterMap declDimension

def axisList (decls : List Decl) : List Axis := decls.filterMap declAxis

/-- The unknown-dimension error an axis at `index` contributes, if any. -/
def unknownErrors (dimensions : List String) (index : Nat) : Dimension → List DeclError
  | .named name => if name ∈ dimensions then [] else [.unknownDimension name index]
  | .count _ => []

/-- Rust's first loop: every repeated dimension name, at its own index. -/
def dimensionErrors : List Decl → Nat → List String → List DeclError
  | [], _, _ => []
  | .dimension name :: rest, index, seen =>
      (if name ∈ seen then [.duplicateDimension name index] else []) ++
        dimensionErrors rest (index + 1) (name :: seen)
  | .axis _ :: rest, index, seen => dimensionErrors rest (index + 1) seen

/-- Rust's second loop: per axis, unknown dimension then duplicate name. -/
def axisErrors (dimensions : List String) : List Decl → Nat → List String → List DeclError
  | [], _, _ => []
  | .dimension _ :: rest, index, seen => axisErrors dimensions rest (index + 1) seen
  | .axis axis :: rest, index, seen =>
      unknownErrors dimensions index axis.dimension ++
        (if axis.name ∈ seen then [.duplicateAxis axis.name index] else []) ++
        axisErrors dimensions rest (index + 1) (axis.name :: seen)

def collectErrors (decls : List Decl) : List DeclError :=
  dimensionErrors decls 0 [] ++ axisErrors (dimensionNames decls) decls 0 []

/-- The base first-error check (`check_located`), returning on the first. -/
def firstDimensionError : List Decl → Nat → List String → Option DeclError
  | [], _, _ => none
  | .dimension name :: rest, index, seen =>
      if name ∈ seen then some (.duplicateDimension name index)
      else firstDimensionError rest (index + 1) (name :: seen)
  | .axis _ :: rest, index, seen => firstDimensionError rest (index + 1) seen

def firstAxisError (dimensions : List String) : List Decl → Nat → List String → Option DeclError
  | [], _, _ => none
  | .dimension _ :: rest, index, seen => firstAxisError dimensions rest (index + 1) seen
  | .axis axis :: rest, index, seen =>
      match unknownErrors dimensions index axis.dimension with
      | error :: _ => some error
      | [] =>
          if axis.name ∈ seen then some (.duplicateAxis axis.name index)
          else firstAxisError dimensions rest (index + 1) (axis.name :: seen)

def firstError (decls : List Decl) : Option DeclError :=
  (firstDimensionError decls 0 []).or (firstAxisError (dimensionNames decls) decls 0 [])

theorem dimensionErrors_head (decls : List Decl) (index : Nat) (seen : List String) :
    (dimensionErrors decls index seen).head? = firstDimensionError decls index seen := by
  induction decls generalizing index seen with
  | nil => rfl
  | cons decl rest ih =>
      cases decl with
      | dimension name =>
          by_cases h : name ∈ seen <;> simp [dimensionErrors, firstDimensionError, h, ih]
      | axis _ => simp [dimensionErrors, firstDimensionError, ih]

theorem axisErrors_head (dimensions : List String) (decls : List Decl) (index : Nat)
    (seen : List String) :
    (axisErrors dimensions decls index seen).head? =
      firstAxisError dimensions decls index seen := by
  induction decls generalizing index seen with
  | nil => rfl
  | cons decl rest ih =>
      cases decl with
      | dimension _ => simp [axisErrors, firstAxisError, ih]
      | axis axis =>
          cases hd : axis.dimension with
          | count _ =>
              by_cases h : axis.name ∈ seen <;>
                simp [axisErrors, firstAxisError, unknownErrors, hd, h, ih]
          | named name =>
              by_cases hn : name ∈ dimensions <;> by_cases h : axis.name ∈ seen <;>
                simp [axisErrors, firstAxisError, unknownErrors, hd, hn, h, ih]

/-- The collected list's first element is exactly the base first-error result. -/
theorem collected_head_is_first_error (decls : List Decl) :
    (collectErrors decls).head? = firstError decls := by
  simp [collectErrors, firstError, List.head?_append, dimensionErrors_head, axisErrors_head]

theorem dimensionErrors_nil_iff (decls : List Decl) (index : Nat) (seen : List String) :
    dimensionErrors decls index seen = [] ↔
      (dimensionNames decls).Nodup ∧ ∀ name ∈ dimensionNames decls, name ∉ seen := by
  induction decls generalizing index seen with
  | nil => simp [dimensionErrors, dimensionNames]
  | cons decl rest ih =>
      cases decl with
      | dimension name =>
          have hnames : dimensionNames (.dimension name :: rest) =
              name :: dimensionNames rest := rfl
          rw [hnames, List.nodup_cons, List.forall_mem_cons]
          by_cases h : name ∈ seen
          · simp [dimensionErrors, h]
          · rw [show dimensionErrors (.dimension name :: rest) index seen =
                dimensionErrors rest (index + 1) (name :: seen) by simp [dimensionErrors, h], ih]
            constructor
            · intro ⟨nodup, fresh⟩
              exact ⟨⟨fun hmem => fresh name hmem (List.mem_cons.mpr (.inl rfl)), nodup⟩, h,
                fun other hmem hs => fresh other hmem (List.mem_cons.mpr (.inr hs))⟩
            · intro ⟨⟨notIn, nodup⟩, _, fresh⟩
              refine ⟨nodup, fun other hmem hs => ?_⟩
              rcases List.mem_cons.mp hs with heq | hs
              · exact notIn (heq ▸ hmem)
              · exact fresh other hmem hs
      | axis axis =>
          have hnames : dimensionNames (.axis axis :: rest) = dimensionNames rest := rfl
          rw [hnames, show dimensionErrors (.axis axis :: rest) index seen =
            dimensionErrors rest (index + 1) seen from rfl]
          exact ih (index + 1) seen

theorem unknownErrors_nil_iff (dimensions : List String) (index : Nat) (dimension : Dimension) :
    unknownErrors dimensions index dimension = [] ↔ dimensionValid dimensions dimension = true := by
  cases dimension with
  | named name => by_cases h : name ∈ dimensions <;> simp [unknownErrors, dimensionValid, h]
  | count _ => simp [unknownErrors, dimensionValid]

theorem axisErrors_nil_iff (dimensions : List String) (decls : List Decl) (index : Nat)
    (seen : List String) :
    axisErrors dimensions decls index seen = [] ↔
      ((axisList decls).map Axis.name).Nodup ∧
        (∀ name ∈ (axisList decls).map Axis.name, name ∉ seen) ∧
        (axisList decls).all (fun axis => dimensionValid dimensions axis.dimension) = true := by
  induction decls generalizing index seen with
  | nil => simp [axisErrors, axisList]
  | cons decl rest ih =>
      cases decl with
      | dimension name =>
          have hlist : axisList (.dimension name :: rest) = axisList rest := rfl
          rw [hlist, show axisErrors dimensions (.dimension name :: rest) index seen =
            axisErrors dimensions rest (index + 1) seen from rfl]
          exact ih (index + 1) seen
      | axis axis =>
          have hlist : axisList (.axis axis :: rest) = axis :: axisList rest := rfl
          rw [hlist, List.map_cons, List.nodup_cons, List.forall_mem_cons, List.all_cons,
            Bool.and_eq_true]
          by_cases h : axis.name ∈ seen
          · simp [axisErrors, h]
          · rw [show axisErrors dimensions (.axis axis :: rest) index seen =
                unknownErrors dimensions index axis.dimension ++
                  axisErrors dimensions rest (index + 1) (axis.name :: seen) by
                  simp [axisErrors, h],
              List.append_eq_nil_iff, unknownErrors_nil_iff, ih]
            constructor
            · intro ⟨valid, nodup, fresh, allValid⟩
              exact ⟨⟨fun hmem => fresh axis.name hmem (List.mem_cons.mpr (.inl rfl)), nodup⟩,
                ⟨h, fun other hmem hs => fresh other hmem (List.mem_cons.mpr (.inr hs))⟩,
                valid, allValid⟩
            · intro ⟨⟨notIn, nodup⟩, ⟨_, fresh⟩, valid, allValid⟩
              refine ⟨valid, nodup, fun other hmem hs => ?_, allValid⟩
              rcases List.mem_cons.mp hs with heq | hs
              · exact notIn (heq ▸ hmem)
              · exact fresh other hmem hs

/-- The accepted set does not move: nothing is collected exactly when the
existing reduced rule (`declarationsValid`, decided by `validateDeclarations`)
accepts the declarations. -/
theorem collected_empty_iff_valid (decls : List Decl) :
    collectErrors decls = [] ↔ declarationsValid (dimensionNames decls) (axisList decls) := by
  simp only [collectErrors, List.append_eq_nil_iff, dimensionErrors_nil_iff,
    axisErrors_nil_iff, declarationsValid, List.not_mem_nil, not_false_eq_true,
    implies_true, true_and, and_true]

theorem collected_empty_iff_accepted (decls : List Decl) (uses : List String) :
    collectErrors decls = [] ↔
      validateDeclarations (dimensionNames decls) (axisList decls) uses = true := by
  rw [collected_empty_iff_valid]
  exact ⟨fun valid => decide_eq_true valid, of_decide_eq_true⟩

theorem first_error_none_iff_valid (decls : List Decl) :
    firstError decls = none ↔ declarationsValid (dimensionNames decls) (axisList decls) := by
  rw [← collected_head_is_first_error, List.head?_eq_none_iff, collected_empty_iff_valid]

/-- Every unknown dimension is named, at its own index (V04-F3). -/
theorem axisErrors_reports_unknown (dimensions : List String) (decls : List Decl)
    (index : Nat) (seen : List String) (position : Nat) (axis : Axis) (name : String)
    (at_position : decls[position]? = some (.axis axis))
    (named : axis.dimension = .named name) (missing : name ∉ dimensions) :
    .unknownDimension name (index + position) ∈ axisErrors dimensions decls index seen := by
  induction decls generalizing index seen position with
  | nil => simp at at_position
  | cons decl rest ih =>
      cases position with
      | zero =>
          simp at at_position
          subst at_position
          simp [axisErrors, unknownErrors, named, missing]
      | succ position =>
          simp at at_position
          cases decl with
          | dimension _ =>
              have step := ih (index + 1) seen position at_position
              rw [show index + 1 + position = index + (position + 1) by omega] at step
              simpa [axisErrors] using step
          | axis other =>
              have step := ih (index + 1) (other.name :: seen) position at_position
              rw [show index + 1 + position = index + (position + 1) by omega] at step
              simp [axisErrors, step]

/-- Every repeated axis name is named again at each later declaration. -/
theorem axisErrors_reports_duplicate (dimensions : List String) (decls : List Decl)
    (index : Nat) (seen : List String) (position : Nat) (axis : Axis)
    (at_position : decls[position]? = some (.axis axis))
    (earlier : axis.name ∈ seen ∨
      ∃ before < position, ∃ other : Axis,
        decls[before]? = some (.axis other) ∧ other.name = axis.name) :
    .duplicateAxis axis.name (index + position) ∈ axisErrors dimensions decls index seen := by
  induction decls generalizing index seen position with
  | nil => simp at at_position
  | cons decl rest ih =>
      cases position with
      | zero =>
          simp at at_position
          subst at_position
          rcases earlier with h | ⟨before, hlt, _⟩
          · simp [axisErrors, h]
          · omega
      | succ position =>
          simp at at_position
          cases decl with
          | dimension _ =>
              have earlier' : axis.name ∈ seen ∨
                  ∃ before < position, ∃ other : Axis,
                    rest[before]? = some (.axis other) ∧ other.name = axis.name := by
                rcases earlier with h | ⟨before, hlt, other, hat, hname⟩
                · exact .inl h
                · cases before with
                  | zero => simp at hat
                  | succ before =>
                      exact .inr ⟨before, by omega, other, by simpa using hat, hname⟩
              have step := ih (index + 1) seen position at_position earlier'
              rw [show index + 1 + position = index + (position + 1) by omega] at step
              simpa [axisErrors] using step
          | axis first =>
              have earlier' : axis.name ∈ first.name :: seen ∨
                  ∃ before < position, ∃ other : Axis,
                    rest[before]? = some (.axis other) ∧ other.name = axis.name := by
                rcases earlier with h | ⟨before, hlt, other, hat, hname⟩
                · exact .inl (List.mem_cons_of_mem _ h)
                · cases before with
                  | zero =>
                      simp at hat
                      subst hat
                      exact .inl (hname ▸ List.mem_cons_self)
                  | succ before =>
                      exact .inr ⟨before, by omega, other, by simpa using hat, hname⟩
              have step := ih (index + 1) (first.name :: seen) position at_position earlier'
              rw [show index + 1 + position = index + (position + 1) by omega] at step
              simp [axisErrors, step]

/-- Every repeated dimension name is named again at each later declaration. -/
theorem dimensionErrors_reports_duplicate (decls : List Decl) (index : Nat)
    (seen : List String) (position : Nat) (name : String)
    (at_position : decls[position]? = some (.dimension name))
    (earlier : name ∈ seen ∨
      ∃ before < position, decls[before]? = some (.dimension name)) :
    .duplicateDimension name (index + position) ∈ dimensionErrors decls index seen := by
  induction decls generalizing index seen position with
  | nil => simp at at_position
  | cons decl rest ih =>
      cases position with
      | zero =>
          simp at at_position
          subst at_position
          rcases earlier with h | ⟨before, hlt, _⟩
          · simp [dimensionErrors, h]
          · omega
      | succ position =>
          simp at at_position
          cases decl with
          | axis _ =>
              have earlier' : name ∈ seen ∨
                  ∃ before < position, rest[before]? = some (.dimension name) := by
                rcases earlier with h | ⟨before, hlt, hat⟩
                · exact .inl h
                · cases before with
                  | zero => simp at hat
                  | succ before => exact .inr ⟨before, by omega, by simpa using hat⟩
              have step := ih (index + 1) seen position at_position earlier'
              rw [show index + 1 + position = index + (position + 1) by omega] at step
              simpa [dimensionErrors] using step
          | dimension first =>
              have earlier' : name ∈ first :: seen ∨
                  ∃ before < position, rest[before]? = some (.dimension name) := by
                rcases earlier with h | ⟨before, hlt, hat⟩
                · exact .inl (List.mem_cons_of_mem _ h)
                · cases before with
                  | zero =>
                      simp at hat
                      subst hat
                      exact .inl List.mem_cons_self
                  | succ before => exact .inr ⟨before, by omega, by simpa using hat⟩
              have step := ih (index + 1) (first :: seen) position at_position earlier'
              rw [show index + 1 + position = index + (position + 1) by omega] at step
              simp [dimensionErrors, step]

/-- The collected set, stated: each invalid declaration of the whole list is
reported at its own index. -/
theorem collected_reports_every_invalid_declaration (decls : List Decl) (position : Nat) :
    (∀ name, decls[position]? = some (.dimension name) →
        (∃ before < position, decls[before]? = some (.dimension name)) →
        .duplicateDimension name position ∈ collectErrors decls) ∧
    (∀ axis name, decls[position]? = some (.axis axis) → axis.dimension = .named name →
        name ∉ dimensionNames decls →
        .unknownDimension name position ∈ collectErrors decls) ∧
    (∀ axis, decls[position]? = some (.axis axis) →
        (∃ before < position, ∃ other : Axis,
          decls[before]? = some (.axis other) ∧ other.name = axis.name) →
        .duplicateAxis axis.name position ∈ collectErrors decls) := by
  refine ⟨fun name hat earlier => ?_, fun axis name hat named missing => ?_,
    fun axis hat earlier => ?_⟩
  · have h := dimensionErrors_reports_duplicate decls 0 [] position name hat (.inr earlier)
    simp only [Nat.zero_add] at h
    exact List.mem_append_left _ h
  · have h := axisErrors_reports_unknown (dimensionNames decls) decls 0 [] position axis name
      hat named missing
    simp only [Nat.zero_add] at h
    exact List.mem_append_right _ h
  · have h := axisErrors_reports_duplicate (dimensionNames decls) decls 0 [] position axis hat
      (.inr earlier)
    simp only [Nat.zero_add] at h
    exact List.mem_append_right _ h

/-- Attribution: every collected dimension error names, at its index, a
dimension declaration whose name was already declared. -/
theorem dimensionErrors_sound (decls : List Decl) (index : Nat) (seen : List String)
    (error : DeclError) (member : error ∈ dimensionErrors decls index seen) :
    ∃ position name, error = .duplicateDimension name (index + position) ∧
      decls[position]? = some (.dimension name) ∧
      (name ∈ seen ∨ ∃ before < position, decls[before]? = some (.dimension name)) := by
  induction decls generalizing index seen with
  | nil => simp [dimensionErrors] at member
  | cons decl rest ih =>
      cases decl with
      | dimension first =>
          simp only [dimensionErrors, List.mem_append] at member
          rcases member with head | tail
          · by_cases h : first ∈ seen
            · simp [h] at head
              exact ⟨0, first, by simp [head], rfl, .inl h⟩
            · simp [h] at head
          · obtain ⟨position, name, herr, hat, earlier⟩ := ih (index + 1) (first :: seen) tail
            refine ⟨position + 1, name, by rw [herr]; congr 1; omega, by simpa using hat, ?_⟩
            rcases earlier with h | ⟨before, hlt, hb⟩
            · rcases List.mem_cons.mp h with heq | h
              · exact .inr ⟨0, by omega, by simp [heq]⟩
              · exact .inl h
            · exact .inr ⟨before + 1, by omega, by simpa using hb⟩
      | axis _ =>
          obtain ⟨position, name, herr, hat, earlier⟩ := ih (index + 1) seen member
          refine ⟨position + 1, name, by rw [herr]; congr 1; omega, by simpa using hat, ?_⟩
          rcases earlier with h | ⟨before, hlt, hb⟩
          · exact .inl h
          · exact .inr ⟨before + 1, by omega, by simpa using hb⟩

/-- Attribution: every collected axis error names, at its index, an axis
declaration that has an undeclared named dimension or a repeated name. -/
theorem axisErrors_sound (dimensions : List String) (decls : List Decl) (index : Nat)
    (seen : List String) (error : DeclError)
    (member : error ∈ axisErrors dimensions decls index seen) :
    ∃ position axis, decls[position]? = some (.axis axis) ∧
      ((∃ name, error = .unknownDimension name (index + position) ∧
          axis.dimension = .named name ∧ name ∉ dimensions) ∨
        (error = .duplicateAxis axis.name (index + position) ∧
          (axis.name ∈ seen ∨ ∃ before < position, ∃ other : Axis,
            decls[before]? = some (.axis other) ∧ other.name = axis.name))) := by
  induction decls generalizing index seen with
  | nil => simp [axisErrors] at member
  | cons decl rest ih =>
      cases decl with
      | dimension _ =>
          obtain ⟨position, axis, hat, kind⟩ := ih (index + 1) seen member
          refine ⟨position + 1, axis, by simpa using hat, ?_⟩
          rw [show index + (position + 1) = index + 1 + position by omega]
          rcases kind with ⟨name, herr, hd, hn⟩ | ⟨herr, earlier⟩
          · exact .inl ⟨name, herr, hd, hn⟩
          · refine .inr ⟨herr, ?_⟩
            rcases earlier with h | ⟨before, hlt, other, hb, hname⟩
            · exact .inl h
            · exact .inr ⟨before + 1, by omega, other, by simpa using hb, hname⟩
      | axis first =>
          simp only [axisErrors, List.mem_append] at member
          rcases member with (unknown | duplicate) | tail
          · cases hd : first.dimension with
            | count _ => simp [unknownErrors, hd] at unknown
            | named name =>
                by_cases hn : name ∈ dimensions
                · simp [unknownErrors, hd, hn] at unknown
                · simp [unknownErrors, hd, hn] at unknown
                  exact ⟨0, first, rfl, .inl ⟨name, by simp [unknown], hd, hn⟩⟩
          · by_cases h : first.name ∈ seen
            · simp [h] at duplicate
              exact ⟨0, first, rfl, .inr ⟨by simp [duplicate], .inl h⟩⟩
            · simp [h] at duplicate
          · obtain ⟨position, axis, hat, kind⟩ := ih (index + 1) (first.name :: seen) tail
            refine ⟨position + 1, axis, by simpa using hat, ?_⟩
            rw [show index + (position + 1) = index + 1 + position by omega]
            rcases kind with ⟨name, herr, hd, hn⟩ | ⟨herr, earlier⟩
            · exact .inl ⟨name, herr, hd, hn⟩
            · refine .inr ⟨herr, ?_⟩
              rcases earlier with h | ⟨before, hlt, other, hb, hname⟩
              · rcases List.mem_cons.mp h with heq | h
                · exact .inr ⟨0, by omega, first, rfl, heq.symm⟩
                · exact .inl h
              · exact .inr ⟨before + 1, by omega, other, by simpa using hb, hname⟩

/-- The collected set is exactly the invalid declarations: every member names
a declaration that is invalid at its own index (with
`collected_reports_every_invalid_declaration`, the converse). -/
theorem collected_errors_are_invalid_declarations (decls : List Decl) (error : DeclError)
    (member : error ∈ collectErrors decls) :
    (∃ position name, error = .duplicateDimension name position ∧
      decls[position]? = some (.dimension name) ∧
      ∃ before < position, decls[before]? = some (.dimension name)) ∨
    (∃ position axis, decls[position]? = some (.axis axis) ∧
      ((∃ name, error = .unknownDimension name position ∧
          axis.dimension = .named name ∧ name ∉ dimensionNames decls) ∨
        (error = .duplicateAxis axis.name position ∧
          ∃ before < position, ∃ other : Axis,
            decls[before]? = some (.axis other) ∧ other.name = axis.name))) := by
  rcases List.mem_append.mp member with dims | axes
  · obtain ⟨position, name, herr, hat, earlier⟩ := dimensionErrors_sound decls 0 [] error dims
    refine .inl ⟨position, name, by simpa using herr, hat, ?_⟩
    simpa using earlier
  · obtain ⟨position, axis, hat, kind⟩ :=
      axisErrors_sound (dimensionNames decls) decls 0 [] error axes
    refine .inr ⟨position, axis, hat, ?_⟩
    simp only [Nat.zero_add] at kind
    rcases kind with unknown | ⟨herr, earlier⟩
    · exact .inl unknown
    · exact .inr ⟨herr, by simpa using earlier⟩

-- V04 P20: both undeclared dimensions are named, each at its own index.
example : collectErrors [.axis ⟨"a", .named "M1"⟩, .axis ⟨"b", .named "M2"⟩] =
    [.unknownDimension "M1" 0, .unknownDimension "M2" 1] := by decide
example : firstError [.axis ⟨"a", .named "M1"⟩, .axis ⟨"b", .named "M2"⟩] =
    some (.unknownDimension "M1" 0) := by decide
-- The mixed row of Rust's `collects_every_invalid_declaration_with_its_own_index`.
example : collectErrors [.axis ⟨"x", .named "Missing"⟩, .dimension "Bytes",
    .axis ⟨"x", .named "Gone"⟩, .dimension "Bytes", .axis ⟨"y", .count "Fd"⟩,
    .dimension "Bytes", .axis ⟨"y", .named "Bytes"⟩] =
    [.duplicateDimension "Bytes" 3, .duplicateDimension "Bytes" 5,
      .unknownDimension "Missing" 0, .unknownDimension "Gone" 2, .duplicateAxis "x" 2,
      .duplicateAxis "y" 6] := by decide
example : firstError [.axis ⟨"x", .named "Missing"⟩, .dimension "Bytes",
    .axis ⟨"x", .named "Gone"⟩, .dimension "Bytes", .axis ⟨"y", .count "Fd"⟩,
    .dimension "Bytes", .axis ⟨"y", .named "Bytes"⟩] =
    some (.duplicateDimension "Bytes" 3) := by decide
example : collectErrors [.axis ⟨"m", .named "Bytes"⟩, .dimension "Bytes"] = [] := by decide

end QCore.SourceValidation
