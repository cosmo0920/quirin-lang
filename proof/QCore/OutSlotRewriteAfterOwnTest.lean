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

import QCore.MemberMoveOut

/-!
# A slot written, tested with a scalar, then re-stored (card OUT-SLOT-REWRITE-AFTER-OWN-TEST, gateway rule 74l amended)

USER DECISION 2026-12-01: launch the card. `rd_kafka_assignment` /
`rd_kafka_subscription` store the moved member into `*partitions`, then
`if (!*partitions && !err) *partitions = rd_kafka_topic_partition_list_new(0);`.

The module has three parts.

1. **The connective's lowering** (`restores`): rule 5h's condition CFG
   evaluates `B` of `A && B` only on `A`'s true edge, so under a slot test
   leaf the re-store runs only on a path where the slot reads null.
2. **The paths of a body** (`paths`): a first store (owned and possibly null,
   owned and non-null, a borrowed value, an object released before the test), then one
   test shape, then the re-store where the test holds. Each path ends with
   what the slot holds and whether the re-store overwrote a live owned
   object (a leak, which fails rule 85's fully-`Safe` check).
3. **The published mode** (`published`): nothing when a path leaks, else
   `QCore.MemberMoveOut.slotMode` over the null run's exits and an owned run
   that never keeps the caller's object (the first store overwrites it).
   `rewriteVectors` are the Rust `REWRITE_VECTORS` of
   `legacy_out_slot_rewrite.rs`, one per fixture.

## What this is not

A model of the transfer function or of Clang. That the engine's runs are
these paths is the gateway's (trust boundary 28); the fixtures check it per
vector.
-/

namespace QCore.OutSlotRewriteAfterOwnTest

open QCore.CustodySummary (OutSlot Disposition)
open QCore.OwnedOutFormalDelivery (outMode live)
open QCore.MemberMoveOut (SlotMode slotMode)

/-- What the first store puts in the slot. -/
inductive First where
  /-- An owned, possibly-null result (the moved member, `c_item_new`). -/
  | ownedNullable
  /-- An owned, non-null result. -/
  | ownedNonnull
  /-- A value with no custody the body can name (a borrowed member). -/
  | borrowed
  /-- An owned object released before the test. -/
  | released
  deriving DecidableEq, Repr

/-- The controlling expression guarding the re-store. -/
inductive Test where
  /-- `!*out && !err`: the rows' shape. -/
  | slotAndScalar
  /-- `!*out`: the scalar part omitted. -/
  | slotOnly
  /-- `*out && !err`: the re-store when the slot is non-null. -/
  | nonnullAndScalar
  /-- `!*other && !err`: a test of a different slot. -/
  | otherAndScalar
  /-- `!err`: no slot test. -/
  | scalarOnly
  deriving DecidableEq, Repr

/-- What the slot holds at an exit. -/
inductive Held where
  | null
  | live
  | ambiguous
  | released
  deriving DecidableEq, Repr

/-- The slot after the first store, given the possibly-null result's arm. -/
def firstHeld : First → Bool → Held
  | .ownedNullable, true => .null
  | .ownedNullable, false => .live
  | .ownedNonnull, _ => .live
  | .borrowed, _ => .ambiguous
  | .released, _ => .released

/-- The arms a first store's result can take (`true`: null). -/
def firstArms : First → List Bool
  | .ownedNullable => [true, false]
  | _ => [false]

/-- What a slot test leaf can read for a slot holding `h`: the binding
decides `null` and `live`; any other value takes either edge. -/
def slotReads : Held → List Bool
  | .null => [true]
  | .live => [false]
  | _ => [true, false]

/-- Part 1: whether the re-store runs on a path, by C's short-circuit order
(`A && B` evaluates `B` only where `A` held). -/
def restores : Test → (slotNull scalar otherNull : Bool) → Bool
  | .slotAndScalar, slotNull, scalar, _ => slotNull && scalar
  | .slotOnly, slotNull, _, _ => slotNull
  | .nonnullAndScalar, slotNull, scalar, _ => !slotNull && scalar
  | .otherAndScalar, _, scalar, otherNull => otherNull && scalar
  | .scalarOnly, _, scalar, _ => scalar

/-- One path's end: the slot's content and whether a live owned object was
overwritten. -/
structure PathEnd where
  held : Held
  leaked : Bool
  deriving DecidableEq, Repr

def step (h : Held) (restore : Bool) : PathEnd :=
  if restore then ⟨.live, h == .live⟩ else ⟨h, false⟩

/-- Part 2: every path of the body. -/
def paths (first : First) (test : Test) : List PathEnd :=
  (firstArms first).flatMap fun arm =>
    let h := firstHeld first arm
    (slotReads h).flatMap fun slotNull =>
      [true, false].flatMap fun scalar =>
        [true, false].map fun otherNull =>
          step h (restores test slotNull scalar otherNull)

/-- The exit spelling W4's reader takes. -/
def exitSlot : Held → OutSlot
  | .null => .null
  | .live => live
  | .ambiguous => .ambiguous
  | .released => .site false .released false

/-- Part 3: the mode published for a body, `none` when a path leaks. -/
def published (first : First) (test : Test) : SlotMode :=
  let ends := paths first test
  if ends.any (·.leaked) then .none
  else slotMode (ends.map (exitSlot ·.held)) (ends.map fun _ => false)

/-- The Rust `REWRITE_VECTORS`, in `REWRITE_FILLS` order: first store, test,
the distinct exits of the null run, whether a path leaks, the published
mode. -/
def rewriteVectors : List (First × Test × List Held × Bool × SlotMode) := [
  (.ownedNullable, .slotAndScalar, [.live, .null], false, .nullOnly true),
  (.ownedNullable, .slotOnly, [.live], false, .nullOnly false),
  (.ownedNonnull, .slotAndScalar, [.live], false, .nullOnly false),
  (.ownedNullable, .nonnullAndScalar, [.null, .live], true, .none),
  (.ownedNullable, .otherAndScalar, [.live, .null], true, .none),
  (.ownedNonnull, .scalarOnly, [.live], true, .none),
  (.borrowed, .slotAndScalar, [.live, .ambiguous], false, .none),
  (.released, .slotAndScalar, [.live, .released], false, .none)
]

theorem rewrite_vectors_hold :
    rewriteVectors.all (fun (f, t, exits, leaked, m) =>
      ((paths f t).map (·.held)).eraseDups == exits
        && (paths f t).any (·.leaked) == leaked
        && published f t == m) = true := by
  decide

/-! ## Why the reading is sound -/

/-- Under the rows' test the re-store runs only where the slot read null. -/
theorem the_restore_arm_reads_the_slot_null (slotNull scalar otherNull : Bool)
    (runs : restores .slotAndScalar slotNull scalar otherNull = true) : slotNull = true := by
  simp [restores] at runs
  exact runs.1

/-- Nor without the scalar. -/
theorem the_scalar_part_is_not_needed (slotNull scalar otherNull : Bool)
    (runs : restores .slotOnly slotNull scalar otherNull = true) : slotNull = true := by
  simpa [restores] using runs

/-- So no path of the rows' shape overwrites a live owned object, whatever
the first store. -/
theorem the_rows_shape_overwrites_nothing (first : First) :
    (paths first .slotAndScalar).all (fun e => !e.leaked) = true := by
  cases first <;> decide

/-- A published mode never comes from a body with a leaking path. -/
theorem a_published_mode_has_no_leak (first : First) (test : Test)
    (published_some : published first test ≠ .none) :
    (paths first test).all (fun e => !e.leaked) = true := by
  revert published_some
  cases first <;> cases test <;> decide

/-- Every exit of a published body holds exactly one live owned object or
null: the fresh list on the re-store's arm, the first object otherwise. -/
theorem a_published_body_ends_with_one_object_or_null (first : First) (test : Test)
    (published_some : published first test ≠ .none) :
    (paths first test).all (fun e => e.held == .live || e.held == .null) = true := by
  revert published_some
  cases first <;> cases test <;> decide

/-- The published mode is only ever mode (b): the first store overwrote the
caller's object, so no caller whose slot is not known null reads it. -/
theorem only_mode_b_is_published (first : First) (test : Test) :
    published first test = .none ∨ ∃ n, published first test = .nullOnly n := by
  cases first <;> cases test <;> decide

/-- The near misses: the re-store when the slot is non-null leaks the first
object; a test of another slot or no slot test overwrites a live one. -/
theorem a_restore_over_a_live_object_leaks :
    (paths .ownedNullable .nonnullAndScalar).any (·.leaked) = true ∧
    (paths .ownedNullable .otherAndScalar).any (·.leaked) = true ∧
    (paths .ownedNonnull .scalarOnly).any (·.leaked) = true := by
  decide

/-- A borrowed or released first object publishes nothing, though no path
leaks: the slot it leaves is no delivery. -/
theorem a_borrowed_or_released_first_object_publishes_nothing :
    published .borrowed .slotAndScalar = .none ∧ published .released .slotAndScalar = .none := by
  decide

end QCore.OutSlotRewriteAfterOwnTest
