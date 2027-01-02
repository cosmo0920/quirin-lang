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

import QCore.OutSlotCallWriteFresh

/-!
# Fail-closed out-slot poisoning on fresh local actuals (card OUT-SLOT-CALL-WRITE-FRESH-ACTUAL)

Boundary formalization for conformance card `OUT-SLOT-CALL-WRITE-FRESH-ACTUAL`
(`docs/reviews/r0_3/acceptance_matrix.json`), extending `QCore.OutSlotCallWrite`
(rule 11r(8)) and `QCore.OutSlotCallWriteFresh` (rule 11r(9)).

## Decision recorded

Rule 11r(9) (`OUT-SLOT-CALL-WRITE-FRESH-OBJECT`) spares only a *clean* fresh
local passed at a position the call's own contract *releases* (`spares c
released = c && released`). Every other call receiving a local pointer to a
body-allocated object while an out-slot `*out` is bound stays **refused**
(poisons the bound slot to `.ambiguous` and publishes no out-slot summary):

* an **uncontracted** call (`contracted = false`) receiving a fresh local
  pointer while `*out` is bound always poisons;
* a contracted **non-releasing (`Borrowed`)** call (such as
  `memcpy(data, src, n)`, `memset(data, 0, n)`, or `x_obj_use(o)`) receiving a
  fresh local pointer while `*out` is bound always poisons, even when the local
  is clean (`clean = true, released = false`);
* a contracted call receiving an **unclean** fresh local (a local stored into
  `*out`, constructed with a caller address, copied, address-taken, or with a
  pointer-member read/store) always poisons even at a releasing position.

Conversely, a contracted `Borrowed` initializer called on the fresh local
**before** `*out = data;` runs while the slot is `.unwritten`, so it leaves the
slot `.unwritten`; the subsequent `*out = data;` binds `.bound s`, which
publishes the out-slot summary (`publishesOutSummary`).

## What is proved

* **Call-step transfer** (`callTransfer`, `callTransfer_sound`): models both
  contracted and uncontracted calls over `Abs` and proves soundness against the
  concrete slot effect (`effect'`).
* **Fail-closed refusal theorems** (`uncontracted_fresh_actual_poisons`,
  `borrowed_write_fresh_actual_poisons`, `clean_fresh_non_releasing_poisons`,
  `unclean_fresh_actual_poisons`, `stored_fresh_local_is_not_clean`): every
  unframed/uncontracted/non-releasing/unclean fresh actual poisons a bound slot
  and publishes no out-slot summary (`poisoned_publishes_no_summary`).
* **Two-step sequence theorems** (`exec`, `exec_sound`,
  `borrowed_init_before_store_delivers_bound`,
  `borrowed_init_before_store_publishes_summary`,
  `clean_fresh_release_after_store_keeps_bound`,
  `uncontracted_call_after_store_poisons`,
  `borrowed_write_after_store_poisons`,
  `unclean_local_after_store_poisons`): contrasts clean pre-store initialization
  + out-slot delivery against post-store poisoning.
* **Unsoundness of unframed fresh-actual exemption**
  (`optimistic_unframed_fresh_actual_is_unsound`): blindly sparing a fresh
  local at a non-releasing or uncontracted call breaks `admits` when the callee
  writes through a reachable pointer to the bound slot.
* **Conformance vectors** (`conformanceVectors`, `conformance_vectors_hold`):
  executable decision table matching the Rust integration suite
  `crates/qcore-c-gateway/tests/out_slot_call_write_fresh_actual.rs`.
-/

namespace QCore.OutSlotCallWriteFreshActual

open QCore.OutSlotCallWrite
open QCore.OutSlotCallWriteFresh

/-- Whether a call poisons a bound out-slot: any uncontracted call poisons
fail-closed; a contracted call uses rule 11r(8)/11r(9)'s `writes'`. -/
def callPoisons (contracted : Bool) (actuals : List Actual) : Bool :=
  !contracted || writes' actuals

/-- Abstract transfer for one call (contracted or uncontracted) on one
sanctioned out-slot. An uncontracted call poisons any bound slot; a contracted
call delegates to `transfer'`. An `.unwritten` slot remains `.unwritten` when
contracted (no tracked obligation transferred into it), and stays non-bound. -/
def callTransfer (contracted : Bool) (actuals : List Actual) : Abs → Abs
  | .bound s => if callPoisons contracted actuals then .ambiguous else .bound s
  | a => a

/-- Whether a final abstract slot state may publish an out-slot delivery
summary (only a uniquely `.bound s` slot publishes; `.unwritten` and
`.ambiguous` publish none). -/
def publishesOutSummary : Abs → Bool
  | .bound _ => true
  | .unwritten | .ambiguous => false

/-- Concrete call paired with whether the callee has a validated contract. -/
structure CallStep where
  contracted : Bool
  call : Call'

/-- Premise for a `CallStep`: when the callee is contracted, `OutSlotCallWriteFresh.Premises`
holds (every spared actual designates no caller slot object). An uncontracted
callee carries no premise at all. -/
def CallStepPremises (cs : CallStep) : Prop :=
  cs.contracted = true → OutSlotCallWriteFresh.Premises cs.call

theorem callTransfer_agrees_when_contracted (actuals : List Actual) (a : Abs) :
    callTransfer true actuals a = transfer' actuals a := by
  cases a <;> simp [callTransfer, callPoisons, transfer']

theorem callTransfer_uncontracted_poisons (actuals : List Actual) (s : Nat) :
    callTransfer false actuals (.bound s) = .ambiguous := by
  simp [callTransfer, callPoisons]

theorem callTransfer_sound (orig v : Val) (a : Abs) (cs : CallStep)
    (h : CallStepPremises cs) (hv : admits orig a v) :
    admits orig (callTransfer cs.contracted (classes' cs.call) a) (effect' cs.call v) := by
  cases hc : cs.contracted with
  | true =>
    rw [callTransfer_agrees_when_contracted]
    exact OutSlotCallWriteFresh.transfer_sound orig v a cs.call (h hc) hv
  | false =>
    cases a with
    | unwritten =>
      simp only [callTransfer]
      unfold effect'
      split
      · exact Or.inr ⟨cs.call.d, rfl⟩
      · exact hv
    | bound s =>
      simp [callTransfer, callPoisons, admits]
    | ambiguous =>
      simp [callTransfer, admits]

/-! ## Fail-closed refusal of unframed, non-releasing, and unclean fresh actuals -/

/-- An uncontracted call receiving a fresh local pointer (even a clean one)
poisons a bound out-slot. -/
theorem uncontracted_fresh_actual_poisons (c released : Bool) (s : Nat) :
    callTransfer false [.local c released] (.bound s) = .ambiguous := by
  simp [callTransfer, callPoisons]

/-- A contracted non-releasing (`Borrowed`) writing call (e.g. `memcpy(data, src, n)`
or `memset(data, 0, n)`) receiving a fresh local pointer alongside excluded
actuals poisons a bound out-slot, regardless of whether the local is clean. -/
theorem borrowed_write_fresh_actual_poisons (c : Bool) (s : Nat) :
    callTransfer true [.local c false, .base (.constPointee .scalar), .base .scalar] (.bound s)
      = .ambiguous := by
  simp [callTransfer, callPoisons, writes', spared, spares, excluded, constPointeeExcluded]

/-- Even a single clean fresh local at a non-releasing position (`x_obj_use(o)`)
poisons a bound out-slot. -/
theorem clean_fresh_non_releasing_poisons (s : Nat) :
    callTransfer true [.local true false] (.bound s) = .ambiguous := by
  simp [callTransfer, callPoisons, writes', spared, spares]

/-- An unclean fresh local (e.g. constructed with an address, copied,
address-taken, pointer-member read, or stored into `*out`) poisons a bound
out-slot even at a releasing position. -/
theorem unclean_fresh_actual_poisons (released : Bool) (s : Nat) :
    callTransfer true [.local false released] (.bound s) = .ambiguous := by
  simp [callTransfer, callPoisons, writes', spared, spares]

/-- Storing a fresh local into `*out = data` records a `Mention.other` mention,
which disqualifies the local from `clean` regardless of its source. -/
theorem stored_fresh_local_is_not_clean (src : Source) (before after : List Mention) :
    clean src (before ++ [Mention.other] ++ after) = false := by
  simp [clean, List.all_append, Mention.allowed]

/-- A poisoned slot publishes no out-slot summary. -/
theorem poisoned_publishes_no_summary :
    publishesOutSummary .ambiguous = false := rfl

/-! ## Two-step sequence model: pre-store borrowed init vs. post-store call -/

/-- A single abstract step in a function body over one sanctioned out-slot. -/
inductive Step where
  | call (contracted : Bool) (actuals : List Actual)
  | storeSlot (site : Nat)
  deriving DecidableEq, Repr

/-- Abstract transfer of one step. `storeSlot s` binds an `.unwritten` slot to
`.bound s` and fails closed to `.ambiguous` on a second store; a call applies
`callTransfer`. -/
def stepTransfer : Step → Abs → Abs
  | .call contracted actuals, a => callTransfer contracted actuals a
  | .storeSlot s, .unwritten => .bound s
  | .storeSlot _, .bound _ => .ambiguous
  | .storeSlot _, .ambiguous => .ambiguous

/-- Execute a list of steps in order. -/
def exec (steps : List Step) (a : Abs) : Abs :=
  steps.foldl (fun acc st => stepTransfer st acc) a

/-- Concrete step corresponding to `Step`. -/
inductive ConcreteStep where
  | call (cs : CallStep)
  | storeSlot (site : Nat)

def ConcreteStep.toAbs : ConcreteStep → Step
  | .call cs => .call cs.contracted (classes' cs.call)
  | .storeSlot s => .storeSlot s

def ConcreteStep.effect : ConcreteStep → Val → Val
  | .call cs, v => effect' cs.call v
  | .storeSlot s, _ => .site s

def ConcreteStep.premises : ConcreteStep → Prop
  | .call cs => CallStepPremises cs
  | .storeSlot _ => True

theorem step_sound (orig v : Val) (a : Abs) (st : ConcreteStep)
    (h : st.premises) (hv : admits orig a v) :
    admits orig (stepTransfer st.toAbs a) (st.effect v) := by
  cases st with
  | call cs =>
    exact callTransfer_sound orig v a cs h hv
  | storeSlot s =>
    cases a with
    | unwritten => simp [ConcreteStep.toAbs, ConcreteStep.effect, stepTransfer, admits]
    | bound _ => simp [ConcreteStep.toAbs, ConcreteStep.effect, stepTransfer, admits]
    | ambiguous => simp [ConcreteStep.toAbs, ConcreteStep.effect, stepTransfer, admits]

/-- Soundness of a single-store sequence `[preCall, storeSlot s, postCall]`
starting from `.unwritten`: every concrete execution satisfying the post-store
call premises lands in the concretization of `exec`. -/
theorem sequence_sound (orig : Val) (pre post : CallStep) (s : Nat)
    (hpost : CallStepPremises post) :
    let aFinal := exec
      [.call pre.contracted (classes' pre.call), .storeSlot s,
       .call post.contracted (classes' post.call)] .unwritten
    let vFinal := effect' post.call (.site s)
    admits orig aFinal vFinal := by
  have h3 : admits orig (.bound s) (.site s) := rfl
  change admits orig (callTransfer post.contracted (classes' post.call) (.bound s)) (effect' post.call (.site s))
  exact callTransfer_sound orig (.site s) (.bound s) post hpost h3

/-- **Positive control**: a contracted `Borrowed` initializer (`memcpy(data, src, n)`)
called on a fresh body-allocated object *before* `*out = data;` leaves the slot
`.unwritten`, and `*out = data;` delivers `.bound s`. -/
theorem borrowed_init_before_store_delivers_bound (c : Bool) (s : Nat) :
    exec
      [.call true [.local c false, .base (.constPointee .scalar), .base .scalar],
       .storeSlot s]
      .unwritten = .bound s := by
  simp [exec, stepTransfer, callTransfer]

/-- **Positive control**: pre-store borrowed initialization followed by
`*out = data;` publishes the out-slot summary. -/
theorem borrowed_init_before_store_publishes_summary (c : Bool) (s : Nat) :
    publishesOutSummary
      (exec
        [.call true [.local c false, .base (.constPointee .scalar), .base .scalar],
         .storeSlot s]
        .unwritten) = true := by
  rw [borrowed_init_before_store_delivers_bound]
  rfl

/-- **Positive control (rule 11r(9) boundary)**: a clean fresh local used by a
contracted borrowed initializer before `*out = data;` and released by a
contracted destructor after `*out = data;` keeps `.bound s`. -/
theorem clean_fresh_release_after_store_keeps_bound (s : Nat) :
    exec
      [.call true [.local true false], .storeSlot s, .call true [.local true true]]
      .unwritten = .bound s := by
  simp [exec, stepTransfer, callTransfer, callPoisons, writes', spared, spares]

/-- **Negative control**: an uncontracted call passing a fresh local *after*
`*out = data;` poisons the slot to `.ambiguous` and publishes no summary. -/
theorem uncontracted_call_after_store_poisons (c released : Bool) (s : Nat) :
    exec [.storeSlot s, .call false [.local c released]] .unwritten = .ambiguous ∧
      publishesOutSummary (exec [.storeSlot s, .call false [.local c released]] .unwritten)
        = false := by
  simp [exec, stepTransfer, callTransfer, callPoisons, publishesOutSummary]

/-- **Negative control**: a contracted `Borrowed` writing call
(`memcpy(data, src, n)`) passing a fresh local *after* `*out = data;` poisons
the slot to `.ambiguous` and publishes no summary. -/
theorem borrowed_write_after_store_poisons (c : Bool) (s : Nat) :
    let steps :=
      [.storeSlot s,
       .call true [.local c false, .base (.constPointee .scalar), .base .scalar]]
    exec steps .unwritten = .ambiguous ∧
      publishesOutSummary (exec steps .unwritten) = false := by
  simp [exec, stepTransfer, callTransfer, callPoisons, writes', spared, spares,
    excluded, constPointeeExcluded, publishesOutSummary]

/-- **Negative control**: an unclean fresh local (e.g. constructed with caller
memory, copied, or stored into `*out`) passed *after* `*out = data;` poisons
the slot even when released. -/
theorem unclean_local_after_store_poisons (released : Bool) (s : Nat) :
    let steps := [.storeSlot s, .call true [.local false released]]
    exec steps .unwritten = .ambiguous ∧
      publishesOutSummary (exec steps .unwritten) = false := by
  simp [exec, stepTransfer, callTransfer, callPoisons, writes', spared, spares,
    publishesOutSummary]

/-! ## Unsoundness of an optimistic unframed fresh-actual exemption -/

/-- A hypothetical optimistic transfer that spares any `.local` actual at a
non-releasing (`Borrowed`) call without checking cleanliness or a write frame. -/
def optimisticSpared : Actual → Bool
  | .base r => excluded r
  | .local _ _ => true

def optimisticWrites (actuals : List Actual) : Bool :=
  actuals.any fun a => !optimisticSpared a

def optimisticTransfer (actuals : List Actual) : Abs → Abs
  | .bound s => if optimisticWrites actuals then .ambiguous else .bound s
  | a => a

/-- **Unsoundness witness**: sparing an unframed fresh local actual at a
non-releasing call is unsound. A fresh local whose object holds a caller
pointer (or is not clean, so `Premises` holds vacuously because `spared = false`)
can let the callee overwrite the bound out-slot with `.data d` while
`optimisticTransfer` still claims `.bound s`. -/
theorem optimistic_unframed_fresh_actual_is_unsound :
    ∃ (c : Call') (orig v : Val) (s : Nat),
      OutSlotCallWriteFresh.Premises c ∧
      admits orig (.bound s) v ∧
      ¬ admits orig (optimisticTransfer (classes' c) (.bound s)) (effect' c v) := by
  refine ⟨⟨[(.local false false, true)], 0⟩, .data 1, .site 7, 7, ?_, rfl, ?_⟩
  · constructor
    intro p hp hx
    simp at hp
    subst hp
    simp [spared, spares] at hx
  · simp [optimisticTransfer, optimisticWrites, optimisticSpared, classes',
      admits, effect', designatesSlot']

/-! ## Conformance decision vectors -/

/-- Decision vectors mirroring the standalone Rust integration suite
`crates/qcore-c-gateway/tests/out_slot_call_write_fresh_actual.rs`:
`(steps, expectedPublishesOutSummary)`. -/
def conformanceVectors : List (List Step × Bool) := [
  -- Positive: contracted borrowed memcpy(data, src, n) before *out = data
  ([.call true [.local false false, .base (.constPointee .scalar), .base .scalar],
    .storeSlot 0], true),
  -- Positive: contracted borrowed memset(data, 0, n) before *out = data
  ([.call true [.local false false, .base .scalar, .base .scalar],
    .storeSlot 0], true),
  -- Positive: clean fresh local used before *out = data and released after
  ([.call true [.local true false], .storeSlot 0, .call true [.local true true]], true),
  -- Negative: uncontracted write call on fresh data after *out = data
  ([.storeSlot 0, .call false [.local false false]], false),
  -- Negative: contracted borrowed memcpy(data, src, n) after *out = data
  ([.storeSlot 0,
    .call true [.local false false, .base (.constPointee .scalar), .base .scalar]], false),
  -- Negative: contracted borrowed memset(data, 0, n) after *out = data
  ([.storeSlot 0, .call true [.local false false, .base .scalar, .base .scalar]], false),
  -- Negative: contracted non-releasing x_obj_use(o) on clean fresh local after *out = data
  ([.storeSlot 0, .call true [.local true false], .call true [.local true true]], false),
  -- Negative: unclean fresh local (constructed with caller address / copied) released after *out = data
  ([.storeSlot 0, .call true [.local false true]], false)
]

theorem conformance_vectors_hold :
    conformanceVectors.all (fun (steps, expected) =>
      publishesOutSummary (exec steps .unwritten) == expected) = true := by
  decide

end QCore.OutSlotCallWriteFreshActual
