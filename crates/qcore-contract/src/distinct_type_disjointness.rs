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

//! Card U17 (Rule 11rb): C11 §6.5(7) Strict-Aliasing Distinct-Struct-Type
//! Disjointness.
//!
//! Models C11 §6.5(7) effective-type strict-aliasing disjointness for pointer
//! arguments pointing to distinct named `struct` types, directly unblocking the
//! final base-aliasing step for Rule 11rb field-invariance across calls
//! (`flb_storage.c`, `flb_help.c`, `flb_sp.c`).
//!
//! The decision functions [`flip_relation`], [`may_alias_under_c11`],
//! [`decide_alias`], [`compose_decision`], [`decide_arg_list`], and
//! [`decision_verdict`] mirror `QCore.DistinctTypeDisjointness`
//! (`proof/QCore/DistinctTypeDisjointness.lean`); their decision vectors are
//! single-sourced in
//! `crates/qcore-c-gateway/tests/vectors/distinct_type_disjointness.vectors.json`,
//! generated as `QCore.Vectors.DistinctTypeDisjointnessVectors`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Canonical classification of a C pointer's pointee type after stripping
/// top-level qualifiers (`const`/`volatile`/`restrict`) and resolving
/// `typedef`s, mirroring `QCore.DistinctTypeDisjointness.PointeeKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointeeKind {
    /// A named C `struct` tag type (e.g., `struct cio_chunk`, `struct flb_config`).
    NamedStruct,
    /// A C `union` type (may alias any of its members under C11 §6.5(7) bullet 5).
    UnionType,
    /// A C character type (`char`, `signed char`, `unsigned char`; C11 §6.5(7) bullet 6).
    CharType,
    /// `void` (`void *` / `const void *`, type-erased generic pointer).
    VoidType,
    /// Any unknown, incomplete, scalar-non-char, or unclassified type (fail-closed).
    UnknownType,
}

/// Structural relationship between two pointee types `T1` and `T2` in the
/// translation unit's closed type environment, mirroring
/// `QCore.DistinctTypeDisjointness.TypeRelation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeRelation {
    /// Distinct named types where neither directly nor transitively embeds the other.
    DistinctUnrelated,
    /// Identical canonical type (`T1 = T2`).
    SameType,
    /// `T1` directly or transitively contains a member of type `T2`.
    LeftEmbedsRight,
    /// `T2` directly or transitively contains a member of type `T1`.
    RightEmbedsLeft,
    /// Type definitions are incomplete/opaque or embedding cannot be ruled out.
    UnknownRelation,
}

/// Aliasing decision for a pair of pointer arguments under C11 §6.5(7),
/// mirroring `QCore.DistinctTypeDisjointness.AliasDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AliasDecision {
    /// Provably non-aliasing under C11 §6.5(7) effective-type rules.
    Disjoint,
    /// Aliasing cannot be ruled out (fail-closed).
    PossibleAlias,
}

/// Fail-closed verdict mapping (`Disjoint -> Safe`, `PossibleAlias -> Unknown`),
/// mirroring `QCore.DistinctTypeDisjointness.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
}

impl fmt::Display for AliasDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disjoint => write!(f, "disjoint"),
            Self::PossibleAlias => write!(f, "possibleAlias"),
        }
    }
}

/// Swap the orientation of a [`TypeRelation`] when swapping the two pointers,
/// mirroring `QCore.DistinctTypeDisjointness.flipRelation`.
pub const fn flip_relation(rel: TypeRelation) -> TypeRelation {
    match rel {
        TypeRelation::DistinctUnrelated => TypeRelation::DistinctUnrelated,
        TypeRelation::SameType => TypeRelation::SameType,
        TypeRelation::LeftEmbedsRight => TypeRelation::RightEmbedsLeft,
        TypeRelation::RightEmbedsLeft => TypeRelation::LeftEmbedsRight,
        TypeRelation::UnknownRelation => TypeRelation::UnknownRelation,
    }
}

/// C11 §6.5(7) conservative aliasing allowance predicate, mirroring
/// `QCore.DistinctTypeDisjointness.mayAliasUnderC11`.
pub const fn may_alias_under_c11(k1: PointeeKind, k2: PointeeKind, rel: TypeRelation) -> bool {
    !matches!(
        (k1, k2, rel),
        (
            PointeeKind::NamedStruct,
            PointeeKind::NamedStruct,
            TypeRelation::DistinctUnrelated
        )
    )
}

/// Decide whether two pointer arguments with pointee kinds `k1`, `k2` and type
/// relation `rel` are provably disjoint under C11 §6.5(7) strict aliasing,
/// mirroring `QCore.DistinctTypeDisjointness.decideAlias`.
pub const fn decide_alias(k1: PointeeKind, k2: PointeeKind, rel: TypeRelation) -> AliasDecision {
    match (k1, k2, rel) {
        (PointeeKind::NamedStruct, PointeeKind::NamedStruct, TypeRelation::DistinctUnrelated) => {
            AliasDecision::Disjoint
        }
        _ => AliasDecision::PossibleAlias,
    }
}

/// Conjunction of two aliasing decisions (`Disjoint` iff both are `Disjoint`),
/// mirroring `QCore.DistinctTypeDisjointness.composeDecision`.
pub const fn compose_decision(d1: AliasDecision, d2: AliasDecision) -> AliasDecision {
    match (d1, d2) {
        (AliasDecision::Disjoint, AliasDecision::Disjoint) => AliasDecision::Disjoint,
        _ => AliasDecision::PossibleAlias,
    }
}

/// Evaluate aliasing disjointness of a guarded base pointer against a slice of
/// call-argument pointer checks, mirroring
/// `QCore.DistinctTypeDisjointness.decideArgList`.
pub fn decide_arg_list(args: &[(PointeeKind, PointeeKind, TypeRelation)]) -> AliasDecision {
    args.iter()
        .copied()
        .fold(AliasDecision::Disjoint, |acc, (k1, k2, rel)| {
            compose_decision(acc, decide_alias(k1, k2, rel))
        })
}

/// Map an [`AliasDecision`] to a fail-closed [`Verdict`], mirroring
/// `QCore.DistinctTypeDisjointness.decisionVerdict`.
pub const fn decision_verdict(decision: AliasDecision) -> Verdict {
    match decision {
        AliasDecision::Disjoint => Verdict::Safe,
        AliasDecision::PossibleAlias => Verdict::Unknown,
    }
}

/// Result of classifying a single-indirection C pointer type string.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClassifiedPointee {
    pub kind: PointeeKind,
    /// Canonical tag name when `kind` is `NamedStruct` or `UnionType`.
    pub tag: Option<String>,
}

fn is_c_qualifier(tok: &str) -> bool {
    matches!(
        tok,
        "const" | "volatile" | "restrict" | "__restrict" | "__restrict__" | "_Atomic"
    )
}

fn is_c_ident(tok: &str) -> bool {
    let mut chars = tok.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Classify a C single-indirection pointer type string (e.g.,
/// `"struct cio_chunk *"`, `"const struct flb_config *"`, `"unsigned char *"`,
/// `"const void *"`, `"union foo *"`) into its [`PointeeKind`] and optional
/// canonical tag name.
///
/// Multi-level pointers (`struct foo **`), arrays, function pointers, non-char
/// scalars, and unrecognized spellings fail closed to [`PointeeKind::UnknownType`].
pub fn classify_c_pointer_pointee(c_type: &str) -> ClassifiedPointee {
    let trimmed = c_type.trim();
    // Require exactly one `*` (single-indirection pointer); strip trailing
    // pointer-level qualifiers after `*`.
    let star_count = trimmed.bytes().filter(|&b| b == b'*').count();
    if star_count != 1 {
        return ClassifiedPointee {
            kind: PointeeKind::UnknownType,
            tag: None,
        };
    }

    let Some((lhs, rhs)) = trimmed.split_once('*') else {
        return ClassifiedPointee {
            kind: PointeeKind::UnknownType,
            tag: None,
        };
    };

    // Everything after `*` must be empty or pointer-level qualifiers only.
    if !rhs.split_whitespace().all(is_c_qualifier) {
        return ClassifiedPointee {
            kind: PointeeKind::UnknownType,
            tag: None,
        };
    }

    let tokens: Vec<&str> = lhs
        .split_whitespace()
        .filter(|tok| !is_c_qualifier(tok))
        .collect();

    match tokens.as_slice() {
        ["void"] => ClassifiedPointee {
            kind: PointeeKind::VoidType,
            tag: None,
        },
        ["char"] | ["signed", "char"] | ["unsigned", "char"] => ClassifiedPointee {
            kind: PointeeKind::CharType,
            tag: None,
        },
        ["struct", tag] if is_c_ident(tag) => ClassifiedPointee {
            kind: PointeeKind::NamedStruct,
            tag: Some((*tag).to_string()),
        },
        ["union", tag] if is_c_ident(tag) => ClassifiedPointee {
            kind: PointeeKind::UnionType,
            tag: Some((*tag).to_string()),
        },
        _ => ClassifiedPointee {
            kind: PointeeKind::UnknownType,
            tag: None,
        },
    }
}

/// Closed registry of complete named C `struct` definitions and their direct
/// by-value embedded `struct` member tags.
///
/// Any struct tag not registered in this registry is treated as opaque /
/// incomplete and fails closed to [`TypeRelation::UnknownRelation`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StructEmbeddingRegistry {
    /// Map from canonical struct tag -> direct by-value embedded struct tags.
    direct_embeds: BTreeMap<String, BTreeSet<String>>,
}

impl StructEmbeddingRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a complete `struct <tag>` definition with its direct by-value
    /// embedded `struct` member tags (excluding pointer-to-struct members,
    /// which do not embed storage).
    pub fn register_struct<I, S>(&mut self, tag: impl Into<String>, embedded_tags: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let set: BTreeSet<String> = embedded_tags.into_iter().map(Into::into).collect();
        self.direct_embeds.insert(tag.into(), set);
    }

    /// Returns `true` iff `outer` directly or transitively embeds `inner` as a
    /// by-value member. Cycle-safe via BFS with a visited set.
    pub fn embeds_transitively(&self, outer: &str, inner: &str) -> bool {
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut queue: VecDeque<&str> = VecDeque::new();
        if let Some(children) = self.direct_embeds.get(outer) {
            for child in children {
                queue.push_back(child.as_str());
            }
        }
        while let Some(curr) = queue.pop_front() {
            if curr == inner {
                return true;
            }
            if !visited.insert(curr) {
                continue;
            }
            if let Some(children) = self.direct_embeds.get(curr) {
                for child in children {
                    if !visited.contains(child.as_str()) {
                        queue.push_back(child.as_str());
                    }
                }
            }
        }
        false
    }

    /// Derive the [`TypeRelation`] between two named struct tags.
    ///
    /// Fails closed to [`TypeRelation::UnknownRelation`] if either struct tag
    /// is absent from the registry (opaque/incomplete definition).
    pub fn struct_relation(&self, left_tag: &str, right_tag: &str) -> TypeRelation {
        if left_tag == right_tag {
            return TypeRelation::SameType;
        }
        if !self.direct_embeds.contains_key(left_tag) || !self.direct_embeds.contains_key(right_tag)
        {
            return TypeRelation::UnknownRelation;
        }
        if self.embeds_transitively(left_tag, right_tag) {
            return TypeRelation::LeftEmbedsRight;
        }
        if self.embeds_transitively(right_tag, left_tag) {
            return TypeRelation::RightEmbedsLeft;
        }
        TypeRelation::DistinctUnrelated
    }

    /// Classify two C pointer type strings and decide their C11 §6.5(7)
    /// strict-aliasing disjointness under this registry.
    pub fn decide_c_pointer_pair(&self, left_type: &str, right_type: &str) -> AliasDecision {
        let left = classify_c_pointer_pointee(left_type);
        let right = classify_c_pointer_pointee(right_type);
        let rel = match (&left.kind, &right.kind, &left.tag, &right.tag) {
            (
                PointeeKind::NamedStruct,
                PointeeKind::NamedStruct,
                Some(left_tag),
                Some(right_tag),
            ) => self.struct_relation(left_tag, right_tag),
            _ => TypeRelation::UnknownRelation,
        };
        decide_alias(left.kind, right.kind, rel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS_JSON: &str =
        include_str!("../../qcore-c-gateway/tests/vectors/distinct_type_disjointness.vectors.json");

    fn parse_pointee_kind(s: &str) -> PointeeKind {
        match s {
            "namedStruct" => PointeeKind::NamedStruct,
            "unionType" => PointeeKind::UnionType,
            "charType" => PointeeKind::CharType,
            "voidType" => PointeeKind::VoidType,
            "unknownType" => PointeeKind::UnknownType,
            other => panic!("unknown PointeeKind `{other}`"),
        }
    }

    fn parse_type_relation(s: &str) -> TypeRelation {
        match s {
            "distinctUnrelated" => TypeRelation::DistinctUnrelated,
            "sameType" => TypeRelation::SameType,
            "leftEmbedsRight" => TypeRelation::LeftEmbedsRight,
            "rightEmbedsLeft" => TypeRelation::RightEmbedsLeft,
            "unknownRelation" => TypeRelation::UnknownRelation,
            other => panic!("unknown TypeRelation `{other}`"),
        }
    }

    fn parse_alias_decision(s: &str) -> AliasDecision {
        match s {
            "disjoint" => AliasDecision::Disjoint,
            "possibleAlias" => AliasDecision::PossibleAlias,
            other => panic!("unknown AliasDecision `{other}`"),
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
    /// (`crates/qcore-c-gateway/tests/vectors/distinct_type_disjointness.vectors.json`),
    /// bound to `QCore.Vectors.DistinctTypeDisjointnessVectors`.
    #[test]
    fn decision_vectors_hold() {
        let root: Value = serde_json::from_str(VECTORS_JSON).expect("valid vectors JSON");
        assert_eq!(root["schema_version"], 1);
        assert_eq!(root["module"], "distinct_type_disjointness");
        assert_eq!(root["lean_module"], "QCore.DistinctTypeDisjointness");
        assert_eq!(root["lean_audit"], "AuditDistinctTypeDisjointness.lean");

        let tables = root["tables"].as_array().expect("tables array");
        assert_eq!(tables.len(), 7);

        let expected_alias_tables = [
            "decide_alias_distinct_unrelated",
            "decide_alias_same_type",
            "decide_alias_left_embeds_right",
            "decide_alias_right_embeds_left",
            "decide_alias_unknown_relation",
        ];

        let mut total_alias_vectors = 0usize;
        for (idx, table_name) in expected_alias_tables.iter().enumerate() {
            let table = &tables[idx];
            assert_eq!(table["name"], *table_name);
            let vectors = table["vectors"].as_array().expect("vectors array");
            assert_eq!(vectors.len(), 25);
            for vec in vectors {
                let id = vec["id"].as_str().expect("id");
                let input = &vec["input"];
                let k1 = parse_pointee_kind(input["k1"].as_str().expect("k1"));
                let k2 = parse_pointee_kind(input["k2"].as_str().expect("k2"));
                let rel = parse_type_relation(input["rel"].as_str().expect("rel"));
                let expected = parse_alias_decision(vec["expected"].as_str().expect("expected"));
                let actual = decide_alias(k1, k2, rel);
                assert_eq!(actual, expected, "vector `{id}` failed");
                assert_eq!(
                    actual == AliasDecision::Disjoint,
                    !may_alias_under_c11(k1, k2, rel),
                    "C11 soundness mismatch on vector `{id}`"
                );
                assert_eq!(
                    decide_alias(k2, k1, flip_relation(rel)),
                    actual,
                    "symmetry mismatch on vector `{id}`"
                );
                total_alias_vectors += 1;
            }
        }
        assert_eq!(total_alias_vectors, 125);

        // Table 6: compose_decision (4 vectors)
        let compose_table = &tables[5];
        assert_eq!(compose_table["name"], "compose_decision");
        let compose_vecs = compose_table["vectors"]
            .as_array()
            .expect("compose vectors");
        assert_eq!(compose_vecs.len(), 4);
        for vec in compose_vecs {
            let id = vec["id"].as_str().expect("id");
            let input = &vec["input"];
            let d1 = parse_alias_decision(input["d1"].as_str().expect("d1"));
            let d2 = parse_alias_decision(input["d2"].as_str().expect("d2"));
            let expected = parse_alias_decision(vec["expected"].as_str().expect("expected"));
            assert_eq!(compose_decision(d1, d2), expected, "vector `{id}` failed");
        }

        // Table 7: decision_verdict (2 vectors)
        let verdict_table = &tables[6];
        assert_eq!(verdict_table["name"], "decision_verdict");
        let verdict_vecs = verdict_table["vectors"]
            .as_array()
            .expect("verdict vectors");
        assert_eq!(verdict_vecs.len(), 2);
        for vec in verdict_vecs {
            let id = vec["id"].as_str().expect("id");
            let decision =
                parse_alias_decision(vec["input"]["decision"].as_str().expect("decision"));
            let expected = parse_verdict(vec["expected"].as_str().expect("expected"));
            assert_eq!(decision_verdict(decision), expected, "vector `{id}` failed");
        }
    }

    #[test]
    fn fluent_bit_rule_11rb_struct_pairs() {
        let mut reg = StructEmbeddingRegistry::new();
        // flb_storage.c: struct cio_chunk vs struct flb_config (unrelated)
        reg.register_struct("cio_chunk", ["mk_list"]);
        reg.register_struct("flb_config", ["mk_list"]);
        // flb_help.c: struct flb_config_map vs struct flb_output_instance (unrelated)
        // Note: flb_output_instance embeds struct mk_list directly!
        reg.register_struct("mk_list", Vec::<&str>::new());
        reg.register_struct("flb_config_map", ["mk_list"]);
        reg.register_struct("flb_output_instance", ["mk_list"]);
        // flb_sp.c: struct flb_sp vs struct flb_sp_task (unrelated)
        reg.register_struct("flb_sp", ["mk_list"]);
        reg.register_struct("flb_sp_task", ["mk_list"]);

        // Distinct unrelated structs -> Disjoint
        assert_eq!(
            reg.decide_c_pointer_pair("struct cio_chunk *", "struct flb_config *"),
            AliasDecision::Disjoint
        );
        assert_eq!(
            reg.decide_c_pointer_pair(
                "const struct flb_config_map *",
                "struct flb_output_instance *"
            ),
            AliasDecision::Disjoint
        );
        assert_eq!(
            reg.decide_c_pointer_pair("struct flb_sp *", "struct flb_sp_task *"),
            AliasDecision::Disjoint
        );

        // Embedded member struct (struct mk_list embedded in struct flb_output_instance)
        // -> PossibleAlias (fail-closed!)
        assert_eq!(
            reg.decide_c_pointer_pair("struct mk_list *", "struct flb_output_instance *"),
            AliasDecision::PossibleAlias
        );
        assert_eq!(
            reg.decide_c_pointer_pair("struct flb_output_instance *", "struct mk_list *"),
            AliasDecision::PossibleAlias
        );

        // Same struct -> PossibleAlias
        assert_eq!(
            reg.decide_c_pointer_pair("struct flb_config *", "const struct flb_config *"),
            AliasDecision::PossibleAlias
        );

        // Character pointers, void*, union*, unknown/opaque structs -> PossibleAlias
        for bad in [
            "char *",
            "const char *",
            "unsigned char *",
            "signed char *",
            "void *",
            "const void *",
            "union flb_any *",
            "struct opaque_unregistered *",
            "struct flb_config **",
            "int *",
        ] {
            assert_eq!(
                reg.decide_c_pointer_pair(bad, "struct flb_config *"),
                AliasDecision::PossibleAlias,
                "expected PossibleAlias for `{bad}`"
            );
            assert_eq!(
                reg.decide_c_pointer_pair("struct flb_config *", bad),
                AliasDecision::PossibleAlias,
                "expected PossibleAlias for `{bad}` on RHS"
            );
        }
    }

    #[test]
    fn transitive_embedding_and_arg_list_composition() {
        let mut reg = StructEmbeddingRegistry::new();
        reg.register_struct("leaf", Vec::<&str>::new());
        reg.register_struct("mid", ["leaf"]);
        reg.register_struct("outer", ["mid"]);
        reg.register_struct("sibling", Vec::<&str>::new());

        assert_eq!(
            reg.struct_relation("outer", "leaf"),
            TypeRelation::LeftEmbedsRight
        );
        assert_eq!(
            reg.struct_relation("leaf", "outer"),
            TypeRelation::RightEmbedsLeft
        );
        assert_eq!(
            reg.decide_c_pointer_pair("struct outer *", "struct leaf *"),
            AliasDecision::PossibleAlias
        );
        assert_eq!(
            reg.decide_c_pointer_pair("struct outer *", "struct sibling *"),
            AliasDecision::Disjoint
        );

        // Multi-argument call composition
        assert_eq!(
            decide_arg_list(&[
                (
                    PointeeKind::NamedStruct,
                    PointeeKind::NamedStruct,
                    TypeRelation::DistinctUnrelated
                ),
                (
                    PointeeKind::NamedStruct,
                    PointeeKind::NamedStruct,
                    TypeRelation::DistinctUnrelated
                ),
            ]),
            AliasDecision::Disjoint
        );
        assert_eq!(
            decide_arg_list(&[
                (
                    PointeeKind::NamedStruct,
                    PointeeKind::NamedStruct,
                    TypeRelation::DistinctUnrelated
                ),
                (
                    PointeeKind::CharType,
                    PointeeKind::NamedStruct,
                    TypeRelation::DistinctUnrelated
                ),
            ]),
            AliasDecision::PossibleAlias
        );
    }
}
