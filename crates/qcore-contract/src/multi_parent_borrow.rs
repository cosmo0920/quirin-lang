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

//! Card U13 (§C04.15.2): Multi-parent borrowed result
//! (`resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`).
//!
//! Models functions such as Fluent Bit's `flb_utils_resolve_config_path`
//! (`src/flb_utils.c`) that return a pointer borrowed from one of multiple
//! candidate input parents (`p1`, `p2`, ...). The returned view is live iff
//! ALL candidate parents are still live, becomes dangling as soon as ANY
//! candidate parent is released, and destroying the returned view directly
//! is `Unsafe` (`ViolationKind::InvalidRelease`).
//!
//! The decision functions [`resolve_multi_parent_borrow`],
//! [`decide_use_action`], [`decide_destroy_action`], and
//! [`decide_drop_without_destroy`] mirror `QCore.MultiParentBorrow`
//! (`proof/QCore/MultiParentBorrow.lean`), bound via single-sourced JSON
//! vectors at
//! `crates/qcore-c-gateway/tests/vectors/multi_parent_borrow.vectors.json`.

use std::collections::HashSet;
use std::fmt;

/// Canonical predicate name in `.qcore` / `.qv` contract clauses (§C04.15.2).
pub const PREDICATE_NAME: &str = "resource_return_borrowed_from_any";

/// Parsed and validated §C04.15.2 multi-parent borrowed result clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MultiParentBorrow {
    /// Zero-based indices of the candidate parent pointer parameters (non-empty).
    pub parent_params: Vec<usize>,
    /// Parameter names of the candidate parent pointers, matching `parent_params`.
    pub parent_names: Vec<String>,
    /// Whether the returned borrowed pointer may be `NULL`.
    pub nullable: bool,
}

/// Abstract liveness state of a candidate parent parameter,
/// mirroring `QCore.MultiParentBorrow.ParentState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParentState {
    /// Parent is proved live.
    Live,
    /// Parent has been released / freed / invalidated.
    Released,
    /// Parent liveness is statically undecided (fail-closed).
    Unknown,
}

/// Resolved view state for `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`,
/// mirroring `QCore.MultiParentBorrow.MultiParentBorrowDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MultiParentBorrowDecision {
    /// Non-empty parent list and ALL candidate parents are `Live`.
    BorrowedLive { nullable: bool },
    /// Non-empty parent list and AT LEAST ONE candidate parent is `Released`.
    Dangling,
    /// Empty parent list, or no parent is `Released` and at least one is `Unknown`.
    RefuseUnknown,
}

/// Join-ordered verdict (`Safe < Unknown < Unsafe`), mirroring
/// `QCore.MultiParentBorrow.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
    Unsafe,
}

/// Recorded safety violation class, mirroring
/// `QCore.MultiParentBorrow.ViolationKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViolationKind {
    None,
    InvalidRelease,
    UseAfterRelease,
}

/// Validation and parse errors for
/// `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MultiParentBorrowError {
    /// `param_names` and `param_types` had different lengths.
    ParameterSignatureMismatch { names: usize, types: usize },
    /// The clause text did not have the expected `predicate(...)` form.
    MalformedClause(String),
    /// The clause named a different predicate.
    UnexpectedPredicate(String),
    /// No parent parameters were supplied (empty parent list is rejected fail-closed).
    EmptyParentList,
    /// A parent argument was not a valid ASCII C / QCore identifier.
    MalformedParentName(String),
    /// A parent parameter was listed more than once in the same clause.
    DuplicateParent(String),
    /// A named parent parameter does not exist in the declaration.
    UnknownParameter(String),
    /// A parent parameter is not a depth-one pointer type (`ptr<mut, ...>` or `ptr<const, ...>`).
    NonPointerParentParameter { name: String, ty: String },
    /// The final argument was neither `nullable` nor `nonnull`.
    InvalidNullability(String),
}

impl fmt::Display for MultiParentBorrowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed multi-parent borrow clause: `{text}`")
            }
            Self::UnexpectedPredicate(pred) => {
                write!(f, "expected predicate `{PREDICATE_NAME}`, found `{pred}`")
            }
            Self::EmptyParentList => write!(
                f,
                "`{PREDICATE_NAME}` requires at least one parent parameter before nullability"
            ),
            Self::MalformedParentName(name) => {
                write!(f, "malformed parent parameter identifier `{name}`")
            }
            Self::DuplicateParent(name) => {
                write!(
                    f,
                    "duplicate parent parameter `{name}` in `{PREDICATE_NAME}`"
                )
            }
            Self::UnknownParameter(name) => write!(f, "unknown parent parameter `{name}`"),
            Self::NonPointerParentParameter { name, ty } => write!(
                f,
                "parent parameter `{name}` must have a depth-one pointer type, not `{ty}`"
            ),
            Self::InvalidNullability(word) => write!(
                f,
                "invalid nullability `{word}`: expected `nullable` or `nonnull`"
            ),
        }
    }
}

impl std::error::Error for MultiParentBorrowError {}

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

/// Parse and validate a §C04.15.2
/// `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)` clause
/// (either bare predicate or `ensures normal ...;`) against a declaration's
/// parameter names and types.
pub fn parse_multi_parent_borrow_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<MultiParentBorrow, MultiParentBorrowError> {
    if param_names.len() != param_types.len() {
        return Err(MultiParentBorrowError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(MultiParentBorrowError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(MultiParentBorrowError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != PREDICATE_NAME {
        return Err(MultiParentBorrowError::UnexpectedPredicate(
            predicate.to_owned(),
        ));
    }

    let args_str = &body[open_idx + 1..body.len() - 1];
    let args: Vec<&str> = if args_str.trim().is_empty() {
        Vec::new()
    } else {
        args_str.split(',').map(str::trim).collect()
    };

    if args.is_empty() {
        return Err(MultiParentBorrowError::EmptyParentList);
    }

    let (nullability_word, parent_args) = args
        .split_last()
        .ok_or(MultiParentBorrowError::EmptyParentList)?;

    let nullable = match *nullability_word {
        "nullable" => true,
        "nonnull" => false,
        other => {
            return Err(MultiParentBorrowError::InvalidNullability(other.to_owned()));
        }
    };

    if parent_args.is_empty() {
        return Err(MultiParentBorrowError::EmptyParentList);
    }

    let mut parent_params = Vec::with_capacity(parent_args.len());
    let mut parent_names = Vec::with_capacity(parent_args.len());
    let mut seen = HashSet::with_capacity(parent_args.len());

    for &parent_name in parent_args {
        if !is_valid_ident(parent_name) {
            return Err(MultiParentBorrowError::MalformedParentName(
                parent_name.to_owned(),
            ));
        }
        if !seen.insert(parent_name) {
            return Err(MultiParentBorrowError::DuplicateParent(
                parent_name.to_owned(),
            ));
        }
        let idx = param_names
            .iter()
            .position(|&name| name == parent_name)
            .ok_or_else(|| MultiParentBorrowError::UnknownParameter(parent_name.to_owned()))?;
        let ty = param_types[idx];
        if !is_depth_one_pointer_type(ty) {
            return Err(MultiParentBorrowError::NonPointerParentParameter {
                name: parent_name.to_owned(),
                ty: ty.to_owned(),
            });
        }
        parent_params.push(idx);
        parent_names.push(parent_name.to_owned());
    }

    Ok(MultiParentBorrow {
        parent_params,
        parent_names,
        nullable,
    })
}

/// Resolve the view state of a `resource_return_borrowed_from_any` result from
/// the liveness states of all candidate parents.
///
/// Mirrors `QCore.MultiParentBorrow.resolveMultiParentBorrow`:
/// - Empty parent list -> `RefuseUnknown` (fail-closed)
/// - Any parent `Released` -> `Dangling`
/// - No parent `Released`, any parent `Unknown` -> `RefuseUnknown`
/// - All parents `Live` -> `BorrowedLive { nullable }`
pub fn resolve_multi_parent_borrow(
    parent_states: &[ParentState],
    nullable: bool,
) -> MultiParentBorrowDecision {
    if parent_states.is_empty() {
        return MultiParentBorrowDecision::RefuseUnknown;
    }
    if parent_states.contains(&ParentState::Released) {
        return MultiParentBorrowDecision::Dangling;
    }
    if parent_states.contains(&ParentState::Unknown) {
        return MultiParentBorrowDecision::RefuseUnknown;
    }
    MultiParentBorrowDecision::BorrowedLive { nullable }
}

/// Single-action verdict for using / dereferencing the borrowed view.
///
/// Mirrors `QCore.MultiParentBorrow.decideUseAction`.
pub const fn decide_use_action(decision: MultiParentBorrowDecision) -> Verdict {
    match decision {
        MultiParentBorrowDecision::BorrowedLive { .. } => Verdict::Safe,
        MultiParentBorrowDecision::Dangling => Verdict::Unsafe,
        MultiParentBorrowDecision::RefuseUnknown => Verdict::Unknown,
    }
}

/// Single-action verdict for destroying the borrowed view directly.
///
/// A multi-parent borrowed view never carries ownership, so direct destruction
/// is always `Unsafe` (`ViolationKind::InvalidRelease`).
///
/// Mirrors `QCore.MultiParentBorrow.decideDestroyAction`.
pub const fn decide_destroy_action(decision: MultiParentBorrowDecision) -> Verdict {
    match decision {
        MultiParentBorrowDecision::BorrowedLive { .. }
        | MultiParentBorrowDecision::Dangling
        | MultiParentBorrowDecision::RefuseUnknown => Verdict::Unsafe,
    }
}

/// Single-action verdict for dropping the borrowed view without destroying it.
///
/// Mirrors `QCore.MultiParentBorrow.decideDropWithoutDestroy`.
pub const fn decide_drop_without_destroy(decision: MultiParentBorrowDecision) -> Verdict {
    match decision {
        MultiParentBorrowDecision::BorrowedLive { .. } | MultiParentBorrowDecision::Dangling => {
            Verdict::Safe
        }
        MultiParentBorrowDecision::RefuseUnknown => Verdict::Unknown,
    }
}

/// Violation kind for using / dereferencing the borrowed view.
///
/// Mirrors `QCore.MultiParentBorrow.decideUseViolation`.
pub const fn decide_use_violation(decision: MultiParentBorrowDecision) -> ViolationKind {
    match decision {
        MultiParentBorrowDecision::BorrowedLive { .. }
        | MultiParentBorrowDecision::RefuseUnknown => ViolationKind::None,
        MultiParentBorrowDecision::Dangling => ViolationKind::UseAfterRelease,
    }
}

/// Violation kind for destroying the borrowed view directly.
///
/// Mirrors `QCore.MultiParentBorrow.decideDestroyViolation`.
pub const fn decide_destroy_violation(decision: MultiParentBorrowDecision) -> ViolationKind {
    match decision {
        MultiParentBorrowDecision::BorrowedLive { .. }
        | MultiParentBorrowDecision::Dangling
        | MultiParentBorrowDecision::RefuseUnknown => ViolationKind::InvalidRelease,
    }
}

impl MultiParentBorrow {
    /// Resolve this clause against the parent liveness states at a call site.
    /// Fails closed to `RefuseUnknown` if the parent list is empty or the state
    /// slice length does not match `self.parent_params.len()`.
    pub fn resolve(&self, parent_states: &[ParentState]) -> MultiParentBorrowDecision {
        if self.parent_params.is_empty() || parent_states.len() != self.parent_params.len() {
            return MultiParentBorrowDecision::RefuseUnknown;
        }
        resolve_multi_parent_borrow(parent_states, self.nullable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS_JSON: &str =
        include_str!("../../qcore-c-gateway/tests/vectors/multi_parent_borrow.vectors.json");

    fn parse_parent_state(s: &str) -> ParentState {
        match s {
            "live" => ParentState::Live,
            "released" => ParentState::Released,
            "unknown" => ParentState::Unknown,
            other => panic!("unknown ParentState `{other}`"),
        }
    }

    fn parse_decision(val: &Value) -> MultiParentBorrowDecision {
        if let Some(s) = val.as_str() {
            return match s {
                "dangling" => MultiParentBorrowDecision::Dangling,
                "refuseUnknown" => MultiParentBorrowDecision::RefuseUnknown,
                other => panic!("unknown nullary MultiParentBorrowDecision `{other}`"),
            };
        }
        let ctor = val["ctor"]
            .as_str()
            .expect("ctor object must have string `ctor`");
        let args = val["args"]
            .as_array()
            .expect("ctor object must have array `args`");
        match ctor {
            "borrowedLive" => {
                assert_eq!(args.len(), 1);
                MultiParentBorrowDecision::BorrowedLive {
                    nullable: args[0].as_bool().expect("borrowedLive arg 0 must be bool"),
                }
            }
            other => panic!("unknown MultiParentBorrowDecision ctor `{other}`"),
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
    /// (`crates/qcore-c-gateway/tests/vectors/multi_parent_borrow.vectors.json`),
    /// bound to `QCore.Vectors.MultiParentBorrowVectors`.
    #[test]
    fn decision_vectors_match_lean_proof() {
        let root: Value = serde_json::from_str(VECTORS_JSON)
            .expect("multi_parent_borrow.vectors.json must parse as valid JSON");
        assert_eq!(root["schema_version"].as_u64(), Some(1));
        assert_eq!(root["module"].as_str(), Some("multi_parent_borrow"));
        assert_eq!(
            root["lean_module"].as_str(),
            Some("QCore.MultiParentBorrow")
        );

        let tables = root["tables"]
            .as_array()
            .expect("`tables` must be a JSON array");
        assert_eq!(tables.len(), 4);

        let mut saw_resolve = false;
        let mut saw_use = false;
        let mut saw_destroy = false;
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
                    assert_eq!(vectors.len(), 32);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let inp = &vec["input"];
                        let parent_states: Vec<ParentState> = inp["parent_states"]
                            .as_array()
                            .expect("parent_states must be array")
                            .iter()
                            .map(|v| parse_parent_state(v.as_str().expect("parent state string")))
                            .collect();
                        let nullable = inp["nullable"].as_bool().expect("nullable");
                        let expected = parse_decision(&vec["expected"]);
                        let actual = resolve_multi_parent_borrow(&parent_states, nullable);
                        assert_eq!(actual, expected, "resolve vector `{id}` mismatch");
                    }
                }
                "use_action" => {
                    saw_use = true;
                    assert_eq!(vectors.len(), 4);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let decision = parse_decision(&vec["input"]["decision"]);
                        let expected = parse_verdict(vec["expected"].as_str().expect("expected"));
                        assert_eq!(
                            decide_use_action(decision),
                            expected,
                            "use_action vector `{id}` mismatch"
                        );
                    }
                }
                "destroy_action" => {
                    saw_destroy = true;
                    assert_eq!(vectors.len(), 4);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let decision = parse_decision(&vec["input"]["decision"]);
                        let expected = parse_verdict(vec["expected"].as_str().expect("expected"));
                        assert_eq!(
                            decide_destroy_action(decision),
                            expected,
                            "destroy_action vector `{id}` mismatch"
                        );
                    }
                }
                "drop_action" => {
                    saw_drop = true;
                    assert_eq!(vectors.len(), 4);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let decision = parse_decision(&vec["input"]["decision"]);
                        let expected = parse_verdict(vec["expected"].as_str().expect("expected"));
                        assert_eq!(
                            decide_drop_without_destroy(decision),
                            expected,
                            "drop_action vector `{id}` mismatch"
                        );
                    }
                }
                other => panic!("unexpected vector table `{other}`"),
            }
        }

        assert!(saw_resolve && saw_use && saw_destroy && saw_drop);
    }

    #[test]
    fn parse_bare_and_full_clause_forms() {
        let names = ["path", "cfg"];
        let types = ["ptr<const, u8>", "ptr<mut, u8>"];

        let full = parse_multi_parent_borrow_clause(
            "ensures normal resource_return_borrowed_from_any(path, cfg, nullable);",
            &names,
            &types,
        )
        .expect("full nullable clause should parse");
        assert_eq!(
            full,
            MultiParentBorrow {
                parent_params: vec![0, 1],
                parent_names: vec!["path".into(), "cfg".into()],
                nullable: true,
            }
        );

        let bare = parse_multi_parent_borrow_clause(
            "resource_return_borrowed_from_any(path, cfg, nonnull)",
            &names,
            &types,
        )
        .expect("bare nonnull clause should parse");
        assert_eq!(
            bare,
            MultiParentBorrow {
                parent_params: vec![0, 1],
                parent_names: vec!["path".into(), "cfg".into()],
                nullable: false,
            }
        );
    }

    #[test]
    fn parse_three_parents_and_resolve_lifecycle() {
        let names = ["flags", "p1", "p2", "p3"];
        let types = ["i32", "ptr<const, u8>", "ptr<const, u8>", "ptr<mut, u8>"];

        let parsed = parse_multi_parent_borrow_clause(
            "  ensures   normal   resource_return_borrowed_from_any( p1 , p2 , p3 , nullable ) ; ",
            &names,
            &types,
        )
        .expect("three-parent clause should parse");
        assert_eq!(parsed.parent_params, vec![1, 2, 3]);
        assert_eq!(
            parsed.resolve(&[ParentState::Live, ParentState::Live, ParentState::Live]),
            MultiParentBorrowDecision::BorrowedLive { nullable: true }
        );
        assert_eq!(
            parsed.resolve(&[ParentState::Live, ParentState::Released, ParentState::Live]),
            MultiParentBorrowDecision::Dangling
        );
        assert_eq!(
            parsed.resolve(&[ParentState::Live, ParentState::Unknown, ParentState::Live]),
            MultiParentBorrowDecision::RefuseUnknown
        );
        // Mismatched state slice length fails closed.
        assert_eq!(
            parsed.resolve(&[ParentState::Live, ParentState::Live]),
            MultiParentBorrowDecision::RefuseUnknown
        );
        // Violation kinds match Lean proof.
        assert_eq!(
            decide_use_violation(MultiParentBorrowDecision::Dangling),
            ViolationKind::UseAfterRelease
        );
        assert_eq!(
            decide_destroy_violation(MultiParentBorrowDecision::BorrowedLive { nullable: true }),
            ViolationKind::InvalidRelease
        );
        assert_eq!(
            decide_destroy_violation(MultiParentBorrowDecision::RefuseUnknown),
            ViolationKind::InvalidRelease
        );
    }

    #[test]
    fn parse_rejects_empty_parent_list_and_duplicates() {
        let names = ["p1", "p2"];
        let types = ["ptr<const, u8>", "ptr<mut, u8>"];

        assert_eq!(
            parse_multi_parent_borrow_clause("resource_return_borrowed_from_any()", &names, &types,),
            Err(MultiParentBorrowError::EmptyParentList)
        );
        assert_eq!(
            parse_multi_parent_borrow_clause(
                "resource_return_borrowed_from_any(nullable)",
                &names,
                &types,
            ),
            Err(MultiParentBorrowError::EmptyParentList)
        );
        assert_eq!(
            parse_multi_parent_borrow_clause(
                "resource_return_borrowed_from_any(p1, p1, nullable)",
                &names,
                &types,
            ),
            Err(MultiParentBorrowError::DuplicateParent("p1".into()))
        );
    }

    #[test]
    fn parse_rejects_unknown_non_pointer_and_invalid_forms() {
        assert_eq!(
            parse_multi_parent_borrow_clause(
                "resource_return_borrowed_from_any(missing, p2, nullable)",
                &["p1", "p2"],
                &["ptr<const, u8>", "ptr<mut, u8>"],
            ),
            Err(MultiParentBorrowError::UnknownParameter("missing".into()))
        );
        assert_eq!(
            parse_multi_parent_borrow_clause(
                "resource_return_borrowed_from_any(len, p2, nullable)",
                &["len", "p2"],
                &["usize", "ptr<mut, u8>"],
            ),
            Err(MultiParentBorrowError::NonPointerParentParameter {
                name: "len".into(),
                ty: "usize".into(),
            })
        );
        assert_eq!(
            parse_multi_parent_borrow_clause(
                "resource_return_borrowed_from_any(pp, nullable)",
                &["pp"],
                &["ptr<mut, ptr<mut, u8>>"],
            ),
            Err(MultiParentBorrowError::NonPointerParentParameter {
                name: "pp".into(),
                ty: "ptr<mut, ptr<mut, u8>>".into(),
            })
        );
        assert_eq!(
            parse_multi_parent_borrow_clause(
                "resource_return_borrowed_from_any(p1, maybe)",
                &["p1"],
                &["ptr<mut, u8>"],
            ),
            Err(MultiParentBorrowError::InvalidNullability("maybe".into()))
        );
        assert_eq!(
            parse_multi_parent_borrow_clause(
                "resource_return_borrowed_from(p1, nullable)",
                &["p1"],
                &["ptr<mut, u8>"],
            ),
            Err(MultiParentBorrowError::UnexpectedPredicate(
                "resource_return_borrowed_from".into()
            ))
        );
        assert_eq!(
            parse_multi_parent_borrow_clause(
                "resource_return_borrowed_from_any(p1, nullable)",
                &["p1", "extra"],
                &["ptr<mut, u8>"],
            ),
            Err(MultiParentBorrowError::ParameterSignatureMismatch { names: 2, types: 1 })
        );
    }
}
