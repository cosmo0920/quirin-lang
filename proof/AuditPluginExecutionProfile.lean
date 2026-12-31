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

import QCore.PluginExecutionProfile

#print axioms QCore.PluginExecutionProfile.parseProfile_roundtrip
#print axioms QCore.PluginExecutionProfile.unknown_profile_refused
#print axioms QCore.PluginExecutionProfile.host_unenforceable_refused
#print axioms QCore.PluginExecutionProfile.resolved_is_host_supported
#print axioms QCore.PluginExecutionProfile.admitted_never_downgrades
#print axioms QCore.PluginExecutionProfile.admitted_downgrade_request_refused
#print axioms QCore.PluginExecutionProfile.admitted_forbids_confinement
#print axioms QCore.PluginExecutionProfile.confined_requires_valid_confinement
#print axioms QCore.PluginExecutionProfile.non_confining_forbids_confinement
