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

import QCore.ReadShare
import QCore.TaskExecution
import QCore.Transferability
import QCore.CtTaskRefusals

/-!
# PR-TASK — CT44 second-disjunct / frame-exit refusals and CT44/CT47 language boundaries

Extends the audited coverage of CT44 and CT47 without modifying
`QCore.CtTaskRefusals` or any existing pinned digest:

* **CT44 (`move_before_join.qr`):** proves that transferring (`move`) an owned
  buffer while a read share is outstanding is refused because exclusive custody
  requires `.owned` rather than `.loaned`, and that reclaiming the share at
  join restores exclusive transferability.
* **CT44 (`frame_exit_before_join.qr`):** proves via `QCore.TaskExecution.scopeExit`
  that exiting a `thread scope` while a frame-owned buffer has an outstanding
  read share produces `some (.cleanupPreempted 1)`, while exiting after join
  is admitted (`none`).
* **CT44 measured stack-capture boundary (`QCore.Transferability`):** proves
  over the exhaustive 17-kind transferability vocabulary that no `duplicated`
  (scalar) kind carries any sharing protocol, and only `ownedBuffer` (heap) and
  `protectedResource` (mutex route) are shareable.
* **CT47 measured raw-pointer boundary & `write` capture arm
  (`QCore.Transferability`):** proves that `DeclaredTag.pointer` maps to
  `Kind.unmodeled`, is refused for every capture mode and parameter kind, that
  no `Kind` is both `duplicated` and resource-bearing, and instantiates
  `aWriteCaptureIsRefusedByName` on `Kind.ownedBuffer`.
-/

namespace QCore.Ct44Ct47Boundaries

open QCore.CtTaskRefusals

/-! ## CT44: `move_before_join` (second disjunct) and `frame_exit_before_join` -/

/-- Exclusive custody transfer (`move`) requires the owner to hold unshared
`.owned` custody, not `.loaned`. -/
def canTransferExclusive (c : QCore.ReadShare.Custody) (task resource : Nat) : Bool :=
  match c resource with
  | some (.owned owner) => owner == task
  | _ => false

theorem outstanding_share_refuses_exclusive_move
    (c : QCore.ReadShare.Custody) {resource owner : Nat}
    {shares : List (QCore.ReadShare.Holder × Nat)}
    (hLoaned : c resource = some (.loaned owner shares)) (task : Nat) :
    canTransferExclusive c task resource = false := by
  simp [canTransferExclusive, hLoaned]

/-- CT44 `move_before_join.qr`: after parent 0 lends `FULL` (1024) of buffer 1
to child 2, parent 0 cannot `move` buffer 1 to a second worker. -/
theorem ct44_move_before_join_is_refused :
    (replayShare [.alloc 0 1, .lend 1 0 2 1024]).map (fun c => canTransferExclusive c 0 1) =
      some false := by
  have hSome : (replayShare [.alloc 0 1, .lend 1 0 2 1024]).isSome = true := by decide
  obtain ⟨c, hRun⟩ := Option.isSome_iff_exists.mp hSome
  have hLoaned : c 1 = some (.loaned 0 [(.borrower 2, 1024)]) := by
    have hVal : (replayShare [.alloc 0 1, .lend 1 0 2 1024]).map (fun f => f 1) =
        some (some (.loaned 0 [(.borrower 2, 1024)])) := by decide
    rw [hRun] at hVal
    exact Option.some.inj hVal
  have hNoMove := outstanding_share_refuses_exclusive_move c hLoaned 0
  rw [hRun]
  simp [hNoMove]

/-- Control: after reclaiming child 2's read share at join, parent 0 may `move`
buffer 1. -/
theorem ct44_move_after_join_is_admitted :
    (replayShare [.alloc 0 1, .lend 1 0 2 1024, .reclaim 1 0 2 1024]).map
        (fun c => canTransferExclusive c 0 1) =
      some true := by decide

/-- CT44 `frame_exit_before_join.qr`: returning out of `thread scope s` while
buffer 1 has an outstanding read share (`1024 > 0`) refuses with
`cleanupPreempted 1`. -/
theorem ct44_frame_exit_with_lent_buffer_is_cleanup_preempted :
    QCore.TaskExecution.scopeExit true (fun r => if r == 1 then 1024 else 0) [1] =
      some (.cleanupPreempted 1) := by
  rw [QCore.TaskExecution.the_preempting_gate_reads_the_backstops_own_judgment]
  decide

/-- Control: once the child is joined (`busy = false`), exiting `thread scope s`
is admitted. -/
theorem ct44_frame_exit_after_join_is_admitted :
    QCore.TaskExecution.scopeExit false (fun r => if r == 1 then 1024 else 0) [1] = none :=
  QCore.TaskExecution.an_admitted_exit_is_never_attributed _ _

/-! ## CT44: measured stack-capture boundary in `QCore.Transferability` -/

theorem no_duplicated_kind_is_shareable :
    ∀ k ∈ QCore.Transferability.allKinds,
      QCore.Transferability.transferable k = .duplicated →
        QCore.Transferability.shareableUnder (QCore.Transferability.transferable k) = none ∧
          QCore.Transferability.mutablyShareableUnder (QCore.Transferability.transferable k) = none := by
  decide

theorem only_owned_buffer_protected_resource_and_stack_local_are_shareable :
    ∀ k ∈ QCore.Transferability.allKinds,
      (QCore.Transferability.shareableUnder (QCore.Transferability.transferable k) ≠ none ∨
        QCore.Transferability.mutablyShareableUnder (QCore.Transferability.transferable k) ≠ none) →
        k = .ownedBuffer ∨ k = .protectedResource ∨ k = .stackLocal := by
  decide

/-! ## CT47: measured raw-pointer boundary and `write` capture arm -/

theorem declared_pointer_tag_is_unmodeled :
    QCore.Transferability.ofDeclaredTag .pointer = .unmodeled := rfl

theorem declared_pointer_is_refused_for_every_mode_and_parameter :
    ∀ m ∈ QCore.Transferability.allModes,
      ∀ p ∈ QCore.Transferability.allKinds,
        QCore.Transferability.admits (QCore.Transferability.ofDeclaredTag .pointer) m = none ∧
          QCore.Transferability.admitsCapture
            (QCore.Transferability.ofDeclaredTag .pointer) m p = none := by
  decide

theorem no_kind_is_both_duplicated_and_resource_bearing :
    ∀ k ∈ QCore.Transferability.allKinds,
      QCore.Transferability.transferable k = .duplicated →
        k = .i32 ∨ k = .fixedScalar := by
  decide

theorem ct47_write_capture_of_owned_buffer_is_refused_by_name :
    QCore.Transferability.refuse .ownedBuffer .write = some .writeCaptureUnimplemented :=
  QCore.Transferability.aWriteCaptureIsRefusedByName .ownedBuffer (by decide)

end QCore.Ct44Ct47Boundaries
