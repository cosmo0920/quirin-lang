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

import QCore.CountedUsers

/-!
# Counted-User Direct Member Increment Attribution (Card FP-PLUG-COUNTED-USER-DIRECT-MEMBER-INC)

Models the fail-closed fix for false positive C-14
(`src/http_server/flb_hs.c::flb_hs_buf_acquire`) in
`crates/qcore-c-gateway/src/legacy_counted_users.rs`.

When a function declares `resource_user_exit(buffer, 0, added)` on a formal
`buffer` whose C record type (`struct flb_hs_buf`) has no declared counter
member in `counter_records` (for example, when `users` is only declared on
`struct flb_task`), dismissing a direct member increment `buffer->users++` as
`CounterRecordMatch.distinct` leaves the returning-0 path at delta `0` and
causes a false `Unsafe` (`refuted`) verdict.

Upgrading that direct member write to `CounterRecordMatch.unresolved` when the
base is an exit-clause-tracked formal whose record type has no declared counter
eliminates the false `Unsafe` (producing `undecided` / `Unknown`), never
promotes an unproved case to `held` (`Safe`), preserves genuine `refuted`
(`Unsafe`) verdicts on paths that omit the increment, and preserves `distinct`
classification for non-exit-tracked formals (W47).
-/

namespace QCore.CountedUserMemberInc

open QCore.CountedUsers

/-- Classify a direct member write on a formal, refining
`QCore.CountedUsers.CounterRecordMatch` for exit-clause-tracked formals whose
record type has no declared counter member.

* `baseMatch`: result of `matchCounterRecord` when `memberDeclared = true`.
* `isExitFormal`: `true` iff the base formal is named in a `resource_user_exit`
  clause of the current function.
* `recordHasDeclaredCounter`: `true` iff the base formal's record type has at
  least one declared counter member in `counter_records`.
* `isStepWrite`: `true` iff the write is an increment/decrement (`++` or `--`).
* `memberDeclared`: `true` iff the written member name appears in `counters`. -/
def classifyDirectMemberWrite
    (baseMatch : CounterRecordMatch)
    (isExitFormal : Bool)
    (recordHasDeclaredCounter : Bool)
    (isStepWrite : Bool)
    (memberDeclared : Bool) : CounterRecordMatch :=
  if memberDeclared then
    match baseMatch with
    | .distinct =>
      if isExitFormal && !recordHasDeclaredCounter then
        .unresolved
      else
        .distinct
    | other => other
  else if isExitFormal && !recordHasDeclaredCounter && isStepWrite then
    .unresolved
  else
    .distinct

/-- Soundness / fail-closed monotonicity: `classifyDirectMemberWrite` NEVER
promotes a non-`.matched` write to `.matched` (`Safe`). -/
theorem never_promotes_to_matched
    (baseMatch : CounterRecordMatch)
    (isExitFormal recordHasDeclaredCounter isStepWrite memberDeclared : Bool)
    (hnot : baseMatch ≠ .matched) :
    classifyDirectMemberWrite baseMatch isExitFormal recordHasDeclaredCounter
      isStepWrite memberDeclared ≠ .matched := by
  cases memberDeclared <;> cases baseMatch <;>
    cases isExitFormal <;> cases recordHasDeclaredCounter <;> cases isStepWrite <;>
    simp_all [classifyDirectMemberWrite]

/-- C-14 with `task_users` loaded: `buffer->users++` on exit-tracked
`struct flb_hs_buf *buffer` (distinct from `struct flb_task`, no declared
counter for `struct flb_hs_buf`) classifies as `.unresolved`, never `.distinct`
and never `.matched`. -/
theorem exit_formal_distinct_declared_member_is_unresolved (isStepWrite : Bool) :
    classifyDirectMemberWrite .distinct true false isStepWrite true = .unresolved := by
  simp [classifyDirectMemberWrite]

/-- C-14 standalone (no `task_users` loaded): a direct step write
`buffer->users++` on exit-tracked `buffer` whose record type has no declared
counter classifies as `.unresolved`. -/
theorem exit_formal_undeclared_step_write_is_unresolved
    (baseMatch : CounterRecordMatch) :
    classifyDirectMemberWrite baseMatch true false true false = .unresolved := by
  simp [classifyDirectMemberWrite]

/-- C-14 verdict: on `flb_hs_buf_acquire`'s returning-0 path
(`[.neutral, keyedWriteOp .unresolved .add, .neutral]`), the clause
`resource_user_exit(buffer, 0, added)` is `.undecided` (`Unknown`) — neither
falsely `.refuted` (`Unsafe`) nor optimistically `.held` (`Safe`). -/
theorem flb_hs_buf_acquire_is_undecided_not_refuted :
    let m := classifyDirectMemberWrite .distinct true false true true
    let acquirePaths : List Path :=
      [ ⟨[], -1⟩
      , ⟨[.neutral, .neutral], -1⟩
      , ⟨[.neutral, keyedWriteOp m .add, .neutral], 0⟩
      ]
    clauseVerdict 0 1 acquirePaths = .undecided := by
  decide

/-- C-14 restored clause: the returning `-1` paths of `flb_hs_buf_acquire`
still satisfy `resource_user_exit(buffer, -1, restored)`. -/
theorem flb_hs_buf_acquire_restored_holds :
    let m := classifyDirectMemberWrite .distinct true false true true
    let acquirePaths : List Path :=
      [ ⟨[], -1⟩
      , ⟨[.neutral, .neutral], -1⟩
      , ⟨[.neutral, keyedWriteOp m .add, .neutral], 0⟩
      ]
    clauseVerdict (-1) 0 acquirePaths = .held := by
  decide

/-- Negative control: when the returning-0 path omits `buffer->users++`,
`resource_user_exit(buffer, 0, added)` is genuinely `.refuted` (`Unsafe`). -/
theorem missing_increment_stays_refuted :
    let buggyPaths : List Path :=
      [ ⟨[], -1⟩
      , ⟨[.neutral, .neutral], -1⟩
      , ⟨[.neutral, .neutral], 0⟩
      ]
    clauseVerdict 0 1 buggyPaths = .refuted := by
  decide

/-- Partial negative control: when one returning-0 path executes
`buffer->users++` (`.unresolved`) and another returning-0 path omits it,
`resource_user_exit(buffer, 0, added)` is still `.refuted` (`Unsafe`). -/
theorem partial_missing_increment_stays_refuted :
    let m := classifyDirectMemberWrite .distinct true false true true
    let partialBuggyPaths : List Path :=
      [ ⟨[.neutral, keyedWriteOp m .add, .neutral], 0⟩
      , ⟨[.neutral, .neutral], 0⟩
      ]
    clauseVerdict 0 1 partialBuggyPaths = .refuted := by
  decide

/-- W47 preservation: a non-exit-tracked formal (`isExitFormal = false`, e.g.
`struct flb_tail_file_budget *budget`) writing a distinct record's `users`
field remains `.distinct`. -/
theorem non_exit_formal_distinct_preserved
    (recordHasDeclaredCounter isStepWrite memberDeclared : Bool) :
    classifyDirectMemberWrite .distinct false recordHasDeclaredCounter
      isStepWrite memberDeclared = .distinct := by
  cases memberDeclared <;> simp [classifyDirectMemberWrite]

/-- Preservation for record types that already have a declared counter (e.g.
`struct flb_task`): a `.matched` write stays `.matched`, and an undeclared
member write stays `.distinct`. -/
theorem declared_counter_record_preserved
    (isExitFormal isStepWrite : Bool) :
    classifyDirectMemberWrite .matched isExitFormal true isStepWrite true = .matched ∧
    classifyDirectMemberWrite .distinct isExitFormal true isStepWrite false = .distinct := by
  simp [classifyDirectMemberWrite]

end QCore.CountedUserMemberInc
