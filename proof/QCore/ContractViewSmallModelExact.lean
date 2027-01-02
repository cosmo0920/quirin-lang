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

namespace QCore.ContractViewSmallModelExact

/-! Card `CONTRACT-VIEW-SMALL-MODEL-UNPROVED`: exactness (soundness and
completeness / small-model property) of the view-entailment decision procedure
`qcore_contract::contract_views::entails`.

`qcore_contract::contract_views::entails` decides entailment over the equality
fragment (integer literals, ghost names, `==`, `!=`, `and`, `or`, `not`) by:
1. Dropping premises outside the fragment (sound, fail-closed);
2. Restricting premises to the cone of influence of the goal's names (sound,
   and exact whenever the unselected premises are jointly satisfiable);
3. Enumerating every assignment of each involved name over the finite domain
   `L ∪ {top + 1, ..., top + k}`, where `L` contains `0`, `1`, and every
   literal in the goal and selected premises, `top` bounds `L`, and `k` is at
   least the size of the largest connected component of directly compared names
   (`x == y`, `x != y`);
4. Failing closed (`unknown`) if the goal is outside the fragment, the fresh
   domain overflows, or `|dom|^|names| > MAX_ENUMERATED_ASSIGNMENTS`.

This module proves:
- Every non-name subterm evaluates into `L` (containing `0`, `1`, and its
  literals);
- Per-component domain compression preserves the truth value of every term in
  the fragment (and the exact integer value of every non-name term);
- **Small-model exactness**: semantic entailment over all integer environments
  `String → Int` holds if and only if it holds over the finite domain
  `smallDomain L top k`;
- **Enumerator exactness**: the computable finite-domain enumerator returns
  `true` if and only if semantic entailment over `Int` holds;
- **Cone-of-influence soundness and conditional completeness**: dropping
  premises is always sound, exact when unselected premises are jointly
  satisfiable, and fail-closed on unsatisfiable unrelated premises;
- **Load-bearing fresh-value bound**: fewer than `largest_group` fresh values
  is unsound on a 2-variable disequality instance;
- **Fail-closed budget/scope wrapper**: returning `.proved` implies semantic
  entailment over all premises, returning `.refuted` implies a genuine
  counterexample (when no premise was dropped), and exceeding the assignment
  budget always returns `.unknown`. -/

/-! ### 1. Equality fragment syntax and integer semantics -/

/-- AST of the equality fragment shared by `contract_views::Term` and
`contract_observation::evaluate_predicate`. -/
inductive Term where
  | lit (v : Int)
  | name (x : String)
  | not (t : Term)
  | eq (l r : Term)
  | neq (l r : Term)
  | and (l r : Term)
  | or (l r : Term)
  deriving Repr, DecidableEq

/-- Integer evaluation matching `Term::evaluate` in `contract_views.rs`:
comparisons and connectives yield `0` or `1`, and connectives treat nonzero as
true. -/
def eval (env : String → Int) : Term → Int
  | .lit v   => v
  | .name x  => env x
  | .not t   => if eval env t = 0 then 1 else 0
  | .eq l r  => if eval env l = eval env r then 1 else 0
  | .neq l r => if eval env l ≠ eval env r then 1 else 0
  | .and l r => if eval env l ≠ 0 ∧ eval env r ≠ 0 then 1 else 0
  | .or l r  => if eval env l ≠ 0 ∨ eval env r ≠ 0 then 1 else 0

/-- Truth predicate for a fragment term: nonzero. -/
def holds (env : String → Int) (t : Term) : Prop :=
  eval env t ≠ 0

instance (env : String → Int) (t : Term) : Decidable (holds env t) :=
  inferInstanceAs (Decidable (eval env t ≠ 0))

/-- Predicate identifying non-variable terms. -/
def Term.isName : Term → Bool
  | .name _ => true
  | _       => false

/-- Free ghost names appearing in a term (`Term::names`). -/
def Term.names : Term → List String
  | .lit _   => []
  | .name x  => [x]
  | .not t   => t.names
  | .eq l r  => l.names ++ r.names
  | .neq l r => l.names ++ r.names
  | .and l r => l.names ++ r.names
  | .or l r  => l.names ++ r.names

/-- Integer literals appearing in a term (`Term::literals`). -/
def Term.literals : Term → List Int
  | .lit v   => [v]
  | .name _  => []
  | .not t   => t.literals
  | .eq l r  => l.literals ++ r.literals
  | .neq l r => l.literals ++ r.literals
  | .and l r => l.literals ++ r.literals
  | .or l r  => l.literals ++ r.literals

/-- Pairs of ghost names compared directly via `==` or `!=`
(`Term::name_comparisons`). -/
def Term.nameComparisons : Term → List (String × String)
  | .lit _   => []
  | .name _  => []
  | .not t   => t.nameComparisons
  | .eq l r  =>
      (match l, r with
       | .name a, .name b => [(a, b)]
       | _, _ => []) ++ l.nameComparisons ++ r.nameComparisons
  | .neq l r =>
      (match l, r with
       | .name a, .name b => [(a, b)]
       | _, _ => []) ++ l.nameComparisons ++ r.nameComparisons
  | .and l r => l.nameComparisons ++ r.nameComparisons
  | .or l r  => l.nameComparisons ++ r.nameComparisons

/-- Semantic entailment over all unbounded integer environments. -/
def semEntails (premises : List Term) (goal : Term) : Prop :=
  ∀ env : String → Int, (∀ p ∈ premises, holds env p) → holds env goal

/-- Entailment restricted to assignments taking values in `dom` on `vars`. -/
def boundedEntails (dom : List Int) (vars : List String)
    (premises : List Term) (goal : Term) : Prop :=
  ∀ env : String → Int,
    (∀ x ∈ vars, env x ∈ dom) →
    (∀ p ∈ premises, holds env p) →
    holds env goal

/-- Evaluation depends only on the values assigned to `t.names`. -/
theorem eval_congr (t : Term) (env₁ env₂ : String → Int)
    (h : ∀ x ∈ t.names, env₁ x = env₂ x) :
    eval env₁ t = eval env₂ t := by
  induction t with
  | lit v => rfl
  | name x => exact h x (by simp [Term.names])
  | not t ih =>
      simp only [eval]
      rw [ih (fun x hx => h x hx)]
  | eq l r ihl ihr =>
      simp only [eval]
      rw [ihl (fun x hx => h x (by simp [Term.names, hx])),
          ihr (fun x hx => h x (by simp [Term.names, hx]))]
  | neq l r ihl ihr =>
      simp only [eval]
      rw [ihl (fun x hx => h x (by simp [Term.names, hx])),
          ihr (fun x hx => h x (by simp [Term.names, hx]))]
  | and l r ihl ihr =>
      simp only [eval]
      rw [ihl (fun x hx => h x (by simp [Term.names, hx])),
          ihr (fun x hx => h x (by simp [Term.names, hx]))]
  | or l r ihl ihr =>
      simp only [eval]
      rw [ihl (fun x hx => h x (by simp [Term.names, hx])),
          ihr (fun x hx => h x (by simp [Term.names, hx]))]

/-- Every non-name subterm evaluates into `L` whenever `0, 1 ∈ L` and `L`
contains all literals of the term. -/
theorem nonName_eval_mem_literals (t : Term) (L : List Int) (env : String → Int)
    (h0 : (0 : Int) ∈ L) (h1 : (1 : Int) ∈ L)
    (hlit : ∀ v ∈ t.literals, v ∈ L) (hnn : t.isName = false) :
    eval env t ∈ L := by
  cases t with
  | lit v => exact hlit v (by simp [Term.literals])
  | name x => simp [Term.isName] at hnn
  | not t =>
      simp only [eval]
      split <;> assumption
  | eq l r =>
      simp only [eval]
      split <;> assumption
  | neq l r =>
      simp only [eval]
      split <;> assumption
  | and l r =>
      simp only [eval]
      split <;> assumption
  | or l r =>
      simp only [eval]
      split <;> assumption

/-! ### 2. Preservation under literal-pinning, fresh, comparison-injective maps -/

/-- A map from `env` to `env'` that pins all literals in `L`, keeps values
outside `L` outside `L`, and preserves equality on directly compared name pairs
preserves the exact integer value of every non-name term and the truth
(nonzero-ness) of every term. -/
theorem eval_preserved_of_compression (t : Term) (L : List Int)
    (env env' : String → Int)
    (h0 : (0 : Int) ∈ L) (h1 : (1 : Int) ∈ L)
    (hlit : ∀ v ∈ t.literals, v ∈ L)
    (hpin : ∀ x ∈ t.names, env x ∈ L → env' x = env x)
    (hfresh : ∀ x ∈ t.names, env x ∉ L → env' x ∉ L)
    (hcmp : ∀ p ∈ t.nameComparisons, env p.1 = env p.2 ↔ env' p.1 = env' p.2) :
    (t.isName = false → eval env' t = eval env t) ∧
    (eval env' t ≠ 0 ↔ eval env t ≠ 0) := by
  induction t with
  | lit v =>
      exact ⟨fun _ => rfl, Iff.rfl⟩
  | name x =>
      refine ⟨fun h => by simp [Term.isName] at h, ?_⟩
      have hx : x ∈ (Term.name x).names := by simp [Term.names]
      by_cases hmem : env x ∈ L
      · simp [eval, hpin x hx hmem]
      · have hne1 : env x ≠ 0 := fun h => hmem (h ▸ h0)
        have hne2 : env' x ≠ 0 := fun h => hfresh x hx hmem (h ▸ h0)
        simp [eval, hne1, hne2]
  | not t ih =>
      have ⟨_, hnz⟩ := ih hlit hpin hfresh hcmp
      have heq : eval env' (.not t) = eval env (.not t) := by
        simp only [eval]
        by_cases ht : eval env t = 0
        · have ht' : eval env' t = 0 := by
            by_cases h' : eval env' t = 0
            · exact h'
            · exact absurd ht (hnz.mp h')
          simp [ht, ht']
        · have ht' : eval env' t ≠ 0 := hnz.mpr ht
          simp [ht, ht']
      exact ⟨fun _ => heq, by rw [heq]⟩
  | and l r ihl ihr =>
      have ⟨_, hnzl⟩ := ihl
        (fun v hv => hlit v (by simp [Term.literals, hv]))
        (fun x hx => hpin x (by simp [Term.names, hx]))
        (fun x hx => hfresh x (by simp [Term.names, hx]))
        (fun p hp => hcmp p (by simp [Term.nameComparisons, hp]))
      have ⟨_, hnzr⟩ := ihr
        (fun v hv => hlit v (by simp [Term.literals, hv]))
        (fun x hx => hpin x (by simp [Term.names, hx]))
        (fun x hx => hfresh x (by simp [Term.names, hx]))
        (fun p hp => hcmp p (by simp [Term.nameComparisons, hp]))
      have heq : eval env' (.and l r) = eval env (.and l r) := by
        simp only [eval, hnzl, hnzr]
      exact ⟨fun _ => heq, by rw [heq]⟩
  | or l r ihl ihr =>
      have ⟨_, hnzl⟩ := ihl
        (fun v hv => hlit v (by simp [Term.literals, hv]))
        (fun x hx => hpin x (by simp [Term.names, hx]))
        (fun x hx => hfresh x (by simp [Term.names, hx]))
        (fun p hp => hcmp p (by simp [Term.nameComparisons, hp]))
      have ⟨_, hnzr⟩ := ihr
        (fun v hv => hlit v (by simp [Term.literals, hv]))
        (fun x hx => hpin x (by simp [Term.names, hx]))
        (fun x hx => hfresh x (by simp [Term.names, hx]))
        (fun p hp => hcmp p (by simp [Term.nameComparisons, hp]))
      have heq : eval env' (.or l r) = eval env (.or l r) := by
        simp only [eval, hnzl, hnzr]
      exact ⟨fun _ => heq, by rw [heq]⟩
  | eq l r ihl ihr =>
      have hlitL : ∀ v ∈ l.literals, v ∈ L := fun v hv => hlit v (by simp [Term.literals, hv])
      have hlitR : ∀ v ∈ r.literals, v ∈ L := fun v hv => hlit v (by simp [Term.literals, hv])
      have ⟨heql, _⟩ := ihl hlitL
        (fun x hx => hpin x (by simp [Term.names, hx]))
        (fun x hx => hfresh x (by simp [Term.names, hx]))
        (fun p hp => hcmp p (by simp [Term.nameComparisons, hp]))
      have ⟨heqr, _⟩ := ihr hlitR
        (fun x hx => hpin x (by simp [Term.names, hx]))
        (fun x hx => hfresh x (by simp [Term.names, hx]))
        (fun p hp => hcmp p (by simp [Term.nameComparisons, hp]))
      have hiff : eval env' l = eval env' r ↔ eval env l = eval env r := by
        cases hl : l.isName <;> cases hr : r.isName
        · rw [heql hl, heqr hr]
        · cases r with
          | name y =>
              have hy : y ∈ (Term.eq l (.name y)).names := by simp [Term.names]
              have hvL : eval env l ∈ L := nonName_eval_mem_literals l L env h0 h1 hlitL hl
              rw [heql hl]
              by_cases hmem : env y ∈ L
              · simp [eval, hpin y hy hmem]
              · have hne1 : eval env l ≠ env y := fun h => hmem (h ▸ hvL)
                have hne2 : eval env l ≠ env' y := fun h => hfresh y hy hmem (h ▸ hvL)
                simp [eval, hne1, hne2]
          | _ => simp [Term.isName] at hr
        · cases l with
          | name x =>
              have hx : x ∈ (Term.eq (.name x) r).names := by simp [Term.names]
              have hvL : eval env r ∈ L := nonName_eval_mem_literals r L env h0 h1 hlitR hr
              rw [heqr hr]
              by_cases hmem : env x ∈ L
              · simp [eval, hpin x hx hmem]
              · have hne1 : env x ≠ eval env r := fun h => hmem (h.symm ▸ hvL)
                have hne2 : env' x ≠ eval env r := fun h => hfresh x hx hmem (h.symm ▸ hvL)
                simp [eval, hne1, hne2]
          | _ => simp [Term.isName] at hl
        · cases l with
          | name x =>
              cases r with
              | name y =>
                  have hpair : (x, y) ∈ (Term.eq (.name x) (.name y)).nameComparisons := by
                    simp [Term.nameComparisons]
                  exact (hcmp (x, y) hpair).symm
              | _ => simp [Term.isName] at hr
          | _ => simp [Term.isName] at hl
      have heq : eval env' (.eq l r) = eval env (.eq l r) := by
        simp only [eval, hiff]
      exact ⟨fun _ => heq, by rw [heq]⟩
  | neq l r ihl ihr =>
      have hlitL : ∀ v ∈ l.literals, v ∈ L := fun v hv => hlit v (by simp [Term.literals, hv])
      have hlitR : ∀ v ∈ r.literals, v ∈ L := fun v hv => hlit v (by simp [Term.literals, hv])
      have ⟨heql, _⟩ := ihl hlitL
        (fun x hx => hpin x (by simp [Term.names, hx]))
        (fun x hx => hfresh x (by simp [Term.names, hx]))
        (fun p hp => hcmp p (by simp [Term.nameComparisons, hp]))
      have ⟨heqr, _⟩ := ihr hlitR
        (fun x hx => hpin x (by simp [Term.names, hx]))
        (fun x hx => hfresh x (by simp [Term.names, hx]))
        (fun p hp => hcmp p (by simp [Term.nameComparisons, hp]))
      have hiff : eval env' l = eval env' r ↔ eval env l = eval env r := by
        cases hl : l.isName <;> cases hr : r.isName
        · rw [heql hl, heqr hr]
        · cases r with
          | name y =>
              have hy : y ∈ (Term.neq l (.name y)).names := by simp [Term.names]
              have hvL : eval env l ∈ L := nonName_eval_mem_literals l L env h0 h1 hlitL hl
              rw [heql hl]
              by_cases hmem : env y ∈ L
              · simp [eval, hpin y hy hmem]
              · have hne1 : eval env l ≠ env y := fun h => hmem (h ▸ hvL)
                have hne2 : eval env l ≠ env' y := fun h => hfresh y hy hmem (h ▸ hvL)
                simp [eval, hne1, hne2]
          | _ => simp [Term.isName] at hr
        · cases l with
          | name x =>
              have hx : x ∈ (Term.neq (.name x) r).names := by simp [Term.names]
              have hvL : eval env r ∈ L := nonName_eval_mem_literals r L env h0 h1 hlitR hr
              rw [heqr hr]
              by_cases hmem : env x ∈ L
              · simp [eval, hpin x hx hmem]
              · have hne1 : env x ≠ eval env r := fun h => hmem (h.symm ▸ hvL)
                have hne2 : env' x ≠ eval env r := fun h => hfresh x hx hmem (h.symm ▸ hvL)
                simp [eval, hne1, hne2]
          | _ => simp [Term.isName] at hl
        · cases l with
          | name x =>
              cases r with
              | name y =>
                  have hpair : (x, y) ∈ (Term.neq (.name x) (.name y)).nameComparisons := by
                    simp [Term.nameComparisons]
                  exact (hcmp (x, y) hpair).symm
              | _ => simp [Term.isName] at hr
          | _ => simp [Term.isName] at hl
      have heq : eval env' (.neq l r) = eval env (.neq l r) := by
        simp only [eval, ne_eq, hiff]
      exact ⟨fun _ => heq, by rw [heq]⟩

/-! ### 3. Per-component finite domain and small-model construction -/

/-- The finite domain constructed by `contract_views::entails`: pinned literals
`L` (containing `0`, `1`, and all term literals) plus `k` fresh values
`top + 1, ..., top + k` strictly above every element of `L`. -/
def freshValues (top : Int) (k : Nat) : List Int :=
  (List.range k).map (fun i => top + 1 + Int.ofNat i)

def smallDomain (L : List Int) (top : Int) (k : Nat) : List Int :=
  L ++ freshValues top k

/-- The variables in `allVars` belonging to component `c`. -/
def componentVars (allVars : List String) (comp : String → Nat) (c : Nat) : List String :=
  allVars.filter (fun v => comp v == c)

/-- Constructive per-component environment compression:
values in `L` are fixed; values outside `L` are mapped injectively within each
comparison component to `top + 1 + idx` using the first occurrence of that
value in the component's variable list. -/
def compressEnv (allVars : List String) (L : List Int) (top : Int)
    (comp : String → Nat) (env : String → Int) (x : String) : Int :=
  if env x ∈ L then
    env x
  else
    let grp := componentVars allVars comp (comp x)
    let idx := grp.findIdx (fun v => decide (env v = env x))
    top + 1 + Int.ofNat idx

private theorem findIdx_lt_of_mem {α : Type} (l : List α) (p : α → Bool)
    (x : α) (hx : x ∈ l) (hpx : p x = true) :
    l.findIdx p < l.length := by
  induction l with
  | nil => simp at hx
  | cons a as ih =>
      by_cases hpa : p a = true
      · simp [List.findIdx_cons, hpa]
      · have hidx : (a :: as).findIdx p = as.findIdx p + 1 := by simp [List.findIdx_cons, hpa]
        rw [hidx, List.length_cons]
        rcases List.mem_cons.mp hx with rfl | hmem
        · exact absurd hpx hpa
        · have := ih hmem
          omega

private theorem getElem_findIdx_eq_true {α : Type} (l : List α) (p : α → Bool)
    (h : l.findIdx p < l.length) :
    p (l[l.findIdx p]'h) = true := by
  induction l with
  | nil => simp at h
  | cons a as ih =>
      by_cases hpa : p a = true
      · have hidx : (a :: as).findIdx p = 0 := by simp [List.findIdx_cons, hpa]
        simp [hidx, hpa]
      · have hidx : (a :: as).findIdx p = as.findIdx p + 1 := by simp [List.findIdx_cons, hpa]
        have hlt : as.findIdx p < as.length := by
          simp only [hidx, List.length_cons] at h
          omega
        have := ih hlt
        simpa [hidx] using this

theorem compressEnv_mem_domain (allVars : List String) (L : List Int) (top : Int)
    (k : Nat) (comp : String → Nat) (env : String → Int) (x : String)
    (hx : x ∈ allVars)
    (hk : (componentVars allVars comp (comp x)).length ≤ k) :
    compressEnv allVars L top comp env x ∈ smallDomain L top k := by
  unfold compressEnv smallDomain freshValues
  by_cases hmem : env x ∈ L
  · simp [hmem]
  · simp only [hmem, ↓reduceIte]
    apply List.mem_append_right
    apply List.mem_map.mpr
    let grp := componentVars allVars comp (comp x)
    let idx := grp.findIdx (fun v => decide (env v = env x))
    have hxGrp : x ∈ grp := List.mem_filter.mpr ⟨hx, by simp⟩
    have hlt : idx < grp.length :=
      findIdx_lt_of_mem grp (fun v => decide (env v = env x)) x hxGrp (by simp)
    exact ⟨idx, List.mem_range.mpr (Nat.lt_of_lt_of_le hlt hk), rfl⟩

theorem compressEnv_eq_of_mem (allVars : List String) (L : List Int) (top : Int)
    (comp : String → Nat) (env : String → Int) (x : String)
    (hmem : env x ∈ L) :
    compressEnv allVars L top comp env x = env x := by
  simp [compressEnv, hmem]

theorem compressEnv_not_mem_of_not_mem (allVars : List String) (L : List Int) (top : Int)
    (comp : String → Nat) (env : String → Int) (x : String)
    (htop : ∀ v ∈ L, v ≤ top) (hnot : env x ∉ L) :
    compressEnv allVars L top comp env x ∉ L := by
  simp only [compressEnv, hnot, ↓reduceIte]
  intro hmem
  have hle := htop _ hmem
  have hnn : (0 : Int) ≤ Int.ofNat ((componentVars allVars comp (comp x)).findIdx (fun v => decide (env v = env x))) :=
    Int.natCast_nonneg _
  omega

theorem compressEnv_eq_iff (allVars : List String) (L : List Int) (top : Int)
    (comp : String → Nat) (env : String → Int) (a b : String)
    (ha : a ∈ allVars) (_hb : b ∈ allVars) (hcomp : comp a = comp b)
    (htop : ∀ v ∈ L, v ≤ top) :
    env a = env b ↔
    compressEnv allVars L top comp env a = compressEnv allVars L top comp env b := by
  by_cases hma : env a ∈ L <;> by_cases hmb : env b ∈ L
  · simp [compressEnv, hma, hmb]
  · constructor
    · intro heq; exact absurd (heq ▸ hma) hmb
    · intro heq
      have hna := compressEnv_not_mem_of_not_mem allVars L top comp env b htop hmb
      rw [← heq, compressEnv_eq_of_mem allVars L top comp env a hma] at hna
      exact absurd hma hna
  · constructor
    · intro heq; exact absurd (heq.symm ▸ hmb) hma
    · intro heq
      have hnb := compressEnv_not_mem_of_not_mem allVars L top comp env a htop hma
      rw [heq, compressEnv_eq_of_mem allVars L top comp env b hmb] at hnb
      exact absurd hmb hnb
  · simp only [compressEnv, hma, hmb, ↓reduceIte, hcomp]
    let grp := componentVars allVars comp (comp b)
    constructor
    · intro heq
      simp [heq]
    · intro heq
      have hidx : grp.findIdx (fun v => decide (env v = env a)) =
                  grp.findIdx (fun v => decide (env v = env b)) := by
        have hnat : Int.ofNat (grp.findIdx (fun v => decide (env v = env a))) =
                    Int.ofNat (grp.findIdx (fun v => decide (env v = env b))) := by
          dsimp only [grp] at heq ⊢
          omega
        exact Int.ofNat.inj hnat
      have haGrp : a ∈ grp := List.mem_filter.mpr ⟨ha, by simp [hcomp]⟩
      have hltA : grp.findIdx (fun v => decide (env v = env a)) < grp.length :=
        findIdx_lt_of_mem grp (fun v => decide (env v = env a)) a haGrp (by simp)
      have hltB : grp.findIdx (fun v => decide (env v = env b)) < grp.length :=
        hidx ▸ hltA
      have hA := getElem_findIdx_eq_true grp (fun v => decide (env v = env a)) hltA
      have hB := getElem_findIdx_eq_true grp (fun v => decide (env v = env b)) hltB
      have hEqA : env (grp[grp.findIdx (fun v => decide (env v = env a))]'hltA) = env a :=
        of_decide_eq_true hA
      have hEqB : env (grp[grp.findIdx (fun v => decide (env v = env b))]'hltB) = env b :=
        of_decide_eq_true hB
      have hElemEq :
          grp[grp.findIdx (fun v => decide (env v = env a))]'hltA =
          grp[grp.findIdx (fun v => decide (env v = env b))]'hltB := by
        congr 1
      rw [← hEqA, hElemEq, hEqB]

/-! ### 4. Small-model exactness (soundness + completeness) -/

/-- Well-formedness of a finite small-model setup `(allVars, L, top, comp, k)`
for a list of terms `ts` (matching the setup in `contract_views::entails`). -/
structure SmallModelSetup (ts : List Term) where
  allVars : List String
  L : List Int
  top : Int
  comp : String → Nat
  k : Nat
  zero_mem : (0 : Int) ∈ L
  one_mem : (1 : Int) ∈ L
  top_ge : ∀ v ∈ L, v ≤ top
  names_sub : ∀ t ∈ ts, ∀ x ∈ t.names, x ∈ allVars
  lits_sub : ∀ t ∈ ts, ∀ v ∈ t.literals, v ∈ L
  comp_respects : ∀ t ∈ ts, ∀ p ∈ t.nameComparisons, comp p.1 = comp p.2
  comp_bounded : ∀ c, (componentVars allVars comp c).length ≤ k

/-- Every name appearing in a direct comparison pair is a name of the term. -/
theorem nameComparisons_mem_names (t : Term) (p : String × String)
    (hp : p ∈ t.nameComparisons) :
    p.1 ∈ t.names ∧ p.2 ∈ t.names := by
  induction t with
  | lit _ | name _ => simp [Term.nameComparisons] at hp
  | not u ih => exact ih hp
  | and l r ihl ihr | or l r ihl ihr =>
      simp only [Term.nameComparisons, List.mem_append] at hp
      rcases hp with h1 | h2
      · have ⟨a, b⟩ := ihl h1; exact ⟨by simp [Term.names, a], by simp [Term.names, b]⟩
      · have ⟨a, b⟩ := ihr h2; exact ⟨by simp [Term.names, a], by simp [Term.names, b]⟩
  | eq l r ihl ihr | neq l r ihl ihr =>
      simp only [Term.nameComparisons, List.mem_append] at hp
      rcases hp with (h0 | h1) | h2
      · cases l <;> cases r <;> simp at h0
        rcases h0 with ⟨rfl, rfl⟩
        exact ⟨by simp [Term.names], by simp [Term.names]⟩
      · have ⟨a, b⟩ := ihl h1; exact ⟨by simp [Term.names, a], by simp [Term.names, b]⟩
      · have ⟨a, b⟩ := ihr h2; exact ⟨by simp [Term.names, a], by simp [Term.names, b]⟩

/-- **Small-model preservation**: compressing any integer environment into
`smallDomain` preserves the truth of every term in `ts`. -/
theorem smallModel_preserves_holds {ts : List Term} (s : SmallModelSetup ts)
    (env : String → Int) (t : Term) (ht : t ∈ ts) :
    holds (compressEnv s.allVars s.L s.top s.comp env) t ↔ holds env t := by
  have h := eval_preserved_of_compression t s.L env
    (compressEnv s.allVars s.L s.top s.comp env)
    s.zero_mem s.one_mem (s.lits_sub t ht)
    (fun x _ hmem => compressEnv_eq_of_mem s.allVars s.L s.top s.comp env x hmem)
    (fun x _ hnot => compressEnv_not_mem_of_not_mem s.allVars s.L s.top s.comp env x s.top_ge hnot)
    (fun p hp =>
      have hpNames := nameComparisons_mem_names t p hp
      compressEnv_eq_iff s.allVars s.L s.top s.comp env p.1 p.2
        (s.names_sub t ht p.1 hpNames.1) (s.names_sub t ht p.2 hpNames.2)
        (s.comp_respects t ht p hp) s.top_ge)
  exact h.2

/-- **Small-model soundness**: if entailment holds on all assignments in
`smallDomain`, then it holds on all integer environments `String → Int`. -/
theorem smallModel_sound (premises : List Term) (goal : Term)
    (s : SmallModelSetup (goal :: premises)) :
    boundedEntails (smallDomain s.L s.top s.k) s.allVars premises goal →
    semEntails premises goal := by
  intro hbounded env hprem
  let env' := compressEnv s.allVars s.L s.top s.comp env
  have hdom : ∀ x ∈ s.allVars, env' x ∈ smallDomain s.L s.top s.k :=
    fun x hx => compressEnv_mem_domain s.allVars s.L s.top s.k s.comp env x hx (s.comp_bounded (s.comp x))
  have hprem' : ∀ p ∈ premises, holds env' p := by
    intro p hp
    exact (smallModel_preserves_holds s env p (List.mem_cons_of_mem goal hp)).mpr (hprem p hp)
  have hgoal' : holds env' goal := hbounded env' hdom hprem'
  exact (smallModel_preserves_holds s env goal (List.mem_cons_self ..)).mp hgoal'

/-- **Small-model completeness**: if entailment holds on all integer
environments, then it holds on the finite small-model domain. -/
theorem smallModel_complete (premises : List Term) (goal : Term)
    (s : SmallModelSetup (goal :: premises)) :
    semEntails premises goal →
    boundedEntails (smallDomain s.L s.top s.k) s.allVars premises goal :=
  fun hsem env _ hprem => hsem env hprem

/-- **Small-model exactness**: entailment over all integers is equivalent to
entailment over the finite small-model domain. -/
theorem smallModel_exact (premises : List Term) (goal : Term)
    (s : SmallModelSetup (goal :: premises)) :
    semEntails premises goal ↔
    boundedEntails (smallDomain s.L s.top s.k) s.allVars premises goal :=
  ⟨smallModel_complete premises goal s, smallModel_sound premises goal s⟩

/-! ### 5. Computable finite-domain enumerator and its exactness -/

/-- Recursive finite-domain enumerator (mirroring the odometer loop in
`contract_views::entails`). Returns `true` iff every assignment of `vars` over
`dom` satisfies `(∀ p ∈ premises, holds p) → holds goal`. -/
def checkAllAssignments (dom : List Int) (premises : List Term) (goal : Term) :
    List String → (String → Int) → Bool
  | [], env =>
      !(premises.all (fun p => decide (holds env p))) || decide (holds env goal)
  | x :: xs, env =>
      dom.all (fun v =>
        checkAllAssignments dom premises goal xs (fun y => if y = x then v else env y))

theorem checkAllAssignments_eq_true_iff (dom : List Int) (premises : List Term) (goal : Term) :
    ∀ (vars : List String) (base : String → Int),
      checkAllAssignments dom premises goal vars base = true ↔
      ∀ env : String → Int,
        (∀ x ∈ vars, env x ∈ dom) →
        (∀ x, x ∉ vars → env x = base x) →
        (∀ p ∈ premises, holds env p) →
        holds env goal
  | [], base => by
      simp only [checkAllAssignments]
      cases hAll : premises.all (fun p => decide (holds base p))
      · simp only [Bool.not_false, Bool.true_or, true_iff]
        intro env _ hbase hprem
        have heq : env = base := funext (fun x => hbase x (by simp))
        subst heq
        have ⟨p, hp, hnp⟩ := List.all_eq_false.mp hAll
        exact absurd (hprem p hp) (of_decide_eq_false (by simpa using hnp))
      · simp only [Bool.not_true, Bool.false_or, decide_eq_true_eq]
        constructor
        · intro hg env _ hbase _
          have heq : env = base := funext (fun x => hbase x (by simp))
          subst heq
          exact hg
        · intro h
          refine h base (by simp) (fun _ _ => rfl) ?_
          intro p hp
          exact of_decide_eq_true (List.all_eq_true.mp hAll p hp)
  | x :: xs, base => by
      simp only [checkAllAssignments, List.all_eq_true]
      constructor
      · intro h env hdom hbase hprem
        have hxDom : env x ∈ dom := hdom x (List.mem_cons_self ..)
        have ih := (checkAllAssignments_eq_true_iff dom premises goal xs
          (fun y => if y = x then env x else base y)).mp (h (env x) hxDom)
        refine ih env (fun y hy => hdom y (List.mem_cons_of_mem x hy)) ?_ hprem
        intro y hy
        by_cases hyx : y = x
        · simp [hyx]
        · simp [hyx, hbase y (by simp [hyx, hy])]
      · intro h v hv
        apply (checkAllAssignments_eq_true_iff dom premises goal xs
          (fun y => if y = x then v else base y)).mpr
        intro env hdom hbase hprem
        refine h env ?_ ?_ hprem
        · intro y hy
          rcases List.mem_cons.mp hy with hyx | hyxs
          · subst hyx
            by_cases hyIn : y ∈ xs
            · exact hdom y hyIn
            · rw [hbase y hyIn]; simpa using hv
          · exact hdom y hyxs
        · intro y hy
          have hyx : y ≠ x := fun h => hy (h ▸ List.mem_cons_self ..)
          have hyxs : y ∉ xs := fun h => hy (List.mem_cons_of_mem x h)
          simpa [hyx] using hbase y hyxs

/-- The computable enumerator decides `boundedEntails` exactly whenever all
names of `premises` and `goal` appear in `vars`. -/
theorem enumerator_decides_boundedEntails (dom : List Int) (vars : List String)
    (premises : List Term) (goal : Term)
    (hnames : ∀ t ∈ goal :: premises, ∀ x ∈ t.names, x ∈ vars) :
    checkAllAssignments dom premises goal vars (fun _ => 0) = true ↔
    boundedEntails dom vars premises goal := by
  rw [checkAllAssignments_eq_true_iff]
  constructor
  · intro h env hdom hprem
    let env' : String → Int := fun y => if y ∈ vars then env y else 0
    have hcongr : ∀ t ∈ goal :: premises, eval env' t = eval env t := by
      intro t ht
      apply eval_congr
      intro x hx
      simp [env', hnames t ht x hx]
    have hprem' : ∀ p ∈ premises, holds env' p := by
      intro p hp
      unfold holds
      rw [hcongr p (List.mem_cons_of_mem goal hp)]
      exact hprem p hp
    have hgoal' : holds env' goal := h env'
      (fun x hx => by simp [env', hx, hdom x hx])
      (fun x hx => by simp [env', hx])
      hprem'
    unfold holds at hgoal' ⊢
    rwa [hcongr goal (List.mem_cons_self ..)] at hgoal'
  · intro h env hdom _ hprem
    exact h env hdom hprem

/-- **End-to-end exactness of the decision procedure**: the computable
finite-domain enumerator over `smallDomain` returns `true` if and only if
`premises` semantically entail `goal` over all unbounded integers. -/
theorem decision_procedure_exact (premises : List Term) (goal : Term)
    (s : SmallModelSetup (goal :: premises)) :
    checkAllAssignments (smallDomain s.L s.top s.k) premises goal s.allVars (fun _ => 0) = true ↔
    semEntails premises goal := by
  rw [enumerator_decides_boundedEntails _ _ _ _ s.names_sub]
  exact (smallModel_exact premises goal s).symm

/-! ### 6. Cone of influence, dropped premises, and fail-closed budget wrapper -/

/-- Dropping premises (out-of-fragment or outside the cone of influence) is
always sound: entailment from a subset implies entailment from the full set. -/
theorem dropping_premises_sound (kept all : List Term) (goal : Term)
    (hsub : ∀ p ∈ kept, p ∈ all) :
    semEntails kept goal → semEntails all goal :=
  fun h env hall => h env (fun p hp => hall p (hsub p hp))

/-- Cone-of-influence restriction is **exact** when the unselected premises
share no variable names with `goal :: kept` and are jointly satisfiable. -/
theorem cone_of_influence_exact_of_sat (kept dropped : List Term) (goal : Term)
    (hdisj : ∀ p ∈ dropped, ∀ x ∈ p.names, ∀ t ∈ goal :: kept, x ∉ t.names)
    (hsat : ∃ envD : String → Int, ∀ p ∈ dropped, holds envD p) :
    semEntails kept goal ↔ semEntails (kept ++ dropped) goal := by
  constructor
  · exact dropping_premises_sound kept (kept ++ dropped) goal
      (fun p hp => List.mem_append_left dropped hp)
  · intro hall env hkept
    rcases hsat with ⟨envD, hD⟩
    let inCone : String → Bool := fun x =>
      (goal :: kept).any (fun t => t.names.contains x)
    let merged : String → Int := fun x => if inCone x then env x else envD x
    have hcone : ∀ t ∈ goal :: kept, eval merged t = eval env t := by
      intro t ht
      apply eval_congr
      intro x hx
      have hin : inCone x = true :=
        List.any_eq_true.mpr ⟨t, ht, List.contains_iff_mem.mpr hx⟩
      simp [merged, hin]
    have hdrop : ∀ p ∈ dropped, eval merged p = eval envD p := by
      intro p hp
      apply eval_congr
      intro x hx
      have hnot : inCone x = false := by
        cases h : inCone x
        · rfl
        · rcases List.any_eq_true.mp h with ⟨t, ht, hmem⟩
          exact absurd (List.contains_iff_mem.mp hmem) (hdisj p hp x hx t ht)
      simp [merged, hnot]
    have hmPrem : ∀ p ∈ kept ++ dropped, holds merged p := by
      intro p hp
      rcases List.mem_append.mp hp with hk | hd
      · unfold holds; rw [hcone p (List.mem_cons_of_mem goal hk)]; exact hkept p hk
      · unfold holds; rw [hdrop p hd]; exact hD p hd
    have hmGoal : holds merged goal := hall merged hmPrem
    unfold holds at hmGoal ⊢
    rwa [hcone goal (List.mem_cons_self ..)] at hmGoal

/-- Fail-closed negative control for cone-of-influence: when an unselected
premise on a disjoint variable `y` is unsatisfiable (`y == 0 ∧ y == 1`), full
entailment holds vacuously while restricted entailment is false. Dropping it
therefore fails closed rather than accepting vacuously. -/
theorem unsatisfiable_disjoint_premise_fails_closed :
    let kept : List Term := []
    let dropped : List Term := [.and (.eq (.name "y") (.lit 0)) (.eq (.name "y") (.lit 1))]
    let goal : Term := .eq (.name "x") (.lit 0)
    semEntails (kept ++ dropped) goal ∧ ¬ semEntails kept goal := by
  constructor
  · intro env hall
    have hcontra := hall (.and (.eq (.name "y") (.lit 0)) (.eq (.name "y") (.lit 1))) (by simp)
    simp only [holds, eval] at hcontra
    by_cases hy0 : env "y" = 0 <;> by_cases hy1 : env "y" = 1
    · omega
    · simp [hy1] at hcontra
    · simp [hy0] at hcontra
    · simp [hy0] at hcontra
  · intro h
    have h1 := h (fun _ => 1) (by simp)
    simp [holds, eval] at h1

/-- Load-bearing lower bound on fresh values: for two directly compared names
`x != y`, using only `k = 1` fresh value (`smallDomain [0, 1] 1 1 = [0, 1, 2]`)
is unsound (it vacuously accepts `lit 0`), whereas `k = 2`
(`smallDomain [0, 1] 1 2 = [0, 1, 2, 3]`) finds the counterexample `x = 2, y = 3`. -/
theorem fresh_value_count_is_load_bearing :
    let premises : List Term := [
      .neq (.name "x") (.lit 0),
      .neq (.name "x") (.lit 1),
      .neq (.name "y") (.lit 0),
      .neq (.name "y") (.lit 1),
      .neq (.name "x") (.name "y")
    ]
    let goal : Term := .lit 0
    checkAllAssignments (smallDomain [0, 1] 1 1) premises goal ["x", "y"] (fun _ => 0) = true ∧
    checkAllAssignments (smallDomain [0, 1] 1 2) premises goal ["x", "y"] (fun _ => 0) = false ∧
    ¬ semEntails premises goal := by
  refine ⟨by decide, by decide, ?_⟩
  intro hsem
  let env : String → Int := fun s => if s = "x" then 2 else 3
  have hgoal := hsem env (by
    intro p hp
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
    rcases hp with rfl | rfl | rfl | rfl | rfl <;> simp [holds, eval, env])
  simp [holds, eval] at hgoal

/-! ### 7. Fail-closed budgeted decision wrapper -/

/-- Outcome of the budgeted decision procedure (`contract_views::entails`).
`.unknown` represents every fail-closed refusal (out-of-fragment goal, domain
overflow, or assignment budget exceeded). -/
inductive DecisionOutcome where
  | proved
  | refuted
  | unknown
  deriving Repr, DecidableEq

/-- Budgeted decision procedure over a `SmallModelSetup`: returns `.unknown`
whenever `|dom|^|allVars| > maxAssignments`, and otherwise runs the exact
finite-domain enumerator. -/
def decideWithBudget (maxAssignments : Nat) (premises : List Term) (goal : Term)
    (s : SmallModelSetup (goal :: premises)) : DecisionOutcome :=
  let dom := smallDomain s.L s.top s.k
  if dom.length ^ s.allVars.length > maxAssignments then
    .unknown
  else if checkAllAssignments dom premises goal s.allVars (fun _ => 0) then
    .proved
  else
    .refuted

/-- Soundness of `.proved`, including when `premises` is a subset of `allPremises`
(after dropping out-of-fragment or out-of-cone premises). -/
theorem decideWithBudget_proved_sound (maxAssignments : Nat)
    (premises allPremises : List Term) (goal : Term)
    (s : SmallModelSetup (goal :: premises))
    (hsub : ∀ p ∈ premises, p ∈ allPremises)
    (h : decideWithBudget maxAssignments premises goal s = .proved) :
    semEntails allPremises goal := by
  dsimp only [decideWithBudget] at h
  split at h
  · cases h
  · split at h
    · rename_i hcheck
      exact dropping_premises_sound premises allPremises goal hsub
        ((decision_procedure_exact premises goal s).mp hcheck)
    · cases h

/-- Soundness of `.refuted`: when the enumerator refutes `premises |= goal`,
there is a genuine integer counterexample. -/
theorem decideWithBudget_refuted_sound (maxAssignments : Nat)
    (premises : List Term) (goal : Term)
    (s : SmallModelSetup (goal :: premises))
    (h : decideWithBudget maxAssignments premises goal s = .refuted) :
    ¬ semEntails premises goal := by
  dsimp only [decideWithBudget] at h
  split at h
  · cases h
  · split at h
    · cases h
    · rename_i hcheck
      intro hsem
      exact hcheck ((decision_procedure_exact premises goal s).mpr hsem)

/-- Fail-closed budget guard: exceeding `maxAssignments` always returns
`.unknown` (never `.proved`). -/
theorem decideWithBudget_fails_closed_over_budget (maxAssignments : Nat)
    (premises : List Term) (goal : Term)
    (s : SmallModelSetup (goal :: premises))
    (hover : (smallDomain s.L s.top s.k).length ^ s.allVars.length > maxAssignments) :
    decideWithBudget maxAssignments premises goal s = .unknown := by
  simp [decideWithBudget, hover]

end QCore.ContractViewSmallModelExact
