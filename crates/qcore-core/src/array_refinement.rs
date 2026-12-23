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

/// Refinement predicate on an integer index variable:
/// `lo <= v <= hi` intersected with all `v + margin < len(extent)`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct IndexRefinement {
    pub lo: Option<i128>,
    pub hi: Option<i128>,
    pub symbolic_lt: Vec<SymbolicUpperBound>,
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
}
