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

import QCore.AdmittedIsolation

/-!
Lean 4 parity model for card `W45-PLUGIN-EXECUTION-PROFILE`:
configurable `execution_profile` (and optional confinement policy) selection on
inline and repository checker bindings, with fail-closed refusal on unknown
profiles, host-unenforceable profiles, invalid confinement blocks, and any
attempt to downgrade an admitted external release below `linux-admitted-v1` or
grant it custom filesystem access.
-/
namespace QCore.PluginExecutionProfile
open ProcessQuotaPlan

/-- Canonical wire spelling of each supported host execution profile. -/
def profileName : Profile → String
  | .unenforcedLegacy => "unenforced-legacy"
  | .linuxRlimit => "linux-rlimit-v1"
  | .linuxConfined => "linux-confined-v1"
  | .linuxAdmitted => "linux-admitted-v1"

/-- Fail-closed parser for `execution_profile` strings on checker bindings. -/
def parseProfile (raw : String) : Option Profile :=
  if raw = "unenforced-legacy" then some .unenforcedLegacy
  else if raw = "linux-rlimit-v1" then some .linuxRlimit
  else if raw = "linux-confined-v1" then some .linuxConfined
  else if raw = "linux-admitted-v1" then some .linuxAdmitted
  else none

/-- Host enforcement capabilities observed before spawning a checker process. -/
structure HostCapabilities where
  linux : Bool
  linuxX86_64 : Bool
  rlimitsSupported : Bool
  landlockSupported : Bool
  usernsSupported : Bool
  landlockABI : Nat
  seccompSupported : Bool

/-- Whether `host` can enforce `profile` without silent downgrade. -/
def hostSupports (host : HostCapabilities) : Profile → Bool
  | .unenforcedLegacy => true
  | .linuxRlimit => host.linux && host.rlimitsSupported
  | .linuxConfined =>
      host.linux && host.rlimitsSupported && host.landlockSupported && host.usernsSupported
  | .linuxAdmitted =>
      host.linuxX86_64 && host.rlimitsSupported && host.landlockSupported &&
      decide (host.landlockABI ≥ 3) && host.seccompSupported

/-- Whether a confinement declaration is valid for `profile`. -/
def confinementCompatible (hasConfinement confinementValid : Bool) : Profile → Bool
  | .unenforcedLegacy => !hasConfinement
  | .linuxRlimit => !hasConfinement
  | .linuxConfined => hasConfinement && confinementValid
  | .linuxAdmitted => !hasConfinement

/--
Fail-closed profile resolution for a checker binding:
- Admitted external releases are pinned to `.linuxAdmitted`, refuse any custom
  confinement grants, refuse any unknown or downgraded profile name, and refuse
  if the host cannot enforce `.linuxAdmitted`.
- Non-admitted (inline or repository) bindings may select any known profile (or
  inherit `fallback` when omitted), subject to confinement compatibility and
  host enforceability.
-/
def resolveBinding
    (requested : Option String)
    (hasConfinement confinementValid : Bool)
    (fallback : Profile)
    (isAdmitted : Bool)
    (host : HostCapabilities) : Option Profile :=
  if isAdmitted then
    if hasConfinement then none
    else
      match requested with
      | none =>
          if hostSupports host .linuxAdmitted then some .linuxAdmitted else none
      | some raw =>
          match parseProfile raw with
          | some .linuxAdmitted =>
              if hostSupports host .linuxAdmitted then some .linuxAdmitted else none
          | _ => none
  else
    let selected? : Option Profile :=
      match requested with
      | none => some fallback
      | some raw => parseProfile raw
    match selected? with
    | none => none
    | some p =>
        if confinementCompatible hasConfinement confinementValid p && hostSupports host p then
          some p
        else
          none

theorem parseProfile_roundtrip (p : Profile) :
    parseProfile (profileName p) = some p := by
  cases p <;> decide

theorem unknown_profile_refused
    (raw : String) (hasConfinement confinementValid : Bool)
    (fallback : Profile) (isAdmitted : Bool) (host : HostCapabilities)
    (hUnknown : parseProfile raw = none) :
    resolveBinding (some raw) hasConfinement confinementValid fallback isAdmitted host = none := by
  unfold resolveBinding
  cases isAdmitted
  · simp [hUnknown]
  · cases hasConfinement <;> simp [hUnknown]

theorem host_unenforceable_refused
    (requested : Option String) (hasConfinement confinementValid : Bool)
    (fallback : Profile) (isAdmitted : Bool) (host : HostCapabilities) (p : Profile)
    (hUnsup : hostSupports host p = false) :
    resolveBinding requested hasConfinement confinementValid fallback isAdmitted host ≠ some p := by
  intro hEq
  unfold resolveBinding at hEq
  cases isAdmitted
  · simp only [Bool.false_eq_true, ↓reduceIte] at hEq
    cases hSel : (match requested with | none => some fallback | some raw => parseProfile raw) with
    | none => simp [hSel] at hEq
    | some q =>
        simp only [hSel] at hEq
        split at hEq
        · rename_i hCond
          have hqp : q = p := Option.some.inj hEq
          subst hqp
          simp [hUnsup] at hCond
        · contradiction
  · simp only [↓reduceIte] at hEq
    cases hasConfinement
    · simp only [Bool.false_eq_true, ↓reduceIte] at hEq
      cases requested with
      | none =>
          simp only at hEq
          split at hEq
          · rename_i hSup
            have hp : Profile.linuxAdmitted = p := Option.some.inj hEq
            subst hp
            rw [hUnsup] at hSup
            contradiction
          · contradiction
      | some raw =>
          cases hParse : parseProfile raw with
          | none => simp [hParse] at hEq
          | some q =>
              cases q <;> simp [hParse] at hEq
              obtain ⟨hSup, hp⟩ := hEq
              subst hp
              rw [hUnsup] at hSup
              contradiction
    · simp at hEq

theorem resolved_is_host_supported
    (requested : Option String) (hasConfinement confinementValid : Bool)
    (fallback : Profile) (isAdmitted : Bool) (host : HostCapabilities) (p : Profile)
    (hRes : resolveBinding requested hasConfinement confinementValid fallback isAdmitted host = some p) :
    hostSupports host p = true := by
  cases hSup : hostSupports host p with
  | true => rfl
  | false =>
      exact False.elim (host_unenforceable_refused requested hasConfinement confinementValid
        fallback isAdmitted host p hSup hRes)

theorem admitted_never_downgrades
    (requested : Option String) (hasConfinement confinementValid : Bool)
    (fallback : Profile) (host : HostCapabilities) (p : Profile)
    (hRes : resolveBinding requested hasConfinement confinementValid fallback true host = some p) :
    p = .linuxAdmitted := by
  unfold resolveBinding at hRes
  simp only [↓reduceIte] at hRes
  cases hasConfinement
  · simp only [Bool.false_eq_true, ↓reduceIte] at hRes
    cases requested with
    | none =>
        simp only at hRes
        split at hRes
        · exact (Option.some.inj hRes).symm
        · contradiction
    | some raw =>
        cases hParse : parseProfile raw with
        | none => simp [hParse] at hRes
        | some q =>
            cases q <;> simp [hParse] at hRes
            exact hRes.2.symm
  · simp at hRes

theorem admitted_downgrade_request_refused
    (raw : String) (hasConfinement confinementValid : Bool)
    (fallback : Profile) (host : HostCapabilities) (q : Profile)
    (hParse : parseProfile raw = some q) (hNe : q ≠ .linuxAdmitted) :
    resolveBinding (some raw) hasConfinement confinementValid fallback true host = none := by
  unfold resolveBinding
  cases hasConfinement
  · simp only [↓reduceIte, Bool.false_eq_true, hParse]
    cases q with
    | linuxAdmitted => exact False.elim (hNe rfl)
    | unenforcedLegacy => rfl
    | linuxRlimit => rfl
    | linuxConfined => rfl
  · simp

theorem admitted_forbids_confinement
    (requested : Option String) (confinementValid : Bool)
    (fallback : Profile) (host : HostCapabilities) :
    resolveBinding requested true confinementValid fallback true host = none := by
  simp [resolveBinding]

theorem confined_requires_valid_confinement
    (requested : Option String) (hasConfinement confinementValid : Bool)
    (fallback : Profile) (isAdmitted : Bool) (host : HostCapabilities)
    (hRes : resolveBinding requested hasConfinement confinementValid fallback isAdmitted host =
      some .linuxConfined) :
    hasConfinement = true ∧ confinementValid = true ∧ hostSupports host .linuxConfined = true := by
  cases isAdmitted
  · unfold resolveBinding at hRes
    simp only [Bool.false_eq_true, ↓reduceIte] at hRes
    cases hSel : (match requested with | none => some fallback | some raw => parseProfile raw) with
    | none => simp [hSel] at hRes
    | some q =>
        simp only [hSel] at hRes
        split at hRes
        · rename_i hCond
          have hq : q = .linuxConfined := Option.some.inj hRes
          subst hq
          simp only [confinementCompatible, Bool.and_eq_true] at hCond
          exact ⟨hCond.1.1, hCond.1.2, hCond.2⟩
        · contradiction
  · have hAdm := admitted_never_downgrades requested hasConfinement confinementValid fallback host
      .linuxConfined hRes
    contradiction

theorem non_confining_forbids_confinement
    (requested : Option String) (hasConfinement confinementValid : Bool)
    (fallback : Profile) (isAdmitted : Bool) (host : HostCapabilities) (p : Profile)
    (hNonConf : p = .unenforcedLegacy ∨ p = .linuxRlimit)
    (hRes : resolveBinding requested hasConfinement confinementValid fallback isAdmitted host =
      some p) :
    hasConfinement = false := by
  cases isAdmitted
  · unfold resolveBinding at hRes
    simp only [Bool.false_eq_true, ↓reduceIte] at hRes
    cases hSel : (match requested with | none => some fallback | some raw => parseProfile raw) with
    | none => simp [hSel] at hRes
    | some q =>
        simp only [hSel] at hRes
        split at hRes
        · rename_i hCond
          have hq : q = p := Option.some.inj hRes
          subst hq
          rcases hNonConf with rfl | rfl <;>
            simp [confinementCompatible] at hCond <;>
            exact hCond.1
        · contradiction
  · have hAdm := admitted_never_downgrades requested hasConfinement confinementValid fallback host
      p hRes
    rcases hNonConf with rfl | rfl <;> contradiction

end QCore.PluginExecutionProfile
