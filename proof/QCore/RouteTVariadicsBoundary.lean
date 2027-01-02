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

import QCore.Variadics

/-!
# Route T variadics boundary (card CG26-ROUTE-T-VARIADICS)

Formal boundary for card **CG26-ROUTE-T-VARIADICS** (K08 and K09's route-T
half), complementing gateway rule 11w (`CG26-VARIADICS`, `QCore.Variadics`).

Gateway rule 11w enabled variadic definitions and `va_list` protocol checking
on **Route G** (`analyze_unrestricted_c11`, `va_list_protocol.rs`,
`legacy_variadics.rs`). **Route T** (`crates/qcore-c-gateway/src/typed_source.rs`)
intentionally refuses both variadic function signatures and `VAArgExpr`
fail-closed:

1. In `typed_source::prepare`, any function with `ast["variadic"] == true` is
   immediately refused with `"function signature is outside the selected Unix
   profile"` before body inspection.
2. In `typed_source::Importer::expression` / `extended_expression`, any
   `VAArgExpr` node (`__builtin_va_arg` / `va_arg`) falls outside the bounded
   profile and is refused with `"unmodeled callback expression VAArgExpr"`.
   Because `prepare` parses every statement in the body before path execution,
   even an unreachable `VAArgExpr` refuses the whole function fail-closed.

Meanwhile, **Route G** certifies balanced `va_start`/`va_arg`/`va_end`
protocols (and parameter `va_list` reads) via `QCore.Variadics.certify` while
refusing unbalanced protocols (such as a missing `va_end` or an early return
between `va_start` and `va_end`).
-/

namespace QCore.RouteTVariadicsBoundary

open QCore.Variadics

/-! ## Route T import model -/

/-- Signature shape inspected by `typed_source::prepare`. -/
structure RouteTSignature where
  isVariadic : Bool
  returnTypeAllowed : Bool
  paramsAllowed : Bool
  deriving DecidableEq, Repr

/-- Expression forms parsed by `typed_source::Importer::expression`. -/
inductive RouteTExprKind where
  /-- An expression admitted by the bounded Unix callback profile. -/
  | ordinary
  /-- Clang's `VAArgExpr` node (`va_arg` / `__builtin_va_arg`). -/
  | vaArgExpr
  /-- Any other expression outside the bounded profile. -/
  | otherUnmodeled
  deriving DecidableEq, Repr

/-- Named fail-closed refusal reasons emitted by Route T. -/
inductive RouteTRefusal where
  /-- `"function signature is outside the selected Unix profile"` -/
  | signatureOutsideProfile
  /-- `"wrapper return type outside bounded profile"` -/
  | returnTypeOutsideProfile
  /-- `"callback parameter type outside selected Unix profile"` -/
  | paramsOutsideProfile
  /-- `"unmodeled callback expression VAArgExpr"` -/
  | unmodeledVAArgExpr
  /-- `"unmodeled callback expression <kind>"` for other unmodeled nodes -/
  | unmodeledExpr
  deriving DecidableEq, Repr

/-- Outcome of Route T's `import_source_functions` for one function. -/
inductive RouteTOutcome where
  | admitted
  | unknown (reason : RouteTRefusal)
  deriving DecidableEq, Repr

/-- Route T parses every expression in the function body before executing any
path; the first unmodeled expression refuses the entire function. -/
def routeTCheckBody : List RouteTExprKind → Option RouteTRefusal
  | [] => none
  | .ordinary :: rest => routeTCheckBody rest
  | .vaArgExpr :: _ => some .unmodeledVAArgExpr
  | .otherUnmodeled :: _ => some .unmodeledExpr

/-- Route T's fail-closed import decision (`typed_source::prepare`). -/
def routeTImport (sig : RouteTSignature) (body : List RouteTExprKind) : RouteTOutcome :=
  if sig.isVariadic then
    .unknown .signatureOutsideProfile
  else if !sig.returnTypeAllowed then
    .unknown .returnTypeOutsideProfile
  else if !sig.paramsAllowed then
    .unknown .paramsOutsideProfile
  else
    match routeTCheckBody body with
    | none => .admitted
    | some reason => .unknown reason

/-! ## Route G verdict wrapper over `QCore.Variadics.certify` -/

/-- Route G's `va_list` protocol verdict. -/
inductive RouteGOutcome where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Route G admits a `va_list` protocol only when `QCore.Variadics.certify`
accepts the control-flow graph and state assignment. -/
def routeGCheck (o : Origin) (g : List Node) (a : List States) (entry exit_ : Nat) :
    RouteGOutcome :=
  if certify o g a entry exit_ then .safe else .unknown

/-! ## 1. Route T refuses variadic signatures fail-closed -/

/-- Any variadic function signature is immediately refused with
`signatureOutsideProfile`, regardless of return type, parameters, or body. -/
theorem routeT_variadic_signature_refused
    (sig : RouteTSignature) (body : List RouteTExprKind)
    (hvar : sig.isVariadic = true) :
    routeTImport sig body = .unknown .signatureOutsideProfile := by
  simp [routeTImport, hvar]

/-- Route T never admits a variadic function signature. -/
theorem routeT_variadic_signature_never_admitted
    (sig : RouteTSignature) (body : List RouteTExprKind)
    (hvar : sig.isVariadic = true) :
    routeTImport sig body ≠ .admitted := by
  rw [routeT_variadic_signature_refused sig body hvar]
  intro h
  cases h

/-! ## 2. Route T refuses `VAArgExpr` fail-closed -/

/-- If `VAArgExpr` appears anywhere in the parsed body (including unreachable
branches), `routeTCheckBody` returns a refusal. -/
theorem routeT_checkBody_refuses_vaArg :
    ∀ body : List RouteTExprKind, .vaArgExpr ∈ body → routeTCheckBody body ≠ none
  | [], h => by cases h
  | .ordinary :: rest, h => by
    simp only [List.mem_cons] at h
    cases h with
    | inl hEq => cases hEq
    | inr hMem => exact routeT_checkBody_refuses_vaArg rest hMem
  | .vaArgExpr :: _, _ => by
    simp [routeTCheckBody]
  | .otherUnmodeled :: _, _ => by
    simp [routeTCheckBody]

/-- If a body contains `VAArgExpr` and no other unmodeled expression,
`routeTCheckBody` refuses specifically with `unmodeledVAArgExpr`. -/
theorem routeT_checkBody_names_vaArg :
    ∀ body : List RouteTExprKind,
      .vaArgExpr ∈ body →
      .otherUnmodeled ∉ body →
      routeTCheckBody body = some .unmodeledVAArgExpr
  | [], h, _ => by cases h
  | .ordinary :: rest, h, hNo => by
    simp only [List.mem_cons] at h hNo
    have hMem : .vaArgExpr ∈ rest := by
      cases h with
      | inl hEq => cases hEq
      | inr hR => exact hR
    have hNoRest : .otherUnmodeled ∉ rest := fun hm => hNo (Or.inr hm)
    exact routeT_checkBody_names_vaArg rest hMem hNoRest
  | .vaArgExpr :: _, _, _ => rfl
  | .otherUnmodeled :: _, _, hNo => by
    exfalso
    exact hNo (List.Mem.head _)

/-- Route T never admits any function whose body contains a `VAArgExpr`. -/
theorem routeT_vaArgExpr_never_admitted
    (sig : RouteTSignature) (body : List RouteTExprKind)
    (hva : .vaArgExpr ∈ body) :
    routeTImport sig body ≠ .admitted := by
  unfold routeTImport
  split
  · intro h; cases h
  · split
    · intro h; cases h
    · split
      · intro h; cases h
      · cases hChk : routeTCheckBody body with
        | none => exact absurd hChk (routeT_checkBody_refuses_vaArg body hva)
        | some _ => intro h; cases h

/-- A non-variadic function inside the bounded signature profile whose body
contains `VAArgExpr` (and no other unmodeled node) is refused specifically with
`unmodeledVAArgExpr`. -/
theorem routeT_nonvariadic_vaArg_refused_by_name
    (sig : RouteTSignature) (body : List RouteTExprKind)
    (hNonVar : sig.isVariadic = false)
    (hRet : sig.returnTypeAllowed = true)
    (hParam : sig.paramsAllowed = true)
    (hva : .vaArgExpr ∈ body)
    (hNoOther : .otherUnmodeled ∉ body) :
    routeTImport sig body = .unknown .unmodeledVAArgExpr := by
  simp [routeTImport, hNonVar, hRet, hParam, routeT_checkBody_names_vaArg body hva hNoOther]

/-! ## 3. Route G accepts valid `va_start`/`va_arg`/`va_end` and refuses unbalanced ones -/

/-- Balanced local `va_list` protocol:
`entry 1 → va_start 2 → va_arg 3 → va_end 4 → exit 0`. -/
def balancedGraph : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[.start], [3]⟩, ⟨[.arg], [4]⟩, ⟨[.end_], [0]⟩]

def balancedStates : List States :=
  [ States.single .ended,
    States.single .uninitialised,
    States.single .uninitialised,
    States.single .active,
    States.single .active ]

/-- Route G certifies the balanced `va_start`/`va_arg`/`va_end` protocol. -/
theorem routeG_balanced_protocol_is_safe :
    routeGCheck .own balancedGraph balancedStates 1 0 = .safe := by
  decide

/-- Every reachable state in `balancedGraph` satisfies `certified_exit`. -/
theorem routeG_balanced_protocol_exit_sound (x : ListState)
    (hReach : Reach balancedGraph .own 1 0 x) :
    exitOkOne .own x = true := by
  have hCert : certify .own balancedGraph balancedStates 1 0 = true := by decide
  exact certified_exit .own balancedGraph balancedStates 1 0 hCert hReach

/-- Parameter `va_list` read: `entry 1 → va_arg 2 → exit 0` (no `va_start`/`va_end`). -/
def paramArgGraph : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[.arg], [0]⟩]

def paramArgStates : List States :=
  [States.single .active, States.single .active, States.single .active]

/-- Route G certifies reading a parameter `va_list` via `va_arg`. -/
theorem routeG_param_va_arg_is_safe :
    routeGCheck .param paramArgGraph paramArgStates 1 0 = .safe := by
  decide

/-- Unbalanced local `va_list` protocol (missing `va_end`):
`entry 1 → va_start 2 → va_arg 3 → exit 0`. -/
def unbalancedMissingEndGraph : List Node :=
  [⟨[], []⟩, ⟨[], [2]⟩, ⟨[.start], [3]⟩, ⟨[.arg], [0]⟩]

/-- In `unbalancedMissingEndGraph`, the list reaches the exit still active. -/
theorem unbalanced_missing_end_reaches_exit_active :
    Reach unbalancedMissingEndGraph .own 1 0 .active :=
  Reach.next (n := 3)
    (Reach.next (n := 2)
      (Reach.next (n := 1) Reach.init rfl (by decide))
      rfl (by decide))
    rfl (by decide)

/-- No state assignment certifies `unbalancedMissingEndGraph` on Route G. -/
theorem routeG_unbalanced_missing_end_refused (a : List States) :
    routeGCheck .own unbalancedMissingEndGraph a 1 0 = .unknown := by
  unfold routeGCheck
  cases h : certify .own unbalancedMissingEndGraph a 1 0 with
  | false => rfl
  | true =>
    have hOk := certified_exit .own unbalancedMissingEndGraph a 1 0 h
      unbalanced_missing_end_reaches_exit_active
    simp [exitOkOne] at hOk

/-- An early return between `va_start` and `va_end` (`QCore.Variadics.skipping`)
is refused on Route G for every assignment. -/
theorem routeG_skipping_early_return_refused (a : List States) :
    routeGCheck .own skipping a 1 0 = .unknown := by
  simp [routeGCheck, the_skipping_protocol_is_never_certified a]

/-! ## 4. Route separation witnesses (non-vacuity) -/

/-- A balanced variadic function is refused fail-closed by Route T
(`signatureOutsideProfile`) while certified `safe` by Route G. -/
theorem route_separation_balanced_variadic :
    routeTImport ⟨true, true, true⟩ [.ordinary, .vaArgExpr, .ordinary] =
      .unknown .signatureOutsideProfile ∧
    routeGCheck .own balancedGraph balancedStates 1 0 = .safe :=
  ⟨rfl, routeG_balanced_protocol_is_safe⟩

/-- A non-variadic function reading a `va_list` parameter via `va_arg` is refused
fail-closed by Route T (`unmodeledVAArgExpr`) while certified `safe` by Route G. -/
theorem route_separation_param_va_arg :
    routeTImport ⟨false, true, true⟩ [.vaArgExpr] = .unknown .unmodeledVAArgExpr ∧
    routeGCheck .param paramArgGraph paramArgStates 1 0 = .safe :=
  ⟨rfl, routeG_param_va_arg_is_safe⟩

/-- An unbalanced variadic function (missing `va_end`) is refused fail-closed by
both Route T and Route G. -/
theorem both_routes_refuse_unbalanced (a : List States) :
    routeTImport ⟨true, true, true⟩ [.vaArgExpr] ≠ .admitted ∧
    routeGCheck .own unbalancedMissingEndGraph a 1 0 = .unknown :=
  ⟨routeT_variadic_signature_never_admitted ⟨true, true, true⟩ [.vaArgExpr] rfl,
   routeG_unbalanced_missing_end_refused a⟩

end QCore.RouteTVariadicsBoundary
