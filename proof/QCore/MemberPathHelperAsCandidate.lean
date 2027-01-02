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
# Helper destroyer as a callback member candidate
(card `MEMBER-PATH-HELPER-AS-CANDIDATE`)

Formalizes the fail-closed conformance boundary for
`MEMBER-PATH-HELPER-AS-CANDIDATE` beside `QCore.DestroyerHelperComposition`
(`RULE50-CONSUMER-COMPOSITION`, gateway rule 51, contract spec §C04.19.6 /
§C04.19.7; Rust implementation in
`crates/qcore-c-gateway/src/legacy_callback_route.rs`,
`crates/qcore-c-gateway/src/candidate_composition.rs`, and
`crates/qcore-c-gateway/src/callback_contracts.rs`).

After `RULE50-CONSUMER-COMPOSITION`, a contracted helper destroyer (a
declaration stating member invocations beside member-path states on its
released formal, such as `mk_thread_destroy` / `thr_destroy`) is read at a
direct call when its member invocation sets are closed and empty. However, as
a callback candidate registered into a callback member (e.g., `ctx->on_done`):

1. **Uncontracted helper destroyer (`CandidateDecl.uncontracted`):**
   Has no contract in force (`CandidateClass.missing`), so any member
   invocation whose candidate set contains it refuses fail-closed
   (`AnalysisStatus.unknown`, never `Safe`).
2. **Contracted helper destroyer (`CandidateDecl.helperDestroyer`):**
   Carries both own member invocations and own member-path states. Because
   C04.19.7 (`candidate_composition::composable`) composes no declaration with
   member-path states of its own, and `member_path_plain` requires no own
   callback clauses, it also classifies as `CandidateClass.missing` and stays
   refused (`AnalysisStatus.unknown`, never `Safe`) at any callback member
   invocation site.
3. **Mixed candidate sets and open member sets:**
   Mixing a contracted borrowed candidate with either an uncontracted helper
   destroyer or a contracted helper destroyer refuses fail-closed
   (`AnalysisStatus.unknown`, never `Safe`), as does an open callback member
   set (`MemberCallbackSet.open_`).
4. **Positive controls:**
   A closed callback member set whose candidates are all contracted borrowed
   callbacks (`CandidateDecl.contractedBorrowed`) certifies
   `AnalysisStatus.safe`. A direct call of a contracted helper destroyer over
   closed empty run sets (`compose`) also certifies `AnalysisStatus.safe`,
   demonstrating the exact direct-call vs. callback-candidate asymmetry
   pinned by this card.
-/

namespace QCore.MemberPathHelperAsCandidate

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice. -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

/-! ## 2. Helper-destroyer run-set and member-path primitives (rule 51) -/

/-- A member's set as a consumer reads it over the run's facts
(mirrors `QCore.DestroyerHelperComposition.RunSet`). -/
inductive RunSet where
  | unread
  | opened
  | closed (candidates : List String)
  deriving DecidableEq, Repr

/-- Rule 51: an invocation decides, invoking nothing, only over a closed empty
run set. -/
def invokesNothing : RunSet → Bool
  | .closed [] => true
  | _ => false

/-- One tracked object linked at a member path. -/
structure Obj where
  live : Bool
  taken : Bool
  deriving DecidableEq, Repr

/-- What a helper's member-path state leaves at a path (C04.19.6). -/
inductive Fate where
  | stale
  | released
  | kept
  deriving DecidableEq, Repr

/-- Direct-call reading of one member-path state at one linked object. -/
def applyState : Fate → Obj → Option Obj
  | .kept, o => some o
  | .stale, o => if o.live then some ⟨false, true⟩ else none
  | .released, o => if o.live then some ⟨false, false⟩ else none

/-- Direct-call reading of member-path states alone. -/
def statesOnly (links : List (Fate × Obj)) : Option (List Obj) :=
  links.mapM (fun l => applyState l.1 l.2)

/-- Direct-call composition of a helper destroyer at frame `depth` (1):
every member invocation must decide over a closed empty run set first, then
the member-path states apply. `none` refuses. -/
def compose (depth : Nat) (sets : List RunSet) (links : List (Fate × Obj)) :
    Option (List Obj) :=
  if depth ≠ 1 then none
  else if sets.all invokesNothing then statesOnly links
  else none

/-! ## 3. Callback candidate classification (`legacy_callback_route.rs`) -/

/-- Declaration shape of a candidate function registered into a callback member
(e.g., `ctx->on_done`) or called directly. -/
inductive CandidateDecl where
  /-- No contract in force (e.g., uncontracted helper destroyer `destroy_item`). -/
  | uncontracted
  /-- A contracted helper destroyer: member invocations (`sets`) beside
  member-path states on its released formal (e.g., `thr_destroy`). -/
  | helperDestroyer (sets : List RunSet)
  /-- A plain contracted borrowed candidate (`resource_borrowed`, no side
  clauses, `resource_return_none()`). -/
  | contractedBorrowed
  /-- A contracted candidate whose custody contract is not the identity at the
  invocation (e.g., releases a borrowed parameter). -/
  | contractedEffectful
  /-- A plain member-path candidate with no own callback clauses
  (`member_path_plain = true`), optionally withdrawn in the unit. -/
  | plainMemberPath (withdrawn : Bool)
  deriving DecidableEq, Repr

/-- Classification of a candidate at a callback invocation site
(`callback_contracts::CandidateClass`). -/
inductive CandidateClass where
  | identity
  | missing
  | effectful
  deriving DecidableEq, Repr

/-- Mirror of `classify_candidates` in `legacy_callback_route.rs`:
* `uncontracted` → `.missing` (`callback-uncontracted`);
* `helperDestroyer _` → `.missing` (neither `candidate_composition::composable`,
  which requires `member_paths.is_empty()`, nor `member_path_plain`, which
  requires `callbacks.is_empty()`);
* `contractedBorrowed` → `.identity`;
* `contractedEffectful` → `.effectful` (`callback-effectful`);
* `plainMemberPath false` → `.identity`; `plainMemberPath true` → `.missing`. -/
def classifyAsCallbackCandidate : CandidateDecl → CandidateClass
  | .uncontracted => .missing
  | .helperDestroyer _ => .missing
  | .contractedBorrowed => .identity
  | .contractedEffectful => .effectful
  | .plainMemberPath false => .identity
  | .plainMemberPath true => .missing

theorem uncontracted_helper_classified_missing :
    classifyAsCallbackCandidate .uncontracted = .missing := rfl

theorem contracted_helper_destroyer_classified_missing (sets : List RunSet) :
    classifyAsCallbackCandidate (.helperDestroyer sets) = .missing := rfl

theorem contracted_borrowed_classified_identity :
    classifyAsCallbackCandidate .contractedBorrowed = .identity := rfl

theorem withdrawn_plain_member_path_classified_missing :
    classifyAsCallbackCandidate (.plainMemberPath true) = .missing := rfl

/-! ## 4. Member callback invocation evaluation -/

/-- Run-level closure state of a callback member (e.g., `cb_ctx.on_done`). -/
inductive MemberCallbackSet where
  /-- Stores to the member do not close into a known set of functions
  (`callback-member-open`). -/
  | open_
  /-- Closed set of candidate declarations registered into the member. -/
  | closed (candidates : List CandidateDecl)
  deriving DecidableEq, Repr

/-- Fail-closed evaluation of a callback member invocation site:
certifies `.safe` ONLY when the member set is closed and every registered
candidate classifies as `.identity`. Every other case stays `.unknown`. -/
def evalMemberInvocation : MemberCallbackSet → AnalysisStatus
  | .open_ => .unknown
  | .closed cs =>
    if cs.all (fun c => classifyAsCallbackCandidate c == .identity) then
      .safe
    else
      .unknown

/-- An open callback member set always refuses fail-closed. -/
theorem open_member_set_refuses :
    evalMemberInvocation .open_ = .unknown := rfl

/-- Any closed set containing an uncontracted helper destroyer refuses
fail-closed (`Unknown`, never `Safe`). -/
theorem uncontracted_helper_as_candidate_refuses (cs : List CandidateDecl)
    (h : CandidateDecl.uncontracted ∈ cs) :
    evalMemberInvocation (.closed cs) = .unknown := by
  unfold evalMemberInvocation
  have hfalse : cs.all (fun c => classifyAsCallbackCandidate c == .identity) = false := by
    cases hall : cs.all (fun c => classifyAsCallbackCandidate c == .identity)
    · rfl
    · have := List.all_eq_true.mp hall _ h
      simp [classifyAsCallbackCandidate] at this
  simp [hfalse]

theorem uncontracted_helper_as_candidate_never_safe (cs : List CandidateDecl)
    (h : CandidateDecl.uncontracted ∈ cs) :
    evalMemberInvocation (.closed cs) ≠ .safe := by
  rw [uncontracted_helper_as_candidate_refuses cs h]
  decide

/-- Any closed set containing a contracted helper destroyer also refuses
fail-closed (`Unknown`, never `Safe`): C04.19.7 composes no declaration with
member-path states of its own. -/
theorem contracted_helper_destroyer_as_candidate_refuses (cs : List CandidateDecl)
    (sets : List RunSet) (h : CandidateDecl.helperDestroyer sets ∈ cs) :
    evalMemberInvocation (.closed cs) = .unknown := by
  unfold evalMemberInvocation
  have hfalse : cs.all (fun c => classifyAsCallbackCandidate c == .identity) = false := by
    cases hall : cs.all (fun c => classifyAsCallbackCandidate c == .identity)
    · rfl
    · have := List.all_eq_true.mp hall _ h
      simp [classifyAsCallbackCandidate] at this
  simp [hfalse]

theorem contracted_helper_destroyer_as_candidate_never_safe (cs : List CandidateDecl)
    (sets : List RunSet) (h : CandidateDecl.helperDestroyer sets ∈ cs) :
    evalMemberInvocation (.closed cs) ≠ .safe := by
  rw [contracted_helper_destroyer_as_candidate_refuses cs sets h]
  decide

/-- Adding an uncontracted helper destroyer to any candidate set never
promotes to `Safe`. -/
theorem adding_uncontracted_candidate_never_promotes (cs : List CandidateDecl) :
    evalMemberInvocation (.closed (.uncontracted :: cs)) = .unknown := by
  exact uncontracted_helper_as_candidate_refuses (.uncontracted :: cs) (List.Mem.head cs)

/-- Adding a contracted helper destroyer to any candidate set never promotes
to `Safe`. -/
theorem adding_helper_destroyer_never_promotes (cs : List CandidateDecl)
    (sets : List RunSet) :
    evalMemberInvocation (.closed (.helperDestroyer sets :: cs)) = .unknown := by
  exact contracted_helper_destroyer_as_candidate_refuses
    (.helperDestroyer sets :: cs) sets (List.Mem.head cs)

/-- Mixed candidate set `[contractedBorrowed, uncontracted]` refuses. -/
theorem mixed_borrowed_and_uncontracted_helper_never_safe :
    evalMemberInvocation (.closed [.contractedBorrowed, .uncontracted]) = .unknown := by
  decide

/-- Mixed candidate set `[contractedBorrowed, helperDestroyer sets]` refuses. -/
theorem mixed_borrowed_and_helper_destroyer_never_safe (sets : List RunSet) :
    evalMemberInvocation (.closed [.contractedBorrowed, .helperDestroyer sets]) = .unknown := by
  simp [evalMemberInvocation, classifyAsCallbackCandidate]

/-- Positive control: a closed set of contracted borrowed candidates certifies
`Safe`. -/
theorem all_contracted_borrowed_certifies_safe (cs : List CandidateDecl)
    (h : ∀ c ∈ cs, c = .contractedBorrowed) :
    evalMemberInvocation (.closed cs) = .safe := by
  unfold evalMemberInvocation
  have hall : cs.all (fun c => classifyAsCallbackCandidate c == .identity) = true := by
    apply List.all_eq_true.mpr
    intro c hc
    rw [h c hc]
    rfl
  simp [hall]

/-- Positive control: a closed empty callback member set invokes nothing and
certifies `Safe`. -/
theorem empty_closed_member_set_certifies_safe :
    evalMemberInvocation (.closed []) = .safe := rfl

/-! ## 5. Direct call vs. callback candidate asymmetry -/

/-- Direct-call evaluation of a declaration at frame depth 1, composing
`compose` for a contracted helper destroyer. -/
def evalDirectCall (decl : CandidateDecl) (links : List (Fate × Obj)) : AnalysisStatus :=
  match decl with
  | .uncontracted => .unknown
  | .helperDestroyer sets =>
    match compose 1 sets links with
    | some _ => .safe
    | none => .unknown
  | .contractedBorrowed => .safe
  | .contractedEffectful => .safe
  | .plainMemberPath false =>
    match statesOnly links with
    | some _ => .safe
    | none => .unknown
  | .plainMemberPath true => .unknown

/-- A direct call of an uncontracted helper destroyer always refuses. -/
theorem direct_call_uncontracted_helper_refuses (links : List (Fate × Obj)) :
    evalDirectCall .uncontracted links = .unknown := rfl

/-- Positive control: a direct call of a contracted helper destroyer over
closed empty run sets with no conflicting links certifies `Safe`. -/
theorem direct_call_contracted_helper_destroyer_closed_empty_safe
    (sets : List RunSet) (h : ∀ s ∈ sets, s = .closed []) :
    evalDirectCall (.helperDestroyer sets) [] = .safe := by
  have hall : sets.all invokesNothing = true := by
    apply List.all_eq_true.mpr
    intro s hs
    rw [h s hs]
    rfl
  simp [evalDirectCall, compose, statesOnly, hall]

/-- A direct call of a contracted helper destroyer with an open run set
refuses fail-closed. -/
theorem direct_call_contracted_helper_destroyer_open_refuses
    (sets : List RunSet) (links : List (Fate × Obj)) (h : RunSet.opened ∈ sets) :
    evalDirectCall (.helperDestroyer sets) links = .unknown := by
  have hfalse : sets.all invokesNothing = false := by
    cases hall : sets.all invokesNothing
    · rfl
    · have := List.all_eq_true.mp hall _ h
      simp [invokesNothing] at this
  simp [evalDirectCall, compose, hfalse]

/-- A direct call of a contracted helper destroyer without run facts refuses
fail-closed. -/
theorem direct_call_contracted_helper_destroyer_unread_refuses
    (sets : List RunSet) (links : List (Fate × Obj)) (h : RunSet.unread ∈ sets) :
    evalDirectCall (.helperDestroyer sets) links = .unknown := by
  have hfalse : sets.all invokesNothing = false := by
    cases hall : sets.all invokesNothing
    · rfl
    · have := List.all_eq_true.mp hall _ h
      simp [invokesNothing] at this
  simp [evalDirectCall, compose, hfalse]

/-- The card's exact boundary asymmetry: a contracted helper destroyer with
closed empty run sets certifies `Safe` at a direct call, yet registering the
very same declaration as a callback member candidate stays `Unknown` (never
`Safe`). -/
theorem helper_destroyer_direct_vs_candidate_asymmetry :
    evalDirectCall (.helperDestroyer [.closed []]) [] = .safe ∧
    evalMemberInvocation (.closed [.helperDestroyer [.closed []]]) = .unknown := by
  decide

/-! ## 6. Concrete conformance witness -/

/-- Concrete end-to-end witness exercising negative fail-closed controls and
positive controls together. -/
theorem concrete_member_path_helper_as_candidate_witness :
    -- Negative controls: uncontracted & contracted helper destroyers as candidates refuse.
    evalMemberInvocation (.closed [.uncontracted]) = .unknown ∧
    evalMemberInvocation (.closed [.contractedBorrowed, .uncontracted]) = .unknown ∧
    evalMemberInvocation (.closed [.helperDestroyer [.closed []]]) = .unknown ∧
    evalMemberInvocation (.closed [.contractedBorrowed, .helperDestroyer [.closed []]]) = .unknown ∧
    evalMemberInvocation .open_ = .unknown ∧
    evalDirectCall .uncontracted [] = .unknown ∧
    -- Positive controls: contracted borrowed candidate & direct helper call certify Safe.
    evalMemberInvocation (.closed [.contractedBorrowed]) = .safe ∧
    evalDirectCall (.helperDestroyer [.closed []]) [] = .safe ∧
    evalDirectCall .contractedBorrowed [] = .safe := by
  decide

end QCore.MemberPathHelperAsCandidate
