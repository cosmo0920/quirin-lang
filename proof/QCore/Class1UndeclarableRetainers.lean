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

import QCore.RetainedBy
import QCore.RetentionGuard

/-!
# Fail-closed enforcement for undeclarable class-1 retainers (card CLASS1-UNDECLARABLE-RETAINERS)

Models the loader's total-or-reject acceptance checks
(`crates/qcore-contract/src/contract_loader.rs` and
`crates/qcore-contract/src/contract_retained_by.rs`) together with route G's
fail-closed handling (`crates/qcore-c-gateway/src/retained_by.rs` and
`crates/qcore-c-gateway/src/legacy_retained_by.rs`) for the four undeclarable
class-1 retainer shapes registered by `CALLEE-RETENTION-CLASS1`:

1. **Retention beside a return-code disposition or literal-argument premise**
   (e.g. `add_item_to_object`, combining `resource_retained_by` with
   `resource_on_return` / `is_relational` or `resource_arg_literal`);
2. **Multiple-holder / duplicate retention** (a single parameter retained by
   more than one holder in the same declaration);
3. **Mismatched nullability, non-`result` nullable qualifier, or non-borrowed /
   non-depth-one parameter** (e.g. `resource_retained_by(p, result)` beside
   `resource_return_owned(nullable)`, `resource_retained_by(p, h, nullable)`,
   or retaining an owned/released/scalar parameter);
4. **Indirect, unpartitioned, or non-static global retention** (a
   non-partitioning guard or guard on a path/descriptor retention rejected by
   the loader, or at call sites an indirect holder `&x->field` / `global`
   holder with a non-static retained pointer decided `Undecided` → `Unknown`).

## What is proved

* A retaining declaration is **never** placed into the plain `Borrowed`
  function map (`retaining_never_loads_as_plain`).
* Every loader-undeclarable shape is rejected (`loadDecl = .rejected`), and
  calling a rejected/uncontracted callee yields `Unknown`, never `Safe`.
* At call sites, a non-static pointer retained in `global` or a foreign /
  indirect holder is always `Decision.undecided` → `Unknown`.
* A declarable `resource_retained_by(p, h)` positive control loads into the
  withheld retaining table (never plain `Borrowed`) and discharges `Safe` when
  the holder is reset before the retained pointer is released.
-/

namespace QCore.Class1UndeclarableRetainers

open QCore.RetainedBy (Decision Holder Retained)
open QCore.RetentionGuard (Guard)

/-- The four undeclarable class-1 retainer shapes. -/
inductive UndeclarableShape where
  | retentionBesideDisposition
  | multipleHolders
  | mismatchedNullabilityOrMode
  | indirectOrUnpartitionedRetention
  deriving DecidableEq, Repr

/-- Loader-level declaration shape for a function that may carry
`resource_retained_by` clauses (`contract_loader.rs` and
`contract_retained_by.rs`). -/
structure LoaderDecl where
  /-- Whether the declaration carries any `resource_retained_by` clause. -/
  hasRetention : Bool
  /-- Whether the declaration also carries a return-code disposition
  (`is_relational`, e.g. `resource_on_return`). -/
  isRelational : Bool
  /-- Whether the declaration also carries a literal-argument premise
  (`resource_arg_literal`). -/
  hasLiteralArgPremise : Bool
  /-- Whether any parameter is retained more than once (multiple holders). -/
  duplicateRetained : Bool
  /-- Whether every retained parameter is a `resource_borrowed` depth-one
  pointer (or a valid unguarded `i32` descriptor). -/
  retainedValid : Bool
  /-- Whether every holder is valid (distinct borrowed depth-one parameter,
  `global`, or `result` with matching `resource_return_owned` nullability, and
  `nullable` only on `result`). -/
  holderValid : Bool
  /-- Whether every guard (if present) names a distinct integer parameter and
  strictly partitions its range (`guard_partitions`), with no guard on a path
  holder or descriptor. -/
  guardValid : Bool
  deriving DecidableEq, Repr

/-- Outcome of `load_resource_contract_sources` for one declaration. -/
inductive LoadOutcome where
  | rejected
  | loadedPlain
  | loadedRetainingWithheld
  deriving DecidableEq, Repr

/-- Abstract model of `contract_loader.rs` + `contract_retained_by.rs`.
A declaration carrying any retention clause is either rejected or installed
only in the withheld retaining table (`loadedRetainingWithheld`), never in the
plain function map (`loadedPlain`). -/
def loadDecl (d : LoaderDecl) : LoadOutcome :=
  if !d.hasRetention then
    .loadedPlain
  else if d.isRelational || d.hasLiteralArgPremise || d.duplicateRetained ||
      !d.retainedValid || !d.holderValid || !d.guardValid then
    .rejected
  else
    .loadedRetainingWithheld

/-- Fail-closed gateway verdict for a call to a class-1 retainer. -/
inductive GatewayVerdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Call-site verdict when invoking a callee whose declaration produced `lo`
and whose retention decision (when loaded) is `dec`. A rejected/uncontracted
callee or an `undecided` retention always yields `unknown`; a plain-map entry
is never reachable for a retaining declaration. -/
def callVerdict (lo : LoadOutcome) (dec : Decision) (releasedWhileHeld : Bool)
    (holderEscapesAtExit : Bool) : GatewayVerdict :=
  match lo with
  | .rejected => .unknown
  | .loadedPlain => .safe
  | .loadedRetainingWithheld =>
    match dec with
    | .undecided => .unknown
    | .outlives => .safe
    | .record _ _ =>
      if releasedWhileHeld || holderEscapesAtExit then .unknown else .safe

/-! ## Loader invariants -/

/-- A retaining declaration is never placed in the plain function map
(it can never be silently discharged as plain `Borrowed`). -/
theorem retaining_never_loads_as_plain (d : LoaderDecl)
    (h : d.hasRetention = true) : loadDecl d ≠ .loadedPlain := by
  unfold loadDecl
  simp only [h, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
  split <;> decide

/-- Shape 1a: a retention beside a return-code disposition (`is_relational`,
e.g. `add_item_to_object`) is rejected by the loader. -/
theorem retention_beside_disposition_rejected (d : LoaderDecl)
    (hRet : d.hasRetention = true) (hRel : d.isRelational = true) :
    loadDecl d = .rejected := by
  simp [loadDecl, hRet, hRel]

/-- Shape 1b: a retention beside a literal-argument premise is rejected by the
loader. -/
theorem retention_beside_literal_premise_rejected (d : LoaderDecl)
    (hRet : d.hasRetention = true) (hLit : d.hasLiteralArgPremise = true) :
    loadDecl d = .rejected := by
  simp [loadDecl, hRet, hLit]

/-- Shape 2: retaining one parameter in multiple holders is rejected by the
loader. -/
theorem multiple_holders_rejected (d : LoaderDecl)
    (hRet : d.hasRetention = true) (hDup : d.duplicateRetained = true) :
    loadDecl d = .rejected := by
  simp [loadDecl, hRet, hDup]

/-- Shape 3: a non-borrowed/non-depth-one retained parameter or an invalid /
mismatched-nullability holder is rejected by the loader. -/
theorem mismatched_nullability_or_mode_rejected (d : LoaderDecl)
    (hRet : d.hasRetention = true)
    (hBad : d.retainedValid = false ∨ d.holderValid = false) :
    loadDecl d = .rejected := by
  rcases hBad with hR | hH
  · simp [loadDecl, hRet, hR]
  · simp [loadDecl, hRet, hH]

/-- Shape 4a: an invalid or non-partitioning guard (or a guard on a path
holder / descriptor) is rejected by the loader. -/
theorem invalid_guard_rejected (d : LoaderDecl)
    (hRet : d.hasRetention = true) (hGuard : d.guardValid = false) :
    loadDecl d = .rejected := by
  simp [loadDecl, hRet, hGuard]

/-! ## Gateway call-site fail-closed theorems -/

/-- A rejected (hence uncontracted) retainer always yields `unknown`, never
`safe`. -/
theorem rejected_retainer_is_unknown (dec : Decision) (rel esc : Bool) :
    callVerdict .rejected dec rel esc = .unknown := rfl

/-- Shape 4b: retaining a non-static pointer in `global` (e.g.
`cJSON_ParseWithLengthOpts` with a formal or heap buffer) is always
`undecided` and yields `unknown`. -/
theorem global_holder_non_static_is_unknown (r : Retained) (hNonStatic : r ≠ .static)
    (rel esc : Bool) :
    callVerdict .loadedRetainingWithheld (QCore.RetainedBy.decide r .global) rel esc = .unknown := by
  cases r with
  | static => exact absurd rfl hNonStatic
  | callerObject _ => rfl
  | tracked _ => rfl
  | other => rfl

/-- Shape 4c: retaining a non-static pointer in a foreign or indirect holder
(e.g. `&options->field` for `rd_kafka_confval_set_type` /
`rd_kafka_interceptor_method_add`) is always `undecided` and yields
`unknown`. -/
theorem foreign_holder_non_static_is_unknown (r : Retained) (hNonStatic : r ≠ .static)
    (rel esc : Bool) :
    callVerdict .loadedRetainingWithheld (QCore.RetainedBy.decide r .foreign) rel esc = .unknown := by
  cases r with
  | static => exact absurd rfl hNonStatic
  | callerObject _ => rfl
  | tracked _ => rfl
  | other => rfl

/-- Releasing a retained tracked pointer while its holder is live, or letting
the tracked holder escape at exit, yields `unknown`. -/
theorem tracked_retention_hazard_is_unknown (s h : Nat) (rel esc : Bool)
    (hHaz : rel = true ∨ esc = true) :
    callVerdict .loadedRetainingWithheld (QCore.RetainedBy.decide (.tracked s) (.tracked h)) rel esc = .unknown := by
  rcases hHaz with rfl | rfl <;> simp [callVerdict, QCore.RetainedBy.decide]

/-! ## Unified classification of the four undeclarable shapes -/

/-- Representative loader declaration for each of the four undeclarable
class-1 shapes. -/
def representativeDecl : UndeclarableShape → LoaderDecl
  | .retentionBesideDisposition =>
    { hasRetention := true, isRelational := true, hasLiteralArgPremise := false,
      duplicateRetained := false, retainedValid := true, holderValid := true,
      guardValid := true }
  | .multipleHolders =>
    { hasRetention := true, isRelational := false, hasLiteralArgPremise := false,
      duplicateRetained := true, retainedValid := true, holderValid := true,
      guardValid := true }
  | .mismatchedNullabilityOrMode =>
    { hasRetention := true, isRelational := false, hasLiteralArgPremise := false,
      duplicateRetained := false, retainedValid := true, holderValid := false,
      guardValid := true }
  | .indirectOrUnpartitionedRetention =>
    { hasRetention := true, isRelational := false, hasLiteralArgPremise := false,
      duplicateRetained := false, retainedValid := true, holderValid := true,
      guardValid := false }

/-- Every one of the four undeclarable class-1 shapes is rejected by the
loader and therefore never discharges as `safe` or `loadedPlain`. -/
theorem all_four_undeclarable_shapes_fail_closed (s : UndeclarableShape)
    (dec : Decision) (rel esc : Bool) :
    loadDecl (representativeDecl s) = .rejected ∧
    callVerdict (loadDecl (representativeDecl s)) dec rel esc = .unknown := by
  cases s <;> exact ⟨rfl, rfl⟩

/-! ## Positive control: declarable `resource_retained_by(p, h)` -/

/-- A valid declarable `resource_retained_by(p, h)` declaration. -/
def declarableRetainer : LoaderDecl :=
  { hasRetention := true, isRelational := false, hasLiteralArgPremise := false,
    duplicateRetained := false, retainedValid := true, holderValid := true,
    guardValid := true }

/-- The positive control loads into the withheld retaining table (never the
plain `Borrowed` map) and discharges `safe` when a tracked holder is reset or
released before the retained pointer is released. -/
theorem positive_control_declarable_retainer_safe (s h : Nat) :
    loadDecl declarableRetainer = .loadedRetainingWithheld ∧
    callVerdict (loadDecl declarableRetainer) (QCore.RetainedBy.decide (.tracked s) (.tracked h)) false false = .safe := by
  exact ⟨rfl, rfl⟩

/-- Guard partition sanity: a trivial unsigned guard `k >= 0` on `u32` does not
partition `[0, 2^32 - 1]`, matching `contract_retained_by::guard_partitions`. -/
theorem unpartitioned_u32_ge_zero_rejected :
    ¬ (∃ v : Int, 0 ≤ v ∧ v ≤ 4294967295 ∧
      QCore.RetentionGuard.Rel.holds .ge v 0 = false) := by
  intro ⟨v, hv0, _, hfalse⟩
  simp [QCore.RetentionGuard.Rel.holds] at hfalse
  omega

end QCore.Class1UndeclarableRetainers
