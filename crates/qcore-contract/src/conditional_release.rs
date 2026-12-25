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

//! Card U15 (§C04.25.2): Return-Correlated Conditional Destructor
//! (`resource_released_on_return(p, op, val, nullable|nonnull)`).
//!
//! Models contract clauses, validation, and fail-closed branch evaluation for
//! error-returning destructors such as `flb_tls_session_destroy`
//! (`src/tls/flb_tls.c:1553-1570`, which frees `session` iff returning `0` and
//! skips `flb_free(session)` when returning `-1`) and sibling destructors that
//! release parameter `p` iff the integer return value satisfies `op val`.
//!
//! The decision functions [`eval_cmp`], [`classify_return`],
//! [`decide_release`], [`evaluate_branch_verdict`], [`evaluate_call_site`],
//! [`join_verdict`], and [`join_branches`] mirror `QCore.ConditionalRelease`
//! (`proof/QCore/ConditionalRelease.lean`); their decision vectors are
//! single-sourced in
//! `crates/qcore-c-gateway/tests/vectors/conditional_release.vectors.json`.

use std::fmt;

/// Canonical predicate name in `.qcore` / `.qv` contract clauses for §C04.25.2
/// return-correlated conditional destructors.
pub const PREDICATE_NAME: &str = "resource_released_on_return";

/// Integer comparison operator declared by
/// `resource_released_on_return(p, eq|ne|ge|gt|le|lt, val, nullable|nonnull)`,
/// mirroring `QCore.ConditionalRelease.CmpOp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CmpOp {
    Eq,
    Ne,
    Ge,
    Gt,
    Le,
    Lt,
}

impl CmpOp {
    /// Evaluate `actual op threshold`, mirroring
    /// `QCore.ConditionalRelease.evalCmp`.
    pub const fn eval(self, actual: i64, threshold: i64) -> bool {
        eval_cmp(self, actual, threshold)
    }

    /// Exact boolean negation of this comparison operator, mirroring
    /// `QCore.ConditionalRelease.negateCmp`.
    pub const fn negate(self) -> Self {
        match self {
            Self::Eq => Self::Ne,
            Self::Ne => Self::Eq,
            Self::Ge => Self::Lt,
            Self::Lt => Self::Ge,
            Self::Gt => Self::Le,
            Self::Le => Self::Gt,
        }
    }
}

/// Nullability mode declared by
/// `resource_released_on_return(p, op, val, nullable|nonnull)`, mirroring
/// `QCore.ConditionalRelease.Nullability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Nullability {
    /// `p` may be `NULL` on entry (`NULL` is a `NoOp`).
    Nullable,
    /// `p` must be non-null on entry (`NULL` is an `UnsafeViolation`).
    Nonnull,
}

/// Path-condition knowledge of the destructor's integer return value relative
/// to its release predicate `(op, val)` on a caller branch, mirroring
/// `QCore.ConditionalRelease.ReturnKnowledge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReturnKnowledge {
    /// Caller branch proves `ret op val` holds (destructor freed `p`).
    MatchesRelease,
    /// Caller branch proves `ret op val` does not hold (destructor kept `p`).
    NegatesRelease,
    /// Caller did not test the return value against the release predicate.
    Untested,
}

/// Entry custody/liveness state of parameter `p` at the destructor call site,
/// mirroring `QCore.ConditionalRelease.ParamState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParamState {
    /// `p` is a live caller-owned allocation.
    LiveOwned,
    /// `p` is provably `NULL`.
    NullPtr,
    /// `p` has already been released (calling destructor again is double-free).
    Released,
    /// `p`'s ownership or liveness state cannot be proved (fail-closed).
    Unknown,
}

/// Post-call custody disposition of parameter `p` on a branch, mirroring
/// `QCore.ConditionalRelease.ReleaseOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReleaseOutcome {
    /// Destructor released `p`; caller must not free `p` again.
    Released,
    /// Destructor did not release `p`; caller retains ownership and must free `p`.
    StillOwned,
    /// `p` was `NULL` under `nullable`; no allocation was freed or retained.
    NoOp,
    /// Precondition or memory violation (double-free on `released`, or `NULL`
    /// passed to a `nonnull` destructor).
    UnsafeViolation,
    /// Fail-closed refusal because `p` is unknown or return value is untested.
    RefuseUnknown,
}

/// Post-call action taken by the caller on parameter `p` along a branch,
/// mirroring `QCore.ConditionalRelease.CallerAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallerAction {
    /// Caller does not free `p` on this branch.
    DoesNotFree,
    /// Caller frees `p` (fallback free or retry destructor) on this branch.
    FreesParam,
}

/// Three-value safety verdict ordered `Safe < Unknown < Unsafe` (§L21.2),
/// mirroring `QCore.ConditionalRelease.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
    Unsafe,
}

/// Parsed and validated
/// `resource_released_on_return(p, op, val, nullable|nonnull)` clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ConditionalReleaseClause {
    /// Zero-based index of the pointer parameter in the declaration's parameter list.
    pub param_index: usize,
    /// Comparison operator against the integer return value.
    pub op: CmpOp,
    /// Integer threshold compared against the return value.
    pub threshold: i64,
    /// Declared nullability of `p` (`nullable` or `nonnull`).
    pub nullability: Nullability,
}

/// Validation and parse errors for
/// `resource_released_on_return(p, op, val, nullable|nonnull)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConditionalReleaseError {
    /// `param_names` and `param_types` had different lengths.
    ParameterSignatureMismatch { names: usize, types: usize },
    /// The clause text did not have the expected `resource_released_on_return(...)` form.
    MalformedClause(String),
    /// The clause named a different predicate.
    UnexpectedPredicate(String),
    /// Wrong number of arguments (expected 4: `param`, `op`, `val`, `nullable|nonnull`).
    WrongArity { expected: usize, got: usize },
    /// The named parameter does not exist in the declaration.
    UnknownParameter(String),
    /// The named parameter is not a depth-one pointer type (`ptr<mut, ...>` or `ptr<const, ...>`).
    NonPointerParameter { name: String, ty: String },
    /// The declaration's return type is not an integer scalar type.
    NonIntegerReturnType(String),
    /// The comparison operator was not one of `eq|ne|ge|gt|le|lt`.
    InvalidComparisonOp(String),
    /// The threshold value was not a valid signed 64-bit integer literal.
    InvalidThreshold(String),
    /// The nullability argument was neither `nullable` nor `nonnull`.
    InvalidNullability(String),
}

impl fmt::Display for ConditionalReleaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed conditional-release clause: `{text}`")
            }
            Self::UnexpectedPredicate(pred) => {
                write!(f, "expected predicate `{PREDICATE_NAME}`, found `{pred}`")
            }
            Self::WrongArity { expected, got } => write!(
                f,
                "`{PREDICATE_NAME}` expects {expected} arguments, got {got}"
            ),
            Self::UnknownParameter(name) => write!(f, "unknown parameter `{name}`"),
            Self::NonPointerParameter { name, ty } => write!(
                f,
                "parameter `{name}` must have a depth-one pointer type, not `{ty}`"
            ),
            Self::NonIntegerReturnType(ty) => write!(
                f,
                "`{PREDICATE_NAME}` requires an integer return type, not `{ty}`"
            ),
            Self::InvalidComparisonOp(raw) => write!(
                f,
                "invalid comparison operator `{raw}` (expected one of `eq`, `ne`, `ge`, `gt`, `le`, `lt`)"
            ),
            Self::InvalidThreshold(raw) => write!(
                f,
                "invalid integer threshold `{raw}` (expected signed integer literal)"
            ),
            Self::InvalidNullability(raw) => write!(
                f,
                "invalid nullability `{raw}` (expected `nullable` or `nonnull`)"
            ),
        }
    }
}

impl std::error::Error for ConditionalReleaseError {}

/// Returns `true` iff `ty` is a depth-one `.qcore` pointer type (`ptr<mut, T>`
/// or `ptr<const, T>` where `T` is not itself a `ptr<...>`).
fn is_depth_one_pointer_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    let Some(inner) = trimmed
        .strip_prefix("ptr<")
        .and_then(|rest| rest.strip_suffix('>'))
    else {
        return false;
    };
    let Some((qual, pointee)) = inner.split_once(',') else {
        return false;
    };
    let qual = qual.trim();
    let pointee = pointee.trim();
    if qual != "mut" && qual != "const" {
        return false;
    }
    if pointee.is_empty() || pointee.starts_with("ptr<") {
        return false;
    }
    true
}

/// Returns `true` iff `ty` is a supported integer scalar return type.
fn is_integer_return_type(ty: &str) -> bool {
    matches!(
        ty.trim(),
        "i8" | "i16"
            | "i32"
            | "i64"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "usize"
            | "int"
            | "c_int"
            | "ssize_t"
            | "size_t"
    )
}

/// Strip an optional `ensures normal` prefix and trailing `;` from a clause.
fn strip_clause_envelope(text: &str) -> &str {
    let mut s = text.trim();
    if let Some(without_semi) = s.strip_suffix(';') {
        s = without_semi.trim();
    }
    if let Some(after_ensures) = s.strip_prefix("ensures")
        && after_ensures.starts_with(char::is_whitespace)
    {
        let after_ws = after_ensures.trim_start();
        if let Some(after_normal) = after_ws.strip_prefix("normal")
            && after_normal.starts_with(char::is_whitespace)
        {
            return after_normal.trim_start();
        }
    }
    s
}

/// Parse a comparison operator keyword (`eq|ne|ge|gt|le|lt`), failing closed on
/// any other spelling.
pub fn parse_cmp_op(raw: &str) -> Result<CmpOp, ConditionalReleaseError> {
    match raw.trim() {
        "eq" => Ok(CmpOp::Eq),
        "ne" => Ok(CmpOp::Ne),
        "ge" => Ok(CmpOp::Ge),
        "gt" => Ok(CmpOp::Gt),
        "le" => Ok(CmpOp::Le),
        "lt" => Ok(CmpOp::Lt),
        other => Err(ConditionalReleaseError::InvalidComparisonOp(
            other.to_owned(),
        )),
    }
}

/// Parse a nullability keyword (`nullable` or `nonnull`), failing closed on any
/// other spelling.
pub fn parse_nullability(raw: &str) -> Result<Nullability, ConditionalReleaseError> {
    match raw.trim() {
        "nullable" => Ok(Nullability::Nullable),
        "nonnull" => Ok(Nullability::Nonnull),
        other => Err(ConditionalReleaseError::InvalidNullability(
            other.to_owned(),
        )),
    }
}

/// Parse and validate a
/// `resource_released_on_return(p, eq|ne|ge|gt|le|lt, val, nullable|nonnull)`
/// clause (either bare predicate or `ensures normal ...;`) against a
/// declaration's parameter names, parameter types, and return type.
pub fn parse_conditional_release_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
    return_type: &str,
) -> Result<ConditionalReleaseClause, ConditionalReleaseError> {
    if param_names.len() != param_types.len() {
        return Err(ConditionalReleaseError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    if !is_integer_return_type(return_type) {
        return Err(ConditionalReleaseError::NonIntegerReturnType(
            return_type.trim().to_owned(),
        ));
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(ConditionalReleaseError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(ConditionalReleaseError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != PREDICATE_NAME {
        return Err(ConditionalReleaseError::UnexpectedPredicate(
            predicate.to_owned(),
        ));
    }

    let args_str = &body[open_idx + 1..body.len() - 1];
    let args: Vec<&str> = if args_str.trim().is_empty() {
        Vec::new()
    } else {
        args_str.split(',').map(str::trim).collect()
    };
    if args.len() != 4 {
        return Err(ConditionalReleaseError::WrongArity {
            expected: 4,
            got: args.len(),
        });
    }

    let param_name = args[0];
    let op_raw = args[1];
    let threshold_raw = args[2];
    let nullability_raw = args[3];

    if param_name.is_empty() {
        return Err(ConditionalReleaseError::MalformedClause(text.to_owned()));
    }

    let param_index = param_names
        .iter()
        .position(|&name| name == param_name)
        .ok_or_else(|| ConditionalReleaseError::UnknownParameter(param_name.to_owned()))?;

    let param_ty = param_types[param_index];
    if !is_depth_one_pointer_type(param_ty) {
        return Err(ConditionalReleaseError::NonPointerParameter {
            name: param_name.to_owned(),
            ty: param_ty.to_owned(),
        });
    }

    let op = parse_cmp_op(op_raw)?;
    let threshold = threshold_raw
        .parse::<i64>()
        .map_err(|_| ConditionalReleaseError::InvalidThreshold(threshold_raw.to_owned()))?;
    let nullability = parse_nullability(nullability_raw)?;

    Ok(ConditionalReleaseClause {
        param_index,
        op,
        threshold,
        nullability,
    })
}

/// Evaluate `actual op threshold`, mirroring
/// `QCore.ConditionalRelease.evalCmp`.
pub const fn eval_cmp(op: CmpOp, actual: i64, threshold: i64) -> bool {
    match op {
        CmpOp::Eq => actual == threshold,
        CmpOp::Ne => actual != threshold,
        CmpOp::Ge => actual >= threshold,
        CmpOp::Gt => actual > threshold,
        CmpOp::Le => actual <= threshold,
        CmpOp::Lt => actual < threshold,
    }
}

/// Classify a concrete integer return value against `(op, threshold)`,
/// mirroring `QCore.ConditionalRelease.classifyReturn`.
pub const fn classify_return(op: CmpOp, threshold: i64, concrete_return: i64) -> ReturnKnowledge {
    if eval_cmp(op, concrete_return, threshold) {
        ReturnKnowledge::MatchesRelease
    } else {
        ReturnKnowledge::NegatesRelease
    }
}

/// Fail-closed conditional-release disposition mirroring
/// `QCore.ConditionalRelease.decideRelease`.
pub const fn decide_release(
    nullability: Nullability,
    return_knowledge: ReturnKnowledge,
    param_state: ParamState,
) -> ReleaseOutcome {
    match param_state {
        ParamState::Released => ReleaseOutcome::UnsafeViolation,
        ParamState::Unknown => ReleaseOutcome::RefuseUnknown,
        ParamState::NullPtr => match nullability {
            Nullability::Nullable => ReleaseOutcome::NoOp,
            Nullability::Nonnull => ReleaseOutcome::UnsafeViolation,
        },
        ParamState::LiveOwned => match return_knowledge {
            ReturnKnowledge::MatchesRelease => ReleaseOutcome::Released,
            ReturnKnowledge::NegatesRelease => ReleaseOutcome::StillOwned,
            ReturnKnowledge::Untested => ReleaseOutcome::RefuseUnknown,
        },
    }
}

/// Evaluate the verdict of a caller branch action against a release outcome,
/// mirroring `QCore.ConditionalRelease.evaluateBranchVerdict`.
pub const fn evaluate_branch_verdict(outcome: ReleaseOutcome, action: CallerAction) -> Verdict {
    match (outcome, action) {
        (ReleaseOutcome::Released, CallerAction::DoesNotFree) => Verdict::Safe,
        (ReleaseOutcome::Released, CallerAction::FreesParam) => Verdict::Unsafe,
        (ReleaseOutcome::StillOwned, CallerAction::DoesNotFree) => Verdict::Unsafe,
        (ReleaseOutcome::StillOwned, CallerAction::FreesParam) => Verdict::Safe,
        (ReleaseOutcome::NoOp, _) => Verdict::Safe,
        (ReleaseOutcome::UnsafeViolation, _) => Verdict::Unsafe,
        (ReleaseOutcome::RefuseUnknown, _) => Verdict::Unknown,
    }
}

/// Combined call-site branch evaluation mirroring
/// `QCore.ConditionalRelease.evaluateCallSite`.
pub const fn evaluate_call_site(
    nullability: Nullability,
    return_knowledge: ReturnKnowledge,
    param_state: ParamState,
    action: CallerAction,
) -> Verdict {
    evaluate_branch_verdict(
        decide_release(nullability, return_knowledge, param_state),
        action,
    )
}

/// Join on verdicts under `Safe < Unknown < Unsafe` (§L21.2), mirroring
/// `QCore.ConditionalRelease.joinVerdict`.
pub const fn join_verdict(left: Verdict, right: Verdict) -> Verdict {
    match (left, right) {
        (Verdict::Unsafe, _) | (_, Verdict::Unsafe) => Verdict::Unsafe,
        (Verdict::Unknown, _) | (_, Verdict::Unknown) => Verdict::Unknown,
        (Verdict::Safe, Verdict::Safe) => Verdict::Safe,
    }
}

/// Evaluate a caller that splits on the release predicate (`MatchesRelease` vs
/// `NegatesRelease`), mirroring `QCore.ConditionalRelease.joinBranches`.
pub const fn join_branches(
    release_action: CallerAction,
    keep_action: CallerAction,
    nullability: Nullability,
    param_state: ParamState,
) -> Verdict {
    join_verdict(
        evaluate_call_site(
            nullability,
            ReturnKnowledge::MatchesRelease,
            param_state,
            release_action,
        ),
        evaluate_call_site(
            nullability,
            ReturnKnowledge::NegatesRelease,
            param_state,
            keep_action,
        ),
    )
}

impl ConditionalReleaseClause {
    /// Returns `true` iff `concrete_return` satisfies this clause's release predicate.
    pub const fn matches_return(&self, concrete_return: i64) -> bool {
        eval_cmp(self.op, concrete_return, self.threshold)
    }

    /// Classify a concrete return value against this clause's release predicate.
    pub const fn classify_return(&self, concrete_return: i64) -> ReturnKnowledge {
        classify_return(self.op, self.threshold, concrete_return)
    }

    /// Decide the post-call release outcome for this clause on a branch.
    pub const fn decide(
        &self,
        return_knowledge: ReturnKnowledge,
        param_state: ParamState,
    ) -> ReleaseOutcome {
        decide_release(self.nullability, return_knowledge, param_state)
    }

    /// Evaluate the branch verdict for this clause and a caller action.
    pub const fn evaluate_branch(
        &self,
        return_knowledge: ReturnKnowledge,
        param_state: ParamState,
        action: CallerAction,
    ) -> Verdict {
        evaluate_call_site(self.nullability, return_knowledge, param_state, action)
    }

    /// Evaluate the branch verdict for a concrete integer return value.
    pub const fn evaluate_concrete_return(
        &self,
        concrete_return: i64,
        param_state: ParamState,
        action: CallerAction,
    ) -> Verdict {
        evaluate_call_site(
            self.nullability,
            self.classify_return(concrete_return),
            param_state,
            action,
        )
    }

    /// Evaluate a caller that splits on the release predicate (`MatchesRelease`
    /// vs `NegatesRelease`).
    pub const fn evaluate_split(
        &self,
        release_action: CallerAction,
        keep_action: CallerAction,
        param_state: ParamState,
    ) -> Verdict {
        join_branches(release_action, keep_action, self.nullability, param_state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS_JSON: &str =
        include_str!("../../qcore-c-gateway/tests/vectors/conditional_release.vectors.json");

    fn parse_cmp_op_vec(s: &str) -> CmpOp {
        parse_cmp_op(s).unwrap_or_else(|_| panic!("unknown CmpOp `{s}`"))
    }

    fn parse_nullability_vec(s: &str) -> Nullability {
        parse_nullability(s).unwrap_or_else(|_| panic!("unknown Nullability `{s}`"))
    }

    fn parse_return_knowledge(s: &str) -> ReturnKnowledge {
        match s {
            "matchesRelease" => ReturnKnowledge::MatchesRelease,
            "negatesRelease" => ReturnKnowledge::NegatesRelease,
            "untested" => ReturnKnowledge::Untested,
            other => panic!("unknown ReturnKnowledge `{other}`"),
        }
    }

    fn parse_param_state(s: &str) -> ParamState {
        match s {
            "liveOwned" => ParamState::LiveOwned,
            "nullPtr" => ParamState::NullPtr,
            "released" => ParamState::Released,
            "unknown" => ParamState::Unknown,
            other => panic!("unknown ParamState `{other}`"),
        }
    }

    fn parse_release_outcome(s: &str) -> ReleaseOutcome {
        match s {
            "released" => ReleaseOutcome::Released,
            "stillOwned" => ReleaseOutcome::StillOwned,
            "noOp" => ReleaseOutcome::NoOp,
            "unsafeViolation" => ReleaseOutcome::UnsafeViolation,
            "refuseUnknown" => ReleaseOutcome::RefuseUnknown,
            other => panic!("unknown ReleaseOutcome `{other}`"),
        }
    }

    fn parse_caller_action(s: &str) -> CallerAction {
        match s {
            "doesNotFree" => CallerAction::DoesNotFree,
            "freesParam" => CallerAction::FreesParam,
            other => panic!("unknown CallerAction `{other}`"),
        }
    }

    fn parse_verdict(s: &str) -> Verdict {
        match s {
            "safe" => Verdict::Safe,
            "unknown" => Verdict::Unknown,
            "unsafeVerdict" => Verdict::Unsafe,
            other => panic!("unknown Verdict `{other}`"),
        }
    }

    /// Single-source decision vectors
    /// (`crates/qcore-c-gateway/tests/vectors/conditional_release.vectors.json`),
    /// bound to `QCore.Vectors.ConditionalReleaseVectors`.
    #[test]
    fn decision_vectors_hold() {
        let root: Value = serde_json::from_str(VECTORS_JSON).expect("valid vectors JSON");
        assert_eq!(root["schema_version"], 1);
        assert_eq!(root["module"], "conditional_release");
        assert_eq!(root["lean_module"], "QCore.ConditionalRelease");
        assert_eq!(root["lean_audit"], "AuditConditionalRelease.lean");

        let tables = root["tables"].as_array().expect("tables array");
        assert_eq!(tables.len(), 4);

        // Table 1: cmp_eval (18 vectors across all 6 comparison operators)
        let cmp_table = &tables[0];
        assert_eq!(cmp_table["name"], "cmp_eval");
        let cmp_vecs = cmp_table["vectors"].as_array().expect("cmp_eval vectors");
        assert_eq!(cmp_vecs.len(), 18);
        for row in cmp_vecs {
            let id = row["id"].as_str().expect("vector id");
            let op = parse_cmp_op_vec(row["input"]["op"].as_str().expect("op"));
            let actual = row["input"]["actual"].as_i64().expect("actual");
            let threshold = row["input"]["threshold"].as_i64().expect("threshold");
            let expected = row["expected"].as_bool().expect("expected bool");
            assert_eq!(
                eval_cmp(op, actual, threshold),
                expected,
                "cmp_eval vector `{id}` mismatch"
            );
            assert_eq!(
                op.negate().eval(actual, threshold),
                !expected,
                "cmp_eval negated vector `{id}` mismatch"
            );
        }

        // Table 2: release_decision (24 exhaustive vectors)
        let release_table = &tables[1];
        assert_eq!(release_table["name"], "release_decision");
        let release_vecs = release_table["vectors"]
            .as_array()
            .expect("release_decision vectors");
        assert_eq!(release_vecs.len(), 24);
        for row in release_vecs {
            let id = row["id"].as_str().expect("vector id");
            let nullability =
                parse_nullability_vec(row["input"]["nullability"].as_str().expect("nullability"));
            let return_knowledge = parse_return_knowledge(
                row["input"]["return_knowledge"]
                    .as_str()
                    .expect("return_knowledge"),
            );
            let param_state =
                parse_param_state(row["input"]["param_state"].as_str().expect("param_state"));
            let expected =
                parse_release_outcome(row["expected"].as_str().expect("expected outcome"));
            assert_eq!(
                decide_release(nullability, return_knowledge, param_state),
                expected,
                "release_decision vector `{id}` mismatch"
            );
        }

        // Table 3: branch_verdict (10 exhaustive vectors)
        let branch_table = &tables[2];
        assert_eq!(branch_table["name"], "branch_verdict");
        let branch_vecs = branch_table["vectors"]
            .as_array()
            .expect("branch_verdict vectors");
        assert_eq!(branch_vecs.len(), 10);
        for row in branch_vecs {
            let id = row["id"].as_str().expect("vector id");
            let outcome = parse_release_outcome(row["input"]["outcome"].as_str().expect("outcome"));
            let action = parse_caller_action(row["input"]["action"].as_str().expect("action"));
            let expected = parse_verdict(row["expected"].as_str().expect("expected verdict"));
            assert_eq!(
                evaluate_branch_verdict(outcome, action),
                expected,
                "branch_verdict vector `{id}` mismatch"
            );
        }

        // Table 4: join_verdict (9 exhaustive vectors)
        let join_table = &tables[3];
        assert_eq!(join_table["name"], "join_verdict");
        let join_vecs = join_table["vectors"]
            .as_array()
            .expect("join_verdict vectors");
        assert_eq!(join_vecs.len(), 9);
        for row in join_vecs {
            let id = row["id"].as_str().expect("vector id");
            let left = parse_verdict(row["input"]["left"].as_str().expect("left"));
            let right = parse_verdict(row["input"]["right"].as_str().expect("right"));
            let expected = parse_verdict(row["expected"].as_str().expect("expected verdict"));
            assert_eq!(
                join_verdict(left, right),
                expected,
                "join_verdict vector `{id}` mismatch"
            );
        }
    }

    #[test]
    fn parse_flb_tls_session_destroy_clause() {
        let clause = parse_conditional_release_clause(
            "ensures normal resource_released_on_return(session, eq, 0, nullable);",
            &["session"],
            &["ptr<mut, flb_tls_session>"],
            "i32",
        )
        .expect("valid flb_tls_session_destroy clause");

        assert_eq!(clause.param_index, 0);
        assert_eq!(clause.op, CmpOp::Eq);
        assert_eq!(clause.threshold, 0);
        assert_eq!(clause.nullability, Nullability::Nullable);

        // Return 0 => released: Safe without further free, Unsafe double-free if freed again.
        assert!(clause.matches_return(0));
        assert_eq!(
            clause.evaluate_concrete_return(0, ParamState::LiveOwned, CallerAction::DoesNotFree),
            Verdict::Safe
        );
        assert_eq!(
            clause.evaluate_concrete_return(0, ParamState::LiveOwned, CallerAction::FreesParam),
            Verdict::Unsafe
        );

        // Return -1 => still owned: Safe if caller frees/retries, Unsafe leak if not freed.
        assert!(!clause.matches_return(-1));
        assert_eq!(
            clause.evaluate_concrete_return(-1, ParamState::LiveOwned, CallerAction::FreesParam),
            Verdict::Safe
        );
        assert_eq!(
            clause.evaluate_concrete_return(-1, ParamState::LiveOwned, CallerAction::DoesNotFree),
            Verdict::Unsafe
        );

        // Canonical split-branch caller pattern:
        // `if (flb_tls_session_destroy(session) != 0) { flb_free(session); }`
        assert_eq!(
            clause.evaluate_split(
                CallerAction::DoesNotFree,
                CallerAction::FreesParam,
                ParamState::LiveOwned,
            ),
            Verdict::Safe
        );
        assert_eq!(
            clause.evaluate_split(
                CallerAction::FreesParam,
                CallerAction::FreesParam,
                ParamState::LiveOwned,
            ),
            Verdict::Unsafe
        );
        assert_eq!(
            clause.evaluate_split(
                CallerAction::DoesNotFree,
                CallerAction::DoesNotFree,
                ParamState::LiveOwned,
            ),
            Verdict::Unsafe
        );

        // Untested return fails closed.
        assert_eq!(
            clause.evaluate_branch(
                ReturnKnowledge::Untested,
                ParamState::LiveOwned,
                CallerAction::DoesNotFree,
            ),
            Verdict::Unknown
        );

        // Nullable NULL is NoOp/Safe.
        assert_eq!(
            clause.decide(ReturnKnowledge::MatchesRelease, ParamState::NullPtr),
            ReleaseOutcome::NoOp
        );
    }

    #[test]
    fn parse_all_comparison_operators_and_negative_thresholds() {
        for (op_str, expected_op, threshold) in [
            ("eq", CmpOp::Eq, 0),
            ("ne", CmpOp::Ne, -1),
            ("ge", CmpOp::Ge, 0),
            ("gt", CmpOp::Gt, 0),
            ("le", CmpOp::Le, -1),
            ("lt", CmpOp::Lt, 0),
        ] {
            let text =
                format!("resource_released_on_return(handle, {op_str}, {threshold}, nonnull)");
            let clause = parse_conditional_release_clause(
                &text,
                &["ctx", "handle"],
                &["ptr<const, flb_ctx>", "ptr<mut, flb_handle>"],
                "int",
            )
            .expect("valid clause");
            assert_eq!(clause.param_index, 1);
            assert_eq!(clause.op, expected_op);
            assert_eq!(clause.threshold, threshold);
            assert_eq!(clause.nullability, Nullability::Nonnull);
        }
    }

    #[test]
    fn reject_invalid_clauses_fail_closed() {
        let names = ["session", "flags", "pp"];
        let types = [
            "ptr<mut, flb_tls_session>",
            "i32",
            "ptr<mut, ptr<mut, flb_tls_session>>",
        ];

        assert_eq!(
            parse_conditional_release_clause(
                "resource_released_on_return(session, eq, 0, nullable)",
                &["session"],
                &[],
                "i32",
            ),
            Err(ConditionalReleaseError::ParameterSignatureMismatch { names: 1, types: 0 })
        );
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(session, eq, 0, nullable)",
                &names,
                &types,
                "void",
            ),
            Err(ConditionalReleaseError::NonIntegerReturnType(_))
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(session, eq, 0, nullable)",
                &names,
                &types,
                "ptr<mut, flb_tls_session>",
            ),
            Err(ConditionalReleaseError::NonIntegerReturnType(_))
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released(session, eq, 0, nullable)",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::UnexpectedPredicate(_))
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(session, eq, 0)",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::WrongArity {
                expected: 4,
                got: 3,
            })
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(missing, eq, 0, nullable)",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::UnknownParameter(_))
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(flags, eq, 0, nullable)",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::NonPointerParameter { .. })
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(pp, eq, 0, nullable)",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::NonPointerParameter { .. })
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(session, ==, 0, nullable)",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::InvalidComparisonOp(_))
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(session, eq, zero, nullable)",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::InvalidThreshold(_))
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return(session, eq, 0, maybe)",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::InvalidNullability(_))
        ));
        assert!(matches!(
            parse_conditional_release_clause(
                "resource_released_on_return session eq 0 nullable",
                &names,
                &types,
                "i32",
            ),
            Err(ConditionalReleaseError::MalformedClause(_))
        ));
    }
}
