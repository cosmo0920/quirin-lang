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
# Fail-closed singly linked `_next` chain boundary (`CTX-C4-NEXT-CHAIN-FAMILY`)

Formalizes the fail-closed conformance boundary for card
**CTX-C4-NEXT-CHAIN-FAMILY** (singly linked `_next` chain traversal, head insert
with link store, whole-chain free, and member release):

1. **Four-value verdict lattice (§L21.2)**:
   `safe < pending < unknown < unsafe_`, with monotone join `joinVerdict`.
   Once any non-`safe` condition arises, no subsequent step can certify `safe`.
2. **Fail-closed singly linked head-insert**:
   * Inserting an owned node via a double-pointer head (`node->next = *head;
     *head = node;` or missing-link `*head = node;`), via an untracked struct
     head (`ctx_head->_next = thctx->contexts; thctx->contexts = ctx_head;`),
     or via a static/global head (`node->next = static_head; static_head =
     node;`) is unmodeled and refuses fail-closed (`unknown`), never certifying
     `safe`.
   * Even on a locally owned container (`thctx = q_alloc(...)`), reading
     `thctx->contexts` on the right-hand side of `ctx_head->_next =
     thctx->contexts` is an unmodeled indirect memory access (`unknown`), and
     omitting the link store (`thctx->contexts = n2;` overwriting `n1`) leaves
     the displaced node live and leaks (`unsafe_`, never `safe`).
   * Freeing a locally owned container under `P-B08-SHALLOW` does not
     cascade-release linked child nodes, so any live child leaks (`unsafe_`,
     never `safe`).
3. **Fail-closed whole-chain free, traversal, and member release**:
   * A singly linked whole-chain free loop (`while (cur) { next = cur->next;
     q_free(cur); cur = next; }`, with or without inner `q_free(cur->ssl)`)
     is outside rule 5l's circular `mk_list` header family and refuses
     fail-closed (`unknown`), never discharging ownership or certifying `safe`.
   * Singly linked `_next` traversal (`while (cur) { ... cur = cur->_next; }`)
     and member release through an unmodeled chain node (`q_free(cur->ssl)`)
     refuse fail-closed (`unknown`), never `safe`.
4. **Positive controls**:
   * Direct `struct node *n = q_alloc(...); if (n) q_free(n);` certifies
     `Verdict.safe`.
   * Direct `struct node *n = q_alloc(...); n->fd = fd; n->next = 0; q_free(n);`
     certifies `Verdict.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/aggregate_store.rs`
* `crates/qcore-c-gateway/src/legacy_classify.rs`
* `crates/qcore-c-gateway/src/legacy_list_iteration.rs`
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
* `crates/qcore-c-gateway/tests/ctx_next_chain_family.rs`
-/

namespace QCore.CtxNextChainFamily

/-! ## 1. Four-value verdict lattice (§L21.2) -/

/-- Four-value verdict: `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Rank in the §L21.2 verdict order. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Join of two verdicts: `Safe < Pending < Unknown < Unsafe`. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_safe_left (v : Verdict) : joinVerdict .safe v = v := by
  cases v <;> rfl

theorem joinVerdict_safe_right (v : Verdict) : joinVerdict v .safe = v := by
  cases v <;> rfl

theorem joinVerdict_eq_safe_iff {a b : Verdict} :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict, verdictRank]

theorem joinVerdict_ne_safe_left {a b : Verdict} (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro heq
  exact h (joinVerdict_eq_safe_iff.mp heq).1

theorem joinVerdict_ne_safe_right {a b : Verdict} (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro heq
  exact h (joinVerdict_eq_safe_iff.mp heq).2

/-! ## 2. Chain owners, insert shapes, and program steps -/

/-- Provenance of a singly linked chain head. -/
inductive ChainOwner where
  /-- Double-pointer parameter (`struct node **head`, `*head = node`). -/
  | untrackedDoublePtr
  /-- Field of an untracked/formal/keyed-slot struct (`thctx->contexts`). -/
  | untrackedStructField
  /-- File-scope static/global head pointer (`static_head`). -/
  | staticGlobalHead
  /-- Field of a locally allocated owned struct (`thctx->contexts` under B08). -/
  | ownedLocalStructField
  deriving DecidableEq, Repr

/-- Whether a head-insert links the previous head into `node->_next`. -/
inductive InsertShape where
  /-- Full head-insert (`node->_next = head; head = node;`). -/
  | withNextLink
  /-- Missing link store (`head = node;`, displacing any previous head). -/
  | missingNextLink
  deriving DecidableEq, Repr

/-- Abstract steps in a function manipulating a singly linked `_next` chain. -/
inductive ChainStep where
  /-- Allocate a fresh owned node (`struct node *n = q_alloc(...)`). -/
  | allocNode (site : Nat)
  /-- Allocate a fresh owned container (`struct thread_ctx *thctx = q_alloc(...)`). -/
  | allocContainer (site : Nat)
  /-- Directly release a live owned allocation (`q_free(p)`). -/
  | freeDirect (site : Nat)
  /-- Admitted B08 scalar field write + NULL clear of `next` on a live owned node. -/
  | writeScalarAndClearNext (site : Nat)
  /-- Singly linked head-insert of an owned node into a chain head. -/
  | headInsert (owner : ChainOwner) (shape : InsertShape) (nodeSite : Nat)
  /-- Singly linked whole-chain free loop (`while (cur) { next = cur->next; ... q_free(cur); cur = next; }`). -/
  | wholeChainFreeLoop (releasesMember : Bool)
  /-- Singly linked `_next` traversal loop (`while (cur) { ... cur = cur->_next; }`). -/
  | nextChainTraversal
  /-- Releasing a member (`cur->ssl`) reached through an unmodeled chain node. -/
  | memberReleaseFromChainNode
  /-- Releasing a locally owned container under `P-B08-SHALLOW` (does not cascade). -/
  | shallowContainerFree (containerSite : Nat)
  deriving DecidableEq, Repr

/-! ## 3. Abstract state and fail-closed transition semantics -/

/-- Abstract analysis state tracking verdict, live owned sites, and a single
    shallow B08 head-field link on a locally owned container. -/
structure ChainState where
  status : Verdict
  ownedLive : List Nat
  shallowHeadLink : Option Nat
  deriving DecidableEq, Repr

/-- Initial state at function entry. -/
def initState : ChainState :=
  { status := .safe, ownedLive := [], shallowHeadLink := none }

/-- Remove all occurrences of `site` from a list of live sites. -/
def removeSite (site : Nat) : List Nat → List Nat
  | [] => []
  | x :: xs => if x = site then removeSite site xs else x :: removeSite site xs

/-- Join `v` into the state's verdict. -/
def withVerdict (st : ChainState) (v : Verdict) : ChainState :=
  { st with status := joinVerdict st.status v }

/-- Fail-closed step for a singly linked head-insert.
    * Untracked double-pointer, untracked struct field, and static/global head
      always refuse fail-closed (`unknown`), never certifying `safe`.
    * On a locally owned container, `withNextLink` requires reading `thctx->contexts`
      on the RHS of `node->_next = thctx->contexts`, which is an unmodeled
      indirect memory access (`unknown`).
    * On a locally owned container, `missingNextLink` (`thctx->contexts = node`)
      records a shallow B08 field link; overwriting an existing link leaves the
      displaced node in `ownedLive` so it leaks unless explicitly freed. -/
def stepHeadInsert (st : ChainState) (owner : ChainOwner) (shape : InsertShape)
    (nodeSite : Nat) : ChainState :=
  match owner, shape with
  | .untrackedDoublePtr, _ => withVerdict st .unknown
  | .untrackedStructField, _ => withVerdict st .unknown
  | .staticGlobalHead, _ => withVerdict st .unknown
  | .ownedLocalStructField, .withNextLink => withVerdict st .unknown
  | .ownedLocalStructField, .missingNextLink =>
    { st with shallowHeadLink := some nodeSite }

/-- Execute one abstract step. -/
def step (st : ChainState) : ChainStep → ChainState
  | .allocNode site =>
    { st with ownedLive := site :: st.ownedLive }
  | .allocContainer site =>
    { st with ownedLive := site :: st.ownedLive }
  | .freeDirect site =>
    if site ∈ st.ownedLive then
      { st with
        ownedLive := removeSite site st.ownedLive
        shallowHeadLink :=
          if st.shallowHeadLink = some site then none else st.shallowHeadLink }
    else
      withVerdict st .unknown
  | .writeScalarAndClearNext site =>
    if site ∈ st.ownedLive then st else withVerdict st .unknown
  | .headInsert owner shape nodeSite =>
    stepHeadInsert st owner shape nodeSite
  | .wholeChainFreeLoop _ =>
    -- Outside rule 5l's circular `mk_list` header family: pointer-field step
    -- (`cur->next`) and untracked release refuse fail-closed (`unknown`).
    withVerdict st .unknown
  | .nextChainTraversal =>
    -- Pointer-field traversal (`cur = cur->_next`) outside rule 5l refuses fail-closed.
    withVerdict st .unknown
  | .memberReleaseFromChainNode =>
    -- Releasing `cur->ssl` through an unmodeled chain node refuses fail-closed.
    withVerdict st .unknown
  | .shallowContainerFree containerSite =>
    -- `P-B08-SHALLOW`: freeing the container releases only `containerSite`,
    -- never any linked child node in `ownedLive`.
    if containerSite ∈ st.ownedLive then
      { st with ownedLive := removeSite containerSite st.ownedLive }
    else
      withVerdict st .unknown

/-- Run a sequence of steps. -/
def runSteps (st : ChainState) : List ChainStep → ChainState
  | [] => st
  | s :: rest => runSteps (step st s) rest

/-- Finalize verdict at function exit: any remaining live owned allocation
    diagnoses a leak (`unsafe_`). -/
def finalize (st : ChainState) : Verdict :=
  if st.ownedLive.isEmpty then st.status else joinVerdict st.status .unsafe_

/-- Evaluate a whole program from `initState`. -/
def evalProgram (prog : List ChainStep) : Verdict :=
  finalize (runSteps initState prog)

/-! ## 4. Monotonicity and fail-closed helper lemmas -/

theorem stepHeadInsert_preserves_non_safe (st : ChainState) (owner : ChainOwner)
    (shape : InsertShape) (nodeSite : Nat) (h : st.status ≠ .safe) :
    (stepHeadInsert st owner shape nodeSite).status ≠ .safe := by
  cases owner <;> cases shape <;>
    simp [stepHeadInsert, withVerdict] <;>
    first | exact joinVerdict_ne_safe_left h | exact h

theorem step_preserves_non_safe (st : ChainState) (s : ChainStep)
    (h : st.status ≠ .safe) :
    (step st s).status ≠ .safe := by
  cases s with
  | allocNode _ | allocContainer _ => exact h
  | freeDirect site =>
    by_cases hm : site ∈ st.ownedLive <;> simp [step, hm, withVerdict]
    · exact h
    · exact joinVerdict_ne_safe_left h
  | writeScalarAndClearNext site =>
    by_cases hm : site ∈ st.ownedLive <;> simp [step, hm, withVerdict]
    · exact h
    · exact joinVerdict_ne_safe_left h
  | headInsert owner shape nodeSite =>
    exact stepHeadInsert_preserves_non_safe st owner shape nodeSite h
  | wholeChainFreeLoop _ | nextChainTraversal | memberReleaseFromChainNode =>
    simp [step, withVerdict]
    exact joinVerdict_ne_safe_left h
  | shallowContainerFree containerSite =>
    by_cases hm : containerSite ∈ st.ownedLive <;> simp [step, hm, withVerdict]
    · exact h
    · exact joinVerdict_ne_safe_left h

theorem runSteps_preserves_non_safe (st : ChainState) (prog : List ChainStep)
    (h : st.status ≠ .safe) :
    (runSteps st prog).status ≠ .safe := by
  induction prog generalizing st with
  | nil => exact h
  | cons s rest ih => exact ih (step st s) (step_preserves_non_safe st s h)

theorem finalize_ne_safe_of_status (st : ChainState) (h : st.status ≠ .safe) :
    finalize st ≠ .safe := by
  unfold finalize
  split
  · exact h
  · exact joinVerdict_ne_safe_left h

theorem finalize_ne_safe_of_live_owned (st : ChainState) (h : st.ownedLive ≠ []) :
    finalize st ≠ .safe := by
  unfold finalize
  have hempty : st.ownedLive.isEmpty = false := by
    cases hlive : st.ownedLive with
    | nil => exact absurd hlive h
    | cons _ _ => rfl
  simp [hempty]
  exact joinVerdict_ne_safe_right (by decide)

theorem removeSite_mem_of_ne {site target : Nat} {xs : List Nat}
    (hne : target ≠ site) (hmem : target ∈ xs) :
    target ∈ removeSite site xs := by
  induction xs with
  | nil => cases hmem
  | cons x rest ih =>
    simp only [List.mem_cons] at hmem
    rcases hmem with rfl | hrest
    · simp [removeSite, hne]
    · by_cases hx : x = site
      · simp [removeSite, hx]
        exact ih hrest
      · simp [removeSite, hx]
        exact Or.inr (ih hrest)

/-! ## 5. Negative fail-closed theorems -/

/-- Negative control 1: singly linked head-insert through a double-pointer
    head (`node->next = *head; *head = node;` or missing-link `*head = node;`)
    with an owned node never certifies `safe`. -/
theorem unmodeled_head_insert_double_ptr_never_safe (site : Nat)
    (shape : InsertShape) (tail : List ChainStep) :
    evalProgram (.allocNode site :: .headInsert .untrackedDoublePtr shape site :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  cases shape <;> simp [initState, step, stepHeadInsert, withVerdict, joinVerdict, verdictRank]

/-- Negative control 2: singly linked head-insert into an untracked struct
    field (`ctx_head->_next = thctx->contexts; thctx->contexts = ctx_head;`)
    with an owned node never certifies `safe`. -/
theorem unmodeled_head_insert_untracked_struct_never_safe (site : Nat)
    (shape : InsertShape) (tail : List ChainStep) :
    evalProgram (.allocNode site :: .headInsert .untrackedStructField shape site :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  cases shape <;> simp [initState, step, stepHeadInsert, withVerdict, joinVerdict, verdictRank]

/-- Negative control 3: singly linked head-insert into a file-scope static or
    global head pointer with an owned node never certifies `safe`. -/
theorem unmodeled_head_insert_static_head_never_safe (site : Nat)
    (shape : InsertShape) (tail : List ChainStep) :
    evalProgram (.allocNode site :: .headInsert .staticGlobalHead shape site :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  cases shape <;> simp [initState, step, stepHeadInsert, withVerdict, joinVerdict, verdictRank]

/-- Negative control 4: even on a locally owned container, `node->_next =
    thctx->contexts; thctx->contexts = node;` reads `thctx->contexts` on the
    RHS and refuses fail-closed (`unknown`), never `safe`. -/
theorem owned_container_head_insert_with_link_never_safe (cSite nSite : Nat)
    (tail : List ChainStep) :
    evalProgram
      ( .allocContainer cSite
      :: .allocNode nSite
      :: .headInsert .ownedLocalStructField .withNextLink nSite
      :: tail ) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, stepHeadInsert, withVerdict, joinVerdict, verdictRank]

/-- Negative control 5: overwriting a locally owned container's head field
    without linking (`thctx->contexts = n1; thctx->contexts = n2;`) and freeing
    only `n2` and `thctx` leaks `n1` (`unsafe_`, never `safe`). -/
theorem missing_link_overwrite_on_owned_container_never_safe (cSite n1 n2 : Nat)
    (h12 : n1 ≠ n2) (h1c : n1 ≠ cSite) :
    evalProgram
      [ .allocContainer cSite
      , .allocNode n1
      , .headInsert .ownedLocalStructField .missingNextLink n1
      , .allocNode n2
      , .headInsert .ownedLocalStructField .missingNextLink n2
      , .freeDirect n2
      , .shallowContainerFree cSite
      ] ≠ .safe := by
  apply finalize_ne_safe_of_live_owned
  have hmem : n1 ∈ (runSteps initState
      [ .allocContainer cSite
      , .allocNode n1
      , .headInsert .ownedLocalStructField .missingNextLink n1
      , .allocNode n2
      , .headInsert .ownedLocalStructField .missingNextLink n2
      , .freeDirect n2
      , .shallowContainerFree cSite
      ]).ownedLive := by
    simp only [runSteps, step, stepHeadInsert, initState, List.mem_cons, List.not_mem_nil, or_false,
      true_or, ↓reduceIte]
    have h1 : n1 ∈ removeSite n2 [n2, n1, cSite] :=
      removeSite_mem_of_ne h12 (by simp)
    by_cases hc : cSite ∈ removeSite n2 [n2, n1, cSite]
    · simp only [hc, ↓reduceIte]
      exact removeSite_mem_of_ne h1c h1
    · simp only [hc, ↓reduceIte, withVerdict]
      exact h1
  intro hnil
  rw [hnil] at hmem
  cases hmem

/-- Negative control 6: freeing a locally owned container under `P-B08-SHALLOW`
    while a linked child node is still live leaks the child (never `safe`). -/
theorem shallow_container_free_with_live_child_never_safe (cSite nSite : Nat)
    (hne : nSite ≠ cSite) :
    evalProgram
      [ .allocContainer cSite
      , .allocNode nSite
      , .headInsert .ownedLocalStructField .missingNextLink nSite
      , .shallowContainerFree cSite
      ] ≠ .safe := by
  apply finalize_ne_safe_of_live_owned
  have hmem : nSite ∈ (runSteps initState
      [ .allocContainer cSite
      , .allocNode nSite
      , .headInsert .ownedLocalStructField .missingNextLink nSite
      , .shallowContainerFree cSite
      ]).ownedLive := by
    simp only [runSteps, step, stepHeadInsert, initState, List.mem_cons, List.not_mem_nil, or_false,
      or_true, ↓reduceIte]
    exact removeSite_mem_of_ne hne (by simp)
  intro hnil
  rw [hnil] at hmem
  cases hmem

theorem runSteps_append (st : ChainState) (xs ys : List ChainStep) :
    runSteps st (xs ++ ys) = runSteps (runSteps st xs) ys := by
  induction xs generalizing st with
  | nil => rfl
  | cons s rest ih => exact ih (step st s)

/-- Negative control 7: a singly linked whole-chain free loop (`while (cur) {
    next = cur->next; [if (cur->ssl) q_free(cur->ssl);] q_free(cur); cur =
    next; }`) refuses fail-closed (`unknown`) and never certifies `safe`, for
    any prefix and tail. -/
theorem whole_chain_free_loop_never_safe (prefixSteps tailSteps : List ChainStep)
    (releasesMember : Bool) :
    evalProgram (prefixSteps ++ .wholeChainFreeLoop releasesMember :: tailSteps) ≠ .safe := by
  unfold evalProgram
  rw [runSteps_append]
  simp only [runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp only [step, withVerdict]
  exact joinVerdict_ne_safe_right (by decide)

/-- Negative control 8: a singly linked `_next` traversal loop (`while (cur) {
    ... cur = cur->_next; }`) refuses fail-closed (`unknown`) and never
    certifies `safe`. -/
theorem next_chain_traversal_never_safe (tail : List ChainStep) :
    evalProgram (.nextChainTraversal :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, withVerdict, joinVerdict, verdictRank]

/-- Negative control 9: releasing a member (`cur->ssl`) through an unmodeled
    chain node refuses fail-closed (`unknown`) and never certifies `safe`. -/
theorem member_release_from_chain_node_never_safe (tail : List ChainStep) :
    evalProgram (.memberReleaseFromChainNode :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, withVerdict, joinVerdict, verdictRank]

/-! ## 6. Positive controls -/

/-- Positive control 1: direct `struct node *n = q_alloc(...); if (n)
    q_free(n);` certifies `Verdict.safe`. -/
theorem direct_alloc_free_certifies_safe (site : Nat) :
    evalProgram [.allocNode site, .freeDirect site] = .safe := by
  simp [evalProgram, runSteps, step, initState, removeSite, finalize]

/-- Positive control 2: direct `struct node *n = q_alloc(...); n->fd = fd;
    n->next = 0; q_free(n);` certifies `Verdict.safe`. -/
theorem direct_alloc_scalar_clear_next_free_certifies_safe (site : Nat) :
    evalProgram
      [ .allocNode site
      , .writeScalarAndClearNext site
      , .freeDirect site
      ] = .safe := by
  simp [evalProgram, runSteps, step, initState, removeSite, finalize]

end QCore.CtxNextChainFamily
