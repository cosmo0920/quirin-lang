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

import QCore.AggregateValue

/-!
# Aggregate value and compound literal position boundary (card CG14-AGGREGATE-VALUE-POSITIONS)

Formalizes the fail-closed position gating of gateway rule 11f
(`CG14-AGGREGATE-VALUES-AND-INITIALIZERS`, implemented in
`crates/qcore-c-gateway/src/aggregate_value.rs` and `legacy_aggregate_value.rs`):

* **Record values (M08)** are admitted *only* in a statement copy
  (`*dst = *src`, `dst->in = src->in`, `a = *src`) of a custody-free record
  between two typed sides (`Side.place` or `Side.frame`). Record values
  outside a statement copy — `returnByValue`, `passByValue`, `copyFromCall`
  (`*dst = make_s()`), and `copyFromConditional` (`*dst = c ? *a : *b`) —
  refuse fail-closed (`unknown`, never `safe`).
* **Compound literals (M10)** are admitted *only* as a whole borrowed actual
  of a contracted call (`observe(&(struct S){ 1, 2 })`) with an identity-free,
  read-free initializer. Compound literals outside a borrowed call actual —
  `custodyTakingCallActual`, `returnedAddress` (`return &(struct S){ 1, 2 };`),
  `uncontractedCallActual`, and `assignedToPointer` — refuse fail-closed
  (`unknown`, never `safe`).
-/

namespace QCore.AggregateValuePositions

open QCore.AggregateValue

/-! ## Position dispositions -/

/-- Gateway disposition for an aggregate value or compound literal position. -/
inductive PositionDisposition where
  | admitted
  | refused (reason : String)
  deriving DecidableEq, Repr

/-! ## Record-value positions (M08) -/

/-- Syntactic positions where a record value can appear. -/
inductive RecordPosition where
  /-- Statement copy (`*dst = *src`, `dst->in = src->in`, `a = *src`). -/
  | statementCopy (dst src : Side)
  /-- Returning a record value by value (`return *p;`). -/
  | returnByValue
  /-- Passing a record value by value to a callee (`f(*p)`). -/
  | passByValue
  /-- Copying a record value from a call result (`*dst = make_s()`). -/
  | copyFromCall
  /-- Copying a record value from a conditional (`*dst = c ? *a : *b`). -/
  | copyFromConditional
  deriving DecidableEq, Repr

/-- Every record-value position outside a statement copy. -/
def nonCopyRecordPositions : List RecordPosition := [
  .returnByValue,
  .passByValue,
  .copyFromCall,
  .copyFromConditional
]

/-- Position-gated decision for a record value of class `cls`. -/
def decideRecordPosition (cls : Cls) : RecordPosition → PositionDisposition
  | .statementCopy dst src =>
      let d := decideCopy cls dst src
      if d == "admit" then .admitted else .refused d
  | .returnByValue => .refused "record-return-by-value"
  | .passByValue => .refused "record-pass-by-value"
  | .copyFromCall => .refused "copy-operand:source"
  | .copyFromConditional => .refused "copy-operand:source"

theorem returnByValue_refuses (cls : Cls) :
    decideRecordPosition cls .returnByValue = .refused "record-return-by-value" := rfl

theorem passByValue_refuses (cls : Cls) :
    decideRecordPosition cls .passByValue = .refused "record-pass-by-value" := rfl

theorem copyFromCall_refuses (cls : Cls) :
    decideRecordPosition cls .copyFromCall = .refused "copy-operand:source" := rfl

theorem copyFromConditional_refuses (cls : Cls) :
    decideRecordPosition cls .copyFromConditional = .refused "copy-operand:source" := rfl

/-- Every record-value position outside a statement copy refuses fail-closed
for every record class. -/
theorem non_copy_record_positions_refuse (cls : Cls) (pos : RecordPosition)
    (h : pos ∈ nonCopyRecordPositions) :
    decideRecordPosition cls pos ≠ .admitted := by
  simp only [nonCopyRecordPositions, List.mem_cons, List.not_mem_nil, or_false] at h
  rcases h with rfl | rfl | rfl | rfl <;> simp [decideRecordPosition]

/-- A record-value position is admitted if and only if it is a statement copy
of a custody-free record between two typed sides. -/
theorem record_position_admitted_iff (cls : Cls) (pos : RecordPosition) :
    decideRecordPosition cls pos = .admitted ↔
      ∃ d s, pos = .statementCopy d s ∧ cls = .custodyFree ∧ d ≠ .other ∧ s ≠ .other := by
  cases pos with
  | statementCopy d s =>
      cases cls <;> cases d <;> cases s <;>
        simp [decideRecordPosition, decideCopy] <;>
        exact ⟨_, _, ⟨rfl, rfl⟩, by decide, by decide⟩
  | returnByValue =>
      simp [decideRecordPosition]
  | passByValue =>
      simp [decideRecordPosition]
  | copyFromCall =>
      simp [decideRecordPosition]
  | copyFromConditional =>
      simp [decideRecordPosition]

/-- Positive control: a custody-free statement copy between typed sides is
admitted. -/
theorem custody_free_statement_copy_admitted (d s : Side) (hd : d ≠ .other) (hs : s ≠ .other) :
    decideRecordPosition .custodyFree (.statementCopy d s) = .admitted := by
  exact (record_position_admitted_iff .custodyFree (.statementCopy d s)).mpr
    ⟨d, s, rfl, rfl, hd, hs⟩

/-- A pointer-bearing record is refused in every position, including statement
copies. -/
theorem pointer_bearing_refused_everywhere (pos : RecordPosition) :
    decideRecordPosition .pointerBearing pos ≠ .admitted := by
  intro h
  obtain ⟨_, _, _, hcls, _, _⟩ := (record_position_admitted_iff .pointerBearing pos).mp h
  cases hcls

/-- `copyFromCall` and `copyFromConditional` align with `decideCopy` refusing
an `other` source operand. -/
theorem copy_from_non_place_matches_decideCopy (d : Side) (hd : d ≠ .other) :
    decideCopy .custodyFree d .other = "copy-operand:source" := by
  cases d with
  | place => rfl
  | frame => rfl
  | other => exact absurd rfl hd

/-! ## Compound-literal positions (M10) -/

/-- Syntactic positions where a compound literal or its address can appear. -/
inductive LiteralPosition where
  /-- Whole actual at a `Borrowed` formal of a contracted call. -/
  | borrowedCallActual
  /-- Whole actual at a custody-taking formal of a contracted call. -/
  | custodyTakingCallActual
  /-- Returned address (`return &(struct S){ 1, 2 };`). -/
  | returnedAddress
  /-- Actual of a call to an uncontracted callee. -/
  | uncontractedCallActual
  /-- Assigned or bound to a pointer (`p = &(struct S){ 1, 2 };`). -/
  | assignedToPointer
  deriving DecidableEq, Repr

/-- Every compound-literal position outside a borrowed call actual. -/
def nonBorrowedLiteralPositions : List LiteralPosition := [
  .custodyTakingCallActual,
  .returnedAddress,
  .uncontractedCallActual,
  .assignedToPointer
]

/-- Projection from `LiteralPosition` to `QCore.AggregateValue.LiteralUse`. -/
def LiteralPosition.toLiteralUse : LiteralPosition → LiteralUse
  | .borrowedCallActual => .borrowed
  | .custodyTakingCallActual => .custodyTaking
  | .returnedAddress => .elsewhere
  | .uncontractedCallActual => .elsewhere
  | .assignedToPointer => .elsewhere

/-- Position-gated decision for a compound literal with `identityFree` and
`reads` flags. -/
def decideLiteralPosition (identityFree reads : Bool) : LiteralPosition → PositionDisposition
  | .borrowedCallActual =>
      let d := decideLiteral identityFree reads .borrowed
      if d == "admit" then .admitted else .refused d
  | .custodyTakingCallActual => .refused "literal-custody-position"
  | .returnedAddress => .refused "literal-position"
  | .uncontractedCallActual => .refused "literal-callee-uncontracted"
  | .assignedToPointer => .refused "literal-position"

theorem returnedAddress_refuses (f r : Bool) :
    decideLiteralPosition f r .returnedAddress = .refused "literal-position" := rfl

theorem uncontractedCallActual_refuses (f r : Bool) :
    decideLiteralPosition f r .uncontractedCallActual =
      .refused "literal-callee-uncontracted" := rfl

theorem assignedToPointer_refuses (f r : Bool) :
    decideLiteralPosition f r .assignedToPointer = .refused "literal-position" := rfl

theorem custodyTakingCallActual_refuses (f r : Bool) :
    decideLiteralPosition f r .custodyTakingCallActual =
      .refused "literal-custody-position" := rfl

/-- Every compound-literal position outside a borrowed call actual refuses
fail-closed regardless of initializer properties. -/
theorem non_borrowed_literal_positions_refuse (f r : Bool) (pos : LiteralPosition)
    (h : pos ∈ nonBorrowedLiteralPositions) :
    decideLiteralPosition f r pos ≠ .admitted := by
  simp only [nonBorrowedLiteralPositions, List.mem_cons, List.not_mem_nil, or_false] at h
  rcases h with rfl | rfl | rfl | rfl <;> simp [decideLiteralPosition]

/-- A compound-literal position is admitted if and only if it is a borrowed
call actual whose initializer is identity-free and reads no memory. -/
theorem literal_position_admitted_iff (f r : Bool) (pos : LiteralPosition) :
    decideLiteralPosition f r pos = .admitted ↔
      pos = .borrowedCallActual ∧ f = true ∧ r = false := by
  cases pos <;> cases f <;> cases r <;> decide

/-- Positive control: an identity-free, read-free compound literal at a
borrowed call actual is admitted. -/
theorem borrowed_literal_actual_admitted :
    decideLiteralPosition true false .borrowedCallActual = .admitted := rfl

/-- Admission of `decideLiteralPosition` agrees identically with
`QCore.AggregateValue.decideLiteral` via `toLiteralUse`. -/
theorem literal_position_agrees_with_decideLiteral (f r : Bool) (pos : LiteralPosition) :
    decideLiteralPosition f r pos = .admitted ↔
      decideLiteral f r pos.toLiteralUse = "admit" := by
  cases pos <;> cases f <;> cases r <;> decide

/-! ## Fail-closed function verdict soundness -/

/-- Analysis verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Abstract statement model for aggregate-value and compound-literal
positions in a function body. -/
inductive Stmt where
  | nop
  | recordOp (cls : Cls) (pos : RecordPosition)
  | literalOp (identityFree reads : Bool) (pos : LiteralPosition)
  | seq (first second : Stmt)
  deriving DecidableEq, Repr

/-- Whether a `PositionDisposition` is refused. -/
def PositionDisposition.isRefused : PositionDisposition → Bool
  | .admitted => false
  | .refused _ => true

/-- Abstract fail-closed refusal propagation over `Stmt`. -/
def evalRefused (refused : Bool) : Stmt → Bool
  | .nop => refused
  | .recordOp cls pos => refused || (decideRecordPosition cls pos).isRefused
  | .literalOp f r pos => refused || (decideLiteralPosition f r pos).isRefused
  | .seq first second => evalRefused (evalRefused refused first) second

/-- Final verdict of a function body. -/
def bodyVerdict (s : Stmt) : Verdict :=
  if evalRefused false s then .unknown else .safe

/-- Once refused, no subsequent statement can clear the refusal flag. -/
theorem refused_is_sticky (s : Stmt) : evalRefused true s = true := by
  induction s with
  | nop => rfl
  | recordOp cls pos => simp [evalRefused]
  | literalOp f r pos => simp [evalRefused]
  | seq first second ih1 ih2 =>
      simp [evalRefused, ih1, ih2]

/-- Any non-copy record position yields verdict `unknown` (never `safe`). -/
theorem non_copy_record_verdict_unknown (cls : Cls) (pos : RecordPosition)
    (h : pos ∈ nonCopyRecordPositions) :
    bodyVerdict (.recordOp cls pos) = .unknown ∧
      bodyVerdict (.recordOp cls pos) ≠ .safe := by
  simp only [nonCopyRecordPositions, List.mem_cons, List.not_mem_nil, or_false] at h
  rcases h with rfl | rfl | rfl | rfl <;>
    simp [bodyVerdict, evalRefused, decideRecordPosition, PositionDisposition.isRefused]

/-- Any non-borrowed compound-literal position yields verdict `unknown`
(never `safe`). -/
theorem non_borrowed_literal_verdict_unknown (f r : Bool) (pos : LiteralPosition)
    (h : pos ∈ nonBorrowedLiteralPositions) :
    bodyVerdict (.literalOp f r pos) = .unknown ∧
      bodyVerdict (.literalOp f r pos) ≠ .safe := by
  simp only [nonBorrowedLiteralPositions, List.mem_cons, List.not_mem_nil, or_false] at h
  rcases h with rfl | rfl | rfl | rfl <;>
    simp [bodyVerdict, evalRefused, decideLiteralPosition, PositionDisposition.isRefused]

/-- Positive control: custody-free statement copies (`*dst = *src`,
`dst->in = src->in`, `a = *src`) certify `safe`. -/
theorem custody_free_copies_verdict_safe :
    bodyVerdict (.recordOp .custodyFree (.statementCopy .place .place)) = .safe ∧
    bodyVerdict (.recordOp .custodyFree (.statementCopy .frame .place)) = .safe ∧
    bodyVerdict (.recordOp .custodyFree (.statementCopy .place .frame)) = .safe := by
  decide

/-- Positive control: a borrowed compound-literal actual with an
identity-free, read-free initializer certifies `safe`. -/
theorem borrowed_literal_actual_verdict_safe :
    bodyVerdict (.literalOp true false .borrowedCallActual) = .safe := rfl

end QCore.AggregateValuePositions
