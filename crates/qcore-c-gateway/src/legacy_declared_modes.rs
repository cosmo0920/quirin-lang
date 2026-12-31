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

//! Declared-contract / derived-summary **custody mode** agreement
//! (card **LOADER-ABI-MODES**).
//!
//! # The fail-open this closes
//!
//! Card LOADER-ABI compares the *types* a declared resource contract writes
//! against the C declaration in the analysed unit, and recorded its own limit
//! as the follow-on this module answers:
//!
//! > this card compares **types**. It does not compare a declared *mode*
//! > against anything the source says.
//!
//! A declaration may write `resource_borrowed(p)` for a body that frees `p`,
//! `resource_released(p)` for a body that never releases it, or
//! `resource_return_none()` for a body that hands back a fresh acquisition.
//! Every one of those is type-faithful, so LOADER-ABI admits it, and every one
//! of them buys a **caller** a `Safe` verdict the body contradicts. All three
//! are reproduced in `crates/qcore-c-gateway/tests/loader_abi_modes.rs`, and in
//! each the caller was measured `Safe` with no diagnostic at all.
//!
//! # What was already there, and why it was not enough
//!
//! W4 already derives a *validated* custody summary for a function defined in
//! the analysed unit, and `derive_custody_summaries` already notices when that
//! summary disagrees with the function's declared contract: it records the
//! disagreement, and [`crate::legacy_c::analyze_defined_function`] reports it
//! as a `SummaryConflict`, makes the **defining** function `Unknown` and wipes
//! its per-exit claims.
//!
//! That is a report about the definition. It is not a decision about the
//! *interface*: the declared contract stays in the environment and keeps
//! governing every call site, so a caller in the same unit goes on being
//! checked against a mode this pass has already measured the body to
//! contradict. The three reproductions above are exactly that — a definition
//! reported `Unknown` beside a caller reported `Safe`.
//!
//! # What this module decides
//!
//! For a contracted name **defined in this unit** whose body yields a validated
//! W4 summary, the declared custody *duty* is compared against the derived one
//! position by position. A **contradiction** — not a mere disagreement —
//! withdraws the declaration's application for this unit: every call site is
//! rewritten to a marked uncontracted callee, which refuses with a named key.
//!
//! Card **FQ-56** (`LOADER-ABI-MODES-CORPUS-PROPERTY`) adds the second arm. A
//! difference *inside* one duty used to withdraw nothing, which was sound only
//! because every derivable comparison in the pinned corpus measured a
//! nullability refinement. That corpus property is now the gate's decision:
//! a nullability-only difference still withdraws nothing, and any other
//! difference in the parameter or result modes withdraws with
//! `mode-refinement-contradiction` ([`mode_withdrawal`]). The comparison for
//! a declared `Derived` result over an ordinary `None` result reads the
//! validated derived-result route's result instead ([`compared_summary`],
//! `LOADER-ABI-MODES-REFINEMENT-ORDERING`), so a faithful parent-borrowed
//! accessor (`return ins->alias;`) is not withdrawn for a suppression in the
//! ordinary routes.
//!
//! Three properties are deliberate and load-bearing.
//!
//! * **Only contradictions refuse.** A declared mode this pass cannot check —
//!   no definition in the unit, no validated summary, an arity the derivation
//!   read differently — keeps the declared contract as the trusted premise it
//!   already was. Requiring validation *before* applying a contract would
//!   withdraw the whole declared-trust architecture, and this card does not.
//!   Absence of evidence is not evidence.
//! * **Refusal only, never repair.** The withdrawal rewrites call sites to an
//!   uncontracted callee, exactly as card LOADER-ABI does. It never installs
//!   the derived summary in the declaration's place: an inferred summary can be
//!   *weaker* than the declaration it replaces — dropping a non-null
//!   precondition, say — and swapping one in would be a route towards `Safe`.
//!   An uncontracted call is `Unknown` and poisons its function, so the
//!   withdrawal is monotone in the refusing direction.
//! * **The environment is left alone.** Unlike LOADER-ABI, this module does not
//!   remove the name from the contract environment. It is precisely the
//!   environment's declared contract that makes `derive_custody_summaries`
//!   record the conflict, so removing it would *delete* the `SummaryConflict`
//!   diagnostic and the `Unknown` it forces on the defining function. Keeping
//!   it retains that evidence and adds the call-site refusal on top: strictly
//!   more refusing than either half alone.
//!
//! # Why a fixed point
//!
//! Withdrawing a callee changes the token stream, which changes the summaries
//! derived for the bodies that call it, which can expose or retract a further
//! contradiction. The withdrawn set is therefore grown to a fixed point: each
//! round re-derives from the original stream with the whole accumulated set
//! applied, and the set only grows, so the loop settles after at most one round
//! per contracted name. In the overwhelmingly common case — no contradiction at
//! all — the loop runs its single derivation, which is the one the caller
//! needed anyway, and nothing is re-derived.
//!
//! # The boundary this version keeps, recorded rather than hidden
//!
//! The derived summary is derived *under the environment's other declared
//! premises*. A contradiction is therefore a contradiction relative to those
//! premises, not an absolute statement about the C. That is the same trust
//! boundary every W4 summary already sits behind, and it is recorded as
//! `LOADER-ABI-MODES-RELATIVE`. A declaration whose callee is defined in
//! another translation unit is never compared at all
//! (`LOADER-ABI-MODES-CROSS-UNIT`), which the census in the card report
//! measures rather than assumes.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::reason::ReasonCategory;

use super::Token;
use crate::legacy_summary::{CustodyDerivation, derive_custody_summaries};

/// The prefix a mode-withdrawn callee's call sites are rewritten with.
///
/// Deliberately distinct from card LOADER-ABI's `qcore_abi_withdrawn__`: the
/// two gates answer different questions, and a report that conflated them could
/// not say whether a refusal came from the C declaration or from the body.
pub(crate) const WITHDRAWN_PREFIX: &str = "qcore_mode_withdrawn__";

/// The separator between the refusal token and the original callee name.
const WITHDRAWN_SEPARATOR: &str = "__";

/// The refusal and callee a rewritten name stands for, for diagnostics.
pub(crate) fn withdrawn_callee(function: &str) -> Option<(ModeRefusal, &str)> {
    let rest = function.strip_prefix(WITHDRAWN_PREFIX)?;
    let (token, callee) = rest.split_once(WITHDRAWN_SEPARATOR)?;
    Some((ModeRefusal::from_token(token)?, callee))
}

/// The refusal a mode-withdrawn call site carries.
#[must_use]
pub fn hold_description(callee: &str, refusal: ModeRefusal) -> String {
    format!(
        "call to `{callee}` whose declared contract was withdrawn against the \
         summary derived from its body in this translation unit ({})",
        refusal.as_str()
    )
}

/// The callee and refusal a mode-withdrawn call site's description names, if
/// `description` is one.
#[must_use]
pub fn held_call(description: &str) -> Option<(&str, ModeRefusal)> {
    let rest = description.strip_prefix("call to `")?;
    let (callee, tail) = rest.split_once(
        "` whose declared contract was withdrawn against the summary derived \
         from its body in this translation unit (",
    )?;
    let key = tail.strip_suffix(')')?;
    let refusal = ModeRefusal::ALL
        .iter()
        .copied()
        .find(|kind| kind.as_str() == key)?;
    Some((callee, refusal))
}

/// Why one declared contract's application was withdrawn for one unit.
///
/// The vocabulary is closed and carries a stable key, a full prose reason and a
/// [`ReasonCategory`], the shape [`crate::legacy_c::declared_abi::AbiRefusal`]
/// established. Both are `StaleEvidence`: a declaration the body contradicts is
/// evidence bound to a different body than the one under check. Neither is an
/// environment statement, so neither can be read as saying the analysis could
/// not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModeRefusal {
    /// A declared parameter's custody duty is contradicted by the validated
    /// summary derived from the function's own body in this unit.
    ParameterCustodyContradiction,
    /// The declared result's custody duty is contradicted likewise.
    ResultCustodyContradiction,
    /// Card **FQ-56** (`LOADER-ABI-MODES-CORPUS-PROPERTY`): the validated
    /// summary keeps every custody duty but differs from the declaration inside
    /// one duty in something other than nullability — a different mode of the
    /// same duty (`Borrowed`/`Owned`, `Released`/`Consumed`/`Stored`,
    /// `None`/`Derived`, `Owned`/`Reallocated`/`Removed`), a `Stored`/`Removed`
    /// owner index, a replaced or derived-from parameter, a derived extent.
    RefinementContradiction,
    /// Card **DECLARED-BODY-UNREAD-BASE-KEEPS-CONTRACT**: this unit defines the
    /// declared function, no route derived a validated summary for it, and its
    /// own body (or a defined, undeclared, unsummarised in-unit callee it
    /// reaches) reads a member through an unread base (`(*p).f`, `p[0].f`,
    /// `((T *)p)->f`, `f()->f`, `(c ? a : b)->f`, `(&s)->f`, `(struct s){0}.f`,
    /// `p++->f`, or an undeclared callee's `(p)->f`). Keeping the declaration
    /// in force would let an unread contradicting body support a `Safe` caller.
    UnreadBaseNoSummary,
}

impl ModeRefusal {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ParameterCustodyContradiction => "mode-parameter-contradiction",
            Self::ResultCustodyContradiction => "mode-result-contradiction",
            Self::RefinementContradiction => "mode-refinement-contradiction",
            Self::UnreadBaseNoSummary => "mode-unread-base-no-summary",
        }
    }

    /// The identifier spelling carried inside a rewritten call token.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::ParameterCustodyContradiction => "parameter_custody",
            Self::ResultCustodyContradiction => "result_custody",
            Self::RefinementContradiction => "refinement",
            Self::UnreadBaseNoSummary => "unread_base",
        }
    }

    /// The refusal a rewritten call token names.
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.token() == token)
    }

    /// Every refusal, in declaration order. The vocabulary is closed.
    pub const ALL: [Self; 4] = [
        Self::ParameterCustodyContradiction,
        Self::ResultCustodyContradiction,
        Self::RefinementContradiction,
        Self::UnreadBaseNoSummary,
    ];

    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::ParameterCustodyContradiction => {
                "a declared contract parameter's custody duty is contradicted by the validated \
                 summary derived from the function's own body in this translation unit"
            }
            Self::ResultCustodyContradiction => {
                "the declared contract's result custody duty is contradicted by the validated \
                 summary derived from the function's own body in this translation unit"
            }
            Self::RefinementContradiction => {
                "a declared contract's custody mode differs, inside one custody duty and other \
                 than in nullability, from the validated summary derived from the function's own \
                 body in this translation unit"
            }
            Self::UnreadBaseNoSummary => {
                "a declared function defined in this translation unit yields no validated summary \
                 and its body (or an unsummarised in-unit callee it reaches) reads a member \
                 through an unread base"
            }
        }
    }

    #[must_use]
    pub const fn category(self) -> ReasonCategory {
        ReasonCategory::StaleEvidence
    }
}

/// What the mode comparison decided about one contracted name in one unit.
///
/// The four non-deciding outcomes are the whole point of the census: they size
/// how much of the declared corpus this family can *reach* at all, which is a
/// property of where the bodies live, not of whether the declarations are
/// faithful.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModeOutcome {
    /// The function is not among the definitions this pass considered, so there
    /// is no body to derive a summary from and nothing to compare
    /// (`LOADER-ABI-MODES-CROSS-UNIT`).
    ///
    /// Almost always that means the unit does not define it — a contract corpus
    /// of library interfaces has its bodies in other translation units. It also
    /// covers a definition an explicit `selected_functions` filter excluded,
    /// which is the same decision for the same reason: nothing was derived, so
    /// nothing is compared. The census entry point applies no such filter, so a
    /// census row means the first thing.
    Undefined,
    /// The unit defines the function but W4 derived no validated summary for
    /// it: the body is outside the projection, or no single mode describes
    /// every exit. Nothing is compared and the declaration applies.
    NoSummary,
    /// A validated summary was derived and reads exactly as the declaration.
    Agreed,
    /// A validated summary was derived and differs from the declaration
    /// without contradicting any custody duty, and its parameter and result
    /// modes differ from the declaration's in **nullability only** (or not at
    /// all, the difference lying outside the mode vectors). Today's
    /// `SummaryConflict` still reports it; nothing is withdrawn. Every other
    /// refinement inside one duty is [`ModeRefusal::RefinementContradiction`]
    /// (card FQ-56).
    Disagreed,
    /// A validated summary was derived and contradicts a declared custody duty.
    Contradicted(ModeRefusal),
}

/// One census row: what the comparison decided about one contracted name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ModeAgreementRow {
    /// The contracted function name.
    pub function: String,
    /// The decision.
    pub outcome: ModeOutcome,
    /// Card FQ-56: the validated summary the decision compared against, when
    /// one was derived over the stream the gate settled on. Measurement only:
    /// the census prints it so a `Disagreed` row can be read, never applied.
    pub derived: Option<ResourceFunctionContract>,
}

/// Decide mode agreement for every contracted name over one preprocessed
/// translation unit.
///
/// This is the same decision the analyzer applies, exposed for measurement: the
/// census, the tests and the card report read it rather than a second
/// implementation.
///
/// A unit that defines **no** contracted name short-circuits, and the
/// short-circuit is *exact* rather than an approximation: with no contracted
/// name among the definitions, [`ModeAgreement::read`] classifies every one of
/// them `Undefined` whatever the derivation says, so deriving summaries for the
/// unit's other definitions cannot change a single row. The analyzer itself
/// still derives — it needs those summaries for its *undeclared* callees — but
/// the census does not, and without this a corpus-wide census pays a full W4
/// derivation per unit to produce rows that were settled by the definition list
/// alone.
#[must_use]
pub fn declared_mode_census(
    preprocessed: &str,
    contracts: &ResourceContracts,
) -> Vec<ModeAgreementRow> {
    let (tokens, conditionals) = super::tokenize_with_conditionals(preprocessed);
    // Card W45-PARENTHESISED-CALLEE: the stream the analysis reads.
    let (tokens, conditionals) = super::parenthesised_callee::normalise_owned(tokens, conditionals);
    // Card W45-SR5-SOUNDNESS: the escape the analysis applies.
    let tokens = super::reserved_spelling::escape_owned(tokens);
    let names = super::function_names(&tokens, &conditionals).definitions;
    let defined = names.iter().collect::<BTreeSet<_>>();
    if !contracts
        .functions()
        .keys()
        .any(|name| defined.contains(name))
    {
        let mut rows = contracts
            .functions()
            .keys()
            .map(|function| ModeAgreementRow {
                function: function.clone(),
                outcome: ModeOutcome::Undefined,
                derived: None,
            })
            .collect::<Vec<_>>();
        rows.sort();
        return rows;
    }
    let gate = ModeGate::apply(&tokens, &names, contracts);
    let mut rows = gate.agreement.rows();
    for row in &mut rows {
        row.derived = gate
            .agreement
            .refined(&row.function)
            .or_else(|| gate.derivation.inferred(&row.function))
            .cloned();
    }
    rows
}

/// The custody duty one declared parameter mode places on the **caller**.
///
/// This is the abstraction the comparison is taken in, and it is chosen so that
/// a difference is a difference *the caller can be wrong about*. Nullability,
/// the owner index of a `Stored`/`Removed` mode and the replaced parameter of a
/// `Reallocated` result are refinements within one duty: they change what the
/// caller must additionally prove, never which side holds the resource after
/// the call. They are therefore not *duty* contradictions here. Card FQ-56
/// still withdraws every one of them except nullability, through
/// [`mode_refinement`]; a nullability refinement keeps the existing
/// `SummaryConflict` as its only report (`LOADER-ABI-MODES-REFINEMENT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParameterDuty {
    /// The caller still holds the resource after the call: `Borrowed`, `Owned`.
    Retained,
    /// The caller's direct duty ends at the call, because the callee destroyed
    /// the resource, took it, or attached it to another of the caller's:
    /// `Released`, `Consumed`, `Stored`.
    Transferred,
    /// The callee writes fresh custody into the pointed-to slot: `Out`.
    Delivered,
    /// The callee detaches the resource from the aggregate that owned it and
    /// hands direct custody back: `Removed`.
    Restored,
}

impl ParameterDuty {
    const fn of(mode: ResourceParameterMode) -> Self {
        match mode {
            ResourceParameterMode::Borrowed | ResourceParameterMode::Owned { .. } => Self::Retained,
            ResourceParameterMode::Released { .. }
            | ResourceParameterMode::ReleasedIfHeap { .. }
            | ResourceParameterMode::Consumed { .. }
            | ResourceParameterMode::Stored { .. } => Self::Transferred,
            ResourceParameterMode::Out { .. } => Self::Delivered,
            ResourceParameterMode::Removed { .. } => Self::Restored,
        }
    }
}

/// The custody duty one declared result mode places on the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResultDuty {
    /// The call produces no custody the caller must account for.
    Absent,
    /// The call hands the caller custody it must account for: `Owned`,
    /// `Reallocated`.
    Produced,
}

impl ResultDuty {
    const fn of(mode: ResourceReturnMode) -> Self {
        match mode {
            // Card W43-LIBC-RESULT-ALIAS: a derived result owns nothing, so it
            // places no custody duty on the caller.
            ResourceReturnMode::None | ResourceReturnMode::Derived { .. } => Self::Absent,
            ResourceReturnMode::Owned { .. }
            | ResourceReturnMode::Reallocated { .. }
            | ResourceReturnMode::Removed { .. }
            | ResourceReturnMode::ArenaOrOwned { .. } => Self::Produced,
        }
    }
}

/// Whether a validated summary contradicts a declared contract, and how.
///
/// The result is `None` for equality, for any difference inside one duty, and
/// for a summary whose parameter vector this pass cannot line up with the
/// declaration's — a length difference is a statement about the *signature*,
/// which is card LOADER-ABI's gate and is already decided there for a function
/// this unit defines, a definition being a declaration.
///
/// The parameter refusal is reported in preference to the result one when both
/// hold, so the key is a function of the pair rather than of iteration order.
///
/// Public because it is the whole relation: the tests decide it row by row and
/// the Lean namespace `QCore.DeclaredModeAgreement` decides the same finite
/// duty domain independently, with both sides' verdicts tied by a digest.
#[must_use]
pub fn mode_contradiction(
    declared: &ResourceFunctionContract,
    derived: &ResourceFunctionContract,
) -> Option<ModeRefusal> {
    if declared.parameters.len() == derived.parameters.len()
        && declared
            .parameters
            .iter()
            .zip(&derived.parameters)
            .any(|(declared, derived)| ParameterDuty::of(*declared) != ParameterDuty::of(*derived))
    {
        return Some(ModeRefusal::ParameterCustodyContradiction);
    }
    if ResultDuty::of(declared.result) != ResultDuty::of(derived.result) {
        return Some(ModeRefusal::ResultCustodyContradiction);
    }
    None
}

/// A parameter mode with its nullability erased: the projection under which a
/// difference is a *nullability refinement* exactly when the projections agree.
const fn without_nullability(mode: ResourceParameterMode) -> ResourceParameterMode {
    match mode {
        ResourceParameterMode::Borrowed => ResourceParameterMode::Borrowed,
        ResourceParameterMode::Owned { .. } => ResourceParameterMode::Owned { nullable: false },
        ResourceParameterMode::Consumed { .. } => {
            ResourceParameterMode::Consumed { nullable: false }
        }
        ResourceParameterMode::Released { .. } => {
            ResourceParameterMode::Released { nullable: false }
        }
        ResourceParameterMode::ReleasedIfHeap { .. } => {
            ResourceParameterMode::ReleasedIfHeap { nullable: false }
        }
        ResourceParameterMode::Out { .. } => ResourceParameterMode::Out { nullable: false },
        ResourceParameterMode::Stored {
            owner_parameter, ..
        } => ResourceParameterMode::Stored {
            owner_parameter,
            nullable: false,
        },
        ResourceParameterMode::Removed {
            owner_parameter, ..
        } => ResourceParameterMode::Removed {
            owner_parameter,
            nullable: false,
        },
    }
}

/// A result mode with its nullability erased. A `Derived` result keeps its
/// base parameter, extent and `const_dropped` mark: only `nullable` is erased.
const fn result_without_nullability(mode: ResourceReturnMode) -> ResourceReturnMode {
    match mode {
        ResourceReturnMode::None => ResourceReturnMode::None,
        ResourceReturnMode::Owned { .. } => ResourceReturnMode::Owned { nullable: false },
        ResourceReturnMode::Removed { parameter, .. } => ResourceReturnMode::Removed {
            parameter,
            nullable: false,
        },
        ResourceReturnMode::Reallocated { parameter, .. } => ResourceReturnMode::Reallocated {
            parameter,
            nullable: false,
        },
        ResourceReturnMode::Derived {
            parameter,
            extent,
            const_dropped,
            ..
        } => ResourceReturnMode::Derived {
            parameter,
            extent,
            nullable: false,
            const_dropped,
        },
        ResourceReturnMode::ArenaOrOwned { arena_param, .. } => ResourceReturnMode::ArenaOrOwned {
            arena_param,
            nullable: false,
        },
    }
}

/// Card **FQ-56** (`LOADER-ABI-MODES-CORPUS-PROPERTY`): whether a validated
/// summary differs from the declaration **inside one duty in something other
/// than nullability**.
///
/// Constraint 8 kept every refinement inside one duty out of the withdrawal,
/// and that was sound only because every derivable comparison in the pinned
/// corpus measured a nullability refinement. This predicate turns that corpus
/// property into a decision: a nullability-only difference still never
/// withdraws (the `rd_kafka_mem_free` precedent: a faithful `nullable` release
/// against W4's `nonnull` seed), and every other difference in the mode
/// vectors does. The parameter half, like [`mode_contradiction`]'s, decides
/// nothing across an arity difference; the result half is always decided.
///
/// Only the parameter and result **modes** are compared. The auxiliary clauses
/// a contract carries beside them (kinds, container effects, counted users,
/// confined writes, …) are outside this relation, as they are outside the duty
/// relation; a difference there stays [`ModeOutcome::Disagreed`].
#[must_use]
pub fn mode_refinement(
    declared: &ResourceFunctionContract,
    derived: &ResourceFunctionContract,
) -> bool {
    let parameters = declared.parameters.len() == derived.parameters.len()
        && declared
            .parameters
            .iter()
            .zip(&derived.parameters)
            .any(|(declared, derived)| {
                without_nullability(*declared) != without_nullability(*derived)
            });
    parameters
        || result_without_nullability(declared.result) != result_without_nullability(derived.result)
}

/// The mode gate's whole decision: a duty contradiction
/// ([`mode_contradiction`], reported in preference), else a refinement other
/// than nullability ([`mode_refinement`]), else nothing.
///
/// The Lean namespace `QCore.DeclaredModeAgreement` decides the same relation
/// (`decision`) over a finite domain tied to the Rust test by a checksum, and
/// proves that every admitted pair of equal arity differs in nullability only.
#[must_use]
pub fn mode_withdrawal(
    declared: &ResourceFunctionContract,
    derived: &ResourceFunctionContract,
) -> Option<ModeRefusal> {
    mode_contradiction(declared, derived).or_else(|| {
        mode_refinement(declared, derived).then_some(ModeRefusal::RefinementContradiction)
    })
}

/// Card **FQ-56** (`LOADER-ABI-MODES-REFINEMENT-ORDERING`): the summary the
/// gate compares a declared `Derived` result against when the ordinary W4
/// summary's result is `None`.
///
/// The ordinary routes publish `None` for a body that returns a member read of
/// a borrowed formal (`return ins->alias;`): the read carries no custody, so
/// the summary states none, and rule 36's `Derived` refinement of that neutral
/// result is suppressed for a declared function (card R135-3, so that a
/// declared `None` is never overridden). Comparing a declared `Derived` result
/// against that `None` measures the suppression, not the body. Here, and only
/// for a declared `Derived` result over a derived `None`, the gate asks the
/// same validated derived-result route for the body's result
/// ([`crate::legacy_summary::derived_result_refinement`]) and compares against
/// the ordinary summary with that result in place of `None`. The parameter
/// modes and every other clause are the ordinary summary's.
///
/// Fail-closed boundary: when the route publishes nothing — a body returning a
/// fresh allocation, another object, a released base, a join of two formals —
/// the comparison is against `None` and the declaration is withdrawn exactly as
/// before. A name whose record may have read its own declaration back (U7, a
/// recursive component a declaration governs) is never refined. The refined
/// summary is compared, never installed or applied, so it can only *admit* a
/// declaration the base gate (duty relation only) also admitted: the result
/// duty of `None` and of `Derived` is the same (`Absent`).
fn refined_summary(
    tokens: &[Token],
    name: &str,
    derivation: &CustodyDerivation,
    declared: &ResourceFunctionContract,
    derived: &ResourceFunctionContract,
) -> Option<ResourceFunctionContract> {
    if !alternative_consulted(declared, derived) || derivation.self_dependent(name) {
        return None;
    }
    let alternative = crate::contract_dependencies::unrecorded(|| {
        crate::legacy_summary::derived_result_refinement(
            tokens,
            name,
            derivation.environment(),
            derived,
        )
    })?
    .result;
    let refined = compared_summary(declared, derived, Some(alternative));
    (refined != *derived).then_some(refined)
}

/// Whether the gate consults the derived-result route at all: a declared
/// `Derived` result over an ordinary `None` result, and nothing else.
fn alternative_consulted(
    declared: &ResourceFunctionContract,
    derived: &ResourceFunctionContract,
) -> bool {
    matches!(declared.result, ResourceReturnMode::Derived { .. })
        && derived.result == ResourceReturnMode::None
}

/// Card **FQ-56** (`LOADER-ABI-MODES-REFINEMENT-ORDERING`): the summary the
/// mode gate compares `declared` against, given the validated derived-result
/// route's result `alternative` for the same body (`None` when the route
/// publishes nothing).
///
/// The ordinary summary, except that its `None` result is replaced by a
/// `Derived` alternative exactly when the declaration's own result is
/// `Derived`. Any other alternative — `Owned`, `Reallocated`, `Removed`,
/// `None` — and every other pair leave it unchanged, so the gate's decision
/// differs from [`mode_withdrawal`] over the ordinary summary on that one arm
/// only, and never on a duty contradiction (`Derived` and `None` share the
/// `Absent` result duty) or on a parameter.
///
/// Lean `QCore.DeclaredModeAgreement.compared`, tied to the Rust test by the
/// checksum `the_compared_checksum_is_pinned`.
#[must_use]
pub fn compared_summary(
    declared: &ResourceFunctionContract,
    derived: &ResourceFunctionContract,
    alternative: Option<ResourceReturnMode>,
) -> ResourceFunctionContract {
    let mut compared = derived.clone();
    if alternative_consulted(declared, derived)
        && let Some(result @ ResourceReturnMode::Derived { .. }) = alternative
    {
        compared.result = result;
    }
    compared
}

/// Card **FQ-67** (`BORROWED-RESULT-SUMMARY-CONFLICT`): whether the defining
/// function's own row records a `SummaryConflict` between `declared` and the
/// validated ordinary summary `derived`, given the validated derived-result
/// route's result `alternative` for the same body.
///
/// The comparison is the one W4 always made — the custody projections must be
/// **equal**, nullability included — except that it is taken against
/// [`compared_summary`], so a declared `Derived` result over an ordinary `None`
/// result agrees exactly when the route publishes that same `Derived` result.
/// It differs from the unrefined comparison on that one arm only: every other
/// pair, every duty contradiction, every parameter difference and every route
/// result that is not equal to the declaration keeps the conflict, and the
/// absence of a route result is never read as agreement.
///
/// Lean `QCore.DeclaredModeAgreement.summaryConflict`, tied to the Rust test by
/// the checksum `the_conflict_checksum_is_pinned`.
#[must_use]
pub fn summary_conflicts(
    declared: &ResourceFunctionContract,
    derived: &ResourceFunctionContract,
    alternative: Option<ResourceReturnMode>,
) -> bool {
    declared.custody_projection()
        != compared_summary(declared, derived, alternative).custody_projection()
}

/// Card **FQ-67**: the validated derived-result route's result for `name`'s
/// body, consulted only where [`summary_conflicts`] can read it (a declared
/// `Derived` result over an ordinary `None`) and never for a record that may
/// have read its own declaration back (`self_dependent`, U7). Consultation is
/// not recorded as a dependency of any row, exactly as for the mode gate.
pub(crate) fn conflict_alternative(
    tokens: &[Token],
    name: &str,
    environment: &ResourceContracts,
    declared: &ResourceFunctionContract,
    derived: &ResourceFunctionContract,
    self_dependent: bool,
) -> Option<ResourceReturnMode> {
    if self_dependent || !alternative_consulted(declared, derived) {
        return None;
    }
    crate::contract_dependencies::unrecorded(|| {
        crate::legacy_summary::derived_result_refinement(tokens, name, environment, derived)
    })
    .map(|refined| refined.result)
}

#[path = "legacy_declared_scalar_store.rs"]
mod scalar_store;

/// The mode agreement decision for one translation unit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ModeAgreement {
    /// Contracted names withdrawn for this unit, with the reason.
    withdrawn: BTreeMap<String, ModeRefusal>,
    /// Contracted names whose derived summary reads as the declaration does.
    agreed: BTreeSet<String>,
    /// Contracted names whose derived summary differs without contradicting.
    disagreed: BTreeSet<String>,
    /// Contracted names defined here for which no validated summary exists.
    no_summary: BTreeSet<String>,
    /// Contracted names this unit does not define.
    undefined: BTreeSet<String>,
    /// Card FQ-56: the refined summary ([`refined_summary`]) a declared
    /// `Derived` result was compared against, where one was derived.
    /// Measurement only: never installed or applied.
    refined: BTreeMap<String, ResourceFunctionContract>,
}

impl ModeAgreement {
    /// Card FQ-56: the refined summary `function` was compared against, if
    /// the comparison used one.
    pub(crate) fn refined(&self, function: &str) -> Option<&ResourceFunctionContract> {
        self.refined.get(function)
    }

    /// Card W45-REFUTED-CONTRACT-WITHDRAWAL: the names this gate withdrew,
    /// which keep this gate's own refusal key in their unit.
    pub(crate) fn withdrawn_names(&self) -> impl Iterator<Item = &String> {
        self.withdrawn.keys()
    }

    /// Every decision, as census rows.
    fn rows(&self) -> Vec<ModeAgreementRow> {
        let mut rows = Vec::new();
        let mut push = |function: &String, outcome: ModeOutcome| {
            rows.push(ModeAgreementRow {
                function: function.clone(),
                outcome,
                derived: None,
            });
        };
        for (function, refusal) in &self.withdrawn {
            push(function, ModeOutcome::Contradicted(*refusal));
        }
        for function in &self.agreed {
            push(function, ModeOutcome::Agreed);
        }
        for function in &self.disagreed {
            push(function, ModeOutcome::Disagreed);
        }
        for function in &self.no_summary {
            push(function, ModeOutcome::NoSummary);
        }
        for function in &self.undefined {
            push(function, ModeOutcome::Undefined);
        }
        rows.sort();
        rows
    }

    /// Classify every contracted name against one settled derivation.
    fn read(
        tokens: &[Token],
        derivation: &CustodyDerivation,
        names: &[String],
        contracts: &ResourceContracts,
        carried: &BTreeMap<String, ModeRefusal>,
    ) -> Self {
        let defined = names.iter().collect::<BTreeSet<_>>();
        let mut agreement = Self {
            withdrawn: carried.clone(),
            ..Self::default()
        };
        for (name, declared) in contracts.functions() {
            if agreement.withdrawn.contains_key(name) {
                continue;
            }
            if !defined.contains(name) {
                agreement.undefined.insert(name.clone());
                continue;
            }
            let Some(derived) = derivation.inferred(name) else {
                if reaches_unread_member_base(tokens, name, &defined, derivation, contracts)
                    && !scalar_store::keeps_a_borrowing_declaration(
                        tokens, name, declared, contracts,
                    )
                {
                    agreement
                        .withdrawn
                        .insert(name.clone(), ModeRefusal::UnreadBaseNoSummary);
                } else {
                    agreement.no_summary.insert(name.clone());
                }
                continue;
            };
            let refined = refined_summary(tokens, name, derivation, declared, derived);
            if let Some(refined) = &refined {
                agreement.refined.insert(name.clone(), refined.clone());
            }
            let derived = refined.as_ref().unwrap_or(derived);
            match mode_withdrawal(declared, derived) {
                Some(refusal) => {
                    agreement.withdrawn.insert(name.clone(), refusal);
                }
                None if declared == derived => {
                    agreement.agreed.insert(name.clone());
                }
                None => {
                    agreement.disagreed.insert(name.clone());
                }
            }
        }
        agreement
    }

    /// Rewrite every call site of a withdrawn callee so that the rest of the
    /// analyzer sees an uncontracted, *named* callee.
    ///
    /// `None` means the stream is unchanged. The call-position rule is card
    /// LOADER-ABI's, reused rather than restated.
    ///
    /// **A withdrawn function's own recursive call is exempt**, and the
    /// exemption is load-bearing rather than an optimisation. Rewriting it
    /// changes the body the derivation reads, so the very summary that convicted
    /// the declaration stops being derivable, and with it the `SummaryConflict`
    /// that keeps the defining function `Unknown` with its per-exit claims
    /// wiped. A fail-closed pin from card C03-NFR
    /// (`assumed_neutral_refuses_every_body_that_carries_an_effect`) measured
    /// exactly that and was not weakened.
    ///
    /// The exemption costs nothing that the withdrawal exists to buy: the
    /// withdrawal stops *callers* trusting an interface the body contradicts,
    /// and a function's own recursive call is not a caller trusting it — it is
    /// the evidence. The defining function is already `Unknown` on the conflict,
    /// so nothing about it is trusted either way, and every genuine caller,
    /// including a mutually recursive one, is still rewritten.
    pub(crate) fn withdraw_call_sites(&self, tokens: &[Token]) -> Option<Vec<Token>> {
        if self.withdrawn.is_empty() {
            return None;
        }
        let exempt = self
            .withdrawn
            .keys()
            .filter_map(|name| own_body_range(tokens, name).map(|range| (name.clone(), range)))
            .collect::<BTreeMap<_, _>>();
        let mut rewritten: Option<Vec<Token>> = None;
        for index in 0..tokens.len() {
            if tokens.get(index + 1).is_none_or(|token| token.text != "(") {
                continue;
            }
            let name = &tokens[index].text;
            let Some(refusal) = self.withdrawn.get(name).copied() else {
                continue;
            };
            if !super::declared_abi::is_call_position(tokens, index) {
                continue;
            }
            if exempt
                .get(name)
                .is_some_and(|(start, end)| index > *start && index < *end)
            {
                continue;
            }
            let target = rewritten.get_or_insert_with(|| tokens.to_vec());
            target[index].text = format!(
                "{WITHDRAWN_PREFIX}{}{WITHDRAWN_SEPARATOR}{}",
                refusal.token(),
                tokens[index].text
            );
        }
        rewritten
    }
}

/// The token range of `function`'s own body in this unit, if it defines one.
fn own_body_range(tokens: &[Token], function: &str) -> Option<(usize, usize)> {
    let (open, _) = super::find_function_body(tokens, function)?;
    let close = super::matching(tokens, open, "{", "}")?;
    Some((open, close))
}

/// Classification of the token immediately preceding a `.` or `->` member
/// selection in a function body (card **DECLARED-BODY-UNREAD-BASE-KEEPS-CONTRACT**).
///
/// Mirrors `QCore.DeclaredBodyUnreadBase.MemberBaseKind`, tied by the pinned
/// checksum `the_unread_base_checksum_is_pinned`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberBaseKind {
    /// Plain identifier (`p->f`, `s.f`, `a->b->c`): ordinary base.
    Ident,
    /// Closing parenthesis (`(*p).f`, `(p)->f`, `((T *)p)->f`, `f()->f`,
    /// `(c ? a : b)->f`, `(&s)->f`, `(p + 1)->f`): unread base.
    CloseParen,
    /// Closing bracket of an array/pointer subscript (`c[0].f`, `p[i]->f`,
    /// `f()[0].f`, `a[i][j].f`): unread base.
    SubscriptClose,
    /// Closing bracket of a C99 designated initializer (`{ [0].f = 1 }`):
    /// not a subscript member read.
    DesignatorClose,
    /// Closing brace of a compound literal (`(struct s){0}.f`): unread base.
    CloseBrace,
    /// Postfix increment/decrement (`p++->f`, `p--->f`): unread base.
    PostfixIncDec,
    /// Anything else (e.g. `{ .f = 1 }` designated initializer or start of
    /// slice): not an unread member base.
    Other,
}

impl MemberBaseKind {
    /// Every base kind, in declaration order matching Lean `allBaseKinds`.
    pub const ALL: [Self; 7] = [
        Self::Ident,
        Self::CloseParen,
        Self::SubscriptClose,
        Self::DesignatorClose,
        Self::CloseBrace,
        Self::PostfixIncDec,
        Self::Other,
    ];

    /// Whether a member selection preceded by this token class reads through
    /// an unread base. Mirrors `QCore.DeclaredBodyUnreadBase.isUnreadBase`.
    #[must_use]
    pub const fn is_unread(self) -> bool {
        matches!(
            self,
            Self::CloseParen | Self::SubscriptClose | Self::CloseBrace | Self::PostfixIncDec
        )
    }
}

/// Classify the token immediately before a member selection at `at` in `body`.
fn classify_member_base(body: &[Token], at: usize) -> MemberBaseKind {
    let Some(prev_idx) = at.checked_sub(1) else {
        return MemberBaseKind::Other;
    };
    let prev = body[prev_idx].text.as_str();
    if super::is_identifier(prev) {
        return MemberBaseKind::Ident;
    }
    match prev {
        ")" => MemberBaseKind::CloseParen,
        "]" => {
            let mut depth = 0usize;
            let opener = (0..=prev_idx).rev().find(|&k| {
                match body[k].text.as_str() {
                    "]" => depth += 1,
                    "[" => depth -= 1,
                    _ => {}
                }
                depth == 0
            });
            let Some(open) = opener else {
                return MemberBaseKind::SubscriptClose;
            };
            let before_open = open.checked_sub(1).map(|k| body[k].text.as_str());
            if before_open.is_some_and(|t| super::is_identifier(t) || matches!(t, ")" | "]")) {
                MemberBaseKind::SubscriptClose
            } else {
                MemberBaseKind::DesignatorClose
            }
        }
        "}" => MemberBaseKind::CloseBrace,
        "+" | "-" if prev_idx >= 1 && body[prev_idx - 1].text == prev => {
            MemberBaseKind::PostfixIncDec
        }
        _ => MemberBaseKind::Other,
    }
}

/// Whether `body` contains a member selection (`.` or `->`) through an unread
/// base.
fn tokens_have_unread_member_base(body: &[Token]) -> bool {
    for i in 0..body.len() {
        let is_member = match body[i].text.as_str() {
            "." => body
                .get(i + 1)
                .is_some_and(|t| super::is_identifier(&t.text)),
            "-" => {
                body.get(i + 1).is_some_and(|t| t.text == ">")
                    && body
                        .get(i + 2)
                        .is_some_and(|t| super::is_identifier(&t.text))
            }
            _ => false,
        };
        if is_member && classify_member_base(body, i).is_unread() {
            return true;
        }
    }
    false
}

/// Whether `function`'s own body in `tokens` contains a member selection
/// through an unread base.
fn body_has_unread_member_base(tokens: &[Token], function: &str) -> bool {
    let Some((open, close)) = own_body_range(tokens, function) else {
        return false;
    };
    tokens_have_unread_member_base(&tokens[open + 1..close])
}

/// Card **DECLARED-BODY-UNREAD-BASE-KEEPS-CONTRACT**: whether `function` (a
/// defined declared function in this unit for which no route derived a
/// validated summary) reads a member through an unread base in its own body,
/// or reaches a defined, undeclared, unsummarised in-unit callee that does.
fn reaches_unread_member_base(
    tokens: &[Token],
    function: &str,
    defined: &BTreeSet<&String>,
    derivation: &CustodyDerivation,
    contracts: &ResourceContracts,
) -> bool {
    let candidates: BTreeSet<String> = defined.iter().map(|s| (*s).clone()).collect();
    let mut visited = BTreeSet::new();
    let mut work = vec![function.to_owned()];
    while let Some(current) = work.pop() {
        if !visited.insert(current.clone()) {
            continue;
        }
        if body_has_unread_member_base(tokens, &current) {
            return true;
        }
        for callee in super::direct_calls(tokens, &current, &candidates) {
            if visited.contains(&callee) {
                continue;
            }
            let is_declared = contracts.contract(&callee).is_some()
                || contracts.relational_contract(&callee).is_some()
                || contracts.retaining().contains_key(&callee)
                || contracts.has_guarded_interface(&callee);
            if !is_declared && derivation.inferred(&callee).is_none() {
                work.push(callee);
            }
        }
    }
    false
}

/// The settled result of the gate: the decision, the stream every consumer
/// below must read, and the derivation that decided it.
///
/// The derivation is handed back rather than recomputed: the whole-unit pass
/// needs one anyway, so the common no-contradiction path costs exactly what it
/// cost before this card.
pub(crate) struct ModeGate {
    pub(crate) agreement: ModeAgreement,
    /// `None` when no call site was rewritten.
    pub(crate) tokens: Option<Vec<Token>>,
    /// The derivation over the stream this gate settled on.
    pub(crate) derivation: CustodyDerivation,
}

impl ModeGate {
    /// Grow the withdrawn set to a fixed point over `tokens`.
    ///
    /// Each round derives summaries over the original stream with the whole
    /// accumulated withdrawal applied, so a round never *un*-withdraws. The set
    /// only grows and is bounded by the number of contracted names, so the loop
    /// settles; the bound is written out rather than left implicit.
    pub(crate) fn apply(tokens: &[Token], names: &[String], contracts: &ResourceContracts) -> Self {
        // One round: apply the accumulated withdrawal to the *original* stream,
        // derive over the result, and classify every contracted name against it.
        let round = |carried: &BTreeMap<String, ModeRefusal>| {
            let staged = ModeAgreement {
                withdrawn: carried.clone(),
                ..ModeAgreement::default()
            };
            let rewritten = staged.withdraw_call_sites(tokens);
            let derivation =
                derive_custody_summaries(rewritten.as_deref().unwrap_or(tokens), names, contracts);
            let stream = rewritten.as_deref().unwrap_or(tokens);
            let agreement = ModeAgreement::read(stream, &derivation, names, contracts, carried);
            Self {
                agreement,
                tokens: rewritten,
                derivation,
            }
        };
        let mut carried: BTreeMap<String, ModeRefusal> = BTreeMap::new();
        // Each iteration that continues adds at least one name to a set bounded
        // by the contracted names, so the loop settles; the bound is written out
        // rather than left implicit in the loop's shape. Falling out of it
        // settles on the last round, which keeps every name found so far
        // withdrawn — the refusing direction.
        let rounds = contracts.functions().len();
        let mut settled = round(&carried);
        for _ in 0..rounds {
            if settled.agreement.withdrawn.len() == carried.len() {
                return settled;
            }
            carried = settled.agreement.withdrawn.clone();
            settled = round(&carried);
        }
        settled
    }
}
