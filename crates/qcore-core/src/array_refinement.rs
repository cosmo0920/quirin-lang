// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Decidable array-size refinement type kernel (`c.array.refinement.v1`).
//!
//! Models a closed linear-difference subset of refinement types over array
//! extents and integer indices:
//! - `ArrayExtent`: compile-time constant length `Const(N)`, symbolic runtime
//!   length `Symbolic { name, min_len }`, or `Unknown`.
//! - `IndexRefinement`: interval `[lo, hi]` plus symbolic strict upper bounds
//!   `i + margin < len(extent)`.
//! - Fail-closed entailment (`Safe < Unknown < Unsafe`): `Safe` is returned
//!   only when every integer satisfying the refinement is provably in
//!   `[0, extent)`.
//!
//! Soundness is formally verified in `proof/QCore/ArrayRefinement.lean`.

/// Four-value-compatible refinement verdict (no `Pending` state at the kernel).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RefinementVerdict {
    Safe,
    Unknown,
    Unsafe,
}

impl RefinementVerdict {
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unsafe, _) | (_, Self::Unsafe) => Self::Unsafe,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Safe, Self::Safe) => Self::Safe,
        }
    }
}

/// Refined array/slice extent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrayExtent {
    /// Fixed compile-time length `N` (e.g. `array<T, N>` or C `T a[N]`).
    Const(u64),
    /// Runtime length named `name`, with proved lower bound `min_len <= len(name)`.
    Symbolic { name: String, min_len: u64 },
    /// Unproved extent (always fail-closed).
    Unknown,
}

impl ArrayExtent {
    pub fn symbolic(name: impl Into<String>, min_len: u64) -> Self {
        Self::Symbolic {
            name: name.into(),
            min_len,
        }
    }
}

/// Symbolic strict upper bound: `value + margin < len(extent)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolicUpperBound {
    pub extent: String,
    pub margin: u64,
}

/// Reachability precondition for promoting an unguarded C99 §7.21.6.5
/// `snprintf`/`vsnprintf` return write `buf[ret]` from `Unknown` to `Unsafe`.
///
/// Mirrors `QCore.ArrayRefinement.SnprintfOverrunPrecondition` in
/// `proof/QCore/ArrayRefinement.lean` (card `LOG-VSNPRINTF-RET-OVERRUN-ROUTE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SnprintfOverrunPrecondition {
    /// True iff no unproved/nullable callback or external reachability guard
    /// (such as `if (!ctx->log_cb) return;`) gates the call or write site.
    pub reachable_without_unproved_guard: bool,
    /// Proved lower bound on the C99 would-be output length at a reachable
    /// call site (`None` when the format/input length is unproved).
    pub min_would_be_len: Option<i128>,
}

/// Refinement predicate on an integer index variable:
/// `lo <= v <= hi` intersected with all `v + margin < len(extent)`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct IndexRefinement {
    pub lo: Option<i128>,
    pub hi: Option<i128>,
    pub symbolic_lt: Vec<SymbolicUpperBound>,
}

/// Array-index refinement derived from [`crate::value_refinement::RefinementBase`]
/// implementing [`crate::value_refinement::QuirinRefinement`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrayIndexRefinementType {
    pub base: crate::value_refinement::RefinementBase,
    pub extent: ArrayExtent,
    pub symbolic_lt: Vec<SymbolicUpperBound>,
}

impl ArrayIndexRefinementType {
    #[must_use]
    pub fn new(
        base: crate::value_refinement::RefinementBase,
        extent: ArrayExtent,
        symbolic_lt: Vec<SymbolicUpperBound>,
    ) -> Self {
        Self {
            base,
            extent,
            symbolic_lt,
        }
    }

    #[must_use]
    pub fn to_index_refinement(&self) -> IndexRefinement {
        IndexRefinement {
            lo: self.base.interval.lo,
            hi: self.base.interval.hi,
            symbolic_lt: self.symbolic_lt.clone(),
        }
    }
}

impl crate::value_refinement::DerivedRefinementType for ArrayIndexRefinementType {
    fn base(&self) -> &crate::value_refinement::RefinementBase {
        &self.base
    }

    fn from_base(base: crate::value_refinement::RefinementBase) -> Self {
        Self {
            base,
            extent: ArrayExtent::Unknown,
            symbolic_lt: Vec::new(),
        }
    }
}

impl crate::value_refinement::QuirinRefinement for ArrayIndexRefinementType {
    fn refinement_kind(&self) -> crate::value_refinement::QuirinRefinementKind {
        crate::value_refinement::QuirinRefinementKind::ArrayIndex
    }

    fn refinement_verdict(&self) -> RefinementVerdict {
        self.to_index_refinement().check_bounds(&self.extent)
    }

    fn register_c_prelude(
        &self,
        builder: &mut crate::c_header_emit::CUnitBuilder,
    ) -> Result<(), crate::c_header_emit::ComposeError> {
        builder.include_all([
            crate::c_header_emit::CHeader::StdDef,
            crate::c_header_emit::CHeader::StdLib,
        ]);
        builder.add_prelude(
            "qcore.array_refinement.v1",
            crate::array_refinement_c_emit::ARRAY_REFINEMENT_PRELUDE_BODY,
        )?;
        Ok(())
    }
}

impl IndexRefinement {
    /// Unconstrained index (top of the refinement lattice).
    pub const fn top() -> Self {
        Self {
            lo: None,
            hi: None,
            symbolic_lt: Vec::new(),
        }
    }

    /// Exact singleton refinement `{ v | v == k }`.
    pub const fn exact(k: i128) -> Self {
        Self {
            lo: Some(k),
            hi: Some(k),
            symbolic_lt: Vec::new(),
        }
    }

    /// Closed interval refinement `{ v | lo <= v <= hi }`.
    pub const fn range(lo: i128, hi: i128) -> Self {
        Self {
            lo: Some(lo),
            hi: Some(hi),
            symbolic_lt: Vec::new(),
        }
    }

    /// Non-negative refinement `{ v | v >= 0 }` (e.g. unsigned integer types).
    pub const fn non_negative() -> Self {
        Self {
            lo: Some(0),
            hi: None,
            symbolic_lt: Vec::new(),
        }
    }

    /// Refinement `{ v | 0 <= v < n }` for constant `n > 0`.
    pub fn less_than_const(n: u64) -> Self {
        if n == 0 {
            return Self::top();
        }
        Self::range(0, (n - 1) as i128)
    }

    /// Refinement `{ v | 0 <= v < len(extent) }`.
    pub fn less_than_symbolic(extent: impl Into<String>) -> Self {
        Self {
            lo: Some(0),
            hi: None,
            symbolic_lt: vec![SymbolicUpperBound {
                extent: extent.into(),
                margin: 0,
            }],
        }
    }

    /// Narrow with `v >= k`.
    pub fn narrow_ge(&self, k: i128) -> Self {
        let mut out = self.clone();
        out.lo = Some(match out.lo {
            Some(prev) => prev.max(k),
            None => k,
        });
        out
    }

    /// Narrow with `v > k` (`v >= k + 1`).
    pub fn narrow_gt(&self, k: i128) -> Self {
        match k.checked_add(1) {
            Some(next) => self.narrow_ge(next),
            None => self.clone(),
        }
    }

    /// Narrow with `v <= k`.
    pub fn narrow_le(&self, k: i128) -> Self {
        let mut out = self.clone();
        out.hi = Some(match out.hi {
            Some(prev) => prev.min(k),
            None => k,
        });
        out
    }

    /// Narrow with `v < k` (`v <= k - 1`).
    pub fn narrow_lt(&self, k: i128) -> Self {
        match k.checked_sub(1) {
            Some(prev) => self.narrow_le(prev),
            None => self.clone(),
        }
    }

    /// Narrow with `v + margin < len(extent)`.
    pub fn narrow_lt_symbolic(&self, extent: impl Into<String>, margin: u64) -> Self {
        let extent = extent.into();
        let mut out = self.clone();
        if let Some(existing) = out.symbolic_lt.iter_mut().find(|b| b.extent == extent) {
            existing.margin = existing.margin.max(margin);
        } else {
            out.symbolic_lt.push(SymbolicUpperBound { extent, margin });
        }
        out
    }

    /// Clamp upper bound (`if (v >= limit) v = max_inclusive;`):
    /// preserves `lo` (if `lo <= max_inclusive`) and establishes `v <= max_inclusive`.
    pub fn clamp_upper(&self, max_inclusive: i128) -> Self {
        let mut out = self.clone();
        out.hi = Some(match out.hi {
            Some(prev) => prev.min(max_inclusive),
            None => max_inclusive,
        });
        if let Some(lo) = out.lo
            && lo > max_inclusive
        {
            out.lo = Some(max_inclusive);
        }
        out
    }

    /// Shift refinement by constant `k`: `{ v + k | v in self }`.
    pub fn add_const(&self, k: i128) -> Self {
        let lo = self.lo.and_then(|v| v.checked_add(k));
        let hi = self.hi.and_then(|v| v.checked_add(k));
        let symbolic_lt = if k <= 0 {
            let dec = (-k) as u64;
            self.symbolic_lt
                .iter()
                .map(|b| SymbolicUpperBound {
                    extent: b.extent.clone(),
                    margin: b.margin.saturating_add(dec),
                })
                .collect()
        } else {
            let inc = k as u64;
            self.symbolic_lt
                .iter()
                .filter_map(|b| {
                    b.margin.checked_sub(inc).map(|margin| SymbolicUpperBound {
                        extent: b.extent.clone(),
                        margin,
                    })
                })
                .collect()
        };
        Self {
            lo,
            hi,
            symbolic_lt,
        }
    }

    /// Control-flow join (least upper bound in the refinement lattice).
    pub fn join(&self, other: &Self) -> Self {
        let lo = match (self.lo, other.lo) {
            (Some(a), Some(b)) => Some(a.min(b)),
            _ => None,
        };
        let hi = match (self.hi, other.hi) {
            (Some(a), Some(b)) => Some(a.max(b)),
            _ => None,
        };
        let mut symbolic_lt = Vec::new();
        for a in &self.symbolic_lt {
            if let Some(b) = other.symbolic_lt.iter().find(|b| b.extent == a.extent) {
                symbolic_lt.push(SymbolicUpperBound {
                    extent: a.extent.clone(),
                    margin: a.margin.min(b.margin),
                });
            }
        }
        Self {
            lo,
            hi,
            symbolic_lt,
        }
    }

    /// Subtyping check (`self <: required`): every integer admitted by `self`
    /// is also admitted by `required`.
    pub fn subsumes(&self, required: &Self) -> bool {
        if let Some(req_lo) = required.lo {
            match self.lo {
                Some(my_lo) if my_lo >= req_lo => {}
                _ => return false,
            }
        }
        if let Some(req_hi) = required.hi {
            match self.hi {
                Some(my_hi) if my_hi <= req_hi => {}
                _ => return false,
            }
        }
        for req in &required.symbolic_lt {
            let ok = self
                .symbolic_lt
                .iter()
                .any(|mine| mine.extent == req.extent && mine.margin >= req.margin);
            if !ok {
                return false;
            }
        }
        true
    }

    /// Fail-closed bounds entailment against `extent`.
    pub fn check_bounds(&self, extent: &ArrayExtent) -> RefinementVerdict {
        if let Some(hi) = self.hi
            && hi < 0
        {
            return RefinementVerdict::Unsafe;
        }
        match extent {
            ArrayExtent::Const(n) => {
                if let Some(lo) = self.lo
                    && lo >= i128::from(*n)
                {
                    return RefinementVerdict::Unsafe;
                }
                if let (Some(lo), Some(hi)) = (self.lo, self.hi)
                    && lo >= 0
                    && hi < i128::from(*n)
                {
                    return RefinementVerdict::Safe;
                }
                RefinementVerdict::Unknown
            }
            ArrayExtent::Symbolic { name, min_len } => {
                if let Some(lo) = self.lo
                    && lo >= 0
                {
                    if self.symbolic_lt.iter().any(|b| b.extent == *name) {
                        return RefinementVerdict::Safe;
                    }
                    if let Some(hi) = self.hi
                        && hi < i128::from(*min_len)
                    {
                        return RefinementVerdict::Safe;
                    }
                }
                RefinementVerdict::Unknown
            }
            ArrayExtent::Unknown => RefinementVerdict::Unknown,
        }
    }

    /// C99 §7.21.6.5 `snprintf`/`vsnprintf` return range: `< 0` on encoding
    /// error or the would-be output length up to `INT_MAX`, **unbounded** by
    /// the buffer size argument.
    ///
    /// Mirrors `QCore.ArrayRefinement.snprintfReturnRange`.
    #[must_use]
    pub fn snprintf_return() -> Self {
        Self::range(i128::from(i32::MIN), i128::from(i32::MAX))
    }

    /// Whether `v` is admitted by this refinement's `[lo, hi]` interval.
    ///
    /// Mirrors `QCore.ArrayRefinement.admits`.
    #[must_use]
    pub fn admits(&self, v: i128) -> bool {
        self.lo.is_none_or(|lo| lo <= v) && self.hi.is_none_or(|hi| v <= hi)
    }

    /// Reachability-gated classification for a `snprintf`/`vsnprintf` return
    /// index into a fixed-size array of `extent` elements.
    ///
    /// Mirrors `QCore.ArrayRefinement.classifySnprintfWrite`
    /// (card `LOG-VSNPRINTF-RET-OVERRUN-ROUTE`):
    /// - Guarded/clamped (`check_bounds == Safe`) -> `Safe`.
    /// - Universally out-of-bounds (`check_bounds == Unsafe`) -> `Unsafe`.
    /// - Otherwise (`check_bounds == Unknown`), promotes to `Unsafe` only when
    ///   `pre.reachable_without_unproved_guard` is `true`,
    ///   `pre.min_would_be_len` is `Some(min_len)` with `min_len >= extent`,
    ///   and `self.admits(min_len)` holds.
    /// - Everything else stays fail-closed `Unknown`.
    #[must_use]
    pub fn classify_snprintf_write(
        &self,
        extent: u64,
        pre: &SnprintfOverrunPrecondition,
    ) -> RefinementVerdict {
        match self.check_bounds(&ArrayExtent::Const(extent)) {
            RefinementVerdict::Safe => RefinementVerdict::Safe,
            RefinementVerdict::Unsafe => RefinementVerdict::Unsafe,
            RefinementVerdict::Unknown => {
                if pre.reachable_without_unproved_guard
                    && let Some(min_len) = pre.min_would_be_len
                    && min_len >= i128::from(extent)
                    && self.admits(min_len)
                {
                    RefinementVerdict::Unsafe
                } else {
                    RefinementVerdict::Unknown
                }
            }
        }
    }

    /// Lift this interval/symbolic refinement into a [`ModularIndexRefinement`]
    /// with congruence constraint `v % modulus == remainder` (fail-closed:
    /// invalid `modulus == 0 || remainder >= modulus` drops the congruence).
    pub fn with_modulus(self, modulus: u64, remainder: u64) -> ModularIndexRefinement {
        ModularIndexRefinement {
            base: self,
            modular: ModularConstraint::new(modulus, remainder),
        }
    }
}

/// Congruence refinement `v >= 0 && v % modulus == remainder`
/// (with invariant `modulus > 0 && remainder < modulus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModularConstraint {
    pub modulus: u64,
    pub remainder: u64,
}

impl ModularConstraint {
    /// Construct a valid modular constraint, returning `None` fail-closed if
    /// `modulus == 0` or `remainder >= modulus`.
    #[must_use]
    pub const fn new(modulus: u64, remainder: u64) -> Option<Self> {
        if modulus == 0 || remainder >= modulus {
            None
        } else {
            Some(Self { modulus, remainder })
        }
    }

    /// True iff every integer satisfying `self` is divisible by `d` (`d > 0`).
    #[must_use]
    pub const fn implies_divisible_by(self, d: u64) -> bool {
        d > 0 && self.modulus.is_multiple_of(d) && self.remainder.is_multiple_of(d)
    }
}

/// Composable extension of [`IndexRefinement`] carrying an optional modular
/// congruence constraint (e.g. `n % 4 == 0` for Base64 decoding).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ModularIndexRefinement {
    pub base: IndexRefinement,
    pub modular: Option<ModularConstraint>,
}

impl ModularIndexRefinement {
    #[must_use]
    pub const fn from_base(base: IndexRefinement) -> Self {
        Self {
            base,
            modular: None,
        }
    }

    #[must_use]
    pub fn is_divisible_by(&self, d: u64) -> bool {
        self.modular.is_some_and(|m| m.implies_divisible_by(d))
    }

    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        Self {
            base: self.base.join(&other.base),
            modular: if self.modular == other.modular {
                self.modular
            } else {
                None
            },
        }
    }

    #[must_use]
    pub fn subsumes(&self, required: &Self) -> bool {
        if !self.base.subsumes(&required.base) {
            return false;
        }
        match required.modular {
            None => true,
            Some(req) => self.modular.is_some_and(|mine| {
                mine.modulus.is_multiple_of(req.modulus)
                    && mine.remainder % req.modulus == req.remainder
            }),
        }
    }
}

/// Exact Base64 decoded byte length for a valid 4-aligned quantum count
/// (`n >= 4`, `n % 4 == 0`, padding `j <= 2`). Returns `None` fail-closed on
/// non-multiple-of-4 or over-padded inputs (`QCore.ArrayRefinement.patched_formula_exact`).
#[must_use]
pub const fn base64_decoded_len_exact(n: u64, j: u64) -> Option<u64> {
    if n < 4 || !n.is_multiple_of(4) || j > 2 {
        return None;
    }
    let blocks = n / 4;
    let raw = match blocks.checked_mul(3) {
        Some(v) => v,
        None => return None,
    };
    raw.checked_sub(j)
}

/// Fail-closed block-scaled output-buffer bounds check
/// (`QCore.ArrayRefinement.blockScaledSafe`), e.g. Base64 (`in_block = 4`,
/// `out_block = 3`, `pad_sub <= 2`) or hex (`in_block = 2`, `out_block = 1`,
/// `pad_sub = 0`):
/// - Returns `Unsafe` when `dst_extent` is `Const(cap)` and the proven minimum
///   decoded length strictly exceeds `cap`.
/// - Returns `Safe` only when `input_len` is proven divisible by `in_block`,
///   `input_len.lo >= in_block`, `pad_sub < out_block` (no unsigned underflow),
///   and either the runtime `dlen >= decoded_len` guard holds
///   (`dst_min_for_decoded`) or `dst_extent` is `Const(cap)` covering the proven
///   maximum decoded length.
/// - Otherwise returns `Unknown` (fail-closed).
#[must_use]
pub fn check_block_scaled_write(
    input_len: &ModularIndexRefinement,
    in_block: u64,
    out_block: u64,
    pad_sub: u64,
    dst_extent: &ArrayExtent,
    dst_min_for_decoded: bool,
) -> RefinementVerdict {
    if in_block == 0 || out_block == 0 || pad_sub >= out_block {
        return RefinementVerdict::Unknown;
    }
    if !input_len.is_divisible_by(in_block) {
        return RefinementVerdict::Unknown;
    }
    let Some(lo) = input_len.base.lo else {
        return RefinementVerdict::Unknown;
    };
    if lo < i128::from(in_block) {
        return RefinementVerdict::Unknown;
    }
    let min_blocks = (lo as u128) / u128::from(in_block);
    let min_decoded = min_blocks
        .saturating_mul(u128::from(out_block))
        .saturating_sub(u128::from(pad_sub));
    if let ArrayExtent::Const(cap) = dst_extent
        && min_decoded > u128::from(*cap)
    {
        return RefinementVerdict::Unsafe;
    }
    if dst_min_for_decoded {
        return RefinementVerdict::Safe;
    }
    if let (ArrayExtent::Const(cap), Some(hi)) = (dst_extent, input_len.base.hi)
        && hi >= lo
    {
        let max_blocks = (hi as u128) / u128::from(in_block);
        let max_decoded = max_blocks
            .saturating_mul(u128::from(out_block))
            .saturating_sub(u128::from(pad_sub));
        if max_decoded <= u128::from(*cap) {
            return RefinementVerdict::Safe;
        }
    }
    RefinementVerdict::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn const_extent_proves_safe_unsafe_and_unknown_fail_closed() {
        let ext = ArrayExtent::Const(32);
        assert_eq!(
            IndexRefinement::range(0, 31).check_bounds(&ext),
            RefinementVerdict::Safe
        );
        assert_eq!(
            IndexRefinement::range(0, 32).check_bounds(&ext),
            RefinementVerdict::Unknown
        );
        assert_eq!(
            IndexRefinement::range(-1, 31).check_bounds(&ext),
            RefinementVerdict::Unknown
        );
        assert_eq!(
            IndexRefinement::exact(32).check_bounds(&ext),
            RefinementVerdict::Unsafe
        );
        assert_eq!(
            IndexRefinement::exact(-1).check_bounds(&ext),
            RefinementVerdict::Unsafe
        );
    }

    #[test]
    fn clamp_and_branch_narrowing_discharge_snprintf_pattern() {
        let ext = ArrayExtent::Const(256);
        let raw = IndexRefinement::non_negative();
        assert_eq!(raw.check_bounds(&ext), RefinementVerdict::Unknown);
        let clamped = raw.clamp_upper(255);
        assert_eq!(clamped.check_bounds(&ext), RefinementVerdict::Safe);

        let guarded = IndexRefinement::top().narrow_ge(0).narrow_lt(256);
        assert_eq!(guarded.check_bounds(&ext), RefinementVerdict::Safe);
    }

    #[test]
    fn symbolic_extent_and_subtyping_behave_soundly() {
        let ext = ArrayExtent::symbolic("n", 4);
        let idx = IndexRefinement::less_than_symbolic("n");
        assert_eq!(idx.check_bounds(&ext), RefinementVerdict::Safe);

        let shifted = idx.narrow_lt_symbolic("n", 1).add_const(1);
        assert_eq!(shifted.check_bounds(&ext), RefinementVerdict::Safe);

        let too_far = idx.add_const(1);
        assert_eq!(too_far.check_bounds(&ext), RefinementVerdict::Unknown);

        assert!(IndexRefinement::range(0, 15).subsumes(&IndexRefinement::range(0, 31)));
        assert!(!IndexRefinement::range(0, 32).subsumes(&IndexRefinement::range(0, 31)));
    }

    #[test]
    fn modular_block_scaled_refinement_validates_patched_flb_base64_decode_and_refuses_unpatched() {
        // Patched flb_base64_decode: `n >= 4`, `n % 4 == 0`, `j <= 2`, and
        // `dlen >= decoded_len` guard passed -> Safe.
        let patched_n = IndexRefinement::non_negative()
            .narrow_ge(4)
            .with_modulus(4, 0);
        assert!(patched_n.is_divisible_by(4));
        assert_eq!(
            check_block_scaled_write(&patched_n, 4, 3, 2, &ArrayExtent::symbolic("dlen", 1), true),
            RefinementVerdict::Safe
        );

        // Unpatched flb_base64_decode: missing `n % 4 == 0` guard -> Unknown (fail-closed).
        let unpatched_n =
            ModularIndexRefinement::from_base(IndexRefinement::non_negative().narrow_ge(1));
        assert_eq!(
            check_block_scaled_write(
                &unpatched_n,
                4,
                3,
                0,
                &ArrayExtent::symbolic("dlen", 1),
                true
            ),
            RefinementVerdict::Unknown
        );

        // Over-padded (`j == 3 >= out_block`) -> Unknown (refuses potential underflow).
        assert_eq!(
            check_block_scaled_write(&patched_n, 4, 3, 3, &ArrayExtent::symbolic("dlen", 1), true),
            RefinementVerdict::Unknown
        );

        // Static buffer too small (`n >= 8`, `j = 0` => at least 6 bytes, `Const(5)`) -> Unsafe.
        let min8 = IndexRefinement::non_negative()
            .narrow_ge(8)
            .with_modulus(4, 0);
        assert_eq!(
            check_block_scaled_write(&min8, 4, 3, 0, &ArrayExtent::Const(5), false),
            RefinementVerdict::Unsafe
        );

        // Static buffer large enough (`n in [4, 16]`, `j = 0` => at most 12 bytes, `Const(12)`) -> Safe.
        let bounded = IndexRefinement::range(4, 16).with_modulus(4, 0);
        assert_eq!(
            check_block_scaled_write(&bounded, 4, 3, 0, &ArrayExtent::Const(12), false),
            RefinementVerdict::Safe
        );

        // Exact Base64 decoded length helper.
        assert_eq!(base64_decoded_len_exact(4, 0), Some(3));
        assert_eq!(base64_decoded_len_exact(4, 2), Some(1));
        assert_eq!(base64_decoded_len_exact(8, 1), Some(5));
        assert_eq!(base64_decoded_len_exact(5, 0), None);
        assert_eq!(base64_decoded_len_exact(2, 1), None);
        assert_eq!(base64_decoded_len_exact(4, 3), None);

        // Join drops disagreeing moduli; subsumption checks divisibility.
        let mod8 = IndexRefinement::range(8, 16).with_modulus(8, 0);
        let mod4 = IndexRefinement::range(4, 16).with_modulus(4, 0);
        assert!(mod8.subsumes(&mod4));
        assert!(!mod4.subsumes(&mod8));
        assert_eq!(mod8.join(&mod4).modular, None);
    }

    #[test]
    fn snprintf_return_and_reachability_gated_overrun_classification() {
        let raw_ret = IndexRefinement::snprintf_return();
        assert_eq!(raw_ret.lo, Some(i128::from(i32::MIN)));
        assert_eq!(raw_ret.hi, Some(i128::from(i32::MAX)));

        let nonneg_ret = raw_ret.narrow_ge(0);
        assert_eq!(
            nonneg_ret.check_bounds(&ArrayExtent::Const(256)),
            RefinementVerdict::Unknown
        );
        assert!(nonneg_ret.admits(300));

        // 1. Reachable without unproved guard and would-be length >= 256 -> Unsafe.
        let reachable_overrun = SnprintfOverrunPrecondition {
            reachable_without_unproved_guard: true,
            min_would_be_len: Some(300),
        };
        assert_eq!(
            nonneg_ret.classify_snprintf_write(256, &reachable_overrun),
            RefinementVerdict::Unsafe
        );

        // 2. Guarded (`ret < 256`) or clamped (`ret = 255`) -> Safe even with 300-byte payload.
        assert_eq!(
            nonneg_ret
                .narrow_lt(256)
                .classify_snprintf_write(256, &reachable_overrun),
            RefinementVerdict::Safe
        );
        assert_eq!(
            nonneg_ret
                .clamp_upper(255)
                .classify_snprintf_write(256, &reachable_overrun),
            RefinementVerdict::Safe
        );

        // 3. Behind unproved/nullable callback guard -> Unknown (fail-closed).
        let gated_by_cb = SnprintfOverrunPrecondition {
            reachable_without_unproved_guard: false,
            min_would_be_len: Some(300),
        };
        assert_eq!(
            nonneg_ret.classify_snprintf_write(256, &gated_by_cb),
            RefinementVerdict::Unknown
        );

        // 4. Unproved input length or short (< 256) payload -> Unknown (fail-closed).
        let unproved_len = SnprintfOverrunPrecondition {
            reachable_without_unproved_guard: true,
            min_would_be_len: None,
        };
        assert_eq!(
            nonneg_ret.classify_snprintf_write(256, &unproved_len),
            RefinementVerdict::Unknown
        );
        let short_len = SnprintfOverrunPrecondition {
            reachable_without_unproved_guard: true,
            min_would_be_len: Some(100),
        };
        assert_eq!(
            nonneg_ret.classify_snprintf_write(256, &short_len),
            RefinementVerdict::Unknown
        );
    }
}
