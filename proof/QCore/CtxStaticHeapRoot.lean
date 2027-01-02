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
# Fail-closed static-pointer heap root boundary (`CTX-C2-STATIC-HEAP-ROOT`)

Formalizes the fail-closed conformance boundary for card
**CTX-C2-STATIC-HEAP-ROOT** (rule 10f container root reachability for
`&G->F` where `G` is a static pointer to heap-allocated storage, without
the `P-CRR-STATIC-HEAP` premise):

1. **Four-value verdict lattice (§L21.2)**:
   `safe < pending < unknown < unsafe_`, joined monotonically by `joinVerdict`.
2. **Container root admission (`admitsRoot`)**:
   - `unreboundFormal` (`&h->list` / `h` for an unrebound formal or a derived
     local initialized from one, not released by the body) is admitted under
     the caller-supplied lifetime premise.
   - `staticObject` (`&g_obj` / `&g_obj.list`, static-storage object traversed
     only by `.`) is admitted under `P-CRR-STATIC`.
   - `staticPointerHeap` (`&g_ptr->list` where `static struct holder *g_ptr;`),
     `staticPointerDirect` (`g_ptr`), `staticObjectPointerField`
     (`&g_obj.ptr->list`), `localFromStaticPointer` (`local = g_ptr; &local->list`),
     `reboundFormal`, `releasedFormal`, `localObject`, `bodyAcquired`, and
     `other` have **no** discharge premise without `P-CRR-STATIC-HEAP` and are
     refused fail-closed (`unknown`, never `safe`).
3. **Publication and foreign-unlink boundary**:
   - Publishing an owned allocation into `&g_ptr->list` (`staticPointerHeap`)
     or any other non-admitted root transitions the state to `unknown` and
     never certifies `safe`, even with arbitrary subsequent steps (including
     a later `free`).
   - Foreign unlinking an element from `&g_ptr->list` (`staticPointerHeap`)
     refuses fail-closed (`unknown`, never `safe`).
   - Publishing an owned allocation into `unreboundFormal` (`&h->list`) or
     `staticObject` (`&g_obj.list`) discharges custody and certifies `safe`;
     unlinking a published allocation and freeing it also certifies `safe`,
     whereas freeing it while still published is `unsafe_` (release-after-escape).
-/

namespace QCore.CtxStaticHeapRoot

/-! ## 1. Four-value verdict lattice (§L21.2) -/

/-- Four-value verdict lattice: `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Monotone rank in the §L21.2 verdict lattice. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Lattice join `Safe < Pending < Unknown < Unsafe`. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≤ verdictRank b then b else a

theorem joinVerdict_eq_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

theorem joinVerdict_ne_safe_left {a : Verdict} (ha : a ≠ .safe) (b : Verdict) :
    joinVerdict a b ≠ .safe := by
  intro h
  exact ha ((joinVerdict_eq_safe_iff a b).mp h).1

theorem joinVerdict_ne_safe_right (a : Verdict) {b : Verdict} (hb : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro h
  exact hb ((joinVerdict_eq_safe_iff a b).mp h).2

/-! ## 2. Container root classification and premises -/

/-- Syntactic and storage-duration classification of a container root expression. -/
inductive RootKind where
  | unreboundFormal          -- `&h->list` or `h` (unrebound formal or derived local)
  | staticObject             -- `&g_obj` or `&g_obj.list` (static storage object, `.` only)
  | staticPointerHeap        -- `&g_ptr->list` (static pointer to heap-allocated root struct)
  | staticPointerDirect      -- `g_ptr` (plain static pointer value without `&`)
  | staticObjectPointerField -- `&g_obj.ptr->list` (static object traversed via `->`)
  | localFromStaticPointer   -- `&local->list` where `local = g_ptr`
  | reboundFormal            -- `&h->list` where `h` was rebound in the body
  | releasedFormal           -- `&h->list` where `h` is released in the body
  | localObject              -- `&local` or `&local.list` (automatic storage)
  | bodyAcquired             -- `&q->list` where `q` was allocated by this body
  | other                    -- any other container spelling
  deriving DecidableEq, Repr

/-- Stated lifetime premise supporting container-root discharge (without `P-CRR-STATIC-HEAP`). -/
inductive RootPremise where
  | callerSupplied
  | pCrrStatic
  deriving DecidableEq, Repr

/-- Premise available for each container root under rule 10f (without `P-CRR-STATIC-HEAP`). -/
def rootPremise : RootKind → Option RootPremise
  | .unreboundFormal => some .callerSupplied
  | .staticObject => some .pCrrStatic
  | _ => none

/-- Rule 10f container root admission predicate (without `P-CRR-STATIC-HEAP`). -/
def admitsRoot (r : RootKind) : Bool :=
  (rootPremise r).isSome

theorem admitsRoot_iff (r : RootKind) :
    admitsRoot r = true ↔ r = .unreboundFormal ∨ r = .staticObject := by
  cases r <;> simp [admitsRoot, rootPremise]

theorem staticPointerHeap_not_admitted :
    admitsRoot .staticPointerHeap = false := rfl

theorem staticPointerHeap_has_no_premise :
    rootPremise .staticPointerHeap = none := rfl

theorem all_static_pointer_forms_refused :
    admitsRoot .staticPointerHeap = false ∧
    admitsRoot .staticPointerDirect = false ∧
    admitsRoot .staticObjectPointerField = false ∧
    admitsRoot .localFromStaticPointer = false := by
  decide

/-! ## 3. Abstract publication and custody state machine -/

/-- Custody state of an owned allocation site. -/
inductive Custody where
  | live
  | published
  | released
  deriving DecidableEq, Repr

/-- Abstract checker state for container publication and foreign unlinks. -/
structure PubState where
  status : Verdict
  sites : List (Nat × Custody)
  deriving DecidableEq, Repr

def initState : PubState :=
  { status := .safe, sites := [] }

def withVerdict (st : PubState) (v : Verdict) : PubState :=
  { st with status := joinVerdict st.status v }

def lookupSite (sites : List (Nat × Custody)) (site : Nat) : Option Custody :=
  match sites with
  | [] => none
  | (s, c) :: rest => if s == site then some c else lookupSite rest site

def setSite (sites : List (Nat × Custody)) (site : Nat) (c : Custody) : List (Nat × Custody) :=
  match sites with
  | [] => [(site, c)]
  | (s, c') :: rest =>
      if s == site then (site, c) :: rest else (s, c') :: setSite rest site c

def hasLiveSite (sites : List (Nat × Custody)) : Bool :=
  sites.any (fun p => p.2 == .live)

/-- Single abstract operation in a C body. -/
inductive PubStep where
  | allocOwned (site : Nat)
  | publish (site : Nat) (root : RootKind)
  | unlink (site : Nat)
  | freeOwned (site : Nat)
  | foreignUnlink (root : RootKind)
  deriving DecidableEq, Repr

/-- Fail-closed transfer function for one step. -/
def step (st : PubState) : PubStep → PubState
  | .allocOwned site =>
      { st with sites := setSite st.sites site .live }
  | .publish site root =>
      match lookupSite st.sites site with
      | some .live =>
          if admitsRoot root then
            { st with sites := setSite st.sites site .published }
          else
            -- Rule 10f refusal: `Container::Other` marks unresolved effect and
            -- sets `unmodeled = true` (`unknown`, never `safe`).
            withVerdict st .unknown
      | _ =>
          withVerdict st .unknown
  | .unlink site =>
      match lookupSite st.sites site with
      | some .published =>
          { st with sites := setSite st.sites site .live }
      | _ =>
          withVerdict st .unknown
  | .freeOwned site =>
      match lookupSite st.sites site with
      | some .live =>
          { st with sites := setSite st.sites site .released }
      | some .published =>
          -- Release after escape (`Unsafe`).
          withVerdict st .unsafe_
      | some .released =>
          -- Double release (`Unsafe`).
          withVerdict st .unsafe_
      | none =>
          withVerdict st .unknown
  | .foreignUnlink root =>
      if admitsRoot root then
        st
      else
        -- Foreign unlink over a non-admitted container root stays refused (`unknown`).
        withVerdict st .unknown

def runSteps (st : PubState) : List PubStep → PubState
  | [] => st
  | s :: rest => runSteps (step st s) rest

/-- Exit finalization: any still-live owned site is a leak (`unsafe_`) unless
    the state is already `unknown`/`unsafe_` (joined monotonically). -/
def finalize (st : PubState) : Verdict :=
  if st.status == .unknown then
    .unknown
  else if hasLiveSite st.sites then
    joinVerdict st.status .unsafe_
  else
    st.status

def evalProgram (steps : List PubStep) : Verdict :=
  finalize (runSteps initState steps)

/-! ## 4. Monotonicity and fail-closed preservation -/

theorem step_preserves_non_safe (st : PubState) (op : PubStep)
    (h : st.status ≠ .safe) :
    (step st op).status ≠ .safe := by
  cases op with
  | allocOwned site =>
      simpa [step] using h
  | publish site root =>
      simp only [step]
      cases hlook : lookupSite st.sites site with
      | none =>
          exact joinVerdict_ne_safe_left h .unknown
      | some c =>
          cases c with
          | live =>
              cases hadm : admitsRoot root with
              | false => exact joinVerdict_ne_safe_left h .unknown
              | true => simpa using h
          | published => exact joinVerdict_ne_safe_left h .unknown
          | released => exact joinVerdict_ne_safe_left h .unknown
  | unlink site =>
      simp only [step]
      cases hlook : lookupSite st.sites site with
      | none => exact joinVerdict_ne_safe_left h .unknown
      | some c =>
          cases c with
          | published => simpa using h
          | live => exact joinVerdict_ne_safe_left h .unknown
          | released => exact joinVerdict_ne_safe_left h .unknown
  | freeOwned site =>
      simp only [step]
      cases hlook : lookupSite st.sites site with
      | none => exact joinVerdict_ne_safe_left h .unknown
      | some c =>
          cases c with
          | live => simpa using h
          | published => exact joinVerdict_ne_safe_left h .unsafe_
          | released => exact joinVerdict_ne_safe_left h .unsafe_
  | foreignUnlink root =>
      simp only [step]
      cases hadm : admitsRoot root with
      | false => exact joinVerdict_ne_safe_left h .unknown
      | true => simpa using h

theorem runSteps_preserves_non_safe (st : PubState) (ops : List PubStep)
    (h : st.status ≠ .safe) :
    (runSteps st ops).status ≠ .safe := by
  induction ops generalizing st with
  | nil => exact h
  | cons op rest ih =>
      exact ih (step st op) (step_preserves_non_safe st op h)

theorem finalize_ne_safe_of_status (st : PubState) (h : st.status ≠ .safe) :
    finalize st ≠ .safe := by
  simp only [finalize]
  split
  · decide
  · split
    · exact joinVerdict_ne_safe_left h .unsafe_
    · exact h

theorem finalize_ne_safe_of_live_site (st : PubState) (hlive : hasLiveSite st.sites = true) :
    finalize st ≠ .safe := by
  simp only [finalize, hlive, ↓reduceIte]
  split
  · decide
  · exact joinVerdict_ne_safe_right st.status (by decide)

/-! ## 5. Negative fail-closed controls (`&G->F` and non-admitted roots) -/

/-- Negative control 1: publishing an owned allocation into `&G->F`
    (`staticPointerHeap`) evaluates to `Verdict.unknown`. -/
theorem publish_into_static_pointer_heap_is_unknown (site : Nat) :
    evalProgram [.allocOwned site, .publish site .staticPointerHeap] = .unknown := by
  simp [evalProgram, runSteps, step, initState, setSite, lookupSite, admitsRoot, rootPremise,
    withVerdict, joinVerdict, verdictRank, finalize]

/-- Negative control 2: publishing an owned allocation into `&G->F`
    (`staticPointerHeap`) never certifies `Safe`, regardless of any subsequent
    operations in the function body. -/
theorem publish_into_static_pointer_heap_never_safe (site : Nat) (tail : List PubStep) :
    evalProgram (.allocOwned site :: .publish site .staticPointerHeap :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, setSite, lookupSite, admitsRoot, rootPremise, withVerdict,
    joinVerdict, verdictRank]

/-- Negative control 3: publishing an owned allocation into any root without a
    discharge premise (`admitsRoot root = false`) never certifies `Safe`. -/
theorem publish_into_unadmitted_root_never_safe (site : Nat) (root : RootKind)
    (hroot : admitsRoot root = false) (tail : List PubStep) :
    evalProgram (.allocOwned site :: .publish site root :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, setSite, lookupSite, hroot, withVerdict, joinVerdict, verdictRank]

/-- Negative control 4: publishing into `&G->F` (`staticPointerHeap`) and then
    freeing the allocation still never certifies `Safe`. -/
theorem publish_into_static_pointer_heap_then_free_never_safe (site : Nat) :
    evalProgram [.allocOwned site, .publish site .staticPointerHeap, .freeOwned site] ≠ .safe :=
  publish_into_static_pointer_heap_never_safe site [.freeOwned site]

/-- Negative control 5: foreign-unlinking from `&G->F` (`staticPointerHeap`)
    never certifies `Safe`. -/
theorem foreign_unlink_from_static_pointer_heap_never_safe (tail : List PubStep) :
    evalProgram (.foreignUnlink .staticPointerHeap :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, admitsRoot, rootPremise, withVerdict, joinVerdict, verdictRank]

/-- Negative control 6: freeing an allocation after publishing it into an
    admitted root (`unreboundFormal` or `staticObject`) is `Verdict.unsafe_`
    (release-after-escape), never `Safe`. -/
theorem free_after_admitted_publish_is_unsafe (site : Nat) (root : RootKind)
    (hroot : admitsRoot root = true) :
    evalProgram [.allocOwned site, .publish site root, .freeOwned site] = .unsafe_ := by
  simp [evalProgram, runSteps, step, initState, setSite, lookupSite, hroot, withVerdict,
    joinVerdict, verdictRank, finalize, hasLiveSite]

/-! ## 6. Positive controls (unrebound formal `&h->list` and static object `&g_obj.list`) -/

/-- Positive control 1: publishing an owned allocation into an unrebound formal
    `&h->list` certifies `Verdict.safe`. -/
theorem publish_into_unrebound_formal_certifies_safe (site : Nat) :
    evalProgram [.allocOwned site, .publish site .unreboundFormal] = .safe := by
  simp [evalProgram, runSteps, step, initState, setSite, lookupSite, admitsRoot, rootPremise,
    finalize, hasLiveSite]

/-- Positive control 2: publishing an owned allocation into a static object
    `&g_obj.list` (under `P-CRR-STATIC`) certifies `Verdict.safe`. -/
theorem publish_into_static_object_certifies_safe (site : Nat) :
    evalProgram [.allocOwned site, .publish site .staticObject] = .safe := by
  simp [evalProgram, runSteps, step, initState, setSite, lookupSite, admitsRoot, rootPremise,
    finalize, hasLiveSite]

/-- Positive control 3: publishing into `&g_obj.list`, unlinking, and freeing
    certifies `Verdict.safe`. -/
theorem publish_unlink_free_static_object_certifies_safe (site : Nat) :
    evalProgram [.allocOwned site, .publish site .staticObject, .unlink site, .freeOwned site] = .safe := by
  simp [evalProgram, runSteps, step, initState, setSite, lookupSite, admitsRoot, rootPremise,
    finalize, hasLiveSite]

/-- Positive control 4: publishing into `&h->list`, unlinking, and freeing
    certifies `Verdict.safe`. -/
theorem publish_unlink_free_unrebound_formal_certifies_safe (site : Nat) :
    evalProgram [.allocOwned site, .publish site .unreboundFormal, .unlink site, .freeOwned site] = .safe := by
  simp [evalProgram, runSteps, step, initState, setSite, lookupSite, admitsRoot, rootPremise,
    finalize, hasLiveSite]

end QCore.CtxStaticHeapRoot
