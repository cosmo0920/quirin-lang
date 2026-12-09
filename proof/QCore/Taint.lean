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

/-! Linux-kernel-style monotonic taint propagation (`crates/qcore-schemas/src/taint.rs`).

Individual plugin-defined contract extensions do not require Lean 4 proofs;
instead, the core proves once here that taint forms a bounded join-semilattice
whose join is monotonic and never clears an active taint bit, and that any
plugin extension without a Lean theorem family sets `pluginExtensionNoLeanProof`. -/
namespace QCore.Taint

/-- Taint mask mirroring `qcore_schemas::taint::TaintMask` (3 bits: P, O, U). -/
structure TaintMask where
  pluginExtensionNoLeanProof : Bool := false
  outOfTreeProvider : Bool := false
  unpinnedContract : Bool := false
  deriving DecidableEq, Repr

/-- The untainted mask (`TaintMask::empty()`). -/
def empty : TaintMask := {}

/-- Whether any taint bit is set (`TaintMask::is_tainted()`). -/
def isTainted (m : TaintMask) : Bool :=
  m.pluginExtensionNoLeanProof || m.outOfTreeProvider || m.unpinnedContract

/-- Monotonic join (`TaintMask::join`). -/
def join (a b : TaintMask) : TaintMask :=
  { pluginExtensionNoLeanProof := a.pluginExtensionNoLeanProof || b.pluginExtensionNoLeanProof
  , outOfTreeProvider := a.outOfTreeProvider || b.outOfTreeProvider
  , unpinnedContract := a.unpinnedContract || b.unpinnedContract }

/-- Taint mask assigned to a plugin extension with or without a Lean theorem family. -/
def forPluginExtension (hasLeanProof : Bool) : TaintMask :=
  { pluginExtensionNoLeanProof := !hasLeanProof }

theorem join_comm (a b : TaintMask) : join a b = join b a := by
  cases a; cases b; simp [join, Bool.or_comm]

theorem join_assoc (a b c : TaintMask) : join (join a b) c = join a (join b c) := by
  cases a; cases b; cases c; simp [join, Bool.or_assoc]

theorem join_idem (a : TaintMask) : join a a = a := by
  cases a; simp [join]

theorem join_empty_left (a : TaintMask) : join empty a = a := by
  cases a; simp [join, empty]

theorem tainted_join_left (a b : TaintMask) (h : isTainted a = true) :
    isTainted (join a b) = true := by
  cases a with | mk p1 o1 u1 =>
  cases b with | mk p2 o2 u2 =>
  cases p1 <;> cases o1 <;> cases u1 <;> simp_all [isTainted, join]

theorem tainted_join_right (a b : TaintMask) (h : isTainted b = true) :
    isTainted (join a b) = true := by
  rw [join_comm]
  exact tainted_join_left b a h

theorem no_lean_proof_forces_taint :
    (forPluginExtension false).pluginExtensionNoLeanProof = true ∧
      isTainted (forPluginExtension false) = true := by
  decide

end QCore.Taint
