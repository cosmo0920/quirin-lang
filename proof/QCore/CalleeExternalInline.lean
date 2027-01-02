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
# External-linkage C99/C11 `inline` callee definitions
(card `W44-CALLEE-EXTERNAL-INLINE-DEFINITION`)

Formalizes the fail-closed conformance boundary for
`W44-CALLEE-EXTERNAL-INLINE-DEFINITION`: under C11 §6.7.4p7, a non-`static`
`inline` function definition (external linkage, e.g. `inline void f(void *p)
{ ... }`, `extern inline void f(void *p) { ... }`, `__inline__`, or a prior
file-scope `inline` declaration without a `static` definition) does not
guarantee that calls in this translation unit execute the visible inline body —
the translator or linker may resolve the call to an external definition from
another translation unit instead.

Consequently, the summary deriver must **never** publish a derived summary from
an external-linkage `inline` definition's body (whether unselected in a header
or selected in the translation unit). Callers of an uncontracted external
`inline` definition stay fail-closed (`Unknown`, never `Safe`). Only an
internal-linkage definition (`static` / `static inline`, without `extern`) or
an explicitly declared contract may supply a callee contract at the call site.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_callee_scope.rs` (`has_internal_linkage`,
  `is_external_inline_definition`, `derivation_scope`)
* `crates/qcore-c-gateway/src/legacy_summary.rs` (`derive_custody_summaries`
  filtering out `is_external_inline_definition` before building the derivation
  call graph and before `self_init_frames`)
* `crates/qcore-c-gateway/src/legacy_selection.rs` (`runs_this_body`)

Key invariants proved:
1. **Specifier classification:** bare `inline`, `extern inline`, and prior
   `inline` declarations without a `static` definition all satisfy
   `isExternalInlineDefinition = true`, whereas `static inline` satisfies
   `hasInternalLinkage = true` and `isExternalInlineDefinition = false`.
2. **Fail-closed summary suppression:** `admitsSummaryPublication` is always
   `false` for any external-linkage `inline` definition regardless of whether
   it is selected (`selected = true`) or unselected (`selected = false`).
3. **Fail-closed caller verdicts:** calling an uncontracted external `inline`
   or `extern inline` definition yields `SummarySource.none` and caller verdict
   `Verdict.unknown` (never `Verdict.safe`).
4. **Positive controls:**
   * A `static inline` definition (internal linkage) admits summary publication
     under both selected and unselected scopes; once validated, its caller
     certifies `Verdict.safe`.
   * An explicitly declared contract still governs call sites even when the
     visible definition is an external-linkage `inline` definition.
5. **C11 §6.7.4p7 soundness witness:** when an external definition at link time
   differs from the inline body visible in the translation unit, publishing a
   summary from the inline body would be unsound; refusing publication keeps
   the caller fail-closed (`Unknown`).
-/

namespace QCore.CalleeExternalInline

/-! ## 1. Declaration specifier and linkage classification -/

/-- Conservative specifier facts read from a function definition and its
    file-scope declarations in the translation unit, mirroring
    `legacy_callee_scope::{has_internal_linkage, is_external_inline_definition}`. -/
structure SpecifierProfile where
  /-- `static` present on the definition's own declaration specifiers. -/
  hasStatic : Bool
  /-- `extern` present on the definition's own declaration specifiers. -/
  hasExtern : Bool
  /-- `inline`, `__inline`, or `__inline__` present on the definition itself. -/
  hasInlineDef : Bool
  /-- `inline`, `__inline`, or `__inline__` present on an earlier file-scope
      declaration of the same function in this translation unit. -/
  hasInlinePriorDecl : Bool
  deriving DecidableEq, Repr

/-- Mirror of `legacy_callee_scope::has_internal_linkage`:
    `static` present and `extern` absent on the definition's own specifiers. -/
def hasInternalLinkage (p : SpecifierProfile) : Bool :=
  p.hasStatic && !p.hasExtern

/-- Whether any `inline` / `__inline` / `__inline__` spelling appears on the
    definition or a file-scope declaration of the function. -/
def isInlineSpelled (p : SpecifierProfile) : Bool :=
  p.hasInlineDef || p.hasInlinePriorDecl

/-- Mirror of `legacy_callee_scope::is_external_inline_definition`:
    an `inline`-spelled definition whose own specifiers do not establish
    internal linkage (`static` without `extern`). -/
def isExternalInlineDefinition (p : SpecifierProfile) : Bool :=
  isInlineSpelled p && !hasInternalLinkage p

/-- Combined admission gate for deriving and publishing a custody summary from
    a definition's body across both `derivation_scope` (`selected = false`
    requires `hasInternalLinkage`) and `derive_custody_summaries` (refuses
    `isExternalInlineDefinition` even when `selected = true`). -/
def admitsSummaryPublication (selected : Bool) (p : SpecifierProfile) : Bool :=
  (selected || hasInternalLinkage p) && !isExternalInlineDefinition p

/-! ### Canonical C11 specifier profiles -/

/-- `inline void f(void *p) { ... }` (C11 §6.7.4p7 inline definition, external linkage). -/
def profileBareInline : SpecifierProfile :=
  { hasStatic := false, hasExtern := false, hasInlineDef := true, hasInlinePriorDecl := false }

/-- `extern inline void f(void *p) { ... }` (external linkage, inline). -/
def profileExternInline : SpecifierProfile :=
  { hasStatic := false, hasExtern := true, hasInlineDef := true, hasInlinePriorDecl := false }

/-- `inline void f(void *p); void f(void *p) { ... }` (prior `inline` decl, no `static`). -/
def profilePriorInlineDecl : SpecifierProfile :=
  { hasStatic := false, hasExtern := false, hasInlineDef := false, hasInlinePriorDecl := true }

/-- `static inline void f(void *p) { ... }` (internal linkage, C11 §6.2.2p3). -/
def profileStaticInline : SpecifierProfile :=
  { hasStatic := true, hasExtern := false, hasInlineDef := true, hasInlinePriorDecl := false }

/-- `static void f(void *p) { ... }` (internal linkage, non-inline). -/
def profileStaticPlain : SpecifierProfile :=
  { hasStatic := true, hasExtern := false, hasInlineDef := false, hasInlinePriorDecl := false }

/-- `void f(void *p) { ... }` (ordinary external definition, non-inline). -/
def profilePlainExternal : SpecifierProfile :=
  { hasStatic := false, hasExtern := false, hasInlineDef := false, hasInlinePriorDecl := false }

theorem bare_inline_is_external_inline :
    isExternalInlineDefinition profileBareInline = true := rfl

theorem extern_inline_is_external_inline :
    isExternalInlineDefinition profileExternInline = true := rfl

theorem prior_inline_decl_without_static_is_external_inline :
    isExternalInlineDefinition profilePriorInlineDecl = true := rfl

theorem static_inline_has_internal_linkage :
    hasInternalLinkage profileStaticInline = true := rfl

theorem static_inline_not_external_inline :
    isExternalInlineDefinition profileStaticInline = false := rfl

theorem external_inline_never_admits_summary_publication
    (selected : Bool) (p : SpecifierProfile)
    (hExt : isExternalInlineDefinition p = true) :
    admitsSummaryPublication selected p = false := by
  simp [admitsSummaryPublication, hExt]

theorem unselected_non_static_never_admits_summary_publication
    (p : SpecifierProfile) (hNotInt : hasInternalLinkage p = false) :
    admitsSummaryPublication false p = false := by
  simp [admitsSummaryPublication, hNotInt]

theorem admitted_unselected_always_internal_linkage
    (p : SpecifierProfile) (hAdmit : admitsSummaryPublication false p = true) :
    hasInternalLinkage p = true := by
  unfold admitsSummaryPublication at hAdmit
  cases hi : hasInternalLinkage p <;> simp_all

theorem static_inline_admits_summary_publication (selected : Bool) :
    admitsSummaryPublication selected profileStaticInline = true := by
  cases selected <;> rfl

/-! ## 2. Verdict lattice, summary publication, and caller evaluation -/

/-- Three-valued custody verdict (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Monotone join (`Safe < Unknown < Unsafe`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem joinVerdict_unknown_left (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unknown_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_safe_safe :
    joinVerdict .safe .safe = .safe := rfl

/-- Source of the callee contract in force at a call site in
    `CustodyDerivation::environment`. -/
inductive SummarySource where
  /-- No contract in force (`call to uncontracted function`). -/
  | none
  /-- Explicitly declared contract in `ResourceContracts`. -/
  | explicitContract
  /-- Validated body summary derived by `derive_custody_summaries`. -/
  | derivedBodySummary
  deriving DecidableEq, Repr

/-- Which contract source governs a call site after `derive_custody_summaries`. -/
def effectiveContract (hasExplicitContract : Bool) (selected : Bool)
    (p : SpecifierProfile) (bodyValidates : Bool) : SummarySource :=
  if hasExplicitContract then
    .explicitContract
  else if admitsSummaryPublication selected p && bodyValidates then
    .derivedBodySummary
  else
    .none

/-- Caller verdict for one call site given the effective contract source and
    whether the caller's custody obligations discharge under that contract. -/
def callerVerdict (src : SummarySource) (callerObligationsMet : Bool) : Verdict :=
  match src with
  | .none => .unknown
  | .explicitContract => if callerObligationsMet then .safe else .unsafe_
  | .derivedBodySummary => if callerObligationsMet then .safe else .unsafe_

theorem uncontracted_external_inline_publishes_no_summary
    (selected : Bool) (p : SpecifierProfile) (bodyValidates : Bool)
    (hExt : isExternalInlineDefinition p = true) :
    effectiveContract false selected p bodyValidates = .none := by
  simp [effectiveContract, admitsSummaryPublication, hExt]

theorem uncontracted_external_inline_caller_is_unknown
    (selected : Bool) (p : SpecifierProfile)
    (bodyValidates callerObligationsMet : Bool)
    (hExt : isExternalInlineDefinition p = true) :
    callerVerdict (effectiveContract false selected p bodyValidates) callerObligationsMet =
      .unknown := by
  simp [uncontracted_external_inline_publishes_no_summary selected p bodyValidates hExt,
        callerVerdict]

theorem uncontracted_external_inline_caller_never_safe
    (selected : Bool) (p : SpecifierProfile)
    (bodyValidates callerObligationsMet : Bool)
    (hExt : isExternalInlineDefinition p = true) :
    callerVerdict (effectiveContract false selected p bodyValidates) callerObligationsMet ≠
      .safe := by
  rw [uncontracted_external_inline_caller_is_unknown selected p bodyValidates
        callerObligationsMet hExt]
  decide

theorem uncontracted_extern_inline_caller_is_unknown
    (selected : Bool) (bodyValidates callerObligationsMet : Bool) :
    callerVerdict (effectiveContract false selected profileExternInline bodyValidates)
      callerObligationsMet = .unknown :=
  uncontracted_external_inline_caller_is_unknown selected profileExternInline
    bodyValidates callerObligationsMet extern_inline_is_external_inline

theorem uncontracted_extern_inline_caller_never_safe
    (selected : Bool) (bodyValidates callerObligationsMet : Bool) :
    callerVerdict (effectiveContract false selected profileExternInline bodyValidates)
      callerObligationsMet ≠ .safe :=
  uncontracted_external_inline_caller_never_safe selected profileExternInline
    bodyValidates callerObligationsMet extern_inline_is_external_inline

theorem explicit_contract_governs_even_external_inline
    (selected : Bool) (p : SpecifierProfile) (bodyValidates : Bool) :
    effectiveContract true selected p bodyValidates = .explicitContract := rfl

theorem static_inline_validated_publishes_summary (selected : Bool) :
    effectiveContract false selected profileStaticInline true = .derivedBodySummary := by
  cases selected <;> rfl

theorem static_inline_caller_certifies_safe (selected : Bool) :
    callerVerdict (effectiveContract false selected profileStaticInline true) true = .safe := by
  cases selected <;> rfl

/-! ## 3. C11 §6.7.4p7 link-time replacement semantics -/

/-- Abstract custody effect of a callee body at runtime. -/
inductive RuntimeEffect where
  /-- Releases the formal pointer argument (`q_free(p)`). -/
  | releasesFormal
  /-- Borrows the formal pointer argument without releasing it (`r_borrow_code(p)`). -/
  | borrowsFormal
  deriving DecidableEq, Repr

/-- Under C11 §6.7.4p7, a call to a `static` definition in this translation unit
    can only execute `tuBody`, whereas a call to an external-linkage `inline`
    definition may execute either `tuBody` or `externalDef` supplied by another
    translation unit at link time. -/
def callMayRun (p : SpecifierProfile) (tuBody externalDef actualRun : RuntimeEffect) : Prop :=
  if isExternalInlineDefinition p then
    actualRun = tuBody ∨ actualRun = externalDef
  else
    actualRun = tuBody

/-- Soundness witness for C11 §6.7.4p7: for a bare `inline` definition whose
    visible body releases `p` (`q_free(p)`) while another translation unit's
    external definition only borrows `p`, a call in this unit may execute the
    borrowing external definition (leaving `p` leaked), yet our fail-closed rule
    publishes no summary and keeps the caller `Unknown` (never `Safe`). -/
theorem c11_6_7_4_p7_replacement_witness (selected : Bool) :
    callMayRun profileBareInline .releasesFormal .borrowsFormal .borrowsFormal ∧
    effectiveContract false selected profileBareInline true = .none ∧
    callerVerdict (effectiveContract false selected profileBareInline true) true = .unknown := by
  refine ⟨?_, ?_, ?_⟩
  · simp [callMayRun, isExternalInlineDefinition, isInlineSpelled, hasInternalLinkage,
          profileBareInline]
  · exact uncontracted_external_inline_publishes_no_summary selected profileBareInline true
      bare_inline_is_external_inline
  · exact uncontracted_external_inline_caller_is_unknown selected profileBareInline true true
      bare_inline_is_external_inline

/-! ## 4. Concrete conformance witness -/

/-- Concrete witness covering all specifier forms (`inline`, `extern inline`,
    prior `inline` declaration, `static inline` selected and unselected, and
    explicitly contracted external `inline`). -/
theorem concrete_external_inline_boundary_witness :
    isExternalInlineDefinition profileBareInline = true ∧
    isExternalInlineDefinition profileExternInline = true ∧
    isExternalInlineDefinition profilePriorInlineDecl = true ∧
    isExternalInlineDefinition profileStaticInline = false ∧
    callerVerdict (effectiveContract false true profileBareInline true) true = .unknown ∧
    callerVerdict (effectiveContract false false profileBareInline true) true = .unknown ∧
    callerVerdict (effectiveContract false true profileExternInline true) true = .unknown ∧
    callerVerdict (effectiveContract false false profileExternInline true) true = .unknown ∧
    callerVerdict (effectiveContract false true profilePriorInlineDecl true) true = .unknown ∧
    callerVerdict (effectiveContract false true profileStaticInline true) true = .safe ∧
    callerVerdict (effectiveContract false false profileStaticInline true) true = .safe ∧
    callerVerdict (effectiveContract true true profileBareInline true) true = .safe := by
  decide

end QCore.CalleeExternalInline
