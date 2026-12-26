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

namespace QCore.FragmentCacheSoundness

/-! Fail-closed cache isolation and key soundness model for `.qc` fragment and
component verdict caches. -/

/-- Digests of the six contract side-tables that influence fragment verification
and component verdict semantics. -/
structure ContractTables where
  functions : Nat
  relational : Nat
  quantVariants : Nat
  retaining : Nat
  ownedUnless : Nat
  writtenOnReturn : Nat
  deriving DecidableEq, Repr

/-- Composite cache key for persisted `.qc` fragment and component verdict
cache entries. -/
structure CacheKey where
  formatVersion : Nat
  schemaVersion : Nat
  contracts : ContractTables
  memberFacts : Nat
  syncFacts : Nat
  enforceLinkStanding : Bool
  fragmentDigest : Nat
  deriving DecidableEq, Repr

/-- Fail-closed read admission for the un-scoped verdict cache.
A run carrying run-level facts or enforcing cross-TU link standing must not
read from the un-scoped cache. -/
def canReadCache (hasRunFacts enforceStanding : Bool) : Bool :=
  !hasRunFacts && !enforceStanding

/-- Fail-closed write admission for the un-scoped verdict cache.
A run carrying run-level facts or enforcing cross-TU link standing must not
write into the un-scoped cache. -/
def canWriteCache (hasRunFacts enforceStanding : Bool) : Bool :=
  !hasRunFacts && !enforceStanding

/-- Cache frame header acceptance predicate: a persisted frame is accepted iff
both its format version and schema version match the current versions. -/
def frameAccepted (currentFmt currentSchema frameFmt frameSchema : Nat) : Bool :=
  (frameFmt == currentFmt) && (frameSchema == currentSchema)

theorem canReadCache_iff_unscoped (hasRunFacts enforceStanding : Bool) :
    canReadCache hasRunFacts enforceStanding = true ↔
      hasRunFacts = false ∧ enforceStanding = false := by
  cases hasRunFacts <;> cases enforceStanding <;> decide

theorem canWriteCache_iff_unscoped (hasRunFacts enforceStanding : Bool) :
    canWriteCache hasRunFacts enforceStanding = true ↔
      hasRunFacts = false ∧ enforceStanding = false := by
  cases hasRunFacts <;> cases enforceStanding <;> decide

theorem scoped_cannot_read (hasRunFacts enforceStanding : Bool)
    (hScoped : hasRunFacts = true ∨ enforceStanding = true) :
    canReadCache hasRunFacts enforceStanding = false := by
  cases hasRunFacts <;> cases enforceStanding <;> simp [canReadCache] at hScoped ⊢

theorem scoped_cannot_write (hasRunFacts enforceStanding : Bool)
    (hScoped : hasRunFacts = true ∨ enforceStanding = true) :
    canWriteCache hasRunFacts enforceStanding = false := by
  cases hasRunFacts <;> cases enforceStanding <;> simp [canWriteCache] at hScoped ⊢

/-- If a cache entry is only written when `canWriteCache = true`, no scoped run
(`hasRunFacts = true ∨ enforceStanding = true`) can write into the un-scoped
cache, so an un-scoped reader never observes a scoped entry. -/
theorem unscoped_never_reads_scoped (hasRunFacts enforceStanding : Bool)
    (hWritten : canWriteCache hasRunFacts enforceStanding = true) :
    ¬ (hasRunFacts = true ∨ enforceStanding = true) := by
  cases hasRunFacts <;> cases enforceStanding <;> simp [canWriteCache] at hWritten ⊢

/-- Changing any of the six contract tables (`functions`, `relational`,
`quantVariants`, `retaining`, `ownedUnless`, `writtenOnReturn`) yields a
strictly different `CacheKey`. -/
theorem side_table_change_changes_key (k1 k2 : CacheKey)
    (h : k1.contracts.functions ≠ k2.contracts.functions ∨
         k1.contracts.relational ≠ k2.contracts.relational ∨
         k1.contracts.quantVariants ≠ k2.contracts.quantVariants ∨
         k1.contracts.retaining ≠ k2.contracts.retaining ∨
         k1.contracts.ownedUnless ≠ k2.contracts.ownedUnless ∨
         k1.contracts.writtenOnReturn ≠ k2.contracts.writtenOnReturn) :
    k1 ≠ k2 := by
  intro heq
  subst heq
  rcases h with h | h | h | h | h | h <;> exact h rfl

/-- Changing `memberFacts` or `syncFacts` yields a strictly different
`CacheKey`. -/
theorem run_facts_change_changes_key (k1 k2 : CacheKey)
    (h : k1.memberFacts ≠ k2.memberFacts ∨ k1.syncFacts ≠ k2.syncFacts) :
    k1 ≠ k2 := by
  intro heq
  subst heq
  rcases h with h | h <;> exact h rfl

/-- Changing `enforceLinkStanding` or `fragmentDigest` yields a strictly
different `CacheKey`. -/
theorem standing_or_fragment_change_changes_key (k1 k2 : CacheKey)
    (h : k1.enforceLinkStanding ≠ k2.enforceLinkStanding ∨
         k1.fragmentDigest ≠ k2.fragmentDigest) :
    k1 ≠ k2 := by
  intro heq
  subst heq
  rcases h with h | h <;> exact h rfl

/-- A persisted cache frame whose format version or schema version differs from
the current expected versions is rejected (`frameAccepted = false`). -/
theorem legacy_format_or_schema_rejected
    (currentFmt currentSchema frameFmt frameSchema : Nat)
    (h : frameFmt ≠ currentFmt ∨ frameSchema ≠ currentSchema) :
    frameAccepted currentFmt currentSchema frameFmt frameSchema = false := by
  unfold frameAccepted
  rcases h with hFmt | hSchema
  · simp [hFmt]
  · simp [hSchema]

theorem frameAccepted_iff
    (currentFmt currentSchema frameFmt frameSchema : Nat) :
    frameAccepted currentFmt currentSchema frameFmt frameSchema = true ↔
      frameFmt = currentFmt ∧ frameSchema = currentSchema := by
  unfold frameAccepted
  simp

end QCore.FragmentCacheSoundness
