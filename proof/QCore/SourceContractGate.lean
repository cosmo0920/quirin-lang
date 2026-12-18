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

/-!
# One code for an unenforced source contract on every route (card CONF-Q020-Q021-SPLIT)

No route consumes the inline `contract { … }` block written on a source
function. Before this card the refusal was split by route: the sequential
whole-program route and `source.scalar-calls.v1` refused a nonempty block at
`Q021` and admitted an empty one, the scoped-task route refused every block at
`Q020`, `source.resource-calls.v1` refused an empty block at `Q020` and a
nonempty one at `Q021`, the mutex and flat-epoch profiles refused at `Q600`,
and nine routes admitted even a nonempty block unread.

The driver now applies one gate (`qcore_frontend::source_contract_gate`)
before any route lowers the module. This module states that gate:

1. **The decision** (`ContractBlock`, `admits`; single-source vectors
   `crates/qcore-verification/tests/vectors/source_contract_gate.vectors.json`,
   generated into `QCore.Vectors.SourceContractGateVectors`): only a function
   without a block is admitted; the empty block is decided explicitly and
   refuses (`empty_block_refuses`).
2. **The composition** (`compile`): the gate runs before a route's lowering,
   which is an arbitrary function here, so every theorem holds for every route
   of the driver's table. A module with any block refuses at `Q021` whatever
   the route (`refusal_is_route_independent`), so all routes have identical
   rejection coverage (`identical_rejection_coverage`).
3. **Fail-closed** (`gate_admits_nothing_new`): an admitted module is one the
   route alone admitted with the same result; the gate only removes
   admissions, so no `Unknown` or refusal moves toward a result.

## What this is not

A model of the parser: that `function_contract` is `Some` exactly when the
source spells a `contract` block on the function, and that its `clauses` are
the block's clauses, is the frontend's trust boundary. Extern declarations'
inline blocks (`Q027`, `Q034`) and a library's `quant variant` maps are not
source functions' blocks and are not modelled here.
-/

namespace QCore.SourceContractGate

/-- The shape of one source function's `contract` block. -/
inductive ContractBlock where
  | absent
  | empty
  | clauses
  deriving DecidableEq, Repr

/-- `ContractBlock::admits`: the gate's decision for one function. -/
def admits : ContractBlock → Bool
  | .absent => true
  | .empty => false
  | .clauses => false

/-- The code every route refuses an unenforced source contract at. -/
def unenforcedCode : String := "Q021"

theorem admits_iff_absent (b : ContractBlock) : admits b = true ↔ b = .absent := by
  cases b <;> simp [admits]

/-- The decision the card makes explicitly: an empty block is not a wildcard. -/
theorem empty_block_refuses : admits .empty = false := rfl

theorem clauses_refuse : admits .clauses = false := rfl

/-- A route's outcome: a refusal naming its code, or an admitted result. -/
inductive Outcome (α : Type) where
  | refused (code : String)
  | admitted (result : α)
  deriving DecidableEq, Repr

/-- Whether the gate refuses a module, given the blocks of its source
functions. No route is an argument. -/
def gateRefuses (blocks : List ContractBlock) : Bool :=
  !(blocks.all admits)

/-- `compile_elaborated_source` from the gate on: the gate runs before the
selected route's lowering `lower`, which is any function. -/
def compile {α : Type} (lower : List ContractBlock → Outcome α)
    (blocks : List ContractBlock) : Outcome α :=
  if gateRefuses blocks then .refused unenforcedCode else lower blocks

theorem gateRefuses_iff (blocks : List ContractBlock) :
    gateRefuses blocks = true ↔ ∃ b ∈ blocks, b ≠ .absent := by
  unfold gateRefuses
  constructor
  · intro h
    have hall : blocks.all admits = false := by
      cases hb : blocks.all admits <;> simp_all
    rcases List.all_eq_false.mp hall with ⟨b, mem, hb⟩
    exact ⟨b, mem, fun eq => by subst eq; simp [admits] at hb⟩
  · rintro ⟨b, mem, hb⟩
    have hall : blocks.all admits = false := by
      apply List.all_eq_false.mpr
      exact ⟨b, mem, by cases b <;> simp_all [admits]⟩
    simp [hall]

/-- Any block, on any route, refuses at `Q021`. -/
theorem refuses_at_unenforced_code {α : Type} (lower : List ContractBlock → Outcome α)
    {blocks : List ContractBlock} {b : ContractBlock} (mem : b ∈ blocks)
    (present : b ≠ .absent) : compile lower blocks = .refused unenforcedCode := by
  have h : gateRefuses blocks = true := (gateRefuses_iff blocks).mpr ⟨b, mem, present⟩
  simp [compile, h]

/-- In particular an empty block refuses on every route. -/
theorem empty_block_refuses_on_every_route {α : Type}
    (lower : List ContractBlock → Outcome α) {blocks : List ContractBlock}
    (mem : ContractBlock.empty ∈ blocks) :
    compile lower blocks = .refused unenforcedCode :=
  refuses_at_unenforced_code lower mem (by decide)

/-- Two routes give the same refusal for a module with a block: the code
does not depend on the route. -/
theorem refusal_is_route_independent {α β : Type}
    (lower₁ : List ContractBlock → Outcome α) (lower₂ : List ContractBlock → Outcome β)
    {blocks : List ContractBlock} (refused : gateRefuses blocks = true) :
    compile lower₁ blocks = .refused unenforcedCode ∧
      compile lower₂ blocks = .refused unenforcedCode := by
  simp [compile, refused]

/-- Identical rejection coverage: the set of modules the gate refuses is the
same on every route (it is `gateRefuses`, which reads no route), and on each
route that set is refused at `Q021`. -/
theorem identical_rejection_coverage {α : Type} (lower : List ContractBlock → Outcome α)
    (blocks : List ContractBlock) :
    gateRefuses blocks = true → compile lower blocks = .refused unenforcedCode := by
  intro h
  simp [compile, h]

/-- An admitted module carries no block on any source function. -/
theorem admitted_module_has_no_block {α : Type} {lower : List ContractBlock → Outcome α}
    {blocks : List ContractBlock} {result : α}
    (admitted : compile lower blocks = .admitted result) :
    ∀ b ∈ blocks, b = .absent := by
  intro b mem
  by_cases h : gateRefuses blocks = true
  · simp [compile, h] at admitted
  · by_cases hb : b = .absent
    · exact hb
    · exact False.elim (h ((gateRefuses_iff blocks).mpr ⟨b, mem, hb⟩))

/-- Fail-closed: the gate admits nothing the route alone would not have
admitted with the same result. It only removes admissions. -/
theorem gate_admits_nothing_new {α : Type} {lower : List ContractBlock → Outcome α}
    {blocks : List ContractBlock} {result : α}
    (admitted : compile lower blocks = .admitted result) :
    lower blocks = .admitted result := by
  unfold compile at admitted
  split at admitted
  · cases admitted
  · exact admitted

/-- A module without any block reaches its route unchanged. -/
theorem no_block_reaches_the_route {α : Type} (lower : List ContractBlock → Outcome α)
    {blocks : List ContractBlock} (none : ∀ b ∈ blocks, b = .absent) :
    compile lower blocks = lower blocks := by
  have h : gateRefuses blocks = false := by
    cases hg : gateRefuses blocks
    · rfl
    · rcases (gateRefuses_iff blocks).mp hg with ⟨b, mem, hb⟩
      exact False.elim (hb (none b mem))
  simp [compile, h]

end QCore.SourceContractGate
