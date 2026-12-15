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

/-! Card **FQ-40** (`CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED`): what a
checkpointed two-phase `current` run publishes.

A model of `checkpoint_run::two_phases` and `Staged::publish` in
`crates/qcore-audit/src/checkpoint_run.rs`. Each phase composes its outputs
into staging directories; a phase whose custody and bounds tables are both
empty is the run, otherwise phase one's composition is discarded and phase two
runs under phase one's tables. Only the accepted phase's composition is moved
to the published paths, and an error in either phase publishes nothing.

Before the card, phase one composed straight into the published paths, so a
phase-two error left phase one's report in place: a report in which callers of
a refuted declaration are not held and may read `Safe`
(`phase_one_published_on_error` exhibits it in the earlier model). The
theorems state the repaired route fails closed: a run never publishes a
composition from before its last phase, and a failing phase publishes nothing.

Binding to Rust: the unit tests `a_failing_second_phase_publishes_no_report`,
`a_succeeding_second_phase_publishes_its_own_report`,
`a_single_phase_publishes_and_a_failing_one_does_not` and
`a_leftover_staging_directory_is_replaced` drive `two_phases` with real
staging directories, and `tests/checkpoint_cli.rs` checks a published second
phase byte for byte against the whole run. The correspondence is maintained by
review (constraint 28). -/

namespace QCore.CheckpointPublication

/-- One composed phase: its composition and whether its tables (custody or
bounds) are not empty, so a second phase is due. -/
structure Phase (Pub : Type) where
  composed : Pub
  refutes : Bool

variable {E Pub : Type}

/-- The repaired route: phase one, then phase two under its tables when it
refutes; `.ok` names the one composition published. -/
def route (first second : Except E (Phase Pub)) : Except E Pub :=
  match first with
  | .error e => .error e
  | .ok p =>
    if p.refutes then
      match second with
      | .error e => .error e
      | .ok q => .ok q.composed
    else .ok p.composed

/-- What reaches the published paths. -/
def published : Except E Pub → Option Pub
  | .ok p => some p
  | .error _ => none

/-- The earlier route: phase one published as soon as it was composed, so
on a phase-two error its composition stayed at the published path. -/
def earlierPublished (first second : Except E (Phase Pub)) : Option Pub :=
  match first with
  | .error _ => none
  | .ok p =>
    if p.refutes then
      match second with
      | .error _ => some p.composed
      | .ok q => some q.composed
    else some p.composed

/-- The defect the card repairs: a refuting phase one and a failing phase two
left phase one's composition published. -/
theorem phase_one_published_on_error (p : Phase Pub) (e : E) (h : p.refutes = true) :
    earlierPublished (.ok p) (.error e) = some p.composed := by
  simp [earlierPublished, h]

/-- A failing phase one publishes nothing. -/
theorem a_failing_first_phase_publishes_nothing (e : E) (second : Except E (Phase Pub)) :
    published (route (.error e) second) = none := by
  simp [route, published]

/-- A failing phase two publishes nothing, whatever phase one composed. -/
theorem a_failing_second_phase_publishes_nothing (p : Phase Pub) (e : E)
    (h : p.refutes = true) :
    published (route (.ok p) (.error e)) = none := by
  simp [route, published, h]

/-- A phase one with a due second phase is never what is published: the
publication is phase two's composition, or nothing. -/
theorem a_refuting_first_phase_publishes_the_second (p : Phase Pub)
    (second : Except E (Phase Pub)) (h : p.refutes = true) :
    published (route (.ok p) second) = (match second with
      | .ok q => some q.composed
      | .error _ => none) := by
  cases second <;> simp [route, published, h]

/-- A phase one that refutes nothing is the run, and is published. -/
theorem a_quiet_first_phase_is_published (p : Phase Pub)
    (second : Except E (Phase Pub)) (h : p.refutes = false) :
    published (route (.ok p) second) = some p.composed := by
  simp [route, published, h]

/-- Whatever is published is the last phase's composition: phase one's only
when it refutes nothing, otherwise phase two's. -/
theorem the_published_composition_is_the_last_phases
    (first second : Except E (Phase Pub)) (r : Pub)
    (h : published (route first second) = some r) :
    (∃ p, first = .ok p ∧ p.refutes = false ∧ r = p.composed) ∨
    (∃ p q, first = .ok p ∧ p.refutes = true ∧ second = .ok q ∧ r = q.composed) := by
  cases first with
  | error e => simp [route, published] at h
  | ok p =>
    cases hp : p.refutes with
    | false =>
      left
      simp [route, published, hp] at h
      exact ⟨p, rfl, hp, h.symm⟩
    | true =>
      right
      cases second with
      | error e => simp [route, published, hp] at h
      | ok q =>
        simp [route, published, hp] at h
        exact ⟨p, q, rfl, hp, rfl, h.symm⟩

end QCore.CheckpointPublication
