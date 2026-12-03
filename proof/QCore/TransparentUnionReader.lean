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

import QCore.DeclaredAbiAgreement

/-!
# Transparent unions and a leading `__extension__` in the declared-ABI reader

Card **W43-LIBC-ABI-READER-SHAPES** (gateway rule 12u, amended), two steps of
`legacy_declared_abi.rs` / `legacy_transparent_union.rs`:

* a parameter whose type is a GNU transparent union is read as one pointer
  exactly when Clang's AST states a union, its transparent attribute, and
  members that are all pointers to record types of one pointee constness:
  `ptrConst` for a `const` pointee, `ptrMut` otherwise (`projectionOf`).
  Every other union shape, and every result, stays unread;
* one `__extension__` as the first word of a declaration is no part of its
  type; anywhere else it stays a word the reader does not read
  (`readPrefixCard`).

These are abstract facts and word lists. Faithful extraction of Clang's AST
and of the token stream, and the Rust correspondence, are trust boundary 28's
premises; the GCC calling-convention statement (a transparent union argument
is passed as its first member) is a stated compiler premise.
-/
namespace QCore.TransparentUnionReader
open QCore.DeclaredAbiAgreement

/-! ## Transparent unions -/

/-- One member's type as the admission reads it. -/
inductive MemberType where
  /-- A pointer to a record type, its pointee `const` or not. -/
  | recordPointer (constPointee : Bool)
  /-- Anything else Clang printed. -/
  | other
  deriving DecidableEq, Repr

/-- What Clang's AST states about one union typedef. -/
structure UnionFacts where
  union : Bool
  transparent : Bool
  members : List MemberType
  deriving DecidableEq, Repr

/-- A member's pointee constness, when it is a record pointer. -/
def memberConst : MemberType → Option Bool
  | .recordPointer c => some c
  | .other => none

/-- The one pointee constness every member has; `none` for no member, a
non-pointer member, or two constnesses. -/
def commonConst : List MemberType → Option Bool
  | [] => none
  | [m] => memberConst m
  | m :: ms =>
    match memberConst m, commonConst ms with
    | some a, some b => if a = b then some a else none
    | _, _ => none

/-- The pointer a transparent union's facts establish. -/
def projectionOf (f : UnionFacts) : Option AbiType :=
  if f.union = true ∧ f.transparent = true then
    match commonConst f.members with
    | some true => some .ptrConst
    | some false => some .ptrMut
    | none => none
  else none

/-- The projection at one position: a result is the union itself. -/
def readPosition (f : UnionFacts) (result : Bool) : Projection :=
  if result then none else (projectionOf f).map (fun t => [t])

theorem memberConst_eq (m : MemberType) (a : Bool) (h : memberConst m = some a) :
    m = .recordPointer a := by
  cases m with
  | recordPointer d => simp [memberConst] at h; rw [h]
  | other => simp [memberConst] at h

theorem commonConst_spec :
    ∀ (ms : List MemberType) (c : Bool), commonConst ms = some c →
      ms ≠ [] ∧ ∀ m ∈ ms, m = .recordPointer c
  | [], c, h => by simp [commonConst] at h
  | [m], c, h => by
    have hm : memberConst m = some c := by simpa [commonConst] using h
    refine ⟨by simp, ?_⟩
    intro x hx
    simp at hx
    rw [hx]
    exact memberConst_eq m c hm
  | m :: m' :: ms, c, h => by
    have hrec := commonConst_spec (m' :: ms)
    simp only [commonConst] at h
    cases hm : memberConst m with
    | none => rw [hm] at h; simp at h
    | some a =>
      cases hr : commonConst (m' :: ms) with
      | none => rw [hm, hr] at h; simp at h
      | some b =>
        rw [hm, hr] at h
        by_cases hab : a = b
        · have hac : a = c := by simpa [hab] using h
          have hbc : b = c := hab ▸ hac
          have ⟨_, hall⟩ := hrec b hr
          refine ⟨by simp, ?_⟩
          intro x hx
          rcases List.mem_cons.mp hx with hx | hx
          · rw [hx, ← hac]; exact memberConst_eq m a hm
          · rw [← hbc]; exact hall x hx
        · simp [hab] at h

/-- **Exactness**: a projection needs Clang's union and attribute, at least
one member, every member a record pointer of one constness, and is the
pointer of that constness. -/
theorem an_admitted_union_is_one_pointer_exactly (f : UnionFacts) (t : AbiType)
    (h : projectionOf f = some t) :
    f.union = true ∧ f.transparent = true ∧ ∃ c,
      f.members ≠ [] ∧ (∀ m ∈ f.members, m = .recordPointer c) ∧
      t = (if c then .ptrConst else .ptrMut) := by
  unfold projectionOf at h
  split at h
  · rename_i hu
    cases hc : commonConst f.members with
    | none => rw [hc] at h; simp at h
    | some c =>
      have ⟨hne, hall⟩ := commonConst_spec f.members c hc
      rw [hc] at h
      refine ⟨hu.1, hu.2, c, hne, hall, ?_⟩
      cases c <;> simp at h <;> simp [h]
  · simp at h

theorem without_the_transparent_attribute_the_union_refuses (f : UnionFacts)
    (h : f.transparent = false) : projectionOf f = none := by
  simp [projectionOf, h]

theorem a_record_that_is_not_a_union_refuses (f : UnionFacts)
    (h : f.union = false) : projectionOf f = none := by
  simp [projectionOf, h]

theorem a_non_pointer_member_refuses (f : UnionFacts)
    (h : MemberType.other ∈ f.members) : projectionOf f = none := by
  cases hp : projectionOf f with
  | none => rfl
  | some t =>
    have ⟨_, _, c, _, hall, _⟩ := an_admitted_union_is_one_pointer_exactly f t hp
    exact absurd (hall _ h) (by simp)

theorem mixed_pointee_qualification_refuses (f : UnionFacts)
    (hc : MemberType.recordPointer true ∈ f.members)
    (hm : MemberType.recordPointer false ∈ f.members) : projectionOf f = none := by
  cases hp : projectionOf f with
  | none => rfl
  | some t =>
    have ⟨_, _, c, _, hall, _⟩ := an_admitted_union_is_one_pointer_exactly f t hp
    have h1 := hall _ hc
    have h2 := hall _ hm
    simp at h1 h2
    exact absurd (h1.symm.trans h2) (by simp)

theorem a_union_without_members_refuses (u t : Bool) :
    projectionOf ⟨u, t, []⟩ = none := by
  simp [projectionOf, commonConst]

/-- A result never projects: a function returns the union, not a member. -/
theorem a_result_never_projects (f : UnionFacts) : readPosition f true = none := by
  simp [readPosition]

/-- **Only pointers**: the widening adds exactly the two depth-one pointer
spellings, never a scalar, a slot, a function pointer or `va_list`. -/
theorem a_parameter_projection_is_one_depth_one_pointer (f : UnionFacts) (ts : List AbiType)
    (h : readPosition f false = some ts) : ts = [.ptrConst] ∨ ts = [.ptrMut] := by
  simp [readPosition] at h
  obtain ⟨t, ht, rfl⟩ := h
  have ⟨_, _, c, _, _, htc⟩ := an_admitted_union_is_one_pointer_exactly f t ht
  cases c <;> simp at htc <;> simp [htc]

theorem constness_cannot_be_bought (f : UnionFacts) (c : Bool)
    (hall : ∀ m ∈ f.members, m = .recordPointer c) :
    admits (readPosition f false) (if c then .ptrMut else .ptrConst) = false := by
  cases hp : readPosition f false with
  | none => rfl
  | some ts =>
    simp [readPosition] at hp
    obtain ⟨t, ht, rfl⟩ := hp
    have ⟨_, _, d, hne, hall', htd⟩ := an_admitted_union_is_one_pointer_exactly f t ht
    obtain ⟨m, hmem⟩ := List.exists_mem_of_ne_nil f.members hne
    have e1 := hall m hmem
    have e2 := hall' m hmem
    rw [e1] at e2
    simp at e2
    subst e2
    cases c <;> simp [htd, admits] <;> decide

/-! ### The measured shapes and the vectors of the Rust tests -/

def constPtr : MemberType := .recordPointer true
def mutPtr : MemberType := .recordPointer false

/-- glibc's `__CONST_SOCKADDR_ARG` (thirteen `const struct sockaddr_* *`). -/
def constSockaddrArg : UnionFacts := ⟨true, true, List.replicate 13 constPtr⟩
/-- glibc's `__SOCKADDR_ARG` (thirteen `struct sockaddr_* *`). -/
def sockaddrArg : UnionFacts := ⟨true, true, List.replicate 13 mutPtr⟩

/-- `legacy_transparent_union.rs`'s
`the_admission_matches_the_lean_vectors_row_for_row`, row for row. -/
def vectors : List (UnionFacts × Option AbiType) :=
  [ (⟨true, true, [constPtr, constPtr, constPtr]⟩, some .ptrConst)
  , (⟨true, true, [mutPtr, mutPtr]⟩, some .ptrMut)
  , (⟨true, true, [mutPtr]⟩, some .ptrMut)
  , (⟨true, true, [constPtr, mutPtr]⟩, none)
  , (⟨true, true, [mutPtr, .other]⟩, none)
  , (⟨true, false, [constPtr, constPtr]⟩, none)
  , (⟨false, true, [constPtr]⟩, none)
  , (⟨true, true, []⟩, none)
  , (⟨true, true, [.other]⟩, none) ]

theorem the_vectors_hold :
    vectors.all (fun row => projectionOf row.1 == row.2) = true := by decide

theorem the_glibc_unions_are_the_pointers_their_plain_forms_spell :
    readPosition constSockaddrArg false = some [.ptrConst] ∧
    readPosition sockaddrArg false = some [.ptrMut] := by decide

/-- `bind (int, __CONST_SOCKADDR_ARG, socklen_t)` against its declaration. -/
def bindContract : Signature := ⟨[.i32, .ptrConst, .u32], .i32, false⟩
def bindDeclaration : CDeclaration :=
  ⟨some [.i32], [some [.i32], readPosition constSockaddrArg false, some [.u32]], false, false⟩

theorem the_bind_declaration_agrees :
    DeclaredAbiAgreement.compare bindContract bindDeclaration = none := by decide

theorem the_bind_declaration_refuses_a_mutable_address :
    DeclaredAbiAgreement.compare { bindContract with parameters := [.i32, .ptrMut, .u32] }
      bindDeclaration = some .parameterType := by decide

/-- `getpeername (int, __SOCKADDR_ARG, socklen_t *)` against its declaration. -/
def getpeernameDeclaration : CDeclaration :=
  ⟨some [.i32], [some [.i32], readPosition sockaddrArg false, some [.ptrMut]], false, false⟩

theorem the_getpeername_declaration_agrees :
    DeclaredAbiAgreement.compare ⟨[.i32, .ptrMut, .ptrMut], .i32, false⟩
      getpeernameDeclaration = none := by decide

theorem a_refused_union_keeps_the_declaration_unreadable :
    DeclaredAbiAgreement.compare bindContract
      ⟨some [.i32], [some [.i32], readPosition ⟨true, false, [constPtr]⟩ false, some [.u32]],
        false, false⟩ = some .unreadableDeclaration := by decide

/-! ## A leading `__extension__` -/

/-- A declaration's specifier words, abstractly. -/
inductive Word where
  | extension
  | other (n : Nat)
  deriving DecidableEq, Repr

/-- The reader before the card: a prefix holding `__extension__` anywhere is
not read; any other prefix is read by `read`. -/
def readPrefix (read : List Word → Projection) (ws : List Word) : Projection :=
  if Word.extension ∈ ws then none else read ws

/-- The card's step: one `__extension__` as the first word of a declaration
that starts the unit or follows `;`, `{` or `}` (`atStart`), with words after
it, is dropped. -/
def dropLeadingExtension (atStart : Bool) : List Word → List Word
  | .extension :: rest => if atStart = true ∧ rest ≠ [] then rest else .extension :: rest
  | ws => ws

def readPrefixCard (atStart : Bool) (read : List Word → Projection) (ws : List Word) :
    Projection :=
  readPrefix read (dropLeadingExtension atStart ws)

theorem a_leading_extension_reads_the_rest (read : List Word → Projection) (rest : List Word)
    (hne : rest ≠ []) (hfree : Word.extension ∉ rest) :
    readPrefixCard true read (.extension :: rest) = read rest := by
  simp [readPrefixCard, dropLeadingExtension, hne, readPrefix, hfree]

theorem a_prefix_without_extension_is_read_as_before (a : Bool) (read : List Word → Projection)
    (ws : List Word) (h : Word.extension ∉ ws) :
    readPrefixCard a read ws = readPrefix read ws := by
  cases ws with
  | nil => rfl
  | cons w rest =>
    cases w with
    | extension => simp at h
    | other n => rfl

theorem the_step_only_adds (a : Bool) (read : List Word → Projection) (ws : List Word)
    (p : List AbiType) (h : readPrefix read ws = some p) :
    readPrefixCard a read ws = some p := by
  have hfree : Word.extension ∉ ws := by
    intro hm; simp [readPrefix, hm] at h
  rw [a_prefix_without_extension_is_read_as_before a read ws hfree]; exact h

theorem an_extension_not_at_a_declaration_start_refuses (read : List Word → Projection)
    (rest : List Word) : readPrefixCard false read (.extension :: rest) = none := by
  simp [readPrefixCard, dropLeadingExtension, readPrefix]

theorem a_second_extension_refuses (a : Bool) (read : List Word → Projection)
    (rest : List Word) :
    readPrefixCard a read (.extension :: .extension :: rest) = none := by
  cases a <;> simp [readPrefixCard, dropLeadingExtension, readPrefix]

theorem an_interior_extension_refuses (a : Bool) (read : List Word → Projection) (n : Nat)
    (rest : List Word) (h : Word.extension ∈ rest) :
    readPrefixCard a read (.other n :: rest) = none := by
  simp [readPrefixCard, dropLeadingExtension, readPrefix, h]

theorem an_extension_alone_refuses (a : Bool) (read : List Word → Projection) :
    readPrefixCard a read [.extension] = none := by
  cases a <;> simp [readPrefixCard, dropLeadingExtension, readPrefix]

end QCore.TransparentUnionReader
