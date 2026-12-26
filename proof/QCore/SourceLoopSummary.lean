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

import QCore.ResearchExtensions
import QCore.ScalarTypes

/-! Card CONF-14 (`CONF-SOURCE-LOOP-BOUNDS`, review row R06):
`source.loop-summary.v1`, the source route into the loop-summary vocabulary.

A source loop's bound decides its evidence (`qcore_core::source_loop_summary`):

* a check-time count establishes `exact count`, and only for
  `0 < count ≤ ceiling`;
* a parameter of an integer type establishes `atMost maximum`, the type's
  maximum. For `isize` and `usize` that is the recorded target's
  (`QCore.ScalarTypes.Width`, card `LOOP-SUMMARY-TARGET-WIDTH`), and with no
  recorded target such a parameter establishes nothing. A parameter that is not
  an integer establishes nothing.

The summary itself is `ResearchExtensions.summarizeBoundedLoop`, unedited, so
every theorem of that model applies to the source route through
`summarizeSource`. The model is the scalar flow projection; allocation identity
is the admitting route's ownership model and is not stated here. -/

namespace QCore.SourceLoopSummary

open QCore.ResearchExtensions
open QCore.ScalarTypes (Width signedRange unsignedRange)

/-- `source_loop_summary::MAX_EXACT_COUNT`. -/
def ceiling : Nat := 4096

/-- The class of a parameter's declared type, as the Rust decision reads it: a
fixed-width integer with its maximum, a type that is not an integer, or
`isize` (`signed = true`) / `usize` with the recorded target, if any. -/
inductive ParameterClass where
  | integer (maximum : Nat)
  | notInteger
  | targetWidth (signed : Bool) (target : Option Width)
  deriving DecidableEq, Repr

/-- The maximum of `isize` or `usize` at a recorded width. -/
def widthMaximum (signed : Bool) (width : Width) : Nat :=
  (if signed then signedRange width else unsignedRange width).2.toNat

/-- The greatest value a parameter can have, when the class determines one. -/
def ParameterClass.maximum : ParameterClass → Option Nat
  | .integer maximum => some maximum
  | .notInteger => none
  | .targetWidth signed target => target.map (widthMaximum signed)

/-- A bound as the admitting route read it. -/
inductive SourceBound where
  | count (value : Int)
  | parameter (cls : ParameterClass)
  deriving DecidableEq, Repr

/-- The evidence a bound establishes, or `none` when it establishes none. -/
def evidence : SourceBound → Option LoopCount
  | .count value =>
    if 0 < value ∧ value ≤ (ceiling : Int) then some (.exact value.toNat) else none
  | .parameter cls => cls.maximum.map .atMost

/-- The source route's summary: the bound's evidence, then the unedited model. -/
def summarizeSource (body : LoopBody) (bound : SourceBound) : Option LoopSummary :=
  (evidence bound).bind (summarizeBoundedLoop body)

/-- The decision as the vectors classify it. -/
inductive Decision where
  | exact
  | atMost (maximum : Nat)
  | refuseNegative
  | refuseZero
  | refuseTooLarge
  | refuseNotInteger
  | refuseTargetWidth
  deriving DecidableEq, Repr

def countDecision (value : Int) : Decision :=
  if value < 0 then .refuseNegative
  else if value = 0 then .refuseZero
  else if value ≤ (ceiling : Int) then .exact
  else .refuseTooLarge

def parameterDecision : ParameterClass → Decision
  | .integer maximum => .atMost maximum
  | .notInteger => .refuseNotInteger
  | .targetWidth _ none => .refuseTargetWidth
  | .targetWidth signed (some width) => .atMost (widthMaximum signed width)

/-- What the unedited model does with a source bound's evidence for a body of
net change `net`: summarized, or refused. -/
inductive SummaryOutcome where
  | summarized
  | refused
  deriving DecidableEq, Repr

def unitBody (net : Int) : LoopBody :=
  { net := net, peak := 1, total := 1, requiredEntry := 0 }

/-- The outcome table the vectors bind: a body of net change `net` under an
exact count (`exactKind = true`) or a maximum, both of `count`. -/
def summaryOutcome (exactKind : Bool) (count : Nat) (net : Int) : SummaryOutcome :=
  match summarizeBoundedLoop (unitBody net) (if exactKind then .exact count else .atMost count) with
  | some _ => .summarized
  | none => .refused

/-! The decision and its classification agree. -/

theorem countDecision_exact_iff (value : Int) :
    countDecision value = .exact ↔ 0 < value ∧ value ≤ (ceiling : Int) := by
  unfold countDecision
  constructor
  · intro h
    split at h
    · contradiction
    · split at h
      · contradiction
      · split at h
        · omega
        · contradiction
  · intro ⟨pos, le⟩
    have : ¬ value < 0 := by omega
    have : ¬ value = 0 := by omega
    simp [*]

theorem evidence_count_in_range {value : Int}
    (bounds : 0 < value ∧ value ≤ (ceiling : Int)) :
    evidence (.count value) = some (.exact value.toNat) := by
  simp [evidence, bounds]

theorem evidence_count_out_of_range {value : Int}
    (outside : ¬ (0 < value ∧ value ≤ (ceiling : Int))) :
    evidence (.count value) = none := by
  simp only [evidence]
  simp [outside]

theorem evidence_count_some_iff (value : Int) (n : Nat) :
    evidence (.count value) = some (.exact n) ↔
      0 < value ∧ value ≤ (ceiling : Int) ∧ n = value.toNat := by
  by_cases bounds : 0 < value ∧ value ≤ (ceiling : Int)
  · rw [evidence_count_in_range bounds]
    constructor
    · intro h
      cases h
      exact ⟨bounds.1, bounds.2, rfl⟩
    · intro ⟨_, _, eq⟩
      rw [eq]
  · rw [evidence_count_out_of_range bounds]
    constructor
    · intro h
      cases h
    · intro ⟨pos, le, _⟩
      exact absurd ⟨pos, le⟩ bounds

/-- The parameter table and the evidence agree on the number, at every class. -/
theorem parameterDecision_atMost_iff (cls : ParameterClass) (maximum : Nat) :
    parameterDecision cls = .atMost maximum ↔
      evidence (.parameter cls) = some (.atMost maximum) := by
  cases cls with
  | integer m => simp [parameterDecision, evidence, ParameterClass.maximum]
  | notInteger => simp [parameterDecision, evidence, ParameterClass.maximum]
  | targetWidth signed target =>
    cases target <;> simp [parameterDecision, evidence, ParameterClass.maximum]

/-- With a recorded target, an `isize`/`usize` parameter establishes that
target's maximum. -/
theorem recorded_target_establishes_its_maximum (signed : Bool) (width : Width) :
    evidence (.parameter (.targetWidth signed (some width))) =
      some (.atMost (widthMaximum signed width)) := rfl

/-- The recorded width matters: the 32-bit maximum is below the 64-bit one, so
a summary checked at 32 bits does not cover every 64-bit count. -/
theorem width_maxima_differ (signed : Bool) :
    widthMaximum signed .w32 < widthMaximum signed .w64 := by
  cases signed <;> decide

/-! The separation, stated for the source route. -/

/-- A check-time count never establishes a maximum. -/
theorem count_never_maximum (value : Int) (m : Nat) :
    evidence (.count value) ≠ some (.atMost m) := by
  by_cases bounds : 0 < value ∧ value ≤ (ceiling : Int)
  · rw [evidence_count_in_range bounds]
    simp
  · rw [evidence_count_out_of_range bounds]
    simp

/-- A parameter never establishes an exact count: an exact count is never
derived from a bound the checker does not know. -/
theorem parameter_never_exact (cls : ParameterClass) (n : Nat) :
    evidence (.parameter cls) ≠ some (.exact n) := by
  simp [evidence]

/-- Nothing a source bound establishes is `unbounded`. -/
theorem source_never_unbounded (bound : SourceBound) :
    evidence bound ≠ some .unbounded := by
  cases bound with
  | count value =>
    by_cases bounds : 0 < value ∧ value ≤ (ceiling : Int)
    · rw [evidence_count_in_range bounds]
      simp
    · rw [evidence_count_out_of_range bounds]
      simp
  | parameter cls => simp [evidence]

/-- Fail-closed: a parameter that is not an integer has no summary. -/
theorem nonInteger_parameter_refused (body : LoopBody) :
    summarizeSource body (.parameter .notInteger) = none := rfl

/-- Fail-closed: with no recorded target, an `isize`/`usize` parameter has no
summary, whatever the body. -/
theorem unrecorded_target_parameter_refused (body : LoopBody) (signed : Bool) :
    summarizeSource body (.parameter (.targetWidth signed none)) = none := rfl

/-- Fail-closed: a count outside `1 … ceiling` has no summary. -/
theorem count_outside_range_refused (body : LoopBody) (value : Int)
    (outside : ¬ (0 < value ∧ value ≤ (ceiling : Int))) :
    summarizeSource body (.count value) = none := by
  simp only [summarizeSource]
  rw [evidence_count_out_of_range outside]
  rfl

/-- An exact source loop keeps the body's net change times its count. -/
theorem source_exact_retains_net {body : LoopBody} {value : Int}
    {summary : LoopSummary}
    (accepted : summarizeSource body (.count value) = some summary) :
    summary.net = value * body.net := by
  simp only [summarizeSource] at accepted
  by_cases bounds : 0 < value ∧ value ≤ (ceiling : Int)
  · rw [evidence_count_in_range bounds] at accepted
    simp only [Option.bind_some, exact_count_retains_exact_net, Option.some.injEq] at accepted
    subst summary
    have : (Int.ofNat value.toNat) = value := Int.toNat_of_nonneg (by omega)
    simp only [summarizeLoop, this]
  · rw [evidence_count_out_of_range bounds] at accepted
    cases accepted

/-- The R06 refusal, from source: a parameter-bounded loop whose body changes
the live count is refused at every positive maximum. -/
theorem source_nonzero_net_maximum_refused (body : LoopBody) (maximum : Nat)
    (nonzero : body.net ≠ 0) :
    summarizeSource body (.parameter (.integer (maximum + 1))) = none := by
  simp only [summarizeSource, evidence, ParameterClass.maximum, Option.map_some,
    Option.bind_some]
  exact positive_maximum_nonzero_net_rejected body maximum nonzero

/-- The same refusal for `isize`/`usize`, with or without a recorded target. -/
theorem target_width_nonzero_net_refused (body : LoopBody) (signed : Bool)
    (target : Option Width) (nonzero : body.net ≠ 0) :
    summarizeSource body (.parameter (.targetWidth signed target)) = none := by
  cases target with
  | none => rfl
  | some width =>
    have positive : 0 < widthMaximum signed width := by
      cases signed <;> cases width <;> decide
    have split : widthMaximum signed width = widthMaximum signed width - 1 + 1 := by omega
    simp only [summarizeSource, evidence, ParameterClass.maximum, Option.map_some,
      Option.bind_some]
    rw [split]
    exact positive_maximum_nonzero_net_rejected body _ nonzero

/-- Every admitted parameter-bounded loop has zero net change. -/
theorem source_maximum_has_zero_net {body : LoopBody} {cls : ParameterClass}
    {summary : LoopSummary}
    (accepted : summarizeSource body (.parameter cls) = some summary) :
    summary.net = 0 := by
  cases known : cls.maximum with
  | none => simp [summarizeSource, evidence, known] at accepted
  | some maximum =>
    simp only [summarizeSource, evidence, known, Option.map_some, Option.bind_some] at accepted
    exact accepted_maximum_has_zero_net accepted

/-- Every count a parameter-bounded loop can actually run is covered by its
admitted summary's total. -/
theorem source_maximum_covers_every_count {body : LoopBody} {cls : ParameterClass}
    {maximum actual : Nat} {summary : LoopSummary}
    (accepted : summarizeSource body (.parameter cls) = some summary)
    (known : cls.maximum = some maximum)
    (within : actual ≤ maximum) :
    actual * body.total ≤ summary.total := by
  simp only [summarizeSource, evidence, known, Option.map_some, Option.bind_some] at accepted
  exact maximum_total_covers_early_exit accepted within

/-- The separation on one body: a nonzero-net body is summarized under an
exact count and refused under a maximum of the same number. -/
theorem same_body_exact_admitted_maximum_refused (body : LoopBody) (n : Nat)
    (nonzero : body.net ≠ 0) (inRange : n + 1 ≤ ceiling) :
    summarizeSource body (.count ((n + 1 : Nat) : Int)) =
        some (summarizeLoop body (n + 1)) ∧
      summarizeSource body (.parameter (.integer (n + 1))) = none := by
  refine ⟨?_, source_nonzero_net_maximum_refused body n nonzero⟩
  have bounds : 0 < ((n + 1 : Nat) : Int) ∧ ((n + 1 : Nat) : Int) ≤ (ceiling : Int) :=
    ⟨by omega, by exact_mod_cast inRange⟩
  simp only [summarizeSource]
  rw [evidence_count_in_range bounds]
  simp only [Option.bind_some, Int.toNat_natCast]
  rfl

end QCore.SourceLoopSummary
