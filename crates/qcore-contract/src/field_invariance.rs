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

//! Card S3 (Rule 11rb): Field-Invariance Across Calls
//! (`resource_field_unchanged(param, field.path)`).
//!
//! Models contract clauses and fail-closed invariance decisions for preserving
//! observed struct field guards (such as `ctx->storage_rejected_limit`,
//! `ins->flags`, `task->aggregate_keys`, `task->window.type`) across
//! intervening statements and function calls.
//!
//! The decision functions [`decide_step`], [`compose_decision`],
//! [`decide_sequence`], and [`decision_verdict`] mirror
//! `QCore.FieldInvarianceAcrossCall`
//! (`proof/QCore/FieldInvarianceAcrossCall.lean`); their decision vectors are
//! single-sourced in
//! `crates/qcore-c-gateway/tests/vectors/field_invariance.vectors.json`.

use std::fmt;

/// Canonical predicate name in `.qcore` / `.qv` contract clauses for Rule 11rb
/// field-invariance across calls.
pub const PREDICATE_NAME: &str = "resource_field_unchanged";

/// Parsed and validated `resource_field_unchanged(param, field.path)` clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldInvarianceClause {
    /// Zero-based index of the pointer parameter in the declaration's parameter list.
    pub param_index: usize,
    /// Non-empty dot-separated field path segments (e.g., `["window", "type"]`).
    pub field_path: Vec<String>,
}

/// Structural overlap relation between an accessed/contracted field path and
/// the guarded field path, mirroring
/// `QCore.FieldInvarianceAcrossCall.FieldPathRelation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldPathRelation {
    /// Exact same field path (e.g., `a.b` vs `a.b`).
    Exact,
    /// Accessed/contracted path is a strict prefix of the guarded path
    /// (e.g., `a` vs `a.b`).
    StrictPrefix,
    /// Accessed/contracted path is a strict descendant of the guarded path
    /// (e.g., `a.b.x` vs `a.b`).
    StrictDescendant,
    /// Paths share storage via a C `union` member.
    UnionAliased,
    /// Distinct non-overlapping struct sibling fields (e.g., `a.c` vs `a.b`).
    DisjointSibling,
}

/// Aliasing relationship between a call's arguments/reachable globals and the
/// guarded base pointer, mirroring
/// `QCore.FieldInvarianceAcrossCall.BaseAliasStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BaseAliasStatus {
    /// Call arguments and reachable globals are provably disjoint from the guarded base.
    Disjoint,
    /// Guarded base is passed directly as a parameter to the callee.
    PassedAsArg,
    /// Aliasing between the guarded base and a call argument or global cannot be ruled out.
    PossibleAlias,
}

/// Contract status of a callee with respect to the guarded field, mirroring
/// `QCore.FieldInvarianceAcrossCall.CalleeContractStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CalleeContractStatus {
    /// Callee declares `resource_field_unchanged(p, field)` with the given path
    /// relation to the guarded field.
    FieldUnchanged(FieldPathRelation),
    /// Callee has a contract bounding its frame effects, but no
    /// `resource_field_unchanged` clause for the guarded base.
    ContractedNoFieldClause,
    /// Callee is unknown, indirect, or uncontracted (fail-closed).
    Uncontracted,
}

/// A single intervening statement between the guard read and the guarded use,
/// mirroring `QCore.FieldInvarianceAcrossCall.InterveningStep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InterveningStep {
    /// Function call with base-aliasing status and callee contract status.
    Call {
        alias_status: BaseAliasStatus,
        contract_status: CalleeContractStatus,
    },
    /// Direct field write on the guarded base with the given path relation.
    DirectFieldWrite(FieldPathRelation),
    /// Direct field write on a provably disjoint base.
    DisjointBaseWrite,
    /// Reassignment of the guarded base pointer itself.
    BaseReassign,
    /// Pure local read or side-effect-free computation.
    PureOp,
}

/// Decision for an intervening step or sequence with respect to a guarded
/// field, mirroring `QCore.FieldInvarianceAcrossCall.InvarianceDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InvarianceDecision {
    /// Guarded field value is provably preserved.
    Preserve,
    /// Guarded field invariance cannot be proved; fail-closed invalidation.
    Invalidate,
}

/// Fail-closed verdict mapping (`Preserve -> Safe`, `Invalidate -> Unknown`),
/// mirroring `QCore.FieldInvarianceAcrossCall.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
}

/// Validation and parse errors for `resource_field_unchanged(param, field.path)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldInvarianceError {
    /// `param_names` and `param_types` had different lengths.
    ParameterSignatureMismatch { names: usize, types: usize },
    /// The clause text did not have the expected `resource_field_unchanged(param, field.path)` form.
    MalformedClause(String),
    /// The clause named a different predicate.
    UnexpectedPredicate(String),
    /// Wrong number of arguments (expected 2: `param`, `field.path`).
    WrongArity { expected: usize, got: usize },
    /// The named parameter does not exist in the declaration.
    UnknownParameter(String),
    /// The named parameter is not a depth-one pointer type (`ptr<mut, ...>` or `ptr<const, ...>`).
    NonPointerParameter { name: String, ty: String },
    /// The field path was empty or contained an invalid C identifier segment.
    InvalidFieldPath(String),
}

impl fmt::Display for FieldInvarianceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed field-invariance clause: `{text}`")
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
            Self::InvalidFieldPath(path) => {
                write!(f, "invalid dotted field path `{path}`")
            }
        }
    }
}

impl std::error::Error for FieldInvarianceError {}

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

/// Returns `true` iff `ident` is a valid non-empty ASCII C identifier.
fn is_valid_c_ident(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Parse and validate a non-empty dotted field path such as
/// `storage_rejected_limit` or `window.type`.
pub fn parse_field_path(path: &str) -> Result<Vec<String>, FieldInvarianceError> {
    if path.is_empty() || path.starts_with('.') || path.ends_with('.') {
        return Err(FieldInvarianceError::InvalidFieldPath(path.to_owned()));
    }
    let mut segments = Vec::new();
    for seg in path.split('.') {
        if !is_valid_c_ident(seg) {
            return Err(FieldInvarianceError::InvalidFieldPath(path.to_owned()));
        }
        segments.push(seg.to_owned());
    }
    if segments.is_empty() {
        return Err(FieldInvarianceError::InvalidFieldPath(path.to_owned()));
    }
    Ok(segments)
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

/// Parse and validate a `resource_field_unchanged(param, field.path)` clause
/// (either bare predicate or `ensures normal ...;`) against a declaration's
/// parameter names and types.
pub fn parse_field_invariance_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<FieldInvarianceClause, FieldInvarianceError> {
    if param_names.len() != param_types.len() {
        return Err(FieldInvarianceError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(FieldInvarianceError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(FieldInvarianceError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != PREDICATE_NAME {
        return Err(FieldInvarianceError::UnexpectedPredicate(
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
        return Err(FieldInvarianceError::WrongArity {
            expected: 2,
            got: args.len(),
        });
    }

    let param_name = args[0];
    let field_path_raw = args[1];

    if param_name.is_empty() {
        return Err(FieldInvarianceError::MalformedClause(text.to_owned()));
    }

    let param_index = param_names
        .iter()
        .position(|&name| name == param_name)
        .ok_or_else(|| FieldInvarianceError::UnknownParameter(param_name.to_owned()))?;

    let param_ty = param_types[param_index];
    if !is_depth_one_pointer_type(param_ty) {
        return Err(FieldInvarianceError::NonPointerParameter {
            name: param_name.to_owned(),
            ty: param_ty.to_owned(),
        });
    }

    let field_path = parse_field_path(field_path_raw)?;

    Ok(FieldInvarianceClause {
        param_index,
        field_path,
    })
}

/// Returns `true` iff `prefix` is a strict prefix of `full`.
fn is_strict_prefix<S: AsRef<str>, T: AsRef<str>>(prefix: &[S], full: &[T]) -> bool {
    prefix.len() < full.len()
        && prefix
            .iter()
            .zip(full.iter())
            .all(|(a, b)| a.as_ref() == b.as_ref())
}

/// Classify the structural overlap relation between an accessed/contracted
/// field path and a guarded field path, mirroring
/// `QCore.FieldInvarianceAcrossCall.classifyPathRelation`.
pub fn classify_path_relation<S: AsRef<str>, T: AsRef<str>>(
    accessed: &[S],
    guarded: &[T],
    union_aliased: bool,
) -> FieldPathRelation {
    if union_aliased {
        FieldPathRelation::UnionAliased
    } else if accessed.len() == guarded.len()
        && accessed
            .iter()
            .zip(guarded.iter())
            .all(|(a, b)| a.as_ref() == b.as_ref())
    {
        FieldPathRelation::Exact
    } else if is_strict_prefix(accessed, guarded) {
        FieldPathRelation::StrictPrefix
    } else if is_strict_prefix(guarded, accessed) {
        FieldPathRelation::StrictDescendant
    } else {
        FieldPathRelation::DisjointSibling
    }
}

/// Whether a direct field write with path relation `rel` may clobber the
/// guarded field, mirroring `QCore.FieldInvarianceAcrossCall.writeClobbersField`.
pub const fn write_clobbers_field(rel: FieldPathRelation) -> bool {
    match rel {
        FieldPathRelation::Exact
        | FieldPathRelation::StrictPrefix
        | FieldPathRelation::StrictDescendant
        | FieldPathRelation::UnionAliased => true,
        FieldPathRelation::DisjointSibling => false,
    }
}

/// Whether a `resource_field_unchanged(p, field)` contract clause with path
/// relation `rel` covers the guarded field, mirroring
/// `QCore.FieldInvarianceAcrossCall.contractCoversField`.
pub const fn contract_covers_field(rel: FieldPathRelation) -> bool {
    match rel {
        FieldPathRelation::Exact | FieldPathRelation::StrictPrefix => true,
        FieldPathRelation::StrictDescendant
        | FieldPathRelation::UnionAliased
        | FieldPathRelation::DisjointSibling => false,
    }
}

/// Fail-closed single-step decision function mirroring
/// `QCore.FieldInvarianceAcrossCall.decideStep`.
pub const fn decide_step(step: InterveningStep) -> InvarianceDecision {
    match step {
        InterveningStep::PureOp | InterveningStep::DisjointBaseWrite => {
            InvarianceDecision::Preserve
        }
        InterveningStep::BaseReassign => InvarianceDecision::Invalidate,
        InterveningStep::DirectFieldWrite(rel) => {
            if write_clobbers_field(rel) {
                InvarianceDecision::Invalidate
            } else {
                InvarianceDecision::Preserve
            }
        }
        InterveningStep::Call {
            alias_status,
            contract_status,
        } => match (alias_status, contract_status) {
            (
                BaseAliasStatus::Disjoint,
                CalleeContractStatus::FieldUnchanged(_)
                | CalleeContractStatus::ContractedNoFieldClause,
            ) => InvarianceDecision::Preserve,
            (BaseAliasStatus::Disjoint, CalleeContractStatus::Uncontracted) => {
                InvarianceDecision::Invalidate
            }
            (BaseAliasStatus::PassedAsArg, CalleeContractStatus::FieldUnchanged(rel)) => {
                if contract_covers_field(rel) {
                    InvarianceDecision::Preserve
                } else {
                    InvarianceDecision::Invalidate
                }
            }
            (
                BaseAliasStatus::PassedAsArg,
                CalleeContractStatus::ContractedNoFieldClause | CalleeContractStatus::Uncontracted,
            ) => InvarianceDecision::Invalidate,
            (BaseAliasStatus::PossibleAlias, _) => InvarianceDecision::Invalidate,
        },
    }
}

/// Sequential composition of two invariance decisions, mirroring
/// `QCore.FieldInvarianceAcrossCall.composeDecision`.
pub const fn compose_decision(
    first: InvarianceDecision,
    second: InvarianceDecision,
) -> InvarianceDecision {
    match (first, second) {
        (InvarianceDecision::Preserve, InvarianceDecision::Preserve) => {
            InvarianceDecision::Preserve
        }
        _ => InvarianceDecision::Invalidate,
    }
}

/// Multi-step invariance decision over a slice of intervening steps, mirroring
/// `QCore.FieldInvarianceAcrossCall.decideSequence`.
pub fn decide_sequence(steps: &[InterveningStep]) -> InvarianceDecision {
    steps.iter().fold(InvarianceDecision::Preserve, |acc, &s| {
        compose_decision(acc, decide_step(s))
    })
}

/// Verdict corresponding to an [`InvarianceDecision`], mirroring
/// `QCore.FieldInvarianceAcrossCall.decisionVerdict`.
pub const fn decision_verdict(decision: InvarianceDecision) -> Verdict {
    match decision {
        InvarianceDecision::Preserve => Verdict::Safe,
        InvarianceDecision::Invalidate => Verdict::Unknown,
    }
}

impl FieldInvarianceClause {
    /// Returns the canonical dotted field path string (e.g. `"window.type"`).
    pub fn dotted_path(&self) -> String {
        self.field_path.join(".")
    }

    /// Returns the path relation between this clause's field and `guarded_path`.
    pub fn relation_to<T: AsRef<str>>(
        &self,
        guarded_path: &[T],
        union_aliased: bool,
    ) -> FieldPathRelation {
        classify_path_relation(&self.field_path, guarded_path, union_aliased)
    }

    /// Returns `true` iff this `resource_field_unchanged` clause covers the
    /// given guarded field path.
    pub fn covers_guarded_field<T: AsRef<str>>(
        &self,
        guarded_path: &[T],
        union_aliased: bool,
    ) -> bool {
        contract_covers_field(self.relation_to(guarded_path, union_aliased))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS_JSON: &str =
        include_str!("../../qcore-c-gateway/tests/vectors/field_invariance.vectors.json");

    fn parse_field_path_rel(s: &str) -> FieldPathRelation {
        match s {
            "exact" => FieldPathRelation::Exact,
            "strictPrefix" => FieldPathRelation::StrictPrefix,
            "strictDescendant" => FieldPathRelation::StrictDescendant,
            "unionAliased" => FieldPathRelation::UnionAliased,
            "disjointSibling" => FieldPathRelation::DisjointSibling,
            other => panic!("unknown FieldPathRelation `{other}`"),
        }
    }

    fn parse_alias_status(s: &str) -> BaseAliasStatus {
        match s {
            "disjoint" => BaseAliasStatus::Disjoint,
            "passedAsArg" => BaseAliasStatus::PassedAsArg,
            "possibleAlias" => BaseAliasStatus::PossibleAlias,
            other => panic!("unknown BaseAliasStatus `{other}`"),
        }
    }

    fn parse_contract_status(v: &Value) -> CalleeContractStatus {
        if let Some(s) = v.as_str() {
            match s {
                "contractedNoFieldClause" => CalleeContractStatus::ContractedNoFieldClause,
                "uncontracted" => CalleeContractStatus::Uncontracted,
                other => panic!("unknown nullary CalleeContractStatus `{other}`"),
            }
        } else {
            let ctor = v["ctor"].as_str().expect("contract status ctor string");
            let args = v["args"].as_array().expect("contract status args array");
            match ctor {
                "fieldUnchanged" => {
                    assert_eq!(args.len(), 1);
                    CalleeContractStatus::FieldUnchanged(parse_field_path_rel(
                        args[0].as_str().expect("FieldPathRelation string"),
                    ))
                }
                other => panic!("unknown CalleeContractStatus ctor `{other}`"),
            }
        }
    }

    fn parse_step(v: &Value) -> InterveningStep {
        if let Some(s) = v.as_str() {
            match s {
                "pureOp" => InterveningStep::PureOp,
                "disjointBaseWrite" => InterveningStep::DisjointBaseWrite,
                "baseReassign" => InterveningStep::BaseReassign,
                other => panic!("unknown nullary InterveningStep `{other}`"),
            }
        } else {
            let ctor = v["ctor"].as_str().expect("step ctor string");
            let args = v["args"].as_array().expect("step args array");
            match ctor {
                "directFieldWrite" => {
                    assert_eq!(args.len(), 1);
                    InterveningStep::DirectFieldWrite(parse_field_path_rel(
                        args[0].as_str().expect("FieldPathRelation string"),
                    ))
                }
                "call" => {
                    assert_eq!(args.len(), 2);
                    InterveningStep::Call {
                        alias_status: parse_alias_status(
                            args[0].as_str().expect("BaseAliasStatus string"),
                        ),
                        contract_status: parse_contract_status(&args[1]),
                    }
                }
                other => panic!("unknown InterveningStep ctor `{other}`"),
            }
        }
    }

    fn parse_decision(s: &str) -> InvarianceDecision {
        match s {
            "preserve" => InvarianceDecision::Preserve,
            "invalidate" => InvarianceDecision::Invalidate,
            other => panic!("unknown InvarianceDecision `{other}`"),
        }
    }

    fn parse_verdict(s: &str) -> Verdict {
        match s {
            "safe" => Verdict::Safe,
            "unknown" => Verdict::Unknown,
            other => panic!("unknown Verdict `{other}`"),
        }
    }

    /// Single-source decision vectors
    /// (`crates/qcore-c-gateway/tests/vectors/field_invariance.vectors.json`),
    /// bound to `QCore.Vectors.FieldInvarianceAcrossCallVectors`.
    #[test]
    fn decision_vectors_hold() {
        let root: Value = serde_json::from_str(VECTORS_JSON).expect("valid vectors JSON");
        assert_eq!(root["schema_version"], 1);
        assert_eq!(root["module"], "field_invariance");
        assert_eq!(root["lean_module"], "QCore.FieldInvarianceAcrossCall");
        assert_eq!(root["lean_audit"], "AuditFieldInvarianceAcrossCall.lean");

        let tables = root["tables"].as_array().expect("tables array");
        assert_eq!(tables.len(), 3);

        // Table 1: step_decision (29 exhaustive vectors)
        let step_table = &tables[0];
        assert_eq!(step_table["name"], "step_decision");
        let step_vecs = step_table["vectors"].as_array().expect("step vectors");
        assert_eq!(step_vecs.len(), 29);
        for row in step_vecs {
            let id = row["id"].as_str().expect("vector id");
            let step = parse_step(&row["input"]["step"]);
            let expected = parse_decision(row["expected"].as_str().expect("expected decision"));
            assert_eq!(
                decide_step(step),
                expected,
                "step_decision vector `{id}` mismatch"
            );
        }

        // Table 2: compose_decision (4 vectors)
        let compose_table = &tables[1];
        assert_eq!(compose_table["name"], "compose_decision");
        let compose_vecs = compose_table["vectors"]
            .as_array()
            .expect("compose vectors");
        assert_eq!(compose_vecs.len(), 4);
        for row in compose_vecs {
            let id = row["id"].as_str().expect("vector id");
            let first = parse_decision(row["input"]["first"].as_str().expect("first"));
            let second = parse_decision(row["input"]["second"].as_str().expect("second"));
            let expected = parse_decision(row["expected"].as_str().expect("expected"));
            assert_eq!(
                compose_decision(first, second),
                expected,
                "compose_decision vector `{id}` mismatch"
            );
        }

        // Table 3: verdict (2 vectors)
        let verdict_table = &tables[2];
        assert_eq!(verdict_table["name"], "verdict");
        let verdict_vecs = verdict_table["vectors"]
            .as_array()
            .expect("verdict vectors");
        assert_eq!(verdict_vecs.len(), 2);
        for row in verdict_vecs {
            let id = row["id"].as_str().expect("vector id");
            let decision = parse_decision(row["input"]["decision"].as_str().expect("decision"));
            let expected = parse_verdict(row["expected"].as_str().expect("expected verdict"));
            assert_eq!(
                decision_verdict(decision),
                expected,
                "verdict vector `{id}` mismatch"
            );
        }
    }

    #[test]
    fn parse_fluent_bit_rule_11rb_clauses() {
        let cases = [
            (
                "ensures normal resource_field_unchanged(ctx, storage_rejected_limit);",
                &["ctx"][..],
                &["ptr<mut, flb_storage_ctx>"][..],
                0usize,
                &["storage_rejected_limit"][..],
            ),
            (
                "resource_field_unchanged(ins, flags)",
                &["config", "ins"][..],
                &["ptr<const, flb_config>", "ptr<mut, flb_input_instance>"][..],
                1usize,
                &["flags"][..],
            ),
            (
                "ensures normal resource_field_unchanged(task, aggregate_keys);",
                &["task"][..],
                &["ptr<const, flb_sp_task>"][..],
                0usize,
                &["aggregate_keys"][..],
            ),
            (
                "ensures normal resource_field_unchanged(task, window.type);",
                &["task"][..],
                &["ptr<mut, flb_sp_task>"][..],
                0usize,
                &["window", "type"][..],
            ),
        ];

        for (clause_text, names, types, expected_idx, expected_path) in cases {
            let parsed =
                parse_field_invariance_clause(clause_text, names, types).expect("valid clause");
            assert_eq!(parsed.param_index, expected_idx);
            let expected_vec: Vec<String> = expected_path.iter().map(|s| (*s).to_owned()).collect();
            assert_eq!(parsed.field_path, expected_vec);
            assert!(parsed.covers_guarded_field(expected_path, false));
            assert!(!parsed.covers_guarded_field(expected_path, true));
        }
    }

    #[test]
    fn reject_invalid_clauses_fail_closed() {
        let names = ["ctx", "count", "pp"];
        let types = ["ptr<mut, flb_ctx>", "usize", "ptr<mut, ptr<mut, u8>>"];

        assert_eq!(
            parse_field_invariance_clause("resource_field_unchanged(ctx, a)", &["ctx"], &[]),
            Err(FieldInvarianceError::ParameterSignatureMismatch { names: 1, types: 0 })
        );
        assert!(matches!(
            parse_field_invariance_clause("other_pred(ctx, flags)", &names, &types),
            Err(FieldInvarianceError::UnexpectedPredicate(_))
        ));
        assert!(matches!(
            parse_field_invariance_clause("resource_field_unchanged(ctx)", &names, &types),
            Err(FieldInvarianceError::WrongArity {
                expected: 2,
                got: 1
            })
        ));
        assert!(matches!(
            parse_field_invariance_clause(
                "resource_field_unchanged(missing, flags)",
                &names,
                &types
            ),
            Err(FieldInvarianceError::UnknownParameter(_))
        ));
        assert!(matches!(
            parse_field_invariance_clause("resource_field_unchanged(count, flags)", &names, &types),
            Err(FieldInvarianceError::NonPointerParameter { .. })
        ));
        assert!(matches!(
            parse_field_invariance_clause("resource_field_unchanged(pp, flags)", &names, &types),
            Err(FieldInvarianceError::NonPointerParameter { .. })
        ));
        for bad_path in ["", ".flags", "flags.", "a..b", "window.1bad", "a b"] {
            let text = format!("resource_field_unchanged(ctx, {bad_path})");
            assert!(
                matches!(
                    parse_field_invariance_clause(&text, &names, &types),
                    Err(FieldInvarianceError::InvalidFieldPath(_))
                ),
                "expected InvalidFieldPath for `{bad_path}`"
            );
        }
    }

    #[test]
    fn nested_field_paths_and_union_aliasing() {
        // Distinct non-overlapping sibling: `a.c` vs `a.b` -> Preserve on write, Invalidate on contract.
        let sibling_rel = classify_path_relation(&["a", "c"], &["a", "b"], false);
        assert_eq!(sibling_rel, FieldPathRelation::DisjointSibling);
        assert_eq!(
            decide_step(InterveningStep::DirectFieldWrite(sibling_rel)),
            InvarianceDecision::Preserve
        );
        assert_eq!(
            decide_step(InterveningStep::Call {
                alias_status: BaseAliasStatus::PassedAsArg,
                contract_status: CalleeContractStatus::FieldUnchanged(sibling_rel),
            }),
            InvarianceDecision::Invalidate
        );

        // Prefix: `a` vs `a.b` -> Invalidate on write, Preserve on contract.
        let prefix_rel = classify_path_relation(&["a"], &["a", "b"], false);
        assert_eq!(prefix_rel, FieldPathRelation::StrictPrefix);
        assert_eq!(
            decide_step(InterveningStep::DirectFieldWrite(prefix_rel)),
            InvarianceDecision::Invalidate
        );
        assert_eq!(
            decide_step(InterveningStep::Call {
                alias_status: BaseAliasStatus::PassedAsArg,
                contract_status: CalleeContractStatus::FieldUnchanged(prefix_rel),
            }),
            InvarianceDecision::Preserve
        );

        // Union-aliased: always Invalidate.
        let union_rel = classify_path_relation(&["a", "c"], &["a", "b"], true);
        assert_eq!(union_rel, FieldPathRelation::UnionAliased);
        assert_eq!(
            decide_step(InterveningStep::DirectFieldWrite(union_rel)),
            InvarianceDecision::Invalidate
        );
        assert_eq!(
            decide_step(InterveningStep::Call {
                alias_status: BaseAliasStatus::PassedAsArg,
                contract_status: CalleeContractStatus::FieldUnchanged(union_rel),
            }),
            InvarianceDecision::Invalidate
        );
    }

    #[test]
    fn sequence_composition_and_monotonicity() {
        let preserving_seq = [
            InterveningStep::PureOp,
            InterveningStep::DisjointBaseWrite,
            InterveningStep::DirectFieldWrite(FieldPathRelation::DisjointSibling),
            InterveningStep::Call {
                alias_status: BaseAliasStatus::Disjoint,
                contract_status: CalleeContractStatus::ContractedNoFieldClause,
            },
            InterveningStep::Call {
                alias_status: BaseAliasStatus::PassedAsArg,
                contract_status: CalleeContractStatus::FieldUnchanged(FieldPathRelation::Exact),
            },
        ];
        assert_eq!(
            decide_sequence(&preserving_seq),
            InvarianceDecision::Preserve
        );
        assert_eq!(
            decision_verdict(decide_sequence(&preserving_seq)),
            Verdict::Safe
        );

        // Adding an uncontracted call anywhere forces Invalidate / Unknown.
        let mut with_uncontracted = preserving_seq.to_vec();
        with_uncontracted.push(InterveningStep::Call {
            alias_status: BaseAliasStatus::Disjoint,
            contract_status: CalleeContractStatus::Uncontracted,
        });
        assert_eq!(
            decide_sequence(&with_uncontracted),
            InvarianceDecision::Invalidate
        );
        assert_eq!(
            decision_verdict(decide_sequence(&with_uncontracted)),
            Verdict::Unknown
        );

        // Monotonicity: appending preserving steps never promotes Invalidate -> Preserve.
        with_uncontracted.push(InterveningStep::PureOp);
        with_uncontracted.push(InterveningStep::Call {
            alias_status: BaseAliasStatus::PassedAsArg,
            contract_status: CalleeContractStatus::FieldUnchanged(FieldPathRelation::Exact),
        });
        assert_eq!(
            decide_sequence(&with_uncontracted),
            InvarianceDecision::Invalidate
        );
    }
}
