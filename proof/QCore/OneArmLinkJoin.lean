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
# Conditional one-arm field links (card W44-CALL-RESULT-ONE-ARM-LINK)

The abstract rule implemented by `crates/qcore-c-gateway/src/one_arm_link_join.rs`
(`join_cond_link`, `escape_step_cond`, `compose_path_link`, `allows_read`) and
its route-G hooks in `legacy_field_link_join.rs` and `legacy_transfer.rs`.

Rule 11c (`QCore.FieldLinkJoin`) refuses every escape of a possibly-live child
reached through a one-sided (`Partial`) field link. That refuses the common
constructor shape (`rd_kafka_ElectLeaders_new`):

```c
r = rd_calloc(1, sizeof(*r));
if (partitions)
    r->partitions = copy(partitions);
return r;
```

Here, on the linking arm the child is acquired and stored into `r->partitions`;
on the unlinked arm the child does not exist (`absent`) and `r->partitions` is
provably null (zero-allocated record or explicit `NULL` store), separated by a
stable branch condition. Escaping `r` therefore carries the child on every
concrete path where it exists and leaves a null (never uninitialized) member
on every other path.

This module formalizes the 4-value link lattice (`Absent < Must < Conditional <
Partial`), proves that:

* `joinCondLink` is commutative and `Partial` is absorbing;
* whenever an escape does not refuse, no concrete path owes a live child
  (`a_decided_escape_leaves_no_live_child`);
* whenever `joinCondLink` yields `Conditional` for a one-sided link, the
  unlinked path has both `child = .absent` and `fieldNull = true`
  (`a_conditional_join_guarantees_null_and_absent_on_unlinked_path`);
* dropping any premise — non-zero-initialized record (`fieldNull = false`),
  unstable/re-assigned condition (`stableGuard = false`), or a live child on
  the unlinked arm (e.g. reversed condition or pre-allocated child) — yields
  `Partial` and refuses the escape;
* on a non-returning arm, raw release still reports a leak (`Unsafe`) under
  P-B08-SHALLOW and plain destructor release still refuses (`Unknown`) under
  rule 124;
* reading through a `Conditional` link is still declined (`allowsRead`).

`joinVectors`, `escapeVectors` and `composeVectors` match the Rust tables in
`one_arm_link_join.rs`.
-/

namespace QCore.OneArmLinkJoin

/-! ## Refined link kinds -/

inductive CondLink where
  | absent
  | must
  | conditional
  | «partial»
  deriving DecidableEq, Repr

/-- One side of a join for one `(owner, field, child)` triple. -/
structure SideState where
  link : CondLink
  childExactlyLive : Bool
  childAbsent : Bool
  fieldNull : Bool
  deriving DecidableEq, Repr

/-- `join_cond_link` in `one_arm_link_join.rs`. -/
def joinCondLink (left right : SideState) (stableGuard : Bool) : CondLink :=
  match left.link, right.link with
  | .absent, .absent => .absent
  | .must, .must => .must
  | .conditional, .conditional => .conditional
  | .must, .absent | .conditional, .absent =>
      if stableGuard && left.childExactlyLive && right.childAbsent && right.fieldNull then
        .conditional
      else
        .«partial»
  | .absent, .must | .absent, .conditional =>
      if stableGuard && right.childExactlyLive && left.childAbsent && left.fieldNull then
        .conditional
      else
        .«partial»
  | .must, .conditional =>
      if left.childExactlyLive then .conditional else .«partial»
  | .conditional, .must =>
      if right.childExactlyLive then .conditional else .«partial»
  | .«partial», _ | _, .«partial» => .«partial»

theorem join_cond_link_comm (a b : SideState) (s : Bool) :
    joinCondLink a b s = joinCondLink b a s := by
  rcases a with ⟨la, l1, a1, n1⟩
  rcases b with ⟨lb, l2, a2, n2⟩
  cases la <;> cases lb <;> simp [joinCondLink]

theorem partial_absorbs_left (b : SideState) (s : Bool)
    (l a n : Bool) :
    joinCondLink ⟨.«partial», l, a, n⟩ b s = .«partial» := by
  rcases b with ⟨lb, _, _, _⟩
  cases lb <;> rfl

theorem partial_absorbs_right (a : SideState) (s : Bool)
    (l ab n : Bool) :
    joinCondLink a ⟨.«partial», l, ab, n⟩ s = .«partial» := by
  rw [join_cond_link_comm]
  exact partial_absorbs_left a s l ab n

/-- `JOIN_VECTORS` of `one_arm_link_join.rs`. -/
def joinVectors : List (SideState × SideState × Bool × CondLink) := [
  (⟨.absent, false, true, true⟩, ⟨.absent, false, true, true⟩, true, .absent),
  (⟨.must, true, false, false⟩, ⟨.must, true, false, false⟩, true, .must),
  (⟨.conditional, true, false, false⟩, ⟨.conditional, true, false, false⟩, true, .conditional),
  (⟨.must, true, false, false⟩, ⟨.absent, false, true, true⟩, true, .conditional),
  (⟨.absent, false, true, true⟩, ⟨.must, true, false, false⟩, true, .conditional),
  (⟨.conditional, true, false, false⟩, ⟨.absent, false, true, true⟩, true, .conditional),
  (⟨.must, true, false, false⟩, ⟨.conditional, true, false, false⟩, true, .conditional),
  (⟨.must, true, false, false⟩, ⟨.absent, false, true, true⟩, false, .«partial»),
  (⟨.must, true, false, false⟩, ⟨.absent, false, true, false⟩, true, .«partial»),
  (⟨.must, true, false, false⟩, ⟨.absent, true, false, true⟩, true, .«partial»),
  (⟨.must, true, false, false⟩, ⟨.absent, false, false, true⟩, true, .«partial»),
  (⟨.must, false, false, false⟩, ⟨.absent, false, true, true⟩, true, .«partial»),
  (⟨.«partial», true, false, false⟩, ⟨.must, true, false, false⟩, true, .«partial»),
  (⟨.conditional, true, false, false⟩, ⟨.«partial», true, false, false⟩, true, .«partial»)
]

theorem join_vectors_hold :
    joinVectors.all (fun (l, r, s, exp) => joinCondLink l r s == exp) = true := by
  decide

/-! ## Statuses and escape step -/

structure Status where
  live : Bool
  released : Bool
  escaped : Bool
  contained : Bool
  deriving DecidableEq, Repr

def Status.join (a b : Status) : Status :=
  ⟨a.live || b.live, a.released || b.released, a.escaped || b.escaped,
    a.contained || b.contained⟩

def liveOnly : Status := ⟨true, false, false, false⟩
def escapedOnly : Status := ⟨false, false, true, false⟩

inductive Step where
  | keep
  | escape
  | withdraw
  | refuse
  deriving DecidableEq, Repr

/-- `escape_step_cond` in `one_arm_link_join.rs`. -/
def escapeStepCond (link : CondLink) : Option Status → Step
  | none => .keep
  | some s =>
      if s = escapedOnly then .keep
      else if s = liveOnly && (link == .must || link == .conditional) then .escape
      else if s.live then .refuse
      else .withdraw

def vectorStatus (tracked live released escaped contained : Bool) : Option Status :=
  if tracked then some ⟨live, released, escaped, contained⟩ else none

/-- `ESCAPE_VECTORS` of `one_arm_link_join.rs`. -/
def escapeVectors : List (CondLink × Bool × Bool × Bool × Bool × Bool × Step) := [
  (.must, true, true, false, false, false, .escape),
  (.conditional, true, true, false, false, false, .escape),
  (.«partial», true, true, false, false, false, .refuse),
  (.conditional, true, true, true, false, false, .refuse),
  (.conditional, true, true, false, true, false, .refuse),
  (.conditional, true, true, false, false, true, .refuse),
  (.conditional, true, false, false, true, false, .keep),
  (.conditional, true, false, true, false, false, .withdraw),
  (.conditional, false, false, false, false, false, .keep)
]

theorem escape_vectors_hold :
    escapeVectors.all (fun (link, t, l, r, e, c, step) =>
      escapeStepCond link (vectorStatus t l r e c) == step) = true := by
  decide

/-! ## Multi-hop path composition and reads -/

/-- `compose_path_link` in `one_arm_link_join.rs`: only a single-hop
conditional edge from a must prefix stays conditional. -/
def composePathLink : CondLink → CondLink → CondLink
  | .must, .must => .must
  | .must, .conditional => .conditional
  | _, _ => .«partial»

def composeVectors : List (CondLink × CondLink × CondLink) := [
  (.must, .must, .must),
  (.must, .conditional, .conditional),
  (.must, .«partial», .«partial»),
  (.conditional, .must, .«partial»),
  (.conditional, .conditional, .«partial»),
  (.conditional, .«partial», .«partial»),
  (.«partial», .must, .«partial»),
  (.«partial», .conditional, .«partial»),
  (.«partial», .«partial», .«partial»)
]

theorem compose_vectors_hold :
    composeVectors.all (fun (p, e, c) => composePathLink p e == c) = true := by
  decide

/-- `allows_read` in `one_arm_link_join.rs`. -/
def allowsRead : CondLink → Bool
  | .must => true
  | _ => false

theorem read_through_conditional_link_declines : allowsRead .conditional = false := rfl

/-! ## Concrete two-path soundness -/

inductive Conc where
  | absent
  | live
  | released
  | escaped
  deriving DecidableEq, Repr

/-- One concrete path: whether `owner->field` holds the child, whether
`owner->field` is provably null, and the child's concrete state. -/
structure Path where
  linked : Bool
  fieldNull : Bool
  child : Conc
  deriving DecidableEq, Repr

def Conc.status : Conc → Option Status
  | .absent => none
  | .live => some liveOnly
  | .released => some ⟨false, true, false, false⟩
  | .escaped => some escapedOnly

def joinStatus : Option Status → Option Status → Option Status
  | none, s => s
  | s, none => s
  | some a, some b => some (a.join b)

def Path.side (p : Path) : SideState :=
  { link := if p.linked then .must else .absent
    childExactlyLive := p.child == .live
    childAbsent := p.child == .absent
    fieldNull := p.fieldNull }

def statusOf (p q : Path) : Option Status := joinStatus p.child.status q.child.status
def linkOf (p q : Path) (stableGuard : Bool) : CondLink :=
  joinCondLink p.side q.side stableGuard
def reachedOf (p q : Path) : Bool := p.linked || q.linked

/-- Concrete effect of escaping `owner` on one path: a live linked child
escapes with `owner`. -/
def Path.escapeOwner (p : Path) : Conc :=
  if p.linked && p.child == .live then .escaped else p.child

/-- **Soundness of escape**: whenever `escapeStepCond` does not refuse on a
reached child, neither concrete path owes a live child after escaping `owner`. -/
theorem a_decided_escape_leaves_no_live_child (p q : Path) (stableGuard : Bool)
    (hr : reachedOf p q = true)
    (h : escapeStepCond (linkOf p q stableGuard) (statusOf p q) ≠ .refuse) :
    p.escapeOwner ≠ .live ∧ q.escapeOwner ≠ .live := by
  rcases p with ⟨l1, n1, c1⟩
  rcases q with ⟨l2, n2, c2⟩
  cases l1 <;> cases n1 <;> cases c1 <;>
    cases l2 <;> cases n2 <;> cases c2 <;>
    cases stableGuard <;> revert hr h <;> decide

/-- **Null-on-other-arm guarantee**: whenever `joinCondLink` produces
`Conditional` for two concrete paths, every unlinked path has both `child =
.absent` and `fieldNull = true`. -/
theorem a_conditional_join_guarantees_null_and_absent_on_unlinked_path
    (p q : Path) (stableGuard : Bool)
    (h : linkOf p q stableGuard = .conditional) :
    (p.linked = false → p.child = .absent ∧ p.fieldNull = true) ∧
    (q.linked = false → q.child = .absent ∧ q.fieldNull = true) := by
  rcases p with ⟨l1, n1, c1⟩
  rcases q with ⟨l2, n2, c2⟩
  cases l1 <;> cases n1 <;> cases c1 <;>
    cases l2 <;> cases n2 <;> cases c2 <;>
    cases stableGuard <;> revert h <;> decide

/-! ## Fail-closed negative controls -/

/-- Negative control 1 (non-zero-initialized record): when the unlinked arm's
member is not known null (`fieldNull = false`), the join is `Partial` and the
escape refuses. -/
theorem non_zero_init_other_arm_refuses (n1 : Bool) (stableGuard : Bool) :
    let p : Path := ⟨true, n1, .live⟩
    let q : Path := ⟨false, false, .absent⟩
    linkOf p q stableGuard = .«partial» ∧
    escapeStepCond (linkOf p q stableGuard) (statusOf p q) = .refuse := by
  cases n1 <;> cases stableGuard <;> decide

/-- Negative control 2 (unstable / re-assigned condition): when `stableGuard
= false`, a one-sided live link joins to `Partial` and refuses at escape. -/
theorem unstable_guard_refuses (n1 n2 : Bool) :
    let p : Path := ⟨true, n1, .live⟩
    let q : Path := ⟨false, n2, .absent⟩
    linkOf p q false = .«partial» ∧
    escapeStepCond (linkOf p q false) (statusOf p q) = .refuse := by
  cases n1 <;> cases n2 <;> decide

/-- Negative control 3 (reversed condition / pre-allocated child): when the
child is live on the unlinked arm, the join is `Partial` and refuses at
escape, even when the record is zero-initialized and the guard is stable. -/
theorem live_child_on_unlinked_arm_refuses (n1 n2 : Bool) (stableGuard : Bool) :
    let p : Path := ⟨true, n1, .live⟩
    let q : Path := ⟨false, n2, .live⟩
    linkOf p q stableGuard = .«partial» ∧
    escapeStepCond (linkOf p q stableGuard) (statusOf p q) = .refuse := by
  cases n1 <;> cases n2 <;> cases stableGuard <;> decide

/-! ## Non-returning arm (release) controls -/

inductive Verdict where
  | safe
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

/-- Leak report after a raw flat release of `owner` (P-B08-SHALLOW: releasing
`owner` does not discharge `child`, and the join adds no unresolved effect). -/
def rawFreeVerdict (p q : Path) : Verdict :=
  match statusOf p q with
  | some s => if s.live then .«unsafe» else .safe
  | none => .safe

/-- Plain non-raw destructor of `owner` (rule 124): withdraws a possibly-live
linked child (`Unknown`). -/
def plainFreeVerdict (p q : Path) : Verdict :=
  match statusOf p q with
  | some s =>
      if reachedOf p q && s.live then .unknown
      else if s.live then .«unsafe»
      else .safe
  | none => .safe

/-- Negative control 4a (leak on non-returning arm with raw `free`): a one-arm
live link whose owner is raw-freed reports `Unsafe` (Leak). -/
theorem non_returning_arm_raw_free_leaks (n1 n2 : Bool) :
    rawFreeVerdict ⟨true, n1, .live⟩ ⟨false, n2, .absent⟩ = .«unsafe» := by
  rfl

/-- Negative control 4b (non-returning arm with plain destructor): a one-arm
live link whose owner is released through a plain destructor reports `Unknown`. -/
theorem non_returning_arm_plain_free_refuses (n1 n2 : Bool) :
    plainFreeVerdict ⟨true, n1, .live⟩ ⟨false, n2, .absent⟩ = .unknown := by
  rfl

end QCore.OneArmLinkJoin
