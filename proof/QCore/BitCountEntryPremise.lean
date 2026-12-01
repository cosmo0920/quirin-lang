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

import QCore.BitCountBuiltins

/-!
# A bit-count operand's nonzero premise carried to callers (card K2-CALLER-NONZERO-PRECONDITION, rule 94)

The abstract rule implemented by `crates/qcore-c-gateway/src/bit_count_builtins.rs`
(`decide_entry`, `discharges`, `environment`, `caller_tokens`) on the user's
decision of 2026-11-28 ("Carry it to callers").

## The callee

A bit-count site of a function's own body that rule 94 refuses only for want
of a guard (`decide = error unguarded`), whose operand is the function's
stable formal `k` (unwritten, read through widening conversions), is admitted
under the entry premise "formal `k` ≠ 0" when every invocation of the
function is a direct call of the unit (`closed`: internal linkage, no other
use of its name). `decideEntry` is the Rust `decide_entry`; it agrees with
rule 94 everywhere else (`entry_agrees_with_rule_94`), and takes a premise
only for a closed, stable, named formal (`a_premise_needs_a_closed_stable_formal`).
A function is admitted when every site is (`functionReading`), and its row
then carries every premise its sites took: a row with a premise is never
unconditional (`a_premised_row_is_conditioned`).

## The call site

A call discharges the premise at formal `k` exactly when its actual there is a
site rule 94 admits (`discharges`, the same guard forms). A call that does
not is refused, naming the premise (`callReading`,
`an_undischarged_call_is_refused_naming_the_premise`). When every
invocation discharges, every invocation passes a nonzero actual
(`every_invocation_meets_the_premise`), the formal it binds is nonzero after
the call's widening conversion (`the_formal_is_nonzero`), and the premised
builtin is defined at every invocation (`the_premised_builtin_is_defined`).

## What this is not

A model of Clang or of the token/AST matching: the site facts, the closure
and the call sites are the Rust reader's outputs (trust boundary 28).
-/

namespace QCore.BitCountEntryPremise

open QCore.BitCountBuiltins

/-! ## The callee's sites -/

inductive Admission where
  | admit
  | premise (k : Nat)
  deriving DecidableEq, Repr

/-- The Rust `decide_entry`. -/
def decideEntry (f : SiteFacts) (formal : Option Nat) (closed : Bool) : Except Reason Admission :=
  match BitCountBuiltins.decide f with
  | .ok () => .ok .admit
  | .error .unguarded =>
      if closed then
        match formal with
        | some k => .ok (.premise k)
        | none => .error .unguarded
      else .error .unguarded
  | .error r => .error r

def entryCode : Except Reason Admission → String
  | .ok .admit => "admit"
  | .ok (.premise _) => "premise"
  | .error r => code (.error r)

theorem entry_agrees_with_rule_94 (f : SiteFacts) (formal : Option Nat) (closed : Bool) :
    (decideEntry f formal closed = .ok .admit ↔ BitCountBuiltins.decide f = .ok ()) ∧
      (∀ r, r ≠ .unguarded →
        (decideEntry f formal closed = .error r ↔ BitCountBuiltins.decide f = .error r)) := by
  cases hd : BitCountBuiltins.decide f with
  | ok u => cases u; simp [decideEntry, hd]
  | error r =>
      cases r <;> cases closed <;> cases formal <;> simp [decideEntry, hd] <;>
        intro r hr <;> cases r <;> simp_all

theorem a_premise_needs_a_closed_stable_formal (f : SiteFacts) (formal : Option Nat)
    (closed : Bool) (k : Nat) (h : decideEntry f formal closed = .ok (.premise k)) :
    closed = true ∧ formal = some k ∧ f.namedOperand = true ∧ f.stable = true ∧
      BitCountBuiltins.decide f = .error .unguarded := by
  unfold decideEntry at h
  cases hd : BitCountBuiltins.decide f with
  | ok u => rw [hd] at h; simp at h
  | error r =>
      cases r with
      | operand => rw [hd] at h; simp at h
      | unstable => rw [hd] at h; simp at h
      | unguarded =>
          rw [hd] at h
          have hns : f.namedOperand = true ∧ f.stable = true := by
            unfold BitCountBuiltins.decide at hd
            cases hn : f.namedOperand <;> cases hs : f.stable <;> simp_all <;>
              split at hd <;> simp_all
          cases closed <;> cases formal <;> simp at h
          subst h
          exact ⟨rfl, rfl, hns.1, hns.2, rfl⟩

theorem an_open_function_takes_no_premise (f : SiteFacts) (formal : Option Nat) (k : Nat) :
    decideEntry f formal false ≠ .ok (.premise k) := by
  intro h
  have := (a_premise_needs_a_closed_stable_formal f formal false k h).1
  simp at this

theorem a_local_takes_no_premise (f : SiteFacts) (closed : Bool) (k : Nat) :
    decideEntry f none closed ≠ .ok (.premise k) := by
  intro h
  have := (a_premise_needs_a_closed_stable_formal f none closed k h).2.1
  simp at this

/-- The premises a list of site decisions took. -/
def premisesOf : List (Except Reason Admission) → List Nat
  | [] => []
  | .ok (.premise k) :: rest => k :: premisesOf rest
  | _ :: rest => premisesOf rest

/-- A function's reading: refused (`none`) unless every site is admitted;
otherwise admitted under the premises its sites took. -/
def functionReading (sites : List (Except Reason Admission)) : Option (List Nat) :=
  if sites.all (fun d => match d with | .ok _ => true | .error _ => false) then
    some (premisesOf sites)
  else none

/-- How a published row is conditioned. -/
inductive Row where
  | unconditional
  | conditioned (premises : List Nat)
  deriving DecidableEq, Repr

def rowOf (premises : List Nat) : Row :=
  if premises = [] then .unconditional else .conditioned premises

theorem a_refused_site_refuses_the_function (sites : List (Except Reason Admission))
    (r : Reason) (h : .error r ∈ sites) : functionReading sites = none := by
  unfold functionReading
  have : sites.all (fun d => match d with | .ok _ => true | .error _ => false) = false := by
    rw [List.all_eq_false]
    exact ⟨_, h, by simp⟩
  simp [this]

theorem premisesOf_mem (sites : List (Except Reason Admission)) (k : Nat)
    (h : .ok (.premise k) ∈ sites) : k ∈ premisesOf sites := by
  induction sites with
  | nil => simp at h
  | cons d rest ih =>
      rcases List.mem_cons.1 h with hd | hr
      · subst hd; simp [premisesOf]
      · have := ih hr
        cases d with
        | error _ => simpa [premisesOf] using this
        | ok a => cases a <;> simp [premisesOf, this]

theorem a_premised_row_is_conditioned (sites : List (Except Reason Admission)) (k : Nat)
    (ps : List Nat) (hr : functionReading sites = some ps) (hk : .ok (.premise k) ∈ sites) :
    rowOf ps = .conditioned ps ∧ k ∈ ps := by
  unfold functionReading at hr
  split at hr
  · simp at hr
    subst hr
    have hm := premisesOf_mem sites k hk
    have hne : premisesOf sites ≠ [] := fun he => by simp [he] at hm
    exact ⟨by simp [rowOf, hne], hm⟩
  · simp at hr

/-! ## The call sites -/

/-- A call's actual at a premised formal discharges the premise exactly when
rule 94 admits it as a site (the Rust `discharges`). -/
def discharges (f : SiteFacts) : Bool :=
  match BitCountBuiltins.decide f with
  | .ok () => true
  | .error _ => false

/-- How a call of a premised callee is read. -/
inductive CallReading where
  | applied
  | refused (premise : Nat)
  deriving DecidableEq, Repr

/-- The call's actuals' facts at each premised formal `k`; the first
undischarged premise refuses the call. -/
def callReading : List (Nat × SiteFacts) → CallReading
  | [] => .applied
  | (k, f) :: rest => if discharges f then callReading rest else .refused k

theorem an_undischarged_call_is_refused_naming_the_premise (k : Nat) (f : SiteFacts)
    (rest : List (Nat × SiteFacts)) (h : discharges f = false) :
    callReading ((k, f) :: rest) = .refused k := by
  simp [callReading, h]

theorem an_applied_call_discharges_every_premise (actuals : List (Nat × SiteFacts))
    (h : callReading actuals = .applied) : ∀ p ∈ actuals, BitCountBuiltins.decide p.2 = .ok () := by
  induction actuals with
  | nil => simp
  | cons p rest ih =>
      obtain ⟨k, f⟩ := p
      simp only [callReading] at h
      split at h
      · rename_i hd
        intro q hq
        rcases List.mem_cons.1 hq with he | hr
        · subst he
          unfold discharges at hd
          split at hd
          · assumption
          · simp at hd
        · exact ih h q hr
      · simp at h

/-- One invocation of the callee: the actual's facts at the premised formal
and the value it passes. -/
structure Invocation where
  facts : SiteFacts
  actual : Int

/-- Every invocation discharged the premise and its guards held at the value
it passes: then every invocation passes a nonzero actual. -/
theorem every_invocation_meets_the_premise (calls : List Invocation)
    (h : ∀ c ∈ calls, BitCountBuiltins.decide c.facts = .ok () ∧ Reached c.facts c.actual) :
    ∀ c ∈ calls, c.actual ≠ 0 := by
  intro c hc
  obtain ⟨hd, hr⟩ := h c hc
  exact an_admitted_site_has_a_nonzero_operand c.facts c.actual hd hr

/-- The formal binds the actual converted to its type; an unsigned type of
no lower rank (`b = 2^n`, every actual below `b` in magnitude) keeps it
nonzero. -/
theorem the_formal_is_nonzero (v b : Int) (hb : 0 < b) (lo : -b < v) (hi : v < b) (h : v ≠ 0) :
    v % b ≠ 0 :=
  widening_keeps_nonzero v b hb lo hi h

/-- With every invocation discharged, the premised builtin (its operand the
stable formal, read through widening conversions) is defined at every
invocation. -/
theorem the_premised_builtin_is_defined (calls : List Invocation) (k : Kind) (w : Nat)
    (formal : Invocation → Nat)
    (h : ∀ c ∈ calls, BitCountBuiltins.decide c.facts = .ok () ∧ Reached c.facts c.actual)
    (hbind : ∀ c ∈ calls, c.actual ≠ 0 → formal c ≠ 0) :
    ∀ c ∈ calls, (eval k w (formal c)).isSome = true := by
  intro c hc
  exact defined_off_zero k w (formal c) (hbind c hc (every_invocation_meets_the_premise calls h c hc))

/-! ## Vectors shared with the Rust tests -/

def entryVector : String → SiteFacts × Option Nat × Bool
  | "guarded_formal" => (vectorFacts "branch_guard", some 0, true)
  | "unguarded_formal" => (vectorFacts "no_guard", some 0, true)
  | "unguarded_formal_open" => (vectorFacts "no_guard", some 0, false)
  | "unguarded_local" => (vectorFacts "no_guard", none, true)
  | "written_formal" => (⟨true, false, true, []⟩, some 0, true)
  | "narrowed_formal" => (⟨false, true, true, []⟩, some 0, true)
  | "guarded_local_open" => (vectorFacts "branch_guard", none, false)
  | _ => (vectorFacts "no_guard", none, false)

def entryVectors : List (String × String) := [("guarded_formal", "admit"), ("unguarded_formal", "premise"), ("unguarded_formal_open", "bit-count-operand-not-proved-nonzero"), ("unguarded_local", "bit-count-operand-not-proved-nonzero"), ("written_formal", "bit-count-operand-object-not-stable"), ("narrowed_formal", "bit-count-operand-not-a-named-object"), ("guarded_local_open", "admit")]

theorem entry_vectors_hold :
    entryVectors.all (fun (s, a) =>
      let (f, formal, closed) := entryVector s
      entryCode (decideEntry f formal closed) == a) = true := by
  decide

def callVectors : List (String × String) := [("ternary_guard", "discharged"), ("branch_guard", "discharged"), ("early_exit", "discharged"), ("no_guard", "undischarged"), ("written_object", "undischarged"), ("narrowed_operand", "undischarged")]

theorem call_vectors_hold :
    callVectors.all (fun (s, a) =>
      (if discharges (vectorFacts s) then "discharged" else "undischarged") == a) = true := by
  decide

theorem the_entry_tables_are_counted :
    entryVectors.length = 7 ∧ callVectors.length = 6 := by
  decide

end QCore.BitCountEntryPremise
