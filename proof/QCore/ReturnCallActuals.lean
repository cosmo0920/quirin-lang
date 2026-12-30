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

import QCore.CallArgumentAccess
import QCore.ReturnCallCustody

/-!
# A refused `return`'s call read with rule W44 (card CG10-INDIRECT-ACCESS-SOLE-BLOCKERS, gateway rule 12i)

The abstract rule implemented by
`crates/qcore-c-gateway/src/legacy_return_call_access.rs`
(`Parser::return_call_argument_access`) and its hook in `return_statement`.

The return position decides `return f(args);` as the synthetic statement
`PLACE = f(args)` (C-GATEWAY-RETURN-CALL-W4) and B01's `return E(f(args))` as
the call alone. The lexical gate refuses both when an actual reads memory, and
the return position never asked rule W44, which reads those actuals at the
statement position. This rule asks it, after every older route declined:

* the statement W44 sees is the one the return position classified, so W44's
  whole decision (`QCore.CallArgumentAccess.Statement.admitted`) is reused
  unchanged: an actual at a custody-taking position is never used, an
  uncontracted callee, a descriptor read or a declined probe keeps the refusal;
* the return position's acceptance of the call's result is reused unchanged
  (`QCore.ReturnCallCustody.escapesOnlyFreshCustody`; B01's form accepts only a
  `none` result, whose exit escapes nothing);
* the lowering is W44's block, reads first and the call last, followed by the
  return position's exit: the existing pair `PLACE = f(args); return PLACE;`
  with the reads before the call.

## The cast form (card FQ-82, `W48-RETURN-CALL-DECAYED-MEMBER`; card `RETURN-CAST-CALL-OWNED-RESULT-ACTUALS`)

`return (T1) … (Tn) f(args);`, family K's cast of a whole call
(`legacy_return_family::cast_call` with at least one cast), an externally
declared callee: the synthetic `PLACE = f(args)` is read with W44. Family K
re-attributed the gate's refusal and never asked W44, so a decayed scalar array
member (rule 35) or any other actual W44 reads at a `Borrowed` position was
refused under a cast and read without one.

* A `none` result carries no custody whatever a cast converts it to, and its
  exit escapes nothing (`a_none_cast_form_returns_no_custody`).
* An `owned` result is admitted only when family K's pointer-conversion
  premises hold — every cast targets a pointer type (`allPointerCasts`) and the
  unit's declaration of `f` returns an object pointer (`objectPointerDecl`) —
  so the conversion designates the same object (C11 6.3.2.3p7) and the exit
  escapes exactly the fresh site the call produced into `PLACE`
  (`an_owned_cast_form_requires_pointer_conversion`,
  `an_owned_cast_form_escapes_only_the_produced_site`).
* An integer cast of an owned result, a callee without a declared object-pointer
  result, and every reallocated, derived or removed result under a cast keep
  the refusal (`an_integer_cast_of_an_owned_result_keeps_the_refusal`,
  `a_non_object_pointer_decl_of_an_owned_result_keeps_the_refusal`,
  `a_non_none_non_owned_cast_result_is_refused`).

## What this is not

A model of the decision and its composition. That C evaluates every actual
before the call (C11 6.5.2.2p10) is the sequencing the lowering states; the
correspondence with the Rust is reviewed and bound by tests; faithful Clang and
token extraction is trust boundary 28.
-/

namespace QCore.ReturnCallActuals

open QCore.CallArgumentAccess (Statement Instr lower)
open QCore.ReturnCallCustody (ResultMode escapesOnlyFreshCustody)

/-- The three forms the rule reads. -/
inductive Form where
  /-- `return f(args);` -/
  | wholeCall
  /-- `return E(f(args));`, `E` scalar, the callee externally declared (B01). -/
  | scalarCall
  /-- `return (T) f(args);`, family K's cast of a whole call, the callee
  externally declared (card FQ-82 / `RETURN-CAST-CALL-OWNED-RESULT-ACTUALS`). -/
  | castCall
  deriving DecidableEq, Repr

/-- Family K's pointer-conversion premise for an `owned` result under casts:
every cast targets a pointer type and the unit's own declaration of the callee
returns an object pointer. -/
def pointerConversion (allPointerCasts objectPointerDecl : Bool) : Bool :=
  allPointerCasts && objectPointerDecl

/-- The return position's acceptance of the call's result, per form. -/
def accepts : Form → ResultMode → Bool → Bool → Bool
  | .wholeCall, m, _, _ => escapesOnlyFreshCustody m
  | .scalarCall, m, _, _ => m == .none
  | .castCall, .none, _, _ => true
  | .castCall, .owned, allPointerCasts, objectPointerDecl =>
      pointerConversion allPointerCasts objectPointerDecl
  | .castCall, .reallocated _, _, _ => false

/-- The class of the Rust result mode (`ResourceReturnMode`), which also has a
derived and a removed result the custody model does not name. -/
inductive ResultClass where
  | none
  | owned
  | reallocated
  | derived
  | removed
  deriving DecidableEq, Repr

/-- `legacy_return_call_access::accepts`: a derived result is taken only by the
whole call, and only in the CFG a derived summary is validated on; a cast call
takes `none`, or `owned` when every cast targets a pointer type and the unit
declares the callee to return an object pointer. Bound to the Rust by
`tests/vectors/return_call_actuals.vectors.json`. -/
def acceptsClass : Form → ResultClass → Bool → Bool → Bool → Bool
  | .wholeCall, .none, _, _, _ => true
  | .wholeCall, .owned, _, _, _ => true
  | .wholeCall, .derived, admitDerived, _, _ => admitDerived
  | .wholeCall, _, _, _, _ => false
  | .scalarCall, r, _, _, _ => r == .none
  | .castCall, .none, _, _, _ => true
  | .castCall, .owned, _, allPointerCasts, objectPointerDecl =>
      pointerConversion allPointerCasts objectPointerDecl
  | .castCall, _, _, _, _ => false

/-- The class of a modelled result mode. -/
def resultClass : ResultMode → ResultClass
  | .none => .none
  | .owned => .owned
  | .reallocated _ => .reallocated

/-- On the modes the custody model names, the class table is `accepts`. -/
theorem accepts_is_the_class_table (f : Form) (m : ResultMode)
    (d allPointerCasts objectPointerDecl : Bool) :
    accepts f m allPointerCasts objectPointerDecl =
      acceptsClass f (resultClass m) d allPointerCasts objectPointerDecl := by
  cases f <;> cases m <;> rfl

/-- Whether the exit of an admitted return escapes `PLACE`. -/
def escapesExit : Form → ResultMode → Bool
  | .wholeCall, _ => true
  | .scalarCall, _ => false
  | .castCall, .owned => true
  | .castCall, _ => false

/-- One instruction of the return's lowering: W44's, then the exit. -/
inductive Node where
  | instr (i : Instr)
  /-- `EscapeIfOwned PLACE` when `escapes` is true, `NoOp` otherwise. -/
  | exit (escapes : Bool)
  | refusal
  deriving DecidableEq, Repr

def admitted (f : Form) (s : Statement) (m : ResultMode)
    (allPointerCasts objectPointerDecl : Bool) : Bool :=
  s.admitted && accepts f m allPointerCasts objectPointerDecl

/-- The lowering of a refused `return`: the refusal unless admitted; otherwise
W44's block of the same statement, then the exit. -/
def lowerReturn (f : Form) (s : Statement) (m : ResultMode)
    (allPointerCasts objectPointerDecl : Bool) : List Node :=
  if admitted f s m allPointerCasts objectPointerDecl then
    (lower s).map Node.instr ++ [.exit (escapesExit f m)]
  else [.refusal]

/-- **The composition.** An admitted return is W44's statement lowering,
unchanged, followed by the return position's exit. -/
theorem the_lowering_is_the_statement_lowering_then_the_exit
    (f : Form) (s : Statement) (m : ResultMode) (p d : Bool)
    (h : admitted f s m p d = true) :
    lowerReturn f s m p d = (lower s).map Node.instr ++ [.exit (escapesExit f m)] := by
  simp [lowerReturn, h]

/-- The reads come first, then the call, then the exit. -/
theorem the_reads_precede_the_call_which_precedes_the_exit
    (f : Form) (s : Statement) (m : ResultMode) (p d : Bool)
    (h : admitted f s m p d = true) :
    lowerReturn f s m p d =
      [.instr (.typedRead s.bases), .instr (.argumentReads s.names s.pointerBases s.pointerPlaces),
       .instr .call, .exit (escapesExit f m)] := by
  have hs : s.admitted = true := by
    simp only [admitted, Bool.and_eq_true] at h; exact h.1
  simp [lowerReturn, h, lower, hs]

/-- Every refusal of W44 is kept. -/
theorem a_statement_w44_refuses_keeps_the_refusal
    (f : Form) (s : Statement) (m : ResultMode) (p d : Bool)
    (h : s.admitted = false) :
    lowerReturn f s m p d = [.refusal] := by
  simp [lowerReturn, admitted, h]

theorem an_uncontracted_callee_keeps_the_refusal
    (f : Form) (s : Statement) (m : ResultMode) (p d : Bool)
    (h : s.contracted = false) :
    lowerReturn f s m p d = [.refusal] := by
  apply a_statement_w44_refuses_keeps_the_refusal
  simp [Statement.admitted, h]

theorem a_descriptor_read_keeps_the_refusal
    (f : Form) (s : Statement) (m : ResultMode) (p d : Bool)
    (h : s.readsDescriptor = true) :
    lowerReturn f s m p d = [.refusal] := by
  apply a_statement_w44_refuses_keeps_the_refusal
  simp [Statement.admitted, h]

theorem a_declined_probe_keeps_the_refusal
    (f : Form) (s : Statement) (m : ResultMode) (p d : Bool)
    (h : s.probeIsCall = false) :
    lowerReturn f s m p d = [.refusal] := by
  apply a_statement_w44_refuses_keeps_the_refusal
  simp [Statement.admitted, h]

/-- No actual at a custody-taking position is ever used by an admitted return. -/
theorem a_custody_position_is_never_used
    (s : Statement) (a : QCore.CallArgumentAccess.Actual) (h : a ∈ s.used) :
    a.position.takesCustody = false :=
  QCore.CallArgumentAccess.a_custody_position_is_never_used s a h

/-- A reallocated result keeps the refusal, whatever W44 decides. -/
theorem a_reallocated_result_keeps_the_refusal
    (s : Statement) (param : Nat) (f : Form) (p d : Bool) :
    lowerReturn f s (.reallocated param) p d = [.refusal] := by
  cases f <;> simp [lowerReturn, admitted, accepts, escapesOnlyFreshCustody]

/-- B01's form accepts only a `none` result, and its exit escapes nothing. -/
theorem the_scalar_form_returns_no_custody (s : Statement) (m : ResultMode) (p d : Bool)
    (h : admitted .scalarCall s m p d = true) :
    m = .none ∧ (lowerReturn .scalarCall s m p d).getLast? = some (.exit false) := by
  have hm : m = .none := by
    simp only [admitted, accepts, Bool.and_eq_true, beq_iff_eq] at h; exact h.2
  refine ⟨hm, ?_⟩
  simp [lowerReturn, h, escapesExit]

/-- A cast-form return with a `none` result escapes nothing. -/
theorem a_none_cast_form_returns_no_custody (s : Statement) (p d : Bool)
    (h : admitted .castCall s .none p d = true) :
    (lowerReturn .castCall s .none p d).getLast? = some (.exit false) := by
  simp [lowerReturn, h, escapesExit]

/-- **Card `RETURN-CAST-CALL-OWNED-RESULT-ACTUALS`.** An admitted cast-form
return of an `owned` result requires every cast to target a pointer type and
the unit to declare an object-pointer result, and its exit escapes `PLACE`. -/
theorem an_owned_cast_form_requires_pointer_conversion (s : Statement) (p d : Bool)
    (h : admitted .castCall s .owned p d = true) :
    p = true ∧ d = true ∧ (lowerReturn .castCall s .owned p d).getLast? = some (.exit true) := by
  have hpd : p = true ∧ d = true := by
    simp only [admitted, accepts, pointerConversion, Bool.and_eq_true] at h
    exact h.2
  refine ⟨hpd.1, hpd.2, ?_⟩
  simp [lowerReturn, h, escapesExit]

/-- An admitted cast-form return of an `owned` result escapes **exactly** the
fresh site the call produced, leaving every prior site untouched (so any prior
leak is still reported). -/
theorem an_owned_cast_form_escapes_only_the_produced_site (s : Statement) (p d : Bool)
    (_h : admitted .castCall s .owned p d = true)
    (st : QCore.ReturnCallCustody.State) :
    (QCore.ReturnCallCustody.returnCall .owned st).custody st.nextSite = some .escaped ∧
      ∀ site, site ≠ st.nextSite →
        (QCore.ReturnCallCustody.returnCall .owned st).custody site = st.custody site :=
  QCore.ReturnCallCustody.an_owned_result_escapes_only_the_site_it_produced st

/-- Fail-closed: an integer (non-pointer) cast of an `owned` result keeps the
refusal, whatever W44 decides and whatever the callee's declaration says. -/
theorem an_integer_cast_of_an_owned_result_keeps_the_refusal (s : Statement) (d : Bool) :
    lowerReturn .castCall s .owned false d = [.refusal] := by
  simp [lowerReturn, admitted, accepts, pointerConversion]

/-- Fail-closed: an `owned` result under a pointer cast without a declared
object-pointer result keeps the refusal, whatever W44 decides. -/
theorem a_non_object_pointer_decl_of_an_owned_result_keeps_the_refusal (s : Statement) (p : Bool) :
    lowerReturn .castCall s .owned p false = [.refusal] := by
  simp [lowerReturn, admitted, accepts, pointerConversion]

/-- Fail-closed: under a cast, any result class other than `none` or `owned`
keeps the refusal, in either CFG and regardless of the cast premises. -/
theorem a_non_none_non_owned_cast_result_is_refused (r : ResultClass) (ad p d : Bool)
    (hn : r ≠ .none) (ho : r ≠ .owned) :
    acceptsClass .castCall r ad p d = false := by
  cases r <;> simp_all [acceptsClass]

/-- When the pointer-conversion premise does not hold, the cast form lowers
identically to B01's scalar form. -/
theorem a_non_pointer_cast_form_is_the_scalar_form (s : Statement) (m : ResultMode) (p d : Bool)
    (h : pointerConversion p d = false) :
    lowerReturn .castCall s m p d = lowerReturn .scalarCall s m p d := by
  cases m <;> simp [lowerReturn, admitted, accepts, escapesExit, h]

/-- The exit of an admitted return (whole-call or cast-call) discharges no
obligation the body already owed (`QCore.ReturnCallCustody`'s theorem). -/
theorem the_exit_discharges_nothing_prior (f : Form) (s : Statement) (m : ResultMode) (p d : Bool)
    (h : admitted f s m p d = true)
    (st : QCore.ReturnCallCustody.State) (site : Nat) (hs : site < st.nextSite) :
    (QCore.ReturnCallCustody.returnCall m st).custody site = st.custody site := by
  have hm : escapesOnlyFreshCustody m = true := by
    cases f <;> cases m <;> simp [admitted, accepts, escapesOnlyFreshCustody] at h ⊢
  exact QCore.ReturnCallCustody.admitted_modes_discharge_nothing_prior m st site hm hs

/-! ## Examples -/

/-- `return strcmp(a->name, b->name);`: two pointer reads at `Borrowed`
positions of a contracted callee with a `none` result. -/
def comparator : Statement :=
  { gateRefused := true, readsDescriptor := false, contracted := true,
    actuals :=
      [ { position := .borrowed, access := true, shape := .pointer (some 1) (some 11), names := [1] }
      , { position := .borrowed, access := true, shape := .pointer (some 2) (some 12), names := [2] } ],
    probeIsCall := true }

/-- `return f(o->child);` at a `Released` position. -/
def releasing : Statement :=
  { comparator with
    actuals := [ { position := .released, access := true, shape := .pointer (some 1) (some 11),
                   names := [1] } ],
    probeIsCall := false }

theorem the_comparator_is_admitted :
    admitted .wholeCall comparator .none false false = true := by decide

theorem the_comparator_is_read_before_it_is_returned :
    lowerReturn .wholeCall comparator .none false false =
      [.instr (.typedRead [1, 2]), .instr (.argumentReads [1, 2] [1, 2] [11, 12]),
       .instr .call, .exit true] := by decide

theorem a_releasing_return_keeps_the_refusal :
    lowerReturn .wholeCall releasing .none false false = [.refusal] := by decide

/-- `return (U32) f(h, s->mem32, n);` / `return (char *) sl_copy(s->um, 1);`:
the decayed scalar array member read at a `Borrowed` position (rule 35's
element address) under a cast. -/
def decayedUnderACast : Statement :=
  { comparator with
    actuals :=
      [ { position := .borrowed, access := true, shape := .pointer (some 1) (some 11), names := [1] } ] }

theorem a_decayed_member_under_a_cast_is_read_before_it_is_returned :
    lowerReturn .castCall decayedUnderACast .none false false =
      [.instr (.typedRead [1]), .instr (.argumentReads [1] [1] [11]),
       .instr .call, .exit false] := by decide

theorem a_decayed_member_under_a_pointer_cast_owned_result_is_read_and_escapes :
    lowerReturn .castCall decayedUnderACast .owned true true =
      [.instr (.typedRead [1]), .instr (.argumentReads [1] [1] [11]),
       .instr .call, .exit true] := by decide

theorem a_decayed_member_under_an_integer_cast_owned_result_keeps_the_refusal :
    lowerReturn .castCall decayedUnderACast .owned false true = [.refusal] := by decide

theorem a_releasing_return_under_a_cast_keeps_the_refusal :
    lowerReturn .castCall releasing .none false false = [.refusal] := by decide

end QCore.ReturnCallActuals
