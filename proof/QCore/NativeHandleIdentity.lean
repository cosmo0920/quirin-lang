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

import QCore.GenerationLiveness

/-!
Card CONF-LIFETIME-NATIVE-HANDLE-IDENTITY (requirement row R01). Which
generation the emitted C names when it logs one use of a Buffer.

`made` is the generation the handle was given, `held` the one the object at
its address holds now. `handleLog` is what `task_c_emit::handle_runtime`
emits: the event under `made`, and a second one under `held` if they differ.
`objectLog` is the plain runtime's event, under `held` alone.

The theorems are about these two definitions and the fact checker. That the
emitted C logs `handleLog` is tested natively, not proved.
-/
namespace QCore.NativeHandleIdentity

open QCore.GenerationLiveness

def handleLog (use : Nat → Fact) (made held : Nat) : List Fact :=
  if held = made then [use made] else [use made, use held]

def objectLog (use : Nat → Fact) (held : Nat) : List Fact := [use held]

/-- A handle that agrees with its object logs what the plain runtime logs. -/
theorem agreeing_handle_logs_the_same (use : Nat → Fact) (g : Nat) :
    handleLog use g g = objectLog use g := by
  simp [handleLog, objectLog]

/-- Nothing the plain runtime logged is lost. -/
theorem object_log_is_kept (use : Nat → Fact) (made held : Nat) :
    use held ∈ handleLog use made held := by
  unfold handleLog
  split
  · rename_i same; simp [same]
  · simp

/-- **A stale handle is refused by the facts themselves.** Once `old` is
destroyed, a use through a handle made for it is in no admitted run, whatever
generation its address holds by then and whatever the run does around it. -/
theorem stale_handle_log_is_never_admitted (use : Nat → Fact)
    (names : ∀ g, (use g).uses = some g) (before between after : List Fact)
    (t old held : Nat) :
    decideFacts (before ++ .destroy t old ::
      (between ++ (handleLog use old held ++ after))) ≠ .admitted := by
  have key := fun rest =>
    use_after_destroy_is_never_admitted before between rest t old (names old)
  unfold handleLog
  split
  · simpa using key after
  · simpa using key (use held :: after)

/-- The gap this closes: named by the object, a stale read through a reused
address is part of an admitted run. -/
theorem object_log_admits_a_stale_read :
    decideFacts ([.create 1, .destroy 0 1, .create 2] ++
      (objectLog (.access 0) 2 ++ [.destroy 0 2])) = .admitted := by
  decide

/-- The same run, with the read named by its handle. -/
theorem handle_log_refuses_that_read :
    decideFacts ([.create 1, .destroy 0 1, .create 2] ++
      (handleLog (.access 0) 1 2 ++ [.destroy 0 2])) = .concurrencyRefused := by
  decide

end QCore.NativeHandleIdentity
