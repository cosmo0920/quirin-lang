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

//! Unified Quirin refinement type system deriving **Custody**, **Nullability**,
//! and **View/Qualifier** refinements from [`RefinementBase`] alongside
//! [`crate::array_refinement::ArrayIndexRefinementType`],
//! [`crate::value_refinement::ValueRefinementType`], and
//! [`crate::event_concurrency_refinement::EventConcurrencyRefinementType`].
//!
//! Every derived refinement type implements [`DerivedRefinementType`] and
//! [`QuirinRefinement`], giving one uniform fail-closed lattice
//! (`Safe < Unknown < Unsafe`), one `RefinementBase` interval representation,
//! and one deduplicated C11 prelude registration path via [`CUnitBuilder`].
//!
//! Lean 4 parity: `proof/QCore/RefinementSystem.lean`.

use std::collections::{BTreeMap, BTreeSet};

use crate::array_refinement::RefinementVerdict;
use crate::c_header_emit::{CHeader, CUnitBuilder, ComposeError};
use crate::null_deref::{Nullness, Outcome, Proof, Source, check as check_null_deref};
use crate::value_refinement::{
    DerivedRefinementType, IntDomain, QuirinRefinement, QuirinRefinementKind, RefinementBase,
    ValueInterval,
};

// ---------------------------------------------------------------------------
// 1. CustodyRefinementType (ownership / resource-obligation lifecycle)
// ---------------------------------------------------------------------------

/// Named C11 prelude ID for custody witness emission.
pub const CUSTODY_REFINEMENT_PRELUDE_ID: &str = "qcore.custody_refinement.v1";

/// Header-free C11 runtime prelude for custody refinement witnesses.
pub const CUSTODY_REFINEMENT_PRELUDE_BODY: &str = r#"static inline void qcore_custody_witness_settled(uint64_t live_obligations) {
    if (live_obligations != 0) {
        abort();
    }
}
"#;

/// Abstract custody state of a tracked resource handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CustodyState {
    /// Exclusively owned by this frame (`live_obligations >= 1`).
    Owned,
    /// Borrowed reference; caller does not own release obligation (`live_obligations == 0`).
    Borrowed,
    /// Released / settled (`live_obligations == 0`).
    Released,
    /// Escaped to a verified container/return transfer (`live_obligations == 0` locally).
    Escaped,
    /// Fail-closed unproved custody state.
    Unknown,
}

impl CustodyState {
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Owned, Self::Owned) => Self::Owned,
            (Self::Borrowed, Self::Borrowed) => Self::Borrowed,
            (Self::Released, Self::Released) => Self::Released,
            (Self::Escaped, Self::Escaped) => Self::Escaped,
            _ => Self::Unknown,
        }
    }
}

/// Custody violation kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CustodyViolation {
    None,
    LeakAtExit,
    DoubleRelease,
    ReleaseOfBorrowed,
    UseAfterRelease,
}

/// Resource-custody refinement derived from [`RefinementBase`], where
/// `base.interval` tracks the live-obligation count in `IntDomain::U64`
/// (`[0, 0]` = settled, `[1, 1]` = live owned handle).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustodyRefinementType {
    pub base: RefinementBase,
    pub state: CustodyState,
    pub axis: String,
    pub violation: CustodyViolation,
}

impl CustodyRefinementType {
    #[must_use]
    pub fn owned(axis: impl Into<String>) -> Self {
        Self {
            base: RefinementBase::exact(IntDomain::U64, 1),
            state: CustodyState::Owned,
            axis: axis.into(),
            violation: CustodyViolation::None,
        }
    }

    #[must_use]
    pub fn borrowed(axis: impl Into<String>) -> Self {
        Self {
            base: RefinementBase::exact(IntDomain::U64, 0),
            state: CustodyState::Borrowed,
            axis: axis.into(),
            violation: CustodyViolation::None,
        }
    }

    #[must_use]
    pub fn settled(axis: impl Into<String>) -> Self {
        Self {
            base: RefinementBase::exact(IntDomain::U64, 0),
            state: CustodyState::Released,
            axis: axis.into(),
            violation: CustodyViolation::None,
        }
    }

    /// Release this handle; detects double-release and releasing a borrowed
    /// handle as `Unsafe`, and unknown custody as `Unknown`.
    #[must_use]
    pub fn release(mut self) -> (RefinementVerdict, Self) {
        match self.state {
            CustodyState::Owned => {
                self.state = CustodyState::Released;
                self.base = RefinementBase::exact(IntDomain::U64, 0);
                self.violation = CustodyViolation::None;
                (RefinementVerdict::Safe, self)
            }
            CustodyState::Released => {
                self.violation = CustodyViolation::DoubleRelease;
                (RefinementVerdict::Unsafe, self)
            }
            CustodyState::Borrowed => {
                self.violation = CustodyViolation::ReleaseOfBorrowed;
                (RefinementVerdict::Unsafe, self)
            }
            CustodyState::Escaped => {
                self.violation = CustodyViolation::DoubleRelease;
                (RefinementVerdict::Unsafe, self)
            }
            CustodyState::Unknown => (RefinementVerdict::Unknown, self),
        }
    }

    /// Transfer ownership out of the frame (return / container handoff).
    #[must_use]
    pub fn escape(mut self) -> (RefinementVerdict, Self) {
        match self.state {
            CustodyState::Owned => {
                self.state = CustodyState::Escaped;
                self.base = RefinementBase::exact(IntDomain::U64, 0);
                self.violation = CustodyViolation::None;
                (RefinementVerdict::Safe, self)
            }
            CustodyState::Released => {
                self.violation = CustodyViolation::UseAfterRelease;
                (RefinementVerdict::Unsafe, self)
            }
            CustodyState::Borrowed | CustodyState::Escaped | CustodyState::Unknown => {
                (RefinementVerdict::Unknown, self)
            }
        }
    }

    /// Check function-exit obligation settlement (`live_obligations == 0`).
    #[must_use]
    pub fn check_exit(&self) -> RefinementVerdict {
        if self.violation != CustodyViolation::None {
            return RefinementVerdict::Unsafe;
        }
        match (self.state, self.base.interval.lo, self.base.interval.hi) {
            (
                CustodyState::Released | CustodyState::Borrowed | CustodyState::Escaped,
                Some(0),
                Some(0),
            ) => RefinementVerdict::Safe,
            (CustodyState::Owned, Some(lo), _) if lo >= 1 => RefinementVerdict::Unsafe,
            _ => RefinementVerdict::Unknown,
        }
    }

    /// Conservative CFG branch join (fail-closed).
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        let base = self
            .base
            .join(other.base)
            .unwrap_or_else(|| RefinementBase::of_domain(IntDomain::U64));
        let violation = if self.violation != CustodyViolation::None {
            self.violation
        } else {
            other.violation
        };
        Self {
            base,
            state: self.state.join(other.state),
            axis: self.axis.clone(),
            violation,
        }
    }
}

impl DerivedRefinementType for CustodyRefinementType {
    fn base(&self) -> &RefinementBase {
        &self.base
    }

    fn from_base(base: RefinementBase) -> Self {
        let state = match (base.interval.lo, base.interval.hi) {
            (Some(0), Some(0)) => CustodyState::Released,
            (Some(lo), _) if lo >= 1 => CustodyState::Owned,
            _ => CustodyState::Unknown,
        };
        Self {
            base,
            state,
            axis: "resource".to_owned(),
            violation: CustodyViolation::None,
        }
    }
}

impl QuirinRefinement for CustodyRefinementType {
    fn refinement_kind(&self) -> QuirinRefinementKind {
        QuirinRefinementKind::Custody
    }

    fn refinement_verdict(&self) -> RefinementVerdict {
        self.check_exit()
    }

    fn register_c_prelude(&self, builder: &mut CUnitBuilder) -> Result<(), ComposeError> {
        builder.include_all([CHeader::StdInt, CHeader::StdLib]);
        builder.add_prelude(
            CUSTODY_REFINEMENT_PRELUDE_ID,
            CUSTODY_REFINEMENT_PRELUDE_BODY,
        )?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 2. NullRefinementType (pointer nullability over RefinementBase)
// ---------------------------------------------------------------------------

/// Named C11 prelude ID for nullability witness emission.
pub const NULL_REFINEMENT_PRELUDE_ID: &str = "qcore.null_refinement.v1";

/// Header-free C11 runtime prelude for nullability refinement witnesses.
pub const NULL_REFINEMENT_PRELUDE_BODY: &str = r#"static inline const void *qcore_null_witness_nonnull(const void *p) {
    if (p == NULL) {
        abort();
    }
    return p;
}
"#;

/// Pointer-nullability refinement derived from [`RefinementBase`] wrapping
/// [`crate::null_deref::Nullness`].
///
/// Address interval encoding in `IntDomain::U64`:
/// - `NonNull` -> `[1, u64::MAX]`
/// - `Null` -> `[0, 0]`
/// - `Maybe` -> `[0, u64::MAX]`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NullRefinementType {
    pub base: RefinementBase,
    pub nullness: Nullness,
}

impl NullRefinementType {
    #[must_use]
    pub fn from_nullness(nullness: Nullness) -> Self {
        let base = match &nullness {
            Nullness::NonNull(_) => RefinementBase::range(IntDomain::U64, 1, i128::from(u64::MAX)),
            Nullness::Null => RefinementBase::exact(IntDomain::U64, 0),
            Nullness::Maybe(_) => RefinementBase::of_domain(IntDomain::U64),
        };
        Self { base, nullness }
    }

    #[must_use]
    pub fn non_null(proof: Proof) -> Self {
        Self::from_nullness(Nullness::NonNull(BTreeSet::from([proof])))
    }

    #[must_use]
    pub fn null() -> Self {
        Self::from_nullness(Nullness::Null)
    }

    #[must_use]
    pub fn maybe_null(source: Source) -> Self {
        Self::from_nullness(Nullness::Maybe(BTreeSet::from([source])))
    }

    /// Check dereference safety via [`crate::null_deref::check`].
    #[must_use]
    pub fn check_deref(&self, reachable: bool) -> RefinementVerdict {
        match check_null_deref(&self.nullness, reachable) {
            Outcome::Proved(_) | Outcome::Moved(_) | Outcome::Excluded => RefinementVerdict::Safe,
            Outcome::Held(_) | Outcome::Candidate(_) | Outcome::Violation { reachable: false } => {
                RefinementVerdict::Unknown
            }
            Outcome::Violation { reachable: true } => RefinementVerdict::Unsafe,
        }
    }

    /// Narrow to non-null after a NULL guard (`if (!p) return;`).
    #[must_use]
    pub fn refine_non_null(&self, line: usize) -> Self {
        Self::non_null(Proof::Tested(line))
    }

    /// Conservative CFG branch join (fail-closed).
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        Self::from_nullness(self.nullness.join(&other.nullness))
    }
}

impl DerivedRefinementType for NullRefinementType {
    fn base(&self) -> &RefinementBase {
        &self.base
    }

    fn from_base(base: RefinementBase) -> Self {
        let nullness = match (base.interval.lo, base.interval.hi) {
            (Some(lo), _) if lo >= 1 => Nullness::NonNull(BTreeSet::from([Proof::Address])),
            (Some(0), Some(0)) => Nullness::Null,
            _ => Nullness::Maybe(BTreeSet::from([Source::Other(
                "refinement_base".to_owned(),
            )])),
        };
        Self { base, nullness }
    }
}

impl QuirinRefinement for NullRefinementType {
    fn refinement_kind(&self) -> QuirinRefinementKind {
        QuirinRefinementKind::Nullability
    }

    fn refinement_verdict(&self) -> RefinementVerdict {
        self.check_deref(true)
    }

    fn register_c_prelude(&self, builder: &mut CUnitBuilder) -> Result<(), ComposeError> {
        builder.include_all([CHeader::StdDef, CHeader::StdLib]);
        builder.add_prelude(NULL_REFINEMENT_PRELUDE_ID, NULL_REFINEMENT_PRELUDE_BODY)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 3. ViewRefinementType (`const`-refines-`mut` / qualifier type refinement)
// ---------------------------------------------------------------------------

/// Named C11 prelude ID for view-qualifier witness emission.
pub const VIEW_REFINEMENT_PRELUDE_ID: &str = "qcore.view_refinement.v1";

/// Header-free C11 runtime prelude for view-qualifier refinement witnesses.
pub const VIEW_REFINEMENT_PRELUDE_BODY: &str = r#"static inline const void *qcore_view_const_refines_mut(void *p) {
    return (const void *)p;
}
"#;

/// Mutability qualifier of a pointer/borrow view (`QCore.ViewRefinement`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewQualifier {
    /// Read-only view (`const`, rank `0`).
    Const,
    /// Read-write view (`mut`, rank `1`).
    Mut,
    /// Unproved qualifier (fail-closed `Unknown`).
    Unknown,
}

/// Position variance role (`C04.23.6`: `parameter` is contravariant, `result`
/// is covariant).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewPositionRole {
    Parameter,
    Result,
}

/// View/qualifier refinement type derived from [`RefinementBase`], encoding
/// `Const` as rank `0` and `Mut` as rank `1` in `IntDomain::U8` so
/// `Const (0) <= Mut (1)` mirrors `ptr<mut, U> ⊑ borrow<'a, const, T>`
/// (`const_borrow_refines_mut_ptr`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewRefinementType {
    pub base: RefinementBase,
    pub qualifier: ViewQualifier,
    pub role: ViewPositionRole,
}

impl ViewRefinementType {
    #[must_use]
    pub const fn new(qualifier: ViewQualifier, role: ViewPositionRole) -> Self {
        let interval = match qualifier {
            ViewQualifier::Const => ValueInterval::exact(0),
            ViewQualifier::Mut => ValueInterval::exact(1),
            ViewQualifier::Unknown => ValueInterval::range(0, 1),
        };
        Self {
            base: RefinementBase {
                domain: IntDomain::U8,
                interval,
            },
            qualifier,
            role,
        }
    }

    /// Decide whether `self` (the detailed model position) refines `view`
    /// (`view ⊑ self`):
    /// - At `Parameter`: `Const` refines `Mut` (`Safe`), `Mut` does NOT refine
    ///   `Const` (`Unsafe`, Lean `mut_borrow_does_not_refine_const_ptr`).
    /// - At `Result`: `Mut` refines `Const` (`Safe`), `Const` does NOT refine
    ///   `Mut` (`Unsafe`).
    /// - Any `Unknown` qualifier or mismatched role fails closed (`Unknown`).
    #[must_use]
    pub const fn refines(&self, view: &Self) -> RefinementVerdict {
        match (self.role, view.role) {
            (ViewPositionRole::Parameter, ViewPositionRole::Parameter) => {
                match (self.qualifier, view.qualifier) {
                    (ViewQualifier::Const, ViewQualifier::Mut | ViewQualifier::Const)
                    | (ViewQualifier::Mut, ViewQualifier::Mut) => RefinementVerdict::Safe,
                    (ViewQualifier::Mut, ViewQualifier::Const) => RefinementVerdict::Unsafe,
                    (ViewQualifier::Unknown, _) | (_, ViewQualifier::Unknown) => {
                        RefinementVerdict::Unknown
                    }
                }
            }
            (ViewPositionRole::Result, ViewPositionRole::Result) => {
                match (self.qualifier, view.qualifier) {
                    (ViewQualifier::Mut, ViewQualifier::Const | ViewQualifier::Mut)
                    | (ViewQualifier::Const, ViewQualifier::Const) => RefinementVerdict::Safe,
                    (ViewQualifier::Const, ViewQualifier::Mut) => RefinementVerdict::Unsafe,
                    (ViewQualifier::Unknown, _) | (_, ViewQualifier::Unknown) => {
                        RefinementVerdict::Unknown
                    }
                }
            }
            _ => RefinementVerdict::Unknown,
        }
    }
}

impl DerivedRefinementType for ViewRefinementType {
    fn base(&self) -> &RefinementBase {
        &self.base
    }

    fn from_base(base: RefinementBase) -> Self {
        let qualifier = match (base.interval.lo, base.interval.hi) {
            (Some(0), Some(0)) => ViewQualifier::Const,
            (Some(1), Some(1)) => ViewQualifier::Mut,
            _ => ViewQualifier::Unknown,
        };
        Self {
            base,
            qualifier,
            role: ViewPositionRole::Parameter,
        }
    }
}

impl QuirinRefinement for ViewRefinementType {
    fn refinement_kind(&self) -> QuirinRefinementKind {
        QuirinRefinementKind::ViewQualifier
    }

    fn refinement_verdict(&self) -> RefinementVerdict {
        match self.qualifier {
            ViewQualifier::Const | ViewQualifier::Mut => RefinementVerdict::Safe,
            ViewQualifier::Unknown => RefinementVerdict::Unknown,
        }
    }

    fn register_c_prelude(&self, builder: &mut CUnitBuilder) -> Result<(), ComposeError> {
        builder.add_prelude(VIEW_REFINEMENT_PRELUDE_ID, VIEW_REFINEMENT_PRELUDE_BODY)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 4. Unified Composition Across All 6 QuirinRefinement Families
// ---------------------------------------------------------------------------

/// Composes verdicts and C11 preludes across any mix of [`QuirinRefinement`]
/// derived types (`ArrayIndex`, `ValueOverflow`, `EventConcurrency`, `Custody`,
/// `Nullability`, `ViewQualifier`) under the fail-closed join lattice.
#[derive(Clone, Debug, Default)]
pub struct UnifiedRefinementComposition {
    pub verdicts: BTreeMap<QuirinRefinementKind, RefinementVerdict>,
    pub c_unit: CUnitBuilder,
}

impl UnifiedRefinementComposition {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record any [`QuirinRefinement`] derived type into the composition,
    /// joining its verdict fail-closed and registering its C11 prelude without
    /// duplicating headers.
    pub fn add<R: QuirinRefinement>(&mut self, refinement: &R) -> Result<(), ComposeError> {
        let kind = refinement.refinement_kind();
        let v = refinement.refinement_verdict();
        self.verdicts
            .entry(kind)
            .and_modify(|cur| *cur = cur.join(v))
            .or_insert(v);
        refinement.register_c_prelude(&mut self.c_unit)?;
        Ok(())
    }

    /// Fail-closed composed verdict across all recorded refinement families.
    /// Empty composition fails closed (`Unknown`).
    #[must_use]
    pub fn composed_verdict(&self) -> RefinementVerdict {
        if self.verdicts.is_empty() {
            return RefinementVerdict::Unknown;
        }
        self.verdicts
            .values()
            .copied()
            .fold(RefinementVerdict::Safe, RefinementVerdict::join)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::array_refinement::{ArrayExtent, ArrayIndexRefinementType};
    use crate::event_concurrency_refinement::EventConcurrencyRefinementType;
    use crate::value_refinement::ValueRefinementType;

    #[test]
    fn custody_refinement_tracks_acquire_release_leak_and_double_free() {
        let owned = CustodyRefinementType::owned("heap");
        // Live owned handle at exit -> Unsafe (leak)
        assert_eq!(owned.refinement_verdict(), RefinementVerdict::Unsafe);

        let (v_rel, released) = owned.release();
        assert_eq!(v_rel, RefinementVerdict::Safe);
        assert_eq!(released.refinement_verdict(), RefinementVerdict::Safe);

        // Double release -> Unsafe
        let (v_dbl, _) = released.release();
        assert_eq!(v_dbl, RefinementVerdict::Unsafe);

        // Release of borrowed -> Unsafe
        let borrowed = CustodyRefinementType::borrowed("heap");
        assert_eq!(borrowed.refinement_verdict(), RefinementVerdict::Safe);
        let (v_bad, _) = borrowed.release();
        assert_eq!(v_bad, RefinementVerdict::Unsafe);
    }

    #[test]
    fn null_refinement_bridges_nullness_and_refinement_base() {
        let nn = NullRefinementType::non_null(Proof::Tested(10));
        assert_eq!(nn.refinement_verdict(), RefinementVerdict::Safe);
        assert_eq!(nn.base().interval.lo, Some(1));

        let null = NullRefinementType::null();
        assert_eq!(null.refinement_verdict(), RefinementVerdict::Unsafe);
        assert_eq!(null.base().interval, ValueInterval::exact(0));

        let maybe = NullRefinementType::maybe_null(Source::Allocation("malloc".to_owned()));
        assert_eq!(maybe.refinement_verdict(), RefinementVerdict::Unknown);
        let guarded = maybe.refine_non_null(12);
        assert_eq!(guarded.refinement_verdict(), RefinementVerdict::Safe);
    }

    #[test]
    fn view_refinement_enforces_const_refines_mut_contravariance_and_result_covariance() {
        let param_const =
            ViewRefinementType::new(ViewQualifier::Const, ViewPositionRole::Parameter);
        let param_mut = ViewRefinementType::new(ViewQualifier::Mut, ViewPositionRole::Parameter);
        assert_eq!(param_const.refines(&param_mut), RefinementVerdict::Safe);
        assert_eq!(param_mut.refines(&param_const), RefinementVerdict::Unsafe);

        let res_const = ViewRefinementType::new(ViewQualifier::Const, ViewPositionRole::Result);
        let res_mut = ViewRefinementType::new(ViewQualifier::Mut, ViewPositionRole::Result);
        assert_eq!(res_mut.refines(&res_const), RefinementVerdict::Safe);
        assert_eq!(res_const.refines(&res_mut), RefinementVerdict::Unsafe);
    }

    #[test]
    fn unified_composition_combines_all_six_refinement_families_without_duplicate_headers() {
        let mut comp = UnifiedRefinementComposition::new();
        assert_eq!(comp.composed_verdict(), RefinementVerdict::Unknown);

        comp.add(&ArrayIndexRefinementType::new(
            RefinementBase::range(IntDomain::U32, 0, 7),
            ArrayExtent::Const(8),
            Vec::new(),
        ))
        .unwrap();
        comp.add(&ValueRefinementType::range(IntDomain::I32, 0, 100))
            .unwrap();
        comp.add(&EventConcurrencyRefinementType::mk_core_loop(256))
            .unwrap();
        comp.add(&CustodyRefinementType::settled("heap")).unwrap();
        comp.add(&NullRefinementType::non_null(Proof::Address))
            .unwrap();
        comp.add(&ViewRefinementType::new(
            ViewQualifier::Const,
            ViewPositionRole::Parameter,
        ))
        .unwrap();

        assert_eq!(comp.verdicts.len(), 6);
        assert_eq!(comp.composed_verdict(), RefinementVerdict::Safe);

        let c_code = comp.c_unit.render();
        assert_eq!(c_code.matches("#include <stddef.h>").count(), 1);
        assert_eq!(c_code.matches("#include <stdint.h>").count(), 1);
        assert_eq!(c_code.matches("#include <stdlib.h>").count(), 1);
        assert_eq!(c_code.matches("#include <stdbool.h>").count(), 1);

        // Adding a single Unsafe custody leak flips the composed verdict to Unsafe
        comp.add(&CustodyRefinementType::owned("fd")).unwrap();
        assert_eq!(comp.composed_verdict(), RefinementVerdict::Unsafe);
    }
}
