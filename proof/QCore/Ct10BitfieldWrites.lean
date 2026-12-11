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

import QCore.BitfieldSourceConcurrency

/-! CT10 case-bound proof leg (card `CTP-4`, route (b) — bit-field
concurrency footprint binding).

CT10's scenario is "Adjacent bit-fields in one memory location", expected
"Reject independent concurrent writes". In `CT10/case.qr`:
- `left: bits<0, 0, 3, 0, 4>` spawned at 0, joined at 2;
- `right: bits<0, 3, 5, 0, 4>` spawned at 1, joined at 3.

**Explicit premises.** Conditional on `SuccessfulTaskWindow` (every spawn and
join succeeds — `CT10-TASK-FAILURE-LIFETIME`), `DeclaredRecordLayout` (the
declared layout numbers match the target ABI), and `RustCorrespondence`. -/
namespace QCore.Ct10BitfieldWrites

open QCore.DisjointFootprint
open QCore.BitfieldSourceConcurrency

def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003
def digestMod : Nat := 2 ^ 64

def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * digestMul + x + 1) % digestMod) digestSeed

def encodeStorage : SourceStorage → List Nat
  | .field off sz => [0, off, sz]
  | .bits unit bitOff bitW byteOff byteSz => [1, unit, bitOff, bitW, byteOff, byteSz]

def encodeWrite (w : WorkerWrite) : Nat :=
  mixNats ([w.spawn, w.join] ++ encodeStorage w.storage)

def mixCt10 (left right : WorkerWrite) : Nat :=
  mixNats [encodeWrite left, encodeWrite right]

def ct10LeftWrite : WorkerWrite := ⟨0, 2, .bits 0 0 3 0 4⟩
def ct10RightWrite : WorkerWrite := ⟨1, 3, .bits 0 3 5 0 4⟩

/-- Transcription pin cross-checked by `compiler/tests/proof_leg_digests.rs`. -/
theorem ct10_bitfield_digest : mixCt10 ct10LeftWrite ct10RightWrite = 10269183562563513410 := by decide

/-- CT10's two adjacent bit-field writes in storage unit 0 are refused as
`sharedBitfieldUnit`. -/
theorem ct10_adjacent_bitfields_are_refused :
    sourceDecision ct10LeftWrite ct10RightWrite = some (.refused .sharedBitfieldUnit) := by
  decide

/-- Conditional on `SuccessfulTaskWindow` (`CT10-TASK-FAILURE-LIFETIME`) and
`RustCorrespondence`, the compiled Rust decision on CT10's writes is
`some (.refused .sharedBitfieldUnit)`. -/
theorem ct10_rust_refuses_under_successful_window
    (rustDecision : Option Decision)
    (spawnResults joinResults : List Bool)
    (_successful : SuccessfulTaskWindow spawnResults joinResults)
    (corresponds : RustCorrespondence ct10LeftWrite ct10RightWrite rustDecision) :
    rustDecision = some (.refused .sharedBitfieldUnit) := by
  rw [corresponds.sameDecision]
  exact ct10_adjacent_bitfields_are_refused

/-- Control (`distinct_units.qr`): bit-fields in distinct storage units with
disjoint byte ranges are admitted. -/
theorem ct10_distinct_units_control_is_admitted :
    sourceDecision ⟨0, 2, .bits 0 0 3 0 4⟩ ⟨1, 3, .bits 1 0 5 4 4⟩ = some .disjoint := by
  decide

/-- Control (`addressable.qr`): ordinary disjoint fields are admitted. -/
theorem ct10_addressable_fields_control_is_admitted :
    sourceDecision ⟨0, 2, .field 0 4⟩ ⟨1, 3, .field 4 4⟩ = some .disjoint := by
  decide

/-- Control: sequentialized writes (non-overlapping spawn/join windows) are not
a concurrent question (`none`). -/
theorem ct10_sequentialized_control_answers_none :
    sourceDecision ⟨0, 1, .bits 0 0 3 0 4⟩ ⟨2, 3, .bits 0 3 5 0 4⟩ = none := by
  exact sequentialized_writes_are_not_a_concurrent_question (.bits 0 0 3 0 4) (.bits 0 3 5 0 4)

end QCore.Ct10BitfieldWrites
