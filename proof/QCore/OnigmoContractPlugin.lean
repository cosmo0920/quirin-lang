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

import QCore.KindedCustody
import QCore.VerdictSemigroup

/-!
# The Onigmo contract plugin

Card **ONIGMO-PROVIDER-PLUGIN** (user decisions 2026-11-25). The user crate
`providers/quirin-provider-onigmo` states Onigmo's regex functions in clause
kinds that already exist (contract specification C04.2, C04.5, C04.14,
C04.19, C06.2); its answers reach the audit only through the checker-plugin
firewall of `QCore.VerdictSemigroup` and the join. This module models the
three readings the crate's declarations rest on and the checker's
composition:

* **`onig_new`'s slot** (`regcomp.c:5875-5895`). Every exit leaves the slot
  NULL or a fresh object, and fresh exactly on the `0` result. So the
  unconditional `resource_out(reg, nullable)` states every exit, and a
  non-null slot is always the fresh object.
* **`onig_region_free`'s `free_self` split** (`regexec.c:342-355`, card
  **ONIGMO-REGION-FREE-ARRAYS-ARM**). The body releases the region object
  exactly when `free_self ≠ 0` (a NULL region: nothing) and frees only the
  internal `beg`/`end` arrays when `free_self = 0`, keeping the region object
  live. The two-arm declaration (C04.5) states `resource_released(region,
  nullable)` under `free_self == 1` and `resource_borrowed(region)` under
  `free_self == 0`, agreeing with the body on both arms, and leaves every
  other literal or runtime variable undeclared (`Unknown`, never `Safe`).
  Reading the `0` arm as a release would be wrong (`the_zero_arm_is_not_a_release`).
* **The `global` holder** (C04.14, rule 12t's table). `onig_new` keeps `enc`
  and `syntax` in the object its slot receives, a holder the vocabulary
  cannot name; the declaration names `global`. Whatever `global` admits
  (static storage only), every holder admits: the stronger holder is sound.
* **The checker and the firewall.** A binding is established exactly when
  all five checks pass; an established binding is published `Pending`, any
  other answer and a failed run `Unknown`; nothing is `Safe` or a provisional
  `Unsafe`; a caller applying a bound contract is never `Safe`, and a `Safe`
  host over established bindings only (`flb_regex_init` over `onig_init`) is
  `Pending`.

## The premises (not proved here)

* That the Rust computes these functions (the crate's and the gateway
  fixtures' tests), and that the C bodies are the ones the lock pins (C06.2).
* The custody vocabulary's own soundness: `QCore.RetainedBy`,
  `QCore.LiteralArgumentPremise`, `QCore.CallbackContracts`,
  `QCore.LibraryVersionRange`, `QCore.ContractRevisionMode`.
-/

namespace QCore.OnigmoContractPlugin

open QCore.VerdictSemigroup

/-! ## `onig_new`'s slot -/

/-- What the slot `*reg` holds when the call returns. -/
inductive Slot where
  | null
  | fresh
  deriving DecidableEq, Repr

/-- The body of `onig_new`: the allocation (`xmalloc`, `:5882-5883`), the
initialisation's code (`onig_reg_init`, `:5885-5886`) and the compilation's
(`onig_compile`, `:5888`); every failure leaves `*reg = NULL`
(`:5883`, `:5892`) and returns a nonzero code. `memory` is
`ONIGERR_MEMORY`. -/
def onigNew (allocated : Bool) (initCode compileCode memory : Int) : Int × Slot :=
  if !allocated then (memory, .null)
  else if initCode ≠ 0 then (initCode, .null)
  else if compileCode ≠ 0 then (compileCode, .null)
  else (0, .fresh)

/-- The slot is fresh exactly on the `0` result (given `ONIGERR_MEMORY ≠ 0`). -/
theorem fresh_iff_normal (allocated : Bool) (initCode compileCode memory : Int)
    (memoryNonzero : memory ≠ 0) :
    (onigNew allocated initCode compileCode memory).2 = .fresh ↔
      (onigNew allocated initCode compileCode memory).1 = 0 := by
  cases allocated
  · simp [onigNew, memoryNonzero]
  · by_cases i : initCode = 0 <;> by_cases c : compileCode = 0 <;> simp [onigNew, i, c]

/-- A nonzero result leaves the slot NULL: nothing is owed there. -/
theorem a_failure_leaves_null (allocated : Bool) (initCode compileCode memory : Int)
    (failed : (onigNew allocated initCode compileCode memory).1 ≠ 0) :
    (onigNew allocated initCode compileCode memory).2 = .null := by
  cases allocated
  · simp [onigNew]
  · by_cases i : initCode = 0 <;> by_cases c : compileCode = 0 <;> simp_all [onigNew]

/-- The unconditional nullable out slot: on every exit the slot is NULL or
the fresh object, and a non-null slot is the fresh object the caller owns. -/
theorem every_exit_is_a_nullable_out (allocated : Bool) (initCode compileCode memory : Int) :
    (onigNew allocated initCode compileCode memory).2 ≠ .null →
      (onigNew allocated initCode compileCode memory).2 = .fresh := by
  intro h
  generalize (onigNew allocated initCode compileCode memory).2 = s at h ⊢
  cases s <;> simp_all

/-! ## `onig_region_free`'s `free_self` split -/

/-- What one call does to the region object. -/
inductive RegionEffect where
  | nothing
  | arraysOnly
  | releasesObject
  deriving DecidableEq, Repr

/-- The body (`regexec.c:342-355`): nothing for NULL; the arrays always; the
object itself exactly when `free_self ≠ 0`. -/
def regionFree (isNull : Bool) (freeSelf : Int) : RegionEffect :=
  if isNull then .nothing else if freeSelf ≠ 0 then .releasesObject else .arraysOnly

/-- How the two-arm declaration reads a call (card
**ONIGMO-REGION-FREE-ARRAYS-ARM**, C04.5):
* at the literal `1`, `resource_released(region, nullable)`;
* at the literal `0`, `resource_borrowed(region)` (arrays only, object kept);
* at every other literal or runtime variable (`none`), undeclared. -/
def declared (literalArg : Option Int) : Option (Bool → RegionEffect) :=
  match literalArg with
  | some 1 => some (fun isNull => if isNull then .nothing else .releasesObject)
  | some 0 => some (fun isNull => if isNull then .nothing else .arraysOnly)
  | _ => none

/-- Where the `1` arm applies, it states exactly what the body does with the
actual `1`. -/
theorem the_declared_arm_agrees_with_the_body (isNull : Bool) :
    ∃ f, declared (some 1) = some f ∧ f isNull = regionFree isNull 1 := by
  refine ⟨_, rfl, ?_⟩
  cases isNull <;> simp [regionFree]

/-- Where the `0` arm applies, it states exactly what the body does with the
actual `0`: freeing only the arrays and keeping the region object live. -/
theorem the_declared_zero_arm_agrees_with_the_body (isNull : Bool) :
    ∃ f, declared (some 0) = some f ∧ f isNull = regionFree isNull 0 := by
  refine ⟨_, rfl, ?_⟩
  cases isNull <;> simp [regionFree]

/-- The two declared arms have distinct effects on a non-null region: `0`
keeps the object, `1` releases it. -/
theorem the_declared_arms_are_disjoint :
    ∀ f0 f1, declared (some 0) = some f0 → declared (some 1) = some f1 →
      f0 false ≠ f1 false := by
  intro f0 f1 h0 h1
  simp [declared] at h0 h1
  subst h0; subst h1
  decide

/-- Every other actual (any literal other than `0` or `1`, or a non-literal
variable `none`) is undeclared. -/
theorem other_actuals_are_undeclared (arg : Option Int) (h0 : arg ≠ some 0) (h1 : arg ≠ some 1) :
    declared arg = none := by
  cases arg with
  | none => rfl
  | some n =>
    have hn0 : n ≠ 0 := fun h => h0 (congrArg some h)
    have hn1 : n ≠ 1 := fun h => h1 (congrArg some h)
    unfold declared
    split <;> simp_all

/-- A non-literal variable at `free_self` is always undeclared. -/
theorem variable_actual_is_undeclared : declared none = none := rfl

/-- The `0` arm keeps the object: a release reading there would be wrong,
which is why it is declared `resource_borrowed(region)` rather than a release. -/
theorem the_zero_arm_is_not_a_release : regionFree false 0 ≠ .releasesObject := by
  simp [regionFree]

/-- Custody state of an allocated region object. -/
inductive RegionCustody where
  | live
  | released
  | doubleFree
  deriving DecidableEq, Repr

/-- Custody step induced by a non-null `RegionEffect`. -/
def stepCustody (state : RegionCustody) (effect : RegionEffect) : RegionCustody :=
  match state, effect with
  | .live, .releasesObject => .released
  | .live, .arraysOnly => .live
  | .live, .nothing => .live
  | .released, .releasesObject => .doubleFree
  | .released, _ => .released
  | .doubleFree, _ => .doubleFree

/-- Calling `onig_region_free(r, 0)` keeps a live region live (so omitting a
subsequent release leaks `r`). -/
theorem zero_arm_keeps_region_live :
    stepCustody .live (regionFree false 0) = .live := rfl

/-- Calling `onig_region_free(r, 0)` followed by `onig_region_free(r, 1)`
releases a live region cleanly (not a double free). -/
theorem zero_then_one_releases_cleanly :
    stepCustody (stepCustody .live (regionFree false 0)) (regionFree false 1) = .released := rfl

/-- Calling `onig_region_free(r, 1)` twice is a double free. -/
theorem one_twice_is_double_free :
    stepCustody (stepCustody .live (regionFree false 1)) (regionFree false 1) = .doubleFree := rfl

/-- The verdict of one call: an undeclared callee is `Unknown`; a declared
one decides by its custody (here `Safe` is the host's reading). -/
def callValue (literalArg : Option Int) (custodyOk : Bool) : V :=
  match declared literalArg with
  | none => .unknown
  | some _ => if custodyOk then .safe else .unknown

/-- An undeclared `onig_region_free` call is never `Safe`. -/
theorem an_undeclared_region_free_is_never_safe (arg : Option Int)
    (h0 : arg ≠ some 0) (h1 : arg ≠ some 1) (custodyOk : Bool) :
    callValue arg custodyOk ≠ .safe := by
  simp [callValue, other_actuals_are_undeclared arg h0 h1]

/-! ## The `global` holder -/

/-- What a retained position receives (rule 12t's classes). -/
inductive Retained where
  | static
  | nothing
  | callerObject
  | tracked
  | other
  deriving DecidableEq, Repr

/-- Who keeps the pointer. -/
inductive Holder where
  | global
  | frame
  | tracked
  | foreign
  deriving DecidableEq, Repr

/-- Rule 12t's decision: `true` is "outlives". -/
def decide : Retained → Holder → Bool
  | .static, _ => true
  | .nothing, _ => true
  | .callerObject, .frame => true
  | _, _ => false

/-- The `global` holder admits only static storage or no object. -/
theorem global_admits_only_static (p : Retained) (h : decide p .global = true) :
    p = .static ∨ p = .nothing := by
  cases p <;> simp_all [decide]

/-- Whatever the `global` holder admits, every holder admits: naming
`global` for the slot's object is the refusing direction. -/
theorem global_admission_holds_for_every_holder (p : Retained) (h : decide p .global = true)
    (holder : Holder) : decide p holder = true := by
  cases p <;> cases holder <;> simp_all [decide]

/-- An actual read as `other` is refused under `global`. Fluent Bit's
`&OnigEncodingUTF_8`, `&OnigSyntaxRuby` were read so until card FQ-13: they
are now unshadowed file-scope objects of static storage, read as `static`
and admitted (`QCore.RetentionStaticObject`). -/
theorem a_file_scope_address_is_refused_under_global : decide .other .global = false := rfl

/-! ## The checker and the firewall -/

/-- What the checker sees for one binding: the five checks of
`providers/quirin-provider-onigmo/src/check.rs`. -/
structure Binding where
  moduleBuilt : Bool
  prototypeMatches : Bool
  rangeDocumentedAndAdmitting : Bool
  pinnedWithStatedPremises : Bool
  custodyExactAndDocumented : Bool
  deriving DecidableEq, Repr

/-- The checker's answer: a `Safe` claim with no evidence exactly when every
check passes. -/
def established (b : Binding) : Bool :=
  b.moduleBuilt && b.prototypeMatches && b.rangeDocumentedAndAdmitting &&
    b.pinnedWithStatedPremises && b.custodyExactAndDocumented

/-- One failed check establishes nothing. -/
theorem one_failed_check_establishes_nothing (b : Binding)
    (h : b.moduleBuilt = false ∨ b.prototypeMatches = false ∨
      b.rangeDocumentedAndAdmitting = false ∨ b.pinnedWithStatedPremises = false ∨
      b.custodyExactAndDocumented = false) :
    established b = false := by
  rcases h with h | h | h | h | h <;> simp [established, h]

/-- A run: completed with a binding's facts, or failed. -/
inductive Run where
  | completed (b : Binding)
  | failed
  deriving DecidableEq, Repr

/-- The checker package's outcome (`check::answer` through the firewall). -/
def outcome : Run → Outcome
  | .failed => .failure
  | .completed b => if established b then .answered (.safe .none) else .answered .unknown

/-- What the audit publishes for one binding. -/
def published (r : Run) : V := firewall (outcome r)

theorem never_published_safe (r : Run) : published r ≠ .safe := by
  cases r with
  | failed => simp [published, outcome, firewall]
  | completed b => cases h : established b <;> simp [published, outcome, h, firewall]

theorem never_published_unsafe (r : Run) : published r ≠ .provisionalUnsafe := by
  cases r with
  | failed => simp [published, outcome, firewall]
  | completed b => cases h : established b <;> simp [published, outcome, h, firewall]

theorem published_is_pending_or_unknown (r : Run) :
    published r = .pending ∨ published r = .unknown := by
  cases r with
  | failed => exact Or.inr rfl
  | completed b => cases h : established b <;> simp [published, outcome, h, firewall]

theorem an_established_binding_is_pending (b : Binding) (h : established b = true) :
    published (.completed b) = .pending := by
  simp [published, outcome, h, firewall]

/-- A caller's published value: its own analysis joined with the bound
contracts it applies. -/
def caller (host : V) (links : List Run) : V := fold (host :: links.map published)

theorem caller_never_below_host (host : V) (links : List Run) :
    host.rank ≤ (caller host links).rank :=
  every_link_is_below_the_fold (List.mem_cons_self ..)

theorem a_bound_caller_is_never_safe (host : V) (r : Run) (rs : List Run) (member : r ∈ rs) :
    caller host rs ≠ .safe :=
  a_non_safe_link_keeps_the_chain_non_safe
    (List.mem_cons_of_mem _ (List.mem_map_of_mem member)) (never_published_safe r)

/-- `flb_regex_init`: a `Safe` host over one established binding
(`onig_init`) is `Pending`, the one move the prediction allows. -/
theorem a_safe_host_over_one_established_binding_is_pending (b : Binding)
    (h : established b = true) : caller .safe [.completed b] = .pending := by
  simp [caller, fold, an_established_binding_is_pending b h, safe_join, join_safe]

/-- The reasoned join keeps every binding's reasons beside the host's. -/
theorem every_reason_is_kept {R : Type} (host link : Reasoned R) (r : R)
    (member : r ∈ link.reasons) : r ∈ (Reasoned.join host link).reasons :=
  Reasoned.join_keeps_reasons host link r (Or.inr member)

/-! ## Releaser kinds (card **ONIGMO-RELEASER-KIND**) -/

open QCore.KindedCustody in
/-- Onigmo's regex and region kinds are distinct from each other and from heap. -/
theorem onigmo_releaser_kinds_are_disjoint :
    Kind.onigmoRegex ≠ Kind.onigmoRegion
      ∧ Kind.onigmoRegex ≠ Kind.heap
      ∧ Kind.onigmoRegion ≠ Kind.heap := by
  decide

open QCore.KindedCustody in
/-- Plain `free(reg)` cannot release an `onig_new` regex object: status is
unchanged and a `kindMismatchedRelease` candidate is emitted. -/
theorem heap_cannot_release_onigmo_regex (s : State) (x site : Nat)
    (hb : s.binding x = some site) (hk : s.kind site = .onigmoRegex) :
    (transfer s (.release x .heap)).status = s.status
      ∧ .kindMismatchedRelease site ∈ (transfer s (.release x .heap)).diagnostics := by
  refine ⟨a_mismatched_release_discharges_nothing s x site .heap hb (by simp [hk]), ?_⟩
  simp [transfer, hb, hk]

open QCore.KindedCustody in
/-- Plain `free(region)` cannot release an `onig_region_new` region object:
status is unchanged and a `kindMismatchedRelease` candidate is emitted. -/
theorem heap_cannot_release_onigmo_region (s : State) (x site : Nat)
    (hb : s.binding x = some site) (hk : s.kind site = .onigmoRegion) :
    (transfer s (.release x .heap)).status = s.status
      ∧ .kindMismatchedRelease site ∈ (transfer s (.release x .heap)).diagnostics := by
  refine ⟨a_mismatched_release_discharges_nothing s x site .heap hb (by simp [hk]), ?_⟩
  simp [transfer, hb, hk]

open QCore.KindedCustody in
/-- Cross-kind `onig_free(region)` cannot release an `onig_region_new` region
object: status is unchanged and a `kindMismatchedRelease` candidate is emitted. -/
theorem onig_free_cannot_release_onigmo_region (s : State) (x site : Nat)
    (hb : s.binding x = some site) (hk : s.kind site = .onigmoRegion) :
    (transfer s (.release x .onigmoRegex)).status = s.status
      ∧ .kindMismatchedRelease site ∈ (transfer s (.release x .onigmoRegex)).diagnostics := by
  refine ⟨a_mismatched_release_discharges_nothing s x site .onigmoRegex hb (by simp [hk]), ?_⟩
  simp [transfer, hb, hk]

open QCore.KindedCustody in
/-- Cross-kind `onig_region_free(reg, 1)` cannot release an `onig_new` regex
object: status is unchanged and a `kindMismatchedRelease` candidate is emitted. -/
theorem onig_region_free_cannot_release_onigmo_regex (s : State) (x site : Nat)
    (hb : s.binding x = some site) (hk : s.kind site = .onigmoRegex) :
    (transfer s (.release x .onigmoRegion)).status = s.status
      ∧ .kindMismatchedRelease site ∈ (transfer s (.release x .onigmoRegion)).diagnostics := by
  refine ⟨a_mismatched_release_discharges_nothing s x site .onigmoRegion hb (by simp [hk]), ?_⟩
  simp [transfer, hb, hk]

open QCore.KindedCustody in
/-- Matching `onig_free(reg)` releases a live `onig_new` regex object. -/
theorem onig_free_releases_onigmo_regex (s : State) (x site : Nat)
    (hb : s.binding x = some site) (hl : s.status site = some .live)
    (hk : s.kind site = .onigmoRegex) :
    (transfer s (.release x .onigmoRegex)).status site = some .released := by
  simpa [hk] using a_matching_release_releases s x site hb hl

open QCore.KindedCustody in
/-- Matching `onig_region_free(region, 1)` releases a live `onig_region_new`
region object. -/
theorem onig_region_free_releases_onigmo_region (s : State) (x site : Nat)
    (hb : s.binding x = some site) (hl : s.status site = some .live)
    (hk : s.kind site = .onigmoRegion) :
    (transfer s (.release x .onigmoRegion)).status site = some .released := by
  simpa [hk] using a_matching_release_releases s x site hb hl

end QCore.OnigmoContractPlugin
