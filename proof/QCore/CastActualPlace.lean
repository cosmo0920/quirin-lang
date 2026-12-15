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

import QCore.CastSemantics
import QCore.TypedActualCastSizeof

/-!
# A pointer view of a member place at a call actual (card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 3, rule 12h amended; narrowed by card R12H-NARROW)

Rule 12h's hook H-U removed an identity-preserving cast of a **plain name**
at a value position and lowered the uncast statement. Round 3 extended the
removal, at a **call actual only**, to a member-chain place over a plain
name (`(const char *)a->name`), which hook H-U0 already reads as that place.
Its table (`placeViewRemovedRound3`) removed every identity-preserving class,
a `punned-view` and any pointee included, so a cast rule 10k's FL-05
amendment refuses at the same position (`(mtx_t *)t->data`, a union pointee;
`(int *)t->next`, a punned view) was removed and the statement admitted
through a keyword-spelled base.

Card R12H-NARROW narrows the table to FL-05's (`placeViewRemoved`): a view is
removed exactly when `QCore.TypedActualCastSizeof.admitPointerCastActual`
admits it, at a call actual, of a member-chain place. The Rust decision
(`place_view_removed` in `legacy_cast_semantics.rs`) calls FL-05's
`admit_pointer_cast_actual` and is bound to `PLACE_VIEW_VECTORS`. The
soundness argument is `QCore.CastSemantics.view_preserves_identity`: the
converted value carries the operand's identity, so the uncast actual hands
the callee exactly the identity the cast one does, and the older routes
decide it at its position.

## What this is not

A model of the classifier: that the uncast statement is lowered by the
older routes, which decide the place at the contract's position, and that
`actual_cast_input` reads Clang's cast faithfully, are the gateway's;
faithful extraction is trust boundary 28.
-/

namespace QCore.CastActualPlace

open QCore.CastSemantics
open QCore.TypedActualCastSizeof

/-- Round 3's table, before card R12H-NARROW: an identity-preserving class, at
a call actual, of a member-chain place, with no `volatile`/`_Atomic` result.
Kept only to state that the narrowed table refines it. -/
def placeViewRemovedRound3 (identityPreserving callActual memberPlace qualified : Bool) : Bool :=
  identityPreserving && callActual && memberPlace && !qualified

/-- Round 3's identity-preserving classes (`byte-view`, `typed-view`,
`punned-view`, `qualifier`) on FL-05's class projection. -/
def round3Identity : CastClass → Bool
  | .byteView | .typedView | .punnedView | .qualifier => true
  | _ => false

/-- The narrowed decision: FL-05's admission of the cast (read at a `Borrowed`
reading), at a call actual, of a member-chain place. -/
def placeViewRemoved (cast : PointerCastActualInput) (callActual memberPlace : Bool) : Bool :=
  admitPointerCastActual cast && callActual && memberPlace

/-- The Rust's `PLACE_VIEW_VECTORS`: (class, pointee, `volatile`/`_Atomic` on
either side, at a call actual, a member-chain place, removed), every cast read
at `Borrowed`. -/
def placeViewVectors :
    List (CastClass × CastPointee × Bool × Bool × Bool × Bool) :=
  [(.byteView, .byte, false, true, true, true),
   (.typedView, .taggedStruct, false, true, true, true),
   (.typedView, .scalar, false, true, true, true),
   (.qualifier, .byte, false, true, true, true),
   (.punnedView, .scalar, false, true, true, false),
   (.punnedView, .taggedStruct, false, true, true, false),
   (.typedView, .other, false, true, true, false),
   (.byteView, .byte, true, true, true, false),
   (.scalar, .scalar, false, true, true, false),
   (.byteView, .byte, false, false, true, false),
   (.byteView, .byte, false, true, false, false)]

theorem place_view_vectors_hold :
    placeViewVectors.all (fun (c, p, q, a, m, r) =>
      placeViewRemoved ⟨.borrowed, c, q, p⟩ a m == r) = true := by
  decide

/-- The narrowed table is FL-05's table at a call actual of a member place:
H-U and the typed call-actual reader share one classifier. -/
theorem the_table_is_the_typed_actual_table (cast : PointerCastActualInput) :
    placeViewRemoved cast true true = admitPointerCastActual cast := by
  simp [placeViewRemoved]

/-- Only at a call actual (never an initializer, assignment value or pointer
step, where a plain name alone is removed). -/
theorem only_a_call_actual_is_uncast (cast : PointerCastActualInput) (m : Bool) :
    placeViewRemoved cast false m = false := by
  simp [placeViewRemoved]

/-- A `punned-view` is never removed at a call actual. -/
theorem a_punned_view_is_never_removed (pos : ActualPosition) (q : Bool) (p : CastPointee)
    (a m : Bool) : placeViewRemoved ⟨pos, .punnedView, q, p⟩ a m = false := by
  cases pos <;> cases q <;> cases p <;> rfl

/-- A pointee FL-05 does not classify positively (a `union`, an opaque record
typedef, a pointer, a function) is never removed. -/
theorem an_unclassified_pointee_is_never_removed (pos : ActualPosition) (c : CastClass)
    (q a m : Bool) : placeViewRemoved ⟨pos, c, q, .other⟩ a m = false := by
  cases pos <;> cases c <;> cases q <;> rfl

/-- A qualified (`volatile`/`_Atomic` on either side) view is never removed. -/
theorem a_qualified_view_is_kept (pos : ActualPosition) (c : CastClass) (p : CastPointee)
    (a m : Bool) : placeViewRemoved ⟨pos, c, true, p⟩ a m = false := by
  cases pos <;> cases c <;> cases p <;> rfl

/-- The narrowing only removes admissions: whatever the narrowed table removes,
round 3's table removed too (its `qualified` read the result side only, so a
result-side qualifier is one FL-05 counts). -/
theorem the_narrowed_table_refines_round_3 (cast : PointerCastActualInput) (a m q : Bool)
    (hq : q = true → cast.volatileOrAtomicResult = true)
    (h : placeViewRemoved cast a m = true) :
    placeViewRemovedRound3 (round3Identity cast.castClass) a m q = true := by
  cases cast with
  | mk pos c vol p =>
    cases a <;> cases m <;> cases q <;> cases vol <;> cases pos <;> cases c <;> cases p <;>
      simp_all [placeViewRemoved, placeViewRemovedRound3, round3Identity,
        admitPointerCastActual, isIdentityPreservingPointerCast]

/-- A removed view preserves the place's identity: the uncast actual is the
same identity (`view_preserves_identity`), so removing it changes nothing a
custody route reads. -/
theorem a_removed_view_is_the_place (transfer : Int → Int) (c : ConvClass) (target : Pointee)
    (v v' : Val) (hc : c = .byteView ∨ c = .typedView ∨ c = .punnedView ∨ c = .qualifier)
    (h : convert transfer c target v = .value v') : identityOf v' = identityOf v :=
  view_preserves_identity transfer c target v v' hc h

end QCore.CastActualPlace
