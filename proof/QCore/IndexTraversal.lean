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

import QCore.IndirectScalarAccess

/-!
# Index and pointer traversal (card W43-INDEX-TRAVERSAL)

The abstract rules implemented by `LegacyInstruction::PointerStep`,
`Derivation::step`, `Derivation::join`, `derived_release_is_accusable`, the
scalar-fact arms of `AbstractState::join`, the unbound-copy arm of `Alias`,
`Parser::condition_access` and `index_traversal::stepped_access` in
`crates/qcore-c-gateway`.

* **Interior derivation by arithmetic.** `P ± E` over a binding keeps its
  targets and is *derived* with an interior extent. A forward step by a
  positive literal is `forward`; any other step, and a join with the base
  identity, is `any` (it may sit at the object's start).
* **The derivation lattice.** The join is commutative, associative and
  idempotent over every derivation, including the pre-card ones, which keep
  their answers: an identity joined with an unstepped derived result is still
  `mixed`.
* **Soundness of the loop fixed point for these facts.** Against a concrete
  offset semantics under the no-undefined-behaviour reading (a pointer stays
  inside its object, so an offset is a natural number), the step and the join
  over-approximate every concrete move, so a post-fixed point of a loop's
  header over-approximates every concrete iteration count
  (`a_post_fixed_point_covers_every_iteration`). The lattice is finite, so the
  existing work list reaches one.
* **Custody.** A step changes no status. A stepped pointer is never an
  identity, so no release through it is a release of the base; releasing a
  forward-stepped pointer is accusable and never at the start, releasing one
  that may be at the start is not accusable. Stepping in place the only
  identity of a live object refuses.
* **Index facts.** A declared scalar's fact joins with "no fact" to "no fact",
  which admits every concrete value.
* **Conditions and stepped accesses.** A typed condition lowers to the typed
  read of `QCore.IndirectScalarAccess`, which changes no binding; a stepped
  access checks its obligations over the old values.

## What this is not

A model of the decision, as the gateway's other Lean modules are. Faithful C
token/type extraction and the Rust–Lean correspondence are review premises
(trust boundary 28). Nothing here decides bounds: an offset is only ever
compared with zero, and the premise that a pointer stays inside its object is
the no-undefined-behaviour reading constraint 10a already rests on.
-/

namespace QCore.IndexTraversal

/-! ## The derivation lattice -/

inductive Extent where
  | exact
  | interior
  deriving DecidableEq, Repr

/-- What pointer arithmetic did to a derived binding (`Stepped` in Rust). -/
inductive Stepped where
  | no
  | forward
  | any
  deriving DecidableEq, Repr

def Stepped.max : Stepped → Stepped → Stepped
  | .any, _ => .any
  | _, .any => .any
  | .forward, _ => .forward
  | _, .forward => .forward
  | .no, .no => .no

inductive Derivation where
  | identity
  | derived (extent : Extent) (constDropped : Bool) (stepped : Stepped)
  | mixed
  deriving DecidableEq, Repr

def isStepped : Stepped → Bool
  | .no => false
  | _ => true

/-- `Derivation::step`: the derivation of `P ± E`. -/
def step (d : Derivation) (forward : Bool) : Derivation :=
  let movement := if forward then Stepped.forward else Stepped.any
  match d with
  | .identity => .derived .interior false movement
  | .derived _ c s => .derived .interior c (s.max movement)
  | .mixed => .mixed

/-- `Derivation::join_derivations`. -/
def join : Derivation → Derivation → Derivation
  | .identity, .identity => .identity
  | .identity, .derived .interior c s =>
      if isStepped s then .derived .interior c .any else .mixed
  | .derived .interior c s, .identity =>
      if isStepped s then .derived .interior c .any else .mixed
  | .derived e c s, .derived e' c' s' =>
      if e = e' ∧ isStepped s = isStepped s' then .derived e (c || c') (s.max s')
      else .mixed
  | _, _ => .mixed

/-- Every derivation, for the finite checks below. -/
def all : List Derivation :=
  [.identity, .mixed] ++
    ([Extent.exact, Extent.interior].flatMap fun e =>
      [false, true].flatMap fun c =>
        [Stepped.no, Stepped.forward, Stepped.any].map fun s => .derived e c s)

theorem mem_all (d : Derivation) : d ∈ all := by
  cases d with
  | identity => decide
  | mixed => decide
  | derived e c s => cases e <;> cases c <;> cases s <;> decide

theorem join_comm_all : ∀ a ∈ all, ∀ b ∈ all, join a b = join b a := by decide

theorem join_idem_all : ∀ a ∈ all, join a a = a := by decide

theorem join_assoc_all :
    ∀ a ∈ all, ∀ b ∈ all, ∀ c ∈ all, join (join a b) c = join a (join b c) := by decide

theorem join_comm (a b : Derivation) : join a b = join b a :=
  join_comm_all a (mem_all a) b (mem_all b)

theorem join_idem (a : Derivation) : join a a = a :=
  join_idem_all a (mem_all a)

theorem join_assoc (a b c : Derivation) : join (join a b) c = join a (join b c) :=
  join_assoc_all a (mem_all a) b (mem_all b) c (mem_all c)

/-- `mixed` absorbs, so it is the lattice's top. -/
theorem mixed_absorbs (a : Derivation) : join a .mixed = .mixed := by
  have key : ∀ x ∈ all, join x .mixed = .mixed := by decide
  exact key a (mem_all a)

/-- The pre-card answers are kept: an identity and an unstepped derived result
join to `mixed`, whatever their extent and constness. -/
theorem an_unstepped_derived_result_still_joins_the_identity_to_mixed (e : Extent) (c : Bool) :
    join .identity (.derived e c .no) = .mixed := by
  cases e <;> cases c <;> rfl

/-- The loop header of `for (q = p; *q; q++)`: the base identity joined with a
stepped pointer is a stepped pointer that may be anywhere, the start included. -/
theorem the_header_joins_the_identity_and_its_step_to_any (c : Bool) :
    join .identity (step .identity true) = .derived .interior false .any ∧
      join .identity (.derived .interior c .forward) = .derived .interior c .any := by
  cases c <;> exact ⟨rfl, rfl⟩

theorem stepped_and_unstepped_families_stay_apart (c c' : Bool) (s : Stepped) (h : s ≠ .no) :
    join (.derived .interior c .no) (.derived .interior c' s) = .mixed := by
  cases s <;> cases c <;> cases c' <;> simp_all [join, isStepped]

/-! ## Arithmetic never yields an identity -/

theorem a_step_is_never_the_identity (d : Derivation) (f : Bool) : step d f ≠ .identity := by
  cases d <;> cases f <;> simp [step]

theorem a_step_of_a_non_mixed_binding_is_interior (d : Derivation) (f : Bool)
    (h : d ≠ .mixed) : ∃ c s, step d f = .derived .interior c s := by
  cases d with
  | identity => exact ⟨false, _, rfl⟩
  | derived e c s => exact ⟨c, _, rfl⟩
  | mixed => exact absurd rfl h

theorem a_backward_step_may_be_at_the_start (d : Derivation) (h : d ≠ .mixed) :
    ∃ c, step d false = .derived .interior c .any := by
  cases d with
  | identity => exact ⟨false, rfl⟩
  | derived e c s => cases s <;> exact ⟨c, rfl⟩
  | mixed => exact absurd rfl h

theorem const_dropped_survives_a_step (e : Extent) (s : Stepped) (f : Bool) :
    ∃ s', step (.derived e true s) f = .derived .interior true s' := ⟨_, rfl⟩

/-! ## Concrete offsets and soundness -/

/-- What a derivation commits to about its pointer's offset in its object,
measured from the object's start. Under the no-undefined-behaviour reading
every offset is a natural number (the pointer stays inside its object). An
identity is the start; a forward-stepped pointer is strictly after it; nothing
else is committed to. -/
inductive Kind where
  | start
  | afterStart
  | anywhere
  deriving DecidableEq, Repr

def kind : Derivation → Kind
  | .identity => .start
  | .derived _ _ .forward => .afterStart
  | _ => .anywhere

def admits (d : Derivation) (o : Nat) : Prop :=
  match kind d with
  | .start => o = 0
  | .afterStart => 0 < o
  | .anywhere => True

/-- `k` admits every offset `k'` admits. -/
def covers (k k' : Kind) : Bool := k == .anywhere || k == k'

theorem admits_of_covers (a b : Derivation) (h : covers (kind b) (kind a) = true) (o : Nat)
    (ha : admits a o) : admits b o := by
  unfold admits at *
  revert h ha
  cases kind a <;> cases kind b <;> simp [covers]

/-- The order the join induces. -/
def le (a b : Derivation) : Prop := join a b = b

theorem join_covers_all : ∀ a ∈ all, ∀ b ∈ all, covers (kind (join a b)) (kind a) = true := by
  decide

theorem join_admits_left (a b : Derivation) (o : Nat) (h : admits a o) :
    admits (join a b) o :=
  admits_of_covers a (join a b) (join_covers_all a (mem_all a) b (mem_all b)) o h

theorem join_admits_right (a b : Derivation) (o : Nat) (h : admits b o) :
    admits (join a b) o := by
  rw [join_comm]
  exact join_admits_left b a o h

theorem le_admits (a b : Derivation) (hle : le a b) (o : Nat) (h : admits a o) : admits b o := by
  unfold le at hle
  rw [← hle]
  exact join_admits_left a b o h

/-- A forward step by a positive amount stays admitted. -/
theorem a_forward_step_is_sound (d : Derivation) (o k : Nat) (hk : 0 < k)
    (h : admits d o) : admits (step d true) (o + k) := by
  cases d with
  | identity => simp [step, admits, kind]; omega
  | mixed => simp [step, admits, kind]
  | derived e c s => cases s <;> simp [step, Stepped.max, admits, kind] <;> omega

/-- Any other step lands anywhere in the object, and is admitted there. -/
theorem an_unknown_step_is_sound (d : Derivation) (o' : Nat) : admits (step d false) o' := by
  cases d with
  | identity => simp [step, admits, kind]
  | mixed => simp [step, admits, kind]
  | derived e c s => cases s <;> simp [step, Stepped.max, admits, kind]

/-- One concrete move of a loop body over the stepped pointer: a forward step
by a positive amount, an arbitrary step, or no move. -/
inductive Move where
  | forward (k : Nat) (hk : 0 < k)
  | anywhere (target : Nat)
  | stay

def Move.apply : Move → Nat → Nat
  | .forward k _, o => o + k
  | .anywhere target, _ => target
  | .stay, o => o

/-- The abstract body transfer for one move. -/
def Move.abstract : Move → Derivation → Derivation
  | .forward _ _, d => step d true
  | .anywhere _, d => step d false
  | .stay, d => d

theorem a_move_is_sound (m : Move) (d : Derivation) (o : Nat) (h : admits d o) :
    admits (m.abstract d) (m.apply o) := by
  cases m with
  | forward k hk => exact a_forward_step_is_sound d o k hk h
  | anywhere target => exact an_unknown_step_is_sound d target
  | stay => exact h

/-- From the header's own state: if every body move maps the header below
itself, every offset reached from an admitted header offset stays admitted. -/
theorem every_iteration_from_the_header_is_covered (h : Derivation)
    (hbody : ∀ m : Move, le (m.abstract h) h) (moves : List Move) (o : Nat)
    (ho : admits h o) : admits h (moves.foldl (fun offset m => m.apply offset) o) := by
  induction moves generalizing o with
  | nil => exact ho
  | cons m rest ih =>
      simp only [List.foldl]
      exact ih _ (le_admits _ h (hbody m) _ (a_move_is_sound m h o ho))

/-- **The loop fixed point is sound for the stepped facts.** If the header's
derivation `h` is a post-fixed point (the entry is below it and every body
move maps it below itself), then every concrete offset reached after any
number of iterations, from an admitted entry offset, is admitted by `h`. The
work list computes such an `h` by joining, and the lattice is finite. -/
theorem a_post_fixed_point_covers_every_iteration (entry h : Derivation)
    (hentry : le entry h) (hbody : ∀ m : Move, le (m.abstract h) h)
    (moves : List Move) (o : Nat) (ho : admits entry o) :
    admits h (moves.foldl (fun offset m => m.apply offset) o) :=
  every_iteration_from_the_header_is_covered h hbody moves o (le_admits entry h hentry o ho)

/-- The header the work list reaches for `for (q = p; *q; q++)` (and for any
body mixing forward and arbitrary steps) is a post-fixed point. -/
theorem the_walk_header_is_a_post_fixed_point :
    le .identity (.derived .interior false .any) ∧
      ∀ m : Move, le (m.abstract (.derived .interior false .any)) (.derived .interior false .any) := by
  refine ⟨rfl, ?_⟩
  intro m
  cases m <;> rfl

/-! ## Release: accused, refused, never credited -/

/-- `derived_release_is_accusable` on the derivation alone. -/
def accusable : Derivation → Bool
  | .derived .interior _ .no => true
  | .derived .interior _ .forward => true
  | _ => false

/-- A release credits the base only through an identity. -/
def credits : Derivation → Bool
  | .identity => true
  | _ => false

theorem releasing_a_stepped_pointer_never_releases_its_base (d : Derivation) (f : Bool) :
    credits (step d f) = false := by
  cases d <;> cases f <;> rfl

theorem a_forward_stepped_release_is_accusable_and_never_at_the_start (c : Bool) (o : Nat)
    (h : admits (.derived .interior c .forward) o) :
    accusable (.derived .interior c .forward) = true ∧ o ≠ 0 := by
  refine ⟨rfl, ?_⟩
  simp [admits, kind] at h
  omega

theorem a_pointer_that_may_be_at_the_start_is_never_accused (e : Extent) (c : Bool) :
    accusable (.derived e c .any) = false := by
  cases e <;> rfl

theorem the_walk_header_is_never_accused :
    accusable (join .identity (step .identity true)) = false := rfl

theorem a_mixed_binding_is_never_accused_or_credited :
    accusable .mixed = false ∧ credits .mixed = false := ⟨rfl, rfl⟩

/-! ## Stepping in place: statuses unchanged, the base never lost -/

structure Binding where
  derivation : Derivation
  targets : List Nat
  deriving DecidableEq, Repr

structure State where
  binding : Nat → Option Binding
  live : Nat → Bool
  /-- Whether a field link or a containment edge still holds the site. -/
  held : Nat → Bool

inductive Diagnostic where
  | unknownAlias (name : Nat)
  deriving DecidableEq, Repr

/-- Sites of `x`'s identity binding that no other identity binding, field link
or containment still names, and that are live. -/
def lost (s : State) (names : List Nat) (x : Nat) : List Nat :=
  match s.binding x with
  | some ⟨.identity, targets⟩ =>
      targets.filter fun site =>
        s.live site && !s.held site &&
          !names.any fun other =>
            other != x &&
              match s.binding other with
              | some ⟨.identity, others⟩ => others.contains site
              | _ => false
  | _ => []

/-- `PointerStep { destination = x, source = x }`: the new binding, and the
refusal when the step would lose a live object's only name. `names` lists the
bound names. -/
def stepInPlace (s : State) (names : List Nat) (x : Nat) (f : Bool) :
    State × List Diagnostic :=
  let binding := fun n =>
    if n = x then (s.binding x).map fun b => { b with derivation := step b.derivation f }
    else s.binding n
  ({ s with binding := binding },
    if (lost s names x).isEmpty then [] else [.unknownAlias x])

theorem a_step_changes_no_status (s : State) (names : List Nat) (x : Nat) (f : Bool) :
    (stepInPlace s names x f).1.live = s.live ∧ (stepInPlace s names x f).1.held = s.held :=
  ⟨rfl, rfl⟩

theorem a_step_keeps_its_targets (s : State) (names : List Nat) (x : Nat) (f : Bool)
    (b : Binding) (hb : s.binding x = some b) :
    (stepInPlace s names x f).1.binding x = some ⟨step b.derivation f, b.targets⟩ := by
  simp [stepInPlace, hb]

theorem an_unbound_pointer_stays_unbound (s : State) (names : List Nat) (x : Nat) (f : Bool)
    (hb : s.binding x = none) : (stepInPlace s names x f).1.binding x = none := by
  simp [stepInPlace, hb]

theorem losing_the_only_name_of_a_live_object_refuses (s : State) (names : List Nat) (x : Nat)
    (f : Bool) (h : lost s names x ≠ []) :
    (stepInPlace s names x f).2 = [.unknownAlias x] := by
  simp [stepInPlace]
  intro hnil
  exact absurd hnil h

theorem a_step_that_loses_nothing_adds_no_diagnostic (s : State) (names : List Nat) (x : Nat)
    (f : Bool) (h : lost s names x = []) : (stepInPlace s names x f).2 = [] := by
  simp [stepInPlace, h]

/-- The witness: `p = malloc(n); p++;` with nothing else naming the object. -/
def onlyName : State :=
  { binding := fun n => if n = 0 then some ⟨.identity, [7]⟩ else none
    live := fun site => site = 7
    held := fun _ => false }

/-- The same object also named by `q` (`q = p; p++;` or `q = p; q++;`). -/
def twoNames : State :=
  { onlyName with binding := fun n => if n = 0 ∨ n = 1 then some ⟨.identity, [7]⟩ else none }

theorem stepping_the_only_name_refuses :
    (stepInPlace onlyName [0] 0 true).2 = [.unknownAlias 0] := by decide

theorem stepping_a_copy_is_admitted :
    (stepInPlace twoNames [0, 1] 1 true).2 = [] := by decide

/-! ## Index facts -/

/-- A declared scalar's binding carries at most the null constant's "zero". -/
inductive ScalarFact where
  | zero
  deriving DecidableEq, Repr

def scalarAdmits : Option ScalarFact → Int → Prop
  | some .zero, v => v = 0
  | none, _ => True

/-- The scalar arm of `AbstractState::join`: one path without a fact makes the
join factless. -/
def scalarJoin : Option ScalarFact → Option ScalarFact → Option ScalarFact
  | some a, some b => if a = b then some a else none
  | _, _ => none

theorem a_one_sided_scalar_fact_joins_to_no_fact (f : ScalarFact) :
    scalarJoin (some f) none = none ∧ scalarJoin none (some f) = none := ⟨rfl, rfl⟩

theorem the_scalar_join_is_sound (a b : Option ScalarFact) (v : Int)
    (h : scalarAdmits a v ∨ scalarAdmits b v) : scalarAdmits (scalarJoin a b) v := by
  cases a with
  | none => trivial
  | some x =>
      cases b with
      | none => trivial
      | some y => cases x; cases y; simpa [scalarJoin, scalarAdmits] using h

/-- No fact admits the value a loop counter reaches, whatever it is. -/
theorem no_fact_admits_every_count (v : Int) : scalarAdmits none v := trivial

/-! ## Copies of unbound names -/

/-- The `Alias` arm for two declared scalars or two declared pointer objects:
an unbound source gives an unbound destination and no diagnostic; a bound
source is copied. `refusal` is the pre-card answer for an unbound source. -/
def copy (typed : Bool) (source : Option Binding) : Option Binding × Bool :=
  match source with
  | some b => (some b, false)
  | none => if typed then (none, false) else (none, true)

theorem an_unbound_typed_copy_is_unbound_and_admitted :
    copy true none = (none, false) := rfl

theorem an_untyped_unbound_copy_keeps_its_refusal : (copy false none).2 = true := rfl

theorem a_bound_copy_is_unchanged (typed : Bool) (b : Binding) :
    copy typed (some b) = (some b, false) := rfl

/-! ## Conditions and stepped accesses -/

open QCore.IndirectScalarAccess in
/-- A typed condition is the typed read: no destination and no frame, so every
binding is kept. -/
theorem a_typed_condition_changes_no_binding (s : QCore.IndirectScalarAccess.State)
    (bases : List Nat) :
    (QCore.IndirectScalarAccess.transfer s ⟨bases, none, none⟩).1.binding = s.binding := by
  funext name
  exact without_a_frame_only_the_destination_changes s ⟨bases, none, none⟩ name rfl (by simp)

open QCore.IndirectScalarAccess in
/-- Its obligations are the read's: an admitted condition adds nothing, and a
refused base leaves a reason. -/
theorem a_typed_condition_keeps_its_obligations (s : QCore.IndirectScalarAccess.State)
    (bases : List Nat) (base : Nat) (hmem : base ∈ bases)
    (hr : resolves s base = false) :
    safe (QCore.IndirectScalarAccess.transfer s ⟨bases, none, none⟩).2 = false :=
  a_refusal_is_never_safe s ⟨bases, none, none⟩ base hmem hr

/-- The stepped-access recogniser's syntactic premises, as booleans. -/
structure SteppedCandidate where
  typedAccess : Bool
  steppedNameElsewhere : Bool
  steppedTwice : Bool
  indexWritesOtherwise : Bool
  hasStep : Bool
  deriving DecidableEq, Repr

def admitsStepped (c : SteppedCandidate) : Bool :=
  c.typedAccess && !c.steppedNameElsewhere && !c.steppedTwice && !c.indexWritesOtherwise &&
    c.hasStep

theorem an_unsequenced_stepped_name_refuses (c : SteppedCandidate)
    (h : c.steppedNameElsewhere = true) : admitsStepped c = false := by
  simp [admitsStepped, h]

theorem a_double_step_refuses (c : SteppedCandidate) (h : c.steppedTwice = true) :
    admitsStepped c = false := by
  simp [admitsStepped, h]

/-- The repaired hole: an index that writes in any other shape refuses, so
`out[m += 1] = c` never keeps `m`'s old fact. -/
theorem an_index_write_outside_the_shape_refuses (c : SteppedCandidate)
    (h : c.indexWritesOtherwise = true) : admitsStepped c = false := by
  simp [admitsStepped, h]

/-- The lowering order: the access over the old values, then each step. The
access's obligation is therefore checked on the pre-step binding. -/
def lower (access : α) (steps : List α) : List α := access :: steps

theorem the_access_precedes_its_steps (access : α) (steps : List α) :
    (lower access steps).head? = some access := rfl

theorem a_full_stepped_candidate_is_admitted :
    admitsStepped ⟨true, false, false, false, true⟩ = true := by decide

end QCore.IndexTraversal

namespace QCore.IndexTraversal

/-! W48 bottom-up batch 2. The formal slot is a by-value C parameter.
The caller separately holds its own slot; the exact AST use classifier
certifies only scalar dereference reads and self-steps whose pointer result
is discarded. This extraction
predicate and Rust correspondence remain premises, as in the base module. -/

def formalStepEligible (scalarPointer fixed readOnly : Bool) : Bool :=
  scalarPointer && !fixed && readOnly

structure FormalState where
  localState : State
  callerSlots : Nat → Option Binding

def checkedFormalStep (scalarPointer fixed readOnly : Bool) (s : FormalState)
    (names : List Nat) (x : Nat) (forward : Bool) : Option (FormalState × List Diagnostic) :=
  if formalStepEligible scalarPointer fixed readOnly then
    let result := stepInPlace s.localState names x forward
    some ({ s with localState := result.1 }, result.2)
  else none

theorem a_fixed_formal_keeps_the_refusal (typed reads : Bool) (s : FormalState)
    (names : List Nat) (x : Nat) (f : Bool) :
    checkedFormalStep typed true reads s names x f = none := by
  simp [checkedFormalStep, formalStepEligible]

theorem an_exposed_formal_keeps_the_refusal (typed fixed : Bool) (s : FormalState)
    (names : List Nat) (x : Nat) (f : Bool) :
    checkedFormalStep typed fixed false s names x f = none := by
  simp [checkedFormalStep, formalStepEligible]

theorem a_checked_formal_step_preserves_custody_and_caller_slots
    (typed fixed reads : Bool) (s : FormalState) (names : List Nat)
    (x : Nat) (f : Bool) (result : FormalState × List Diagnostic)
    (h : checkedFormalStep typed fixed reads s names x f = some result) :
    result.1.localState.live = s.localState.live ∧
    result.1.localState.held = s.localState.held ∧ result.1.callerSlots = s.callerSlots := by
  unfold checkedFormalStep at h
  split at h
  · cases Option.some.inj h
    exact ⟨rfl, rfl, rfl⟩
  · contradiction

theorem a_read_only_unbound_formal_step_is_admitted (s : FormalState)
    (names : List Nat) (x : Nat) (f : Bool) (h : s.localState.binding x = none) :
    ∃ result, checkedFormalStep true false true s names x f = some (result, []) ∧
      result.localState.binding x = none := by
  refine ⟨{ s with localState := (stepInPlace s.localState names x f).1 }, ?_, ?_⟩
  · simp [checkedFormalStep, formalStepEligible, stepInPlace, lost, h]
  · exact an_unbound_pointer_stays_unbound s.localState names x f h

def formalStepVectors : List ((Bool × Bool × Bool) × Bool) :=
  [((false, false, false), false), ((false, false, true), false),
   ((false, true, false), false), ((false, true, true), false),
   ((true, false, false), false), ((true, false, true), true),
   ((true, true, false), false), ((true, true, true), false)]

theorem formal_step_vectors_hold : ∀ row ∈ formalStepVectors,
    formalStepEligible row.1.1 row.1.2.1 row.1.2.2 = row.2 := by decide

end QCore.IndexTraversal

namespace QCore.IndexTraversal

/-! ## Exits: what a returned stepped pointer publishes (card FQ-51)

Follow-up `TRAVERSAL-DERIVED-EXIT-STEPPED-ANY-NO-LEAN`. The integration of
W43-INDEX-TRAVERSAL with W43-RESULT-ALIAS-RETURNED added one rule to
`observe_exit` (`published_derived_exit` in
`crates/qcore-c-gateway/src/legacy_transfer.rs`): an escaped binding is
reported as a derived result (`ReturnedValue::Derived`) only when it is known,
resolves to one site, and is derived with a movement of `No` or `Forward`. A
binding that may sit at its object's start (`Any`) is not, so an inferred
derived-result summary never publishes it and no caller is accused of
releasing what may be the formal's own allocation. Every other escaped
non-identity binding reads `Ambiguous` in the arms after it.

The lattice above needs only the exact and interior extents. The exit rule
also sees the borrowed extent of gateway rule 12y, which a step keeps, so this
section models the Rust `Derivation` with all three extents
(`ExitDerivation`), its `step` and `join_derivations` on the fields the exit
rule reads, and the guard itself. All three are bound to the Rust by the
single-source table
`crates/qcore-c-gateway/tests/vectors/traversal_exit_publication.vectors.json`
(generated `QCore.Vectors.IndexTraversalVectors`), whose step and join tables
are exhaustive over these fields.

* **An `Any`-stepped exit is never published derived**
  (`an_any_stepped_exit_is_never_published_derived`).
* **A `Forward`-stepped result is never exact.** Declared results start
  unstepped, a step makes exact interior, and the join keeps the extent, so
  every reachable derivation that went through a step is interior or borrowed
  (`a_reachable_stepped_derivation_is_never_exact`). A published
  `Forward`-stepped exit is therefore an interior or a borrowed result
  (`a_forward_stepped_exit_is_published_interior_or_borrowed`), and an
  interior one lies strictly after its base's start in the offset semantics
  above (`a_published_forward_interior_exit_lies_after_its_base`).
* **Agreement with the lattice.** On the exact and interior extents the step
  and the join are the lattice's (`exit_step_agrees_with_the_lattice`,
  `exit_join_agrees_with_the_lattice`), so the loop soundness theorems above
  apply to the derivations the exit rule reads.

`const_dropped` and the relative `nullable` are copied through, never read by
the guard; the vectors fix them to `false`. That the later arms of the escape
report no derived result, and that the Rust reads its pointer this way, are
review premises (trust boundary 28).
-/

/-- `DerivedExtent` in Rust, with rule 12y's borrowed extent. -/
inductive ExitExtent where
  | exact
  | interior
  | borrowed
  deriving DecidableEq, Repr

/-- `Derivation` in Rust, on the fields the exit rule reads. -/
inductive ExitDerivation where
  | identity
  | derived (extent : ExitExtent) (stepped : Stepped)
  | mixed
  deriving DecidableEq, Repr

/-- What the derived arm of an exit's escape reports: no derived result (the
later arms decide), or a derived result with its extent. -/
inductive Published where
  | notDerived
  | exact
  | interior
  | borrowed
  deriving DecidableEq, Repr

def Published.ofExtent : ExitExtent → Published
  | .exact => .exact
  | .interior => .interior
  | .borrowed => .borrowed

/-- `published_derived_exit`: known, one target, derived, not `Any`. -/
def publish (unknown oneTarget : Bool) : ExitDerivation → Published
  | .derived e s =>
      if !unknown && oneTarget && s != .any then .ofExtent e else .notDerived
  | _ => .notDerived

/-- `Derivation::step` on these fields: always interior except a borrowed
binding, which keeps its borrow; a mixed binding stays mixed. -/
def exitStep (d : ExitDerivation) (forward : Bool) : ExitDerivation :=
  let movement := if forward then Stepped.forward else Stepped.any
  match d with
  | .identity => .derived .interior movement
  | .derived e s => .derived (if e = .borrowed then .borrowed else .interior) (s.max movement)
  | .mixed => .mixed

/-- `Derivation::join_derivations` on these fields. -/
def exitJoin : ExitDerivation → ExitDerivation → ExitDerivation
  | .identity, .identity => .identity
  | .identity, .derived .interior s =>
      if isStepped s then .derived .interior .any else .mixed
  | .derived .interior s, .identity =>
      if isStepped s then .derived .interior .any else .mixed
  | .derived e s, .derived e' s' =>
      if e = e' ∧ isStepped s = isStepped s' then .derived e (s.max s') else .mixed
  | _, _ => .mixed

/-- A derivation that went through a step is not exact. -/
def wellStepped : ExitDerivation → Bool
  | .derived .exact s => !isStepped s
  | _ => true

/-- The derivations an analysis builds: identities, declared results (which
start unstepped, any extent), and whatever steps and joins make of them. -/
inductive Reachable : ExitDerivation → Prop where
  | identity : Reachable .identity
  | declared (e : ExitExtent) : Reachable (.derived e .no)
  | mixed : Reachable .mixed
  | step {d : ExitDerivation} (f : Bool) : Reachable d → Reachable (exitStep d f)
  | join {a b : ExitDerivation} : Reachable a → Reachable b → Reachable (exitJoin a b)

def allExit : List ExitDerivation :=
  [.identity, .mixed] ++
    ([ExitExtent.exact, ExitExtent.interior, ExitExtent.borrowed].flatMap fun e =>
      [Stepped.no, Stepped.forward, Stepped.any].map fun s => .derived e s)

theorem mem_allExit (d : ExitDerivation) : d ∈ allExit := by
  cases d with
  | identity => decide
  | mixed => decide
  | derived e s => cases e <;> cases s <;> decide

theorem exit_step_keeps_well_stepped_all :
    ∀ d ∈ allExit, ∀ f ∈ [false, true], wellStepped d = true →
      wellStepped (exitStep d f) = true := by decide

theorem exit_join_keeps_well_stepped_all :
    ∀ a ∈ allExit, ∀ b ∈ allExit, wellStepped a = true → wellStepped b = true →
      wellStepped (exitJoin a b) = true := by decide

theorem reachable_is_well_stepped {d : ExitDerivation} (h : Reachable d) :
    wellStepped d = true := by
  induction h with
  | identity => rfl
  | declared e => cases e <;> rfl
  | mixed => rfl
  | @step d f _ ih =>
      exact exit_step_keeps_well_stepped_all d (mem_allExit d) f (by cases f <;> decide) ih
  | @join a b _ _ iha ihb =>
      exact exit_join_keeps_well_stepped_all a (mem_allExit a) b (mem_allExit b) iha ihb

/-- **A stepped derivation is never exact.** -/
theorem a_reachable_stepped_derivation_is_never_exact {e : ExitExtent} {s : Stepped}
    (h : Reachable (.derived e s)) (hs : s ≠ .no) : e ≠ .exact := by
  have hw := reachable_is_well_stepped h
  intro he
  subst he
  cases s <;> simp_all [wellStepped, isStepped]

/-- **An `Any`-stepped exit is never published derived**, whatever its
extent, target count or knownness. -/
theorem an_any_stepped_exit_is_never_published_derived (unknown oneTarget : Bool)
    (e : ExitExtent) : publish unknown oneTarget (.derived e .any) = .notDerived := by
  simp [publish]

/-- Nor is an identity or a mixed binding: only a derived binding is. -/
theorem only_a_derived_binding_is_published (unknown oneTarget : Bool) :
    publish unknown oneTarget .identity = .notDerived ∧
      publish unknown oneTarget .mixed = .notDerived := ⟨rfl, rfl⟩

/-- An unknown binding, or one over several sites, is never published. -/
theorem an_unresolved_exit_is_never_published (d : ExitDerivation) (oneTarget : Bool) :
    publish true oneTarget d = .notDerived ∧ publish false false d = .notDerived := by
  cases d <;> simp [publish]

/-- **What a `Forward`-stepped exit is.** A known, single-site, reachable
`Forward`-stepped binding is published, and as an interior or a borrowed
result, never an exact one. -/
theorem a_forward_stepped_exit_is_published_interior_or_borrowed (e : ExitExtent)
    (h : Reachable (.derived e .forward)) :
    publish false true (.derived e .forward) = .interior ∨
      publish false true (.derived e .forward) = .borrowed := by
  have he := a_reachable_stepped_derivation_is_never_exact h (by decide)
  cases e
  · exact absurd rfl he
  · exact Or.inl rfl
  · exact Or.inr rfl

/-- **A published interior `Forward` exit lies strictly after its base's
start**: it is published as interior, and in the lattice's offset semantics
every offset it admits is positive, so it is never the value the allocator
returned. -/
theorem a_published_forward_interior_exit_lies_after_its_base :
    publish false true (.derived .interior .forward) = .interior ∧
      ∀ (c : Bool) (o : Nat), admits (.derived .interior c .forward) o → 0 < o := by
  refine ⟨rfl, ?_⟩
  intro c o ho
  simpa [admits, kind] using ho

/-- The lattice's derivation for an exact or interior exit derivation. -/
def ExitDerivation.toLattice : ExitDerivation → Option Derivation
  | .identity => some .identity
  | .mixed => some .mixed
  | .derived .exact s => some (.derived .exact false s)
  | .derived .interior s => some (.derived .interior false s)
  | .derived .borrowed _ => none

theorem exit_step_agrees_with_the_lattice :
    ∀ d ∈ allExit, ∀ f ∈ [false, true],
      (exitStep d f).toLattice = d.toLattice.map (step · f) := by decide

theorem exit_join_agrees_with_the_lattice :
    ∀ a ∈ allExit, ∀ b ∈ allExit, a.toLattice.isSome = true → b.toLattice.isSome = true →
      (exitJoin a b).toLattice = a.toLattice.bind fun la => b.toLattice.map (join la) := by
  decide

/-! ## Release accusation on `ExitDerivation` (card TRAVERSAL-ACCUSABLE-GUARD-VECTOR-BINDING)

Models `derived_release_is_accusable` in
`crates/qcore-c-gateway/src/legacy_transfer.rs` over `ExitDerivation` (all
three extents, including rule 12y's borrowed extent), release mode,
knownness, and single-target resolution, and binds it to the Rust guard via
the `accusable` table in
`crates/qcore-c-gateway/tests/vectors/traversal_exit_publication.vectors.json`. -/

/-- `derived_release_is_accusable`: release mode, known, one target, interior
derived, and not `Any`. -/
def exitAccusable (released unknown oneTarget : Bool) : ExitDerivation → Bool
  | .derived .interior .no => released && !unknown && oneTarget
  | .derived .interior .forward => released && !unknown && oneTarget
  | _ => false

/-- An `Any`-stepped pointer is never accusable at a release, regardless of
mode, knownness, target count or extent. -/
theorem an_any_stepped_release_is_never_accusable (released unknown oneTarget : Bool)
    (e : ExitExtent) :
    exitAccusable released unknown oneTarget (.derived e .any) = false := by
  cases e <;> rfl

/-- A non-release parameter mode is never accusable. -/
theorem a_non_release_is_never_accusable (unknown oneTarget : Bool) (d : ExitDerivation) :
    exitAccusable false unknown oneTarget d = false := by
  cases d with
  | identity => rfl
  | mixed => rfl
  | derived e s => cases e <;> cases s <;> rfl

/-- An unknown binding, or one over several (or zero) targets, is never accusable. -/
theorem an_unresolved_release_is_never_accusable (released oneTarget : Bool)
    (d : ExitDerivation) :
    exitAccusable released true oneTarget d = false ∧
      exitAccusable released false false d = false := by
  cases d with
  | identity => exact ⟨rfl, rfl⟩
  | mixed => exact ⟨rfl, rfl⟩
  | derived e s => cases e <;> cases s <;> simp [exitAccusable]

/-- Exact and borrowed derivations are never accusable at a release. -/
theorem a_borrowed_or_exact_release_is_never_accusable (released unknown oneTarget : Bool)
    (s : Stepped) :
    exitAccusable released unknown oneTarget (.derived .exact s) = false ∧
      exitAccusable released unknown oneTarget (.derived .borrowed s) = false :=
  ⟨rfl, rfl⟩

/-- On a known, single-site release, `exitAccusable` agrees with the lattice's
`accusable` predicate (with borrowed derivations never accused). -/
theorem exit_accusable_agrees_with_the_lattice :
    ∀ d ∈ allExit,
      exitAccusable true false true d = (d.toLattice.map accusable).getD false := by
  decide

/-- A known, single-site release of a `Forward`-stepped interior pointer is
accusable and lies strictly after its base's start. -/
theorem an_accusable_forward_release_lies_after_its_base :
    exitAccusable true false true (.derived .interior .forward) = true ∧
      ∀ (c : Bool) (o : Nat), admits (.derived .interior c .forward) o → 0 < o := by
  refine ⟨rfl, ?_⟩
  intro c o ho
  simpa [admits, kind] using ho

/-! ## Formal pointer copies and W4 copy-origin signal (card W43-INDEX-TRAVERSAL-FORMAL-COPY)

Models:
1. `TraversalNames::formal_pointers` + `formal_copy_returned_locals` + the
   `LegacyInstruction::Alias` transfer arm in `legacy_transfer.rs`: copying an
   unbound declared formal pointer into a declared local pointer leaves the
   local unbound with no unresolved-alias report, unless a copy/step of the
   formal reaches a return escape (`EscapeIfOwned` / `Escape`).
2. `legacy_summary::unresolved_with_copy_origins` and
   `legacy_summary::bind_unresolved_formals`: W4 summary derivation's explicit
   binding signal, which traces unresolved diagnostic names backward through
   `Alias` and `PointerStep` edges to recover every formal a copy names,
   decoupled from copy-site `UnknownAlias` diagnostics. -/

/-- Whether copying an unbound source into a destination is admitted by
`W43-INDEX-TRAVERSAL-FORMAL-COPY`: the destination is a declared local pointer,
the source is a declared formal pointer, and no copy/step of the formal reaches
a return escape. -/
def formalCopyAdmitted (dstLocal srcFormal returned : Bool) : Bool :=
  dstLocal && srcFormal && !returned

/-- The `Alias` transfer for a formal copy: a bound source always propagates
its binding unchanged; an unbound source leaves the destination unbound with
no diagnostic (`false`) when `formalCopyAdmitted`, and keeps the unresolved
report (`true`) otherwise. -/
def formalCopyTransfer (dstLocal srcFormal returned : Bool) (srcBinding : Option Binding) :
    Option Binding × Bool :=
  match srcBinding with
  | some b => (some b, false)
  | none => if formalCopyAdmitted dstLocal srcFormal returned then (none, false) else (none, true)

theorem formal_copy_into_local_unreturned_is_unbound_without_report :
    formalCopyTransfer true true false none = (none, false) := rfl

theorem formal_copy_into_formal_is_withheld (returned : Bool) :
    (formalCopyTransfer false true returned none).2 = true := rfl

theorem returned_formal_copy_is_withheld (dstLocal : Bool) :
    (formalCopyTransfer dstLocal true true none).2 = true := by
  cases dstLocal <;> rfl

theorem bound_formal_copy_propagates_binding (dstLocal srcFormal returned : Bool) (b : Binding) :
    formalCopyTransfer dstLocal srcFormal returned (some b) = (some b, false) := rfl

theorem step_after_unbound_formal_copy_stays_unbound (s : State) (names : List Nat) (x : Nat)
    (f : Bool) (h : s.binding x = (formalCopyTransfer true true false none).1) :
    (stepInPlace s names x f).1.binding x = none ∧ (stepInPlace s names x f).2 = [] := by
  have hx : s.binding x = none := h
  refine ⟨an_unbound_pointer_stays_unbound s names x f hx, ?_⟩
  simp [stepInPlace, lost, hx]

/-- One `Alias` or `PointerStep` edge `dst := src` in the CFG. -/
structure CopyEdge where
  dst : Nat
  src : Nat
  deriving DecidableEq, Repr

/-- One backward propagation step along `CopyEdge`s: keeps every already-known
name and adds `e.src` for every edge whose `e.dst` is already known. -/
def reverseStep (edges : List CopyEdge) (names : List Nat) : List Nat :=
  names ++ (edges.filter (fun e => names.contains e.dst)).map CopyEdge.src

/-- Bounded reverse closure over `Alias` / `PointerStep` edges, modeling the
worklist in `legacy_summary::unresolved_with_copy_origins`. -/
def copyOriginClosure (edges : List CopyEdge) : Nat → List Nat → List Nat
  | 0, names => names
  | fuel + 1, names => copyOriginClosure edges fuel (reverseStep edges names)

/-- Whether W4's copy-origin binding signal binds `formal` given the CFG's copy
edges and the unresolved names reported by the probe run. -/
def formalBoundBySignal (edges : List CopyEdge) (fuel : Nat) (unresolved : List Nat)
    (formal : Nat) : Bool :=
  (copyOriginClosure edges fuel unresolved).contains formal

theorem reverseStep_preserves_mem (edges : List CopyEdge) (names : List Nat) (x : Nat)
    (h : x ∈ names) : x ∈ reverseStep edges names :=
  List.mem_append_left _ h

theorem reverseStep_pulls_back_edge (edges : List CopyEdge) (names : List Nat) (e : CopyEdge)
    (he : e ∈ edges) (hd : e.dst ∈ names) : e.src ∈ reverseStep edges names := by
  apply List.mem_append_right
  apply List.mem_map_of_mem
  rw [List.mem_filter]
  exact ⟨he, List.elem_eq_true_of_mem hd⟩

theorem copyOriginClosure_preserves_mem (edges : List CopyEdge) (fuel : Nat) (names : List Nat)
    (x : Nat) (h : x ∈ names) : x ∈ copyOriginClosure edges fuel names := by
  induction fuel generalizing names with
  | zero => exact h
  | succ k ih => exact ih (reverseStep edges names) (reverseStep_preserves_mem edges names x h)

theorem copyOriginClosure_pulls_back_one_hop (edges : List CopyEdge) (fuel : Nat)
    (unresolved : List Nat) (e : CopyEdge) (he : e ∈ edges) (hd : e.dst ∈ unresolved) :
    e.src ∈ copyOriginClosure edges (fuel + 1) unresolved := by
  simp only [copyOriginClosure]
  exact copyOriginClosure_preserves_mem edges fuel (reverseStep edges unresolved) e.src
    (reverseStep_pulls_back_edge edges unresolved e he hd)

theorem copyOriginClosure_pulls_back_two_hops (edges : List CopyEdge) (fuel : Nat)
    (unresolved : List Nat) (e1 e2 : CopyEdge) (he1 : e1 ∈ edges) (he2 : e2 ∈ edges)
    (hd2 : e2.dst ∈ unresolved) (hlink : e1.dst = e2.src) :
    e1.src ∈ copyOriginClosure edges (fuel + 2) unresolved := by
  simp only [copyOriginClosure]
  have hmid : e2.src ∈ reverseStep edges unresolved :=
    reverseStep_pulls_back_edge edges unresolved e2 he2 hd2
  rw [← hlink] at hmid
  exact copyOriginClosure_preserves_mem edges fuel
    (reverseStep edges (reverseStep edges unresolved)) e1.src
    (reverseStep_pulls_back_edge edges (reverseStep edges unresolved) e1 he1 hmid)

theorem reverseStep_nil (edges : List CopyEdge) : reverseStep edges [] = [] := by
  simp [reverseStep]

/-- A stepped walk with zero `UnknownAlias` diagnostics binds no formal, so W4
derives `Borrowed` instead of `Owned`. -/
theorem empty_unresolved_binds_no_formal (edges : List CopyEdge) (fuel : Nat) (formal : Nat) :
    formalBoundBySignal edges fuel [] formal = false := by
  have hnil : copyOriginClosure edges fuel [] = [] := by
    induction fuel with
    | zero => rfl
    | succ k ih => simp [copyOriginClosure, reverseStep_nil, ih]
  simp [formalBoundBySignal, hnil]

/-- Witness for `may_alias_boundary::a_guard_still_discharges_two_locals_that_are_not_a_definite_alias`:
`one = p` (`2 := 0`), `two = q` (`3 := 1`), `b_release(one)` reports `2`.
The signal binds `p` (`0`) and leaves `q` (`1`) unbound (`Borrowed`). -/
theorem may_alias_guard_witness_binds_released_formal_only :
    let edges : List CopyEdge := [⟨2, 0⟩, ⟨3, 1⟩]
    formalBoundBySignal edges 2 [2] 0 = true ∧ formalBoundBySignal edges 2 [2] 1 = false := by
  decide

/-- W4 binding updates are monotone (`false → true` only). -/
theorem formal_binding_update_monotone (alreadyBound signal : Bool)
    (h : alreadyBound = true) : (alreadyBound || signal) = true := by
  simp [h]

end QCore.IndexTraversal
