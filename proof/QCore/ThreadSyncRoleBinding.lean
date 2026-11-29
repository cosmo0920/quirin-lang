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
# Thread-sync roles bound from their declarations

Card RUST-SIDE-CONTRACT-MIGRATION (gateway rule 10q as amended): the condvar
census reads the C library's join, wait, timed wait, signal, condvar
initialisation and destruction from the `resource_thread_sync` declarations
(`qcore_c_gateway::condvar_census::declared_roles::bind`), not from a Rust name
table.

A declaration is `(function, operation, object parameter, mutex parameter)`.
Each role is bound to the one function whose declaration names its operation,
with the object at the first argument and, for a wait, the mutex at the second
(the positions the census reads). No declaration, two declarations, or other
positions refuse the whole binding. The theorems: a bound role has exactly
one declaration at the read positions; a binding succeeds only when every role
does; any role that is undeclared, ambiguous or positioned elsewhere refuses
it; and the shared vectors (`BINDING_VECTORS`) hold.
-/

namespace QCore.ThreadSyncRoleBinding

/-- `(function, operation, object parameter, mutex parameter)`. -/
abbrev Decl := String × String × Nat × Option Nat

/-- The six roles in the census's order, each with whether its mutex is read. -/
def roleOps : List (String × Bool) :=
  [("join", false), ("cond_wait", true), ("cond_timedwait", true),
   ("cond_signal", false), ("cond_init", false), ("cond_destroy", false)]

/-- The mutex position a role reads. -/
def expectedMutex (waits : Bool) : Option Nat := if waits then some 1 else none

/-- The declarations naming `op`. -/
def declaring (ds : List Decl) (op : String) : List Decl :=
  ds.filter (fun d => d.2.1 == op)

/-- Bind one role. -/
def bindOne (ds : List Decl) (op : String) (waits : Bool) : Except String String :=
  match declaring ds op with
  | [] => .error "thread-sync-role-undeclared"
  | [(f, _, p, m)] =>
      if p = 0 ∧ m = expectedMutex waits then .ok f else .error "thread-sync-role-positions"
  | _ :: _ :: _ => .error "thread-sync-role-ambiguous"

/-- Bind every role of `rs`, total or refused. -/
def bindAll (ds : List Decl) : List (String × Bool) → Except String (List String)
  | [] => .ok []
  | (op, w) :: rest =>
      match bindOne ds op w with
      | .error e => .error e
      | .ok f =>
          match bindAll ds rest with
          | .error e => .error e
          | .ok fs => .ok (f :: fs)

/-- The census's binding. -/
def bind (ds : List Decl) : Except String (List String) := bindAll ds roleOps

/-- A bound role has exactly one declaration, at the positions the census reads. -/
theorem bindOne_ok {ds : List Decl} {op : String} {w : Bool} {f : String}
    (h : bindOne ds op w = .ok f) :
    ∃ o, declaring ds op = [(f, o, 0, expectedMutex w)] := by
  unfold bindOne at h
  split at h
  · cases h
  · rename_i f' o p m heq
    split at h
    · rename_i hp
      obtain ⟨hp0, hm⟩ := hp
      cases h
      exact ⟨o, by rw [heq, hp0, hm]⟩
    · cases h
  · cases h

/-- An undeclared role refuses. -/
theorem bindOne_undeclared {ds : List Decl} {op : String} {w : Bool}
    (h : declaring ds op = []) : bindOne ds op w = .error "thread-sync-role-undeclared" := by
  unfold bindOne; rw [h]

/-- A role two functions declare refuses. -/
theorem bindOne_ambiguous {ds : List Decl} {op : String} {w : Bool} {a b : Decl} {rest : List Decl}
    (h : declaring ds op = a :: b :: rest) :
    bindOne ds op w = .error "thread-sync-role-ambiguous" := by
  unfold bindOne; rw [h]

/-- A role declared at other positions refuses. -/
theorem bindOne_positions {ds : List Decl} {op : String} {w : Bool} {f o : String} {p : Nat}
    {m : Option Nat} (h : declaring ds op = [(f, o, p, m)]) (hpos : ¬ (p = 0 ∧ m = expectedMutex w)) :
    bindOne ds op w = .error "thread-sync-role-positions" := by
  unfold bindOne; rw [h]; simp [hpos]

/-- A binding succeeds only when every role binds, in order. -/
theorem bindAll_ok {ds : List Decl} :
    ∀ {rs : List (String × Bool)} {fs : List String}, bindAll ds rs = .ok fs →
      fs.length = rs.length ∧ ∀ r ∈ rs, ∃ f, bindOne ds r.1 r.2 = .ok f
  | [], fs, h => by
      simp [bindAll] at h; subst h; simp
  | (op, w) :: rest, fs, h => by
      simp only [bindAll] at h
      split at h
      · cases h
      · rename_i f hf
        split at h
        · cases h
        · rename_i fs' hrest
          cases h
          obtain ⟨hlen, hall⟩ := bindAll_ok hrest
          refine ⟨by simp [hlen], ?_⟩
          intro r hr
          rcases List.mem_cons.mp hr with hr | hr
          · subst hr; exact ⟨f, hf⟩
          · exact hall r hr

/-- Any role that does not bind refuses the whole binding. -/
theorem bindAll_refuses {ds : List Decl} :
    ∀ {rs : List (String × Bool)}, (∃ r ∈ rs, ∃ e, bindOne ds r.1 r.2 = .error e) →
      ∃ e, bindAll ds rs = .error e
  | [], ⟨_, hr, _⟩ => by simp at hr
  | (op, w) :: rest, ⟨r, hr, e, he⟩ => by
      simp only [bindAll]
      rcases List.mem_cons.mp hr with hr | hr
      · subst hr; rw [he]; exact ⟨e, rfl⟩
      · split
        · rename_i e' _; exact ⟨e', rfl⟩
        · have ⟨e', he'⟩ := bindAll_refuses (rs := rest) ⟨r, hr, e, he⟩
          rw [he']; exact ⟨e', rfl⟩

/-- The census's binding: every bound role is one declaration at the read
positions, and a role that is undeclared refuses everything. -/
theorem bound_roles_are_declared {ds : List Decl} {fs : List String} (h : bind ds = .ok fs) :
    fs.length = 6 ∧ ∀ r ∈ roleOps, ∃ f o, declaring ds r.1 = [(f, o, 0, expectedMutex r.2)] := by
  obtain ⟨hlen, hall⟩ := bindAll_ok h
  refine ⟨by simpa [roleOps] using hlen, ?_⟩
  intro r hr
  obtain ⟨f, hf⟩ := hall r hr
  obtain ⟨o, ho⟩ := bindOne_ok hf
  exact ⟨f, o, ho⟩

theorem an_undeclared_role_refuses {ds : List Decl} {r : String × Bool} (hr : r ∈ roleOps)
    (h : declaring ds r.1 = []) : ∃ e, bind ds = .error e :=
  bindAll_refuses ⟨r, hr, _, bindOne_undeclared (w := r.2) h⟩

/-- The vector code: the bound join and wait, or the refusal key. -/
def code (ds : List Decl) : String :=
  match bind ds with
  | .ok (j :: w :: _) => j ++ " " ++ w
  | .ok _ => "bound"
  | .error e => e

def bindingVectors : List (String × List Decl × String) := [("the six declarations", [("j", "join", 0, none), ("w", "cond_wait", 0, some 1), ("t", "cond_timedwait", 0, some 1), ("s", "cond_signal", 0, none), ("i", "cond_init", 0, none), ("d", "cond_destroy", 0, none)], "j w"), ("a role missing", [("j", "join", 0, none), ("w", "cond_wait", 0, some 1), ("s", "cond_signal", 0, none), ("i", "cond_init", 0, none), ("d", "cond_destroy", 0, none)], "thread-sync-role-undeclared"), ("a role declared twice", [("j", "join", 0, none), ("w", "cond_wait", 0, some 1), ("w2", "cond_wait", 0, some 1), ("t", "cond_timedwait", 0, some 1), ("s", "cond_signal", 0, none), ("i", "cond_init", 0, none), ("d", "cond_destroy", 0, none)], "thread-sync-role-ambiguous"), ("a wait's mutex elsewhere", [("j", "join", 0, none), ("w", "cond_wait", 0, some 2), ("t", "cond_timedwait", 0, some 1), ("s", "cond_signal", 0, none), ("i", "cond_init", 0, none), ("d", "cond_destroy", 0, none)], "thread-sync-role-positions"), ("a join of the second argument", [("j", "join", 1, none), ("w", "cond_wait", 0, some 1), ("t", "cond_timedwait", 0, some 1), ("s", "cond_signal", 0, none), ("i", "cond_init", 0, none), ("d", "cond_destroy", 0, none)], "thread-sync-role-positions")]

theorem binding_vectors_hold :
    bindingVectors.all (fun (_, ds, a) => code ds == a) = true := by
  decide

theorem the_vectors_are_counted : bindingVectors.length = 5 ∧ roleOps.length = 6 := by
  decide

end QCore.ThreadSyncRoleBinding
