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

import QCore.NullMemberStableCensus

/-! Audited companion to `NULL-MEMBER-STABLE-CENSUS` (gateway rules 14x–14z). -/

-- Registry & exact (tag, field) admission.
#print axioms QCore.NullMemberStableCensus.mergeDecl_held_left_is_held
#print axioms QCore.NullMemberStableCensus.mergeDecl_held_right_is_held
#print axioms QCore.NullMemberStableCensus.undeclared_member_not_in_force
#print axioms QCore.NullMemberStableCensus.held_member_not_in_force
#print axioms QCore.NullMemberStableCensus.different_tag_not_admitted
#print axioms QCore.NullMemberStableCensus.different_field_not_admitted

-- Path-key eligibility & call persistence.
#print axioms QCore.NullMemberStableCensus.non_persistable_key_never_persists
#print axioms QCore.NullMemberStableCensus.undeclared_member_never_persists_across_call
#print axioms QCore.NullMemberStableCensus.held_member_never_persists_across_call

-- Fail-closed verdict soundness across premises, stores, and mutation.
#print axioms QCore.NullMemberStableCensus.undeclared_member_never_safe
#print axioms QCore.NullMemberStableCensus.held_member_never_safe
#print axioms QCore.NullMemberStableCensus.unheld_premise_failure_never_safe
#print axioms QCore.NullMemberStableCensus.exit_or_unproved_store_withdraws_and_never_safe
#print axioms QCore.NullMemberStableCensus.whole_object_write_withdraws_and_never_safe
#print axioms QCore.NullMemberStableCensus.direct_mutation_before_deref_never_safe
#print axioms QCore.NullMemberStableCensus.safe_implies_declared_unheld_premises_and_no_failed_stores

-- Concrete census witness (`rkb_rk` vs undeclared candidates).
#print axioms QCore.NullMemberStableCensus.rkb_rk_only_census_rejects_all_undeclared_candidates
