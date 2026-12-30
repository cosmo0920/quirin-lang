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

import QCore.CustodyFreeCopy
import QCore.Vectors.CustodyFreeCopyVectors

/-! Audited companion to AG2-UNRESOLVED-ALIAS (gateway rule 62). -/

#print axioms QCore.CustodyFreeCopy.a_copy_is_admitted_exactly_on_a_read
#print axioms QCore.CustodyFreeCopy.a_custody_use_of_a_copy_withholds
#print axioms QCore.CustodyFreeCopy.a_write_to_the_formal_withholds
#print axioms QCore.CustodyFreeCopy.no_premise_no_reading
#print axioms QCore.CustodyFreeCopy.the_copy_changes_no_obligation
#print axioms QCore.CustodyFreeCopy.the_copy_denotes_what_the_source_denotes
#print axioms QCore.CustodyFreeCopy.every_binding_decision_agrees
#print axioms QCore.CustodyFreeCopy.no_other_binding_changes
#print axioms QCore.CustodyFreeCopy.the_admitted_copy_reports_nothing
#print axioms QCore.CustodyFreeCopy.the_withheld_answer_is_unchanged
#print axioms QCore.CustodyFreeCopy.withheld_keeps_the_report
#print axioms QCore.CustodyFreeCopy.a_bound_source_keeps_the_old_answer
#print axioms QCore.CustodyFreeCopy.a_release_of_the_copy_refuses
#print axioms QCore.CustodyFreeCopy.handing_the_copy_out_escapes_nothing
#print axioms QCore.CustodyFreeCopy.step_keeps_other_bindings
#print axioms QCore.CustodyFreeCopy.a_never_written_name_stays_unbound
#print axioms QCore.CustodyFreeCopy.paren_preserves_use
#print axioms QCore.CustodyFreeCopy.parens_preserve_use
#print axioms QCore.CustodyFreeCopy.parens_preserve_decide
#print axioms QCore.CustodyFreeCopy.parens_preserve_admits
#print axioms QCore.CustodyFreeCopy.parens_preserve_alias
#print axioms QCore.CustodyFreeCopy.grouped_custody_use_of_a_copy_withholds
#print axioms QCore.CustodyFreeCopy.pointer_formal_never_admitted
#print axioms QCore.CustodyFreeCopy.shadowed_scalar_formal_never_admitted
#print axioms QCore.CustodyFreeCopy.custody_bearing_scalar_formal_never_admitted
#print axioms QCore.CustodyFreeCopy.address_taken_scalar_formal_never_admitted
#print axioms QCore.CustodyFreeCopy.scalar_formal_alias_preserves_obligations
#print axioms QCore.CustodyFreeCopy.scalar_formal_alias_preserves_all_bindings
#print axioms QCore.CustodyFreeCopy.scalar_formal_alias_reports_nothing
#print axioms QCore.CustodyFreeCopy.bound_scalar_formal_keeps_old_answer
#print axioms QCore.CustodyFreeCopy.bound_source_into_scalar_formal_keeps_old_answer
#print axioms QCore.CustodyFreeCopy.withheld_scalar_formal_keeps_report
#print axioms QCore.CustodyFreeCopy.scalar_formal_release_still_refuses

#print axioms QCore.Vectors.CustodyFreeCopyVectors.decision_vectors_hold
