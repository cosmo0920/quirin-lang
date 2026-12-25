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

//! Card U5 (§C04.26, `MEMBER-EFFECT-STORES`): Member-slot out-parameter clauses
//! (`resource_member_out(p, field, nullable|nonnull)`).
//!
//! Models callees that write a freshly allocated owned resource into a struct
//! member slot `p->field`, transferring custody to the owning object `p`
//! (discharged by `p`'s destructor, with no orphan local obligation).
//!
//! Mirrors `QCore.MemberSlotOutParam` (`proof/QCore/MemberSlotOutParam.lean`).

use std::fmt;

/// Canonical predicate name in `.qcore` / `.qv` contract clauses (§C04.26).
pub const PREDICATE_NAME: &str = "resource_member_out";

/// Parsed and validated §C04.26 member-slot out-parameter clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MemberSlotOutClause {
    /// Zero-based index of the owning struct pointer parameter `p`.
    pub parameter: usize,
    /// Struct member field name written by the callee (`p->field`).
    pub field: String,
    /// Whether the callee may store `NULL` instead of a fresh allocation.
    pub nullable: bool,
}

/// Validation and parse errors for `resource_member_out(p, field, nullable|nonnull)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemberSlotOutError {
    /// `param_names` and `param_types` had different lengths.
    ParameterSignatureMismatch { names: usize, types: usize },
    /// The clause text did not have the expected `resource_member_out(p, field, nullable|nonnull)` form.
    MalformedClause(String),
    /// The clause named a different predicate.
    UnexpectedPredicate(String),
    /// Wrong number of arguments (expected 3: `p`, `field`, `nullable|nonnull`).
    WrongArity { expected: usize, got: usize },
    /// The named parameter does not exist in the declaration.
    UnknownParameter(String),
    /// The parameter is not a mutable depth-one pointer type (`ptr<mut, T>` where `T` is not `ptr<...>`).
    NonMutablePointerParameter { name: String, ty: String },
    /// The field name is not a valid C member identifier.
    InvalidFieldIdentifier(String),
    /// The third argument was neither `nullable` nor `nonnull`.
    InvalidNullability(String),
}

impl fmt::Display for MemberSlotOutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed member-slot out clause: `{text}`")
            }
            Self::UnexpectedPredicate(pred) => {
                write!(f, "expected predicate `{PREDICATE_NAME}`, found `{pred}`")
            }
            Self::WrongArity { expected, got } => write!(
                f,
                "`{PREDICATE_NAME}` expects {expected} arguments, got {got}"
            ),
            Self::UnknownParameter(name) => write!(f, "unknown member-slot parameter `{name}`"),
            Self::NonMutablePointerParameter { name, ty } => write!(
                f,
                "member-slot parameter `{name}` must have a depth-one mutable pointer type `ptr<mut, ...>`, not `{ty}`"
            ),
            Self::InvalidFieldIdentifier(field) => write!(
                f,
                "`{PREDICATE_NAME}` requires a valid C member identifier, not `{field}`"
            ),
            Self::InvalidNullability(word) => write!(
                f,
                "invalid nullability `{word}`: expected `nullable` or `nonnull`"
            ),
        }
    }
}

impl std::error::Error for MemberSlotOutError {}

/// Returns `true` iff `field` is a valid ASCII C member identifier.
#[must_use]
pub fn is_valid_c_member_ident(field: &str) -> bool {
    !field.is_empty()
        && field
            .bytes()
            .enumerate()
            .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()))
}

/// Returns `true` iff `ty` is a mutable depth-one `.qcore` pointer type
/// (`ptr<mut, T>` where `T` is not itself a `ptr<...>`).
fn is_depth_one_mut_pointer_type(ty: &str) -> bool {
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
    if qual != "mut" {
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

/// Parse and validate a §C04.26 `resource_member_out(p, field, nullable|nonnull)`
/// clause (either bare predicate or `ensures normal ...;`) against a
/// declaration's parameter names and types.
pub fn parse_member_slot_out_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<MemberSlotOutClause, MemberSlotOutError> {
    if param_names.len() != param_types.len() {
        return Err(MemberSlotOutError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(MemberSlotOutError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(MemberSlotOutError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != PREDICATE_NAME {
        return Err(MemberSlotOutError::UnexpectedPredicate(
            predicate.to_owned(),
        ));
    }

    let args_str = &body[open_idx + 1..body.len() - 1];
    let args: Vec<&str> = if args_str.trim().is_empty() {
        Vec::new()
    } else {
        args_str.split(',').map(str::trim).collect()
    };
    if args.len() != 3 {
        return Err(MemberSlotOutError::WrongArity {
            expected: 3,
            got: args.len(),
        });
    }

    let param_name = args[0];
    let field_name = args[1];
    let nullability_word = args[2];

    if param_name.is_empty() {
        return Err(MemberSlotOutError::MalformedClause(text.to_owned()));
    }

    let parameter = param_names
        .iter()
        .position(|&name| name == param_name)
        .ok_or_else(|| MemberSlotOutError::UnknownParameter(param_name.to_owned()))?;

    let param_ty = param_types[parameter];
    if !is_depth_one_mut_pointer_type(param_ty) {
        return Err(MemberSlotOutError::NonMutablePointerParameter {
            name: param_name.to_owned(),
            ty: param_ty.to_owned(),
        });
    }

    if !is_valid_c_member_ident(field_name) {
        return Err(MemberSlotOutError::InvalidFieldIdentifier(
            field_name.to_owned(),
        ));
    }

    let nullable = match nullability_word {
        "nullable" => true,
        "nonnull" => false,
        other => return Err(MemberSlotOutError::InvalidNullability(other.to_owned())),
    };

    Ok(MemberSlotOutClause {
        parameter,
        field: field_name.to_owned(),
        nullable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bare_and_full_clause_forms() {
        let names = ["reader", "opts"];
        let types = ["ptr<mut, u8>", "ptr<mut, u8>"];

        let full = parse_member_slot_out_clause(
            "ensures normal resource_member_out(opts, description, nonnull);",
            &names,
            &types,
        )
        .expect("full nonnull clause should parse");
        assert_eq!(
            full,
            MemberSlotOutClause {
                parameter: 1,
                field: "description".to_owned(),
                nullable: false,
            }
        );

        let bare = parse_member_slot_out_clause(
            "resource_member_out(opts, iov_base, nullable)",
            &names,
            &types,
        )
        .expect("bare nullable clause should parse");
        assert_eq!(
            bare,
            MemberSlotOutClause {
                parameter: 1,
                field: "iov_base".to_owned(),
                nullable: true,
            }
        );
    }

    #[test]
    fn parse_rejects_const_scalar_and_double_pointer_parameters() {
        let const_err = parse_member_slot_out_clause(
            "resource_member_out(opts, description, nonnull)",
            &["opts"],
            &["ptr<const, u8>"],
        )
        .unwrap_err();
        assert!(matches!(
            const_err,
            MemberSlotOutError::NonMutablePointerParameter { .. }
        ));

        let scalar_err = parse_member_slot_out_clause(
            "resource_member_out(n, description, nonnull)",
            &["n"],
            &["usize"],
        )
        .unwrap_err();
        assert!(matches!(
            scalar_err,
            MemberSlotOutError::NonMutablePointerParameter { .. }
        ));

        let double_ptr_err = parse_member_slot_out_clause(
            "resource_member_out(pp, description, nonnull)",
            &["pp"],
            &["ptr<mut, ptr<mut, u8>>"],
        )
        .unwrap_err();
        assert!(matches!(
            double_ptr_err,
            MemberSlotOutError::NonMutablePointerParameter { .. }
        ));
    }

    #[test]
    fn parse_rejects_invalid_field_nullability_arity_and_unknown_param() {
        assert_eq!(
            parse_member_slot_out_clause(
                "resource_member_out(missing, field, nonnull)",
                &["opts"],
                &["ptr<mut, u8>"],
            ),
            Err(MemberSlotOutError::UnknownParameter("missing".into()))
        );
        assert_eq!(
            parse_member_slot_out_clause(
                "resource_member_out(opts, 123bad, nonnull)",
                &["opts"],
                &["ptr<mut, u8>"],
            ),
            Err(MemberSlotOutError::InvalidFieldIdentifier("123bad".into()))
        );
        assert_eq!(
            parse_member_slot_out_clause(
                "resource_member_out(opts, field, sentinel)",
                &["opts"],
                &["ptr<mut, u8>"],
            ),
            Err(MemberSlotOutError::InvalidNullability("sentinel".into()))
        );
        assert_eq!(
            parse_member_slot_out_clause(
                "resource_member_out(opts, field)",
                &["opts"],
                &["ptr<mut, u8>"],
            ),
            Err(MemberSlotOutError::WrongArity {
                expected: 3,
                got: 2,
            })
        );
        assert_eq!(
            parse_member_slot_out_clause(
                "resource_out(opts, field, nonnull)",
                &["opts"],
                &["ptr<mut, u8>"],
            ),
            Err(MemberSlotOutError::UnexpectedPredicate(
                "resource_out".into()
            ))
        );
    }
}
