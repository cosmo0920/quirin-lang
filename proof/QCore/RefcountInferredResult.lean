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
# Inferred reference-result summary boundary
(card REFCOUNT-INFERRED-REFERENCE-RESULT, contract spec §C04.17, §C04.6 rule 7)

Formalizes the fail-closed conformance boundary ensuring that no W4 derived
summary publishes a reference-counted result, corresponding to:

* `crates/qcore-c-gateway/src/legacy_summary.rs` (`propose_result`, `out_mode`,
  `reallocation_exit`, `result_matches`)
* `crates/qcore-c-gateway/src/legacy_reference_count.rs` (`custody_contract`,
  `reserved_site`, `apply`)
* `crates/qcore-schemas/src/contract.rs` (`ResourceKind::is_heap`)

Key invariants proved:
1. **No inferred reference result (`proposeResult`)**: any exit observation
   returning a `ResourceKind.reference` (or any non-heap kind) causes
   `proposeResult` to return `none`, so no derived summary is published.
2. **No inferred reference out-slot (`outMode`)**: any out-slot observation
   delivering a `ResourceKind.reference` (or any non-heap kind) causes
   `outMode` to return `none`.
3. **Validation gate (`resultMatches`)**: an inferred `Owned` contract (which
   defaults to `ResourceKind.heap`) never validates an exit returning a
   `ResourceKind.reference` site, and a neutral `None` contract never validates
   an exit returning any site.
4. **Wrapper callers stay fail-closed (`Unknown`, never `Safe`)**: a local
   helper `static void *wrap_keep(void *p) { return ref_keep(p); }` publishes
   no summary (`.uncontracted`), so both
   `void subject(void *p) { void *q = wrap_keep(p); ref_drop(q); }` and
   `void subject(void *p) { (void)wrap_keep(p); }` stay `Unknown` (never `Safe`).
5. **Why a neutral fallback would be unsound**: if `wrap_keep` were published
   with a neutral (`None`) summary, a caller discarding the returned reference
   would certify `Safe` despite leaking the kept reference in concrete execution.
6. **Positive controls**: a direct contracted `ref_keep(p)` followed by
   `ref_drop(q)` executes without leak and certifies `Safe`; a direct
   `ref_keep(p)` without `ref_drop` reports `Unsafe` (leak); and a heap-kinded
   wrapper still proposes an `Owned` heap summary.
7. **Master fail-closed soundness**: for any body returning a reference site on
   some exit, summary publication yields `.uncontracted`, every caller verdict
   stays `.unknown` (never `.safe`), and no concrete leak can be certified `Safe`.
-/

namespace QCore.RefcountInferredResult

/-! ## Resource kinds, exit observations, and verdicts -/

/-- Subset of `qcore_schemas::contract::ResourceKind` distinguishing heap
    allocations from reference-counted handles and other non-heap kinds. -/
inductive ResourceKind where
  | heap
  | reference
  | descriptor
  | stream
  | otherNonHeap
  deriving DecidableEq, Repr

/-- Mirrors `ResourceKind::is_heap` in `crates/qcore-schemas/src/contract.rs`. -/
def ResourceKind.isHeap : ResourceKind → Bool
  | .heap => true
  | .reference | .descriptor | .stream | .otherNonHeap => false

/-- Mirrors `SiteDisposition` in `crates/qcore-c-gateway/src/legacy_summary.rs`. -/
inductive SiteDisposition where
  | live
  | released
  | escaped
  | contained
  | absent
  | mixed
  deriving DecidableEq, Repr

/-- Mirrors `ReturnedValue` in `crates/qcore-c-gateway/src/legacy_summary.rs`. -/
inductive ReturnedValue where
  | none_
  | null_
  | ambiguous
  | derived
  | site (isParam : Bool) (nullable : Bool) (disp : SiteDisposition) (kind : ResourceKind)
  deriving DecidableEq, Repr

/-- Mirrors `OutSlotValue` in `crates/qcore-c-gateway/src/legacy_summary.rs`. -/
inductive OutSlotValue where
  | unwritten
  | null_
  | ambiguous
  | site (nullable : Bool) (disp : SiteDisposition) (kind : ResourceKind)
  deriving DecidableEq, Repr

/-- Return mode that `propose_result` can emit (`ResourceReturnMode::None` or
    heap-kinded `ResourceReturnMode::Owned { nullable }`). -/
inductive ProposedReturn where
  | none_
  | owned (nullable : Bool)
  deriving DecidableEq, Repr

/-- Three-valued gateway verdict for a caller function. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Concrete runtime outcome of a caller that acquires a kept reference. -/
inductive ConcreteOutcome where
  | ok
  | leak
  deriving DecidableEq, Repr

/-! ## Summary proposal and validation gates (`legacy_summary.rs`) -/

/-- Step function for `propose_result` over a list of exit observations:
    accumulates `(returnsNothing, returnedSitesNullable)`. -/
def proposeResultAux :
    List ReturnedValue → Bool → List Bool → Option ProposedReturn
  | [], _, [] => some .none_
  | [], returnsNothing, returned =>
      some (.owned (returnsNothing || returned.any id))
  | obs :: rest, returnsNothing, returned =>
      match obs with
      | .ambiguous | .derived => none
      | .none_ | .null_ => proposeResultAux rest true returned
      | .site isParam nullable disp kind =>
          if isParam || disp != .escaped || !kind.isHeap then
            none
          else
            proposeResultAux rest returnsNothing (nullable :: returned)

/-- Mirrors `propose_result` in `crates/qcore-c-gateway/src/legacy_summary.rs`. -/
def proposeResult (observations : List ReturnedValue) : Option ProposedReturn :=
  proposeResultAux observations false []

/-- Step function for `out_mode` over a list of out-slot observations:
    accumulates `(nullable, delivered)`. -/
def outModeAux : List OutSlotValue → Bool → Bool → Option Bool
  | [], nullable, delivered => if delivered then some nullable else none
  | obs :: rest, nullable, delivered =>
      match obs with
      | .site siteNullable disp kind =>
          if siteNullable || disp != .live || !kind.isHeap then
            none
          else
            outModeAux rest nullable true
      | .null_ => outModeAux rest true delivered
      | .unwritten | .ambiguous => none

/-- Mirrors `out_mode` in `crates/qcore-c-gateway/src/legacy_summary.rs`. -/
def outMode (observations : List OutSlotValue) : Option Bool :=
  outModeAux observations false false

/-- Mirrors `result_matches` in `crates/qcore-c-gateway/src/legacy_summary.rs`
    for `None` and `Owned` return modes against a declared `resultKind`
    (which `ResourceFunctionContract::new` fixes to `.heap` for inferred
    summaries). -/
def resultMatches (resultKind : ResourceKind) (mode : ProposedReturn)
    (ret : ReturnedValue) : Bool :=
  match mode with
  | .none_ =>
      match ret with
      | .none_ | .null_ => true
      | _ => false
  | .owned nullable =>
      match ret with
      | .none_ | .null_ => nullable
      | .ambiguous | .derived => false
      | .site isParam siteNullable disp kind =>
          kind == resultKind && !isParam && disp == .escaped && (nullable || !siteNullable)

/-! ## Wrapper summary publication and caller evaluation -/

/-- Effective callee contract seen by a caller of a helper or declared API. -/
inductive CalleeContract where
  /-- Explicitly declared `resource_reference_kept` or `resource_return_kind(reference)`. -/
  | declaredReference
  /-- W4 derived summary published by `legacy_summary.rs` (always heap-kinded if `owned`). -/
  | inferred (ret : ProposedReturn)
  /-- No summary published and no declaration: uncontracted call (`Unknown`). -/
  | uncontracted
  deriving DecidableEq, Repr

/-- Summary publication for a local wrapper whose exits produce `observations`. -/
def publishWrapperSummary (observations : List ReturnedValue) : CalleeContract :=
  match proposeResult observations with
  | some ret => .inferred ret
  | none => .uncontracted

/-- Concrete runtime outcome for a caller of `wrap_keep` (or direct `ref_keep`):
    the call increments the reference count by 1, so dropping it balances (`ok`)
    while discarding it leaks (`leak`). -/
def concreteWrapKeepCaller (dropsResult : Bool) : ConcreteOutcome :=
  if dropsResult then .ok else .leak

/-- Gateway verdict for a caller that invokes a `wrap_keep`-like callee with
    effective contract `c` and either drops the returned pointer (`dropsResult = true`)
    or discards it (`dropsResult = false`). -/
def callerVerdict (c : CalleeContract) (dropsResult : Bool) : Verdict :=
  match c with
  | .uncontracted => .unknown
  | .declaredReference => if dropsResult then .safe else .unsafe_
  | .inferred .none_ => if dropsResult then .unknown else .safe
  | .inferred (.owned _) => if dropsResult then .unknown else .unsafe_

/-- The single exit observation produced by
    `static void *wrap_keep(void *p) { return ref_keep(p); }`:
    `ref_keep` mints a non-parameter, non-null, escaped `ResourceKind.reference` site. -/
def wrapKeepExit : ReturnedValue :=
  .site false false .escaped .reference

/-! ## Helper lemmas for `proposeResult` and `outMode` -/

private theorem proposeResultAux_none_on_non_heap
    (obs : List ReturnedValue) (rn : Bool) (ret : List Bool)
    (h : ∃ isParam nl disp kind,
      ReturnedValue.site isParam nl disp kind ∈ obs ∧ kind.isHeap = false) :
    proposeResultAux obs rn ret = none := by
  induction obs generalizing rn ret with
  | nil =>
      rcases h with ⟨_, _, _, _, hmem, _⟩
      cases hmem
  | cons hd tl ih =>
      rcases h with ⟨isParam, nl, disp, kind, hmem, hnonheap⟩
      cases hmem with
      | head =>
          simp [proposeResultAux, hnonheap]
      | tail _ htl =>
          cases hd with
          | ambiguous => rfl
          | derived => rfl
          | none_ =>
              exact ih true ret ⟨isParam, nl, disp, kind, htl, hnonheap⟩
          | null_ =>
              exact ih true ret ⟨isParam, nl, disp, kind, htl, hnonheap⟩
          | site ip n d k =>
              simp only [proposeResultAux]
              by_cases hcond : (ip || d != SiteDisposition.escaped || !k.isHeap) = true
              · simp [hcond]
              · simp [hcond]
                exact ih rn (n :: ret) ⟨isParam, nl, disp, kind, htl, hnonheap⟩

private theorem outModeAux_none_on_non_heap
    (obs : List OutSlotValue) (nl del : Bool)
    (h : ∃ snl disp kind,
      OutSlotValue.site snl disp kind ∈ obs ∧ kind.isHeap = false) :
    outModeAux obs nl del = none := by
  induction obs generalizing nl del with
  | nil =>
      rcases h with ⟨_, _, _, hmem, _⟩
      cases hmem
  | cons hd tl ih =>
      rcases h with ⟨snl, disp, kind, hmem, hnonheap⟩
      cases hmem with
      | head =>
          simp [outModeAux, hnonheap]
      | tail _ htl =>
          cases hd with
          | unwritten => rfl
          | ambiguous => rfl
          | null_ =>
              exact ih true del ⟨snl, disp, kind, htl, hnonheap⟩
          | site sn d k =>
              simp only [outModeAux]
              by_cases hcond : (sn || d != SiteDisposition.live || !k.isHeap) = true
              · simp [hcond]
              · simp [hcond]
                exact ih nl true ⟨snl, disp, kind, htl, hnonheap⟩

/-! ## Core theorems: no derived summary publishes a reference result -/

/-- Any body with an exit returning a non-heap site (including `reference`) is
    declined by `proposeResult` (`none`). -/
theorem propose_result_rejects_all_non_heap
    (obs : List ReturnedValue)
    (h : ∃ isParam nl disp kind,
      ReturnedValue.site isParam nl disp kind ∈ obs ∧ kind.isHeap = false) :
    proposeResult obs = none :=
  proposeResultAux_none_on_non_heap obs false [] h

/-- Specifically, any body returning a `ResourceKind.reference` site on any exit
    is declined by `proposeResult` (`none`). -/
theorem propose_result_rejects_reference_site
    (obs : List ReturnedValue) (isParam nl : Bool) (disp : SiteDisposition)
    (hmem : ReturnedValue.site isParam nl disp .reference ∈ obs) :
    proposeResult obs = none :=
  propose_result_rejects_all_non_heap obs ⟨isParam, nl, disp, .reference, hmem, rfl⟩

/-- Any out-slot observation delivering a `ResourceKind.reference` site is
    declined by `outMode` (`none`). -/
theorem out_mode_rejects_reference_slot
    (obs : List OutSlotValue) (snl : Bool) (disp : SiteDisposition)
    (hmem : OutSlotValue.site snl disp .reference ∈ obs) :
    outMode obs = none :=
  outModeAux_none_on_non_heap obs false false ⟨snl, disp, .reference, hmem, rfl⟩

/-- The validation gate (`resultMatches`) with default heap `resultKind` never
    accepts an exit returning a `ResourceKind.reference` site under any
    proposed return mode (`none_` or `owned`). -/
theorem inferred_return_never_matches_reference_exit
    (mode : ProposedReturn) (isParam siteNull : Bool) (disp : SiteDisposition) :
    resultMatches .heap mode (.site isParam siteNull disp .reference) = false := by
  cases mode <;> simp [resultMatches]

/-! ## Negative fail-closed control theorems -/

/-- `static void *wrap_keep(void *p) { return ref_keep(p); }` publishes NO
    summary (`.uncontracted`). -/
theorem wrap_keep_publishes_no_summary :
    publishWrapperSummary [wrapKeepExit] = .uncontracted := by
  decide

/-- Caller `void subject(void *p) { void *q = wrap_keep(p); ref_drop(q); }`
    stays `Unknown` (never `Safe`). -/
theorem wrap_keep_caller_with_drop_stays_unknown :
    callerVerdict (publishWrapperSummary [wrapKeepExit]) true = .unknown ∧
      callerVerdict (publishWrapperSummary [wrapKeepExit]) true ≠ .safe := by
  decide

/-- Caller `void subject(void *p) { (void)wrap_keep(p); }` stays `Unknown`
    (never `Safe`), while concrete execution leaks the kept reference. -/
theorem wrap_keep_caller_discarding_result_stays_unknown :
    concreteWrapKeepCaller false = .leak ∧
      callerVerdict (publishWrapperSummary [wrapKeepExit]) false = .unknown ∧
      callerVerdict (publishWrapperSummary [wrapKeepExit]) false ≠ .safe := by
  decide

/-- For every caller pattern (dropping or discarding), a caller of `wrap_keep`
    stays `Unknown` and is never certified `Safe`. -/
theorem wrap_keep_caller_never_safe (dropsResult : Bool) :
    callerVerdict (publishWrapperSummary [wrapKeepExit]) dropsResult = .unknown ∧
      callerVerdict (publishWrapperSummary [wrapKeepExit]) dropsResult ≠ .safe := by
  cases dropsResult <;> decide

/-- Soundness rationale: publishing a neutral (`None`) summary for `wrap_keep`
    would be unsound because discarding the returned reference would certify
    `Safe` while leaking in concrete execution. -/
theorem neutral_summary_for_wrap_keep_would_be_unsound :
    callerVerdict (.inferred .none_) false = .safe ∧
      concreteWrapKeepCaller false = .leak := by
  decide

/-! ## Positive control theorems -/

/-- Direct contracted `void *q = ref_keep(p); ref_drop(q);` executes cleanly
    (`ok`) and certifies `Safe`. -/
theorem direct_keep_then_drop_is_safe :
    concreteWrapKeepCaller true = .ok ∧
      callerVerdict .declaredReference true = .safe := by
  decide

/-- Direct contracted `(void)ref_keep(p);` without a matching `ref_drop` leaks
    in concrete execution and reports `Unsafe` (never `Safe`). -/
theorem direct_keep_without_drop_is_unsafe :
    concreteWrapKeepCaller false = .leak ∧
      callerVerdict .declaredReference false = .unsafe_ ∧
      callerVerdict .declaredReference false ≠ .safe := by
  decide

/-- Positive heap control: a local helper returning a fresh escaped heap site
    still proposes an `Owned` summary (`nullable = false`). -/
theorem heap_wrapper_proposes_owned_summary :
    proposeResult [.site false false .escaped .heap] = some (.owned false) := by
  decide

/-! ## Master fail-closed soundness theorem -/

/-- **Master fail-closed soundness**: for any wrapper whose exit observations
    include a `ResourceKind.reference` site, summary publication yields
    `.uncontracted`, so every caller verdict is `.unknown` (never `.safe`) —
    in particular, no concrete reference leak can ever be certified `Safe`. -/
theorem soundness_fail_closed
    (obs : List ReturnedValue) (isParam nl : Bool) (disp : SiteDisposition)
    (hmem : ReturnedValue.site isParam nl disp .reference ∈ obs)
    (dropsResult : Bool) :
    publishWrapperSummary obs = .uncontracted ∧
      callerVerdict (publishWrapperSummary obs) dropsResult = .unknown ∧
      callerVerdict (publishWrapperSummary obs) dropsResult ≠ .safe := by
  have hnone : proposeResult obs = none :=
    propose_result_rejects_reference_site obs isParam nl disp hmem
  simp [publishWrapperSummary, hnone, callerVerdict]

end QCore.RefcountInferredResult
