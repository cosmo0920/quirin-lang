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

import QCore.CleanupScopeExitsBoundary

/-! Audited companion to CG21-CLEANUP-SCOPE-EXITS (gateway rule 11o). -/
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_runs_on_every_scope_exit
#print axioms QCore.CleanupScopeExitsBoundary.non_cleanup_runs_no_implicit_call
#print axioms QCore.CleanupScopeExitsBoundary.decide_cleanup_always_refuses
#print axioms QCore.CleanupScopeExitsBoundary.decide_admitted_iff_not_cleanup
#print axioms QCore.CleanupScopeExitsBoundary.step_refused_sticky
#print axioms QCore.CleanupScopeExitsBoundary.run_refused_sticky
#print axioms QCore.CleanupScopeExitsBoundary.run_append
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_decl_refuses_fail_closed
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_decl_never_safe
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_fallthrough_refuses
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_early_return_refuses
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_loop_break_refuses
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_goto_refuses
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_nested_block_refuses
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_for_init_refuses
#print axioms QCore.CleanupScopeExitsBoundary.cleanup_scalar_refuses
#print axioms QCore.CleanupScopeExitsBoundary.explicit_release_fallthrough_is_safe
#print axioms QCore.CleanupScopeExitsBoundary.explicit_release_early_return_is_safe
#print axioms QCore.CleanupScopeExitsBoundary.explicit_release_loop_break_is_safe
#print axioms QCore.CleanupScopeExitsBoundary.explicit_release_goto_is_safe
#print axioms QCore.CleanupScopeExitsBoundary.explicit_release_nested_block_is_safe
#print axioms QCore.CleanupScopeExitsBoundary.non_cleanup_attr_explicit_release_is_safe
#print axioms QCore.CleanupScopeExitsBoundary.naive_ignoring_cleanup_would_certify_double_release_safe
