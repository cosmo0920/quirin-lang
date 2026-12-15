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

import QCore.ValueConnectives

/-!
# A switch over a value `?:` is its fresh temporary (card FQ-23, gateway rule 10za)

The abstract rule implemented by `crates/qcore-c-gateway/src/switch_conditional.rs`
and its hook `connective_switch` in `legacy_value_connective.rs`, called from
the `switch` arm of `legacy_c.rs`.

C evaluates a switch's controlling expression exactly once, before the jump to
the selected case (C11 6.8.4.2p4). So `switch (F) S` performs the events of
`T t = F; switch (t) S` for a fresh automatic `t` whose address is never
taken, and selects the same case. Rule 10z lowers the declaration's
initializer by branching (`QCore.ValueConnectives`): the deciding operand,
then exactly the selected arm's events. Rule 10za hands it `F` itself, and the
switch then dispatches without a read of storage.

The model proves:

* `switch_is_its_temporary`: on every store, the direct switch and the
  temporary lowering select the same target and perform the same events, the
  controlling expression's events exactly once;
* `cond_switch_branches`: for `C ? A : B`, the lowered events are `C`'s, then
  exactly the selected arm's (rule 10z's selection, on this position);
* `dispatch_over_approximates`: the CFG's dispatch successors (every case
  entry, and the continuation when there is no `default`) contain the target
  C selects, so no case is pruned by value;
* `the_decision_fails_closed` and `older_route_first`: the rule admits only
  when every older switch route refused and rule 10z's region reading, every
  deciding operand and every edge decided.

## What this is not

A model of Clang or of the CFG builder. The Rust decision (`admits`) is bound
to the `decision-vectors/1` rows of
`tests/vectors/switch_conditional.vectors.json`
(`QCore.Vectors.SwitchConditionalVectors`); faithful extraction is trust
boundary 28, and the Lean-to-Rust correspondence is maintained by review.
-/

namespace QCore.SwitchConditional

open QCore.ElaborationCore
open QCore.ValueConnectives

/-! ## Case selection -/

/-- A switch's case labels, in order, and whether it has a `default`. -/
structure Cases where
  labels : List Int
  hasDefault : Bool
  deriving Repr

/-- Where control goes: the `i`-th case entry, the `default`, or past the
switch. -/
inductive Target where
  | case (i : Nat)
  | dflt
  | past
  deriving DecidableEq, Repr

/-- The position of the first label equal to `v`. -/
def firstIndex : List Int → Int → Option Nat
  | [], _ => none
  | x :: xs, v => if x = v then some 0 else (firstIndex xs v).map (· + 1)

/-- C's selection on a controlling value (C11 6.8.4.2p5). -/
def select (cs : Cases) (v : Int) : Target :=
  match firstIndex cs.labels v with
  | some i => .case i
  | none => if cs.hasDefault then .dflt else .past

/-! ## The two lowerings -/

/-- `switch (F) S`: `F`'s events, then the selected target. -/
def direct (cs : Cases) (f : VExpr) (s : Store) : Target × List CEv :=
  let (v, t) := exec f s
  (select cs v, t)

/-- `T t = F; switch (t) S` for a fresh `t`: the initializer's events (the
store and the read of `t` reach no tracked place, so they are no event of the
trace), then the selection on the stored value. -/
def temporary (cs : Cases) (f : VExpr) (s : Store) : Target × List CEv :=
  let stored := exec f s
  (select cs stored.1, stored.2)

/-- The direct switch is its temporary: the same target and the same events,
the controlling expression's exactly once. -/
theorem switch_is_its_temporary (cs : Cases) (f : VExpr) (s : Store) :
    direct cs f s = temporary cs f s ∧ (direct cs f s).2 = (exec f s).2 := by
  exact ⟨rfl, rfl⟩

/-- For `C ? A : B`: the lowered events are `C`'s, then exactly the selected
arm's (rule 10z's selection), and the target is the selected arm's value's. -/
theorem cond_switch_branches (cs : Cases) (c a b : VExpr) (s : Store) :
    temporary cs (.cond c a b) s =
      if (exec c s).1 ≠ 0 then
        (select cs (exec a (run (exec c s).2 s)).1,
          (exec c s).2 ++ (exec a (run (exec c s).2 s)).2)
      else
        (select cs (exec b (run (exec c s).2 s)).1,
          (exec c s).2 ++ (exec b (run (exec c s).2 s)).2) := by
  by_cases h : (exec c s).1 = 0
  · simp [temporary, cond_no c a b s h, h]
  · simp [temporary, cond_yes c a b s h, h]

/-- A controlling expression whose events are reads only leaves the store as
it found it (`QCore.ValueConnectives.run_reads`), so the dispatch after it
sees the store the switch started in. -/
theorem reads_only_control_keeps_store (f : VExpr) (s : Store)
    (h : readsOnly (exec f s).2) : run (exec f s).2 s = s :=
  run_reads _ h s

/-! ## The dispatch -/

/-- The CFG's dispatch successors: every case entry, and past the switch when
there is no `default` (the `default`, when present, is a case entry). -/
def successors (cs : Cases) : List Target :=
  (List.range cs.labels.length).map Target.case ++
    (if cs.hasDefault then [.dflt] else [.past])

theorem firstIndex_lt {l : List Int} {v : Int} {i : Nat} (h : firstIndex l v = some i) :
    i < l.length := by
  induction l generalizing i with
  | nil => simp [firstIndex] at h
  | cons x xs ih =>
      by_cases hx : x = v
      · simp [firstIndex, hx] at h
        subst h
        simp
      · simp only [firstIndex, hx, ite_false] at h
        cases hj : firstIndex xs v with
        | none => simp [hj] at h
        | some j =>
            simp [hj] at h
            have := ih hj
            simp
            omega

/-- Every target C can select is a successor of the dispatch: the lowering
prunes no case by value. -/
theorem dispatch_over_approximates (cs : Cases) (v : Int) :
    select cs v ∈ successors cs := by
  unfold select successors
  cases h : firstIndex cs.labels v with
  | some i =>
      simp [firstIndex_lt h]
  | none =>
      cases cs.hasDefault <;> simp

/-! ## The decision -/

/-- Rule 10za's decision on the Rust's terms (`switch_conditional::admits`):
every older switch route refused, rule 10z read the regions, and every
deciding operand and every edge decided. -/
def admits (olderRefused regionsRead decidingDecided edgesDecided : Bool) : Bool :=
  olderRefused && regionsRead && decidingDecided && edgesDecided

/-- The decision fails closed: it admits only when every premise holds. -/
theorem the_decision_fails_closed (o r d e : Bool) (h : admits o r d e = true) :
    o = true ∧ r = true ∧ d = true ∧ e = true := by
  cases o <;> cases r <;> cases d <;> cases e <;> simp [admits] at h ⊢

/-- An older switch route that decided is never displaced (hard invariant 3). -/
theorem older_route_first (r d e : Bool) : admits false r d e = false := rfl

/-- A refused region reading, deciding operand or edge keeps the refusal. -/
theorem any_refusal_keeps_the_switch_refusal (o r d e : Bool)
    (h : r = false ∨ d = false ∨ e = false) : admits o r d e = false := by
  rcases h with h | h | h <;> subst h <;> cases o <;> simp [admits]

end QCore.SwitchConditional
