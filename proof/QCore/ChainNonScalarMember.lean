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

import QCore.IndirectChainAccess

/-!
# Bounded read-only / non-custody non-scalar member chains (card W44-CHAIN-NON-SCALAR-MEMBER)

The abstract rule implemented by `crates/qcore-c-gateway/src/indirect_chain_access.rs`
(`MemberKind`, `ChainUseKind`, `admits_chain_non_scalar_member`, `parse_chain`,
`read_only_chain_end`, `chain_statement`, `chain_condition`),
`crates/qcore-c-gateway/src/legacy_condition_routes.rs`, and
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs`
(`chain_call_actual_argument`).

Card W44-INDIRECT-CHAIN-ACCESS (`QCore.IndirectChainAccess`) admits bounded
member chains ending in a scalar member. This card extends admission to
**read-only / non-custody** member chains ending in a pointer, non-custody
array, or complete non-union aggregate member where no tracked custody identity
is stored into or extracted from the final member:

* **Conditions and scalar-destination RHS reads** (`ConditionRead`,
  `ScalarStmtRhs`): admit `Scalar`, `Pointer`, and non-custody `Array` final
  members (e.g. `p->b->c->s != NULL`, `int ok = (p->b->c->s != (void *)0)`,
  `p->b->buf != NULL`). Refuse bare `Aggregate` and `Other`.
* **Borrowed call actuals by value** (`BorrowedCallValue`, contracted
  non-withheld callee): admit `Scalar`, `Pointer` (retaining `pointer_valued`
  custody checks), non-custody `Array`, and complete non-union `Aggregate`.
  Refuse `Other`.
* **Borrowed call actuals by address** (`BorrowedCallAddress`, contracted
  non-withheld callee): admit `&chain` on `Scalar`, non-custody `Array`, and
  complete non-union `Aggregate`. Refuse `Pointer` (exposes a mutable pointer
  slot) and `Other`.
* **Fail-closed custody & structural boundaries**:
  * Every store destination (`StoreDestination`) on a non-scalar member refuses.
  * Every pointer extraction (`PointerExtraction`) refuses.
  * Every custody-taking call actual or withheld callee (`CustodyCallActual`)
    refuses.
  * Every union hop, incomplete/ambiguous record, `->` after a non-pointer,
    depth beyond `ChainedAccess.limit` (4), or unresolved flow link refuses.
  * Every admitted read-only / non-custody chain preserves the entire abstract
    resource state (bindings, custody statuses, field links).
-/

namespace QCore.ChainNonScalarMember

/-- Classification of the final member of a parsed chain, mirroring
`indirect_chain_access::MemberKind`. -/
inductive MemberKind where
  /-- Unqualified non-array scalar member. -/
  | scalar
  /-- Unqualified pointer member (`T *`, `void *`, pointer typedef, or element
      of a struct-pointer array). -/
  | pointer
  /-- Fixed-size, single-dimension, unqualified non-pointer-element array
      member (scalar array or array of complete non-union `struct`). -/
  | array
  /-- Unqualified embedded `struct` member (or element of a struct array /
      struct pointer) whose record definition is complete, unambiguous, and
      non-union. -/
  | aggregate
  /-- Union, incomplete/ambiguous record, `volatile`/`_Atomic`, pointer-array,
      flexible/multi-dim array, function-pointer, or unread member. -/
  | other
  deriving DecidableEq, Repr

/-- Syntactic use context of a bounded member chain, mirroring
`indirect_chain_access::ChainUseKind`. -/
inductive UseKind where
  /-- Controlling expression (`if`/`while`/`for`/`switch`) or scalar-result
      `return` condition expression. -/
  | conditionRead
  /-- RHS of a statement whose destination is a declared scalar or
      scalar-member chain. -/
  | scalarStmtRhs
  /-- Whole actual `chain` at a `Borrowed` formal of a contracted,
      non-withheld callee. -/
  | borrowedCallValue
  /-- Whole actual `&chain` at a `Borrowed` formal of a contracted,
      non-withheld callee. -/
  | borrowedCallAddress
  /-- LHS destination of an assignment or increment/decrement. -/
  | storeDestination
  /-- RHS assigned to a pointer-typed destination (custody/alias extraction). -/
  | pointerExtraction
  /-- Actual at a custody-taking (`Released`/`Transferred`) formal or a
      withheld callee. -/
  | custodyCallActual
  deriving DecidableEq, Repr

/-- Structural and flow-level validity facts for a member chain path. -/
structure PathFacts where
  /-- Number of member/subscript selections (must satisfy `2 ≤ selections ≤ 4`). -/
  selections : Nat
  /-- Every record traversed along the path (and the final record) is complete,
      unambiguous, and non-union. -/
  allRecordsComplete : Bool
  /-- No intermediate or final hop traverses a `union`. -/
  noUnionHop : Bool
  /-- Every `->` hop follows a `struct POINTEE *` (never `->` after a
      non-pointer, `void *`, or untyped pointer). -/
  allArrowLinksTyped : Bool
  /-- Every dereferenced root and intermediate pointer link resolves in the
      current abstract state under `W44-INDIRECT-CHAIN-ACCESS`'s flow rule. -/
  flowLinksResolved : Bool
  deriving DecidableEq, Repr

/-- Whether a chain's path satisfies every boundedness, structural, and flow
prerequisite. -/
def pathValid (p : PathFacts) : Bool :=
  decide (2 ≤ p.selections) &&
    decide (p.selections ≤ ChainedAccess.limit) &&
    p.allRecordsComplete &&
    p.noUnionHop &&
    p.allArrowLinksTyped &&
    p.flowLinksResolved

/-- Pure admission predicate mirroring
`indirect_chain_access::admits_chain_non_scalar_member`. -/
def admits (u : UseKind) (m : MemberKind) (p : PathFacts) : Bool :=
  if !pathValid p then
    false
  else
    match u, m with
    | .conditionRead, .scalar => true
    | .conditionRead, .pointer => true
    | .conditionRead, .array => true
    | .scalarStmtRhs, .scalar => true
    | .scalarStmtRhs, .pointer => true
    | .scalarStmtRhs, .array => true
    | .borrowedCallValue, .scalar => true
    | .borrowedCallValue, .pointer => true
    | .borrowedCallValue, .array => true
    | .borrowedCallValue, .aggregate => true
    | .borrowedCallAddress, .scalar => true
    | .borrowedCallAddress, .array => true
    | .borrowedCallAddress, .aggregate => true
    | .storeDestination, .scalar => true
    | _, _ => false

/-- A scalar-destination statement's right side (`indirect_chain_access::
chain_statement`): one that spells a cast to a scalar type reads scalar
members only, since the cast may keep the pointer a chain reads as an
integer (user decision 2027-01-02). -/
def admitsStatementRhs (scalarCast : Bool) (m : MemberKind) (p : PathFacts) : Bool :=
  admits .scalarStmtRhs m p && (!scalarCast || m == .scalar)

/-- Whether an admitted `BorrowedCallValue` actual still carries `pointer_valued`
obligations (custody/bound-read checks on the base). -/
def carriesPointerObligation (u : UseKind) (m : MemberKind) : Bool :=
  match u, m with
  | .borrowedCallValue, .pointer => true
  | _, _ => false

/-- Abstract outcome of evaluating a read-only / non-custody chain on a state
`s`: either admitted (preserving `s` verbatim, with no binding, custody, or
field-link mutation) or refused fail-closed. -/
inductive EvalOutcome (α : Type) where
  | admitted (state : α)
  | refused
  deriving DecidableEq, Repr

/-- Evaluate a non-scalar chain use on an arbitrary abstract state `s`:
read-only / non-custody admission never mutates the state, and any refusal
fails closed. -/
def evalReadOnly {α : Type} (s : α) (u : UseKind) (m : MemberKind) (p : PathFacts) :
    EvalOutcome α :=
  if admits u m p then .admitted s else .refused

/-! ## State preservation -/

/-- An admitted read-only / non-custody chain preserves the abstract state
verbatim (no binding, custody status, or field link is added, removed, or
mutated). -/
theorem admitted_read_only_preserves_state {α : Type} (s : α) (u : UseKind)
    (m : MemberKind) (p : PathFacts) (h : admits u m p = true) :
    evalReadOnly s u m p = .admitted s := by
  simp [evalReadOnly, h]

/-! ## Fail-closed custody and structural refusals -/

/-- A non-scalar final member is never admitted as a store destination. -/
theorem non_scalar_store_destination_refuses (m : MemberKind) (p : PathFacts)
    (hm : m ≠ .scalar) :
    admits .storeDestination m p = false := by
  cases m <;> simp [admits] at hm ⊢

/-- Pointer extraction (`q = chain`) is never admitted for any member kind. -/
theorem pointer_extraction_refuses (m : MemberKind) (p : PathFacts) :
    admits .pointerExtraction m p = false := by
  cases m <;> simp [admits]

/-- A custody-taking call actual (`Released`/`Transferred`) or withheld callee
is never admitted for any member kind. -/
theorem custody_call_actual_refuses (m : MemberKind) (p : PathFacts) :
    admits .custodyCallActual m p = false := by
  cases m <;> simp [admits]

/-- Taking the address (`&chain`) of a pointer member is never admitted (it
would expose a mutable pointer slot). -/
theorem pointer_member_address_refuses (p : PathFacts) :
    admits .borrowedCallAddress .pointer p = false := by
  simp [admits]

/-- An `Other` member (union, incomplete, volatile/atomic, pointer-array,
flexible/multi-dim array, function pointer, unread) is never admitted in any
use context. -/
theorem other_member_refuses (u : UseKind) (p : PathFacts) :
    admits u .other p = false := by
  cases u <;> simp [admits]

/-- A bare `Aggregate` member is refused in conditions and scalar-statement RHS
reads (only valid as a borrowed call actual or sub-object address). -/
theorem aggregate_in_condition_or_stmt_rhs_refuses (p : PathFacts) :
    admits .conditionRead .aggregate p = false ∧
    admits .scalarStmtRhs .aggregate p = false := by
  simp [admits]

/-- Under a scalar cast no pointer or array chain is read by a statement. -/
theorem a_cast_statement_reads_scalars_only (m : MemberKind) (p : PathFacts)
    (hm : m ≠ .scalar) : admitsStatementRhs true m p = false := by
  cases m <;> simp [admitsStatementRhs] at hm ⊢

/-- The cast premise only refuses. -/
theorem statement_admission_implies_admission (scalarCast : Bool) (m : MemberKind)
    (p : PathFacts) (h : admitsStatementRhs scalarCast m p = true) :
    admits .scalarStmtRhs m p = true := by
  simp only [admitsStatementRhs, Bool.and_eq_true] at h
  exact h.1

/-- A union hop always refuses, regardless of use context or final member. -/
theorem union_hop_refuses (u : UseKind) (m : MemberKind) (p : PathFacts)
    (h : p.noUnionHop = false) :
    admits u m p = false := by
  simp [admits, pathValid, h]

/-- An incomplete or ambiguous record always refuses. -/
theorem incomplete_record_refuses (u : UseKind) (m : MemberKind) (p : PathFacts)
    (h : p.allRecordsComplete = false) :
    admits u m p = false := by
  simp [admits, pathValid, h]

/-- A `->` hop after a non-pointer (or `void *` / untyped pointer) always
refuses. -/
theorem non_pointer_arrow_refuses (u : UseKind) (m : MemberKind) (p : PathFacts)
    (h : p.allArrowLinksTyped = false) :
    admits u m p = false := by
  simp [admits, pathValid, h]

/-- An unresolved dereferenced root or intermediate flow link always refuses. -/
theorem unresolved_flow_link_refuses (u : UseKind) (m : MemberKind) (p : PathFacts)
    (h : p.flowLinksResolved = false) :
    admits u m p = false := by
  simp [admits, pathValid, h]

/-- A chain exceeding `ChainedAccess.limit` (4 selections) always refuses. -/
theorem depth_beyond_limit_refuses (u : UseKind) (m : MemberKind) (p : PathFacts)
    (h : ChainedAccess.limit < p.selections) :
    admits u m p = false := by
  have hle : ¬ (p.selections ≤ ChainedAccess.limit) := Nat.not_le.mpr h
  simp [admits, pathValid, hle]

/-- A single selection (`selections < 2`) is not a chain and refuses here. -/
theorem single_selection_refuses (u : UseKind) (m : MemberKind) (p : PathFacts)
    (h : p.selections < 2) :
    admits u m p = false := by
  have hge : ¬ (2 ≤ p.selections) := Nat.not_le.mpr h
  simp [admits, pathValid, hge]

/-- A `Pointer` member passed as a `BorrowedCallValue` always retains its
`pointer_valued` obligation. -/
theorem borrowed_pointer_value_keeps_pointer_obligation :
    carriesPointerObligation .borrowedCallValue .pointer = true := rfl

/-! ## Non-vacuity witnesses -/

/-- A valid 3-selection path for non-vacuity witnesses. -/
def validPath : PathFacts :=
  { selections := 3
    allRecordsComplete := true
    noUnionHop := true
    allArrowLinksTyped := true
    flowLinksResolved := true }

/-- Witness: a pointer member chain in a condition (`p->b->c->s != NULL`) is
admitted and preserves state. -/
theorem witness_pointer_condition_admitted :
    admits .conditionRead .pointer validPath = true := by
  decide

/-- Witness: an array member chain as a borrowed call actual (`use(p->b->buf)`)
is admitted. -/
theorem witness_array_borrowed_actual_admitted :
    admits .borrowedCallValue .array validPath = true := by
  decide

/-- Witness: a complete non-union aggregate member address (`use(&p->b->inner)`)
is admitted. -/
theorem witness_aggregate_address_admitted :
    admits .borrowedCallAddress .aggregate validPath = true := by
  decide

/-- Witness: storing into a pointer member chain (`p->b->c->s = q`) is refused. -/
theorem witness_pointer_store_refused :
    admits .storeDestination .pointer validPath = false := by
  decide

end QCore.ChainNonScalarMember
