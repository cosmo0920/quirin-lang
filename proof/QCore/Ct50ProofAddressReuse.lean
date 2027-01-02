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

import QCore.Ct50AddressReuse

/-!
# Card `CT50-PROOF-ADDRESS-REUSE-UNPROVED`: capability/generation separation across address reuse

Formalizes the fail-closed capability/generation separation boundary across
numeric address reuse (`free(p); q = alloc(n);` where `q` lands at the same
numeric address `a` as the freed `p`, the ABA / `MAP_FIXED_NOREPLACE` scenario),
paired with:

* `QCore.Ct50LifetimeIdentity` and `QCore.Ct50AddressReuse` (F02 disjoint
  generation lifetimes + capability-level non-confusion + pinned `REUSED_ADDRESS`
  transcript),
* `crates/qcore-c-gateway/tests/ct50_proof_address_reuse.rs` (gateway C
  conformance controls exercising stale use, stale free, stale dereference,
  `if (p == q)` pointer-equality guards, and fresh-generation positive controls).

## What this module proves

1. **Generation-indexed heap & capability model (`HeapState`, `step`, `run`, `finalize`)**:
   - Every allocation mints a strictly fresh generation (`nextGen`) paired with
     an arbitrary numeric address `a : Address` (which may equal any previously
     released generation's numeric address).
   - A variable binding holds a `Capability` pairing `(generation, address)`.
   - `free` transitions only the bound capability's generation from `.live` to
     `.released` (leaving the variable bound to the stale capability and never
     affecting any other generation at the same numeric address).
   - `compareEqBranch lhs rhs` models taking the `if (lhs == rhs)` branch: even
     when `lhs` and `rhs` carry the exact same numeric address `a`, numeric
     address equality never transfers `rhs`'s live generation to `lhs` and never
     resurrects `lhs`'s released generation (`compareEq_never_resurrects_stale`).
2. **Fail-closed monotonicity and negative controls (universal over any numeric address `a`)**:
   - Once a trace becomes non-`Safe`, no subsequent step or exit check can
     restore `Safe` (`step_preserves_non_safe`, `run_preserves_non_safe`).
   - Reallocating at the same numeric address `a` preserves the prior
     generation's `.released` status and `p`'s stale binding
     (`alloc_at_same_address_preserves_stale_binding`).
   - Using stale `p` after `free(p); q = alloc(a)` is `Unsafe` (never `Safe`),
     both directly (`stale_use_after_reused_alloc_is_unsafe`) and inside an
     `if (p == q)` guard (`stale_use_under_addr_eq_guard_is_unsafe`).
   - Freeing stale `p` after `free(p); q = alloc(a)` is `Unsafe` (never `Safe`),
     both when `q` is also freed (`stale_free_after_reused_alloc_is_unsafe`) and
     when `q` is leaked under `if (p == q)` (`stale_free_under_addr_eq_guard_is_unsafe`).
   - Reading or writing through an untracked/unallocated variable stays fail-closed
     `Unknown` (`untracked_use_stays_unknown`, `untracked_free_stays_unknown`).
3. **Positive controls (universal over any numeric address `a`)**:
   - Using and freeing only the fresh allocation `q` after `free(p)` certifies
     `Safe` (`fresh_use_and_free_after_reused_alloc_is_safe`).
   - Rebinding the variable `p` itself to the fresh allocation at the same
     numeric address `a`, then using and freeing `p`, certifies `Safe`
     (`rebound_variable_fresh_alloc_is_safe`).
4. **Bridge to CT50's F02 proof leg**:
   - `ct50_admitted_rendering_and_heap_reuse_forbid_stale_access` combines
     `QCore.Ct50AddressReuse.ct50_admitted_renderings_preserve_custody_under_address_reuse`
     with the heap-model safety and refusal theorems for any shared numeric
     address `a`.
-/

namespace QCore.Ct50ProofAddressReuse

open QCore.TaskTraceRelation
open QCore.Ct50LifetimeIdentity
open QCore.Ct50AddressReuse

/-- Lifecycle state of one allocation generation in the heap model. -/
inductive GenStatus where
  | live (addr : Address)
  | released (addr : Address)
  deriving DecidableEq, Repr

/-- Three-value verdict for the address-reuse custody boundary
    (`safe < unknown < unsafeVerdict`). -/
inductive ReuseVerdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Join in the fail-closed verdict lattice (`safe < unknown < unsafeVerdict`). -/
def joinVerdict : ReuseVerdict → ReuseVerdict → ReuseVerdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem joinVerdict_safe_iff (a b : ReuseVerdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem joinVerdict_non_safe_left {a : ReuseVerdict} (b : ReuseVerdict)
    (h : a ≠ .safe) : joinVerdict a b ≠ .safe := by
  intro hs
  exact h ((joinVerdict_safe_iff a b).mp hs).1

theorem joinVerdict_non_safe_right (a : ReuseVerdict) {b : ReuseVerdict}
    (h : b ≠ .safe) : joinVerdict a b ≠ .safe := by
  intro hs
  exact h ((joinVerdict_safe_iff a b).mp hs).2

/-- Abstract heap state tracking monotonically increasing generation IDs,
    per-generation lifecycle status, variable-to-capability bindings, and
    the accumulated fail-closed verdict. -/
structure HeapState where
  nextGen : Nat
  genStatus : Nat → Option GenStatus
  bindings : String → Option Capability
  verdict : ReuseVerdict

/-- Empty initial heap state. -/
def HeapState.initial : HeapState where
  nextGen := 0
  genStatus := fun _ => none
  bindings := fun _ => none
  verdict := .safe

/-- Update a total map at one key. -/
def updateMap {α β : Type} [DecidableEq α] (m : α → β) (k : α) (v : β) : α → β :=
  fun x => if x = k then v else m x

/-- Actions in the address-reuse custody model. -/
inductive Action where
  /-- Allocate a fresh generation at numeric address `addr` and bind `var`. -/
  | alloc (var : String) (addr : Address)
  /-- Release the capability currently bound to `var`. -/
  | free (var : String)
  /-- Borrow / dereference the capability currently bound to `var`. -/
  | use (var : String)
  /-- Take the `if (lhs == rhs)` pointer-equality branch. Numeric address
      equality never transfers or resurrects a capability. -/
  | compareEqBranch (lhs rhs : String)
  deriving DecidableEq, Repr

/-- Single-step transfer function for the address-reuse custody model. -/
def step (s : HeapState) : Action → HeapState
  | .alloc var addr =>
      let g := s.nextGen
      { nextGen := g + 1
        genStatus := updateMap s.genStatus g (some (.live addr))
        bindings := updateMap s.bindings var (some ⟨g, addr⟩)
        verdict := s.verdict }
  | .free var =>
      match s.bindings var with
      | none =>
          { s with verdict := joinVerdict s.verdict .unknown }
      | some cap =>
          match s.genStatus cap.generation with
          | some (.live addr) =>
              { s with genStatus := updateMap s.genStatus cap.generation (some (.released addr)) }
          | some (.released _) =>
              { s with verdict := joinVerdict s.verdict .unsafeVerdict }
          | none =>
              { s with verdict := joinVerdict s.verdict .unknown }
  | .use var =>
      match s.bindings var with
      | none =>
          { s with verdict := joinVerdict s.verdict .unknown }
      | some cap =>
          match s.genStatus cap.generation with
          | some (.live _) => s
          | some (.released _) =>
              { s with verdict := joinVerdict s.verdict .unsafeVerdict }
          | none =>
              { s with verdict := joinVerdict s.verdict .unknown }
  | .compareEqBranch _ _ =>
      -- Numeric address equality (`p == q`) carries zero capability transfer
      -- and never resurrects a released generation.
      s

/-- Execute a sequence of actions from state `s`. -/
def run (s : HeapState) : List Action → HeapState
  | [] => s
  | a :: rest => run (step s a) rest

/-- Check whether any generation in `[0, n)` is still live (leaked at exit). -/
def hasLiveGen (genStatus : Nat → Option GenStatus) : Nat → Bool
  | 0 => false
  | n + 1 =>
      match genStatus n with
      | some (.live _) => true
      | _ => hasLiveGen genStatus n

/-- Final exit verdict: any surviving live generation is a leak (`unsafeVerdict`). -/
def finalize (s : HeapState) : ReuseVerdict :=
  if hasLiveGen s.genStatus s.nextGen then
    joinVerdict s.verdict .unsafeVerdict
  else
    s.verdict

/-! ## 1. Monotonicity and address-reuse separation invariants -/

/-- Once the verdict is non-`Safe`, no single action can restore `Safe`. -/
theorem step_preserves_non_safe (s : HeapState) (a : Action)
    (h : s.verdict ≠ .safe) : (step s a).verdict ≠ .safe := by
  cases a with
  | alloc var addr =>
      exact h
  | free var =>
      simp only [step]
      split
      · exact joinVerdict_non_safe_left .unknown h
      · split
        · exact h
        · exact joinVerdict_non_safe_left .unsafeVerdict h
        · exact joinVerdict_non_safe_left .unknown h
  | use var =>
      simp only [step]
      split
      · exact joinVerdict_non_safe_left .unknown h
      · split
        · exact h
        · exact joinVerdict_non_safe_left .unsafeVerdict h
        · exact joinVerdict_non_safe_left .unknown h
  | compareEqBranch _ _ =>
      exact h

/-- Once the verdict is non-`Safe`, no sequence of actions can restore `Safe`. -/
theorem run_preserves_non_safe (s : HeapState) (acts : List Action)
    (h : s.verdict ≠ .safe) : (run s acts).verdict ≠ .safe := by
  induction acts generalizing s with
  | nil => exact h
  | cons a rest ih => exact ih (step s a) (step_preserves_non_safe s a h)

/-- Exit finalization preserves non-`Safe` verdicts. -/
theorem finalize_preserves_non_safe (s : HeapState)
    (h : s.verdict ≠ .safe) : finalize s ≠ .safe := by
  unfold finalize
  split
  · exact joinVerdict_non_safe_left .unsafeVerdict h
  · exact h

/-- Taking a pointer-equality branch `if (lhs == rhs)` never alters bindings,
    generation statuses, or verdicts, even when `lhs` and `rhs` hold the exact
    same numeric address `a`. -/
theorem compareEq_never_resurrects_stale (s : HeapState) (lhs rhs : String)
    (gStale gFresh : Nat) (a : Address)
    (_hLhs : s.bindings lhs = some ⟨gStale, a⟩)
    (_hRhs : s.bindings rhs = some ⟨gFresh, a⟩)
    (_hStaleRel : s.genStatus gStale = some (.released a))
    (_hFreshLive : s.genStatus gFresh = some (.live a)) :
    step s (.compareEqBranch lhs rhs) = s :=
  rfl

/-- Allocating a fresh generation for `q` (`q ≠ p`) at the exact same numeric
    address `a` after `free(p)` preserves `p`'s stale capability binding,
    preserves `p`'s generation as `.released a`, and mints a strictly distinct
    live generation for `q` whose capability `p` cannot authorize. -/
theorem alloc_at_same_address_preserves_stale_binding (a : Address) :
    let s := run HeapState.initial [.alloc "p" a, .free "p", .alloc "q" a]
    s.bindings "p" = some ⟨0, a⟩ ∧
    s.bindings "q" = some ⟨1, a⟩ ∧
    s.genStatus 0 = some (.released a) ∧
    s.genStatus 1 = some (.live a) ∧
    authorizes ⟨0, a⟩ 1 a = false := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · rfl
  · rfl
  · rfl
  · rfl
  · exact distinct_generations_never_confuse_custody_at_same_address 0 1 a (by decide)

/-! ## 2. Negative fail-closed controls (universal over any numeric address `a`) -/

/-- Stale use of `p` after `free(p); q = alloc(a);` is `Unsafe` (never `Safe`),
    even when `q` is subsequently freed cleanly and `q` reuses `p`'s exact
    numeric address `a`. -/
theorem stale_use_after_reused_alloc_is_unsafe (a : Address) :
    finalize (run HeapState.initial
      [.alloc "p" a, .free "p", .alloc "q" a, .use "p", .free "q"]) = .unsafeVerdict := by
  simp [run, step, finalize, hasLiveGen, HeapState.initial, updateMap, joinVerdict]

/-- Stale use of `p` guarded by `if (p == q)` after `free(p); q = alloc(a);`
    stays `Unsafe` (never `Safe`) for every numeric address `a`. -/
theorem stale_use_under_addr_eq_guard_is_unsafe (a : Address) :
    finalize (run HeapState.initial
      [.alloc "p" a, .free "p", .alloc "q" a, .compareEqBranch "p" "q", .use "p", .free "q"])
      = .unsafeVerdict := by
  simp [run, step, finalize, hasLiveGen, HeapState.initial, updateMap, joinVerdict]

/-- Double-freeing stale `p` after `free(p); q = alloc(a);` is `Unsafe`
    (never `Safe`) for every numeric address `a`. -/
theorem stale_free_after_reused_alloc_is_unsafe (a : Address) :
    finalize (run HeapState.initial
      [.alloc "p" a, .free "p", .alloc "q" a, .free "p", .free "q"]) = .unsafeVerdict := by
  simp [run, step, finalize, hasLiveGen, HeapState.initial, updateMap, joinVerdict]

/-- Freeing stale `p` inside `if (p == q)` instead of freeing `q` is `Unsafe`
    (both double-free of generation 0 and leak of generation 1), never `Safe`,
    for every numeric address `a`. -/
theorem stale_free_under_addr_eq_guard_is_unsafe (a : Address) :
    finalize (run HeapState.initial
      [.alloc "p" a, .free "p", .alloc "q" a, .compareEqBranch "p" "q", .free "p"])
      = .unsafeVerdict := by
  simp [run, step, finalize, hasLiveGen, HeapState.initial, updateMap, joinVerdict]

/-- Using an untracked pointer fails closed to `Unknown` (never `Safe`). -/
theorem untracked_use_stays_unknown :
    finalize (run HeapState.initial [.use "p"]) = .unknown := by
  rfl

/-- Freeing an untracked pointer fails closed to `Unknown` (never `Safe`). -/
theorem untracked_free_stays_unknown :
    finalize (run HeapState.initial [.free "p"]) = .unknown := by
  rfl

/-! ## 3. Positive controls (universal over any numeric address `a`) -/

/-- Positive control: using and freeing only the fresh allocation `q` after
    `free(p)` certifies `Safe`, even when `q` reuses `p`'s exact numeric
    address `a`. -/
theorem fresh_use_and_free_after_reused_alloc_is_safe (a : Address) :
    finalize (run HeapState.initial
      [.alloc "p" a, .free "p", .alloc "q" a, .use "q", .free "q"]) = .safe := by
  simp [run, step, finalize, hasLiveGen, HeapState.initial, updateMap]

/-- Positive control: rebinding variable `p` itself to a fresh allocation at
    the same numeric address `a`, then using and freeing `p`, certifies `Safe`. -/
theorem rebound_variable_fresh_alloc_is_safe (a : Address) :
    finalize (run HeapState.initial
      [.alloc "p" a, .free "p", .alloc "p" a, .use "p", .free "p"]) = .safe := by
  simp [run, step, finalize, hasLiveGen, HeapState.initial, updateMap]

/-! ## 4. Bridge to CT50's F02 proof leg -/

/-- Combined CT50 boundary theorem: for every F02-admitted rendering `t` of
    CT50's `referenceRun` and any numeric address `a` shared by `stale` and
    `fresh`:
    1. F02 custody is preserved and `(stale, a)` never authorizes `(fresh, a)`;
    2. in the heap model, stale use/free under `p == q` at address `a` is
       `Unsafe` (non-`Safe`), while fresh use+free at address `a` is `Safe`. -/
theorem ct50_admitted_rendering_and_heap_reuse_forbid_stale_access
    {t : List Event} (hrel : relate referenceRun t = 0)
    (addrMap : AddrMap) (a : Address) (hreuse : SameNumericAddress addrMap a) :
    (List.Sublist [staleAllocation, staleRelease, freshAllocation] t
      ∧ t.countP isStaleUse = 0
      ∧ t.countP (isReadOf stale) = 0
      ∧ freshRead ∈ t
      ∧ authorizes ⟨stale, a⟩ fresh a = false)
    ∧ finalize (run HeapState.initial
        [.alloc "p" a, .free "p", .alloc "q" a, .compareEqBranch "p" "q", .use "p", .free "q"])
        = .unsafeVerdict
    ∧ finalize (run HeapState.initial
        [.alloc "p" a, .free "p", .alloc "q" a, .use "q", .free "q"])
        = .safe :=
  ⟨ct50_admitted_renderings_preserve_custody_under_address_reuse hrel addrMap a hreuse,
   stale_use_under_addr_eq_guard_is_unsafe a,
   fresh_use_and_free_after_reused_alloc_is_safe a⟩

end QCore.Ct50ProofAddressReuse
