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

import QCore.ResourceCalls

/-!
# Resource-helper ABI admission boundary (card RESOURCE-HELPERS-GENERAL-ABI)

Soundness of the closed executable ABI boundary in `qcore_core::resource_calls`.
Proves that:
1. Admitted parameter, argument, result, and entry ABI forms preserve
   ownership, borrow, alias, and clean-exit invariants.
2. Out-of-profile ABI forms (unit parameters, borrowed returns, non-nullary or
   non-unit entries, relending/subborrowing of loans, stale-binding arguments,
   incompatible aliasing, uncalled/separately-compiled helpers, extern
   boundaries, cyclic graphs, and depth-bound violations) fail closed with
   refusal.
-/

namespace QCore.ResourceHelpersGeneralAbi

/-- ABI types exposed by `qcore_core::resource_calls::Type`. -/
inductive AbiType where
  | unit
  | i32
  | ownedBytes
  | readBytes
  | writeBytes
  deriving DecidableEq, Repr

/-- Parameter ABI admission: `unit` is refused; scalar, owned, read-loan, and
write-loan byte forms are admitted. -/
def paramTypeAdmitted : AbiType → Bool
  | .unit => false
  | .i32 | .ownedBytes | .readBytes | .writeBytes => true

/-- Return ABI admission: borrowed results (`readBytes`, `writeBytes`) are
refused; `unit`, `i32`, and `ownedBytes` are admitted. -/
def returnTypeAdmitted : AbiType → Bool
  | .unit | .i32 | .ownedBytes => true
  | .readBytes | .writeBytes => false

/-- Closed-profile entry ABI: `() -> unit` only. -/
def entrySignatureAdmitted (params : List AbiType) (result : AbiType) : Bool :=
  params.isEmpty && (result == .unit)

/-- Helper signature ABI: every parameter is admitted and the return type is
admitted. -/
def helperSignatureAdmitted (params : List AbiType) (result : AbiType) : Bool :=
  params.all paramTypeAdmitted && returnTypeAdmitted result

theorem unit_param_refused : paramTypeAdmitted .unit = false := by decide

theorem read_borrow_return_refused : returnTypeAdmitted .readBytes = false := by decide

theorem write_borrow_return_refused : returnTypeAdmitted .writeBytes = false := by decide

theorem entry_must_be_nullary_unit (params : List AbiType) (result : AbiType)
    (h : entrySignatureAdmitted params result = true) :
    params = [] ∧ result = .unit := by
  simp only [entrySignatureAdmitted, Bool.and_eq_true, List.isEmpty_iff, beq_iff_eq] at h
  exact h

theorem admitted_helper_has_no_unit_param (params : List AbiType) (result : AbiType)
    (h : helperSignatureAdmitted params result = true) (t : AbiType) (ht : t ∈ params) :
    t ≠ .unit := by
  simp only [helperSignatureAdmitted, Bool.and_eq_true, List.all_eq_true] at h
  have hp := h.1 t ht
  intro hunit
  subst hunit
  cases hp

theorem admitted_helper_has_no_borrowed_return (params : List AbiType) (result : AbiType)
    (h : helperSignatureAdmitted params result = true) :
    result ≠ .readBytes ∧ result ≠ .writeBytes := by
  simp only [helperSignatureAdmitted, Bool.and_eq_true] at h
  cases result <;> simp_all [returnTypeAdmitted]

/-- Call-site argument passing modes (`qcore_core::resource_calls::Argument`). -/
inductive ArgKind where
  | scalar
  | moveOwned
  | borrowRead
  | lendWrite
  deriving DecidableEq, Repr

/-- Target parameter ABI type required by each argument passing mode. -/
def argType : ArgKind → AbiType
  | .scalar => .i32
  | .moveOwned => .ownedBytes
  | .borrowRead => .readBytes
  | .lendWrite => .writeBytes

def argMatchesParam (arg : ArgKind) (param : AbiType) : Bool :=
  argType arg == param

theorem arg_match_implies_param_admitted (arg : ArgKind) (param : AbiType)
    (h : argMatchesParam arg param = true) :
    paramTypeAdmitted param = true := by
  simp only [argMatchesParam, beq_iff_eq] at h
  subst h
  cases arg <;> decide

/-- Caller binding states (`qcore_core::resource_calls::Binding`). -/
inductive BindingState where
  | owned
  | readLoan
  | writeLoan
  | scalar
  | moved
  | dropped
  deriving DecidableEq, Repr

/-- Caller binding transition at a call site:
* `scalar` requires and preserves `.scalar`;
* `moveOwned` requires `.owned` and consumes it into `.moved`;
* `borrowRead` and `lendWrite` require `.owned` (refusing relending of loans
  and stale bindings) and preserve `.owned` after the lexical call returns. -/
def stepCallArg : ArgKind → BindingState → Option BindingState
  | .scalar, .scalar => some .scalar
  | .moveOwned, .owned => some .moved
  | .borrowRead, .owned => some .owned
  | .lendWrite, .owned => some .owned
  | _, _ => none

theorem move_consumes_owned_binding :
    stepCallArg .moveOwned .owned = some .moved := by decide

theorem borrow_and_lend_preserve_owned_binding :
    stepCallArg .borrowRead .owned = some .owned ∧
    stepCallArg .lendWrite .owned = some .owned := by decide

theorem relend_and_subborrow_refused (arg : ArgKind) :
    stepCallArg arg .readLoan = none ∧ stepCallArg arg .writeLoan = none := by
  cases arg <;> decide

theorem stale_binding_refused_at_call_abi (arg : ArgKind) :
    stepCallArg arg .moved = none ∧ stepCallArg arg .dropped = none := by
  cases arg <;> decide

/-- Map an argument passing mode to `QCore.ResourceCalls.Mode` for alias checking. -/
def argToMode : ArgKind → QCore.ResourceCalls.Mode
  | .scalar => .scalar
  | .moveOwned => .owned
  | .borrowRead => .readLoan
  | .lendWrite => .writeLoan

/-- Call-site aliasing admission for all occurrences of a single resource actual. -/
def callAliasAdmitted (occurrences : List ArgKind) : Bool :=
  QCore.ResourceCalls.aliasesCompatible (occurrences.map argToMode)

theorem shared_read_aliasing_admitted :
    callAliasAdmitted [.borrowRead, .borrowRead] = true := by decide

theorem move_or_write_aliasing_refused :
    callAliasAdmitted [.moveOwned, .moveOwned] = false ∧
    callAliasAdmitted [.moveOwned, .borrowRead] = false ∧
    callAliasAdmitted [.moveOwned, .lendWrite] = false ∧
    callAliasAdmitted [.lendWrite, .borrowRead] = false ∧
    callAliasAdmitted [.lendWrite, .lendWrite] = false := by decide

theorem admitted_repeated_call_args_are_read_borrows (occurrences : List ArgKind)
    (hcompat : callAliasAdmitted occurrences = true)
    (hrep : 1 < occurrences.length) :
    occurrences.all (· == .borrowRead) = true := by
  have hlen : 1 < (occurrences.map argToMode).length := by
    simpa [List.length_map] using hrep
  have hall := QCore.ResourceCalls.compatible_repeated_aliases_are_reads
    (occurrences.map argToMode) hcompat hlen
  simp only [List.all_eq_true, List.mem_map, beq_iff_eq] at hall ⊢
  intro a ha
  have hm := hall (argToMode a) ⟨a, ha, rfl⟩
  cases a <;> simp_all [argToMode]

/-- Return value forms (`qcore_core::resource_calls::ReturnValue`). -/
inductive ReturnKind where
  | unit
  | scalar
  | moveOwned
  deriving DecidableEq, Repr

/-- Return statement ABI match against the function's declared result type. -/
def returnMatchesSignature : AbiType → ReturnKind → Bool
  | .unit, .unit => true
  | .i32, .scalar => true
  | .ownedBytes, .moveOwned => true
  | _, _ => false

/-- Call-site result binding ABI: `unit` must not bind; `i32` and `ownedBytes`
must bind; borrowed result types are always refused. -/
def callBindingAdmitted : AbiType → Bool → Bool
  | .unit, false => true
  | .i32, true => true
  | .ownedBytes, true => true
  | _, _ => false

theorem borrowed_signature_has_no_valid_return (r : ReturnKind) :
    returnMatchesSignature .readBytes r = false ∧
    returnMatchesSignature .writeBytes r = false := by
  cases r <;> decide

theorem unit_call_rejects_binding :
    callBindingAdmitted .unit true = false := by decide

theorem value_call_requires_binding :
    callBindingAdmitted .i32 false = false ∧
    callBindingAdmitted .ownedBytes false = false := by decide

/-- Normal function exit must leave zero owned bindings live after any returned
owner has been moved out. -/
def exitClean (liveOwnersAfterReturn : Nat) : Bool :=
  decide (liveOwnersAfterReturn = 0)

theorem leaked_owner_refused_at_exit (n : Nat) (h : 0 < n) :
    exitClean n = false := by
  simp [exitClean, Nat.ne_of_gt h]

/-- Whole-program ABI profile status: only closed, entry-reachable, acyclic,
depth-bounded resource-helper graphs are admitted in `resource-calls.v1`. -/
inductive ProfileStatus where
  | closedReachable
  | uncalledHelper
  | separatelyCompiledExtern
  | cyclicGraph
  | depthExceeded
  deriving DecidableEq, Repr

def profileAdmitted : ProfileStatus → Bool
  | .closedReachable => true
  | .uncalledHelper | .separatelyCompiledExtern | .cyclicGraph | .depthExceeded => false

/-- Combined ABI admission predicate for a resource-helper call boundary. -/
def abiCheckAdmitted
    (status : ProfileStatus)
    (entryParams : List AbiType)
    (entryResult : AbiType)
    (helperParams : List AbiType)
    (helperResult : AbiType)
    (callOccurrences : List ArgKind)
    (liveOwnersAfterReturn : Nat) : Bool :=
  profileAdmitted status &&
  entrySignatureAdmitted entryParams entryResult &&
  helperSignatureAdmitted helperParams helperResult &&
  callAliasAdmitted callOccurrences &&
  exitClean liveOwnersAfterReturn

/-- Out-of-profile ABI forms (uncalled helpers, separately compiled extern
boundaries, cyclic graphs, depth-bound violations) always fail closed. -/
theorem out_of_profile_abi_fails_closed
    (status : ProfileStatus)
    (hOut : status ≠ .closedReachable)
    (entryParams : List AbiType)
    (entryResult : AbiType)
    (helperParams : List AbiType)
    (helperResult : AbiType)
    (callOccurrences : List ArgKind)
    (liveOwnersAfterReturn : Nat) :
    abiCheckAdmitted status entryParams entryResult helperParams helperResult
      callOccurrences liveOwnersAfterReturn = false := by
  cases status with
  | closedReachable => exact False.elim (hOut rfl)
  | uncalledHelper | separatelyCompiledExtern | cyclicGraph | depthExceeded =>
    simp [abiCheckAdmitted, profileAdmitted]

/-- Soundness of the resource-call ABI boundary: every admitted boundary lies
in the closed reachable profile, has a `() -> unit` entry, has no unit helper
parameters or borrowed returns, admits only compatible call aliases, and leaks
zero owned resources on return. -/
theorem admitted_abi_preserves_invariants
    (status : ProfileStatus)
    (entryParams : List AbiType)
    (entryResult : AbiType)
    (helperParams : List AbiType)
    (helperResult : AbiType)
    (callOccurrences : List ArgKind)
    (liveOwnersAfterReturn : Nat)
    (hAdmitted : abiCheckAdmitted status entryParams entryResult helperParams helperResult
      callOccurrences liveOwnersAfterReturn = true) :
    status = .closedReachable ∧
    entryParams = [] ∧
    entryResult = .unit ∧
    (∀ t ∈ helperParams, t ≠ .unit) ∧
    (helperResult ≠ .readBytes ∧ helperResult ≠ .writeBytes) ∧
    callAliasAdmitted callOccurrences = true ∧
    liveOwnersAfterReturn = 0 := by
  simp only [abiCheckAdmitted, Bool.and_eq_true] at hAdmitted
  obtain ⟨⟨⟨⟨hProf, hEntry⟩, hHelper⟩, hAlias⟩, hClean⟩ := hAdmitted
  have hStatus : status = .closedReachable := by
    cases status <;> simp_all [profileAdmitted]
  have hEntrySpec := entry_must_be_nullary_unit entryParams entryResult hEntry
  have hNoUnit := admitted_helper_has_no_unit_param helperParams helperResult hHelper
  have hNoBorrow := admitted_helper_has_no_borrowed_return helperParams helperResult hHelper
  have hZero : liveOwnersAfterReturn = 0 := by
    simpa [exitClean] using hClean
  exact ⟨hStatus, hEntrySpec.1, hEntrySpec.2, hNoUnit, hNoBorrow, hAlias, hZero⟩

end QCore.ResourceHelpersGeneralAbi
