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

import QCore.IndirectChainAccess
import QCore.BoundUntracked

/-!
# Member-chain resolution with bound roots (card W44-CHAIN-BOUND-ROOT)

The abstract rule implemented by `crates/qcore-c-gateway/src/indirect_chain_access.rs`
(`chain_owner`, `chain_resolves`), `crates/qcore-c-gateway/src/legacy_null_premise.rs`
(`chain_resolves_premised`, `chain_owner_premised`),
`crates/qcore-c-gateway/src/legacy_bound_untracked_store_address.rs`
(`mark_scalar_chains`), and the chain-producing routes in `legacy_classify.rs`,
`legacy_condition_desugar.rs`, `legacy_condition_routes.rs`,
`legacy_call_argument_access.rs`, and `legacy_list_iteration.rs`.

An admitted member chain whose root the body may bind (`rootNeverBound = false`)
resolves soundly in two mutually exclusive ways, and refuses fail-closed in
every other case:

1. **Bound-untracked pointer root** (`BoundUntracked.holds`): the root is an
   eligible pointer (`eligible = true`), has no tracked target (`absent` or
   non-null, non-mixed `targetFree` with `!widened`), has no rooted place bound
   (`rooted = false`), and no reaching path was refused (`refused = false`).
   Every intermediate pointer link must additionally satisfy
   `!memberMayBeNull` (never stored NULL/possibly-null on a reaching path).
2. **Known-live tracked root**: the root is not restricted to untracked-only,
   is bound to a single known, non-null, identity-derived live site
   (`exactlyLive`), and every intermediate pointer link (at most one hop from a
   tracked owner) is bound, non-null, identity-derived, not `memberMayBeNull`,
   and either an unlinked untracked target-free value or the single live child
   recorded in `fieldLink`.

Every freed root, unchecked possibly-null root, unknown/ineligible root,
refused/rooted bound-untracked path, null-stored intermediate link, freed
intermediate child, or tracked owner past the first link refuses fail-closed.
Chain resolution is strictly read-only and never mutates bindings, statuses, or
field links.
-/

namespace QCore.ChainBoundRoot

open QCore.IndirectScalarAccess (Binding Derivation Diagnostic Access)
open QCore.IndirectChainAccess (Owner exactlyLive singleIdentity)
open QCore.BoundUntracked (BindingClass Premise bindingClass premise)

/-- Flow state for W44-CHAIN-BOUND-ROOT: `BoundUntracked.State` plus
`memberMayBeNull` recording whether an intermediate link place was stored as
NULL or possibly-null on any reaching path. -/
structure State where
  bu : BoundUntracked.State
  memberMayBeNull : Nat → Bool

/-- Chain obligation with root eligibility and untracked-only flag, mirroring
`indirect_chain_access::AccessChain`. -/
structure Obligation where
  bu : BoundUntracked.Obligation
  rootUntrackedOnly : Bool

/-- Whether the root qualifies under the per-path bound-untracked premise. -/
def rootIsBoundUntracked (s : State) (c : Obligation) : Bool :=
  !c.bu.base.rootNeverBound && c.bu.eligible && BoundUntracked.holds s.bu c.bu.base.root

/-- Owner reading of the root, mirroring `indirect_chain_access::chain_owner`. -/
def rootOwner (s : State) (c : Obligation) : Option Owner :=
  if c.bu.base.dereferencedRoot then
    let buOk := rootIsBoundUntracked s c
    match s.bu.chain.base.binding c.bu.base.root with
    | none =>
        if c.bu.base.rootNeverBound || buOk then some .untracked else none
    | some b =>
        if b.mayBeNull then none
        else
          match b.targets with
          | [] =>
              if b.unknown && (c.bu.base.rootNeverBound || buOk) then some .untracked else none
          | _ =>
              if c.rootUntrackedOnly then none
              else
                match singleIdentity b with
                | some site =>
                    if exactlyLive s.bu.chain.base site then some (.tracked site) else none
                | none => none
  else if c.bu.base.rootNeverBound then
    some .untracked
  else
    none

/-- Owner reading of one intermediate link at `depth`, mirroring the loop body
of `indirect_chain_access::chain_owner`. -/
def linkOwner (s : State) (c : Obligation) (depth field : Nat) : Owner → Option Owner
  | .untracked =>
      if depth == 0 && !c.bu.base.dereferencedRoot then none
      else if s.memberMayBeNull field then none
      else some .untracked
  | .tracked site =>
      if depth ≠ 0 || !c.bu.base.dereferencedRoot then none
      else
        match s.bu.chain.base.binding c.bu.base.firstPlace with
        | none => none
        | some b =>
            if b.mayBeNull || b.derivation != .identity || s.memberMayBeNull field then none
            else
              match b.targets with
              | [] =>
                  if b.unknown && (s.bu.chain.fieldLink site field).isNone then
                    some .untracked
                  else none
              | _ =>
                  match singleIdentity b with
                  | some child =>
                      if s.bu.chain.fieldLink site field == some b.targets &&
                          exactlyLive s.bu.chain.base child then
                        some (.tracked child)
                      else none
                  | none => none

/-- Walk all intermediate links of `c` starting from `owner`. -/
def walk (s : State) (c : Obligation) : Nat → List Nat → Owner → Option Owner
  | _, [], owner => some owner
  | depth, field :: rest, owner =>
      match linkOwner s c depth field owner with
      | some next => walk s c (depth + 1) rest next
      | none => none

/-- `chain_owner`. -/
def chainOwner (s : State) (c : Obligation) : Option Owner :=
  match rootOwner s c with
  | some owner => walk s c 0 c.bu.base.links owner
  | none => none

/-- `chain_resolves`. -/
def resolves (s : State) (c : Obligation) : Bool :=
  (chainOwner s c).isSome

/-- Whether a root binding qualifies for `null_premise_route::premised`:
target-free, unknown, possibly-null, not widened, not null-joined, and
identity or borrowed-derived (never tracked, never interior/exact/mixed). -/
def premisedRoot (s : State) (nullJoined : Bool) (root : Nat) : Bool :=
  match s.bu.chain.base.binding root with
  | some b =>
      b.targets.isEmpty && b.unknown && b.mayBeNull &&
        b.derivation == .identity && !s.bu.facts.widened && !nullJoined
  | none => false

/-- State with `root` read non-null under the named null-deref premise. -/
def withPremisedRoot (s : State) (root : Nat) : State :=
  { s with
      bu :=
        { s.bu with
            chain :=
              { s.bu.chain with
                  base :=
                    { s.bu.chain.base with
                        binding := fun n =>
                          if n == root then
                            (s.bu.chain.base.binding n).map fun b => { b with mayBeNull := false }
                          else
                            s.bu.chain.base.binding n } } } }

/-- `null_premise_route::chain_resolves_premised`. -/
def resolvesPremised (s : State) (nullJoined : Bool) (c : Obligation) : Bool :=
  if resolves s c then true
  else if c.bu.base.dereferencedRoot && premisedRoot s nullJoined c.bu.base.root then
    resolves (withPremisedRoot s c.bu.base.root) c
  else
    false

/-- Read-only transfer: chain resolution never mutates `s`, only appends
`UnknownAlias` diagnostics for refused chains. -/
def transfer (s : State) (a : Access) (cs : List Obligation) : State × List Diagnostic :=
  ({ s with
       bu :=
         { s.bu with
             chain :=
               { s.bu.chain with
                   base := (IndirectScalarAccess.transfer s.bu.chain.base a).1 } } },
    (IndirectScalarAccess.transfer s.bu.chain.base a).2 ++
      (cs.filter (fun c => !resolves s c)).map (fun c => Diagnostic.unknownAlias c.bu.base.root))

/-! ## State preservation -/

theorem transfer_preserves_field_links_and_null_members
    (s : State) (a : Access) (cs : List Obligation) :
    (transfer s a cs).1.bu.chain.fieldLink = s.bu.chain.fieldLink ∧
      (transfer s a cs).1.memberMayBeNull = s.memberMayBeNull :=
  ⟨rfl, rfl⟩

/-! ## Positive admissions -/

theorem untracked_walk_resolves_when_links_nonnull (s : State) (c : Obligation)
    (hd : c.bu.base.dereferencedRoot = true) :
    ∀ (depth : Nat) (fields : List Nat),
      (∀ f ∈ fields, s.memberMayBeNull f = false) →
      walk s c depth fields .untracked = some .untracked := by
  intro depth fields
  induction fields generalizing depth with
  | nil => intro _; rfl
  | cons f rest ih =>
    intro hnn
    have hf : s.memberMayBeNull f = false := hnn f (by simp)
    have hrest : ∀ g ∈ rest, s.memberMayBeNull g = false := fun g hg => hnn g (by simp [hg])
    simp [walk, linkOwner, hd, hf, ih (depth + 1) hrest]

/-- An eligible, unbound, unrooted, unrefused bound-untracked root resolves
when every intermediate link is non-null. -/
theorem bound_untracked_unbound_root_resolves (s : State) (c : Obligation)
    (hd : c.bu.base.dereferencedRoot = true)
    (hn : c.bu.base.rootNeverBound = false)
    (he : c.bu.eligible = true)
    (hb : s.bu.chain.base.binding c.bu.base.root = none)
    (hr : s.bu.facts.rooted c.bu.base.root = false)
    (hf : s.bu.facts.refused = false)
    (hnn : ∀ f ∈ c.bu.base.links, s.memberMayBeNull f = false) :
    resolves s c = true := by
  have hholds : BoundUntracked.holds s.bu c.bu.base.root = true := by
    simp [BoundUntracked.holds, hb, bindingClass, hr, hf, premise]
  have hbu : rootIsBoundUntracked s c = true := by
    simp [rootIsBoundUntracked, hn, he, hholds]
  have hroot : rootOwner s c = some .untracked := by
    simp [rootOwner, hd, hb, hbu]
  have hwalk := untracked_walk_resolves_when_links_nonnull s c hd 0 c.bu.base.links hnn
  simp [resolves, chainOwner, hroot, hwalk]

/-- A known-live tracked root with a single live, non-null, linked child
resolves. -/
theorem live_tracked_root_with_live_linked_child_resolves (s : State) (c : Obligation)
    (site child field : Nat)
    (hd : c.bu.base.dereferencedRoot = true)
    (huo : c.rootUntrackedOnly = false)
    (hlinks : c.bu.base.links = [field])
    (hrootb : s.bu.chain.base.binding c.bu.base.root = some ⟨[site], false, false, .identity⟩)
    (hrootl : exactlyLive s.bu.chain.base site = true)
    (hplaceb : s.bu.chain.base.binding c.bu.base.firstPlace = some ⟨[child], false, false, .identity⟩)
    (hnn : s.memberMayBeNull field = false)
    (hfl : s.bu.chain.fieldLink site field = some [child])
    (hchildl : exactlyLive s.bu.chain.base child = true) :
    resolves s c = true := by
  have hroot : rootOwner s c = some (.tracked site) := by
    simp [rootOwner, hd, hrootb, huo, singleIdentity, hrootl]
  have hlink : linkOwner s c 0 field (.tracked site) = some (.tracked child) := by
    simp [linkOwner, hd, hplaceb, hnn, singleIdentity, hfl, hchildl]
  simp [resolves, chainOwner, hroot, hlinks, walk, hlink]

/-! ## Fail-closed refusals -/

/-- An unchecked possibly-null root always refuses in `resolves`. -/
theorem unchecked_nullable_root_refuses (s : State) (c : Obligation) (b : Binding)
    (hd : c.bu.base.dereferencedRoot = true)
    (hb : s.bu.chain.base.binding c.bu.base.root = some b)
    (hnull : b.mayBeNull = true) :
    resolves s c = false := by
  simp [resolves, chainOwner, rootOwner, hd, hb, hnull]

/-- A freed (not `exactlyLive`) tracked root always refuses. -/
theorem freed_tracked_root_refuses (s : State) (c : Obligation) (site : Nat)
    (hd : c.bu.base.dereferencedRoot = true)
    (hb : s.bu.chain.base.binding c.bu.base.root = some ⟨[site], false, false, .identity⟩)
    (hdead : exactlyLive s.bu.chain.base site = false) :
    resolves s c = false := by
  cases huo : c.rootUntrackedOnly <;>
    simp [resolves, chainOwner, rootOwner, hd, hb, huo, singleIdentity, hdead]

/-- An unbound root that is neither never-bound nor eligible refuses. -/
theorem unknown_ineligible_root_refuses (s : State) (c : Obligation)
    (hd : c.bu.base.dereferencedRoot = true)
    (hn : c.bu.base.rootNeverBound = false)
    (he : c.bu.eligible = false)
    (hb : s.bu.chain.base.binding c.bu.base.root = none) :
    resolves s c = false := by
  simp [resolves, chainOwner, rootOwner, rootIsBoundUntracked, hd, hn, he, hb]

/-- A bound-untracked root on a path with a prior refusal refuses. -/
theorem refused_path_bound_untracked_root_refuses (s : State) (c : Obligation)
    (hd : c.bu.base.dereferencedRoot = true)
    (hn : c.bu.base.rootNeverBound = false)
    (hb : s.bu.chain.base.binding c.bu.base.root = none)
    (hf : s.bu.facts.refused = true) :
    resolves s c = false := by
  have hh : BoundUntracked.holds s.bu c.bu.base.root = false := by
    cases hr : s.bu.facts.rooted c.bu.base.root <;>
      simp [BoundUntracked.holds, hb, bindingClass, hr, hf, premise]
  simp [resolves, chainOwner, rootOwner, rootIsBoundUntracked, hd, hn, hb, hh]

/-- A bound-untracked root with a rooted place bound refuses. -/
theorem rooted_place_bound_untracked_root_refuses (s : State) (c : Obligation)
    (hd : c.bu.base.dereferencedRoot = true)
    (hn : c.bu.base.rootNeverBound = false)
    (hb : s.bu.chain.base.binding c.bu.base.root = none)
    (hr : s.bu.facts.rooted c.bu.base.root = true) :
    resolves s c = false := by
  have hh : BoundUntracked.holds s.bu c.bu.base.root = false := by
    simp [BoundUntracked.holds, hb, bindingClass, hr, premise]
  simp [resolves, chainOwner, rootOwner, rootIsBoundUntracked, hd, hn, hb, hh]

/-- A null-stored intermediate link under an untracked owner refuses. -/
theorem null_intermediate_link_untracked_refuses (s : State) (c : Obligation)
    (depth field : Nat) (hnull : s.memberMayBeNull field = true) :
    linkOwner s c depth field .untracked = none := by
  cases hd : (depth == 0 && !c.bu.base.dereferencedRoot) <;>
    simp [linkOwner, hd, hnull]

/-- A freed intermediate child under a tracked owner refuses. -/
theorem freed_intermediate_child_refuses (s : State) (c : Obligation)
    (field site child : Nat)
    (hd : c.bu.base.dereferencedRoot = true)
    (hp : s.bu.chain.base.binding c.bu.base.firstPlace = some ⟨[child], false, false, .identity⟩)
    (hdead : exactlyLive s.bu.chain.base child = false) :
    linkOwner s c 0 field (.tracked site) = none := by
  cases hnn : s.memberMayBeNull field <;>
    simp [linkOwner, hd, hp, hnn, singleIdentity, hdead]

/-- A null-stored or possibly-null intermediate link under a tracked owner refuses. -/
theorem nullable_intermediate_link_tracked_refuses (s : State) (c : Obligation)
    (field site : Nat) (b : Binding)
    (hp : s.bu.chain.base.binding c.bu.base.firstPlace = some b)
    (hnull : b.mayBeNull = true ∨ s.memberMayBeNull field = true) :
    linkOwner s c 0 field (.tracked site) = none := by
  cases hd : c.bu.base.dereferencedRoot
  · simp [linkOwner, hd]
  · rcases hnull with h | h <;> simp [linkOwner, hd, hp, h]

/-- An unbound intermediate link under a tracked owner refuses. -/
theorem unbound_intermediate_link_tracked_refuses (s : State) (c : Obligation)
    (field site : Nat)
    (hp : s.bu.chain.base.binding c.bu.base.firstPlace = none) :
    linkOwner s c 0 field (.tracked site) = none := by
  cases hd : c.bu.base.dereferencedRoot <;> simp [linkOwner, hd, hp]

/-- A tracked owner past the first link always refuses. -/
theorem tracked_root_past_first_link_refuses (s : State) (c : Obligation)
    (depth field site : Nat) :
    linkOwner s c (depth + 1) field (.tracked site) = none := by
  simp [linkOwner]

/-- `resolvesPremised` never admits a tracked (`targets ≠ []`) possibly-null root. -/
theorem tracked_root_never_premised (s : State) (nullJoined : Bool) (c : Obligation) (b : Binding)
    (hd : c.bu.base.dereferencedRoot = true)
    (hb : s.bu.chain.base.binding c.bu.base.root = some b)
    (ht : b.targets ≠ [])
    (hnull : b.mayBeNull = true) :
    resolvesPremised s nullJoined c = false := by
  have hres : resolves s c = false := unchecked_nullable_root_refuses s c b hd hb hnull
  have hemp : b.targets.isEmpty = false := by
    cases h : b.targets with
    | nil => exact absurd h ht
    | cons _ _ => rfl
  have hprem : premisedRoot s nullJoined c.bu.base.root = false := by
    simp [premisedRoot, hb, hemp]
  simp [resolvesPremised, hres, hprem]

/-! ## Non-vacuity witnesses -/

/-- Example state:
- root 0: unbound bound-untracked pointer;
- root 1: live tracked site 7, with live linked child site 8 at place 2 (field 4),
  and freed linked child site 9 at place 3 (field 5);
- field 6 is stored NULL (`memberMayBeNull 6 = true`). -/
def exampleState (refused : Bool) : State :=
  { bu := BoundUntracked.exampleState refused
    memberMayBeNull := fun f => f == 6 }

theorem witness_bound_untracked_root_admitted :
    resolves (exampleState false) ⟨⟨⟨0, true, false, 99, [10, 11]⟩, true⟩, false⟩ = true := by
  decide

theorem witness_bound_untracked_root_after_refusal_refused :
    resolves (exampleState true) ⟨⟨⟨0, true, false, 99, [10, 11]⟩, true⟩, false⟩ = false := by
  decide

theorem witness_bound_untracked_null_link_refused :
    resolves (exampleState false) ⟨⟨⟨0, true, false, 99, [6, 11]⟩, true⟩, false⟩ = false := by
  decide

theorem witness_tracked_live_root_and_child_admitted :
    resolves (exampleState false) ⟨⟨⟨1, true, false, 2, [4]⟩, true⟩, false⟩ = true := by
  decide

theorem witness_tracked_freed_child_refused :
    resolves (exampleState false) ⟨⟨⟨1, true, false, 3, [5]⟩, true⟩, false⟩ = false := by
  decide

end QCore.ChainBoundRoot
