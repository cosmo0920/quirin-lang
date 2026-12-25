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

//! Card U14 (§C04.19.5): Callback-member invocation with return-correlated
//! out-parameter (`resource_callback_member_invoked` +
//! `resource_on_return(op, k, resource_out(out_buf, nullable|nonnull))`).
//!
//! Models functions such as ChunkIO's `cio_chunk_get_content_copy`
//! (`lib/chunkio/src/cio_chunk.c`) that both invoke a closed/inert callback
//! member AND conditionally allocate an out-parameter on the return code.
//!
//! The decision functions [`resolve_callback_return_out`],
//! [`decide_free_action`], and [`decide_drop_without_free`] mirror
//! `QCore.CallbackReturnOut` (`proof/QCore/CallbackReturnOut.lean`), bound via
//! single-sourced JSON vectors at
//! `crates/qcore-c-gateway/tests/vectors/callback_return_out.vectors.json`.

use std::fmt;

/// Canonical callback-member invocation predicate (§C04.19.3 / §C04.19.5).
pub const CALLBACK_MEMBER_PREDICATE: &str = "resource_callback_member_invoked";

/// Canonical return-correlated disposition predicate (§C04.13 / §C04.19.5).
pub const RETURN_CORRELATED_PREDICATE: &str = "resource_on_return";

/// Canonical out-parameter custody predicate (§C04.2 / §C04.19.5).
pub const OUT_PARAM_PREDICATE: &str = "resource_out";

/// Relational comparison operator in `resource_on_return(op, k, ...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReturnOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl ReturnOp {
    /// Parse a canonical `.qcore` return-relation operator token.
    pub fn parse(token: &str) -> Option<Self> {
        match token {
            "eq" => Some(Self::Eq),
            "ne" => Some(Self::Ne),
            "lt" => Some(Self::Lt),
            "le" => Some(Self::Le),
            "gt" => Some(Self::Gt),
            "ge" => Some(Self::Ge),
            _ => None,
        }
    }

    /// Evaluate `value OP threshold`.
    pub const fn holds(self, value: i64, threshold: i64) -> bool {
        match self {
            Self::Eq => value == threshold,
            Self::Ne => value != threshold,
            Self::Lt => value < threshold,
            Self::Le => value <= threshold,
            Self::Gt => value > threshold,
            Self::Ge => value >= threshold,
        }
    }
}

/// Parsed and validated `resource_callback_member_invoked(holder, TAG.FIELD, ...)` clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CallbackMemberSpec {
    /// Zero-based index of the holder struct pointer parameter.
    pub holder_param: usize,
    /// Parameter name of the holder struct pointer.
    pub holder_name: String,
    /// Struct tag naming the callback slot's owner record (e.g. `"cio_ctx"`).
    pub struct_tag: String,
    /// Field name of the callback member (e.g. `"log_cb"`).
    pub field_name: String,
    /// Additional callback argument tokens, if any.
    pub args: Vec<String>,
}

/// Parsed and validated `resource_on_return(op, k, resource_out(out_param, nullable|nonnull))` clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReturnCorrelatedOutSpec {
    /// Return-code relation operator (e.g. `ReturnOp::Eq`).
    pub op: ReturnOp,
    /// Integer threshold constant (e.g. `0`).
    pub threshold: i64,
    /// Zero-based index of the out-parameter slot.
    pub out_param: usize,
    /// Parameter name of the out-parameter slot (e.g. `"out_buf"`).
    pub out_name: String,
    /// Whether the allocated out-parameter pointer may be `NULL`.
    pub nullable: bool,
}

/// Validated §C04.19.5 composition of a callback-member invocation and a
/// return-correlated out-parameter allocation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CallbackReturnOutClause {
    pub callback: CallbackMemberSpec,
    pub on_return_out: ReturnCorrelatedOutSpec,
}

/// Abstract effect status of the invoked struct-member callback candidate set,
/// mirroring `QCore.CallbackReturnOut.CallbackMemberState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallbackMemberState {
    /// Closed candidate set and every candidate is proved inert on custody / out-slot.
    ProvedInert,
    /// Candidate set is open (unregistered callbacks may exist): fail-closed.
    OpenCandidateSet,
    /// Candidate effect on custody / out-slot is unproved or mutating: fail-closed.
    UnprovedMutating,
    /// At least one candidate is known to release or clobber the out-slot: `Unsafe`.
    KnownViolating,
}

/// Abstract return-code branch status at the caller's test of the call result,
/// mirroring `QCore.CallbackReturnOut.ReturnBranchState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReturnBranchState {
    /// Branch condition implies the declared success return relation.
    MatchesSuccess,
    /// Branch condition implies the complement (failure) return relation.
    MatchesFailure,
    /// Return code is untested, discarded, overwritten, or incomparable.
    Untested,
}

/// Resolved custody decision for a §C04.19.5 call,
/// mirroring `QCore.CallbackReturnOut.CallbackReturnOutDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallbackReturnOutDecision {
    /// Callback proved inert + success branch: caller owns `out_param` and must free it.
    OutOwned { out_param: usize, nullable: bool },
    /// Callback proved inert + failure branch: `out_param` was not written.
    OutUnwritten { out_param: usize },
    /// Open/unproved callback or untested return: fail-closed `Unknown`.
    RefuseUnknown,
    /// Known-violating callback (releases/clobbers out-slot): `Unsafe`.
    UnsafeCallback,
}

/// Join-ordered verdict (`Safe < Unknown < Unsafe`),
/// mirroring `QCore.CallbackReturnOut.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
    Unsafe,
}

/// Validation and parse errors for §C04.19.5 callback-plus-return out-param clauses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallbackReturnOutError {
    /// `param_names` and `param_types` had different lengths.
    ParameterSignatureMismatch { names: usize, types: usize },
    /// The clause text did not have the expected `predicate(...)` shape.
    MalformedClause(String),
    /// The clause named a different predicate than expected.
    UnexpectedPredicate { expected: &'static str, got: String },
    /// Wrong number of arguments.
    WrongArity {
        predicate: &'static str,
        expected: &'static str,
        got: usize,
    },
    /// The callback member target was not a single-level `TAG.FIELD` identifier path.
    MalformedMemberPath(String),
    /// A referenced parameter does not exist in the declaration.
    UnknownParameter(String),
    /// The holder parameter is not a depth-one pointer type (`ptr<mut|const, T>`).
    NonPointerHolderParameter { name: String, ty: String },
    /// The out-parameter is not a mutable depth-two pointer type (`ptr<mut, ptr<...>>`).
    NonOutSlotParameter { name: String, ty: String },
    /// The holder parameter and out-parameter aliased the same parameter index.
    HolderAliasesOutParam { param: String },
    /// The return-code operator was not one of `eq`, `ne`, `lt`, `le`, `gt`, `ge`.
    InvalidReturnOp(String),
    /// The return-code threshold was not a signed 64-bit integer literal.
    InvalidReturnThreshold(String),
    /// The nested out-parameter clause was malformed or used the wrong predicate.
    MalformedOutClause(String),
    /// The out-parameter nullability was neither `nullable` nor `nonnull`.
    InvalidNullability(String),
}

impl fmt::Display for CallbackReturnOutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed callback-return-out clause: `{text}`")
            }
            Self::UnexpectedPredicate { expected, got } => {
                write!(f, "expected predicate `{expected}`, found `{got}`")
            }
            Self::WrongArity {
                predicate,
                expected,
                got,
            } => write!(f, "`{predicate}` expects {expected} argument(s), got {got}"),
            Self::MalformedMemberPath(path) => write!(
                f,
                "malformed callback member path `{path}`: expected single-level `TAG.FIELD`"
            ),
            Self::UnknownParameter(name) => write!(f, "unknown parameter `{name}`"),
            Self::NonPointerHolderParameter { name, ty } => write!(
                f,
                "holder parameter `{name}` must have a depth-one pointer type, not `{ty}`"
            ),
            Self::NonOutSlotParameter { name, ty } => write!(
                f,
                "out parameter `{name}` must have a mutable pointer-to-pointer type, not `{ty}`"
            ),
            Self::HolderAliasesOutParam { param } => write!(
                f,
                "callback holder parameter and out-parameter cannot alias `{param}`"
            ),
            Self::InvalidReturnOp(op) => write!(
                f,
                "invalid return operator `{op}`: expected one of eq, ne, lt, le, gt, ge"
            ),
            Self::InvalidReturnThreshold(raw) => write!(
                f,
                "invalid return threshold `{raw}`: expected signed integer"
            ),
            Self::MalformedOutClause(raw) => write!(
                f,
                "malformed nested `{OUT_PARAM_PREDICATE}` clause: `{raw}`"
            ),
            Self::InvalidNullability(word) => write!(
                f,
                "invalid nullability `{word}`: expected `nullable` or `nonnull`"
            ),
        }
    }
}

impl std::error::Error for CallbackReturnOutError {}

/// Returns `true` iff `ident` is a valid ASCII C / QCore identifier.
fn is_valid_ident(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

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

/// Returns `true` iff `ty` is a mutable depth-two `.qcore` pointer type
/// (`ptr<mut, ptr<mut|const, T>>`), as required for an out-parameter slot.
fn is_mutable_out_slot_type(ty: &str) -> bool {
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
    if qual.trim() != "mut" {
        return false;
    }
    is_depth_one_pointer_type(pointee.trim())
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

/// Split top-level comma-separated arguments, respecting nested `(...)`.
fn split_top_level_args(args_str: &str) -> Result<Vec<&str>, ()> {
    if args_str.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut depth: usize = 0;
    let mut start = 0;
    for (idx, ch) in args_str.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    return Err(());
                }
                depth -= 1;
            }
            ',' if depth == 0 => {
                out.push(args_str[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(());
    }
    out.push(args_str[start..].trim());
    Ok(out)
}

/// Parse and validate a `resource_callback_member_invoked(holder, TAG.FIELD, ...)` clause.
pub fn parse_callback_member_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<CallbackMemberSpec, CallbackReturnOutError> {
    if param_names.len() != param_types.len() {
        return Err(CallbackReturnOutError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(CallbackReturnOutError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(CallbackReturnOutError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != CALLBACK_MEMBER_PREDICATE {
        return Err(CallbackReturnOutError::UnexpectedPredicate {
            expected: CALLBACK_MEMBER_PREDICATE,
            got: predicate.to_owned(),
        });
    }

    let args_str = &body[open_idx + 1..body.len() - 1];
    let args = split_top_level_args(args_str)
        .map_err(|()| CallbackReturnOutError::MalformedClause(text.to_owned()))?;
    if args.len() < 2 {
        return Err(CallbackReturnOutError::WrongArity {
            predicate: CALLBACK_MEMBER_PREDICATE,
            expected: "at least 2",
            got: args.len(),
        });
    }

    let holder_name = args[0];
    let Some(holder_param) = param_names.iter().position(|&p| p == holder_name) else {
        return Err(CallbackReturnOutError::UnknownParameter(
            holder_name.to_owned(),
        ));
    };
    let holder_ty = param_types[holder_param];
    if !is_depth_one_pointer_type(holder_ty) {
        return Err(CallbackReturnOutError::NonPointerHolderParameter {
            name: holder_name.to_owned(),
            ty: holder_ty.to_owned(),
        });
    }

    let member_path = args[1];
    let Some((struct_tag, field_name)) = member_path.split_once('.') else {
        return Err(CallbackReturnOutError::MalformedMemberPath(
            member_path.to_owned(),
        ));
    };
    if field_name.contains('.') || !is_valid_ident(struct_tag) || !is_valid_ident(field_name) {
        return Err(CallbackReturnOutError::MalformedMemberPath(
            member_path.to_owned(),
        ));
    }

    let extra_args: Vec<String> = args[2..].iter().map(|s| (*s).to_owned()).collect();
    if extra_args.iter().any(|a| a.is_empty()) {
        return Err(CallbackReturnOutError::MalformedClause(text.to_owned()));
    }

    Ok(CallbackMemberSpec {
        holder_param,
        holder_name: holder_name.to_owned(),
        struct_tag: struct_tag.to_owned(),
        field_name: field_name.to_owned(),
        args: extra_args,
    })
}

/// Parse and validate a `resource_on_return(op, k, resource_out(out_param, nullable|nonnull))` clause.
pub fn parse_return_out_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<ReturnCorrelatedOutSpec, CallbackReturnOutError> {
    if param_names.len() != param_types.len() {
        return Err(CallbackReturnOutError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(CallbackReturnOutError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(CallbackReturnOutError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != RETURN_CORRELATED_PREDICATE {
        return Err(CallbackReturnOutError::UnexpectedPredicate {
            expected: RETURN_CORRELATED_PREDICATE,
            got: predicate.to_owned(),
        });
    }

    let args_str = &body[open_idx + 1..body.len() - 1];
    let args = split_top_level_args(args_str)
        .map_err(|()| CallbackReturnOutError::MalformedClause(text.to_owned()))?;
    if args.len() != 3 {
        return Err(CallbackReturnOutError::WrongArity {
            predicate: RETURN_CORRELATED_PREDICATE,
            expected: "3",
            got: args.len(),
        });
    }

    let op = ReturnOp::parse(args[0])
        .ok_or_else(|| CallbackReturnOutError::InvalidReturnOp(args[0].to_owned()))?;
    let threshold = args[1]
        .parse::<i64>()
        .map_err(|_| CallbackReturnOutError::InvalidReturnThreshold(args[1].to_owned()))?;

    let nested = args[2];
    let Some(nested_open) = nested.find('(') else {
        return Err(CallbackReturnOutError::MalformedOutClause(
            nested.to_owned(),
        ));
    };
    if !nested.ends_with(')') {
        return Err(CallbackReturnOutError::MalformedOutClause(
            nested.to_owned(),
        ));
    }
    let nested_pred = nested[..nested_open].trim();
    if nested_pred != OUT_PARAM_PREDICATE {
        return Err(CallbackReturnOutError::UnexpectedPredicate {
            expected: OUT_PARAM_PREDICATE,
            got: nested_pred.to_owned(),
        });
    }
    let nested_args = split_top_level_args(&nested[nested_open + 1..nested.len() - 1])
        .map_err(|()| CallbackReturnOutError::MalformedOutClause(nested.to_owned()))?;
    if nested_args.len() != 2 {
        return Err(CallbackReturnOutError::WrongArity {
            predicate: OUT_PARAM_PREDICATE,
            expected: "2",
            got: nested_args.len(),
        });
    }

    let out_name = nested_args[0];
    let Some(out_param) = param_names.iter().position(|&p| p == out_name) else {
        return Err(CallbackReturnOutError::UnknownParameter(
            out_name.to_owned(),
        ));
    };
    let out_ty = param_types[out_param];
    if !is_mutable_out_slot_type(out_ty) {
        return Err(CallbackReturnOutError::NonOutSlotParameter {
            name: out_name.to_owned(),
            ty: out_ty.to_owned(),
        });
    }

    let nullable = match nested_args[1] {
        "nullable" => true,
        "nonnull" => false,
        other => {
            return Err(CallbackReturnOutError::InvalidNullability(other.to_owned()));
        }
    };

    Ok(ReturnCorrelatedOutSpec {
        op,
        threshold,
        out_param,
        out_name: out_name.to_owned(),
        nullable,
    })
}

/// Validate a §C04.19.5 pair of `resource_callback_member_invoked` and
/// `resource_on_return(..., resource_out(...))` clauses on one declaration.
pub fn validate_callback_return_out(
    callback_clause: &str,
    return_out_clause: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<CallbackReturnOutClause, CallbackReturnOutError> {
    let callback = parse_callback_member_clause(callback_clause, param_names, param_types)?;
    let on_return_out = parse_return_out_clause(return_out_clause, param_names, param_types)?;
    if callback.holder_param == on_return_out.out_param {
        return Err(CallbackReturnOutError::HolderAliasesOutParam {
            param: callback.holder_name,
        });
    }
    Ok(CallbackReturnOutClause {
        callback,
        on_return_out,
    })
}

/// Fail-closed decision table mirroring
/// `QCore.CallbackReturnOut.resolveCallbackReturnOut`.
pub const fn resolve_callback_return_out(
    out_param: usize,
    cb_state: CallbackMemberState,
    ret_state: ReturnBranchState,
    nullable: bool,
) -> CallbackReturnOutDecision {
    match (cb_state, ret_state) {
        (CallbackMemberState::ProvedInert, ReturnBranchState::MatchesSuccess) => {
            CallbackReturnOutDecision::OutOwned {
                out_param,
                nullable,
            }
        }
        (CallbackMemberState::ProvedInert, ReturnBranchState::MatchesFailure) => {
            CallbackReturnOutDecision::OutUnwritten { out_param }
        }
        (CallbackMemberState::ProvedInert, ReturnBranchState::Untested) => {
            CallbackReturnOutDecision::RefuseUnknown
        }
        (CallbackMemberState::OpenCandidateSet, _) => CallbackReturnOutDecision::RefuseUnknown,
        (CallbackMemberState::UnprovedMutating, _) => CallbackReturnOutDecision::RefuseUnknown,
        (CallbackMemberState::KnownViolating, _) => CallbackReturnOutDecision::UnsafeCallback,
    }
}

/// Single-action verdict for freeing the out-parameter slot, mirroring
/// `QCore.CallbackReturnOut.decideFreeAction`.
pub const fn decide_free_action(decision: CallbackReturnOutDecision) -> Verdict {
    match decision {
        CallbackReturnOutDecision::OutOwned { .. } => Verdict::Safe,
        CallbackReturnOutDecision::OutUnwritten { .. } => Verdict::Unsafe,
        CallbackReturnOutDecision::RefuseUnknown => Verdict::Unknown,
        CallbackReturnOutDecision::UnsafeCallback => Verdict::Unsafe,
    }
}

/// Single-action verdict for dropping the out-parameter slot without freeing it,
/// mirroring `QCore.CallbackReturnOut.decideDropWithoutFree`.
pub const fn decide_drop_without_free(decision: CallbackReturnOutDecision) -> Verdict {
    match decision {
        CallbackReturnOutDecision::OutOwned { .. } => Verdict::Unsafe,
        CallbackReturnOutDecision::OutUnwritten { .. } => Verdict::Safe,
        CallbackReturnOutDecision::RefuseUnknown => Verdict::Unknown,
        CallbackReturnOutDecision::UnsafeCallback => Verdict::Unsafe,
    }
}

impl CallbackReturnOutClause {
    /// Resolve this validated §C04.19.5 clause against a call site's callback
    /// and return-branch states.
    pub const fn resolve(
        &self,
        cb_state: CallbackMemberState,
        ret_state: ReturnBranchState,
    ) -> CallbackReturnOutDecision {
        resolve_callback_return_out(
            self.on_return_out.out_param,
            cb_state,
            ret_state,
            self.on_return_out.nullable,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS_JSON: &str =
        include_str!("../../qcore-c-gateway/tests/vectors/callback_return_out.vectors.json");

    fn parse_cb_state(s: &str) -> CallbackMemberState {
        match s {
            "provedInert" => CallbackMemberState::ProvedInert,
            "openCandidateSet" => CallbackMemberState::OpenCandidateSet,
            "unprovedMutating" => CallbackMemberState::UnprovedMutating,
            "knownViolating" => CallbackMemberState::KnownViolating,
            other => panic!("unknown CallbackMemberState `{other}`"),
        }
    }

    fn parse_ret_state(s: &str) -> ReturnBranchState {
        match s {
            "matchesSuccess" => ReturnBranchState::MatchesSuccess,
            "matchesFailure" => ReturnBranchState::MatchesFailure,
            "untested" => ReturnBranchState::Untested,
            other => panic!("unknown ReturnBranchState `{other}`"),
        }
    }

    fn parse_decision(val: &Value) -> CallbackReturnOutDecision {
        if let Some(s) = val.as_str() {
            return match s {
                "refuseUnknown" => CallbackReturnOutDecision::RefuseUnknown,
                "unsafeCallback" => CallbackReturnOutDecision::UnsafeCallback,
                other => panic!("unknown nullary CallbackReturnOutDecision `{other}`"),
            };
        }
        let ctor = val["ctor"]
            .as_str()
            .expect("ctor object must have string `ctor`");
        let args = val["args"]
            .as_array()
            .expect("ctor object must have array `args`");
        match ctor {
            "outOwned" => {
                assert_eq!(args.len(), 2);
                CallbackReturnOutDecision::OutOwned {
                    out_param: args[0].as_u64().expect("out_param must be u64") as usize,
                    nullable: args[1].as_bool().expect("nullable must be bool"),
                }
            }
            "outUnwritten" => {
                assert_eq!(args.len(), 1);
                CallbackReturnOutDecision::OutUnwritten {
                    out_param: args[0].as_u64().expect("out_param must be u64") as usize,
                }
            }
            other => panic!("unknown CallbackReturnOutDecision ctor `{other}`"),
        }
    }

    fn parse_verdict(s: &str) -> Verdict {
        match s {
            "safe" => Verdict::Safe,
            "unknown" => Verdict::Unknown,
            "unsafe_" => Verdict::Unsafe,
            other => panic!("unknown Verdict `{other}`"),
        }
    }

    /// Single-source decision vectors
    /// (`crates/qcore-c-gateway/tests/vectors/callback_return_out.vectors.json`),
    /// bound to `QCore.Vectors.CallbackReturnOutVectors`.
    #[test]
    fn decision_vectors_match_lean_proof() {
        let root: Value = serde_json::from_str(VECTORS_JSON)
            .expect("callback_return_out.vectors.json must parse as valid JSON");
        assert_eq!(root["schema_version"].as_u64(), Some(1));
        assert_eq!(root["module"].as_str(), Some("callback_return_out"));
        assert_eq!(
            root["lean_module"].as_str(),
            Some("QCore.CallbackReturnOut")
        );

        let tables = root["tables"]
            .as_array()
            .expect("`tables` must be a JSON array");
        assert_eq!(tables.len(), 3);

        let mut saw_resolve = false;
        let mut saw_free = false;
        let mut saw_drop = false;

        for table in tables {
            let name = table["name"].as_str().expect("table name");
            let vectors = table["vectors"].as_array().expect("table vectors");
            let expected_count = table["expected_count"]
                .as_u64()
                .expect("expected_count must be present") as usize;
            assert_eq!(
                vectors.len(),
                expected_count,
                "table `{name}` vector count mismatch"
            );

            match name {
                "resolve" => {
                    saw_resolve = true;
                    assert_eq!(vectors.len(), 26);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let inp = &vec["input"];
                        let out_param = inp["out_param"].as_u64().expect("out_param") as usize;
                        let cb_state = parse_cb_state(inp["cb_state"].as_str().expect("cb_state"));
                        let ret_state =
                            parse_ret_state(inp["ret_state"].as_str().expect("ret_state"));
                        let nullable = inp["nullable"].as_bool().expect("nullable");
                        let expected = parse_decision(&vec["expected"]);
                        let actual =
                            resolve_callback_return_out(out_param, cb_state, ret_state, nullable);
                        assert_eq!(actual, expected, "resolve vector `{id}` mismatch");
                    }
                }
                "free_action" => {
                    saw_free = true;
                    assert_eq!(vectors.len(), 5);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let decision = parse_decision(&vec["input"]["decision"]);
                        let expected = parse_verdict(vec["expected"].as_str().expect("expected"));
                        assert_eq!(
                            decide_free_action(decision),
                            expected,
                            "free_action vector `{id}` mismatch"
                        );
                    }
                }
                "drop_action" => {
                    saw_drop = true;
                    assert_eq!(vectors.len(), 5);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let decision = parse_decision(&vec["input"]["decision"]);
                        let expected = parse_verdict(vec["expected"].as_str().expect("expected"));
                        assert_eq!(
                            decide_drop_without_free(decision),
                            expected,
                            "drop_action vector `{id}` mismatch"
                        );
                    }
                }
                other => panic!("unexpected vector table `{other}`"),
            }
        }

        assert!(saw_resolve && saw_free && saw_drop);
    }

    #[test]
    fn validate_chunkio_content_copy_shape() {
        let names = ["ch", "out_buf", "out_size"];
        let types = ["ptr<mut, u8>", "ptr<mut, ptr<mut, u8>>", "ptr<mut, usize>"];

        let clause = validate_callback_return_out(
            "ensures normal resource_callback_member_invoked(ch, cio_ctx.log_cb);",
            "ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));",
            &names,
            &types,
        )
        .expect("cio_chunk_get_content_copy clauses should validate");

        assert_eq!(clause.callback.holder_param, 0);
        assert_eq!(clause.callback.struct_tag, "cio_ctx");
        assert_eq!(clause.callback.field_name, "log_cb");
        assert_eq!(clause.on_return_out.op, ReturnOp::Eq);
        assert_eq!(clause.on_return_out.threshold, 0);
        assert_eq!(clause.on_return_out.out_param, 1);
        assert!(!clause.on_return_out.nullable);

        assert_eq!(
            clause.resolve(
                CallbackMemberState::ProvedInert,
                ReturnBranchState::MatchesSuccess
            ),
            CallbackReturnOutDecision::OutOwned {
                out_param: 1,
                nullable: false
            }
        );
        assert_eq!(
            clause.resolve(
                CallbackMemberState::ProvedInert,
                ReturnBranchState::MatchesFailure
            ),
            CallbackReturnOutDecision::OutUnwritten { out_param: 1 }
        );
        assert_eq!(
            clause.resolve(
                CallbackMemberState::OpenCandidateSet,
                ReturnBranchState::MatchesSuccess
            ),
            CallbackReturnOutDecision::RefuseUnknown
        );
        assert_eq!(
            clause.resolve(
                CallbackMemberState::KnownViolating,
                ReturnBranchState::MatchesFailure
            ),
            CallbackReturnOutDecision::UnsafeCallback
        );
    }

    #[test]
    fn reject_invalid_clauses_fail_closed() {
        let names = ["ch", "out_buf"];
        let types = ["ptr<mut, u8>", "ptr<mut, ptr<mut, u8>>"];

        assert!(matches!(
            parse_callback_member_clause(
                "resource_callback_member_invoked(ch, badpath)",
                &names,
                &types
            ),
            Err(CallbackReturnOutError::MalformedMemberPath(_))
        ));

        assert!(matches!(
            parse_return_out_clause(
                "resource_on_return(eq, 0, resource_out(ch, nonnull))",
                &names,
                &types
            ),
            Err(CallbackReturnOutError::NonOutSlotParameter { .. })
        ));

        assert!(matches!(
            parse_return_out_clause(
                "resource_on_return(bogus, 0, resource_out(out_buf, nonnull))",
                &names,
                &types
            ),
            Err(CallbackReturnOutError::InvalidReturnOp(_))
        ));

        assert!(matches!(
            parse_return_out_clause(
                "resource_on_return(eq, 0, resource_out(out_buf, maybe))",
                &names,
                &types
            ),
            Err(CallbackReturnOutError::InvalidNullability(_))
        ));
    }
}
