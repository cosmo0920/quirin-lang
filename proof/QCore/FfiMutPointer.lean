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

import QCore.FfiStructImport

/-!
# Mutable struct pointers on `source.ffi.v1`

Card **W48-QR-FFI-MUT-POINTER**: extends `source.ffi.v1` (`W48-QR-C-STRUCT-IMPORT`
+ `W48-QR-USABLE-RECORDS`) to admit `ptr<mut, c"struct TAG">` / `ptr<mut, T>`
parameters with explicit post-call havoc of the struct's listed fields.

## What is proved

* **Fail-closed immutable refusal.** Passing an immutable binding (`mutable = false`)
  to a `ptr<mut, T>` parameter is refused (`immutable_binding_refused`).
* **Fail-closed type/binding refusal.** Passing a binding of a different struct
  (`mismatched_struct_refused`) or an unbound name (`unbound_arg_refused`) is
  refused.
* **Post-call havoc clears listed-field facts.** After a `ptr<mut, T>` call
  succeeds, every listed field of the mutated binding has abstract value `none`
  (`havoc_clears_all_listed_fields`, `call_mut_ptr_clears_target_fields`), which
  soundly over-approximates any concrete C mutation of listed fields
  (`havoc_sound_overapprox`).
* **Frame preservation.** Unrelated bindings in the environment are untouched
  by the call (`call_mut_ptr_preserves_unrelated_bindings`).
* **Opaque bytes and non-struct pointers remain refused.** A non-struct
  `ptr<mut, ...>` parameter is refused (`non_struct_mut_ptr_refused`), and
  unlisted/opaque fields remain unreachable (`opaque_field_still_unreachable`).
-/

namespace QCore.FfiMutPointer

open QCore.FfiStructImport

/-- Parameter type shapes considered at the `#c_ffi` / `source.ffi.v1` boundary. -/
inductive FfiParamType where
  | scalar : Scalar → FfiParamType
  | byValue : String → FfiParamType
  | constPtr : String → FfiParamType
  | mutPtr : String → FfiParamType
  | mutNonStruct : FfiParamType
  deriving DecidableEq, Repr

/-- Whether a parameter type is admitted on `source.ffi.v1`.
Non-struct mutable pointers (`ptr<mut, u8>`, etc.) are refused fail-closed. -/
def admitParamType : FfiParamType → Bool
  | .scalar _ => true
  | .byValue _ => true
  | .constPtr _ => true
  | .mutPtr _ => true
  | .mutNonStruct => false

/-- Abstract field map for a bound imported record: each listed field maps to
`some v` when its value is known, or `none` when havoc'd / unknown. -/
abbrev FieldMap := List (String × Option Int)

/-- Lookup a field's abstract value in a `FieldMap`. -/
def lookupField : FieldMap → String → Option (Option Int)
  | [], _ => none
  | (k, v) :: rest, name => if k == name then some v else lookupField rest name

/-- Havoc all listed fields of a record: every field becomes `none` (unknown). -/
def havocFields (fields : FieldMap) : FieldMap :=
  fields.map (fun (k, _) => (k, none))

/-- A bound record local in the checker environment. -/
structure RecordBinding where
  structName : String
  mutable : Bool
  fields : FieldMap
  deriving DecidableEq, Repr

/-- The record environment mapping binding names to `RecordBinding`. -/
abbrev Env := List (String × RecordBinding)

/-- Lookup a binding in `Env`. -/
def lookupEnv : Env → String → Option RecordBinding
  | [], _ => none
  | (k, b) :: rest, name => if k == name then some b else lookupEnv rest name

/-- Replace the first binding matching `name` in `Env`. -/
def updateEnv : Env → String → RecordBinding → Env
  | [], _, _ => []
  | (k, b) :: rest, name, b' =>
    if k == name then (k, b') :: rest else (k, b) :: updateEnv rest name b'

/-- Abstract step for passing `argName` to a `ptr<mut, paramStruct>` parameter:
refuses fail-closed (`none`) unless `argName` is a mutable binding of
`paramStruct`, and havocs all listed fields of `argName` on success. -/
def callMutPtr (env : Env) (paramStruct : String) (argName : String) : Option Env :=
  match lookupEnv env argName with
  | none => none
  | some b =>
    if b.structName == paramStruct && b.mutable then
      some (updateEnv env argName { b with fields := havocFields b.fields })
    else
      none

/-- Non-struct `ptr<mut, ...>` parameters remain refused fail-closed. -/
theorem non_struct_mut_ptr_refused :
    admitParamType FfiParamType.mutNonStruct = false := rfl

/-- Passing an immutable binding to `ptr<mut, T>` is refused fail-closed. -/
theorem immutable_binding_refused
    (env : Env) (paramStruct argName : String) (b : RecordBinding)
    (hlookup : lookupEnv env argName = some b)
    (himm : b.mutable = false) :
    callMutPtr env paramStruct argName = none := by
  simp [callMutPtr, hlookup, himm]

/-- Passing a binding of a different struct to `ptr<mut, T>` is refused fail-closed. -/
theorem mismatched_struct_refused
    (env : Env) (paramStruct argName : String) (b : RecordBinding)
    (hlookup : lookupEnv env argName = some b)
    (hmis : b.structName ≠ paramStruct) :
    callMutPtr env paramStruct argName = none := by
  have hbeq : (b.structName == paramStruct) = false := beq_false_of_ne hmis
  simp [callMutPtr, hlookup, hbeq]

/-- Passing an unbound name to `ptr<mut, T>` is refused fail-closed. -/
theorem unbound_arg_refused
    (env : Env) (paramStruct argName : String)
    (hlookup : lookupEnv env argName = none) :
    callMutPtr env paramStruct argName = none := by
  unfold callMutPtr
  rw [hlookup]

/-- Every listed field in `havocFields fields` has no known value (`≠ some (some n)`). -/
theorem havoc_clears_all_listed_fields (fields : FieldMap) (f : String) (n : Int) :
    lookupField (havocFields fields) f ≠ some (some n) := by
  induction fields with
  | nil => simp [havocFields, lookupField]
  | cons entry rest ih =>
    rcases entry with ⟨k, v⟩
    simp only [havocFields, List.map_cons, lookupField]
    split
    · intro h
      injection h with h'
      cases h'
    · exact ih

/-- Soundness predicate: an abstract field value agrees with a concrete integer. -/
def fieldAgrees (abs : Option Int) (conc : Int) : Prop :=
  ∀ n, abs = some n → n = conc

/-- Sound over-approximation: after `havocFields`, every listed field agrees with
any concrete C post-state `c : String → Int`. -/
theorem havoc_sound_overapprox (fields : FieldMap) (c : String → Int) (f : String) :
    ∀ abs, lookupField (havocFields fields) f = some abs → fieldAgrees abs (c f) := by
  intro abs hlook n hsome
  exfalso
  rw [hsome] at hlook
  exact havoc_clears_all_listed_fields fields f n hlook

theorem lookupEnv_updateEnv_same (env : Env) (name : String) (b b' : RecordBinding)
    (hlookup : lookupEnv env name = some b) :
    lookupEnv (updateEnv env name b') name = some b' := by
  induction env with
  | nil => simp [lookupEnv] at hlookup
  | cons entry rest ih =>
    rcases entry with ⟨k, cur⟩
    simp only [lookupEnv] at hlookup
    simp only [updateEnv]
    cases hk : (k == name)
    · rw [hk] at hlookup
      simp only [Bool.false_eq_true, ↓reduceIte, lookupEnv, hk]
      exact ih hlookup
    · simp only [↓reduceIte, lookupEnv, hk]

theorem lookupEnv_updateEnv_other (env : Env) (name other : String) (b' : RecordBinding)
    (hne : other ≠ name) :
    lookupEnv (updateEnv env name b') other = lookupEnv env other := by
  induction env with
  | nil => rfl
  | cons entry rest ih =>
    rcases entry with ⟨k, cur⟩
    simp only [updateEnv]
    cases hk : (k == name)
    · simp only [Bool.false_eq_true, ↓reduceIte, lookupEnv]
      split
      · rfl
      · exact ih
    · have hkn : k = name := eq_of_beq hk
      have hko : (k == other) = false := beq_false_of_ne (hkn ▸ hne.symm)
      simp only [↓reduceIte, lookupEnv, hko, Bool.false_eq_true]

/-- After a successful `ptr<mut, T>` call, the target binding is present with
all pre-call listed-field facts cleared. -/
theorem call_mut_ptr_clears_target_fields
    (env env' : Env) (paramStruct argName : String)
    (hcall : callMutPtr env paramStruct argName = some env') :
    ∃ b', lookupEnv env' argName = some b' ∧
      ∀ f n, lookupField b'.fields f ≠ some (some n) := by
  unfold callMutPtr at hcall
  cases hlookup : lookupEnv env argName with
  | none => simp [hlookup] at hcall
  | some b =>
    simp only [hlookup] at hcall
    split at hcall
    · simp only [Option.some.injEq] at hcall
      subst hcall
      refine ⟨{ b with fields := havocFields b.fields }, ?_, ?_⟩
      · exact lookupEnv_updateEnv_same env argName b _ hlookup
      · intro f n
        exact havoc_clears_all_listed_fields b.fields f n
    · simp at hcall

/-- After a successful `ptr<mut, T>` call, every unrelated binding's facts are preserved. -/
theorem call_mut_ptr_preserves_unrelated_bindings
    (env env' : Env) (paramStruct argName other : String)
    (hcall : callMutPtr env paramStruct argName = some env')
    (hne : other ≠ argName) :
    lookupEnv env' other = lookupEnv env other := by
  unfold callMutPtr at hcall
  cases hlookup : lookupEnv env argName with
  | none => simp [hlookup] at hcall
  | some b =>
    simp only [hlookup] at hcall
    split at hcall
    · simp only [Option.some.injEq] at hcall
      subst hcall
      exact lookupEnv_updateEnv_other env argName other _ hne
    · simp at hcall

/-- Opaque fields remain unreachable (delegating directly to `FfiStructImport`). -/
theorem opaque_field_still_unreachable
    (members : List Member) (listing : List Listed) (fields : List Field)
    (h : checkLayout members listing none = some fields)
    (n : String) (hopaque : n ∉ listing.map (·.name)) :
    read fields n = none :=
  an_opaque_field_is_unreachable members listing fields h n hopaque

-- Non-vacuity witnesses

private def sampleMutRec : RecordBinding :=
  { structName := "Rec", mutable := true, fields := [("len", some 10), ("flags", some 1)] }

private def sampleImmRec : RecordBinding :=
  { structName := "Rec", mutable := false, fields := [("len", some 42), ("flags", some 2)] }

private def sampleEnv : Env :=
  [("r", sampleMutRec), ("other", sampleImmRec)]

/-- Witness: a valid `ptr<mut, Rec>` call succeeds, havocs `r`, and preserves `other`. -/
theorem witness_valid_mut_call :
    callMutPtr sampleEnv "Rec" "r" =
      some [("r", { sampleMutRec with fields := [("len", none), ("flags", none)] }),
            ("other", sampleImmRec)] := rfl

/-- Witness: passing immutable `other` to `ptr<mut, Rec>` is refused. -/
theorem witness_immutable_refused :
    callMutPtr sampleEnv "Rec" "other" = none := rfl

/-- Witness: passing `r` of type `Rec` to `ptr<mut, Other>` is refused. -/
theorem witness_mismatched_struct_refused :
    callMutPtr sampleEnv "Other" "r" = none := rfl

end QCore.FfiMutPointer
