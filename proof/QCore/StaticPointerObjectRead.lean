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

import QCore.ThreadLocalRead

/-!
# A static-duration pointer read is a custody-free value (card STATIC-POINTER-OBJECT-READ, gateway rule 54)

Extends `QCore.ThreadLocalRead` (rule 54) from thread-local pointer objects to
all static-duration pointer objects (file-scope `static`, `extern`, or tentative
definitions, and block-scope `static`/`extern` declarations) that are non-volatile
and non-atomic, copied into an automatic local under the exact same per-function
conditions.

Where admitted, copying an unmodified, unaddressed static-duration pointer object
into an automatic local drops the destination's binding (`returnNoneCall`),
preserving the resource frame and introducing no owned identity. Any write,
address-of, dereference, member access, call-argument use, non-pointer /
`volatile` / `_Atomic` qualification, or formal-parameter destination withholds
admission and keeps the old alias transfer; any release of the copy stays refused.
-/

namespace QCore.StaticPointerObjectRead

open QCore.ThreadLocalRead

/-- An object's storage duration (C11 6.2.4; `storage_duration::Storage`). -/
inductive StorageDuration where
  | automatic
  | staticDuration
  | threadLocal
  deriving DecidableEq, Repr

/-- Whether an object outlives every frame of the function naming it. -/
def outlivesFrame : StorageDuration → Bool
  | .automatic => false
  | .staticDuration => true
  | .threadLocal => true

/-- What kind of variable receives the copied value. -/
inductive DestinationKind where
  | automaticLocal
  | formalParameter
  | staticObject
  deriving DecidableEq, Repr

/-- Rule 54 admits only an automatic local as the destination (never a formal). -/
def validDestination : DestinationKind → Bool
  | .automaticLocal => true
  | .formalParameter => false
  | .staticObject => false

/-- Type and qualifier classification of the source object. -/
inductive ObjectQualifier where
  | plainObjectPointer
  | volatilePointer
  | atomicPointer
  | nonPointer
  deriving DecidableEq, Repr

/-- Only a non-volatile, non-atomic object-pointer type is admitted. -/
def isPlainObjectPointer : ObjectQualifier → Bool
  | .plainObjectPointer => true
  | _ => false

/-- Rule 54's combined admission gate for a static- or thread-duration pointer
object copied into a destination with per-function reference uses `refs`. -/
def admitsStaticCopy
    (storage : StorageDuration)
    (qual : ObjectQualifier)
    (dest : DestinationKind)
    (refs : List (Subject × Use)) : Bool :=
  outlivesFrame storage &&
    isPlainObjectPointer qual &&
    validDestination dest &&
    admits refs

theorem static_duration_outlives_frame :
    outlivesFrame .staticDuration = true := rfl

theorem thread_local_outlives_frame :
    outlivesFrame .threadLocal = true := rfl

theorem automatic_does_not_outlive_frame :
    outlivesFrame .automatic = false := rfl

/-- A formal-parameter destination is never admitted. -/
theorem formal_destination_is_refused
    (storage : StorageDuration) (qual : ObjectQualifier)
    (refs : List (Subject × Use)) :
    admitsStaticCopy storage qual .formalParameter refs = false := by
  simp [admitsStaticCopy, validDestination]

/-- A `volatile`, `_Atomic`, or non-pointer static object is never admitted. -/
theorem non_plain_pointer_is_refused
    (storage : StorageDuration) (qual : ObjectQualifier)
    (dest : DestinationKind) (refs : List (Subject × Use))
    (h : qual ≠ .plainObjectPointer) :
    admitsStaticCopy storage qual dest refs = false := by
  cases qual with
  | plainObjectPointer => exact absurd rfl h
  | volatilePointer => simp [admitsStaticCopy, isPlainObjectPointer]
  | atomicPointer => simp [admitsStaticCopy, isPlainObjectPointer]
  | nonPointer => simp [admitsStaticCopy, isPlainObjectPointer]

/-- A write (`=` or compound/inc/dec) to the static object withholds admission. -/
theorem write_to_static_object_is_refused
    (storage : StorageDuration) (qual : ObjectQualifier)
    (dest : DestinationKind) (refs : List (Subject × Use))
    (u : Use) (hu : u = .rebind ∨ u = .write) (h : (Subject.object, u) ∈ refs) :
    admitsStaticCopy storage qual dest refs = false := by
  have hfalse : admits refs = false := a_write_to_the_object_withholds refs u hu h
  simp [admitsStaticCopy, hfalse]

/-- Taking `&`, dereferencing, selecting a member, or passing the static object
or a copy as a call argument withholds admission. -/
theorem address_deref_or_call_is_refused
    (storage : StorageDuration) (qual : ObjectQualifier)
    (dest : DestinationKind) (refs : List (Subject × Use))
    (s : Subject) (u : Use)
    (hu : u = .address ∨ u = .dereference ∨ u = .callArgument ∨ u = .other)
    (h : (s, u) ∈ refs) :
    admitsStaticCopy storage qual dest refs = false := by
  have hfalse : admits refs = false := a_use_through_it_withholds refs s u hu h
  simp [admitsStaticCopy, hfalse]

/-- Copying an admitted static-duration pointer object into an automatic local
preserves the resource frame (no obligation is created or discharged). -/
theorem admitted_static_copy_preserves_frame
    (refs : List (Subject × Use))
    (hadmit : admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs = true)
    (st : State) (d src : Nat) :
    (alias (admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs) st d src).1.obligations =
      st.obligations := by
  rw [hadmit]
  exact the_copy_changes_no_obligation st d src

/-- Copying an admitted unbound static-duration pointer object into an automatic
local introduces no owned identity: the destination holds no binding. -/
theorem admitted_static_copy_introduces_no_identity
    (refs : List (Subject × Use))
    (hadmit : admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs = true)
    (st : State) (d src : Nat) (hsrc : st.bindings src = none) :
    (alias (admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs) st d src).1.bindings d =
      none := by
  rw [hadmit]
  exact the_copy_is_unbound st d src hsrc

/-- An admitted static copy has the exact `return_none` transfer with no diagnostic. -/
theorem admitted_static_copy_is_return_none
    (refs : List (Subject × Use))
    (hadmit : admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs = true)
    (st : State) (d src : Nat) (hsrc : st.bindings src = none) :
    alias (admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs) st d src =
      (returnNoneCall st d, false) := by
  rw [hadmit]
  exact the_copy_is_the_return_none_reading st d src hsrc

/-- Returning the copy of an admitted static-duration pointer object escapes nothing. -/
theorem returning_static_copy_escapes_nothing
    (refs : List (Subject × Use))
    (hadmit : admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs = true)
    (st : State) (d src : Nat) (hsrc : st.bindings src = none) :
    escapeIfOwned
      (alias (admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs) st d src).1 d =
      [] := by
  rw [hadmit]
  exact returning_the_copy_escapes_nothing st d src hsrc

/-- Releasing the copy of an admitted static-duration pointer object stays refused. -/
theorem release_of_static_copy_refuses
    (refs : List (Subject × Use))
    (hadmit : admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs = true)
    (st : State) (d src : Nat) (hsrc : st.bindings src = none) :
    release
      (alias (admitsStaticCopy .staticDuration .plainObjectPointer .automaticLocal refs) st d src).1 d =
      .refused := by
  rw [hadmit]
  exact a_release_of_the_copy_refuses st d src hsrc

/-- Whenever admission is withheld, the old alias transfer runs unchanged. -/
theorem withheld_static_copy_keeps_old_transfer
    (storage : StorageDuration) (qual : ObjectQualifier)
    (dest : DestinationKind) (refs : List (Subject × Use))
    (hwithheld : admitsStaticCopy storage qual dest refs = false)
    (st : State) (d src : Nat) :
    alias (admitsStaticCopy storage qual dest refs) st d src = oldAlias st d src := by
  rw [hwithheld]
  exact the_withheld_answer_is_unchanged st d src

end QCore.StaticPointerObjectRead
