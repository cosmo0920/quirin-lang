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
# The source review's status witness (card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS, gateway rule 11rb)

The abstract rule implemented by `crates/qcore-c-gateway/src/status_witness.rs`
(`admitted`, `survives_loop_entry`, `edge_reads`) and applied by the source
review's must-initialize walk
(`crates/qcore-c-gateway/src/index_extent/source_observations.rs`, `on_edge`
and the loop arms).

The walk records `r = f(…, &x, …)` for a callee with a C04.13 return-code
disposition and, on an edge testing `r`, discharges `x` when the selected
class makes it `resource_out`. It forgets the status at every write naming
`r` that it reads (`Write.named`). Any other write that reaches `r` is one it
cannot see: a store through a pointer (`Write.alias`, possible only when the
address is taken) or a write by another activation or the environment
(`Write.external`, possible for a non-automatic or `volatile` object).

* `admitted_status_is_the_return`: for an admitted witness, if the walk still
  holds the status `r'` after any sequence of writes C allows, then `r' = r`
  and the object's value is `r`, the call's return.
* `read_edge_tests_the_return`: an edge that reads a named witness
  (`edgeReads false d lw`) tests exactly the call's return.
* `loop_entry_status_holds_on_every_pass`: the walk reads a loop body once from
  the incoming state; a status that survives loop entry (no statement of the
  loop writes the witness) equals the witness's value at the start of every
  pass.
* Each premise is needed: `static_witness_misreads`,
  `volatile_witness_misreads`, `address_taken_witness_misreads` and
  `loop_without_drop_misreads` exhibit a value the call did not return under
  a status the walk would keep; `unadmitted_is_refused` and
  `loop_written_status_is_dropped` show the rule refuses them (fail-closed).
* `the_rule_only_narrows`: a read edge is a direct test or an admitted witness.

Faithful Clang extraction of the declaration (storage class, `volatile`, every
`&` in the body) and of every statement naming the witness is a premise
(trust boundary 28). `tests/vectors/status_witness.vectors.json` binds the
Rust decision to `edgeReadsArgs`.
-/

namespace QCore.SourceReviewStatusWitness

/-- How the tested variable is declared. -/
structure Decl where
  /-- A local of the function with no storage class. -/
  automatic : Bool
  /-- `volatile`-qualified. -/
  volatile : Bool
  /-- The function takes its address somewhere. -/
  addressTaken : Bool
  deriving DecidableEq, Repr

/-- `status_witness::admitted`. -/
def admitted (d : Decl) : Bool := d.automatic && !d.volatile && !d.addressTaken

/-- `status_witness::survives_loop_entry`. -/
def survivesLoopEntry (writtenInLoop : Bool) : Bool := !writtenInLoop

/-- `status_witness::edge_reads`. -/
def edgeReads (direct : Bool) (d : Decl) (loopWritten : Bool) : Bool :=
  direct || (admitted d && survivesLoopEntry loopWritten)

/-- The flat form the vector table calls. -/
def edgeReadsArgs (direct automatic volatile addressTaken loopWritten : Bool) : Bool :=
  edgeReads direct ⟨automatic, volatile, addressTaken⟩ loopWritten

theorem edgeReadsArgs_sound (direct automatic volatile addressTaken loopWritten : Bool) :
    edgeReadsArgs direct automatic volatile addressTaken loopWritten =
      edgeReads direct ⟨automatic, volatile, addressTaken⟩ loopWritten := rfl

/-- A write that reaches the witness object after the call stored its result. -/
inductive Write where
  /-- A statement naming the witness: the walk reads it and forgets the status. -/
  | named (v : Int)
  /-- A store through a pointer to the witness. -/
  | alias (v : Int)
  /-- A write by another activation (a non-automatic object) or the
  environment (a `volatile` object). -/
  | external (v : Int)
  deriving DecidableEq, Repr

def Write.value : Write → Int
  | .named v => v
  | .alias v => v
  | .external v => v

/-- The writes C allows on an object declared `d`. -/
def possible (d : Decl) : Write → Bool
  | .named _ => true
  | .alias _ => d.addressTaken
  | .external _ => !d.automatic || d.volatile

/-- The object's value after a sequence of writes. -/
def valueAfter : Int → List Write → Int
  | v, [] => v
  | _, w :: ws => valueAfter w.value ws

/-- The walk's recorded status after the same writes: it sees only the named
ones, and forgets the status at each. -/
def statusAfter : Option Int → List Write → Option Int
  | s, [] => s
  | _, .named _ :: ws => statusAfter none ws
  | s, .alias _ :: ws => statusAfter s ws
  | s, .external _ :: ws => statusAfter s ws

theorem statusAfter_none (ws : List Write) : statusAfter none ws = none := by
  induction ws with
  | nil => rfl
  | cons w ws ih => cases w <;> simp [statusAfter, ih]

/-- An admitted witness is written only by statements naming it. -/
theorem admitted_only_named (d : Decl) (hd : admitted d = true) (w : Write)
    (hp : possible d w = true) : ∃ v, w = .named v := by
  obtain ⟨a, vo, t⟩ := d
  cases w with
  | named v => exact ⟨v, rfl⟩
  | alias v => cases a <;> cases vo <;> cases t <;> simp_all [admitted, possible]
  | external v => cases a <;> cases vo <;> cases t <;> simp_all [admitted, possible]

/-- **The status is the return.** For an admitted witness, a status the walk
still holds after any writes C allows is the call's return, and so is the
witness's value. -/
theorem admitted_status_is_the_return (d : Decl) (hd : admitted d = true) (r r' : Int)
    (ws : List Write) (hp : ∀ w ∈ ws, possible d w = true)
    (h : statusAfter (some r) ws = some r') : r' = r ∧ valueAfter r ws = r := by
  cases ws with
  | nil =>
    simp only [statusAfter, Option.some.injEq] at h
    exact ⟨h.symm, rfl⟩
  | cons w ws =>
    obtain ⟨v, rfl⟩ := admitted_only_named d hd w (hp w (List.mem_cons_self ..))
    simp [statusAfter, statusAfter_none] at h

/-- **An edge that reads a named witness tests the call's return.** -/
theorem read_edge_tests_the_return (d : Decl) (lw : Bool)
    (hread : edgeReads false d lw = true) (r r' : Int) (ws : List Write)
    (hp : ∀ w ∈ ws, possible d w = true) (h : statusAfter (some r) ws = some r') :
    valueAfter r ws = r' := by
  have hd : admitted d = true := by
    simp only [edgeReads, Bool.false_or, Bool.and_eq_true] at hread
    exact hread.1
  obtain ⟨h1, h2⟩ := admitted_status_is_the_return d hd r r' ws hp h
  rw [h2, h1]

/-- Whether a loop's statements may write the witness (the walk's
`assigned_ids` over the condition, increment and body). -/
def writesNamed : List Write → Bool
  | [] => false
  | .named _ :: _ => true
  | _ :: ws => writesNamed ws

/-- The writes before pass `k + 1` of a loop: `k` runs of its statements. -/
def passes (body : List Write) : Nat → List Write
  | 0 => []
  | k + 1 => passes body k ++ body

theorem passes_nil (k : Nat) : passes [] k = [] := by
  induction k with
  | zero => rfl
  | succ k ih => simp [passes, ih]

/-- An admitted witness's loop that writes no named statement writes nothing. -/
theorem unwritten_loop_is_empty (d : Decl) (hd : admitted d = true) (body : List Write)
    (hp : ∀ w ∈ body, possible d w = true) (hw : writesNamed body = false) : body = [] := by
  cases body with
  | nil => rfl
  | cons w ws =>
    obtain ⟨v, rfl⟩ := admitted_only_named d hd w (hp w (List.mem_cons_self ..))
    simp [writesNamed] at hw

/-- **Loop entry.** The walk reads a loop body once, from the incoming
state. A status that survives loop entry is the witness's value at the start
of every pass. -/
theorem loop_entry_status_holds_on_every_pass (d : Decl) (hd : admitted d = true)
    (r r' : Int) (pre body : List Write)
    (hpre : ∀ w ∈ pre, possible d w = true) (hbody : ∀ w ∈ body, possible d w = true)
    (h : statusAfter (some r) pre = some r')
    (hs : survivesLoopEntry (writesNamed body) = true) (k : Nat) :
    valueAfter r (pre ++ passes body k) = r' := by
  have hw : writesNamed body = false := by
    simpa [survivesLoopEntry] using hs
  have hb := unwritten_loop_is_empty d hd body hbody hw
  obtain ⟨h1, h2⟩ := admitted_status_is_the_return d hd r r' pre hpre h
  rw [hb, passes_nil, List.append_nil, h2, h1]

/-! ## Each premise is needed -/

/-- A `static` witness: another activation rewrites it. -/
theorem static_witness_misreads (r : Int) :
    ∃ ws, (∀ w ∈ ws, possible ⟨false, false, false⟩ w = true) ∧
      statusAfter (some r) ws = some r ∧ valueAfter r ws ≠ r :=
  ⟨[.external (r + 1)], by simp [possible], by simp [statusAfter],
    by simp only [valueAfter, Write.value]; omega⟩

/-- A `volatile` witness: the environment rewrites it. -/
theorem volatile_witness_misreads (r : Int) :
    ∃ ws, (∀ w ∈ ws, possible ⟨true, true, false⟩ w = true) ∧
      statusAfter (some r) ws = some r ∧ valueAfter r ws ≠ r :=
  ⟨[.external (r + 1)], by simp [possible], by simp [statusAfter],
    by simp only [valueAfter, Write.value]; omega⟩

/-- An address-taken witness: a store through a pointer rewrites it. -/
theorem address_taken_witness_misreads (r : Int) :
    ∃ ws, (∀ w ∈ ws, possible ⟨true, false, true⟩ w = true) ∧
      statusAfter (some r) ws = some r ∧ valueAfter r ws ≠ r :=
  ⟨[.alias (r + 1)], by simp [possible], by simp [statusAfter],
    by simp only [valueAfter, Write.value]; omega⟩

/-- Without the loop-entry drop: a loop whose statements rewrite the witness
reaches its second pass with a value the call did not return, under the
incoming status the walk would keep. -/
theorem loop_without_drop_misreads (r : Int) :
    statusAfter (some r) [] = some r ∧
      valueAfter r ([] ++ passes [.named (r + 1)] 1) ≠ r ∧
      writesNamed [.named (r + 1)] = true := by
  refine ⟨rfl, ?_, rfl⟩
  simp only [passes, List.nil_append, valueAfter, Write.value]
  omega

/-- **Fail-closed.** An unadmitted named witness is never read. -/
theorem unadmitted_is_refused (d : Decl) (hd : admitted d = false) (lw : Bool) :
    edgeReads false d lw = false := by
  simp [edgeReads, hd]

theorem static_is_refused (v t lw : Bool) : edgeReads false ⟨false, v, t⟩ lw = false := by
  simp [edgeReads, admitted]

theorem volatile_is_refused (a t lw : Bool) : edgeReads false ⟨a, true, t⟩ lw = false := by
  simp [edgeReads, admitted]

theorem address_taken_is_refused (a v lw : Bool) : edgeReads false ⟨a, v, true⟩ lw = false := by
  simp [edgeReads, admitted]

/-- **Fail-closed.** A status recorded before a loop that writes its witness
is dropped on loop entry. -/
theorem loop_written_status_is_dropped (d : Decl) : edgeReads false d true = false := by
  simp [edgeReads, survivesLoopEntry]

/-- A call tested where it stands is its own witness. -/
theorem direct_is_read (d : Decl) (lw : Bool) : edgeReads true d lw = true := by
  simp [edgeReads]

/-- **The rule only narrows**: a read edge is a direct test or an admitted,
loop-surviving witness, so it reads no more than the unrestricted walk did. -/
theorem the_rule_only_narrows (direct : Bool) (d : Decl) (lw : Bool)
    (h : edgeReads direct d lw = true) :
    direct = true ∨ (admitted d = true ∧ lw = false) := by
  cases direct <;> cases hd : admitted d <;> cases lw <;>
    simp_all [edgeReads, survivesLoopEntry]

/-- Non-vacuity: the honest shape, an automatic local not rewritten by a loop. -/
theorem the_honest_witness_is_read : edgeReads false ⟨true, false, false⟩ false = true := by
  decide

end QCore.SourceReviewStatusWitness
