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

import QCore.BitCountBuiltins
import QCore.BitCountEntryPremise

/-!
# Nonzero argument site premise for bit-count builtins
(card `RSCM-NONZERO-ARGUMENT-PREMISE`, gateway rule 94)

Formalizes the fail-closed conformance boundary for
`RSCM-NONZERO-ARGUMENT-PREMISE` beside `QCore.BitCountBuiltins` and
`QCore.BitCountEntryPremise` (`crates/qcore-c-gateway/src/bit_count_builtins.rs`).

GCC and Clang define `__builtin_c{l,t}z{,l,ll}(x)` with an **undefined result**
when `x = 0`, whereas `__builtin_popcount{,l,ll}(x)` is defined for every
unsigned integer including `0` (`popcount(0) = 0`).

This module models:
1. **Four-value verdict lattice (`§L21.2`)**: `Safe < Pending < Unknown < Unsafe`
   and monotone join (`joinStatus`).
2. **Builtin family & runtime semantics (`BuiltinOp`, `evalBuiltin`)**:
   `clz`/`ctz` variants require a nonzero argument (`requiresNonzeroPremise = true`)
   and are undefined (`none`) at `0`, while `popcount` variants require no
   nonzero premise (`requiresNonzeroPremise = false`) and are defined at `0`.
3. **Site-premise evaluation (`ArgEvidence`, `evalSitePremise`)**:
   - Any `clz`/`ctz` call whose operand may be zero (`unguarded`), is constant
     zero (`constZero`), is an unstable/mutated object (`unstableObject`), is a
     narrowed operand (`narrowedOperand`), or has an undischarged rule-94
     `SiteFacts` stays fail-closed (`AnalysisStatus.unknown`, never `Safe`).
   - A `clz`/`ctz` call whose operand is proved nonzero by a rule-94 guard
     (`decide facts = .ok ()`) or is a nonzero constant (`constNonzero n hn`)
     certifies `Safe`, and the runtime evaluation is guaranteed defined.
   - A `popcount` call certifies `Safe` regardless of whether its operand is
     guarded or zero.
4. **Conservative gateway discipline (`evalGatewaySite`)**:
   Models the current Rust gateway (`bit_count_builtins.rs`), which requires a
   named stable object for `clz`/`ctz` and therefore conservatively refuses bare
   literals (`constNonzero` without a named guarded local) as `Unknown`. We
   prove `gateway_admits_implies_premise_admits`: every site admitted by the
   gateway satisfies the semantic nonzero premise.
5. **Caller-side entry-premise composition (`evalPremisedCall`)**:
   Composes `QCore.BitCountEntryPremise.decideEntry` with caller actual checks:
   an unguarded call to a closed helper admitted under `Admission.premise k`
   stays `Unknown` (never `Safe`), while a guarded call certifies `Safe`.
-/

namespace QCore.RscmNonzeroArgumentPremise

open QCore.BitCountBuiltins
open QCore.BitCountEntryPremise

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / `Safe < Pending < Unknown < Unsafe`. -/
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

/-- Monotone join on the four-value verdict lattice. -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

/-! ## 2. Bit-count builtin family & runtime semantics -/

/-- Bit-count compiler builtins: the six zero-UB `clz`/`ctz` variants and the
three always-defined `popcount` variants. -/
inductive BuiltinOp where
  | clz
  | ctz
  | clzl
  | ctzl
  | clzll
  | ctzll
  | popcount
  | popcountl
  | popcountll
  deriving DecidableEq, Repr

/-- Whether calling `op(x)` has undefined behavior at `x = 0` and therefore
requires a nonzero argument site premise. -/
def requiresNonzeroPremise : BuiltinOp → Bool
  | .clz | .ctz | .clzl | .ctzl | .clzll | .ctzll => true
  | .popcount | .popcountl | .popcountll => false

/-- Number of set bits in the low `fuel` bits of `x`. -/
def popcountBits : Nat → Nat → Nat
  | 0, _ => 0
  | fuel + 1, x => (x % 2) + popcountBits fuel (x / 2)

/-- Runtime semantics of a bit-count builtin at bit-width `w` and unsigned
operand value `x`: `clz`/`ctz` are undefined (`none`) at `x = 0`; `popcount`
is defined everywhere. -/
def evalBuiltin (op : BuiltinOp) (w x : Nat) : Option Nat :=
  match op with
  | .clz | .clzl | .clzll => BitCountBuiltins.eval .clz w x
  | .ctz | .ctzl | .ctzll => BitCountBuiltins.eval .ctz w x
  | .popcount | .popcountl | .popcountll => some (popcountBits w x)

theorem clz_ctz_undefined_at_zero (op : BuiltinOp) (w : Nat)
    (h : requiresNonzeroPremise op = true) :
    evalBuiltin op w 0 = none := by
  cases op <;> simp [requiresNonzeroPremise] at h <;>
    simp [evalBuiltin, BitCountBuiltins.undefined_at_zero]

theorem clz_ctz_defined_off_zero (op : BuiltinOp) (w x : Nat)
    (hx : x ≠ 0) :
    (evalBuiltin op w x).isSome = true := by
  cases op <;> simp [evalBuiltin, BitCountBuiltins.defined_off_zero _ _ _ hx]

theorem popcount_defined_everywhere (op : BuiltinOp) (w x : Nat)
    (h : requiresNonzeroPremise op = false) :
    (evalBuiltin op w x).isSome = true := by
  cases op <;> simp [requiresNonzeroPremise] at h <;> simp [evalBuiltin]

theorem popcount_zero_is_zero (w : Nat) :
    popcountBits w 0 = 0 := by
  induction w with
  | zero => rfl
  | succ n ih => simp [popcountBits, ih]

theorem popcount_defined_at_zero (w : Nat) :
    evalBuiltin .popcount w 0 = some 0 := by
  simp [evalBuiltin, popcount_zero_is_zero]

/-! ## 3. Argument evidence and site-premise decision -/

/-- Abstract evidence available at a bit-count call site for the operand. -/
inductive ArgEvidence where
  /-- Constant zero literal (`0` / `0u`). -/
  | constZero
  /-- Constant nonzero literal (e.g. `1u`). -/
  | constNonzero (n : Nat) (hn : n ≠ 0)
  /-- Named object checked by rule 94's `SiteFacts` (`BitCountBuiltins.decide`). -/
  | guardedObject (facts : SiteFacts)
  /-- Symbolic operand with no nonzero guard. -/
  | unguarded
  /-- Object written, volatile, or address-taken. -/
  | unstableObject
  /-- Narrowed operand whose conversion may truncate a nonzero value to zero. -/
  | narrowedOperand
  deriving Repr

/-- Semantic site-premise verdict for `op` given operand evidence `arg`.
* `popcount` requires no nonzero premise and certifies `Safe` for all evidence.
* `clz`/`ctz` certify `Safe` only when `arg` is `constNonzero` or a
  `guardedObject` whose `SiteFacts` are admitted by `BitCountBuiltins.decide`;
  all other cases stay fail-closed (`AnalysisStatus.unknown`). -/
def evalSitePremise (op : BuiltinOp) (arg : ArgEvidence) : AnalysisStatus :=
  if !requiresNonzeroPremise op then
    .safe
  else
    match arg with
    | .constNonzero _ _ => .safe
    | .guardedObject facts =>
        match BitCountBuiltins.decide facts with
        | .ok () => .safe
        | .error _ => .unknown
    | .constZero => .unknown
    | .unguarded => .unknown
    | .unstableObject => .unknown
    | .narrowedOperand => .unknown

/-- Conservative gateway verdict matching `crates/qcore-c-gateway/src/bit_count_builtins.rs`:
rule 94 requires a named stable object for `clz`/`ctz` (so bare constant
literals without a named guarded local are conservatively refused as `Unknown`). -/
def evalGatewaySite (op : BuiltinOp) (arg : ArgEvidence) : AnalysisStatus :=
  if !requiresNonzeroPremise op then
    .safe
  else
    match arg with
    | .guardedObject facts =>
        match BitCountBuiltins.decide facts with
        | .ok () => .safe
        | .error _ => .unknown
    | .constNonzero _ _ => .unknown
    | .constZero => .unknown
    | .unguarded => .unknown
    | .unstableObject => .unknown
    | .narrowedOperand => .unknown

/-- Fail-closed: an unguarded `clz`/`ctz` call is never `Safe`. -/
theorem unguarded_clz_ctz_never_safe (op : BuiltinOp)
    (h : requiresNonzeroPremise op = true) :
    evalSitePremise op .unguarded = .unknown ∧
      evalSitePremise op .unguarded ≠ .safe := by
  simp [evalSitePremise, h]

/-- Fail-closed: a zero-literal `clz`/`ctz` call is never `Safe`. -/
theorem const_zero_clz_ctz_never_safe (op : BuiltinOp)
    (h : requiresNonzeroPremise op = true) :
    evalSitePremise op .constZero = .unknown ∧
      evalSitePremise op .constZero ≠ .safe := by
  simp [evalSitePremise, h]

/-- Fail-closed: an unstable/mutated operand for `clz`/`ctz` is never `Safe`. -/
theorem unstable_clz_ctz_never_safe (op : BuiltinOp)
    (h : requiresNonzeroPremise op = true) :
    evalSitePremise op .unstableObject = .unknown := by
  simp [evalSitePremise, h]

/-- Fail-closed: a narrowed operand for `clz`/`ctz` is never `Safe`. -/
theorem narrowed_clz_ctz_never_safe (op : BuiltinOp)
    (h : requiresNonzeroPremise op = true) :
    evalSitePremise op .narrowedOperand = .unknown := by
  simp [evalSitePremise, h]

/-- Fail-closed: a `guardedObject` whose rule-94 decision fails is never `Safe`. -/
theorem refused_site_facts_never_safe (op : BuiltinOp) (facts : SiteFacts) (r : Reason)
    (h : requiresNonzeroPremise op = true)
    (hd : BitCountBuiltins.decide facts = .error r) :
    evalSitePremise op (.guardedObject facts) = .unknown := by
  simp [evalSitePremise, h, hd]

/-- Positive control: a rule-94 admitted guard certifies `Safe`. -/
theorem guarded_nonzero_is_safe (op : BuiltinOp) (facts : SiteFacts)
    (hd : BitCountBuiltins.decide facts = .ok ()) :
    evalSitePremise op (.guardedObject facts) = .safe := by
  cases h : requiresNonzeroPremise op <;> simp [evalSitePremise, h, hd]

/-- Positive control: a constant nonzero operand certifies `Safe` semantically. -/
theorem const_nonzero_is_safe (op : BuiltinOp) (n : Nat) (hn : n ≠ 0) :
    evalSitePremise op (.constNonzero n hn) = .safe := by
  cases h : requiresNonzeroPremise op <;> simp [evalSitePremise, h]

/-- Positive control: `popcount` requires no nonzero premise and certifies `Safe`
for any argument evidence (including `.constZero` and `.unguarded`). -/
theorem popcount_requires_no_nonzero_premise (op : BuiltinOp) (arg : ArgEvidence)
    (h : requiresNonzeroPremise op = false) :
    evalSitePremise op arg = .safe := by
  simp [evalSitePremise, h]

/-- Conservative soundness of the Rust gateway: every site admitted by
`evalGatewaySite` is also admitted by `evalSitePremise`. -/
theorem gateway_admits_implies_premise_admits (op : BuiltinOp) (arg : ArgEvidence)
    (h : evalGatewaySite op arg = .safe) :
    evalSitePremise op arg = .safe := by
  cases hr : requiresNonzeroPremise op
  · simp [evalSitePremise, hr]
  · cases arg with
    | guardedObject facts =>
        simp [evalGatewaySite, hr] at h
        cases hd : BitCountBuiltins.decide facts with
        | ok u => cases u; simp [evalSitePremise, hr, hd]
        | error e => simp [hd] at h
    | constNonzero _ _ => simp [evalGatewaySite, hr] at h
    | constZero => simp [evalGatewaySite, hr] at h
    | unguarded => simp [evalGatewaySite, hr] at h
    | unstableObject => simp [evalGatewaySite, hr] at h
    | narrowedOperand => simp [evalGatewaySite, hr] at h

/-! ## 4. Runtime soundness of admitted sites -/

/-- A runtime operand value `v` satisfies the evidence `arg` when:
* `constZero` matches `v = 0`,
* `constNonzero n _` matches `v = n`,
* `guardedObject facts` holds when every guard on the path holds for `v` on
  structured flow (or an expression guard holds). -/
def evidenceMatchesValue (v : Nat) : ArgEvidence → Prop
  | .constZero => v = 0
  | .constNonzero n _ => v = n
  | .guardedObject facts =>
      ∀ g ∈ facts.guards,
        match g with
        | .expression c e => BitCountBuiltins.edge (Int.ofNat v) c = e
        | .branch c e => facts.structured = true → BitCountBuiltins.edge (Int.ofNat v) c = e
        | .earlyExit c => facts.structured = true → BitCountBuiltins.edge (Int.ofNat v) c = false
  | .unguarded => True
  | .unstableObject => True
  | .narrowedOperand => True

/-- Every semantically admitted site evaluates to a defined result at any
matching runtime value `v`. -/
theorem admitted_site_implies_defined (op : BuiltinOp) (arg : ArgEvidence) (w v : Nat)
    (hsafe : evalSitePremise op arg = .safe)
    (hmatch : evidenceMatchesValue v arg) :
    (evalBuiltin op w v).isSome = true := by
  cases hr : requiresNonzeroPremise op
  · exact popcount_defined_everywhere op w v hr
  · cases arg with
    | constNonzero n hn =>
        have hv : v = n := hmatch
        rw [hv]
        exact clz_ctz_defined_off_zero op w n hn
    | guardedObject facts =>
        simp [evalSitePremise, hr] at hsafe
        cases hd : BitCountBuiltins.decide facts with
        | error e => simp [hd] at hsafe
        | ok u =>
            cases u
            have hadm := (BitCountBuiltins.admitted_exactly_when facts).mp hd
            rcases hadm with href | ⟨_, _, g, hg, hdis⟩
            · rw [List.any_eq_true] at href
              rcases href with ⟨g, hg, hgr⟩
              have hmg := hmatch g hg
              cases g with
              | expression c e =>
                  exact absurd hmg (BitCountBuiltins.refutes_sound c e (Int.ofNat v) hgr)
              | branch c e =>
                  simp only [Guard.refutes, Bool.and_eq_true] at hgr
                  exact absurd (hmg hgr.1) (BitCountBuiltins.refutes_sound c e (Int.ofNat v) hgr.2)
              | earlyExit c =>
                  simp only [Guard.refutes, Bool.and_eq_true] at hgr
                  exact absurd (hmg hgr.1) (BitCountBuiltins.refutes_sound c false (Int.ofNat v) hgr.2)
            · have hmg := hmatch g hg
              have hvne : Int.ofNat v ≠ 0 := by
                cases g with
                | expression c e =>
                    exact BitCountBuiltins.proves_sound c e (Int.ofNat v) hdis hmg
                | branch c e =>
                    simp only [Guard.discharges, Bool.and_eq_true] at hdis
                    exact BitCountBuiltins.proves_sound c e (Int.ofNat v) hdis.2 (hmg hdis.1)
                | earlyExit c =>
                    simp only [Guard.discharges, Bool.and_eq_true] at hdis
                    exact BitCountBuiltins.proves_sound c false (Int.ofNat v) hdis.2 (hmg hdis.1)
              have hvn : v ≠ 0 := fun hz => hvne (by simp [hz])
              exact clz_ctz_defined_off_zero op w v hvn
    | constZero => simp [evalSitePremise, hr] at hsafe
    | unguarded => simp [evalSitePremise, hr] at hsafe
    | unstableObject => simp [evalSitePremise, hr] at hsafe
    | narrowedOperand => simp [evalSitePremise, hr] at hsafe

/-! ## 5. Entry-premise caller composition -/

/-- Caller-side verdict when invoking a callee whose body decision under
`BitCountEntryPremise.decideEntry` is `calleeDecision`, passing an actual with
`actualFacts`. -/
def evalPremisedCall (calleeFacts : SiteFacts) (formal : Option Nat) (closed : Bool)
    (actualFacts : SiteFacts) : AnalysisStatus :=
  match BitCountEntryPremise.decideEntry calleeFacts formal closed with
  | .ok .admit => .safe
  | .ok (.premise _) =>
      match BitCountBuiltins.decide actualFacts with
      | .ok () => .safe
      | .error _ => .unknown
  | .error _ => .unknown

/-- An unguarded call to a premised callee stays fail-closed (`Unknown`). -/
theorem entry_premise_undischarged_caller_never_safe
    (calleeFacts actualFacts : SiteFacts) (formal : Option Nat) (closed : Bool)
    (k : Nat) (r : Reason)
    (hcallee : BitCountEntryPremise.decideEntry calleeFacts formal closed = .ok (.premise k))
    (hactual : BitCountBuiltins.decide actualFacts = .error r) :
    evalPremisedCall calleeFacts formal closed actualFacts = .unknown ∧
      evalPremisedCall calleeFacts formal closed actualFacts ≠ .safe := by
  simp [evalPremisedCall, hcallee, hactual]

/-- A guarded call that discharges the callee's nonzero entry premise certifies `Safe`. -/
theorem entry_premise_discharged_caller_is_safe
    (calleeFacts actualFacts : SiteFacts) (formal : Option Nat) (closed : Bool) (k : Nat)
    (hcallee : BitCountEntryPremise.decideEntry calleeFacts formal closed = .ok (.premise k))
    (hactual : BitCountBuiltins.decide actualFacts = .ok ()) :
    evalPremisedCall calleeFacts formal closed actualFacts = .safe := by
  simp [evalPremisedCall, hcallee, hactual]

/-! ## 6. Concrete conformance witness -/

private def guardedNeZeroFacts : SiteFacts :=
  { namedOperand := true
    stable := true
    structured := true
    guards := [.branch (.cmp .ne .read .zero) true] }

private def unguardedFacts : SiteFacts :=
  { namedOperand := true
    stable := true
    structured := true
    guards := [] }

theorem concrete_rscm_nonzero_argument_premise_witness :
    evalSitePremise .clz .unguarded = .unknown ∧
      evalSitePremise .ctz .unguarded = .unknown ∧
      evalSitePremise .clz .constZero = .unknown ∧
      evalSitePremise .clz (.guardedObject unguardedFacts) = .unknown ∧
      evalSitePremise .clz (.guardedObject guardedNeZeroFacts) = .safe ∧
      evalSitePremise .ctz (.guardedObject guardedNeZeroFacts) = .safe ∧
      evalSitePremise .clz (.constNonzero 1 (by decide)) = .safe ∧
      evalGatewaySite .clz (.constNonzero 1 (by decide)) = .unknown ∧
      evalSitePremise .popcount .unguarded = .safe ∧
      evalSitePremise .popcount .constZero = .safe ∧
      evalPremisedCall unguardedFacts (some 0) true unguardedFacts = .unknown ∧
      evalPremisedCall unguardedFacts (some 0) true guardedNeZeroFacts = .safe := by
  decide

end QCore.RscmNonzeroArgumentPremise
