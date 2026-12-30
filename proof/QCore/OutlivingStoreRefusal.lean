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

import QCore.VerdictSemigroup

/-!
# Outliving-object store refusal (gateway rule 10)

The abstract rule implemented by `crates/qcore-c-gateway/src/publication.rs`
(`destinations_of`) and `crates/qcore-c-gateway/src/legacy_transfer.rs`
(`reject_publication`, direct store and `Out`-parameter refusal).

## What is proved

* **Destination classification (`isDestination`).** A `static` local always
  outlives the call (`static_local_is_destination`). A file-scope object
  outlives the call when neither a formal nor a body declaration shadows it
  (`unshadowed_file_scope_is_destination`), and a non-static object shadowed
  by a formal or body declaration is not a destination
  (`shadowed_nonstatic_is_not_destination`).
* **Direct store refusal (`decideDirectStore`).** Storing into an outliving
  destination refuses:
  - any `Acquire` (`acquire_into_outliving_refused`);
  - any custody-returning `ContractCall` (`custody_call_into_outliving_refused`);
  - any tracked non-scalar `Alias`/`PointerStep`, regardless of provenance —
    including a borrowed formal (`tracked_nonscalar_into_outliving_refused`);
  - any tracked declared scalar that carries an integer/descriptor identity
    (`tracked_descriptor_scalar_into_outliving_refused`).
  Null stores (`clearNull`) and `opaqueValue` stores stay admitted
  (`clear_null_admitted`, `opaque_value_admitted`), and non-outliving
  destinations are never refused by this rule (`non_outliving_admitted`).
* **`Out` parameter refusal (`decideOutParam`).** A declared `Out` slot
  naming an outliving destination is refused before the call's effects apply
  (`out_param_into_outliving_refused`).
* **Non-escape verdict discipline (`verdictAfterRefusal`).** Refusal withdraws
  both directions: it never yields `Safe` (`refusal_never_safe`) and retires
  any residual leak via the unresolved-effect mechanism (`refusal_retires_leak`).

## What this is not

A model of the decision, not an extraction of the Rust scanner or transfer
function (trust boundary 28). Single-source decision vectors in
`crates/qcore-c-gateway/tests/vectors/outliving_store_refusal.vectors.json`
bind each table to the real Rust implementation.
-/

namespace QCore.OutlivingStoreRefusal

open QCore.VerdictSemigroup

/-- Classification of a direct store into a destination place. -/
inductive StoreKind where
  | aliasOrStep (tracked : Bool) (declaredScalar : Bool) (carriesIntIdentity : Bool)
  | acquire
  | contractCall (returnsCustody : Bool)
  | clearNull
  | opaqueValue
  deriving DecidableEq, Repr

/-- Whether a store or `Out` parameter is admitted or refused-and-withdrawn. -/
inductive StoreDecision where
  | admit
  | refuseWithdraw
  deriving DecidableEq, Repr

/-- `publication::destinations_of`: a name outlives the call when it is a
    `static` local, a block-scope `extern` object (card
    `PUBLICATION-BLOCK-SCOPE-EXTERN`), or a file-scope object not shadowed by a
    formal or body declaration. -/
def isDestination
    (isStaticLocal isBlockScopeExtern isFileScope isFormal isBodyDeclared : Bool) : Bool :=
  isStaticLocal || isBlockScopeExtern || (isFileScope && !isFormal && !isBodyDeclared)

/-- Direct store decision (`legacy_transfer.rs`). Reads no provenance and no
    per-site status. -/
def decideDirectStore (destOutlives : Bool) (kind : StoreKind) : StoreDecision :=
  if !destOutlives then
    .admit
  else
    match kind with
    | .aliasOrStep tracked declaredScalar carriesIntIdentity =>
      if (!declaredScalar || carriesIntIdentity) && tracked then
        .refuseWithdraw
      else
        .admit
    | .acquire => .refuseWithdraw
    | .contractCall returnsCustody =>
      if returnsCustody then .refuseWithdraw else .admit
    | .clearNull => .admit
    | .opaqueValue => .admit

/-- Declared `Out` parameter decision (`legacy_transfer.rs`). -/
def decideOutParam (isOutParam argOutlives : Bool) : StoreDecision :=
  if isOutParam && argOutlives then .refuseWithdraw else .admit

/-- Published verdict when a store is refused-and-withdrawn: `unmodeled`
    contributes `Unknown`, and unresolved-effect retires any residual leak
    rather than reporting a validated `Unsafe` or promoting to `Safe`. -/
def verdictAfterRefusal (priorNonLeakViolation : Bool) : V :=
  if priorNonLeakViolation then .provisionalUnsafe else .unknown

/-! ## Destination classification theorems -/

theorem static_local_is_destination (ex f fm bd : Bool) :
    isDestination true ex f fm bd = true := by
  simp [isDestination]

theorem block_scope_extern_is_destination (sl f fm bd : Bool) :
    isDestination sl true f fm bd = true := by
  cases sl <;> rfl

theorem unshadowed_file_scope_is_destination (sl ex : Bool) :
    isDestination sl ex true false false = true := by
  cases sl <;> cases ex <;> rfl

theorem shadowed_nonstatic_is_not_destination (f fm bd : Bool)
    (h : fm = true ∨ bd = true) :
    isDestination false false f fm bd = false := by
  cases f <;> cases fm <;> cases bd <;> simp_all [isDestination]

theorem non_static_non_file_is_not_destination (fm bd : Bool) :
    isDestination false false false fm bd = false := by
  simp [isDestination]

/-! ## Direct store refusal theorems -/

theorem non_outliving_admitted (kind : StoreKind) :
    decideDirectStore false kind = .admit := by
  simp [decideDirectStore]

theorem acquire_into_outliving_refused :
    decideDirectStore true .acquire = .refuseWithdraw := rfl

theorem custody_call_into_outliving_refused :
    decideDirectStore true (.contractCall true) = .refuseWithdraw := rfl

theorem non_custody_call_admitted (destOutlives : Bool) :
    decideDirectStore destOutlives (.contractCall false) = .admit := by
  cases destOutlives <;> rfl

theorem tracked_nonscalar_into_outliving_refused (carriesInt : Bool) :
    decideDirectStore true (.aliasOrStep true false carriesInt) = .refuseWithdraw := by
  cases carriesInt <;> rfl

theorem tracked_descriptor_scalar_into_outliving_refused (declaredScalar : Bool) :
    decideDirectStore true (.aliasOrStep true declaredScalar true) = .refuseWithdraw := by
  cases declaredScalar <;> rfl

theorem untracked_alias_admitted (destOutlives declaredScalar carriesInt : Bool) :
    decideDirectStore destOutlives (.aliasOrStep false declaredScalar carriesInt) = .admit := by
  cases destOutlives <;> cases declaredScalar <;> cases carriesInt <;> rfl

theorem clear_null_admitted (destOutlives : Bool) :
    decideDirectStore destOutlives .clearNull = .admit := by
  cases destOutlives <;> rfl

theorem opaque_value_admitted (destOutlives : Bool) :
    decideDirectStore destOutlives .opaqueValue = .admit := by
  cases destOutlives <;> rfl

/-! ## Out-parameter refusal theorems -/

theorem out_param_into_outliving_refused :
    decideOutParam true true = .refuseWithdraw := rfl

theorem non_out_or_local_admitted (isOut argOut : Bool)
    (h : isOut = false ∨ argOut = false) :
    decideOutParam isOut argOut = .admit := by
  cases isOut <;> cases argOut <;> simp_all [decideOutParam]

/-! ## Non-escape verdict discipline -/

theorem refusal_never_safe (prior : Bool) :
    verdictAfterRefusal prior ≠ .safe := by
  cases prior <;> decide

theorem refusal_retires_leak :
    verdictAfterRefusal false = .unknown := rfl

end QCore.OutlivingStoreRefusal
