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

import QCore.ScalarCallsTyping

/-! The decision of `QCore.ScalarCallsTyping` for modules with typed errors and
records, in the shape of `scalar_calls_constructs.vectors.json` (card
SCALAR-CALLS-TYPE-SOUNDNESS, second slice). -/
namespace QCore.ScalarCallsConstructs

open QCore.ScalarTypes (Width)
open QCore.ScalarCallsTyping

/-- A module, an entry and its arguments. -/
structure Module where
  target : Option Width
  records : List Record
  program : List Function
  entry : Nat
  arguments : List Int

def decideModule (c : Module) : Outcome :=
  decideIn ⟨c.target, c.records⟩ c.program c.entry c.arguments

theorem decideModule_never_stuck (c : Module) : decideModule c ≠ .stuck ∧
    (decideModule c = .depth →
      ∃ tp, check ⟨c.target, c.records⟩ c.program = some tp ∧ recurs tp c.entry = true) :=
  decideIn_never_stuck _ _ _ _

/-- Record 0 holds eight records of 32 fields, then `extra` more fields. -/
def wide (extra : Nat) : Module :=
  ⟨none, [(List.range 8).map (fun n => (n, .record 1)) ++
      (List.range extra).map (fun n => (n + 8, .scalar .u8)),
    (List.range 32).map fun n => (n, .scalar .u8)], [.fn [] i32 [] (some (.int 1))], 0, []⟩

set_option maxRecDepth 4000 in
/-- The largest record has 256 leaves. `scalar_calls_typing_vectors.rs` checks the
same two modules against the compiler. -/
theorem leaf_bound : decideModule (wide 0) = .value 1 ∧ decideModule (wide 1) = .refused := by
  decide

end QCore.ScalarCallsConstructs
