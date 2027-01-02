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

import QCore.CustodyFreeCopy

/-!
# Read-only/stepping local cursor copies of unbound pointer formals (card W43-INDEX-TRAVERSAL-FORMAL-COPY)

Models `custody_free_copy::read_formal_cursor_copies` and
`custody_free_copy::formal_cursor_use_admitted` alongside the alias transfer
in `legacy_transfer.rs`.

An unbound single-level object-pointer formal (`const char *s`, `char *s`,
`int *s`, `struct rec *r`, `const void *s`) with no custody contract may be
copied into an automatic single-level object-pointer local cursor (`p = s;
while (*p) p++;`) and left unbound without emitting an `UnknownAlias` report,
provided every use of the formal and its transitive cursor copies stays within
the strictly read-only/stepping cursor frame and every rebinding of a cursor
originates only from the formal or another cursor in the same closure.

Fail-closed invariants proved here:
1. Multi-level pointers (`T **`) and non-pointers are refused.
2. Any formal carrying a custody contract (`owned`, `released`, `outSlot`,
   `otherCustody`) or failing the `formalRoot` premise is refused.
3. Any releasing/retaining/uncontracted call actual, store to memory, return of
   a copy, pointee write, address-taking, external rebinding, consumed step, or
   escaping pointer arithmetic withholds the reading for the formal and all of
   its copies.
4. When withheld on an unbound formal, the alias transfer keeps the
   unresolved-identity report (`true`), preserving W4 summary derivation's
   `bind_unresolved_formals` signal.
5. A bound/tracked formal (`st.bindings src = some b`) never takes the
   custody-free cursor arm; it always executes `oldAlias`.
6. An admitted cursor copy creates or discharges no obligations, leaves the
   destination unbound, and any subsequent release of the copy refuses.
-/

namespace QCore.IndexTraversalFormalCopy

open QCore.CustodyFreeCopy

/-- Declared pointer shape of the formal parameter and cursor locals. -/
inductive FormalPointerShape where
  | singleLevelObjectPointer
  | multiLevelOrOther
  deriving DecidableEq, Repr

/-- Contract custody mode on the formal parameter (`excluded_formal` in Rust). -/
inductive FormalCustodyMode where
  | uncontracted
  | borrowed
  | owned
  | released
  | outSlot
  | otherCustody
  deriving DecidableEq, Repr

/-- Whether the formal carries a custody contract mode that excludes it from
    custody-free cursor copying. -/
def isExcludedFormal : FormalCustodyMode → Bool
  | .uncontracted => false
  | .borrowed => false
  | .owned => true
  | .released => true
  | .outSlot => true
  | .otherCustody => true

/-- Whether an AST reference belongs to the root formal or a local cursor copy. -/
inductive CursorSubject where
  | formal
  | cursorCopy
  deriving DecidableEq, Repr

/-- Classification of one AST occurrence of the formal or a local cursor copy
    (`formal_cursor_use_admitted` + post-closure RHS check in Rust). -/
inductive CursorUse where
  /-- Whole read initializing or assigning to an automatic single-level pointer local. -/
  | copyToCursor
  /-- Plain `=` rebinding whose RHS is rooted in `{formal} ∪ own`. -/
  | rebindFromCursor
  /-- Plain `=` rebinding whose RHS is outside `{formal} ∪ own` (e.g., `x_alloc` or another pointer). -/
  | rebindFromExternal
  /-- Null or boolean test (`if (p)`, `p != 0`, `!p`). -/
  | nullTest
  /-- Ordered pointer comparison (`p < end`, `p >= s`). -/
  | orderedComparison
  /-- Strictly read-only dereference (`*p`, `p[i]`, `p->m` under `LValueToRValue`). -/
  | derefRead
  /-- Pointer difference producing a scalar integer (`p - s`). -/
  | pointerDiff
  /-- Pointer arithmetic (`s + n`, `p + 1`) consumed safely (cursor local, read deref, comparison, or borrowed call). -/
  | pointerArithSafe
  /-- Pointer arithmetic whose result escapes (`return p + 1`, `b->ptr = p + 1`, `free(p + 1)`). -/
  | pointerArithEscaping
  /-- Local cursor step (`p++`, `++p`, `p--`, `--p`, `p += k`, `p -= k`) in a discarded statement position. -/
  | cursorStepDiscarded
  /-- Read-only stepped dereference (`*p++`, `*p--` under `LValueToRValue`). -/
  | cursorStepDerefRead
  /-- Cursor step whose pointer result is consumed (`free(p++)`, `b->ptr = p++`, `return p++`). -/
  | cursorStepConsumed
  /-- Direct call actual at a strictly `Borrowed` parameter with no custody kind. -/
  | borrowedCallArg
  /-- Direct or indirect call actual that is releasing, retaining, custody-kinded, or uncontracted. -/
  | custodyOrUncontractedCallArg
  /-- Write through the dereferenced pointee (`*p = v`, `p[i] = v`, `p->m = v`, `*p++ = v`). -/
  | pointeeWrite
  /-- Returned value (`return p`, `return s`). -/
  | returnValue
  /-- Stored into a record member, global, or non-cursor object (`b->ptr = p`, `global = p`). -/
  | storeToMemory
  /-- Address-taken or array decay (`&p`, `&s`). -/
  | addrTaken
  /-- Any other unmodeled use. -/
  | other
  deriving DecidableEq, Repr

/-- Per-reference decision (`formal_cursor_use_admitted` in Rust). -/
def cursorUseAdmitted : CursorSubject → CursorUse → Bool
  | .formal, .copyToCursor => true
  | .formal, .nullTest => true
  | .formal, .orderedComparison => true
  | .formal, .derefRead => true
  | .formal, .pointerDiff => true
  | .formal, .pointerArithSafe => true
  | .formal, .borrowedCallArg => true
  | .formal, .returnValue => true
  | .formal, _ => false
  | .cursorCopy, .copyToCursor => true
  | .cursorCopy, .rebindFromCursor => true
  | .cursorCopy, .nullTest => true
  | .cursorCopy, .orderedComparison => true
  | .cursorCopy, .derefRead => true
  | .cursorCopy, .pointerDiff => true
  | .cursorCopy, .pointerArithSafe => true
  | .cursorCopy, .cursorStepDiscarded => true
  | .cursorCopy, .cursorStepDerefRead => true
  | .cursorCopy, .borrowedCallArg => true
  | .cursorCopy, _ => false

/-- Whole-formal admission predicate (`read_formal_cursor_copies` in Rust). -/
def formalCursorCopyAdmitted
    (shape : FormalPointerShape)
    (mode : FormalCustodyMode)
    (formalRoot : Bool)
    (hasCopy : Bool)
    (noSharedCopy : Bool)
    (uses : List (CursorSubject × CursorUse)) : Bool :=
  match shape with
  | .multiLevelOrOther => false
  | .singleLevelObjectPointer =>
      !isExcludedFormal mode &&
      formalRoot &&
      hasCopy &&
      noSharedCopy &&
      uses.all (fun (s, u) => cursorUseAdmitted s u)

/-! ## Positive admissions -/

theorem const_or_mut_string_walk_admitted (mode : FormalCustodyMode)
    (hmode : isExcludedFormal mode = false) :
    formalCursorCopyAdmitted .singleLevelObjectPointer mode true true true
      [(.formal, .copyToCursor), (.cursorCopy, .derefRead), (.cursorCopy, .cursorStepDiscarded)] = true := by
  simp [formalCursorCopyAdmitted, hmode, cursorUseAdmitted]

theorem stepped_deref_walk_admitted :
    formalCursorCopyAdmitted .singleLevelObjectPointer .uncontracted true true true
      [(.formal, .copyToCursor), (.cursorCopy, .cursorStepDerefRead)] = true := by
  decide

theorem pointer_range_walk_admitted :
    formalCursorCopyAdmitted .singleLevelObjectPointer .borrowed true true true
      [(.formal, .copyToCursor), (.formal, .pointerArithSafe),
       (.cursorCopy, .orderedComparison), (.cursorCopy, .derefRead),
       (.cursorCopy, .cursorStepDiscarded), (.cursorCopy, .pointerDiff)] = true := by
  decide

theorem borrowed_call_during_walk_admitted :
    formalCursorCopyAdmitted .singleLevelObjectPointer .uncontracted true true true
      [(.formal, .copyToCursor), (.cursorCopy, .derefRead),
       (.cursorCopy, .borrowedCallArg), (.cursorCopy, .cursorStepDiscarded)] = true := by
  decide

/-! ## Fail-closed negative controls -/

theorem multi_level_pointer_refused (mode : FormalCustodyMode) (fr hc ns : Bool)
    (uses : List (CursorSubject × CursorUse)) :
    formalCursorCopyAdmitted .multiLevelOrOther mode fr hc ns uses = false := rfl

theorem custody_contract_formal_refused (shape : FormalPointerShape)
    (mode : FormalCustodyMode) (hmode : isExcludedFormal mode = true)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse)) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  cases shape <;> simp [formalCursorCopyAdmitted, hmode]

theorem non_formal_root_refused (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (hc ns : Bool) (uses : List (CursorSubject × CursorUse)) :
    formalCursorCopyAdmitted shape mode false hc ns uses = false := by
  cases shape <;> simp [formalCursorCopyAdmitted]

private theorem all_false_of_mem {uses : List (CursorSubject × CursorUse)}
    {subj : CursorSubject} {u : CursorUse}
    (hmem : (subj, u) ∈ uses) (hbad : cursorUseAdmitted subj u = false) :
    uses.all (fun (s, u) => cursorUseAdmitted s u) = false := by
  rw [List.all_eq_false]
  exact ⟨(subj, u), hmem, by simp [hbad]⟩

theorem custody_call_on_copy_withholds (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (hmem : (.cursorCopy, .custodyOrUncontractedCallArg) ∈ uses) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  have hall := all_false_of_mem hmem rfl
  cases shape <;> simp [formalCursorCopyAdmitted, hall]

theorem store_to_memory_withholds (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (subj : CursorSubject) (hmem : (subj, .storeToMemory) ∈ uses) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  have hbad : cursorUseAdmitted subj .storeToMemory = false := by cases subj <;> rfl
  have hall := all_false_of_mem hmem hbad
  cases shape <;> simp [formalCursorCopyAdmitted, hall]

theorem return_of_copy_withholds (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (hmem : (.cursorCopy, .returnValue) ∈ uses) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  have hall := all_false_of_mem hmem rfl
  cases shape <;> simp [formalCursorCopyAdmitted, hall]

theorem pointee_write_withholds (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (subj : CursorSubject) (hmem : (subj, .pointeeWrite) ∈ uses) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  have hbad : cursorUseAdmitted subj .pointeeWrite = false := by cases subj <;> rfl
  have hall := all_false_of_mem hmem hbad
  cases shape <;> simp [formalCursorCopyAdmitted, hall]

theorem addr_taken_withholds (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (subj : CursorSubject) (hmem : (subj, .addrTaken) ∈ uses) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  have hbad : cursorUseAdmitted subj .addrTaken = false := by cases subj <;> rfl
  have hall := all_false_of_mem hmem hbad
  cases shape <;> simp [formalCursorCopyAdmitted, hall]

theorem external_rebind_withholds (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (hmem : (.cursorCopy, .rebindFromExternal) ∈ uses) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  have hall := all_false_of_mem hmem rfl
  cases shape <;> simp [formalCursorCopyAdmitted, hall]

theorem consumed_step_withholds (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (hmem : (.cursorCopy, .cursorStepConsumed) ∈ uses) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  have hall := all_false_of_mem hmem rfl
  cases shape <;> simp [formalCursorCopyAdmitted, hall]

theorem escaping_arith_withholds (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (subj : CursorSubject) (hmem : (subj, .pointerArithEscaping) ∈ uses) :
    formalCursorCopyAdmitted shape mode fr hc ns uses = false := by
  have hbad : cursorUseAdmitted subj .pointerArithEscaping = false := by cases subj <;> rfl
  have hall := all_false_of_mem hmem hbad
  cases shape <;> simp [formalCursorCopyAdmitted, hall]

/-! ## Transfer soundness and W4 summary signal preservation -/

theorem admitted_cursor_copy_preserves_obligations
    (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (st : State) (d src : Nat) :
    (alias (formalCursorCopyAdmitted shape mode fr hc ns uses) st d src).1.obligations =
      st.obligations :=
  the_copy_changes_no_obligation _ st d src

theorem admitted_cursor_copy_leaves_dest_unbound
    (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (hadmit : formalCursorCopyAdmitted shape mode fr hc ns uses = true)
    (st : State) (d src : Nat) (hsrc : st.bindings src = none) :
    (alias (formalCursorCopyAdmitted shape mode fr hc ns uses) st d src).1.bindings d = none := by
  rw [hadmit]
  simpa [hsrc] using the_copy_denotes_what_the_source_denotes st d src hsrc

theorem admitted_cursor_copy_reports_no_unresolved_alias
    (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (hadmit : formalCursorCopyAdmitted shape mode fr hc ns uses = true)
    (st : State) (d src : Nat) (hsrc : st.bindings src = none) :
    (alias (formalCursorCopyAdmitted shape mode fr hc ns uses) st d src).2 = false := by
  rw [hadmit]
  exact the_admitted_copy_reports_nothing st d src hsrc

theorem bound_formal_never_uses_cursor_copy
    (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (st : State) (d src : Nat) (b : Binding) (hbound : st.bindings src = some b) :
    alias (formalCursorCopyAdmitted shape mode fr hc ns uses) st d src = oldAlias st d src :=
  a_bound_source_keeps_the_old_answer _ st d src b hbound

theorem withheld_cursor_copy_preserves_w4_signal
    (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (hwithheld : formalCursorCopyAdmitted shape mode fr hc ns uses = false)
    (st : State) (d src : Nat) (hsrc : st.bindings src = none) :
    (alias (formalCursorCopyAdmitted shape mode fr hc ns uses) st d src).2 = true := by
  rw [hwithheld]
  simp [alias, oldAlias, hsrc]

theorem release_of_admitted_copy_refuses
    (shape : FormalPointerShape) (mode : FormalCustodyMode)
    (fr hc ns : Bool) (uses : List (CursorSubject × CursorUse))
    (hadmit : formalCursorCopyAdmitted shape mode fr hc ns uses = true)
    (st : State) (d src : Nat) (hsrc : st.bindings src = none) :
    release (alias (formalCursorCopyAdmitted shape mode fr hc ns uses) st d src).1 d = .refused := by
  rw [hadmit]
  exact a_release_of_the_copy_refuses st d src hsrc

end QCore.IndexTraversalFormalCopy
