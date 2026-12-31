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
# Derived pointer-member, array-member decay, and `&local->field` returns
(card R135-3, gateway rule 119)

Models the parse-time AST confirmation, flow-level clean derived-base
classification, single-formal summary publication, and caller release refusal
for `crates/qcore-c-gateway/src/derived_member_return.rs`.

## What is proved

* **Ordinary CFGs unchanged** (`ordinary_cfg_refuses_derived_member`).
* **AST confirmation is fail-closed** (`stack_local_address_refused`,
  `union_member_refused`, `non_pointer_return_refused`).
* **Tracked local allocations are never admitted** (`tracked_allocation_never_clean`),
  preventing hidden leaks from `p = q_alloc(); return &p->x;`.
* **Unguarded `&local->field` and null-joined bases are refused**
  (`unguarded_address_of_member_refused`, `null_joined_refused`).
* **Multi-formal exits are refused** (`multi_formal_exits_refused`).
* **Published summaries are always `Derived(Borrowed, nullable)` and never `Owned`**
  (`published_summary_is_borrowed_never_owned`), and a caller attempting to free
  the returned pointer is refused (`caller_free_of_derived_member_refused`).

Rust–Lean correspondence is premise 28, maintained by review.
-/

namespace QCore.DerivedMemberReturn

/-- Which of rule 119's return shapes is lowered. -/
inductive MemberReturnKind where
  | member1
  | member2
  | addressOfMember
  /-- Card `AG3-RETURN-MEMBER-ADDRESS-DERIVED`: `&base->field[index]`,
  `index` a pure integer identifier or decimal literal. -/
  | addressOfIndexedMember
  /-- Card FQ-67: `base->field + K`, `K` an integer literal. -/
  | memberOffset
  deriving DecidableEq, Repr

/-- Derived extent in a published summary. -/
inductive Extent where
  | exact
  | interior
  | borrowed
  deriving DecidableEq, Repr

/-- Parameter custody mode in a summary contract. -/
inductive ParamMode where
  | borrowed
  | owned
  | released
  | consumed
  deriving DecidableEq, Repr

/-- Return custody mode in a summary contract. -/
inductive ReturnMode where
  | none
  | owned (nullable : Bool)
  | derived (parameter : Nat) (extent : Extent) (nullable : Bool)
  deriving DecidableEq, Repr

/-- Custody contract published for a function. -/
structure Contract where
  parameters : List ParamMode
  result : ReturnMode
  deriving DecidableEq, Repr

/-- Parse-time and Clang-AST facts checked before emitting `DerivedMemberReturn`. -/
structure AstFacts where
  admitDerived : Bool
  isArrow : Bool
  isNonUnion : Bool
  returnsPointerOrScalarArrayDecay : Bool
  deriving DecidableEq, Repr

/-- Rule 119's parse-time / AST confirmation gate. -/
def confirmsAst (a : AstFacts) : Bool :=
  a.admitDerived && a.isArrow && a.isNonUnion && a.returnsPointerOrScalarArrayDecay

/-- Card `AG3-RETURN-MEMBER-ADDRESS-DERIVED`: `&base->field[index]` is
confirmed only when the base member passes `confirmsAst`, the operator is `&`
over an `ArraySubscriptExpr`, and the index is a pure, side-effect-free integer
atom (`derived_member_return::ast_expr_matches_shape`). -/
def confirmsIndexedAddressAst (a : AstFacts) (isAddressOfSubscript pureIntegerIndex : Bool) : Bool :=
  confirmsAst a && isAddressOfSubscript && pureIntegerIndex

/-- Card FQ-67: `base->field + K` is confirmed only when its left operand is
confirmed as `member1` is, the operator is `+` and the right operand is an
integer literal (`derived_member_return::ast_expr_matches_shape`). -/
def confirmsOffsetAst (a : AstFacts) (isAddition literalOffset : Bool) : Bool :=
  confirmsAst a && isAddition && literalOffset

/-- Card `LOADER-ABI-MODES-REFINEMENT-ORDERING`: an implicit pointer-to-pointer
`BitCast` wrapping a returned member expression (such as `char *` to `void *`
in `ctr_id_get_buf`) is confirmed only when the inner member expression is
confirmed by `confirmsAst`, the cast is an implicit `BitCast`, and both outer
and inner types are non-union pointer types
(`derived_member_return::unwrap_return_pointer_casts`). -/
def confirmsPointerConversionAst (a : AstFacts) (implicitBitCast bothPointerTypes : Bool) : Bool :=
  confirmsAst a && implicitBitCast && bothPointerTypes

/-- Derivation tag of an abstract pointer binding. -/
inductive DerivationTag where
  | identity
  | derivedBorrowed
  | derivedOther
  | mixed
  deriving DecidableEq, Repr

/-- Flow-level state facts for a candidate base variable. -/
structure BaseFacts where
  unmodeled : Bool
  widened : Bool
  unknown : Bool
  singleSite : Option Nat
  inDerivedBases : Bool
  inTrackedResources : Bool
  unresolvedEffect : Bool
  invalidated : Bool
  hasFieldLinks : Bool
  derivation : DerivationTag
  mayBeNull : Bool
  nullJoined : Bool
  deriving DecidableEq, Repr

/-- Flow-level classification of a `DerivedMemberReturn` exit. -/
inductive FlowOutcome where
  | derived (site : Nat)
  | refuse
  deriving DecidableEq, Repr

/-- Whether `b` is a clean name-only derived base (`derived_member_return::clean_derived_base`). -/
def cleanDerivedBase (b : BaseFacts) : Option Nat :=
  if b.unmodeled || b.widened || b.unknown then
    none
  else if !b.inDerivedBases || b.inTrackedResources then
    none
  else if b.unresolvedEffect || b.invalidated || b.hasFieldLinks then
    none
  else
    match b.derivation with
    | .identity | .derivedBorrowed => b.singleSite
    | .derivedOther | .mixed => none

/-- Flow classification (`derived_member_return::classify`). -/
def classifyExit (kind : MemberReturnKind) (b : BaseFacts) : FlowOutcome :=
  match cleanDerivedBase b with
  | none => .refuse
  | some site =>
    if b.nullJoined then
      .refuse
    else
      match kind with
      | .member1 | .member2 | .memberOffset => .derived site
      | .addressOfMember | .addressOfIndexedMember =>
        if b.mayBeNull then .refuse else .derived site

/-- One observed exit in `infer_derived_result_summary`. -/
inductive ExitValue where
  | nullConst
  | derivedFormal (formal : Nat)
  | other
  deriving DecidableEq, Repr

/-- Collect the unique formal referenced across all non-NULL exits, or `none`
    if no exit is derived, any exit is `other`, or two exits disagree. -/
def uniqueFormal (exits : List ExitValue) : Option Nat :=
  let rec go (xs : List ExitValue) (acc : Option Nat) : Option Nat :=
    match xs with
    | [] => acc
    | .nullConst :: rest => go rest acc
    | .other :: _ => none
    | .derivedFormal f :: rest =>
      match acc with
      | none => go rest (some f)
      | some f0 => if f0 == f then go rest (some f0) else none
  go exits none

/-- Summary publication for rule 119: all-borrowed parameters and
    `Derived(Borrowed, nullable)` result over the single unique formal. -/
def publishSummary (arity : Nat) (exits : List ExitValue) : Option Contract :=
  match uniqueFormal exits with
  | some f =>
    if f < arity then
      some {
        parameters := List.replicate arity .borrowed
        result := .derived f .borrowed true
      }
    else
      none
  | none => none

/-- Caller release outcome when a caller passes a function's result to `free`. -/
inductive CallerReleaseOutcome where
  | discharged
  | invalidRelease
  deriving DecidableEq, Repr

/-- Freeing a returned value is discharged only for an `Owned` result. -/
def callerFreeResult (mode : ReturnMode) : CallerReleaseOutcome :=
  match mode with
  | .owned _ => .discharged
  | .none | .derived _ _ _ => .invalidRelease

theorem ordinary_cfg_refuses_derived_member (a : AstFacts)
    (h : a.admitDerived = false) :
    confirmsAst a = false := by
  simp [confirmsAst, h]

theorem stack_local_address_refused (a : AstFacts)
    (h : a.isArrow = false) :
    confirmsAst a = false := by
  simp [confirmsAst, h]

theorem union_member_refused (a : AstFacts)
    (h : a.isNonUnion = false) :
    confirmsAst a = false := by
  simp [confirmsAst, h]

theorem non_pointer_return_refused (a : AstFacts)
    (h : a.returnsPointerOrScalarArrayDecay = false) :
    confirmsAst a = false := by
  simp [confirmsAst, h]

theorem tracked_allocation_never_clean (kind : MemberReturnKind) (b : BaseFacts)
    (h : b.inTrackedResources = true) :
    cleanDerivedBase b = none ∧ classifyExit kind b = .refuse := by
  have hc : cleanDerivedBase b = none := by
    unfold cleanDerivedBase
    by_cases h1 : (b.unmodeled || b.widened || b.unknown) = true
    · simp [h1]
    · simp [h1, h]
  exact ⟨hc, by simp [classifyExit, hc]⟩

theorem unguarded_address_of_member_refused (b : BaseFacts)
    (h : b.mayBeNull = true) :
    classifyExit .addressOfMember b = .refuse := by
  unfold classifyExit
  cases hc : cleanDerivedBase b with
  | none => rfl
  | some s =>
    by_cases hj : b.nullJoined = true
    · simp [hj]
    · simp [hj, h]

theorem null_joined_refused (kind : MemberReturnKind) (b : BaseFacts)
    (h : b.nullJoined = true) :
    classifyExit kind b = .refuse := by
  unfold classifyExit
  cases hc : cleanDerivedBase b with
  | none => rfl
  | some s => simp [h]

theorem multi_formal_exits_refused (arity f1 f2 : Nat) (hneq : f1 ≠ f2) :
    publishSummary arity [.derivedFormal f1, .derivedFormal f2] = none := by
  have hbeq : (f1 == f2) = false := beq_false_of_ne hneq
  simp [publishSummary, uniqueFormal, uniqueFormal.go, hbeq]

theorem published_summary_is_borrowed_never_owned
    (arity : Nat) (exits : List ExitValue) (c : Contract)
    (h : publishSummary arity exits = some c) :
    ∃ f, f < arity ∧
      c.result = .derived f .borrowed true ∧
      c.parameters = List.replicate arity .borrowed := by
  unfold publishSummary at h
  cases hu : uniqueFormal exits with
  | none => simp [hu] at h
  | some f =>
    simp [hu] at h
    rcases h with ⟨hlt, rfl⟩
    exact ⟨f, hlt, rfl, rfl⟩

theorem caller_free_of_derived_member_refused
    (arity : Nat) (exits : List ExitValue) (c : Contract)
    (h : publishSummary arity exits = some c) :
    callerFreeResult c.result = .invalidRelease := by
  rcases published_summary_is_borrowed_never_owned arity exits c h with ⟨f, _, hres, _⟩
  simp [callerFreeResult, hres]

/-! ### Card FQ-67: a literal offset of a member (`MemberOffset`) -/

theorem offset_confirmation_needs_member_confirmation (a : AstFacts) (o l : Bool)
    (h : confirmsOffsetAst a o l = true) : confirmsAst a = true := by
  simp [confirmsOffsetAst] at h
  exact h.1.1

theorem non_literal_offset_refused (a : AstFacts) (o : Bool) :
    confirmsOffsetAst a o false = false := by
  simp [confirmsOffsetAst]

theorem non_addition_offset_refused (a : AstFacts) (l : Bool) :
    confirmsOffsetAst a false l = false := by
  simp [confirmsOffsetAst]

theorem ordinary_cfg_refuses_member_offset (a : AstFacts) (o l : Bool)
    (h : a.admitDerived = false) : confirmsOffsetAst a o l = false := by
  simp [confirmsOffsetAst, confirmsAst, h]

/-- **An offset classifies exactly as the member it offsets**: pointer
arithmetic within the object `base->field` names takes no custody, so every
refusal of `member1` (tracked allocation, null join, unclean base) is a
refusal of `memberOffset`, and nothing else is admitted. -/
theorem member_offset_classifies_as_member1 (b : BaseFacts) :
    classifyExit .memberOffset b = classifyExit .member1 b := by
  unfold classifyExit
  cases cleanDerivedBase b <;> simp

/-! ### Card `LOADER-ABI-MODES-REFINEMENT-ORDERING`: implicit pointer-conversion returns -/

theorem pointer_conversion_needs_member_confirmation (a : AstFacts) (bc pt : Bool)
    (h : confirmsPointerConversionAst a bc pt = true) : confirmsAst a = true := by
  simp [confirmsPointerConversionAst] at h
  exact h.1.1

theorem non_bitcast_pointer_conversion_refused (a : AstFacts) (pt : Bool) :
    confirmsPointerConversionAst a false pt = false := by
  simp [confirmsPointerConversionAst]

theorem non_pointer_bitcast_refused (a : AstFacts) (bc : Bool) :
    confirmsPointerConversionAst a bc false = false := by
  simp [confirmsPointerConversionAst]

theorem ordinary_cfg_refuses_pointer_conversion (a : AstFacts) (bc pt : Bool)
    (h : a.admitDerived = false) : confirmsPointerConversionAst a bc pt = false := by
  simp [confirmsPointerConversionAst, confirmsAst, h]

/-- A pointer-conversion return still publishes `Derived(Borrowed, nullable)`
and never `Owned`, so callers freeing the returned pointer remain refused. -/
theorem pointer_conversion_refuses_caller_free
    (arity : Nat) (exits : List ExitValue) (c : Contract)
    (h : publishSummary arity exits = some c) :
    callerFreeResult c.result = .invalidRelease :=
  caller_free_of_derived_member_refused arity exits c h

/-! ### Card `AG3-RETURN-MEMBER-ADDRESS-DERIVED`: indexed member address (`&p->a[i]`) -/

theorem indexed_address_confirmation_needs_member_confirmation
    (a : AstFacts) (sub idx : Bool)
    (h : confirmsIndexedAddressAst a sub idx = true) :
    confirmsAst a = true := by
  simp [confirmsIndexedAddressAst] at h
  exact h.1.1

theorem non_subscript_indexed_address_refused (a : AstFacts) (idx : Bool) :
    confirmsIndexedAddressAst a false idx = false := by
  simp [confirmsIndexedAddressAst]

theorem impure_or_non_integer_index_refused (a : AstFacts) (sub : Bool) :
    confirmsIndexedAddressAst a sub false = false := by
  simp [confirmsIndexedAddressAst]

theorem ordinary_cfg_refuses_indexed_address (a : AstFacts) (sub idx : Bool)
    (h : a.admitDerived = false) :
    confirmsIndexedAddressAst a sub idx = false := by
  simp [confirmsIndexedAddressAst, confirmsAst, h]

/-- `&base->field[index]` classifies identically to `&base->field`: every
refusal of `addressOfMember` (unguarded nullable base, null-joined base,
tracked allocation, unclean base) is a refusal of `addressOfIndexedMember`. -/
theorem indexed_address_classifies_as_address_of_member (b : BaseFacts) :
    classifyExit .addressOfIndexedMember b = classifyExit .addressOfMember b := by
  unfold classifyExit
  cases cleanDerivedBase b <;> simp

theorem unguarded_indexed_address_refused (b : BaseFacts)
    (h : b.mayBeNull = true) :
    classifyExit .addressOfIndexedMember b = .refuse := by
  rw [indexed_address_classifies_as_address_of_member]
  exact unguarded_address_of_member_refused b h

theorem tracked_allocation_indexed_address_refused (b : BaseFacts)
    (h : b.inTrackedResources = true) :
    classifyExit .addressOfIndexedMember b = .refuse :=
  (tracked_allocation_never_clean .addressOfIndexedMember b h).2

/-- A validated member-address or indexed-member-address return never publishes
`ReturnMode.none`: callers cannot release the base and keep using the interior
address unaccused. -/
theorem member_address_never_publishes_none
    (arity : Nat) (exits : List ExitValue) (c : Contract)
    (h : publishSummary arity exits = some c) :
    c.result ≠ .none := by
  rcases published_summary_is_borrowed_never_owned arity exits c h with ⟨f, _, hres, _⟩
  rw [hres]
  intro hcontra
  cases hcontra

theorem indexed_address_refuses_caller_free
    (arity : Nat) (exits : List ExitValue) (c : Contract)
    (h : publishSummary arity exits = some c) :
    callerFreeResult c.result = .invalidRelease :=
  caller_free_of_derived_member_refused arity exits c h

end QCore.DerivedMemberReturn
