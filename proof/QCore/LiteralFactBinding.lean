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
# One-fact callee declarations bound from a provider module

Card RUST-SIDE-CONTRACT-MIGRATION phase 3 (gateway rules 14e and 38c as
amended): a rule reads a callee fact only from a literal-fact module its
owner's provider crate ships (`qcore_contract::literal_facts::bind`), never
from a Rust name table. Rule 14e reads `result_zero_filled == 1`
(quirin-provider-libc's `calloc`, qcore-provider-librdkafka's `rd_calloc`);
rule 38c reads `closes_descriptor_argument == 0` (quirin-provider-libc's
`close`).

A declaration is `(callee, value)`; the consumer names the one value `v` it
reads. The binding is total or refused: no declaration, a declaration at
another value, or a callee declared twice refuses it, and a refused binding
admits nothing. The theorems: every bound callee is declared at `v`, and
every declaration of a successful binding is at `v` and bound; a declaration
at another value anywhere refuses; and the shared vectors (`BINDING_VECTORS`)
hold. What a rule does with an admitted callee is that rule's own model,
unchanged: the binding only replaces the name table it read before.
-/

namespace QCore.LiteralFactBinding

/-- `(callee, value)`. -/
abbrev Decl := String × Int

/-- Bind the declarations after the callees already bound in `seen`. -/
def bindFrom (v : Int) (seen : List String) : List Decl → Except String (List String)
  | [] => .ok seen
  | (c, w) :: rest =>
      if w ≠ v then .error "literal-fact-value"
      else if c ∈ seen then .error "literal-fact-duplicate"
      else bindFrom v (seen ++ [c]) rest

/-- The binding at value `v`, total or refused. -/
def bind (v : Int) (ds : List Decl) : Except String (List String) :=
  if ds = [] then .error "literal-fact-empty" else bindFrom v [] ds

theorem bindFrom_ok (v : Int) : ∀ {ds : List Decl} {seen cs : List String},
    bindFrom v seen ds = .ok cs →
    (∀ c ∈ cs, c ∈ seen ∨ (c, v) ∈ ds) ∧ (∀ d ∈ ds, d.2 = v ∧ d.1 ∈ cs) ∧
      (∀ c ∈ seen, c ∈ cs)
  | [], seen, cs, h => by
      simp only [bindFrom, Except.ok.injEq] at h
      subst h
      exact ⟨fun c hc => Or.inl hc, fun d hd => by simp at hd, fun c hc => hc⟩
  | (c, w) :: rest, seen, cs, h => by
      simp only [bindFrom] at h
      split at h
      · cases h
      · split at h
        · cases h
        · rename_i hw _
          have hwv : w = v := by omega
          subst hwv
          obtain ⟨h1, h2, h3⟩ := bindFrom_ok w h
          refine ⟨?_, ?_, ?_⟩
          · intro x hx
            rcases h1 x hx with hx | hx
            · rcases List.mem_append.mp hx with hx | hx
              · exact Or.inl hx
              · right
                rw [List.mem_singleton.mp hx]
                exact List.mem_cons_self
            · exact Or.inr (List.mem_cons_of_mem _ hx)
          · intro d hd
            rcases List.mem_cons.mp hd with hd | hd
            · subst hd
              exact ⟨rfl, h3 c (List.mem_append_right _ (List.mem_singleton.mpr rfl))⟩
            · exact h2 d hd
          · intro x hx
            exact h3 x (List.mem_append_left _ hx)

theorem bindFrom_other (v : Int) : ∀ {ds : List Decl} {seen : List String} {d : Decl},
    d ∈ ds → d.2 ≠ v → ∃ e, bindFrom v seen ds = .error e
  | [], _, _, hd, _ => by simp at hd
  | (c, w) :: rest, seen, d, hd, hw => by
      simp only [bindFrom]
      split
      · exact ⟨_, rfl⟩
      · split
        · exact ⟨_, rfl⟩
        · rename_i hw' _
          rcases List.mem_cons.mp hd with hd | hd
          · subst hd
            exact (hw' hw).elim
          · exact bindFrom_other v hd hw

/-- A successful binding is exactly the declared callees, each at `v`. -/
theorem bind_ok {v : Int} {ds : List Decl} {cs : List String} (h : bind v ds = .ok cs) :
    (∀ c ∈ cs, (c, v) ∈ ds) ∧ (∀ d ∈ ds, d.2 = v ∧ d.1 ∈ cs) := by
  unfold bind at h
  split at h
  · cases h
  · obtain ⟨h1, h2, _⟩ := bindFrom_ok v h
    exact ⟨fun c hc => (h1 c hc).resolve_left (by simp), h2⟩

/-- No declaration refuses. -/
theorem bind_empty (v : Int) : bind v [] = .error "literal-fact-empty" := by
  simp [bind]

/-- A declaration at another value refuses the whole binding. -/
theorem another_value_refuses {v : Int} {ds : List Decl} {d : Decl} (hd : d ∈ ds)
    (hw : d.2 ≠ v) : ∃ e, bind v ds = .error e := by
  unfold bind
  split
  · exact ⟨_, rfl⟩
  · exact bindFrom_other v hd hw

/-- A refused binding admits nothing: a rule reads an admitted callee only
from `.ok`. -/
def admitted (v : Int) (ds : List Decl) (c : String) : Bool :=
  match bind v ds with
  | .ok cs => cs.contains c
  | .error _ => false

theorem admitted_is_declared {v : Int} {ds : List Decl} {c : String}
    (h : admitted v ds c = true) : (c, v) ∈ ds := by
  unfold admitted at h
  split at h
  · rename_i cs hb
    exact (bind_ok hb).1 c (by simpa using h)
  · cases h

/-- The vector code: the bound callees joined by a space, or the refusal. -/
def code (v : Int) (ds : List Decl) : String :=
  match bind v ds with
  | .ok cs => " ".intercalate cs
  | .error e => e

def bindingVectors : List (String × Int × List Decl × String) := [("two callees at one", 1, [("a", 1), ("b", 1)], "a b"), ("one callee at zero", 0, [("close", 0)], "close"), ("no declaration", 1, [], "literal-fact-empty"), ("a callee at another value", 1, [("a", 1), ("b", 0)], "literal-fact-value"), ("a callee declared twice", 0, [("a", 0), ("a", 0)], "literal-fact-duplicate")]

theorem binding_vectors_hold :
    bindingVectors.all (fun (_, v, ds, a) => code v ds == a) = true := by
  decide

theorem the_vectors_are_counted : bindingVectors.length = 5 := by
  decide

end QCore.LiteralFactBinding
