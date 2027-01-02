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

import QCore.RefcountReferenceResultBodyShapes

/-! Audited Lean companion to card `REFCOUNT-REFERENCE-RESULT-BODY-SHAPES`.

Proves fail-closed withdrawal/refusal for reference-returning lookup and
creator body shapes that rule 13d cannot validate (missing keep on member
read, conditional keep of member read, list-walk kept at `break`, uncontracted
inner lookup before keep, conditional keep missing on one non-null exit,
formal-or-fresh mixed returns, bare allocation return, `goto`, given-away or
address-taken locals, undeclared lookups) versus positive admission for
validated keep-and-return wrappers, delegated lookups, and direct-creator
shapes.
-/

#print axioms QCore.RefcountReferenceResultBodyShapes.undeclared_never_publishes_validated_standing
#print axioms QCore.RefcountReferenceResultBodyShapes.undeclared_caller_never_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.member_read_no_keep_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.member_read_no_keep_never_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.conditional_keep_member_read_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.conditional_keep_member_read_never_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.list_walk_break_keep_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.list_walk_break_keep_never_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.uncontracted_lookup_local_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.uncontracted_lookup_before_keep_never_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.conditional_keep_missing_one_exit_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.conditional_keep_missing_one_exit_never_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.formal_or_fresh_mixed_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.formal_or_fresh_mixed_never_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.bare_allocation_return_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.goto_cleanup_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.given_away_before_return_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.address_taken_local_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.nonnull_keep_returning_null_withdrawn
#print axioms QCore.RefcountReferenceResultBodyShapes.validated_keep_and_return_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.validated_delegated_reference_local_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.validated_direct_creator_safe
#print axioms QCore.RefcountReferenceResultBodyShapes.validated_body_never_returns_formal
#print axioms QCore.RefcountReferenceResultBodyShapes.safe_requires_declared_validated_and_clean_body
#print axioms QCore.RefcountReferenceResultBodyShapes.verdict_join_unknown_never_safe_left
#print axioms QCore.RefcountReferenceResultBodyShapes.verdict_join_unknown_never_safe_right
