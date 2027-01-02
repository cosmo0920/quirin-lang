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
# Index-traversal controlling-expression untyped access boundary
(card `W43-INDEX-TRAVERSAL-CONDITION-UNTYPED`)

Formalizes the fail-closed conformance boundary for
`W43-INDEX-TRAVERSAL-CONDITION-UNTYPED`: a controlling expression
(`if`, `while`, `for`, `do`-`while`, `switch`) whose indexed or member access
cannot be typed by the declaration reader stays refused fail-closed (`Unknown`,
never `Safe`), while a controlling expression whose every access is typed as a
scalar access (`*B`, `B[I]`, `B->F`, `S.F`) on a completely read declaration
model with all base dereference obligations discharged certifies `Safe` and
preserves the custody frame.

Corresponds to:
* `crates/qcore-c-gateway/src/typed_field_access.rs`
  (`typed_scalar_condition`, `typed_scalar_condition_with`,
  `typed_operand_expression`, `typed_access`, `computed_pointer_base`,
  `TypedAccessModel::scalar_field`, `FunctionTypes::scalar_element`,
  `FunctionTypes::pointer_kind`, `FunctionTypes::is_readable`)
* `crates/qcore-c-gateway/src/legacy_condition_routes.rs`
  (`Parser::condition_access`, `Parser::condition_access_routes`)
* `crates/qcore-c-gateway/src/legacy_c.rs`
  (controlling-expression lowering for `if`, `while`, `for`, `do`-`while`,
  and `switch`)

Key invariants proved:
1. **Exact admission characterization (`conditionVerdict_safe_iff`):** a
   controlling expression certifies `Verdict.safe` if and only if the
   declaration reader read the function (`readerReadable = true`), the
   condition carries no call or brace (`hasCallOrBrace = false`), it performs
   at least one access (`accesses ≠ []`), every access is classified as a
   typed scalar access (`a.isTypedScalar = true`), and every dereferenced base
   discharges its custody/nullness obligation (`baseObligationsDischarged = true`).
2. **Fail-closed refusal of untyped accesses:** any untyped access in a
   controlling expression — including an untyped `void *` cast
   (`((const char *)p)[i]`, `*(const int *)p`), a computed byte pointer offset
   over a cast/untyped base (`*((const unsigned char *)p + i)`), a multi-level
   pointer base (`char **argv`), a `union` member (`u->x` / `u.x`), a bitfield
   member (`bf->ready`), a member of an incomplete record, an unread typedef,
   or a writing subscript (`buf[i++]`) — yields `Verdict.unknown` across every
   controlling-expression position.
3. **Positive admission and frame preservation:** controlling expressions
   reading typed scalar members (`B->F`, `S.F`) on a complete non-union struct
   or typed scalar elements/dereferences (`B[I]`, `*B`) with discharged base
   obligations certify `Verdict.safe` and preserve the custody frame (no
   binding, live set, or field link is mutated).
4. **Composition:** any refused controlling expression in a function poisons
   the joined function verdict so it can never become `Verdict.safe`.
-/

namespace QCore.IndexTraversalConditionUntyped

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

/-! ## 2. Controlling-expression positions and access typing -/

/-- Every controlling-expression site where `Parser::condition_access` is
    consulted (`if`, `while`, `for`, `do`-`while`, `switch`). -/
inductive ConditionPosition where
  | ifCond
  | whileCond
  | forCond
  | doWhileCond
  | switchExpr
  deriving DecidableEq, Repr

/-- Declaration-reader typing outcome for one memory access inside a
    controlling expression (`typed_field_access.rs::typed_access`). -/
inductive AccessTyping where
  /-- `*B` where `B` is declared `SCALAR *`. -/
  | typedScalarDeref
  /-- `B[I]` where `B` is `SCALAR *` or `SCALAR [N]` and `I` is a write-free
      scalar expression. -/
  | typedScalarSubscript
  /-- `B->F` where `B` is `struct T *`, `struct T` has a single complete
      non-union definition, and `F` is a scalar member. -/
  | typedScalarMemberArrow
  /-- `S.F` where `S` is `struct T`, `struct T` has a single complete
      non-union definition, and `F` is a scalar member. -/
  | typedScalarMemberDot
  /-- Access through an untyped `void *` cast (`((const char *)p)[i]`,
      `*(const int *)p`). -/
  | untypedVoidPtrCast
  /-- Computed byte pointer offset over a cast or untyped base
      (`*((const unsigned char *)p + i)`). -/
  | untypedBytePtrOffset
  /-- Indexed or dereferenced access through a multi-level pointer
      (`char **argv`). -/
  | untypedMultiStar
  /-- Member access on a `union` (`u->x`, `u.x`). -/
  | untypedUnionMember
  /-- Member access on a bitfield (`bf->ready`). -/
  | untypedBitfieldMember
  /-- Member access on an incomplete / forward-declared `struct`. -/
  | untypedIncompleteRecord
  /-- Access depending on an unread typedef or unclassified declaration. -/
  | untypedUnreadTypedef
  /-- Subscript whose index writes (`B[i++]`, `B[i = 0]`), refused by the
      W43-INDEX-TRAVERSAL repair in `typed_access`. -/
  | untypedWritingIndex
  deriving DecidableEq, Repr

/-- Whether the declaration reader commits to this access as a typed scalar
    read (`typed_access` returns `Some`). -/
def AccessTyping.isTypedScalar : AccessTyping → Bool
  | .typedScalarDeref => true
  | .typedScalarSubscript => true
  | .typedScalarMemberArrow => true
  | .typedScalarMemberDot => true
  | .untypedVoidPtrCast => false
  | .untypedBytePtrOffset => false
  | .untypedMultiStar => false
  | .untypedUnionMember => false
  | .untypedBitfieldMember => false
  | .untypedIncompleteRecord => false
  | .untypedUnreadTypedef => false
  | .untypedWritingIndex => false

/-! ## 3. Condition-access gate and custody-frame semantics -/

/-- Facts observed at a controlling expression by `Parser::condition_access`
    and `typed_scalar_condition`. -/
structure ConditionAccessFact where
  /-- Syntactic controlling-expression position. -/
  position : ConditionPosition
  /-- Whether `FunctionTypes::is_readable()` (`types.variables.is_some()`). -/
  readerReadable : Bool
  /-- Whether the condition contains a call, brace, or opaque callee. -/
  hasCallOrBrace : Bool
  /-- Every memory access occurring in the controlling expression. -/
  accesses : List AccessTyping
  /-- Whether every dereferenced base in the condition discharges its
      live/non-null custody obligation at the header. -/
  baseObligationsDischarged : Bool
  deriving DecidableEq, Repr

/-- Pure syntactic/typing admission predicate mirroring
    `Parser::condition_access` + `typed_scalar_condition`. -/
def admitConditionAccess (f : ConditionAccessFact) : Bool :=
  f.readerReadable && !f.hasCallOrBrace && !f.accesses.isEmpty &&
    f.accesses.all AccessTyping.isTypedScalar

/-- Verdict of a controlling expression on the typed condition-read route:
    `Safe` iff the condition is admitted by the declaration reader and all
    base dereference obligations discharge; otherwise fail-closed `Unknown`. -/
def conditionVerdict (f : ConditionAccessFact) : Verdict :=
  if admitConditionAccess f && f.baseObligationsDischarged then .safe else .unknown

/-- Minimal custody frame (live allocation sites and recorded field links)
    carried across a controlling-expression read. -/
structure CustodyFrame where
  live : List Nat
  links : List (Nat × Nat)
  deriving DecidableEq, Repr

/-- Transfer of an admitted typed condition read
    (`LegacyInstruction::IndirectScalarAccess { destination: None, frame: None }`):
    returns `some frame` unchanged when admitted and obligations discharge, or
    `none` (fail-closed refusal) otherwise. -/
def evalConditionRead (f : ConditionAccessFact) (frame : CustodyFrame) : Option CustodyFrame :=
  if admitConditionAccess f && f.baseObligationsDischarged then some frame else none

/-! ## 4. Exact characterization of `Safe` admission -/

theorem conditionVerdict_safe_iff (f : ConditionAccessFact) :
    conditionVerdict f = .safe ↔
      (f.readerReadable = true ∧
       f.hasCallOrBrace = false ∧
       f.accesses ≠ [] ∧
       (∀ a ∈ f.accesses, a.isTypedScalar = true) ∧
       f.baseObligationsDischarged = true) := by
  unfold conditionVerdict admitConditionAccess
  constructor
  · intro h
    by_cases hc :
        (f.readerReadable && !f.hasCallOrBrace && !f.accesses.isEmpty &&
          f.accesses.all AccessTyping.isTypedScalar && f.baseObligationsDischarged) = true
    · simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff,
        List.all_eq_true] at hc
      exact ⟨hc.1.1.1.1, hc.1.1.1.2, hc.1.1.2, hc.1.2, hc.2⟩
    · simp [hc] at h
  · rintro ⟨hr, hcb, hne, hall, hob⟩
    have hne' : (!f.accesses.isEmpty) = true := by
      cases hs : f.accesses with
      | nil => exact absurd hs hne
      | cons _ _ => rfl
    have hall' : f.accesses.all AccessTyping.isTypedScalar = true :=
      List.all_eq_true.mpr hall
    simp [hr, hcb, hne', hall', hob]

/-! ## 5. Fail-closed negative controls -/

/-- If the declaration reader failed to read the function (`is_readable = false`),
    every controlling expression refuses fail-closed. -/
theorem unreadable_declarations_refused (f : ConditionAccessFact)
    (h : f.readerReadable = false) :
    conditionVerdict f = .unknown := by
  unfold conditionVerdict admitConditionAccess
  simp [h]

/-- A controlling expression carrying a call or brace stays refused. -/
theorem call_or_brace_refused (f : ConditionAccessFact)
    (h : f.hasCallOrBrace = true) :
    conditionVerdict f = .unknown := by
  unfold conditionVerdict admitConditionAccess
  simp [h]

/-- A controlling expression with no memory accesses is not admitted by
    `typed_scalar_condition` (`accesses > 0` premise). -/
theorem empty_accesses_refused (f : ConditionAccessFact)
    (h : f.accesses = []) :
    conditionVerdict f = .unknown := by
  unfold conditionVerdict admitConditionAccess
  simp [h]

/-- If ANY access in the controlling expression is not typed as a scalar access
    by the declaration reader, the whole controlling expression refuses
    fail-closed (`Unknown`, never `Safe`). -/
theorem any_untyped_access_refused (f : ConditionAccessFact) (a : AccessTyping)
    (hmem : a ∈ f.accesses) (huntyped : a.isTypedScalar = false) :
    conditionVerdict f = .unknown := by
  unfold conditionVerdict admitConditionAccess
  have hall : f.accesses.all AccessTyping.isTypedScalar = false := by
    rw [List.all_eq_false]
    exact ⟨a, hmem, by simp [huntyped]⟩
  simp [hall]

/-- Negative control: untyped `void *` cast (`((const char *)raw)[i]`,
    `*(const int *)raw`) refuses fail-closed. -/
theorem void_ptr_cast_refused (f : ConditionAccessFact)
    (hmem : .untypedVoidPtrCast ∈ f.accesses) :
    conditionVerdict f = .unknown :=
  any_untyped_access_refused f .untypedVoidPtrCast hmem rfl

/-- Negative control: computed byte pointer offset over a cast/untyped base
    (`*((const unsigned char *)raw + i)`) refuses fail-closed. -/
theorem computed_byte_ptr_offset_refused (f : ConditionAccessFact)
    (hmem : .untypedBytePtrOffset ∈ f.accesses) :
    conditionVerdict f = .unknown :=
  any_untyped_access_refused f .untypedBytePtrOffset hmem rfl

/-- Negative control: multi-level pointer base (`char **argv`) refuses
    fail-closed. -/
theorem multi_star_base_refused (f : ConditionAccessFact)
    (hmem : .untypedMultiStar ∈ f.accesses) :
    conditionVerdict f = .unknown :=
  any_untyped_access_refused f .untypedMultiStar hmem rfl

/-- Negative control: `union` member access (`u->x`, `u.x`) refuses
    fail-closed. -/
theorem union_member_refused (f : ConditionAccessFact)
    (hmem : .untypedUnionMember ∈ f.accesses) :
    conditionVerdict f = .unknown :=
  any_untyped_access_refused f .untypedUnionMember hmem rfl

/-- Negative control: bitfield member access (`bf->ready`) refuses
    fail-closed. -/
theorem bitfield_member_refused (f : ConditionAccessFact)
    (hmem : .untypedBitfieldMember ∈ f.accesses) :
    conditionVerdict f = .unknown :=
  any_untyped_access_refused f .untypedBitfieldMember hmem rfl

/-- Negative control: member of an incomplete record refuses fail-closed. -/
theorem incomplete_record_refused (f : ConditionAccessFact)
    (hmem : .untypedIncompleteRecord ∈ f.accesses) :
    conditionVerdict f = .unknown :=
  any_untyped_access_refused f .untypedIncompleteRecord hmem rfl

/-- Negative control: unread typedef / unclassified access refuses
    fail-closed. -/
theorem unread_typedef_refused (f : ConditionAccessFact)
    (hmem : .untypedUnreadTypedef ∈ f.accesses) :
    conditionVerdict f = .unknown :=
  any_untyped_access_refused f .untypedUnreadTypedef hmem rfl

/-- Negative control: writing subscript (`B[i++]`, `B[i = 0]`) refuses
    fail-closed. -/
theorem writing_index_refused (f : ConditionAccessFact)
    (hmem : .untypedWritingIndex ∈ f.accesses) :
    conditionVerdict f = .unknown :=
  any_untyped_access_refused f .untypedWritingIndex hmem rfl

/-- Negative control: even when all accesses are typed scalar reads, an
    undischarged base dereference obligation (nullable/released base) refuses
    fail-closed. -/
theorem undischarged_base_obligation_refused (f : ConditionAccessFact)
    (h : f.baseObligationsDischarged = false) :
    conditionVerdict f = .unknown := by
  unfold conditionVerdict
  simp [h]

/-! ## 6. Positive controls, composition, and frame preservation -/

/-- Positive control: a controlling expression reading a typed scalar member
    `B->F` on a complete non-union struct with discharged base obligation
    certifies `Safe`. -/
theorem typed_scalar_member_arrow_certifies_safe (pos : ConditionPosition) :
    conditionVerdict
      { position := pos
        readerReadable := true
        hasCallOrBrace := false
        accesses := [.typedScalarMemberArrow]
        baseObligationsDischarged := true } = .safe := by
  rfl

/-- Positive control: a controlling expression reading a typed scalar member
    `S.F` on a complete non-union struct object certifies `Safe`. -/
theorem typed_scalar_member_dot_certifies_safe (pos : ConditionPosition) :
    conditionVerdict
      { position := pos
        readerReadable := true
        hasCallOrBrace := false
        accesses := [.typedScalarMemberDot]
        baseObligationsDischarged := true } = .safe := by
  rfl

/-- Positive control: a controlling expression reading a typed scalar element
    `B[I]` with a write-free scalar index and discharged base obligation
    certifies `Safe`. -/
theorem typed_scalar_subscript_certifies_safe (pos : ConditionPosition) :
    conditionVerdict
      { position := pos
        readerReadable := true
        hasCallOrBrace := false
        accesses := [.typedScalarSubscript]
        baseObligationsDischarged := true } = .safe := by
  rfl

/-- Positive control: a controlling expression reading `*B` on a declared
    `SCALAR *` pointer with discharged base obligation certifies `Safe`. -/
theorem typed_scalar_deref_certifies_safe (pos : ConditionPosition) :
    conditionVerdict
      { position := pos
        readerReadable := true
        hasCallOrBrace := false
        accesses := [.typedScalarDeref]
        baseObligationsDischarged := true } = .safe := by
  rfl

/-- General positive admission: any non-empty combination of typed scalar
    accesses (e.g., `i < rec->len && buf[i] != 0`) certifies `Safe` when the
    function is readable, call/brace-free, and all base obligations discharge. -/
theorem all_typed_scalar_accesses_certify_safe (f : ConditionAccessFact)
    (hr : f.readerReadable = true) (hcb : f.hasCallOrBrace = false)
    (hne : f.accesses ≠ []) (hall : ∀ a ∈ f.accesses, a.isTypedScalar = true)
    (hob : f.baseObligationsDischarged = true) :
    conditionVerdict f = .safe :=
  (conditionVerdict_safe_iff f).mpr ⟨hr, hcb, hne, hall, hob⟩

/-- Frame preservation: an admitted typed condition read changes no live
    allocations and no field links. -/
theorem admitted_condition_read_preserves_custody_frame
    (f : ConditionAccessFact) (frame frame' : CustodyFrame)
    (h : evalConditionRead f frame = some frame') :
    frame' = frame := by
  unfold evalConditionRead at h
  by_cases hc : (admitConditionAccess f && f.baseObligationsDischarged) = true
  · simp [hc] at h
    exact h.symm
  · simp [hc] at h

/-- Any refused controlling expression in a function body poisons the joined
    verdict so the function never certifies `Safe`. -/
theorem refused_condition_poisons_function_verdict (f : ConditionAccessFact)
    (href : conditionVerdict f = .unknown) (other : Verdict) :
    joinVerdict (conditionVerdict f) other ≠ .safe := by
  rw [href]
  exact joinVerdict_unknown_never_safe_left other

/-- Composing two admitted typed controlling expressions stays `Safe`. -/
theorem positive_conditions_compose_safe (f1 f2 : ConditionAccessFact)
    (h1 : conditionVerdict f1 = .safe) (h2 : conditionVerdict f2 = .safe) :
    joinVerdict (conditionVerdict f1) (conditionVerdict f2) = .safe := by
  rw [h1, h2]
  rfl

/-! ## 7. Concrete conformance witness -/

/-- Concrete decidable witness checking all W43-INDEX-TRAVERSAL-CONDITION-UNTYPED
    negative fail-closed controls and positive controls across `if`, `while`,
    and `for`. -/
theorem concrete_w43_index_traversal_condition_untyped_witness :
    -- Negative controls: untyped accesses stay Unknown even when readable and obligations hold.
    conditionVerdict ⟨.ifCond, true, false, [.untypedVoidPtrCast], true⟩ = .unknown ∧
    conditionVerdict ⟨.whileCond, true, false, [.untypedVoidPtrCast], true⟩ = .unknown ∧
    conditionVerdict ⟨.ifCond, true, false, [.untypedBytePtrOffset], true⟩ = .unknown ∧
    conditionVerdict ⟨.forCond, true, false, [.untypedBytePtrOffset], true⟩ = .unknown ∧
    conditionVerdict ⟨.ifCond, true, false, [.untypedUnionMember], true⟩ = .unknown ∧
    conditionVerdict ⟨.whileCond, true, false, [.untypedBitfieldMember], true⟩ = .unknown ∧
    conditionVerdict ⟨.forCond, true, false, [.untypedMultiStar], true⟩ = .unknown ∧
    conditionVerdict ⟨.ifCond, true, false, [.untypedIncompleteRecord], true⟩ = .unknown ∧
    conditionVerdict ⟨.ifCond, true, false, [.typedScalarMemberArrow, .untypedVoidPtrCast], true⟩ = .unknown ∧
    conditionVerdict ⟨.ifCond, false, false, [.typedScalarMemberArrow], true⟩ = .unknown ∧
    -- Positive controls: typed scalar accesses on complete structs/buffers certify Safe.
    conditionVerdict ⟨.ifCond, true, false, [.typedScalarMemberArrow], true⟩ = .safe ∧
    conditionVerdict ⟨.ifCond, true, false, [.typedScalarMemberDot], true⟩ = .safe ∧
    conditionVerdict ⟨.forCond, true, false, [.typedScalarMemberArrow, .typedScalarSubscript], true⟩ = .safe ∧
    conditionVerdict ⟨.whileCond, true, false, [.typedScalarDeref], true⟩ = .safe := by
  decide

end QCore.IndexTraversalConditionUntyped
