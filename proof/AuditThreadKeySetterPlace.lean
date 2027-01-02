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

import QCore.ThreadKeySetterPlace

/-! Card **CG25-THREAD-KEY-SETTER-PLACE**: `pthread_setspecific(k, val)` on a
tracked automatic `pthread_key_t k`. Audited with `#print axioms` on every
theorem; zero `sorry`, zero project axioms. -/

#print axioms QCore.ThreadKeySetterPlace.certified_setter_null_or_static_is_identity
#print axioms QCore.ThreadKeySetterPlace.setter_after_delete_is_use_after_close
#print axioms QCore.ThreadKeySetterPlace.uncertified_setter_is_refused
#print axioms QCore.ThreadKeySetterPlace.uncertified_setter_is_never_safe
#print axioms QCore.ThreadKeySetterPlace.free_while_held_is_refused
#print axioms QCore.ThreadKeySetterPlace.delete_clears_holder_records
#print axioms QCore.ThreadKeySetterPlace.diagnostics_only_grow
#print axioms QCore.ThreadKeySetterPlace.run_keeps_diagnostics
#print axioms QCore.ThreadKeySetterPlace.a_run_without_refusal_used_only_certified_keys
#print axioms QCore.ThreadKeySetterPlace.safe_verdict_used_only_certified_keys
-- Witness programs.
#print axioms QCore.ThreadKeySetterPlace.create_set_null_delete_is_safe
#print axioms QCore.ThreadKeySetterPlace.create_set_formal_delete_is_safe
#print axioms QCore.ThreadKeySetterPlace.create_set_get_delete_is_safe
#print axioms QCore.ThreadKeySetterPlace.set_after_delete_is_not_safe
#print axioms QCore.ThreadKeySetterPlace.set_before_create_is_not_safe
#print axioms QCore.ThreadKeySetterPlace.set_before_test_is_not_safe
#print axioms QCore.ThreadKeySetterPlace.set_on_failure_edge_is_not_safe
#print axioms QCore.ThreadKeySetterPlace.set_owned_without_free_leaks
#print axioms QCore.ThreadKeySetterPlace.set_owned_free_while_held_is_refused
#print axioms QCore.ThreadKeySetterPlace.missing_delete_after_set_leaks
