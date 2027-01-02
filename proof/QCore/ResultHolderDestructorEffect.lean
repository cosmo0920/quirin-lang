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

import QCore.ResultHolderRefusal

/-!
# Result-holder destructor member-effect conformance boundary
(card CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT, gateway rules 13e, 38j, 74a, 74aa)

Formalizes the fail-closed conformance boundary for result-holder retention
(`retained_by` / `member_effect` / `field_links`) and holder destructors,
corresponding to:

* `crates/qcore-c-gateway/src/legacy_retained_by.rs` (`holder_released`,
  `refuse_release_of_held`, `report_exit`)
* `crates/qcore-c-gateway/src/legacy_member_effect.rs` (`BodyReading::read`,
  `member_effect_call`, `declared_member_paths_cover`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`apply_resource_action`,
  `cascade_resource_action`, `is_raw_flat_free` + `has_linked_fields` refusal)
* `crates/qcore-c-gateway/src/untracked_member_store.rs` (`withholds`, rule 74aa)

Key invariants proved:
1. **Leak prevention (plain holder free with retained member)**: storing an
   owned member `b` into a tracked holder `h` (`h->p = b;`) and freeing `h`
   with a flat allocator (`free(h)` or `q_free(h)`) that does not free `h->p`
   leaks `b` in concrete execution and is never certified `Safe` by the gateway
   (raw flat `free` reports `Unsafe` leak; non-raw `q_free` with linked fields
   refuses `Unknown`).
2. **Double-release prevention (member-releasing destructor after separate
   member release)**: storing `b` into `h->p`, releasing `b` separately
   (`q_free(b)`), and then passing `h` to a destructor that also frees `h->p`
   faults with a double release in concrete execution and stays refused
   (`Unknown`, never `Safe`).
3. **Uncontracted destructor refusal**: passing `h` to an uncontracted
   destructor always stays `Unknown` (never `Safe`), regardless of whether a
   member was stored.
4. **Derived result-holder retention premise**: bridges to
   `QCore.ResultHolderRefusal.the_end_of_record_needs_a_destructor_premise`,
   confirming that ending a derived result-holder retention record at a
   destructor without an explicit member-effect premise is unsound.
5. **Positive controls**: independent local release of `b` and `h` (without
   storing `b` into `h`), and balanced holder create/destroy with no unmodeled
   member retention (e.g. null/scalar member only), execute without fault and
   certify `Safe`.
6. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   concrete execution produces neither a leak nor a double release.
-/

namespace QCore.ResultHolderDestructorEffect

open QCore.ResultHolderRefusal

/-! ## Verdict, destructor classes, and member state -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Classification of the destructor called on a tracked holder `h`. -/
inductive DestructorKind where
  /-- Raw flat allocator (`free`, `flb_free`, etc.): releases only `h`, never `h->p`. -/
  | rawFlatFree
  /-- Contracted flat release (`q_free`, declared `resource_released` without
      member-effect premise): releases `h`, member custody unmodeled. -/
  | contractedNoMemberPremise
  /-- Destructor whose body releases both `h->p` and `h` (rule 5k P4 or
      member-releasing destructor without a caller-checked member-effect premise). -/
  | memberReleasingDestructor
  /-- Uncontracted destructor (no contract or withheld summary). -/
  | uncontracted
  deriving DecidableEq, Repr

/-- State of an owned member `b` relative to a tracked holder `h` at the point
    `h` is destroyed. -/
inductive MemberState where
  /-- No live or released member was stored into `h` (e.g., `b` was never stored
      into `h` and was released independently, or `h->p = NULL`). -/
  | noneStored
  /-- `b` was stored into `h->p` (`field_links[h]["p"] = {b}`) and is still live. -/
  | liveLinked
  /-- `b` was stored into `h->p` (`field_links[h]["p"] = {b}`) and the caller
      already released `b` separately before destroying `h`. -/
  | releasedSeparately
  deriving DecidableEq, Repr

/-- Concrete runtime outcome after destroying `h` (assuming `h` itself was live
    and any unstored `b` was released once). -/
inductive ConcreteOutcome where
  | ok
  | leak
  | doubleRelease
  | unknownEffect
  deriving DecidableEq, Repr

/-! ## Concrete semantics of holder destruction -/

/-- Concrete runtime effect of calling `d` on a live holder `h` whose member
    slot is in state `m`. -/
def concreteOutcome (d : DestructorKind) (m : MemberState) : ConcreteOutcome :=
  match d, m with
  | .rawFlatFree, .noneStored => .ok
  | .rawFlatFree, .liveLinked => .leak
  | .rawFlatFree, .releasedSeparately => .ok
  | .contractedNoMemberPremise, .noneStored => .ok
  | .contractedNoMemberPremise, .liveLinked => .leak
  | .contractedNoMemberPremise, .releasedSeparately => .unknownEffect
  | .memberReleasingDestructor, .noneStored => .ok
  | .memberReleasingDestructor, .liveLinked => .ok
  | .memberReleasingDestructor, .releasedSeparately => .doubleRelease
  | .uncontracted, _ => .unknownEffect

/-! ## Gateway decision model -/

/-- Whether `h` currently has an active `field_links` entry (`liveLinked` or
    `releasedSeparately`). Note that releasing `b` separately does NOT clear
    `field_links[h]["p"]` in `legacy_transfer.rs`. -/
def hasLinkedFields : MemberState → Bool
  | .noneStored => false
  | .liveLinked => true
  | .releasedSeparately => true

/-- Gateway verdict for destroying a live holder `h` via `d` when its member
    slot is in state `m`, matching `legacy_transfer.rs` lines 9453–9497 and
    `legacy_retained_by.rs` / `legacy_member_effect.rs`. -/
def gatewayVerdict (d : DestructorKind) (m : MemberState) : Verdict :=
  match d with
  | .uncontracted => .unknown
  | .rawFlatFree =>
      match m with
      | .liveLinked => .unsafe_
      | .noneStored | .releasedSeparately => .safe
  | .contractedNoMemberPremise | .memberReleasingDestructor =>
      if hasLinkedFields m then
        .unknown
      else
        .safe

/-! ## Negative fail-closed control theorems -/

/-- Storing `b` into `h->p` and freeing `h` with a plain `q_free(h)` (which
    does not free `h->p`) stays `Unknown` (never `Safe`), while concrete
    execution leaks `b`. -/
theorem plain_q_free_with_linked_member_is_not_safe :
    concreteOutcome .contractedNoMemberPremise .liveLinked = .leak ∧
      gatewayVerdict .contractedNoMemberPremise .liveLinked = .unknown ∧
      gatewayVerdict .contractedNoMemberPremise .liveLinked ≠ .safe := by
  decide

/-- Storing `b` into `h->p` and freeing `h` with a raw flat `free(h)` reports
    `Unsafe` (leak, never `Safe`), matching concrete execution. -/
theorem raw_flat_free_with_linked_member_is_unsafe :
    concreteOutcome .rawFlatFree .liveLinked = .leak ∧
      gatewayVerdict .rawFlatFree .liveLinked = .unsafe_ ∧
      gatewayVerdict .rawFlatFree .liveLinked ≠ .safe := by
  decide

/-- Storing `b` into `h->p`, freeing `b` separately, and then passing `h` to a
    destructor that also frees `h->p` faults with a double release in concrete
    execution and stays `Unknown` (never `Safe`). -/
theorem separate_member_free_then_member_releasing_destructor_is_not_safe :
    concreteOutcome .memberReleasingDestructor .releasedSeparately = .doubleRelease ∧
      gatewayVerdict .memberReleasingDestructor .releasedSeparately = .unknown ∧
      gatewayVerdict .memberReleasingDestructor .releasedSeparately ≠ .safe := by
  decide

/-- Storing `b` into `h->p`, freeing `b` separately, and then passing `h` to a
    declared destructor without a member-effect premise stays `Unknown` (never
    `Safe`). -/
theorem separate_member_free_then_declared_destructor_is_not_safe :
    gatewayVerdict .contractedNoMemberPremise .releasedSeparately = .unknown ∧
      gatewayVerdict .contractedNoMemberPremise .releasedSeparately ≠ .safe := by
  decide

/-- Passing a holder to an uncontracted destructor always stays `Unknown`
    (never `Safe`), regardless of member state. -/
theorem uncontracted_destructor_always_unknown (m : MemberState) :
    gatewayVerdict .uncontracted m = .unknown ∧
      gatewayVerdict .uncontracted m ≠ .safe := by
  cases m <;> decide

/-- Any non-raw destructor without an explicit member-effect premise refuses
    (`Unknown`, never `Safe`) whenever the holder has linked fields. -/
theorem linked_fields_refuse_destructor_without_premise
    (d : DestructorKind) (m : MemberState)
    (hd : d ≠ .rawFlatFree) (hm : hasLinkedFields m = true) :
    gatewayVerdict d m = .unknown ∧ gatewayVerdict d m ≠ .safe := by
  cases d <;> cases m <;> simp_all [hasLinkedFields, gatewayVerdict]

/-! ## Positive control theorems -/

/-- Freeing `b` and `h` independently without storing `b` into `h` executes
    cleanly (`ok`) and certifies `Safe`. -/
theorem independent_release_without_store_is_safe :
    concreteOutcome .contractedNoMemberPremise .noneStored = .ok ∧
      gatewayVerdict .contractedNoMemberPremise .noneStored = .safe := by
  decide

/-- Balanced holder create/destroy with no unmodeled member retention
    (`noneStored`, e.g., scalar/null member only) executes cleanly (`ok`) and
    certifies `Safe` for every contracted destructor. -/
theorem balanced_holder_without_member_retention_is_safe
    (d : DestructorKind) (hd : d ≠ .uncontracted) :
    concreteOutcome d .noneStored = .ok ∧
      gatewayVerdict d .noneStored = .safe := by
  cases d <;> simp_all [concreteOutcome, gatewayVerdict, hasLinkedFields]

/-! ## Master fail-closed soundness and bridge to rule 74a -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
    concrete execution produces neither a leak nor a double release nor an
    unmodeled effect (`concreteOutcome d m = .ok`). -/
theorem soundness_fail_closed (d : DestructorKind) (m : MemberState)
    (hsafe : gatewayVerdict d m = .safe) :
    concreteOutcome d m = .ok := by
  cases d <;> cases m <;> simp_all [gatewayVerdict, hasLinkedFields, concreteOutcome]

/-- Corollary: no concrete leak can ever be certified `Safe`. -/
theorem leak_is_never_safe (d : DestructorKind) (m : MemberState)
    (hleak : concreteOutcome d m = .leak) :
    gatewayVerdict d m ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed d m hsafe
  rw [hleak] at hok
  cases hok

/-- Corollary: no concrete double release can ever be certified `Safe`. -/
theorem double_release_is_never_safe (d : DestructorKind) (m : MemberState)
    (hdbl : concreteOutcome d m = .doubleRelease) :
    gatewayVerdict d m ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed d m hsafe
  rw [hdbl] at hok
  cases hok

/-- Bridge to rule 74a (`QCore.ResultHolderRefusal`): ending a derived
    result-holder retention record at a destructor requires an explicit
    member-effect premise because a member-releasing destructor faults with a
    double release while a member-freeing-absent destructor does not. -/
theorem derived_result_holder_requires_destructor_premise :
    QCore.MemberStoreRetention.checkAll QCore.MemberStoreRetention.Chk.init abstracted ≠ none ∧
      QCore.MemberStoreRetention.execAll QCore.MemberStoreRetention.Mem.init withMemberRelease = none ∧
      QCore.MemberStoreRetention.execAll QCore.MemberStoreRetention.Mem.init withoutMemberRelease ≠ none :=
  the_end_of_record_needs_a_destructor_premise

end QCore.ResultHolderDestructorEffect
