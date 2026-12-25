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

//! Card U3 (§C04.24): Arena-conditional return custody
//! (`resource_return_arena_or_owned(arena, nullable|nonnull)`).
//!
//! Models constructors such as CFL's `*_in(struct cfl_arena *arena, ...)` that
//! return a fresh heap-owned allocation when `arena == NULL` and an
//! arena-carved region-borrowed handle when `arena != NULL`.
//!
//! The decision table [`resolve_arena_actual`] and [`DECISION_VECTORS`] mirror
//! `QCore.ArenaConditionalReturn` (`proof/QCore/ArenaConditionalReturn.lean`).

use std::fmt;

/// Canonical predicate name in `.qcore` / `.qv` contract clauses (§C04.24).
pub const PREDICATE_NAME: &str = "resource_return_arena_or_owned";

/// Parsed and validated §C04.24 arena-conditional return clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArenaConditionalReturn {
    /// Zero-based index of the `arena` parameter in the declaration's parameter list.
    pub arena_param: usize,
    /// Whether the returned pointer may be `NULL` (e.g. on allocation failure).
    pub nullable: bool,
}

/// Abstract nullness of the `arena` actual at a call site, mirroring
/// `QCore.ArenaConditionalReturn.ArenaActual`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArenaActual {
    /// Actual is proven `NULL` (e.g. literal `0` / `NULL`).
    Null,
    /// Actual is proven non-null and identifies the abstract arena address `a`.
    NonNull(u64),
    /// Actual nullness is statically undecided; must refuse fail-closed.
    Unknown,
}

/// Resolved return custody for a call to a `resource_return_arena_or_owned`
/// constructor, mirroring `QCore.ArenaConditionalReturn.ReturnCustody`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArenaReturnDecision {
    /// `arena == NULL`: fresh heap-owned obligation that the caller must release.
    HeapOwned { nullable: bool },
    /// `arena == nonnull(a)`: region-borrowed handle tied to arena `a`'s lifetime;
    /// no caller `free` obligation, invalidated on `destroy(a)`.
    BorrowedFromArena { arena: u64, nullable: bool },
    /// `arena == unknown`: fail-closed refusal (`arena-nullness-undecided`).
    RefuseUnknown,
}

/// Validation and parse errors for `resource_return_arena_or_owned(...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArenaConditionalError {
    /// `param_names` and `param_types` had different lengths.
    ParameterSignatureMismatch { names: usize, types: usize },
    /// The clause text did not have the expected `resource_return_arena_or_owned(arena, nullable|nonnull)` form.
    MalformedClause(String),
    /// The clause named a different predicate.
    UnexpectedPredicate(String),
    /// Wrong number of arguments (expected 2: `arena`, `nullable|nonnull`).
    WrongArity { expected: usize, got: usize },
    /// The named arena parameter does not exist in the declaration.
    UnknownParameter(String),
    /// The arena parameter is not a depth-one pointer type (`ptr<mut, ...>` or `ptr<const, ...>`).
    NonPointerArenaParameter { name: String, ty: String },
    /// The second argument was neither `nullable` nor `nonnull`.
    InvalidNullability(String),
}

impl fmt::Display for ArenaConditionalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed arena-conditional clause: `{text}`")
            }
            Self::UnexpectedPredicate(pred) => {
                write!(f, "expected predicate `{PREDICATE_NAME}`, found `{pred}`")
            }
            Self::WrongArity { expected, got } => write!(
                f,
                "`{PREDICATE_NAME}` expects {expected} arguments, got {got}"
            ),
            Self::UnknownParameter(name) => write!(f, "unknown arena parameter `{name}`"),
            Self::NonPointerArenaParameter { name, ty } => write!(
                f,
                "arena parameter `{name}` must have a depth-one pointer type, not `{ty}`"
            ),
            Self::InvalidNullability(word) => write!(
                f,
                "invalid nullability `{word}`: expected `nullable` or `nonnull`"
            ),
        }
    }
}

impl std::error::Error for ArenaConditionalError {}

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

/// Parse and validate a §C04.24 `resource_return_arena_or_owned(arena, nullable|nonnull)`
/// clause (either bare predicate or `ensures normal ...;`) against a
/// declaration's parameter names and types.
pub fn parse_arena_conditional_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<ArenaConditionalReturn, ArenaConditionalError> {
    if param_names.len() != param_types.len() {
        return Err(ArenaConditionalError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(ArenaConditionalError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(ArenaConditionalError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != PREDICATE_NAME {
        return Err(ArenaConditionalError::UnexpectedPredicate(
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
        return Err(ArenaConditionalError::WrongArity {
            expected: 2,
            got: args.len(),
        });
    }

    let arena_name = args[0];
    let nullability_word = args[1];

    if arena_name.is_empty() {
        return Err(ArenaConditionalError::MalformedClause(text.to_owned()));
    }

    let arena_param = param_names
        .iter()
        .position(|&name| name == arena_name)
        .ok_or_else(|| ArenaConditionalError::UnknownParameter(arena_name.to_owned()))?;

    let arena_ty = param_types[arena_param];
    if !is_depth_one_pointer_type(arena_ty) {
        return Err(ArenaConditionalError::NonPointerArenaParameter {
            name: arena_name.to_owned(),
            ty: arena_ty.to_owned(),
        });
    }

    let nullable = match nullability_word {
        "nullable" => true,
        "nonnull" => false,
        other => return Err(ArenaConditionalError::InvalidNullability(other.to_owned())),
    };

    Ok(ArenaConditionalReturn {
        arena_param,
        nullable,
    })
}

/// Resolve the return custody of a `resource_return_arena_or_owned` call from
/// the static nullness of its `arena` actual.
///
/// Mirrors `QCore.ArenaConditionalReturn.resolveArenaActual`:
/// - `Null` -> `HeapOwned { nullable }`
/// - `NonNull(a)` -> `BorrowedFromArena { arena: a, nullable }`
/// - `Unknown` -> `RefuseUnknown` (strictly fail-closed)
pub const fn resolve_arena_actual(
    actual_nullness: ArenaActual,
    nullable: bool,
) -> ArenaReturnDecision {
    match actual_nullness {
        ArenaActual::Null => ArenaReturnDecision::HeapOwned { nullable },
        ArenaActual::NonNull(arena) => ArenaReturnDecision::BorrowedFromArena { arena, nullable },
        ArenaActual::Unknown => ArenaReturnDecision::RefuseUnknown,
    }
}

impl ArenaConditionalReturn {
    /// Resolve this clause against a call site's `arena` actual.
    pub const fn resolve(&self, actual_nullness: ArenaActual) -> ArenaReturnDecision {
        resolve_arena_actual(actual_nullness, self.nullable)
    }
}

/// Decision vectors pinned against `QCore.ArenaConditionalReturn.decisionVectors`.
pub const DECISION_VECTORS: &[(ArenaActual, bool, ArenaReturnDecision)] = &[
    (
        ArenaActual::Null,
        true,
        ArenaReturnDecision::HeapOwned { nullable: true },
    ),
    (
        ArenaActual::Null,
        false,
        ArenaReturnDecision::HeapOwned { nullable: false },
    ),
    (
        ArenaActual::NonNull(1),
        true,
        ArenaReturnDecision::BorrowedFromArena {
            arena: 1,
            nullable: true,
        },
    ),
    (
        ArenaActual::NonNull(1),
        false,
        ArenaReturnDecision::BorrowedFromArena {
            arena: 1,
            nullable: false,
        },
    ),
    (
        ArenaActual::Unknown,
        true,
        ArenaReturnDecision::RefuseUnknown,
    ),
    (
        ArenaActual::Unknown,
        false,
        ArenaReturnDecision::RefuseUnknown,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_vectors_match_lean_proof() {
        assert_eq!(DECISION_VECTORS.len(), 6);
        for &(actual, nullable, expected) in DECISION_VECTORS {
            assert_eq!(resolve_arena_actual(actual, nullable), expected);
            let clause = ArenaConditionalReturn {
                arena_param: 0,
                nullable,
            };
            assert_eq!(clause.resolve(actual), expected);
        }
    }

    #[test]
    fn parse_bare_and_full_clause_forms() {
        let names = ["arena", "slot_count"];
        let types = ["ptr<mut, u8>", "usize"];

        let parsed_full = parse_arena_conditional_clause(
            "ensures normal resource_return_arena_or_owned(arena, nullable);",
            &names,
            &types,
        )
        .expect("full nullable clause should parse");
        assert_eq!(
            parsed_full,
            ArenaConditionalReturn {
                arena_param: 0,
                nullable: true,
            }
        );

        let parsed_bare = parse_arena_conditional_clause(
            "resource_return_arena_or_owned(arena, nonnull)",
            &names,
            &types,
        )
        .expect("bare nonnull clause should parse");
        assert_eq!(
            parsed_bare,
            ArenaConditionalReturn {
                arena_param: 0,
                nullable: false,
            }
        );
    }

    #[test]
    fn parse_accepts_non_zero_arena_index_and_const_ptr() {
        let names = ["value", "size", "arena"];
        let types = ["ptr<const, u8>", "usize", "ptr<const, u8>"];

        let parsed = parse_arena_conditional_clause(
            "  ensures   normal   resource_return_arena_or_owned( arena , nullable ) ; ",
            &names,
            &types,
        )
        .expect("const ptr arena at index 2 should parse");
        assert_eq!(
            parsed,
            ArenaConditionalReturn {
                arena_param: 2,
                nullable: true,
            }
        );
    }

    #[test]
    fn parse_rejects_unknown_parameter() {
        let err = parse_arena_conditional_clause(
            "ensures normal resource_return_arena_or_owned(missing, nullable);",
            &["arena"],
            &["ptr<mut, u8>"],
        )
        .unwrap_err();
        assert_eq!(
            err,
            ArenaConditionalError::UnknownParameter("missing".into())
        );
    }

    #[test]
    fn parse_rejects_non_pointer_and_double_pointer_arena_parameter() {
        let scalar_err = parse_arena_conditional_clause(
            "resource_return_arena_or_owned(slot_count, nullable)",
            &["arena", "slot_count"],
            &["ptr<mut, u8>", "usize"],
        )
        .unwrap_err();
        assert_eq!(
            scalar_err,
            ArenaConditionalError::NonPointerArenaParameter {
                name: "slot_count".into(),
                ty: "usize".into(),
            }
        );

        let double_ptr_err = parse_arena_conditional_clause(
            "resource_return_arena_or_owned(arena_out, nullable)",
            &["arena_out"],
            &["ptr<mut, ptr<mut, u8>>"],
        )
        .unwrap_err();
        assert_eq!(
            double_ptr_err,
            ArenaConditionalError::NonPointerArenaParameter {
                name: "arena_out".into(),
                ty: "ptr<mut, ptr<mut, u8>>".into(),
            }
        );
    }

    #[test]
    fn parse_rejects_invalid_nullability_fail_closed() {
        let err = parse_arena_conditional_clause(
            "resource_return_arena_or_owned(arena, maybe)",
            &["arena"],
            &["ptr<mut, u8>"],
        )
        .unwrap_err();
        assert_eq!(
            err,
            ArenaConditionalError::InvalidNullability("maybe".into())
        );
    }

    #[test]
    fn parse_rejects_wrong_predicate_arity_and_malformed_syntax() {
        assert_eq!(
            parse_arena_conditional_clause(
                "resource_return_owned(nullable)",
                &["arena"],
                &["ptr<mut, u8>"],
            ),
            Err(ArenaConditionalError::UnexpectedPredicate(
                "resource_return_owned".into()
            ))
        );

        assert_eq!(
            parse_arena_conditional_clause(
                "resource_return_arena_or_owned(arena)",
                &["arena"],
                &["ptr<mut, u8>"],
            ),
            Err(ArenaConditionalError::WrongArity {
                expected: 2,
                got: 1,
            })
        );

        assert_eq!(
            parse_arena_conditional_clause(
                "resource_return_arena_or_owned(arena, nullable, extra)",
                &["arena"],
                &["ptr<mut, u8>"],
            ),
            Err(ArenaConditionalError::WrongArity {
                expected: 2,
                got: 3,
            })
        );

        assert!(matches!(
            parse_arena_conditional_clause(
                "resource_return_arena_or_owned",
                &["arena"],
                &["ptr<mut, u8>"],
            ),
            Err(ArenaConditionalError::MalformedClause(_))
        ));
    }

    #[test]
    fn parse_rejects_signature_length_mismatch() {
        assert_eq!(
            parse_arena_conditional_clause(
                "resource_return_arena_or_owned(arena, nullable)",
                &["arena", "extra"],
                &["ptr<mut, u8>"],
            ),
            Err(ArenaConditionalError::ParameterSignatureMismatch { names: 2, types: 1 })
        );
    }

    #[test]
    fn unknown_actual_always_refuses_fail_closed() {
        for nullable in [false, true] {
            let decision = resolve_arena_actual(ArenaActual::Unknown, nullable);
            assert_eq!(decision, ArenaReturnDecision::RefuseUnknown);
        }
    }
}
