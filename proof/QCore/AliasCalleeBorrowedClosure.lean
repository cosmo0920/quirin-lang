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

import QCore.TypedRootDeclarations
import QCore.IndirectCalls

/-!
# Callee borrowed closure for formal pointer roots
(card W47-ALIAS-CALLEE-BORROWED-CLOSURE, gateway rules 5b, 10l, 10o)

Formalizes the fail-closed conformance boundary of the `never_bound` closure
for formal pointer parameters, corresponding to:

* `crates/qcore-c-gateway/src/borrowed_actual.rs` (`UntrackedBases`,
  `untracked_bases`, `seed_addresses_and_writes`, `seed_call_arguments`,
  `close_over_assignments`, `close_over_nested_assignments`)
* `crates/qcore-c-gateway/src/typed_root_declarations.rs` (`RootDeclarations`,
  `ast_never_bound`, `served_never_bound`)
* `crates/qcore-c-gateway/src/legacy_typed_roots.rs` (`joined_never_bound`,
  `position_never_bound`)

Key invariants proved:
1. Passing a formal pointer `s` to an uncontracted call (`opaque(s)`), to any
   non-`Borrowed` custody position of a contracted call (such as `q_free(s)`
   with `Released`, `Consumed`, `Owned`, `Stored`, `Out`, `Removed`, or an
   argument beyond the declared parameter vector without a variadic tail),
   taking its address (`&s`, even at a `Borrowed` call position), or
   reassigning it from an opaque call or bound name (`s = q_alloc()`) marks
   `s` as bound (NOT `never_bound`) in both the lexical and AST closures.
2. When a formal pointer is not `never_bound`, any subsequent member access
   (`s->a = 1;`) stays fail-closed (`Unknown`, never `Safe`) unless the flow
   independently proves `s` live/untracked.
3. Unreadable declarations refuse all names (`never_bound = false`), and the
   joined lexical/AST closure (`joinedNeverBound`) is strictly fail-closed:
   a binding in either closure refuses `s`.
4. Positive control: a formal pointer passed only to contracted `Borrowed`
   callees (`r_borrow_code(s); s->a = 1;`) stays `never_bound` (and `¬ Bound`
   in `QCore.TypedRootDeclarations.Bound`) and certifies `Safe`.
5. Soundness witness: treating an uncontracted callee as `Borrowed` would
   admit a use-after-free when the uncontracted callee releases `s`.
-/

namespace QCore.AliasCalleeBorrowedClosure

open QCore.TypedRootDeclarations (BindingEvent Bound seeds)
open QCore.IndirectCalls (Verdict)

/-! ## Parameter contract classification -/

/-- Effective contract classification of a call's parameter position, matching
    `seed_call_arguments` in `borrowed_actual.rs` and `Walk::call` in
    `typed_root_declarations.rs`. -/
inductive ParamContract where
  /-- Callee has no contract (and no validated W4 summary). -/
  | uncontracted
  /-- Callee's contract (or validated W4 summary) declares `Borrowed` at this
      parameter index. -/
  | borrowed
  /-- Callee's contract declares `Released` (e.g. `q_free(s)`). -/
  | released
  /-- Callee's contract declares `Consumed`. -/
  | consumed
  /-- Callee's contract declares `Owned`. -/
  | owned
  /-- Callee's contract declares `Stored`. -/
  | stored
  /-- Callee's contract declares `Out`. -/
  | out
  /-- Callee's contract declares `Removed`. -/
  | removed
  /-- Argument index lies beyond the declared parameter vector and the callee
      has no declared variadic data tail. -/
  | beyondDecl
  deriving DecidableEq, Repr

/-- Only a declared `Borrowed` parameter position is exempt from seeding the
    actual's root in `seed_call_arguments`. -/
def isBorrowedPosition : ParamContract → Bool
  | .borrowed => true
  | _ => false

/-! ## Formal pointer usage events and closure correspondence -/

/-- Usage events involving a formal pointer `s` in a function body. -/
inductive FormalEvent where
  /-- Passing `s` bare as an actual at a call position with `mode`. -/
  | passedBare (mode : ParamContract)
  /-- Taking the address of the formal itself (`&s`), regardless of whether
      the surrounding call is contracted `Borrowed` or uncontracted. -/
  | addressTaken
  /-- Reassigning `s = q_alloc()` (assignment from an opaque call). -/
  | reassignedFromCall
  /-- Incrementing, decrementing, or compound-assigning `s` (`s++`, `s += 1`). -/
  | incOrCompound
  /-- Accessing a scalar member through `s` (`s->a = 1`, `s->a`). -/
  | memberAccess
  deriving DecidableEq, Repr

/-- Exact correspondence between a `FormalEvent` on formal `s` and the
    `QCore.TypedRootDeclarations.BindingEvent` extracted by the AST/lexical
    closures. -/
def toBindingEvent (s : Nat) : FormalEvent → Option BindingEvent
  | .passedBare mode =>
      if isBorrowedPosition mode then
        some (.borrowedActual [s])
      else
        some (.custodyActual [s])
  | .addressTaken => some (.addressOf s)
  | .reassignedFromCall => some (.assign s true [])
  | .incOrCompound => some (.incDec s)
  | .memberAccess => none

/-- Lift a list of formal usage events to the `BindingEvent` list of
    `QCore.TypedRootDeclarations`. -/
def toBindingEvents (s : Nat) (events : List FormalEvent) : List BindingEvent :=
  events.filterMap (toBindingEvent s)

/-- Whether a single event on formal `s` places `s` into `UntrackedBases.risky`. -/
def eventBinds : FormalEvent → Bool
  | .passedBare mode => !isBorrowedPosition mode
  | .addressTaken => true
  | .reassignedFromCall => true
  | .incOrCompound => true
  | .memberAccess => false

/-- Exact model of `UntrackedBases::never_bound(s)` in `borrowed_actual.rs`:
    true iff the declaration reader succeeded (`readable = true`) and no event
    in the body binds `s`. -/
def neverBound (readable : Bool) (events : List FormalEvent) : Bool :=
  readable && !(events.any eventBinds)

/-- Exact model of `Parser::joined_never_bound(s)` in `legacy_typed_roots.rs`:
    the conservative conjunction of the lexical closure (`neverBound`) and the
    AST closure (`!astBinds`). -/
def joinedNeverBound (lexReadable : Bool) (lexEvents : List FormalEvent) (astBinds : Bool) : Bool :=
  neverBound lexReadable lexEvents && !astBinds

/-- Verdict for a subsequent member access `s->a = 1;` after `events`:
    certifies `Safe` only when `neverBound` holds (or the flow independently
    proves `s` live/untracked); otherwise stays `Unknown` (fail-closed). -/
def accessVerdict (readable : Bool) (events : List FormalEvent) (flowProvedLive : Bool) : Verdict :=
  if neverBound readable events || flowProvedLive then .safe else .unknown

/-! ## Fail-closed binding theorems -/

/-- Any binding event in `events` forces `neverBound` to `false`. -/
theorem binding_event_refuses_never_bound (readable : Bool) (events : List FormalEvent)
    (e : FormalEvent) (hmem : e ∈ events) (hbind : eventBinds e = true) :
    neverBound readable events = false := by
  unfold neverBound
  have hany : events.any eventBinds = true := List.any_eq_true.mpr ⟨e, hmem, hbind⟩
  simp [hany]

/-- Passing formal `s` to an uncontracted callee (`opaque(s)`) refuses
    `neverBound` and establishes `Bound (toBindingEvents s events) s`. -/
theorem uncontracted_call_binds_formal (readable : Bool) (s : Nat) (events : List FormalEvent)
    (hmem : FormalEvent.passedBare .uncontracted ∈ events) :
    neverBound readable events = false ∧ Bound (toBindingEvents s events) s := by
  refine ⟨binding_event_refuses_never_bound readable events _ hmem rfl, ?_⟩
  apply Bound.seed (e := .custodyActual [s])
  · exact List.mem_filterMap.mpr ⟨.passedBare .uncontracted, hmem, rfl⟩
  · simp [seeds]

/-- Taking the address of formal `s` (`&s`) refuses `neverBound` and
    establishes `Bound (toBindingEvents s events) s`, even when `&s` is passed
    to a contracted `Borrowed` callee. -/
theorem address_taken_binds_formal (readable : Bool) (s : Nat) (events : List FormalEvent)
    (hmem : FormalEvent.addressTaken ∈ events) :
    neverBound readable events = false ∧ Bound (toBindingEvents s events) s := by
  refine ⟨binding_event_refuses_never_bound readable events _ hmem rfl, ?_⟩
  apply Bound.seed (e := .addressOf s)
  · exact List.mem_filterMap.mpr ⟨.addressTaken, hmem, rfl⟩
  · simp [seeds]

/-- Passing formal `s` to a releasing callee (`q_free(s)`) refuses `neverBound`
    and establishes `Bound (toBindingEvents s events) s`. -/
theorem released_call_binds_formal (readable : Bool) (s : Nat) (events : List FormalEvent)
    (hmem : FormalEvent.passedBare .released ∈ events) :
    neverBound readable events = false ∧ Bound (toBindingEvents s events) s := by
  refine ⟨binding_event_refuses_never_bound readable events _ hmem rfl, ?_⟩
  apply Bound.seed (e := .custodyActual [s])
  · exact List.mem_filterMap.mpr ⟨.passedBare .released, hmem, rfl⟩
  · simp [seeds]

/-- Passing formal `s` at any non-`Borrowed` parameter position refuses
    `neverBound` and establishes `Bound (toBindingEvents s events) s`. -/
theorem non_borrowed_custody_binds_formal (readable : Bool) (s : Nat)
    (mode : ParamContract) (events : List FormalEvent)
    (hnonb : isBorrowedPosition mode = false)
    (hmem : FormalEvent.passedBare mode ∈ events) :
    neverBound readable events = false ∧ Bound (toBindingEvents s events) s := by
  refine ⟨binding_event_refuses_never_bound readable events _ hmem (by simp [eventBinds, hnonb]), ?_⟩
  apply Bound.seed (e := .custodyActual [s])
  · exact List.mem_filterMap.mpr ⟨.passedBare mode, hmem, by simp [toBindingEvent, hnonb]⟩
  · simp [seeds]

/-- Reassigning formal `s` from a call (`s = q_alloc()`) refuses `neverBound`
    and establishes `Bound (toBindingEvents s events) s`. -/
theorem reassigned_from_call_binds_formal (readable : Bool) (s : Nat) (events : List FormalEvent)
    (hmem : FormalEvent.reassignedFromCall ∈ events) :
    neverBound readable events = false ∧ Bound (toBindingEvents s events) s := by
  refine ⟨binding_event_refuses_never_bound readable events _ hmem rfl, ?_⟩
  apply Bound.opaqueAssign (names := [])
  exact List.mem_filterMap.mpr ⟨.reassignedFromCall, hmem, rfl⟩

/-- When the declaration reader refuses the function (`readable = false`),
    `neverBound` is always `false`. -/
theorem unreadable_function_never_admits (events : List FormalEvent) :
    neverBound false events = false := by
  rfl

/-- `joinedNeverBound` is strictly fail-closed: a binding in either the lexical
    closure or the AST closure forces it to `false`. -/
theorem joined_never_bound_is_fail_closed (lexReadable : Bool) (lexEvents : List FormalEvent)
    (astBinds : Bool)
    (h : neverBound lexReadable lexEvents = false ∨ astBinds = true) :
    joinedNeverBound lexReadable lexEvents astBinds = false := by
  unfold joinedNeverBound
  rcases h with hlex | hast
  · simp [hlex]
  · simp [hast]

/-- Fail-closed access theorem: whenever any binding event occurs on `s`
    (uncontracted call, `&s`, `q_free(s)`, `s = q_alloc()`, etc.) and the flow
    does not independently prove `s` live/untracked, subsequent accesses
    (`s->a = 1;`) stay `Unknown` and never certify `Safe`. -/
theorem bound_formal_access_is_fail_closed (readable : Bool) (events : List FormalEvent)
    (e : FormalEvent) (hmem : e ∈ events) (hbind : eventBinds e = true) :
    accessVerdict readable events false = .unknown ∧
      accessVerdict readable events false ≠ .safe := by
  have hnb := binding_event_refuses_never_bound readable events e hmem hbind
  have hv : accessVerdict readable events false = .unknown := by
    simp [accessVerdict, hnb]
  exact ⟨hv, by rw [hv]; decide⟩

/-! ## Positive control theorems -/

/-- A body whose events on formal `s` are only contracted `Borrowed` calls and
    member accesses (`r_borrow_code(s); s->a = 1;`) keeps `neverBound = true`,
    is `¬ Bound` in `QCore.TypedRootDeclarations.Bound`, and certifies `Safe`. -/
theorem borrowed_only_formal_stays_never_bound (s : Nat) (events : List FormalEvent)
    (honly : ∀ e ∈ events, e = .passedBare .borrowed ∨ e = .memberAccess) :
    neverBound true events = true ∧
      ¬ Bound (toBindingEvents s events) s ∧
      accessVerdict true events false = .safe := by
  have hnobind : ∀ e ∈ events, eventBinds e = false := by
    intro e he
    rcases honly e he with rfl | rfl <;> rfl
  have hnb : neverBound true events = true := by
    unfold neverBound
    have hany : events.any eventBinds = false :=
      List.any_eq_false.mpr (fun e he => by simp [hnobind e he])
    simp [hany]
  have hnotbound : ¬ Bound (toBindingEvents s events) s := by
    intro hb
    have hmem_seed : ∀ be ∈ toBindingEvents s events,
        be = .borrowedActual [s] := by
      intro be hbe
      rcases List.mem_filterMap.mp hbe with ⟨e, he, hmap⟩
      rcases honly e he with rfl | rfl
      · simp [toBindingEvent, isBorrowedPosition] at hmap
        exact hmap.symm
      · simp [toBindingEvent] at hmap
    cases hb with
    | seed he hn =>
        have hbe := hmem_seed _ he
        subst hbe
        simp [seeds] at hn
    | opaqueAssign he =>
        have hbe := hmem_seed _ he
        cases hbe
    | copied he _ _ =>
        have hbe := hmem_seed _ he
        cases hbe
  refine ⟨hnb, hnotbound, ?_⟩
  simp [accessVerdict, hnb]

/-- Concrete positive control matching `r_borrow_code(s); s->a = 1;`. -/
theorem concrete_borrowed_call_then_member_store_is_safe :
    neverBound true [.passedBare .borrowed, .memberAccess] = true ∧
      accessVerdict true [.passedBare .borrowed, .memberAccess] false = .safe := by
  decide

/-! ## Soundness witness -/

/-- Runtime effect of a callee on a passed formal pointer. -/
inductive RuntimeCalleeEffect where
  | keepsLive
  | releasesPointer
  deriving DecidableEq, Repr

/-- Whether dereferencing `s->a = 1;` after a callee with `eff` is memory-safe
    at runtime. -/
def runtimeAccessSafe : RuntimeCalleeEffect → Bool
  | .keepsLive => true
  | .releasesPointer => false

/-- Soundness witness: an uncontracted callee may release `s` at runtime
    (`releasesPointer`), making `s->a = 1;` a use-after-free
    (`runtimeAccessSafe = false`). Treating the uncontracted callee as
    `Borrowed` would falsely certify `Safe`, whereas `W47-ALIAS-CALLEE-BORROWED-CLOSURE`
    keeps `neverBound = false` and `accessVerdict = .unknown`. -/
theorem uncontracted_callee_soundness_witness :
    ∃ (eff : RuntimeCalleeEffect),
      runtimeAccessSafe eff = false ∧
        neverBound true [.passedBare .uncontracted, .memberAccess] = false ∧
        accessVerdict true [.passedBare .uncontracted, .memberAccess] false = .unknown := by
  exact ⟨.releasesPointer, rfl, rfl, rfl⟩

end QCore.AliasCalleeBorrowedClosure
