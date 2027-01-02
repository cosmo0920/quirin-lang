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

import QCore.CtxTlsTeardownPremise

/-! Audited Lean companion to card `CTX-C7-TLS-TEARDOWN-PREMISE`.

Proves fail-closed non-Safe refusal when owned resources are stored into
thread-local storage (`_Thread_local` / `__thread`) without a proven
`P-TLS-TEARDOWN` premise (including store-without-free, store-then-free
dangling publication, slot overwrite without freeing the previous value, and
freeing a value read from TLS), alongside positive controls for local scoped
acquire/release, custody-free TLS reads, and null TLS clears.
-/

#print axioms QCore.CtxTlsTeardownPremise.joinVerdict_eq_safe_iff
#print axioms QCore.CtxTlsTeardownPremise.step_preserves_non_safe
#print axioms QCore.CtxTlsTeardownPremise.runSteps_preserves_non_safe
#print axioms QCore.CtxTlsTeardownPremise.finalize_ne_safe_of_status
#print axioms QCore.CtxTlsTeardownPremise.finalize_ne_safe_of_live_owned
#print axioms QCore.CtxTlsTeardownPremise.finalize_ne_safe_of_tls_unproven
#print axioms QCore.CtxTlsTeardownPremise.store_owned_to_tls_without_premise_never_safe
#print axioms QCore.CtxTlsTeardownPremise.store_owned_to_tls_then_free_still_never_safe
#print axioms QCore.CtxTlsTeardownPremise.overwrite_tls_without_free_never_safe
#print axioms QCore.CtxTlsTeardownPremise.free_from_tls_read_without_premise_never_safe
#print axioms QCore.CtxTlsTeardownPremise.direct_local_alloc_free_certifies_safe
#print axioms QCore.CtxTlsTeardownPremise.custody_free_tls_read_certifies_safe
#print axioms QCore.CtxTlsTeardownPremise.null_store_to_tls_certifies_safe
