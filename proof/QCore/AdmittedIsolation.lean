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

import QCore.ProcessQuotaPlan

/-!
Model of the host policy. The kernel's ABI, the correspondence of the
allowlist to the BPF program, and protection of the checked package and
runtime throughout use remain premises. The process quota model supplies
the limit-kind decision before applying these additional restrictions.
-/
namespace QCore.AdmittedIsolation
open ProcessQuotaPlan

def select (current requested : Profile) : Profile :=
  if current = .linuxAdmitted then current else requested

theorem no_builder_chain_downgrade (xs : List Profile) :
    xs.foldl select .linuxAdmitted = .linuxAdmitted := by
  induction xs with
  | nil => rfl
  | cons _ _ ih => exact ih

theorem admitted_limits_use_the_rlimit_table :
    enforceableKinds .linux .linuxAdmitted = enforceableKinds .linux .linuxRlimit ∧
    role .linux .linuxAdmitted perTreeKind = none := by decide

structure Launch where
  linux64 : Bool
  verified : Bool
  packageRegular : Bool
  packageEntries : Nat
  customGrants : Bool
  wallMs : Nat
  frameBytes : Nat
  memoryBytes : Nat
  cpuSeconds : Nat
  coreBytes : Nat
  openFiles : Nat
  landlockABI : Nat
  landlockInstalled : Bool
  limitsInstalled : Bool
  closeOnExec : Bool
  seccompInstalled : Bool
  spawned : Bool

def withinBounds (p : Launch) : Bool :=
  p.wallMs ≤ 30000 && p.frameBytes ≤ 4194304 && p.memoryBytes ≤ 536870912 &&
  p.cpuSeconds ≤ 31 && p.coreBytes == 0 && p.openFiles ≤ 64

/-- Record enforcement only after a successful exec and its mandatory pre-exec steps. -/
def execution (p : Launch) : Option Profile :=
  if p.linux64 && p.verified && p.packageRegular && p.packageEntries ≤ 1024 &&
      !p.customGrants && withinBounds p && p.landlockABI ≥ 3 &&
      p.landlockInstalled && p.limitsInstalled && p.closeOnExec &&
      p.seccompInstalled && p.spawned then some .linuxAdmitted else none

theorem no_fallback (p : Launch) (profile : Profile) (h : execution p = some profile) :
    profile = .linuxAdmitted ∧ p.linux64 = true ∧ p.verified = true ∧
    p.customGrants = false ∧ withinBounds p = true ∧ p.landlockABI ≥ 3 ∧
    p.landlockInstalled = true ∧ p.limitsInstalled = true ∧ p.closeOnExec = true ∧
    p.seccompInstalled = true ∧ p.spawned = true := by
  unfold execution at h
  split at h
  · rename_i ok
    simp only [Bool.and_eq_true, decide_eq_true_eq, Bool.not_eq_true'] at ok
    obtain ⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨host, verified⟩, _⟩, _⟩, grants⟩, bounds⟩, abi⟩, landlock⟩,
      limits⟩, closed⟩, seccomp⟩, spawned⟩ := ok
    exact ⟨(Option.some.inj h).symm, host, verified, grants, bounds, abi, landlock, limits,
      closed, seccomp, spawned⟩
  · contradiction

theorem failed_spawn_has_no_enforcement (p : Launch) :
    execution {p with spawned := false} = none := by simp [execution]

theorem custom_policy_refused (p : Launch) :
    execution {p with customGrants := true} = none := by simp [execution]

/-- Native Linux x86-64 syscall numbers allowed without an argument test. -/
def ordinary : List Nat :=
  [0, 1, 19, 20, 17, 3, 32, 33, 292, 8, 5, 262, 332, 7, 271, 12, 9, 10, 11, 25, 28,
   158, 218, 273, 334, 13, 14, 15, 131, 39, 186, 110, 102, 107, 104, 108, 111, 318,
   228, 229, 96, 35, 230, 24, 97, 79, 59, 60, 231]

/-- Argument words are the low 32 bits of fcntl's command and openat's flags. -/
def allowed (arch nr cmd flags : Nat) : Bool :=
  arch == 0xc000003e && (ordinary.contains nr ||
    (nr == 72 && [0, 1, 2, 3, 1030].contains cmd) ||
    (nr == 257 && flags &&& 0x200000 == 0))

theorem wrong_architecture_refuses (arch nr cmd flags : Nat) (h : arch ≠ 0xc000003e) :
    allowed arch nr cmd flags = false := by simp [allowed, h]

/-- IPC, sockets, process creation, signals, session changes, tracing and
other-process handles all lie outside the allowlist for every argument. -/
theorem forbidden_calls_refuse (arch cmd flags nr : Nat)
    (h : nr ∈ [29, 41, 46, 53, 56, 57, 58, 62, 101, 112, 310, 425, 434, 435]) :
    allowed arch nr cmd flags = false := by
  have table : ∀ n ∈ [29, 41, 46, 53, 56, 57, 58, 62, 101, 112, 310, 425, 434, 435],
      ordinary.contains n = false ∧ n ≠ 72 ∧ n ≠ 257 := by decide
  obtain ⟨missing, notFcntl, notOpen⟩ := table nr h
  unfold allowed
  rw [missing]
  simp [notFcntl, notOpen]

theorem native_input_and_output :
    allowed 0xc000003e 0 0 0 = true ∧ allowed 0xc000003e 1 0 0 = true ∧
    allowed 0xc000003e 257 0 0 = true ∧ allowed 0xc000003e 257 0 0x200000 = false := by
  decide

end QCore.AdmittedIsolation
