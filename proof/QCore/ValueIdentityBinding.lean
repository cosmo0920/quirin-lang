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
# Value-identity builtin declarations bound from a provider module

Card RSCM-VALUE-IDENTITY-BUILTINS: gateway condition, null-deref, custody-root,
member-release, list-length-bound and census readers consult one declared
value-identity binding (`qcore_contract::value_identity::bind`), read from
`quirin-provider-shared`'s `language/value_identity_builtins.qv`, rather than
restating `__builtin_expect` / `__builtin_expect_with_probability` name checks
across Rust modules.

A declaration is `(callee, result_is_argument, arity)`. The binding is total
or refused: no declaration, an out-of-range argument index
(`result_is_argument < 0` or `arity ≤ result_is_argument`), or a callee
declared twice refuses the whole binding, and a refused binding admits no
callee. The theorems: every bound entry is declared with `0 ≤ p < a`, and
every declaration of a successful binding is valid and bound; an out-of-range
declaration anywhere refuses; a refused binding admits nothing; and the shared
vectors (`BINDING_VECTORS`) hold.
-/

namespace QCore.ValueIdentityBinding

/-- `(callee, result_is_argument, arity)`. -/
abbrev Decl := String × Int × Int

/-- Bind the declarations after the entries already bound in `seen`. -/
def bindFrom (seen : List Decl) : List Decl → Except String (List Decl)
  | [] => .ok seen
  | (c, p, a) :: rest =>
      if p < 0 ∨ a ≤ p then .error "value-identity-range"
      else if seen.any (fun d => d.1 == c) then .error "value-identity-duplicate"
      else bindFrom (seen ++ [(c, p, a)]) rest

/-- The binding, total or refused. -/
def bind (ds : List Decl) : Except String (List Decl) :=
  if ds = [] then .error "value-identity-empty" else bindFrom [] ds

theorem bindFrom_ok : ∀ {ds seen out : List Decl},
    bindFrom seen ds = .ok out →
    (∀ d ∈ out, d ∈ seen ∨ (d ∈ ds ∧ 0 ≤ d.2.1 ∧ d.2.1 < d.2.2)) ∧
      (∀ d ∈ ds, 0 ≤ d.2.1 ∧ d.2.1 < d.2.2 ∧ d ∈ out) ∧
      (∀ d ∈ seen, d ∈ out)
  | [], seen, out, h => by
      simp only [bindFrom, Except.ok.injEq] at h
      subst h
      exact ⟨fun d hd => Or.inl hd, fun d hd => by simp at hd, fun d hd => hd⟩
  | (c, p, a) :: rest, seen, out, h => by
      simp only [bindFrom] at h
      split at h
      · cases h
      · split at h
        · cases h
        · rename_i hrange _
          have hp0 : 0 ≤ p := by omega
          have hpa : p < a := by omega
          obtain ⟨h1, h2, h3⟩ := bindFrom_ok h
          refine ⟨?_, ?_, ?_⟩
          · intro x hx
            rcases h1 x hx with hx | ⟨hx, hx0, hxa⟩
            · rcases List.mem_append.mp hx with hx | hx
              · exact Or.inl hx
              · right
                rw [List.mem_singleton.mp hx]
                exact ⟨List.mem_cons_self, hp0, hpa⟩
            · exact Or.inr ⟨List.mem_cons_of_mem _ hx, hx0, hxa⟩
          · intro d hd
            rcases List.mem_cons.mp hd with hd | hd
            · subst hd
              exact ⟨hp0, hpa, h3 (c, p, a) (List.mem_append_right _ (List.mem_singleton.mpr rfl))⟩
            · exact h2 d hd
          · intro x hx
            exact h3 x (List.mem_append_left _ hx)

theorem bindFrom_range : ∀ {ds seen : List Decl} {d : Decl},
    d ∈ ds → (d.2.1 < 0 ∨ d.2.2 ≤ d.2.1) → ∃ e, bindFrom seen ds = .error e
  | [], _, _, hd, _ => by simp at hd
  | (c, p, a) :: rest, seen, d, hd, hbad => by
      simp only [bindFrom]
      split
      · exact ⟨_, rfl⟩
      · split
        · exact ⟨_, rfl⟩
        · rename_i hok _
          rcases List.mem_cons.mp hd with hd | hd
          · subst hd
            exact (hok hbad).elim
          · exact bindFrom_range hd hbad

/-- A successful binding contains exactly the declared entries, each with
`0 ≤ result_is_argument < arity`. -/
theorem bind_ok {ds out : List Decl} (h : bind ds = .ok out) :
    (∀ d ∈ out, d ∈ ds ∧ 0 ≤ d.2.1 ∧ d.2.1 < d.2.2) ∧
      (∀ d ∈ ds, 0 ≤ d.2.1 ∧ d.2.1 < d.2.2 ∧ d ∈ out) := by
  unfold bind at h
  split at h
  · cases h
  · obtain ⟨h1, h2, _⟩ := bindFrom_ok h
    exact ⟨fun d hd => (h1 d hd).resolve_left (by simp), h2⟩

/-- No declaration refuses. -/
theorem bind_empty : bind [] = .error "value-identity-empty" := by
  simp [bind]

/-- An out-of-range declaration anywhere refuses the whole binding. -/
theorem out_of_range_refuses {ds : List Decl} {d : Decl} (hd : d ∈ ds)
    (hbad : d.2.1 < 0 ∨ d.2.2 ≤ d.2.1) : ∃ e, bind ds = .error e := by
  unfold bind
  split
  · exact ⟨_, rfl⟩
  · exact bindFrom_range hd hbad

/-- Look up the declared `result_is_argument` index for `c`, fail-closed. -/
def resultArg (ds : List Decl) (c : String) : Option Int :=
  match bind ds with
  | .ok out => (out.find? (fun d => d.1 == c)).map (fun d => d.2.1)
  | .error _ => none

/-- Whether `c` is declared as a 2-argument value-identity builtin whose
result is argument 0, fail-closed. -/
def twoArgFirstResult (ds : List Decl) (c : String) : Bool :=
  match bind ds with
  | .ok out =>
      match out.find? (fun d => d.1 == c) with
      | some (_, p, a) => p == 0 && a == 2
      | none => false
  | .error _ => false

theorem resultArg_is_declared {ds : List Decl} {c : String} {p : Int}
    (h : resultArg ds c = some p) :
    ∃ a, (c, p, a) ∈ ds ∧ 0 ≤ p ∧ p < a := by
  unfold resultArg at h
  split at h
  · rename_i out hb
    cases hfind : out.find? (fun d => d.1 == c) with
    | none => simp [hfind] at h
    | some d =>
        simp [hfind] at h
        have hmem : d ∈ out := List.mem_of_find?_eq_some hfind
        have hpred := List.find?_some hfind
        have hc : d.1 = c := by simpa using hpred
        obtain ⟨hds, hp0, hpa⟩ := (bind_ok hb).1 d hmem
        rcases d with ⟨c', p', a'⟩
        simp only at hc h hp0 hpa
        subst hc
        subst h
        exact ⟨a', hds, hp0, hpa⟩
  · cases h

theorem twoArgFirstResult_is_declared {ds : List Decl} {c : String}
    (h : twoArgFirstResult ds c = true) :
    (c, 0, 2) ∈ ds := by
  unfold twoArgFirstResult at h
  split at h
  · rename_i out hb
    cases hfind : out.find? (fun d => d.1 == c) with
    | none => simp [hfind] at h
    | some d =>
        rcases d with ⟨c', p', a'⟩
        simp [hfind] at h
        have hmem : (c', p', a') ∈ out := List.mem_of_find?_eq_some hfind
        have hpred := List.find?_some hfind
        have hc : c' = c := by simpa using hpred
        rcases h with ⟨hp, ha⟩
        subst hc
        subst hp
        subst ha
        exact ((bind_ok hb).1 (c', 0, 2) hmem).1
  · cases h

theorem refused_admits_nothing {ds : List Decl} {e : String}
    (h : bind ds = .error e) (c : String) :
    resultArg ds c = none ∧ twoArgFirstResult ds c = false := by
  simp [resultArg, twoArgFirstResult, h]

/-- The vector code: bound entries formatted as `callee:arg/arity` joined by
spaces, or the refusal. -/
def code (ds : List Decl) : String :=
  match bind ds with
  | .ok out => " ".intercalate (out.map (fun (c, p, a) => s!"{c}:{p}/{a}"))
  | .error e => e

def bindingVectors : List (String × List Decl × String) := [("two value-identity builtins", [("__builtin_expect", 0, 2), ("__builtin_expect_with_probability", 0, 3)], "__builtin_expect:0/2 __builtin_expect_with_probability:0/3"), ("no declaration", [], "value-identity-empty"), ("negative result index", [("a", -1, 2)], "value-identity-range"), ("result index equals arity", [("a", 2, 2)], "value-identity-range"), ("result index exceeds arity", [("a", 3, 2)], "value-identity-range"), ("duplicate callee", [("a", 0, 2), ("a", 0, 3)], "value-identity-duplicate")]

theorem binding_vectors_hold :
    bindingVectors.all (fun (_, ds, a) => code ds == a) = true := by
  decide

theorem the_vectors_are_counted : bindingVectors.length = 6 := by
  decide

end QCore.ValueIdentityBinding
