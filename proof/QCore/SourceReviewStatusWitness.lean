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

/-! ## Correlated guards (card SOURCE-REVIEW-GUARD-WITNESS-ALIAS, rule 11rb clause 3)

The same walk records, after `if (g) { x = 1; }`, that `x` is initialised
whenever the guard `g` (a variable or a member path `g.f`, `p->f`) tests with
the same truth value, and reads that fact on a later edge testing `g`. That is
sound only while the guard's object still holds the value the first test saw.
The guarded object is the witness's own storage for `g` and `g.f`; for a path
through `->` it is the pointee, which the walk cannot protect: any callee or
store through another pointer may reach it, so it behaves as a non-automatic,
address-taken object (`guardObject`). The walk forgets the guard at every
write naming its base it reads, exactly as it forgets a status (`statusAfter`),
and drops on loop entry a guard whose base the loop may write.

* `admitted_guard_value_is_stable`: for an admitted guard, if the walk still
  holds it after any writes C allows, the object's value at the second test is
  the value at the first, so both tests take the same branch
  (`admitted_guard_test_agrees`).
* `admitted_guard_holds_on_every_pass`: a guard surviving loop entry has that
  value at the start of every pass.
* `pointer_guard_misreads`, `static_guard_misreads`, `volatile_guard_misreads`,
  `address_taken_guard_misreads`: each premise is needed.
* `pointer_guard_is_refused`, `unadmitted_guard_is_refused`,
  `loop_written_guard_is_dropped`, `guard_rule_only_narrows` (fail-closed),
  `the_honest_guard_is_read` (non-vacuity).
-/

/-- The object a guard path reaches: the witness itself for `g` and `g.f`;
for a path through `->`, a pointee the function does not own. -/
def guardObject (d : Decl) (throughPointer : Bool) : Decl :=
  if throughPointer then ⟨false, d.volatile, true⟩ else d

/-- `status_witness::guard_admitted`. -/
def guardAdmitted (d : Decl) (throughPointer : Bool) : Bool :=
  admitted d && !throughPointer

/-- `status_witness::guard_reads`. -/
def guardReads (d : Decl) (throughPointer loopWritten : Bool) : Bool :=
  guardAdmitted d throughPointer && survivesLoopEntry loopWritten

/-- The flat form the vector table calls. -/
def guardReadsArgs (automatic volatile addressTaken throughPointer loopWritten : Bool) : Bool :=
  guardReads ⟨automatic, volatile, addressTaken⟩ throughPointer loopWritten

theorem guardReadsArgs_sound (automatic volatile addressTaken throughPointer loopWritten : Bool) :
    guardReadsArgs automatic volatile addressTaken throughPointer loopWritten =
      guardReads ⟨automatic, volatile, addressTaken⟩ throughPointer loopWritten := rfl

/-- An admitted guard's object is the admitted witness itself. -/
theorem guardObject_admitted (d : Decl) (tp : Bool) (h : guardAdmitted d tp = true) :
    guardObject d tp = d ∧ admitted d = true := by
  cases tp <;> simp_all [guardAdmitted, guardObject]

/-- **The guard's value is stable.** For an admitted guard, if the walk still
holds the guard after any writes C allows on its object, the object's value at
the second test is the value `g` the first test saw. -/
theorem admitted_guard_value_is_stable (d : Decl) (tp : Bool) (h : guardAdmitted d tp = true)
    (g : Int) (ws : List Write) (hp : ∀ w ∈ ws, possible (guardObject d tp) w = true)
    (held : (statusAfter (some g) ws).isSome = true) : valueAfter g ws = g := by
  obtain ⟨ho, hd⟩ := guardObject_admitted d tp h
  rw [ho] at hp
  obtain ⟨g', hg'⟩ := Option.isSome_iff_exists.mp held
  exact (admitted_status_is_the_return d hd g g' ws hp hg').2

/-- Both tests of an admitted, held guard take the same branch. -/
theorem admitted_guard_test_agrees (d : Decl) (tp : Bool) (h : guardAdmitted d tp = true)
    (g : Int) (ws : List Write) (hp : ∀ w ∈ ws, possible (guardObject d tp) w = true)
    (held : (statusAfter (some g) ws).isSome = true) :
    (valueAfter g ws != 0) = (g != 0) := by
  rw [admitted_guard_value_is_stable d tp h g ws hp held]

/-- **Loop entry.** A guard that survives loop entry has the first test's
value at the start of every pass. -/
theorem admitted_guard_holds_on_every_pass (d : Decl) (tp : Bool)
    (h : guardAdmitted d tp = true) (g : Int) (pre body : List Write)
    (hpre : ∀ w ∈ pre, possible (guardObject d tp) w = true)
    (hbody : ∀ w ∈ body, possible (guardObject d tp) w = true)
    (held : (statusAfter (some g) pre).isSome = true)
    (hs : survivesLoopEntry (writesNamed body) = true) (k : Nat) :
    valueAfter g (pre ++ passes body k) = g := by
  obtain ⟨ho, hd⟩ := guardObject_admitted d tp h
  rw [ho] at hpre hbody
  obtain ⟨g', hg'⟩ := Option.isSome_iff_exists.mp held
  have := loop_entry_status_holds_on_every_pass d hd g g' pre body hpre hbody hg' hs k
  rw [this, (admitted_status_is_the_return d hd g g' pre hpre hg').1]

/-- A guard through `->`: a callee rewrites the pointee while the walk still
holds the guard. -/
theorem pointer_guard_misreads (d : Decl) (g : Int) :
    ∃ ws, (∀ w ∈ ws, possible (guardObject d true) w = true) ∧
      (statusAfter (some g) ws).isSome = true ∧ valueAfter g ws ≠ g :=
  ⟨[.external (g + 1)], by simp [possible, guardObject], by simp [statusAfter],
    by simp only [valueAfter, Write.value]; omega⟩

/-- A `static` or file-scope guard: a callee or another activation rewrites it. -/
theorem static_guard_misreads (g : Int) :
    ∃ ws, (∀ w ∈ ws, possible (guardObject ⟨false, false, false⟩ false) w = true) ∧
      (statusAfter (some g) ws).isSome = true ∧ valueAfter g ws ≠ g :=
  ⟨[.external (g + 1)], by simp [possible, guardObject], by simp [statusAfter],
    by simp only [valueAfter, Write.value]; omega⟩

/-- A `volatile` guard: the environment rewrites it. -/
theorem volatile_guard_misreads (g : Int) :
    ∃ ws, (∀ w ∈ ws, possible (guardObject ⟨true, true, false⟩ false) w = true) ∧
      (statusAfter (some g) ws).isSome = true ∧ valueAfter g ws ≠ g :=
  ⟨[.external (g + 1)], by simp [possible, guardObject], by simp [statusAfter],
    by simp only [valueAfter, Write.value]; omega⟩

/-- An address-taken guard: a store through a pointer rewrites it. -/
theorem address_taken_guard_misreads (g : Int) :
    ∃ ws, (∀ w ∈ ws, possible (guardObject ⟨true, false, true⟩ false) w = true) ∧
      (statusAfter (some g) ws).isSome = true ∧ valueAfter g ws ≠ g :=
  ⟨[.alias (g + 1)], by simp [possible, guardObject], by simp [statusAfter],
    by simp only [valueAfter, Write.value]; omega⟩

/-- **Fail-closed.** A guard through `->` is never keyed. -/
theorem pointer_guard_is_refused (d : Decl) (lw : Bool) : guardReads d true lw = false := by
  simp [guardReads, guardAdmitted]

/-- **Fail-closed.** A guard whose base is not an admitted witness is never keyed. -/
theorem unadmitted_guard_is_refused (d : Decl) (hd : admitted d = false) (tp lw : Bool) :
    guardReads d tp lw = false := by
  simp [guardReads, guardAdmitted, hd]

/-- **Fail-closed.** A guard recorded before a loop that writes its base is
dropped on loop entry. -/
theorem loop_written_guard_is_dropped (d : Decl) (tp : Bool) :
    guardReads d tp true = false := by
  simp [guardReads, survivesLoopEntry]

/-- **The guard rule only narrows**: a keyed guard is an admitted witness,
reached without a pointer, not written by an enclosing loop. -/
theorem guard_rule_only_narrows (d : Decl) (tp lw : Bool) (h : guardReads d tp lw = true) :
    admitted d = true ∧ tp = false ∧ lw = false := by
  cases hd : admitted d <;> cases tp <;> cases lw <;>
    simp_all [guardReads, guardAdmitted, survivesLoopEntry]

/-- Non-vacuity: a local or parameter guard (or a `.` member of one) not
rewritten by a loop is keyed. -/
theorem the_honest_guard_is_read : guardReads ⟨true, false, false⟩ false false = true := by
  decide

end QCore.SourceReviewStatusWitness
