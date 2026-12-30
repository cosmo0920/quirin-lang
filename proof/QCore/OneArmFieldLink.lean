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
# One-arm conditional field links (card W44-CALL-RESULT-ONE-ARM-LINK)

The abstract rule implemented by `crates/qcore-c-gateway/src/one_arm_field_link.rs`
(`carries_when_present`, `join_link`, `Reach`, `escape_step`) and hooked into
`legacy_field_link_join.rs` (`join_with_resources`, `reached`, `escape_cascade`).

Rule 11c (`QCore.FieldLinkJoin`) classifies every one-sided field link as
`partial`, refusing both member reads and owner escapes. When a child is
acquired and linked on one arm only (`if (partitions) { r->partitions =
copy(partitions); } return r;`), the child does not exist (`absent`) on the
other arm. Refining `partial` into:

* `conditional`: linked on some paths and absent on others, and on every path
  where the child is present (acquired), the link holds;
* `partial`: linked on some paths and absent on others, and the child may be
  present on an unlinked path

lets the owner's escape discharge the child iff the child is live only on paths
where the link holds (`partial_link_discharges_live_child_iff`,
`a_decided_escape_leaves_no_live_child`), while:

* keeping `conditional` partial for member reads, move-outs and unlinks
  (`conditional_stays_partial_for_read`);
* downgrading to `partial` whenever the child is present on an unlinked arm
  (allocated before the branch, reversed/re-assigned condition, or member
  overwritten on one arm after the join);
* refusing any mixed child status (`LIVE | RELEASED`, etc.) and any `contained`
  edge under a non-`must` reach (`contained_under_conditional_refuses_live`).
-/

namespace QCore.OneArmFieldLink

/-! ## Refined link quality and join semilattice -/

inductive OneArmLink where
  | absent
  | must
  | conditional
  | «partial»
  deriving DecidableEq, Repr

/-- Whether a side's link satisfies: whenever the child is present on a path
of this side, the link holds. -/
def carriesWhenPresent (l : OneArmLink) (present : Bool) : Bool :=
  match l with
  | .must | .conditional => true
  | .absent => !present
  | .«partial» => false

/-- Join two sides' links together with whether each side tracks the child in
`resources`. -/
def joinLink (l1 : OneArmLink) (p1 : Bool) (l2 : OneArmLink) (p2 : Bool) : OneArmLink :=
  match l1, l2 with
  | .absent, .absent => .absent
  | .must, .must => .must
  | _, _ =>
      if carriesWhenPresent l1 p1 && carriesWhenPresent l2 p2 then .conditional
      else .«partial»

/-- One side of a join: its link quality and whether the child is present in
`resources`. -/
structure Side where
  link : OneArmLink
  present : Bool
  deriving DecidableEq, Repr

def joinSide (a b : Side) : Side :=
  ⟨joinLink a.link a.present b.link b.present, a.present || b.present⟩

theorem join_side_comm (a b : Side) : joinSide a b = joinSide b a := by
  rcases a with ⟨l1, p1⟩
  rcases b with ⟨l2, p2⟩
  cases l1 <;> cases p1 <;> cases l2 <;> cases p2 <;> rfl

theorem join_side_assoc (a b c : Side) :
    joinSide (joinSide a b) c = joinSide a (joinSide b c) := by
  rcases a with ⟨l1, p1⟩
  rcases b with ⟨l2, p2⟩
  rcases c with ⟨l3, p3⟩
  cases l1 <;> cases p1 <;> cases l2 <;> cases p2 <;> cases l3 <;> cases p3 <;> rfl

theorem join_side_idem (a : Side) : joinSide a a = a := by
  rcases a with ⟨l, p⟩
  cases l <;> cases p <;> rfl

/-- The invariant `carriesWhenPresent` is preserved exactly by conjunction
across a join. -/
theorem join_preserves_carries_when_present
    (l1 : OneArmLink) (p1 : Bool) (l2 : OneArmLink) (p2 : Bool) :
    carriesWhenPresent (joinLink l1 p1 l2 p2) (p1 || p2) =
      (carriesWhenPresent l1 p1 && carriesWhenPresent l2 p2) := by
  cases l1 <;> cases p1 <;> cases l2 <;> cases p2 <;> rfl

/-- A link on one arm joined with an arm where the child is absent is
`conditional`. -/
theorem one_arm_absent_other_side_is_conditional :
    joinLink .must true .absent false = .conditional := rfl

/-- A link on one arm joined with an arm where the child is present (allocated
before the branch) is `partial`. -/
theorem one_arm_present_other_side_is_partial :
    joinLink .must true .absent true = .«partial» := rfl

/-- Overwriting the member on one arm after a conditional link leaves the child
present and unlinked on that arm, downgrading to `partial`. -/
theorem overwrite_on_one_arm_downgrades_conditional_to_partial :
    joinLink .conditional true .absent true = .«partial» := rfl

/-- Both `conditional` and `partial` stay partial for member reads, move-outs
and container unlinks. -/
def isPartialForRead : OneArmLink → Bool
  | .conditional | .«partial» => true
  | .absent | .must => false

theorem conditional_stays_partial_for_read :
    isPartialForRead .conditional = true := rfl

/-- `JOIN_VECTORS` of `one_arm_field_link.rs`. -/
def joinVectors : List (OneArmLink × Bool × OneArmLink × Bool × OneArmLink) := [
  (.absent, false, .absent, false, .absent),
  (.absent, true, .absent, false, .absent),
  (.must, true, .must, true, .must),
  (.must, true, .absent, false, .conditional),
  (.absent, false, .must, true, .conditional),
  (.must, true, .absent, true, .«partial»),
  (.absent, true, .must, true, .«partial»),
  (.conditional, true, .absent, false, .conditional),
  (.conditional, true, .must, true, .conditional),
  (.conditional, true, .conditional, true, .conditional),
  (.conditional, true, .absent, true, .«partial»),
  (.absent, true, .conditional, true, .«partial»),
  (.«partial», true, .absent, false, .«partial»),
  (.«partial», true, .must, true, .«partial»),
  (.«partial», true, .conditional, true, .«partial»)
]

theorem join_vectors_hold :
    joinVectors.all (fun (l1, p1, l2, p2, j) => joinLink l1 p1 l2 p2 == j) = true := by
  decide

/-! ## Reachability and the escape step -/

inductive Reach where
  | must
  | conditional
  | «partial»
  deriving DecidableEq, Repr

def Reach.combine : Reach → Reach → Reach
  | .«partial», _ | _, .«partial» => .«partial»
  | .conditional, _ | _, .conditional => .conditional
  | .must, .must => .must

def Reach.combineContained : Reach → Reach
  | .must => .must
  | .conditional | .«partial» => .«partial»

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

def escapeStep (r : Reach) : Option Status → Step
  | none => .keep
  | some s =>
      if s = escapedOnly then .keep
      else if s = liveOnly && r != .«partial» then .escape
      else if s.live then .refuse
      else .withdraw

def vectorStatus (tracked live released escaped contained : Bool) : Option Status :=
  if tracked then some ⟨live, released, escaped, contained⟩ else none

/-- `ESCAPE_VECTORS` of `one_arm_field_link.rs`. -/
def escapeVectors : List (Reach × Bool × Bool × Bool × Bool × Bool × Step) := [
  (.must, false, false, false, false, false, .keep),
  (.conditional, false, false, false, false, false, .keep),
  (.«partial», false, false, false, false, false, .keep),
  (.must, true, true, false, false, false, .escape),
  (.conditional, true, true, false, false, false, .escape),
  (.«partial», true, true, false, false, false, .refuse),
  (.conditional, true, true, true, false, false, .refuse),
  (.conditional, true, true, false, true, false, .refuse),
  (.conditional, true, true, false, false, true, .refuse),
  (.conditional, true, false, false, true, false, .keep),
  (.conditional, true, false, true, false, false, .withdraw),
  (.conditional, true, false, false, false, true, .withdraw)
]

theorem escape_vectors_hold :
    escapeVectors.all (fun (r, t, l, rel, e, c, step) =>
      escapeStep r (vectorStatus t l rel e c) == step) = true := by
  decide

/-- The escape discharges a child only when it is reached without a leaky
partial edge and its status is exactly `liveOnly`. -/
theorem escape_only_when_not_partial_and_live_only (r : Reach) (s : Option Status)
    (h : escapeStep r s = .escape) : r ≠ .«partial» ∧ s = some liveOnly := by
  cases s with
  | none => simp [escapeStep] at h
  | some s =>
    rcases s with ⟨a, b, c, d⟩
    cases r <;> cases a <;> cases b <;> cases c <;> cases d <;> revert h <;> decide

/-- A leaky partial reach never lets the escape discharge a possibly-live child. -/
theorem partial_never_escapes_live (s : Status) (h : s.live = true) :
    escapeStep .«partial» (some s) = .refuse := by
  rcases s with ⟨a, b, c, d⟩
  cases a <;> cases b <;> cases c <;> cases d <;> revert h <;> decide

/-- A mixed status that may be live is always refused, even under a conditional
or must reach. -/
theorem mixed_status_never_escapes (r : Reach) (s : Status)
    (hl : s.live = true) (hm : s ≠ liveOnly) :
    escapeStep r (some s) = .refuse := by
  rcases s with ⟨a, b, c, d⟩
  cases r <;> cases a <;> cases b <;> cases c <;> cases d <;> revert hl hm <;> decide

/-- Stepping through a `contained` edge under a conditional reach downgrades to
`partial` and refuses any live child. -/
theorem contained_under_conditional_refuses_live (s : Status) (hl : s.live = true) :
    escapeStep (Reach.combineContained .conditional) (some s) = .refuse := by
  exact partial_never_escapes_live s hl

/-! ## Concrete two-path soundness and iff characterization -/

inductive Conc where
  | absent
  | live
  | released
  | escaped
  deriving DecidableEq, Repr

structure Path where
  linked : Bool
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

def Path.present (p : Path) : Bool := p.child != .absent
def Path.link (p : Path) : OneArmLink := if p.linked then .must else .absent

def statusOf (p q : Path) : Option Status := joinStatus p.child.status q.child.status
def joinedLinkOf (p q : Path) : OneArmLink := joinLink p.link p.present q.link q.present

def reachOfLink : OneArmLink → Reach
  | .must => .must
  | .conditional => .conditional
  | .«partial» | .absent => .«partial»

def reachOf (p q : Path) : Reach := reachOfLink (joinedLinkOf p q)

/-- Concrete effect of the owner's escape on one path: a live linked child
escapes with the owner. -/
def Path.escapeOwner (p : Path) : Conc :=
  if p.linked && p.child == .live then .escaped else p.child

/-- **Soundness**: whenever the refined escape step does not refuse on a
reached child, no concrete path still has a live child after the owner escapes. -/
theorem a_decided_escape_leaves_no_live_child (p q : Path)
    (hr : (p.linked || q.linked) = true)
    (h : escapeStep (reachOf p q) (statusOf p q) ≠ .refuse) :
    p.escapeOwner ≠ .live ∧ q.escapeOwner ≠ .live := by
  rcases p with ⟨l1, c1⟩
  rcases q with ⟨l2, c2⟩
  cases l1 <;> cases c1 <;> cases l2 <;> cases c2 <;> revert hr h <;> decide

/-- **Iff characterization (concrete)**: escaping the owner discharges the
child on every path iff the child is live only on paths where the link holds. -/
theorem concrete_escape_discharges_iff (p q : Path) :
    (p.escapeOwner ≠ .live ∧ q.escapeOwner ≠ .live) ↔
      ((p.child = .live → p.linked = true) ∧ (q.child = .live → q.linked = true)) := by
  rcases p with ⟨l1, c1⟩
  rcases q with ⟨l2, c2⟩
  cases l1 <;> cases c1 <;> cases l2 <;> cases c2 <;> decide

/-- **Iff characterization (abstract partial link)**: for a one-arm partial
link (`p.linked ≠ q.linked`) whose joined status is `liveOnly`, the abstract
escape step discharges the child iff the child is live only on paths where the
link holds (equivalently, absent on the unlinked arm). -/
theorem partial_link_discharges_live_child_iff (p q : Path)
    (hone : p.linked ≠ q.linked)
    (hlive : statusOf p q = some liveOnly) :
    escapeStep (reachOf p q) (statusOf p q) = .escape ↔
      ((p.child = .live → p.linked = true) ∧ (q.child = .live → q.linked = true)) := by
  rcases p with ⟨l1, c1⟩
  rcases q with ⟨l2, c2⟩
  cases l1 <;> cases c1 <;> cases l2 <;> cases c2 <;> revert hone hlive <;> decide

/-- Positive control (`if (partitions) { r->partitions = copy(partitions); }
return r;`): the child is live and linked on one arm and absent on the other,
so the escape discharges it and leaves no live child on either path. -/
theorem one_arm_absent_escapes_cleanly :
    let p : Path := ⟨true, .live⟩
    let q : Path := ⟨false, .absent⟩
    escapeStep (reachOf p q) (statusOf p q) = .escape ∧
      p.escapeOwner ≠ .live ∧ q.escapeOwner ≠ .live := by
  decide

/-- Negative control (child allocated before the branch, linked on one arm
only): the escape refuses and the unlinked arm leaks the child. -/
theorem child_live_before_branch_refuses :
    let p : Path := ⟨true, .live⟩
    let q : Path := ⟨false, .live⟩
    escapeStep (reachOf p q) (statusOf p q) = .refuse ∧ q.escapeOwner = .live := by
  decide

end QCore.OneArmFieldLink
