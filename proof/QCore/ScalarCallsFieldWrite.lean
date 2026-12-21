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

import QCore.ScalarCallRecursion

/-! Card CONF-18, tracker W48-QR-SCALAR-CALLS-FIELD-WRITE: a field write on
`source.scalar-calls.v1`.

A record value is its scalar leaves in declared order (the evaluator's
`Program::leaves`); a field path names one leaf, at the offset
`Program::field_slice` computes. `NAME.F1.….Fn = EXPR;` replaces that one leaf
of the frame's record local with the checked value of the field's type. A
record crosses a call by value (a fresh frame holds the copy), so a callee
writes its own copy; `write_other_slot` is the frame-local half of that. A
write derives `mut`, which propagates to
callers as `io` does (closure: `QCore.ScalarCallRecursion.closedCheck`), and an
explicit row must list it (`mutRowAdmitted`, the Rust
`scalar_calls::mut_row_admitted`, bound by decision vectors). The
frontend-to-IR and the Rust/C correspondence remain review premises. -/
namespace QCore.ScalarCallsFieldWrite

/-- The write: the leaf at `start` replaced by `v`. -/
def writeLeaf (leaves : List Int) (start : Nat) (v : Int) : List Int := leaves.set start v

/-- A later read of the written field observes the written value. -/
theorem write_reads_back (leaves : List Int) (start : Nat) (v : Int)
    (h : start < leaves.length) : (writeLeaf leaves start v)[start]? = some v := by
  simp [writeLeaf, h]

/-- Every other field keeps its value. -/
theorem write_preserves_others (leaves : List Int) (start i : Nat) (v : Int)
    (h : i ≠ start) : (writeLeaf leaves start v)[i]? = leaves[i]? := by
  simp [writeLeaf, Ne.symm h]

/-- The record keeps its layout. -/
theorem write_preserves_length (leaves : List Int) (start : Nat) (v : Int) :
    (writeLeaf leaves start v).length = leaves.length := by
  simp [writeLeaf]

/-- A field outside the record is never written: the evaluator refuses it. -/
theorem write_outside_is_identity (leaves : List Int) (start : Nat) (v : Int)
    (h : leaves.length ≤ start) : writeLeaf leaves start v = leaves := by
  simp [writeLeaf, List.set_eq_of_length_le h]

/-- A frame's record locals, by slot. -/
abbrev Records := Nat → List Int

/-- The write of slot `slot` in one frame. -/
def writeSlot (frame : Records) (slot start : Nat) (v : Int) : Records :=
  fun s => if s = slot then writeLeaf (frame s) start v else frame s

/-- Only the written local changes. -/
theorem write_other_slot (frame : Records) (slot start s : Nat) (v : Int)
    (h : s ≠ slot) : writeSlot frame slot start v s = frame s := by
  simp [writeSlot, h]

/-! ## The `mut` row -/

/-- An absent row infers `mut`; an explicit row admits a required `mut` only
when it lists it. -/
def mutRowAdmitted (rowPresent declaresMut required : Bool) : Bool :=
  !rowPresent || declaresMut || !required

theorem explicit_row_without_mut_refuses_write :
    mutRowAdmitted true false true = false := by decide

theorem absent_row_infers_mut (declaresMut required : Bool) :
    mutRowAdmitted false declaresMut required = true := by
  simp [mutRowAdmitted]

theorem declared_mut_admits (rowPresent required : Bool) :
    mutRowAdmitted rowPresent true required = true := by
  cases rowPresent <;> simp [mutRowAdmitted]

theorem no_write_needs_no_mut (rowPresent declaresMut : Bool) :
    mutRowAdmitted rowPresent declaresMut false = true := by
  cases rowPresent <;> cases declaresMut <;> simp [mutRowAdmitted]

/-- A callee's write reaches its caller's derived row (the closure the Rust
post-check verifies), so a caller whose explicit row omits `mut` refuses. -/
theorem callee_write_refuses_caller_row (derives : Nat → Bool) (caller callee : Nat)
    (hclosed : QCore.ScalarCallRecursion.closedCheck derives [(caller, callee)] = true)
    (hwrites : derives callee = true) :
    mutRowAdmitted true false (derives caller) = false := by
  have := QCore.ScalarCallRecursion.closedCheck_sound derives _ hclosed (caller, callee)
    (by simp) hwrites
  simp [mutRowAdmitted, this]

end QCore.ScalarCallsFieldWrite
