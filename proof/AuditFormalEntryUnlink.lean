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

import QCore.FormalEntryUnlink

/-! Audited Lean companion to card **W45-FORMAL-ENTRY-UNLINK**:
rule 10d refuses `mk_list_del` of a formal's own object whose container is
unnamed (U1), withholds the destructor's summary fail-closed, and avoids
synthesizing a plain `Released` summary that would falsely accuse a publishing
caller of `ReleaseAfterEscape`. -/

-- U1 container-naming requirement.
#print axioms QCore.FormalEntryUnlink.foreign_unlink_requires_named_admitted_container
#print axioms QCore.FormalEntryUnlink.foreign_unlink_admitted_has_named_outliving_container
#print axioms QCore.FormalEntryUnlink.formal_own_object_has_no_named_container
#print axioms QCore.FormalEntryUnlink.formal_own_object_not_admitted_for_foreign_unlink
#print axioms QCore.FormalEntryUnlink.formal_container_of_not_admitted_for_foreign_unlink
#print axioms QCore.FormalEntryUnlink.formal_alias_not_admitted_for_foreign_unlink

-- Fail-closed destructor refusal & positive controls.
#print axioms QCore.FormalEntryUnlink.formal_entry_destructor_refuses_fail_closed
#print axioms QCore.FormalEntryUnlink.formal_container_of_destructor_refuses_fail_closed
#print axioms QCore.FormalEntryUnlink.formal_alias_destructor_refuses_fail_closed
#print axioms QCore.FormalEntryUnlink.local_container_destructor_refuses_fail_closed
#print axioms QCore.FormalEntryUnlink.named_formal_container_destructor_is_safe
#print axioms QCore.FormalEntryUnlink.self_published_destructor_is_safe

-- Summary withholding & ReleaseAfterEscape soundness conflict.
#print axioms QCore.FormalEntryUnlink.formal_entry_never_synthesizes_plain_released
#print axioms QCore.FormalEntryUnlink.plain_released_summary_falsely_accuses_publishing_caller
#print axioms QCore.FormalEntryUnlink.plain_released_conflicts_with_operational_unlink_then_release
#print axioms QCore.FormalEntryUnlink.withheld_summary_keeps_publishing_caller_fail_closed
#print axioms QCore.FormalEntryUnlink.withheld_summary_never_certifies_safe_nor_falsely_accuses
