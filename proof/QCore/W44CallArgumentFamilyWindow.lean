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

import QCore.CallArgumentAccess

/-!
# Partition between admitted call-argument shapes and fail-closed refused shapes
(card W44-CALL-ARGUMENT-FAMILY-WINDOW)

The abstract classification boundary implemented by
`crates/qcore-c-gateway/src/borrowed_actual.rs` (`untracked_bases`,
`admitted_access`, `borrowed_actual_spans`, `borrowed_actual_base`) and
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs` (`Position`,
`recognise_inner`, `destination_is_exact`, `probe_call_arguments`).

Card **W44-CALL-ARGUMENT-FAMILY-WINDOW** records that W43's narrow shape
classifier filed typed-declarator call statements (`T *x = f(s.f)`,
`int n = f(p->len)`) outside its `call-argument` window (under `chain`), while
the gateway's call-argument route and call stream classify the widened family
uniformly by destination exactness, callee contract position, descriptor
absence, and actual shape:

1. **Admitted call-argument shapes** (`admittedArg`): a simple call statement
   with an exact destination (bare call, plain assignment, typed declarator, or
   element store), reading no tracked descriptor, at a declared `Borrowed`
   position or declared variadic data tail (`Tail`), whose whole actual is one
   of the typed read shapes:
   - a typed scalar access (`p->len`, `s.count`, `a[i] + 1`, `sizeof(T) * p->len`),
   - a typed pointer member read (`p->ptr`, `s.ptr`) on a complete non-union
     struct,
   - a typed pointer element read (`src[i]`, `*src`) over `T **src` with a pure
     scalar index,
   - a typed non-pointer sub-object address (`&p->lock`, `&s.lock`, `&buf[i]`),
   - a C02-P single-hop borrowed actual (`p->f`, `s.f`) on an untracked base.
2. **Fail-closed refused shapes** (`refusedArg`): every call statement with an
   inexact destination (`p->f = g(s.x)`, `arr[i].f = g(s.x)`, braced blocks),
   a tracked descriptor read, an uncontracted callee, a custody-taking position
   (`Owned`, `Consumed`, `Released`, `Out`, `Stored`, `Removed`), an excess
   argument without a declared data tail (`Beyond`), an unreadable function
   declaration table, or an unmodeled actual shape (pointer-member address
   `&p->ptr`, nested call `f(g(p->x))`, arbitrary cast, side-effecting index
   `a[i++]`, `sizeof(*v)`, union/untyped base or member, or depth-exceeding
   chain).

Every refused shape is strictly disjoint from `admittedArg` and stays
fail-closed (`failClosedUnknown`).
-/

namespace QCore.W44CallArgumentFamilyWindow

open QCore.CallArgumentAccess (Position)

/-- Statement form enclosing a contracted call in the W44 call-argument family
window. -/
inductive CallStatementForm where
  /-- Bare call statement: `f(arg);`. -/
  | bareCall
  /-- Plain local assignment from a call: `x = f(arg);`. -/
  | plainAssignmentCall
  /-- Typed declarator initialized by a call: `T *x = f(arg);` or
      `int n = f(arg);` (outside W43's narrow window, inside the widened
      call-stream family). -/
  | typedDeclaratorCall
  /-- Indexed element store from a call: `v[i] = f(arg);`. -/
  | elementStoreCall
  /-- Sub-object destination call: `p->f = g(arg);` or `arr[i].f = g(arg);`
      (rejected by `destination_is_exact` / lexical gate). -/
  | subObjectDestinationCall
  /-- Non-simple or braced statement (e.g., statement expression). -/
  | nonSimpleOrBraced
  deriving DecidableEq, Repr

/-- Whether `form` fell inside W43's narrow `call-argument` classifier window. -/
def inW43NarrowWindow : CallStatementForm → Bool
  | .bareCall => true
  | .plainAssignmentCall => true
  | .elementStoreCall => true
  | .typedDeclaratorCall => false
  | .subObjectDestinationCall => false
  | .nonSimpleOrBraced => false

/-- Whether `form` belongs to the widened W44 call-stream family. -/
def inWidenedCallFamily : CallStatementForm → Bool
  | .bareCall => true
  | .plainAssignmentCall => true
  | .typedDeclaratorCall => true
  | .elementStoreCall => true
  | .subObjectDestinationCall => true
  | .nonSimpleOrBraced => false

/-- `destination_is_exact` (plus simple non-braced statement gate). -/
def destinationExact : CallStatementForm → Bool
  | .bareCall => true
  | .plainAssignmentCall => true
  | .typedDeclaratorCall => true
  | .elementStoreCall => true
  | .subObjectDestinationCall => false
  | .nonSimpleOrBraced => false

/-- Syntactic/type shape of one memory-reading call actual inspected by
`borrowed_actual.rs` and `legacy_call_argument_access.rs`. -/
inductive CallArgShape where
  /-- Typed scalar access expression (`p->len`, `s.count`, `a[i] + 1`,
      `sizeof(T) * p->len`). -/
  | scalarAccess (readable : Bool) (typedBase : Bool)
  /-- Typed pointer member read (`p->ptr`, `s.ptr`) over a complete non-union
      struct. -/
  | pointerMemberRead (readable : Bool) (completeNonUnion : Bool) (isPointerMember : Bool)
  /-- Typed pointer element read (`src[i]`, `*src`) over `T **src` with a pure
      scalar index. -/
  | pointerElementRead (readable : Bool) (pointerArrayBase : Bool) (pureScalarIndex : Bool)
  /-- Typed non-pointer sub-object address (`&p->lock`, `&s.lock`, `&buf[i]`). -/
  | nonPointerSubObjectAddr (readable : Bool) (addressableField : Bool)
  /-- C02-P single-hop borrowed actual (`p->f`, `s.f`) on a base the body
      never binds (`UntrackedBases::never_bound`). -/
  | borrowedC02P (readable : Bool) (untrackedBase : Bool) (singleHopComplete : Bool)
  /-- Address of a pointer-valued member (`&p->ptr`): refused because a field
      link may be reachable through it. -/
  | pointerMemberAddress
  /-- Nested call inside the actual (`f(g(p->x))`): `Refusal::Call`. -/
  | nestedCallActual
  /-- Unmodeled cast actual (`f((void *)p->x)`): `Refusal::Cast`. -/
  | castActual
  /-- Side-effecting actual (`f(a[i++])`, `f(p->x = 1)`): `Refusal::Write`. -/
  | sideEffectingActual
  /-- Non-type-name `sizeof` actual (`f(sizeof(*v))`). -/
  | sizeofExprActual
  /-- Access through a `union`, incomplete/ambiguous record, or untyped base. -/
  | untypedOrUnionActual
  /-- Member chain exceeding `ACCESS_CHAIN_LIMIT` (4) or multi-hop C02-P
      declined spelling (`s.ptr->f`). -/
  | excessChainActual
  deriving DecidableEq, Repr

/-- Whether `shape` is inherently unmodeled regardless of position or
declaration readability. -/
def isUnmodeledShape : CallArgShape → Bool
  | .scalarAccess _ _ => false
  | .pointerMemberRead _ _ _ => false
  | .pointerElementRead _ _ _ => false
  | .nonPointerSubObjectAddr _ _ => false
  | .borrowedC02P _ _ _ => false
  | .pointerMemberAddress => true
  | .nestedCallActual => true
  | .castActual => true
  | .sideEffectingActual => true
  | .sizeofExprActual => true
  | .untypedOrUnionActual => true
  | .excessChainActual => true

/-- Whether the function's declaration table was readable for `shape`. -/
def shapeReadable : CallArgShape → Bool
  | .scalarAccess r _ => r
  | .pointerMemberRead r _ _ => r
  | .pointerElementRead r _ _ => r
  | .nonPointerSubObjectAddr r _ => r
  | .borrowedC02P r _ _ => r
  | _ => true

/-- Whether `shape` satisfies all typing and non-aliasing premises for an
admitted call-argument read. -/
def shapePremisesHold : CallArgShape → Bool
  | .scalarAccess readable typedBase => readable && typedBase
  | .pointerMemberRead readable completeNonUnion isPointerMember =>
      readable && completeNonUnion && isPointerMember
  | .pointerElementRead readable pointerArrayBase pureScalarIndex =>
      readable && pointerArrayBase && pureScalarIndex
  | .nonPointerSubObjectAddr readable addressableField => readable && addressableField
  | .borrowedC02P readable untrackedBase singleHopComplete =>
      readable && untrackedBase && singleHopComplete
  | .pointerMemberAddress => false
  | .nestedCallActual => false
  | .castActual => false
  | .sideEffectingActual => false
  | .sizeofExprActual => false
  | .untypedOrUnionActual => false
  | .excessChainActual => false

/-- Reason a call-argument actual is refused fail-closed. -/
inductive ArgRefusalKind where
  | inexactDestination
  | readsDescriptor
  | uncontractedCallee
  | custodyPosition
  | beyondDeclaredParams
  | unreadableFunction
  | unmodeledShape
  deriving DecidableEq, Repr

/-- Two-way partition of call-argument classification: admitted vs refused with
a named fail-closed reason. -/
inductive ArgPartition where
  | admittedArg
  | refusedArg (reason : ArgRefusalKind)
  deriving DecidableEq, Repr

/-- Fail-closed verdict of the call-argument route on one actual. -/
inductive ArgVerdict where
  | admitted
  | failClosedUnknown
  deriving DecidableEq, Repr

/-- Classify one call actual given its enclosing statement form, parameter
position, descriptor-read flag, and syntactic/type shape. -/
def classifyArg
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape) : ArgPartition :=
  if !destinationExact stmt then
    .refusedArg .inexactDestination
  else if readsDescriptor then
    .refusedArg .readsDescriptor
  else
    match pos with
    | .uncontracted => .refusedArg .uncontractedCallee
    | .beyond => .refusedArg .beyondDeclaredParams
    | .owned | .consumed | .released | .out | .stored | .removed =>
        .refusedArg .custodyPosition
    | .borrowed | .tail =>
        if !shapeReadable shape then
          .refusedArg .unreadableFunction
        else if shapePremisesHold shape then
          .admittedArg
        else
          .refusedArg .unmodeledShape

/-- Whether `classifyArg` admits the actual. -/
def isAdmitted
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape) : Bool :=
  match classifyArg stmt pos readsDescriptor shape with
  | .admittedArg => true
  | .refusedArg _ => false

/-- Whether `classifyArg` refuses the actual. -/
def isRefused
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape) : Bool :=
  match classifyArg stmt pos readsDescriptor shape with
  | .admittedArg => false
  | .refusedArg _ => true

/-- Verdict of the call-argument route on one actual. -/
def argVerdict
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape) : ArgVerdict :=
  if isAdmitted stmt pos readsDescriptor shape then .admitted else .failClosedUnknown

/-- Verdict of the call-argument route over a list of memory-reading actuals in
one statement: admitted iff at least one actual is admitted (and none is
refused — every memory-reading actual must leave the lexical gate). -/
def stmtVerdict
    (stmt : CallStatementForm)
    (readsDescriptor : Bool)
    (actuals : List (Position × CallArgShape)) : ArgVerdict :=
  if !actuals.isEmpty &&
      actuals.all (fun p => isAdmitted stmt p.1 readsDescriptor p.2) then
    .admitted
  else
    .failClosedUnknown

/-! ## Window inclusion and partition theorems -/

/-- The widened W44 call-stream family strictly contains W43's narrow
`call-argument` window. -/
theorem widened_family_contains_narrow_window (stmt : CallStatementForm)
    (h : inW43NarrowWindow stmt = true) :
    inWidenedCallFamily stmt = true := by
  cases stmt <;> simp_all [inW43NarrowWindow, inWidenedCallFamily]

/-- Typed declarator calls (`T *x = f(s.f)`) sit outside W43's narrow window,
inside the widened call-stream family, and satisfy `destinationExact`. -/
theorem typed_declarator_in_widened_only :
    inW43NarrowWindow .typedDeclaratorCall = false ∧
    inWidenedCallFamily .typedDeclaratorCall = true ∧
    destinationExact .typedDeclaratorCall = true := by
  decide

/-- Every `(stmt, pos, readsDescriptor, shape)` lands in either `admittedArg`
or `refusedArg r`. -/
theorem partition_exhaustive
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape) :
    classifyArg stmt pos readsDescriptor shape = .admittedArg ∨
    ∃ r, classifyArg stmt pos readsDescriptor shape = .refusedArg r := by
  cases h : classifyArg stmt pos readsDescriptor shape with
  | admittedArg => exact Or.inl rfl
  | refusedArg r => exact Or.inr ⟨r, rfl⟩

/-- Admitted and refused partitions are strictly disjoint. -/
theorem partition_disjoint
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape) :
    !(isAdmitted stmt pos readsDescriptor shape &&
      isRefused stmt pos readsDescriptor shape) = true := by
  cases h : classifyArg stmt pos readsDescriptor shape <;>
    simp [isAdmitted, isRefused, h]

/-- Exact necessary and sufficient characterization of admitted call-argument
shapes. -/
theorem admitted_iff
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape) :
    argVerdict stmt pos readsDescriptor shape = .admitted ↔
    destinationExact stmt = true ∧
    readsDescriptor = false ∧
    pos.admits = true ∧
    shapePremisesHold shape = true := by
  constructor
  · intro h
    unfold argVerdict isAdmitted classifyArg at h
    cases hdest : destinationExact stmt
    · simp [hdest] at h
    · cases hdesc : readsDescriptor
      · cases pos <;> simp [hdest, hdesc] at h
        · cases hr : shapeReadable shape
          · simp [hr] at h
          · cases hp : shapePremisesHold shape <;> simp [hr, hp] at h
            exact ⟨rfl, rfl, rfl, rfl⟩
        · cases hr : shapeReadable shape
          · simp [hr] at h
          · cases hp : shapePremisesHold shape <;> simp [hr, hp] at h
            exact ⟨rfl, rfl, rfl, rfl⟩
      · simp [hdest, hdesc] at h
  · rintro ⟨hdest, hdesc, hpos, hprem⟩
    have hr : shapeReadable shape = true := by
      cases shape <;> simp_all [shapeReadable, shapePremisesHold]
    cases pos <;> simp_all [Position.admits, argVerdict, isAdmitted, classifyArg]

/-! ## Fail-closed soundness guarantees -/

/-- Any custody-taking parameter position (`Owned`, `Consumed`, `Released`,
`Out`, `Stored`, `Removed`) fails closed. -/
theorem custody_position_fails_closed
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape)
    (h : pos.takesCustody = true) :
    argVerdict stmt pos readsDescriptor shape = .failClosedUnknown := by
  cases pos <;> simp_all [Position.takesCustody, argVerdict, isAdmitted, classifyArg]
  all_goals
    cases destinationExact stmt <;> cases readsDescriptor <;> rfl

/-- An uncontracted callee fails closed. -/
theorem uncontracted_callee_fails_closed
    (stmt : CallStatementForm)
    (readsDescriptor : Bool)
    (shape : CallArgShape) :
    argVerdict stmt .uncontracted readsDescriptor shape = .failClosedUnknown := by
  cases hdest : destinationExact stmt <;> cases readsDescriptor <;>
    simp [argVerdict, isAdmitted, classifyArg, hdest]

/-- An excess actual beyond the declared parameters without a variadic data
tail fails closed. -/
theorem beyond_without_tail_fails_closed
    (stmt : CallStatementForm)
    (readsDescriptor : Bool)
    (shape : CallArgShape) :
    argVerdict stmt .beyond readsDescriptor shape = .failClosedUnknown := by
  cases hdest : destinationExact stmt <;> cases readsDescriptor <;>
    simp [argVerdict, isAdmitted, classifyArg, hdest]

/-- A statement reading a tracked descriptor name fails closed. -/
theorem reads_descriptor_fails_closed
    (stmt : CallStatementForm)
    (pos : Position)
    (shape : CallArgShape) :
    argVerdict stmt pos true shape = .failClosedUnknown := by
  cases hdest : destinationExact stmt <;>
    simp [argVerdict, isAdmitted, classifyArg, hdest]

/-- Any statement form with an inexact destination fails closed. -/
theorem inexact_destination_fails_closed
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape)
    (h : destinationExact stmt = false) :
    argVerdict stmt pos readsDescriptor shape = .failClosedUnknown := by
  simp [argVerdict, isAdmitted, classifyArg, h]

/-- Every inherently unmodeled call-argument shape fails closed regardless of
statement form or parameter position. -/
theorem unmodeled_shape_fails_closed
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape)
    (h : isUnmodeledShape shape = true) :
    argVerdict stmt pos readsDescriptor shape = .failClosedUnknown := by
  have hp : shapePremisesHold shape = false := by
    cases shape <;> simp_all [isUnmodeledShape, shapePremisesHold]
  cases hdest : destinationExact stmt
  · simp [argVerdict, isAdmitted, classifyArg, hdest]
  · cases readsDescriptor
    · cases pos <;> cases hr : shapeReadable shape <;>
        simp [argVerdict, isAdmitted, classifyArg, hdest, hr, hp]
    · simp [argVerdict, isAdmitted, classifyArg, hdest]

/-- An unreadable function declaration table refuses every call-argument shape. -/
theorem unreadable_function_fails_closed
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (shape : CallArgShape)
    (h : shapeReadable shape = false) :
    argVerdict stmt pos readsDescriptor shape = .failClosedUnknown := by
  cases hdest : destinationExact stmt
  · simp [argVerdict, isAdmitted, classifyArg, hdest]
  · cases readsDescriptor
    · cases pos <;> simp [argVerdict, isAdmitted, classifyArg, hdest, h]
    · simp [argVerdict, isAdmitted, classifyArg, hdest]

/-- A C02-P borrowed actual whose base may be bound by the body (`untrackedBase
= false`) fails closed in the C02-P route. -/
theorem c02p_tracked_base_fails_closed
    (stmt : CallStatementForm)
    (pos : Position)
    (readsDescriptor : Bool)
    (readable singleHop : Bool) :
    argVerdict stmt pos readsDescriptor (.borrowedC02P readable false singleHop) =
      .failClosedUnknown := by
  cases hdest : destinationExact stmt
  · simp [argVerdict, isAdmitted, classifyArg, hdest]
  · cases readsDescriptor
    · cases pos <;> cases readable <;>
        simp [argVerdict, isAdmitted, classifyArg, shapeReadable, shapePremisesHold, hdest]
    · simp [argVerdict, isAdmitted, classifyArg, hdest]

/-! ## Category-specific fail-closed guarantees -/

theorem pointer_member_address_fails_closed (stmt : CallStatementForm) (pos : Position)
    (d : Bool) :
    argVerdict stmt pos d .pointerMemberAddress = .failClosedUnknown :=
  unmodeled_shape_fails_closed stmt pos d .pointerMemberAddress rfl

theorem nested_call_actual_fails_closed (stmt : CallStatementForm) (pos : Position)
    (d : Bool) :
    argVerdict stmt pos d .nestedCallActual = .failClosedUnknown :=
  unmodeled_shape_fails_closed stmt pos d .nestedCallActual rfl

theorem cast_actual_fails_closed (stmt : CallStatementForm) (pos : Position)
    (d : Bool) :
    argVerdict stmt pos d .castActual = .failClosedUnknown :=
  unmodeled_shape_fails_closed stmt pos d .castActual rfl

theorem side_effecting_actual_fails_closed (stmt : CallStatementForm) (pos : Position)
    (d : Bool) :
    argVerdict stmt pos d .sideEffectingActual = .failClosedUnknown :=
  unmodeled_shape_fails_closed stmt pos d .sideEffectingActual rfl

theorem sizeof_expr_actual_fails_closed (stmt : CallStatementForm) (pos : Position)
    (d : Bool) :
    argVerdict stmt pos d .sizeofExprActual = .failClosedUnknown :=
  unmodeled_shape_fails_closed stmt pos d .sizeofExprActual rfl

theorem untyped_or_union_actual_fails_closed (stmt : CallStatementForm) (pos : Position)
    (d : Bool) :
    argVerdict stmt pos d .untypedOrUnionActual = .failClosedUnknown :=
  unmodeled_shape_fails_closed stmt pos d .untypedOrUnionActual rfl

theorem excess_chain_actual_fails_closed (stmt : CallStatementForm) (pos : Position)
    (d : Bool) :
    argVerdict stmt pos d .excessChainActual = .failClosedUnknown :=
  unmodeled_shape_fails_closed stmt pos d .excessChainActual rfl

theorem sub_object_destination_fails_closed (pos : Position) (d : Bool)
    (shape : CallArgShape) :
    argVerdict .subObjectDestinationCall pos d shape = .failClosedUnknown :=
  inexact_destination_fails_closed .subObjectDestinationCall pos d shape rfl

/-- If any memory-reading actual in a call statement is unmodeled, the whole
statement fails closed (`stmtVerdict = .failClosedUnknown`). -/
theorem any_unmodeled_actual_fails_closed
    (stmt : CallStatementForm)
    (readsDescriptor : Bool)
    (actuals : List (Position × CallArgShape))
    (p : Position × CallArgShape)
    (hmem : p ∈ actuals)
    (hunm : isUnmodeledShape p.2 = true) :
    stmtVerdict stmt readsDescriptor actuals = .failClosedUnknown := by
  have hfc := unmodeled_shape_fails_closed stmt p.1 readsDescriptor p.2 hunm
  have hna : isAdmitted stmt p.1 readsDescriptor p.2 = false := by
    cases ha : isAdmitted stmt p.1 readsDescriptor p.2
    · rfl
    · simp [argVerdict, ha] at hfc
  have hall : actuals.all (fun q => isAdmitted stmt q.1 readsDescriptor q.2) = false := by
    cases hall' : actuals.all (fun q => isAdmitted stmt q.1 readsDescriptor q.2)
    · rfl
    · rw [List.all_eq_true] at hall'
      have := hall' p hmem
      simp [hna] at this
  simp [stmtVerdict, hall]

/-! ## Non-vacuity witnesses -/

/-- Typed declarator call `T *x = f(s.f)` (widened family) at `Borrowed`
position is admitted. -/
theorem witness_typed_declarator_call_admitted :
    argVerdict .typedDeclaratorCall .borrowed false (.pointerMemberRead true true true) =
      .admitted := by
  decide

/-- Bare call `strdup(src[i])` at `Borrowed` position is admitted. -/
theorem witness_pointer_element_admitted :
    argVerdict .bareCall .borrowed false (.pointerElementRead true true true) =
      .admitted := by
  decide

/-- Variadic data-tail call `log_msg(fmt, p->len)` at `Tail` position is
admitted. -/
theorem witness_tail_scalar_access_admitted :
    argVerdict .bareCall .tail false (.scalarAccess true true) = .admitted := by
  decide

/-- Non-pointer sub-object address `mtx_lock(&rk->lock)` at `Borrowed`
position is admitted. -/
theorem witness_non_pointer_subobject_addr_admitted :
    argVerdict .bareCall .borrowed false (.nonPointerSubObjectAddr true true) =
      .admitted := by
  decide

/-- C02-P single-hop borrowed actual on an untracked base is admitted. -/
theorem witness_c02p_untracked_borrowed_admitted :
    argVerdict .plainAssignmentCall .borrowed false (.borrowedC02P true true true) =
      .admitted := by
  decide

/-- Releasing position refuses even a typed pointer member read. -/
theorem witness_releasing_position_refused :
    argVerdict .bareCall .released false (.pointerMemberRead true true true) =
      .failClosedUnknown := by
  decide

/-- Pointer-member address `&p->ptr` refuses even at a `Borrowed` position. -/
theorem witness_pointer_member_addr_refused :
    argVerdict .bareCall .borrowed false .pointerMemberAddress =
      .failClosedUnknown := by
  decide

/-- Sub-object destination `p->f = g(s.x)` refuses even with an admitted
actual. -/
theorem witness_sub_object_destination_refused :
    argVerdict .subObjectDestinationCall .borrowed false (.scalarAccess true true) =
      .failClosedUnknown := by
  decide

end QCore.W44CallArgumentFamilyWindow
