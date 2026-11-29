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

import QCore.LibcCallbackPremise

/-! Card **LIBC-CALLBACK-DECLARATIONS** (gateway rule 10j amended; rule 13u's
reading at `bsearch`, `qsort`, `pthread_once` and `call_once`). Audited: the
callback-actual premise is discharged only by a directly named actual whose
contract in force is the identity, at a declared callee; every other actual
refuses and the refusal names its class; `sigaction` is never discharged;
`bsearch`'s result is interior of `base` and nullable, and a use is admitted
only NULL-checked while `base` is live; the shared vectors. The Rust is
`tests/cg22_callback_registry/libc_callbacks.rs` (`SITE_VECTORS`,
`INTERIOR_VECTORS`) over the production declarations (trust boundary 28). -/

#print axioms QCore.LibcCallbackPremise.discharged_only_by_a_proved_actual
#print axioms QCore.LibcCallbackPremise.a_proved_actual_discharges_every_declared_callee
#print axioms QCore.LibcCallbackPremise.an_undischarged_call_is_refused
#print axioms QCore.LibcCallbackPremise.refusal_names_the_actual_class
#print axioms QCore.LibcCallbackPremise.sigaction_is_never_discharged
#print axioms QCore.LibcCallbackPremise.bsearch_result_is_interior_of_base
#print axioms QCore.LibcCallbackPremise.an_interior_use_is_safe_iff_checked_and_live
#print axioms QCore.LibcCallbackPremise.a_use_after_the_base_release_is_refused
#print axioms QCore.LibcCallbackPremise.site_vectors_hold
#print axioms QCore.LibcCallbackPremise.interior_vectors_hold
