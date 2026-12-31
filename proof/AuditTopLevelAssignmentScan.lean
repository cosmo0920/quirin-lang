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

import QCore.TopLevelAssignmentScan

/-! Audited Lean companion to card W44-FIRST-EQUAL-IS-A-COMPARISON.

`Parser::classify_simple_base` previously set `assignment` to the first `=`
token in the statement, splitting comparisons such as `f(a, i == 0)` and
`(void) sizeof(x == y)` at `=` and handing the prefix to
`direct_assignment_destination`. The repaired scanner locates only the first
top-level simple `=`, skipping comparisons (`==`, `!=`, `<=`, `>=`), compound
assignments (`+=`, `-=`, ..., `<<=`, `>>=`), and tokens inside balanced
`(...)`, `[...]`, `{...}`.

* **Balanced-group exclusion** — `=` inside balanced `(...)`/`[...]`/`{...}`
  is never reported as a top-level assignment.
* **Comparison exclusion** — `==`, `!=`, `<=`, `>=` (and compound assignments)
  are never reported as top-level simple assignments.
* **Exact-index completeness** — a genuine top-level simple `=` (including
  `x = (a == b)` and `p->a = f(b == c)`) is found at its exact index.
* **Shift-assignment classification and non-vacuity** — concrete witnesses. -/

-- Balanced-group exclusion.
#print axioms QCore.TopLevelAssignmentScan.scanFrom_skip_balanced_paren
#print axioms QCore.TopLevelAssignmentScan.scanFrom_skip_balanced_brack
#print axioms QCore.TopLevelAssignmentScan.scanFrom_skip_balanced_brace
#print axioms QCore.TopLevelAssignmentScan.eq_inside_balanced_paren_never_reported
#print axioms QCore.TopLevelAssignmentScan.eq_inside_balanced_brack_never_reported
#print axioms QCore.TopLevelAssignmentScan.eq_inside_balanced_brace_never_reported
#print axioms QCore.TopLevelAssignmentScan.balanced_paren_returns_none
#print axioms QCore.TopLevelAssignmentScan.balanced_brack_returns_none
#print axioms QCore.TopLevelAssignmentScan.balanced_brace_returns_none

-- Comparison exclusion and general soundness.
#print axioms QCore.TopLevelAssignmentScan.comparison_eq_eq_never_reported
#print axioms QCore.TopLevelAssignmentScan.comparison_ne_never_reported
#print axioms QCore.TopLevelAssignmentScan.comparison_le_never_reported
#print axioms QCore.TopLevelAssignmentScan.comparison_ge_never_reported
#print axioms QCore.TopLevelAssignmentScan.compound_assign_never_reported
#print axioms QCore.TopLevelAssignmentScan.reported_index_is_simple_assignment

-- Exact-index completeness.
#print axioms QCore.TopLevelAssignmentScan.simple_assignment_found_at_exact_index

-- Shift-assignment classification and non-vacuity witnesses.
#print axioms QCore.TopLevelAssignmentScan.isAssignmentEqual_shift_left_assign
#print axioms QCore.TopLevelAssignmentScan.isAssignmentEqual_shift_right_assign
#print axioms QCore.TopLevelAssignmentScan.witness_call_eq_eq
#print axioms QCore.TopLevelAssignmentScan.witness_call_ne
#print axioms QCore.TopLevelAssignmentScan.witness_call_le
#print axioms QCore.TopLevelAssignmentScan.witness_call_ge
#print axioms QCore.TopLevelAssignmentScan.witness_sizeof_eq_eq
#print axioms QCore.TopLevelAssignmentScan.witness_assign_comparison
#print axioms QCore.TopLevelAssignmentScan.witness_arrow_assign_call_comparison
#print axioms QCore.TopLevelAssignmentScan.witness_compound_add_assign
#print axioms QCore.TopLevelAssignmentScan.witness_nested_assign_in_call
