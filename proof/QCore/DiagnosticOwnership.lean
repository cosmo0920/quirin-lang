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

/-!
# The §L21 route-code ownership table (card `CONF-DIAGNOSTIC-GOLDENS`)

`docs/QCORE_SPEC_r0_3.md` §L21's master pass-ownership table, restated as
data: each `Q` band (`lo`..`hi`, inclusive, as the number after `Q`) and the
one semantic pass that owns it. Diagnostics constraint 1 says a code belongs to
exactly one pass and is never reused by a second; `every_table_code_has_one_owner`
is that statement for this table. A code outside every band has no owner
(`owner?` is `none`), so a classifier that reads the table refuses it rather
than attributing it to a neighbouring pass.

The Rust binding is `compiler/tests/diagnostic_goldens.rs`: it parses the band
list below (between the `bands:start`/`bands:end` markers), the spec table and
the workspace's emission sites, and requires all three to name the same codes
with the same owners. That test also pins one diagnostic golden per source-
reachable code; this module states only the ownership, not the goldens.
-/

namespace QCore.DiagnosticOwnership

/-- The semantic passes that own `Q` route codes (§L21 table, column two). -/
inductive Pass where
  | nameResolution
  | index
  | ordinaryTypes
  | externCall
  | standardIo
  | uncheckedLinkage
  | pipe
  | nativeLibrary
  | composedStdIo
  | branch
  | composedTasks
  | standardBuffer
  | event
  | standardString
  | standardSocket
  | standardHttp
  | loop
  | usage
  | ownership
  | resourceFlow
  | cleanupLowering
  | typedErrors
  | errorRegion
  | driverInvocation
  | cEmission
  | concurrency
  | pluginVerification
  deriving DecidableEq, Repr

/-- One inclusive band of codes owned by one pass. -/
structure Band where
  pass : Pass
  lo : Nat
  hi : Nat
  deriving DecidableEq, Repr

-- bands:start
/-- The §L21 master table, one entry per band, in table order. -/
def bands : List Band :=
  [ ⟨.nameResolution, 0, 0⟩, ⟨.nameResolution, 10, 15⟩
  , ⟨.index, 1, 1⟩, ⟨.index, 16, 16⟩
  , ⟨.ordinaryTypes, 20, 21⟩
  , ⟨.externCall, 22, 27⟩
  , ⟨.standardIo, 28, 31⟩
  , ⟨.uncheckedLinkage, 32, 35⟩
  , ⟨.pipe, 36, 38⟩
  , ⟨.nativeLibrary, 39, 42⟩, ⟨.nativeLibrary, 47, 49⟩, ⟨.nativeLibrary, 63, 67⟩
  , ⟨.composedStdIo, 43, 43⟩
  , ⟨.branch, 44, 46⟩
  , ⟨.composedTasks, 50, 50⟩
  , ⟨.standardBuffer, 51, 57⟩
  , ⟨.event, 58, 62⟩, ⟨.event, 74, 74⟩
  , ⟨.standardString, 68, 73⟩, ⟨.standardString, 75, 79⟩
  , ⟨.standardSocket, 80, 89⟩
  , ⟨.standardHttp, 90, 96⟩
  , ⟨.loop, 97, 99⟩
  , ⟨.usage, 100, 100⟩
  , ⟨.ownership, 103, 103⟩
  , ⟨.resourceFlow, 200, 200⟩
  , ⟨.cleanupLowering, 202, 202⟩
  , ⟨.typedErrors, 300, 300⟩
  , ⟨.errorRegion, 302, 309⟩
  , ⟨.driverInvocation, 400, 401⟩, ⟨.driverInvocation, 403, 403⟩
  , ⟨.cEmission, 500, 500⟩
  , ⟨.concurrency, 600, 600⟩, ⟨.concurrency, 610, 627⟩, ⟨.concurrency, 630, 641⟩
  , ⟨.concurrency, 650, 667⟩, ⟨.concurrency, 670, 677⟩
  , ⟨.pluginVerification, 700, 703⟩ ]
-- bands:end

/-- Whether a band contains a code. -/
def Band.contains (band : Band) (code : Nat) : Bool :=
  band.lo ≤ code && code ≤ band.hi

/-- Every pass whose band contains `code`, one entry per containing band. -/
def owners (code : Nat) : List Pass :=
  (bands.filter (·.contains code)).map (·.pass)

/-- The owner of `code`: the pass of its band when exactly one band contains
it, and `none` otherwise — for a code outside the table and, fail-closed, for
a code two bands would claim. -/
def owner? (code : Nat) : Option Pass :=
  match owners code with
  | [pass] => some pass
  | _ => none

/-- Every code the table lists, band by band. -/
def tableCodes : List Nat :=
  bands.flatMap fun band => (List.range (band.hi + 1 - band.lo)).map (band.lo + ·)

-- Deciding the two table-wide statements unfolds all 167 codes.
set_option maxRecDepth 20000

/-- The table lists 167 codes. -/
theorem table_lists_167_codes : tableCodes.length = 167 := by decide

/-- Constraint 1: every listed code is contained in exactly one band, so no
code is owned by two passes (nor listed twice by one). -/
theorem every_table_code_has_one_owner :
    ∀ code ∈ tableCodes, (owners code).length = 1 := by decide

/-- Every band is well formed (`lo ≤ hi`). -/
theorem every_band_is_well_formed : ∀ band ∈ bands, band.lo ≤ band.hi := by decide

/-- Fail-closed: a code in no band has no owner. Revision 0.2's superseded
Libevent `Q712` and the unallocated `Q101`, `Q302`'s neighbour `Q301`, and the
first code past the table, `Q704`, are all unowned. -/
theorem unlisted_codes_have_no_owner :
    owner? 712 = none ∧ owner? 101 = none ∧ owner? 301 = none ∧
      owner? 704 = none ∧ owner? 402 = none := by decide

/-- The owners of the codes the card's sources name, as the table assigns
them: the generic presentation codes of four passes and the two halves of the
two-pass rows. -/
theorem sample_owners :
    owner? 500 = some .cEmission ∧ owner? 20 = some .ordinaryTypes ∧
      owner? 21 = some .ordinaryTypes ∧ owner? 100 = some .usage ∧
      owner? 103 = some .ownership ∧ owner? 202 = some .cleanupLowering ∧
      owner? 74 = some .event ∧ owner? 677 = some .concurrency := by decide

/-- A listed code has an owner, and that owner's band contains it. -/
theorem listed_code_owner_contains (code : Nat) (pass : Pass)
    (h : owner? code = some pass) :
    ∃ band ∈ bands, band.pass = pass ∧ band.contains code = true := by
  have hmem : pass ∈ owners code := by
    unfold owner? at h
    revert h
    cases owners code with
    | nil => intro h; cases h
    | cons p rest =>
      cases rest with
      | nil => intro h; cases h; exact List.mem_singleton_self _
      | cons q rest' => intro h; cases h
  unfold owners at hmem
  rcases List.mem_map.mp hmem with ⟨band, hband, hpass⟩
  rcases List.mem_filter.mp hband with ⟨hin, hcontains⟩
  exact ⟨band, hin, hpass, hcontains⟩

end QCore.DiagnosticOwnership
