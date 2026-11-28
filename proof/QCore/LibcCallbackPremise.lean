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

import QCore.CallbackContracts

/-!
# The callback-actual premise of the libc callees (card LIBC-CALLBACK-DECLARATIONS)

Gateway rule 10j as amended: a libc callee that invokes a borrowed `fnptr`
parameter during the call (`bsearch`, `qsort`, `pthread_once`, `call_once`)
is declared with one `resource_callback_invoked` clause, which is a premise
on the actual: every candidate's own contract is the identity on the
caller's state (rule 13u, `QCore.CallbackContracts.decide`). The premise is
discharged at a call site only by a directly named function whose contract
in force (its validated W4 summary, or a declaration) proves it; an indirect
pointer is an open set, a function with no contract in force is missing,
and a function with any custody effect is effectful, and each refuses.
`sigaction` installs a handler the kernel keeps and runs asynchronously: no
clause states that, so it stays undeclared and every call refuses.

* `discharged_only_by_a_proved_actual`, `a_proved_actual_discharges_every_declared_callee`:
  the premise is discharged exactly by a proved actual at a declared callee.
* `an_undischarged_call_is_refused`: every other actual refuses, naming the
  premise's failed part (`refusal_names_the_actual_class`).
* `sigaction_is_never_discharged`: the asynchronous registration is refused.
* `bsearch_result_is_interior_of_base`, `an_interior_use_is_safe_iff_checked_and_live`:
  `bsearch`'s result is `resource_return_interior(base, nullable)`; a use is
  admitted only after a NULL check and while `base` is live, so a use after
  `base`'s release, or an unchecked one, is never `Safe`.

`siteVectors` and `interiorVectors` are `SITE_VECTORS` and
`INTERIOR_VECTORS` of `crates/qcore-c-gateway/tests/cg22_callback_registry/libc_callbacks.rs`,
which runs each vector's fixture through route G over the production
declarations (trust boundary 28: faithful extraction).
-/

namespace QCore.LibcCallbackPremise

open QCore.CallbackContracts

/-- The libc callees the card reads. -/
inductive Callee where
  | bsearch
  | qsort
  | pthreadOnce
  | callOnce
  | sigaction
  deriving DecidableEq, Repr

/-- Whether the callee is declared with a synchronous invocation of a borrowed
`fnptr` parameter. `sigaction`'s handler is a member of `*act`, kept by the
kernel past the call: undeclared. -/
def declared : Callee → Bool
  | .sigaction => false
  | _ => true

/-- The callback actual at the call site. -/
inductive Actual where
  /-- A directly named function whose contract in force is the identity. -/
  | provedIdentity
  /-- A directly named function whose contract releases, keeps or otherwise
  moves custody. -/
  | effectful
  /-- A directly named function with no contract in force (external, or its
  body not validated). -/
  | uncontracted
  /-- An indirect function pointer: a formal, a member read, a cast. -/
  | indirect
  deriving DecidableEq, Repr

/-- Rule 11p's resolution of the actual, as `decide` reads it: (open?, the
candidates' classes). -/
def resolution : Actual → Bool × List CandidateClass
  | .provedIdentity => (false, [.identity])
  | .effectful => (false, [.effectful])
  | .uncontracted => (false, [.missing])
  | .indirect => (true, [])

/-- The outcome at one call site. -/
inductive Outcome where
  | discharged
  | undeclared
  | undecided
  | uncontracted
  | effectful
  deriving DecidableEq, Repr

/-- The refusal that names the actual's class. -/
def refusal : Actual → Outcome
  | .provedIdentity => .effectful
  | .effectful => .effectful
  | .uncontracted => .uncontracted
  | .indirect => .undecided

/-- A call site of `c` with callback actual `a`. -/
def callSite (c : Callee) (a : Actual) : Outcome :=
  if declared c then
    match CallbackContracts.decide (resolution a).1 (resolution a).2 false with
    | .identity => .discharged
    | _ => refusal a
  else .undeclared

/-- **The premise is discharged only by a proved actual at a declared callee.** -/
theorem discharged_only_by_a_proved_actual (c : Callee) (a : Actual)
    (h : callSite c a = .discharged) : declared c = true ∧ a = .provedIdentity := by
  cases c <;> cases a <;> simp_all [callSite, declared, resolution, CallbackContracts.decide, refusal]

/-- A proved actual discharges every declared callee's premise. -/
theorem a_proved_actual_discharges_every_declared_callee (c : Callee)
    (h : declared c = true) : callSite c .provedIdentity = .discharged := by
  cases c <;> simp_all [callSite, declared, resolution, CallbackContracts.decide]

/-- **An undischarged call is refused**: every other actual. -/
theorem an_undischarged_call_is_refused (c : Callee) (a : Actual)
    (h : a ≠ .provedIdentity) : callSite c a ≠ .discharged := by
  intro hd
  exact h (discharged_only_by_a_proved_actual c a hd).2

/-- At a declared callee the refusal names the actual's class. -/
theorem refusal_names_the_actual_class (c : Callee) (a : Actual)
    (hc : declared c = true) (h : a ≠ .provedIdentity) : callSite c a = refusal a := by
  cases c <;> cases a <;> simp_all [callSite, declared, resolution, CallbackContracts.decide, refusal]

/-- `sigaction` is never discharged, whatever its handler. -/
theorem sigaction_is_never_discharged (a : Actual) : callSite .sigaction a = .undeclared := by
  simp [callSite, declared]

/-! ## `bsearch`'s interior result -/

/-- A declared result mode: none, or interior of parameter `p` (nullable?). -/
inductive ResultMode where
  | none
  | interior (p : Nat) (nullable : Bool)
  deriving DecidableEq, Repr

/-- The declared result of each callee (`bsearch`'s `base` is parameter 1). -/
def resultMode : Callee → ResultMode
  | .bsearch => .interior 1 true
  | _ => .none

/-- `bsearch`'s result lives in `base` and may be NULL; never `none`. -/
theorem bsearch_result_is_interior_of_base :
    resultMode .bsearch = .interior 1 true ∧ resultMode .bsearch ≠ .none := by
  simp [resultMode]

/-- A dereference of a result: admitted for an interior result only after a
NULL check (when nullable) and while its base is live. -/
def useAdmitted : ResultMode → (checked baseLive : Bool) → Bool
  | .none, _, _ => true
  | .interior _ nullable, checked, baseLive => (!nullable || checked) && baseLive

/-- A use of `bsearch`'s result is admitted iff it is NULL-checked and `base`
is live. -/
theorem an_interior_use_is_safe_iff_checked_and_live (checked baseLive : Bool) :
    useAdmitted (resultMode .bsearch) checked baseLive = (checked && baseLive) := by
  simp [useAdmitted, resultMode]

/-- A use after `base`'s release is never admitted. -/
theorem a_use_after_the_base_release_is_refused (checked : Bool) :
    useAdmitted (resultMode .bsearch) checked false = false := by
  simp [useAdmitted, resultMode]

/-! ## Vectors -/

def Outcome.kind : Outcome → Nat
  | .discharged => 0
  | .undeclared => 1
  | .undecided => 2
  | .uncontracted => 3
  | .effectful => 4

/-- `SITE_VECTORS`: (callee, actual, outcome kind). -/
def siteVectors : List (Callee × Actual × Nat) := [
  (.qsort, .provedIdentity, 0),
  (.qsort, .effectful, 4),
  (.qsort, .indirect, 2),
  (.qsort, .uncontracted, 3),
  (.bsearch, .provedIdentity, 0),
  (.bsearch, .effectful, 4),
  (.bsearch, .indirect, 2),
  (.bsearch, .uncontracted, 3),
  (.pthreadOnce, .provedIdentity, 0),
  (.pthreadOnce, .indirect, 2),
  (.pthreadOnce, .uncontracted, 3),
  (.callOnce, .provedIdentity, 0),
  (.callOnce, .indirect, 2),
  (.callOnce, .uncontracted, 3),
  (.sigaction, .provedIdentity, 1)
]

theorem site_vectors_hold :
    siteVectors.all (fun (c, a, k) => (callSite c a).kind == k) = true := by
  decide

/-- `INTERIOR_VECTORS`: (checked, base live, admitted). -/
def interiorVectors : List (Bool × Bool × Bool) := [
  (true, true, true),
  (false, true, false),
  (true, false, false)
]

theorem interior_vectors_hold :
    interiorVectors.all (fun (c, l, s) => useAdmitted (resultMode .bsearch) c l == s) = true := by
  decide

end QCore.LibcCallbackPremise
