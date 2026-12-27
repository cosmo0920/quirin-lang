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

import QCore.SourceTaskFailures

/-! Card TASK-TRACE-LOANS-WRITES: what the writes and the shared read loans of
`QCore.SourceTaskFailures` mean in a scripted run's trace, and programs that show
the additions are not vacuous.

The order theorem for the larger fragment is
`SourceTaskFailures.scripted_trace_is_ordered`: it is stated over that module's
`lower`, whose fragment now has both. The three theorems here say what
`checkOrder` leaves open. All of them are about the Lean lowering; the compiled
route is bound to it by `source_task_sharing.vectors.json`. -/

namespace QCore.SourceTaskSharing

open QCore.TaskTraceFailures QCore.TaskTraceFailureMonitor QCore.SourceTaskFailures

-- The names the generated vector module looks up here.
export QCore.SourceTaskFailures (Case Decision lowerCase)

/-! ## What a loan and a write mean in the trace

`checkOrder` does not ask for the first of these; see
`the_order_check_admits_a_write_under_a_loan`. -/

/-- **No Buffer changes under a loan**: when an event allocates, writes or
releases a generation, every loan of it opened so far has been returned. -/
theorem a_lent_buffer_is_not_altered {program : Program} {script : Script} {t : List FEvent}
    (traced : lower program script = .trace t) {i b : Nat} {e : FEvent}
    (at_ : t[i]? = some e) (alteration : alters b e = true) : Unlent (t.take i) b := by
  have guard := (scripted_run_is_monitored_and_closed traced).1 i e at_
  cases e <;> simp only [alters, Bool.false_eq_true, beq_iff_eq] at alteration <;>
    subst alteration
  · exact fun _ opened => absurd rfl (guard.1 _ opened)
  · exact guard.2.1
  · exact guard.2.1

/-- Every read, the creator's and the borrowers', reports the value of the last
allocation or write before it. -/
theorem a_read_reports_the_current_value {program : Program} {script : Script}
    {t : List FEvent} (traced : lower program script = .trace t) {i k b v : Nat}
    (at_ : t[i]? = some (.read k b v)) : current (t.take i) b = some v :=
  ((scripted_run_is_monitored_and_closed traced).1 i _ at_).1.2.1

/-- Every loan is returned, after the borrower's join. -/
theorem a_loan_is_returned_after_the_join {program : Program} {script : Script}
    {t : List FEvent} (traced : lower program script = .trace t) {c b : Nat}
    (opened : FEvent.loaned c b ∈ t) :
    ∃ i, t[i]? = some (.returned c b) ∧ FEvent.joined c ∈ t.take i := by
  obtain ⟨mon, closed⟩ := scripted_run_is_monitored_and_closed traced
  obtain ⟨i, at_⟩ := List.mem_iff_getElem?.mp (closed.repaid b c opened)
  exact ⟨i, at_, (mon i _ at_).2.1⟩

/-! ## The fragment lends, and its limits are real -/

/-- CT03's shape: a write, two borrowers at half authority each, and a write
once both are joined. The second creation's error arm joins the first borrower
before it releases the Buffer. -/
def sharingProgram : Program :=
  ⟨[.reader 0 .value, .readerAttempt 0 7 .value .raise],
    .alloc 0 1 9 (.ret (.raise 9)) (.write 1 0 (.lit 42)
      (.share 2 0 0 512 10 (.drop 0 (.ret (.raise 10)))
        (.share 3 1 0 512 11 (.join 12 2 (.drop 0 (.ret (.raise 11))))
          (.join 4 2 (.collect 5 3 13 (.drop 0 (.ret (.raise 13)))
            (.write 6 0 (.var 5) (.read 7 0 (.drop 0 (.ret (.var 7)))))))))) ⟩

theorem sharing_program_lends_and_takes_back :
    lower sharingProgram allSucceed =
      .trace [.allocated 0 1 1, .written 0 1 42, .spawned 1 0, .loaned 1 1,
        .spawned 2 1, .loaned 2 1, .read 1 1 42, .completed 1 (.i32 42), .joined 1,
        .returned 1 1, .allocated 2 (scratch 2) 7, .dropped 2 (scratch 2), .read 2 1 42,
        .completed 2 (.i32 42), .joined 2, .returned 2 1, .written 0 1 42, .read 0 1 42,
        .dropped 0 1, .completed 0 (.i32 42)] ∧
    -- the second creation is refused: only the first borrower has a loan
    lower sharingProgram ⟨[], [true, false], []⟩ =
      .trace [.allocated 0 1 1, .written 0 1 42, .spawned 1 0, .loaned 1 1,
        .creationFailed 1, .read 1 1 42, .completed 1 (.i32 42), .joined 1, .returned 1 1,
        .dropped 0 1, .completed 0 (.error tagSpawnError)] ∧
    -- the second borrower raises: its loan is returned all the same
    lower sharingProgram ⟨[], [], [2]⟩ =
      .trace [.allocated 0 1 1, .written 0 1 42, .spawned 1 0, .loaned 1 1,
        .spawned 2 1, .loaned 2 1, .read 1 1 42, .completed 1 (.i32 42), .joined 1,
        .returned 1 1, .allocationFailed 2, .completed 2 (.error tagWorkerErrorFailed),
        .joined 2, .returned 2 1, .dropped 0 1,
        .completed 0 (.error tagWorkerErrorFailed)] := by
  decide

/-- One borrower of `share` units, `during` while the loan is out, and the
settled end after the join. -/
def oneLoan (worker : Worker) (share : Nat) (during : Code → Code) : Program :=
  ⟨[worker], .alloc 0 42 9 (.ret (.raise 9)) (.share 1 0 0 share 8
    (.drop 0 (.ret (.raise 8))) (during (.join 2 1 (.drop 0 (.ret (.lit 0))))))⟩

/-- What the creator may not do with a lent Buffer, and what is no loan. -/
theorem defective_loans_are_refused (script : Script) :
    -- the plain loan, for comparison, is accepted
    (oneLoan (.reader 1 .done) 1024 id).accepted = true ∧
    (oneLoan (.reader 1 .done) 1024 (.read 3 0)).accepted = true ∧
    -- a write, a release and a move of the lent Buffer
    lower (oneLoan (.reader 1 .done) 1 (.write 3 0 (.lit 7))) script = .refused ∧
    lower ⟨[.reader 1 .done], .alloc 0 42 9 (.ret (.raise 9)) (.share 1 0 0 1 8
      (.drop 0 (.ret (.raise 8))) (.drop 0 (.join 2 1 (.ret (.lit 0)))))⟩ script =
        .refused ∧
    lower ⟨[.reader 1 .done, .leaf 0 .release], .alloc 0 42 9 (.ret (.raise 9))
      (.share 1 0 0 1 8 (.drop 0 (.ret (.raise 8))) (.spawn 3 1 0 7
        (.join 4 1 (.drop 0 (.ret (.raise 7)))) (.join 5 3 (.join 2 1 (.ret (.lit 0))))))⟩
        script = .refused ∧
    -- no share, more than the whole, and an owning worker given a loan
    lower (oneLoan (.reader 1 .done) 0 id) script = .refused ∧
    lower (oneLoan (.reader 1 .done) 1025 id) script = .refused ∧
    lower (oneLoan (.leaf 1 .release) 1 id) script = .refused ∧
    -- two Buffers lent at once
    lower ⟨[.reader 1 .done], .alloc 0 42 9 (.ret (.raise 9)) (.alloc 10 43 11
      (.drop 0 (.ret (.raise 11))) (.share 1 0 0 1 8
        (.drop 0 (.drop 10 (.ret (.raise 8)))) (.share 3 0 10 1 7
          (.join 4 1 (.drop 0 (.drop 10 (.ret (.raise 7)))))
          (.join 5 1 (.join 6 3 (.drop 0 (.drop 10 (.ret (.lit 0)))))))))⟩ script =
        .refused := by
  simp only [refusal_ignores_the_script]
  decide

/-- The order check alone does not protect a lent Buffer: it admits a creator's
write between the loan and the join. The fragment has no such trace, by
`a_lent_buffer_is_not_altered`. -/
theorem the_order_check_admits_a_write_under_a_loan :
    ∃ t : List FEvent, declare t = 0 ∧ t[3]? = some (.written 0 1 7) ∧
      ¬ Unlent (t.take 3) 1 := by
  refine ⟨[.allocated 0 1 42, .spawned 1 0, .loaned 1 1, .written 0 1 7,
    .completed 1 .unit, .joined 1, .returned 1 1, .dropped 0 1, .completed 0 .unit],
    by decide, rfl, fun h => ?_⟩
  have := h 1 (by decide)
  revert this
  decide

end QCore.SourceTaskSharing
