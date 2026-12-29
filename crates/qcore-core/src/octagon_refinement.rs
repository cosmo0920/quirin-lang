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

//! Z3-free, pure-Rust, polynomial-time relational difference-bound / octagon
//! refinement domain (`QCore.OctagonRefinement`).
//!
//! Represents finite sets of octagonal constraints over integer variables:
//! - Unary intervals: `lo <= x <= hi`
//! - Difference bounds: `x - y <= c`
//! - Sum upper/lower bounds: `x + y <= c` and `x + y >= c`
//! - Exact 3-variable sum relations: `remaining + written == total`
//!   (from `remaining == total - written`) projected into the octagon
//!
//! Internally encodes octagonal constraints over signed variables (`+x`, `-x`)
//! in a Difference Bound Matrix (DBM) and computes strong integer closure in
//! `O(n^3)` time via Floyd-Warshall transitive closure, Euclidean integer
//! tightening (`2x <= c => x <= floor(c / 2)`), and Miné strengthening.
//!
//! Every entailment query is strictly fail-closed (`Safe < Unknown < Unsafe`):
//! unconstrained or infeasible states never optimistically promote to `Safe`.
//!
//! Formal Lean 4 parity: `proof/QCore/OctagonRefinement.lean`.

use std::collections::{BTreeMap, BTreeSet};

use crate::array_refinement::RefinementVerdict;
use crate::c_header_emit::{CHeader, CUnitBuilder, ComposeError};
use crate::value_refinement::{
    DerivedRefinementType, IntDomain, OverflowKind, QuirinRefinement, QuirinRefinementKind,
    RefinementBase, ValueInterval, ValueRefinementType,
};

/// Default focal variable name when constructed from [`RefinementBase`] alone.
pub const DEFAULT_FOCAL_VAR: &str = "_v";

/// Named C11 prelude ID for octagon relational witness emission.
pub const OCTAGON_REFINEMENT_PRELUDE_ID: &str = "qcore.octagon_refinement.v1";

/// Header-free C11 runtime prelude for octagon relational refinement witnesses.
pub const OCTAGON_REFINEMENT_PRELUDE_BODY: &str = r#"static inline void qcore_octagon_witness_diff_le(int64_t a, int64_t b, int64_t bound) {
    if ((bound >= 0 && b <= INT64_MAX - bound && a > b + bound) ||
        (bound < 0 && (b < INT64_MIN - bound || a > b + bound))) {
        abort();
    }
}
static inline void qcore_octagon_witness_sum_le(uint64_t a, uint64_t b, uint64_t cap) {
    if (a > cap || b > cap - a) {
        abort();
    }
}
"#;

/// Signed variable vertex (`+v` or `-v`) in the octagonal DBM.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum SignedVar {
    Pos(String),
    Neg(String),
}

impl SignedVar {
    fn var(&self) -> &str {
        match self {
            Self::Pos(v) | Self::Neg(v) => v,
        }
    }
}

/// Exact 3-variable linear sum equation `lhs_a + lhs_b == rhs`
/// (equivalently `lhs_a == rhs - lhs_b`), canonicalized with `lhs_a <= lhs_b`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LinearSumEq {
    pub lhs_a: String,
    pub lhs_b: String,
    pub rhs: String,
}

impl LinearSumEq {
    #[must_use]
    pub fn new(a: impl Into<String>, b: impl Into<String>, rhs: impl Into<String>) -> Self {
        let a = a.into();
        let b = b.into();
        if a <= b {
            Self {
                lhs_a: a,
                lhs_b: b,
                rhs: rhs.into(),
            }
        } else {
            Self {
                lhs_a: b,
                lhs_b: a,
                rhs: rhs.into(),
            }
        }
    }
}

/// Relational difference-bound / octagon refinement type derived from
/// [`RefinementBase`] implementing [`DerivedRefinementType`] and
/// [`QuirinRefinement`].
///
/// Embeds `base: RefinementBase` for the focal variable's unary interval and
/// tracks relational constraints `x - y <= c`, `x + y <= c`, `x + y >= c`,
/// unary intervals `lo <= x <= hi`, and optional linear sum equations
/// `remaining + written == total`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OctagonRefinementType {
    /// Focal variable's base integer domain and unary interval.
    pub base: RefinementBase,
    /// Name of the focal variable synchronized with `self.base.interval`.
    pub focal_var: String,
    /// Signed-variable difference bounds: `(u, v) -> c` encodes `u - v <= c`.
    bounds: BTreeMap<(SignedVar, SignedVar), i128>,
    /// Set of tracked variable names.
    vars: BTreeSet<String>,
    /// Exact 3-variable sum equations `lhs_a + lhs_b == rhs`.
    sum_equations: BTreeSet<LinearSumEq>,
    /// True when closure has detected a negative cycle or empty interval.
    infeasible: bool,
    /// True when `bounds` is strongly closed with respect to current constraints.
    closed: bool,
}

impl OctagonRefinementType {
    /// Create a new octagon refinement anchored on `focal_var` with `base`.
    #[must_use]
    pub fn new(focal_var: impl Into<String>, base: RefinementBase) -> Self {
        let focal_var = focal_var.into();
        let mut oct = Self {
            base,
            focal_var: focal_var.clone(),
            bounds: BTreeMap::new(),
            vars: BTreeSet::new(),
            sum_equations: BTreeSet::new(),
            infeasible: false,
            closed: true,
        };
        oct.vars.insert(focal_var.clone());
        oct.assume_interval(&focal_var, base.interval);
        oct
    }

    /// Create an unconstrained (top) octagon refinement over `domain`.
    #[must_use]
    pub fn unconstrained(focal_var: impl Into<String>, domain: IntDomain) -> Self {
        Self::new(
            focal_var,
            RefinementBase {
                domain,
                interval: ValueInterval::top(),
            },
        )
    }

    fn add_raw_bound(&mut self, u: SignedVar, v: SignedVar, c: i128) {
        self.vars.insert(u.var().to_owned());
        self.vars.insert(v.var().to_owned());
        if u == v {
            if c < 0 {
                self.infeasible = true;
                self.closed = true;
            }
            return;
        }
        match self.bounds.get_mut(&(u.clone(), v.clone())) {
            Some(cur) => {
                if c < *cur {
                    *cur = c;
                    self.closed = false;
                }
            }
            None => {
                self.bounds.insert((u, v), c);
                self.closed = false;
            }
        }
    }

    /// Assume unary upper bound `var <= hi`.
    pub fn assume_le(&mut self, var: &str, hi: i128) {
        self.vars.insert(var.to_owned());
        if let Some(two_hi) = hi.checked_mul(2) {
            self.add_raw_bound(
                SignedVar::Pos(var.to_owned()),
                SignedVar::Neg(var.to_owned()),
                two_hi,
            );
        }
    }

    /// Assume unary lower bound `var >= lo`.
    pub fn assume_ge(&mut self, var: &str, lo: i128) {
        self.vars.insert(var.to_owned());
        if let Some(neg_two_lo) = lo.checked_mul(-2) {
            self.add_raw_bound(
                SignedVar::Neg(var.to_owned()),
                SignedVar::Pos(var.to_owned()),
                neg_two_lo,
            );
        }
    }

    /// Assume unary interval `iv` on `var`.
    pub fn assume_interval(&mut self, var: &str, iv: ValueInterval) {
        self.vars.insert(var.to_owned());
        if iv.is_empty() {
            self.infeasible = true;
            self.closed = true;
            return;
        }
        if let Some(lo) = iv.lo {
            self.assume_ge(var, lo);
        }
        if let Some(hi) = iv.hi {
            self.assume_le(var, hi);
        }
    }

    /// Assume closed unary range `lo <= var <= hi`.
    pub fn assume_range(&mut self, var: &str, lo: i128, hi: i128) {
        self.assume_interval(var, ValueInterval::range(lo, hi));
    }

    /// Assume exact constant value `var == k`.
    pub fn assume_exact(&mut self, var: &str, k: i128) {
        self.assume_interval(var, ValueInterval::exact(k));
    }

    /// Assume difference bound `var_a - var_b <= c` (branch guard narrowing).
    pub fn assume_diff_le(&mut self, var_a: &str, var_b: &str, c: i128) {
        self.add_raw_bound(
            SignedVar::Pos(var_a.to_owned()),
            SignedVar::Pos(var_b.to_owned()),
            c,
        );
        self.add_raw_bound(
            SignedVar::Neg(var_b.to_owned()),
            SignedVar::Neg(var_a.to_owned()),
            c,
        );
    }

    /// Assume strict difference bound `var_a - var_b < c` (`var_a - var_b <= c - 1`).
    pub fn assume_diff_lt(&mut self, var_a: &str, var_b: &str, c: i128) {
        if let Some(cm1) = c.checked_sub(1) {
            self.assume_diff_le(var_a, var_b, cm1);
        }
    }

    /// Assume exact difference equality `var_a - var_b == c`.
    pub fn assume_eq_diff(&mut self, var_a: &str, var_b: &str, c: i128) {
        self.assume_diff_le(var_a, var_b, c);
        if let Some(neg_c) = c.checked_neg() {
            self.assume_diff_le(var_b, var_a, neg_c);
        }
    }

    /// Assume sum upper bound `var_a + var_b <= c`.
    pub fn assume_sum_le(&mut self, var_a: &str, var_b: &str, c: i128) {
        self.add_raw_bound(
            SignedVar::Pos(var_a.to_owned()),
            SignedVar::Neg(var_b.to_owned()),
            c,
        );
        self.add_raw_bound(
            SignedVar::Pos(var_b.to_owned()),
            SignedVar::Neg(var_a.to_owned()),
            c,
        );
    }

    /// Assume sum lower bound `var_a + var_b >= c` (`-var_a - var_b <= -c`).
    pub fn assume_sum_ge(&mut self, var_a: &str, var_b: &str, c: i128) {
        if let Some(neg_c) = c.checked_neg() {
            self.add_raw_bound(
                SignedVar::Neg(var_a.to_owned()),
                SignedVar::Pos(var_b.to_owned()),
                neg_c,
            );
            self.add_raw_bound(
                SignedVar::Neg(var_b.to_owned()),
                SignedVar::Pos(var_a.to_owned()),
                neg_c,
            );
        }
    }

    /// Assume exact 3-variable subtraction identity `diff == total - subtrahend`
    /// (equivalently `diff + subtrahend == total`, e.g. `remaining == total - written`).
    pub fn assume_var_eq_sub(&mut self, diff: &str, total: &str, subtrahend: &str) {
        self.vars.insert(diff.to_owned());
        self.vars.insert(total.to_owned());
        self.vars.insert(subtrahend.to_owned());
        let eq = LinearSumEq::new(diff, subtrahend, total);
        if self.sum_equations.insert(eq) {
            self.closed = false;
        }
    }

    /// Project tracked `lhs_a + lhs_b == rhs` equations into octagonal 2-variable
    /// constraints using currently known unary and difference bounds.
    /// Returns `true` if any new or tighter bound was added.
    fn propagate_sum_equations(&mut self) -> bool {
        if self.sum_equations.is_empty() || self.infeasible {
            return false;
        }
        let eqs: Vec<LinearSumEq> = self.sum_equations.iter().cloned().collect();
        let before = self.bounds.clone();
        let before_inf = self.infeasible;

        for eq in eqs {
            let a = eq.lhs_a.as_str();
            let b = eq.lhs_b.as_str();
            let t = eq.rhs.as_str();

            // Unary projections:
            // b in [b_lo, b_hi] => a - t = -b => a - t <= -b_lo, t - a <= b_hi
            let iv_b = self.raw_var_interval(b);
            if let Some(b_lo) = iv_b.lo
                && let Some(neg) = b_lo.checked_neg()
            {
                self.assume_diff_le(a, t, neg);
            }
            if let Some(b_hi) = iv_b.hi {
                self.assume_diff_le(t, a, b_hi);
            }

            // a in [a_lo, a_hi] => b - t = -a => b - t <= -a_lo, t - b <= a_hi
            let iv_a = self.raw_var_interval(a);
            if let Some(a_lo) = iv_a.lo
                && let Some(neg) = a_lo.checked_neg()
            {
                self.assume_diff_le(b, t, neg);
            }
            if let Some(a_hi) = iv_a.hi {
                self.assume_diff_le(t, b, a_hi);
            }

            // t in [t_lo, t_hi] => a + b = t => a + b <= t_hi, a + b >= t_lo
            let iv_t = self.raw_var_interval(t);
            if let Some(t_hi) = iv_t.hi {
                self.assume_sum_le(a, b, t_hi);
            }
            if let Some(t_lo) = iv_t.lo {
                self.assume_sum_ge(a, b, t_lo);
            }

            // Difference-to-unary projections:
            // b - t <= d => a = t - b >= -d
            if let Some(d) =
                self.raw_bound(SignedVar::Pos(b.to_owned()), SignedVar::Pos(t.to_owned()))
                && let Some(neg_d) = d.checked_neg()
            {
                self.assume_ge(a, neg_d);
            }
            // t - b <= d => a = t - b <= d
            if let Some(d) =
                self.raw_bound(SignedVar::Pos(t.to_owned()), SignedVar::Pos(b.to_owned()))
            {
                self.assume_le(a, d);
            }
            // a - t <= d => b = t - a >= -d
            if let Some(d) =
                self.raw_bound(SignedVar::Pos(a.to_owned()), SignedVar::Pos(t.to_owned()))
                && let Some(neg_d) = d.checked_neg()
            {
                self.assume_ge(b, neg_d);
            }
            // t - a <= d => b = t - a <= d
            if let Some(d) =
                self.raw_bound(SignedVar::Pos(t.to_owned()), SignedVar::Pos(a.to_owned()))
            {
                self.assume_le(b, d);
            }

            // Sum-to-unary projections:
            // a + b <= u => t <= u
            if let Some(u) =
                self.raw_bound(SignedVar::Pos(a.to_owned()), SignedVar::Neg(b.to_owned()))
            {
                self.assume_le(t, u);
            }
            // -a - b <= c (i.e. a + b >= -c) => t >= -c
            if let Some(c) =
                self.raw_bound(SignedVar::Neg(a.to_owned()), SignedVar::Pos(b.to_owned()))
                && let Some(neg_c) = c.checked_neg()
            {
                self.assume_ge(t, neg_c);
            }
        }

        self.infeasible != before_inf || self.bounds != before
    }

    fn raw_bound(&self, u: SignedVar, v: SignedVar) -> Option<i128> {
        if u == v {
            return Some(0);
        }
        self.bounds.get(&(u, v)).copied()
    }

    fn raw_var_interval(&self, var: &str) -> ValueInterval {
        let hi = self
            .bounds
            .get(&(
                SignedVar::Pos(var.to_owned()),
                SignedVar::Neg(var.to_owned()),
            ))
            .map(|c| c.div_euclid(2));
        let lo = self
            .bounds
            .get(&(
                SignedVar::Neg(var.to_owned()),
                SignedVar::Pos(var.to_owned()),
            ))
            .and_then(|c| c.div_euclid(2).checked_neg());
        ValueInterval { lo, hi }
    }

    /// Run polynomial-time Floyd-Warshall transitive closure, integer
    /// tightening, and octagonal strengthening. Detects infeasibility
    /// (negative cycles or contradictory unary intervals) and synchronizes
    /// `self.base.interval` with the focal variable.
    pub fn close(&mut self) {
        if self.infeasible || self.closed {
            return;
        }

        let max_rounds = if self.sum_equations.is_empty() { 1 } else { 4 };
        for round in 0..max_rounds {
            if round > 0 && !self.propagate_sum_equations() {
                break;
            } else if round == 0 && !self.sum_equations.is_empty() {
                let _ = self.propagate_sum_equations();
            }

            if self.infeasible {
                self.closed = true;
                return;
            }

            let var_list: Vec<String> = self.vars.iter().cloned().collect();
            let n = var_list.len();
            let dim = 2 * n;
            let mut idx_map: BTreeMap<&str, usize> = BTreeMap::new();
            for (i, v) in var_list.iter().enumerate() {
                idx_map.insert(v.as_str(), i);
            }

            let signed_idx = |sv: &SignedVar| -> Option<usize> {
                match sv {
                    SignedVar::Pos(v) => idx_map.get(v.as_str()).map(|&i| 2 * i),
                    SignedVar::Neg(v) => idx_map.get(v.as_str()).map(|&i| 2 * i + 1),
                }
            };

            let mut m: Vec<Vec<Option<i128>>> = vec![vec![None; dim]; dim];
            for (i, row) in m.iter_mut().enumerate() {
                row[i] = Some(0);
            }

            for ((u, v), &c) in &self.bounds {
                if let (Some(ui), Some(vi)) = (signed_idx(u), signed_idx(v)) {
                    relax(&mut m[ui][vi], c);
                    // Coherent mirror: (-v) - (-u) <= c
                    relax(&mut m[vi ^ 1][ui ^ 1], c);
                }
            }

            // Floyd-Warshall transitive closure: O((2n)^3)
            for k in 0..dim {
                let row_k = m[k].clone();
                for row_i in &mut m {
                    let Some(ik) = row_i[k] else {
                        continue;
                    };
                    for (cell, &kj_opt) in row_i.iter_mut().zip(&row_k) {
                        let Some(kj) = kj_opt else {
                            continue;
                        };
                        if let Some(cand) = ik.checked_add(kj) {
                            relax(cell, cand);
                        }
                    }
                }
            }

            // Check for negative cycles
            for (i, row) in m.iter().enumerate() {
                if row[i].is_some_and(|d| d < 0) {
                    self.infeasible = true;
                    self.closed = true;
                    return;
                }
            }

            // Integer tightening on unary bounds: 2u <= c => u <= floor(c / 2) => 2u <= 2 * floor(c / 2)
            for (i, row) in m.iter_mut().enumerate() {
                let bi = i ^ 1;
                if let Some(c) = row[bi] {
                    let half = c.div_euclid(2);
                    if let Some(even) = half.checked_mul(2) {
                        row[bi] = Some(even);
                    }
                }
            }

            // Check unary feasibility: lo <= hi <=> m[2v][2v+1] + m[2v+1][2v] >= 0
            for v in 0..n {
                if let (Some(hi2), Some(neg_lo2)) = (m[2 * v][2 * v + 1], m[2 * v + 1][2 * v])
                    && hi2.checked_add(neg_lo2).is_some_and(|s| s < 0)
                {
                    self.infeasible = true;
                    self.closed = true;
                    return;
                }
            }

            // Miné strengthening: m[i][j] = min(m[i][j], floor(m[i][bar(i)]/2) + floor(m[bar(j)][j]/2))
            let unary_halves: Vec<Option<i128>> = (0..dim)
                .map(|i| m[i][i ^ 1].map(|c| c.div_euclid(2)))
                .collect();
            for (i, row) in m.iter_mut().enumerate() {
                let Some(hi_i) = unary_halves[i] else {
                    continue;
                };
                for (j, cell) in row.iter_mut().enumerate() {
                    let Some(hi_bj) = unary_halves[j ^ 1] else {
                        continue;
                    };
                    if let Some(cand) = hi_i.checked_add(hi_bj) {
                        relax(cell, cand);
                    }
                }
            }

            // Final negative cycle check after strengthening
            for (i, row) in m.iter().enumerate() {
                if row[i].is_some_and(|d| d < 0) {
                    self.infeasible = true;
                    self.closed = true;
                    return;
                }
            }

            // Write back closed bounds
            let mut new_bounds = BTreeMap::new();
            for (i, row) in m.iter().enumerate() {
                let u = if i % 2 == 0 {
                    SignedVar::Pos(var_list[i / 2].clone())
                } else {
                    SignedVar::Neg(var_list[i / 2].clone())
                };
                for (j, &cell) in row.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    if let Some(c) = cell {
                        let v = if j % 2 == 0 {
                            SignedVar::Pos(var_list[j / 2].clone())
                        } else {
                            SignedVar::Neg(var_list[j / 2].clone())
                        };
                        new_bounds.insert((u.clone(), v), c);
                    }
                }
            }
            self.bounds = new_bounds;
        }

        // Synchronize focal variable interval into `self.base`
        let focal_iv = self.raw_var_interval(&self.focal_var);
        self.base.interval = self.base.interval.meet(focal_iv);
        if self.base.interval.is_empty() {
            self.infeasible = true;
        }
        self.closed = true;
    }

    fn closed_copy(&self) -> Self {
        let mut copy = self.clone();
        copy.close();
        copy
    }

    /// Returns `true` if the constraint set is unsatisfiable (empty / infeasible).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        if self.infeasible {
            return true;
        }
        if self.closed {
            return false;
        }
        self.closed_copy().infeasible
    }

    /// Tightest implied unary interval `[lo, hi]` for `var` after closure.
    #[must_use]
    pub fn var_interval(&self, var: &str) -> ValueInterval {
        let closed = self.closed_copy();
        if closed.infeasible {
            return ValueInterval::range(1, 0);
        }
        closed.raw_var_interval(var)
    }

    /// Tightest implied upper bound `c` for `var_a - var_b <= c`, if bounded.
    #[must_use]
    pub fn diff_bound(&self, var_a: &str, var_b: &str) -> Option<i128> {
        let closed = self.closed_copy();
        if closed.infeasible {
            return None;
        }
        closed.raw_bound(
            SignedVar::Pos(var_a.to_owned()),
            SignedVar::Pos(var_b.to_owned()),
        )
    }

    /// Tightest implied upper bound `c` for `var_a + var_b <= c`, if bounded.
    #[must_use]
    pub fn sum_upper_bound(&self, var_a: &str, var_b: &str) -> Option<i128> {
        let closed = self.closed_copy();
        if closed.infeasible {
            return None;
        }
        closed.raw_bound(
            SignedVar::Pos(var_a.to_owned()),
            SignedVar::Neg(var_b.to_owned()),
        )
    }

    /// Tightest implied lower bound `c` for `var_a + var_b >= c`, if bounded.
    #[must_use]
    pub fn sum_lower_bound(&self, var_a: &str, var_b: &str) -> Option<i128> {
        let closed = self.closed_copy();
        if closed.infeasible {
            return None;
        }
        closed
            .raw_bound(
                SignedVar::Neg(var_a.to_owned()),
                SignedVar::Pos(var_b.to_owned()),
            )
            .and_then(|c| c.checked_neg())
    }

    /// Decide whether the octagon entails `var_a - var_b <= c`:
    /// - `Safe`: every valuation satisfying the octagon satisfies `var_a - var_b <= c`.
    /// - `Unsafe`: every valuation satisfying the octagon violates `var_a - var_b <= c`.
    /// - `Unknown`: unconstrained, partially overlapping, or infeasible (fail-closed).
    #[must_use]
    pub fn entails_diff_le(&self, var_a: &str, var_b: &str, c: i128) -> RefinementVerdict {
        let closed = self.closed_copy();
        if closed.infeasible {
            return RefinementVerdict::Unknown;
        }
        if var_a == var_b {
            return if c >= 0 {
                RefinementVerdict::Safe
            } else {
                RefinementVerdict::Unsafe
            };
        }
        if let Some(ub) = closed.raw_bound(
            SignedVar::Pos(var_a.to_owned()),
            SignedVar::Pos(var_b.to_owned()),
        ) && ub <= c
        {
            return RefinementVerdict::Safe;
        }
        // Check definite violation: var_b - var_a <= neg_lb <=> var_a - var_b >= -neg_lb > c
        // <=> c + neg_lb < 0.
        if let Some(neg_lb) = closed.raw_bound(
            SignedVar::Pos(var_b.to_owned()),
            SignedVar::Pos(var_a.to_owned()),
        ) && c.checked_add(neg_lb).is_some_and(|s| s < 0)
        {
            return RefinementVerdict::Unsafe;
        }
        RefinementVerdict::Unknown
    }

    /// Decide whether the octagon entails `var_a + var_b <= c`.
    #[must_use]
    pub fn entails_sum_le(&self, var_a: &str, var_b: &str, c: i128) -> RefinementVerdict {
        let closed = self.closed_copy();
        if closed.infeasible {
            return RefinementVerdict::Unknown;
        }
        if let Some(ub) = closed.raw_bound(
            SignedVar::Pos(var_a.to_owned()),
            SignedVar::Neg(var_b.to_owned()),
        ) && ub <= c
        {
            return RefinementVerdict::Safe;
        }
        // Definite violation: -var_a - var_b <= neg_lb <=> var_a + var_b >= -neg_lb > c
        if let Some(neg_lb) = closed.raw_bound(
            SignedVar::Neg(var_a.to_owned()),
            SignedVar::Pos(var_b.to_owned()),
        ) && c.checked_add(neg_lb).is_some_and(|s| s < 0)
        {
            return RefinementVerdict::Unsafe;
        }
        RefinementVerdict::Unknown
    }

    /// Decide whether the octagon entails the 3-variable relational buffer
    /// invariant `var_a + var_b <= cap` (e.g. `offset + len <= cap`).
    #[must_use]
    pub fn entails_sum_le_var(&self, var_a: &str, var_b: &str, cap: &str) -> RefinementVerdict {
        let closed = self.closed_copy();
        if closed.infeasible {
            return RefinementVerdict::Unknown;
        }

        let iv_a = closed.raw_var_interval(var_a);
        let iv_b = closed.raw_var_interval(var_b);
        let iv_cap = closed.raw_var_interval(cap);

        // Safe rule 1: (var_a + var_b <= ub) and (cap >= lo_cap) with ub <= lo_cap
        if let (Some(ub), Some(cap_lo)) = (
            closed.raw_bound(
                SignedVar::Pos(var_a.to_owned()),
                SignedVar::Neg(var_b.to_owned()),
            ),
            iv_cap.lo,
        ) && ub <= cap_lo
        {
            return RefinementVerdict::Safe;
        }

        // Safe rule 2: (var_a - cap <= d) and (var_b <= hi_b) with d + hi_b <= 0
        if let (Some(d), Some(hi_b)) = (
            closed.raw_bound(
                SignedVar::Pos(var_a.to_owned()),
                SignedVar::Pos(cap.to_owned()),
            ),
            iv_b.hi,
        ) && d.checked_add(hi_b).is_some_and(|s| s <= 0)
        {
            return RefinementVerdict::Safe;
        }

        // Safe rule 3: (var_b - cap <= d) and (var_a <= hi_a) with d + hi_a <= 0
        if let (Some(d), Some(hi_a)) = (
            closed.raw_bound(
                SignedVar::Pos(var_b.to_owned()),
                SignedVar::Pos(cap.to_owned()),
            ),
            iv_a.hi,
        ) && d.checked_add(hi_a).is_some_and(|s| s <= 0)
        {
            return RefinementVerdict::Safe;
        }

        // Safe rule 4: via tracked linear sum equation `lhs_a + lhs_b == rhs`:
        // (var_a - lhs_a <= d1) ∧ (var_b - lhs_b <= d2) ∧ (rhs - cap <= d3) with d1 + d2 + d3 <= 0
        for eq in &closed.sum_equations {
            let pairings = [(&eq.lhs_a, &eq.lhs_b), (&eq.lhs_b, &eq.lhs_a)];
            for (pa, pb) in pairings {
                if let (Some(d1), Some(d2), Some(d3)) = (
                    closed.raw_bound(SignedVar::Pos(var_a.to_owned()), SignedVar::Pos(pa.clone())),
                    closed.raw_bound(SignedVar::Pos(var_b.to_owned()), SignedVar::Pos(pb.clone())),
                    closed.raw_bound(
                        SignedVar::Pos(eq.rhs.clone()),
                        SignedVar::Pos(cap.to_owned()),
                    ),
                ) && d1
                    .checked_add(d2)
                    .and_then(|s| s.checked_add(d3))
                    .is_some_and(|s| s <= 0)
                {
                    return RefinementVerdict::Safe;
                }
            }
        }

        // Unsafe rule 1: (var_a + var_b >= -neg_lb) and (cap <= hi_cap) with hi_cap + neg_lb < 0
        if let (Some(neg_lb), Some(cap_hi)) = (
            closed.raw_bound(
                SignedVar::Neg(var_a.to_owned()),
                SignedVar::Pos(var_b.to_owned()),
            ),
            iv_cap.hi,
        ) && cap_hi.checked_add(neg_lb).is_some_and(|s| s < 0)
        {
            return RefinementVerdict::Unsafe;
        }

        // Unsafe rule 2: (cap - var_a <= d) and (var_b >= lo_b) with d - lo_b < 0 (i.e. lo_b > d)
        if let (Some(d), Some(lo_b)) = (
            closed.raw_bound(
                SignedVar::Pos(cap.to_owned()),
                SignedVar::Pos(var_a.to_owned()),
            ),
            iv_b.lo,
        ) && lo_b > d
        {
            return RefinementVerdict::Unsafe;
        }

        // Unsafe rule 3: (cap - var_b <= d) and (var_a >= lo_a) with lo_a > d
        if let (Some(d), Some(lo_a)) = (
            closed.raw_bound(
                SignedVar::Pos(cap.to_owned()),
                SignedVar::Pos(var_b.to_owned()),
            ),
            iv_a.lo,
        ) && lo_a > d
        {
            return RefinementVerdict::Unsafe;
        }

        RefinementVerdict::Unknown
    }

    /// Conservative CFG join (convex hull over closed octagonal constraints).
    /// Any constraint absent from either branch widens to `+∞`; shared
    /// constraints widen to `max(c1, c2)`.
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        let a = self.closed_copy();
        let b = other.closed_copy();

        let base = a.base.join(b.base).unwrap_or_else(|| RefinementBase {
            domain: a.base.domain,
            interval: ValueInterval::top(),
        });

        if a.infeasible && b.infeasible {
            return Self {
                base,
                focal_var: a.focal_var,
                bounds: BTreeMap::new(),
                vars: a.vars.union(&b.vars).cloned().collect(),
                sum_equations: BTreeSet::new(),
                infeasible: true,
                closed: true,
            };
        }
        if a.infeasible {
            return b;
        }
        if b.infeasible {
            return a;
        }

        let mut joined_bounds = BTreeMap::new();
        for (k, &va) in &a.bounds {
            if let Some(&vb) = b.bounds.get(k) {
                joined_bounds.insert(k.clone(), va.max(vb));
            }
        }

        let joined_eqs: BTreeSet<LinearSumEq> = a
            .sum_equations
            .intersection(&b.sum_equations)
            .cloned()
            .collect();

        let vars: BTreeSet<String> = a.vars.union(&b.vars).cloned().collect();

        let mut res = Self {
            base,
            focal_var: a.focal_var,
            bounds: joined_bounds,
            vars,
            sum_equations: joined_eqs,
            infeasible: false,
            closed: false,
        };
        res.close();
        res
    }
}

fn relax(slot: &mut Option<i128>, cand: i128) {
    match slot {
        Some(cur) if cand < *cur => *cur = cand,
        None => *slot = Some(cand),
        _ => {}
    }
}

impl DerivedRefinementType for OctagonRefinementType {
    fn base(&self) -> &RefinementBase {
        &self.base
    }

    fn from_base(base: RefinementBase) -> Self {
        Self::new(DEFAULT_FOCAL_VAR, base)
    }
}

impl QuirinRefinement for OctagonRefinementType {
    fn refinement_kind(&self) -> QuirinRefinementKind {
        QuirinRefinementKind::RelationalOctagon
    }

    fn refinement_verdict(&self) -> RefinementVerdict {
        let closed = self.closed_copy();
        if closed.infeasible {
            return RefinementVerdict::Unknown;
        }
        ValueRefinementType::check_interval(
            closed.base.domain,
            closed.base.interval,
            OverflowKind::NarrowingTruncation,
        )
        .to_refinement_verdict()
    }

    fn register_c_prelude(&self, builder: &mut CUnitBuilder) -> Result<(), ComposeError> {
        builder.include_all([CHeader::StdInt, CHeader::StdLib]);
        builder.add_prelude(
            OCTAGON_REFINEMENT_PRELUDE_ID,
            OCTAGON_REFINEMENT_PRELUDE_BODY,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refinement_system::UnifiedRefinementComposition;

    #[test]
    fn offset_plus_len_le_cap_discharged_without_solver() {
        // Case 1: offset <= cap - 16 and len <= 16 => offset + len <= cap
        let mut oct =
            OctagonRefinementType::new("offset", RefinementBase::range(IntDomain::U64, 0, 4096));
        oct.assume_diff_le("offset", "cap", -16);
        oct.assume_range("len", 0, 16);
        oct.close();

        assert!(!oct.is_empty());
        assert_eq!(
            oct.entails_sum_le_var("offset", "len", "cap"),
            RefinementVerdict::Safe
        );
        assert_eq!(oct.refinement_verdict(), RefinementVerdict::Safe);

        // Case 2: sum upper bound + cap lower bound: offset + len <= 256 and cap >= 256
        let mut oct2 = OctagonRefinementType::unconstrained("offset", IntDomain::U64);
        oct2.assume_sum_le("offset", "len", 256);
        oct2.assume_ge("cap", 256);
        assert_eq!(
            oct2.entails_sum_le_var("offset", "len", "cap"),
            RefinementVerdict::Safe
        );

        // Case 3: definite overflow: offset + len >= 300 and cap <= 256 => Unsafe
        let mut oct_bad = OctagonRefinementType::unconstrained("offset", IntDomain::U64);
        oct_bad.assume_sum_ge("offset", "len", 300);
        oct_bad.assume_le("cap", 256);
        assert_eq!(
            oct_bad.entails_sum_le_var("offset", "len", "cap"),
            RefinementVerdict::Unsafe
        );

        // Case 4: unconstrained fails closed to Unknown
        let oct_top = OctagonRefinementType::unconstrained("offset", IntDomain::U64);
        assert_eq!(
            oct_top.entails_sum_le_var("offset", "len", "cap"),
            RefinementVerdict::Unknown
        );
        assert_eq!(oct_top.refinement_verdict(), RefinementVerdict::Unknown);
    }

    #[test]
    fn remaining_equals_total_minus_written_invariant() {
        let mut oct =
            OctagonRefinementType::new("remaining", RefinementBase::of_domain(IntDomain::U32));
        oct.assume_range("total", 0, 1024);
        oct.assume_range("written", 0, 1024);
        oct.assume_diff_le("written", "total", 0); // written <= total
        oct.assume_var_eq_sub("remaining", "total", "written"); // remaining == total - written
        oct.close();

        assert!(!oct.is_empty());
        // remaining >= 0 and remaining <= total
        assert_eq!(oct.var_interval("remaining").lo, Some(0));
        assert_eq!(oct.var_interval("remaining").hi, Some(1024));
        assert_eq!(
            oct.entails_diff_le("remaining", "total", 0),
            RefinementVerdict::Safe
        );
        // remaining + written <= total
        assert_eq!(
            oct.entails_sum_le_var("remaining", "written", "total"),
            RefinementVerdict::Safe
        );

        // If we write `chunk <= remaining`, then `written + chunk <= total`!
        oct.assume_diff_le("chunk", "remaining", 0);
        oct.close();
        assert_eq!(
            oct.entails_sum_le_var("written", "chunk", "total"),
            RefinementVerdict::Safe
        );

        // And with exact `written == 100`, `remaining - total == -100`
        let mut oct_exact = OctagonRefinementType::unconstrained("remaining", IntDomain::I32);
        oct_exact.assume_exact("written", 100);
        oct_exact.assume_var_eq_sub("remaining", "total", "written");
        oct_exact.close();
        assert_eq!(
            oct_exact.entails_diff_le("remaining", "total", -100),
            RefinementVerdict::Safe
        );
        assert_eq!(
            oct_exact.entails_diff_le("total", "remaining", 100),
            RefinementVerdict::Safe
        );
    }

    #[test]
    fn transitive_three_variable_chain_a_le_b_le_c_lt_cap() {
        let mut oct =
            OctagonRefinementType::new("a", RefinementBase::range(IntDomain::U32, 0, 1000));
        oct.assume_diff_le("a", "b", 0); // a <= b
        oct.assume_diff_le("b", "c", 0); // b <= c
        oct.assume_diff_lt("c", "cap", 0); // c < cap (c - cap <= -1)
        oct.close();

        assert!(!oct.is_empty());
        // Transitive closure derives a - cap <= -1 (i.e. a < cap)
        assert_eq!(oct.diff_bound("a", "cap"), Some(-1));
        assert_eq!(oct.entails_diff_le("a", "cap", -1), RefinementVerdict::Safe);
        assert_eq!(oct.entails_diff_le("a", "cap", 0), RefinementVerdict::Safe);
        // Reverse inequality `cap - a <= 0` (cap <= a) is definitely violated (`a < cap`)
        assert_eq!(
            oct.entails_diff_le("cap", "a", 0),
            RefinementVerdict::Unsafe
        );
    }

    #[test]
    fn cfg_join_widens_conservatively_and_preserves_common_relations() {
        // Branch 1: x - y <= 4, x in [0, 10], z <= 5
        let mut b1 = OctagonRefinementType::new("x", RefinementBase::range(IntDomain::I32, 0, 10));
        b1.assume_diff_le("x", "y", 4);
        b1.assume_le("z", 5);

        // Branch 2: x - y <= 8, x in [2, 20] (no bound on z)
        let mut b2 = OctagonRefinementType::new("x", RefinementBase::range(IntDomain::I32, 2, 20));
        b2.assume_diff_le("x", "y", 8);

        let joined = b1.join(&b2);
        assert!(!joined.is_empty());
        // Focal interval widens to [0, 20]
        assert_eq!(joined.base().interval, ValueInterval::range(0, 20));
        // x - y <= max(4, 8) = 8 is preserved, while x - y <= 4 is now Unknown
        assert_eq!(joined.entails_diff_le("x", "y", 8), RefinementVerdict::Safe);
        assert_eq!(
            joined.entails_diff_le("x", "y", 4),
            RefinementVerdict::Unknown
        );
        // z was unbounded in b2, so joined has no upper bound on z
        assert_eq!(joined.var_interval("z").hi, None);
    }

    #[test]
    fn infeasible_and_overflowing_bounds_fail_closed_or_flag_unsafe() {
        // Negative cycle: a - b <= -1, b - c <= -1, c - a <= 1 => sum = -1 < 0 (infeasible)
        let mut inf = OctagonRefinementType::unconstrained("a", IntDomain::I32);
        inf.assume_diff_le("a", "b", -1);
        inf.assume_diff_le("b", "c", -1);
        inf.assume_diff_le("c", "a", 1);
        inf.close();

        assert!(inf.is_empty());
        // Fail-closed: infeasible octagon never returns Safe
        assert_eq!(
            inf.entails_diff_le("a", "b", 100),
            RefinementVerdict::Unknown
        );
        assert_eq!(
            inf.entails_sum_le_var("a", "b", "c"),
            RefinementVerdict::Unknown
        );
        assert_eq!(inf.refinement_verdict(), RefinementVerdict::Unknown);

        // Overflowing focal variable in U8: [200, 300] -> Unknown; [260, 300] -> Unsafe
        let ov_partial =
            OctagonRefinementType::new("x", RefinementBase::range(IntDomain::U8, 200, 300));
        assert_eq!(ov_partial.refinement_verdict(), RefinementVerdict::Unknown);

        let ov_definite =
            OctagonRefinementType::new("x", RefinementBase::range(IntDomain::U8, 260, 300));
        assert_eq!(ov_definite.refinement_verdict(), RefinementVerdict::Unsafe);

        // Integer tightening: 2x <= 5 and 2x >= 5 => x <= 2 and x >= 3 => infeasible!
        let mut odd = OctagonRefinementType::unconstrained("x", IntDomain::I32);
        odd.assume_sum_le("x", "x", 5);
        odd.assume_sum_ge("x", "x", 5);
        assert!(odd.is_empty());
    }

    #[test]
    fn quirin_refinement_and_c_prelude_deduplication() {
        let mut oct =
            OctagonRefinementType::new("offset", RefinementBase::range(IntDomain::U64, 0, 512));
        oct.assume_eq_diff("end", "offset", 64);
        assert_eq!(
            oct.refinement_kind(),
            QuirinRefinementKind::RelationalOctagon
        );
        assert_eq!(oct.refinement_verdict(), RefinementVerdict::Safe);

        let mut comp = UnifiedRefinementComposition::new();
        comp.add(&oct).unwrap();
        comp.add(&oct).unwrap(); // idempotent prelude registration
        assert_eq!(comp.composed_verdict(), RefinementVerdict::Safe);

        let rendered = comp.c_unit.render();
        assert_eq!(rendered.matches("#include <stdint.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdlib.h>").count(), 1);
        assert_eq!(rendered.matches("qcore_octagon_witness_diff_le").count(), 1);
        assert_eq!(rendered.matches("qcore_octagon_witness_sum_le").count(), 1);
    }
}
