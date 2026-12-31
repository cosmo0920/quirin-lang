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

import QCore.CountedLoopMeasure

/-!
# Checked non-retaining out-parameter premise for escaped loop bounds
(card W45-FB-MEASURE-ESCAPED-BOUND-PREMISE)

The abstract non-retaining out-parameter premise extending
`crates/qcore-c-gateway/src/loop_measure.rs` (gateway rule 44) for counted
`for` loops whose local integer bound `b` has `&b` passed to a callee before
the loop (such as `flb_task_create` :652 and :688 passing `&direct_output_count`
to `flb_input_chunk_get_direct_routes` at :648).

## What is proved

* **Non-retention preserves unreachability.** If a callee's body only performs
  direct scalar writes through its out-parameter (`*p = v`), null checks, or
  writes to other addresses—never retaining/copying `p` into global or heap
  state—then an initially unreachable local address `boundAddr` remains
  unreachable after the call (`non_retaining_preserves_unreachability`).
* **Loop-body invariance.** When `boundAddr` is unreachable on loop entry and
  the loop body neither writes `boundAddr` directly nor takes `&bound` (even if
  the body calls arbitrary other functions that read/write all reachable state),
  `boundAddr`'s value and unreachability are invariant across every iteration
  (`unreachable_bound_invariant_step`, `unreachable_bound_invariant_all_iterations`).
* **Bounded iteration count.** Combining invariance with
  `QCore.CountedLoopMeasure.fixed_bound_runs`, any counted loop run against an
  escaped bound discharged by a non-retaining callee executes at most
  `(b_after_call - c0).toNat` iterations (`escaped_bound_run_bounded`).
* **Counterexample: retaining callee breaks termination.** A callee that stores
  its out-parameter `p` into retained state (`*slot = p`) makes `boundAddr`
  reachable (`retaining_callee_makes_bound_reachable`), allowing a subsequent
  loop body call to increment `*slot` on every iteration so `c0 + k < bound_k`
  holds forever (`retaining_callee_allows_nontermination`).
* **Counterexample: `&bound` inside the loop breaks termination.** Taking
  `&bound` inside the loop body—even for a non-retaining callee—allows each
  iteration to overwrite `bound` above the counter, preventing exit
  (`address_taken_in_loop_allows_nontermination`).
* **Decision parity.** `decideEscapedBound` mirrors the Rust rule's precedence,
  every admitted shape meets its premises
  (`an_admitted_escaped_bound_meets_the_premises`), each refusal shape is
  refused, and `escapedBoundDecideVectors` is shared with the Rust table
  `ESCAPED_BOUND_DECIDE_VECTORS` (`escaped_bound_decide_vectors_hold`).
-/

namespace QCore.EscapedBoundPremise

open QCore.CountedLoopMeasure

/-! ## Memory model and reachability -/

/-- Abstract memory address. -/
abbrev Addr := Nat

/-- Abstract machine state: memory contents and the addresses reachable from
global/heap/struct state outside the caller's unescaped locals. -/
structure State where
  mem : Addr → Int
  retained : List Addr

/-- Update a single memory address. -/
def writeMem (m : Addr → Int) (a : Addr) (v : Int) : Addr → Int :=
  fun x => if x = a then v else m x

/-- Abstract operations a callee may perform with its out-parameter `p`. -/
inductive CalleeOp where
  /-- Direct scalar store `*p = v`. -/
  | writeOut (v : Int)
  /-- Null-pointer check (`p == NULL`, `p != NULL`, `if (p)`). -/
  | nullCheck
  /-- Store to some other address `q`. -/
  | writeOther (q : Addr) (v : Int)
  /-- Retain/copy `p` into global or struct state (`*slot = p`, etc.). -/
  | retainOut
  deriving DecidableEq, Repr

/-- A callee body is non-retaining for its out-parameter when no operation
retains/copies `p`. -/
def NonRetaining (ops : List CalleeOp) : Prop :=
  ∀ op ∈ ops, op ≠ .retainOut

/-- Execute one callee operation with out-parameter address `p`. -/
def execOp (p : Addr) (op : CalleeOp) (st : State) : State :=
  match op with
  | .writeOut v => { st with mem := writeMem st.mem p v }
  | .nullCheck => st
  | .writeOther q v => { st with mem := writeMem st.mem q v }
  | .retainOut => { st with retained := p :: st.retained }

/-- Execute a sequence of callee operations. -/
def execCallee (p : Addr) : List CalleeOp → State → State
  | [], st => st
  | op :: rest, st => execCallee p rest (execOp p op st)

theorem execOp_non_retaining_preserves_retained (p : Addr) (op : CalleeOp)
    (st : State) (h : op ≠ .retainOut) :
    (execOp p op st).retained = st.retained := by
  cases op with
  | writeOut _ => rfl
  | nullCheck => rfl
  | writeOther _ _ => rfl
  | retainOut => exact absurd rfl h

/-- A non-retaining callee leaves the retained-address set unchanged, so an
unreachable local address `boundAddr` stays unreachable after the call. -/
theorem non_retaining_preserves_unreachability (boundAddr : Addr)
    (ops : List CalleeOp) (st : State) (hunreach : boundAddr ∉ st.retained)
    (hnr : NonRetaining ops) :
    boundAddr ∉ (execCallee boundAddr ops st).retained := by
  induction ops generalizing st with
  | nil => exact hunreach
  | cons op rest ih =>
    have hop : op ≠ .retainOut := hnr op List.mem_cons_self
    have hrest : NonRetaining rest := fun o ho => hnr o (List.mem_cons_of_mem op ho)
    have hret : (execOp boundAddr op st).retained = st.retained :=
      execOp_non_retaining_preserves_retained boundAddr op st hop
    apply ih (execOp boundAddr op st)
    · rw [hret]
      exact hunreach
    · exact hrest

/-! ## Loop-body invariance and bounded runs -/

/-- One iteration of a loop body that does not directly write `boundAddr` and
does not take `&bound`: it may call arbitrary other functions and mutate any
address in `st.retained`, but cannot mutate or retain any address outside
`st.retained`. -/
def BodyStep (st st' : State) : Prop :=
  (∀ a, a ∉ st.retained → st'.mem a = st.mem a) ∧
  (∀ a, a ∉ st.retained → a ∉ st'.retained)

/-- `k` iterations of `BodyStep` from `st0` to `stk`. -/
inductive BodySteps : Nat → State → State → Prop where
  | zero (st : State) : BodySteps 0 st st
  | succ {k : Nat} {st0 stk stk1 : State} :
      BodySteps k st0 stk → BodyStep stk stk1 → BodySteps (k + 1) st0 stk1

theorem unreachable_bound_invariant_step {boundAddr : Addr} {st st' : State}
    (hunreach : boundAddr ∉ st.retained) (hstep : BodyStep st st') :
    st'.mem boundAddr = st.mem boundAddr ∧ boundAddr ∉ st'.retained :=
  ⟨hstep.1 boundAddr hunreach, hstep.2 boundAddr hunreach⟩

/-- If `boundAddr` is unreachable before a non-retaining call, its post-call
value is invariant across every iteration of a subsequent loop whose body
neither writes `boundAddr` directly nor takes `&bound`. -/
theorem unreachable_bound_invariant_all_iterations {boundAddr : Addr}
    {ops : List CalleeOp} {st0 stk : State} {k : Nat}
    (hunreach : boundAddr ∉ st0.retained)
    (hnr : NonRetaining ops)
    (hsteps : BodySteps k (execCallee boundAddr ops st0) stk) :
    stk.mem boundAddr = (execCallee boundAddr ops st0).mem boundAddr ∧
    boundAddr ∉ stk.retained := by
  have hunreach1 : boundAddr ∉ (execCallee boundAddr ops st0).retained :=
    non_retaining_preserves_unreachability boundAddr ops st0 hunreach hnr
  generalize execCallee boundAddr ops st0 = st1 at hunreach1 hsteps ⊢
  induction hsteps with
  | zero _ => exact ⟨rfl, hunreach1⟩
  | succ _ hstep ih =>
    have ih' := ih hunreach1
    have hnext := unreachable_bound_invariant_step ih'.2 hstep
    exact ⟨hnext.1.trans ih'.1, hnext.2⟩

/-- Any counted loop run whose bound is `boundAddr` after a non-retaining call
executes at most `((execCallee boundAddr ops st0).mem boundAddr - c0).toNat`
iterations. -/
theorem escaped_bound_run_bounded {boundAddr : Addr} {ops : List CalleeOp}
    {st0 : State} {states : Nat → State} {c0 : Int} {n : Nat}
    (hunreach : boundAddr ∉ st0.retained)
    (hnr : NonRetaining ops)
    (htrace : ∀ k, BodySteps k (execCallee boundAddr ops st0) (states k))
    (hrun : Run (fun k => (states k).mem boundAddr) c0 n) :
    n ≤ ((execCallee boundAddr ops st0).mem boundAddr - c0).toNat := by
  have hfixed : Run (fun _ => (execCallee boundAddr ops st0).mem boundAddr) c0 n := by
    intro k hk
    have hinv := (unreachable_bound_invariant_all_iterations hunreach hnr (htrace k)).1
    rw [← hinv]
    exact hrun k hk
  exact fixed_bound_runs hfixed

/-! ## Counterexamples: why retaining callees and in-loop `&bound` must be refused -/

/-- A retaining callee writes `1` through `p` and saves `p` in retained state
(e.g. `*slot = p;`). -/
def retainingCallee : List CalleeOp := [.writeOut 1, .retainOut]

theorem retaining_callee_makes_bound_reachable (boundAddr : Addr) (st0 : State) :
    boundAddr ∈ (execCallee boundAddr retainingCallee st0).retained ∧
    (execCallee boundAddr retainingCallee st0).mem boundAddr = 1 := by
  simp [retainingCallee, execCallee, execOp, writeMem]

/-- A `BodyStep`-compliant loop body (representing `other_call()` writing
through a retained pointer) that increments every retained address by 1. -/
def bumpRetained (st : State) : State :=
  { mem := fun a => if a ∈ st.retained then st.mem a + 1 else st.mem a
    retained := st.retained }

theorem bumpRetained_is_body_step (st : State) : BodyStep st (bumpRetained st) := by
  constructor
  · intro a ha
    simp [bumpRetained, ha]
  · intro a ha
    exact ha

/-- Iterated `bumpRetained`. -/
def iterBump : Nat → State → State
  | 0, st => st
  | k + 1, st => bumpRetained (iterBump k st)

theorem iterBump_retained (k : Nat) (st : State) :
    (iterBump k st).retained = st.retained := by
  induction k with
  | zero => rfl
  | succ m ih => simpa [iterBump, bumpRetained] using ih

theorem iterBump_mem_of_retained {a : Addr} {st : State} (ha : a ∈ st.retained) (k : Nat) :
    (iterBump k st).mem a = st.mem a + k := by
  induction k with
  | zero => simp [iterBump]
  | succ m ih =>
    have hm : a ∈ (iterBump m st).retained := by
      rw [iterBump_retained]
      exact ha
    simp only [iterBump, bumpRetained, hm, ite_true, ih]
    omega

/-- Counterexample: after `retainingCallee` saves `&bound` in retained state,
each iteration of `bumpRetained` (an opaque `other_call()`) increments `bound`
by 1, so `0 + k < bound_k` holds for every `k : Nat` and the loop never exits. -/
theorem retaining_callee_allows_nontermination (boundAddr : Addr) (st0 : State) (k : Nat) :
    let st1 := execCallee boundAddr retainingCallee st0
    (0 : Int) + k < (iterBump k st1).mem boundAddr := by
  intro st1
  have hret := retaining_callee_makes_bound_reachable boundAddr st0
  have hmem := iterBump_mem_of_retained (k := k) hret.1
  rw [hmem, hret.2]
  omega

/-- Counterexample: taking `&bound` inside the loop body—even for a
non-retaining callee—lets each iteration overwrite `bound` to `c0 + k + 1`,
so `c0 + k < bound_k` holds for every `k : Nat` and the loop never exits. -/
theorem address_taken_in_loop_allows_nontermination (boundAddr : Addr) (c0 : Int)
    (st0 : State) (k : Nat) :
    let st_k := execCallee boundAddr [.writeOut (c0 + k + 1)] st0
    c0 + k < st_k.mem boundAddr := by
  simp [execCallee, execOp, writeMem]
  omega

/-! ## The decision -/

/-- Abstract shape of an escaped-bound premise check, shared with Rust
`EscapedBoundShape`. -/
structure EscapedBoundShape where
  boundLocal : Bool
  notWrittenInLoop : Bool
  notAddressTakenInLoop : Bool
  onlyDirectCallArgs : Bool
  allCalleesNonRetaining : Bool
  noOpaqueControl : Bool
  deriving DecidableEq, Repr

/-- `none`: the escaped bound is admitted as a stable local; otherwise the
refusal in Rust precedence. -/
def decideEscapedBound (s : EscapedBoundShape) : Option Refusal :=
  if !s.boundLocal then some .boundNotStable
  else if !s.notWrittenInLoop then some .boundWrittenInLoop
  else if !s.noOpaqueControl then some .opaqueControl
  else if !s.notAddressTakenInLoop then some .boundAddressTaken
  else if !s.onlyDirectCallArgs then some .boundAddressTaken
  else if !s.allCalleesNonRetaining then some .boundAddressTaken
  else none

theorem an_admitted_escaped_bound_meets_the_premises {s : EscapedBoundShape}
    (h : decideEscapedBound s = none) :
    s.boundLocal = true ∧ s.notWrittenInLoop = true ∧
      s.notAddressTakenInLoop = true ∧ s.onlyDirectCallArgs = true ∧
      s.allCalleesNonRetaining = true ∧ s.noOpaqueControl = true := by
  obtain ⟨bl, nw, na, od, nr, oc⟩ := s
  unfold decideEscapedBound at h
  cases bl <;> cases nw <;> cases na <;> cases od <;> cases nr <;> cases oc <;>
    simp_all

/-- The base admitted escaped-bound shape. -/
def admittedEscapedBound : EscapedBoundShape :=
  { boundLocal := true
    notWrittenInLoop := true
    notAddressTakenInLoop := true
    onlyDirectCallArgs := true
    allCalleesNonRetaining := true
    noOpaqueControl := true }

theorem a_retaining_callee_is_refused :
    decideEscapedBound { admittedEscapedBound with allCalleesNonRetaining := false } =
      some .boundAddressTaken := by
  rfl

theorem an_address_taken_in_loop_is_refused :
    decideEscapedBound { admittedEscapedBound with notAddressTakenInLoop := false } =
      some .boundAddressTaken := by
  rfl

theorem a_non_direct_escape_is_refused :
    decideEscapedBound { admittedEscapedBound with onlyDirectCallArgs := false } =
      some .boundAddressTaken := by
  rfl

theorem a_written_escaped_bound_is_refused :
    decideEscapedBound { admittedEscapedBound with notWrittenInLoop := false } =
      some .boundWrittenInLoop := by
  rfl

theorem an_opaque_control_caller_is_refused :
    decideEscapedBound { admittedEscapedBound with noOpaqueControl := false } =
      some .opaqueControl := by
  rfl

/-! ## Shared decision vectors -/

def escapedOutcome (s : EscapedBoundShape) : String :=
  match decideEscapedBound s with
  | none => "admitted"
  | some r => r.code

def escapedVectorShape (gates : List Bool) : Option EscapedBoundShape :=
  match gates with
  | [bl, nw, na, od, nr, oc] =>
    some { boundLocal := bl, notWrittenInLoop := nw, notAddressTakenInLoop := na,
           onlyDirectCallArgs := od, allCalleesNonRetaining := nr, noOpaqueControl := oc }
  | _ => none

/-- Shared with Rust `ESCAPED_BOUND_DECIDE_VECTORS`: gates in
`EscapedBoundShape`'s field order and expected code. -/
def escapedBoundDecideVectors : List (List Bool × String) := [
  ([true, true, true, true, true, true], "admitted"),
  ([false, true, true, true, true, true], "bound-not-stable"),
  ([true, false, true, true, true, true], "bound-written-in-loop"),
  ([true, true, true, true, true, false], "opaque-control"),
  ([true, true, false, true, true, true], "bound-address-taken"),
  ([true, true, true, false, true, true], "bound-address-taken"),
  ([true, true, true, true, false, true], "bound-address-taken")
]

theorem escaped_bound_decide_vectors_hold :
    escapedBoundDecideVectors.all (fun (gates, code) =>
      match escapedVectorShape gates with
      | some s => escapedOutcome s == code
      | none => false) = true := by
  decide

end QCore.EscapedBoundPremise
