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
# A C library accessor's non-null result, declared flexible

Card RUST-SIDE-CONTRACT-MIGRATION phase 3 (gateway rule 14u as amended,
contract specification C09.4): the null pass read the result of the C
library's `errno` accessor non-null by its name (`__errno_location`, C11
7.5p2), a Rust match. It now reads it only from a declaration:
quirin-provider-libc's `libc/null_deref.qv` states `nonnull_result()` with
`requires bounds_revision(flexible);`, and rule 14u's declared-result path
reads it.

Two pieces are modelled.

* **The loader's scope** (`qcore_contract::bounds_contract::
  flexible_scope_admits`): the flexible marker stands on one `result_set`
  beside only its slots' `written_set`s (unchanged), or on one
  `nonnull_result()` alone (new). `scopeVectors` are the Rust
  `FLEXIBLE_SCOPE_VECTORS`, line for line.
* **The standing** (`qcore_audit::bounds_selection::apply_bounds_pins`,
  unchanged): a flexible declaration is in force only from the libc crate,
  listed in that crate's bounds lock with its exact text, and not held. The
  walker reads a call's result non-null from a declaration only in force
  (`readsNonnull`). With no declaration nothing is read non-null: the name is
  no evidence.
-/

namespace QCore.FlexibleNonnullResult

/-- A clause as the flexible marker's scope reads it. -/
inductive Clause where
  | set
  | written
  | nonnull
  | other
  deriving DecidableEq, Repr

/-- `flexible_scope_admits`, clause for clause. -/
def scopeAdmits (cs : List Clause) : Bool :=
  cs == [.nonnull] || (cs.contains .set && cs.all (fun c => c == .set || c == .written))

/-- A flexible non-null result stands alone. -/
theorem a_nonnull_result_stands_alone (cs : List Clause) (h : scopeAdmits cs = true)
    (hn : Clause.nonnull ∈ cs) : cs = [.nonnull] := by
  unfold scopeAdmits at h
  simp only [Bool.or_eq_true, beq_iff_eq, Bool.and_eq_true, List.all_eq_true] at h
  rcases h with h | ⟨_, h⟩
  · exact h
  · have := h _ hn
    simp at this

/-- Every admitted declaration states a result set or a non-null result. -/
theorem an_admitted_scope_states_a_value (cs : List Clause) (h : scopeAdmits cs = true) :
    Clause.set ∈ cs ∨ cs = [.nonnull] := by
  unfold scopeAdmits at h
  simp only [Bool.or_eq_true, beq_iff_eq, Bool.and_eq_true, List.contains_iff_mem] at h
  rcases h with h | ⟨h, _⟩
  · exact Or.inr h
  · exact Or.inl h

/-- A flexible declaration's standing inputs. -/
structure Standing where
  /-- From quirin-provider-libc. -/
  libc : Bool
  /-- Listed in that crate's bounds lock with its exact text. -/
  listed : Bool
  /-- Held by a review marker. -/
  held : Bool

/-- In force: libc, listed, not held (C09.4). -/
def inForce (s : Standing) : Bool := s.libc && s.listed && !s.held

/-- The walker reads a call's result non-null from a declaration in force
only; no declaration reads nothing. -/
def readsNonnull : Option Standing → Bool
  | some s => inForce s
  | none => false

theorem no_declaration_reads_nothing : readsNonnull none = false := rfl

theorem nonnull_needs_an_in_force_libc_declaration {d : Option Standing}
    (h : readsNonnull d = true) : ∃ s, d = some s ∧ s.libc = true ∧ s.listed = true ∧ s.held = false := by
  cases d with
  | none => cases h
  | some s =>
      refine ⟨s, rfl, ?_⟩
      simp only [readsNonnull, inForce, Bool.and_eq_true, Bool.not_eq_true'] at h
      exact ⟨h.1.1, h.1.2, h.2⟩

def clauseOf : String → Clause
  | "set" => .set
  | "written" => .written
  | "nonnull" => .nonnull
  | _ => .other

def scopeVectors : List (String × List String × Bool) := [("a result set alone", ["set"], true), ("a result set and its written sets", ["set", "written", "written"], true), ("a non-null result alone", ["nonnull"], true), ("written sets without a result set", ["written"], false), ("a non-null result beside a result set", ["set", "nonnull"], false), ("two non-null results", ["nonnull", "nonnull"], false), ("a non-null result beside another clause", ["nonnull", "other"], false), ("no clause", [], false)]

theorem scope_vectors_hold :
    scopeVectors.all (fun (_, cs, a) => scopeAdmits (cs.map clauseOf) == a) = true := by
  decide

theorem the_vectors_are_counted : scopeVectors.length = 8 := by
  decide

end QCore.FlexibleNonnullResult
