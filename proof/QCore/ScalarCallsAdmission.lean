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

import QCore.ScalarCallsConstructs

/-! The budget and measure rules on typed programs (card
SCALAR-CALLS-TYPE-SOUNDNESS, second slice).

`QCore.ScalarCallsTyping` types a program whose functions call themselves or each
other, and lets such a run end at the nesting bound. The compiler publishes such
a module only by the rules of `QCore.ScalarCallRecursion`. This module computes
the inputs of those rules from the typed program: `bodyOf` reads a body as the
measure's `Body`, `depthOf` is the Rust `Depths::of`, `admitLibrary` is
`admit_library` and `admitRun` is `observe_admitted`.

**What is proved.** `measured_noDepth`: a function with a measured depth never
reaches the nesting bound, whatever its arguments. `admitted_library_is_total`: a
call of any function of an admitted library ends in a value of its result type, at
a named fault or in a declared error. `admitted_run_is_sound`: an admitted entry's
closed run ended in a value of its type or a declared error, and it invoked every
recursive function that has no measured depth.

**What stays a premise.** That the Rust functions compute these.
`scalar_calls_admission.vectors.json` tests it on finitely many programs. -/
namespace QCore.ScalarCallsAdmission

open QCore.ScalarTypes (Width)
open QCore.ScalarTypedErrors (ArithError)
open QCore.ScalarCallsFloats (arith negate convert fits)
open QCore.ScalarCallsTyping
open QCore.ScalarCallRecursion (Guard Arg Body Calls Nested Decision bodyFrames maxDepth
  recursionDecision measuredDecision)

/-! ## The measure of a typed body -/

/-- The value of an expression whose every leaf is a literal. -/
def constantOf (t : Option Width) : TExpr → Option Int
  | .int _ n => some n
  | .bool b => some (if b then 1 else 0)
  | .neg s e => (constantOf t e).bind fun v => (negate t s v).toOption
  | .binary op s a b =>
    (constantOf t a).bind fun v => (constantOf t b).bind fun w =>
      (arith t op s v w).toOption
  | .compare c s a b =>
    (constantOf t a).bind fun v => (constantOf t b).bind fun w =>
      (ScalarCallsFloats.compare c s v w).map fun r => if r then 1 else 0
  | .convert src dst e => (constantOf t e).bind fun v => (convert t src dst v).toOption
  | _ => none

/-- The guard a function is: its result is one checked operation of its first
parameter and a constant. -/
def guardOf (t : Option Width) (f : TFunction) : Option Guard :=
  match f.body with
  | .ret _ (some (.binary .add _ (.slot 0) b)) => (constantOf t b).map .add
  | .ret _ (some (.binary .add _ a (.slot 0))) => (constantOf t a).map .add
  | .ret _ (some (.binary .sub _ (.slot 0) b)) => (constantOf t b).map .sub
  | .ret _ (some (.binary .div _ a (.slot 0))) => (constantOf t a).map fun _ => .divisor
  | .ret _ (some (.binary .rem _ a (.slot 0))) => (constantOf t a).map fun _ => .divisor
  | _ => none

/-- The guard that the call `g(args)` is on the parameter `slot`. -/
def guardCall (t : Option Width) (tp : List TFunction) (slot g : Nat) : TArgs → Option Guard
  | .cons (.slot i) .nil => if i = slot then (tp[g]?).bind (guardOf t) else none
  | _ => none

/-- Only a whole-expression `g(n)?` guards the statements after it. -/
def guardStmt (t : Option Width) (tp : List TFunction) (slot : Nat) : TExpr → Option Guard
  | .propagate g args => guardCall t tp slot g args
  | _ => none

def argAt : TArgs → Nat → Option TExpr
  | .nil, _ => none
  | .cons e _, 0 => some e
  | .cons _ rest, i + 1 => argAt rest i

/-- What a self-call passes for the parameter `slot`. -/
def argOf (t : Option Width) (slot : Nat) (args : TArgs) : Arg :=
  match argAt args slot with
  | some (.binary .sub _ (.slot i) k) =>
    match constantOf t k with
    | some c => if i = slot ∧ 1 ≤ c then .lowered c else .other
    | none => .other
  | _ => .other

mutual
  /-- What the calls of `f` in an expression pass for the parameter `slot`. -/
  def selfCalls (t : Option Width) (f slot : Nat) : TExpr → List Arg
    | .int _ _ => []
    | .bool _ => []
    | .slot _ => []
    | .neg _ e => selfCalls t f slot e
    | .binary _ _ a b => selfCalls t f slot a ++ selfCalls t f slot b
    | .compare _ _ a b => selfCalls t f slot a ++ selfCalls t f slot b
    | .convert _ _ e => selfCalls t f slot e
    | .call g args => selfCallsArgs t f slot args ++ if g = f then [argOf t slot args] else []
    | .propagate g args => selfCallsArgs t f slot args ++ if g = f then [argOf t slot args] else []
    | .construct _ args => selfCallsArgs t f slot args
    | .field _ _ e => selfCalls t f slot e
  def selfCallsArgs (t : Option Width) (f slot : Nat) : TArgs → List Arg
    | .nil => []
    | .cons e rest => selfCalls t f slot e ++ selfCallsArgs t f slot rest
end

/-- The self-calls, then what follows them. -/
def thenBody (calls : List Arg) (next : Body) : Body := calls.foldr .call next

/-- What runs only when a guard, if there is one, completed. -/
def guarded (g : Option Guard) (next : Body) : Body :=
  match g with
  | some g => .guard g next .stop
  | none => next

def stmtsBody (t : Option Width) (tp : List TFunction) (f slot : Nat) :
    List TStmt → Body → Body
  | [], next => next
  | s :: rest, next =>
    thenBody (selfCalls t f slot s.expr)
      (guarded (guardStmt t tp slot s.expr) (stmtsBody t tp f slot rest next))

/-- The body of the function `f`, read through its parameter `slot`. The error arm
of a guard may follow an error the guard raised before its last operation, so it
keeps the whole interval. -/
def bodyOf (t : Option Width) (tp : List TFunction) (f slot : Nat) : TBlock → Body
  | .ret body none => stmtsBody t tp f slot body .stop
  | .ret body (some e) => stmtsBody t tp f slot body (thenBody (selfCalls t f slot e) .stop)
  | .raise body _ => stmtsBody t tp f slot body .stop
  | .handle body g args ok err =>
    stmtsBody t tp f slot body
      (thenBody (selfCallsArgs t f slot args ++ if g = f then [argOf t slot args] else [])
        (.either (guarded (guardCall t tp slot g args) (bodyOf t tp f slot ok))
          (bodyOf t tp f slot err)))

/-- The frames of the self-recursive `f` measured by the parameter `slot`, or 0.
`isize` and `usize` have no width of their own. -/
def slotFrames (t : Option Width) (tp : List TFunction) (f : Nat) (tf : TFunction)
    (slot : Nat) : Nat :=
  match tf.sig.params[slot]? with
  | some (.scalar s) =>
    if s = .bool then 0
    else
      match s.ownRange with
      | some (lo, hi) => (bodyFrames lo hi (bodyOf t tp f slot tf.body)).toNat
      | none => 0
  | _ => 0

def least : List Nat → Option Nat
  | [] => none
  | n :: rest =>
    match least rest with
    | none => some n
    | some m => some (min n m)

/-- The least bound over the measures `f` has. -/
def ownFrames (t : Option Width) (tp : List TFunction) (f : Nat) (tf : TFunction) : Option Nat :=
  least (((List.range tf.sig.params.length).map (slotFrames t tp f tf)).filter (0 < ·))

def most : List (Option Nat) → Option Nat
  | [] => some 0
  | x :: rest => x.bind fun a => (most rest).map fun b => max a b

/-- The frames `f` and everything below it nest at most, entered with any
arguments, or `none` when no bound within `maxDepth` is proved. A cycle of several
functions has none. The first argument bounds the walk. -/
def depthOf (t : Option Width) (tp : List TFunction) : Nat → Nat → Option Nat
  | 0, _ => none
  | n + 1, f =>
    if 1 < (component tp f).length then none
    else
      match tp[f]? with
      | none => none
      | some tf =>
        let calls := tf.body.calls
        (if calls.contains f then ownFrames t tp f tf else some 1).bind fun own =>
          if maxDepth < own then none
          else
            (most ((calls.filter (· != f)).eraseDups.map (depthOf t tp n))).bind fun below =>
              if own + below ≤ maxDepth then some (own + below) else none

def measured (t : Option Width) (tp : List TFunction) (f : Nat) : Bool :=
  (depthOf t tp (maxDepth + 1) f).isSome

/-! ## The rules -/

/-- `f` is in a cycle of the call graph. -/
def recursive (tp : List TFunction) (f : Nat) : Bool :=
  (callees tp f).any fun g => (reached tp g).contains f

def anyRecursive (tp : List TFunction) : Bool := (List.range tp.length).any (recurs tp)

/-- A library publishes no run, so in a module with a cycle every function needs a
measured depth. -/
def admitLibrary (t : Option Width) (tp : List TFunction) : Decision :=
  measuredDecision (recursionDecision (anyRecursive tp) false false false)
    ((List.range tp.length).all (measured t tp))

/-- What a completed run invoked. A raised error completes the entry's run. -/
def completed : Run Value → Option (List Nat)
  | .ok (_, rest) => some rest.invoked
  | .error (.raised _ rest) => some rest.invoked
  | _ => none

/-- The recursive functions the run did not invoke. -/
def unreached (tp : List TFunction) (invoked : List Nat) : List Nat :=
  (List.range tp.length).filter fun f => recursive tp f && !invoked.contains f

/-- What needs a measure: every function outside the run that reaches one of those. -/
def unbounded (tp : List TFunction) (invoked : List Nat) : List Nat :=
  let targets := unreached tp invoked
  (List.range tp.length).filter fun f =>
    !invoked.contains f && (reached tp f).any targets.contains

/-- An executable is admitted on its closed run under the route's bounds. -/
def admitRun (w : World) (tp : List TFunction) (entry : Nat) : Decision :=
  match completed (run w tp entry [] .route) with
  | none => recursionDecision (anyRecursive tp) true false false
  | some invoked =>
    measuredDecision (recursionDecision (anyRecursive tp) true true (unreached tp invoked).isEmpty)
      ((unbounded tp invoked).all (measured w.target tp))

/-! ## What a successful evaluation says -/

theorem andThen_ok {α β : Type} {r : Run α} {k : α → Fuel → Run β} {x : β × Fuel}
    (h : andThen r k = .ok x) : ∃ a fuel, r = .ok (a, fuel) ∧ k a fuel = .ok x := by
  match r, h with
  | .ok (a, fuel), h => exact ⟨a, fuel, rfl, h⟩

theorem number_ok {s : Scalar} {v : Value} {fuel rest : Fuel} {n : Int}
    (h : number s v fuel = .ok (n, rest)) : v = .scalar s n := by
  unfold number at h
  split at h
  · split at h
    · rename_i hs; cases h; rw [hs]
    · contradiction
  · contradiction

theorem toOption_ok {α ε : Type} {r : Except ε α} {a : α} (h : r.toOption = some a) :
    r = .ok a := by
  cases r <;> cases h; rfl

theorem settle_ok {throws : Bool} {s : Scalar} {r : Except ArithError Int} {fuel rest : Fuel}
    {v : Value} (h : settle throws s r fuel = .ok (v, rest)) : ∃ n, r = .ok n ∧ v = .scalar s n := by
  unfold settle at h
  split at h
  · cases h; exact ⟨_, rfl, rfl⟩
  · split at h <;> contradiction

theorem confined_ok {throws : Bool} {r : Run Value} {x : Value × Fuel}
    (h : confined throws r = .ok x) : r = .ok x := by
  unfold confined at h
  split at h
  · split at h <;> contradiction
  · exact h

theorem slot_ok {H : Host} {frame : List Value} {i : Nat} {fuel rest : Fuel} {v : Value}
    (h : eval H frame (.slot i) fuel = .ok (v, rest)) : frame[i]? = some v := by
  obtain ⟨_, _, _, h⟩ := andThen_ok h
  split at h
  · rename_i hv; cases h; exact hv
  · contradiction

theorem binary_ok {H : Host} {frame : List Value} {op : ScalarTypes.Op} {s : Scalar} {a b : TExpr}
    {fuel rest : Fuel} {v : Value} (h : eval H frame (.binary op s a b) fuel = .ok (v, rest)) :
    ∃ x y r, (∃ f₁ f₂, eval H frame a f₁ = .ok (.scalar s x, f₂)) ∧
      (∃ f₁ f₂, eval H frame b f₁ = .ok (.scalar s y, f₂)) ∧
      arith H.world.target op s x y = .ok r ∧ v = .scalar s r := by
  obtain ⟨_, _, _, h⟩ := andThen_ok h
  obtain ⟨_, _, ha, h⟩ := andThen_ok h
  obtain ⟨x, _, hx, h⟩ := andThen_ok h
  obtain ⟨_, _, hb, h⟩ := andThen_ok h
  obtain ⟨y, _, hy, h⟩ := andThen_ok h
  split at h
  · obtain ⟨r, hr, hv⟩ := settle_ok h
    exact ⟨x, y, r, ⟨_, _, number_ok hx ▸ ha⟩, ⟨_, _, number_ok hy ▸ hb⟩,
      hr, hv⟩
  · contradiction

/-- A constant expression has no other value. -/
theorem constant_value {H : Host} {frame : List Value} :
    ∀ (e : TExpr) {c : Int} {fuel rest : Fuel} {s : Scalar} {n : Int},
      constantOf H.world.target e = some c → eval H frame e fuel = .ok (.scalar s n, rest) → n = c
  | .int _ _, _, _, _, _, _, hc, h => by
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    simp only [constantOf, Option.some.injEq] at hc
    cases h; exact hc
  | .bool _, _, _, _, _, _, hc, h => by
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    simp only [constantOf, Option.some.injEq] at hc
    cases h; exact hc
  | .neg _ e, _, _, _, _, _, hc, h => by
    simp only [constantOf, Option.bind_eq_some_iff] at hc
    obtain ⟨v, hv, hc⟩ := hc
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    obtain ⟨_, _, he, h⟩ := andThen_ok h
    obtain ⟨x, _, hx, h⟩ := andThen_ok h
    split at h
    · obtain ⟨r, hr, hw⟩ := settle_ok h
      have hn := constant_value e hv (number_ok hx ▸ he)
      rw [hn, toOption_ok hc] at hr
      cases hr; cases hw; rfl
    · contradiction
  | .binary _ _ a b, _, _, _, _, _, hc, h => by
    simp only [constantOf, Option.bind_eq_some_iff] at hc
    obtain ⟨v, hv, w, hw, hc⟩ := hc
    obtain ⟨x, y, r, ⟨_, _, ha⟩, ⟨_, _, hb⟩, hr, he⟩ := binary_ok h
    rw [constant_value a hv ha, constant_value b hw hb, toOption_ok hc] at hr
    cases hr; cases he; rfl
  | .compare _ _ a b, _, _, _, _, _, hc, h => by
    simp only [constantOf, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hc
    obtain ⟨v, hv, w, hw, r, hr, hc⟩ := hc
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    obtain ⟨_, _, ha, h⟩ := andThen_ok h
    obtain ⟨x, _, hx, h⟩ := andThen_ok h
    obtain ⟨_, _, hb, h⟩ := andThen_ok h
    obtain ⟨y, _, hy, h⟩ := andThen_ok h
    have hn := constant_value a hv (number_ok hx ▸ ha)
    have hm := constant_value b hw (number_ok hy ▸ hb)
    rw [hn, hm, hr] at h
    split at h
    · cases h; exact hc
    · contradiction
  | .convert _ _ e, _, _, _, _, _, hc, h => by
    simp only [constantOf, Option.bind_eq_some_iff] at hc
    obtain ⟨v, hv, hc⟩ := hc
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    obtain ⟨_, _, he, h⟩ := andThen_ok h
    obtain ⟨x, _, hx, h⟩ := andThen_ok h
    split at h
    · obtain ⟨r, hr, hw⟩ := settle_ok h
      have hn := constant_value e hv (number_ok hx ▸ he)
      rw [hn, toOption_ok hc] at hr
      cases hr; cases hw; rfl
    · contradiction
  | .slot _, _, _, _, _, _, hc, _ => by simp [constantOf] at hc
  | .call _ _, _, _, _, _, _, hc, _ => by simp [constantOf] at hc
  | .propagate _ _, _, _, _, _, _, hc, _ => by simp [constantOf] at hc
  | .construct _ _, _, _, _, _, _, hc, _ => by simp [constantOf] at hc
  | .field _ _ _, _, _, _, _, _, hc, _ => by simp [constantOf] at hc

theorem evalArgs_at {H : Host} {frame : List Value} :
    ∀ (args : TArgs) {fuel rest : Fuel} {vs : List Value} {i : Nat} {e : TExpr},
      evalArgs H frame args fuel = .ok (vs, rest) → argAt args i = some e →
        ∃ v f₁ f₂, vs[i]? = some v ∧ eval H frame e f₁ = .ok (v, f₂)
  | .nil, _, _, _, _, _, _, hi => by simp [argAt] at hi
  | .cons e rest, _, _, _, i, _, h, hi => by
    obtain ⟨v, _, he, h⟩ := andThen_ok h
    obtain ⟨vs, _, hr, h⟩ := andThen_ok h
    cases h
    cases i with
    | zero => simp only [argAt, Option.some.injEq] at hi; subst hi; exact ⟨v, _, _, rfl, he⟩
    | succ i => simpa using evalArgs_at rest hr hi

/-- A statement never changes a scalar slot: a `let` appends and a write replaces a
record. -/
theorem runStmt_slot {H : Host} {frame after : List Value} {st : TStmt} {fuel rest : Fuel}
    {i : Nat} {s : Scalar} {n : Int} (hi : frame[i]? = some (.scalar s n))
    (h : runStmt H frame st fuel = .ok (after, rest)) : after[i]? = some (.scalar s n) := by
  cases st with
  | bind e =>
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    split at h
    · contradiction
    · cases h
      rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp hi).1, hi]
  | discard e => obtain ⟨_, _, _, h⟩ := andThen_ok h; cases h; exact hi
  | write j path e =>
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    split at h
    · split at h
      · rename_i hw
        cases h
        unfold writeField at hw
        split at hw
        · rename_i hj
          split at hw
          · split at hw
            · cases hw
              rw [List.getElem?_set_ne (by rintro rfl; simp [hi] at hj), hi]
            · contradiction
          · contradiction
        · contradiction
      · contradiction
    · contradiction
  | print e =>
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    split at h
    · cases h; exact hi
    · contradiction
  | line l e =>
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    split at h
    · split at h
      · cases h; exact hi
      · contradiction
    · contradiction
  | flush =>
    simp only [runStmt] at h
    split at h
    · cases h; exact hi
    · contradiction

theorem runStmts_slot {H : Host} {i : Nat} {s : Scalar} {n : Int} :
    ∀ (body : List TStmt) {frame after : List Value} {fuel rest : Fuel},
      frame[i]? = some (.scalar s n) → runStmts H frame body fuel = .ok (after, rest) →
        after[i]? = some (.scalar s n)
  | [], _, _, _, _, hi, h => by cases h; exact hi
  | _ :: body, _, _, _, _, hi, h => by
    obtain ⟨_, _, hs, h⟩ := andThen_ok h
    exact runStmts_slot body (runStmt_slot hi hs) h

/-! ## A completed guard -/

/-- An integer type with a width of its own means the same under every recorded width. -/
theorem fixed_range {t : Option Width} {s : Scalar} {r : Int × Int} (h : s.ownRange = some r) :
    ∃ ty, s.kind = .exact ty ∧ ty.range t = some r := by
  obtain ⟨ty, hk, h⟩ := ScalarCallsFloats.ownRange_some h
  refine ⟨ty, hk, ?_⟩
  cases ty <;> first | exact h | simp [ScalarTypes.Ty.range] at h

/-- A value of such a type is in its range. -/
theorem fits_range {t : Option Width} {s : Scalar} {lo hi n : Int} (hs : s.ownRange = some (lo, hi))
    (h : fits t s n = true) : lo ≤ n ∧ n ≤ hi := by
  obtain ⟨ty, hk, hr⟩ := fixed_range hs
  rw [ScalarCallsFloats.fits_exact hk] at h
  obtain ⟨_, _, hr', h1, h2⟩ := ScalarTypes.fits_bounds h
  rw [hr] at hr'
  cases hr'
  exact ⟨h1, h2⟩

/-- An operation at such a type is the checked operation of the integers. -/
theorem arith_checked {t : Option Width} {s : Scalar} {lo hi a b r : Int} {op : ScalarTypes.Op}
    (hs : s.ownRange = some (lo, hi)) (h : arith t op s a b = .ok r) :
    ∃ ty, ScalarTypes.checked t op ty a b = some r := by
  obtain ⟨ty, hk, _⟩ := fixed_range (t := t) hs
  simp only [arith, hk] at h
  exact ⟨ty, ScalarTypedErrors.checkedE_ok_iff.mp h⟩

theorem checked_completes {t : Option Width} {s : Scalar} {lo hi a b r : Int}
    {op : ScalarTypes.Op} (hs : s.ownRange = some (lo, hi)) (h : arith t op s a b = .ok r) :
    lo ≤ r ∧ r ≤ hi ∧ r = ScalarTypes.exact op a b := by
  obtain ⟨_, hc⟩ := arith_checked hs h
  have hb := fits_range hs (ScalarCallsFloats.arith_fits h)
  exact ⟨hb.1, hb.2, ScalarTypes.checked_exact hc⟩

theorem divisor_nonzero {t : Option Width} {s : Scalar} {lo hi a b r : Int} {op : ScalarTypes.Op}
    (hop : op = .div ∨ op = .rem) (hs : s.ownRange = some (lo, hi))
    (h : arith t op s a b = .ok r) : b ≠ 0 := by
  rintro rfl
  obtain ⟨ty, hc⟩ := arith_checked hs h
  rw [ScalarTypes.division_by_zero_faults t op ty a hop] at hc
  contradiction

/-- **A guard that returned held.** When a guard function returns for the argument
`n`, its checked operation completed on `n`. -/
theorem invoke_guard {w : World} {tp : List TFunction} {g : Nat} {tg : TFunction} {gd : Guard}
    {s : Scalar} {lo hi n : Int} (hs : s.ownRange = some (lo, hi)) (hg : tp[g]? = some tg)
    (hgd : guardOf w.target tg = some gd) {d : Nat} {may : Permit} {fuel rest : Fuel} {v : Value}
    (h : invoke w tp d may g [.scalar s n] fuel = .ok (v, rest)) : gd.completes lo hi n := by
  cases d with
  | zero => contradiction
  | succ d =>
    obtain ⟨_, _, _, h⟩ := andThen_ok h
    simp only [hg] at h
    split at h
    · have h := confined_ok h
      unfold guardOf at hgd
      have start : ([.scalar s n] : List Value)[0]? = some (.scalar s n) := rfl
      split at hgd
      all_goals (try contradiction)
      all_goals
        rename_i hb
        rw [hb] at h
        obtain ⟨frame, _, hbody, h⟩ := andThen_ok h
        obtain ⟨x, y, r, ⟨_, _, ha⟩, ⟨_, _, hb⟩, hr, _⟩ := binary_ok h
        have hslot := runStmts_slot _ start hbody
        obtain ⟨c, hc, hgd⟩ := Option.map_eq_some_iff.mp hgd
        subst hgd
      · have hx := slot_ok ha
        rw [hslot] at hx
        cases hx
        have := checked_completes hs hr
        rw [constant_value _ hc hb] at this
        simp only [ScalarTypes.exact] at this
        simp only [Guard.completes]; omega
      · have hx := slot_ok hb
        rw [hslot] at hx
        cases hx
        have := checked_completes hs hr
        rw [constant_value _ hc ha] at this
        simp only [ScalarTypes.exact] at this
        simp only [Guard.completes]; omega
      · have hx := slot_ok ha
        rw [hslot] at hx
        cases hx
        have := checked_completes hs hr
        rw [constant_value _ hc hb] at this
        simp only [ScalarTypes.exact] at this
        simp only [Guard.completes]; omega
      · have hx := slot_ok hb
        rw [hslot] at hx
        cases hx
        exact divisor_nonzero (.inl rfl) hs hr
      · have hx := slot_ok hb
        rw [hslot] at hx
        cases hx
        exact divisor_nonzero (.inr rfl) hs hr
    · contradiction

/-! ## The self-calls a frame makes -/

/-- `adm` admits every measure the self-call may pass, entered with `n`. -/
def Covers (n : Int) (adm : Int → Prop) : Arg → Prop
  | .lowered k => adm (n - k)
  | .other => ∀ m, adm m

theorem covers_split {lo hi n : Int} {adm : Int → Prop} {next : Body} :
    ∀ (l : List Arg), (∀ m, Calls lo hi n (thenBody l next) m → adm m) →
      (∀ a ∈ l, Covers n adm a) ∧ ∀ m, Calls lo hi n next m → adm m
  | [], h => ⟨by simp, h⟩
  | a :: l, h => by
    have rest := covers_split l fun m hm => h m (.next hm)
    refine ⟨fun b hb => ?_, rest.2⟩
    rcases List.mem_cons.mp hb with rfl | hb
    · cases b with
      | lowered k => exact h _ (.lowered k _)
      | other => exact fun m => h m (.other m _)
    · exact rest.1 b hb

/-- The calls a measured body may make: a self-call with an admitted measure, and
any call of a function `A` admits. -/
def Admits (f slot : Nat) (s : Scalar) (adm : Int → Prop) (A : Nat → Prop) (g : Nat)
    (vs : List Value) : Prop :=
  (g = f ∧ ∃ m, vs[slot]? = some (.scalar s m) ∧ adm m) ∨ (g ≠ f ∧ A g)

/-- The measure is an integer of a width of its own, and not every number is admitted. -/
def Bounds (s : Scalar) (adm : Int → Prop) : Prop :=
  (∃ r, s.ownRange = some r) ∧ ¬ ∀ m, adm m

/-- A self-call passes the lowered measure exactly. -/
theorem argOf_admits {H : Host} {frame : List Value} {slot : Nat} {s : Scalar} {n : Int}
    {adm : Int → Prop} (hn : frame[slot]? = some (.scalar s n)) (hadm : Bounds s adm)
    {args : TArgs} (hc : Covers n adm (argOf H.world.target slot args)) {fuel rest : Fuel}
    {vs : List Value} (h : evalArgs H frame args fuel = .ok (vs, rest)) :
    ∃ m, vs[slot]? = some (.scalar s m) ∧ adm m := by
  unfold argOf at hc
  split at hc
  · rename_i ha
    split at hc
    · rename_i hk
      split at hc
      · rename_i hi
        obtain ⟨rfl, _⟩ := hi
        obtain ⟨v, _, _, hv, he⟩ := evalArgs_at args h ha
        obtain ⟨x, y, r, ⟨_, _, hx⟩, ⟨_, _, hy⟩, hr, rfl⟩ := binary_ok he
        have hx := slot_ok hx
        rw [hn] at hx
        cases hx
        obtain ⟨⟨_, hs⟩, _⟩ := hadm
        have := (checked_completes hs hr).2.2
        rw [constant_value _ hk hy] at this
        simp only [ScalarTypes.exact] at this
        exact ⟨_, hv, this ▸ hc⟩
      · exact absurd hc hadm.2
    · exact absurd hc hadm.2
  · exact absurd hc hadm.2

mutual
  theorem safe_measured {H : Host} {frame : List Value} {f slot : Nat} {s : Scalar} {n : Int}
      {adm : Int → Prop} {A : Nat → Prop} (hn : frame[slot]? = some (.scalar s n))
      (hadm : Bounds s adm) :
      ∀ (e : TExpr), (∀ g ∈ e.calls, g ≠ f → A g) →
        (∀ a ∈ selfCalls H.world.target f slot e, Covers n adm a) →
        e.Safe H frame (Admits f slot s adm A)
    | .int _ _, _, _ => trivial
    | .bool _, _, _ => trivial
    | .slot _, _, _ => trivial
    | .neg _ e, hA, hc => safe_measured hn hadm e hA hc
    | .binary _ _ a b, hA, hc => by
      simp only [TExpr.calls, selfCalls, List.mem_append, or_imp, forall_and] at hA hc
      exact ⟨safe_measured hn hadm a hA.1 hc.1, safe_measured hn hadm b hA.2 hc.2⟩
    | .compare _ _ a b, hA, hc => by
      simp only [TExpr.calls, selfCalls, List.mem_append, or_imp, forall_and] at hA hc
      exact ⟨safe_measured hn hadm a hA.1 hc.1, safe_measured hn hadm b hA.2 hc.2⟩
    | .convert _ _ e, hA, hc => safe_measured hn hadm e hA hc
    | .call g args, hA, hc => by
      simp only [TExpr.calls, selfCalls, List.mem_append, List.mem_cons, or_imp, forall_and,
        forall_eq] at hA hc
      refine ⟨safe_measured_args hn hadm args hA.2 hc.1, fun vs _ _ h => ?_⟩
      by_cases hg : g = f
      · simp only [hg, ↓reduceIte, List.mem_singleton, forall_eq] at hc
        exact .inl ⟨hg, argOf_admits hn hadm hc.2 h⟩
      · exact .inr ⟨hg, hA.1 hg⟩
    | .propagate g args, hA, hc => by
      simp only [TExpr.calls, selfCalls, List.mem_append, List.mem_cons, or_imp, forall_and,
        forall_eq] at hA hc
      refine ⟨safe_measured_args hn hadm args hA.2 hc.1, fun vs _ _ h => ?_⟩
      by_cases hg : g = f
      · simp only [hg, ↓reduceIte, List.mem_singleton, forall_eq] at hc
        exact .inl ⟨hg, argOf_admits hn hadm hc.2 h⟩
      · exact .inr ⟨hg, hA.1 hg⟩
    | .construct _ args, hA, hc => safe_measured_args hn hadm args hA hc
    | .field _ _ e, hA, hc => safe_measured hn hadm e hA hc
  theorem safe_measured_args {H : Host} {frame : List Value} {f slot : Nat} {s : Scalar} {n : Int}
      {adm : Int → Prop} {A : Nat → Prop} (hn : frame[slot]? = some (.scalar s n))
      (hadm : Bounds s adm) :
      ∀ (args : TArgs), (∀ g ∈ args.calls, g ≠ f → A g) →
        (∀ a ∈ selfCallsArgs H.world.target f slot args, Covers n adm a) →
        args.Safe H frame (Admits f slot s adm A)
    | .nil, _, _ => trivial
    | .cons e rest, hA, hc => by
      simp only [TArgs.calls, selfCallsArgs, List.mem_append, or_imp, forall_and] at hA hc
      exact ⟨safe_measured hn hadm e hA.1 hc.1, safe_measured_args hn hadm rest hA.2 hc.2⟩
end

/-- The host of a measured body: admitted calls end above the nesting bound, and a
guard that returns held. -/
structure Measuring (H : Host) (tp : List TFunction) (ok : Nat → List Value → Prop)
    (s : Scalar) (lo hi n : Int) : Prop where
  call : CallNoDepth H ok
  guard : ∀ {g tg gd fuel v rest}, tp[g]? = some tg → guardOf H.world.target tg = some gd →
    H.call g [.scalar s n] fuel = .ok (v, rest) → gd.completes lo hi n

theorem guardCall_completes {H : Host} {tp : List TFunction} {ok : Nat → List Value → Prop}
    {s : Scalar} {lo hi n : Int} (hh : Measuring H tp ok s lo hi n) {frame : List Value}
    {slot g : Nat} (hn : frame[slot]? = some (.scalar s n)) {args : TArgs} {gd : Guard}
    (hgd : guardCall H.world.target tp slot g args = some gd) {fuel rest last : Fuel}
    {vs : List Value} {v : Value} (hargs : evalArgs H frame args fuel = .ok (vs, rest))
    (hcall : H.call g vs rest = .ok (v, last)) : gd.completes lo hi n := by
  unfold guardCall at hgd
  split at hgd
  · split at hgd
    · rename_i hi
      subst hi
      obtain ⟨tg, htg, hgd⟩ := Option.bind_eq_some_iff.mp hgd
      obtain ⟨x, _, hx, hargs⟩ := andThen_ok hargs
      obtain ⟨_, _, hnil, hargs⟩ := andThen_ok hargs
      cases hnil
      have hx := slot_ok hx
      rw [hn] at hx
      cases hx
      cases hargs
      exact hh.guard htg hgd hcall
    · contradiction
  · contradiction

/-- The self-calls after a guard that completed. -/
theorem guarded_calls {lo hi n : Int} {adm : Int → Prop} {g : Option Guard} {next : Body}
    (hg : ∀ gd, g = some gd → gd.completes lo hi n)
    (h : ∀ m, Calls lo hi n (guarded g next) m → adm m) :
    ∀ m, Calls lo hi n next m → adm m := by
  intro m hm
  cases g with
  | none => exact h m hm
  | some gd => exact h m (.ok (hg gd rfl) hm)

theorem propagate_ok {H : Host} {frame : List Value} {g : Nat} {args : TArgs} {fuel rest : Fuel}
    {v : Value} (h : eval H frame (.propagate g args) fuel = .ok (v, rest)) :
    ∃ f₁ f₂ vs, evalArgs H frame args f₁ = .ok (vs, f₂) ∧ H.call g vs f₂ = .ok (v, rest) := by
  obtain ⟨_, _, _, h⟩ := andThen_ok h
  obtain ⟨vs, _, hargs, h⟩ := andThen_ok h
  exact ⟨_, _, vs, hargs, h⟩

theorem runStmt_expr {H : Host} {frame after : List Value} {st : TStmt} {fuel rest : Fuel}
    (h : runStmt H frame st fuel = .ok (after, rest)) :
    st = .flush ∨ ∃ v last, eval H frame st.expr fuel = .ok (v, last) := by
  cases st <;> first
    | exact .inl rfl
    | (obtain ⟨v, last, he, _⟩ := andThen_ok h; exact .inr ⟨v, last, he⟩)

theorem guardStmt_completes {H : Host} {tp : List TFunction} {ok : Nat → List Value → Prop}
    {s : Scalar} {lo hi n : Int} (hh : Measuring H tp ok s lo hi n) {frame after : List Value}
    {slot : Nat} (hn : frame[slot]? = some (.scalar s n)) {st : TStmt} {gd : Guard}
    (hgd : guardStmt H.world.target tp slot st.expr = some gd) {fuel rest : Fuel}
    (h : runStmt H frame st fuel = .ok (after, rest)) : gd.completes lo hi n := by
  obtain rfl | ⟨v, last, he⟩ := runStmt_expr h
  · contradiction
  unfold guardStmt at hgd
  split at hgd
  · rename_i hst
    rw [hst] at he
    obtain ⟨_, _, _, hargs, hcall⟩ := propagate_ok he
    exact guardCall_completes hh hn hgd hargs hcall
  · contradiction

/-- The statements keep clear of the nesting bound. When they complete, the
measure is unchanged and what follows may make the self-calls that remain. -/
theorem runStmts_measured {H : Host} {tp : List TFunction} {f slot : Nat} {s : Scalar}
    {lo hi n : Int} {adm : Int → Prop} {A : Nat → Prop}
    (hh : Measuring H tp (Admits f slot s adm A) s lo hi n) (hadm : Bounds s adm) {next : Body} :
    ∀ (body : List TStmt) (frame : List Value) (fuel : Fuel),
      frame[slot]? = some (.scalar s n) → (∀ g ∈ stmtCalls body, g ≠ f → A g) →
      (∀ m, Calls lo hi n (stmtsBody H.world.target tp f slot body next) m → adm m) →
      NoDepth (runStmts H frame body fuel) ∧
        ∀ after rest, runStmts H frame body fuel = .ok (after, rest) →
          after[slot]? = some (.scalar s n) ∧ ∀ m, Calls lo hi n next m → adm m
  | [], frame, _, hn, _, hc => ⟨noDepth_ok _, fun _ _ h => by cases h; exact ⟨hn, hc⟩⟩
  | st :: body, frame, fuel, hn, hA, hc => by
    simp only [stmtCalls, List.flatMap_cons, List.mem_append, or_imp, forall_and] at hA
    obtain ⟨hself, hrest⟩ := covers_split _ hc
    have step := fun after rest (h : runStmt H frame st fuel = .ok (after, rest)) =>
      runStmts_measured hh hadm (next := next) body after rest (runStmt_slot hn h) hA.2
        (guarded_calls (fun gd hgd => guardStmt_completes hh hn hgd h) hrest)
    refine ⟨(runStmt_noDepth hh.call st fuel (safe_measured hn hadm _ hA.1 hself)).andThen
      fun after rest h => (step after rest h).1, fun after rest h => ?_⟩
    obtain ⟨mid, last, h1, h2⟩ := andThen_ok h
    exact (step mid last h1).2 after rest h2

theorem runBlock_measured {H : Host} {tp : List TFunction} {f slot : Nat} {s : Scalar}
    {lo hi n : Int} {adm : Int → Prop} {A : Nat → Prop}
    (hh : Measuring H tp (Admits f slot s adm A) s lo hi n) (hadm : Bounds s adm) :
    ∀ (b : TBlock) (frame : List Value) (errors : List ArithError) (fuel : Fuel),
      frame[slot]? = some (.scalar s n) → (∀ g ∈ b.calls, g ≠ f → A g) →
      (∀ m, Calls lo hi n (bodyOf H.world.target tp f slot b) m → adm m) →
      NoDepth (runBlock H b frame errors fuel)
  | .ret body none, frame, _, fuel, hn, hA, hc =>
    (runStmts_measured hh hadm body frame fuel hn hA hc).1.andThen fun _ _ _ => noDepth_ok _
  | .ret body (some e), frame, _, fuel, hn, hA, hc => by
    simp only [TBlock.calls, List.mem_append, or_imp, forall_and] at hA
    obtain ⟨h1, h2⟩ := runStmts_measured hh hadm body frame fuel hn hA.1 hc
    refine h1.andThen fun after rest h => ?_
    obtain ⟨hn, hc⟩ := h2 after rest h
    exact eval_noDepth hh.call e rest (safe_measured hn hadm e hA.2 (covers_split _ hc).1)
  | .raise body r, frame, _, fuel, hn, hA, hc => by
    refine (runStmts_measured hh hadm body frame fuel hn hA hc).1.andThen fun _ _ _ => ?_
    split
    · simp [NoDepth]
    · split <;> simp [NoDepth]
  | .handle body g args ok err, frame, errors, fuel, hn, hA, hc => by
    simp only [TBlock.calls, List.mem_append, List.mem_cons, or_imp, forall_and, forall_eq] at hA
    obtain ⟨h1, h2⟩ := runStmts_measured hh hadm body frame fuel hn hA.1 hc
    refine h1.andThen fun after rest h => ?_
    obtain ⟨hn, hc⟩ := h2 after rest h
    obtain ⟨hself, hc⟩ := covers_split _ hc
    simp only [List.mem_append, or_imp, forall_and] at hself
    refine (evalArgs_noDepth hh.call args rest
      (safe_measured_args hn hadm args hA.2.1.2 hself.1)).andThen fun vs last hargs => ?_
    have hcall : Admits f slot s adm A g vs := by
      by_cases hg : g = f
      · have := hself.2
        simp only [hg, ↓reduceIte, List.mem_singleton, forall_eq] at this
        exact .inl ⟨hg, argOf_admits hn hadm this hargs⟩
      · exact .inr ⟨hg, hA.2.1.1 hg⟩
    refine noDepth_handle (hh.call g vs last hcall) (fun _ _ _ hr => ?_) (fun _ _ _ => ?_)
    · refine runBlock_measured hh hadm ok _ _ _ ?_ hA.2.2.1
        (guarded_calls (fun gd hgd => guardCall_completes hh hn hgd hargs hr)
          fun m hm => hc m (.left hm))
      rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp hn).1, hn]
    · exact runBlock_measured hh hadm err _ _ _ hn hA.2.2.2 fun m hm => hc m (.right hm)

/-! ## The measured depth -/

/-- An invocation, one frame in. -/
theorem invoke_enter {w : World} {tp : List TFunction} {f : Nat} {tf : TFunction}
    (htf : tp[f]? = some tf) {d : Nat} {may : Permit} {args : List Value} {fuel : Fuel}
    (h : valuesAre w args tf.sig.params = true → ∀ may fuel,
      NoDepth (runBlock ⟨w, tf.sig.throws, may, invoke w tp d may⟩ tf.body args [] fuel)) :
    NoDepth (invoke w tp (d + 1) may f args fuel) := by
  refine (noDepth_call f fuel).andThen fun _ fuel _ => ?_
  simp only [htf]
  split
  · rename_i ha
    exact noDepth_confined (h ha _ _)
  · simp [NoDepth]

/-- A self-recursion whose measure nests at most `k` frames, over callees that
need at most `below`, fits in `k + below` frames. -/
theorem self_noDepth {w : World} {tp : List TFunction} {f slot : Nat} {tf : TFunction}
    {s : Scalar} {lo hi : Int} (htf : tp[f]? = some tf)
    (hp : tf.sig.params[slot]? = some (.scalar s)) (hr : s.ownRange = some (lo, hi))
    (hb : bodyFrames lo hi (bodyOf w.target tp f slot tf.body) ≠ 0) {below : Nat}
    (hbelow : ∀ g ∈ tf.body.calls, g ≠ f → ∀ d may args fuel, below ≤ d →
      NoDepth (invoke w tp d may g args fuel)) :
    ∀ (k d : Nat) (may : Permit) (args : List Value) (fuel : Fuel) (n : Int), k + below ≤ d →
      args[slot]? = some (.scalar s n) →
      (∀ r, Nested lo hi (bodyOf w.target tp f slot tf.body) n r → r + 1 ≤ k) →
      NoDepth (invoke w tp d may f args fuel) := by
  intro k
  induction k with
  | zero => intro _ _ _ _ n _ _ h; exact absurd (h 0 (.here n)) (by omega)
  | succ k ih =>
    intro d may args fuel n hd hn hnest
    obtain ⟨d, rfl⟩ : ∃ e, d = e + 1 := ⟨d - 1, by omega⟩
    refine invoke_enter htf fun ha may fuel => ?_
    obtain ⟨v, hv, hty⟩ := slot_typed ha hp
    rw [hn] at hv
    cases hv
    have hrange : lo ≤ n ∧ n ≤ hi := by
      simp only [Value.is, decide_true, Bool.true_and] at hty
      exact fits_range hr hty
    obtain ⟨step, _, _, hstep, _, _, hcalls⟩ := ScalarCallRecursion.measured_call lo hi _ hb
    refine runBlock_measured (tp := tp) (lo := lo) (hi := hi)
      (adm := fun m => m < n ∧ ∀ r, Nested lo hi (bodyOf w.target tp f slot tf.body) m r →
        r + 1 ≤ k)
      (A := fun g => g ∈ tf.body.calls ∧ g ≠ f) ⟨?_, ?_⟩ ⟨⟨_, hr⟩, fun h => by have := (h n).1; omega⟩
      tf.body args [] fuel hn (fun g hg hne => ⟨hg, hne⟩) (fun m hm => ⟨?_, fun r hr => ?_⟩)
    · intro g vs fuel hg
      rcases hg with ⟨rfl, m, hm, _, hadm⟩ | ⟨_, hg, hne⟩
      · exact ih d may vs fuel m (by omega) hm hadm
      · exact hbelow g hg hne d may vs fuel (by omega)
    · intro g tg gd fuel v rest htg hgd h
      exact invoke_guard hr htg hgd h
    · have := hcalls n m hrange.1 hrange.2 hm; omega
    · have := hnest (r + 1) (.deeper hm hr); omega

theorem least_mem : ∀ {l : List Nat} {n : Nat}, least l = some n → n ∈ l
  | [], _, h => by simp [least] at h
  | m :: rest, n, h => by
    unfold least at h
    split at h
    · cases h; simp
    · rename_i k hk
      cases h
      have := least_mem hk
      rcases Nat.le_total m k with hle | hle
      · simp [Nat.min_eq_left hle]
      · simp [Nat.min_eq_right hle, this]

theorem most_bounds : ∀ {l : List (Option Nat)} {n : Nat}, most l = some n →
    ∀ x ∈ l, ∃ m, x = some m ∧ m ≤ n
  | [], _, _, _, hx => by simp at hx
  | y :: rest, n, h, x, hx => by
    simp only [most, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨a, rfl, b, hb, rfl⟩ := h
    rcases List.mem_cons.mp hx with rfl | hx
    · exact ⟨a, rfl, Nat.le_max_left a b⟩
    · obtain ⟨m, hm, hle⟩ := most_bounds hb x hx
      exact ⟨m, hm, Nat.le_trans hle (Nat.le_max_right a b)⟩

/-- What a measured frame count says. -/
theorem ownFrames_some {t : Option Width} {tp : List TFunction} {f : Nat} {tf : TFunction}
    {own : Nat} (h : ownFrames t tp f tf = some own) :
    ∃ slot s lo hi, tf.sig.params[slot]? = some (.scalar s) ∧ s.ownRange = some (lo, hi) ∧
      bodyFrames lo hi (bodyOf t tp f slot tf.body) = own ∧ 0 < own := by
  have hm := least_mem h
  simp only [List.mem_filter, List.mem_map, decide_eq_true_eq] at hm
  obtain ⟨⟨slot, _, hs⟩, hpos⟩ := hm
  unfold slotFrames at hs
  split at hs
  · rename_i s hp
    split at hs
    · omega
    · split at hs
      · rename_i lo hi hr
        exact ⟨slot, s, lo, hi, hp, hr, by omega, hpos⟩
      · omega
  · omega

/-- **A measured depth is a bound.** Entered with any arguments, a function with a
measured depth never needs more frames. -/
theorem depthOf_noDepth {w : World} {tp : List TFunction} :
    ∀ (n f depth : Nat), depthOf w.target tp n f = some depth →
      ∀ d (may : Permit) args fuel, depth ≤ d → NoDepth (invoke w tp d may f args fuel) := by
  intro n
  induction n with
  | zero => intro f depth h; simp [depthOf] at h
  | succ n ih =>
    intro f depth h d may args fuel hd
    unfold depthOf at h
    split at h
    · contradiction
    split at h
    · contradiction
    rename_i tf htf
    simp only [Option.bind_eq_some_iff] at h
    obtain ⟨own, hown, h⟩ := h
    split at h
    · contradiction
    simp only [Option.bind_eq_some_iff] at h
    obtain ⟨below, hbelow, h⟩ := h
    split at h
    · cases h
      have callee : ∀ g ∈ tf.body.calls, g ≠ f → ∀ d may args fuel, below ≤ d →
          NoDepth (invoke w tp d may g args fuel) := by
        intro g hg hne d may args fuel hle
        obtain ⟨m, hm, hmb⟩ := most_bounds hbelow _ (List.mem_map.mpr
          ⟨g, List.mem_eraseDups.mpr (List.mem_filter.mpr ⟨hg, by simpa using hne⟩), rfl⟩)
        exact ih g m hm d may args fuel (by omega)
      split at hown
      · obtain ⟨slot, s, lo, hi, hp, hr, hb, hpos⟩ := ownFrames_some hown
        obtain ⟨d, rfl⟩ : ∃ e, d = e + 1 := ⟨d - 1, by omega⟩
        by_cases ha : valuesAre w args tf.sig.params = true
        · obtain ⟨v, hv, hty⟩ := slot_typed ha hp
          obtain ⟨x, rfl, hx⟩ := scalar_is hty
          obtain ⟨h1, h2⟩ := fits_range hr hx
          refine self_noDepth htf hp hr (by omega) callee own (d + 1) may args fuel x hd hv
            fun r hn => ?_
          have := ScalarCallRecursion.measured_depth lo hi _ (by omega) x r h1 h2 hn
          omega
        · exact invoke_enter htf fun h => absurd h ha
      · rename_i hself
        cases hown
        obtain ⟨d, rfl⟩ : ∃ e, d = e + 1 := ⟨d - 1, by omega⟩
        refine invoke_enter htf fun _ may fuel => ?_
        refine runBlock_noDepth (ok := fun g _ => g ∈ tf.body.calls)
          (fun g vs fuel hg => callee g hg ?_ d may vs fuel (by omega)) tf.body args [] fuel
          fun g hg _ => hg
        rintro rfl
        exact hself (by simpa using hg)
    · contradiction

theorem depthOf_le {t : Option Width} {tp : List TFunction} {n f depth : Nat}
    (h : depthOf t tp n f = some depth) : depth ≤ maxDepth := by
  cases n with
  | zero => simp [depthOf] at h
  | succ n =>
    unfold depthOf at h
    split at h
    · contradiction
    split at h
    · contradiction
    simp only [Option.bind_eq_some_iff] at h
    obtain ⟨_, _, h⟩ := h
    split at h
    · contradiction
    simp only [Option.bind_eq_some_iff] at h
    obtain ⟨_, _, h⟩ := h
    split at h
    · cases h; assumption
    · contradiction

/-- **The measure rule is sound.** A function with a measured depth never reaches
the route's nesting bound, for any arguments and any other bounds. -/
theorem measured_noDepth {w : World} {tp : List TFunction} {f : Nat}
    (h : measured w.target tp f = true) (args : List Value) (fuel : Fuel) :
    NoDepth (run w tp f args fuel) := by
  obtain ⟨depth, h⟩ := Option.isSome_iff_exists.mp h
  exact depthOf_noDepth _ f depth h frames .all args fuel
    (Nat.le_trans (depthOf_le h) (by simp [frames]))

/-! ## Admission -/

/-- **An admitted library is sound without the nesting bound.** A call of any of
its functions with arguments of the parameter types returns a value of the result
type, stops at a named fault, raises a declared error, or reaches a step or call
bound that was set. -/
theorem admitted_library_is_sound {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) (admitted : admitLibrary w.target tp = .admitted) {f : Nat}
    {fn : Function} (hf : p[f]? = some fn) {args : List Value}
    (typed : valuesAre w args fn.params = true) (fuel : Fuel) :
    (∃ v rest, run w tp f args fuel = .ok (v, rest) ∧ v.is w fn.result = true) ∨
      (∃ e, run w tp f args fuel = .error (.fault e) ∧ e ∈ programErrors tp) ∨
      (∃ e rest, run w tp f args fuel = .error (.raised e rest) ∧ fn.row.throws = true ∧
        e ∈ programErrors tp) ∨
      (¬ fuel.Free ∧
        (run w tp f args fuel = .error .steps ∨ run w tp f args fuel = .error .calls)) := by
  have hlt : f < tp.length := by
    have hsigs := (check_sound accepted).2.1
    have := congrArg List.length hsigs
    simp only [List.length_map] at this
    exact this ▸ (List.getElem?_eq_some_iff.mp hf).1
  have hd : recurs tp f = true → NoDepth (run w tp f args fuel) := by
    intro hr
    have hany : anyRecursive tp = true :=
      List.any_eq_true.mpr ⟨f, List.mem_range.mpr hlt, hr⟩
    unfold admitLibrary at admitted
    rcases ScalarCallRecursion.measured_admission _ _ admitted with h | h
    · simp [recursionDecision, hany] at h
    · exact measured_noDepth (List.all_eq_true.mp h f (List.mem_range.mpr hlt)) args fuel
  rcases checked_program_is_sound accepted hf typed fuel with h | h | h | h | ⟨hr, h⟩
  · exact .inl h
  · exact .inr (.inl h)
  · exact .inr (.inr (.inl h))
  · exact .inr (.inr (.inr h))
  · exact absurd h (hd hr)

/-- **Every call of an admitted library ends**, recursion included, when no step or
call bound is set. -/
theorem admitted_library_is_total {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) (admitted : admitLibrary w.target tp = .admitted) {f : Nat}
    {fn : Function} (hf : p[f]? = some fn) {args : List Value}
    (typed : valuesAre w args fn.params = true) :
    (∃ v rest, run w tp f args .unlimited = .ok (v, rest) ∧ v.is w fn.result = true) ∨
      (∃ e, run w tp f args .unlimited = .error (.fault e) ∧ e ∈ programErrors tp) ∨
      (∃ e rest, run w tp f args .unlimited = .error (.raised e rest) ∧ fn.row.throws = true ∧
        e ∈ programErrors tp) := by
  rcases admitted_library_is_sound accepted admitted hf typed .unlimited with h | h | h | ⟨h, _⟩
  · exact .inl h
  · exact .inr (.inl h)
  · exact .inr (.inr h)
  · exact absurd ⟨rfl, rfl⟩ h

/-! A function in a cycle has no bounded call chain. -/

theorem spread_mono {tp : List TFunction} : ∀ (n : Nat) (seen : List Nat) (f : Nat),
    f ∈ seen → f ∈ spread tp n seen
  | 0, _, _, h => h
  | n + 1, seen, f, h => by
    simp only [spread]
    split
    · exact h
    · exact spread_mono n _ f (List.mem_append_left _ h)

/-- `spread` adds only callees of what it holds. -/
theorem spread_sound {tp : List TFunction} {P : Nat → Prop}
    (hstep : ∀ f g, P f → g ∈ callees tp f → P g) : ∀ (n : Nat) (seen : List Nat),
      (∀ f ∈ seen, P f) → ∀ f ∈ spread tp n seen, P f
  | 0, _, h => h
  | n + 1, seen, h => by
    simp only [spread]
    split
    · exact h
    · refine spread_sound hstep n _ fun f hf => ?_
      rcases List.mem_append.mp hf with hf | hf
      · exact h f hf
      · obtain ⟨g, hg, hgf⟩ := List.mem_flatMap.mp
          (List.mem_filter.mp (List.mem_eraseDups.mp hf)).1
        exact hstep g f (h g hg) hgf

theorem depthOk_callee {tp : List TFunction} {n f g : Nat} (h : depthOk tp (n + 1) f = true)
    (hg : g ∈ callees tp f) : depthOk tp n g = true := by
  simp only [depthOk] at h
  unfold callees at hg
  split at h
  · contradiction
  · rename_i tf htf
    simp only [htf] at hg
    exact List.all_eq_true.mp h g hg

theorem depthOk_succ {tp : List TFunction} : ∀ {n f : Nat}, depthOk tp n f = true →
    depthOk tp (n + 1) f = true
  | 0, _, h => by simp [depthOk] at h
  | n + 1, f, h => by
    simp only [depthOk] at h
    unfold depthOk
    split at h
    · contradiction
    · rename_i tf htf
      exact List.all_eq_true.mpr fun g hg => depthOk_succ (List.all_eq_true.mp h g hg)

theorem recursive_recurs {tp : List TFunction} {f : Nat} (h : recursive tp f = true) :
    recurs tp f = true := by
  have none : ∀ n, depthOk tp n f = false := by
    intro n
    induction n with
    | zero => rfl
    | succ n ih =>
      cases hd : depthOk tp (n + 1) f with
      | false => rfl
      | true =>
        obtain ⟨g, hg, hr⟩ := List.any_eq_true.mp h
        have := spread_sound (P := fun g => depthOk tp n g = true)
          (fun a b ha hb => by
            cases n with
            | zero => simp [depthOk] at ha
            | succ n => exact depthOk_succ (depthOk_callee ha hb))
          tp.length [g] (by simpa using depthOk_callee hd hg) f (by simpa [reached] using hr)
        rw [ih] at this
        contradiction
  simp [recurs, none]

/-- **An admitted executable.** The closed run of its entry ended within the
route's bounds, in a value of the entry's result type or in an error its row
declares. Every recursive function was invoked by that run, or never reaches the
nesting bound for any arguments. -/
theorem admitted_run_is_sound {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) {entry : Nat} {fn : Function} (hf : p[entry]? = some fn)
    (closed : fn.params = []) (admitted : admitRun w tp entry = .admitted) :
    ∃ rest : Fuel,
      ((∃ v, run w tp entry [] .route = .ok (v, rest) ∧ v.is w fn.result = true) ∨
        (∃ e, run w tp entry [] .route = .error (.raised e rest) ∧ fn.row.throws = true ∧
          e ∈ programErrors tp)) ∧
      ∀ f, f < tp.length → recursive tp f = true → f ∈ rest.invoked ∨
        ∀ args fuel, NoDepth (run w tp f args fuel) := by
  have bounded : ∀ rest : Fuel, completed (run w tp entry [] .route) = some rest.invoked →
      ∀ f, f < tp.length → recursive tp f = true → f ∈ rest.invoked ∨
        ∀ args fuel, NoDepth (run w tp f args fuel) := by
    intro rest hc f hlt hr
    by_cases hi : f ∈ rest.invoked
    · exact .inl hi
    refine .inr fun args fuel => ?_
    have hmem : f ∈ unreached tp rest.invoked :=
      List.mem_filter.mpr ⟨List.mem_range.mpr hlt, by simp [hr, hi]⟩
    unfold admitRun at admitted
    simp only [hc] at admitted
    rcases ScalarCallRecursion.measured_admission _ _ admitted with h | h
    · have hany : anyRecursive tp = true :=
        List.any_eq_true.mpr ⟨f, List.mem_range.mpr hlt, recursive_recurs hr⟩
      have := (ScalarCallRecursion.admitted_recursion_is_bounded _ _ _ (hany ▸ h)).2.2
      rw [List.isEmpty_iff.mp this] at hmem
      simp at hmem
    · refine measured_noDepth (List.all_eq_true.mp h f (List.mem_filter.mpr
        ⟨List.mem_range.mpr hlt, ?_⟩)) args fuel
      simp only [Bool.and_eq_true, Bool.not_eq_true', List.any_eq_true]
      exact ⟨by simp [hi], f, spread_mono _ _ _ (by simp), by simpa using hmem⟩
  have refused : completed (run w tp entry [] .route) ≠ none := by
    intro hn
    unfold admitRun at admitted
    simp [hn, recursionDecision] at admitted
  have typed : valuesAre w [] fn.params = true := by rw [closed]; rfl
  rcases checked_program_is_sound accepted hf typed .route with
    ⟨v, rest, h, hv⟩ | ⟨e, h, _⟩ | ⟨e, rest, h, ht, he⟩ | ⟨_, h | h⟩ | ⟨_, h⟩
  · exact ⟨rest, .inl ⟨v, h, hv⟩, bounded rest (by rw [h]; rfl)⟩
  · exact absurd (by rw [h]; rfl) refused
  · exact ⟨rest, .inr ⟨e, h, ht, he⟩, bounded rest (by rw [h]; rfl)⟩
  all_goals exact absurd (by rw [h]; rfl) refused

/-! ## The decision the vectors compare -/

/-- A module, and the entry of its closed run; a library names none. -/
structure Question where
  target : Option Width
  records : List Record
  program : List Function
  entry : Option Nat

inductive Admission where
  /-- The checker refuses the module. -/
  | refused
  | admitted
  | library
  | run
  | unreached
  deriving DecidableEq, Repr

def admission : Decision → Admission
  | .admitted => .admitted
  | .refuseLibrary => .library
  | .refuseRun => .run
  | .refuseUnreached => .unreached

def decideAdmission (q : Question) : Admission :=
  match check ⟨q.target, q.records⟩ q.program with
  | none => .refused
  | some tp =>
    match q.entry with
    | none => admission (admitLibrary q.target tp)
    | some entry => admission (admitRun ⟨q.target, q.records⟩ tp entry)

/-! ## The rules are needed, and the statements are not vacuous -/

def u8 : Ty := .scalar .u8
def raising : Row := .listed true false

/-- `sum(n) = n + sum(n - 1)` on `u8`, its base case the error of `n - 1`; capped
at 62 by `n + 193`. -/
def sumProgram (capped : Bool) : List Function :=
  [⟨raising, [u8], u8, .handle (if capped then [.discard (.propagate 2 (.cons (.slot 0) .nil))]
      else []) 1 (.cons (.slot 0) .nil) true
      (.ret [.bind none (.propagate 0 (.cons (.binary .sub (.slot 0) (.int 1)) .nil))]
        (some (.binary .add (.slot 0) (.slot 2))))
      (.ret [] (some (.int 0)))⟩,
    ⟨raising, [u8], u8, .ret [] (some (.binary .sub (.slot 0) (.int 1)))⟩,
    ⟨raising, [u8], u8, .ret [] (some (.binary .add (.slot 0) (.int 193)))⟩]

/-- The typed `sum` measures as `QCore.ScalarCallRecursion.cappedSum` does. -/
theorem typed_sum_is_measured :
    ((check bare (sumProgram true)).map fun tp =>
      ((tp[0]?).bind (ownFrames none tp 0), depthOf none tp 65 0)) = some (some 63, some 64) := by
  decide

/-- Without the cap the measure is found and the depth bound refuses it. -/
theorem uncapped_sum_is_refused :
    decideAdmission ⟨none, [], sumProgram true, none⟩ = .admitted ∧
      decideAdmission ⟨none, [], sumProgram false, none⟩ = .library := by decide

set_option maxRecDepth 8000 in
/-- The refused library does reach the nesting bound, and the admitted one raises
its cap's error for the same argument. -/
theorem the_measure_rule_is_needed :
    decideCase ⟨none, sumProgram false, 0, [200]⟩ = .depth ∧
      decideCase ⟨none, sumProgram true, 0, [200]⟩ = .raised .overflow := by decide

/-- In the chain bound a cycle counts once, however many functions it has: here
`0` calls the cycle of `1` and `2`, which calls `3`. -/
theorem a_cycle_counts_once :
    let to := fun f => TExpr.call f .nil
    let tp : List TFunction := [[to 1], [to 2], [to 1, to 3], []].map fun calls =>
      ⟨⟨[], i32, false⟩, .absent, .ret (calls.map .discard) none⟩
    condensed tp 3 0 = true ∧ condensed tp 2 0 = false ∧ condensed tp 2 1 = true ∧
      (List.range 4).map (recursive tp) = [false, true, true, false] ∧
      (List.range 4).map (recurs tp) = [true, true, true, false] := by decide

end QCore.ScalarCallsAdmission
