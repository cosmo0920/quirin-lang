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

import QCore.FloatText

/-! Shortest round-trip decimal rendering for IEEE 754 binary formats
(card `W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF`).

For any valid IEEE 754 binary format `f` (`binary32`, `binary64`) and any finite
nonzero magnitude `N` (`Rep f N`, `0 < N`), this module:

1. Characterizes the exact rounding interval `InInterval f N n d` of rationals
   `n / d` (in units of `2^(-f.qneg)`) that round back to `N` under
   `QCore.Ieee754.roundMag` (`roundMag_eq_some_iff`).
2. Computes the canonical shortest decimal `(m, e)` (`shortestDec f N`,
   representing `m * 10^e` with `0 < m`) by binary search over exponents `e : Int`
   for the largest exponent whose interval contains an integer multiple of `10^e`,
   choosing the closest integer to `N` and breaking exact midpoint ties upward
   (matching Dragon4 / Rust's `scalar_floats::shortest_digits`).
3. Proves:
   * `shortest_dec_rounds_back` (and `shortest_dec_round_signed`): the decimal
     rounds back to the target IEEE-754 float via `QCore.Ieee754.roundMag` / `round`;
   * `no_shorter_dec_rounds_back`: no strictly shorter positive decimal rounds
     back to `N`;
   * `shortest_dec_no_trailing_zero`: the shortest significand is not divisible by 10;
   * `shortest_dec_closest_and_tie_up` & `shortest_dec_unique`: uniqueness of the
     canonical shortest decimal under largest-exponent and closest-with-tie-up;
   * `decText` & `decText_congr`: ECMAScript `Number::toString` formatting
     (matching `scalar_floats::render_dec`), invariant across NaN payloads;
   * `shortestDec_examples` & `decText_examples`: concrete boundary, subnormal,
     power-of-two, tie-break, and layout-threshold vectors verified in the kernel.

No project axiom is used. -/
namespace QCore.FloatRenderRoundtrip

open QCore.Ieee754
open QCore.ScalarCallsOutput (code decimal number)

/-! ## Exact rounding interval of a finite nonzero magnitude -/

/-- One unit in the last place of `N`, in units of `2^(-f.qneg)`. -/
def ulp (f : Format) (N : Nat) : Nat := 2 ^ shift f N

/-- Whether `N` is a power of two strictly above the subnormal/lowest-normal boundary
(`2^tw`), where the lower binade has half the spacing. -/
def isPow2Drop (f : Format) (N : Nat) : Bool :=
  decide (0 < shift f N ∧ sig f N = 2 ^ f.tw)

/-- The immediate predecessor of `N` in the unbounded grid `UnbRep f`. -/
def prevMag (f : Format) (N : Nat) : Nat :=
  if isPow2Drop f N then N - 2 ^ (shift f N - 1) else N - ulp f N

/-- The immediate successor of `N` in the unbounded grid `UnbRep f`. -/
def nextMag (f : Format) (N : Nat) : Nat := N + ulp f N

/-- Four times the lower rounding midpoint of `N`, in units of `2^(-f.qneg)`. -/
def lo4 (f : Format) (N : Nat) : Nat :=
  if isPow2Drop f N then 4 * N - ulp f N else 4 * N - 2 * ulp f N

/-- Four times the upper rounding midpoint of `N`, in units of `2^(-f.qneg)`. -/
def hi4 (f : Format) (N : Nat) : Nat := 4 * N + 2 * ulp f N

/-- Whether `N`'s significand (and bit pattern) is even: ties round to `N`. -/
def isEven (f : Format) (N : Nat) : Bool := decide (sig f N % 2 = 0)

/-- The exact rounding interval of `N` for a rational `n / d` (`d > 0`). -/
def InInterval (f : Format) (N n d : Nat) : Prop :=
  if isEven f N then lo4 f N * d ≤ 4 * n ∧ 4 * n ≤ hi4 f N * d
  else lo4 f N * d < 4 * n ∧ 4 * n < hi4 f N * d

theorem ulp_pos (f : Format) (N : Nat) : 0 < ulp f N := Nat.two_pow_pos _

theorem sig_pos {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) : 0 < sig f N := by
  have hc := sig_mul_shift hN
  by_cases h0 : sig f N = 0
  · rw [h0, Nat.zero_mul] at hc; omega
  · omega

theorem sig_ge_of_shift_pos {f : Format} {N : Nat} (hpos : 0 < N) (hs : 0 < shift f N) :
    2 ^ f.tw ≤ sig f N := by
  apply sig_ge f (by omega)
  simp only [shift, ilog2_eq] at hs
  omega

theorem ulp_le_N {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) : ulp f N ≤ N := by
  have hc := sig_mul_shift hN
  have hs := sig_pos hN hpos
  unfold ulp
  calc 2 ^ shift f N = 1 * 2 ^ shift f N := (Nat.one_mul _).symm
    _ ≤ sig f N * 2 ^ shift f N := Nat.mul_le_mul_right _ hs
    _ = N := hc

theorem prevMag_eq_sub {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    (isPow2Drop f N = true →
      prevMag f N = (2 ^ f.p - 1) * 2 ^ (shift f N - 1) ∧
      2 * prevMag f N + ulp f N = 2 * N) ∧
    (isPow2Drop f N = false →
      prevMag f N = (sig f N - 1) * 2 ^ shift f N ∧
      prevMag f N + ulp f N = N) := by
  have hc := sig_mul_shift hN
  have hsp := sig_pos hN hpos
  have hu := ulp_le_N hN hpos
  constructor
  · intro hd
    have ⟨hs, hsig⟩ : 0 < shift f N ∧ sig f N = 2 ^ f.tw := by
      simpa [isPow2Drop] using hd
    have hpow : 2 ^ shift f N = 2 * 2 ^ (shift f N - 1) := by
      rw [← Nat.pow_succ']; congr 1; omega
    have hN2 : N = 2 ^ f.p * 2 ^ (shift f N - 1) := by
      calc N = sig f N * 2 ^ shift f N := hc.symm
        _ = 2 ^ f.tw * (2 * 2 ^ (shift f N - 1)) := by rw [hsig, hpow]
        _ = (2 * 2 ^ f.tw) * 2 ^ (shift f N - 1) := by ac_rfl
        _ = 2 ^ f.p * 2 ^ (shift f N - 1) := by rw [pow_p f]; rfl
    have hsub : (2 ^ f.p - 1) * 2 ^ (shift f N - 1) = N - 2 ^ (shift f N - 1) := by
      calc (2 ^ f.p - 1) * 2 ^ (shift f N - 1)
          = 2 ^ f.p * 2 ^ (shift f N - 1) - 1 * 2 ^ (shift f N - 1) := Nat.sub_mul _ _ _
        _ = N - 2 ^ (shift f N - 1) := by rw [← hN2, Nat.one_mul]
    have hle : 2 ^ (shift f N - 1) ≤ N := by
      calc 2 ^ (shift f N - 1) = 1 * 2 ^ (shift f N - 1) := (Nat.one_mul _).symm
        _ ≤ 2 ^ f.p * 2 ^ (shift f N - 1) := Nat.mul_le_mul_right _ (Nat.two_pow_pos _)
        _ = N := hN2.symm
    refine ⟨by simp only [prevMag, hd, ↓reduceIte]; exact hsub.symm, ?_⟩
    simp only [prevMag, hd, ↓reduceIte, ulp, hpow]
    omega
  · intro hd
    have hsub : (sig f N - 1) * 2 ^ shift f N = N - ulp f N := by
      rw [Nat.sub_mul, Nat.one_mul, hc]; rfl
    refine ⟨by simp [prevMag, hd, hsub], ?_⟩
    simp only [prevMag, hd, Bool.false_eq_true, ↓reduceIte]
    omega

theorem prevMag_lt {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) : prevMag f N < N := by
  have h := prevMag_eq_sub hN hpos
  have hu := ulp_pos f N
  cases hd : isPow2Drop f N with
  | true => have := (h.1 hd).2; omega
  | false => have := (h.2 hd).2; omega

theorem lt_nextMag (f : Format) (N : Nat) : N < nextMag f N := by
  unfold nextMag; have := ulp_pos f N; omega

theorem lo4_eq {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    lo4 f N = 2 * (prevMag f N + N) := by
  have h := prevMag_eq_sub hN hpos
  have hu := ulp_le_N hN hpos
  cases hd : isPow2Drop f N with
  | true =>
    have h2 := (h.1 hd).2
    simp only [lo4, hd, ↓reduceIte]; omega
  | false =>
    have h2 := (h.2 hd).2
    simp only [lo4, hd, Bool.false_eq_true, ↓reduceIte]; omega

theorem hi4_eq (f : Format) (N : Nat) : hi4 f N = 2 * (N + nextMag f N) := by
  unfold hi4 nextMag; omega

theorem lo4_pos {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) : 0 < lo4 f N := by
  rw [lo4_eq hN hpos]; omega

theorem lo4_lt_mid_lt_hi4 {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    lo4 f N < 4 * N ∧ 4 * N < hi4 f N := by
  rw [lo4_eq hN hpos, hi4_eq]
  have h1 := prevMag_lt hN hpos
  have h2 := lt_nextMag f N
  omega

theorem hi4_le_three_lo4 {f : Format} (hf : f.Valid) {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    hi4 f N ≤ 3 * lo4 f N := by
  have hu := ulp_le_N hN hpos
  unfold lo4 hi4
  cases hd : isPow2Drop f N with
  | true =>
    simp only [↓reduceIte]
    omega
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    by_cases h1 : N = 1
    · subst h1
      have : ulp f 1 = 1 := by
        unfold ulp shift; rw [ilog2_eq, show Nat.log2 1 = 0 by decide]; simp
      rw [this]; omega
    · by_cases hs : shift f N = 0
      · have : ulp f N = 1 := by unfold ulp; rw [hs]
        rw [this]; omega
      · have hsig := sig_ge_of_shift_pos hpos (Nat.pos_of_ne_zero hs)
        have htw : 2 ≤ 2 ^ f.tw := by
          have := Nat.pow_le_pow_right (n := 2) (by decide) hf.tw_ge; simpa using this
        have h2u : 2 * ulp f N ≤ N := by
          have hc := sig_mul_shift hN
          unfold ulp
          have := Nat.mul_le_mul_right (2 ^ shift f N) (by omega : 2 ≤ sig f N)
          omega
        omega

theorem prevMag_unbRep {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    UnbRep f (prevMag f N) := by
  have h := prevMag_eq_sub hN hpos
  cases hd : isPow2Drop f N with
  | true =>
    exact ⟨2 ^ f.p - 1, shift f N - 1, by have := Nat.two_pow_pos f.p; omega, (h.1 hd).1⟩
  | false =>
    have hlt := sig_lt f N
    exact ⟨sig f N - 1, shift f N, by omega, (h.2 hd).1⟩

theorem nextMag_unbRep {f : Format} {N : Nat} (hN : UnbRep f N) :
    UnbRep f (nextMag f N) := by
  have hc := sig_mul_shift hN
  have hlt := sig_lt f N
  have hnext : nextMag f N = (sig f N + 1) * 2 ^ shift f N := by
    unfold nextMag ulp; rw [Nat.succ_mul, hc]
  by_cases h1 : sig f N + 1 < 2 ^ f.p
  · exact ⟨sig f N + 1, shift f N, h1, hnext⟩
  · refine ⟨2 ^ (f.p - 1), shift f N + 1, ?_, ?_⟩
    · rw [pow_p f]; have := Nat.two_pow_pos (f.p - 1); omega
    · rw [hnext, show sig f N + 1 = 2 * 2 ^ (f.p - 1) by rw [← pow_p]; omega, Nat.pow_succ]
      ac_rfl

theorem prevMag_parity {f : Format} (hf : f.Valid) {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    sig f (prevMag f N) % 2 = (sig f N + 1) % 2 := by
  have h := prevMag_eq_sub hN hpos
  have hp2 : 2 ≤ f.p := by have := hf.tw_ge; unfold Format.p; omega
  have hsp := sig_pos hN hpos
  have hlt := sig_lt f N
  cases hd : isPow2Drop f N with
  | true =>
    have ⟨_, hsig⟩ : 0 < shift f N ∧ sig f N = 2 ^ f.tw := by simpa [isPow2Drop] using hd
    rw [(h.1 hd).1]
    have htop : sig f ((2 ^ f.p - 1) * 2 ^ (shift f N - 1)) = 2 ^ f.p - 1 :=
      sig_grid f (by have := Nat.two_pow_pos f.p; omega)
        (Or.inr (by rw [pow_p f]; have := Nat.two_pow_pos (f.p - 1); omega))
    rw [htop, hsig]
    have htw : 2 ^ f.tw % 2 = 0 := by
      rw [show f.tw = (f.tw - 1) + 1 by have := hf.tw_ge; omega, Nat.pow_succ]; simp
    have hpp : 2 ^ f.p % 2 = 0 := by rw [pow_p f]; simp
    have hpos_p : 0 < 2 ^ f.p := Nat.two_pow_pos _
    omega
  | false =>
    rw [(h.2 hd).1]
    have hn : shift f N = 0 ∨ 2 ^ (f.p - 1) ≤ sig f N - 1 := by
      by_cases hs : shift f N = 0
      · exact Or.inl hs
      · right
        have hge := sig_ge_of_shift_pos hpos (Nat.pos_of_ne_zero hs)
        have hne : sig f N ≠ 2 ^ f.tw := by
          intro heq
          have : isPow2Drop f N = true := by simp [isPow2Drop, heq]; omega
          rw [this] at hd; contradiction
        change 2 ^ f.tw ≤ sig f N - 1; omega
    rw [sig_grid f (by omega) hn]
    omega

theorem nextMag_parity {f : Format} (hf : f.Valid) {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    sig f (nextMag f N) % 2 = (sig f N + 1) % 2 := by
  have hc := sig_mul_shift hN
  have hlt := sig_lt f N
  have hp2 : 2 ≤ f.p := by have := hf.tw_ge; unfold Format.p; omega
  have hnext : nextMag f N = (sig f N + 1) * 2 ^ shift f N := by
    unfold nextMag ulp; rw [Nat.succ_mul, hc]
  rw [hnext]
  by_cases h1 : sig f N + 1 < 2 ^ f.p
  · have hn : shift f N = 0 ∨ 2 ^ (f.p - 1) ≤ sig f N + 1 := by
      by_cases hs : shift f N = 0
      · exact Or.inl hs
      · right
        have hge := sig_ge_of_shift_pos hpos (Nat.pos_of_ne_zero hs)
        change 2 ^ f.tw ≤ sig f N + 1; omega
    rw [sig_grid f h1 hn]
  · have heq : sig f N + 1 = 2 ^ f.p := by omega
    rw [heq, sig_top]
    have htop : 2 ^ (f.p - 1) % 2 = 0 := by
      rw [show f.p - 1 = (f.p - 2) + 1 by omega, Nat.pow_succ]; simp
    have hpp : 2 ^ f.p % 2 = 0 := by rw [pow_p f]; simp
    omega

theorem no_between_prev {f : Format} {N K : Nat} (hN : UnbRep f N) (hpos : 0 < N)
    (hK : UnbRep f K) (hlt : K < N) : K ≤ prevMag f N := by
  have h := prevMag_eq_sub hN hpos
  have hc := sig_mul_shift hN
  have hsp := sig_pos hN hpos
  cases hd : isPow2Drop f N with
  | true =>
    have ⟨hs, hsig⟩ : 0 < shift f N ∧ sig f N = 2 ^ f.tw := by simpa [isPow2Drop] using hd
    have hg := gap f (c := 2 ^ f.p - 1) (s := shift f N - 1)
      (Or.inr (by rw [pow_p f]; have := Nat.two_pow_pos (f.p - 1); omega)) hK
    rw [Nat.sub_add_cancel (Nat.two_pow_pos _), ← (h.1 hd).1] at hg
    have hN2 : 2 ^ f.p * 2 ^ (shift f N - 1) = N := by
      have hpow : 2 ^ shift f N = 2 * 2 ^ (shift f N - 1) := by
        rw [← Nat.pow_succ']; congr 1; omega
      calc 2 ^ f.p * 2 ^ (shift f N - 1)
          = 2 ^ f.tw * (2 * 2 ^ (shift f N - 1)) := by rw [pow_p f]; change _ = _; ac_rfl
        _ = sig f N * 2 ^ shift f N := by rw [← hsig, ← hpow]
        _ = N := hc
    rw [hN2] at hg
    omega
  | false =>
    have hn : shift f N = 0 ∨ 2 ^ (f.p - 1) ≤ sig f N - 1 := by
      by_cases hs : shift f N = 0
      · exact Or.inl hs
      · right
        have hge := sig_ge_of_shift_pos hpos (Nat.pos_of_ne_zero hs)
        have hne : sig f N ≠ 2 ^ f.tw := by
          intro heq
          have : isPow2Drop f N = true := by simp [isPow2Drop, heq]; omega
          rw [this] at hd; contradiction
        change 2 ^ f.tw ≤ sig f N - 1; omega
    have hg := gap f (c := sig f N - 1) (s := shift f N) hn hK
    rw [Nat.sub_add_cancel hsp, hc, ← (h.2 hd).1] at hg
    omega

theorem no_between_next {f : Format} {N K : Nat} (hN : UnbRep f N) (hpos : 0 < N)
    (hK : UnbRep f K) (hlt : N < K) : nextMag f N ≤ K := by
  have hc := sig_mul_shift hN
  have hn : shift f N = 0 ∨ 2 ^ (f.p - 1) ≤ sig f N := by
    by_cases hs : shift f N = 0
    · exact Or.inl hs
    · right
      have hge := sig_ge_of_shift_pos hpos (Nat.pos_of_ne_zero hs)
      change 2 ^ f.tw ≤ sig f N; exact hge
  have hg := gap f (c := sig f N) (s := shift f N) hn hK
  rw [hc] at hg
  have hnext : (sig f N + 1) * 2 ^ shift f N = nextMag f N := by
    unfold nextMag ulp; rw [Nat.succ_mul, hc]
  rw [hnext] at hg
  omega

/-- **Exact rounding interval theorem.** A non-negative rational `n / d` (`d > 0`, in units
of `2^(-f.qneg)`) rounds to the finite nonzero magnitude `N` via `QCore.Ieee754.roundMag`
if and only if it lies in `InInterval f N n d`. -/
theorem roundMag_eq_some_iff {f : Format} (hf : f.Valid) {N n d : Nat}
    (hN : Rep f N) (hpos : 0 < N) (hd : 0 < d) :
    roundMag f n d = some N ↔ InInterval f N n d := by
  have hp_lt := prevMag_lt hN.1 hpos
  have hn_lt := lt_nextMag f N
  have hp_rep := prevMag_unbRep hN.1 hpos
  have hn_rep := nextMag_unbRep hN.1
  have hlo := lo4_eq hN.1 hpos
  have hhi := hi4_eq f N
  have hpp := prevMag_parity hf hN.1 hpos
  have hnp := nextMag_parity hf hN.1 hpos
  constructor
  · intro hr
    obtain ⟨hu, -⟩ := roundMag_some hr
    have nearP := roundUnb_nearest f (n := n) hd hp_rep
    have nearN := roundUnb_nearest f (n := n) hd hn_rep
    rw [hu] at nearP nearN
    have h1 : (N * d + prevMag f N * d) ≤ 2 * n :=
      midpoint_of_nearer (Nat.mul_lt_mul_of_pos_right hp_lt hd) nearP
    have h2 : 2 * n ≤ nextMag f N * d + N * d :=
      midpoint_of_nearer' (Nat.mul_lt_mul_of_pos_right hn_lt hd) nearN
    have hle1 : lo4 f N * d ≤ 4 * n := by rw [hlo]; rw [Nat.mul_assoc, Nat.add_mul]; omega
    have hle2 : 4 * n ≤ hi4 f N * d := by rw [hhi]; rw [Nat.mul_assoc, Nat.add_mul]; omega
    unfold InInterval
    cases he : isEven f N with
    | true => exact ⟨hle1, hle2⟩
    | false =>
      have hodd : sig f N % 2 = 1 := by simp [isEven] at he; omega
      constructor
      · apply Nat.lt_of_le_of_ne hle1
        intro heq
        have htie : dist n d (prevMag f N) = dist n d N := by
          rw [hlo, Nat.mul_assoc, Nat.add_mul] at heq
          have : prevMag f N * d < N * d := Nat.mul_lt_mul_of_pos_right hp_lt hd
          unfold dist; split <;> split <;> omega
        have ht := roundUnb_tie f hf (n := n) hd hp_rep (by rw [hu]; omega) (by rw [hu]; exact htie)
        rw [hu] at ht; omega
      · apply Nat.lt_of_le_of_ne hle2
        intro heq
        have htie : dist n d (nextMag f N) = dist n d N := by
          rw [hhi, Nat.mul_assoc, Nat.add_mul] at heq
          have : N * d < nextMag f N * d := Nat.mul_lt_mul_of_pos_right hn_lt hd
          unfold dist; split <;> split <;> omega
        have ht := roundUnb_tie f hf (n := n) hd hn_rep (by rw [hu]; omega) (by rw [hu]; exact htie)
        rw [hu] at ht; omega
  · intro hin
    suffices hR : roundUnb f n d = N by
      unfold roundMag; rw [hR]; simp [hN.2]
    have hle1 : lo4 f N * d ≤ 4 * n := by
      unfold InInterval at hin; cases he : isEven f N <;> simp [he] at hin <;> omega
    have hle2 : 4 * n ≤ hi4 f N * d := by
      unfold InInterval at hin; cases he : isEven f N <;> simp [he] at hin <;> omega
    have uR := roundUnb_unbRep f n d
    have nearN := roundUnb_nearest f (n := n) hd hN.1
    by_cases hlt : roundUnb f n d < N
    · exfalso
      have hRp : roundUnb f n d ≤ prevMag f N := no_between_prev hN.1 hpos uR hlt
      have hRd : roundUnb f n d * d ≤ prevMag f N * d := Nat.mul_le_mul_right _ hRp
      have hpd : prevMag f N * d < N * d := Nat.mul_lt_mul_of_pos_right hp_lt hd
      rw [hlo, Nat.mul_assoc, Nat.add_mul] at hle1
      have hdist : dist n d (roundUnb f n d) = n - roundUnb f n d * d := dist_of_le (by omega)
      have hdistN : dist n d N ≤ n - prevMag f N * d := by unfold dist; split <;> omega
      have heq_dist : dist n d N = dist n d (roundUnb f n d) := by omega
      have hReq : roundUnb f n d = prevMag f N := Nat.eq_of_mul_eq_mul_right hd (by omega)
      have htie := (roundUnb_tie f hf (n := n) hd hN.1 (by omega) heq_dist).1
      rw [hReq, hpp] at htie
      have hodd : isEven f N = false := by simp [isEven]; omega
      simp [InInterval, hodd, hlo, Nat.mul_assoc, Nat.add_mul] at hin
      unfold dist at nearN; split at nearN <;> split at nearN <;> omega
    · by_cases hgt : N < roundUnb f n d
      · exfalso
        have hRn : nextMag f N ≤ roundUnb f n d := no_between_next hN.1 hpos uR hgt
        have hRd : nextMag f N * d ≤ roundUnb f n d * d := Nat.mul_le_mul_right _ hRn
        have hnd : N * d < nextMag f N * d := Nat.mul_lt_mul_of_pos_right hn_lt hd
        rw [hhi, Nat.mul_assoc, Nat.add_mul] at hle2
        have hdist : dist n d (roundUnb f n d) = roundUnb f n d * d - n := dist_of_lt (by omega)
        have hdistN : dist n d N ≤ nextMag f N * d - n := by unfold dist; split <;> omega
        have heq_dist : dist n d N = dist n d (roundUnb f n d) := by omega
        have hReq : roundUnb f n d = nextMag f N := Nat.eq_of_mul_eq_mul_right hd (by omega)
        have htie := (roundUnb_tie f hf (n := n) hd hN.1 (by omega) heq_dist).1
        rw [hReq, hnp] at htie
        have hodd : isEven f N = false := by simp [isEven]; omega
        simp [InInterval, hodd, hhi, Nat.mul_assoc, Nat.add_mul] at hin
        unfold dist at nearN; split at nearN <;> split at nearN <;> omega
      · omega

/-! ## Decimal scaling and candidate bounds -/

/-- Numerator of `m * 10^e` in units of `2^(-f.qneg)` (matches `FloatText.Literal.num`). -/
def decNum (f : Format) (m : Nat) (e : Int) : Nat := m * 10 ^ e.toNat * 2 ^ f.qneg

/-- Denominator of `m * 10^e` (matches `FloatText.Literal.den`). -/
def decDen (e : Int) : Nat := 10 ^ (-e).toNat

theorem decDen_pos (e : Int) : 0 < decDen e := Nat.pow_pos (by decide)

/-- The denominator `4 * 2^f.qneg * 10^(max(e, 0))` for comparing `m` at exponent `e`. -/
def scaleNum (f : Format) (e : Int) : Nat := 4 * 2 ^ f.qneg * 10 ^ e.toNat

/-- The numerator factor `10^(max(-e, 0))` for comparing `m` at exponent `e`. -/
def scaleDen (e : Int) : Nat := 10 ^ (-e).toNat

theorem scaleNum_pos (f : Format) (e : Int) : 0 < scaleNum f e :=
  Nat.mul_pos (Nat.mul_pos (by decide) (Nat.two_pow_pos _)) (Nat.pow_pos (by decide))

theorem scaleDen_pos (e : Int) : 0 < scaleDen e := Nat.pow_pos (by decide)

def loBound (f : Format) (N : Nat) (e : Int) : Nat := lo4 f N * scaleDen e
def hiBound (f : Format) (N : Nat) (e : Int) : Nat := hi4 f N * scaleDen e
def midVal (N : Nat) (e : Int) : Nat := 4 * N * scaleDen e

/-- The smallest integer `m` such that `m * 10^e` satisfies the lower bound of `I(f, N)`. -/
def mMin (f : Format) (N : Nat) (e : Int) : Nat :=
  let D := scaleNum f e
  if isEven f N then (loBound f N e + D - 1) / D else loBound f N e / D + 1

/-- The largest integer `m` such that `m * 10^e` satisfies the upper bound of `I(f, N)`. -/
def mMax (f : Format) (N : Nat) (e : Int) : Nat :=
  let D := scaleNum f e
  if isEven f N then hiBound f N e / D else (hiBound f N e - 1) / D

/-- Whether `I(f, N)` contains at least one integer multiple of `10^e`. -/
def hasCand (f : Format) (N : Nat) (e : Int) : Bool := decide (mMin f N e ≤ mMax f N e)

theorem ceil_div_le_iff {a b m : Nat} (hb : 0 < b) : (a + b - 1) / b ≤ m ↔ a ≤ m * b := by
  constructor
  · intro h
    have := Nat.mul_le_mul_right b h
    have hdm := Nat.div_add_mod (a + b - 1) b
    have hmod := Nat.mod_lt (a + b - 1) hb
    rw [Nat.mul_comm] at hdm
    omega
  · intro h
    rw [Nat.div_le_iff_le_mul_add_pred hb, Nat.mul_comm b m]
    omega

theorem div_succ_le_iff {a b m : Nat} (hb : 0 < b) : a / b + 1 ≤ m ↔ a < m * b := by
  constructor
  · intro h
    have h1 : (a / b + 1) * b ≤ m * b := Nat.mul_le_mul_right b h
    have hdm := Nat.div_add_mod a b
    have hmod := Nat.mod_lt a hb
    rw [Nat.succ_mul] at h1
    rw [Nat.mul_comm] at hdm
    omega
  · intro h
    have hlt : a / b < m := (Nat.div_lt_iff_lt_mul hb).mpr h
    omega

theorem le_pred_div_iff {a b m : Nat} (ha : 0 < a) (hb : 0 < b) :
    m ≤ (a - 1) / b ↔ m * b < a := by
  rw [Nat.le_div_iff_mul_le hb]; omega

theorem val_scaled_eq (f : Format) (m : Nat) (e : Int) :
    4 * decNum f m e = m * scaleNum f e := by
  unfold decNum scaleNum; ac_rfl

/-- `m * 10^e` lies in `I(f, N)` iff `mMin f N e ≤ m ∧ m ≤ mMax f N e`. -/
theorem inInterval_dec_iff {f : Format} {N m : Nat} {e : Int} :
    InInterval f N (decNum f m e) (decDen e) ↔ mMin f N e ≤ m ∧ m ≤ mMax f N e := by
  have hD := scaleNum_pos f e
  have hhi : 0 < hi4 f N * scaleDen e := by
    unfold hi4
    exact Nat.mul_pos (by have := ulp_pos f N; omega) (scaleDen_pos e)
  unfold InInterval mMin mMax loBound hiBound
  rw [val_scaled_eq]
  change (if isEven f N = true then lo4 f N * scaleDen e ≤ m * scaleNum f e ∧
      m * scaleNum f e ≤ hi4 f N * scaleDen e
    else lo4 f N * scaleDen e < m * scaleNum f e ∧ m * scaleNum f e < hi4 f N * scaleDen e) ↔ _
  cases he : isEven f N with
  | true =>
    simp only [↓reduceIte]
    rw [ceil_div_le_iff hD, Nat.le_div_iff_mul_le hD]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    rw [div_succ_le_iff hD, le_pred_div_iff hhi hD]

theorem inInterval_scale_step (f : Format) (N m : Nat) (e : Int) :
    InInterval f N (decNum f m (e + 1)) (decDen (e + 1)) ↔
    InInterval f N (decNum f (10 * m) e) (decDen e) := by
  by_cases h0 : 0 ≤ e
  · have h1 : (e + 1).toNat = e.toNat + 1 := by omega
    have h2 : (-(e + 1)).toNat = 0 := by omega
    have h3 : (-e).toNat = 0 := by omega
    have hnum : decNum f m (e + 1) = decNum f (10 * m) e := by
      unfold decNum; rw [h1, Nat.pow_succ]; ac_rfl
    have hden : decDen (e + 1) = decDen e := by unfold decDen; rw [h2, h3]
    rw [hnum, hden]
  · have h1 : (e + 1).toNat = 0 := by omega
    have h2 : e.toNat = 0 := by omega
    have h3 : (-e).toNat = (-(e + 1)).toNat + 1 := by omega
    have hnum : decNum f (10 * m) e = 10 * decNum f m (e + 1) := by
      unfold decNum; rw [h1, h2]; ac_rfl
    have hden : decDen e = 10 * decDen (e + 1) := by
      unfold decDen; rw [h3, Nat.pow_succ, Nat.mul_comm]
    unfold InInterval
    rw [hnum, hden]
    cases isEven f N <;> simp only [↓reduceIte, Bool.false_eq_true] <;>
      constructor <;> rintro ⟨a, b⟩ <;> constructor <;>
      first
        | exact Nat.le_of_mul_le_mul_left (by rw [Nat.mul_left_comm] at *; omega) (by decide : 0 < 10)
        | exact Nat.lt_of_mul_lt_mul_left (a := 10) (by rw [Nat.mul_left_comm] at *; omega)
        | (have : lo4 f N * (10 * decDen (e + 1)) = 10 * (lo4 f N * decDen (e + 1)) := by ac_rfl;
           have : 4 * (10 * decNum f m (e + 1)) = 10 * (4 * decNum f m (e + 1)) := by ac_rfl;
           omega)
        | (have : hi4 f N * (10 * decDen (e + 1)) = 10 * (hi4 f N * decDen (e + 1)) := by ac_rfl;
           have : 4 * (10 * decNum f m (e + 1)) = 10 * (4 * decNum f m (e + 1)) := by ac_rfl;
           omega)

/-- `hasCand` is antitone in `e`: if `e + 1` has a candidate, so does `e`. -/
theorem hasCand_antitone (f : Format) (N : Nat) (e : Int) :
    hasCand f N (e + 1) = true → hasCand f N e = true := by
  simp only [hasCand, decide_eq_true_eq]
  intro h
  have hin : InInterval f N (decNum f (mMin f N (e + 1)) (e + 1)) (decDen (e + 1)) :=
    inInterval_dec_iff.mpr ⟨Nat.le_refl _, h⟩
  have hin' := (inInterval_scale_step f N (mMin f N (e + 1)) e).mp hin
  obtain ⟨h1, h2⟩ := inInterval_dec_iff.mp hin'
  omega

theorem hasCand_antitone_le (f : Format) (N : Nat) {e₁ e₂ : Int} (hle : e₁ ≤ e₂) :
    hasCand f N e₂ = true → hasCand f N e₁ = true := by
  obtain ⟨k, hk⟩ : ∃ k : Nat, e₂ = e₁ + k := ⟨(e₂ - e₁).toNat, by omega⟩
  subst hk
  induction k with
  | zero => simp
  | succ k ih =>
    intro h
    rw [show e₁ + ((k + 1 : Nat) : Int) = (e₁ + (k : Int)) + 1 by omega] at h
    exact ih (by omega) (hasCand_antitone f N _ h)

/-- At `e = -f.qneg`, `N * 5^f.qneg` represents `N * 2^(-f.qneg)` exactly, so it lies in `I(f, N)`. -/
theorem hasCand_lo {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    hasCand f N (-(f.qneg : Int)) = true := by
  simp only [hasCand, decide_eq_true_eq]
  have hmid := lo4_lt_mid_lt_hi4 hN hpos
  have hin : InInterval f N (decNum f (N * 5 ^ f.qneg) (-(f.qneg : Int))) (decDen (-(f.qneg : Int))) := by
    have hnum : decNum f (N * 5 ^ f.qneg) (-(f.qneg : Int)) = N * 10 ^ f.qneg := by
      unfold decNum
      rw [show (-(f.qneg : Int)).toNat = 0 by omega, Nat.pow_zero, Nat.mul_one,
        Nat.mul_assoc, ← Nat.mul_pow]
    have hden : decDen (-(f.qneg : Int)) = 10 ^ f.qneg := by
      unfold decDen; rw [show (- -(f.qneg : Int)).toNat = f.qneg by omega]
    have h10 : 0 < 10 ^ f.qneg := Nat.pow_pos (by decide)
    unfold InInterval
    rw [hnum, hden, show 4 * (N * 10 ^ f.qneg) = (4 * N) * 10 ^ f.qneg by ac_rfl]
    cases isEven f N with
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      exact ⟨Nat.mul_lt_mul_of_pos_right hmid.1 h10,
             Nat.mul_lt_mul_of_pos_right hmid.2 h10⟩
    | true =>
      simp only [↓reduceIte]
      exact ⟨Nat.mul_le_mul_right _ (Nat.le_of_lt hmid.1),
             Nat.mul_le_mul_right _ (Nat.le_of_lt hmid.2)⟩
  obtain ⟨h1, h2⟩ := inInterval_dec_iff.mp hin
  omega

/-- At `e = ilog2 (hi4 f N) + 1`, `10^e > hi4 f N`, so no positive integer fits in `I(f, N)`. -/
theorem hasCand_hi {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    hasCand f N ((ilog2 (hi4 f N) + 1 : Nat) : Int) = false := by
  cases ht : hasCand f N ((ilog2 (hi4 f N) + 1 : Nat) : Int) with
  | false => rfl
  | true =>
    exfalso
    simp only [hasCand, decide_eq_true_eq] at ht
    let e : Int := ((ilog2 (hi4 f N) + 1 : Nat) : Int)
    let m := mMin f N e
    have hin : InInterval f N (decNum f m e) (decDen e) :=
      inInterval_dec_iff.mpr ⟨Nat.le_refl _, ht⟩
    have hlo_pos := lo4_pos hN hpos
    have hm_pos : 0 < m := by
      cases Nat.eq_zero_or_pos m with
      | inr hp => exact hp
      | inl hm0 =>
        exfalso
        have hin0 : InInterval f N (decNum f 0 e) (decDen e) := hm0 ▸ hin
        unfold InInterval decNum at hin0
        have hden := decDen_pos e
        have : 0 < lo4 f N * decDen e := Nat.mul_pos hlo_pos hden
        cases isEven f N <;> simp_all <;> omega
    have hlt : hi4 f N < 2 ^ (ilog2 (hi4 f N) + 1) := by
      rw [ilog2_eq]; exact Nat.lt_log2_self
    have hpow : 2 ^ (ilog2 (hi4 f N) + 1) ≤ 10 ^ (ilog2 (hi4 f N) + 1) :=
      Nat.pow_le_pow_left (by decide) _
    have he_toNat : e.toNat = ilog2 (hi4 f N) + 1 := by omega
    have hne_toNat : (-e).toNat = 0 := by omega
    have hscale : hi4 f N < m * scaleNum f e := by
      unfold scaleNum
      rw [he_toNat]
      have h1 : 1 ≤ m := hm_pos
      have h2 : 1 ≤ 4 * 2 ^ f.qneg := Nat.mul_pos (by decide) (Nat.two_pow_pos _)
      have h3 : 1 * (1 * 10 ^ (ilog2 (hi4 f N) + 1)) ≤ m * (4 * 2 ^ f.qneg * 10 ^ (ilog2 (hi4 f N) + 1)) :=
        Nat.mul_le_mul h1 (Nat.mul_le_mul_right _ h2)
      omega
    unfold InInterval at hin
    rw [val_scaled_eq] at hin
    have hden1 : decDen e = 1 := by unfold decDen; rw [hne_toNat]
    rw [hden1, Nat.mul_one] at hin
    cases he : isEven f N <;> simp only [he, ↓reduceIte, Bool.false_eq_true] at hin <;> omega

/-! ## Binary search for the maximal exponent -/

/-- Binary search for the largest `e ∈ [lo, hi)` with `hasCand f N e = true`. -/
def bsearch (f : Format) (N : Nat) : Nat → Int → Int → Int
  | 0, lo, _ => lo
  | fuel + 1, lo, hi =>
    if lo + 1 ≥ hi then lo
    else
      let mid := lo + (hi - lo) / 2
      if hasCand f N mid then bsearch f N fuel mid hi
      else bsearch f N fuel lo mid

theorem bsearch_spec (f : Format) (N : Nat) :
    ∀ fuel lo hi,
      lo < hi →
      (hi - lo).toNat ≤ 2 ^ fuel →
      hasCand f N lo = true →
      hasCand f N hi = false →
      hasCand f N (bsearch f N fuel lo hi) = true ∧
      hasCand f N (bsearch f N fuel lo hi + 1) = false
  | 0, lo, hi, hlt, hbound, hlo, hhi => by
    have heq : hi = lo + 1 := by omega
    subst heq; exact ⟨hlo, hhi⟩
  | fuel + 1, lo, hi, hlt, hbound, hlo, hhi => by
    unfold bsearch
    split
    · rename_i hge
      have heq : hi = lo + 1 := by omega
      subst heq; exact ⟨hlo, hhi⟩
    · rename_i hge
      dsimp only
      have hpow : 2 ^ (fuel + 1) = 2 ^ fuel + 2 ^ fuel := by rw [Nat.pow_succ]; omega
      split
      · rename_i hmid
        exact bsearch_spec f N fuel (lo + (hi - lo) / 2) hi (by omega) (by omega) hmid hhi
      · rename_i hmid
        have hmidf : hasCand f N (lo + (hi - lo) / 2) = false := by
          cases hc : hasCand f N (lo + (hi - lo) / 2) <;> simp_all
        exact bsearch_spec f N fuel lo (lo + (hi - lo) / 2) (by omega) (by omega) hlo hmidf

/-- The maximal decimal exponent `e` for which `I(f, N)` contains a multiple of `10^e`. -/
def bestExp (f : Format) (N : Nat) : Int :=
  let lo : Int := -(f.qneg : Int)
  let hi : Int := ((ilog2 (hi4 f N) + 1 : Nat) : Int)
  let fuel : Nat := ilog2 (hi - lo).toNat + 1
  bsearch f N fuel lo hi

theorem bestExp_spec {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    hasCand f N (bestExp f N) = true ∧
    ∀ e' : Int, bestExp f N < e' → hasCand f N e' = false := by
  unfold bestExp
  dsimp only
  generalize hlo : -(f.qneg : Int) = lo
  generalize hhi : ((ilog2 (hi4 f N) + 1 : Nat) : Int) = hi
  generalize hfuel : ilog2 (hi - lo).toNat + 1 = fuel
  have hlt : lo < hi := by omega
  have hbound : (hi - lo).toNat ≤ 2 ^ fuel := by
    have h1 : (hi - lo).toNat < 2 ^ ((hi - lo).toNat.log2 + 1) := Nat.lt_log2_self
    have h2 : fuel = (hi - lo).toNat.log2 + 1 := by rw [← hfuel, ilog2_eq]
    rw [h2]; omega
  have hcand_lo : hasCand f N lo = true := hlo ▸ hasCand_lo hN hpos
  have hcand_hi : hasCand f N hi = false := hhi ▸ hasCand_hi hN hpos
  obtain ⟨h1, h2⟩ := bsearch_spec f N fuel lo hi hlt hbound hcand_lo hcand_hi
  refine ⟨h1, fun e' he' => ?_⟩
  cases hc : hasCand f N e' with
  | false => rfl
  | true =>
    have := hasCand_antitone_le f N (by omega : bsearch f N fuel lo hi + 1 ≤ e') hc
    rw [h2] at this; contradiction

/-! ## Closest candidate selection and shortest decimal -/

/-- The closest integer `m ∈ [mMin f N e, mMax f N e]` to `midVal N e / scaleNum f e`,
breaking exact midpoint ties upward (matching Dragon4 / `scalar_floats::shortest_digits`). -/
def bestMant (f : Format) (N : Nat) (e : Int) : Nat :=
  let D := scaleNum f e
  let mid := midVal N e
  let q := mid / D
  let r := mid % D
  if mMin f N e ≤ q then
    if q + 1 ≤ mMax f N e ∧ D ≤ 2 * r then q + 1 else q
  else q + 1

/-- The canonical shortest round-trip decimal `(m, e)` (value `m * 10^e`) for finite
nonzero magnitude `N` of format `f`. -/
def shortestDec (f : Format) (N : Nat) : Nat × Int :=
  let e := bestExp f N
  (bestMant f N e, e)

theorem mMin_le_q_succ_and_q_le_mMax {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N)
    (e : Int) :
    mMin f N e ≤ midVal N e / scaleNum f e + 1 ∧
    midVal N e / scaleNum f e ≤ mMax f N e := by
  have hD := scaleNum_pos f e
  have hsd := scaleDen_pos e
  have hmid := lo4_lt_mid_lt_hi4 hN hpos
  have hdm := Nat.div_add_mod (midVal N e) (scaleNum f e)
  have hmod := Nat.mod_lt (midVal N e) hD
  have hlo_lt : loBound f N e < midVal N e := Nat.mul_lt_mul_of_pos_right hmid.1 hsd
  have hhi_gt : midVal N e < hiBound f N e := Nat.mul_lt_mul_of_pos_right hmid.2 hsd
  have hq1 : loBound f N e < (midVal N e / scaleNum f e + 1) * scaleNum f e := by
    rw [Nat.succ_mul, Nat.mul_comm (midVal N e / scaleNum f e)]
    omega
  have hq2 : (midVal N e / scaleNum f e) * scaleNum f e < hiBound f N e := by
    rw [Nat.mul_comm]; omega
  constructor
  · unfold mMin
    cases isEven f N with
    | false => simp only [Bool.false_eq_true, ↓reduceIte]; exact (div_succ_le_iff hD).mpr hq1
    | true => simp only [↓reduceIte]; exact (ceil_div_le_iff hD).mpr (Nat.le_of_lt hq1)
  · unfold mMax
    cases isEven f N with
    | false => simp only [Bool.false_eq_true, ↓reduceIte]; exact (le_pred_div_iff (by omega) hD).mpr hq2
    | true => simp only [↓reduceIte]; exact (Nat.le_div_iff_mul_le hD).mpr (Nat.le_of_lt hq2)

theorem bestMant_in_bounds {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N)
    {e : Int} (hc : hasCand f N e = true) :
    mMin f N e ≤ bestMant f N e ∧ bestMant f N e ≤ mMax f N e := by
  simp only [hasCand, decide_eq_true_eq] at hc
  obtain ⟨h1, h2⟩ := mMin_le_q_succ_and_q_le_mMax hN hpos e
  unfold bestMant
  simp only
  split
  · split
    · rename_i hq hup; exact ⟨by omega, hup.1⟩
    · rename_i hq _; exact ⟨hq, h2⟩
  · rename_i hq; exact ⟨h1, by omega⟩

/-- **Round-trip soundness (`shortest_dec_rounds_back`).** The shortest decimal for any
finite nonzero magnitude `N` rounds back to `N` via `QCore.Ieee754.roundMag`. -/
theorem shortest_dec_rounds_back {f : Format} (hf : f.Valid) {N : Nat}
    (hN : Rep f N) (hpos : 0 < N) :
    roundMag f (decNum f (shortestDec f N).1 (shortestDec f N).2)
      (decDen (shortestDec f N).2) = some N := by
  rw [roundMag_eq_some_iff hf hN hpos (decDen_pos _)]
  rw [inInterval_dec_iff]
  exact bestMant_in_bounds hN.1 hpos (bestExp_spec hN.1 hpos).1

/-- Signed round-trip soundness through `QCore.Ieee754.round`. -/
theorem shortest_dec_round_signed {f : Format} (hf : f.Valid) (neg : Bool) {N : Nat}
    (hN : Rep f N) (hpos : 0 < N) :
    round f neg (decNum f (shortestDec f N).1 (shortestDec f N).2)
      (decDen (shortestDec f N).2) = .fin neg N := by
  unfold round
  rw [shortest_dec_rounds_back hf hN hpos]

/-- The shortest decimal's significand is strictly positive. -/
theorem shortest_dec_pos {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    0 < (shortestDec f N).1 := by
  have hb := bestMant_in_bounds hN hpos (bestExp_spec hN hpos).1
  have hin : InInterval f N (decNum f (shortestDec f N).1 (shortestDec f N).2)
      (decDen (shortestDec f N).2) := inInterval_dec_iff.mpr hb
  cases Nat.eq_zero_or_pos (shortestDec f N).1 with
  | inr hp => exact hp
  | inl hm0 =>
    exfalso
    rw [hm0] at hin
    unfold InInterval decNum at hin
    have : 0 < lo4 f N * decDen (shortestDec f N).2 :=
      Nat.mul_pos (lo4_pos hN hpos) (decDen_pos _)
    cases isEven f N <;> simp at hin <;> omega

/-- The shortest decimal's significand has no trailing zero. -/
theorem shortest_dec_no_trailing_zero {f : Format} {N : Nat} (hN : UnbRep f N) (hpos : 0 < N) :
    (shortestDec f N).1 % 10 ≠ 0 := by
  intro hdiv
  obtain ⟨hc, hmax⟩ := bestExp_spec hN hpos
  have hb := bestMant_in_bounds hN hpos hc
  have hdiv' : bestMant f N (bestExp f N) % 10 = 0 := hdiv
  have hin : InInterval f N (decNum f (bestMant f N (bestExp f N)) (bestExp f N))
      (decDen (bestExp f N)) := inInterval_dec_iff.mpr hb
  have hm : bestMant f N (bestExp f N) = 10 * (bestMant f N (bestExp f N) / 10) := by omega
  have hin10 : InInterval f N (decNum f (10 * (bestMant f N (bestExp f N) / 10)) (bestExp f N))
      (decDen (bestExp f N)) := hm ▸ hin
  have hin' := (inInterval_scale_step f N (bestMant f N (bestExp f N) / 10) (bestExp f N)).mpr hin10
  obtain ⟨h1, h2⟩ := inInterval_dec_iff.mp hin'
  have hc1 : hasCand f N (bestExp f N + 1) = true := by simp [hasCand]; omega
  have hfalse := hmax (bestExp f N + 1) (by omega)
  rw [hc1] at hfalse; contradiction

/-! ## Digit count and shortest-length optimality -/

/-- The number of decimal digits of a positive natural number (1 for `0`..`9`, 2 for
`10`..`99`, etc.). -/
def numDigits (m : Nat) : Nat :=
  if m < 10 then 1 else 1 + numDigits (m / 10)
termination_by m

theorem numDigits_pos (m : Nat) : 1 ≤ numDigits m := by
  unfold numDigits; split <;> omega

theorem numDigits_bounds : ∀ {m : Nat}, 0 < m →
    10 ^ (numDigits m - 1) ≤ m ∧ m < 10 ^ numDigits m := by
  intro m hm
  unfold numDigits
  split
  · rename_i hlt; simp; omega
  · rename_i hge
    have ih := numDigits_bounds (m := m / 10) (by omega)
    have hpos := numDigits_pos (m / 10)
    have h1 : 1 + numDigits (m / 10) - 1 = numDigits (m / 10) := by omega
    have h2 : 10 ^ (1 + numDigits (m / 10)) = 10 ^ numDigits (m / 10) * 10 := by
      rw [Nat.add_comm, Nat.pow_succ]
    have h3 : 10 ^ numDigits (m / 10) = 10 ^ (numDigits (m / 10) - 1) * 10 := by
      conv => lhs; rw [show numDigits (m / 10) = (numDigits (m / 10) - 1) + 1 by omega]
      rw [Nat.pow_succ]
    rw [h1, h2]
    omega
termination_by m => m

theorem numDigits_lt_iff {m k : Nat} (hm : 0 < m) (hk : 1 ≤ k) :
    numDigits m < k ↔ m < 10 ^ (k - 1) := by
  obtain ⟨h1, h2⟩ := numDigits_bounds hm
  constructor
  · intro hlt
    exact Nat.lt_of_lt_of_le h2 (Nat.pow_le_pow_right (by decide) (by omega))
  · intro hlt
    apply Nat.lt_of_not_le
    intro hge
    have : 10 ^ (k - 1) ≤ 10 ^ (numDigits m - 1) :=
      Nat.pow_le_pow_right (by decide) (by omega)
    omega

/-- **Shortest-length optimality (`no_shorter_dec_rounds_back`).** No positive decimal
`(m', e')` with strictly fewer digits than `shortestDec f N` rounds back to `N`. -/
theorem no_shorter_dec_rounds_back {f : Format} (hf : f.Valid) {N m' : Nat} {e' : Int}
    (hN : Rep f N) (hpos : 0 < N) (hm' : 0 < m')
    (hround : roundMag f (decNum f m' e') (decDen e') = some N) :
    numDigits (shortestDec f N).1 ≤ numDigits m' := by
  obtain ⟨hc, hmax⟩ := bestExp_spec hN.1 hpos
  have hin' : InInterval f N (decNum f m' e') (decDen e') :=
    (roundMag_eq_some_iff hf hN hpos (decDen_pos e')).mp hround
  obtain ⟨hm'1, hm'2⟩ := inInterval_dec_iff.mp hin'
  have hc' : hasCand f N e' = true := by simp [hasCand]; omega
  have he_le : e' ≤ bestExp f N := by
    by_cases hle : e' ≤ bestExp f N
    · exact hle
    · exfalso; have := hmax e' (by omega); rw [hc'] at this; contradiction
  apply Nat.le_of_not_lt
  intro hk_lt
  have hm_pos : 0 < (shortestDec f N).1 := shortest_dec_pos hN.1 hpos
  obtain ⟨hmb1, hmb2⟩ := numDigits_bounds hm_pos
  obtain ⟨hm'b1, hm'b2⟩ := numDigits_bounds hm'
  change numDigits (bestMant f N (bestExp f N)) > numDigits m' at hk_lt
  change 10 ^ (numDigits (bestMant f N (bestExp f N)) - 1) ≤ bestMant f N (bestExp f N) at hmb1
  -- Subcase 1a: `e' = bestExp f N`. Then `10^(numDigits m - 1)` lies in `[mMin, mMax]`,
  -- contradicting maximality of `bestExp f N`.
  by_cases heq : e' = bestExp f N
  · have hb := bestMant_in_bounds hN.1 hpos hc
    rw [heq] at hm'1 hm'2
    have hm'_dpos := numDigits_pos m'
    have hpow_ge : 1 ≤ numDigits (bestMant f N (bestExp f N)) - 1 := by omega
    have h10_lt : m' < 10 ^ (numDigits (bestMant f N (bestExp f N)) - 1) :=
      (numDigits_lt_iff hm' (numDigits_pos _)).mp hk_lt
    have h10_in : mMin f N (bestExp f N) ≤ 10 ^ (numDigits (bestMant f N (bestExp f N)) - 1) ∧
        10 ^ (numDigits (bestMant f N (bestExp f N)) - 1) ≤ mMax f N (bestExp f N) :=
      ⟨by omega, by omega⟩
    have h10_eq : 10 ^ (numDigits (bestMant f N (bestExp f N)) - 1) =
        10 * 10 ^ (numDigits (bestMant f N (bestExp f N)) - 2) := by
      rw [show numDigits (bestMant f N (bestExp f N)) - 1 =
        (numDigits (bestMant f N (bestExp f N)) - 2) + 1 by omega, Nat.pow_succ, Nat.mul_comm]
    have hin10 : InInterval f N
        (decNum f (10 * 10 ^ (numDigits (bestMant f N (bestExp f N)) - 2)) (bestExp f N))
        (decDen (bestExp f N)) := by
      rw [← h10_eq]; exact inInterval_dec_iff.mpr h10_in
    have hin_next := (inInterval_scale_step f N
      (10 ^ (numDigits (bestMant f N (bestExp f N)) - 2)) (bestExp f N)).mpr hin10
    obtain ⟨a, b⟩ := inInterval_dec_iff.mp hin_next
    have hc1 : hasCand f N (bestExp f N + 1) = true := by simp [hasCand]; omega
    have := hmax (bestExp f N + 1) (by omega)
    rw [hc1] at this; contradiction
  · -- Subcase 1b: `e' < bestExp f N`. Then `10 * (m' * 10^e') < m * 10^e`, contradicting `hi4 ≤ 3 * lo4`.
    generalize he_gen : bestExp f N = e at hc hmax he_le hk_lt hmb1 heq ⊢
    generalize hm_gen : bestMant f N e = m at hk_lt hmb1 ⊢
    have he_lt : e' < e := by omega
    have hgap : (e - e').toNat ≥ 1 := by omega
    have hten : 10 * (m' * scaleNum f e') * scaleDen e < m * scaleNum f e * scaleDen e' := by
      have hexp : 10 ^ (e.toNat + (-e').toNat) = 10 ^ (e'.toNat + (-e).toNat) * 10 ^ (e - e').toNat := by
        rw [← Nat.pow_add]; congr 1; omega
      have h1 : 10 * m' < 10 ^ (numDigits m' + 1) := by
        rw [Nat.pow_succ, Nat.mul_comm (10 ^ numDigits m') 10]
        exact Nat.mul_lt_mul_of_pos_left hm'b2 (by decide : 0 < 10)
      have h2 : 10 ^ (numDigits m' + 1) ≤ 10 ^ (numDigits m - 1) * 10 ^ (e - e').toNat := by
        rw [← Nat.pow_add]; exact Nat.pow_le_pow_right (by decide) (by omega)
      have h3 : 10 * m' < m * 10 ^ (e - e').toNat := by
        calc 10 * m' < 10 ^ (numDigits m' + 1) := h1
          _ ≤ 10 ^ (numDigits m - 1) * 10 ^ (e - e').toNat := h2
          _ ≤ m * 10 ^ (e - e').toNat := Nat.mul_le_mul_right _ hmb1
      unfold scaleNum scaleDen
      have hL : 10 * (m' * (4 * 2 ^ f.qneg * 10 ^ e'.toNat)) * 10 ^ (-e).toNat =
          (10 * m') * (4 * 2 ^ f.qneg * 10 ^ (e'.toNat + (-e).toNat)) := by
        rw [Nat.pow_add]; ac_rfl
      have hR : m * (4 * 2 ^ f.qneg * 10 ^ e.toNat) * 10 ^ (-e').toNat =
          (m * 10 ^ (e - e').toNat) * (4 * 2 ^ f.qneg * 10 ^ (e'.toNat + (-e).toNat)) := by
        have : 10 ^ e.toNat * 10 ^ (-e').toNat = 10 ^ (e'.toNat + (-e).toNat) * 10 ^ (e - e').toNat := by
          rw [← Nat.pow_add]; exact hexp
        calc m * (4 * 2 ^ f.qneg * 10 ^ e.toNat) * 10 ^ (-e').toNat
            = m * (4 * 2 ^ f.qneg) * (10 ^ e.toNat * 10 ^ (-e').toNat) := by ac_rfl
          _ = m * (4 * 2 ^ f.qneg) * (10 ^ (e'.toNat + (-e).toNat) * 10 ^ (e - e').toNat) := by rw [this]
          _ = (m * 10 ^ (e - e').toNat) * (4 * 2 ^ f.qneg * 10 ^ (e'.toNat + (-e).toNat)) := by ac_rfl
      rw [hL, hR]
      exact Nat.mul_lt_mul_of_pos_right h3
        (Nat.mul_pos (Nat.mul_pos (by decide) (Nat.two_pow_pos _)) (Nat.pow_pos (by decide)))
    have hin : InInterval f N (decNum f m e) (decDen e) := by
      rw [← hm_gen]; exact inInterval_dec_iff.mpr (bestMant_in_bounds hN.1 hpos hc)
    have hlo' : lo4 f N * scaleDen e' ≤ m' * scaleNum f e' := by
      unfold InInterval at hin'; rw [val_scaled_eq] at hin'
      change lo4 f N * decDen e' ≤ m' * scaleNum f e'
      cases he : isEven f N <;> simp only [he, ↓reduceIte, Bool.false_eq_true] at hin' <;> omega
    have hhi : m * scaleNum f e ≤ hi4 f N * scaleDen e := by
      unfold InInterval at hin; rw [val_scaled_eq] at hin
      change m * scaleNum f e ≤ hi4 f N * decDen e
      cases he : isEven f N <;> simp only [he, ↓reduceIte, Bool.false_eq_true] at hin <;> omega
    have hA : 10 * (lo4 f N * scaleDen e') * scaleDen e ≤ 10 * (m' * scaleNum f e') * scaleDen e :=
      Nat.mul_le_mul_right _ (Nat.mul_le_mul_left _ hlo')
    have hB : m * scaleNum f e * scaleDen e' ≤ hi4 f N * scaleDen e * scaleDen e' :=
      Nat.mul_le_mul_right _ hhi
    have h3 := hi4_le_three_lo4 hf hN.1 hpos
    have hC : hi4 f N * (scaleDen e * scaleDen e') ≤ 3 * lo4 f N * (scaleDen e * scaleDen e') :=
      Nat.mul_le_mul_right _ h3
    have hlo_pos := lo4_pos hN.1 hpos
    have hsd_pos : 0 < scaleDen e * scaleDen e' := Nat.mul_pos (scaleDen_pos e) (scaleDen_pos e')
    have h10_lo : 10 * (lo4 f N * scaleDen e') * scaleDen e =
        10 * lo4 f N * (scaleDen e * scaleDen e') := by ac_rfl
    have hhi_eq : hi4 f N * scaleDen e * scaleDen e' =
        hi4 f N * (scaleDen e * scaleDen e') := by ac_rfl
    rw [h10_lo] at hA
    rw [hhi_eq] at hB
    have hlt3 : 10 * lo4 f N * (scaleDen e * scaleDen e') < 3 * lo4 f N * (scaleDen e * scaleDen e') :=
      by omega
    have : 10 * lo4 f N < 3 * lo4 f N := Nat.lt_of_mul_lt_mul_right hlt3
    omega

/-! ## Closest candidate and uniqueness of canonical shortest decimal -/

/-- **Closest-with-tie-up optimality.** Among all decimals at the maximal exponent `e`
that round back to `N`, `bestMant f N e` minimizes the exact distance to `N` and breaks
exact midpoint ties upward (`m' ≤ m`). -/
theorem shortest_dec_closest_and_tie_up {f : Format} (hf : f.Valid) {N m' : Nat}
    (hN : Rep f N) (hpos : 0 < N)
    (hround : roundMag f (decNum f m' (shortestDec f N).2)
      (decDen (shortestDec f N).2) = some N) :
    let e := (shortestDec f N).2
    let m := (shortestDec f N).1
    dist (midVal N e) (scaleNum f e) m ≤ dist (midVal N e) (scaleNum f e) m' ∧
    (dist (midVal N e) (scaleNum f e) m' = dist (midVal N e) (scaleNum f e) m → m' ≤ m) := by
  dsimp only [shortestDec] at hround
  dsimp only [shortestDec, bestMant]
  generalize he_gen : bestExp f N = e at hround ⊢
  have hD : 0 < scaleNum f e := scaleNum_pos f e
  have hdm : scaleNum f e * (midVal N e / scaleNum f e) + midVal N e % scaleNum f e = midVal N e :=
    Nat.div_add_mod (midVal N e) (scaleNum f e)
  have hmod : midVal N e % scaleNum f e < scaleNum f e := Nat.mod_lt (midVal N e) hD
  have hm'_in : mMin f N e ≤ m' ∧ m' ≤ mMax f N e :=
    inInterval_dec_iff.mp ((roundMag_eq_some_iff hf hN hpos (decDen_pos e)).mp hround)
  generalize hD_gen : scaleNum f e = D at hD hdm hmod ⊢
  generalize hmid_gen : midVal N e = mid at hdm hmod ⊢
  generalize hq_gen : mid / D = q at hdm ⊢
  generalize hr_gen : mid % D = r at hdm hmod ⊢
  have hdm' : q * D + r = mid := by rw [Nat.mul_comm]; exact hdm
  have hdist_q : dist mid D q = r := by rw [dist_of_le (by omega)]; omega
  have hdist_q1 : dist mid D (q + 1) = D - r := by
    rw [dist_of_lt (by rw [Nat.succ_mul]; omega)]; rw [Nat.succ_mul]; omega
  have hother_le : ∀ k, k ≤ q → dist mid D k = (q - k) * D + r := by
    intro k hk
    have hkd : k * D ≤ q * D := Nat.mul_le_mul_right D hk
    rw [dist_of_le (by omega), ← hdm', Nat.sub_mul]; omega
  have hother_ge : ∀ k, q + 1 ≤ k → dist mid D k = (k - (q + 1)) * D + (D - r) := by
    intro k hk
    have hkd : (q + 1) * D ≤ k * D := Nat.mul_le_mul_right D hk
    rw [Nat.succ_mul] at hkd
    rw [dist_of_lt (by omega), ← hdm', Nat.sub_mul, Nat.succ_mul]; omega
  split
  · rename_i hq_lo
    split
    · rename_i hup
      rw [hdist_q1]
      by_cases hle : m' ≤ q
      · rw [hother_le m' hle]
        have : (q - m') * D ≥ 0 := Nat.zero_le _
        omega
      · rw [hother_ge m' (by omega)]
        by_cases heq : m' = q + 1
        · subst heq; simp
        · have : 1 * D ≤ (m' - (q + 1)) * D := Nat.mul_le_mul_right D (by omega)
          omega
    · rename_i hup
      rw [hdist_q]
      by_cases hle : m' ≤ q
      · rw [hother_le m' hle]
        by_cases heq : m' = q
        · subst heq; simp
        · have : 1 * D ≤ (q - m') * D := Nat.mul_le_mul_right D (by omega)
          omega
      · have hq1_hi : q + 1 ≤ mMax f N e := by omega
        have hr_lt : 2 * r < D := by
          apply Nat.lt_of_not_le
          intro hge; exact hup ⟨hq1_hi, hge⟩
        rw [hother_ge m' (by omega)]
        omega
  · rename_i hq_lo
    have hm'_ge : q + 1 ≤ m' := by omega
    rw [hdist_q1, hother_ge m' hm'_ge]
    by_cases heq : m' = q + 1
    · subst heq; simp
    · have : 1 * D ≤ (m' - (q + 1)) * D := Nat.mul_le_mul_right D (by omega)
      omega

/-- **Uniqueness of the canonical shortest decimal.** Any `(m', e')` that rounds back to
`N`, has maximal exponent (no decimal at `e' + 1` rounds back to `N`), is closest to `N`
at `e'`, and breaks exact ties upward equals `shortestDec f N`. -/
theorem shortest_dec_unique {f : Format} (hf : f.Valid) {N m' : Nat} {e' : Int}
    (hN : Rep f N) (hpos : 0 < N)
    (hround : roundMag f (decNum f m' e') (decDen e') = some N)
    (hmax' : ∀ m'', roundMag f (decNum f m'' (e' + 1)) (decDen (e' + 1)) ≠ some N)
    (hclosest : ∀ m'', roundMag f (decNum f m'' e') (decDen e') = some N →
      dist (midVal N e') (scaleNum f e') m' ≤ dist (midVal N e') (scaleNum f e') m'' ∧
      (dist (midVal N e') (scaleNum f e') m'' = dist (midVal N e') (scaleNum f e') m' → m'' ≤ m')) :
    (m', e') = shortestDec f N := by
  obtain ⟨hc, hmax⟩ := bestExp_spec hN.1 hpos
  have hin' : InInterval f N (decNum f m' e') (decDen e') :=
    (roundMag_eq_some_iff hf hN hpos (decDen_pos e')).mp hround
  obtain ⟨a, b⟩ := inInterval_dec_iff.mp hin'
  have hc' : hasCand f N e' = true := by simp [hasCand]; omega
  have he_le : e' ≤ bestExp f N := by
    by_cases hle : e' ≤ bestExp f N
    · exact hle
    · exfalso; have := hmax e' (by omega); rw [hc'] at this; contradiction
  have he_ge : bestExp f N ≤ e' := by
    by_cases hge : bestExp f N ≤ e'
    · exact hge
    · exfalso
      have hc1 := hasCand_antitone_le f N (by omega : e' + 1 ≤ bestExp f N) hc
      simp only [hasCand, decide_eq_true_eq] at hc1
      have hin1 : InInterval f N (decNum f (mMin f N (e' + 1)) (e' + 1)) (decDen (e' + 1)) :=
        inInterval_dec_iff.mpr ⟨Nat.le_refl _, hc1⟩
      exact hmax' (mMin f N (e' + 1))
        ((roundMag_eq_some_iff hf hN hpos (decDen_pos (e' + 1))).mpr hin1)
  have he_eq : e' = bestExp f N := by omega
  subst he_eq
  have h1 := shortest_dec_closest_and_tie_up hf hN hpos hround
  have h2 := hclosest (shortestDec f N).1 (shortest_dec_rounds_back hf hN hpos)
  have hdeq : dist (midVal N (bestExp f N)) (scaleNum f (bestExp f N)) m' =
      dist (midVal N (bestExp f N)) (scaleNum f (bestExp f N)) (shortestDec f N).1 :=
    Nat.le_antisymm h2.1 h1.1
  have hm_eq : m' = (shortestDec f N).1 := Nat.le_antisymm (h1.2 hdeq) (h2.2 hdeq.symm)
  exact Prod.ext hm_eq rfl

/-! ## ECMAScript `Number::toString` formatting (`decText`) -/

/-- Base-10 digits of a natural number, most significant first, with no leading zeros. -/
def digitsOf (m : Nat) : List Nat :=
  if m < 10 then [m] else digitsOf (m / 10) ++ [m % 10]
termination_by m

theorem digitsOf_length (m : Nat) : (digitsOf m).length = numDigits m := by
  unfold digitsOf numDigits
  split
  · rfl
  · simp [digitsOf_length (m / 10)]; omega
termination_by m

theorem digitsOf_number (m : Nat) : number 10 (digitsOf m) = m := by
  unfold digitsOf
  split
  · simp [number]
  · rw [ScalarCallsOutput.number_append, digitsOf_number (m / 10)]; omega
termination_by m

theorem digitsOf_lt (m : Nat) : ∀ d ∈ digitsOf m, d < 10 := by
  unfold digitsOf
  split
  · intro d hd; simp at hd; omega
  · intro d hd
    rcases List.mem_append.mp hd with h | h
    · exact digitsOf_lt (m / 10) d h
    · simp at h; omega
termination_by m

/-- ECMAScript's `Number::toString` layout of shortest digits `digits` whose decimal point
is at `point` (representing `0.digits × 10^point`), matching `scalar_floats::layout`. -/
def layoutDec (negative : Bool) (digits : List Nat) (point : Int) : List Nat :=
  let n : Int := digits.length
  let ds := digits.map code
  FloatText.minus negative ++
    if n ≤ point ∧ point ≤ 21 then
      ds ++ List.replicate (point - n).toNat 48
    else if 0 < point ∧ point ≤ 21 then
      ds.take point.toNat ++ (46 :: ds.drop point.toNat)
    else if -6 < point ∧ point ≤ 0 then
      48 :: 46 :: (List.replicate (-point).toNat 48 ++ ds)
    else
      let e := point - 1
      ds.take 1 ++ (if 1 < digits.length then 46 :: ds.drop 1 else []) ++
        (101 :: (if 0 ≤ e then 43 else 45) :: (decimal 19 e.natAbs).map code)

/-- The `dec` rendering of an IEEE 754 pattern (matching `scalar_floats::render_dec`):
`nan`, `inf`, `-inf`, `0`, `-0`, or the proved shortest round-trip digits laid out by
`layoutDec`. -/
def decText (f : Format) (b : Nat) : List Nat :=
  match decode f b with
  | .nan => [110, 97, 110]
  | .inf s => FloatText.minus s ++ [105, 110, 102]
  | .fin s N =>
    if N = 0 then FloatText.minus s ++ [48]
    else
      let (m, e) := shortestDec f N
      let ds := digitsOf m
      layoutDec s ds (e + (ds.length : Int))

/-- Two patterns decoding to the same datum (in particular any two NaNs) have the same
`dec` text. -/
theorem decText_congr {f : Format} {a b : Nat} (h : decode f a = decode f b) :
    decText f a = decText f b := by simp only [decText, h]

/-! ## Concrete boundary, subnormal, power-of-two and tie-break vectors -/

/-- Helper to convert an ASCII string literal into a `List Nat` of character codes. -/
def ascii (s : String) : List Nat := s.toList.map (·.toNat)

/-- Shortest `(digits, point)` pairs matching Rust's `scalar_floats::shortest_digits`
across normal, subnormal, power-of-two, max-finite and exact midpoint tie-break cases. -/
structure ShortestDigits where
  digits : List Nat
  point : Int
  deriving DecidableEq, Repr

def shortestDigits (f : Format) (b : Nat) : Option ShortestDigits :=
  match decode f b with
  | .fin _ N =>
    if N = 0 then none
    else
      let (m, e) := shortestDec f N
      let ds := digitsOf m
      some ⟨ds.map code, e + (ds.length : Int)⟩
  | _ => none

theorem shortestDec_examples :
    -- f32: 1.0, 1.5, 0.1, min subnormal (2^-149), min normal (2^-126), max finite, 2^21 + 0.25 (tie up)
    shortestDigits binary32 0x3F800000 = some ⟨ascii "1", 1⟩ ∧
    shortestDigits binary32 0x3FC00000 = some ⟨ascii "15", 1⟩ ∧
    shortestDigits binary32 0x3DCCCCCD = some ⟨ascii "1", 0⟩ ∧
    shortestDigits binary32 0x00000001 = some ⟨ascii "1", -44⟩ ∧
    shortestDigits binary32 0x00800000 = some ⟨ascii "11754944", -37⟩ ∧
    shortestDigits binary32 0x7F7FFFFF = some ⟨ascii "34028235", 39⟩ ∧
    shortestDigits binary32 0x4A000001 = some ⟨ascii "20971523", 7⟩ ∧
    -- f64: 1.0, 1.5, 0.1, min subnormal (2^-1074), 2*2^-1074 (1e-323), min normal (2^-1022),
    -- max finite, 2^50 + 0.25 (tie up)
    shortestDigits binary64 0x3FF0000000000000 = some ⟨ascii "1", 1⟩ ∧
    shortestDigits binary64 0x3FF8000000000000 = some ⟨ascii "15", 1⟩ ∧
    shortestDigits binary64 0x3FB999999999999A = some ⟨ascii "1", 0⟩ ∧
    shortestDigits binary64 0x0000000000000001 = some ⟨ascii "5", -323⟩ ∧
    shortestDigits binary64 0x0000000000000002 = some ⟨ascii "1", -322⟩ ∧
    shortestDigits binary64 0x0010000000000000 = some ⟨ascii "22250738585072014", -307⟩ ∧
    shortestDigits binary64 0x7FEFFFFFFFFFFFFF = some ⟨ascii "17976931348623157", 309⟩ ∧
    shortestDigits binary64 0x4310000000000001 = some ⟨ascii "11258999068426243", 16⟩ := by
  decide +kernel

/-- Full `decText` formatting matching Rust's `scalar_floats::render_dec` across special
values, negative zero, layout thresholds (`1e20`, `1e21`, `1e-6`, `1e-7`), subnormals,
and max finite values. -/
theorem decText_examples :
    decText binary32 0x00000000 = ascii "0" ∧
    decText binary32 0x80000000 = ascii "-0" ∧
    decText binary32 0x7F800000 = ascii "inf" ∧
    decText binary32 0xFF800000 = ascii "-inf" ∧
    decText binary32 0x7FC00000 = ascii "nan" ∧
    decText binary32 0xFFC00001 = ascii "nan" ∧
    decText binary32 0x3FC00000 = ascii "1.5" ∧
    decText binary32 0xBDCCCCCD = ascii "-0.1" ∧
    decText binary32 0x00000001 = ascii "1e-45" ∧
    decText binary32 0x7F7FFFFF = ascii "3.4028235e+38" ∧
    decText binary64 0x0000000000000000 = ascii "0" ∧
    decText binary64 0x8000000000000000 = ascii "-0" ∧
    decText binary64 0x3FB999999999999A = ascii "0.1" ∧
    decText binary64 0x0000000000000001 = ascii "5e-324" ∧
    decText binary64 0x0000000000000002 = ascii "1e-323" ∧
    decText binary64 0x7FEFFFFFFFFFFFFF = ascii "1.7976931348623157e+308" ∧
    decText binary64 0x4415AF1D78B58C40 = ascii "100000000000000000000" ∧
    decText binary64 0x444B1AE4D6E2EF50 = ascii "1e+21" ∧
    decText binary64 0x3EB0C6F7A0B5ED8D = ascii "0.000001" ∧
    decText binary64 0x3E7AD7F29ABCAF48 = ascii "1e-7" := by
  decide +kernel

end QCore.FloatRenderRoundtrip
