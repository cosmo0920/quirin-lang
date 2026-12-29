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

import QCore.DeclaredModeAgreement

/-!
# Declared bodies reading through unread member bases

Card **DECLARED-BODY-UNREAD-BASE-KEEPS-CONTRACT** (gateway rule 8 amended).
The Rust implementation lives in
`crates/qcore-c-gateway/src/legacy_declared_modes.rs` (`MemberBaseKind`,
`classify_member_base`, `reaches_unread_member_base`,
`ModeRefusal::UnreadBaseNoSummary`).

## The soundness gap

Under card LOADER-ABI-MODES, a declared function defined in the current
translation unit for which no summary route derived a validated summary
(`ModeOutcome::NoSummary`) kept its declared contract in force at every call
site. When the body read a member through a base no route derives — such as
`(*doc).root` in a ternary return, `c[0].evl` in a loop-lifetime registration,
or an undeclared in-unit helper spelling `(c)->evl` — the body yielded no
summary, so a contradicted declaration stayed in force and callers stayed
`Safe`.

## What is proved

* **Member-base classification (`isUnreadBase`).** Plain identifiers,
  designated-initializer brackets (`{ [0].f = 1 }`), and non-postfix tokens are
  not unread bases; closing parentheses (`(*p).f`, `(p)->f`, `((T*)p)->f`,
  `f()->f`, `(c?a:b)->f`, `(&s)->f`, `(p+1)->f`), subscript brackets
  (`c[0].f`, `p[i]->f`), compound-literal braces (`(struct s){0}.f`), and
  postfix increment/decrement (`p++->f`) are unread bases.
* **Fail-closed withdrawal (`unread_base_no_summary_withdraws`).** A declared
  function defined in this unit that yields no validated summary and has (or
  reaches through defined, undeclared, unsummarised in-unit callees) an unread
  member base is withdrawn (`applied = none`), so it never supports a `Safe`
  caller.
* **Transitive propagation through undeclared unsummarised callees.** Direct
  unread bases always reach at any fuel (`direct_unread_reaches_at_any_fuel`),
  an undeclared unsummarised callee propagates unread-base reachability
  (`undeclared_unsummarised_callee_propagates`), and a callee that is either
  declared or summarised never propagates unread-base reachability
  (`only_undeclared_unsummarised_callees_propagate`).
* **Preservation of existing boundaries.** External (undefined) declarations
  (`undefined_keeps_declaration`), `NoSummary` bodies without unread bases
  (`no_summary_without_unread_base_keeps_declaration`), and bodies with a
  derived summary (`derived_summary_agrees_with_mode_gate`) retain their exact
  previous decisions.
* **Monotonicity and refusal-only discipline.** Growing the carried withdrawn
  set only removes applied contracts (`growing_carried_only_removes`), and no
  derived summary is ever installed (`applied_is_always_declared`).
* **Pinned checksum.** `the_unread_base_checksum_is_pinned` ties the finite
  decision domain to the Rust test in `loader_abi_modes.rs`.

## What this is not

A model of the decision. That the C token stream faithfully locates every
function body, direct call edge, and member selection token is a review premise
(trust boundary 28).
-/

namespace QCore.DeclaredBodyUnreadBase

open QCore.DeclaredModeAgreement

/-- Classification of the token immediately preceding a `.` or `->` member
selection in a C function body. Mirrors Rust `MemberBaseKind`. -/
inductive MemberBaseKind where
  | ident
  | closeParen
  | subscriptClose
  | designatorClose
  | closeBrace
  | postfixIncDec
  | other
  deriving DecidableEq, BEq, Repr

/-- Every member-base token class, in declaration order. -/
def allBaseKinds : List MemberBaseKind :=
  [.ident, .closeParen, .subscriptClose, .designatorClose, .closeBrace, .postfixIncDec, .other]

/-- Whether a member selection preceded by this token class reads through an
unread base. Mirrors Rust `MemberBaseKind::is_unread`. -/
def isUnreadBase : MemberBaseKind → Bool
  | .closeParen | .subscriptClose | .closeBrace | .postfixIncDec => true
  | .ident | .designatorClose | .other => false

theorem ident_and_designator_are_not_unread :
    isUnreadBase .ident = false ∧
    isUnreadBase .designatorClose = false ∧
    isUnreadBase .other = false := by
  decide

theorem unread_spellings_are_flagged :
    isUnreadBase .closeParen = true ∧
    isUnreadBase .subscriptClose = true ∧
    isUnreadBase .closeBrace = true ∧
    isUnreadBase .postfixIncDec = true := by
  decide

/-- Bounded call-graph reachability from a declared function to an unread
member base in its own body or in a defined, undeclared, unsummarised in-unit
callee. -/
structure ReachGraph where
  directUnread : Name → Bool
  isDeclared : Name → Bool
  hasSummary : Name → Bool
  callees : Name → List Name

/-- Whether `n` has a direct unread base or reaches an undeclared,
unsummarised in-unit callee that does within `fuel` call hops. -/
def reachesUnread (g : ReachGraph) : Nat → Name → Bool
  | 0, n => g.directUnread n
  | fuel + 1, n =>
      g.directUnread n ||
      (g.callees n).any (fun c => !g.isDeclared c && !g.hasSummary c && reachesUnread g fuel c)

theorem direct_unread_reaches_at_any_fuel (g : ReachGraph) (fuel : Nat) (n : Name)
    (h : g.directUnread n = true) : reachesUnread g fuel n = true := by
  cases fuel <;> simp [reachesUnread, h]

theorem undeclared_unsummarised_callee_propagates (g : ReachGraph) (fuel : Nat) (n c : Name)
    (hcall : c ∈ g.callees n)
    (hundecl : g.isDeclared c = false)
    (hnosum : g.hasSummary c = false)
    (hreach : reachesUnread g fuel c = true) :
    reachesUnread g (fuel + 1) n = true := by
  unfold reachesUnread
  rw [Bool.or_eq_true]
  right
  rw [List.any_eq_true]
  exact ⟨c, hcall, by simp [hundecl, hnosum, hreach]⟩

theorem only_undeclared_unsummarised_callees_propagate (g : ReachGraph) (fuel : Nat) (n : Name)
    (hdirect : g.directUnread n = false)
    (hcallees : ∀ c ∈ g.callees n, g.isDeclared c = true ∨ g.hasSummary c = true) :
    reachesUnread g fuel n = false := by
  cases fuel with
  | zero => simp [reachesUnread, hdirect]
  | succ k =>
      simp only [reachesUnread, hdirect, Bool.false_or, List.any_eq_false]
      intro c hc
      rcases hcallees c hc with hd | hs
      · simp [hd]
      · simp [hs]

/-- What the unit's derivation observed for a declared function's body. -/
inductive BodyEvidence where
  | undefined
  | derived (summary : Contract)
  | noSummary (reachesUnreadBase : Bool)
  deriving DecidableEq, Repr

/-- The extended mode-gate refusal vocabulary. -/
inductive ExtendedRefusal where
  | mode (r : Refusal)
  | unreadBaseNoSummary
  deriving DecidableEq, BEq, Repr

/-- One translation unit's declared-body view. -/
structure UnitEnv where
  contracts : Name → Option Contract
  body : Name → BodyEvidence
  alternative : Name → Option ResultMode := fun _ => none

/-- Why `n`'s declaration is withdrawn in this unit, if it is. -/
def withdrawal (e : UnitEnv) (n : Name) : Option ExtendedRefusal :=
  match e.contracts n, e.body n with
  | some declared, .derived derived =>
      (decision declared (compared declared derived (e.alternative n))).map ExtendedRefusal.mode
  | some _, .noSummary true => some .unreadBaseNoSummary
  | _, _ => none

/-- The contract applied at this unit's call sites, given the carried withdrawn
set from earlier fixed-point rounds. -/
def applied (e : UnitEnv) (carried : Name → Bool) (n : Name) : Option Contract :=
  if carried n || (withdrawal e n).isSome then none else e.contracts n

/-- **Core soundness theorem.** A declared body defined in this unit that
yields no summary and reads through an unread base (directly or via an
undeclared unsummarised in-unit callee) is always withdrawn and never applied
at a caller. -/
theorem unread_base_no_summary_withdraws {e : UnitEnv} {c : Name → Bool} {n : Name}
    {declared : Contract}
    (hc : e.contracts n = some declared)
    (hb : e.body n = .noSummary true) :
    withdrawal e n = some .unreadBaseNoSummary ∧ applied e c n = none := by
  have hw : withdrawal e n = some .unreadBaseNoSummary := by
    simp [withdrawal, hc, hb]
  exact ⟨hw, by simp [applied, hw]⟩

/-- Contrast with the pre-card gate: when `derived n = none`, the old gate
kept `declared` in force, whereas the new gate withdraws it when an unread base
is present. -/
theorem the_old_gate_kept_unread_base_in_force (declared : Contract) :
    let oldEnv : DeclaredModeAgreement.Environment :=
      { contracts := fun _ => some declared, derived := fun _ => none }
    let newEnv : UnitEnv :=
      { contracts := fun _ => some declared, body := fun _ => .noSummary true }
    DeclaredModeAgreement.applied oldEnv noCarry 0 = some declared ∧
      applied newEnv noCarry 0 = none := by
  simp [DeclaredModeAgreement.applied, DeclaredModeAgreement.withdrawal, applied, withdrawal,
    noCarry]

/-- An external (undefined) declared function is never withdrawn by this rule. -/
theorem undefined_keeps_declaration {e : UnitEnv} {n : Name}
    (hb : e.body n = .undefined) :
    applied e noCarry n = e.contracts n := by
  unfold applied withdrawal noCarry
  cases e.contracts n <;> simp [hb]

/-- A defined declared body with no summary and no unread base keeps its
declaration in force (preserving the declared-trust architecture). -/
theorem no_summary_without_unread_base_keeps_declaration {e : UnitEnv} {n : Name}
    (hb : e.body n = .noSummary false) :
    applied e noCarry n = e.contracts n := by
  unfold applied withdrawal noCarry
  cases e.contracts n <;> simp [hb]

/-- When a validated summary IS derived, the withdrawal decision is identical
to `DeclaredModeAgreement.decision`. -/
theorem derived_summary_agrees_with_mode_gate {e : UnitEnv} {n : Name}
    {declared derived : Contract}
    (hc : e.contracts n = some declared)
    (hb : e.body n = .derived derived) :
    withdrawal e n =
      (decision declared (compared declared derived (e.alternative n))).map
        ExtendedRefusal.mode := by
  simp [withdrawal, hc, hb]

/-- Refusal only, never repair: whatever is applied came from the declaration. -/
theorem applied_is_always_declared {e : UnitEnv} {c : Name → Bool} {n : Name}
    {k : Contract} (h : applied e c n = some k) : e.contracts n = some k := by
  unfold applied at h
  split at h
  · exact absurd h (by simp)
  · exact h

/-- Monotonicity of fixed-point withdrawal: growing the carried set only ever
removes applied contracts. -/
theorem growing_carried_only_removes {e : UnitEnv} {c d : Name → Bool} {n : Name}
    (h : ∀ m, c m = true → d m = true) (hd : applied e d n ≠ none) :
    applied e c n = applied e d n := by
  have hdn : d n = false := by
    cases hval : d n with
    | false => rfl
    | true =>
        exfalso
        apply hd
        simp [applied, hval]
  have hcn : c n = false := by
    cases hval : c n with
    | false => rfl
    | true => exact absurd (h n hval) (by simp [hdn])
  simp [applied, hcn, hdn]

/-! ## The body that is one scalar store

A declaration of borrows and no result stays in force over a body that is one
store of an integer to an untracked member, whatever the base of the member.
Mirrors Rust `scalar_store::keeps_a_borrowing_declaration`. That the reader
recognises such a body is tested, not proved. -/

/-- What one statement of a body may do to custody. -/
inductive BodyStep where
  /-- A store of an integer to a member no contract tracks. -/
  | scalarStore
  /-- A store that keeps a formal's pointer. -/
  | pointerStore (formal : Nat)
  /-- A store to a counted-user or protocol member. -/
  | trackedStore
  /-- A call: it may release, keep or register any formal. -/
  | call
  /-- A returned value. -/
  | returnValue
  deriving DecidableEq, Repr

/-- Whether a step may contradict "every formal borrowed, no result". -/
def mayContradict : BodyStep → Bool
  | .scalarStore => false
  | .pointerStore _ | .trackedStore | .call | .returnValue => true

/-- The shape the exemption admits: exactly one scalar store. -/
def isScalarStore : List BodyStep → Bool
  | [.scalarStore] => true
  | _ => false

/-- Whether the gate reports an unread base for a body with no summary. -/
def reportsUnread (reaches borrowsOnly : Bool) (body : List BodyStep) : Bool :=
  reaches && !(borrowsOnly && isScalarStore body)

/-- An admitted body holds no step that may contradict the declaration. -/
theorem a_scalar_store_contradicts_no_borrow (body : List BodyStep)
    (h : isScalarStore body = true) : ∀ s ∈ body, mayContradict s = false := by
  unfold isScalarStore at h
  split at h
  · simp [mayContradict]
  · exact absurd h (by simp)

/-- A body with a step that may contradict stays withdrawn. -/
theorem a_contradicting_step_stays_withdrawn (borrowsOnly : Bool) (body : List BodyStep)
    (s : BodyStep) (hs : s ∈ body) (hc : mayContradict s = true) :
    reportsUnread true borrowsOnly body = true := by
  have hn : isScalarStore body = false := by
    cases hval : isScalarStore body with
    | false => rfl
    | true =>
        have := a_scalar_store_contradicts_no_borrow body hval s hs
        simp [hc] at this
  simp [reportsUnread, hn]

/-- A declaration that states more than borrows is never exempt. -/
theorem a_declaration_of_more_than_borrows_stays_withdrawn (body : List BodyStep) :
    reportsUnread true false body = true := by
  simp [reportsUnread]

/-- The exemption keeps exactly the declaration, as it is for a plain base. -/
theorem a_scalar_store_keeps_its_declaration {e : UnitEnv} {n : Name} {body : List BodyStep}
    (h : isScalarStore body = true)
    (hb : e.body n = .noSummary (reportsUnread true true body)) :
    applied e noCarry n = e.contracts n :=
  no_summary_without_unread_base_keeps_declaration (by simp [hb, reportsUnread, h])

/-- Positional checksum tying `isUnreadBase` over `allBaseKinds` to the Rust
unit test in `crates/qcore-c-gateway/tests/loader_abi_modes.rs`. -/
def baseKindChecksum : Nat :=
  (allBaseKinds.zipIdx).foldl
    (fun acc (kind, idx) => acc + (idx + 1) * (if isUnreadBase kind then 2 else 1))
    0

theorem the_unread_base_checksum_is_pinned : baseKindChecksum = 44 := by decide

end QCore.DeclaredBodyUnreadBase
