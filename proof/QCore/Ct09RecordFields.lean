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

import QCore.SourceRecord

/-! CT09 case-bound proof leg (card `CTP-4`, route (b) — sequential record
access-proof binding).

CT09's scenario is "Distinct ordinary struct fields", expected "Accept only
after layout/access proof".

**Scope boundary (`AGGREGATE-CT09-LAYOUT`).** This leg covers the **access
proof** only: type formation (`admitType`), total construction (`construct`),
and distinct field projection (`projection_returns_what_construction_supplied` /
`two_distinct_fields_read_their_own_values`) on `CT09/case.qr`'s `Point` record
and its two constructed values `p` and `q`. The C struct **layout** leg remains
an executed sanitized native observation, not a proof. -/
namespace QCore.Ct09RecordFields

open QCore.SourceRecord

def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003
def digestMod : Nat := 2 ^ 64

def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * digestMul + x + 1) % digestMod) digestSeed

def mixStr (s : String) : Nat :=
  mixNats (s.toList.map Char.toNat)

def encodeAssignment (a : Assignment) : Nat :=
  mixNats (a.map fun entry => mixNats [mixStr entry.1, entry.2.toNat])

def mixCt09 (t : RecordType) (pAssign qAssign : Assignment) : Nat :=
  mixNats [mixStr t.name, mixNats ((names t).map mixStr),
    encodeAssignment pAssign, encodeAssignment qAssign]

/-- `type Point { x: i32, y: i32, weight: i32 }`. -/
def ct09Point : RecordType :=
  { name := "Point", fields := [⟨"x"⟩, ⟨"y"⟩, ⟨"weight"⟩] }

/-- `let p = Point { x: 65, y: 66, weight: base };` with `base = 40`. -/
def ct09PAssign : Assignment := [("x", 65), ("y", 66), ("weight", 40)]

/-- `let q = Point { weight: 9, y: 2, x: 1 };` (reordered supply). -/
def ct09QAssign : Assignment := [("weight", 9), ("y", 2), ("x", 1)]

/-- Transcription pin cross-checked by `compiler/tests/proof_leg_digests.rs`. -/
theorem ct09_record_digest : mixCt09 ct09Point ct09PAssign ct09QAssign = 280867379245354406 := by decide

/-- `Point` satisfies type formation (nonempty, within `maxFields`, distinct
field names). -/
theorem ct09_type_is_admitted : admitType ct09Point = true := by
  decide

/-- Constructing `p` succeeds and projecting its three distinct fields returns
the exact three distinct values supplied. -/
theorem ct09_p_distinct_fields_read_their_own_values :
    ∃ vp, construct ct09Point ct09PAssign = some vp ∧
      project vp "x" = some 65 ∧ project vp "y" = some 66 ∧ project vp "weight" = some 40 := by
  refine ⟨{ typeName := "Point", fields := [("x", 65), ("y", 66), ("weight", 40)] }, rfl, ?_⟩
  have hxy := two_distinct_fields_read_their_own_values ct09Point ct09PAssign
    { typeName := "Point", fields := [("x", 65), ("y", 66), ("weight", 40)] }
    "x" "y" 65 66 rfl (by decide) (by decide) rfl rfl
  have hw := projection_returns_what_construction_supplied ct09Point ct09PAssign
    { typeName := "Point", fields := [("x", 65), ("y", 66), ("weight", 40)] }
    "weight" 40 rfl (by decide) rfl
  exact ⟨hxy.1, hxy.2, hw⟩

/-- Constructing `q` in non-declared field order succeeds and projects each
field to the value supplied for that field, not by supply position. -/
theorem ct09_q_reordered_fields_read_their_own_values :
    ∃ vq, construct ct09Point ct09QAssign = some vq ∧
      project vq "weight" = some 9 ∧ project vq "x" = some 1 ∧ project vq "y" = some 2 := by
  refine ⟨{ typeName := "Point", fields := [("x", 1), ("y", 2), ("weight", 9)] }, rfl, ?_⟩
  have hwx := two_distinct_fields_read_their_own_values ct09Point ct09QAssign
    { typeName := "Point", fields := [("x", 1), ("y", 2), ("weight", 9)] }
    "weight" "x" 9 1 rfl (by decide) (by decide) rfl rfl
  have hy := projection_returns_what_construction_supplied ct09Point ct09QAssign
    { typeName := "Point", fields := [("x", 1), ("y", 2), ("weight", 9)] }
    "y" 2 rfl (by decide) rfl
  exact ⟨hwx.1, hwx.2, hy⟩

/-- Control (`bad_field.qr`): projecting an undeclared field returns `none`. -/
theorem ct09_undeclared_field_projection_is_none :
    (construct ct09Point ct09PAssign).bind (fun vp => project vp "z") = none := by
  rfl

/-- Control: duplicating a field name in `Point` fails type formation. -/
theorem ct09_duplicate_field_type_is_refused :
    admitType { name := "Point", fields := [⟨"x"⟩, ⟨"x"⟩, ⟨"weight"⟩] } = false := by
  rfl

/-- Control: omitting a declared field fails construction. -/
theorem ct09_incomplete_construction_is_refused :
    construct ct09Point [("x", 65), ("y", 66)] = none := by
  rfl

end QCore.Ct09RecordFields
