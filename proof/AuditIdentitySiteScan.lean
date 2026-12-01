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

import QCore.IdentitySiteScan

/-! Card **C-IDENTITY-SITES-AFTER-UNBALANCED-BODY**: the pin scanner's walk
over a file (contract spec §C06.2, reviewed site identities).

**Every site is visited.** When no jump passes over a top-level position, the
walk records exactly the top-level wanted positions, in order; and the sites
of a name are the same whatever else is wanted.

**The jump to the end loses sites.** The pre-card walk, which resumed after a
run-to-end body at the end of the file, records only the first site of a file
with a later one; the card's walk, resuming inside the body, records both.

The Rust boundary (`crates/qcore-audit/src/c_identity.rs` `scan_sites`) is
pinned by its unit tests `a_later_site_after_an_unbalanced_body_is_still_recorded`
and `a_later_site_after_an_unclosed_parameter_list_is_still_recorded`. -/

#print axioms QCore.IdentitySiteScan.the_walk_records_every_site
#print axioms QCore.IdentitySiteScan.a_names_sites_do_not_depend_on_the_other_names
#print axioms QCore.IdentitySiteScan.jumping_to_the_end_loses_a_later_site
#print axioms QCore.IdentitySiteScan.resuming_inside_the_body_keeps_the_later_site
