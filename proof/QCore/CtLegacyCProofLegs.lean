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

import QCore.PublicationCustody
import QCore.LegacyCAnalyzer

/-!
# CTP-5 — Legacy-C gateway proof legs (`CT40`, `CT43`, `CT45`)

Route (b) binding: binds each legacy-C twin's published gateway verdict and
ordered diagnostic inventory to the Lean theorem about the **gateway refusal
rule** that withdraws certification for the case's construct:

* `CT40`: `QCore.PublicationCustody` — storing a tracked identity into a
  file-scope object (`g_published = p`) is refused and withdraws certification
  (`unresolved` / `Unknown`), in both the released (`case.c`) and unreleased
  (`no_release.c`) directions.
* `CT43`: `QCore.LegacyCAnalyzer` — calling an uncontracted registration API
  (`q_register(on_complete, p)`) lowers to `.unsupported` and never certifies
  (`indeterminate` / `Unknown`).
* `CT45`: `QCore.LegacyCAnalyzer` — calling an uncontracted external destructor
  (`q_destroy(p)`) lowers to `.unsupported` and never certifies
  (`indeterminate` / `Unknown`), whereas supplying a declared access contract
  premise (`destructor_contract.qv`) admits the same bytes as `Safe`.

**Scope boundary (constraint 28):** these theorems are about the gateway's
fail-closed refusal rules in the abstract Lean models, bound to each case's own
verdict and diagnostic inventory from `analyze_unrestricted_c11`. They are
**never** a whole-program proof of the C translation unit, and faithful C
token/type extraction and Lean-model-to-Rust correspondence remain review
premises.
-/

namespace QCore.CtLegacyCProofLegs

open QCore.PublicationCustody
open QCore.LegacyCAnalyzer

def DIGEST_SEED : Nat := 1469598103934665603
def DIGEST_MUL : Nat := 1000003
def DIGEST_MOD : Nat := 2 ^ 64

def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * DIGEST_MUL + x + 1) % DIGEST_MOD) DIGEST_SEED

def verdictCode : QCore.LegacyCAnalyzer.Verdict → Nat
  | .safe => 0
  | .defect => 1
  | .indeterminate => 2

def pubVerdictCode : QCore.PublicationCustody.Verdict → Nat
  | .safe => 0
  | .violation => 1
  | .unresolved => 2

def pubDecisionCode : QCore.PublicationCustody.Decision → Nat
  | .notDecided => 0
  | .publication => 1

-- ---------------------------------------------------------------------------
-- CT40 — Publication of owned pointer into file-scope _Atomic object
-- ---------------------------------------------------------------------------

def ct40Decision : QCore.PublicationCustody.Decision :=
  classify (publishedName 1) noCallerSites 1 (.alias (bound 0))

def ct40Verdict : QCore.PublicationCustody.Verdict :=
  refuseVerdict true

/-- Model digest: [unit_verdict=unknown(2), subject=unknown(2), unsupported=1,
    unknown_alias=1, safety_violation=0, publication_decision=1]. -/
def ct40GatewayModel : List Nat :=
  [ pubVerdictCode ct40Verdict
  , pubVerdictCode (publish .safe ct40Decision)
  , 1
  , 1
  , 0
  , pubDecisionCode ct40Decision
  ]

theorem ct40_publication_is_refused :
    ct40Decision = .publication := by decide

theorem ct40_refusal_withdraws_certificate :
    publish .safe ct40Decision = .unresolved := by decide

theorem ct40_both_release_directions_unresolved (released : Bool) :
    refuseVerdict released = .unresolved :=
  a_publication_is_never_a_validated_violation released

theorem ct40_no_publication_control_is_safe :
    analyze [.acquire 0, .release 0] = .safe :=
  acquired_then_released_is_safe 0

theorem ct40_verdict_digest : mixNats ct40GatewayModel = 17638150617029616420 := by decide

-- ---------------------------------------------------------------------------
-- CT43 — Uncontracted callback registration API (q_register)
-- ---------------------------------------------------------------------------

def ct43OnCompleteVerdict : QCore.LegacyCAnalyzer.Verdict :=
  analyze [.acquire 0, .release 0]

def ct43SubjectVerdict : QCore.LegacyCAnalyzer.Verdict :=
  analyze [.unsupported]

/-- Model digest: [unit_verdict=unknown(2), on_complete=safe(0),
    subject=unknown(2), unsupported=1, unknown_alias=0, safety_violation=0]. -/
def ct43GatewayModel : List Nat :=
  [ verdictCode ct43SubjectVerdict
  , verdictCode ct43OnCompleteVerdict
  , verdictCode ct43SubjectVerdict
  , 1
  , 0
  , 0
  ]

theorem ct43_uncontracted_registration_is_indeterminate :
    ct43SubjectVerdict = .indeterminate := by decide

theorem ct43_registration_never_certifies (state : AbstractState) :
    LegacyCAnalyzer.classify (transfer state .unsupported) ≠ .safe :=
  unsupported_is_never_safe state

theorem ct43_direct_call_control_is_safe :
    ct43OnCompleteVerdict = .safe :=
  acquired_then_released_is_safe 0

theorem ct43_verdict_digest : mixNats ct43GatewayModel = 9077267280136374620 := by decide

-- ---------------------------------------------------------------------------
-- CT45 — Unknown external destructor (q_destroy) without access contract
-- ---------------------------------------------------------------------------

def ct45SubjectVerdict : QCore.LegacyCAnalyzer.Verdict :=
  analyze [.unsupported]

def ct45ContractedControlVerdict : QCore.LegacyCAnalyzer.Verdict :=
  analyze [.noop]

/-- Model digest: [unit_verdict=unknown(2), subject=unknown(2), unsupported=1,
    unknown_alias=0, safety_violation=0, contracted_control_safe=1]. -/
def ct45GatewayModel : List Nat :=
  [ verdictCode ct45SubjectVerdict
  , verdictCode ct45SubjectVerdict
  , 1
  , 0
  , 0
  , if ct45ContractedControlVerdict == .safe then 1 else 0
  ]

theorem ct45_uncontracted_destructor_is_indeterminate :
    ct45SubjectVerdict = .indeterminate := by decide

theorem ct45_uncontracted_destructor_never_certifies (state : AbstractState) :
    LegacyCAnalyzer.classify (transfer state .unsupported) ≠ .safe :=
  unsupported_is_never_safe state

theorem ct45_contracted_destructor_control_is_safe :
    ct45ContractedControlVerdict = .safe ∧ analyze [.acquire 0, .release 0] = .safe :=
  ⟨by decide, acquired_then_released_is_safe 0⟩

theorem ct45_verdict_digest : mixNats ct45GatewayModel = 17638149617023616411 := by decide

end QCore.CtLegacyCProofLegs
