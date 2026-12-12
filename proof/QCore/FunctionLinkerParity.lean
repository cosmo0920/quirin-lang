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

import QCore.VerdictSemigroup

/-!
# Function-linker parity gate (gateway rule 110)

The abstract rule implemented by `crates/qcore-audit/src/linker_parity.rs`
(`gate_from_row`, `refused_gate`), `crates/qcore-c-gateway/src/function_fragment.rs`
(`apply_gate`) and `crates/qcore-c-gateway/src/function_linker.rs` (unit floor
and slow-path relink join), over `QCore.VerdictSemigroup.V` (§L21.2).

## What is proved

* **Run-fold demotion (`applyRunFold`).** A `Safe` or `Pending` function
  relying on a member-invoking or result-state declaration whose run facts the
  linker does not read is demoted to `Unknown`, and no function is ever
  promoted (`run_fold_never_promotes`, `run_fold_demotes_sensitive_to_at_least_unknown`).
* **Row status to unit floor (`unitFloor`).** A non-verdict row status
  (`gateway_failure`, `data_only`, or any unrecognised status) becomes an
  `Unknown` unit floor, never a verdict (`non_verdict_row_is_unknown`). A
  `Safe` or `Pending` row with a run-fold demotion becomes `Unknown`
  (`demoted_safe_or_pending_unit_is_unknown`), and `unitFloor` never improves
  on a parsed verdict (`unit_floor_ge_row`).
* **Per-function gate (`flooredVerdict`, `exportsSummary`).** Every defined
  function's typed verdict is joined with its standard-row floor, and an
  unprojected function gets `Unknown` (`floored_ge_row`, `floored_ge_typed`,
  `unprojected_is_at_least_unknown`). A function whose floored verdict is not
  `Safe` exports no inferred summary (`non_safe_exports_no_summary`).
* **Slow-path relink (`relinkVerdict`).** Re-analysing from fragment tokens
  joins with the typed floor, so it never improves on the typed floor or on
  the standard per-unit row (`relink_never_promotes`, `relink_ge_row`).
* **Linked unit verdict (`linkedUnitVerdict`).** The unit's linked verdict is
  joined with its unit floor, so it is never better than the standard per-unit
  row (`linked_unit_ge_unit_gate`).

## What this is not

A model of the verdict-flooring and run-fold decisions, not an extraction of
the Stage-1 worker or linker orchestration (trust boundary 28). Single-source
decision vectors in
`crates/qcore-audit/tests/vectors/function_linker_parity.vectors.json` bind
each table to `linker_parity::gate_from_row` and `Verdict::join`.
-/

namespace QCore.FunctionLinkerParity

open QCore.VerdictSemigroup

/-- Status string on a published standard per-unit row. -/
inductive RowStatus where
  | verdict (v : V)
  | gatewayFailure
  | dataOnly
  | otherUnrecognized
  deriving DecidableEq, Repr

/-- Per-function floor from the published row: `listed v` when the row lists
    the function with verdict `v`, `unprojected` otherwise. -/
inductive RowFloor where
  | listed (v : V)
  | unprojected
  deriving DecidableEq, Repr

/-- `linker_parity::gate_from_row`: fail-closed run-fold demotion for a
    function relying on a member-invoking or result-state declaration. -/
def applyRunFold (status : V) (reliesOnSensitive : Bool) : V :=
  if reliesOnSensitive then
    match status with
    | .safe | .pending => .unknown
    | .unknown => .unknown
    | .provisionalUnsafe => .provisionalUnsafe
  else
    status

/-- `linker_parity::gate_from_row`: unit-level floor derived from the
    published row's status and whether any function was demoted by the run
    fold. (`Safe` corresponds to `unit = None`, the identity of `V.join`.) -/
def unitFloor (status : RowStatus) (anyDemoted : Bool) : V :=
  match status with
  | .verdict v =>
    if anyDemoted then
      match v with
      | .safe | .pending => .unknown
      | .unknown => .unknown
      | .provisionalUnsafe => .provisionalUnsafe
    else
      v
  | .gatewayFailure | .dataOnly | .otherUnrecognized => .unknown

/-- Effective floor for a defined function (`function_fragment::apply_gate`):
    an unprojected function defaults to `Unknown`. -/
def effectiveFloor : RowFloor → V
  | .listed v => v
  | .unprojected => .unknown

/-- `function_fragment::apply_gate`: join typed verdict with the row floor. -/
def flooredVerdict (typed : V) (floor : RowFloor) : V :=
  V.join typed (effectiveFloor floor)

/-- `function_fragment::apply_gate`: only a `Safe` floored function may
    export an inferred summary. -/
def exportsSummary (typed : V) (floor : RowFloor) (hadSummary : Bool) : Bool :=
  hadSummary && (flooredVerdict typed floor == .safe)

/-- `function_linker.rs`: slow-path token relink joins with the typed floor. -/
def relinkVerdict (relinked typedFloor : V) : V :=
  V.join relinked typedFloor

/-- `function_linker.rs`: unit verdict joins preprocessing error, unit gate,
    and all linked functions' verdicts. -/
def linkedUnitVerdict (preprocessingError : Bool) (gateVerdict functionsJoin : V) : V :=
  V.join (V.join (if preprocessingError then .unknown else .safe) gateVerdict) functionsJoin

/-! ## Run-fold theorems -/

theorem run_fold_never_promotes (status : V) (relies : Bool) :
    status.rank ≤ (applyRunFold status relies).rank := by
  cases status <;> cases relies <;> decide

theorem run_fold_demotes_sensitive_to_at_least_unknown (status : V) :
    V.unknown.rank ≤ (applyRunFold status true).rank := by
  cases status <;> decide

/-! ## Unit-floor theorems -/

theorem non_verdict_row_is_unknown (anyDemoted : Bool) :
    unitFloor .gatewayFailure anyDemoted = .unknown ∧
    unitFloor .dataOnly anyDemoted = .unknown ∧
    unitFloor .otherUnrecognized anyDemoted = .unknown := by
  cases anyDemoted <;> decide

theorem demoted_safe_or_pending_unit_is_unknown :
    unitFloor (.verdict .safe) true = .unknown ∧
    unitFloor (.verdict .pending) true = .unknown := by
  decide

theorem unit_floor_ge_row (v : V) (anyDemoted : Bool) :
    v.rank ≤ (unitFloor (.verdict v) anyDemoted).rank := by
  cases v <;> cases anyDemoted <;> decide

/-! ## Per-function gate and relink monotonicity theorems -/

theorem floored_ge_row (typed row : V) :
    row.rank ≤ (flooredVerdict typed (.listed row)).rank := by
  exact le_join_right typed row

theorem floored_ge_typed (typed : V) (floor : RowFloor) :
    typed.rank ≤ (flooredVerdict typed floor).rank := by
  exact le_join_left typed (effectiveFloor floor)

theorem unprojected_is_at_least_unknown (typed : V) :
    V.unknown.rank ≤ (flooredVerdict typed .unprojected).rank := by
  exact le_join_right typed .unknown

theorem non_safe_exports_no_summary (typed : V) (floor : RowFloor) (hadSummary : Bool)
    (h : flooredVerdict typed floor ≠ .safe) :
    exportsSummary typed floor hadSummary = false := by
  have hbeq : (flooredVerdict typed floor == .safe) = false := beq_false_of_ne h
  simp [exportsSummary, hbeq]

theorem relink_never_promotes (relinked typedFloor : V) :
    typedFloor.rank ≤ (relinkVerdict relinked typedFloor).rank := by
  exact le_join_right relinked typedFloor

theorem relink_ge_row (relinked typed row : V) :
    row.rank ≤ (relinkVerdict relinked (flooredVerdict typed (.listed row))).rank := by
  exact Nat.le_trans (floored_ge_row typed row) (relink_never_promotes relinked _)

theorem linked_unit_ge_unit_gate (prepErr : Bool) (gateVerdict funcsJoin : V) :
    gateVerdict.rank ≤ (linkedUnitVerdict prepErr gateVerdict funcsJoin).rank := by
  have h1 : gateVerdict.rank ≤ (V.join (if prepErr then .unknown else .safe) gateVerdict).rank :=
    le_join_right _ gateVerdict
  exact Nat.le_trans h1 (le_join_left _ funcsJoin)

end QCore.FunctionLinkerParity
