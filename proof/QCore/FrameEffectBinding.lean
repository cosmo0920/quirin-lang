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
# Read-only C library functions bound from their declarations

Card RUST-SIDE-CONTRACT-MIGRATION phase 2 (gateway rule 48 as amended): the
list-length bound's frame admits a C library function the unit does not
define only when quirin-provider-libc's `libc/frame_effects.qv` declares it
with `object_writes == 0` (`qcore_contract::frame_effects::bind`), not from a
Rust name table.

A declaration is `(callee, object_writes)`. The binding is total or refused:
no declaration, a nonzero fact, or a callee declared twice refuses it, and a
refused binding admits nothing. The theorems: every bound callee is declared
with `0`, and every declaration of a successful binding is `0` and bound; a
nonzero declaration anywhere refuses; and the shared vectors
(`BINDING_VECTORS`) hold. What the frame does with an admitted callee is
`QCore.ListLengthBound`'s (`FrameKeepsLinks`), unchanged: an admitted callee
writes no list link, the premise this binding now reads from a declaration.
-/

namespace QCore.FrameEffectBinding

/-- `(callee, object_writes)`. -/
abbrev Decl := String × Int

/-- Bind the declarations after the callees already bound in `seen`. -/
def bindFrom (seen : List String) : List Decl → Except String (List String)
  | [] => .ok seen
  | (c, w) :: rest =>
      if w ≠ 0 then .error "frame-effect-writes"
      else if c ∈ seen then .error "frame-effect-duplicate"
      else bindFrom (seen ++ [c]) rest

/-- The binding, total or refused. -/
def bind (ds : List Decl) : Except String (List String) :=
  if ds = [] then .error "frame-effect-empty" else bindFrom [] ds

theorem bindFrom_ok : ∀ {ds : List Decl} {seen cs : List String}, bindFrom seen ds = .ok cs →
    (∀ c ∈ cs, c ∈ seen ∨ (c, (0 : Int)) ∈ ds) ∧ (∀ d ∈ ds, d.2 = 0 ∧ d.1 ∈ cs) ∧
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
          have hw0 : w = 0 := by omega
          subst hw0
          obtain ⟨h1, h2, h3⟩ := bindFrom_ok h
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

theorem bindFrom_writes : ∀ {ds : List Decl} {seen : List String} {d : Decl}, d ∈ ds → d.2 ≠ 0 →
    ∃ e, bindFrom seen ds = .error e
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
          · exact bindFrom_writes hd hw

/-- A successful binding is exactly the declared callees, each declared `0`. -/
theorem bind_ok {ds : List Decl} {cs : List String} (h : bind ds = .ok cs) :
    (∀ c ∈ cs, (c, (0 : Int)) ∈ ds) ∧ (∀ d ∈ ds, d.2 = 0 ∧ d.1 ∈ cs) := by
  unfold bind at h
  split at h
  · cases h
  · obtain ⟨h1, h2, _⟩ := bindFrom_ok h
    exact ⟨fun c hc => (h1 c hc).resolve_left (by simp), h2⟩

/-- No declaration refuses. -/
theorem bind_empty : bind [] = .error "frame-effect-empty" := by
  simp [bind]

/-- A declaration that writes refuses the whole binding. -/
theorem a_writing_declaration_refuses {ds : List Decl} {d : Decl} (hd : d ∈ ds) (hw : d.2 ≠ 0) :
    ∃ e, bind ds = .error e := by
  unfold bind
  split
  · exact ⟨_, rfl⟩
  · exact bindFrom_writes hd hw

/-- A refused binding admits nothing: the frame reads an admitted callee only
from `.ok`. -/
def admitted (ds : List Decl) (c : String) : Bool :=
  match bind ds with
  | .ok cs => cs.contains c
  | .error _ => false

theorem admitted_is_declared {ds : List Decl} {c : String} (h : admitted ds c = true) :
    (c, (0 : Int)) ∈ ds := by
  unfold admitted at h
  split at h
  · rename_i cs hb
    exact (bind_ok hb).1 c (by simpa using h)
  · cases h

/-- The vector code: the bound callees joined by a space, or the refusal. -/
def code (ds : List Decl) : String :=
  match bind ds with
  | .ok cs => " ".intercalate cs
  | .error e => e

def bindingVectors : List (String × List Decl × String) := [("two read-only callees", [("a", 0), ("b", 0)], "a b"), ("no declaration", [], "frame-effect-empty"), ("a callee that writes", [("a", 0), ("b", 1)], "frame-effect-writes"), ("a callee declared twice", [("a", 0), ("a", 0)], "frame-effect-duplicate")]

theorem binding_vectors_hold :
    bindingVectors.all (fun (_, ds, a) => code ds == a) = true := by
  decide

theorem the_vectors_are_counted : bindingVectors.length = 4 := by
  decide

end QCore.FrameEffectBinding
