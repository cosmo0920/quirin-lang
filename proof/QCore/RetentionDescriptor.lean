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

import QCore.RetentionPath

/-!
# A retained descriptor (card FQ-34)

Gateway rule 12t, amended in place by card FQ-34, which discharges the
follow-up OPENSSL-DESCRIPTOR-RETENTION; contract specification §C04.14. The
abstract rule beside `QCore.RetentionPath` (the retention table with path
holders), implemented by `crates/qcore-c-gateway/src/retention_descriptor.rs`
(`DescriptorActual`, `descriptor_name`, `decide_class`) and the route-G adapter
`legacy_retained_by.rs` (`descriptor_spelling`).

`resource_retained_by(fd, H)` with `resource_borrowed(fd)` and
`resource_kind(fd, descriptor)` states that `H` keeps using the caller's
descriptor `fd` (`SSL_set_fd`). The retained actual is classed as the caller's
descriptor (an unrebound formal this body holds no custody of), one tracked
live descriptor identity, an untracked name, an integer constant, or anything
else. Only the first two are decided; the rest are `.other`
(`only_a_name_is_decided`). In particular a descriptor is never static storage
and never "no object" (`a_descriptor_is_never_static`): the constant `0` is
standard input, an open descriptor, so a constant is refused in every holder
(`a_descriptor_constant_is_undecided_in_every_holder`), where rule 12t's
pointer reading decides a null pointer constant outright. The program-lifetime
holder never holds a descriptor (`the_global_holder_never_holds_a_descriptor`).
Every decided actual is decided by `QCore.RetentionPath.decide` unchanged
(`a_descriptor_is_decided_by_the_pointer_table`), so its records obey the
pointer theorems: a release (`close`) of a held descriptor on a path refuses
(`closing_a_held_descriptor_is_refused`), a reset or destroy of the holder
first is safe (`closing_after_the_holder_ends_is_safe`), and a tracked holder
still holding at the exit refuses
(`a_tracked_holder_still_holding_a_descriptor_is_refused`).

## What this is not

That the gateway reads the actual as these classes say (a plain identifier,
the one-declaration formal reading, the tracked-identity lookup of a
descriptor bound by a kinded acquisition) is trust boundary 28, pinned by
`retention_descriptor.rs`'s unit tests and
`crates/qcore-c-gateway/tests/retention_descriptor.rs`. That the declared
retention is what the callee does (`SSL_set_fd`'s socket BIO keeps `fd` with
`BIO_NOCLOSE`) is constraint 4, a pinned declaration. A refused close is never
a defect claim: a closed descriptor left in a holder is a hazard only if the
holder uses it.
-/

namespace QCore.RetentionDescriptor

open QCore.RetentionPath

/-- A retained descriptor's actual, as route G classes it. -/
inductive Actual where
  | callerFormal (name : Nat)
  | tracked (site : Nat)
  | untracked
  | constant
  | other
  deriving DecidableEq, Repr

/-- `DescriptorActual::retained`: only the caller's descriptor and a tracked
one are decided. -/
def Actual.retained : Actual → Retained
  | .callerFormal n => .callerObject n
  | .tracked s => .tracked s
  | .untracked => .other
  | .constant => .other
  | .other => .other

/-- Rule 12t's table over a retained descriptor. -/
def decideActual (a : Actual) (h : Holder) : Decision :=
  QCore.RetentionPath.decide a.retained h

theorem a_descriptor_is_never_static (a : Actual) : a.retained ≠ .static := by
  cases a <;> simp [Actual.retained]

theorem only_a_name_is_decided (a : Actual) (h : Holder)
    (hd : decideActual a h ≠ .undecided) :
    (∃ n, a = .callerFormal n) ∨ (∃ s, a = .tracked s) := by
  cases a with
  | callerFormal n => exact Or.inl ⟨n, rfl⟩
  | tracked s => exact Or.inr ⟨s, rfl⟩
  | untracked => exact absurd rfl hd
  | constant => exact absurd rfl hd
  | other => exact absurd rfl hd

theorem a_descriptor_constant_is_undecided_in_every_holder (h : Holder) :
    decideActual .constant h = .undecided := rfl

theorem the_global_holder_never_holds_a_descriptor (a : Actual) :
    decideActual a .global = .undecided := by
  cases a <;> rfl

theorem a_foreign_holder_never_holds_a_descriptor (a : Actual) :
    decideActual a .foreign = .undecided := by
  cases a <;> rfl

/-- A descriptor outlives nothing outright except where the caller's own
descriptor meets a frame holder, which dies first. -/
theorem a_descriptor_outlives_only_a_frame_holder_of_the_caller (a : Actual) (h : Holder)
    (ho : decideActual a h = .outlives) : ∃ n l, a = .callerFormal n ∧ h = .frame l := by
  cases a <;> cases h <;> simp_all [decideActual, Actual.retained, QCore.RetentionPath.decide]

theorem a_descriptor_is_decided_by_the_pointer_table (a : Actual) (h : Holder) :
    decideActual a h = QCore.RetentionPath.decide a.retained h := rfl

/-- A tracked descriptor held by a frame holder, then closed, refuses. -/
theorem closing_a_held_descriptor_is_refused (s l : Nat) :
    replay [.retain (decideActual (.tracked s) (.frame l)), .release s] = false := by
  simp [replay, run, step, decideActual, Actual.retained, QCore.RetentionPath.decide, holds,
    HeldObject.identity]

/-- The same descriptor closed after its frame holder is destroyed (reset)
is safe. -/
theorem closing_after_the_holder_ends_is_safe (s l : Nat) :
    replay [.retain (decideActual (.tracked s) (.frame l)), .destroy (.frame l), .release s] =
      true := by
  simp [replay, run, step, decideActual, Actual.retained, QCore.RetentionPath.decide, holds,
    HeldObject.identity]

/-- A tracked holder (an `SSL` the body made) still holding the caller's
descriptor at the exit refuses: the holder may outlive the frame. -/
theorem a_tracked_holder_still_holding_a_descriptor_is_refused (n h : Nat) :
    replay [.retain (decideActual (.callerFormal n) (.tracked h))] = false := by
  simp [replay, run, step, decideActual, Actual.retained, QCore.RetentionPath.decide,
    outlivesFrame]

/-- Released first (`SSL_free` on the holder), the same record ends. -/
theorem releasing_the_holder_first_is_safe (n h : Nat) :
    replay [.retain (decideActual (.callerFormal n) (.tracked h)), .releaseHolder h] = true := by
  simp [replay, run, step, decideActual, Actual.retained, QCore.RetentionPath.decide]

/-! ## The vectors shared with `retention_descriptor.rs` -/

/-- The actual classes of `retention_descriptor.vectors.json`. -/
inductive AClass where
  | callerFormal | tracked | untracked | constant | other
  deriving DecidableEq, Repr

/-- The holder classes of `retention_descriptor.vectors.json`. -/
inductive Holding where
  | frame | tracked | global | foreign | path
  deriving DecidableEq, Repr

/-- The outcome labels of `retention_descriptor.vectors.json`. -/
inductive Outcome where
  | outlives | record | undecided
  deriving DecidableEq, Repr

def AClass.sample : AClass → Actual
  | .callerFormal => .callerFormal 0
  | .tracked => .tracked 1
  | .untracked => .untracked
  | .constant => .constant
  | .other => .other

def Holding.sample : Holding → Holder
  | .frame => .frame 0
  | .tracked => .tracked 2
  | .global => .global
  | .foreign => .foreign
  | .path => .path 0 0

def outcome : Decision → Outcome
  | .outlives => .outlives
  | .record .. => .record
  | .undecided => .undecided

/-- `retention_descriptor::decide_class`. -/
def decideClass (a : AClass) (h : Holding) : Outcome :=
  outcome (decideActual a.sample h.sample)

end QCore.RetentionDescriptor
