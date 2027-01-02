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
# Borrow-ending precision (card `BORROW-ENDING-PRECISION`, rule 12y)

Formal parity model for gateway rule 12y's fail-closed borrow-ending boundary in
`crates/qcore-c-gateway/src/legacy_slot_move_borrow.rs` (`mutation`, `in_family`,
`end_mutated_borrows`, `before`, `after`, `join`).

## Boundary formalized

Without a read-only vs. mutating distinction for borrowed positions or a
may-alias frame clause for other pointer actuals, rule 12y ends every live
borrow `b` at any instruction whose `Mutation` classification is:

1. `Mutation.unseen` (a call with an unread/unseen non-scalar actual or an
   unmodeled store), which ends every live borrow; or
2. `Mutation.names ns`, whenever any root `n ∈ ns` is neither a declared scalar
   nor in `b`'s admitted family (an alias of `b` sharing `b.key`, or a nested
   borrow whose parent chain reaches `b.key`).

Conversely, a live borrow `b` is preserved across:
* `Mutation.none` (pure control flow, plain local alias/clear, checked read-only
  lookup);
* `Mutation.names ns` when every `n ∈ ns` is either a declared scalar or in
  `b`'s family (including `b` itself, an alias of `b`, or a nested child borrow
  of `b`).

Any subsequent read/use of an ended borrow sets `refused = true`, mapping to
`AnalysisStatus.unknown` (`interior-borrow-ended`), never `AnalysisStatus.safe`.
-/

namespace QCore.BorrowEndingPrecision

/-- Three-valued gateway verdict lattice (`Safe < Unknown < Unsafe`). -/
inductive AnalysisStatus where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Monotone join on `AnalysisStatus`: `Safe < Unknown < Unsafe`. -/
def joinStatus : AnalysisStatus → AnalysisStatus → AnalysisStatus
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem joinStatus_safe_left (s : AnalysisStatus) : joinStatus .safe s = s := by
  cases s <;> rfl

theorem joinStatus_safe_right (s : AnalysisStatus) : joinStatus s .safe = s := by
  cases s <;> rfl

theorem joinStatus_unknown_never_safe (s : AnalysisStatus) :
    joinStatus .unknown s ≠ .safe := by
  cases s <;> decide

theorem joinStatus_unsafe_never_safe (s : AnalysisStatus) :
    joinStatus .unsafe_ s ≠ .safe := by
  cases s <;> decide

/-- What an instruction may mutate under rule 12y (`legacy_slot_move_borrow::Mutation`). -/
inductive Mutation where
  | none
  | names (roots : List Nat)
  | unseen
  deriving DecidableEq, Repr

/-- One live borrow record: the take `key` that produced it (preserved by
    aliases) and its `parent` root. -/
structure Record where
  key : Nat
  parent : Nat
  deriving DecidableEq, Repr

/-- Abstract borrow-tracking state for rule 12y over `Nat` names. -/
structure State where
  borrows : List (Nat × Record)
  ended : List Nat
  scalars : List Nat
  refused : Bool
  deriving DecidableEq, Repr

def State.empty (scalars : List Nat := []) : State :=
  ⟨[], [], scalars, false⟩

/-- Map state refusal bit to `AnalysisStatus` (fail-closed: refused → `unknown`). -/
def State.status (st : State) : AnalysisStatus :=
  if st.refused then .unknown else .safe

def lookup (bs : List (Nat × Record)) (n : Nat) : Option Record :=
  (bs.find? fun p => p.1 == n).map (·.2)

def unbind (bs : List (Nat × Record)) (n : Nat) : List (Nat × Record) :=
  bs.filter fun p => p.1 != n

/-- Whether `name`'s borrow chain reaches `key` within `fuel` steps. -/
def reaches (bs : List (Nat × Record)) (key : Nat) : Nat → Nat → Bool
  | 0, _ => false
  | fuel + 1, name =>
      match lookup bs name with
      | none => false
      | some r => r.key == key || reaches bs key fuel r.parent

/-- Rule 12y `in_family`: whether `name` is in the admitted family of borrow `b`
    (an alias with the same take key, or a nested borrow taken from one). -/
def inFamily (bs : List (Nat × Record)) (b name : Nat) : Bool :=
  match lookup bs b with
  | none => false
  | some r => reaches bs r.key (bs.length + 1) name

/-- Rule 12y `end_mutated_borrows` predicate for a single borrow `b`:
    true iff `m` ends `b`. -/
def endsBorrow (bs : List (Nat × Record)) (scalars : List Nat) (b : Nat) : Mutation → Bool
  | .none => false
  | .unseen => true
  | .names ns => ns.any (fun n => !scalars.contains n && !inFamily bs b n)

/-- Apply rule 12y's `end_mutated_borrows` to `st`. -/
def endMutatedBorrows (st : State) (m : Mutation) : State :=
  let gone := (st.borrows.map (·.1)).filter fun b => endsBorrow st.borrows st.scalars b m
  { st with
      borrows := st.borrows.filter (fun p => !gone.contains p.1)
      ended := gone ++ st.ended }

/-- Abstract instruction events relevant to rule 12y borrow-ending precision. -/
inductive Event where
  /-- `borrow = accessor(parent)` (from an owning root or live parent borrow). -/
  | take (borrow parent : Nat)
  /-- `copy = of_` (plain local alias copying borrow metadata). -/
  | alias (copy of_ : Nat)
  /-- A call with non-scalar/scalar actuals; `unseenActual = true` models an
      actual whose root the reader does not name (`Mutation.unseen`). -/
  | call (actuals : List Nat) (unseenActual : Bool)
  /-- A store through `base` (`base->field = v` -> `Mutation.names [base]`). -/
  | store (base : Nat)
  /-- An unmodeled or unseen store (`Mutation.unseen`). -/
  | unseenStore
  /-- A checked read-only lookup (`node.lookup.is_some()` -> `Mutation.none`). -/
  | checkedLookup
  /-- A read/use of `name` (refuses with `interior-borrow-ended` if ended). -/
  | use (name : Nat)
  /-- A release of `name` (refused if `name` is ended or is a borrow; otherwise
      ends borrows outside `name`'s family). -/
  | release (name : Nat)
  deriving DecidableEq, Repr

/-- Single-step rule 12y transition. -/
def step (st : State) : Event → State
  | .take b p =>
      if st.ended.contains p then { st with refused := true }
      else
        let st' := endMutatedBorrows st (.names [p])
        { st' with
            borrows := (b, ⟨b, p⟩) :: unbind st'.borrows b
            ended := st'.ended.filter (· != b) }
  | .alias c o =>
      if st.ended.contains o then { st with refused := true }
      else match lookup st.borrows o with
        | some r =>
            { st with
                borrows := (c, r) :: unbind st.borrows c
                ended := st.ended.filter (· != c) }
        | none => st
  | .call actuals unseenActual =>
      if actuals.any (fun a => st.ended.contains a) then
        { st with refused := true }
      else if unseenActual then
        endMutatedBorrows st .unseen
      else
        endMutatedBorrows st (.names actuals)
  | .store base =>
      if st.ended.contains base then { st with refused := true }
      else endMutatedBorrows st (.names [base])
  | .unseenStore =>
      endMutatedBorrows st .unseen
  | .checkedLookup =>
      endMutatedBorrows st .none
  | .use n =>
      if st.ended.contains n then { st with refused := true } else st
  | .release n =>
      if st.ended.contains n || (lookup st.borrows n).isSome then
        { st with refused := true }
      else
        endMutatedBorrows st (.names [n])

/-- Replay a sequence of events from `st`. -/
def run (st : State) (es : List Event) : State :=
  es.foldl step st

/-- Join two branch states conservatively: `ended` and `refused` union. -/
def joinState (a b : State) : State :=
  { borrows := a.borrows ++ b.borrows
    ended := a.ended ++ b.ended
    scalars := a.scalars
    refused := a.refused || b.refused }

/-! ## Sticky refusal and trace composition -/

theorem run_append (st : State) (pre post : List Event) :
    run st (pre ++ post) = run (run st pre) post := by
  simp [run, List.foldl_append]

theorem endMutatedBorrows_refused (st : State) (m : Mutation) :
    (endMutatedBorrows st m).refused = st.refused := rfl

theorem step_keeps_refused (st : State) (e : Event) (h : st.refused = true) :
    (step st e).refused = true := by
  cases e with
  | take b p =>
      simp only [step]
      split
      · rfl
      · simpa [endMutatedBorrows] using h
  | alias c o =>
      simp only [step]
      split
      · rfl
      · split <;> simpa using h
  | call actuals unseenActual =>
      simp only [step]
      split
      · rfl
      · split <;> simpa [endMutatedBorrows] using h
  | store base =>
      simp only [step]
      split
      · rfl
      · simpa [endMutatedBorrows] using h
  | unseenStore =>
      simpa [step, endMutatedBorrows] using h
  | checkedLookup =>
      simpa [step, endMutatedBorrows] using h
  | use n =>
      simp only [step]
      split <;> simp_all
  | release n =>
      simp only [step]
      split
      · rfl
      · simpa [endMutatedBorrows] using h

theorem run_keeps_refused (st : State) (es : List Event) (h : st.refused = true) :
    (run st es).refused = true := by
  induction es generalizing st with
  | nil => simpa [run] using h
  | cons e es ih =>
      show (run (step st e) es).refused = true
      exact ih _ (step_keeps_refused st e h)

/-! ## Family membership and preservation theorems -/

/-- A live borrow is in its own admitted family. -/
theorem in_own_family (bs : List (Nat × Record)) (b : Nat) (r : Record)
    (h : lookup bs b = some r) : inFamily bs b b = true := by
  simp [inFamily, h, reaches]

/-- An alias `c` sharing `b`'s take key is in `b`'s admitted family. -/
theorem alias_in_family (bs : List (Nat × Record)) (b c : Nat) (rb rc : Record)
    (hb : lookup bs b = some rb) (hc : lookup bs c = some rc)
    (hkey : rc.key = rb.key) : inFamily bs b c = true := by
  simp [inFamily, hb, reaches, hc, hkey]

/-- A nested child borrow `c` with `parent = b` is in `b`'s admitted family. -/
theorem nested_child_in_parent_family (bs : List (Nat × Record)) (b c : Nat)
    (rb rc : Record) (hb : lookup bs b = some rb) (hc : lookup bs c = some rc)
    (hpar : rc.parent = b) (hlen : 1 ≤ bs.length) :
    inFamily bs b c = true := by
  cases hbs : bs.length with
  | zero => omega
  | succ k =>
      simp only [inFamily, hb, hbs]
      simp [reaches, hc, hpar, hb]

/-- A non-borrow name (e.g. an owning parent or unrelated allocation) is in no
    borrow's admitted family. -/
theorem non_borrow_not_in_family (bs : List (Nat × Record)) (b n : Nat)
    (hn : lookup bs n = none) : inFamily bs b n = false := by
  unfold inFamily
  cases lookup bs b with
  | none => rfl
  | some r =>
      show reaches bs r.key (bs.length + 1) n = false
      simp [reaches, hn]

/-- `Mutation.none` (including checked read-only lookups) never ends any borrow. -/
theorem mutation_none_preserves_borrow (st : State) (b : Nat) (hn : b ∉ st.ended) :
    b ∉ (endMutatedBorrows st .none).ended := by
  simp [endMutatedBorrows, endsBorrow, hn]

/-- A call naming only declared scalars never ends a live borrow. -/
theorem scalar_only_call_preserves_borrow (st : State) (b : Nat) (actuals : List Nat)
    (hscalars : ∀ a ∈ actuals, st.scalars.contains a = true)
    (hnot_ended_actuals : ∀ a ∈ actuals, st.ended.contains a = false)
    (hb : b ∉ st.ended) :
    b ∉ (step st (.call actuals false)).ended := by
  have hany : actuals.any (fun a => st.ended.contains a) = false := by
    apply List.any_eq_false.mpr
    intro a ha
    rw [hnot_ended_actuals a ha]
    decide
  have hends : endsBorrow st.borrows st.scalars b (.names actuals) = false := by
    simp only [endsBorrow]
    apply List.any_eq_false.mpr
    intro a ha
    simp only [hscalars a ha, Bool.not_true, Bool.false_and]
    decide
  simp only [step, hany, Bool.false_eq_true, ite_false, endMutatedBorrows, List.mem_append,
    not_or]
  refine ⟨?_, hb⟩
  intro hmem
  have := (List.mem_filter.mp hmem).2
  simp [hends] at this

/-- A call naming only `b` itself preserves `b` when `b` is live and not ended. -/
theorem in_family_call_preserves_borrow (st : State) (b : Nat) (r : Record)
    (hl : lookup st.borrows b = some r) (hnot : b ∉ st.ended) :
    b ∉ (step st (.call [b] false)).ended := by
  have hnc : st.ended.contains b = false := by
    cases hc : st.ended.contains b with
    | false => rfl
    | true => exact absurd (List.mem_of_elem_eq_true hc) hnot
  have hfam : inFamily st.borrows b b = true := in_own_family st.borrows b r hl
  simp only [step, List.any_cons, List.any_nil, Bool.or_false, hnc, Bool.false_eq_true,
    ite_false, endMutatedBorrows, List.mem_append, not_or]
  refine ⟨?_, hnot⟩
  intro hmem
  have hfilt := (List.mem_filter.mp hmem).2
  simp [endsBorrow, hfam] at hfilt

/-- A store through `b` itself preserves `b` when `b` is live and not ended. -/
theorem in_family_store_preserves_borrow (st : State) (b : Nat) (r : Record)
    (hl : lookup st.borrows b = some r) (hnot : b ∉ st.ended) :
    b ∉ (step st (.store b)).ended := by
  have hnc : st.ended.contains b = false := by
    cases hc : st.ended.contains b with
    | false => rfl
    | true => exact absurd (List.mem_of_elem_eq_true hc) hnot
  have hfam : inFamily st.borrows b b = true := in_own_family st.borrows b r hl
  simp only [step, hnc, Bool.false_eq_true, ite_false, endMutatedBorrows, List.mem_append,
    not_or]
  refine ⟨?_, hnot⟩
  intro hmem
  have hfilt := (List.mem_filter.mp hmem).2
  simp [endsBorrow, hfam] at hfilt

/-! ## Fail-closed borrow termination outside the admitted family -/

private theorem mem_map_fst_of_lookup_isSome (bs : List (Nat × Record)) (b : Nat)
    (hb : (lookup bs b).isSome = true) : b ∈ bs.map (·.1) := by
  cases hl : lookup bs b with
  | none => simp [hl] at hb
  | some r =>
      unfold lookup at hl
      cases hfind : bs.find? (fun p => p.1 == b) with
      | none => simp [hfind] at hl
      | some p =>
          have hp := List.mem_of_find?_eq_some hfind
          have hk := List.find?_some hfind
          simp at hk
          exact List.mem_map.mpr ⟨p, hp, hk⟩

theorem ended_after_endMutatedBorrows (st : State) (b : Nat) (m : Mutation)
    (hb : (lookup st.borrows b).isSome = true)
    (hend : endsBorrow st.borrows st.scalars b m = true) :
    (endMutatedBorrows st m).ended.contains b = true := by
  simp only [endMutatedBorrows, List.contains_append, Bool.or_eq_true]
  left
  apply List.elem_eq_true_of_mem
  apply List.mem_filter.mpr
  exact ⟨mem_map_fst_of_lookup_isSome st.borrows b hb, hend⟩

/-- **Rule 12y fail-closed call termination**: any call naming a non-scalar root
    `other` outside `b`'s admitted family ends `b`. -/
theorem outside_family_call_ends_borrow (st : State) (b other : Nat) (actuals : List Nat)
    (hb : (lookup st.borrows b).isSome = true)
    (hmem : other ∈ actuals)
    (hnot_scalar : st.scalars.contains other = false)
    (hnot_fam : inFamily st.borrows b other = false)
    (hno_ended : actuals.any (fun a => st.ended.contains a) = false) :
    (step st (.call actuals false)).ended.contains b = true := by
  simp only [step, hno_ended, Bool.false_eq_true, ite_false]
  apply ended_after_endMutatedBorrows st b (.names actuals) hb
  simp only [endsBorrow]
  exact List.any_eq_true.mpr ⟨other, hmem, by simp only [hnot_scalar, hnot_fam]; rfl⟩

/-- **Rule 12y parent call termination**: calling any function with the owning
    parent `p` (not a borrow, not a scalar) ends every borrow `b` taken from `p`. -/
theorem parent_call_ends_borrow (st : State) (b p : Nat)
    (hb : (lookup st.borrows b).isSome = true)
    (hp_not_borrow : lookup st.borrows p = none)
    (hp_not_scalar : st.scalars.contains p = false)
    (hp_not_ended : st.ended.contains p = false) :
    (step st (.call [p] false)).ended.contains b = true := by
  apply outside_family_call_ends_borrow st b p [p] hb (by simp) hp_not_scalar
  · exact non_borrow_not_in_family st.borrows b p hp_not_borrow
  · simp only [List.any_cons, List.any_nil, hp_not_ended, Bool.or_false]

/-- **Rule 12y outside-family store termination**: a store through any non-scalar
    base outside `b`'s admitted family ends `b`. -/
theorem outside_family_store_ends_borrow (st : State) (b base : Nat)
    (hb : (lookup st.borrows b).isSome = true)
    (hbase_not_scalar : st.scalars.contains base = false)
    (hbase_not_fam : inFamily st.borrows b base = false)
    (hbase_not_ended : st.ended.contains base = false) :
    (step st (.store base)).ended.contains b = true := by
  simp only [step, hbase_not_ended, Bool.false_eq_true, ite_false]
  apply ended_after_endMutatedBorrows st b (.names [base]) hb
  simp only [endsBorrow, List.any_cons, List.any_nil, hbase_not_scalar, hbase_not_fam]; rfl

/-- **Rule 12y unseen actual termination**: a call with an unread/unseen actual
    (`Mutation.unseen`) ends every live borrow `b`. -/
theorem unseen_actual_call_ends_borrow (st : State) (b : Nat) (actuals : List Nat)
    (hb : (lookup st.borrows b).isSome = true)
    (hno_ended : actuals.any (fun a => st.ended.contains a) = false) :
    (step st (.call actuals true)).ended.contains b = true := by
  simp only [step, hno_ended, Bool.false_eq_true, eq_self, ite_false, ite_true]
  exact ended_after_endMutatedBorrows st b .unseen hb rfl

/-- **Rule 12y unseen store termination**: an unmodeled store (`Mutation.unseen`)
    ends every live borrow `b`. -/
theorem unseen_store_ends_borrow (st : State) (b : Nat)
    (hb : (lookup st.borrows b).isSome = true) :
    (step st .unseenStore).ended.contains b = true := by
  simp only [step]
  exact ended_after_endMutatedBorrows st b .unseen hb rfl

/-- **Rule 12y branch-join soundness**: if `b` ended on either branch, `b` stays
    ended after `joinState`. -/
theorem joinState_preserves_ended_left (a c : State) (b : Nat)
    (ha : a.ended.contains b = true) :
    (joinState a c).ended.contains b = true := by
  simp only [joinState, List.contains_append, ha, Bool.true_or]

theorem joinState_preserves_ended_right (a c : State) (b : Nat)
    (hc : c.ended.contains b = true) :
    (joinState a c).ended.contains b = true := by
  simp only [joinState, List.contains_append, hc, Bool.or_true]

/-- Using an ended borrow sets `refused = true` (`AnalysisStatus.unknown`). -/
theorem use_after_ended_is_refused (st : State) (b : Nat)
    (h : st.ended.contains b = true) :
    (step st (.use b)).refused = true ∧ (step st (.use b)).status = .unknown := by
  simp only [step, h, ite_true, State.status, and_self]

/-- A `Safe` path (`status = .safe`) never uses an ended borrow. -/
theorem safe_path_never_uses_ended_borrow (scalars : List Nat) (pre post : List Event) (b : Nat)
    (hsafe : (run (State.empty scalars) (pre ++ .use b :: post)).status = .safe) :
    (run (State.empty scalars) pre).ended.contains b = false := by
  have href : (run (State.empty scalars) (pre ++ .use b :: post)).refused = false := by
    unfold State.status at hsafe
    cases hr : (run (State.empty scalars) (pre ++ .use b :: post)).refused with
    | false => rfl
    | true => simp [hr] at hsafe
  rw [run_append] at href
  cases hc : (run (State.empty scalars) pre).ended.contains b with
  | false => rfl
  | true =>
      have h1 := (use_after_ended_is_refused _ b hc).1
      have h2 := run_keeps_refused _ post h1
      simp only [run, List.foldl_cons] at href
      simp only [run] at h2
      rw [h2] at href
      exact absurd href (by simp)

/-- Using a borrow after a call naming an outside-family non-scalar root is
    always `unknown` (never `safe`). -/
theorem use_after_outside_call_never_safe (st : State) (b other : Nat) (actuals : List Nat)
    (hb : (lookup st.borrows b).isSome = true)
    (hmem : other ∈ actuals)
    (hnot_scalar : st.scalars.contains other = false)
    (hnot_fam : inFamily st.borrows b other = false)
    (hno_ended : actuals.any (fun a => st.ended.contains a) = false) :
    (run st [.call actuals false, .use b]).status = .unknown := by
  have hend := outside_family_call_ends_borrow st b other actuals hb hmem hnot_scalar hnot_fam hno_ended
  have huse := (use_after_ended_is_refused (step st (.call actuals false)) b hend).2
  simpa [run] using huse

/-! ## Concrete conformance witness -/

-- Names: 0 = parent `p`, 1 = borrow `b`, 2 = alias `a` / sibling `b2`,
-- 3 = unrelated pointer `other`, 4 = nested child `c`, 10 = declared scalar `flag`.
def scalarEnv : List Nat := [10]

theorem concrete_borrow_ending_precision_witness :
    -- 1. Call + store in own family + declared scalar call -> Safe.
    (run (State.empty scalarEnv)
      [.take 1 0, .call [1, 10] false, .store 1, .call [10] false, .use 1, .release 0]).status = .safe ∧
    -- 2. Call through alias in same family -> Safe.
    (run (State.empty scalarEnv)
      [.take 1 0, .alias 2 1, .call [2] false, .use 1, .release 0]).status = .safe ∧
    -- 3. Checked read-only lookup preserves borrow -> Safe.
    (run (State.empty scalarEnv)
      [.take 1 0, .checkedLookup, .use 1, .release 0]).status = .safe ∧
    -- 4. Nested child borrow keeps parent borrow alive -> Safe.
    (run (State.empty scalarEnv)
      [.take 1 0, .take 4 1, .call [4] false, .use 1, .release 0]).status = .safe ∧
    -- 5. Unrelated pointer call outside family ends borrow -> Unknown.
    (run (State.empty scalarEnv)
      [.take 1 0, .call [3] false, .use 1, .release 0]).status = .unknown ∧
    -- 6. Parent call ends borrow -> Unknown.
    (run (State.empty scalarEnv)
      [.take 1 0, .call [0] false, .use 1, .release 0]).status = .unknown ∧
    -- 7. Outside-family store through unrelated pointer ends borrow -> Unknown.
    (run (State.empty scalarEnv)
      [.take 1 0, .store 3, .use 1, .release 0]).status = .unknown ∧
    -- 8. Store through parent ends borrow -> Unknown.
    (run (State.empty scalarEnv)
      [.take 1 0, .store 0, .use 1, .release 0]).status = .unknown ∧
    -- 9. Call with unseen actual ends borrow -> Unknown.
    (run (State.empty scalarEnv)
      [.take 1 0, .call [] true, .use 1, .release 0]).status = .unknown ∧
    -- 10. Unseen store ends borrow -> Unknown.
    (run (State.empty scalarEnv)
      [.take 1 0, .unseenStore, .use 1, .release 0]).status = .unknown ∧
    -- 11. Parent release ends borrow -> Unknown.
    (run (State.empty scalarEnv)
      [.take 1 0, .release 0, .use 1]).status = .unknown ∧
    -- 12. Sibling borrow take from parent ends earlier borrow -> Unknown.
    (run (State.empty scalarEnv)
      [.take 1 0, .take 2 0, .use 1, .release 0]).status = .unknown := by
  decide

end QCore.BorrowEndingPrecision
