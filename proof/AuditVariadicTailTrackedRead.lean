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

import QCore.VariadicTailTrackedRead

/-! Card **W44-TAIL-NAME-ACTUALS**: audited theorems for reading a plain-name
tracked pointer actual in a declared variadic tail position.

Audits four properties:
1. **Ownership preservation**: a live tracked identity in a declared borrowed
   tail stays live (never released or escaped), so omitting the later release
   still reports `leak` and releasing after the call discharges `safe`.
2. **Liveness checking**: a released tracked identity is never admitted or
   `safe` — accusing `UseAfterClose` for non-heap resources and refusing
   released heap borrows fail-closed.
3. **Fail-closed refusal**: uncontracted / data-only tails and unknown states
   always refuse fail-closed, bridging to `QCore.VariadicTailActuals.read`.
4. **Non-vacuity**: concrete witnesses for `cb_debug_chunk_complete` (`safe`),
   missing release (`leak`), released stream (`unsafeUseAfterClose`), and
   non-borrowed tails (`unknown`). -/

-- Ownership preservation and leak soundness.
#print axioms QCore.VariadicTailTrackedRead.live_borrowed_tail_read_preserves_live
#print axioms QCore.VariadicTailTrackedRead.live_borrowed_tail_read_does_not_suppress_leak
#print axioms QCore.VariadicTailTrackedRead.live_borrowed_tail_read_then_release_discharges

-- Liveness checking and fail-closed refusals.
#print axioms QCore.VariadicTailTrackedRead.released_nonheap_borrowed_tail_accuses_use_after_close
#print axioms QCore.VariadicTailTrackedRead.released_heap_borrowed_tail_is_refused
#print axioms QCore.VariadicTailTrackedRead.released_identity_never_admitted
#print axioms QCore.VariadicTailTrackedRead.released_identity_never_safe
#print axioms QCore.VariadicTailTrackedRead.non_borrowed_tail_refuses_fail_closed
#print axioms QCore.VariadicTailTrackedRead.unknown_state_always_refuses_fail_closed
#print axioms QCore.VariadicTailTrackedRead.admitted_only_when_borrowed_tail_and_live

-- Bridge to `QCore.VariadicTailActuals`.
#print axioms QCore.VariadicTailTrackedRead.pointer_name_tail_reading_bridge

-- Non-vacuity witnesses.
#print axioms QCore.VariadicTailTrackedRead.witness_cb_debug_chunk_complete_safe
#print axioms QCore.VariadicTailTrackedRead.witness_tail_read_without_free_leaks
#print axioms QCore.VariadicTailTrackedRead.witness_released_stream_use_after_close
#print axioms QCore.VariadicTailTrackedRead.witness_uncontracted_and_data_only_refuse
