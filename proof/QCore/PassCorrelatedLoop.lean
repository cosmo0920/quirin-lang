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

import QCore.LoopSiteGenerations

/-!
# A counted loop's first-pass acquisition (card FQ-28, gateway rule 11aa)

The abstract rule implemented by `crates/qcore-c-gateway/src/pass_correlated_loop.rs`
(`guarded`, `uncorrelated`, `refuses`) and its route adapters
`legacy_pass_correlated_loop.rs` (the parser half) and
`legacy_loop_generations.rs` (`shift`, `refused_reacquisitions`).

Rule 11a (`QCore.LoopSiteGenerations`) shifts a site's generations when its
node runs again while the site is mentioned. The flow does not relate a test
on a loop counter to the pass: in
`for (pass = 0; pass < 2; pass++) { … if (pass == 0) safe = alloc(); }`
the abstract second pass re-acquires the site over a live earlier generation
that only a binding holds, `LoopSiteGenerations.decide` shifts without refusing, and the
overwritten binding reports the earlier generation leaking. In C the test is
true on the first pass only (`the_first_pass_test_runs_at_most_once`), so that
re-acquisition does not exist.

The rule does not follow the one object (that correlation is follow-up
LOOP-GENERATION-COUNTER-CORRELATION). It names the re-acquisition instead:
under the premises (`guarded`), a re-acquisition with a possibly-live earlier
generation that `LoopSiteGenerations.decide` does not already refuse is the refusal
`uncorrelated`, and rule 42 withdraws the earlier generation's leak under it.

## What this is not

A model of the token readers (the header, the test, the write reader, the
loop depth and site ranges of the parser) or of the flow's other state: those
are premises of the Rust code, reviewed, not proved (trust boundary 28). The
rule only adds refusals (`the_rule_only_adds_refusals`,
`an_unguarded_site_is_rule_11a`), and a refusal is never `Safe`
(`QCore.LoopSiteGenerations.a_refused_acquisition_is_never_safe`).
`QCore.Vectors.PassCorrelatedLoopVectors` binds the Rust decisions to these
definitions row by row (`tests/vectors/pass_correlated_loop.vectors.json`).
-/

namespace QCore.PassCorrelatedLoop

open QCore.LoopSiteGenerations (Step)

/-! ## The premises -/

/-- Every premise of one acquisition site: the header is `V = 0; V < N; V++`
with a literal `N ≤ 127`; `V` is frame-protected; the loop body never writes
`V`; the loop is inside no other loop; the body spells no `goto`, `setjmp`
family name, `volatile` or `asm`; the site is in the true arm of a
first-pass test of `V`; no loop lies between the counted loop and the site. -/
def guarded (header prot unwritten outermost bodyAdmits firstPassArm noInnerLoop : Bool) :
    Bool :=
  header && prot && unwritten && outermost && bodyAdmits && firstPassArm && noInnerLoop

theorem guarded_iff_every_premise (a b c d e f g : Bool) :
    guarded a b c d e f g = true ↔
      a = true ∧ b = true ∧ c = true ∧ d = true ∧ e = true ∧ f = true ∧ g = true := by
  simp [guarded, Bool.and_assoc]

/-! ## Why the premises bound the acquisition to one pass -/

/-- The passes of a counted loop `V = 0; V < n; V++` whose body never writes
`V`: pass `k` runs with `V = k`. The guarded arm runs on the passes whose `V`
is `0`. -/
def firstPassRuns (n : Nat) : List Nat := (List.range n).filter (fun k => k == 0)

theorem first_pass_runs_eq (n : Nat) :
    firstPassRuns n = if n = 0 then [] else [0] := by
  induction n with
  | zero => simp [firstPassRuns]
  | succ m ih =>
    unfold firstPassRuns at ih ⊢
    rw [List.range_succ, List.filter_append, ih]
    cases m with
    | zero => simp
    | succ m => simp

/-- The first-pass test is true on at most one pass of one execution of the
loop, so a site only its true arm produces runs at most once there. -/
theorem the_first_pass_test_runs_at_most_once (n : Nat) : (firstPassRuns n).length ≤ 1 := by
  rw [first_pass_runs_eq]
  split <;> simp

/-- With a literal bound `n ≤ 127`, every increment the loop runs (from a
`V < n`) stays at most `127`, representable in `signed char` and every wider
integer type: `V` never wraps back to `0`. -/
theorem the_increment_never_wraps (v n : Nat) (hn : n ≤ 127) (hv : v < n) : v + 1 ≤ 127 := by
  omega

/-! ## The decision -/

/-- A guarded re-acquisition with a possibly-live earlier generation (the
current one the node shifts to previous, `cLive`, or the previous one or the
older summary) that rule 11a's `decide` does not already refuse: reported as
rule 11aa's refusal. -/
def uncorrelated (present pLive pHeld pUnresolved oLive oHeld oUnresolved cLive g : Bool) :
    Bool :=
  g && present && (cLive || pLive || oLive) &&
    LoopSiteGenerations.decide present pLive pHeld pUnresolved oLive oHeld oUnresolved
      != .shiftRefused

/-- The re-acquisition is refused under rule 11a or rule 11aa. -/
def refuses (present pLive pHeld pUnresolved oLive oHeld oUnresolved cLive g : Bool) : Bool :=
  LoopSiteGenerations.decide present pLive pHeld pUnresolved oLive oHeld oUnresolved
      == .shiftRefused ||
    uncorrelated present pLive pHeld pUnresolved oLive oHeld oUnresolved cLive g

/-- Off the premises the rule is rule 11a's decision, unchanged. -/
theorem an_unguarded_site_is_rule_11a (p a b c d e f l : Bool) :
    refuses p a b c d e f l false =
      (LoopSiteGenerations.decide p a b c d e f == .shiftRefused) := by
  simp [refuses, uncorrelated]

/-- No rule-11a refusal is withdrawn: the rule only adds refusals. -/
theorem the_rule_only_adds_refusals (p a b c d e f l g : Bool)
    (h : LoopSiteGenerations.decide p a b c d e f = .shiftRefused) :
    refuses p a b c d e f l g = true := by
  simp [refuses, h]

/-- A first acquisition (the site not present) is never refused. -/
theorem a_fresh_acquisition_is_never_refused (a b c d e f l g : Bool) :
    refuses false a b c d e f l g = false := by
  simp [refuses, uncorrelated, LoopSiteGenerations.decide]

/-- No possibly-live generation (released on the first pass) is no refusal:
`if (pass == 0) { p = alloc(); free(p); }` keeps its verdict. -/
theorem a_released_earlier_generation_is_not_refused (b c e f g : Bool) :
    refuses true false b c false e f false g = false := by
  cases b <;> cases c <;> cases e <;> cases f <;> cases g <;>
    simp [refuses, uncorrelated, LoopSiteGenerations.decide]

/-- On the premises, a re-acquisition with a possibly-live earlier
generation is refused. -/
theorem a_guarded_live_reacquisition_is_refused (a b c d e f l : Bool)
    (h : (l || a || d) = true) : refuses true a b c d e f l true = true := by
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> cases l <;>
    simp_all [refuses, uncorrelated, LoopSiteGenerations.decide]

/-- The refusal, as a formula positive in every input. -/
theorem refuses_iff (a b c d e f l g : Bool) :
    refuses true a b c d e f l g = true ↔
      (((a || d) && (b || e)) || (a && f) || (d && c) || (g && (l || a || d))) = true := by
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> cases l <;>
    cases g <;> simp [refuses, uncorrelated, LoopSiteGenerations.decide]

/-- Monotone: more liveness, holders, unresolved effects or premises never
withdraw a refusal, so the settled state decides as every iterate did (the
premise rule 42 reads `refused_reacquisitions` under). -/
theorem the_refusal_is_monotone (a b c d e f l g a' b' c' d' e' f' l' g' : Bool)
    (ha : a = true → a' = true) (hb : b = true → b' = true) (hc : c = true → c' = true)
    (hd : d = true → d' = true) (he : e = true → e' = true) (hf : f = true → f' = true)
    (hl : l = true → l' = true) (hg : g = true → g' = true)
    (h : refuses true a b c d e f l g = true) : refuses true a' b' c' d' e' f' l' g' = true := by
  rw [refuses_iff] at h ⊢
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> cases l <;>
    cases g <;> simp_all

/-- The measured shape (`rd_kafka_sasl_safe_string`, the chained-assignment
scram fixture). At the abstract second pass the current generation is
possibly live and held only by bindings: rule 11a shifts without refusing, so
the overwritten bindings reported its leak; on the premises the
re-acquisition is rule 11aa's refusal. Off them nothing changes. -/
theorem the_scram_shape_is_refused :
    LoopSiteGenerations.decide true false false false false false false = .shift ∧
      uncorrelated true false false false false false false true true = true ∧
      refuses true false false false false false false true false = false := by
  decide

end QCore.PassCorrelatedLoop
