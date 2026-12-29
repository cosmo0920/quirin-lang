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
# A result that a parameter's member also holds

Card **O00-CHUNK-BACKEND-CONSTRUCTORS** (gateway rule 126, contract
specification §C04.34, `resource_result_published(P, TAG.FIELD, CLOSER, ...)`).

`r = F(..., p, ...)` stores its new object into `p->FIELD` before it knows its
result. It returns that object, or null with the member unchanged, or null
after it released the object the member still points to. The caller sees only
the result, so it cannot tell the two null cases apart.

`step` is the rule's decision over one path's events, shared with the gateway
through `published_result.vectors.json`. `exec` is what the events do to the
member, the object, the result and `p`'s object, where an event the rule does
not know the effect of does its worst: a use of the result and a function no
declaration states each release the object, and a declared function reads the
member. `an_admitted_path_never_faults`: for each of the three ways the call
can go, an admitted path never reads an invalid member, never releases the
object twice, never touches `p`'s object after its release, and never leaves
the function with the object lost or with the invalid member still reachable.

## What this is not

A model over events. That the typed body has exactly the events the reader
lists, that the declaration says what the callee does, that a declared
function which borrows `p` and is not a named closer does not release the
member's object, and that `p`'s object is live at the call (the obligation of
the borrowed parameter) are premises, not theorems.
-/

namespace QCore.PublishedResult

inductive Phase where
  | before | untested | failed | held | settled | gone
  deriving DecidableEq, Repr

inductive Event where
  | call | testNull | testLive | storeBack | clearMember | readMember | useResult
  | rebindParent | passParent | passUnknown | unlinkOther | releaseOther
  | releaseParent | close | otherCall | exit | escape
  deriving DecidableEq, Repr

/-- The phase after an event; `none` refuses the call. -/
def step : Phase → Event → Option Phase
  | _, .escape | _, .close | _, .readMember => none
  | .before, .call => some .untested
  | .before, _ => some .before
  | .untested, .testNull => some .failed
  | .untested, .testLive => some .held
  | .failed, .unlinkOther | .failed, .releaseOther => some .failed
  | .failed, .releaseParent => some .gone
  | .held, .storeBack => some .settled
  | .settled, .passParent | .settled, .unlinkOther | .settled, .releaseOther
  | .settled, .otherCall | .settled, .exit => some .settled
  | .gone, .otherCall | .gone, .exit => some .gone
  | _, _ => none

/-- A whole path, from `p`. -/
def run : Phase → List Event → Option Phase
  | p, [] => some p
  | p, e :: rest => (step p e).bind (run · rest)

def admitted (path : List Event) : Bool := (run .before path).isSome

/-- `step` as the shared table spells it. -/
inductive Shown where
  | before | untested | failed | held | settled | gone | refused
  deriving DecidableEq, Repr

def shown (p : Phase) (e : Event) : Shown :=
  match step p e with
  | some .before => .before
  | some .untested => .untested
  | some .failed => .failed
  | some .held => .held
  | some .settled => .settled
  | some .gone => .gone
  | none => .refused

/-! ## The world -/

/-- How the call goes: it returns the object, fails before the store, or
fails after it and releases the object. -/
inductive Outcome where
  | returned | failedBefore | failedAfter
  deriving DecidableEq, Repr

/-- What a pointer holds; `old` is a value from before the call. -/
inductive Slot where
  | old | null | object
  deriving DecidableEq, Repr

inductive Object where
  | absent | live | freed
  deriving DecidableEq, Repr

structure World where
  called : Bool
  member : Slot
  object : Object
  result : Slot
  parent : Bool
  deriving DecidableEq, Repr

inductive Effect where
  | next (w : World)
  /-- The path does not happen in this world. -/
  | never
  | fault
  deriving DecidableEq, Repr

/-- After the call, whether the member can be read and what it points to
used. -/
def World.memberValid (w : World) : Bool :=
  w.member == .null || (w.member == .object && w.object == .live)

/-- What the call does. `p`'s object is live there. -/
def callEffect (o : Outcome) (w : World) : World :=
  match o with
  | .returned =>
    { called := true, member := .object, object := .live, result := .object, parent := true }
  | .failedBefore => { w with called := true, object := .absent, result := .null, parent := true }
  | .failedAfter =>
    { called := true, member := .object, object := .freed, result := .null, parent := true }

/-- What an event does. Before the call only the member's value matters: every
other effect there is another rule's. -/
def exec (o : Outcome) (w : World) (e : Event) : Effect :=
  if !w.called then
    match e with
    | .call => .next (callEffect o w)
    | .clearMember => .next { w with member := .null }
    | _ => .next w
  else
    match e with
    | .call | .escape | .rebindParent => .fault
    | .testNull => if w.result == .null then .next w else .never
    | .testLive => if w.result == .null then .never else .next w
    | .storeBack => if w.parent then .next { w with member := w.result } else .fault
    | .clearMember => if w.parent then .next { w with member := .null } else .fault
    | .readMember | .passParent => if w.parent && w.memberValid then .next w else .fault
    | .close | .passUnknown =>
      if w.parent && w.memberValid then
        .next (if w.member == .object then { w with object := .freed } else w)
      else .fault
    | .useResult =>
      if w.result == .object then
        if w.object == .live then .next { w with object := .freed } else .fault
      else .next w
    | .unlinkOther => if w.parent then .next w else .fault
    | .releaseOther => .next w
    | .releaseParent => if w.parent then .next { w with parent := false } else .fault
    -- It may reach `p`'s object through a list and read the member.
    | .otherCall => if !w.parent || w.memberValid then .next w else .fault
    | .exit =>
      if (w.parent && !w.memberValid)
          || (w.object == .live && !(w.parent && w.member == .object)) then .fault
      else .next w

/-- Whether a path faults. -/
def faults (o : Outcome) : World → List Event → Bool
  | _, [] => false
  | w, e :: rest =>
    match exec o w e with
    | .next after => faults o after rest
    | .never => false
    | .fault => true

/-- What a phase knows of the world. -/
def holds : Phase → World → Bool
  | .before, w => !w.called
  | .untested, w =>
    w.called && w.parent
      && ((w.result == .object && w.member == .object && w.object == .live)
        || (w.result == .null && w.object != .live))
  | .failed, w => w.called && w.parent && w.result == .null && w.object != .live
  | .held, w | .settled, w =>
    w.called && w.parent && w.result == .object && w.member == .object && w.object == .live
  | .gone, w => w.called && !w.parent && w.object != .live

/-! ## Soundness -/

/-- What one admitted step must keep. -/
def kept (after : Phase) : Effect → Bool
  | .next w => holds after w
  | .never => true
  | .fault => false

theorem an_admitted_step_keeps (o : Outcome) (p after : Phase) (w : World) (e : Event)
    (h : holds p w = true) (s : step p e = some after) :
    kept after (exec o w e) = true := by
  obtain ⟨called, member, object, result, parent⟩ := w
  cases p <;> cases called <;> cases parent <;> simp [holds] at h <;>
    cases e <;> simp [step] at s <;> subst s <;> cases o <;> cases result <;>
    cases object <;> cases member <;> first | rfl | (revert h; decide)

/-- An admitted path never faults, however the call goes. -/
theorem an_admitted_path_from_a_phase_never_faults (o : Outcome) :
    ∀ (path : List Event) (p : Phase) (w : World), holds p w = true →
      (run p path).isSome = true → faults o w path = false
  | [], _, _, _, _ => rfl
  | e :: rest, p, w, h, a => by
    cases s : step p e with
    | none => simp [run, s] at a
    | some after =>
      have k := an_admitted_step_keeps o p after w e h s
      simp only [run, s, Option.bind_some] at a
      cases x : exec o w e with
      | next w' =>
        simp only [faults, x]
        rw [x] at k
        exact an_admitted_path_from_a_phase_never_faults o rest after w' k a
      | never => simp [faults, x]
      | fault => rw [x] at k; cases k

theorem an_admitted_path_never_faults (o : Outcome) (path : List Event) (w : World)
    (h : w.called = false) (a : admitted path = true) : faults o w path = false :=
  an_admitted_path_from_a_phase_never_faults o path .before w (by simp [holds, h]) a

/-- The caller's object before the call. -/
def start : World :=
  { called := false, member := .old, object := .absent, result := .old, parent := true }

/-! ## The paths of the pinned caller, and the ones refused -/

/-- `if (!r) { unlink(&p->link); free(p->name); free(p); return NULL; }`. -/
def releasedOnNull : List Event :=
  [.clearMember, .call, .testNull, .unlinkOther, .releaseOther, .releaseParent, .exit]

/-- `p->FIELD = r; g(p); return p;`. -/
def storedOnLive : List Event :=
  [.clearMember, .call, .testLive, .storeBack, .otherCall, .passParent, .passParent, .exit]

theorem the_two_arms_are_admitted :
    admitted releasedOnNull = true ∧ admitted storedOnLive = true := by decide

/-- Reading the member after a null result reads a released object. -/
theorem reading_the_member_after_null_faults :
    faults .failedAfter start [.call, .testNull, .readMember] = true ∧
      admitted [.call, .testNull, .readMember] = false := by decide

/-- Closing the member after a null result releases the object twice. -/
theorem closing_the_member_after_null_faults :
    faults .failedAfter start [.call, .testNull, .close] = true ∧
      admitted [.call, .testNull, .close] = false := by decide

/-- Clearing the member before the call does not help. -/
theorem a_cleared_member_is_still_invalid_after_null :
    faults .failedAfter start [.clearMember, .call, .testNull, .readMember] = true := by decide

/-- Returning the object after a null result hands the invalid member on. -/
theorem leaving_after_null_faults :
    faults .failedAfter start [.call, .testNull, .exit] = true ∧
      admitted [.call, .testNull, .exit] = false := by decide

/-- A release of the result and of the member is a second release. -/
theorem releasing_the_result_and_the_member_faults :
    faults .returned start [.call, .testLive, .storeBack, .useResult, .close] = true ∧
      admitted [.call, .testLive, .storeBack, .useResult, .close] = false := by decide

/-- Releasing `p`'s object on the live edge loses the result. -/
theorem releasing_the_parent_on_the_live_edge_faults :
    faults .returned start [.call, .testLive, .storeBack, .releaseParent, .exit] = true ∧
      admitted [.call, .testLive, .storeBack, .releaseParent, .exit] = false := by decide

/-- An untested result admits nothing but its test. -/
theorem an_untested_result_admits_only_its_test (e : Event) (after : Phase)
    (s : step .untested e = some after) : e = .testNull ∨ e = .testLive := by
  cases e <;> simp_all [step]

/-- After a null result only `p`'s own release leaves the phase. -/
theorem only_the_release_of_the_parent_ends_the_null_edge (e : Event) (after : Phase)
    (s : step .failed e = some after) : after = .failed ∨ e = .releaseParent := by
  cases e <;> simp_all [step]

end QCore.PublishedResult
