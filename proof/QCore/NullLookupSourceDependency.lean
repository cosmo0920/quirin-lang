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

import QCore.NullLookupEvent

/-!
# Fail-closed source dependency boundary for allocator and lookup results (card NULL-LOOKUP-SOURCE-DEPENDENCY)

Formalizes the fail-closed soundness boundary for null-dereference verdicts
resting on declared allocator or lookup source contracts (`null_deref/walk.rs`
and `null_deref/witness.rs`):

* **Absent contract fails closed** (`absent_contract_unguarded_is_unknown`,
  `absent_contract_unguarded_never_safe`): removing a callee's resource contract
  classifies its result as `UncontractedResult`, so an unguarded dereference
  yields `Unknown` and never certifies `Safe`.
* **Nullable allocator or lookup contract fails closed**
  (`nullable_alloc_unguarded_never_safe`, `nullable_lookup_unguarded_never_safe`):
  weakening a non-null allocator (`resource_return_owned(nonnull)`) or lookup
  (`resource_return_borrowed_from(P, nonnull)`) contract to `nullable` causes an
  unguarded dereference to become non-`Safe` (`Unsafe` when the miss/failure is
  named, `Unknown` when rule 39 refuses a lookup miss).
* **Relative non-null lookup requires a proved non-null base**
  (`nonnull_lookup_maybe_base_unguarded_never_safe`): `resource_return_borrowed_from(P, nonnull)`
  is relative to `P`; if `P` is not proved non-null, an unguarded dereference
  of the lookup result stays fail-closed `Unknown`.
* **Explicit non-null contract or explicit `if (!p)` guard certifies `Safe`**
  (`nonnull_alloc_certifies_safe`, `nonnull_lookup_with_proved_base_certifies_safe`,
  `explicit_guard_always_certifies_safe`, `safe_iff_guard_or_proved_nonnull_contract`).
* **Contract-weakening monotonicity**
  (`weakening_alloc_contract_revokes_safe`, `weakening_lookup_contract_revokes_safe`):
  removing or weakening a non-null source contract strictly revokes `Safe` on an
  unguarded dereference.
* **Dependency attribution soundness**
  (`unguarded_safe_requires_recorded_dependency`): every unguarded `Safe` verdict
  necessarily rests on a recorded declared source dependency.

## What this is not

A model of C or Clang's AST: that `null_deref/walk.rs` and `null_deref/witness.rs`
implement these exact contract-absence, nullable-weakening, and guard behaviors
on real Clang ASTs is pinned by the integration controls in
`crates/qcore-c-gateway/tests/null_lookup_source_dependency.rs`.
-/

namespace QCore.NullLookupSourceDependency

open QCore.NullDeref (Verdict)
open QCore.NullLookupEvent (Tie State MissEvent missEvent)
open QCore.NullTriagePaths (conclude)

/-- Declared resource-return contract for the allocator or lookup callee. -/
inductive SourceContract where
  /-- No resource contract declared for the callee (`UncontractedResult`). -/
  | absent
  /-- Declared nullable allocator (`resource_return_owned(nullable)`). -/
  | allocNullable
  /-- Declared non-null allocator (`resource_return_owned(nonnull)`). -/
  | allocNonNull
  /-- Declared nullable lookup (`resource_return_borrowed_from(P, nullable)`). -/
  | lookupNullable
  /-- Declared non-null lookup (`resource_return_borrowed_from(P, nonnull)`). -/
  | lookupNonNull
  deriving DecidableEq, Repr

/-- Nullness status of the parent/base pointer passed to a derived lookup. -/
inductive BaseNullness where
  /-- The base argument is proved non-null at the call site. -/
  | provedNonNull
  /-- The base argument is not proved non-null (may be NULL). -/
  | maybeNull
  deriving DecidableEq, Repr

/-- Guard discipline dominating the dereference of the call result. -/
inductive GuardDiscipline where
  /-- Explicit null guard on the returned pointer (`if (!p) return ...;`). -/
  | explicitNullGuard
  /-- Dereference without a dominating null guard on the returned pointer. -/
  | unguarded
  deriving DecidableEq, Repr

/-- Contract dependency kind recorded when a row rests on a declared source contract. -/
inductive SourceDependencyKind where
  /-- Depends on `declared:<callee>` (allocator or nullable lookup contract). -/
  | declaredCallee
  /-- Depends on `declared:<callee>` together with the proved non-null base. -/
  | declaredWithBase
  deriving DecidableEq, Repr

/-- Whether the declared source contract and base nullness suffice to prove the
call result non-null without an explicit guard. -/
def contractCertifiesNonNull (c : SourceContract) (b : BaseNullness) : Bool :=
  match c, b with
  | .allocNonNull, _ => true
  | .lookupNonNull, .provedNonNull => true
  | _, _ => false

/-- Source dependency attribution for a dereference resting on a callee contract. -/
def sourceDependency (c : SourceContract) (b : BaseNullness) (g : GuardDiscipline) :
    Option SourceDependencyKind :=
  match g with
  | .explicitNullGuard => none
  | .unguarded =>
      match c, b with
      | .allocNonNull, _ => some .declaredCallee
      | .lookupNonNull, .provedNonNull => some .declaredWithBase
      | .allocNullable, _ => some .declaredCallee
      | .lookupNullable, _ => some .declaredCallee
      | .absent, _ => none
      | .lookupNonNull, .maybeNull => none

/-- Fail-closed verdict for dereferencing an allocator or lookup call result. -/
def sourceDerefVerdict (c : SourceContract) (b : BaseNullness) (g : GuardDiscipline)
    (t : Tie) (s : State) : Verdict :=
  match g with
  | .explicitNullGuard => .safe
  | .unguarded =>
      match c with
      | .allocNonNull => .safe
      | .lookupNonNull =>
          match b with
          | .provedNonNull => .safe
          | .maybeNull => .unknown
      | .absent => .unknown
      | .allocNullable => .«unsafe»
      | .lookupNullable =>
          match missEvent t s with
          | .named => .«unsafe»
          | .refused => .unknown

/-- Whether path search on a nullable lookup is complete under rule 39. -/
def lookupSearchComplete (t : Tie) (s : State) : Bool :=
  match missEvent t s with
  | .named => true
  | .refused => false

/-! ## Soundness and fail-closed boundary theorems -/

/-- **An absent contract on an unguarded dereference yields `Unknown`.** -/
theorem absent_contract_unguarded_is_unknown (b : BaseNullness) (t : Tie) (s : State) :
    sourceDerefVerdict .absent b .unguarded t s = .unknown := rfl

/-- **An absent contract never certifies an unguarded dereference `Safe`.** -/
theorem absent_contract_unguarded_never_safe (b : BaseNullness) (t : Tie) (s : State) :
    sourceDerefVerdict .absent b .unguarded t s ≠ .safe := by
  simp [sourceDerefVerdict]

/-- **A nullable allocator contract on an unguarded dereference yields `Unsafe`.** -/
theorem nullable_alloc_unguarded_is_unsafe (b : BaseNullness) (t : Tie) (s : State) :
    sourceDerefVerdict .allocNullable b .unguarded t s = .«unsafe» := rfl

/-- **A nullable allocator contract never certifies an unguarded dereference `Safe`.** -/
theorem nullable_alloc_unguarded_never_safe (b : BaseNullness) (t : Tie) (s : State) :
    sourceDerefVerdict .allocNullable b .unguarded t s ≠ .safe := by
  simp [sourceDerefVerdict]

/-- **A nullable lookup contract never certifies an unguarded dereference `Safe`.** -/
theorem nullable_lookup_unguarded_never_safe (b : BaseNullness) (t : Tie) (s : State) :
    sourceDerefVerdict .lookupNullable b .unguarded t s ≠ .safe := by
  unfold sourceDerefVerdict
  cases missEvent t s <;> simp

/-- **A non-null lookup contract with an unproved (possibly NULL) base never
certifies an unguarded dereference `Safe`.** -/
theorem nonnull_lookup_maybe_base_unguarded_never_safe (t : Tie) (s : State) :
    sourceDerefVerdict .lookupNonNull .maybeNull .unguarded t s ≠ .safe := by
  simp [sourceDerefVerdict]

/-- **An explicit non-null allocator contract certifies an unguarded dereference `Safe`.** -/
theorem nonnull_alloc_certifies_safe (b : BaseNullness) (t : Tie) (s : State) :
    sourceDerefVerdict .allocNonNull b .unguarded t s = .safe := rfl

/-- **An explicit non-null lookup contract with a proved non-null base certifies
an unguarded dereference `Safe`.** -/
theorem nonnull_lookup_with_proved_base_certifies_safe (t : Tie) (s : State) :
    sourceDerefVerdict .lookupNonNull .provedNonNull .unguarded t s = .safe := rfl

/-- **An explicit `if (!p)` guard on the returned pointer certifies `Safe`
regardless of whether the source contract is absent or nullable.** -/
theorem explicit_guard_always_certifies_safe
    (c : SourceContract) (b : BaseNullness) (t : Tie) (s : State) :
    sourceDerefVerdict c b .explicitNullGuard t s = .safe := rfl

/-- **Exact characterization of `Safe`**: a dereference is certified `Safe` if
and only if it is dominated by an explicit null guard or backed by a non-null
source contract (with a proved non-null base for derived lookups). -/
theorem safe_iff_guard_or_proved_nonnull_contract
    (c : SourceContract) (b : BaseNullness) (g : GuardDiscipline) (t : Tie) (s : State) :
    sourceDerefVerdict c b g t s = .safe ↔
      g = .explicitNullGuard ∨ contractCertifiesNonNull c b = true := by
  cases g with
  | explicitNullGuard =>
      simp [sourceDerefVerdict]
  | unguarded =>
      cases c with
      | absent =>
          simp [sourceDerefVerdict, contractCertifiesNonNull]
      | allocNullable =>
          simp [sourceDerefVerdict, contractCertifiesNonNull]
      | allocNonNull =>
          simp [sourceDerefVerdict, contractCertifiesNonNull]
      | lookupNullable =>
          simp [sourceDerefVerdict, contractCertifiesNonNull]
          cases missEvent t s <;> simp
      | lookupNonNull =>
          cases b <;> simp [sourceDerefVerdict, contractCertifiesNonNull]

/-- **Removing or weakening a non-null allocator contract revokes `Safe` on an
unguarded dereference.** -/
theorem weakening_alloc_contract_revokes_safe (b : BaseNullness) (t : Tie) (s : State) :
    sourceDerefVerdict .allocNonNull b .unguarded t s = .safe ∧
    sourceDerefVerdict .allocNullable b .unguarded t s ≠ .safe ∧
    sourceDerefVerdict .absent b .unguarded t s ≠ .safe :=
  ⟨rfl, nullable_alloc_unguarded_never_safe b t s, absent_contract_unguarded_never_safe b t s⟩

/-- **Removing or weakening a non-null lookup contract revokes `Safe` on an
unguarded dereference.** -/
theorem weakening_lookup_contract_revokes_safe (t : Tie) (s : State) :
    sourceDerefVerdict .lookupNonNull .provedNonNull .unguarded t s = .safe ∧
    sourceDerefVerdict .lookupNullable .provedNonNull .unguarded t s ≠ .safe ∧
    sourceDerefVerdict .absent .provedNonNull .unguarded t s ≠ .safe :=
  ⟨rfl,
   nullable_lookup_unguarded_never_safe .provedNonNull t s,
   absent_contract_unguarded_never_safe .provedNonNull t s⟩

/-- **Dependency attribution soundness**: every unguarded dereference certified
`Safe` necessarily rests on a recorded declared source dependency. -/
theorem unguarded_safe_requires_recorded_dependency
    (c : SourceContract) (b : BaseNullness) (t : Tie) (s : State)
    (hsafe : sourceDerefVerdict c b .unguarded t s = .safe) :
    (sourceDependency c b .unguarded).isSome = true := by
  cases c with
  | allocNonNull => rfl
  | lookupNonNull =>
      cases b with
      | provedNonNull => rfl
      | maybeNull => exact absurd hsafe (nonnull_lookup_maybe_base_unguarded_never_safe t s)
  | absent => exact absurd hsafe (absent_contract_unguarded_never_safe b t s)
  | allocNullable => exact absurd hsafe (nullable_alloc_unguarded_never_safe b t s)
  | lookupNullable =>
      exact absurd hsafe (nullable_lookup_unguarded_never_safe b t s)

/-- **A refused nullable lookup miss never concludes rule 15t `"infeasible"`.** -/
theorem refused_nullable_lookup_never_concludes_infeasible
    (t : Tie) (s : State) (href : missEvent t s = .refused) (exact inexact : Bool) :
    conclude exact inexact (lookupSearchComplete t s) ≠ "infeasible" := by
  unfold lookupSearchComplete
  rw [href]
  exact QCore.NullLookupEvent.a_refused_miss_never_concludes_infeasible exact inexact

/-! ## Decision-table vectors -/

def verdictName : Verdict → String
  | .safe => "Safe"
  | .pending => "Pending"
  | .unknown => "Unknown"
  | .«unsafe» => "Unsafe"

def sourceDependencyVectors :
    List (SourceContract × BaseNullness × GuardDiscipline × Tie × State × String) := [
  (.allocNonNull, .maybeNull, .unguarded, .none, .free, "Safe"),
  (.allocNullable, .maybeNull, .unguarded, .none, .free, "Unsafe"),
  (.absent, .maybeNull, .unguarded, .none, .free, "Unknown"),
  (.allocNullable, .maybeNull, .explicitNullGuard, .none, .free, "Safe"),
  (.absent, .maybeNull, .explicitNullGuard, .none, .free, "Safe"),
  (.lookupNonNull, .provedNonNull, .unguarded, .none, .free, "Safe"),
  (.lookupNonNull, .maybeNull, .unguarded, .none, .free, "Unknown"),
  (.lookupNullable, .provedNonNull, .unguarded, .none, .free, "Unsafe"),
  (.lookupNullable, .provedNonNull, .unguarded, .none, .correlated, "Unknown"),
  (.lookupNullable, .provedNonNull, .explicitNullGuard, .none, .free, "Safe"),
  (.absent, .provedNonNull, .unguarded, .none, .free, "Unknown")
]

theorem source_dependency_vectors_hold :
    sourceDependencyVectors.all
      (fun (c, b, g, t, s, expected) =>
        verdictName (sourceDerefVerdict c b g t s) == expected) = true := by
  decide

end QCore.NullLookupSourceDependency
