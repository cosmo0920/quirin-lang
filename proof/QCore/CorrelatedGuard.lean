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
# An acquisition under a test a later test repeats (card CB-2, rule 11qc)

Route G joins an `if`'s arms, so after
`if (r == 1 && n > 0) { p = alloc(); … } if (r == 1) { … p … } return 0;`
the second test's false edge carries `p`'s identity to the exit as possibly
live. Rule 11qc drops it there when:

* G1/G2: both conditions are conjunctions of pure atoms over slots no other
  lvalue designates, so an atom's value is a function of its operands'
  values (`Atom`, `Atom.stable`);
* G3: every conjunct of the second is a conjunct of the first (`entails`);
* G4/G5: each test runs at most once and no operand of the second is written
  between them, so the operands agree at the two tests (`agreeOn`);
* G6: every producer of the site is reached only through the first test's
  true edge.

Then no execution reaching the second test's false edge acquired the site
(`no_acquisition_on_the_false_edge`), and dropping it from that edge's
abstract state keeps every concrete state the edge has
(`dropping_keeps_the_concrete_states`). The refinement only removes sites
(`refine_only_removes`); a declined premise, another edge or another node
leaves the state unchanged (`a_declined_pair_is_the_identity`,
`another_edge_is_the_identity`); and a row's refusal keeps it `Unknown`
whatever the refinement removes (`a_refusal_keeps_unknown`), so the rule
never makes a refused row `Safe`.

## What this is not

Not a model of route G. The operand reader, the write reader
(`may_write_names`) and the Clang `volatile` facts are trust boundary 28's;
the token-level operator reader is bound to Rust by `runVectors`
(`crates/qcore-c-gateway/src/correlated_guard.rs`,
`rule_11qc_run_vectors_hold`).
-/

namespace QCore.CorrelatedGuard

/-- Operand values at one point of an execution. -/
abbrev Env := String → Int

/-- A pure atom: its value and the operands it reads. -/
structure Atom where
  name : String
  reads : List String
  eval : Env → Bool

/-- Two environments agree on `xs`. -/
def agreeOn (xs : List String) (e e' : Env) : Prop := ∀ x ∈ xs, e x = e' x

/-- G1: an atom reads its operands and nothing else. -/
def Atom.pure (a : Atom) : Prop := ∀ e e', agreeOn a.reads e e' → a.eval e = a.eval e'

/-- A conjunction's value. -/
def holds (atoms : List Atom) (e : Env) : Bool := atoms.all (fun a => a.eval e)

/-- The operands of a conjunction. -/
def operands (atoms : List Atom) : List String := atoms.flatMap Atom.reads

/-- G3: every conjunct of `second` is a conjunct of `first`. -/
def entails (first second : List Atom) : Prop := ∀ a ∈ second, a ∈ first

theorem Atom.stable (a : Atom) (hp : a.pure) {e e' : Env} (h : agreeOn a.reads e e') :
    a.eval e = a.eval e' := hp e e' h

/-- A conjunction is stable over environments that agree on its operands. -/
theorem holds_stable (atoms : List Atom) (hp : ∀ a ∈ atoms, a.pure) {e e' : Env}
    (h : agreeOn (operands atoms) e e') : holds atoms e = holds atoms e' := by
  unfold holds
  induction atoms with
  | nil => rfl
  | cons a rest ih =>
    simp only [List.all_cons]
    have ha : a.eval e = a.eval e' := by
      apply hp a (by simp)
      intro x hx
      exact h x (by simp [operands, hx])
    have hrest : rest.all (fun a => a.eval e) = rest.all (fun a => a.eval e') := by
      apply ih
      · intro b hb
        exact hp b (by simp [hb])
      · intro x hx
        apply h x
        simp only [operands, List.flatMap_cons, List.mem_append]
        exact Or.inr hx
    rw [ha, hrest]

/-- G3: the first conjunction true implies the second true. -/
theorem entailed_holds {first second : List Atom} (h : entails first second) {e : Env}
    (hf : holds first e = true) : holds second e = true := by
  unfold holds at *
  rw [List.all_eq_true] at *
  intro a ha
  exact hf a (h a ha)

/-- One execution's view of the pair: the environment at each test, whether
the first test was true, and whether the site was acquired. -/
structure Run where
  atFirst : Env
  atSecond : Env
  firstTrue : Bool
  acquired : Bool

/-- The premises, for one execution: the first test's value is its
conjunction's (it ran once), the site is acquired only through its true
edge (G6), and nothing between the tests wrote the second's operands (G4,
G5). -/
structure Premises (first second : List Atom) (r : Run) : Prop where
  firstValue : r.firstTrue = holds first r.atFirst
  onlyUnderFirst : r.acquired = true → r.firstTrue = true
  unchanged : agreeOn (operands second) r.atFirst r.atSecond
  entailed : entails first second
  pure : ∀ a ∈ second, a.pure

/-- The path argument: on the second test's false edge the site was not
acquired. -/
theorem no_acquisition_on_the_false_edge {first second : List Atom} {r : Run}
    (p : Premises first second r) (hfalse : holds second r.atSecond = false) :
    r.acquired = false := by
  cases hacq : r.acquired with
  | false => rfl
  | true =>
    have hft := p.onlyUnderFirst hacq
    rw [p.firstValue] at hft
    have hs := entailed_holds p.entailed hft
    rw [holds_stable second p.pure p.unchanged] at hs
    rw [hs] at hfalse
    cases hfalse

/-- The abstract edge state: the sites that may be live. -/
abbrev Sites := List Nat

/-- Drop `pruned` from an edge's state. -/
def drop (abs pruned : Sites) : Sites := abs.filter (fun s => !pruned.contains s)

/-- The refinement: on the false edge (`1`) of a node with a decided prune
set; the identity otherwise. -/
def refine (decided : Option Sites) (edge : Nat) (abs : Sites) : Sites :=
  match decided with
  | some pruned => if edge = 1 then drop abs pruned else abs
  | none => abs

theorem refine_only_removes (decided : Option Sites) (edge : Nat) (abs : Sites) :
    ∀ s ∈ refine decided edge abs, s ∈ abs := by
  intro s hs
  unfold refine at hs
  cases decided with
  | none => exact hs
  | some pruned =>
    by_cases he : edge = 1
    · simp only [he, ite_true, drop, List.mem_filter] at hs
      exact hs.1
    · simp only [he, ite_false] at hs
      exact hs

theorem a_declined_pair_is_the_identity (edge : Nat) (abs : Sites) :
    refine none edge abs = abs := rfl

theorem another_edge_is_the_identity (pruned abs : Sites) (edge : Nat) (h : edge ≠ 1) :
    refine (some pruned) edge abs = abs := by
  simp [refine, h]

/-- Soundness of the drop: a concrete live set the abstract state covers and
that holds no pruned site (`no_acquisition_on_the_false_edge`, per site) is
covered by the refined state. -/
theorem dropping_keeps_the_concrete_states (concrete abs pruned : Sites)
    (hcover : ∀ s ∈ concrete, s ∈ abs) (hnone : ∀ s ∈ concrete, s ∉ pruned) :
    ∀ s ∈ concrete, s ∈ refine (some pruned) 1 abs := by
  intro s hs
  simp only [refine, ite_true, drop, List.mem_filter]
  refine ⟨hcover s hs, ?_⟩
  simp [hnone s hs]

/-- A row's verdict from its refusals and its live exit sites. -/
inductive Verdict where
  | safe
  | unknown
  | leak
  deriving DecidableEq, Repr

def verdict (refused : Bool) (live : Sites) : Verdict :=
  if refused then .unknown else if live.isEmpty then .safe else .leak

/-- The refinement removes sites, never a refusal: a refused row stays
`Unknown` whatever it removes. -/
theorem a_refusal_keeps_unknown (decided : Option Sites) (edge : Nat) (abs : Sites) :
    verdict true (refine decided edge abs) = .unknown := by
  simp [verdict]

/-- The measured shape: the false edge of `if (resize == 1)` after
`if (resize == 1 && count > 0) { buf = alloc(); }` drops the buffer, and with
no other site and no refusal the leak leaf is gone. -/
theorem measured_shape_drops_the_leak :
    verdict false (refine (some [0]) 1 [0]) = .safe ∧
      verdict false (refine none 1 [0]) = .leak := by
  decide

/-! ## The operator-run reader (bound to Rust)

One maximal run of `=`, `!`, `<`, `>` tokens inside an atom, read left to
right as C's maximal munch forms operators: at most one comparison, then any
number of `!`. A lone `=` (assignment) or a second comparison (`<<`, `<<=`)
declines. -/

/-- One operator token. -/
inductive Op where
  | eq
  | bang
  | lt
  | gt
  deriving DecidableEq, Repr

/-- `readRun compared run`: whether the rest of a run reads, a comparison
already taken when `compared`. Mirrors `read_operator_run`. -/
def readRun : Bool → List Op → Bool
  | _, [] => true
  | compared, .eq :: .eq :: rest
  | compared, .bang :: .eq :: rest
  | compared, .lt :: .eq :: rest
  | compared, .gt :: .eq :: rest => !compared && readRun true rest
  | compared, .bang :: rest => readRun compared rest
  | compared, .lt :: rest
  | compared, .gt :: rest => !compared && readRun true rest
  | _, .eq :: _ => false

/-- The rows the Rust reader is pinned to: a spelling and whether it reads. -/
def runVectors : List (String × List Op × Bool) := [
  ("= =", [.eq, .eq], true),
  ("! =", [.bang, .eq], true),
  ("< =", [.lt, .eq], true),
  ("> =", [.gt, .eq], true),
  ("<", [.lt], true),
  (">", [.gt], true),
  ("!", [.bang], true),
  ("! !", [.bang, .bang], true),
  ("= = !", [.eq, .eq, .bang], true),
  ("=", [.eq], false),
  ("< <", [.lt, .lt], false),
  ("> >", [.gt, .gt], false),
  ("< < =", [.lt, .lt, .eq], false),
  ("= = =", [.eq, .eq, .eq], false),
  ("! = =", [.bang, .eq, .eq], false),
  ("= = < ", [.eq, .eq, .lt], false)
]

def runVectorsAgree : Bool :=
  runVectors.all (fun (_, run, expected) => readRun false run == expected)

theorem run_vectors_hold : runVectorsAgree = true := by decide

/-- A lone `=` never reads: no assignment is an atom. -/
theorem an_assignment_never_reads (rest : List Op) (h : rest.head? ≠ some .eq) :
    readRun false (.eq :: rest) = false := by
  cases rest with
  | nil => rfl
  | cons o tail =>
    cases o with
    | eq => simp at h
    | bang => rfl
    | lt => rfl
    | gt => rfl

end QCore.CorrelatedGuard
