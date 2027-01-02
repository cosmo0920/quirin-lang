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

import QCore.PointerVaArgBoundary

/-! Audited Lean companion to card **CG26-POINTER-VA-ARG**:
pointer `va_arg` never-owned derived binding (admitted for null tests and
borrowed reads, refused for release, consume, custody store, struct-member
store, return, and escape — before and after a null test) and variadic
derived-summary withholding (callers of undeclared locally defined variadic
helpers stay fail-closed). -/

-- 1. Pointer va_arg admission.
#print axioms QCore.PointerVaArgBoundary.admitPointerVaArg_sound
#print axioms QCore.PointerVaArgBoundary.admitPointerVaArg_refuses_bad_protocol
#print axioms QCore.PointerVaArgBoundary.admitPointerVaArg_refuses_non_automatic
#print axioms QCore.PointerVaArgBoundary.admitPointerVaArg_refuses_non_object_pointer
#print axioms QCore.PointerVaArgBoundary.admitPointerVaArg_positive

-- 2. Never-owned use-position boundary.
#print axioms QCore.PointerVaArgBoundary.vaArg_admitted_nullTest
#print axioms QCore.PointerVaArgBoundary.vaArg_admitted_borrowedRead
#print axioms QCore.PointerVaArgBoundary.vaArg_admitted_borrowedRead_after_nullTest
#print axioms QCore.PointerVaArgBoundary.vaArg_refused_forbidden
#print axioms QCore.PointerVaArgBoundary.vaArg_after_nullTest_still_refused
#print axioms QCore.PointerVaArgBoundary.vaArg_never_applied_or_accused

-- 3. Variadic derived-summary withholding & end-to-end boundary.
#print axioms QCore.PointerVaArgBoundary.variadic_def_withholds_derived_summary
#print axioms QCore.PointerVaArgBoundary.derived_summary_never_synthesizes_variadic_tail
#print axioms QCore.PointerVaArgBoundary.caller_of_undeclared_variadic_helper_is_fail_closed
#print axioms QCore.PointerVaArgBoundary.explicit_borrowed_tail_admits_live_and_catches_freed
#print axioms QCore.PointerVaArgBoundary.end_to_end_pointer_va_arg_boundary
