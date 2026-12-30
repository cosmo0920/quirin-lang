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
# Post-acquisition scalar-flag correlation (card SCALAR-FLAG-ACQUIRE-BEFORE-FLAG-WRITE)

Formal model of the scalar-flag correlation domain in
`crates/qcore-c-gateway/src/legacy_transfer.rs`
(`update_nonzero_scalar_flags`, `AbstractState::join`,
`refine_nonzero_flag_edge`).

A tracked flag is a non-address-taken, non-volatile automatic scalar variable.
For each live resource site `s`, `siteFlags s f = true` asserts the path
invariant `live s → flagVal f ≠ 0`. When a node writes a known non-zero
constant to `f`, `flagVal f ≠ 0` holds unconditionally on every concrete path
leaving that node, so `f` is soundly added to `siteFlags s` for every site `s`
that is currently live — including sites acquired earlier on the same path
(`h = k_alloc(8); found = 1; break;`).

## What is proved

* **Soundness of every transfer, join, and edge refinement.**
  `join_sound_left`, `join_sound_right`, `acquire_sound`, `release_sound`,
  `writeNonzero_sound`, `invalidate_sound`, and `refineFlagZero_sound`.
  In particular, `refineFlagZero_sound` shows that dropping any site `s` with
  `siteFlags s f = true` on an edge where `flagVal f = 0` preserves
  `c.live s = false`.
* **Monotonicity of the post-acquisition write, invalidation, and zero-edge
  refinement** (`writeNonzero_mono`, `invalidate_mono`, `refineFlagZero_mono`,
  `le_join_left`, `le_join_right`).
* **Pinned scenarios.**
  - `post_acquire_write_clears_zero_branch`: acquiring `s`, then writing a
    non-zero flag `f`, joining with a non-acquiring path, and refining on
    `f == 0` drops `s`.
  - `conditional_write_keeps_live_on_zero_branch`: if `f` is written only on
    one arm while `s` is live on both, the join clears `f` and `f == 0` keeps
    `s` live.
  - `reset_after_write_keeps_live_on_zero_branch` and
    `conditional_reset_keeps_live_on_zero_branch`: overwriting or conditionally
    overwriting `f` with zero or an unknown value clears `f` and keeps `s`
    live on `f == 0`.
-/

namespace QCore.ScalarFlagCorrelation

/-- Concrete state of resource liveness and tracked scalar flag values. -/
structure ConcreteState where
  live : Nat → Bool
  flagVal : Nat → Nat

/-- Abstract state of resource liveness, unconditionally non-zero scalars,
and per-site correlated non-zero scalar flags (`site_nonzero_flags`). -/
structure AbstractState where
  live : Nat → Bool
  nonzero : Nat → Bool
  siteFlags : Nat → Nat → Bool

/-- Soundness invariant connecting a concrete state to an abstract state:
1. Every concretely live site is abstractly live.
2. Every flag in `nonzero` is concretely non-zero.
3. For every site `s` and flag `f` with `siteFlags s f = true`,
   `c.live s = true → c.flagVal f ≠ 0`. -/
structure Sound (c : ConcreteState) (a : AbstractState) : Prop where
  liveSound : ∀ s, c.live s = true → a.live s = true
  nonzeroSound : ∀ f, a.nonzero f = true → c.flagVal f ≠ 0
  siteFlagsSound : ∀ s f, c.live s = true → a.siteFlags s f = true → c.flagVal f ≠ 0

/-- Empty abstract state (no live sites, no known non-zero flags). -/
def empty : AbstractState where
  live := fun _ => false
  nonzero := fun _ => false
  siteFlags := fun _ _ => false

/-- Join matching `AbstractState::join` in `legacy_transfer.rs`:
- `live` is unioned;
- `nonzero` is intersected;
- `siteFlags s` is intersected when `s` is live on both sides, preserved when
  `s` is live on only one side, and empty when `s` is live on neither. -/
def join (a b : AbstractState) : AbstractState where
  live := fun s => a.live s || b.live s
  nonzero := fun f => a.nonzero f && b.nonzero f
  siteFlags := fun s f =>
    if a.live s && b.live s then
      a.siteFlags s f && b.siteFlags s f
    else if a.live s then
      a.siteFlags s f
    else if b.live s then
      b.siteFlags s f
    else
      false

/-- Concrete acquisition of site `s`. -/
def cAcquire (s : Nat) (c : ConcreteState) : ConcreteState where
  live := fun s' => if s' == s then true else c.live s'
  flagVal := c.flagVal

/-- Abstract acquisition of site `s`: records `a.nonzero` as `siteFlags s`. -/
def aAcquire (s : Nat) (a : AbstractState) : AbstractState where
  live := fun s' => if s' == s then true else a.live s'
  nonzero := a.nonzero
  siteFlags := fun s' f => if s' == s then a.nonzero f else a.siteFlags s' f

/-- Concrete release of site `s`. -/
def cRelease (s : Nat) (c : ConcreteState) : ConcreteState where
  live := fun s' => if s' == s then false else c.live s'
  flagVal := c.flagVal

/-- Abstract release of site `s`. -/
def aRelease (s : Nat) (a : AbstractState) : AbstractState where
  live := fun s' => if s' == s then false else a.live s'
  nonzero := a.nonzero
  siteFlags := fun s' f => if s' == s then false else a.siteFlags s' f

/-- Concrete scalar write `f := v`. -/
def cWrite (f v : Nat) (c : ConcreteState) : ConcreteState where
  live := c.live
  flagVal := fun f' => if f' == f then v else c.flagVal f'

/-- Abstract non-zero constant scalar write `f := k` (`k ≠ 0`):
adds `f` to `nonzero` AND propagates `f` into `siteFlags s` for every
currently live site `s`. -/
def aWriteNonzero (f : Nat) (a : AbstractState) : AbstractState where
  live := a.live
  nonzero := fun f' => if f' == f then true else a.nonzero f'
  siteFlags := fun s f' =>
    if f' == f then
      a.live s
    else
      a.siteFlags s f'

/-- Abstract invalidation of scalar `f` (zero, non-constant, or poisoned write):
clears `f` from `nonzero` and from every site's `siteFlags`. -/
def aInvalidate (f : Nat) (a : AbstractState) : AbstractState where
  live := a.live
  nonzero := fun f' => if f' == f then false else a.nonzero f'
  siteFlags := fun s f' => if f' == f then false else a.siteFlags s f'

/-- Abstract edge refinement when a branch establishes `flagVal f = 0`:
drops any site `s` whose correlated flag set contains `f`. -/
def aRefineFlagZero (f : Nat) (a : AbstractState) : AbstractState where
  live := fun s => if a.siteFlags s f then false else a.live s
  nonzero := a.nonzero
  siteFlags := fun s f' => if a.siteFlags s f then false else a.siteFlags s f'

/-- Abstract precision order (`a ⊑ b`, meaning `b` is at least as conservative
as `a`): `b` has at least `a`'s live sites, at most `a`'s `nonzero` flags, and
for every site live in `a`, at most `a`'s correlated flags. -/
structure Le (a b : AbstractState) : Prop where
  liveLe : ∀ s, a.live s = true → b.live s = true
  nonzeroLe : ∀ f, b.nonzero f = true → a.nonzero f = true
  siteFlagsLe : ∀ s f, a.live s = true → b.siteFlags s f = true → a.siteFlags s f = true

theorem join_sound_left (c : ConcreteState) (a b : AbstractState) (ha : Sound c a) :
    Sound c (join a b) where
  liveSound := by
    intro s hs
    simp [join, ha.liveSound s hs]
  nonzeroSound := by
    intro f hf
    simp only [join, Bool.and_eq_true] at hf
    exact ha.nonzeroSound f hf.1
  siteFlagsSound := by
    intro s f hs hf
    have hal : a.live s = true := ha.liveSound s hs
    simp only [join, hal, Bool.true_and] at hf
    cases hbl : b.live s with
    | false =>
      simp [hbl] at hf
      exact ha.siteFlagsSound s f hs hf
    | true =>
      simp [hbl] at hf
      exact ha.siteFlagsSound s f hs hf.1

theorem join_sound_right (c : ConcreteState) (a b : AbstractState) (hb : Sound c b) :
    Sound c (join a b) where
  liveSound := by
    intro s hs
    simp [join, hb.liveSound s hs]
  nonzeroSound := by
    intro f hf
    simp only [join, Bool.and_eq_true] at hf
    exact hb.nonzeroSound f hf.2
  siteFlagsSound := by
    intro s f hs hf
    have hbl : b.live s = true := hb.liveSound s hs
    simp only [join, hbl, Bool.and_true] at hf
    cases hal : a.live s with
    | false =>
      simp [hal] at hf
      exact hb.siteFlagsSound s f hs hf
    | true =>
      simp [hal] at hf
      exact hb.siteFlagsSound s f hs hf.2

theorem acquire_sound (s : Nat) (c : ConcreteState) (a : AbstractState) (ha : Sound c a) :
    Sound (cAcquire s c) (aAcquire s a) where
  liveSound := by
    intro s' hs'
    simp only [cAcquire, aAcquire] at hs' ⊢
    by_cases h : (s' == s) = true
    · simp [h]
    · simp [h] at hs' ⊢
      exact ha.liveSound s' hs'
  nonzeroSound := by
    intro f hf
    exact ha.nonzeroSound f hf
  siteFlagsSound := by
    intro s' f hs' hf
    simp only [cAcquire, aAcquire] at hs' hf ⊢
    by_cases h : (s' == s) = true
    · simp [h] at hf
      exact ha.nonzeroSound f hf
    · simp [h] at hs' hf
      exact ha.siteFlagsSound s' f hs' hf

theorem release_sound (s : Nat) (c : ConcreteState) (a : AbstractState) (ha : Sound c a) :
    Sound (cRelease s c) (aRelease s a) where
  liveSound := by
    intro s' hs'
    simp only [cRelease, aRelease] at hs' ⊢
    by_cases h : (s' == s) = true
    · simp [h] at hs'
    · simp [h] at hs' ⊢
      exact ha.liveSound s' hs'
  nonzeroSound := by
    intro f hf
    exact ha.nonzeroSound f hf
  siteFlagsSound := by
    intro s' f hs' hf
    simp only [cRelease, aRelease] at hs' hf ⊢
    by_cases h : (s' == s) = true
    · simp [h] at hs'
    · simp [h] at hs' hf
      exact ha.siteFlagsSound s' f hs' hf

theorem writeNonzero_sound (f v : Nat) (hv : v ≠ 0) (c : ConcreteState) (a : AbstractState)
    (ha : Sound c a) :
    Sound (cWrite f v c) (aWriteNonzero f a) where
  liveSound := by
    intro s hs
    exact ha.liveSound s hs
  nonzeroSound := by
    intro f' hf'
    simp only [cWrite, aWriteNonzero] at hf' ⊢
    by_cases h : (f' == f) = true
    · simp [h]
      exact hv
    · simp [h] at hf' ⊢
      exact ha.nonzeroSound f' hf'
  siteFlagsSound := by
    intro s f' hs hf'
    simp only [cWrite, aWriteNonzero] at hs hf' ⊢
    by_cases h : (f' == f) = true
    · simp [h]
      exact hv
    · simp [h] at hf' ⊢
      exact ha.siteFlagsSound s f' hs hf'

theorem invalidate_sound (f v : Nat) (c : ConcreteState) (a : AbstractState) (ha : Sound c a) :
    Sound (cWrite f v c) (aInvalidate f a) where
  liveSound := by
    intro s hs
    exact ha.liveSound s hs
  nonzeroSound := by
    intro f' hf'
    simp only [cWrite, aInvalidate] at hf' ⊢
    by_cases h : (f' == f) = true
    · simp [h] at hf'
    · simp [h] at hf' ⊢
      exact ha.nonzeroSound f' hf'
  siteFlagsSound := by
    intro s f' hs hf'
    simp only [cWrite, aInvalidate] at hs hf' ⊢
    by_cases h : (f' == f) = true
    · simp [h] at hf'
    · simp [h] at hf' ⊢
      exact ha.siteFlagsSound s f' hs hf'

theorem refineFlagZero_sound (f : Nat) (c : ConcreteState) (a : AbstractState)
    (hzero : c.flagVal f = 0) (ha : Sound c a) :
    Sound c (aRefineFlagZero f a) where
  liveSound := by
    intro s hs
    simp only [aRefineFlagZero]
    cases hsf : a.siteFlags s f with
    | false =>
      simp [ha.liveSound s hs]
    | true =>
      have hne : c.flagVal f ≠ 0 := ha.siteFlagsSound s f hs hsf
      exact absurd hzero hne
  nonzeroSound := by
    intro f' hf'
    exact ha.nonzeroSound f' hf'
  siteFlagsSound := by
    intro s f' hs hf'
    simp only [aRefineFlagZero] at hf'
    cases hsf : a.siteFlags s f with
    | false =>
      simp [hsf] at hf'
      exact ha.siteFlagsSound s f' hs hf'
    | true =>
      simp [hsf] at hf'

theorem le_join_left (a b : AbstractState) : Le a (join a b) where
  liveLe := by
    intro s hs
    simp [join, hs]
  nonzeroLe := by
    intro f hf
    simp only [join, Bool.and_eq_true] at hf
    exact hf.1
  siteFlagsLe := by
    intro s f hs hf
    simp only [join, hs, Bool.true_and] at hf
    cases hbl : b.live s with
    | false => simp [hbl] at hf; exact hf
    | true => simp [hbl] at hf; exact hf.1

theorem le_join_right (a b : AbstractState) : Le b (join a b) where
  liveLe := by
    intro s hs
    simp [join, hs]
  nonzeroLe := by
    intro f hf
    simp only [join, Bool.and_eq_true] at hf
    exact hf.2
  siteFlagsLe := by
    intro s f hs hf
    simp only [join, hs, Bool.and_true] at hf
    cases hal : a.live s with
    | false => simp [hal] at hf; exact hf
    | true => simp [hal] at hf; exact hf.2

theorem writeNonzero_mono (f : Nat) (a b : AbstractState) (hle : Le a b) :
    Le (aWriteNonzero f a) (aWriteNonzero f b) where
  liveLe := by
    intro s hs
    exact hle.liveLe s hs
  nonzeroLe := by
    intro f' hf'
    simp only [aWriteNonzero] at hf' ⊢
    by_cases h : (f' == f) = true
    · simp [h]
    · simp [h] at hf' ⊢
      exact hle.nonzeroLe f' hf'
  siteFlagsLe := by
    intro s f' hs hf'
    simp only [aWriteNonzero] at hs hf' ⊢
    by_cases h : (f' == f) = true
    · simp [h, hs]
    · simp [h] at hf' ⊢
      exact hle.siteFlagsLe s f' hs hf'

theorem invalidate_mono (f : Nat) (a b : AbstractState) (hle : Le a b) :
    Le (aInvalidate f a) (aInvalidate f b) where
  liveLe := by
    intro s hs
    exact hle.liveLe s hs
  nonzeroLe := by
    intro f' hf'
    simp only [aInvalidate] at hf' ⊢
    by_cases h : (f' == f) = true
    · simp [h] at hf'
    · simp [h] at hf' ⊢
      exact hle.nonzeroLe f' hf'
  siteFlagsLe := by
    intro s f' hs hf'
    simp only [aInvalidate] at hs hf' ⊢
    by_cases h : (f' == f) = true
    · simp [h] at hf'
    · simp [h] at hf' ⊢
      exact hle.siteFlagsLe s f' hs hf'

theorem refineFlagZero_mono (f : Nat) (a b : AbstractState) (hle : Le a b) :
    Le (aRefineFlagZero f a) (aRefineFlagZero f b) where
  liveLe := by
    intro s hs
    simp only [aRefineFlagZero] at hs ⊢
    cases hasf : a.siteFlags s f with
    | true => simp [hasf] at hs
    | false =>
      simp [hasf] at hs
      cases hbsf : b.siteFlags s f with
      | true =>
        have := hle.siteFlagsLe s f hs hbsf
        simp [hasf] at this
      | false =>
        simp [hle.liveLe s hs]
  nonzeroLe := by
    intro f' hf'
    exact hle.nonzeroLe f' hf'
  siteFlagsLe := by
    intro s f' hs hf'
    simp only [aRefineFlagZero] at hs hf' ⊢
    cases hasf : a.siteFlags s f with
    | true => simp [hasf] at hs
    | false =>
      simp [hasf] at hs ⊢
      cases hbsf : b.siteFlags s f with
      | true => simp [hbsf] at hf'
      | false =>
        simp [hbsf] at hf'
        exact hle.siteFlagsLe s f' hs hf'

/-! ## Pinned positive and negative scenarios -/

/-- Positive scenario (`h = k_alloc(8); found = 1; break; ... if (found) k_free(h);`):
acquiring site `0`, then writing non-zero flag `1`, joining with the
non-acquiring loop-exit path (`empty`), and refining on `found == 0` drops
site `0`. -/
theorem post_acquire_write_clears_zero_branch :
    (aRefineFlagZero 1 (join empty (aWriteNonzero 1 (aAcquire 0 empty)))).live 0 = false := by
  rfl

/-- Negative scenario (conditional flag write):
acquiring site `0`, writing flag `1` on only one branch, joining, and refining
on `found == 0` keeps site `0` live (the leak remains accused). -/
theorem conditional_write_keeps_live_on_zero_branch :
    let acquired := aAcquire 0 empty
    (aRefineFlagZero 1 (join acquired (aWriteNonzero 1 acquired))).live 0 = true := by
  rfl

/-- Negative scenario (flag reset after post-acquire write):
acquiring site `0`, writing non-zero flag `1`, then resetting/invalidating
flag `1`, and refining on `found == 0` keeps site `0` live. -/
theorem reset_after_write_keeps_live_on_zero_branch :
    (aRefineFlagZero 1 (aInvalidate 1 (aWriteNonzero 1 (aAcquire 0 empty)))).live 0 = true := by
  rfl

/-- Negative scenario (conditional flag reset after post-acquire write):
acquiring site `0`, writing non-zero flag `1`, invalidating flag `1` on only
one arm, joining, and refining on `found == 0` keeps site `0` live. -/
theorem conditional_reset_keeps_live_on_zero_branch :
    let written := aWriteNonzero 1 (aAcquire 0 empty)
    (aRefineFlagZero 1 (join written (aInvalidate 1 written))).live 0 = true := by
  rfl

end QCore.ScalarFlagCorrelation
