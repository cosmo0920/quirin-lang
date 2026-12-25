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

//! Standalone validator and clause parser for §C04.19.4 Closed Vtable Dispatch
//! (`resource_vtable_invoked`, Unblock Card U9).
//!
//! Mirrors `proof/QCore/ClosedVtableDispatch.lean`:
//! - `VtableScope::Closed(impls)` discharges to `Safe` iff `impls` is non-empty
//!   and every concrete implementation verdict is `Safe`.
//! - Any `Unsafe` implementation propagates `Unsafe`.
//! - Any `Unknown` implementation (with no `Unsafe`) refuses fail-closed
//!   (`Unknown`, reason `vtable-impl-unverified`).
//! - `VtableScope::OpenScope` and empty `VtableScope::Closed(vec![])` always
//!   refuse fail-closed (`Unknown`, reasons `vtable-open` / `vtable-empty`).

use std::fmt;

/// Contract predicate name for §C04.19.4 closed vtable dispatch.
pub const CLAUSE_NAME: &str = "resource_vtable_invoked";

/// Parsed §C04.19.4 `resource_vtable_invoked` clause for `obj->vtable->method(...)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VtableDispatchClause {
    /// Zero-based parameter index of the receiver object (`obj`).
    pub obj_param: usize,
    /// Struct field holding the pointer to the vtable (`vtable_field`).
    pub vtable_field: String,
    /// Function-pointer field inside the vtable (`method_field`).
    pub method_field: String,
}

/// Error returned when parsing a `resource_vtable_invoked` clause fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VtableClauseError {
    MissingClausePrefix,
    UnbalancedParentheses,
    WrongArity { found: usize },
    InvalidObjParam(String),
    InvalidMethodPath(String),
    InvalidIdentifier { role: &'static str, value: String },
}

impl fmt::Display for VtableClauseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingClausePrefix => {
                write!(f, "clause must invoke `{CLAUSE_NAME}(...)`")
            }
            Self::UnbalancedParentheses => {
                write!(f, "unbalanced parentheses in `{CLAUSE_NAME}` clause")
            }
            Self::WrongArity { found } => {
                write!(
                    f,
                    "`{CLAUSE_NAME}` requires at least 2 arguments (obj_param, vtable_field.method_field), found {found}"
                )
            }
            Self::InvalidObjParam(raw) => {
                write!(f, "invalid object parameter specifier `{raw}`")
            }
            Self::InvalidMethodPath(raw) => {
                write!(
                    f,
                    "vtable method path `{raw}` must have exact form `vtable_field.method_field`"
                )
            }
            Self::InvalidIdentifier { role, value } => {
                write!(f, "invalid C identifier for {role}: `{value}`")
            }
        }
    }
}

impl std::error::Error for VtableClauseError {}

fn is_c_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn strip_optional_ensures_prefix(input: &str) -> &str {
    let s = input.trim();
    if let Some(rest) = s.strip_prefix("ensures") {
        let rest = rest.trim_start();
        if let Some(after_normal) = rest.strip_prefix("normal") {
            let after_normal_trimmed = after_normal.trim_start();
            if after_normal.len() != after_normal_trimmed.len() {
                return after_normal_trimmed;
            }
        }
        return rest;
    }
    s
}

fn parse_obj_param_index(raw: &str, params: Option<&[&str]>) -> Result<usize, VtableClauseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(VtableClauseError::InvalidObjParam(raw.to_string()));
    }
    if let Some(inner) = trimmed
        .strip_prefix("param(")
        .and_then(|s| s.strip_suffix(')'))
    {
        return inner
            .trim()
            .parse::<usize>()
            .map_err(|_| VtableClauseError::InvalidObjParam(trimmed.to_string()));
    }
    if let Ok(idx) = trimmed.parse::<usize>() {
        return Ok(idx);
    }
    if let Some(param_names) = params
        && is_c_ident(trimmed)
        && let Some(pos) = param_names.iter().position(|p| *p == trimmed)
    {
        return Ok(pos);
    }
    Err(VtableClauseError::InvalidObjParam(trimmed.to_string()))
}

/// Parse a `resource_vtable_invoked` clause with numeric parameter index
/// (e.g. `resource_vtable_invoked(0, vtable.method)` or
/// `ensures normal resource_vtable_invoked(param(0), vtable.method);`).
pub fn parse_vtable_dispatch_clause(
    input: &str,
) -> Result<VtableDispatchClause, VtableClauseError> {
    parse_vtable_dispatch_clause_impl(input, None)
}

/// Parse a `resource_vtable_invoked` clause, also resolving named C formal
/// parameters (e.g. `ensures normal resource_vtable_invoked(obj, vtable.method);`)
/// against `params`.
pub fn parse_vtable_dispatch_clause_with_params(
    input: &str,
    params: &[&str],
) -> Result<VtableDispatchClause, VtableClauseError> {
    parse_vtable_dispatch_clause_impl(input, Some(params))
}

fn parse_vtable_dispatch_clause_impl(
    input: &str,
    params: Option<&[&str]>,
) -> Result<VtableDispatchClause, VtableClauseError> {
    let trimmed = strip_optional_ensures_prefix(input)
        .trim_end()
        .strip_suffix(';')
        .unwrap_or_else(|| strip_optional_ensures_prefix(input).trim_end())
        .trim();

    let Some(rest) = trimmed.strip_prefix(CLAUSE_NAME) else {
        return Err(VtableClauseError::MissingClausePrefix);
    };
    let rest = rest.trim_start();
    let Some(inner) = rest.strip_prefix('(').and_then(|s| s.strip_suffix(')')) else {
        return Err(VtableClauseError::UnbalancedParentheses);
    };

    // Split top-level comma-separated arguments (respecting nested parens such as `param(0)`).
    let mut args = Vec::new();
    let mut depth: usize = 0;
    let mut start = 0;
    for (i, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    return Err(VtableClauseError::UnbalancedParentheses);
                }
                depth -= 1;
            }
            ',' if depth == 0 => {
                args.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(VtableClauseError::UnbalancedParentheses);
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() || !args.is_empty() {
        args.push(tail);
    }

    if args.len() != 2 {
        return Err(VtableClauseError::WrongArity { found: args.len() });
    }

    let obj_param = parse_obj_param_index(args[0], params)?;

    let path = args[1].trim();
    let parts: Vec<&str> = path.split('.').collect();
    if parts.len() != 2 {
        return Err(VtableClauseError::InvalidMethodPath(path.to_string()));
    }
    let vtable_field = parts[0].trim();
    let method_field = parts[1].trim();
    if !is_c_ident(vtable_field) {
        return Err(VtableClauseError::InvalidIdentifier {
            role: "vtable_field",
            value: vtable_field.to_string(),
        });
    }
    if !is_c_ident(method_field) {
        return Err(VtableClauseError::InvalidIdentifier {
            role: "method_field",
            value: method_field.to_string(),
        });
    }

    Ok(VtableDispatchClause {
        obj_param,
        vtable_field: vtable_field.to_string(),
        method_field: method_field.to_string(),
    })
}

/// Verification verdict for one concrete vtable method implementation or
/// for the overall dispatch (`Safe < Unknown < Unsafe`, §L21.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImplVerdict {
    Safe,
    Unknown,
    Unsafe,
}

impl ImplVerdict {
    /// Lattice rank implementing `Safe < Unknown < Unsafe`.
    pub const fn rank(self) -> u8 {
        match self {
            Self::Safe => 0,
            Self::Unknown => 1,
            Self::Unsafe => 2,
        }
    }

    /// Lattice join implementing `Safe < Unknown < Unsafe`.
    pub const fn join(self, other: Self) -> Self {
        if self.rank() <= other.rank() {
            other
        } else {
            self
        }
    }
}

/// Closed vs. open vtable set for `obj->vtable->method(...)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VtableScope {
    Closed(Vec<ImplVerdict>),
    OpenScope,
}

/// Diagnostic reason accompanying a vtable dispatch decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchReason {
    Discharged,
    VtableOpen,
    VtableEmpty,
    ImplUnverified,
    ImplUnsafe,
}

impl DispatchReason {
    /// Stable diagnostic reason code.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Discharged => "discharged",
            Self::VtableOpen => "vtable-open",
            Self::VtableEmpty => "vtable-empty",
            Self::ImplUnverified => "vtable-impl-unverified",
            Self::ImplUnsafe => "vtable-impl-unsafe",
        }
    }
}

/// Full dispatch decision pairing the verdict with its diagnostic reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchDecision {
    pub verdict: ImplVerdict,
    pub reason: DispatchReason,
}

/// Evaluate closed vtable dispatch over `scope`.
///
/// Mirrors `QCore.ClosedVtableDispatch.evaluateDispatch`:
/// - `OpenScope` -> `(Unknown, VtableOpen)`
/// - `Closed([])` -> `(Unknown, VtableEmpty)`
/// - `Closed(impls)` -> lattice join of `impls` under `Safe < Unknown < Unsafe`.
pub fn evaluate_vtable_dispatch(scope: &VtableScope) -> DispatchDecision {
    match scope {
        VtableScope::OpenScope => DispatchDecision {
            verdict: ImplVerdict::Unknown,
            reason: DispatchReason::VtableOpen,
        },
        VtableScope::Closed(impls) if impls.is_empty() => DispatchDecision {
            verdict: ImplVerdict::Unknown,
            reason: DispatchReason::VtableEmpty,
        },
        VtableScope::Closed(impls) => {
            let verdict = impls
                .iter()
                .copied()
                .fold(ImplVerdict::Safe, ImplVerdict::join);
            let reason = match verdict {
                ImplVerdict::Safe => DispatchReason::Discharged,
                ImplVerdict::Unknown => DispatchReason::ImplUnverified,
                ImplVerdict::Unsafe => DispatchReason::ImplUnsafe,
            };
            DispatchDecision { verdict, reason }
        }
    }
}

/// Borrowed scope representation for compile-time `DECISION_VECTORS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionScope {
    Closed(&'static [ImplVerdict]),
    OpenScope,
}

impl DecisionScope {
    pub fn to_owned_scope(self) -> VtableScope {
        match self {
            Self::Closed(slice) => VtableScope::Closed(slice.to_vec()),
            Self::OpenScope => VtableScope::OpenScope,
        }
    }
}

/// One row of the cross-checked decision table matching
/// `QCore.ClosedVtableDispatch.decisionVectors`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecisionVector {
    pub scope: DecisionScope,
    pub expected: DispatchDecision,
}

/// Exhaustive decision vectors bound 1-to-1 to
/// `proof/QCore/ClosedVtableDispatch.lean` (`decisionVectors`, length 14).
pub const DECISION_VECTORS: &[DecisionVector] = &[
    DecisionVector {
        scope: DecisionScope::OpenScope,
        expected: DispatchDecision {
            verdict: ImplVerdict::Unknown,
            reason: DispatchReason::VtableOpen,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unknown,
            reason: DispatchReason::VtableEmpty,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Safe]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Safe,
            reason: DispatchReason::Discharged,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Safe, ImplVerdict::Safe]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Safe,
            reason: DispatchReason::Discharged,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Safe, ImplVerdict::Safe, ImplVerdict::Safe]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Safe,
            reason: DispatchReason::Discharged,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Unknown]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unknown,
            reason: DispatchReason::ImplUnverified,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Safe, ImplVerdict::Unknown]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unknown,
            reason: DispatchReason::ImplUnverified,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Unknown, ImplVerdict::Safe]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unknown,
            reason: DispatchReason::ImplUnverified,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Unsafe]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unsafe,
            reason: DispatchReason::ImplUnsafe,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Safe, ImplVerdict::Unsafe]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unsafe,
            reason: DispatchReason::ImplUnsafe,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Unsafe, ImplVerdict::Safe]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unsafe,
            reason: DispatchReason::ImplUnsafe,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Unknown, ImplVerdict::Unsafe]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unsafe,
            reason: DispatchReason::ImplUnsafe,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[ImplVerdict::Unsafe, ImplVerdict::Unknown]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unsafe,
            reason: DispatchReason::ImplUnsafe,
        },
    },
    DecisionVector {
        scope: DecisionScope::Closed(&[
            ImplVerdict::Safe,
            ImplVerdict::Unknown,
            ImplVerdict::Unsafe,
        ]),
        expected: DispatchDecision {
            verdict: ImplVerdict::Unsafe,
            reason: DispatchReason::ImplUnsafe,
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_vectors_match_lean() {
        assert_eq!(DECISION_VECTORS.len(), 14);
        for (idx, vec) in DECISION_VECTORS.iter().enumerate() {
            let actual = evaluate_vtable_dispatch(&vec.scope.to_owned_scope());
            assert_eq!(actual, vec.expected, "vector #{idx} mismatch");
        }
    }

    #[test]
    fn open_and_empty_scopes_refuse_fail_closed() {
        let open = evaluate_vtable_dispatch(&VtableScope::OpenScope);
        assert_eq!(open.verdict, ImplVerdict::Unknown);
        assert_eq!(open.reason.code(), "vtable-open");

        let empty = evaluate_vtable_dispatch(&VtableScope::Closed(vec![]));
        assert_eq!(empty.verdict, ImplVerdict::Unknown);
        assert_eq!(empty.reason.code(), "vtable-empty");
    }

    #[test]
    fn monotonicity_adding_unverified_never_promotes_to_safe() {
        let bases = [
            vec![],
            vec![ImplVerdict::Safe],
            vec![ImplVerdict::Unknown],
            vec![ImplVerdict::Safe, ImplVerdict::Unknown],
            vec![ImplVerdict::Unsafe],
        ];
        for base in &bases {
            for added in [ImplVerdict::Unknown, ImplVerdict::Unsafe] {
                let mut prepended = vec![added];
                prepended.extend_from_slice(base);
                assert_ne!(
                    evaluate_vtable_dispatch(&VtableScope::Closed(prepended)).verdict,
                    ImplVerdict::Safe
                );

                let mut appended = base.clone();
                appended.push(added);
                assert_ne!(
                    evaluate_vtable_dispatch(&VtableScope::Closed(appended)).verdict,
                    ImplVerdict::Safe
                );
            }
        }
    }

    #[test]
    fn monotonicity_nonempty_rank_never_decreases() {
        let bases = [
            vec![ImplVerdict::Safe],
            vec![ImplVerdict::Unknown],
            vec![ImplVerdict::Safe, ImplVerdict::Unknown],
            vec![ImplVerdict::Unsafe],
        ];
        for base in &bases {
            let before = evaluate_vtable_dispatch(&VtableScope::Closed(base.clone())).verdict;
            for added in [ImplVerdict::Safe, ImplVerdict::Unknown, ImplVerdict::Unsafe] {
                let mut extended = base.clone();
                extended.push(added);
                let after = evaluate_vtable_dispatch(&VtableScope::Closed(extended)).verdict;
                assert!(before.rank() <= after.rank());
            }
        }
    }

    #[test]
    fn parse_valid_clauses() {
        assert_eq!(
            parse_vtable_dispatch_clause(
                "resource_vtable_invoked(0, provider_vtable.get_credentials)"
            ),
            Ok(VtableDispatchClause {
                obj_param: 0,
                vtable_field: "provider_vtable".to_string(),
                method_field: "get_credentials".to_string(),
            })
        );

        assert_eq!(
            parse_vtable_dispatch_clause(
                "ensures normal resource_vtable_invoked(param(2), vtable.cb_init);"
            ),
            Ok(VtableDispatchClause {
                obj_param: 2,
                vtable_field: "vtable".to_string(),
                method_field: "cb_init".to_string(),
            })
        );

        assert_eq!(
            parse_vtable_dispatch_clause_with_params(
                "ensures normal resource_vtable_invoked(provider, provider_vtable.refresh);",
                &["ctx", "provider", "flags"]
            ),
            Ok(VtableDispatchClause {
                obj_param: 1,
                vtable_field: "provider_vtable".to_string(),
                method_field: "refresh".to_string(),
            })
        );
    }

    #[test]
    fn parse_rejects_malformed_clauses_fail_closed() {
        assert_eq!(
            parse_vtable_dispatch_clause("resource_callback_invoked(0, vtable.method)"),
            Err(VtableClauseError::MissingClausePrefix)
        );
        assert_eq!(
            parse_vtable_dispatch_clause("resource_vtable_invoked(0, vtable.method"),
            Err(VtableClauseError::UnbalancedParentheses)
        );
        assert_eq!(
            parse_vtable_dispatch_clause("resource_vtable_invoked(0)"),
            Err(VtableClauseError::WrongArity { found: 1 })
        );
        assert_eq!(
            parse_vtable_dispatch_clause("resource_vtable_invoked(0, a.b.c)"),
            Err(VtableClauseError::InvalidMethodPath("a.b.c".to_string()))
        );
        assert_eq!(
            parse_vtable_dispatch_clause("resource_vtable_invoked(0, vtable)"),
            Err(VtableClauseError::InvalidMethodPath("vtable".to_string()))
        );
        assert_eq!(
            parse_vtable_dispatch_clause("resource_vtable_invoked(0, .method)"),
            Err(VtableClauseError::InvalidIdentifier {
                role: "vtable_field",
                value: "".to_string(),
            })
        );
        assert_eq!(
            parse_vtable_dispatch_clause("resource_vtable_invoked(0, vtable.123bad)"),
            Err(VtableClauseError::InvalidIdentifier {
                role: "method_field",
                value: "123bad".to_string(),
            })
        );
        assert_eq!(
            parse_vtable_dispatch_clause("resource_vtable_invoked(obj, vtable.method)"),
            Err(VtableClauseError::InvalidObjParam("obj".to_string()))
        );
        assert_eq!(
            parse_vtable_dispatch_clause_with_params(
                "resource_vtable_invoked(missing, vtable.method)",
                &["obj"]
            ),
            Err(VtableClauseError::InvalidObjParam("missing".to_string()))
        );
    }
}
