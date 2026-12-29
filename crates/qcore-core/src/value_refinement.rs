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

//! Decidable integer-overflow refinement type kernel (`QCore.ValueRefinement`).
//!
//! Pairs a target machine integer representation ([`IntDomain`]) with a
//! mathematical integer interval ([`ValueInterval`]) in [`ValueRefinementType`]
//! to prove absence of—or detect definite—arithmetic overflows, wraparound,
//! division-by-zero, invalid shifts, and narrowing truncation:
//! - [`OverflowVerdict::Safe`]: every mathematical value in the result interval
//!   is provably contained in `[domain.min_value(), domain.max_value()]`.
//! - [`OverflowVerdict::Unsafe`]: every mathematical value in a non-empty
//!   result interval provably violates the target domain (or hits exact zero
//!   division, signed `MIN / -1`, or out-of-width/negative shift).
//! - [`OverflowVerdict::Unknown`]: unbounded or partially overlapping interval
//!   (fail-closed; never optimistically promotes to `Safe`).
//!
//! Formal soundness is verified in `proof/QCore/ValueRefinement.lean`.

use crate::array_refinement::RefinementVerdict;

/// Fixed-width integer representation domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntDomain {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
}

impl IntDomain {
    #[must_use]
    pub const fn bit_width(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 => 32,
            Self::I64 | Self::U64 => 64,
        }
    }

    #[must_use]
    pub const fn is_signed(self) -> bool {
        matches!(self, Self::I8 | Self::I16 | Self::I32 | Self::I64)
    }

    #[must_use]
    pub const fn min_value(self) -> i128 {
        match self {
            Self::I8 => i8::MIN as i128,
            Self::I16 => i16::MIN as i128,
            Self::I32 => i32::MIN as i128,
            Self::I64 => i64::MIN as i128,
            Self::U8 | Self::U16 | Self::U32 | Self::U64 => 0,
        }
    }

    #[must_use]
    pub const fn max_value(self) -> i128 {
        match self {
            Self::I8 => i8::MAX as i128,
            Self::I16 => i16::MAX as i128,
            Self::I32 => i32::MAX as i128,
            Self::I64 => i64::MAX as i128,
            Self::U8 => u8::MAX as i128,
            Self::U16 => u16::MAX as i128,
            Self::U32 => u32::MAX as i128,
            Self::U64 => u64::MAX as i128,
        }
    }
}

/// Classification of a definite value-overflow or arithmetic hazard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OverflowKind {
    SignedOverflow,
    UnsignedWrap,
    NarrowingTruncation,
    DivisionByZero,
    InvalidShift,
}

/// Fail-closed overflow verdict (`Safe < Unknown < Unsafe`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverflowVerdict {
    Safe,
    Unknown,
    Unsafe(OverflowKind),
}

impl OverflowVerdict {
    #[must_use]
    pub const fn to_refinement_verdict(self) -> RefinementVerdict {
        match self {
            Self::Safe => RefinementVerdict::Safe,
            Self::Unknown => RefinementVerdict::Unknown,
            Self::Unsafe(_) => RefinementVerdict::Unsafe,
        }
    }

    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unsafe(k), _) => Self::Unsafe(k),
            (_, Self::Unsafe(k)) => Self::Unsafe(k),
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Safe, Self::Safe) => Self::Safe,
        }
    }
}

/// Mathematical integer interval `[lo, hi]` with optional open endpoints
/// (`None` represents `-∞` for `lo` and `+∞` for `hi`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueInterval {
    pub lo: Option<i128>,
    pub hi: Option<i128>,
}

impl ValueInterval {
    /// Unconstrained interval `(-∞, +∞)` (top of the lattice).
    #[must_use]
    pub const fn top() -> Self {
        Self { lo: None, hi: None }
    }

    /// Exact singleton `[k, k]`.
    #[must_use]
    pub const fn exact(k: i128) -> Self {
        Self {
            lo: Some(k),
            hi: Some(k),
        }
    }

    /// Closed interval `[lo, hi]`.
    #[must_use]
    pub const fn range(lo: i128, hi: i128) -> Self {
        Self {
            lo: Some(lo),
            hi: Some(hi),
        }
    }

    /// Full representable range of `domain`.
    #[must_use]
    pub const fn of_domain(domain: IntDomain) -> Self {
        Self::range(domain.min_value(), domain.max_value())
    }

    /// Whether the interval is empty (`lo > hi`).
    #[must_use]
    pub const fn is_empty(self) -> bool {
        matches!((self.lo, self.hi), (Some(l), Some(h)) if l > h)
    }

    /// Whether `x` lies in `[lo, hi]`.
    #[must_use]
    pub const fn contains(self, x: i128) -> bool {
        let ge_lo = match self.lo {
            Some(l) => x >= l,
            None => true,
        };
        let le_hi = match self.hi {
            Some(h) => x <= h,
            None => true,
        };
        ge_lo && le_hi
    }

    /// Sound CFG join (convex hull / over-approximation).
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        let lo = match (self.lo, other.lo) {
            (Some(a), Some(b)) => Some(if a < b { a } else { b }),
            _ => None,
        };
        let hi = match (self.hi, other.hi) {
            (Some(a), Some(b)) => Some(if a > b { a } else { b }),
            _ => None,
        };
        Self { lo, hi }
    }

    /// Sound branch-guard narrowing (intersection).
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        let lo = match (self.lo, other.lo) {
            (Some(a), Some(b)) => Some(if a > b { a } else { b }),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        let hi = match (self.hi, other.hi) {
            (Some(a), Some(b)) => Some(if a < b { a } else { b }),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        Self { lo, hi }
    }

    /// Exact mathematical addition `[a.lo + b.lo, a.hi + b.hi]` (falls back to
    /// open bound if `i128` itself would saturate, preserving soundness).
    #[must_use]
    pub const fn add(self, other: Self) -> Self {
        let lo = match (self.lo, other.lo) {
            (Some(a), Some(b)) => a.checked_add(b),
            _ => None,
        };
        let hi = match (self.hi, other.hi) {
            (Some(a), Some(b)) => a.checked_add(b),
            _ => None,
        };
        Self { lo, hi }
    }

    /// Exact mathematical subtraction `[a.lo - b.hi, a.hi - b.lo]`.
    #[must_use]
    pub const fn sub(self, other: Self) -> Self {
        let lo = match (self.lo, other.hi) {
            (Some(a), Some(b)) => a.checked_sub(b),
            _ => None,
        };
        let hi = match (self.hi, other.lo) {
            (Some(a), Some(b)) => a.checked_sub(b),
            _ => None,
        };
        Self { lo, hi }
    }

    /// Exact mathematical negation `[-hi, -lo]`.
    #[must_use]
    pub const fn neg(self) -> Self {
        let lo = match self.hi {
            Some(h) => h.checked_neg(),
            None => None,
        };
        let hi = match self.lo {
            Some(l) => l.checked_neg(),
            None => None,
        };
        Self { lo, hi }
    }

    /// Exact mathematical multiplication over the 4 corner products.
    #[allow(clippy::should_implement_trait)]
    #[must_use]
    pub fn mul(self, other: Self) -> Self {
        let (Some(a_lo), Some(a_hi), Some(b_lo), Some(b_hi)) =
            (self.lo, self.hi, other.lo, other.hi)
        else {
            return Self::top();
        };
        let products = [
            a_lo.checked_mul(b_lo),
            a_lo.checked_mul(b_hi),
            a_hi.checked_mul(b_lo),
            a_hi.checked_mul(b_hi),
        ];
        let mut lo = i128::MAX;
        let mut hi = i128::MIN;
        for prod in products {
            let Some(p) = prod else {
                return Self::top();
            };
            if p < lo {
                lo = p;
            }
            if p > hi {
                hi = p;
            }
        }
        Self::range(lo, hi)
    }
}

/// Fundamental refinement type `{ v : domain | v ∈ interval }` from which
/// derived refinement types (such as [`ValueRefinementType`] and index
/// refinements) inherit their representation domain, interval bounds,
/// branch-guard narrowing, and CFG join semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseRefinementType {
    pub domain: IntDomain,
    pub interval: ValueInterval,
}

impl BaseRefinementType {
    /// Unrefined value of `domain` (full representable range `[min, max]`).
    #[must_use]
    pub const fn of_domain(domain: IntDomain) -> Self {
        Self {
            domain,
            interval: ValueInterval::of_domain(domain),
        }
    }

    /// Exact constant `k` typed at `domain`.
    #[must_use]
    pub const fn exact(domain: IntDomain, k: i128) -> Self {
        Self {
            domain,
            interval: ValueInterval::exact(k),
        }
    }

    /// Bounded range `[lo, hi]` typed at `domain`.
    #[must_use]
    pub const fn range(domain: IntDomain, lo: i128, hi: i128) -> Self {
        Self {
            domain,
            interval: ValueInterval::range(lo, hi),
        }
    }

    /// Narrow this base refinement with a branch guard interval.
    #[must_use]
    pub const fn narrow(self, guard: ValueInterval) -> Self {
        Self {
            domain: self.domain,
            interval: self.interval.meet(guard),
        }
    }

    /// Sound CFG join of two base refinements over the same domain (returns
    /// `None` if domains differ, failing closed).
    #[must_use]
    pub const fn join(self, other: Self) -> Option<Self> {
        if self.domain.bit_width() == other.domain.bit_width()
            && self.domain.is_signed() == other.domain.is_signed()
        {
            Some(Self {
                domain: self.domain,
                interval: self.interval.join(other.interval),
            })
        } else {
            None
        }
    }

    /// Project this base refinement into an `array_refinement::IndexRefinement`.
    #[must_use]
    pub const fn to_index_refinement(self) -> crate::array_refinement::IndexRefinement {
        crate::array_refinement::IndexRefinement {
            lo: self.interval.lo,
            hi: self.interval.hi,
            symbolic_lt: Vec::new(),
        }
    }
}

/// Canonical alias for the fundamental refinement base type [`BaseRefinementType`].
pub type RefinementBase = BaseRefinementType;

/// Kind tag identifying a derived Quirin refinement type across both
/// numeric/concurrency analyses and custody/type-system properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuirinRefinementKind {
    ArrayIndex,
    ValueOverflow,
    EventConcurrency,
    Custody,
    Nullability,
    ViewQualifier,
    RelationalOctagon,
}

/// Trait implemented by derived refinement types built over [`RefinementBase`]
/// ([`BaseRefinementType`]).
pub trait DerivedRefinementType: Sized {
    fn base(&self) -> &RefinementBase;
    fn from_base(base: RefinementBase) -> Self;

    fn domain(&self) -> IntDomain {
        self.base().domain
    }

    fn interval(&self) -> ValueInterval {
        self.base().interval
    }

    fn narrow_derived(&self, guard: ValueInterval) -> Self {
        Self::from_base(self.base().narrow(guard))
    }

    fn join_derived(&self, other: &Self) -> Option<Self> {
        self.base().join(*other.base()).map(Self::from_base)
    }
}

/// Core Quirin trait implemented by every derived refinement type
/// (`ArrayIndexRefinementType`, `ValueRefinementType`,
/// `EventConcurrencyRefinementType`).
///
/// Unifies kind identification, fail-closed refinement verdict projection, and
/// deduplicated C11 prelude registration into [`crate::c_header_emit::CUnitBuilder`].
pub trait QuirinRefinement: DerivedRefinementType {
    /// Semantic refinement family of this derived type.
    fn refinement_kind(&self) -> QuirinRefinementKind;

    /// Fail-closed verdict (`Safe < Unknown < Unsafe`) for this refinement state.
    fn refinement_verdict(&self) -> crate::array_refinement::RefinementVerdict;

    /// Register this refinement family's required C11 headers and runtime
    /// prelude into `builder` (deduplicated via `CUnitBuilder`).
    fn register_c_prelude(
        &self,
        builder: &mut crate::c_header_emit::CUnitBuilder,
    ) -> Result<(), crate::c_header_emit::ComposeError>;
}

/// Derived refinement type `{ v : domain | v ∈ interval }` specialized for
/// integer overflow verification (`QCore.ValueRefinement`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueRefinementType {
    pub base: RefinementBase,
}

impl DerivedRefinementType for ValueRefinementType {
    fn base(&self) -> &RefinementBase {
        &self.base
    }

    fn from_base(base: RefinementBase) -> Self {
        Self { base }
    }
}

impl QuirinRefinement for ValueRefinementType {
    fn refinement_kind(&self) -> QuirinRefinementKind {
        QuirinRefinementKind::ValueOverflow
    }

    fn refinement_verdict(&self) -> crate::array_refinement::RefinementVerdict {
        Self::check_interval(
            self.base.domain,
            self.base.interval,
            OverflowKind::NarrowingTruncation,
        )
        .to_refinement_verdict()
    }

    fn register_c_prelude(
        &self,
        builder: &mut crate::c_header_emit::CUnitBuilder,
    ) -> Result<(), crate::c_header_emit::ComposeError> {
        builder.include_all([
            crate::c_header_emit::CHeader::StdInt,
            crate::c_header_emit::CHeader::StdLib,
        ]);
        builder.add_prelude(
            "qcore.value_refinement.v1",
            crate::value_refinement_c_emit::VALUE_REFINEMENT_PRELUDE_BODY,
        )?;
        Ok(())
    }
}

impl ValueRefinementType {
    /// Unrefined value of `domain` (full representable range `[min, max]`).
    #[must_use]
    pub const fn of_domain(domain: IntDomain) -> Self {
        Self {
            base: BaseRefinementType::of_domain(domain),
        }
    }

    /// Exact constant `k` typed at `domain`.
    #[must_use]
    pub const fn exact(domain: IntDomain, k: i128) -> Self {
        Self {
            base: BaseRefinementType::exact(domain, k),
        }
    }

    /// Bounded range `[lo, hi]` typed at `domain`.
    #[must_use]
    pub const fn range(domain: IntDomain, lo: i128, hi: i128) -> Self {
        Self {
            base: BaseRefinementType::range(domain, lo, hi),
        }
    }

    /// Narrow this refinement with a branch guard interval (`x <= C`, `x >= C`, etc.).
    #[must_use]
    pub const fn narrow(self, guard: ValueInterval) -> Self {
        Self {
            base: self.base.narrow(guard),
        }
    }

    /// Check whether a mathematical result interval `iv` fits inside `target`
    /// without overflow (`QCore.ValueRefinement.checkRange`).
    #[must_use]
    pub const fn check_interval(
        target: IntDomain,
        iv: ValueInterval,
        violation_kind: OverflowKind,
    ) -> OverflowVerdict {
        if iv.is_empty() {
            return OverflowVerdict::Unknown;
        }
        let min = target.min_value();
        let max = target.max_value();
        if let (Some(lo), Some(hi)) = (iv.lo, iv.hi)
            && lo >= min
            && hi <= max
        {
            return OverflowVerdict::Safe;
        }
        if let Some(hi) = iv.hi
            && hi < min
        {
            return OverflowVerdict::Unsafe(violation_kind);
        }
        if let Some(lo) = iv.lo
            && lo > max
        {
            return OverflowVerdict::Unsafe(violation_kind);
        }
        OverflowVerdict::Unknown
    }

    /// Check `lhs + rhs` at `target` domain.
    #[must_use]
    pub const fn check_add(
        lhs: ValueInterval,
        rhs: ValueInterval,
        target: IntDomain,
    ) -> (OverflowVerdict, Self) {
        let sum = lhs.add(rhs);
        let kind = if target.is_signed() {
            OverflowKind::SignedOverflow
        } else {
            OverflowKind::UnsignedWrap
        };
        let verdict = Self::check_interval(target, sum, kind);
        let result = match verdict {
            OverflowVerdict::Safe => Self {
                base: BaseRefinementType {
                    domain: target,
                    interval: sum,
                },
            },
            _ => Self::of_domain(target),
        };
        (verdict, result)
    }

    /// Check `lhs - rhs` at `target` domain.
    #[must_use]
    pub const fn check_sub(
        lhs: ValueInterval,
        rhs: ValueInterval,
        target: IntDomain,
    ) -> (OverflowVerdict, Self) {
        let diff = lhs.sub(rhs);
        let kind = if target.is_signed() {
            OverflowKind::SignedOverflow
        } else {
            OverflowKind::UnsignedWrap
        };
        let verdict = Self::check_interval(target, diff, kind);
        let result = match verdict {
            OverflowVerdict::Safe => Self {
                base: BaseRefinementType {
                    domain: target,
                    interval: diff,
                },
            },
            _ => Self::of_domain(target),
        };
        (verdict, result)
    }

    /// Check `lhs * rhs` at `target` domain.
    #[must_use]
    pub fn check_mul(
        lhs: ValueInterval,
        rhs: ValueInterval,
        target: IntDomain,
    ) -> (OverflowVerdict, Self) {
        let prod = lhs.mul(rhs);
        let kind = if target.is_signed() {
            OverflowKind::SignedOverflow
        } else {
            OverflowKind::UnsignedWrap
        };
        let verdict = Self::check_interval(target, prod, kind);
        let result = match verdict {
            OverflowVerdict::Safe => Self {
                base: BaseRefinementType {
                    domain: target,
                    interval: prod,
                },
            },
            _ => Self::of_domain(target),
        };
        (verdict, result)
    }

    /// Check `lhs / rhs` at `target` domain (checks division by zero and signed
    /// `MIN / -1` overflow).
    #[must_use]
    pub const fn check_div(
        lhs: ValueInterval,
        rhs: ValueInterval,
        target: IntDomain,
    ) -> OverflowVerdict {
        if rhs.is_empty() || lhs.is_empty() {
            return OverflowVerdict::Unknown;
        }
        if matches!((rhs.lo, rhs.hi), (Some(0), Some(0))) {
            return OverflowVerdict::Unsafe(OverflowKind::DivisionByZero);
        }
        if rhs.contains(0) {
            return OverflowVerdict::Unknown;
        }
        if target.is_signed() {
            let min = target.min_value();
            let exact_min = matches!((lhs.lo, lhs.hi), (Some(l), Some(h)) if l == min && h == min);
            let exact_neg1 = matches!((rhs.lo, rhs.hi), (Some(-1), Some(-1)));
            if exact_min && exact_neg1 {
                return OverflowVerdict::Unsafe(OverflowKind::SignedOverflow);
            }
            if lhs.contains(min) && rhs.contains(-1) {
                return OverflowVerdict::Unknown;
            }
        }
        OverflowVerdict::Safe
    }

    /// Check `lhs << shift` at `target` domain (checks `0 <= shift < width`,
    /// non-negative signed `lhs`, and shifted value containment).
    #[must_use]
    pub fn check_shl(
        lhs: ValueInterval,
        shift: ValueInterval,
        target: IntDomain,
    ) -> OverflowVerdict {
        if lhs.is_empty() || shift.is_empty() {
            return OverflowVerdict::Unknown;
        }
        let width = target.bit_width() as i128;
        if let Some(sh_hi) = shift.hi
            && sh_hi < 0
        {
            return OverflowVerdict::Unsafe(OverflowKind::InvalidShift);
        }
        if let Some(sh_lo) = shift.lo
            && sh_lo >= width
        {
            return OverflowVerdict::Unsafe(OverflowKind::InvalidShift);
        }
        let (Some(sh_lo), Some(sh_hi)) = (shift.lo, shift.hi) else {
            return OverflowVerdict::Unknown;
        };
        if sh_lo < 0 || sh_hi >= width {
            return OverflowVerdict::Unknown;
        }
        if target.is_signed() {
            if let Some(l_hi) = lhs.hi
                && l_hi < 0
            {
                return OverflowVerdict::Unsafe(OverflowKind::SignedOverflow);
            }
            if lhs.lo.is_none_or(|l| l < 0) {
                return OverflowVerdict::Unknown;
            }
        }
        let scale_lo = 1i128 << (sh_lo as u32);
        let scale_hi = 1i128 << (sh_hi as u32);
        let shifted = lhs.mul(ValueInterval::range(scale_lo, scale_hi));
        let kind = if target.is_signed() {
            OverflowKind::SignedOverflow
        } else {
            OverflowKind::UnsignedWrap
        };
        Self::check_interval(target, shifted, kind)
    }

    /// Check a cast / narrowing conversion into `target` domain.
    #[must_use]
    pub const fn check_cast(self, target: IntDomain) -> (OverflowVerdict, Self) {
        let verdict = Self::check_interval(
            target,
            self.base.interval,
            OverflowKind::NarrowingTruncation,
        );
        let result = match verdict {
            OverflowVerdict::Safe => Self {
                base: BaseRefinementType {
                    domain: target,
                    interval: self.base.interval,
                },
            },
            _ => Self::of_domain(target),
        };
        (verdict, result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_addition_and_subtraction_prove_safe_and_catch_overflow() {
        let a = ValueInterval::range(0, 100);
        let b = ValueInterval::range(0, 155);
        let (v, res) = ValueRefinementType::check_add(a, b, IntDomain::U8);
        assert_eq!(v, OverflowVerdict::Safe);
        assert_eq!(res.interval(), ValueInterval::range(0, 255));

        // Definite overflow: [200, 255] + [100, 150] = [300, 405] > 255.
        let (v, _) = ValueRefinementType::check_add(
            ValueInterval::range(200, 255),
            ValueInterval::range(100, 150),
            IntDomain::U8,
        );
        assert_eq!(v, OverflowVerdict::Unsafe(OverflowKind::UnsignedWrap));

        // Partial overlap: [0, 200] + [0, 100] = [0, 300] -> Unknown (fail-closed).
        let (v, _) = ValueRefinementType::check_add(
            ValueInterval::range(0, 200),
            ValueInterval::range(0, 100),
            IntDomain::U8,
        );
        assert_eq!(v, OverflowVerdict::Unknown);

        // Signed underflow: [I32::MIN, I32::MIN] - [1, 1] -> Unsafe(SignedOverflow).
        let (v, _) = ValueRefinementType::check_sub(
            ValueInterval::exact(i32::MIN as i128),
            ValueInterval::exact(1),
            IntDomain::I32,
        );
        assert_eq!(v, OverflowVerdict::Unsafe(OverflowKind::SignedOverflow));
    }

    #[test]
    fn multiplication_division_shift_and_cast_overflow_checks() {
        // Safe multiplication: [-10, 10] * [-12, 12] = [-120, 120] fits in I8 [-128, 127].
        let (v, res) = ValueRefinementType::check_mul(
            ValueInterval::range(-10, 10),
            ValueInterval::range(-12, 12),
            IntDomain::I8,
        );
        assert_eq!(v, OverflowVerdict::Safe);
        assert_eq!(res.interval(), ValueInterval::range(-120, 120));

        // Division by zero & INT_MIN / -1.
        assert_eq!(
            ValueRefinementType::check_div(
                ValueInterval::range(1, 10),
                ValueInterval::exact(0),
                IntDomain::I32
            ),
            OverflowVerdict::Unsafe(OverflowKind::DivisionByZero)
        );
        assert_eq!(
            ValueRefinementType::check_div(
                ValueInterval::exact(i32::MIN as i128),
                ValueInterval::exact(-1),
                IntDomain::I32
            ),
            OverflowVerdict::Unsafe(OverflowKind::SignedOverflow)
        );
        assert_eq!(
            ValueRefinementType::check_div(
                ValueInterval::range(-100, 100),
                ValueInterval::range(1, 10),
                IntDomain::I32
            ),
            OverflowVerdict::Safe
        );

        // Shifts: out-of-width shift is Unsafe; bounded positive shift is Safe.
        assert_eq!(
            ValueRefinementType::check_shl(
                ValueInterval::range(0, 15),
                ValueInterval::exact(4),
                IntDomain::U8
            ),
            OverflowVerdict::Safe
        );
        assert_eq!(
            ValueRefinementType::check_shl(
                ValueInterval::range(0, 15),
                ValueInterval::exact(8),
                IntDomain::U8
            ),
            OverflowVerdict::Unsafe(OverflowKind::InvalidShift)
        );

        // Narrowing cast: [0, 255] i32 -> u8 is Safe; [300, 400] i32 -> u8 is Unsafe.
        let narrowed_ok = ValueRefinementType::range(IntDomain::I32, 0, 255);
        assert_eq!(
            narrowed_ok.check_cast(IntDomain::U8).0,
            OverflowVerdict::Safe
        );
        let narrowed_bad = ValueRefinementType::range(IntDomain::I32, 300, 400);
        assert_eq!(
            narrowed_bad.check_cast(IntDomain::U8).0,
            OverflowVerdict::Unsafe(OverflowKind::NarrowingTruncation)
        );
    }

    #[test]
    fn base_and_derived_refinement_types_join_narrow_and_bridge_to_index() {
        let a = ValueRefinementType::range(IntDomain::I32, 0, 100);
        let b = ValueRefinementType::range(IntDomain::I32, 50, 200);
        let joined = a.join_derived(&b).expect("same-domain join");
        assert_eq!(joined.interval(), ValueInterval::range(0, 200));

        // Cross-domain join fails closed (None).
        let u = ValueRefinementType::range(IntDomain::U32, 0, 10);
        assert_eq!(a.join_derived(&u), None);

        let narrowed = ValueRefinementType::of_domain(IntDomain::I32)
            .narrow_derived(ValueInterval::range(0, 1000));
        let (v, _) = ValueRefinementType::check_add(
            narrowed.interval(),
            ValueInterval::exact(500),
            IntDomain::I32,
        );
        assert_eq!(v, OverflowVerdict::Safe);

        // Bridge BaseRefinementType -> IndexRefinement.
        let idx = narrowed.base().to_index_refinement();
        assert_eq!(idx.lo, Some(0));
        assert_eq!(idx.hi, Some(1000));
    }
}
