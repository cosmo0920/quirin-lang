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

import QCore.VariadicConditions

/-!
# Pointer `va_arg` binding and variadic derived-summary boundary (card CG26-POINTER-VA-ARG)

Formal Lean 4 parity model for the complete **CG26-POINTER-VA-ARG** boundary,
connecting:

1. **Never-owned pointer `va_arg` admission and use**
   (`crates/qcore-c-gateway/src/legacy_variadics.rs` and `legacy_transfer.rs`,
   rule 12c):
   - `T *x = va_arg(L, T *)` and `x = va_arg(L, T *)` are admitted only when
     the function's `va_list` protocol is established on every path, `x` is an
     automatic non-formal non-shadowed local, and both the `va_arg` type and
     destination type are non-`volatile` object pointers.
   - Admitted pointer `va_arg` bindings always evaluate to `vaArgBinding`
     (no targets, `unknown = true`, `derived = true`), which is admitted for
     null tests and `Borrowed` reads (including after a null test), and
     refused (never applied, never accused) for release, consumption, custody
     store, struct-member store, return, and escape — both before and after a
     null test.

2. **Variadic derived-summary withholding**
   (`crates/qcore-c-gateway/src/legacy_tokens.rs`, `legacy_summary.rs`, and
   `legacy_c.rs`):
   - `parse_parameter_declarators` and `function_pointer_formal::read` reject
     ellipsis (`...`), so `derive_custody_summaries` produces no derived
     summary for any variadic definition — even when its own body is `Safe` —
     and never synthesizes `resource_variadic_borrowed_tail` or
     `resource_variadic_data_tail`.
   - Consequently, a caller invoking an undeclared locally defined variadic
     helper stays fail-closed (`Unknown`), whether it passes scalar data, a
     live owned pointer, or a freed pointer in the variadic tail.
   - Non-vacuity: an explicit `resource_variadic_borrowed_tail` declaration
     admits a live pointer in the tail and flags a freed pointer.

Pinned by `crates/qcore-c-gateway/tests/pointer_va_arg_boundary.rs`.
-/

namespace QCore.PointerVaArgBoundary

open QCore.VariadicConditions

/-! ## 1. Pointer `va_arg` admission (`legacy_variadics.rs`) -/

/-- Storage/declaration class of the destination of `x = va_arg(L, T *)`. -/
inductive DestKind where
  | automaticLocal
  | formalParam
  | staticLocal
  | shadowedLocal
  | memberOrElement
  deriving DecidableEq, Repr

/-- Type class read from Clang's canonical type spelling. -/
inductive TypeKind where
  | objectPointer
  | functionPointer
  | volatilePointer
  | scalar
  | aggregate
  deriving DecidableEq, Repr

/-- Rule 12c admission for `T *x = va_arg(L, T *)` / `x = va_arg(L, T *)`:
produces `some vaArgBinding` only under an established `va_list` protocol, an
automatic non-formal non-shadowed local, and non-volatile object pointer types;
every other shape returns `none` (named refusal). -/
def admitPointerVaArg (protocolOk : Bool) (dest : DestKind)
    (valTy destTy : TypeKind) : Option Binding :=
  if protocolOk && dest == .automaticLocal &&
     valTy == .objectPointer && destTy == .objectPointer then
    some vaArgBinding
  else
    none

theorem admitPointerVaArg_sound {protocolOk : Bool} {dest : DestKind}
    {valTy destTy : TypeKind} {b : Binding}
    (h : admitPointerVaArg protocolOk dest valTy destTy = some b) :
    b = vaArgBinding ∧ protocolOk = true ∧ dest = .automaticLocal ∧
      valTy = .objectPointer ∧ destTy = .objectPointer := by
  unfold admitPointerVaArg at h
  split at h
  · rename_i hcond
    simp only [Option.some.injEq] at h
    simp only [Bool.and_eq_true, beq_iff_eq] at hcond
    obtain ⟨⟨⟨hp, hd⟩, hv⟩, hdt⟩ := hcond
    exact ⟨h.symm, hp, hd, hv, hdt⟩
  · cases h

theorem admitPointerVaArg_refuses_bad_protocol (dest : DestKind)
    (valTy destTy : TypeKind) :
    admitPointerVaArg false dest valTy destTy = none := by
  simp [admitPointerVaArg]

theorem admitPointerVaArg_refuses_non_automatic (protocolOk : Bool)
    {dest : DestKind} (h : dest ≠ .automaticLocal) (valTy destTy : TypeKind) :
    admitPointerVaArg protocolOk dest valTy destTy = none := by
  have hbeq : (dest == .automaticLocal) = false := beq_false_of_ne h
  simp [admitPointerVaArg, hbeq]

theorem admitPointerVaArg_refuses_non_object_pointer (protocolOk : Bool)
    (dest : DestKind) {valTy destTy : TypeKind}
    (h : valTy ≠ .objectPointer ∨ destTy ≠ .objectPointer) :
    admitPointerVaArg protocolOk dest valTy destTy = none := by
  rcases h with hv | hd
  · have hbeq : (valTy == .objectPointer) = false := beq_false_of_ne hv
    simp [admitPointerVaArg, hbeq]
  · have hbeq : (destTy == .objectPointer) = false := beq_false_of_ne hd
    simp [admitPointerVaArg, hbeq]

theorem admitPointerVaArg_positive :
    admitPointerVaArg true .automaticLocal .objectPointer .objectPointer =
      some vaArgBinding := rfl

/-! ## 2. Never-owned use-position boundary (`legacy_transfer.rs`) -/

/-- Operations that consume a pointer binding in the custody transfer. -/
inductive UseOp where
  | nullTest (assumeNull : Bool)
  | borrowedRead
  | release
  | consume
  | storeCustody
  | storeStructMember
  | returnValue
  | escape
  deriving DecidableEq, Repr

/-- Transfer outcome for a single pointer use. -/
inductive UseOutcome where
  | admitted (next : Binding)
  | refused
  | applied (site : Nat)
  | accused
  deriving DecidableEq, Repr

/-- Whether an operation is custody-bearing or escaping (never admitted for a
derived never-owned binding). -/
def isForbiddenForNeverOwned : UseOp → Bool
  | .nullTest _ => false
  | .borrowedRead => false
  | .release => true
  | .consume => true
  | .storeCustody => true
  | .storeStructMember => true
  | .returnValue => true
  | .escape => true

/-- Lift `VariadicConditions.decide'` to the full `UseOp` boundary. -/
def decisionToOutcome (b : Binding) : Decision → UseOutcome
  | .read => .admitted b
  | .apply s => .applied s
  | .refuse => .refused
  | .accuse => .accused

/-- Custody transfer evaluation of a pointer use `op` on binding `b`. -/
def evalUse (op : UseOp) (b : Binding) : UseOutcome :=
  match op with
  | .nullTest assumeNull => .admitted (refineNull b assumeNull)
  | .borrowedRead => decisionToOutcome b (decide' .borrowed b)
  | .release => decisionToOutcome b (decide' .released b)
  | .consume => decisionToOutcome b (decide' .consumed b)
  | .storeCustody => decisionToOutcome b (decide' .stored b)
  | .storeStructMember => decisionToOutcome b (decide' .stored b)
  | .returnValue => decisionToOutcome b (decide' .escaped b)
  | .escape => decisionToOutcome b (decide' .escaped b)

/-- A null test on a `va_arg` pointer is admitted and preserves the derived,
target-free invariant. -/
theorem vaArg_admitted_nullTest (assumeNull : Bool) :
    evalUse (.nullTest assumeNull) vaArgBinding =
      .admitted (refineNull vaArgBinding assumeNull) ∧
    (refineNull vaArgBinding assumeNull).targets = [] ∧
    (refineNull vaArgBinding assumeNull).derived = true := by
  exact ⟨rfl, a_null_test_refines_only_the_binding assumeNull⟩

/-- A `Borrowed` read of a `va_arg` pointer is admitted, both directly and
after a null test. -/
theorem vaArg_admitted_borrowedRead :
    evalUse .borrowedRead vaArgBinding = .admitted vaArgBinding := rfl

theorem vaArg_admitted_borrowedRead_after_nullTest (assumeNull : Bool) :
    evalUse .borrowedRead (refineNull vaArgBinding assumeNull) =
      .admitted (refineNull vaArgBinding assumeNull) := by
  cases assumeNull <;> rfl

/-- Every forbidden operation (release, consume, custody store, struct-member
store, return, escape) is refused fail-closed on `vaArgBinding`. -/
theorem vaArg_refused_forbidden (op : UseOp)
    (h : isForbiddenForNeverOwned op = true) :
    evalUse op vaArgBinding = .refused := by
  cases op <;> simp [isForbiddenForNeverOwned, evalUse, decide', decisionToOutcome, vaArgBinding] at h ⊢

/-- A null test never promotes a `va_arg` pointer to owned: every forbidden
operation remains refused after `if (p)` or `if (!p)`. -/
theorem vaArg_after_nullTest_still_refused (op : UseOp) (assumeNull : Bool)
    (h : isForbiddenForNeverOwned op = true) :
    evalUse op (refineNull vaArgBinding assumeNull) = .refused := by
  cases op <;> cases assumeNull <;>
    simp [isForbiddenForNeverOwned, evalUse, decide', decisionToOutcome, refineNull, vaArgBinding] at h ⊢

/-- A `va_arg` pointer is never applied to any custody site and never accused
as a validated violation (fail-closed `Unknown`, never `Unsafe` or silent
custody change). -/
theorem vaArg_never_applied_or_accused (op : UseOp) (s : Nat) :
    evalUse op vaArgBinding ≠ .applied s ∧ evalUse op vaArgBinding ≠ .accused := by
  cases op <;> simp [evalUse, decide', decisionToOutcome, vaArgBinding]

/-! ## 3. Variadic derived-summary withholding (`legacy_tokens.rs`, `legacy_summary.rs`, `legacy_c.rs`) -/

/-- Relevant properties of a locally defined function in the translation unit. -/
structure FunctionDef where
  isVariadic : Bool
  bodySafe : Bool
  deriving DecidableEq, Repr

/-- Explicit or derived tail-contract capability for a callee. -/
inductive TailContract where
  | none
  | fixedOnly
  | dataTail
  | borrowedTail
  deriving DecidableEq, Repr

/-- Summary derivation (`derive_custody_summaries` + `function_parameters`):
variadic definitions are rejected by `parse_parameter_declarators` (`.` token)
and `function_pointer_formal::read`, so they never publish a derived summary,
and no derived summary ever synthesizes `dataTail` or `borrowedTail`. -/
def deriveSummary (fnDef : FunctionDef) : Option TailContract :=
  if fnDef.isVariadic then
    none
  else if fnDef.bodySafe then
    some .fixedOnly
  else
    none

/-- Explicit contracts always take precedence over derived summaries. -/
def effectiveContract (explicit : TailContract) (derived : Option TailContract) : TailContract :=
  match explicit with
  | .none => derived.getD .none
  | other => other

/-- Classification of a trailing actual passed by a caller. -/
inductive TailArg where
  | scalarData
  | trackedLive
  | trackedFreed
  deriving DecidableEq, Repr

/-- Verdict at a call site to a variadic callee. -/
inductive CallVerdict where
  | admitted
  | failClosedUnknown
  | violationUnsafe
  deriving DecidableEq, Repr

/-- Caller-side check of a call to a variadic callee under `contract`. -/
def checkVariadicCall (contract : TailContract) (hasTailArgs : Bool)
    (tailArg : TailArg) : CallVerdict :=
  match contract with
  | .none => .failClosedUnknown
  | .fixedOnly =>
    if hasTailArgs then .failClosedUnknown else .admitted
  | .dataTail =>
    if !hasTailArgs then .admitted
    else match tailArg with
      | .scalarData => .admitted
      | .trackedLive | .trackedFreed => .failClosedUnknown
  | .borrowedTail =>
    if !hasTailArgs then .admitted
    else match tailArg with
      | .scalarData | .trackedLive => .admitted
      | .trackedFreed => .violationUnsafe

/-- Even when a variadic definition's own body is `Safe`, no derived summary
is published for it. -/
theorem variadic_def_withholds_derived_summary (fnDef : FunctionDef)
    (hv : fnDef.isVariadic = true) :
    deriveSummary fnDef = none := by
  simp [deriveSummary, hv]

/-- Summary derivation never synthesizes a variadic data-tail or
borrowed-tail clause for any function definition. -/
theorem derived_summary_never_synthesizes_variadic_tail (fnDef : FunctionDef) :
    deriveSummary fnDef ≠ some .dataTail ∧ deriveSummary fnDef ≠ some .borrowedTail := by
  cases fnDef with
  | mk isVar isSafe =>
    cases isVar <;> cases isSafe <;> simp [deriveSummary]

/-- A caller invoking a locally defined variadic helper without an explicit
contract stays fail-closed (`Unknown`) regardless of whether the helper's own
body is `Safe` and regardless of the tail argument passed. -/
theorem caller_of_undeclared_variadic_helper_is_fail_closed
    (fnDef : FunctionDef) (hv : fnDef.isVariadic = true)
    (hasTailArgs : Bool) (tailArg : TailArg) :
    checkVariadicCall (effectiveContract .none (deriveSummary fnDef))
      hasTailArgs tailArg = .failClosedUnknown := by
  simp [deriveSummary, hv, effectiveContract, checkVariadicCall]

/-- Non-vacuity: an explicit `resource_variadic_borrowed_tail` declaration
admits a live tracked pointer in the tail and flags a freed pointer. -/
theorem explicit_borrowed_tail_admits_live_and_catches_freed (fnDef : FunctionDef) :
    checkVariadicCall (effectiveContract .borrowedTail (deriveSummary fnDef)) true .trackedLive =
      .admitted ∧
    checkVariadicCall (effectiveContract .borrowedTail (deriveSummary fnDef)) true .trackedFreed =
      .violationUnsafe := by
  simp [effectiveContract, checkVariadicCall]

/-- Combined end-to-end **CG26-POINTER-VA-ARG** boundary theorem:
an admitted pointer `va_arg` binding is never-owned (refused at every
custody/escape/store/return position, even after a null test), and a `Safe`
variadic definition using it still withholds a derived summary so undeclared
callers stay fail-closed. -/
theorem end_to_end_pointer_va_arg_boundary
    {protocolOk : Bool} {dest : DestKind} {valTy destTy : TypeKind} {b : Binding}
    (hadmit : admitPointerVaArg protocolOk dest valTy destTy = some b)
    (op : UseOp) (hforb : isForbiddenForNeverOwned op = true)
    (assumeNull : Bool) (hasTailArgs : Bool) (tailArg : TailArg) :
    evalUse op b = .refused ∧
    evalUse op (refineNull b assumeNull) = .refused ∧
    checkVariadicCall (effectiveContract .none (deriveSummary ⟨true, true⟩))
      hasTailArgs tailArg = .failClosedUnknown := by
  obtain ⟨hb, _, _, _, _⟩ := admitPointerVaArg_sound hadmit
  subst hb
  exact ⟨vaArg_refused_forbidden op hforb,
         vaArg_after_nullTest_still_refused op assumeNull hforb,
         caller_of_undeclared_variadic_helper_is_fail_closed ⟨true, true⟩ rfl hasTailArgs tailArg⟩

end QCore.PointerVaArgBoundary
