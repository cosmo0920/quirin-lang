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
# Container root reachability boundary for publication discharge
(card `W45-CONTAINER-ROOT-REACH`)

Formalizes the fail-closed publication discharge boundary for
`W45-CONTAINER-ROOT-REACH`: a contracted container publication
(`resource_published(entry, container)`) discharges the caller's ownership
obligation for a live, single-identity allocation **only** when the target
container is reached from an admitted root that outlives the call:

* an unrebound formal (`P` or `&P->F…`),
* a single-write local derived from an unrebound formal (`L = P` or
  `L = P->F…`) that is never overwritten or released, or
* an object of static storage duration (`&G` or `&G.F…`, premise P-CRR-STATIC).

When publication targets any other container root — a rebound formal, an
overwritten derived local, a formal released in the same body, a pointer-valued
global, a container loaded from an uncontracted callee, a local unattached
container that goes out of scope, a body-acquired container, or an unnamed
container expression — publication refuses fail-closed (`Container::Other`),
does **not** discharge ownership, and prevents the enclosing function from
certifying `Safe` (yielding `Unknown` on an otherwise clean function).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_container_publication.rs`
  (`CallerFormals::read`, `CallerFormals::with_statics`,
  `CallerFormals::with_released_roots`, `CallerFormals::by_declaration`,
  `container`, `apply_with`)
* `crates/qcore-c-gateway/tests/container_root_reach_boundary.rs`

Key invariants proved:
1. **Root admission characterization:** `containerRootAdmitted r = true` if and
   only if `r` is `.unreboundFormal`, `.derivedFromUnreboundFormal`, or
   `.staticObject`.
2. **Fail-closed negative controls:**
   * Rebound formal, overwritten derived local, released formal, pointer
     global, callee-returned container, local unattached container,
     body-acquired container, and unnamed container are each refused
     (`containerRootAdmitted r = false`, `decidePublication r = .refusedNonRooted`).
   * No refused root discharges a live ownership obligation
     (`ownershipAfterPublication .live r = .refused`).
   * Any refused root keeps the enclosing verdict non-`Safe`
     (`enclosingVerdict prefixStatus r ≠ .safe`), and exactly `.unknown` on a
     clean prefix.
3. **Positive controls:**
   * Publication of a live allocation into an unrebound formal, a derived local
     of an unrebound formal, or a static-duration container discharges
     ownership (`.escaped`) and certifies `.safe` on a clean prefix.
4. **Sequence soundness:** across a list of publications in a function body,
   the sequence discharges if and only if every publication targets an admitted
   root; any single non-rooted publication prevents `Safe`.
-/

namespace QCore.ContainerRootReachBoundary

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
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

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

/-! ## 2. Container root classification and publication discharge -/

/-- Classification of the container argument at a `resource_published` call,
    mirroring `CallerFormals` and `container()` in
    `crates/qcore-c-gateway/src/legacy_container_publication.rs`. -/
inductive ContainerRoot where
  | unreboundFormal
  | derivedFromUnreboundFormal
  | staticObject
  | reboundFormal
  | overwrittenDerivedLocal
  | releasedFormal
  | pointerGlobal
  | calleeReturned
  | localUnattached
  | bodyAcquired
  | unnamed
  deriving DecidableEq, Repr

/-- Whether `container()` / `CallerFormals` admits the root for publication
    discharge (`Container::CallerFormal` or `Container::Static`). Every other
    root lowers to `Container::Other` and refuses fail-closed. -/
def containerRootAdmitted : ContainerRoot → Bool
  | .unreboundFormal => true
  | .derivedFromUnreboundFormal => true
  | .staticObject => true
  | .reboundFormal => false
  | .overwrittenDerivedLocal => false
  | .releasedFormal => false
  | .pointerGlobal => false
  | .calleeReturned => false
  | .localUnattached => false
  | .bodyAcquired => false
  | .unnamed => false

/-- Decision for one publication's container root (`apply_with`). -/
inductive PublicationDecision where
  | discharged
  | refusedNonRooted
  deriving DecidableEq, Repr

/-- Classify a single publication target root. -/
def decidePublication (r : ContainerRoot) : PublicationDecision :=
  if containerRootAdmitted r then .discharged else .refusedNonRooted

/-- Ownership state of the published entry before the publication call. -/
inductive OwnershipState where
  | live
  | escaped
  | released
  | untracked
  deriving DecidableEq, Repr

/-- Resulting custody state after `apply_with` processes `Operand::Published`. -/
inductive PublicationOutcome where
  | escaped
  | refused
  | unchanged
  deriving DecidableEq, Repr

/-- Effect of publishing an entry into a container with root `r`.
    Only a `.live` entry published into an admitted root transitions to
    `.escaped`; an `.untracked` entry keeps its borrowed reading; any
    non-admitted root refuses fail-closed. -/
def ownershipAfterPublication : OwnershipState → ContainerRoot → PublicationOutcome
  | .live, r =>
      if containerRootAdmitted r then .escaped else .refused
  | .untracked, _ => .unchanged
  | .escaped, _ => .refused
  | .released, _ => .refused

/-- Status contribution of a single publication of a live entry into root `r`. -/
def publicationStepStatus (r : ContainerRoot) : AnalysisStatus :=
  match decidePublication r with
  | .discharged => .safe
  | .refusedNonRooted => .unknown

/-- Enclosing function verdict after joining `prefixStatus` with one
    publication into `r`. -/
def enclosingVerdict (prefixStatus : AnalysisStatus) (r : ContainerRoot) : AnalysisStatus :=
  joinStatus prefixStatus (publicationStepStatus r)

/-- Fail-closed sequential fold over a list of container publications in one
    function body. The first non-rooted publication refuses the sequence. -/
def foldPublications : List ContainerRoot → PublicationDecision
  | [] => .discharged
  | r :: rest =>
      match decidePublication r with
      | .discharged => foldPublications rest
      | .refusedNonRooted => .refusedNonRooted

/-- Enclosing function verdict over a sequence of live-entry publications. -/
def verdictOfPublications (prefixStatus : AnalysisStatus) (roots : List ContainerRoot) :
    AnalysisStatus :=
  match foldPublications roots with
  | .discharged => joinStatus prefixStatus .safe
  | .refusedNonRooted => joinStatus prefixStatus .unknown

/-! ## 3. Core soundness and fail-closed boundary theorems -/

theorem containerRootAdmitted_iff (r : ContainerRoot) :
    containerRootAdmitted r = true ↔
      r = .unreboundFormal ∨ r = .derivedFromUnreboundFormal ∨ r = .staticObject := by
  cases r <;> simp [containerRootAdmitted]

theorem decidePublication_discharged_iff (r : ContainerRoot) :
    decidePublication r = .discharged ↔ containerRootAdmitted r = true := by
  cases r <;> simp [decidePublication, containerRootAdmitted]

theorem refused_root_never_discharges_live (r : ContainerRoot)
    (hRef : containerRootAdmitted r = false) :
    ownershipAfterPublication .live r = .refused := by
  simp [ownershipAfterPublication, hRef]

theorem refused_root_verdict_never_safe (prefixStatus : AnalysisStatus) (r : ContainerRoot)
    (hRef : containerRootAdmitted r = false) :
    enclosingVerdict prefixStatus r ≠ .safe := by
  unfold enclosingVerdict publicationStepStatus decidePublication
  rw [hRef]
  exact joinStatus_unknown_never_safe prefixStatus

theorem clean_refused_root_verdict_is_unknown (r : ContainerRoot)
    (hRef : containerRootAdmitted r = false) :
    enclosingVerdict .safe r = .unknown := by
  unfold enclosingVerdict publicationStepStatus decidePublication
  rw [hRef]
  exact joinStatus_safe_unknown

theorem foldPublications_discharged_iff (roots : List ContainerRoot) :
    foldPublications roots = .discharged ↔ ∀ r ∈ roots, containerRootAdmitted r = true := by
  induction roots with
  | nil =>
      simp [foldPublications]
  | cons r rest ih =>
      constructor
      · intro h x hx
        unfold foldPublications at h
        cases hDec : decidePublication r with
        | discharged =>
            rw [hDec] at h
            rcases List.mem_cons.mp hx with rfl | hMem
            · exact (decidePublication_discharged_iff x).mp hDec
            · exact (ih.mp h) x hMem
        | refusedNonRooted =>
            rw [hDec] at h
            cases h
      · intro h
        have hHead : containerRootAdmitted r = true := h r (List.mem_cons_self ..)
        have hDec : decidePublication r = .discharged :=
          (decidePublication_discharged_iff r).mpr hHead
        unfold foldPublications
        rw [hDec]
        apply ih.mpr
        intro x hx
        exact h x (List.mem_cons_of_mem r hx)

theorem any_refused_root_prevents_safe (prefixStatus : AnalysisStatus)
    (roots : List ContainerRoot) (r : ContainerRoot)
    (hMem : r ∈ roots) (hRef : containerRootAdmitted r = false) :
    verdictOfPublications prefixStatus roots ≠ .safe := by
  unfold verdictOfPublications
  cases hFold : foldPublications roots with
  | discharged =>
      have hAll := (foldPublications_discharged_iff roots).mp hFold
      have hAdm := hAll r hMem
      rw [hRef] at hAdm
      cases hAdm
  | refusedNonRooted =>
      exact joinStatus_unknown_never_safe prefixStatus

/-! ## 4. Negative fail-closed control theorems -/

theorem rebound_formal_publication_is_refused :
    ownershipAfterPublication .live .reboundFormal = .refused ∧
    enclosingVerdict .safe .reboundFormal = .unknown := by
  decide

theorem overwritten_derived_local_publication_is_refused :
    ownershipAfterPublication .live .overwrittenDerivedLocal = .refused ∧
    enclosingVerdict .safe .overwrittenDerivedLocal = .unknown := by
  decide

theorem released_formal_publication_is_refused :
    ownershipAfterPublication .live .releasedFormal = .refused ∧
    enclosingVerdict .safe .releasedFormal = .unknown := by
  decide

theorem pointer_global_publication_is_refused :
    ownershipAfterPublication .live .pointerGlobal = .refused ∧
    enclosingVerdict .safe .pointerGlobal = .unknown := by
  decide

theorem callee_returned_container_publication_is_refused :
    ownershipAfterPublication .live .calleeReturned = .refused ∧
    enclosingVerdict .safe .calleeReturned = .unknown := by
  decide

theorem local_unattached_container_publication_is_refused :
    ownershipAfterPublication .live .localUnattached = .refused ∧
    enclosingVerdict .safe .localUnattached = .unknown := by
  decide

theorem body_acquired_container_publication_is_refused :
    ownershipAfterPublication .live .bodyAcquired = .refused ∧
    enclosingVerdict .safe .bodyAcquired = .unknown := by
  decide

/-! ## 5. Positive control theorems -/

theorem unrebound_formal_discharges_and_certifies_safe :
    ownershipAfterPublication .live .unreboundFormal = .escaped ∧
    enclosingVerdict .safe .unreboundFormal = .safe := by
  decide

theorem derived_formal_discharges_and_certifies_safe :
    ownershipAfterPublication .live .derivedFromUnreboundFormal = .escaped ∧
    enclosingVerdict .safe .derivedFromUnreboundFormal = .safe := by
  decide

theorem static_object_discharges_and_certifies_safe :
    ownershipAfterPublication .live .staticObject = .escaped ∧
    enclosingVerdict .safe .staticObject = .safe := by
  decide

/-! ## 6. Concrete conformance witness -/

theorem concrete_container_root_reach_boundary_witness :
    enclosingVerdict .safe .reboundFormal = .unknown ∧
    enclosingVerdict .safe .overwrittenDerivedLocal = .unknown ∧
    enclosingVerdict .safe .calleeReturned = .unknown ∧
    enclosingVerdict .safe .localUnattached = .unknown ∧
    enclosingVerdict .safe .pointerGlobal = .unknown ∧
    enclosingVerdict .safe .releasedFormal = .unknown ∧
    enclosingVerdict .safe .unreboundFormal = .safe ∧
    enclosingVerdict .safe .derivedFromUnreboundFormal = .safe ∧
    enclosingVerdict .safe .staticObject = .safe := by
  decide

end QCore.ContainerRootReachBoundary
