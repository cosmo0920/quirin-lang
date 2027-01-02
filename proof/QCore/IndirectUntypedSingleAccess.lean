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
# Untyped / unclassified single indirect access conformance boundary
(card `W43-INDIRECT-UNTYPED-SINGLE-ACCESS`)

Formalizes the fail-closed conformance boundary for
`W43-INDIRECT-UNTYPED-SINGLE-ACCESS`: a single indirect access (`*B`, `B[I]`,
`B->F`, or `S.F`) is admitted only when both the base and (for member accesses)
the member type are positively classified — specifically:
* `*B` / `B[I]` on an unqualified builtin-scalar pointer (`SCALAR *B` /
  `SCALAR B[N]`);
* `B->F` on a pointer to a single complete non-union `struct` whose member `F`
  is a positively recognized builtin scalar or declared enumeration (`ENUM_ARM`);
* `S.F` on a single complete non-union `struct` object whose member `F` is a
  positively recognized builtin scalar or declared enumeration.

Whenever the base or member cannot be classified — incomplete/forward-declared
struct pointer, `union` or multiply-defined record, `void *` dereference or
unqualified/tracked/aliased `void *` cast, `T **`, `volatile`/`_Atomic` base
or member, unclassified pointer/union/record/opaque member, or type-punned
dereference of a computed `char *` offset — the single access stays refused
fail-closed (`Verdict.unknown`, never `Verdict.safe`).

Corresponds to:
* `crates/qcore-c-gateway/src/typed_field_access.rs`
  (`TypedAccessModel::classify_specifiers_noting`, `scalar_field`,
  `record_definition_is_complete`, `typed_access`)
* `crates/qcore-c-gateway/src/typed_access_path.rs`
  (`ENUM_ARM`, `EnumFacts::is_enum`, `is_scalar`, `Reader::path`)
* `crates/qcore-c-gateway/src/typed_place.rs` (`read_place`, `Refusal`)
* `crates/qcore-c-gateway/src/void_view.rs`
  (`view_of`, `view_position`, `view_has_alias_peers`)
* `crates/qcore-c-gateway/src/union_bitfield.rs` (`MemberStorage`, `Outcome`)
* `crates/qcore-c-gateway/src/pointer_offset_place.rs` (`unwind_offsets`)

Key invariants proved:
1. **Verdict lattice (§L21.2):** `Safe < Pending < Unknown < Unsafe`, and
   `Unknown` never composes to `Safe`.
2. **Fail-closed refusal:** every untyped, incomplete-record, union,
   pointer-to-pointer, qualified, tracked/aliased `void *` cast, unclassified
   member, and type-punned `char *` offset single access yields
   `Verdict.unknown` (never `Verdict.safe`), on both the typed AST route and
   the lexical declaration reader route.
3. **Positive admission and frame preservation:** fully typed scalar reads and
   writes on a complete struct formal or scalar pointer certify `Verdict.safe`
   and preserve all live custody obligations.
-/

namespace QCore.IndirectUntypedSingleAccess

/-! ## 1. Four-value verdict lattice and join (§L21.2) -/

/-- The four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Composition join of two verdicts. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_safe_safe : joinVerdict .safe .safe = .safe := rfl

theorem joinVerdict_unknown_left (v : Verdict) (h : v ≠ .unsafe_) :
    joinVerdict .unknown v = .unknown := by
  cases v <;> simp_all [joinVerdict, verdictRank]

theorem joinVerdict_unknown_right (v : Verdict) (h : v ≠ .unsafe_) :
    joinVerdict v .unknown = .unknown := by
  cases v <;> simp_all [joinVerdict, verdictRank]

theorem joinVerdict_unknown_never_safe_left (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unknown_never_safe_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

/-! ## 2. Base, record, and member type classification -/

/-- Completeness and uniqueness of a record tag's declaration
    (`typed_field_access.rs`: `record.complete && !record.union_tag && record.definitions == 1`). -/
inductive RecordCompleteness where
  /-- Single complete non-union `struct` definition. -/
  | completeStruct
  /-- Forward-declared / incomplete `struct` without a complete body. -/
  | incompleteStruct
  /-- `union` tag (overlapping storage; never a plain struct record). -/
  | unionRecord
  /-- Missing or multiply-defined record tag. -/
  | ambiguousRecord
  deriving DecidableEq, Repr

/-- Declared base type class of the root operand of a single access. -/
inductive BaseTypeClass where
  /-- Unqualified builtin-scalar pointer or array (`SCALAR *B` / `SCALAR B[N]`). -/
  | scalarPointer
  /-- Pointer to a record (`struct T *B` / `union U *B`). -/
  | recordPointer (comp : RecordCompleteness)
  /-- Record object (`struct T S` / `union U S`). -/
  | recordObject (comp : RecordCompleteness)
  /-- `void *` base (names no pointee without a valid untracked view). -/
  | voidPointer
  /-- Multi-level pointer (`T **`), deliberately excluded from scalar single access. -/
  | pointerToPointer
  /-- `volatile` or `_Atomic` qualified pointer base (`REJECTING_QUALIFIERS`). -/
  | qualifiedPointer
  /-- Unclassified / opaque typedef / anonymous aggregate / unread declarator. -/
  | unclassified
  deriving DecidableEq, Repr

/-- Member type class for `B->F` and `S.F` (`typed_access_path.rs` `is_scalar` +
    `ENUM_ARM`, `typed_field_access.rs` `scalar_field`). -/
inductive MemberTypeClass where
  /-- Positively recognized builtin scalar (`int`, `char`, `__SIZE_TYPE__`, etc.). -/
  | builtinScalar
  /-- Positively declared `enum TAG` or direct `EnumType` typedef (`ENUM_ARM`). -/
  | declaredEnum
  /-- Pointer-valued member (e.g. `void *`, `struct Opaque *`, `int *`). -/
  | pointerMember
  /-- Member owned by or typed as a `union` (including union bit-fields). -/
  | unionMember
  /-- Nested non-scalar `struct` member. -/
  | recordMember
  /-- `volatile` or `_Atomic` qualified member. -/
  | qualifiedMember
  /-- Opaque typedef, anonymous inline enum, or unread member. -/
  | unclassifiedMember
  deriving DecidableEq, Repr

/-- Access direction (read or write). -/
inductive AccessDirection where
  | read
  | write
  deriving DecidableEq, Repr

/-- Single indirect access expression form. -/
inductive AccessForm where
  /-- Pointer indirection `*B`. -/
  | deref
  /-- Subscript `B[I]`. -/
  | subscript
  /-- Arrow member selection `B->F`. -/
  | arrow (member : MemberTypeClass)
  /-- Direct member selection `S.F`. -/
  | dot (member : MemberTypeClass)
  /-- Explicit cast of a `void *` base (`*(T *)v` or `((T *)v)->F`) with
      tracked-root / alias-peer / qualifier status (`void_view.rs`). -/
  | castedVoidView (trackedRoot : Bool) (hasAliasPeers : Bool) (qualifiedTarget : Bool)
  /-- Type-punned dereference of a computed `char *` byte offset
      (`*(T *)((char *)p + off)` or `*((char *)s + off)`). -/
  | castedByteOffset
  deriving DecidableEq, Repr

/-- Positive scalar member predicate (`is_scalar` ∨ `ENUM_ARM`). -/
def isAdmittedScalarMember : MemberTypeClass → Bool
  | .builtinScalar => true
  | .declaredEnum => true
  | _ => false

/-- Positive complete non-union struct predicate. -/
def isCompleteStruct : RecordCompleteness → Bool
  | .completeStruct => true
  | _ => false

/-! ## 3. Single-access classification verdict (typed AST and lexical routes) -/

/-- Typed AST single-access classification verdict (`typed_access_path.rs`,
    `void_view.rs`, `union_bitfield.rs`, `pointer_offset_place.rs`). -/
def typedSingleAccessVerdict
    (base : BaseTypeClass) (form : AccessForm) (_dir : AccessDirection) : Verdict :=
  match form with
  | .deref | .subscript =>
      match base with
      | .scalarPointer => .safe
      | _ => .unknown
  | .arrow m =>
      match base with
      | .recordPointer comp =>
          if isCompleteStruct comp && isAdmittedScalarMember m then .safe else .unknown
      | _ => .unknown
  | .dot m =>
      match base with
      | .recordObject comp =>
          if isCompleteStruct comp && isAdmittedScalarMember m then .safe else .unknown
      | _ => .unknown
  | .castedVoidView tracked peers qualified =>
      match base with
      | .voidPointer =>
          if !tracked && !peers && !qualified then .safe else .unknown
      | _ => .unknown
  | .castedByteOffset => .unknown

/-- Lexical declaration-reader single-access verdict (`typed_field_access.rs`):
    strictly refuses `void *` views and computed byte-offset casts in addition
    to all untyped/incomplete/unclassified bases and members. -/
def lexicalSingleAccessVerdict
    (base : BaseTypeClass) (form : AccessForm) (_dir : AccessDirection) : Verdict :=
  match form with
  | .deref | .subscript =>
      match base with
      | .scalarPointer => .safe
      | _ => .unknown
  | .arrow m =>
      match base with
      | .recordPointer comp =>
          if isCompleteStruct comp && isAdmittedScalarMember m then .safe else .unknown
      | _ => .unknown
  | .dot m =>
      match base with
      | .recordObject comp =>
          if isCompleteStruct comp && isAdmittedScalarMember m then .safe else .unknown
      | _ => .unknown
  | .castedVoidView _ _ _ => .unknown
  | .castedByteOffset => .unknown

/-! ### Exact admission characterization -/

theorem typedSingleAccessVerdict_safe_iff
    (base : BaseTypeClass) (form : AccessForm) (dir : AccessDirection) :
    typedSingleAccessVerdict base form dir = .safe ↔
      (form = .deref ∧ base = .scalarPointer) ∨
      (form = .subscript ∧ base = .scalarPointer) ∨
      (∃ m, form = .arrow m ∧ base = .recordPointer .completeStruct ∧
            isAdmittedScalarMember m = true) ∨
      (∃ m, form = .dot m ∧ base = .recordObject .completeStruct ∧
            isAdmittedScalarMember m = true) ∨
      (form = .castedVoidView false false false ∧ base = .voidPointer) := by
  cases form with
  | deref =>
      cases base <;> simp [typedSingleAccessVerdict]
  | subscript =>
      cases base <;> simp [typedSingleAccessVerdict]
  | arrow m =>
      cases base with
      | recordPointer comp =>
          cases comp <;> cases m <;>
            simp [typedSingleAccessVerdict, isCompleteStruct, isAdmittedScalarMember]
      | _ => simp [typedSingleAccessVerdict]
  | dot m =>
      cases base with
      | recordObject comp =>
          cases comp <;> cases m <;>
            simp [typedSingleAccessVerdict, isCompleteStruct, isAdmittedScalarMember]
      | _ => simp [typedSingleAccessVerdict]
  | castedVoidView tracked peers qualified =>
      cases base <;> cases tracked <;> cases peers <;> cases qualified <;>
        simp [typedSingleAccessVerdict]
  | castedByteOffset =>
      simp [typedSingleAccessVerdict]

/-! ## 4. Negative fail-closed controls -/

/-- Incomplete struct pointer `struct Opaque *p; p->f` always refuses
    fail-closed on both routes (read or write). -/
theorem incomplete_struct_arrow_refused (m : MemberTypeClass) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer .incompleteStruct) (.arrow m) dir = .unknown ∧
    lexicalSingleAccessVerdict (.recordPointer .incompleteStruct) (.arrow m) dir = .unknown := by
  cases m <;> exact ⟨rfl, rfl⟩

/-- Incomplete struct object `S.f` always refuses fail-closed. -/
theorem incomplete_struct_dot_refused (m : MemberTypeClass) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordObject .incompleteStruct) (.dot m) dir = .unknown ∧
    lexicalSingleAccessVerdict (.recordObject .incompleteStruct) (.dot m) dir = .unknown := by
  cases m <;> exact ⟨rfl, rfl⟩

/-- `union` record pointer `u->f` refuses scalar single-access classification. -/
theorem union_record_arrow_refused (m : MemberTypeClass) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer .unionRecord) (.arrow m) dir = .unknown ∧
    lexicalSingleAccessVerdict (.recordPointer .unionRecord) (.arrow m) dir = .unknown := by
  cases m <;> exact ⟨rfl, rfl⟩

/-- Ambiguous/multiply-defined record pointer refuses fail-closed. -/
theorem ambiguous_record_arrow_refused (m : MemberTypeClass) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer .ambiguousRecord) (.arrow m) dir = .unknown ∧
    lexicalSingleAccessVerdict (.recordPointer .ambiguousRecord) (.arrow m) dir = .unknown := by
  cases m <;> exact ⟨rfl, rfl⟩

/-- Direct dereference or subscript of `void *` refuses fail-closed. -/
theorem void_pointer_deref_refused (dir : AccessDirection) :
    typedSingleAccessVerdict .voidPointer .deref dir = .unknown ∧
    typedSingleAccessVerdict .voidPointer .subscript dir = .unknown ∧
    lexicalSingleAccessVerdict .voidPointer .deref dir = .unknown := by
  exact ⟨rfl, rfl, rfl⟩

/-- Cast of a tracked `void *` (`void *raw = q_alloc(); *(int *)raw = 42;`)
    refuses fail-closed on both routes. -/
theorem tracked_void_cast_refused (peers qualified : Bool) (dir : AccessDirection) :
    typedSingleAccessVerdict .voidPointer (.castedVoidView true peers qualified) dir = .unknown ∧
    lexicalSingleAccessVerdict .voidPointer (.castedVoidView true peers qualified) dir = .unknown := by
  cases peers <;> cases qualified <;> exact ⟨rfl, rfl⟩

/-- Cast of a `void *` to `struct T *` when an alias peer of `struct T *`
    exists in scope refuses fail-closed (`view_has_alias_peers`). -/
theorem aliased_void_cast_refused (tracked qualified : Bool) (dir : AccessDirection) :
    typedSingleAccessVerdict .voidPointer (.castedVoidView tracked true qualified) dir = .unknown ∧
    lexicalSingleAccessVerdict .voidPointer (.castedVoidView tracked true qualified) dir = .unknown := by
  cases tracked <;> cases qualified <;> exact ⟨rfl, rfl⟩

/-- Cast of a `void *` to a `volatile`/`_Atomic` target refuses fail-closed. -/
theorem qualified_void_cast_refused (tracked peers : Bool) (dir : AccessDirection) :
    typedSingleAccessVerdict .voidPointer (.castedVoidView tracked peers true) dir = .unknown ∧
    lexicalSingleAccessVerdict .voidPointer (.castedVoidView tracked peers true) dir = .unknown := by
  cases tracked <;> cases peers <;> exact ⟨rfl, rfl⟩

/-- Lexical route refuses every `void *` cast regardless of tracking. -/
theorem lexical_void_cast_always_refused
    (base : BaseTypeClass) (tracked peers qualified : Bool) (dir : AccessDirection) :
    lexicalSingleAccessVerdict base (.castedVoidView tracked peers qualified) dir = .unknown := rfl

/-- Pointer-to-pointer (`T **`) dereference/subscript refuses fail-closed. -/
theorem pointer_to_pointer_refused (dir : AccessDirection) :
    typedSingleAccessVerdict .pointerToPointer .deref dir = .unknown ∧
    typedSingleAccessVerdict .pointerToPointer .subscript dir = .unknown := ⟨rfl, rfl⟩

/-- `volatile`/`_Atomic` pointer base refuses fail-closed. -/
theorem qualified_pointer_base_refused (dir : AccessDirection) :
    typedSingleAccessVerdict .qualifiedPointer .deref dir = .unknown ∧
    typedSingleAccessVerdict .qualifiedPointer .subscript dir = .unknown := ⟨rfl, rfl⟩

/-- Unclassified / opaque base refuses every single-access form. -/
theorem unclassified_base_refused (form : AccessForm) (dir : AccessDirection) :
    typedSingleAccessVerdict .unclassified form dir = .unknown ∧
    lexicalSingleAccessVerdict .unclassified form dir = .unknown := by
  cases form <;> exact ⟨rfl, rfl⟩

/-- Pointer-typed member on a complete struct refuses scalar single-access
    classification (`s->ptr`). -/
theorem pointer_member_arrow_refused (comp : RecordCompleteness) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer comp) (.arrow .pointerMember) dir = .unknown ∧
    lexicalSingleAccessVerdict (.recordPointer comp) (.arrow .pointerMember) dir = .unknown := by
  cases comp <;> exact ⟨rfl, rfl⟩

/-- Union-typed member on a complete struct refuses scalar single-access
    classification (`s->u`). -/
theorem union_member_arrow_refused (comp : RecordCompleteness) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer comp) (.arrow .unionMember) dir = .unknown ∧
    lexicalSingleAccessVerdict (.recordPointer comp) (.arrow .unionMember) dir = .unknown := by
  cases comp <;> exact ⟨rfl, rfl⟩

/-- Nested non-scalar record member refuses scalar single-access classification. -/
theorem record_member_arrow_refused (comp : RecordCompleteness) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer comp) (.arrow .recordMember) dir = .unknown := by
  cases comp <;> rfl

/-- `volatile`/`_Atomic` member refuses fail-closed. -/
theorem qualified_member_arrow_refused (comp : RecordCompleteness) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer comp) (.arrow .qualifiedMember) dir = .unknown := by
  cases comp <;> rfl

/-- Unclassified member (opaque typedef, anonymous inline enum, unread field)
    refuses fail-closed. -/
theorem unclassified_member_arrow_refused (comp : RecordCompleteness) (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer comp) (.arrow .unclassifiedMember) dir = .unknown ∧
    lexicalSingleAccessVerdict (.recordPointer comp) (.arrow .unclassifiedMember) dir = .unknown := by
  cases comp <;> exact ⟨rfl, rfl⟩

/-- Type-punned dereference of a computed `char *` offset
    (`*(int *)(buf + off)`, `*((char *)item + off)`) refuses fail-closed for
    every base type and direction on both routes. -/
theorem casted_byte_offset_refused (base : BaseTypeClass) (dir : AccessDirection) :
    typedSingleAccessVerdict base .castedByteOffset dir = .unknown ∧
    lexicalSingleAccessVerdict base .castedByteOffset dir = .unknown := ⟨rfl, rfl⟩

/-! ## 5. Positive controls and custody frame preservation -/

/-- Positive control: builtin-scalar member read/write on a complete struct
    formal certifies `Safe` on both routes. -/
theorem complete_struct_builtin_scalar_arrow_certifies_safe (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .builtinScalar) dir = .safe ∧
    lexicalSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .builtinScalar) dir = .safe :=
  ⟨rfl, rfl⟩

/-- Positive control: declared-enum member read/write (`ENUM_ARM`) on a
    complete struct formal certifies `Safe` on both routes. -/
theorem complete_struct_enum_arrow_certifies_safe (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .declaredEnum) dir = .safe ∧
    lexicalSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .declaredEnum) dir = .safe :=
  ⟨rfl, rfl⟩

/-- Positive control: builtin-scalar member read/write on a complete struct
    object (`S.f`) certifies `Safe`. -/
theorem complete_struct_scalar_dot_certifies_safe (dir : AccessDirection) :
    typedSingleAccessVerdict (.recordObject .completeStruct) (.dot .builtinScalar) dir = .safe :=
  rfl

/-- Positive control: `*p` and `p[i]` on a positively typed scalar pointer
    formal certify `Safe` for both read and write. -/
theorem scalar_pointer_deref_and_subscript_certify_safe (dir : AccessDirection) :
    typedSingleAccessVerdict .scalarPointer .deref dir = .safe ∧
    typedSingleAccessVerdict .scalarPointer .subscript dir = .safe := ⟨rfl, rfl⟩

/-- Positive sequence: reading and writing scalar members on a complete struct
    formal composes to `Verdict.safe`. -/
theorem positive_scalar_read_write_sequence_certifies_safe :
    joinVerdict
      (typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .builtinScalar) .read)
      (typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .builtinScalar) .write) =
    .safe := rfl

/-- Custody frame state: set of live owned allocation identifiers. -/
structure CustodyFrame where
  liveOwned : List Nat
  deriving DecidableEq, Repr

/-- Executing an admitted scalar single access neither acquires nor releases
    any custody identity; a refused access returns `none`. -/
def stepSingleAccess
    (frame : CustodyFrame) (base : BaseTypeClass) (form : AccessForm) (dir : AccessDirection) :
    Option CustodyFrame :=
  if typedSingleAccessVerdict base form dir == .safe then some frame else none

/-- Frame preservation: every admitted scalar single access preserves all live
    custody obligations verbatim. -/
theorem admitted_single_access_preserves_custody_frame
    (f g : CustodyFrame) (base : BaseTypeClass) (form : AccessForm) (dir : AccessDirection)
    (h : stepSingleAccess f base form dir = some g) :
    g.liveOwned = f.liveOwned := by
  unfold stepSingleAccess at h
  by_cases hs : (typedSingleAccessVerdict base form dir == .safe) = true
  · simp [hs] at h
    rw [← h]
  · simp [hs] at h

/-- Any refused single access in a function body poisons the joined verdict so
    the function never certifies `Safe`. -/
theorem refused_single_access_poisons_function_verdict
    (base : BaseTypeClass) (form : AccessForm) (dir : AccessDirection)
    (href : typedSingleAccessVerdict base form dir = .unknown) (other : Verdict) :
    joinVerdict (typedSingleAccessVerdict base form dir) other ≠ .safe := by
  rw [href]
  exact joinVerdict_unknown_never_safe_left other

/-! ## 6. Concrete conformance witness -/

/-- Concrete decidable witness checking all W43-INDIRECT-UNTYPED-SINGLE-ACCESS
    negative and positive controls across both routes. -/
theorem concrete_w43_indirect_untyped_single_access_witness :
    -- Negative controls: incomplete struct, union, tracked/aliased/qualified void* cast
    typedSingleAccessVerdict (.recordPointer .incompleteStruct) (.arrow .builtinScalar) .read = .unknown ∧
    typedSingleAccessVerdict (.recordPointer .incompleteStruct) (.arrow .builtinScalar) .write = .unknown ∧
    typedSingleAccessVerdict (.recordPointer .unionRecord) (.arrow .builtinScalar) .write = .unknown ∧
    typedSingleAccessVerdict .voidPointer (.castedVoidView true false false) .write = .unknown ∧
    typedSingleAccessVerdict .voidPointer (.castedVoidView false true false) .write = .unknown ∧
    typedSingleAccessVerdict .voidPointer (.castedVoidView false false true) .write = .unknown ∧
    lexicalSingleAccessVerdict .voidPointer (.castedVoidView false false false) .read = .unknown ∧
    -- Negative controls: unclassified/pointer/union/volatile members and computed char* offset cast
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .pointerMember) .write = .unknown ∧
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .unionMember) .write = .unknown ∧
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .qualifiedMember) .write = .unknown ∧
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .unclassifiedMember) .read = .unknown ∧
    typedSingleAccessVerdict .scalarPointer .castedByteOffset .read = .unknown ∧
    typedSingleAccessVerdict .scalarPointer .castedByteOffset .write = .unknown ∧
    typedSingleAccessVerdict (.recordPointer .completeStruct) .castedByteOffset .read = .unknown ∧
    -- Positive controls: fully typed scalar read/write on complete struct and scalar pointer
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .builtinScalar) .read = .safe ∧
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .builtinScalar) .write = .safe ∧
    typedSingleAccessVerdict (.recordPointer .completeStruct) (.arrow .declaredEnum) .write = .safe ∧
    typedSingleAccessVerdict .scalarPointer .deref .read = .safe ∧
    typedSingleAccessVerdict .scalarPointer .deref .write = .safe := by
  decide

end QCore.IndirectUntypedSingleAccess
