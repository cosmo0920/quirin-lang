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

import QCore.NativeHandleIdentity

-- Card CONF-LIFETIME-NATIVE-HANDLE-IDENTITY (R01): the generation an emitted
-- Buffer event names.
#print axioms QCore.NativeHandleIdentity.agreeing_handle_logs_the_same
#print axioms QCore.NativeHandleIdentity.object_log_is_kept
#print axioms QCore.NativeHandleIdentity.stale_handle_log_is_never_admitted
#print axioms QCore.NativeHandleIdentity.object_log_admits_a_stale_read
#print axioms QCore.NativeHandleIdentity.handle_log_refuses_that_read
