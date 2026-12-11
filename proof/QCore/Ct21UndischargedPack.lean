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

import QCore.ErrorRegion

/-! CT21 case-bound proof leg (card `CTP-4`, route (b) — sequential error-region
cleanup-pack linearity binding).

CT21's scenario is "Quant opening discards positive access permission", expected
"Reject". In `CT21/case.qr`:
- `error region R` acquires resource `1` (`qcore_acquire(1, true, Failure)`)
  and raises `Failure` (`qcore_check(false, Failure)`), sealing a `CleanupPack`
  carrying live duty `[1]`;
- `catch (Failure) quant open R as pack { }` opens the pack into a linear
  `CleanupCapability.opened pack` and exits with `0` discharges — refusing at
  `Q305` because an opened capability cannot be discarded unconsumed. -/
namespace QCore.Ct21UndischargedPack

open QCore.ErrorRegion

def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003
def digestMod : Nat := 2 ^ 64

def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * digestMul + x + 1) % digestMod) digestSeed

def mixCt21 (frame : RegionFrame) (error : ErrorName) (discharges : Nat) : Nat :=
  mixNats [frame.region, mixNats frame.baseline, mixNats frame.acquisitionLog,
    frame.creditRemainder, error, discharges]

/-- Apply `n` sequential `discharge` steps to an opened capability. -/
def runDischarges : Nat → CleanupCapability → Option CleanupCapability
  | 0, cap => some cap
  | n + 1, cap =>
      match discharge cap with
      | none => none
      | some res => runDischarges n res.capability

/-- Open the sealed pack for `requested` and execute `discharges` discharges. -/
def evalCatchHandler (requested : RegionName) (pack : CleanupPack) (discharges : Nat) :
    Option CleanupCapability :=
  match quantOpen requested pack with
  | none => none
  | some cap => runDischarges discharges cap

/-- A handler exit is admitted only when the linear capability was consumed. -/
def handlerAdmitted : Option CleanupCapability → Bool
  | some .consumed => true
  | _ => false

/-- General linearity theorem: opening a pack for its own region with zero
discharges leaves the capability unconsumed and refuses handler exit. -/
theorem opening_without_discharge_is_refused (pack : CleanupPack) :
    handlerAdmitted (evalCatchHandler pack.region pack 0) = false := by
  simp [evalCatchHandler, quant_open_matching_region, runDischarges, handlerAdmitted]

/-- General positive control: opening a pack for its own region and discharging
exactly once consumes the capability and admits handler exit. -/
theorem opening_with_one_discharge_is_admitted (pack : CleanupPack) :
    handlerAdmitted (evalCatchHandler pack.region pack 1) = true := by
  simp [evalCatchHandler, quant_open_matching_region, runDischarges, discharge, handlerAdmitted]

/-- General double-discharge refusal: discharging twice fails at the second
discharge because `cleanup_capability_consumed_exactly_once` leaves `.consumed`. -/
theorem double_discharge_is_refused (pack : CleanupPack) :
    evalCatchHandler pack.region pack 2 = none := by
  simp [evalCatchHandler, quant_open_matching_region, runDischarges, discharge]

def ct21Region : RegionName := 0
def ct21Error : ErrorName := 0

def ct21Frame : RegionFrame :=
  { region := ct21Region, baseline := [], acquisitionLog := [1], creditRemainder := 0 }

def ct21Pack : CleanupPack := sealPack ct21Error ct21Frame

/-- Transcription pin cross-checked by `compiler/tests/proof_leg_digests.rs`. -/
theorem ct21_pack_digest : mixCt21 ct21Frame ct21Error 0 = 12403944666365507155 := by decide

/-- CT21's sealed pack carries live resource `1`, so catching without opening
is refused (`unopened.qr` control, `Q306`). -/
theorem ct21_cannot_catch_without_open : ¬ CatchWithoutOpen ct21Pack := by
  exact live_obligations_cannot_be_abandoned ct21Pack (by decide)

/-- CT21's artifact opens `R` as `pack` and performs 0 discharges, so handler
exit is refused (`Q305`). -/
theorem ct21_undischarged_opening_is_refused :
    handlerAdmitted (evalCatchHandler ct21Region ct21Pack 0) = false := by
  exact opening_without_discharge_is_refused ct21Pack

/-- Control (`discharged.qr`): adding one `discharge pack;` consumes the pack
and admits handler exit. -/
theorem ct21_discharged_control_is_admitted :
    handlerAdmitted (evalCatchHandler ct21Region ct21Pack 1) = true := by
  exact opening_with_one_discharge_is_admitted ct21Pack

/-- Control: discharging twice is refused (`none`). -/
theorem ct21_double_discharge_control_is_refused :
    evalCatchHandler ct21Region ct21Pack 2 = none := by
  exact double_discharge_is_refused ct21Pack

end QCore.Ct21UndischargedPack
