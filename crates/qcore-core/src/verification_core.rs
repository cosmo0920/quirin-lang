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

//! Extensible, fail-closed formal verification core registry (`QCore.VerificationCore`).
//!
//! Provides a well-defined extension point on `qcore-core` without bloating the
//! Trusted Computing Base (TCB) or linking an external SMT solver into L1:
//! - [`UserVerificationDomain`]: trait implemented by built-in
//!   ([`BuiltInRefinementDomain`]) and user-defined verification domains built
//!   over [`RefinementBase`] / [`QuirinRefinement`].
//! - [`VerificationCoreRegistry`]: registers domains with unique `domain_id`s
//!   (refusing duplicates fail-closed via [`RegistryError::DuplicateDomain`]),
//!   evaluates all registered domains in deterministic order, composes their
//!   verdicts strictly via the closed monotone lattice `Safe < Unknown < Unsafe`
//!   (empty registry fails closed to `Unknown`), and emits a deduplicated
//!   [`CUnitBuilder`] **only** when the composed verdict is `Safe`.
//!
//! Lean 4 parity: `proof/QCore/VerificationCore.lean`.

use std::collections::BTreeMap;
use std::fmt;

use crate::array_refinement::RefinementVerdict;
use crate::c_header_emit::{CUnitBuilder, ComposeError};
use crate::value_refinement::{QuirinRefinement, QuirinRefinementKind, RefinementBase};

/// Classification of a verification domain registered in
/// [`VerificationCoreRegistry`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VerificationDomainKind {
    /// One of the core built-in [`QuirinRefinementKind`] families.
    BuiltIn(QuirinRefinementKind),
    /// A user-defined verification domain identified by its logical family name.
    UserDefined(String),
}

/// Fail-closed error returned by [`VerificationCoreRegistry`] operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// Attempted to register a domain whose `domain_id` is already present.
    DuplicateDomain { domain_id: String },
    /// Attempted to register a domain with an empty `domain_id`.
    EmptyDomainId,
    /// C11 prelude composition failed closed (e.g., conflicting prelude bodies
    /// registered under the same prelude ID).
    Compose(ComposeError),
}

impl From<ComposeError> for RegistryError {
    fn from(err: ComposeError) -> Self {
        Self::Compose(err)
    }
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateDomain { domain_id } => {
                write!(f, "duplicate verification domain id: {domain_id}")
            }
            Self::EmptyDomainId => write!(f, "verification domain id must not be empty"),
            Self::Compose(ComposeError::PreludeConflict { id }) => {
                write!(f, "conflicting C11 prelude body for id: {id}")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// Shared read-only verification context passed to every registered
/// [`UserVerificationDomain`] during evaluation.
///
/// Maps named subjects (variables, parameters, or fields) to their
/// [`RefinementBase`] interval and integer domain facts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerificationContext {
    pub bindings: BTreeMap<String, RefinementBase>,
}

impl VerificationContext {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a named [`RefinementBase`] fact in this context.
    pub fn insert(&mut self, name: impl Into<String>, base: RefinementBase) -> &mut Self {
        self.bindings.insert(name.into(), base);
        self
    }

    /// Builder-style helper to attach a named [`RefinementBase`] fact.
    #[must_use]
    pub fn with_binding(mut self, name: impl Into<String>, base: RefinementBase) -> Self {
        self.insert(name, base);
        self
    }

    /// Look up a named [`RefinementBase`] fact.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&RefinementBase> {
        self.bindings.get(name)
    }
}

/// Extension trait for built-in and user-defined formal verification domains on
/// `qcore-core`.
///
/// Implementations must be fail-closed: unproved inputs, missing context
/// bindings, or unsupported constructs must return [`RefinementVerdict::Unknown`],
/// never [`RefinementVerdict::Safe`].
pub trait UserVerificationDomain {
    /// Globally unique identifier for this domain instance within a registry.
    fn domain_id(&self) -> &str;

    /// Semantic family classification (`BuiltIn` or `UserDefined`).
    fn kind(&self) -> VerificationDomainKind;

    /// Evaluate this domain's verification obligation against `ctx`.
    fn check(&self, ctx: &VerificationContext) -> RefinementVerdict;

    /// Optionally register this domain's C11 headers and runtime witness prelude
    /// into `builder` (deduplicated via [`CUnitBuilder`]).
    ///
    /// Called by [`VerificationCoreRegistry`] **only** when the composed verdict
    /// across all registered domains is [`RefinementVerdict::Safe`].
    fn register_c_prelude(&self, _builder: &mut CUnitBuilder) -> Result<(), ComposeError> {
        Ok(())
    }
}

/// Adapter exposing any built-in [`QuirinRefinement`] as a
/// [`UserVerificationDomain`] so built-in and user-defined domains compose
/// uniformly in [`VerificationCoreRegistry`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltInRefinementDomain<R: QuirinRefinement> {
    domain_id: String,
    refinement: R,
}

impl<R: QuirinRefinement> BuiltInRefinementDomain<R> {
    #[must_use]
    pub fn new(domain_id: impl Into<String>, refinement: R) -> Self {
        Self {
            domain_id: domain_id.into(),
            refinement,
        }
    }

    #[must_use]
    pub fn refinement(&self) -> &R {
        &self.refinement
    }
}

impl<R: QuirinRefinement> UserVerificationDomain for BuiltInRefinementDomain<R> {
    fn domain_id(&self) -> &str {
        &self.domain_id
    }

    fn kind(&self) -> VerificationDomainKind {
        VerificationDomainKind::BuiltIn(self.refinement.refinement_kind())
    }

    fn check(&self, _ctx: &VerificationContext) -> RefinementVerdict {
        self.refinement.refinement_verdict()
    }

    fn register_c_prelude(&self, builder: &mut CUnitBuilder) -> Result<(), ComposeError> {
        self.refinement.register_c_prelude(builder)
    }
}

/// Per-domain verdict record produced by [`VerificationCoreRegistry::evaluate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DomainVerdict {
    pub domain_id: String,
    pub kind: VerificationDomainKind,
    pub verdict: RefinementVerdict,
}

/// Result of evaluating all domains in a [`VerificationCoreRegistry`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryEvaluation {
    /// Per-domain verdicts in deterministic `domain_id` order.
    pub domain_verdicts: Vec<DomainVerdict>,
    /// Closed monotone lattice join (`Safe < Unknown < Unsafe`).
    /// Empty registry always produces [`RefinementVerdict::Unknown`].
    pub composed_verdict: RefinementVerdict,
    /// Deduplicated C11 translation unit emitted **only** when
    /// `composed_verdict == RefinementVerdict::Safe`.
    pub c_unit: Option<CUnitBuilder>,
}

/// Deterministic, fail-closed registry of built-in and user-defined
/// verification domains.
#[derive(Default)]
pub struct VerificationCoreRegistry {
    domains: BTreeMap<String, Box<dyn UserVerificationDomain>>,
}

impl fmt::Debug for VerificationCoreRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let entries: Vec<(&str, VerificationDomainKind)> = self
            .domains
            .iter()
            .map(|(id, dom)| (id.as_str(), dom.kind()))
            .collect();
        f.debug_struct("VerificationCoreRegistry")
            .field("domains", &entries)
            .finish()
    }
}

impl VerificationCoreRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of registered verification domains.
    #[must_use]
    pub fn len(&self) -> usize {
        self.domains.len()
    }

    /// Whether the registry contains no domains.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.domains.is_empty()
    }

    /// Whether a domain with `domain_id` is already registered.
    #[must_use]
    pub fn contains_domain(&self, domain_id: &str) -> bool {
        self.domains.contains_key(domain_id)
    }

    /// Register a [`UserVerificationDomain`].
    ///
    /// Fails closed with [`RegistryError::EmptyDomainId`] if `domain_id` is
    /// empty, or [`RegistryError::DuplicateDomain`] if `domain_id` is already
    /// registered.
    pub fn register(
        &mut self,
        domain: Box<dyn UserVerificationDomain>,
    ) -> Result<&mut Self, RegistryError> {
        let id = domain.domain_id().to_owned();
        if id.is_empty() {
            return Err(RegistryError::EmptyDomainId);
        }
        if self.domains.contains_key(&id) {
            return Err(RegistryError::DuplicateDomain { domain_id: id });
        }
        self.domains.insert(id, domain);
        Ok(self)
    }

    /// Convenience helper to register any built-in [`QuirinRefinement`] under
    /// `domain_id`.
    pub fn register_builtin<R: QuirinRefinement + 'static>(
        &mut self,
        domain_id: impl Into<String>,
        refinement: R,
    ) -> Result<&mut Self, RegistryError> {
        self.register(Box::new(BuiltInRefinementDomain::new(
            domain_id, refinement,
        )))
    }

    /// Run all registered domains against `ctx`, compose their verdicts under
    /// the closed monotone lattice `Safe < Unknown < Unsafe`, and emit a
    /// deduplicated [`CUnitBuilder`] **only** when the composed verdict is
    /// [`RefinementVerdict::Safe`].
    ///
    /// - Empty registry fails closed to [`RefinementVerdict::Unknown`] with
    ///   `c_unit: None`.
    /// - No domain can ever weaken an `Unknown` or `Unsafe` verdict to `Safe`.
    pub fn evaluate(&self, ctx: &VerificationContext) -> Result<RegistryEvaluation, RegistryError> {
        if self.domains.is_empty() {
            return Ok(RegistryEvaluation {
                domain_verdicts: Vec::new(),
                composed_verdict: RefinementVerdict::Unknown,
                c_unit: None,
            });
        }

        let mut domain_verdicts = Vec::with_capacity(self.domains.len());
        let mut composed = RefinementVerdict::Safe;

        for domain in self.domains.values() {
            let verdict = domain.check(ctx);
            composed = composed.join(verdict);
            domain_verdicts.push(DomainVerdict {
                domain_id: domain.domain_id().to_owned(),
                kind: domain.kind(),
                verdict,
            });
        }

        let c_unit = if composed == RefinementVerdict::Safe {
            let mut builder = CUnitBuilder::new();
            for domain in self.domains.values() {
                domain.register_c_prelude(&mut builder)?;
            }
            Some(builder)
        } else {
            None
        };

        Ok(RegistryEvaluation {
            domain_verdicts,
            composed_verdict: composed,
            c_unit,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::c_header_emit::CHeader;
    use crate::null_deref::Proof;
    use crate::refinement_system::{CustodyRefinementType, NullRefinementType};
    use crate::value_refinement::{IntDomain, ValueRefinementType};

    /// Example user-defined verification domain checking that a named subject's
    /// [`RefinementBase`] interval is strictly positive (`lo >= 1`).
    struct StrictlyPositiveDomain {
        id: String,
        subject: String,
        prelude_id: String,
        prelude_body: String,
    }

    impl StrictlyPositiveDomain {
        fn new(id: impl Into<String>, subject: impl Into<String>) -> Self {
            Self {
                id: id.into(),
                subject: subject.into(),
                prelude_id: "user.strictly_positive.v1".to_owned(),
                prelude_body:
                    "static inline uint64_t user_assert_positive(uint64_t x) {\n    if (x == 0) { abort(); }\n    return x;\n}\n"
                        .to_owned(),
            }
        }
    }

    impl UserVerificationDomain for StrictlyPositiveDomain {
        fn domain_id(&self) -> &str {
            &self.id
        }

        fn kind(&self) -> VerificationDomainKind {
            VerificationDomainKind::UserDefined("strictly_positive".to_owned())
        }

        fn check(&self, ctx: &VerificationContext) -> RefinementVerdict {
            let Some(base) = ctx.get(&self.subject) else {
                return RefinementVerdict::Unknown;
            };
            if base.interval.is_empty() {
                return RefinementVerdict::Unknown;
            }
            if let Some(lo) = base.interval.lo
                && lo >= 1
            {
                return RefinementVerdict::Safe;
            }
            if let Some(hi) = base.interval.hi
                && hi <= 0
            {
                return RefinementVerdict::Unsafe;
            }
            RefinementVerdict::Unknown
        }

        fn register_c_prelude(&self, builder: &mut CUnitBuilder) -> Result<(), ComposeError> {
            builder.include_all([CHeader::StdInt, CHeader::StdLib]);
            builder.add_prelude(&self.prelude_id, &self.prelude_body)?;
            Ok(())
        }
    }

    struct FixedVerdictDomain {
        id: String,
        verdict: RefinementVerdict,
    }

    impl UserVerificationDomain for FixedVerdictDomain {
        fn domain_id(&self) -> &str {
            &self.id
        }

        fn kind(&self) -> VerificationDomainKind {
            VerificationDomainKind::UserDefined("fixed".to_owned())
        }

        fn check(&self, _ctx: &VerificationContext) -> RefinementVerdict {
            self.verdict
        }
    }

    #[test]
    fn empty_registry_fails_closed_to_unknown_without_c_unit() {
        let reg = VerificationCoreRegistry::new();
        assert!(reg.is_empty());
        let eval = reg.evaluate(&VerificationContext::new()).unwrap();
        assert_eq!(eval.composed_verdict, RefinementVerdict::Unknown);
        assert!(eval.domain_verdicts.is_empty());
        assert!(eval.c_unit.is_none());
    }

    #[test]
    fn duplicate_domain_id_is_refused_fail_closed() {
        let mut reg = VerificationCoreRegistry::new();
        reg.register(Box::new(StrictlyPositiveDomain::new("user.pos", "len")))
            .unwrap();

        let dup = reg.register(Box::new(FixedVerdictDomain {
            id: "user.pos".to_owned(),
            verdict: RefinementVerdict::Safe,
        }));
        assert_eq!(
            dup.unwrap_err(),
            RegistryError::DuplicateDomain {
                domain_id: "user.pos".to_owned()
            }
        );

        let empty_id = reg.register(Box::new(FixedVerdictDomain {
            id: String::new(),
            verdict: RefinementVerdict::Safe,
        }));
        assert_eq!(empty_id.unwrap_err(), RegistryError::EmptyDomainId);
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn user_domain_safe_composes_with_builtins_and_deduplicates_c11_preludes() {
        let mut reg = VerificationCoreRegistry::new();
        reg.register_builtin(
            "builtin.value",
            ValueRefinementType::range(IntDomain::U32, 1, 1024),
        )
        .unwrap();
        reg.register_builtin("builtin.custody", CustodyRefinementType::settled("buf"))
            .unwrap();
        reg.register_builtin(
            "builtin.null",
            NullRefinementType::non_null(Proof::Tested(42)),
        )
        .unwrap();
        reg.register(Box::new(StrictlyPositiveDomain::new(
            "user.pos.primary",
            "len",
        )))
        .unwrap();
        // Second user domain sharing the exact same prelude ID/body tests deduplication.
        reg.register(Box::new(StrictlyPositiveDomain::new(
            "user.pos.secondary",
            "len",
        )))
        .unwrap();

        let ctx = VerificationContext::new()
            .with_binding("len", RefinementBase::range(IntDomain::U64, 1, 64));
        let eval = reg.evaluate(&ctx).unwrap();

        assert_eq!(eval.composed_verdict, RefinementVerdict::Safe);
        assert_eq!(eval.domain_verdicts.len(), 5);
        assert!(eval.domain_verdicts.iter().any(|d| {
            d.domain_id == "user.pos.primary"
                && d.kind == VerificationDomainKind::UserDefined("strictly_positive".to_owned())
                && d.verdict == RefinementVerdict::Safe
        }));

        let c_code = eval
            .c_unit
            .expect("Safe composed verdict must emit CUnitBuilder")
            .render();
        assert_eq!(c_code.matches("#include <stdint.h>").count(), 1);
        assert_eq!(c_code.matches("#include <stdlib.h>").count(), 1);
        assert_eq!(c_code.matches("#include <stddef.h>").count(), 1);
        assert_eq!(c_code.matches("user_assert_positive").count(), 1);
    }

    #[test]
    fn user_domain_unknown_prevents_safe_and_suppresses_c_unit() {
        let mut reg = VerificationCoreRegistry::new();
        reg.register_builtin("builtin.custody", CustodyRefinementType::settled("buf"))
            .unwrap();
        reg.register(Box::new(StrictlyPositiveDomain::new("user.pos", "len")))
            .unwrap();
        reg.register(Box::new(FixedVerdictDomain {
            id: "user.always_safe".to_owned(),
            verdict: RefinementVerdict::Safe,
        }))
        .unwrap();

        // Missing binding -> StrictlyPositiveDomain fails closed to Unknown.
        let eval_missing = reg.evaluate(&VerificationContext::new()).unwrap();
        assert_eq!(eval_missing.composed_verdict, RefinementVerdict::Unknown);
        assert!(eval_missing.c_unit.is_none());

        // Interval [0, 10] straddles 0 -> Unknown; adding Safe domains cannot weaken it.
        let ctx_partial = VerificationContext::new()
            .with_binding("len", RefinementBase::range(IntDomain::U64, 0, 10));
        let eval_partial = reg.evaluate(&ctx_partial).unwrap();
        assert_eq!(eval_partial.composed_verdict, RefinementVerdict::Unknown);
        assert!(eval_partial.c_unit.is_none());
    }

    #[test]
    fn user_domain_unsafe_absorbs_safe_and_unknown_and_suppresses_c_unit() {
        let mut reg = VerificationCoreRegistry::new();
        reg.register_builtin("builtin.custody", CustodyRefinementType::settled("buf"))
            .unwrap();
        reg.register(Box::new(FixedVerdictDomain {
            id: "user.unknown".to_owned(),
            verdict: RefinementVerdict::Unknown,
        }))
        .unwrap();
        reg.register(Box::new(StrictlyPositiveDomain::new("user.pos", "len")))
            .unwrap();
        reg.register(Box::new(FixedVerdictDomain {
            id: "user.safe".to_owned(),
            verdict: RefinementVerdict::Safe,
        }))
        .unwrap();

        // Interval [0, 0] definitely violates x >= 1 -> Unsafe.
        let ctx = VerificationContext::new()
            .with_binding("len", RefinementBase::exact(IntDomain::U64, 0));
        let eval = reg.evaluate(&ctx).unwrap();
        assert_eq!(eval.composed_verdict, RefinementVerdict::Unsafe);
        assert!(eval.c_unit.is_none());
    }

    #[test]
    fn conflicting_c11_prelude_under_same_id_fails_closed() {
        let mut reg = VerificationCoreRegistry::new();
        reg.register(Box::new(StrictlyPositiveDomain::new("user.pos.a", "len")))
            .unwrap();
        let mut conflicting = StrictlyPositiveDomain::new("user.pos.b", "len");
        conflicting.prelude_body = "static inline void user_assert_positive(void) {}\n".to_owned();
        reg.register(Box::new(conflicting)).unwrap();

        let ctx = VerificationContext::new()
            .with_binding("len", RefinementBase::range(IntDomain::U64, 1, 10));
        let err = reg.evaluate(&ctx).unwrap_err();
        assert_eq!(
            err,
            RegistryError::Compose(ComposeError::PreludeConflict {
                id: "user.strictly_positive.v1".to_owned()
            })
        );
    }
}
