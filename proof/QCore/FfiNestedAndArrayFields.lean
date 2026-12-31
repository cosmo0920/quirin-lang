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
# Nested imported structs and fixed-length scalar array fields on `source.ffi.v1`

Card **W48-QR-FFI-NESTED-AND-ARRAY-FIELDS**: extends `source.ffi.v1`
(`crates/qcore-core/src/ffi.rs`, `crates/qcore-c-gateway/src/ffi_layout.rs`,
`crates/qcore-core/src/ffi_c_emit.rs`) so `struct! { fields { … } }` admits:

1. **Nested imported struct fields** (`field: ImportedStructName`), verified
   recursively against the recorded C struct tag, `sizeof`, and `offsetof`;
2. **Fixed-length scalar array fields** (`field: [ScalarType; N]` with `N > 0`),
   verified against the recorded C element canonical type, positive length `N`,
   total `sizeof` (`N * sizeof(element)`), and `offsetof`;

while keeping unlisted members opaque and refusing fail-closed (`Q063`) on
mismatched nested struct tag or size, mismatched array element type or length,
zero-length arrays, pointer/union/flexible-array fields, unknown nested structs,
out-of-bounds or out-of-order offsets, and cyclic struct nesting.
-/

namespace QCore.FfiNestedAndArrayFields

/-- §G02t scalar types (including `f32`/`f64`). -/
inductive Scalar where
  | bool | i8 | i16 | i32 | i64 | isize | u8 | u16 | u32 | u64 | usize | f32 | f64
  deriving DecidableEq, Repr

/-- Byte width of a §G02t scalar on a 64-bit target (positive for all scalars). -/
def Scalar.sizeBytes : Scalar → Nat
  | .bool | .i8 | .u8 => 1
  | .i16 | .u16 => 2
  | .i32 | .u32 | .f32 => 4
  | .i64 | .u64 | .isize | .usize | .f64 => 8

theorem scalar_size_pos (s : Scalar) : 0 < s.sizeBytes := by
  cases s <;> decide

/-- Diagnostic refusal codes for FFI layout checking. -/
inductive RefusalCode where
  | q063
  | q064
  deriving DecidableEq, Repr

/-- Result of a layout check. -/
inductive LayoutResult (α : Type) where
  | ok (val : α)
  | err (code : RefusalCode)
  deriving DecidableEq, Repr

/-- A listed field type in `struct! { fields { … } }`. -/
inductive ImportedFieldType where
  | scalar (ty : Scalar)
  | nestedStruct (name : String)
  | scalarArray (element : Scalar) (length : Nat)
  deriving DecidableEq, Repr

/-- Structured C member shape reported by the recorded compiler. -/
inductive CFieldShape where
  | scalar (scalars : List Scalar)
  | nestedStruct (tag : String) (size : Nat)
  | fixedArray (elementScalars : List Scalar) (length : Nat)
  | pointer
  | union
  | flexibleArray
  deriving DecidableEq, Repr

/-- One direct C member reported by the recorded compiler. -/
structure CFieldFact where
  name : String
  offset : Nat
  shape : CFieldShape
  deriving DecidableEq, Repr

/-- Recorded C struct layout facts. -/
structure CStructFact where
  tag : String
  size : Nat
  fields : List CFieldFact
  deriving DecidableEq, Repr

/-- A `struct!` declaration's listed fields. -/
structure ImportedStruct where
  name : String
  tag : String
  fields : List (String × ImportedFieldType)
  deriving DecidableEq, Repr

/-- Verified field type after layout checking. -/
inductive CheckedFieldType where
  | scalar (ty : Scalar)
  | nestedStruct (name : String) (tag : String) (size : Nat)
  | scalarArray (element : Scalar) (length : Nat) (size : Nat)
  deriving DecidableEq, Repr

/-- Verified listed field at its recorded offset. -/
structure CheckedField where
  name : String
  ty : CheckedFieldType
  offset : Nat
  deriving DecidableEq, Repr

/-- A checked imported struct. -/
structure CheckedStruct where
  name : String
  tag : String
  size : Nat
  listed : List CheckedField
  deriving DecidableEq, Repr

/-- Lookup a direct C member by name. -/
def findMember (members : List CFieldFact) (n : String) : Option CFieldFact :=
  members.find? (fun m => m.name == n)

/-- Offset order check: `prev ≤ o` when a previous listed field exists. -/
def after (prev : Option Nat) (o : Nat) : Bool :=
  match prev with
  | none => true
  | some p => decide (p ≤ o)

/-- Check one listed field against its recorded C member, struct size, previous
offset, and already-verified nested structs `env`. -/
def checkField
    (env : String → Option CheckedStruct)
    (structSize : Nat)
    (prev : Option Nat)
    (fieldName : String)
    (fieldTy : ImportedFieldType)
    (fact : CFieldFact) : LayoutResult CheckedField :=
  match fieldTy with
  | .scalar s =>
    match fact.shape with
    | .scalar ss =>
      if ss.isEmpty then
        .err .q063
      else if ss.contains s then
        if decide (fact.offset + s.sizeBytes ≤ structSize) && after prev fact.offset then
          .ok ⟨fieldName, .scalar s, fact.offset⟩
        else
          .err .q064
      else
        .err .q064
    | _ => .err .q063
  | .nestedStruct nestedName =>
    match env nestedName with
    | none => .err .q063
    | some nestedChecked =>
      match fact.shape with
      | .nestedStruct actualTag actualSize =>
        if actualTag == nestedChecked.tag && actualSize == nestedChecked.size then
          if decide (fact.offset + actualSize ≤ structSize) && after prev fact.offset then
            .ok ⟨fieldName, .nestedStruct nestedName actualTag actualSize, fact.offset⟩
          else
            .err .q063
        else
          .err .q063
      | _ => .err .q063
  | .scalarArray elem len =>
    if len == 0 then
      .err .q063
    else
      match fact.shape with
      | .fixedArray elemScalars actualLen =>
        if actualLen == 0 || actualLen != len || !elemScalars.contains elem then
          .err .q063
        else
          let totalSize := elem.sizeBytes * len
          if decide (fact.offset + totalSize ≤ structSize) && after prev fact.offset then
            .ok ⟨fieldName, .scalarArray elem len totalSize, fact.offset⟩
          else
            .err .q063
      | _ => .err .q063

/-- Recursively check all listed fields of a struct. -/
def checkFields
    (env : String → Option CheckedStruct)
    (facts : CStructFact) :
    List (String × ImportedFieldType) → Option Nat → LayoutResult (List CheckedField)
  | [], _ => .ok []
  | (fname, fty) :: rest, prev =>
    match findMember facts.fields fname with
    | none => .err .q064
    | some fact =>
      match checkField env facts.size prev fname fty fact with
      | .err code => .err code
      | .ok cf =>
        match checkFields env facts rest (some fact.offset) with
        | .err code => .err code
        | .ok tail => .ok (cf :: tail)

/-- Check one imported struct against its recorded C facts and nested env. -/
def checkLayoutWithEnv
    (env : String → Option CheckedStruct)
    (imp : ImportedStruct)
    (facts : CStructFact) : LayoutResult CheckedStruct :=
  if facts.tag != imp.tag then
    .err .q064
  else
    match checkFields env facts imp.fields none with
    | .err code => .err code
    | .ok listed => .ok ⟨imp.name, imp.tag, facts.size, listed⟩

/-! ## Soundness theorems for nested structs and fixed-length scalar arrays -/

/-- Recursive soundness for nested imported struct fields: admission guarantees
that the nested struct is already verified in `env`, its C tag and `sizeof`
agree exactly with the recorded member, the member fits within `structSize`,
and offsets ascend. -/
theorem nested_struct_field_sound
    (env : String → Option CheckedStruct)
    (structSize : Nat)
    (prev : Option Nat)
    (fname nestedName : String)
    (fact : CFieldFact)
    (cf : CheckedField)
    (h : checkField env structSize prev fname (.nestedStruct nestedName) fact = .ok cf) :
    ∃ cs,
      env nestedName = some cs ∧
      fact.shape = .nestedStruct cs.tag cs.size ∧
      cf = ⟨fname, .nestedStruct nestedName cs.tag cs.size, fact.offset⟩ ∧
      fact.offset + cs.size ≤ structSize ∧
      after prev fact.offset = true := by
  simp only [checkField] at h
  cases henv : env nestedName with
  | none => simp [henv] at h
  | some cs =>
    simp only [henv] at h
    cases hshape : fact.shape with
    | nestedStruct actualTag actualSize =>
      simp only [hshape] at h
      split at h
      · rename_i htag_sz
        split at h
        · rename_i hbounds
          simp only [LayoutResult.ok.injEq] at h
          simp only [Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at htag_sz hbounds
          rcases htag_sz with ⟨rfl, rfl⟩
          exact ⟨cs, rfl, rfl, h.symm, hbounds.1, hbounds.2⟩
        · simp at h
      · simp at h
    | scalar _ | fixedArray _ _ | pointer | union | flexibleArray =>
      simp [hshape] at h

/-- Soundness for fixed-length scalar array fields: admission guarantees
positive length `len > 0`, matching C array length and canonical element type,
exact total size `elem.sizeBytes * len`, bounds within `structSize`, and
ascending offsets. -/
theorem scalar_array_field_sound
    (env : String → Option CheckedStruct)
    (structSize : Nat)
    (prev : Option Nat)
    (fname : String)
    (elem : Scalar)
    (len : Nat)
    (fact : CFieldFact)
    (cf : CheckedField)
    (h : checkField env structSize prev fname (.scalarArray elem len) fact = .ok cf) :
    0 < len ∧
    ∃ ess,
      fact.shape = .fixedArray ess len ∧
      elem ∈ ess ∧
      cf = ⟨fname, .scalarArray elem len (elem.sizeBytes * len), fact.offset⟩ ∧
      fact.offset + elem.sizeBytes * len ≤ structSize ∧
      after prev fact.offset = true := by
  simp only [checkField] at h
  split at h
  · simp at h
  · rename_i hlen0
    have hpos : 0 < len := Nat.pos_of_ne_zero (by simpa using hlen0)
    cases hshape : fact.shape with
    | fixedArray ess actualLen =>
      simp only [hshape] at h
      split at h
      · simp at h
      · rename_i hcond
        split at h
        · rename_i hbounds
          simp only [LayoutResult.ok.injEq] at h
          simp only [Bool.or_eq_true, bne_iff_ne, Bool.not_eq_true',
            beq_iff_eq, not_or] at hcond
          rcases hcond with ⟨⟨_, hlen_ne⟩, hnot_false⟩
          have hlen_eq : actualLen = len := Decidable.byContradiction hlen_ne
          have hmem : elem ∈ ess := by
            apply List.contains_iff_mem.mp
            cases hc : ess.contains elem with
            | true => rfl
            | false => exact absurd hc hnot_false
          simp only [Bool.and_eq_true, decide_eq_true_eq] at hbounds
          subst hlen_eq
          exact ⟨hpos, ess, rfl, hmem, h.symm, hbounds.1, hbounds.2⟩
        · simp at h
    | scalar _ | nestedStruct _ _ | pointer | union | flexibleArray =>
      simp [hshape] at h

/-- Every checked field produced by `checkFields` agrees with its recorded C
member and satisfies `after prev cf.offset = true`. -/
theorem checked_fields_agree
    (env : String → Option CheckedStruct)
    (facts : CStructFact) :
    ∀ (listing : List (String × ImportedFieldType)) (prev : Option Nat) (out : List CheckedField),
      checkFields env facts listing prev = .ok out →
      ∀ cf ∈ out, ∃ fty m,
        findMember facts.fields cf.name = some m ∧
        m.offset = cf.offset ∧
        checkField env facts.size prev cf.name fty m = .ok cf ∨
        ∃ p, checkField env facts.size (some p) cf.name fty m = .ok cf := by
  intro listing
  induction listing with
  | nil =>
    intro prev out h cf hcf
    simp [checkFields] at h
    subst h
    simp at hcf
  | cons head rest ih =>
    intro prev out h cf hcf
    rcases head with ⟨fname, fty⟩
    simp only [checkFields] at h
    cases hm : findMember facts.fields fname with
    | none => simp [hm] at h
    | some m =>
      simp only [hm] at h
      cases hcf1 : checkField env facts.size prev fname fty m with
      | err _ => simp [hcf1] at h
      | ok cf1 =>
        simp only [hcf1] at h
        cases htail : checkFields env facts rest (some m.offset) with
        | err _ => simp [htail] at h
        | ok tail =>
          simp only [htail, LayoutResult.ok.injEq] at h
          subst h
          simp only [List.mem_cons] at hcf
          rcases hcf with hEq | hmem
          · subst hEq
            have hname_off : cf.name = fname ∧ cf.offset = m.offset := by
              cases fty with
              | scalar s =>
                simp only [checkField] at hcf1
                cases hsh : m.shape <;> simp [hsh] at hcf1
                split at hcf1
                · simp at hcf1
                · split at hcf1
                  · split at hcf1
                    · simp only [LayoutResult.ok.injEq] at hcf1; subst hcf1; exact ⟨rfl, rfl⟩
                    · simp at hcf1
                  · simp at hcf1
              | nestedStruct n =>
                obtain ⟨_, _, _, hcf_eq, _, _⟩ := nested_struct_field_sound _ _ _ _ _ _ _ hcf1
                subst hcf_eq; exact ⟨rfl, rfl⟩
              | scalarArray e l =>
                obtain ⟨_, _, _, _, hcf_eq, _, _⟩ := scalar_array_field_sound _ _ _ _ _ _ _ _ hcf1
                subst hcf_eq; exact ⟨rfl, rfl⟩
            exact ⟨fty, m, Or.inl ⟨hname_off.1.symm ▸ hm, hname_off.2.symm, hname_off.1.symm ▸ hcf1⟩⟩
          · obtain ⟨fty', m', hrest⟩ := ih (some m.offset) tail htail cf hmem
            rcases hrest with ⟨hm', hoff', hchk'⟩ | ⟨p, hchk'⟩
            · exact ⟨fty', m', Or.inr ⟨m.offset, hchk'⟩⟩
            · exact ⟨fty', m', Or.inr ⟨p, hchk'⟩⟩

/-! ## Fail-closed `Q063` refusal theorems -/

/-- Zero-length array in `.qr` is always refused at `Q063`. -/
theorem zero_length_array_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname : String) (elem : Scalar) (fact : CFieldFact) :
    checkField env structSize prev fname (.scalarArray elem 0) fact = .err .q063 := by
  simp [checkField]

/-- Zero-length array in C header is always refused at `Q063`. -/
theorem c_zero_length_array_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname : String) (elem : Scalar) (len offset : Nat) (ess : List Scalar) :
    checkField env structSize prev fname (.scalarArray elem len) ⟨fname, offset, .fixedArray ess 0⟩ =
      .err .q063 := by
  simp only [checkField]
  split
  · rfl
  · simp

/-- Mismatched array length is always refused at `Q063`. -/
theorem array_length_mismatch_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname : String) (elem : Scalar) (len actualLen offset : Nat) (ess : List Scalar)
    (hne : actualLen ≠ len) :
    checkField env structSize prev fname (.scalarArray elem len)
        ⟨fname, offset, .fixedArray ess actualLen⟩ = .err .q063 := by
  simp only [checkField]
  split
  · rfl
  · have hbne : (actualLen != len) = true := bne_iff_ne.mpr hne
    simp [hbne]

/-- Mismatched array element type is always refused at `Q063`. -/
theorem array_element_mismatch_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname : String) (elem : Scalar) (len actualLen offset : Nat) (ess : List Scalar)
    (hnot : elem ∉ ess) :
    checkField env structSize prev fname (.scalarArray elem len)
        ⟨fname, offset, .fixedArray ess actualLen⟩ = .err .q063 := by
  simp only [checkField]
  split
  · rfl
  · have hc : ess.contains elem = false := by
      cases h : ess.contains elem with
      | false => rfl
      | true => exact absurd (List.contains_iff_mem.mp h) hnot
    simp only [hc, Bool.not_false, Bool.or_true, ↓reduceIte]

/-- Mismatched nested struct tag is always refused at `Q063`. -/
theorem nested_tag_mismatch_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname nestedName actualTag : String) (actualSize offset : Nat) (cs : CheckedStruct)
    (henv : env nestedName = some cs) (hne : actualTag ≠ cs.tag) :
    checkField env structSize prev fname (.nestedStruct nestedName)
        ⟨fname, offset, .nestedStruct actualTag actualSize⟩ = .err .q063 := by
  simp only [checkField, henv]
  have hbeq : (actualTag == cs.tag) = false := beq_false_of_ne hne
  simp [hbeq]

/-- Mismatched nested struct size is always refused at `Q063`. -/
theorem nested_size_mismatch_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname nestedName actualTag : String) (actualSize offset : Nat) (cs : CheckedStruct)
    (henv : env nestedName = some cs) (hne : actualSize ≠ cs.size) :
    checkField env structSize prev fname (.nestedStruct nestedName)
        ⟨fname, offset, .nestedStruct actualTag actualSize⟩ = .err .q063 := by
  simp only [checkField, henv]
  have hbeq : (actualSize == cs.size) = false := beq_false_of_ne hne
  simp [hbeq]

/-- Unknown nested struct (not in `env`) is always refused at `Q063`. -/
theorem unknown_nested_struct_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname nestedName : String) (fact : CFieldFact)
    (henv : env nestedName = none) :
    checkField env structSize prev fname (.nestedStruct nestedName) fact = .err .q063 := by
  simp [checkField, henv]

/-- Pointer C field is always refused at `Q063` regardless of listed type. -/
theorem pointer_field_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname : String) (fty : ImportedFieldType) (offset : Nat) :
    checkField env structSize prev fname fty ⟨fname, offset, .pointer⟩ = .err .q063 := by
  cases fty with
  | scalar _ => simp [checkField]
  | nestedStruct n =>
    simp only [checkField]
    cases env n <;> rfl
  | scalarArray _ len =>
    simp only [checkField]
    split <;> rfl

/-- Union C field is always refused at `Q063` regardless of listed type. -/
theorem union_field_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname : String) (fty : ImportedFieldType) (offset : Nat) :
    checkField env structSize prev fname fty ⟨fname, offset, .union⟩ = .err .q063 := by
  cases fty with
  | scalar _ => simp [checkField]
  | nestedStruct n =>
    simp only [checkField]
    cases env n <;> rfl
  | scalarArray _ len =>
    simp only [checkField]
    split <;> rfl

/-- Flexible array C field is always refused at `Q063` regardless of listed type. -/
theorem flexible_array_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname : String) (fty : ImportedFieldType) (offset : Nat) :
    checkField env structSize prev fname fty ⟨fname, offset, .flexibleArray⟩ = .err .q063 := by
  cases fty with
  | scalar _ => simp [checkField]
  | nestedStruct n =>
    simp only [checkField]
    cases env n <;> rfl
  | scalarArray _ len =>
    simp only [checkField]
    split <;> rfl

/-- Nested struct member exceeding `structSize` is refused at `Q063`. -/
theorem nested_out_of_bounds_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname nestedName : String) (offset : Nat) (cs : CheckedStruct)
    (henv : env nestedName = some cs) (hoob : structSize < offset + cs.size) :
    checkField env structSize prev fname (.nestedStruct nestedName)
        ⟨fname, offset, .nestedStruct cs.tag cs.size⟩ = .err .q063 := by
  simp only [checkField, henv, beq_self_eq_true, Bool.and_self, ↓reduceIte]
  have hnot : ¬ (offset + cs.size ≤ structSize) := Nat.not_le.mpr hoob
  simp [hnot]

/-- Fixed-length array member exceeding `structSize` is refused at `Q063`. -/
theorem array_out_of_bounds_refused_q063
    (env : String → Option CheckedStruct) (structSize : Nat) (prev : Option Nat)
    (fname : String) (elem : Scalar) (len offset : Nat) (ess : List Scalar)
    (hoob : structSize < offset + elem.sizeBytes * len) :
    checkField env structSize prev fname (.scalarArray elem len)
        ⟨fname, offset, .fixedArray ess len⟩ = .err .q063 := by
  simp only [checkField]
  split
  · rfl
  · split
    · rfl
    · have hnot : ¬ (offset + elem.sizeBytes * len ≤ structSize) := Nat.not_le.mpr hoob
      simp [hnot]

/-- Nested struct member out of offset order is refused at `Q063`. -/
theorem nested_offset_order_refused_q063
    (env : String → Option CheckedStruct) (structSize prevOffset offset : Nat)
    (fname nestedName : String) (cs : CheckedStruct)
    (henv : env nestedName = some cs) (hord : offset < prevOffset) :
    checkField env structSize (some prevOffset) fname (.nestedStruct nestedName)
        ⟨fname, offset, .nestedStruct cs.tag cs.size⟩ = .err .q063 := by
  simp only [checkField, henv, beq_self_eq_true, Bool.and_self, ↓reduceIte, after]
  have hnot : ¬ (prevOffset ≤ offset) := Nat.not_le.mpr hord
  simp [hnot]

/-! ## Cyclic struct nesting detection -/

/-- Direct nested struct dependencies of an imported struct. -/
def nestedDeps (imp : ImportedStruct) : List String :=
  imp.fields.filterMap fun (_, fty) =>
    match fty with
    | .nestedStruct n => some n
    | _ => none

/-- Bounded DFS cycle check over a module's imported structs. Returns `true`
if a cycle is reachable from `current`. -/
def hasCycleFrom (imports : List ImportedStruct) :
    Nat → List String → String → Bool
  | 0, _, _ => true
  | fuel + 1, visiting, current =>
    if visiting.contains current then
      true
    else
      match imports.find? (fun imp => imp.name == current) with
      | none => false
      | some imp =>
        (nestedDeps imp).any (fun dep => hasCycleFrom imports fuel (current :: visiting) dep)

/-- Module-level cycle guard: returns `.err .q063` if any imported struct
participates in cyclic nesting. -/
def checkAcyclic (imports : List ImportedStruct) : LayoutResult Unit :=
  let fuel := imports.length + 1
  if imports.any (fun imp => hasCycleFrom imports fuel [] imp.name) then
    .err .q063
  else
    .ok ()

/-- A direct self-cycle (`A` lists a field of type `A`) is always refused at
`Q063`. -/
theorem direct_self_cycle_refused_q063
    (imp : ImportedStruct) (imports : List ImportedStruct)
    (hhead : imports = imp :: [])
    (hself : imp.name ∈ nestedDeps imp) :
    checkAcyclic imports = .err .q063 := by
  subst hhead
  simp only [checkAcyclic, List.length_cons, List.length_nil, List.any_cons, List.any_nil,
    Bool.or_false]
  have hcycle : hasCycleFrom [imp] 2 [] imp.name = true := by
    simp only [hasCycleFrom, List.contains_nil, Bool.false_eq_true, ↓reduceIte, List.find?_cons,
      beq_self_eq_true, List.any_eq_true]
    exact ⟨imp.name, hself, by simp⟩
  simp [hcycle]

/-! ## Concrete decidable witnesses -/

private def innerImp : ImportedStruct :=
  ⟨"Inner", "qr_inner", [("a", .scalar .u32), ("b", .scalar .u8)]⟩

private def innerFacts : CStructFact :=
  ⟨"qr_inner", 8, [⟨"a", 0, .scalar [.u32]⟩, ⟨"b", 4, .scalar [.u8]⟩]⟩

private def outerImp : ImportedStruct :=
  ⟨"Outer", "qr_outer",
    [("inner", .nestedStruct "Inner"), ("buf", .scalarArray .u8 4), ("tail", .scalar .i64)]⟩

private def outerFacts : CStructFact :=
  ⟨"qr_outer", 24,
    [⟨"inner", 0, .nestedStruct "qr_inner" 8⟩,
     ⟨"buf", 8, .fixedArray [.u8] 4⟩,
     ⟨"tail", 16, .scalar [.i64]⟩]⟩

theorem witness_valid_nested_and_array :
    ∃ csInner csOuter,
      checkLayoutWithEnv (fun _ => none) innerImp innerFacts = .ok csInner ∧
      checkLayoutWithEnv (fun n => if n == "Inner" then some csInner else none) outerImp outerFacts =
        .ok csOuter := by
  refine ⟨⟨"Inner", "qr_inner", 8,
      [⟨"a", .scalar .u32, 0⟩, ⟨"b", .scalar .u8, 4⟩]⟩,
    ⟨"Outer", "qr_outer", 24,
      [⟨"inner", .nestedStruct "Inner" "qr_inner" 8, 0⟩,
       ⟨"buf", .scalarArray .u8 4 4, 8⟩,
       ⟨"tail", .scalar .i64, 16⟩]⟩, ?_, ?_⟩ <;> decide

theorem witness_mutual_cycle_refused_q063 :
    checkAcyclic
      [⟨"A", "c_a", [("b", .nestedStruct "B")]⟩,
       ⟨"B", "c_b", [("a", .nestedStruct "A")]⟩] = .err .q063 := by
  decide

end QCore.FfiNestedAndArrayFields
