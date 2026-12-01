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
# The pin scanner visits every top-level site

Card **C-IDENTITY-SITES-AFTER-UNBALANCED-BODY** (contract spec §C06.2,
reviewed site identities). `crates/qcore-audit/src/c_identity.rs`
`scan_sites` walks one file's tokens; at a top-level spelling of a wanted
name followed by `(` it records a site and jumps ahead: past a balanced body
to its close, past a declaration to its terminator, and (since the card) past
the opening brace of a body that runs to the end of the file, or one token
past a parameter list that never closes. Before the card the last two jumped
to the end of the file, so no later site of the file was ever visited.

This is the model of that walk over positions `0 … n-1`: `top i` says that
position `i` is a top-level name followed by `(`, `wanted i` that its name is
wanted, and `jump i` where the walk resumes after a site at `i` (at least
`i + 1`, as the Rust `end.max(index + 1)` and `close + 1` give).

## What is proved

* **Every site is visited** (`the_walk_records_every_site`): when no position
  a jump passes over is itself top-level (the premise `jumpsSkipNoSite`: the
  interior of a balanced body, the declaration text before its terminator, the
  tokens of a run-to-end body after its opening brace are not at depth 0 in
  the Rust structure), the walk records exactly the top-level wanted
  positions, in order.
* **The sites of a name do not depend on the other names wanted**
  (`a_names_sites_do_not_depend_on_the_other_names`): under that premise, the
  sites recorded for name `x` are the same for any two wanted sets that both
  contain `x`.
* **The jump to the end loses sites** (`jumping_to_the_end_loses_a_later_site`):
  on a file with a site after a run-to-end body, the pre-card walk records only
  the first site; the premise fails for that jump, since the end of the file is
  past a top-level position.

## What this is not

Which positions are top-level is the Rust structure's per-conditional-group
depth (the ctags reading), a premise here: a site the scanner does not read as
top-level is not part of the identity (follow-up `W45-REVISION-SCANNER-LEXICAL`).
Each site's digest is not modelled; the card keeps every digest at least as
wide as before (a run-to-end body is still digested to the end of the file).
-/

namespace QCore.IdentitySiteScan

/-- The walk from position `i` over a file of `n` positions. -/
def walk (n : Nat) (site : Nat → Bool) (jump : Nat → Nat) (i : Nat) : List Nat :=
  if i < n then
    if site i then i :: walk n site jump (max (jump i) (i + 1))
    else walk n site jump (i + 1)
  else []
termination_by n - i
decreasing_by all_goals omega

/-- No position a jump passes over is a site. -/
def jumpsSkipNoSite (n : Nat) (site : Nat → Bool) (jump : Nat → Nat) : Prop :=
  ∀ i j, i < n → site i = true → i < j → j < jump i → site j = false

/-- Positions `a … n-1` that are sites, in order. -/
def sitesFrom (n : Nat) (site : Nat → Bool) (a : Nat) : List Nat :=
  (List.range' a (n - a)).filter site

theorem sitesFrom_step (n : Nat) (site : Nat → Bool) (a : Nat) (h : a < n) :
    sitesFrom n site a =
      (if site a then a :: sitesFrom n site (a + 1) else sitesFrom n site (a + 1)) := by
  unfold sitesFrom
  have hn : n - a = (n - (a + 1)) + 1 := by omega
  rw [hn, List.range'_succ, List.filter_cons]

theorem sitesFrom_past (n : Nat) (site : Nat → Bool) (a : Nat) (h : n ≤ a) :
    sitesFrom n site a = [] := by
  unfold sitesFrom
  have hn : n - a = 0 := by omega
  rw [hn]
  rfl

/-- Skipping positions that are not sites changes nothing. -/
theorem sitesFrom_skip (n : Nat) (site : Nat → Bool) :
    ∀ d a, (∀ j, a ≤ j → j < a + d → j < n → site j = false) →
      sitesFrom n site a = sitesFrom n site (a + d) := by
  intro d
  induction d with
  | zero => intro a _; rfl
  | succ d ih =>
    intro a hskip
    by_cases ha : a < n
    · have hfalse : site a = false := hskip a (Nat.le_refl a) (by omega) ha
      rw [sitesFrom_step n site a ha, hfalse]
      simp only [Bool.false_eq_true, ↓reduceIte]
      have := ih (a + 1) (fun j h1 h2 h3 => hskip j (by omega) (by omega) h3)
      rw [this]
      have : a + 1 + d = a + (d + 1) := by omega
      rw [this]
    · rw [sitesFrom_past n site a (by omega), sitesFrom_past n site (a + (d + 1)) (by omega)]

theorem walk_eq_sitesFrom (n : Nat) (site : Nat → Bool) (jump : Nat → Nat)
    (hskip : jumpsSkipNoSite n site jump) :
    ∀ k i, n - i = k → walk n site jump i = sitesFrom n site i := by
  intro k
  induction k using Nat.strongRecOn with
  | _ k ih =>
    intro i hk
    by_cases hi : i < n
    · rw [walk, sitesFrom_step n site i hi]
      simp only [hi, ↓reduceIte]
      by_cases hs : site i = true
      · simp only [hs, ↓reduceIte]
        congr 1
        have hrest := ih (n - max (jump i) (i + 1)) (by omega) (max (jump i) (i + 1)) rfl
        rw [hrest]
        have hd : max (jump i) (i + 1) = (i + 1) + (max (jump i) (i + 1) - (i + 1)) := by omega
        rw [hd]
        symm
        apply sitesFrom_skip
        intro j h1 h2 _
        exact hskip i j hi hs (by omega) (by omega)
      · have hf : site i = false := by simpa using hs
        simp only [hf, Bool.false_eq_true, ↓reduceIte]
        exact ih (n - (i + 1)) (by omega) (i + 1) rfl
    · rw [walk, sitesFrom_past n site i (by omega)]
      simp only [hi, ↓reduceIte]

/-- **Every site is visited**: the walk from the start records exactly the
sites, in order. -/
theorem the_walk_records_every_site (n : Nat) (site : Nat → Bool) (jump : Nat → Nat)
    (hskip : jumpsSkipNoSite n site jump) :
    walk n site jump 0 = (List.range n).filter site := by
  rw [walk_eq_sitesFrom n site jump hskip n 0 (by omega)]
  unfold sitesFrom
  rw [List.range_eq_range']
  rfl

/-- A site of the walk for wanted set `w`: top-level and wanted. -/
def siteOf (top : Nat → Bool) (w : Nat → Bool) (i : Nat) : Bool := top i && w i

/-- The premise stated of top-level positions implies it for every wanted
set: whatever is wanted, a jump never passes over a top-level position. -/
theorem skip_for_every_wanted_set (n : Nat) (top : Nat → Bool) (jump : Nat → Nat)
    (htop : ∀ i j, i < n → top i = true → i < j → j < jump i → top j = false)
    (w : Nat → Bool) : jumpsSkipNoSite n (siteOf top w) jump := by
  intro i j hi hs h1 h2
  have hti : top i = true := by
    unfold siteOf at hs
    cases h : top i <;> simp_all
  unfold siteOf
  rw [htop i j hi hti h1 h2]
  rfl

/-- **The sites of a name do not depend on the other names wanted.** -/
theorem a_names_sites_do_not_depend_on_the_other_names (n : Nat) (top : Nat → Bool)
    (name : Nat → Nat) (jump : Nat → Nat)
    (htop : ∀ i j, i < n → top i = true → i < j → j < jump i → top j = false)
    (w v : Nat → Bool) (x : Nat)
    (hw : ∀ i, name i = x → w i = true) (hv : ∀ i, name i = x → v i = true) :
    (walk n (siteOf top w) jump 0).filter (fun i => name i == x) =
      (walk n (siteOf top v) jump 0).filter (fun i => name i == x) := by
  rw [the_walk_records_every_site n _ jump (skip_for_every_wanted_set n top jump htop w),
    the_walk_records_every_site n _ jump (skip_for_every_wanted_set n top jump htop v),
    List.filter_filter, List.filter_filter]
  apply List.filter_congr
  intro i _
  unfold siteOf
  by_cases hx : name i = x
  · have hb : (name i == x) = true := beq_iff_eq.mpr hx
    simp [hb, hw i hx, hv i hx]
  · have hb : (name i == x) = false := beq_eq_false_iff_ne.mpr hx
    simp [hb]

/-- The pre-card walk on a three-position file: a site at 0 whose body runs
to the end (`jump 0 = 3`) and a later site at 2. -/
def preCardSite (i : Nat) : Bool := i == 0 || i == 2

/-- **The jump to the end loses sites**: the pre-card walk records only the
first site, and its jump passes over the later one. -/
theorem jumping_to_the_end_loses_a_later_site :
    walk 3 preCardSite (fun _ => 3) 0 = [0] ∧
      (List.range 3).filter preCardSite = [0, 2] ∧
      ¬ jumpsSkipNoSite 3 preCardSite (fun _ => 3) := by
  refine ⟨?_, by decide, ?_⟩
  · simp [walk, preCardSite]
  · intro h
    have := h 0 2 (by decide) (by decide) (by decide) (by decide)
    simp [preCardSite] at this

/-- The card's walk on the same file resumes inside the body (`jump 0 = 1`)
and records both sites. -/
theorem resuming_inside_the_body_keeps_the_later_site :
    walk 3 preCardSite (fun i => i + 1) 0 = [0, 2] := by
  simp [walk, preCardSite]

end QCore.IdentitySiteScan
