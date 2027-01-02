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
# Function-pointer parameter closure (card CG11-FUNCTION-POINTER-PARAMETER-CLOSURE)

Models the formal-parameter reader (`read_parameters`, `declarator_facts` in
`crates/qcore-c-gateway/src/typed_field_access.rs`), the never-bound closure
(`UntrackedBases::never_bound` in `crates/qcore-c-gateway/src/borrowed_actual.rs`),
and the fail-closed refusal boundaries for functions that declare a
function-pointer parameter such as `void (*g)(void)` or `int (*cb)(int, void *)`
alongside ordinary formals such as `struct S *s`.

Key properties proved:

1. **Sibling preservation**: a well-formed function-pointer parameter
   (whether before or after sibling formals, and including variadic callback
   parameter lists `int (*log)(const char *, ...)`) does not abort reading the
   function's other cleanly declared formals and preserves `never_bound` for
   unrisky siblings.
2. **Opaque function-pointer formal**: the function-pointer parameter itself
   is always recorded as `DeclaredType.opaque` and is omitted from
   `declarator_facts`, so no typed object-access rule admits it.
3. **Fail-closed on malformed formals**: any non-function-pointer parenthesised
   formal or malformed group refuses the entire parameter list (`refused`),
   driving `never_bound` to `false` for every name.
4. **Agreement between `readParams` and `readDeclaratorFacts`**: both readers
   succeed on the exact same parameter lists.
5. **Fail-closed on unsafe uses**: calling an unguarded function-pointer
   parameter, storing it into a tracked record, or accessing a freed or
   unchecked nullable sibling base remains non-`Safe`.
-/

namespace QCore.FunctionPointerParameterClosure

/-- Four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Declared type recorded by `FunctionTypes::read`. -/
inductive DeclaredType where
  | scalar
  | recordPtr (tag : String)
  | opaque
  deriving DecidableEq, Repr

/-- Clean plain formal type (non-parenthesised declarator). -/
inductive PlainType where
  | scalar
  | recordPtr (tag : String)
  | opaque
  deriving DecidableEq, Repr

/-- One top-level formal parameter group in a function definition. -/
inductive FormalGroup where
  /-- A cleanly declared non-parenthesised formal parameter. -/
  | plain (name : String) (ty : PlainType)
  /-- A well-formed function-pointer formal `SPEC+ (* NAME)(P)` (optionally
      with a variadic inner parameter list `...`). -/
  | funcPtr (name : String) (variadicInner : Bool)
  /-- Any malformed or non-fp parenthesised parameter group (e.g. `int (*cb[2])(void)`,
      `int (cb)`, or stray `.` in a plain group). -/
  | malformed
  deriving DecidableEq, Repr

/-- Result of `read_parameters`. -/
inductive ReadResult where
  | readable (env : List (String × DeclaredType))
  | refused
  deriving DecidableEq, Repr

def plainToDeclared : PlainType → DeclaredType
  | .scalar => .scalar
  | .recordPtr tag => .recordPtr tag
  | .opaque => .opaque

def readGroup : FormalGroup → Option (String × DeclaredType)
  | .plain name ty => some (name, plainToDeclared ty)
  | .funcPtr name _ => some (name, .opaque)
  | .malformed => none

/-- Read all formal parameter groups into a `ReadResult` (`read_parameters`). -/
def readParams : List FormalGroup → ReadResult
  | [] => .readable []
  | g :: gs =>
      match readGroup g, readParams gs with
      | some entry, .readable rest => .readable (entry :: rest)
      | _, _ => .refused

def isReadable : ReadResult → Bool
  | .readable _ => true
  | .refused => false

/-- `declarator_facts` on a parameter list: collects plain formal names and
    skips valid function-pointer formals (keeping them opaque/unadmitted),
    refusing (`none`) on any malformed group. -/
def readDeclaratorFacts : List FormalGroup → Option (List String)
  | [] => some []
  | .plain name _ :: gs =>
      match readDeclaratorFacts gs with
      | some rest => some (name :: rest)
      | none => none
  | .funcPtr _ _ :: gs => readDeclaratorFacts gs
  | .malformed :: _ => none

/-- `UntrackedBases::never_bound`: `true` iff the declaration reader succeeded
    and `name` is not in the closure's `risky` set. -/
def neverBound (res : ReadResult) (risky : List String) (name : String) : Bool :=
  match res with
  | .refused => false
  | .readable _ => !(risky.contains name)

/-- Classification of a statement using a sibling base or function-pointer formal. -/
inductive BodyEvent where
  /-- Scalar member access on an untracked, non-freed, non-null sibling formal. -/
  | untrackedSiblingAccess (base : String)
  /-- Direct call through an unguarded function-pointer formal `g()`. -/
  | unguardedFpCall (fp : String)
  /-- Storing a function-pointer formal into a tracked record (`s->cb = g`). -/
  | storeFpIntoTrackedRecord (base : String) (fp : String)
  /-- Accessing a freed tracked base alongside a function-pointer formal. -/
  | accessFreedBase (base : String)
  /-- Accessing an unchecked nullable base alongside a function-pointer formal. -/
  | accessUncheckedNullableBase (base : String)
  deriving DecidableEq, Repr

/-- Fail-closed verdict for a single body event given the parameter-list
    reading and risky set. -/
def decideEvent (res : ReadResult) (risky : List String) : BodyEvent → Verdict
  | .untrackedSiblingAccess base =>
      if neverBound res risky base then .safe else .unknown
  | .unguardedFpCall _ => .unknown
  | .storeFpIntoTrackedRecord _ _ => .unknown
  | .accessFreedBase _ => .unsafeVerdict
  | .accessUncheckedNullableBase _ => .unknown

/-! ### Core theorems -/

/-- `readParams gs` is readable iff no group in `gs` is `.malformed`. -/
theorem readParams_readable_iff (gs : List FormalGroup) :
    isReadable (readParams gs) = true ↔ ∀ g ∈ gs, g ≠ .malformed := by
  induction gs with
  | nil =>
      simp [readParams, isReadable]
  | cons g gs ih =>
      cases g with
      | plain name ty =>
          simp only [readParams, readGroup]
          cases h : readParams gs with
          | readable env =>
              simp only [isReadable, true_iff]
              intro x hx
              cases hx with
              | head => exact FormalGroup.noConfusion
              | tail _ hmem =>
                  have hr : isReadable (readParams gs) = true := by simp [h, isReadable]
                  exact ih.mp hr x hmem
          | refused =>
              simp only [isReadable, Bool.false_eq_true, false_iff]
              intro hall
              have hrest : ∀ x ∈ gs, x ≠ .malformed :=
                fun x hx => hall x (List.mem_cons_of_mem _ hx)
              have hr : isReadable (readParams gs) = true := ih.mpr hrest
              simp [h, isReadable] at hr
      | funcPtr name v =>
          simp only [readParams, readGroup]
          cases h : readParams gs with
          | readable env =>
              simp only [isReadable, true_iff]
              intro x hx
              cases hx with
              | head => exact FormalGroup.noConfusion
              | tail _ hmem =>
                  have hr : isReadable (readParams gs) = true := by simp [h, isReadable]
                  exact ih.mp hr x hmem
          | refused =>
              simp only [isReadable, Bool.false_eq_true, false_iff]
              intro hall
              have hrest : ∀ x ∈ gs, x ≠ .malformed :=
                fun x hx => hall x (List.mem_cons_of_mem _ hx)
              have hr : isReadable (readParams gs) = true := ih.mpr hrest
              simp [h, isReadable] at hr
      | malformed =>
          simp only [readParams, readGroup, isReadable, Bool.false_eq_true, false_iff]
          intro hall
          exact hall .malformed List.mem_cons_self rfl

/-- Any malformed formal refuses the entire parameter list and drives
    `neverBound` to `false` for every name (fail-closed). -/
theorem malformed_refuses_all (gs : List FormalGroup) (hmal : .malformed ∈ gs)
    (risky : List String) (name : String) :
    readParams gs = .refused ∧ neverBound (readParams gs) risky name = false := by
  have hnr : isReadable (readParams gs) = false := by
    cases hr : isReadable (readParams gs) with
    | false => rfl
    | true =>
        have hall := (readParams_readable_iff gs).mp hr
        exact absurd rfl (hall .malformed hmal)
  cases hres : readParams gs with
  | refused =>
      exact ⟨rfl, rfl⟩
  | readable env =>
      simp [hres, isReadable] at hnr

/-- A well-formed function-pointer parameter is always recorded as
    `DeclaredType.opaque`. -/
theorem funcPtr_recorded_as_opaque (gs : List FormalGroup) (env : List (String × DeclaredType))
    (fp : String) (v : Bool)
    (hread : readParams gs = .readable env)
    (hmem : .funcPtr fp v ∈ gs) :
    (fp, .opaque) ∈ env := by
  induction gs generalizing env with
  | nil => cases hmem
  | cons g gs ih =>
      simp only [readParams] at hread
      cases hg : readGroup g with
      | none => simp [hg] at hread
      | some entry =>
          cases hrest : readParams gs with
          | refused => simp [hg, hrest] at hread
          | readable rest =>
              simp [hg, hrest] at hread
              subst hread
              cases hmem with
              | head =>
                  simp [readGroup] at hg
                  subst hg
                  exact List.mem_cons_self
              | tail _ htail =>
                  exact List.mem_cons_of_mem _ (ih rest hrest htail)

/-- Prepending a function-pointer formal preserves readability and every
    sibling's declared type. -/
theorem funcPtr_before_preserves_siblings (gs : List FormalGroup)
    (env : List (String × DeclaredType)) (fp : String) (v : Bool)
    (hread : readParams gs = .readable env) :
    readParams (.funcPtr fp v :: gs) = .readable ((fp, .opaque) :: env) := by
  simp [readParams, readGroup, hread]

/-- Appending a function-pointer formal preserves readability and appends
    `(fp, .opaque)` without altering any sibling's declared type. -/
theorem funcPtr_after_preserves_siblings (gs : List FormalGroup)
    (env : List (String × DeclaredType)) (fp : String) (v : Bool)
    (hread : readParams gs = .readable env) :
    readParams (gs ++ [.funcPtr fp v]) = .readable (env ++ [(fp, .opaque)]) := by
  induction gs generalizing env with
  | nil =>
      simp [readParams, readGroup] at hread ⊢
      subst hread
      rfl
  | cons g gs ih =>
      simp only [List.cons_append, readParams] at hread ⊢
      cases hg : readGroup g with
      | none => simp [hg] at hread
      | some entry =>
          cases hrest : readParams gs with
          | refused => simp [hg, hrest] at hread
          | readable rest =>
              simp [hg, hrest] at hread
              subst hread
              rw [ih rest hrest]
              rfl

/-- Prepending or appending a function-pointer formal preserves `neverBound`
    for every sibling formal. -/
theorem sibling_neverBound_preserved_with_funcPtr (gs : List FormalGroup)
    (env : List (String × DeclaredType)) (fp : String) (v : Bool)
    (risky : List String) (s : String)
    (hread : readParams gs = .readable env)
    (hclean : risky.contains s = false) :
    neverBound (readParams (.funcPtr fp v :: gs)) risky s = true ∧
    neverBound (readParams (gs ++ [.funcPtr fp v])) risky s = true := by
  rw [funcPtr_before_preserves_siblings gs env fp v hread,
      funcPtr_after_preserves_siblings gs env fp v hread]
  unfold neverBound
  rw [hclean]
  exact ⟨rfl, rfl⟩

/-- `readDeclaratorFacts` succeeds on the exact same parameter lists as
    `readParams` (no divergence between the two readers). -/
theorem declaratorFacts_agrees_with_readParams (gs : List FormalGroup) :
    (readDeclaratorFacts gs).isSome = isReadable (readParams gs) := by
  induction gs with
  | nil => rfl
  | cons g gs ih =>
      cases g with
      | plain name ty =>
          simp only [readDeclaratorFacts, readParams, readGroup]
          cases hd : readDeclaratorFacts gs <;> cases hr : readParams gs <;>
            simp [hd, hr, isReadable] at ih ⊢
      | funcPtr name v =>
          simp only [readDeclaratorFacts, readParams, readGroup]
          cases hd : readDeclaratorFacts gs <;> cases hr : readParams gs <;>
            simp [hd, hr, isReadable] at ih ⊢
      | malformed =>
          simp [readDeclaratorFacts, readParams, readGroup, isReadable]

/-- A function-pointer formal is omitted from `readDeclaratorFacts` while
    sibling plain formals are preserved. -/
theorem funcPtr_omitted_from_declaratorFacts (gs : List FormalGroup) (names : List String)
    (fp : String) (v : Bool)
    (h : readDeclaratorFacts gs = some names) :
    readDeclaratorFacts (.funcPtr fp v :: gs) = some names ∧
    readDeclaratorFacts (gs ++ [.funcPtr fp v]) = some names := by
  constructor
  · simp [readDeclaratorFacts, h]
  · induction gs generalizing names with
    | nil =>
        simp [readDeclaratorFacts] at h ⊢
        exact h
    | cons g gs ih =>
        cases g with
        | plain n ty =>
            simp only [List.cons_append, readDeclaratorFacts] at h ⊢
            cases hrest : readDeclaratorFacts gs with
            | none => simp [hrest] at h
            | some rest =>
                simp [hrest] at h
                subst h
                rw [ih rest hrest]
        | funcPtr n v' =>
            simp only [List.cons_append, readDeclaratorFacts] at h ⊢
            exact ih names h
        | malformed =>
            simp [readDeclaratorFacts] at h

/-- Fail-closed: an unguarded call through a function-pointer formal is never `Safe`. -/
theorem unguarded_fp_call_never_safe (res : ReadResult) (risky : List String) (fp : String) :
    decideEvent res risky (.unguardedFpCall fp) ≠ .safe := by
  simp [decideEvent]

/-- Fail-closed: storing a function-pointer formal into a tracked record is never `Safe`. -/
theorem store_fp_into_tracked_never_safe (res : ReadResult) (risky : List String)
    (base fp : String) :
    decideEvent res risky (.storeFpIntoTrackedRecord base fp) ≠ .safe := by
  simp [decideEvent]

/-- Fail-closed: accessing a freed or unchecked nullable base alongside a
    function-pointer formal is never `Safe`. -/
theorem freed_and_nullable_bases_never_safe (res : ReadResult) (risky : List String)
    (base : String) :
    decideEvent res risky (.accessFreedBase base) ≠ .safe ∧
    decideEvent res risky (.accessUncheckedNullableBase base) ≠ .safe := by
  simp [decideEvent]

/-! ### Non-vacuity concrete witnesses -/

/-- `void w(struct S *s, void (*g)(void)) { s->a = 1; }` -> `Safe`. -/
theorem witness_fp_after_sibling_safe :
    decideEvent
      (readParams [.plain "s" (.recordPtr "S"), .funcPtr "g" false])
      []
      (.untrackedSiblingAccess "s") = .safe := by
  decide

/-- `void w(int (*cb)(int, void *), struct S *s) { s->a = 1; }` -> `Safe`. -/
theorem witness_fp_before_sibling_safe :
    decideEvent
      (readParams [.funcPtr "cb" false, .plain "s" (.recordPtr "S")])
      []
      (.untrackedSiblingAccess "s") = .safe := by
  decide

/-- `void w(struct S *s, int (*log)(const char *, ...)) { s->a = 1; }` -> `Safe`. -/
theorem witness_variadic_fp_sibling_safe :
    decideEvent
      (readParams [.plain "s" (.recordPtr "S"), .funcPtr "log" true])
      []
      (.untrackedSiblingAccess "s") = .safe := by
  decide

/-- Malformed sibling formal (`int (*cb[2])(void)`) refuses the whole list -> `Unknown`. -/
theorem witness_malformed_fp_refused :
    decideEvent
      (readParams [.plain "s" (.recordPtr "S"), .malformed])
      []
      (.untrackedSiblingAccess "s") = .unknown := by
  decide

/-- Unguarded call `g()` -> `Unknown`. -/
theorem witness_unguarded_call_unknown :
    decideEvent
      (readParams [.plain "s" (.recordPtr "S"), .funcPtr "g" false])
      []
      (.unguardedFpCall "g") = .unknown := by
  decide

/-- Storing `g` into a tracked record -> `Unknown`. -/
theorem witness_tracked_store_unknown :
    decideEvent
      (readParams [.plain "s" (.recordPtr "S"), .funcPtr "g" false])
      ["s"]
      (.storeFpIntoTrackedRecord "s" "g") = .unknown := by
  decide

end QCore.FunctionPointerParameterClosure
