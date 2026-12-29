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

import QCore.SourceTaskFailures

/-! Card TASK-TRACE-ABORTED-JOIN: vector-module entry point for
`QCore.SourceTaskFailures.lowerJoinCase` (backend join failures under
`JoinScript`), following `QCore.SourceTaskSharing`'s convention. -/

namespace QCore.SourceTaskAbortedJoin

-- The names the generated vector module looks up here.
export QCore.SourceTaskFailures (JoinCase JoinDecision lowerJoinCase)

end QCore.SourceTaskAbortedJoin
