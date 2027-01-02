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

import QCore.NullResultBodyUnproved

/-! Audited Lean companion to card `NULL-RESULT-BODY-UNPROVED`.

Proves fail-closed `returns_non_null` body inference: only bodies with at least
one pointer return exit where every exit is provably non-null infer
`returns_non_null = true`; bodies returning `NULL` on any branch or returning
an unproved formal/external pointer stay nullable/unproved (`returns_non_null =
false`), keep unguarded callers non-`Safe`, and keep declared `nonnull_result()`
assumptions unvalidated (or withdrawn on a `NULL` exit).
-/

#print axioms QCore.NullResultBodyUnproved.inferReturnsNonNull_eq_true_iff
#print axioms QCore.NullResultBodyUnproved.empty_exits_never_infer_non_null
#print axioms QCore.NullResultBodyUnproved.null_exit_prevents_returns_non_null
#print axioms QCore.NullResultBodyUnproved.null_exit_sets_returns_null_on_a_path
#print axioms QCore.NullResultBodyUnproved.unproved_exit_prevents_returns_non_null
#print axioms QCore.NullResultBodyUnproved.unproved_formal_body_stays_unvalidated
#print axioms QCore.NullResultBodyUnproved.declared_result_over_unproved_bodies_stays_declared_assumption
#print axioms QCore.NullResultBodyUnproved.declared_result_with_null_exit_is_withdrawn
#print axioms QCore.NullResultBodyUnproved.unguarded_caller_of_unproved_helper_never_safe
#print axioms QCore.NullResultBodyUnproved.unguarded_caller_of_nullable_branch_helper_never_safe
#print axioms QCore.NullResultBodyUnproved.unguarded_caller_of_formal_return_helper_never_safe
#print axioms QCore.NullResultBodyUnproved.unguarded_caller_of_external_return_helper_never_safe
#print axioms QCore.NullResultBodyUnproved.all_non_null_exits_infer_non_null_and_certify_safe
#print axioms QCore.NullResultBodyUnproved.explicit_null_guard_in_caller_certifies_safe
