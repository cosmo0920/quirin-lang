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
# Subcommand host-report scope preservation (`QCore.SubcommandHostReportScope`)

Abstract model of `SUBCOMMAND-HOST-REPORT-SCOPE`
(`crates/qcore-audit/src/subcommand_plugins.rs`):

* **Coverage and compatibility classification** (`classifyHostScope`): bound to
  Rust `classify_host_report_scope` by
  `crates/qcore-audit/tests/vectors/subcommand_host_report_scope.vectors.json`.
  Any scope/profile/revision/coverage mismatch fails closed to
  `failClosedUnknown`; an unnamed partial/subset host report also fails closed
  to `failClosedUnknown`; a named partial/subset host report yields
  `partialScoped` (the aggregate names its partial scope); a whole compatible
  host report yields `wholeCompatible`.
* **Aggregate and row monotonicity**: applying host-report scope never lowers a
  verdict (`Safe < Pending < Unknown < Unsafe`), and an aggregate reaches `safe`
  only when compatible and either whole or explicitly naming its partial scope.
-/

namespace QCore.SubcommandHostReportScope

/-- Four-value verdict lattice `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

def Verdict.join (a b : Verdict) : Verdict :=
  if a.rank ≥ b.rank then a else b

/-- Unit coverage classification of `--audit-report`
(Rust `CoverageEvidence`). -/
inductive CoverageEvidence where
  | whole
  | partialNamed
  | partialUnnamed
  deriving DecidableEq, Repr

/-- Whether the host report's scope/profile/revision/coverage is compatible
across report, sibling invocation, checkpoints, and joined claims
(Rust `ScopeCompatibility`). -/
inductive ScopeCompatibility where
  | compatible
  | mismatched
  deriving DecidableEq, Repr

/-- Resulting scope decision for the subcommand join
(Rust `HostScopeClass`). -/
inductive HostScopeClass where
  | wholeCompatible
  | partialScoped
  | failClosedUnknown
  deriving DecidableEq, Repr

/-- Pure scope classification decision (Rust `classify_host_report_scope`). -/
def classifyHostScope (cov : CoverageEvidence) (compat : ScopeCompatibility) : HostScopeClass :=
  match compat, cov with
  | .mismatched, _ => .failClosedUnknown
  | .compatible, .whole => .wholeCompatible
  | .compatible, .partialNamed => .partialScoped
  | .compatible, .partialUnnamed => .failClosedUnknown

/-- Apply scope classification to the subcommand aggregate verdict. -/
def applyHostScopeAggregate (agg : Verdict) (cls : HostScopeClass) : Verdict :=
  match cls with
  | .wholeCompatible | .partialScoped => agg
  | .failClosedUnknown => Verdict.join agg .unknown

/-- Apply scope compatibility to an individual host unit row verdict. -/
def applyHostScopeRow (host : Verdict) (compat : ScopeCompatibility) : Verdict :=
  match compat with
  | .compatible => host
  | .mismatched => Verdict.join host .unknown

/-- Whether the aggregate record explicitly names a partial/subset scope. -/
def aggregateNamesPartialScope (cls : HostScopeClass) : Bool :=
  cls == .partialScoped

theorem mismatch_always_fail_closed (cov : CoverageEvidence) :
    classifyHostScope cov .mismatched = .failClosedUnknown := by
  cases cov <;> rfl

theorem partial_unnamed_never_safe (agg : Verdict) (compat : ScopeCompatibility) :
    applyHostScopeAggregate agg (classifyHostScope .partialUnnamed compat) ≠ .safe := by
  cases agg <;> cases compat <;> decide

theorem mismatched_aggregate_never_safe (agg : Verdict) (cov : CoverageEvidence) :
    applyHostScopeAggregate agg (classifyHostScope cov .mismatched) ≠ .safe := by
  cases agg <;> cases cov <;> decide

theorem mismatched_host_row_never_safe (host : Verdict) :
    applyHostScopeRow host .mismatched ≠ .safe := by
  cases host <;> decide

/-- End-to-end invariant: an aggregate over a host report reaches `safe` only
when the underlying aggregate is `safe`, scopes are compatible, and coverage is
either whole or a named partial scope explicitly carried by the aggregate. -/
theorem safe_aggregate_requires_compatible_and_whole_or_named_partial
    (agg : Verdict) (cov : CoverageEvidence) (compat : ScopeCompatibility)
    (h : applyHostScopeAggregate agg (classifyHostScope cov compat) = .safe) :
    agg = .safe ∧ compat = .compatible ∧
      (cov = .whole ∨
        (cov = .partialNamed ∧ aggregateNamesPartialScope (classifyHostScope cov compat) = true)) := by
  cases agg <;> cases cov <;> cases compat <;> revert h <;> decide

theorem whole_compatible_preserves_aggregate (agg : Verdict) :
    applyHostScopeAggregate agg (classifyHostScope .whole .compatible) = agg := by
  cases agg <;> rfl

theorem partial_named_preserves_and_names_scope (agg : Verdict) :
    applyHostScopeAggregate agg (classifyHostScope .partialNamed .compatible) = agg ∧
    aggregateNamesPartialScope (classifyHostScope .partialNamed .compatible) = true := by
  cases agg <;> decide

theorem scope_aggregate_monotonic (agg : Verdict) (cls : HostScopeClass) :
    (applyHostScopeAggregate agg cls).rank ≥ agg.rank := by
  cases agg <;> cases cls <;> decide

theorem scope_row_monotonic (host : Verdict) (compat : ScopeCompatibility) :
    (applyHostScopeRow host compat).rank ≥ host.rank := by
  cases host <;> cases compat <;> decide

end QCore.SubcommandHostReportScope
