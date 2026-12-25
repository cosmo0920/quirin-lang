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

//! Card U12 (§C04.14.3): Pointer-Nullness Conditional Ownership Transfer
//! (`resource_consumed_on_nonnull_result(p, nullable|nonnull)`).
//!
//! Models contract clauses, validation, and fail-closed branch evaluation for
//! pointer-returning constructors such as `cfl_variant_create_from_array_in`
//! (`lib/cfl/src/cfl_variant.c:573-592`), `cfl_variant_create_from_kvlist_in`
//! (`lib/cfl/src/cfl_variant.c:594-613`), and sibling constructors that consume
//! parameter `p` iff the pointer return value `result != NULL`, and leave `p`
//! caller-owned when `result == NULL`.
//!
//! The decision functions [`decide_handoff`], [`evaluate_branch_verdict`],
//! [`evaluate_call_site`], [`join_verdict`], and [`join_branches`] mirror
//! `QCore.PtrNullnessHandoff` (`proof/QCore/PtrNullnessHandoff.lean`); their
//! decision vectors are single-sourced in
//! `crates/qcore-c-gateway/tests/vectors/ptr_nullness_handoff.vectors.json`.

use std::fmt;

/// Canonical predicate name in `.qcore` / `.qv` contract clauses for §C04.14.3
/// pointer-nullness conditional ownership transfer.
pub const PREDICATE_NAME: &str = "resource_consumed_on_nonnull_result";

/// Nullability mode declared by `resource_consumed_on_nonnull_result(p, nullable|nonnull)`,
/// mirroring `QCore.PtrNullnessHandoff.Nullability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Nullability {
    /// `p` may be `NULL` on entry (`NULL` is a `NoOp`).
    Nullable,
    /// `p` must be non-null on entry (`NULL` is an `Unsafe` precondition violation).
    Nonnull,
}

/// Path-condition knowledge of the pointer return value `result` on a caller
/// branch, mirroring `QCore.PtrNullnessHandoff.ResultNullness`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResultNullness {
    /// Caller branch proves `result != NULL`.
    ProvedNonNull,
    /// Caller branch proves `result == NULL`.
    ProvedNull,
    /// Caller did not test `result` against `NULL` (or nullness is unknown).
    Untested,
}

/// Entry custody/liveness state of parameter `p` at the call site, mirroring
/// `QCore.PtrNullnessHandoff.ParamState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParamState {
    /// `p` is a live caller-owned allocation.
    LiveOwned,
    /// `p` is provably `NULL`.
    NullPtr,
    /// `p` has already been released (passing it is a use-after-free).
    Released,
    /// `p`'s ownership or liveness state cannot be proved (fail-closed).
    Unknown,
}

/// Post-call custody disposition of parameter `p` on a branch, mirroring
/// `QCore.PtrNullnessHandoff.HandoffOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HandoffOutcome {
    /// Ownership of `p` transferred to the non-null `result`; caller must not free `p`.
    ConsumedByResult,
    /// Call failed (`result == NULL`); `p` remains caller-owned and must be freed.
    StillCallerOwned,
    /// `p` was `NULL` under `nullable`; no allocation was transferred or retained.
    NoOp,
    /// Precondition or memory violation at the call site (UAF on `released`, or
    /// `NULL` passed to a `nonnull` parameter).
    UnsafePrecondition,
    /// Fail-closed refusal because `p` or `result` nullness is unknown.
    RefuseUnknown,
}

/// Post-call action taken by the caller on parameter `p` along a branch,
/// mirroring `QCore.PtrNullnessHandoff.CallerAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallerAction {
    /// Caller does not free `p` on this branch.
    DoesNotFree,
    /// Caller frees `p` on this branch.
    FreesParam,
}

/// Three-value safety verdict ordered `Safe < Unknown < Unsafe` (§L21.2),
/// mirroring `QCore.PtrNullnessHandoff.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
    Unsafe,
}

/// Parsed and validated `resource_consumed_on_nonnull_result(p, nullable|nonnull)` clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PtrNullnessHandoffClause {
    /// Zero-based index of the pointer parameter in the declaration's parameter list.
    pub param_index: usize,
    /// Declared nullability of `p` (`nullable` or `nonnull`).
    pub nullability: Nullability,
}

/// Validation and parse errors for `resource_consumed_on_nonnull_result(p, nullable|nonnull)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PtrNullnessHandoffError {
    /// `param_names` and `param_types` had different lengths.
    ParameterSignatureMismatch { names: usize, types: usize },
    /// The clause text did not have the expected `resource_consumed_on_nonnull_result(p, nullable|nonnull)` form.
    MalformedClause(String),
    /// The clause named a different predicate.
    UnexpectedPredicate(String),
    /// Wrong number of arguments (expected 2: `param`, `nullable|nonnull`).
    WrongArity { expected: usize, got: usize },
    /// The named parameter does not exist in the declaration.
    UnknownParameter(String),
    /// The named parameter is not a depth-one pointer type (`ptr<mut, ...>` or `ptr<const, ...>`).
    NonPointerParameter { name: String, ty: String },
    /// The declaration's return type is not a depth-one pointer type.
    NonPointerReturnType(String),
    /// The nullability argument was neither `nullable` nor `nonnull`.
    InvalidNullability(String),
}

impl fmt::Display for PtrNullnessHandoffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed pointer-nullness handoff clause: `{text}`")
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
            Self::NonPointerReturnType(ty) => write!(
                f,
                "`{PREDICATE_NAME}` requires a depth-one pointer return type, not `{ty}`"
            ),
            Self::InvalidNullability(raw) => write!(
                f,
                "invalid nullability `{raw}` (expected `nullable` or `nonnull`)"
            ),
        }
    }
}

impl std::error::Error for PtrNullnessHandoffError {}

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

/// Parse a nullability keyword (`nullable` or `nonnull`), failing closed on any
/// other spelling.
pub fn parse_nullability(raw: &str) -> Result<Nullability, PtrNullnessHandoffError> {
    match raw.trim() {
        "nullable" => Ok(Nullability::Nullable),
        "nonnull" => Ok(Nullability::Nonnull),
        other => Err(PtrNullnessHandoffError::InvalidNullability(
            other.to_owned(),
        )),
    }
}

/// Parse and validate a `resource_consumed_on_nonnull_result(p, nullable|nonnull)`
/// clause (either bare predicate or `ensures normal ...;`) against a
/// declaration's parameter names, parameter types, and return type.
pub fn parse_ptr_nullness_handoff_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
    return_type: &str,
) -> Result<PtrNullnessHandoffClause, PtrNullnessHandoffError> {
    if param_names.len() != param_types.len() {
        return Err(PtrNullnessHandoffError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    if !is_depth_one_pointer_type(return_type) {
        return Err(PtrNullnessHandoffError::NonPointerReturnType(
            return_type.trim().to_owned(),
        ));
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(PtrNullnessHandoffError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(PtrNullnessHandoffError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != PREDICATE_NAME {
        return Err(PtrNullnessHandoffError::UnexpectedPredicate(
            predicate.to_owned(),
        ));
    }

    let args_str = &body[open_idx + 1..body.len() - 1];
    let args: Vec<&str> = if args_str.trim().is_empty() {
        Vec::new()
    } else {
        args_str.split(',').map(str::trim).collect()
    };
    if args.len() != 2 {
        return Err(PtrNullnessHandoffError::WrongArity {
            expected: 2,
            got: args.len(),
        });
    }

    let param_name = args[0];
    let nullability_raw = args[1];

    if param_name.is_empty() {
        return Err(PtrNullnessHandoffError::MalformedClause(text.to_owned()));
    }

    let param_index = param_names
        .iter()
        .position(|&name| name == param_name)
        .ok_or_else(|| PtrNullnessHandoffError::UnknownParameter(param_name.to_owned()))?;

    let param_ty = param_types[param_index];
    if !is_depth_one_pointer_type(param_ty) {
        return Err(PtrNullnessHandoffError::NonPointerParameter {
            name: param_name.to_owned(),
            ty: param_ty.to_owned(),
        });
    }

    let nullability = parse_nullability(nullability_raw)?;

    Ok(PtrNullnessHandoffClause {
        param_index,
        nullability,
    })
}

/// Fail-closed handoff disposition mirroring
/// `QCore.PtrNullnessHandoff.decideHandoff`.
pub const fn decide_handoff(
    nullability: Nullability,
    result_nullness: ResultNullness,
    param_state: ParamState,
) -> HandoffOutcome {
    match param_state {
        ParamState::Released => HandoffOutcome::UnsafePrecondition,
        ParamState::Unknown => HandoffOutcome::RefuseUnknown,
        ParamState::NullPtr => match nullability {
            Nullability::Nullable => HandoffOutcome::NoOp,
            Nullability::Nonnull => HandoffOutcome::UnsafePrecondition,
        },
        ParamState::LiveOwned => match result_nullness {
            ResultNullness::ProvedNonNull => HandoffOutcome::ConsumedByResult,
            ResultNullness::ProvedNull => HandoffOutcome::StillCallerOwned,
            ResultNullness::Untested => HandoffOutcome::RefuseUnknown,
        },
    }
}

/// Evaluate the verdict of a caller branch action against a handoff outcome,
/// mirroring `QCore.PtrNullnessHandoff.evaluateBranchVerdict`.
pub const fn evaluate_branch_verdict(outcome: HandoffOutcome, action: CallerAction) -> Verdict {
    match (outcome, action) {
        (HandoffOutcome::ConsumedByResult, CallerAction::DoesNotFree) => Verdict::Safe,
        (HandoffOutcome::ConsumedByResult, CallerAction::FreesParam) => Verdict::Unsafe,
        (HandoffOutcome::StillCallerOwned, CallerAction::DoesNotFree) => Verdict::Unsafe,
        (HandoffOutcome::StillCallerOwned, CallerAction::FreesParam) => Verdict::Safe,
        (HandoffOutcome::NoOp, _) => Verdict::Safe,
        (HandoffOutcome::UnsafePrecondition, _) => Verdict::Unsafe,
        (HandoffOutcome::RefuseUnknown, _) => Verdict::Unknown,
    }
}

/// Combined call-site branch evaluation mirroring
/// `QCore.PtrNullnessHandoff.evaluateCallSite`.
pub const fn evaluate_call_site(
    nullability: Nullability,
    result_nullness: ResultNullness,
    param_state: ParamState,
    action: CallerAction,
) -> Verdict {
    evaluate_branch_verdict(
        decide_handoff(nullability, result_nullness, param_state),
        action,
    )
}

/// Join on verdicts under `Safe < Unknown < Unsafe` (§L21.2), mirroring
/// `QCore.PtrNullnessHandoff.joinVerdict`.
pub const fn join_verdict(left: Verdict, right: Verdict) -> Verdict {
    match (left, right) {
        (Verdict::Unsafe, _) | (_, Verdict::Unsafe) => Verdict::Unsafe,
        (Verdict::Unknown, _) | (_, Verdict::Unknown) => Verdict::Unknown,
        (Verdict::Safe, Verdict::Safe) => Verdict::Safe,
    }
}

/// Evaluate a caller that splits on `result != NULL` vs `result == NULL`,
/// mirroring `QCore.PtrNullnessHandoff.joinBranches`.
pub const fn join_branches(
    non_null_action: CallerAction,
    null_action: CallerAction,
    nullability: Nullability,
    param_state: ParamState,
) -> Verdict {
    join_verdict(
        evaluate_call_site(
            nullability,
            ResultNullness::ProvedNonNull,
            param_state,
            non_null_action,
        ),
        evaluate_call_site(
            nullability,
            ResultNullness::ProvedNull,
            param_state,
            null_action,
        ),
    )
}

impl PtrNullnessHandoffClause {
    /// Decide the post-call handoff outcome for this clause on a branch.
    pub const fn decide(
        &self,
        result_nullness: ResultNullness,
        param_state: ParamState,
    ) -> HandoffOutcome {
        decide_handoff(self.nullability, result_nullness, param_state)
    }

    /// Evaluate the branch verdict for this clause and a caller action.
    pub const fn evaluate_branch(
        &self,
        result_nullness: ResultNullness,
        param_state: ParamState,
        action: CallerAction,
    ) -> Verdict {
        evaluate_call_site(self.nullability, result_nullness, param_state, action)
    }

    /// Evaluate a caller that branches on `result != NULL` vs `result == NULL`.
    pub const fn evaluate_split(
        &self,
        non_null_action: CallerAction,
        null_action: CallerAction,
        param_state: ParamState,
    ) -> Verdict {
        join_branches(non_null_action, null_action, self.nullability, param_state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS_JSON: &str =
        include_str!("../../qcore-c-gateway/tests/vectors/ptr_nullness_handoff.vectors.json");

    fn parse_nullability_vec(s: &str) -> Nullability {
        match s {
            "nullable" => Nullability::Nullable,
            "nonnull" => Nullability::Nonnull,
            other => panic!("unknown Nullability `{other}`"),
        }
    }

    fn parse_result_nullness(s: &str) -> ResultNullness {
        match s {
            "provedNonNull" => ResultNullness::ProvedNonNull,
            "provedNull" => ResultNullness::ProvedNull,
            "untested" => ResultNullness::Untested,
            other => panic!("unknown ResultNullness `{other}`"),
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

    fn parse_handoff_outcome(s: &str) -> HandoffOutcome {
        match s {
            "consumedByResult" => HandoffOutcome::ConsumedByResult,
            "stillCallerOwned" => HandoffOutcome::StillCallerOwned,
            "noOp" => HandoffOutcome::NoOp,
            "unsafePrecondition" => HandoffOutcome::UnsafePrecondition,
            "refuseUnknown" => HandoffOutcome::RefuseUnknown,
            other => panic!("unknown HandoffOutcome `{other}`"),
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
    /// (`crates/qcore-c-gateway/tests/vectors/ptr_nullness_handoff.vectors.json`),
    /// bound to `QCore.Vectors.PtrNullnessHandoffVectors`.
    #[test]
    fn decision_vectors_hold() {
        let root: Value = serde_json::from_str(VECTORS_JSON).expect("valid vectors JSON");
        assert_eq!(root["schema_version"], 1);
        assert_eq!(root["module"], "ptr_nullness_handoff");
        assert_eq!(root["lean_module"], "QCore.PtrNullnessHandoff");
        assert_eq!(root["lean_audit"], "AuditPtrNullnessHandoff.lean");

        let tables = root["tables"].as_array().expect("tables array");
        assert_eq!(tables.len(), 3);

        // Table 1: handoff_decision (24 exhaustive vectors)
        let handoff_table = &tables[0];
        assert_eq!(handoff_table["name"], "handoff_decision");
        let handoff_vecs = handoff_table["vectors"]
            .as_array()
            .expect("handoff vectors");
        assert_eq!(handoff_vecs.len(), 24);
        for row in handoff_vecs {
            let id = row["id"].as_str().expect("vector id");
            let nullability =
                parse_nullability_vec(row["input"]["nullability"].as_str().expect("nullability"));
            let result_nullness = parse_result_nullness(
                row["input"]["result_nullness"]
                    .as_str()
                    .expect("result_nullness"),
            );
            let param_state =
                parse_param_state(row["input"]["param_state"].as_str().expect("param_state"));
            let expected =
                parse_handoff_outcome(row["expected"].as_str().expect("expected outcome"));
            assert_eq!(
                decide_handoff(nullability, result_nullness, param_state),
                expected,
                "handoff_decision vector `{id}` mismatch"
            );
        }

        // Table 2: branch_verdict (10 exhaustive vectors)
        let branch_table = &tables[1];
        assert_eq!(branch_table["name"], "branch_verdict");
        let branch_vecs = branch_table["vectors"].as_array().expect("branch vectors");
        assert_eq!(branch_vecs.len(), 10);
        for row in branch_vecs {
            let id = row["id"].as_str().expect("vector id");
            let outcome = parse_handoff_outcome(row["input"]["outcome"].as_str().expect("outcome"));
            let action = parse_caller_action(row["input"]["action"].as_str().expect("action"));
            let expected = parse_verdict(row["expected"].as_str().expect("expected verdict"));
            assert_eq!(
                evaluate_branch_verdict(outcome, action),
                expected,
                "branch_verdict vector `{id}` mismatch"
            );
        }

        // Table 3: join_verdict (9 exhaustive vectors)
        let join_table = &tables[2];
        assert_eq!(join_table["name"], "join_verdict");
        let join_vecs = join_table["vectors"].as_array().expect("join vectors");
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
    fn parse_cfl_variant_constructor_clauses() {
        let array_clause = parse_ptr_nullness_handoff_clause(
            "ensures normal resource_consumed_on_nonnull_result(value, nonnull);",
            &["arena", "value"],
            &["ptr<mut, cfl_arena>", "ptr<mut, cfl_array>"],
            "ptr<mut, cfl_variant>",
        )
        .expect("valid cfl_variant_create_from_array_in clause");
        assert_eq!(array_clause.param_index, 1);
        assert_eq!(array_clause.nullability, Nullability::Nonnull);
        assert_eq!(
            array_clause.evaluate_split(
                CallerAction::DoesNotFree,
                CallerAction::FreesParam,
                ParamState::LiveOwned,
            ),
            Verdict::Safe
        );
        assert_eq!(
            array_clause.evaluate_split(
                CallerAction::FreesParam,
                CallerAction::FreesParam,
                ParamState::LiveOwned,
            ),
            Verdict::Unsafe
        );
        assert_eq!(
            array_clause.evaluate_split(
                CallerAction::DoesNotFree,
                CallerAction::DoesNotFree,
                ParamState::LiveOwned,
            ),
            Verdict::Unsafe
        );

        let kvlist_clause = parse_ptr_nullness_handoff_clause(
            "resource_consumed_on_nonnull_result(value, nullable)",
            &["arena", "value"],
            &["ptr<mut, cfl_arena>", "ptr<mut, cfl_kvlist>"],
            "ptr<mut, cfl_variant>",
        )
        .expect("valid cfl_variant_create_from_kvlist_in clause");
        assert_eq!(kvlist_clause.param_index, 1);
        assert_eq!(kvlist_clause.nullability, Nullability::Nullable);
        assert_eq!(
            kvlist_clause.decide(ResultNullness::ProvedNonNull, ParamState::NullPtr),
            HandoffOutcome::NoOp
        );
        assert_eq!(
            kvlist_clause.evaluate_branch(
                ResultNullness::Untested,
                ParamState::LiveOwned,
                CallerAction::DoesNotFree,
            ),
            Verdict::Unknown
        );
    }

    #[test]
    fn reject_invalid_clauses_fail_closed() {
        let names = ["arena", "value", "count", "pp"];
        let types = [
            "ptr<mut, cfl_arena>",
            "ptr<mut, cfl_array>",
            "usize",
            "ptr<mut, ptr<mut, u8>>",
        ];
        let ret = "ptr<mut, cfl_variant>";

        assert_eq!(
            parse_ptr_nullness_handoff_clause(
                "resource_consumed_on_nonnull_result(value, nonnull)",
                &["value"],
                &[],
                ret,
            ),
            Err(PtrNullnessHandoffError::ParameterSignatureMismatch { names: 1, types: 0 })
        );
        assert!(matches!(
            parse_ptr_nullness_handoff_clause(
                "resource_consumed_on_nonnull_result(value, nonnull)",
                &names,
                &types,
                "i32",
            ),
            Err(PtrNullnessHandoffError::NonPointerReturnType(_))
        ));
        assert!(matches!(
            parse_ptr_nullness_handoff_clause(
                "resource_consumed(value, nonnull)",
                &names,
                &types,
                ret,
            ),
            Err(PtrNullnessHandoffError::UnexpectedPredicate(_))
        ));
        assert!(matches!(
            parse_ptr_nullness_handoff_clause(
                "resource_consumed_on_nonnull_result(value)",
                &names,
                &types,
                ret,
            ),
            Err(PtrNullnessHandoffError::WrongArity {
                expected: 2,
                got: 1
            })
        ));
        assert!(matches!(
            parse_ptr_nullness_handoff_clause(
                "resource_consumed_on_nonnull_result(missing, nonnull)",
                &names,
                &types,
                ret,
            ),
            Err(PtrNullnessHandoffError::UnknownParameter(_))
        ));
        assert!(matches!(
            parse_ptr_nullness_handoff_clause(
                "resource_consumed_on_nonnull_result(count, nonnull)",
                &names,
                &types,
                ret,
            ),
            Err(PtrNullnessHandoffError::NonPointerParameter { .. })
        ));
        assert!(matches!(
            parse_ptr_nullness_handoff_clause(
                "resource_consumed_on_nonnull_result(pp, nonnull)",
                &names,
                &types,
                ret,
            ),
            Err(PtrNullnessHandoffError::NonPointerParameter { .. })
        ));
        assert!(matches!(
            parse_ptr_nullness_handoff_clause(
                "resource_consumed_on_nonnull_result(value, maybe)",
                &names,
                &types,
                ret,
            ),
            Err(PtrNullnessHandoffError::InvalidNullability(_))
        ));
    }
}
