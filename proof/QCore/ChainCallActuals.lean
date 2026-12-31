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
Card **W44-CHAIN-CALL**: admitting bounded member chains (`a->b.c`, `a->b->c`,
`a->elems[i].field`, `&a->b.c`, `&a->elems[i].key`) in contracted call
statements — either as `Borrowed` call actuals or as custody-free scalar
destinations of a `ResourceReturnMode::None` call — with every intermediate
link's `W44-INDIRECT-CHAIN-ACCESS` obligation checked before the call.

Evaluating a bounded member-chain actual before a contracted call (C11
6.5.2.2p10) reads only memory along validated complete, non-union, non-volatile
struct links up to the selection bound and leaves the abstract custody state
unchanged. Storing the result of a `ResourceReturnMode::None` contracted call
into a custody-free scalar member chain similarly transfers no resource custody
and enforces every link's liveness/non-nullness obligation before and after the
call.

Uncontracted callees, held/withdrawn/withheld callees, custody-taking parameter
positions (`Owned`, `Consumed`, `Released`, `ReleasedIfHeap`, `Out`, `Stored`,
`Removed`), variadic tails, union/volatile/incomplete links, chains exceeding
the depth bound, pointer-member addresses (`&a->b.ptr`), non-`None` return
modes into scalar destinations, pointer destinations, and unguarded or released
roots/intermediate links remain strictly refused fail-closed.

Lexical token extraction and Rust-to-Lean correspondence are premises (trust
boundary 28), not proved here.
-/
namespace QCore.ChainCallActuals

/-- Contract availability of the callee at the call site. -/
inductive CalleeContract where
  | contracted
  | withheld
  | uncontracted
  deriving DecidableEq

/-- Parameter position mode in the callee's contract. -/
inductive ParamPosition where
  | borrowed
  | variadicTail
  | owned
  | consumed
  | released
  | releasedIfHeap
  | out
  | stored
  | removed
  | beyond
  deriving DecidableEq

/-- Whether a parameter position takes or transfers resource custody. -/
def ParamPosition.isCustody : ParamPosition → Bool
  | .owned => true
  | .consumed => true
  | .released => true
  | .releasedIfHeap => true
  | .out => true
  | .stored => true
  | .removed => true
  | _ => false

/-- Return custody mode of the callee's contract. -/
inductive ReturnMode where
  | none
  | owned
  | derived
  | removed
  deriving DecidableEq

/-- Syntactic/type classification of one member link on a chain. -/
inductive LinkKind where
  | completeStruct
  | unionRecord
  | volatileOrAtomic
  | incompleteRecord
  deriving DecidableEq

/-- A link is syntactically valid only when it traverses a complete,
    non-union, non-volatile/non-atomic struct. -/
def linkValid : LinkKind → Bool
  | .completeStruct => true
  | .unionRecord => false
  | .volatileOrAtomic => false
  | .incompleteRecord => false

/-- Classification of the chain's terminal member and use (read vs address). -/
inductive TerminalKind where
  | scalarRead
  | pointerRead
  | nonPointerAddress
  | pointerAddress
  | unionOrVolatileMember
  | other
  deriving DecidableEq

/-- Whether a terminal member is admissible as a `Borrowed` chain actual. -/
def terminalAdmittedAsActual : TerminalKind → Bool
  | .scalarRead => true
  | .pointerRead => true
  | .nonPointerAddress => true
  | .pointerAddress => false
  | .unionOrVolatileMember => false
  | .other => false

/-- Syntactic validity of a bounded member chain for a `Borrowed` call actual. -/
def chainValidForActual
    (links : List LinkKind)
    (terminal : TerminalKind)
    (withinDepth : Bool) : Bool :=
  withinDepth && links.all linkValid && terminalAdmittedAsActual terminal

/-- Pure admission predicate for a bounded member-chain actual at a `Borrowed`
    parameter of a non-withheld contracted callee, matching
    `legacy_call_argument_access::admits_chain_call_actual`. -/
def admitsChainCallActual
    (callee : CalleeContract)
    (pos : ParamPosition)
    (links : List LinkKind)
    (terminal : TerminalKind)
    (withinDepth : Bool) : Bool :=
  (callee == .contracted) && (pos == .borrowed) &&
    chainValidForActual links terminal withinDepth

/-- Pure admission predicate for a custody-free scalar member-chain destination
    of a `ResourceReturnMode::None` call, matching
    `legacy_call_argument_access::admits_chain_scalar_destination`. -/
def admitsChainScalarDestination
    (callee : CalleeContract)
    (ret : ReturnMode)
    (links : List LinkKind)
    (terminal : TerminalKind)
    (withinDepth : Bool) : Bool :=
  (callee == .contracted) && (ret == .none) &&
    withinDepth && links.all linkValid && (terminal == .scalarRead)

/-- Abstract flow-resolution status of a dereferenced root or intermediate link. -/
inductive PointerStatus where
  | liveNonNull
  | mayBeNull
  | released
  | unknownAlias
  deriving DecidableEq

/-- A dereferenced pointer resolves only when it is live and non-null. -/
def pointerResolves : PointerStatus → Bool
  | .liveNonNull => true
  | .mayBeNull => false
  | .released => false
  | .unknownAlias => false

/-- Combined `W44-INDIRECT-CHAIN-ACCESS` obligation over the root (when
    dereferenced) and every intermediate pointer link, checked before the call. -/
def chainObligationHolds
    (dereferencedRoot : Bool)
    (rootStatus : PointerStatus)
    (linkStatuses : List PointerStatus) : Bool :=
  (!dereferencedRoot || pointerResolves rootStatus) &&
    linkStatuses.all pointerResolves

/-- Evaluating a bounded member-chain actual (or writing a custody-free scalar
    return into a scalar chain destination) transfers no resource custody and
    leaves the abstract custody state unchanged. -/
def chainReadTransfer {σ : Type} (s : σ) : σ := s

/-! ### Theorems -/

theorem admits_chain_call_actual_iff
    (callee : CalleeContract) (pos : ParamPosition)
    (links : List LinkKind) (terminal : TerminalKind) (withinDepth : Bool) :
    admitsChainCallActual callee pos links terminal withinDepth = true ↔
      callee = .contracted ∧ pos = .borrowed ∧
      withinDepth = true ∧ links.all linkValid = true ∧
      terminalAdmittedAsActual terminal = true := by
  cases callee <;> cases pos <;> cases withinDepth <;>
    simp [admitsChainCallActual, chainValidForActual, Bool.and_eq_true]

theorem admits_chain_scalar_destination_iff
    (callee : CalleeContract) (ret : ReturnMode)
    (links : List LinkKind) (terminal : TerminalKind) (withinDepth : Bool) :
    admitsChainScalarDestination callee ret links terminal withinDepth = true ↔
      callee = .contracted ∧ ret = .none ∧
      withinDepth = true ∧ links.all linkValid = true ∧
      terminal = .scalarRead := by
  cases callee <;> cases ret <;> cases withinDepth <;> cases terminal <;>
    simp [admitsChainScalarDestination, Bool.and_eq_true]

theorem uncontracted_callee_never_admitted
    (pos : ParamPosition) (links : List LinkKind) (t : TerminalKind) (d : Bool) :
    admitsChainCallActual .uncontracted pos links t d = false := by
  rfl

theorem withheld_callee_never_admitted
    (pos : ParamPosition) (links : List LinkKind) (t : TerminalKind) (d : Bool) :
    admitsChainCallActual .withheld pos links t d = false := by
  rfl

theorem custody_position_never_admitted
    (callee : CalleeContract) (pos : ParamPosition)
    (links : List LinkKind) (t : TerminalKind) (d : Bool)
    (h : pos.isCustody = true) :
    admitsChainCallActual callee pos links t d = false := by
  cases pos <;> simp [ParamPosition.isCustody] at h <;>
    cases callee <;> rfl

theorem variadic_tail_never_admitted
    (callee : CalleeContract) (links : List LinkKind) (t : TerminalKind) (d : Bool) :
    admitsChainCallActual callee .variadicTail links t d = false := by
  cases callee <;> rfl

theorem union_link_never_admitted
    (callee : CalleeContract) (pos : ParamPosition)
    (pre post : List LinkKind) (t : TerminalKind) (d : Bool) :
    admitsChainCallActual callee pos (pre ++ .unionRecord :: post) t d = false := by
  simp [admitsChainCallActual, chainValidForActual, linkValid, List.all_append]

theorem volatile_link_never_admitted
    (callee : CalleeContract) (pos : ParamPosition)
    (pre post : List LinkKind) (t : TerminalKind) (d : Bool) :
    admitsChainCallActual callee pos (pre ++ .volatileOrAtomic :: post) t d = false := by
  simp [admitsChainCallActual, chainValidForActual, linkValid, List.all_append]

theorem incomplete_record_link_never_admitted
    (callee : CalleeContract) (pos : ParamPosition)
    (pre post : List LinkKind) (t : TerminalKind) (d : Bool) :
    admitsChainCallActual callee pos (pre ++ .incompleteRecord :: post) t d = false := by
  simp [admitsChainCallActual, chainValidForActual, linkValid, List.all_append]

theorem depth_exceeded_never_admitted
    (callee : CalleeContract) (pos : ParamPosition)
    (links : List LinkKind) (t : TerminalKind) :
    admitsChainCallActual callee pos links t false = false := by
  cases callee <;> cases pos <;> rfl

theorem pointer_member_address_never_admitted
    (callee : CalleeContract) (pos : ParamPosition)
    (links : List LinkKind) (d : Bool) :
    admitsChainCallActual callee pos links .pointerAddress d = false := by
  simp [admitsChainCallActual, chainValidForActual, terminalAdmittedAsActual]

theorem non_none_return_destination_never_admitted
    (callee : CalleeContract) (ret : ReturnMode)
    (links : List LinkKind) (t : TerminalKind) (d : Bool)
    (h : ret ≠ .none) :
    admitsChainScalarDestination callee ret links t d = false := by
  cases ret
  · exact absurd rfl h
  · cases callee <;> rfl
  · cases callee <;> rfl
  · cases callee <;> rfl

theorem pointer_destination_never_admitted
    (callee : CalleeContract) (ret : ReturnMode)
    (links : List LinkKind) (d : Bool) :
    admitsChainScalarDestination callee ret links .pointerRead d = false := by
  simp [admitsChainScalarDestination]

theorem released_root_fails_obligation (links : List PointerStatus) :
    chainObligationHolds true .released links = false := by
  simp [chainObligationHolds, pointerResolves]

theorem nullable_root_fails_obligation (links : List PointerStatus) :
    chainObligationHolds true .mayBeNull links = false := by
  simp [chainObligationHolds, pointerResolves]

theorem unguarded_link_fails_obligation
    (deref : Bool) (root : PointerStatus) (pre post : List PointerStatus) :
    chainObligationHolds deref root (pre ++ .mayBeNull :: post) = false := by
  simp [chainObligationHolds, pointerResolves, List.all_append]

theorem released_link_fails_obligation
    (deref : Bool) (root : PointerStatus) (pre post : List PointerStatus) :
    chainObligationHolds deref root (pre ++ .released :: post) = false := by
  simp [chainObligationHolds, pointerResolves, List.all_append]

theorem live_nonnull_chain_satisfies_obligation
    (deref : Bool) (links : List PointerStatus)
    (h : ∀ s ∈ links, s = .liveNonNull) :
    chainObligationHolds deref .liveNonNull links = true := by
  have hall : links.all pointerResolves = true := by
    rw [List.all_eq_true]
    intro s hs
    rw [h s hs]
    rfl
  cases deref <;> simp [chainObligationHolds, pointerResolves, hall]

theorem chain_call_read_preserves_custody_state {σ : Type} (s : σ) :
    chainReadTransfer s = s := rfl

end QCore.ChainCallActuals
