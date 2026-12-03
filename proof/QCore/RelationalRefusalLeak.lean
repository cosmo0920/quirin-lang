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

import QCore.RefusedHandOnCustody
import QCore.VerdictSemigroup

/-!
# RELATIONAL-REFUSAL-PROVISIONAL-LEAK (gateway rule 11r amended, (12); rule 12m amended)

Rule 11r's and rule 12m's `if` plans end a test they cannot decide as one
refusal node branching to both exits. The refused hand-on rule
(`QCore.RefusedHandOnCustody`, `legacy_refused_operands.rs`) marks what a
refused node hands on as carrying an unresolved effect, so no exit accuses it
of a leak; it reads the node's line's **condition** table when the refusal's
text names a condition and its **statement** table otherwise. These refusals
name none, and on a line holding only the test the statement table names
nothing, so the call's actuals stayed live past a call of unknown effect and
the row read provisional `Unsafe` (`CALL-BOUNDARY-ACCEPTANCE-HARNESS`).

The card marks the line of each such refused test (`Line.refusedTest`,
`LineHandOns::refused_test`), and a refused node on a marked line reads both
tables (`handed`, `handed_sites`).

## What is proved

* **No less than before**: every site the old reading handed on is still
  handed on (`reads_at_least_before`), so the rule withdraws at least what it
  did (`withdraws_at_least_before`) and an unmarked line reads exactly as
  before (`an_unmarked_line_is_unchanged`).
* **No leak on the refused edges**: a live site the refused test's condition
  hands on is not reported at any exit after it (`refused_edges_carry_no_leak`).
* **At least `Unknown`**: the refusal stays the row's leaf, so the row's
  verdict joins to at least `Unknown` and is never `Safe`
  (`a_refused_row_is_at_least_unknown`, `a_refused_row_is_never_safe`); a row
  whose only violation was such a leak is exactly `Unknown`
  (`the_harness_row_is_unknown`).
* **Elsewhere kept**: a site the test does not hand on keeps its report
  (`an_unhanded_site_keeps_its_report`), and a violation that does not rest
  on the call's effect stays in the row.
* **The defect**: under the old reading the same row is provisional `Unsafe`
  (`the_old_reading_accuses`).
* **Vectors**: `refusalVectors` are `REFUSAL_VECTORS` of
  `crates/qcore-c-gateway/tests/relational_postconditions.rs`
  (`a_refused_test_withholds_the_calls_custody_effect`) row for row, label
  for label, with the expected verdict and leaked sites
  (`refusal_vectors_hold`), and the probe's verdicts before the card
  (`refusal_vectors_before`).

## What this is not

A proof about the Rust (trust boundary 28), or that the line tables hold what
C hands on (the reader's extraction premise, `QCore.RefusedHandOnCustody`).
The withdrawal joins by union exactly as the rule's does for every refused
statement. Every remaining leak is a provisional candidate, never a validated
upstream defect.
-/

namespace QCore.RelationalRefusalLeak

open QCore.RefusedHandOnCustody (Site State apply reported a_refused_hand_on_is_withdrawn
  the_rule_only_withdraws)
open QCore.VerdictSemigroup (V fold every_link_is_below_the_fold)

/-! ## Which table a refused node reads -/

/-- One line's hand-on tables (`LineHandOns`). -/
structure Line where
  condition : Site → Bool
  statement : Site → Bool
  refusedTest : Bool

/-- The sites a refused node on `l` hands on (`handed_sites`). `names` is
    whether its text names a condition (`refuses_a_condition`). -/
def handed (names : Bool) (l : Line) (x : Site) : Bool :=
  if names then l.condition x
  else if l.refusedTest then l.condition x || l.statement x
  else l.statement x

/-- The reading before the card: no line was marked. -/
def handedBefore (names : Bool) (l : Line) (x : Site) : Bool :=
  if names then l.condition x else l.statement x

theorem reads_at_least_before (names : Bool) (l : Line) (x : Site)
    (h : handedBefore names l x = true) : handed names l x = true := by
  unfold handedBefore at h; unfold handed
  cases names <;> cases hr : l.refusedTest <;> simp_all

theorem an_unmarked_line_is_unchanged (names : Bool) (l : Line) (h : l.refusedTest = false) :
    handed names l = handedBefore names l := by
  funext x; unfold handed handedBefore; cases names <;> simp [h]

theorem a_refused_test_reads_its_condition (names : Bool) (l : Line) (x : Site)
    (marked : l.refusedTest = true) (hx : l.condition x = true) : handed names l x = true := by
  unfold handed; cases names <;> simp [marked, hx]

/-! ## The refused edges -/

/-- No exit after a refused test on a marked line reports a leak of a site its
    condition handed on. -/
theorem refused_edges_carry_no_leak (names : Bool) (l : Line) (s : State) (x : Site)
    (marked : l.refusedTest = true) (hx : l.condition x = true) :
    reported (apply true (handed names l) s) x = false :=
  a_refused_hand_on_is_withdrawn _ s x (a_refused_test_reads_its_condition names l x marked hx)

/-- The card withdraws at least what the old reading withdrew. -/
theorem withdraws_at_least_before (names : Bool) (l : Line) (s : State) (x : Site)
    (h : reported (apply true (handed names l) s) x = true) :
    reported (apply true (handedBefore names l) s) x = true := by
  simp only [apply, ite_true, reported] at h ⊢
  cases hl : s.live x <;> cases hu : s.unresolved x <;> cases he : s.exempt x <;>
    cases hb : handedBefore names l x <;> simp_all
  have := reads_at_least_before names l x hb
  simp_all

/-- Precision: a site the test does not hand on keeps its report. -/
theorem an_unhanded_site_keeps_its_report (names : Bool) (l : Line) (s : State) (x : Site)
    (hx : handed names l x = false) :
    reported (apply true (handed names l) s) x = reported s x :=
  QCore.RefusedHandOnCustody.an_unhanded_site_keeps_its_report true _ s x hx

/-! ## The row -/

/-- A row's leaves: the refusal (if any), each reported leak, and each other
    violation (a second release, which does not rest on the call's effect). -/
structure Row where
  refused : Bool
  leaks : List Site
  others : Nat

def leafVerdicts (r : Row) : List V :=
  (if r.refused then [V.unknown] else []) ++ r.leaks.map (fun _ => V.provisionalUnsafe) ++
    List.replicate r.others V.provisionalUnsafe

def verdict (r : Row) : V := fold (leafVerdicts r)

theorem a_refused_row_is_at_least_unknown (r : Row) (h : r.refused = true) :
    V.unknown.rank ≤ (verdict r).rank := by
  apply every_link_is_below_the_fold
  simp [leafVerdicts, h]

theorem a_refused_row_is_never_safe (r : Row) (h : r.refused = true) : verdict r ≠ .safe := by
  intro hs
  have := a_refused_row_is_at_least_unknown r h
  rw [hs] at this
  simp [V.rank] at this

/-! ## One function: a refused test, then the exits -/

/-- An abstraction of one vector: the refused test's line (or none: the
    admitted reading), whether its text names a condition, the sites live at
    an exit reached through the refused node, the sites leaked on a path that
    never reaches it, and the other violations. -/
structure Shape where
  line : Option Line
  names : Bool
  live : List Site
  clean : List Site
  others : Nat

def exitState (live : List Site) : State :=
  ⟨fun x => live.contains x, fun _ => false, fun _ => false⟩

/-- The leaks reported under a reading of the tables. -/
def leaksWith (read : Bool → Line → Site → Bool) (sh : Shape) : List Site :=
  let through := match sh.line with
    | some l => sh.live.filter (fun x => reported (apply true (read sh.names l) (exitState sh.live)) x)
    | none => sh.live
  through ++ sh.clean

def rowWith (read : Bool → Line → Site → Bool) (sh : Shape) : Row :=
  ⟨sh.line.isSome, leaksWith read sh, sh.others⟩

def after (sh : Shape) : Row := rowWith handed sh
def before (sh : Shape) : Row := rowWith handedBefore sh

/-! ## The vectors (`REFUSAL_VECTORS`) -/

def p : Site := 0
def x : Site := 1

/-- The condition hands on `cs`, the statement `ss`; marked when the plan was
    a refused rule 11r or 12m test. -/
def line (cs ss : List Site) (marked : Bool) : Line :=
  ⟨fun y => cs.contains y, fun y => ss.contains y, marked⟩

/-- A refused test on its own line: `p` handed on by the condition, live on
    the edge that does not release it. -/
def refusedTest (live clean : List Site) (others : Nat := 0) : Shape :=
  ⟨some (line [p] [] true), false, live, clean, others⟩

/-- A statement refusal (rule 11r(2) or (10), the untested return). -/
def refusedStatement (live clean : List Site) : Shape :=
  ⟨some (line [] [p] false), false, live, clean, 0⟩

/-- `(label, shape, verdict, leaked sites, verdict before the card)`. -/
def refusalVectors : List (String × Shape × V × List Site × V) :=
  [ ("char-stored", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("unsigned-stored", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("bool-stored", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("unsigned-written", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("unsigned-release-on-error", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("spanning-stored", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("spanning-direct", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("spanning-direct-split-lines", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("double-release-after", refusedTest [] [] 1, .provisionalUnsafe, [], .provisionalUnsafe)
  , ("other-object-leaks", refusedTest [p, x] [], .provisionalUnsafe, [x], .provisionalUnsafe)
  , ("char-declared", refusedStatement [p] [], .unknown, [], .unknown)
  , ("reassigned", refusedStatement [p] [], .unknown, [], .unknown)
  , ("untested-return-beside-a-leak", refusedStatement [p] [p], .provisionalUnsafe, [p],
      .provisionalUnsafe)
  , ("untested-return", refusedStatement [p] [], .unknown, [], .unknown)
  , ("clean-path-rejoining-keeps-its-leak", refusedTest [p] [p], .provisionalUnsafe, [p],
      .provisionalUnsafe)
  , ("handoff-unsigned-char-stored", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("handoff-unsigned-char-kept-on-return", refusedTest [p] [], .unknown, [],
      .provisionalUnsafe)
  , ("handoff-int-stored", refusedTest [p] [], .unknown, [], .provisionalUnsafe)
  , ("handoff-own-type", ⟨none, false, [], [], 0⟩, .safe, [], .safe) ]

theorem refusal_vectors_hold :
    refusalVectors.all (fun (_, sh, v, leaks, _) =>
      verdict (after sh) == v && (after sh).leaks == leaks) = true := by
  decide

theorem refusal_vectors_before :
    refusalVectors.all (fun (_, sh, _, _, v) => verdict (before sh) == v) = true := by
  decide

theorem refusal_vector_count : refusalVectors.length = 19 := by decide

/-- The harness row (`object_unsigned`): `Unknown` with the refusal its only
    leaf. -/
theorem the_harness_row_is_unknown :
    verdict (after (refusedTest [p] [])) = .unknown ∧ (after (refusedTest [p] [])).leaks = [] := by
  decide

/-- The defect the card repairs: the old reading accused the same row. -/
theorem the_old_reading_accuses :
    verdict (before (refusedTest [p] [])) = .provisionalUnsafe ∧
      (before (refusedTest [p] [])).leaks = [p] := by
  decide

end QCore.RelationalRefusalLeak
