-- SPDX-License-Identifier: Apache-2.0

import QCore.SourceReviewObservations

/-! Card `UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION`: Lean 4 parity model for the
must-initialize walk's correlated slice-underflow guard in
`crates/qcore-c-gateway/src/index_extent/source_observations.rs`
(`slice_underflow_recorded`, `slice_len_covers`, `slice_underflow_contradicts`,
`rd_slice_write_covers_object`, `extract_slice_underflow`,
`contradicts_slice_underflow`, and `State::join`).

Librdkafka's `rd_kafka_buf_read_*` / `rd_kafka_buf_peek_*` macros expand to:
```c
if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
    size_t __len = (size_t)(sizeof(v));
    if (__len > rd_slice_remains(&rkbuf->rkbuf_reader)) {
        ...;
        goto err_parse;
    }
}
```
When `len > 0` (and for `rd_slice_peek`, `offset + len` cannot overflow
`size_t`), `rd_slice_read` / `rd_slice_peek` returning `0` implies
`len > rd_slice_remains(slice)`. On the fallthrough edge of the inner check
`check_len > rd_slice_remains(slice)` (where `check_len <= rd_slice_remains(slice)`
and `check_len >= len`), the two facts are contradictory, so the fallthrough
edge is unreachable. When the inner `then` arm unconditionally exits (e.g.
`goto err_parse` or `return -1`) and `len` covers `sizeof(v)`, the post-guard
use of `v` is proved initialized. Every weakened shape (fallthrough failure arm,
ignored/inverted return, partial write, zero length, potential offset overflow,
different slice, smaller `check_len`, inverted comparison, or intervening
mutating call) stays fail-closed. -/

namespace QCore.UninitLibrdkafkaReadCorrelation

open QCore.SourceReviewObservations (Incoming joinMissing)

/-- Abstract representation of `SliceLen` in `source_observations.rs`. -/
inductive SliceLen where
  | const (n : Nat)
  | sizeofType (tyId : Nat)
  | offsetPlusSizeof (offset : Nat) (tyId : Nat)
  | var (varId : Nat)
  deriving Repr, DecidableEq

/-- Comparison operator normalized to `check_len OP rd_slice_remains(slice)`. -/
inductive CmpOp where
  | lt
  | le
  | eq
  | ne
  | ge
  | gt
  deriving Repr, DecidableEq

/-- Whether `check_len OP remains` contradicts `underflow_len > remains` when
`check_len >= underflow_len`. -/
def opContradictsGt : CmpOp → Bool
  | .le | .lt | .eq => true
  | .ge | .gt | .ne => false

/-- Mirror of `slice_underflow_recorded` in `source_observations.rs`:
all five premises are required to record `len > rd_slice_remains(slice)` on
the `== 0` failure edge of `rd_slice_read` / `rd_slice_peek`. -/
def sliceUnderflowRecorded (isSliceReader slicePure lenPositive noOverflow
    edgeImpliesZero : Bool) : Bool :=
  isSliceReader && slicePure && lenPositive && noOverflow && edgeImpliesZero

/-- Mirror of `slice_len_covers` in `source_observations.rs`:
structural soundness check that `checkLen >= underflowLen`. -/
def sliceLenCovers (checkLen underflowLen : SliceLen) : Bool :=
  match checkLen, underflowLen with
  | .const c, .const u => decide (c ≥ u)
  | .sizeofType t1, .sizeofType t2 => t1 == t2
  | .offsetPlusSizeof o1 t1, .offsetPlusSizeof o2 t2 => t1 == t2 && decide (o1 ≥ o2)
  | .offsetPlusSizeof _ t1, .sizeofType t2 => t1 == t2
  | .var v1, .var v2 => v1 == v2
  | _, _ => false

/-- Mirror of `slice_underflow_contradicts` in `source_observations.rs`:
all four premises are required to prune the inner check's fallthrough edge. -/
def sliceUnderflowContradicts (sliceMatches lenCovers effOpContradictsGt
    notInvalidated : Bool) : Bool :=
  sliceMatches && lenCovers && effOpContradictsGt && notInvalidated

/-- Mirror of `rd_slice_write_covers_object` in `source_observations.rs`:
a `rd_slice_read` / `rd_slice_peek` write covers the destination object `&x`
only when the actual is exact `&x`, the byte count covers `sizeof(x)`, and
the contract stands. -/
def rdSliceWriteCoversObject (exactActual sizeCoversObject stands : Bool) : Bool :=
  exactActual && sizeCoversObject && stands

/-- Concrete valuation of a `SliceLen` given type sizes and variable values. -/
def evalSliceLen (typeSize : Nat → Nat) (varVal : Nat → Nat) : SliceLen → Nat
  | .const n => n
  | .sizeofType t => typeSize t
  | .offsetPlusSizeof o t => o + typeSize t
  | .var v => varVal v

/-- Semantic comparison predicate for `CmpOp` over `Nat`. -/
def evalCmpOp (a b : Nat) : CmpOp → Prop
  | .lt => a < b
  | .le => a ≤ b
  | .eq => a = b
  | .ne => a ≠ b
  | .ge => a ≥ b
  | .gt => a > b

/-- Semantic soundness of `sliceLenCovers`: whenever `sliceLenCovers c u = true`,
every concrete valuation satisfies `eval c ≥ eval u`. -/
theorem slice_len_covers_sound (typeSize varVal : Nat → Nat)
    (c u : SliceLen) (h : sliceLenCovers c u = true) :
    evalSliceLen typeSize varVal c ≥ evalSliceLen typeSize varVal u := by
  cases c <;> cases u <;> simp [sliceLenCovers, evalSliceLen] at h ⊢
  · exact h
  · subst h; exact Nat.le_refl _
  · subst h
    exact Nat.le_add_left _ _
  · obtain ⟨rfl, ho⟩ := h
    exact Nat.add_le_add_right ho _
  · subst h; exact Nat.le_refl _

/-- Arithmetic soundness of contradiction pruning: if `u > remains`, `c ≥ u`,
and `opContradictsGt op = true`, then `evalCmpOp c remains op` is impossible. -/
theorem op_contradicts_gt_sound (c u remains : Nat) (op : CmpOp)
    (h_underflow : u > remains) (h_covers : c ≥ u)
    (h_op : opContradictsGt op = true) :
    ¬ evalCmpOp c remains op := by
  cases op <;> simp [opContradictsGt, evalCmpOp] at h_op ⊢ <;> omega

/-- Abstract branch outcome of the failure arm of `if (!writer(..., &x, len))`. -/
def failureArmExits (innerThenExits : Bool) (underflowRecorded : Bool)
    (sliceMatches lenCovers effOpContradictsGt notInvalidated : Bool) : Bool :=
  let fallthroughPruned :=
    underflowRecorded &&
      sliceUnderflowContradicts sliceMatches lenCovers effOpContradictsGt notInvalidated
  innerThenExits && fallthroughPruned

/-- Post-guard missing-initialization bit of `x` after:
`if (!rd_slice_read(slice, &x, len)) { if (check_len > rd_slice_remains(slice)) { ... } }`
joining the failure arm (`failExits`) with the success arm (which clears `x` iff
`writeCovers && returnTestedSuccess`). -/
def missingAfterCorrelatedGuard (missingBefore : Bool)
    (writeCovers returnTestedSuccess : Bool)
    (failExits : Bool) : Bool :=
  let successIncoming : Incoming :=
    { live := true
      missing := missingBefore && !(writeCovers && returnTestedSuccess) }
  let failIncoming : Incoming :=
    { live := !failExits
      missing := missingBefore }
  joinMissing failIncoming successIncoming

/-- Intersection join of active slice-underflow facts across two branches. -/
def joinUnderflow (a b : Option (Nat × SliceLen)) : Option (Nat × SliceLen) :=
  match a, b with
  | some f1, some f2 => if f1 == f2 then some f1 else none
  | _, _ => none

-- ============================================================================
-- Positive soundness theorems
-- ============================================================================

/-- An unconditional exit on the failure arm discharges `x` when the write
covers `x` and the return value is tested with success polarity. -/
theorem unconditional_exit_discharges (exactActual sizeCovers stands : Bool)
    (h_exact : exactActual = true) (h_size : sizeCovers = true)
    (h_stands : stands = true) :
    missingAfterCorrelatedGuard true
      (rdSliceWriteCoversObject exactActual sizeCovers stands) true true = false := by
  subst h_exact; subst h_size; subst h_stands
  rfl

/-- Full librdkafka `rd_kafka_buf_read` correlated guard: when all underflow and
contradiction premises hold and the inner `then` arm exits, `x` is proved
initialized after the guard. -/
theorem correlated_check_len_discharges (c u : SliceLen) (op : CmpOp)
    (h_cov : sliceLenCovers c u = true)
    (h_op : opContradictsGt op = true) :
    let uRec := sliceUnderflowRecorded true true true true true
    let failExits := failureArmExits true uRec true (sliceLenCovers c u) (opContradictsGt op) true
    missingAfterCorrelatedGuard true (rdSliceWriteCoversObject true true true) true failExits = false := by
  simp [sliceUnderflowRecorded, failureArmExits, sliceUnderflowContradicts,
    missingAfterCorrelatedGuard, rdSliceWriteCoversObject, joinMissing, h_cov, h_op]

/-- `rd_slice_peek` with a non-overflowing constant offset `o` and `sizeof(T)`
satisfies `sliceLenCovers` for `o + sizeof(T)` and discharges `x`. -/
theorem peek_const_offset_discharges (o tyId : Nat) :
    let u := SliceLen.offsetPlusSizeof o tyId
    let c := SliceLen.offsetPlusSizeof o tyId
    let uRec := sliceUnderflowRecorded true true true true true
    let failExits := failureArmExits true uRec true (sliceLenCovers c u) (opContradictsGt .le) true
    missingAfterCorrelatedGuard true (rdSliceWriteCoversObject true true true) true failExits = false := by
  simp [sliceUnderflowRecorded, failureArmExits, sliceUnderflowContradicts,
    sliceLenCovers, opContradictsGt, missingAfterCorrelatedGuard,
    rdSliceWriteCoversObject, joinMissing]

/-- `sliceLenCovers` is reflexive on every `SliceLen`. -/
theorem slice_len_covers_refl (len : SliceLen) : sliceLenCovers len len = true := by
  cases len <;> simp [sliceLenCovers]

/-- A larger constant `check_len >= u` covers `u`. -/
theorem larger_const_check_len_covers (c u : Nat) (h : c ≥ u) :
    sliceLenCovers (.const c) (.const u) = true := by
  simp [sliceLenCovers, h]

-- ============================================================================
-- Negative / fail-closed refusal theorems
-- ============================================================================

/-- If the failure arm can fall through (`innerThenExits = false`), `x` stays
missing (`Unknown`). -/
theorem fallthrough_failure_arm_keeps_missing (uRec sm lc opC ni wc rts : Bool) :
    missingAfterCorrelatedGuard true wc rts
      (failureArmExits false uRec sm lc opC ni) = true := by
  cases wc <;> cases rts <;> rfl

/-- If the writer's return value is ignored or tested with the wrong polarity
(`returnTestedSuccess = false`), `x` stays missing (`Unknown`). -/
theorem ignored_or_wrong_polarity_keeps_missing (wc failExits : Bool) :
    missingAfterCorrelatedGuard true wc false failExits = true := by
  cases wc <;> cases failExits <;> rfl

/-- Partial write (`sizeCoversObject = false`) is refused and keeps `x` missing. -/
theorem partial_write_refused (exactActual stands failExits : Bool) :
    missingAfterCorrelatedGuard true
      (rdSliceWriteCoversObject exactActual false stands) true failExits = true := by
  cases exactActual <;> cases stands <;> cases failExits <;> rfl

/-- Missing or withdrawn contract (`stands = false`) is refused. -/
theorem missing_contract_refused (exactActual sizeCovers failExits : Bool) :
    missingAfterCorrelatedGuard true
      (rdSliceWriteCoversObject exactActual sizeCovers false) true failExits = true := by
  cases exactActual <;> cases sizeCovers <;> cases failExits <;> rfl

/-- Zero length (`lenPositive = false`) refuses to record slice underflow. -/
theorem zero_len_refused (isR sp noO ez : Bool) :
    sliceUnderflowRecorded isR sp false noO ez = false := by
  cases isR <;> cases sp <;> cases noO <;> cases ez <;> rfl

/-- Potential offset overflow (`noOverflow = false`, e.g. dynamic peek offset)
refuses to record slice underflow. -/
theorem overflow_offset_refused (isR sp lp ez : Bool) :
    sliceUnderflowRecorded isR sp lp false ez = false := by
  cases isR <;> cases sp <;> cases lp <;> cases ez <;> rfl

/-- Checking a different slice (`sliceMatches = false`) refuses contradiction
pruning and keeps `x` missing. -/
theorem different_slice_refused (uRec lc opC ni wc rts : Bool) :
    missingAfterCorrelatedGuard true wc rts
      (failureArmExits true uRec false lc opC ni) = true := by
  cases uRec <;> cases lc <;> cases opC <;> cases ni <;> cases wc <;> cases rts <;> rfl

/-- Checking a strictly smaller constant length (`c < u`) fails `sliceLenCovers`
and keeps `x` missing. -/
theorem smaller_check_len_refused (c u : Nat) (h : c < u) :
    sliceLenCovers (.const c) (.const u) = false := by
  simp [sliceLenCovers]
  omega

/-- An inverted or non-contradicting comparison operator (`gt`, `ge`, `ne`)
refuses contradiction pruning. -/
theorem inverted_op_refused :
    opContradictsGt .gt = false ∧ opContradictsGt .ge = false ∧ opContradictsGt .ne = false := by
  exact ⟨rfl, rfl, rfl⟩

/-- An intervening mutating call (`notInvalidated = false`) refuses
contradiction pruning and keeps `x` missing. -/
theorem invalidated_underflow_refused (uRec sm lc opC wc rts : Bool) :
    missingAfterCorrelatedGuard true wc rts
      (failureArmExits true uRec sm lc opC false) = true := by
  cases uRec <;> cases sm <;> cases lc <;> cases opC <;> cases wc <;> cases rts <;> rfl

/-- Non-matching slice-underflow facts are dropped on control-flow join. -/
theorem non_matching_join_drops_underflow (f : Nat × SliceLen) :
    joinUnderflow (some f) none = none ∧ joinUnderflow none (some f) = none := by
  exact ⟨rfl, rfl⟩

end QCore.UninitLibrdkafkaReadCorrelation
