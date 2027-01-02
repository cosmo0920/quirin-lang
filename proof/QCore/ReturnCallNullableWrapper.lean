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
# Nullable allocator wrappers stay fail-closed under `nonnull` contracts
(card `RETURN-CALL-NULLABLE-WRAPPER`)

Formalizes the fail-closed conformance boundary for
`RETURN-CALL-NULLABLE-WRAPPER`: an allocator wrapper that may return `NULL`
— either directly on an error path (`if (!ok) return (void *)0;`) or by
forwarding a nullable allocator callee (`return q_alloc_nullable(n);`) —
must never certify `Safe` when checked against a `resource_return_owned(nonnull)`
contract (or contract-free when another refusal prevents W4 summary
derivation, as in card `C-GATEWAY-RETURN-CALL-W4` §5.3.1). Conversely, when
the same clean wrapper is checked against `resource_return_owned(nullable)`,
every exit satisfies the contract and the wrapper certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_nullable_return.rs` (`refuse`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`EscapeIfOwned`, `observe_exit`)
* `crates/qcore-c-gateway/src/legacy_summary.rs` (`propose_result`, `result_matches`,
  `observations_match_contract`)
* `crates/qcore-c-gateway/src/legacy_c.rs` (`analyze_defined_function_unscoped`,
  `SummaryConflict`)
* `crates/qcore-c-gateway/tests/return_call_nullable_wrapper.rs`

Key invariants proved:
1. **Per-exit contract discipline:**
   * Under `nonnull`, only `ownedNonnull` satisfies the exit check; `nullLiteral`,
     `ownedNullable`, and `ambiguous` are each rejected.
   * Under `nullable`, `ownedNonnull`, `ownedNullable`, and `nullLiteral` satisfy
     the exit check, while `ambiguous` remains rejected fail-closed.
2. **Whole-wrapper fail-closed soundness:**
   * `allExitsSatisfy .nonnull exits = true` iff `exits` is non-empty and every
     exit is `ownedNonnull`.
   * Any wrapper with at least one `nullLiteral` or `ownedNullable` exit fails
     `nonnull` and its verdict is never `.safe` (and is `.unknown` on an
     otherwise clean prefix).
   * W4 summary inference (`proposeReturnNullability`) infers `.nullable` for
     any clean wrapper that allocates on some exit and returns `NULL` (directly
     or via a nullable callee) on some exit — strictly conflicting with a
     declared `.nonnull` contract.
3. **Positive controls and non-promotion:**
   * The same clean wrapper certifies `.safe` under `.nullable`.
   * A wrapper that already carries a refusal (`prefixStatus = .unknown`, as in
     §5.3.1) stays `.unknown` regardless of declared nullability — no `Unknown`
     is promoted to `Safe`.
-/

namespace QCore.ReturnCallNullableWrapper

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

theorem joinStatus_unknown_left (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

/-! ## 2. Owned-return nullability contracts and exit observations -/

/-- Mirror of `ResourceReturnMode::Owned { nullable }`. -/
inductive ReturnNullability where
  | nonnull
  | nullable
  deriving DecidableEq, Repr

/-- Observable return value at one reachable exit of an allocator wrapper,
    mirroring `ReturnedValue` in `legacy_transfer.rs` / `legacy_summary.rs`. -/
inductive ExitReturn where
  /-- Fresh owned site guaranteed non-null (e.g. `return q_alloc_nonnull(n);`). -/
  | ownedNonnull
  /-- Fresh owned site that may be null (e.g. `return q_alloc_nullable(n);`
      or a local initialized to `NULL` and conditionally allocated). -/
  | ownedNullable
  /-- Direct null pointer constant return (e.g. `if (!ok) return (void *)0;`). -/
  | nullLiteral
  /-- Unresolved, unmodeled, or derived/aliased return value. -/
  | ambiguous
  deriving DecidableEq, Repr

/-- Whether an exit observation may produce `NULL` (or is ambiguous). -/
def exitMayBeNull : ExitReturn → Bool
  | .ownedNonnull => false
  | .ownedNullable => true
  | .nullLiteral => true
  | .ambiguous => true

/-- Whether one exit observation satisfies a declared `resource_return_owned`
    contract, mirroring `result_matches` in `legacy_summary.rs` and
    `nullable_return_route::refuse` in `legacy_nullable_return.rs`. -/
def exitSatisfiesContract (declared : ReturnNullability) (obs : ExitReturn) : Bool :=
  match declared, obs with
  | .nonnull, .ownedNonnull => true
  | .nullable, .ownedNonnull => true
  | .nullable, .ownedNullable => true
  | .nullable, .nullLiteral => true
  | _, _ => false

theorem nonnull_rejects_null_literal :
    exitSatisfiesContract .nonnull .nullLiteral = false := rfl

theorem nonnull_rejects_owned_nullable :
    exitSatisfiesContract .nonnull .ownedNullable = false := rfl

theorem nonnull_rejects_ambiguous :
    exitSatisfiesContract .nonnull .ambiguous = false := rfl

theorem nonnull_accepts_owned_nonnull :
    exitSatisfiesContract .nonnull .ownedNonnull = true := rfl

theorem nullable_accepts_null_literal :
    exitSatisfiesContract .nullable .nullLiteral = true := rfl

theorem nullable_accepts_owned_nullable :
    exitSatisfiesContract .nullable .ownedNullable = true := rfl

theorem nullable_accepts_owned_nonnull :
    exitSatisfiesContract .nullable .ownedNonnull = true := rfl

theorem nullable_rejects_ambiguous :
    exitSatisfiesContract .nullable .ambiguous = false := rfl

/-- Whole-wrapper exit check: at least one reachable exit exists and every
    exit satisfies the declared nullability contract. Mirrors conditions (2)
    and (5) of `observations_match_contract`. -/
def allExitsSatisfy (declared : ReturnNullability) (exits : List ExitReturn) : Bool :=
  !exits.isEmpty && exits.all (exitSatisfiesContract declared)

/-- Verdict for checking a wrapper body (whose non-return statements produced
    `prefixStatus`) against a declared `resource_return_owned` contract. -/
def wrapperVerdict
    (prefixStatus : AnalysisStatus)
    (declared : ReturnNullability)
    (exits : List ExitReturn) : AnalysisStatus :=
  if allExitsSatisfy declared exits then
    joinStatus prefixStatus .safe
  else
    joinStatus prefixStatus .unknown

/-! ## 3. W4 summary nullability inference (`propose_result`) -/

/-- Whether an exit produces an owned allocation site. -/
def isOwnedSite : ExitReturn → Bool
  | .ownedNonnull => true
  | .ownedNullable => true
  | .nullLiteral => false
  | .ambiguous => false

/-- Mirror of `propose_result` in `crates/qcore-c-gateway/src/legacy_summary.rs`
    projected onto `ResourceReturnMode::Owned { nullable }`.
    Returns `none` if any exit is ambiguous or if no exit returns an owned site;
    otherwise returns `some .nullable` whenever any exit is `ownedNullable` or
    `nullLiteral`, and `some .nonnull` only when every exit is `ownedNonnull`. -/
def proposeReturnNullability (exits : List ExitReturn) : Option ReturnNullability :=
  if exits.any (fun e => e == .ambiguous) then
    none
  else if !exits.any isOwnedSite then
    none
  else if exits.any exitMayBeNull then
    some .nullable
  else
    some .nonnull

/-- Whether the W4-inferred nullability summary conflicts with the declared
    `resource_return_owned` contract (`SummaryConflict`). -/
def hasSummaryConflict (declared : ReturnNullability) (exits : List ExitReturn) : Bool :=
  match proposeReturnNullability exits with
  | some inferred => inferred != declared
  | none => false

/-! ## 4. Fail-closed soundness and positive certification theorems -/

theorem allExitsSatisfy_nonnull_iff (exits : List ExitReturn) :
    allExitsSatisfy .nonnull exits = true ↔
      exits ≠ [] ∧ ∀ e ∈ exits, e = .ownedNonnull := by
  unfold allExitsSatisfy
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff,
    List.all_eq_true]
  constructor
  · rintro ⟨hNe, hAll⟩
    refine ⟨hNe, fun e he => ?_⟩
    have hSat := hAll e he
    cases e <;> simp [exitSatisfiesContract] at hSat ⊢
  · rintro ⟨hNe, hAll⟩
    refine ⟨hNe, fun e he => ?_⟩
    rw [hAll e he]
    rfl

theorem any_null_exit_fails_nonnull
    (exits : List ExitReturn)
    (e : ExitReturn)
    (hMem : e ∈ exits)
    (hNull : e = .nullLiteral ∨ e = .ownedNullable) :
    allExitsSatisfy .nonnull exits = false := by
  cases hSat : allExitsSatisfy .nonnull exits with
  | false => rfl
  | true =>
      have ⟨_, hAll⟩ := (allExitsSatisfy_nonnull_iff exits).mp hSat
      have hEq := hAll e hMem
      rcases hNull with rfl | rfl <;> cases hEq

theorem wrapper_returning_null_never_safe_under_nonnull
    (prefixStatus : AnalysisStatus)
    (exits : List ExitReturn)
    (e : ExitReturn)
    (hMem : e ∈ exits)
    (hNull : e = .nullLiteral ∨ e = .ownedNullable) :
    wrapperVerdict prefixStatus .nonnull exits ≠ .safe := by
  unfold wrapperVerdict
  rw [any_null_exit_fails_nonnull exits e hMem hNull]
  simp only [Bool.false_eq_true, ↓reduceIte]
  exact joinStatus_unknown_never_safe prefixStatus

theorem clean_wrapper_returning_null_is_unknown_under_nonnull
    (exits : List ExitReturn)
    (e : ExitReturn)
    (hMem : e ∈ exits)
    (hNull : e = .nullLiteral ∨ e = .ownedNullable) :
    wrapperVerdict .safe .nonnull exits = .unknown := by
  unfold wrapperVerdict
  rw [any_null_exit_fails_nonnull exits e hMem hNull]
  rfl

theorem propose_nullable_when_owned_and_nullable_exit
    (exits : List ExitReturn)
    (hNoAmb : ∀ e ∈ exits, e ≠ .ambiguous)
    (eOwned : ExitReturn) (hMemOwned : eOwned ∈ exits) (hOwned : isOwnedSite eOwned = true)
    (eNull : ExitReturn) (hMemNull : eNull ∈ exits) (hNull : exitMayBeNull eNull = true) :
    proposeReturnNullability exits = some .nullable := by
  unfold proposeReturnNullability
  have hAmbFalse : exits.any (fun e => e == .ambiguous) = false := by
    rw [List.any_eq_false]
    intro x hx
    have hNe := hNoAmb x hx
    simp [hNe]
  have hOwnedTrue : exits.any isOwnedSite = true :=
    List.any_eq_true.mpr ⟨eOwned, hMemOwned, hOwned⟩
  have hNullTrue : exits.any exitMayBeNull = true :=
    List.any_eq_true.mpr ⟨eNull, hMemNull, hNull⟩
  simp [hAmbFalse, hOwnedTrue, hNullTrue]

theorem nullable_wrapper_conflicts_with_nonnull_contract
    (exits : List ExitReturn)
    (hNoAmb : ∀ e ∈ exits, e ≠ .ambiguous)
    (eOwned : ExitReturn) (hMemOwned : eOwned ∈ exits) (hOwned : isOwnedSite eOwned = true)
    (eNull : ExitReturn) (hMemNull : eNull ∈ exits) (hNull : exitMayBeNull eNull = true) :
    hasSummaryConflict .nonnull exits = true := by
  unfold hasSummaryConflict
  rw [propose_nullable_when_owned_and_nullable_exit exits hNoAmb eOwned hMemOwned hOwned eNull hMemNull hNull]
  rfl

theorem clean_wrapper_certifies_safe_under_nullable
    (exits : List ExitReturn)
    (hNe : exits ≠ [])
    (hNoAmb : ∀ e ∈ exits, e ≠ .ambiguous) :
    wrapperVerdict .safe .nullable exits = .safe := by
  unfold wrapperVerdict allExitsSatisfy
  have hNotEmpty : (!exits.isEmpty) = true := by
    simp [List.isEmpty_eq_false_iff, hNe]
  have hAll : exits.all (exitSatisfiesContract .nullable) = true := by
    rw [List.all_eq_true]
    intro e he
    have hNeAmb := hNoAmb e he
    cases e with
    | ownedNonnull => rfl
    | ownedNullable => rfl
    | nullLiteral => rfl
    | ambiguous => exact absurd rfl hNeAmb
  simp [hNotEmpty, hAll, joinStatus_safe_left]

theorem prior_refusal_never_promotes_to_safe
    (declared : ReturnNullability)
    (exits : List ExitReturn) :
    wrapperVerdict .unknown declared exits = .unknown := by
  unfold wrapperVerdict
  cases allExitsSatisfy declared exits <;> rfl

/-! ## 5. Concrete negative and positive controls -/

/-- Negative control 1: forwarding a nullable allocator callee under `nonnull`
    fails closed with `.unknown` and triggers `SummaryConflict`. -/
theorem forward_nullable_callee_under_nonnull_is_unknown :
    wrapperVerdict .safe .nonnull [.ownedNullable] = .unknown ∧
    hasSummaryConflict .nonnull [.ownedNullable] = true := by
  constructor <;> rfl

/-- Positive control 1: the same forwarding wrapper certifies `.safe` under
    `nullable` with no summary conflict. -/
theorem forward_nullable_callee_under_nullable_is_safe :
    wrapperVerdict .safe .nullable [.ownedNullable] = .safe ∧
    hasSummaryConflict .nullable [.ownedNullable] = false := by
  constructor <;> rfl

/-- Negative control 2: returning `NULL` directly on an error path alongside
    a nonnull allocation under `nonnull` fails closed with `.unknown` and
    triggers `SummaryConflict`. -/
theorem direct_null_on_error_under_nonnull_is_unknown :
    wrapperVerdict .safe .nonnull [.nullLiteral, .ownedNonnull] = .unknown ∧
    hasSummaryConflict .nonnull [.nullLiteral, .ownedNonnull] = true := by
  constructor <;> rfl

/-- Positive control 2: the same error-returning wrapper certifies `.safe`
    under `nullable` with no summary conflict. -/
theorem direct_null_on_error_under_nullable_is_safe :
    wrapperVerdict .safe .nullable [.nullLiteral, .ownedNonnull] = .safe ∧
    hasSummaryConflict .nullable [.nullLiteral, .ownedNonnull] = false := by
  constructor <;> rfl

/-- Negative control 3: returning `NULL` on an error path and forwarding a
    nullable callee on the normal path under `nonnull` fails closed. -/
theorem null_on_error_and_nullable_callee_under_nonnull_is_unknown :
    wrapperVerdict .safe .nonnull [.nullLiteral, .ownedNullable] = .unknown ∧
    hasSummaryConflict .nonnull [.nullLiteral, .ownedNullable] = true := by
  constructor <;> rfl

/-- Positive control 3: the same wrapper certifies `.safe` under `nullable`. -/
theorem null_on_error_and_nullable_callee_under_nullable_is_safe :
    wrapperVerdict .safe .nullable [.nullLiteral, .ownedNullable] = .safe ∧
    hasSummaryConflict .nullable [.nullLiteral, .ownedNullable] = false := by
  constructor <;> rfl

/-- Negative control 4 (§5.3.1 corpus shape): a nullable wrapper with a prior
    refusal (`prefixStatus = .unknown`) stays `.unknown` under both `nonnull`
    and `nullable`. -/
theorem wrapper_with_prior_refusal_stays_unknown :
    wrapperVerdict .unknown .nonnull [.ownedNullable] = .unknown ∧
    wrapperVerdict .unknown .nullable [.ownedNullable] = .unknown := by
  constructor <;> rfl

/-- Packaged concrete conformance witness for `RETURN-CALL-NULLABLE-WRAPPER`. -/
theorem concrete_return_call_nullable_wrapper_witness :
    wrapperVerdict .safe .nonnull [.ownedNullable] = .unknown ∧
    wrapperVerdict .safe .nullable [.ownedNullable] = .safe ∧
    wrapperVerdict .safe .nonnull [.nullLiteral, .ownedNonnull] = .unknown ∧
    wrapperVerdict .safe .nullable [.nullLiteral, .ownedNonnull] = .safe ∧
    wrapperVerdict .safe .nonnull [.nullLiteral, .ownedNullable] = .unknown ∧
    wrapperVerdict .safe .nullable [.nullLiteral, .ownedNullable] = .safe ∧
    wrapperVerdict .unknown .nonnull [.ownedNullable] = .unknown ∧
    wrapperVerdict .unknown .nullable [.ownedNullable] = .unknown := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.ReturnCallNullableWrapper
