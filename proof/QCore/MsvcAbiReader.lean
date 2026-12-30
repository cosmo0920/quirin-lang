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

import QCore.TypedefProjection

/-!
# MSVC default-C declarations in the opaque ABI reader

Two additions to `legacy_declared_abi.rs`: exactly one function-prefix
`__cdecl` preserves the already-read parameter/result types, and the closed
`__int64` / `signed __int64` / `unsigned __int64` family has the existing
64-bit scalar projection. `isize` / `usize` assume 64-bit pointers. Ordinary
`long` is read at the analysed unit's own width (LP64 64-bit, LLP64 32-bit,
otherwise unreadable; `readPlainLong`).

These are abstract word counts and convention categories. Compiler language
facts, faithful extraction and Rust correspondence are boundary-28 premises.
No theorem verifies the CRT implementation.
-/
namespace QCore.MsvcAbiReader
open QCore.DeclaredAbiAgreement
open QCore.TypedefProjection

structure IntegerWords where
  sized64 : Nat
  signedWords : Nat
  unsignedWords : Nat
  otherWords : Nat
  deriving DecidableEq, Repr

/-- No mixed arithmetic keywords or repeated/conflicting signs. -/
def read64 (w : IntegerWords) : Projection :=
  if w.sized64 = 1 ∧ w.otherWords = 0 ∧ w.signedWords + w.unsignedWords ≤ 1 then
    if w.unsignedWords = 1 then some [.u64, .usize] else some [.i64, .isize]
  else none

def plain64 : IntegerWords := ⟨1, 0, 0, 0⟩
def signed64 : IntegerWords := ⟨1, 1, 0, 0⟩
def unsigned64 : IntegerWords := ⟨1, 0, 1, 0⟩

theorem the_native_unsigned_size_reading :
    read64 unsigned64 = some [.u64, .usize] := by decide

theorem explicit_and_default_signed_readings :
    read64 plain64 = some [.i64, .isize] ∧
    read64 signed64 = some [.i64, .isize] := by decide

theorem accepted_words_are_exact (w : IntegerWords) (ts : List AbiType)
    (h : read64 w = some ts) :
    w.sized64 = 1 ∧ w.otherWords = 0 ∧ w.signedWords + w.unsignedWords ≤ 1 := by
  by_cases hv : w.sized64 = 1 ∧ w.otherWords = 0 ∧ w.signedWords + w.unsignedWords ≤ 1
  · exact hv
  · simp [read64, hv] at h

theorem a_missing_or_repeated_sized_keyword_refuses (w : IntegerWords)
    (h : w.sized64 ≠ 1) : read64 w = none := by simp [read64, h]

theorem mixed_arithmetic_words_refuse (w : IntegerWords)
    (h : w.otherWords ≠ 0) : read64 w = none := by simp [read64, h]

theorem repeated_or_conflicting_signs_refuse (w : IntegerWords)
    (h : ¬ w.signedWords + w.unsignedWords ≤ 1) : read64 w = none := by
  simp [read64, h]

theorem signedness_and_width_cannot_be_bought :
    admits (read64 signed64) .u64 = false ∧
    admits (read64 unsigned64) .i64 = false ∧
    admits (read64 unsigned64) .u32 = false := by decide

theorem no_sized_integer_reading_is_a_pointer (w : IntegerWords) :
    admits (read64 w) .ptrMut = false ∧
    admits (read64 w) .ptrConst = false ∧
    admits (read64 w) .ptrMutMut = false := by
  unfold read64
  split
  · split <;> decide
  · decide

theorem a_scalar_size_carries_no_owned_result :
    ownedResultAdmissible .u64 = false ∧
    ownedResultAdmissible .usize = false := by decide

theorem borrowed_is_the_only_mode_on_a_native_size (m : Mode) :
    modeAdmissible m .usize = true ↔ m = .borrowed := by
  cases m <;> decide

inductive Convention where
  | defaultC | cdecl | repeatedCdecl | unsupported
  deriving DecidableEq, Repr

/-- Result pointer levels, qualifiers and parameter readings are unchanged
for the default C convention. Unreadable prefixes cannot admit a contract. -/
def readConvention (c : Convention) (d : CDeclaration) : CDeclaration :=
  match c with
  | .defaultC | .cdecl => d
  | .repeatedCdecl | .unsupported => { d with result := none }

theorem cdecl_preserves_the_entire_declaration (d : CDeclaration) :
    readConvention .cdecl d = d := by rfl

theorem default_declarations_keep_their_comparison (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s (readConvention .defaultC d) = DeclaredAbiAgreement.compare s d := by rfl

theorem cdecl_keeps_all_contract_disagreements (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s (readConvention .cdecl d) = DeclaredAbiAgreement.compare s d := by rfl

theorem another_convention_refuses (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s (readConvention .unsupported d) = some .unreadableDeclaration := by
  rfl

theorem repeated_cdecl_refuses (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s (readConvention .repeatedCdecl d) = some .unreadableDeclaration := by
  rfl

/-- Applied independently to each result/parameter position. Ordinary long
must not gain the LP64 reading through a newly readable cdecl declaration. -/
def readType (cdecl ordinaryLong : Bool) (earlier : Projection) : Projection :=
  if cdecl && ordinaryLong then none else earlier

theorem earlier_type_readings_are_preserved (ambiguous : Bool) (p : Projection) :
    readType false ambiguous p = p := by cases ambiguous <;> rfl

theorem an_unambiguous_cdecl_type_preserves_its_reading (p : Projection) :
    readType true false p = p := by rfl

theorem a_target_dependent_long_result_refuses (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s { readConvention .cdecl d with result := readType true true d.result }
      = some .unreadableDeclaration := by rfl

theorem a_target_dependent_long_parameter_refuses :
    DeclaredAbiAgreement.compare ⟨[.usize], .unit, false⟩
      ⟨some [.unit], [readType true true (some [.u64, .usize])], false, false⟩
      = some .unreadableDeclaration := by decide

def memcmpContract : Signature := ⟨[.ptrConst, .ptrConst, .usize], .i32, false⟩
def memcmpDeclaration : CDeclaration :=
  ⟨some [.i32], [some [.ptrConst], some [.ptrConst], read64 unsigned64], false, false⟩

theorem the_native_memcmp_signature_agrees :
    DeclaredAbiAgreement.compare memcmpContract (readConvention .cdecl memcmpDeclaration) = none := by decide

theorem the_same_native_declaration_refuses_a_forged_width :
    DeclaredAbiAgreement.compare { memcmpContract with parameters := [.ptrConst, .ptrConst, .u32] }
      (readConvention .cdecl memcmpDeclaration) = some .parameterType := by decide

theorem the_same_native_declaration_refuses_a_forged_qualifier :
    DeclaredAbiAgreement.compare { memcmpContract with parameters := [.ptrMut, .ptrConst, .usize] }
      (readConvention .cdecl memcmpDeclaration) = some .parameterType := by decide

theorem a_cdecl_pointer_result_cannot_be_hidden_as_unit :
    DeclaredAbiAgreement.compare ⟨[.usize], .unit, false⟩
      (readConvention .cdecl ⟨some [.ptrMut], [read64 unsigned64], false, false⟩)
      = some .returnType := by decide

/-! ### Commits fe9087ae6 and 243d6bb1b: x64-ignored conventions and LLP64 `long`

`read_declaration` counts `__stdcall` and `__fastcall` with `__cdecl`: one
annotation of the three is removed, two refuse. Only 64-bit targets (LP64,
LLP64) are admitted (`QCore.DialectTargetIdentity.admit_iff`), where Clang
ignores `__stdcall` and `__fastcall`, so the annotation changes no type
position. Leading `__declspec(...)` groups immediately preceding the specifier
prefix are validated by `validate_leading_declspecs` (card
`DECLSPEC-PREFIX-PAREN-SKIP`, modelled below). Plain `long` is read at the
analysed unit's own width: 64-bit (LP64), 32-bit (LLP64), and unreadable
otherwise. Duplicate `size_t` typedef readings of `unsigned __int64` and
`unsigned long long` compose to one reading. -/

/-- The calling-convention annotation of one prefix, by keyword count. -/
def conventionOf (cdecl stdcall fastcall : Nat) : Convention :=
  match cdecl + stdcall + fastcall with
  | 0 => .defaultC
  | 1 => .cdecl
  | _ => .repeatedCdecl

theorem one_x64_ignored_convention_preserves (d : CDeclaration) :
    readConvention (conventionOf 0 1 0) d = d ∧ readConvention (conventionOf 0 0 1) d = d := by
  exact ⟨rfl, rfl⟩

theorem an_x64_ignored_convention_keeps_all_disagreements (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s (readConvention (conventionOf 0 1 0) d) =
      DeclaredAbiAgreement.compare s d := rfl

theorem two_conventions_refuse (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s (readConvention (conventionOf 1 1 0) d) =
      some .unreadableDeclaration ∧
    DeclaredAbiAgreement.compare s (readConvention (conventionOf 0 2 0) d) =
      some .unreadableDeclaration := ⟨rfl, rfl⟩

/-- Plain `long` at the unit's plain-long width (`active_plain_long_width`):
`some 64` under LP64, `some 32` under LLP64, `none` otherwise. -/
def readPlainLong (unsigned : Bool) : Option Nat → Projection
  | some 64 => if unsigned then some [.u64, .usize] else some [.i64, .isize]
  | some 32 => if unsigned then some [.u32] else some [.i32]
  | _ => none

theorem lp64_long_keeps_its_reading :
    readPlainLong true (some 64) = read64 unsigned64 ∧
    readPlainLong false (some 64) = read64 plain64 := by decide

theorem llp64_long_cannot_buy_a_64_bit_width (u : Bool) :
    admits (readPlainLong u (some 32)) .u64 = false ∧
    admits (readPlainLong u (some 32)) .usize = false ∧
    admits (readPlainLong u (some 32)) .i64 = false ∧
    admits (readPlainLong u (some 32)) .isize = false := by
  cases u <;> decide

theorem an_unknown_long_width_refuses (u : Bool) (w : Option Nat)
    (h : w ≠ some 64) (h' : w ≠ some 32) : readPlainLong u w = none := by
  unfold readPlainLong
  split <;> simp_all

/-- `unsigned long long` (two `long` words) and `unsigned __int64` read alike,
so their duplicate `size_t` typedef recordings compose. -/
def readLongLong (unsigned : Bool) : Projection :=
  if unsigned then some [.u64, .usize] else some [.i64, .isize]

theorem int64_and_long_long_compose :
    read64 unsigned64 = readLongLong true ∧ read64 plain64 = readLongLong false := by decide

/-- Card **DECLSPEC-PREFIX-PAREN-SKIP**: leading `__declspec(...)` groups
immediately preceding a declaration's specifier prefix are checked against
the closed non-type MSVC set; any unknown or layout-affecting argument
refuses the declaration. -/
def readLeadingDeclspec (knownNonType : Bool) (d : CDeclaration) : CDeclaration :=
  if knownNonType then d else { d with result := none }

theorem unknown_leading_declspec_refuses (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s (readLeadingDeclspec false d)
      = some .unreadableDeclaration := by rfl

theorem known_leading_declspec_preserves_declaration (d : CDeclaration) :
    readLeadingDeclspec true d = d := by rfl

/-- Classification of one parenthesized prefix annotation group walked by
`read_declaration` (`__declspec(...)`, `__attribute__((...))`, or
`__attribute((...))`), whether leading or interleaved inside the specifier
prefix. -/
inductive PrefixAnnotation where
  | knownNeutral
  | typeAltering
  | unknown
  deriving DecidableEq, Repr

/-- Closed admissibility predicate for a single prefix annotation group: only
known ABI-neutral annotations are admitted; type/layout-altering (e.g.
`__attribute__((mode(...)))`, `__declspec(align(...))`) and unknown/malformed
annotations are refused. -/
def prefixAnnotationAdmissible : PrefixAnnotation → Bool
  | .knownNeutral => true
  | .typeAltering | .unknown => false

/-- Every prefix annotation walked across a declaration's specifier prefix must
be individually admissible; any single non-admissible annotation refuses the
declaration with `unreadableDeclaration`. -/
def readPrefixAnnotations (anns : List PrefixAnnotation) (d : CDeclaration) : CDeclaration :=
  if anns.all prefixAnnotationAdmissible then d else { d with result := none }

theorem no_prefix_annotations_preserves (d : CDeclaration) :
    readPrefixAnnotations [] d = d := by rfl

theorem all_neutral_prefix_annotations_preserve
    (anns : List PrefixAnnotation) (d : CDeclaration)
    (h : anns.all prefixAnnotationAdmissible = true) :
    readPrefixAnnotations anns d = d := by
  simp [readPrefixAnnotations, h]

theorem all_neutral_prefix_annotations_keep_disagreements
    (anns : List PrefixAnnotation) (s : Signature) (d : CDeclaration)
    (h : anns.all prefixAnnotationAdmissible = true) :
    DeclaredAbiAgreement.compare s (readPrefixAnnotations anns d) =
      DeclaredAbiAgreement.compare s d := by
  simp [readPrefixAnnotations, h]

theorem any_type_altering_prefix_annotation_refuses
    (anns : List PrefixAnnotation) (s : Signature) (d : CDeclaration)
    (h : PrefixAnnotation.typeAltering ∈ anns) :
    DeclaredAbiAgreement.compare s (readPrefixAnnotations anns d) =
      some .unreadableDeclaration := by
  have hall : anns.all prefixAnnotationAdmissible = false := by
    rw [List.all_eq_false]
    exact ⟨.typeAltering, h, by decide⟩
  simp [readPrefixAnnotations, hall, DeclaredAbiAgreement.compare]

theorem any_unknown_prefix_annotation_refuses
    (anns : List PrefixAnnotation) (s : Signature) (d : CDeclaration)
    (h : PrefixAnnotation.unknown ∈ anns) :
    DeclaredAbiAgreement.compare s (readPrefixAnnotations anns d) =
      some .unreadableDeclaration := by
  have hall : anns.all prefixAnnotationAdmissible = false := by
    rw [List.all_eq_false]
    exact ⟨.unknown, h, by decide⟩
  simp [readPrefixAnnotations, hall, DeclaredAbiAgreement.compare]

theorem mixed_neutral_and_refused_prefix_annotations_refuse
    (s : Signature) (d : CDeclaration) :
    DeclaredAbiAgreement.compare s (readPrefixAnnotations [.knownNeutral, .typeAltering] d) =
      some .unreadableDeclaration ∧
    DeclaredAbiAgreement.compare s (readPrefixAnnotations [.unknown, .knownNeutral] d) =
      some .unreadableDeclaration := ⟨rfl, rfl⟩

theorem prepend_refused_prefix_annotation_refuses
    (a : PrefixAnnotation) (anns : List PrefixAnnotation)
    (s : Signature) (d : CDeclaration)
    (h : prefixAnnotationAdmissible a = false) :
    DeclaredAbiAgreement.compare s (readPrefixAnnotations (a :: anns) d) =
      some .unreadableDeclaration := by
  simp [readPrefixAnnotations, h, DeclaredAbiAgreement.compare]

theorem append_prefix_annotations_refuses_when_either_side_refuses
    (xs ys : List PrefixAnnotation) (s : Signature) (d : CDeclaration)
    (h : xs.all prefixAnnotationAdmissible = false ∨ ys.all prefixAnnotationAdmissible = false) :
    DeclaredAbiAgreement.compare s (readPrefixAnnotations (xs ++ ys) d) =
      some .unreadableDeclaration := by
  rcases h with hx | hy
  · simp [readPrefixAnnotations, hx, DeclaredAbiAgreement.compare]
  · simp [readPrefixAnnotations, hy, DeclaredAbiAgreement.compare]

theorem prefix_annotation_singleton_agrees_with_leading_declspec (d : CDeclaration) :
    readPrefixAnnotations [.knownNeutral] d = readLeadingDeclspec true d ∧
    readPrefixAnnotations [.unknown] d = readLeadingDeclspec false d := ⟨rfl, rfl⟩

end QCore.MsvcAbiReader
