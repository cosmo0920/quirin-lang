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

//! Card **FQ-12** (follow-up CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL), gateway
//! rule 61a: rule W44's pointer-read actual `B->F` through a base spelled with
//! a struct alias.
//!
//! The shared declaration reader ([`crate::typed_field_access`]) answers
//! `Opaque` for a typedef that **defines** its struct
//! (`typedef struct TAG { … } A;`) and for a name two typedefs declare, and
//! that answer is kept byte for byte for every shared consumer. Rule W44's
//! pointer-read recogniser (`legacy_call_argument_access::pointer_read`) asked
//! only that reader, so librdkafka's
//! `rd_kafka_gzip_compress(msetw->msetw_rkb, …)` with the formal
//! `rd_kafka_msgset_writer_t *msetw` kept the gate's refusal although the same
//! actual through `struct rd_kafka_msgset_writer_s *msetw` is read.
//!
//! C11 6.7.8p3 makes a typedef name a synonym for its type. Where every
//! `typedef` declaration of `A` in the unit names one struct `TAG` with exactly
//! one complete, non-union definition (rule 61's alias table,
//! [`TypedAccessModel::struct_alias_tag`]), a base declared exactly `A * B`
//! has type `struct TAG *`. This module decides, per base, exactly that:
//!
//! * the alias agrees and its struct is complete (rule 61's facts);
//! * the base's declaration is exactly `A * B` (a formal parameter group, or a
//!   body statement `A * B ;` / `A * B = … ;`): one declarator, one `*`, no
//!   qualifier, storage class or array;
//! * the base is declared exactly once in the function, formals and locals
//!   together, by the shared declaration reader's own count;
//! * the shared reader committed to no type for it (`Opaque`), so a base it
//!   already reads as a struct pointer is never read twice;
//! * the member `F` is a pointer member of `TAG` (W44's own member test).
//!
//! Every W44 premise after recognition (the `Borrowed` or data-tail position,
//! the typed read of the base, the second obligation) is unchanged and still
//! decides. A refused answer leaves the recogniser exactly as before.
//! Faithful token extraction of the declarations is a premise (trust
//! boundary 28).

use std::collections::{BTreeMap, BTreeSet};

use crate::typed_field_access::{DeclaredType, FunctionTypes, TypedAccessModel, is_name};

/// The facts rule 61a decides one `B->F` actual on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AliasBaseFacts {
    /// Every typedef declaration of the alias names one struct.
    pub(crate) alias_agrees: bool,
    /// That struct has exactly one complete, non-union definition.
    pub(crate) record_complete: bool,
    /// The base's declaration is exactly `A * B`.
    pub(crate) exact_spelling: bool,
    /// The base is declared exactly once in the function.
    pub(crate) unique: bool,
    /// The shared reader committed to no type for the base.
    pub(crate) shared_opaque: bool,
    /// `F` is a pointer member of the struct.
    pub(crate) pointer_member: bool,
}

/// The decision: admitted only when every fact holds.
pub(crate) const fn admits(facts: AliasBaseFacts) -> bool {
    facts.alias_agrees
        && facts.record_complete
        && facts.exact_spelling
        && facts.unique
        && facts.shared_opaque
        && facts.pointer_member
}

/// The bases of one function rule 61a reads, each mapped to the struct tag its
/// alias names. Empty for a function whose declarations the shared reader did
/// not read.
#[derive(Clone, Debug, Default)]
pub(crate) struct AliasBases {
    tags: BTreeMap<String, String>,
}

impl AliasBases {
    /// No base is read: the answer at a position that admits no read.
    pub(crate) const EMPTY: Self = Self {
        tags: BTreeMap::new(),
    };

    /// Read the alias-spelled bases of one function: `parameters` is the token
    /// slice between the definition's parentheses, `body` the slice between its
    /// braces (as [`FunctionTypes::read`] takes them).
    pub(crate) fn read(
        model: &TypedAccessModel,
        types: &FunctionTypes,
        parameters: &[&str],
        body: &[&str],
    ) -> Self {
        if !types.is_readable() {
            return Self::default();
        }
        let groups = parameter_groups(parameters);
        let unique = unique_names(model, &groups, body);
        // Every exact `A * NAME` declaration, by name; a second one of the
        // same name leaves nothing (the unique count refuses it too).
        let mut candidates: BTreeMap<&str, Option<&str>> = BTreeMap::new();
        fn note<'a>(
            candidates: &mut BTreeMap<&'a str, Option<&'a str>>,
            name: &'a str,
            alias: &'a str,
        ) {
            candidates
                .entry(name)
                .and_modify(|existing| *existing = None)
                .or_insert(Some(alias));
        }
        for group in &groups {
            if let [alias, "*", name] = group
                && is_name(alias)
                && is_name(name)
            {
                note(&mut candidates, name, alias);
            }
        }
        let mut start = 0usize;
        for (index, text) in body.iter().enumerate() {
            if !matches!(*text, ";" | "{" | "}") {
                continue;
            }
            let statement = &body[start..index];
            start = index + 1;
            let (alias, name) = match statement {
                [alias, "*", name] | [alias, "*", name, "=", ..] => (*alias, *name),
                _ => continue,
            };
            if is_name(alias) && is_name(name) {
                note(&mut candidates, name, alias);
            }
        }
        let mut tags = BTreeMap::new();
        for (name, alias) in candidates {
            let Some(alias) = alias else {
                continue;
            };
            // A name any parenthesised formal group mentions (a
            // function-pointer formal, which the unique count does not read)
            // is never read.
            if groups.iter().any(|group| {
                group.iter().any(|text| matches!(*text, "(" | ")")) && group.contains(&name)
            }) {
                continue;
            }
            let tag = model.struct_alias_tag(alias);
            let facts = AliasBaseFacts {
                alias_agrees: tag.is_some(),
                record_complete: tag.is_some_and(|tag| model.record_definition_is_complete(tag)),
                exact_spelling: true,
                unique: unique.contains(name),
                shared_opaque: types.declared_type(name) == Some(&DeclaredType::Opaque),
                // Decided per actual in [`Self::tag_for_member`].
                pointer_member: true,
            };
            if let Some(tag) = tag
                && admits(facts)
            {
                tags.insert(name.to_owned(), tag.to_owned());
            }
        }
        Self { tags }
    }

    /// The struct tag `base` reads as for a `base->field` pointer read, when
    /// rule 61a admits it: the base is one [`Self::read`] admitted and `field`
    /// is a pointer member of its struct (`pointer_member`, W44's own test).
    pub(crate) fn tag_for_member(
        &self,
        base: &str,
        field: &str,
        pointer_member: impl Fn(&str, &str) -> bool,
    ) -> Option<&str> {
        let tag = self.tags.get(base)?;
        pointer_member(tag, field).then_some(tag.as_str())
    }
}

/// One parameter list's declaration groups, split at the commas outside
/// parentheses. `void` alone is no group.
fn parameter_groups<'s, 'a>(parameters: &'s [&'a str]) -> Vec<&'s [&'a str]> {
    if parameters.is_empty() || parameters == ["void"] {
        return Vec::new();
    }
    let mut groups = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, text) in parameters.iter().enumerate() {
        match *text {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                groups.push(&parameters[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    groups.push(&parameters[start..]);
    groups
}

/// The names declared exactly once in the function, formals and locals
/// together, counted by the shared declaration reader
/// ([`crate::typed_field_access::unique_local_names`]) over the formal groups
/// written as declarations ahead of the body. A parenthesised formal group is
/// left out (the caller refuses every name it mentions); an unreadable
/// declaration empties the set, so nothing is admitted.
fn unique_names(model: &TypedAccessModel, groups: &[&[&str]], body: &[&str]) -> BTreeSet<String> {
    let mut texts: Vec<&str> = Vec::with_capacity(body.len() + groups.len() * 4);
    for group in groups {
        if group.is_empty() || group.iter().any(|text| matches!(*text, "(" | ")" | ".")) {
            continue;
        }
        texts.extend_from_slice(group);
        texts.push(";");
    }
    texts.extend_from_slice(body);
    crate::typed_field_access::unique_local_names(model, &texts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixtures are written with every token separated by a space.
    fn read(unit: &str, parameters: &str, body: &str) -> BTreeMap<String, String> {
        let unit_texts: Vec<&str> = unit.split_ascii_whitespace().collect();
        let model = TypedAccessModel::read(&unit_texts);
        let parameter_texts: Vec<&str> = parameters.split_ascii_whitespace().collect();
        let body_texts: Vec<&str> = body.split_ascii_whitespace().collect();
        let types = FunctionTypes::read(&model, &parameter_texts, &body_texts, &BTreeSet::new());
        AliasBases::read(&model, &types, &parameter_texts, &body_texts).tags
    }

    const WRITER: &str = "typedef struct b_s b_t ; \
        typedef struct w_s { b_t * w_rkb ; int w_level ; } w_t ;";

    #[test]
    fn a_formal_spelled_through_a_defining_alias_is_read() {
        assert_eq!(
            read(WRITER, "w_t * w , int n", "int e ; e = 0 ;")
                .get("w")
                .map(String::as_str),
            Some("w_s")
        );
    }

    #[test]
    fn a_local_spelled_through_a_forward_and_a_defining_alias_is_read() {
        let unit = "typedef struct w_s w_t ; typedef struct w_s { char * p ; } w_t ;";
        assert_eq!(
            read(unit, "void", "w_t * w = 0 ;")
                .get("w")
                .map(String::as_str),
            Some("w_s")
        );
    }

    #[test]
    fn a_keyword_spelling_is_left_to_the_shared_reader() {
        // `struct w_s *` is already `RecordPointer`: not `Opaque`.
        assert!(read(WRITER, "struct w_s * w", "").is_empty());
    }

    #[test]
    fn a_redeclared_base_is_never_read() {
        // Shadowed by a local of another type, or of the same alias.
        assert!(read(WRITER, "w_t * w", "{ int w ; }").is_empty());
        assert!(read(WRITER, "w_t * w", "{ w_t * w ; }").is_empty());
        assert!(read(WRITER, "int n", "w_t * w ; { w_t * w ; }").is_empty());
        // A function-pointer formal mentioning the name.
        let read = read(WRITER, "void ( * w ) ( int ) , w_t * x", "w_t * w ;");
        assert!(!read.contains_key("w"), "{read:?}");
        assert_eq!(read.get("x").map(String::as_str), Some("w_s"));
    }

    #[test]
    fn only_the_exact_single_declarator_is_read() {
        assert!(read(WRITER, "const w_t * w", "").is_empty());
        assert!(read(WRITER, "w_t * * w", "").is_empty());
        assert!(read(WRITER, "int n", "w_t * a , * b ;").is_empty());
        assert!(read(WRITER, "int n", "static w_t * a ;").is_empty());
        assert!(read(WRITER, "int n", "w_t * a [ 2 ] ;").is_empty());
    }

    #[test]
    fn disagreeing_union_pointer_and_incomplete_aliases_refuse() {
        let unit = "typedef struct a_s a_t ; typedef struct b_s { char * v ; } a_t ; \
            struct a_s { char * w ; } ;";
        assert!(read(unit, "a_t * r", "").is_empty());
        let unit = "typedef union u_s { int v ; char * p ; } u_t ;";
        assert!(read(unit, "u_t * r", "").is_empty());
        let unit = "typedef struct i_s i_t ;";
        assert!(read(unit, "i_t * r", "").is_empty());
        let unit = "struct p_s { char * v ; } ; typedef struct p_s * p_t ;";
        assert!(read(unit, "p_t * r", "").is_empty());
    }

    #[test]
    fn only_a_pointer_member_is_read() {
        let unit_texts: Vec<&str> = WRITER.split_ascii_whitespace().collect();
        let model = TypedAccessModel::read(&unit_texts);
        let parameters = ["w_t", "*", "w"];
        let types = FunctionTypes::read(&model, &parameters, &[], &BTreeSet::new());
        let bases = AliasBases::read(&model, &types, &parameters, &[]);
        let pointer = |tag: &str, field: &str| {
            model.borrowable_field(tag, field) && !model.scalar_field(tag, field)
        };
        assert_eq!(bases.tag_for_member("w", "w_rkb", pointer), Some("w_s"));
        assert_eq!(bases.tag_for_member("w", "w_level", pointer), None);
        assert_eq!(bases.tag_for_member("w", "missing", pointer), None);
        assert_eq!(bases.tag_for_member("x", "w_rkb", pointer), None);
    }

    fn parse(row: &crate::decision_vectors::VectorRow) -> AliasBaseFacts {
        AliasBaseFacts {
            alias_agrees: row.bool("alias_agrees"),
            record_complete: row.bool("record_complete"),
            exact_spelling: row.bool("exact_spelling"),
            unique: row.bool("unique"),
            shared_opaque: row.bool("shared_opaque"),
            pointer_member: row.bool("pointer_member"),
        }
    }

    /// The shared `decision-vectors/1` rows (`QCore.TypedefAliasActual`).
    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/typedef_alias_actual.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "admits",
            |row| admits(parse(row)),
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 64);
        harness.finish();
    }
}
