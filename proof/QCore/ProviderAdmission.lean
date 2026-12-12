-- SPDX-License-Identifier: Apache-2.0
import QCore.VerdictSemigroup

/-!
An operator admits an exact snapshot and the complete binding relation.
Digest comparison, file containment, declaration extraction and the host
dispatch observations and strict signature verification are premises. A provider's description supplies no
review. The model uses numbers for identities and declaration keys.
-/
namespace QCore.ProviderAdmission

structure Snapshot where
  owner : Nat
  version : Nat
  settings : Nat
  modules : List Nat
  lock : Option Nat
  packages : List Nat
  deriving DecidableEq

structure Catalog where
  extended : Bool
  reviewed : Option Snapshot
  observed : Snapshot
  /-- Controlled by the operator, indexed by crate owner. -/
  publisherKey : Nat → Option Nat
  /-- Result of strict verification, absent for a missing or invalid signature. -/
  signedRelease : Option (Nat × Snapshot)
  contained : Bool
  collisionsResolved : Bool
  declarations : List Nat
  bindings : List Nat

def authenticates (c : Catalog) : Bool :=
  match c.publisherKey c.observed.owner with
  | none => false
  | some k => decide (c.signedRelease = some (k, c.observed))

def admits (c : Catalog) : Bool :=
  c.extended && c.contained && c.collisionsResolved && authenticates c &&
  decide (c.reviewed = some c.observed) && !c.declarations.isEmpty &&
  c.declarations.all (fun d => c.bindings.contains d) &&
  c.bindings.all (fun d => c.declarations.contains d)

theorem admission_requires_matching_review (c : Catalog) (h : admits c = true) :
    c.reviewed = some c.observed := by
  simp [admits] at h
  exact h.1.1.1.2

theorem publisher_bound_to_owner_and_release (c : Catalog) (h : admits c = true) :
    ∃ k, c.publisherKey c.observed.owner = some k ∧ c.signedRelease = some (k, c.observed) := by
  simp [admits] at h
  have ha : authenticates c = true := h.1.1.1.1.2
  cases hk : c.publisherKey c.observed.owner with
  | none => simp [authenticates, hk] at ha
  | some k => exact ⟨k, rfl, by simpa [authenticates, hk] using ha⟩

theorem no_publisher_key_is_refused (c : Catalog) (h : c.publisherKey c.observed.owner = none) :
    admits c = false := by
  simp [admits, authenticates, h]

theorem stale_signature_is_refused (c : Catalog) (k : Nat) (s : Snapshot)
    (h : c.signedRelease = some (k, s)) (wrong : c.publisherKey c.observed.owner ≠ some k ∨
      s ≠ c.observed) : admits c = false := by
  apply Bool.eq_false_iff.mpr
  intro accepted
  obtain ⟨pinned, hk, hs⟩ := publisher_bound_to_owner_and_release c accepted
  rw [h] at hs
  obtain ⟨rfl, rfl⟩ := Prod.mk.inj (Option.some.inj hs)
  exact wrong.elim (fun f => f hk) (fun f => f rfl)

theorem every_declaration_bound (c : Catalog) (h : admits c = true) (d : Nat) :
    d ∈ c.declarations ↔ d ∈ c.bindings := by
  simp [admits] at h
  exact ⟨h.1.2 d, h.2 d⟩

theorem revoked_is_refused (c : Catalog) :
    admits {c with reviewed := none} = false := by
  simp [admits]

theorem standalone_is_refused (c : Catalog) :
    admits {c with extended := false} = false := by
  simp [admits]

open QCore.VerdictSemigroup

/-- Only routes that carry the links may publish a bound environment. -/
def publish (c : Catalog) (runsBindings : Bool) (host : V) (links : List V) : Option V :=
  if admits c && runsBindings && !links.isEmpty then some (fold (host :: links))
  else none

theorem unhandled_is_refused (c : Catalog) (host : V) (links : List V) :
    publish c false host links = none := by
  simp [publish]

theorem unresolved_never_safe (c : Catalog) (runsBindings : Bool) (host v : V)
    (links : List V) (h : v ∈ links) (unresolved : v ≠ .safe) :
    publish c runsBindings host links ≠ some .safe := by
  unfold publish
  split
  · exact fun eq => a_non_safe_link_keeps_the_chain_non_safe (List.mem_cons_of_mem host h)
      unresolved (Option.some.inj eq)
  · simp

end QCore.ProviderAdmission
