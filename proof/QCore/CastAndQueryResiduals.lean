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

import QCore.CastRepresentation

/-!
# Cast and type-query residual conformance boundary
(card CG08-CAST-AND-QUERY-RESIDUALS, gateway rule 11b)

Formalizes the fail-closed conformance boundary over `QCore.CastRepresentation`
matching `crates/qcore-c-gateway/src/cast_representation.rs`,
`crates/qcore-c-gateway/src/elaboration.rs` (`representation`, `type_query`),
`crates/qcore-c-gateway/src/legacy_cast_representation.rs`,
`crates/qcore-c-gateway/src/type_query.rs`,
`crates/qcore-c-gateway/src/type_query_positions.rs`, and
`crates/qcore-c-gateway/src/typed_actual_cast_sizeof.rs`.

## Positive controls (certify `.safe`)

1. **Constant non-VLA type queries** (`sizeof(int)`, `_Alignof(int)`,
   `sizeof(*p)` for a non-VLA pointer): `classify trait typeOperand false
   plainName = .unevaluated`, contributing zero events and leaving custody
   unchanged.
2. **Value-preserving scalar cast** (`Admission.scalar` on a scalar value):
   produces a scalar value and leaves custody unchanged.
3. **Value-preserving object-pointer cast** (`Admission.pointerValue` on a
   pointer or null): preserves the operand's custody identity (`identityOf v' =
   identityOf v`) and leaves custody unchanged, so borrowed/released calls
   through `(void *)p` or `(unsigned char *)p` preserve obligations.

## Fail-closed residual controls (stay `.unknown`, never `.safe`)

1. **Tracked pointer-to-integer cast** (`(__SIZE_TYPE__)p` on a tracked
   pointer): `apply transfer .pointerToInteger (.ptr addr (some i)) c = .refuse`.
2. **Integer-to-pointer cast at a custody position** (`(void *)(__SIZE_TYPE__)x`
   passed to release/borrow/store needing an identity): `apply transfer
   .integerToPointer (.int n) c` yields a pointer with `identityOf v' = none`,
   so custody consumption refuses.
3. **VLA `sizeof` / `_Alignof` (runtime-evaluated operand)**:
   * At unevaluated-only positions (call actuals, K2 connective conditions):
     `classify .sizeOf true true false = .evaluated ≠ .unevaluated` refuses.
   * With an effectful size expression (call, increment, comma-release):
     `queryEvents .evaluated operand = none` refuses.
   * `_Alignof(int[n])`: `classify .alignOf true true false = .refused`.
   * Non-plain-name VLA expression operand (`sizeof(*q)` for `int (*q)[n]`):
     `classify .sizeOf false true false = .refused`.
4. **Cast wrapping an unmodeled or uncontracted expression** (e.g.
   `(void *)uncontracted_ptr()`, `(int)uncontracted_int()`): an inner
   `.refuse` stays `.refuse` under every cast admission.
5. **Refused or unlisted cast kinds** (`AddressSpaceConversion`,
   `AtomicToNonAtomic`, `NonAtomicToAtomic`, `ArrayToPointerDecay`, or any
   unlisted kind): always `.refuse`.
-/

namespace QCore.CastAndQueryResiduals

open QCore.CastRepresentation
  (Admission Custody Ev Outcome QueryClass Trait Val
   admissionOf apply castTable classify identityOf queryEvents)

/-! ## Verdict model -/

/-- Four-value-compatible gateway verdict for a cast or type-query form. -/
inductive ResidualVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Join on verdicts: fail-closed (`safe < unknown < unsafe_`). -/
def joinVerdict : ResidualVerdict → ResidualVerdict → ResidualVerdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem joinVerdict_safe_iff (a b : ResidualVerdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem joinVerdict_unknown_left (b : ResidualVerdict) :
    joinVerdict .unknown b ≠ .safe := by
  cases b <;> simp [joinVerdict]

theorem joinVerdict_unknown_right (a : ResidualVerdict) :
    joinVerdict a .unknown ≠ .safe := by
  cases a <;> simp [joinVerdict]

/-! ## Custody consumption of a cast outcome -/

/-- Whether a cast outcome supplies a tracked custody identity (for release,
store, or tracked borrow). An integer-to-pointer cast yields `identityOf v =
none`, so custody consumption refuses. -/
def consumeCustodyIdentity : Outcome → ResidualVerdict
  | .value v _ =>
      match identityOf v with
      | some _ => .safe
      | Option.none => .unknown
  | .refuse => .unknown

/-- Evaluate a cast over an already-evaluated inner operand outcome. If the
inner operand is unmodeled or uncontracted (`.refuse`), wrapping it in any
cast admission keeps `.refuse`. -/
def evalCastOver (transfer : Int → Int) (a : Admission) : Outcome → Outcome
  | .value v c => apply transfer a v c
  | .refuse => .refuse

/-- Map a cast evaluation outcome (at a non-custody value position) to a
gateway verdict: admitted values certify `.safe`; `.refuse` stays `.unknown`. -/
def verdictOfOutcome : Outcome → ResidualVerdict
  | .value _ _ => .safe
  | .refuse => .unknown

/-! ## Cast-boundary theorems -/

/-- A tracked pointer converted to an integer (`(__SIZE_TYPE__)p`) is refused
and never certifies `.safe`. -/
theorem tracked_pointer_to_integer_never_safe (transfer : Int → Int)
    (addr i : Nat) (c : Custody) :
    verdictOfOutcome (apply transfer .pointerToInteger (.ptr addr (some i)) c) = .unknown := rfl

/-- An integer converted to a pointer (`(void *)(__SIZE_TYPE__)x`) carries no
custody identity, so consuming it at a custody position stays `.unknown`. -/
theorem integer_to_pointer_custody_never_safe (transfer : Int → Int)
    (v : Val) (c : Custody) :
    consumeCustodyIdentity (apply transfer .integerToPointer v c) = .unknown := by
  cases v with
  | int n =>
      simp only [apply, consumeCustodyIdentity]
      by_cases hn : n = 0
      · simp [hn, identityOf]
      · simp [hn, identityOf]
  | ptr _ _ => rfl
  | null => rfl
  | none => rfl

/-- A value-preserving object-pointer cast (`(void *)p`, `(char *)p`) on a
tracked pointer preserves its identity and certifies `.safe` at a custody
position. -/
theorem value_preserving_pointer_cast_custody_safe (transfer : Int → Int)
    (addr i : Nat) (c : Custody) :
    consumeCustodyIdentity (apply transfer .pointerValue (.ptr addr (some i)) c) = .safe := rfl

/-- A value-preserving scalar cast on an integer certifies `.safe` and leaves
custody unchanged. -/
theorem scalar_cast_certifies_safe (transfer : Int → Int) (n : Int) (c : Custody) :
    verdictOfOutcome (apply transfer .scalar (.int n) c) = .safe := rfl

/-- A pointer-to-boolean conversion (`(bool)p` or implicit `_Bool`) strips
custody identity: the result carries no tracked identity (`identityOf = none`),
so returning or storing it never discharges a tracked pointer's obligation. -/
theorem pointer_to_boolean_carries_no_custody_identity (transfer : Int → Int)
    (addr i : Nat) (c : Custody) :
    consumeCustodyIdentity (apply transfer .nullTest (.ptr addr (some i)) c) = .unknown := rfl

/-- Wrapping an unmodeled or uncontracted expression (`.refuse`) in ANY cast
admission stays `.refuse` and never certifies `.safe`. -/
theorem cast_over_unmodeled_refuses (transfer : Int → Int) (a : Admission) :
    evalCastOver transfer a .refuse = .refuse := rfl

theorem cast_over_unmodeled_never_safe (transfer : Int → Int) (a : Admission) :
    verdictOfOutcome (evalCastOver transfer a .refuse) = .unknown := rfl

/-- Every refused table row (`CG08`, `CG16`, `CG19`) stays `.unknown`. -/
theorem refused_table_row_never_safe (transfer : Int → Int) (card : String)
    (v : Val) (c : Custody) :
    verdictOfOutcome (apply transfer (.refused card) v c) = .unknown := by
  cases v <;> rfl

/-- Every unlisted cast kind stays `.unknown`. -/
theorem unlisted_cast_kind_never_safe (transfer : Int → Int) (kind : String)
    (v : Val) (c : Custody) (h : castTable.find? (·.1 == kind) = Option.none) :
    verdictOfOutcome (apply transfer (admissionOf kind) v c) = .unknown := by
  rw [QCore.CastRepresentation.unlisted_cast_refused transfer kind v c h]
  rfl

/-! ## Type-query residual boundary -/

/-- Position where a type query appears. -/
inductive QueryPosition where
  /-- Call actual (`clang_unevaluated_spans`, `typed_actual_cast_sizeof`) or
  K2 connective condition (`type_query_positions`): requires `Unevaluated`. -/
  | unevaluatedOnly
  /-- General expression position (`elaboration.rs::type_query`): admits
  `Unevaluated`, or `Evaluated` only when every size-expression event is a
  read. -/
  | generalExpr
  deriving DecidableEq, Repr

/-- Decision for a type query at `pos`, with operand classification `cls` and
size-expression events `operand`. -/
def decideQuery (pos : QueryPosition) (cls : QueryClass) (operand : List Ev) :
    ResidualVerdict :=
  match pos, cls with
  | _, .unevaluated => .safe
  | .unevaluatedOnly, .evaluated => .unknown
  | .generalExpr, .evaluated =>
      match queryEvents .evaluated operand with
      | some _ => .safe
      | Option.none => .unknown
  | _, .refused => .unknown

/-- Constant `sizeof(int)` and `_Alignof(int)` (`variablyModified = false`)
certify `.safe` at every query position. -/
theorem constant_type_query_certifies_safe (pos : QueryPosition) (trait : Trait)
    (typeOperand plainName : Bool) (operand : List Ev) :
    decideQuery pos (classify trait typeOperand false plainName) operand = .safe := by
  cases pos <;> rfl

/-- VLA `sizeof(int[n])` (`variablyModified = true`, `typeOperand = true`) at
an unevaluated-only position (call actual or K2 connective condition) stays
`.unknown`, never `.safe`. -/
theorem vla_sizeof_unevaluated_only_never_safe (operand : List Ev) :
    decideQuery .unevaluatedOnly (classify .sizeOf true true false) operand = .unknown := rfl

/-- VLA `sizeof` with an effectful size expression (a call `f()` or a write
`n++`) stays `.unknown` even at a general expression position. -/
theorem vla_sizeof_effectful_never_safe (pos : QueryPosition) (operand : List Ev)
    (e : Ev) (he : e ∈ operand) (hn : e.isRead = false) :
    decideQuery pos (classify .sizeOf true true false) operand = .unknown := by
  cases pos with
  | unevaluatedOnly => rfl
  | generalExpr =>
      simp only [classify, decideQuery]
      rw [QCore.CastRepresentation.evaluated_effect_refused operand e he hn]
      rfl

/-- `_Alignof(int[n])` (variably modified `_Alignof`) is refused at every
position. -/
theorem vla_alignof_never_safe (pos : QueryPosition) (typeOperand plainName : Bool)
    (operand : List Ev) :
    decideQuery pos (classify .alignOf typeOperand true plainName) operand = .unknown := by
  cases pos <;> rfl

/-- A non-plain-name expression operand of variably modified type (e.g.
`sizeof(*q)` for `int (*q)[n]`) is refused at every position. -/
theorem vla_complex_expr_sizeof_never_safe (pos : QueryPosition) (operand : List Ev) :
    decideQuery pos (classify .sizeOf false true false) operand = .unknown := by
  cases pos <;> rfl

/-! ## Unified residual catalog and function-level fail-closed fold -/

/-- The CG08-CAST-AND-QUERY-RESIDUALS conformance forms. -/
inductive ResidualForm where
  /-- Positive: constant `sizeof(T)` / `_Alignof(T)` (non-VLA). -/
  | constantTypeQuery (trait : Trait)
  /-- Positive: value-preserving scalar cast. -/
  | valuePreservingScalarCast
  /-- Positive: value-preserving pointer cast on borrowed/released call. -/
  | valuePreservingPointerCast
  /-- Refused: tracked pointer-to-integer cast (`(__SIZE_TYPE__)p`). -/
  | trackedPointerToInteger
  /-- Refused: integer-to-pointer cast at custody position (`(void *)(__SIZE_TYPE__)x`). -/
  | integerToPointerAtCustody
  /-- Refused: VLA `sizeof(int[n])` at unevaluated-only position or with effect. -/
  | vlaSizeofRefused
  /-- Refused: VLA `_Alignof(int[n])`. -/
  | vlaAlignofRefused
  /-- Refused: cast wrapping an unmodeled or uncontracted expression. -/
  | castOfUnmodeledExpr (admission : Admission)
  /-- Refused: refused or unlisted cast kind (`CG08`/`CG16`/`CG19`/unlisted). -/
  | refusedOrUnlistedCastKind
  deriving DecidableEq, Repr

/-- Whether a form is in the admitted CG08 positive subset. -/
def ResidualForm.isAdmitted : ResidualForm → Bool
  | .constantTypeQuery _ => true
  | .valuePreservingScalarCast => true
  | .valuePreservingPointerCast => true
  | _ => false

/-- Conformance verdict of one CG08 residual form. -/
def decideResidual : ResidualForm → ResidualVerdict
  | .constantTypeQuery _ => .safe
  | .valuePreservingScalarCast => .safe
  | .valuePreservingPointerCast => .safe
  | .trackedPointerToInteger => .unknown
  | .integerToPointerAtCustody => .unknown
  | .vlaSizeofRefused => .unknown
  | .vlaAlignofRefused => .unknown
  | .castOfUnmodeledExpr _ => .unknown
  | .refusedOrUnlistedCastKind => .unknown

theorem decideResidual_safe_iff (form : ResidualForm) :
    decideResidual form = .safe ↔ form.isAdmitted = true := by
  cases form <;> simp [decideResidual, ResidualForm.isAdmitted]

theorem refused_residual_never_safe (form : ResidualForm) (h : form.isAdmitted = false) :
    decideResidual form = .unknown := by
  cases form <;> simp_all [decideResidual, ResidualForm.isAdmitted]

/-- Function-level fail-closed fold over all cast and type-query forms in a
function body. -/
def checkFunctionForms (forms : List ResidualForm) : ResidualVerdict :=
  forms.foldl (fun acc form => joinVerdict acc (decideResidual form)) .safe

private theorem foldl_join_unknown (forms : List ResidualForm) :
    forms.foldl (fun acc form => joinVerdict acc (decideResidual form)) .unknown ≠ .safe := by
  induction forms with
  | nil => simp
  | cons hd tl ih =>
      simp only [List.foldl_cons]
      have hne : joinVerdict .unknown (decideResidual hd) = .unknown := by
        cases hd <;> rfl
      rw [hne]
      exact ih

/-- A function certifies `.safe` iff every cast and type-query form in its body
is admitted. -/
theorem checkFunctionForms_safe_iff (forms : List ResidualForm) :
    checkFunctionForms forms = .safe ↔ ∀ f ∈ forms, f.isAdmitted = true := by
  unfold checkFunctionForms
  induction forms with
  | nil => simp
  | cons hd tl ih =>
      simp only [List.foldl_cons, List.mem_cons, forall_eq_or_imp]
      cases hd with
      | constantTypeQuery _ | valuePreservingScalarCast | valuePreservingPointerCast =>
          simpa [joinVerdict, decideResidual, ResidualForm.isAdmitted] using ih
      | trackedPointerToInteger | integerToPointerAtCustody | vlaSizeofRefused
      | vlaAlignofRefused | castOfUnmodeledExpr _ | refusedOrUnlistedCastKind =>
          constructor
          · intro h
            exact absurd h (foldl_join_unknown tl)
          · intro ⟨hhead, _⟩
            simp [ResidualForm.isAdmitted] at hhead

/-- A single refused CG08 residual anywhere in a function body prevents the
function from certifying `.safe`. -/
theorem any_refused_residual_prevents_safe (forms : List ResidualForm) (f : ResidualForm)
    (hmem : f ∈ forms) (href : f.isAdmitted = false) :
    checkFunctionForms forms ≠ .safe := by
  intro hsafe
  have hall := (checkFunctionForms_safe_iff forms).mp hsafe
  have hadm := hall f hmem
  rw [href] at hadm
  cases hadm

end QCore.CastAndQueryResiduals
