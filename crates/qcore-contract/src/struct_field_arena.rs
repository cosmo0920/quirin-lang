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

//! Card U11 (§C04.24.2): Struct-field arena-conditional return custody
//! (`resource_return_arena_or_owned(param.field, nullable|nonnull)`).
//!
//! Models constructors such as Fluent Bit OpenTelemetry's
//! `json_cfl_kvlist_create`, `otel_cfl_kvlist_create`,
//! `otel_cfl_kvlist_create_compact`, and sibling `json_cfl_*` / `otel_cfl_*`
//! functions that take a builder pointer (`struct json_cfl_builder *builder` /
//! `struct otel_cfl_builder *builder`) and dispatch allocation on the struct
//! field `builder->arena != NULL`.
//!
//! The decision functions [`resolve_struct_field_arena`],
//! [`decide_destroy_action`], and [`decide_drop_without_destroy`] mirror
//! `QCore.StructFieldArenaReturn` (`proof/QCore/StructFieldArenaReturn.lean`),
//! bound via single-sourced JSON vectors at
//! `crates/qcore-c-gateway/tests/vectors/struct_field_arena.vectors.json`.

use std::fmt;

/// Canonical predicate name in `.qcore` / `.qv` contract clauses (§C04.24.2).
pub const PREDICATE_NAME: &str = "resource_return_arena_or_owned";

/// Parsed and validated §C04.24.2 struct-field arena-conditional return clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StructFieldArenaReturn {
    /// Zero-based index of the base struct pointer parameter (e.g., `builder`).
    pub base_param: usize,
    /// Parameter name of the base struct pointer (e.g., `"builder"`).
    pub base_name: String,
    /// Name of the arena pointer field on the base struct (e.g., `"arena"`).
    pub field_name: String,
    /// Whether the returned pointer may be `NULL` (e.g., on allocation failure).
    pub nullable: bool,
}

/// Abstract nullness of the base struct pointer parameter (`builder`),
/// mirroring `QCore.StructFieldArenaReturn.BasePtrState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BasePtrState {
    /// Base struct pointer is proved non-null.
    NonNull,
    /// Base struct pointer is proved `NULL`.
    Null,
    /// Base struct pointer nullness is statically undecided.
    Unknown,
}

/// Abstract nullness / freshness state of the struct field (`builder->arena`),
/// mirroring `QCore.StructFieldArenaReturn.FieldArenaState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldArenaState {
    /// Field is proved `NULL` at the call site.
    ProvedNull,
    /// Field is proved non-null at the call site.
    ProvedNonNull,
    /// Field may have been mutated across an intervening call.
    MutatedAcrossCall,
    /// Field nullness is statically undecided.
    Unknown,
}

/// Resolved return custody for a `resource_return_arena_or_owned(base.field, ...)`
/// call, mirroring `QCore.StructFieldArenaReturn.StructFieldArenaDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StructFieldArenaDecision {
    /// `base` non-null and `base->field` proved `NULL`: fresh heap-owned
    /// allocation that the caller must destroy.
    ReturnOwned { nullable: bool },
    /// `base` non-null and `base->field` proved non-null: arena-borrowed handle
    /// tied to `(base, field)`; destroying it is `Unsafe` (`InvalidRelease`),
    /// dropping without destroy is `Safe`.
    ReturnArenaBorrowed {
        base: usize,
        field: usize,
        nullable: bool,
    },
    /// Base pointer is `NULL`/unknown, or field is unknown/mutated: fail-closed.
    RefuseUnknown,
}

/// Join-ordered verdict (`Safe < Unknown < Unsafe`), mirroring
/// `QCore.StructFieldArenaReturn.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
    Unsafe,
}

/// Validation and parse errors for `resource_return_arena_or_owned(param.field, nullable|nonnull)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StructFieldArenaError {
    /// `param_names` and `param_types` had different lengths.
    ParameterSignatureMismatch { names: usize, types: usize },
    /// The clause text did not have the expected `resource_return_arena_or_owned(param.field, nullable|nonnull)` form.
    MalformedClause(String),
    /// The clause named a different predicate.
    UnexpectedPredicate(String),
    /// Wrong number of arguments (expected 2: `param.field`, `nullable|nonnull`).
    WrongArity { expected: usize, got: usize },
    /// The first argument was not a single-level `param.field` identifier path.
    MalformedFieldPath(String),
    /// The named base parameter does not exist in the declaration.
    UnknownParameter(String),
    /// The base parameter is not a depth-one pointer type (`ptr<mut, ...>` or `ptr<const, ...>`).
    NonPointerBaseParameter { name: String, ty: String },
    /// The second argument was neither `nullable` nor `nonnull`.
    InvalidNullability(String),
}

impl fmt::Display for StructFieldArenaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed struct-field arena clause: `{text}`")
            }
            Self::UnexpectedPredicate(pred) => {
                write!(f, "expected predicate `{PREDICATE_NAME}`, found `{pred}`")
            }
            Self::WrongArity { expected, got } => write!(
                f,
                "`{PREDICATE_NAME}` expects {expected} arguments, got {got}"
            ),
            Self::MalformedFieldPath(path) => write!(
                f,
                "malformed struct-field path `{path}`: expected single-level `param.field`"
            ),
            Self::UnknownParameter(name) => write!(f, "unknown base parameter `{name}`"),
            Self::NonPointerBaseParameter { name, ty } => write!(
                f,
                "base parameter `{name}` must have a depth-one pointer type, not `{ty}`"
            ),
            Self::InvalidNullability(word) => write!(
                f,
                "invalid nullability `{word}`: expected `nullable` or `nonnull`"
            ),
        }
    }
}

impl std::error::Error for StructFieldArenaError {}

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

/// Parse and validate a §C04.24.2 `resource_return_arena_or_owned(param.field, nullable|nonnull)`
/// clause (either bare predicate or `ensures normal ...;`) against a
/// declaration's parameter names and types.
pub fn parse_struct_field_arena_clause(
    text: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<StructFieldArenaReturn, StructFieldArenaError> {
    if param_names.len() != param_types.len() {
        return Err(StructFieldArenaError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    let body = strip_clause_envelope(text);
    let Some(open_idx) = body.find('(') else {
        return Err(StructFieldArenaError::MalformedClause(text.to_owned()));
    };
    if !body.ends_with(')') {
        return Err(StructFieldArenaError::MalformedClause(text.to_owned()));
    }

    let predicate = body[..open_idx].trim();
    if predicate != PREDICATE_NAME {
        return Err(StructFieldArenaError::UnexpectedPredicate(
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
        return Err(StructFieldArenaError::WrongArity {
            expected: 2,
            got: args.len(),
        });
    }

    let field_path = args[0];
    let nullability_word = args[1];

    let Some((base_name, field_name)) = field_path.split_once('.') else {
        return Err(StructFieldArenaError::MalformedFieldPath(
            field_path.to_owned(),
        ));
    };
    if field_name.contains('.') || !is_valid_ident(base_name) || !is_valid_ident(field_name) {
        return Err(StructFieldArenaError::MalformedFieldPath(
            field_path.to_owned(),
        ));
    }

    let base_param = param_names
        .iter()
        .position(|&name| name == base_name)
        .ok_or_else(|| StructFieldArenaError::UnknownParameter(base_name.to_owned()))?;

    let base_ty = param_types[base_param];
    if !is_depth_one_pointer_type(base_ty) {
        return Err(StructFieldArenaError::NonPointerBaseParameter {
            name: base_name.to_owned(),
            ty: base_ty.to_owned(),
        });
    }

    let nullable = match nullability_word {
        "nullable" => true,
        "nonnull" => false,
        other => return Err(StructFieldArenaError::InvalidNullability(other.to_owned())),
    };

    Ok(StructFieldArenaReturn {
        base_param,
        base_name: base_name.to_owned(),
        field_name: field_name.to_owned(),
        nullable,
    })
}

/// Resolve the return custody of a `resource_return_arena_or_owned(base.field, nullable|nonnull)`
/// call from the static nullness of `base` and `base->field`.
///
/// Mirrors `QCore.StructFieldArenaReturn.resolveStructFieldArena`:
/// - `NonNull` + `ProvedNull` -> `ReturnOwned { nullable }`
/// - `NonNull` + `ProvedNonNull` -> `ReturnArenaBorrowed { base, field, nullable }`
/// - `NonNull` + `MutatedAcrossCall | Unknown` -> `RefuseUnknown`
/// - `Null | Unknown` + any -> `RefuseUnknown`
pub const fn resolve_struct_field_arena(
    base: usize,
    field: usize,
    base_state: BasePtrState,
    field_state: FieldArenaState,
    nullable: bool,
) -> StructFieldArenaDecision {
    match (base_state, field_state) {
        (BasePtrState::NonNull, FieldArenaState::ProvedNull) => {
            StructFieldArenaDecision::ReturnOwned { nullable }
        }
        (BasePtrState::NonNull, FieldArenaState::ProvedNonNull) => {
            StructFieldArenaDecision::ReturnArenaBorrowed {
                base,
                field,
                nullable,
            }
        }
        (BasePtrState::NonNull, FieldArenaState::MutatedAcrossCall | FieldArenaState::Unknown)
        | (BasePtrState::Null | BasePtrState::Unknown, _) => {
            StructFieldArenaDecision::RefuseUnknown
        }
    }
}

/// Single-action verdict for destroying the handle returned by a decision.
///
/// Mirrors `QCore.StructFieldArenaReturn.decideDestroyAction`.
pub const fn decide_destroy_action(decision: StructFieldArenaDecision) -> Verdict {
    match decision {
        StructFieldArenaDecision::ReturnOwned { .. } => Verdict::Safe,
        StructFieldArenaDecision::ReturnArenaBorrowed { .. } => Verdict::Unsafe,
        StructFieldArenaDecision::RefuseUnknown => Verdict::Unknown,
    }
}

/// Single-action verdict for dropping the returned handle without destroying it.
///
/// Mirrors `QCore.StructFieldArenaReturn.decideDropWithoutDestroy`.
pub const fn decide_drop_without_destroy(decision: StructFieldArenaDecision) -> Verdict {
    match decision {
        StructFieldArenaDecision::ReturnOwned { .. } => Verdict::Unsafe,
        StructFieldArenaDecision::ReturnArenaBorrowed { .. } => Verdict::Safe,
        StructFieldArenaDecision::RefuseUnknown => Verdict::Unknown,
    }
}

impl StructFieldArenaReturn {
    /// Resolve this clause against a call site's `base` and `base->field` states.
    pub const fn resolve(
        &self,
        field_id: usize,
        base_state: BasePtrState,
        field_state: FieldArenaState,
    ) -> StructFieldArenaDecision {
        resolve_struct_field_arena(
            self.base_param,
            field_id,
            base_state,
            field_state,
            self.nullable,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS_JSON: &str =
        include_str!("../../qcore-c-gateway/tests/vectors/struct_field_arena.vectors.json");

    fn parse_base_state(s: &str) -> BasePtrState {
        match s {
            "nonnull" => BasePtrState::NonNull,
            "null" => BasePtrState::Null,
            "unknown" => BasePtrState::Unknown,
            other => panic!("unknown BasePtrState `{other}`"),
        }
    }

    fn parse_field_state(s: &str) -> FieldArenaState {
        match s {
            "provedNull" => FieldArenaState::ProvedNull,
            "provedNonNull" => FieldArenaState::ProvedNonNull,
            "mutatedAcrossCall" => FieldArenaState::MutatedAcrossCall,
            "unknown" => FieldArenaState::Unknown,
            other => panic!("unknown FieldArenaState `{other}`"),
        }
    }

    fn parse_decision(val: &Value) -> StructFieldArenaDecision {
        if let Some(s) = val.as_str() {
            return match s {
                "refuseUnknown" => StructFieldArenaDecision::RefuseUnknown,
                other => panic!("unknown nullary StructFieldArenaDecision `{other}`"),
            };
        }
        let ctor = val["ctor"]
            .as_str()
            .expect("ctor object must have string `ctor`");
        let args = val["args"]
            .as_array()
            .expect("ctor object must have array `args`");
        match ctor {
            "returnOwned" => {
                assert_eq!(args.len(), 1);
                StructFieldArenaDecision::ReturnOwned {
                    nullable: args[0].as_bool().expect("returnOwned arg 0 must be bool"),
                }
            }
            "returnArenaBorrowed" => {
                assert_eq!(args.len(), 3);
                StructFieldArenaDecision::ReturnArenaBorrowed {
                    base: args[0].as_u64().expect("base must be u64") as usize,
                    field: args[1].as_u64().expect("field must be u64") as usize,
                    nullable: args[2].as_bool().expect("nullable must be bool"),
                }
            }
            other => panic!("unknown StructFieldArenaDecision ctor `{other}`"),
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
    /// (`crates/qcore-c-gateway/tests/vectors/struct_field_arena.vectors.json`),
    /// bound to `QCore.Vectors.StructFieldArenaReturnVectors`.
    #[test]
    fn decision_vectors_match_lean_proof() {
        let root: Value = serde_json::from_str(VECTORS_JSON)
            .expect("struct_field_arena.vectors.json must parse as valid JSON");
        assert_eq!(root["schema_version"].as_u64(), Some(1));
        assert_eq!(root["module"].as_str(), Some("struct_field_arena"));
        assert_eq!(
            root["lean_module"].as_str(),
            Some("QCore.StructFieldArenaReturn")
        );

        let tables = root["tables"]
            .as_array()
            .expect("`tables` must be a JSON array");
        assert_eq!(tables.len(), 3);

        let mut saw_resolve = false;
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
                    assert_eq!(vectors.len(), 26);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let inp = &vec["input"];
                        let base = inp["base"].as_u64().expect("base") as usize;
                        let field = inp["field"].as_u64().expect("field") as usize;
                        let base_state =
                            parse_base_state(inp["base_state"].as_str().expect("base_state"));
                        let field_state =
                            parse_field_state(inp["field_state"].as_str().expect("field_state"));
                        let nullable = inp["nullable"].as_bool().expect("nullable");
                        let expected = parse_decision(&vec["expected"]);
                        let actual = resolve_struct_field_arena(
                            base,
                            field,
                            base_state,
                            field_state,
                            nullable,
                        );
                        assert_eq!(actual, expected, "resolve vector `{id}` mismatch");
                    }
                }
                "destroy_action" => {
                    saw_destroy = true;
                    assert_eq!(vectors.len(), 5);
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
                    assert_eq!(vectors.len(), 5);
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

        assert!(saw_resolve && saw_destroy && saw_drop);
    }

    #[test]
    fn parse_bare_and_full_clause_forms() {
        let names = ["builder", "capacity"];
        let types = ["ptr<mut, u8>", "usize"];

        let full = parse_struct_field_arena_clause(
            "ensures normal resource_return_arena_or_owned(builder.arena, nullable);",
            &names,
            &types,
        )
        .expect("full nullable clause should parse");
        assert_eq!(
            full,
            StructFieldArenaReturn {
                base_param: 0,
                base_name: "builder".into(),
                field_name: "arena".into(),
                nullable: true,
            }
        );

        let bare = parse_struct_field_arena_clause(
            "resource_return_arena_or_owned(builder.arena, nonnull)",
            &names,
            &types,
        )
        .expect("bare nonnull clause should parse");
        assert_eq!(
            bare,
            StructFieldArenaReturn {
                base_param: 0,
                base_name: "builder".into(),
                field_name: "arena".into(),
                nullable: false,
            }
        );
    }

    #[test]
    fn parse_accepts_non_zero_param_index_and_const_ptr() {
        let names = ["key", "len", "builder"];
        let types = ["ptr<const, u8>", "usize", "ptr<const, u8>"];

        let parsed = parse_struct_field_arena_clause(
            "  ensures   normal   resource_return_arena_or_owned( builder.arena , nullable ) ; ",
            &names,
            &types,
        )
        .expect("const ptr builder at index 2 should parse");
        assert_eq!(
            parsed,
            StructFieldArenaReturn {
                base_param: 2,
                base_name: "builder".into(),
                field_name: "arena".into(),
                nullable: true,
            }
        );
        assert_eq!(
            parsed.resolve(0, BasePtrState::NonNull, FieldArenaState::ProvedNonNull),
            StructFieldArenaDecision::ReturnArenaBorrowed {
                base: 2,
                field: 0,
                nullable: true,
            }
        );
    }

    #[test]
    fn parse_rejects_malformed_field_paths() {
        let names = ["builder"];
        let types = ["ptr<mut, u8>"];

        for bad in [
            "resource_return_arena_or_owned(builder, nullable)",
            "resource_return_arena_or_owned(builder., nullable)",
            "resource_return_arena_or_owned(.arena, nullable)",
            "resource_return_arena_or_owned(builder.inner.arena, nullable)",
            "resource_return_arena_or_owned(builder.123, nullable)",
        ] {
            assert!(
                matches!(
                    parse_struct_field_arena_clause(bad, &names, &types),
                    Err(StructFieldArenaError::MalformedFieldPath(_))
                ),
                "expected MalformedFieldPath for `{bad}`"
            );
        }
    }

    #[test]
    fn parse_rejects_unknown_and_non_pointer_base_parameter() {
        assert_eq!(
            parse_struct_field_arena_clause(
                "resource_return_arena_or_owned(missing.arena, nullable)",
                &["builder"],
                &["ptr<mut, u8>"],
            ),
            Err(StructFieldArenaError::UnknownParameter("missing".into()))
        );

        assert_eq!(
            parse_struct_field_arena_clause(
                "resource_return_arena_or_owned(count.arena, nullable)",
                &["builder", "count"],
                &["ptr<mut, u8>", "usize"],
            ),
            Err(StructFieldArenaError::NonPointerBaseParameter {
                name: "count".into(),
                ty: "usize".into(),
            })
        );

        assert_eq!(
            parse_struct_field_arena_clause(
                "resource_return_arena_or_owned(builder_out.arena, nullable)",
                &["builder_out"],
                &["ptr<mut, ptr<mut, u8>>"],
            ),
            Err(StructFieldArenaError::NonPointerBaseParameter {
                name: "builder_out".into(),
                ty: "ptr<mut, ptr<mut, u8>>".into(),
            })
        );
    }

    #[test]
    fn parse_rejects_invalid_nullability_arity_predicate_and_signature_mismatch() {
        assert_eq!(
            parse_struct_field_arena_clause(
                "resource_return_arena_or_owned(builder.arena, maybe)",
                &["builder"],
                &["ptr<mut, u8>"],
            ),
            Err(StructFieldArenaError::InvalidNullability("maybe".into()))
        );

        assert_eq!(
            parse_struct_field_arena_clause(
                "resource_return_owned(nullable)",
                &["builder"],
                &["ptr<mut, u8>"],
            ),
            Err(StructFieldArenaError::UnexpectedPredicate(
                "resource_return_owned".into()
            ))
        );

        assert_eq!(
            parse_struct_field_arena_clause(
                "resource_return_arena_or_owned(builder.arena)",
                &["builder"],
                &["ptr<mut, u8>"],
            ),
            Err(StructFieldArenaError::WrongArity {
                expected: 2,
                got: 1,
            })
        );

        assert_eq!(
            parse_struct_field_arena_clause(
                "resource_return_arena_or_owned(builder.arena, nullable)",
                &["builder", "extra"],
                &["ptr<mut, u8>"],
            ),
            Err(StructFieldArenaError::ParameterSignatureMismatch { names: 2, types: 1 })
        );
    }
}
