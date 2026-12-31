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

//! Card **FQ-21** (follow-up K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS), gateway
//! rule 61b: rule W44's member address `&B->F` through a base spelled with a
//! struct alias.
//!
//! The shared declaration reader ([`crate::typed_field_access`]) answers
//! `Opaque` for a typedef that **defines** its struct
//! (`typedef struct TAG { … } A;`) and for a name two typedefs declare, and
//! that answer is kept byte for byte for every shared consumer. Rule W44's
//! lexical recogniser (`legacy_call_argument_access::recognise`) asked only
//! that reader, so with `A * t` the actual `d_len(&t->n)` was read only by the
//! typed actual (rules 10k(3), 10n(1)), which needs the never-bound premise:
//! a formal later released (`d_len(&t->n); k_free(t);`) or an owned local
//! (`A *t = k_alloc(…)`) kept the gate's refusal, while the same actual
//! through `struct TAG *t` is read and decided by W44's per-base obligations.
//!
//! C11 6.7.8p3 makes a typedef name a synonym for its type. Where every
//! `typedef` declaration of `A` in the unit names one struct `TAG` with
//! exactly one complete, non-union definition (rule 61's alias table,
//! [`TypedAccessModel::struct_alias_tag`]), a base declared exactly `A * B`
//! has type `struct TAG *`. This module decides, per base, exactly that:
//!
//! * the alias agrees and its struct has one complete, non-union definition
//!   (rule 61's table);
//! * the base's declaration is exactly `A * B` (a formal parameter group, or a
//!   body statement `A * B ;` / `A * B = … ;`): one declarator, one `*`, no
//!   qualifier, storage class or array;
//! * the base is declared exactly once in the function, formals and locals
//!   together, by the shared declaration reader's own count;
//! * the shared reader committed to no type for it (`Opaque`), so a base it
//!   already reads as a struct pointer is never read twice;
//! * `F` is a non-pointer member of `TAG`
//!   ([`TypedAccessModel::addressable_field`], W44's keyword arm's own test).
//!
//! A scalar member read `B->F` through such a base is already decided without
//! this rule (measured: `tests/typedef_alias_member_address.rs`, the
//! `scalar_read` cases are `Safe` with the rule off), and a pointer member's
//! read is rule 61a's (card FQ-12); neither is read here.
//!
//! Every W44 premise after recognition (the `Borrowed` or data-tail position,
//! the typed read of the base, the second obligation) is unchanged and still
//! decides. A refused answer leaves the recogniser exactly as before.
//! Faithful token extraction of the declarations is a premise (trust
//! boundary 28).

use std::collections::{BTreeMap, BTreeSet};

use crate::typed_field_access::{DeclaredType, FunctionTypes, TypedAccessModel, is_name};

/// The facts rule 61b decides one `&B->F` actual on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AliasMemberFacts {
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
    /// `F` is a non-pointer member of the struct (`addressable_field`).
    pub(crate) member_classed: bool,
}

/// The decision: admitted only when every fact holds.
pub(crate) const fn admits(facts: AliasMemberFacts) -> bool {
    facts.alias_agrees
        && facts.record_complete
        && facts.exact_spelling
        && facts.unique
        && facts.shared_opaque
        && facts.member_classed
}

/// The bases of one function rule 61b reads, each mapped to the struct tag its
/// alias names. Empty for a function whose declarations the shared reader did
/// not read.
#[derive(Clone, Debug, Default)]
pub(crate) struct AliasRecordBases {
    tags: BTreeMap<String, String>,
}

impl AliasRecordBases {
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
            let facts = AliasMemberFacts {
                alias_agrees: tag.is_some(),
                record_complete: tag.is_some_and(|tag| model.record_definition_is_complete(tag)),
                exact_spelling: true,
                unique: unique.contains(name),
                shared_opaque: match (types.declared_type(name), tag) {
                    (Some(DeclaredType::Opaque), _) => true,
                    (Some(DeclaredType::RecordPointer(declared_tag)), Some(t)) => declared_tag == t,
                    _ => false,
                },
                // Decided per actual in [`Self::tag_for_member`].
                member_classed: true,
            };
            if let Some(tag) = tag
                && admits(facts)
            {
                tags.insert(name.to_owned(), tag.to_owned());
            }
        }
        Self { tags }
    }

    /// The struct tag `base` reads as for `& base -> field`, when rule 61b
    /// admits it: the base is one [`Self::read`] admitted and `field` is a
    /// non-pointer member of its struct (W44's own `addressable_field`).
    pub(crate) fn tag_for_member(
        &self,
        model: &TypedAccessModel,
        base: &str,
        field: &str,
    ) -> Option<&str> {
        let tag = self.tags.get(base)?;
        model.addressable_field(tag, field).then_some(tag.as_str())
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
        AliasRecordBases::read(&model, &types, &parameter_texts, &body_texts).tags
    }

    const RECORD: &str = "typedef struct t { long n ; char * name ; } t_t ;";

    #[test]
    fn a_formal_spelled_through_a_defining_alias_is_read() {
        assert_eq!(
            read(RECORD, "t_t * t , int n", "long e ; e = 0 ;")
                .get("t")
                .map(String::as_str),
            Some("t")
        );
    }

    #[test]
    fn a_local_spelled_through_a_forward_and_a_defining_alias_is_read() {
        let unit = "typedef struct t t_t ; typedef struct t { long n ; } t_t ;";
        assert_eq!(
            read(unit, "void", "t_t * t = 0 ;")
                .get("t")
                .map(String::as_str),
            Some("t")
        );
    }

    #[test]
    fn a_keyword_spelling_is_left_to_the_shared_reader() {
        // `struct t *` is already `RecordPointer`: not `Opaque`.
        assert!(read(RECORD, "struct t * t", "").is_empty());
    }

    #[test]
    fn a_redeclared_base_is_never_read() {
        assert!(read(RECORD, "t_t * t", "{ int t ; }").is_empty());
        assert!(read(RECORD, "t_t * t", "{ t_t * t ; }").is_empty());
        assert!(read(RECORD, "int n", "t_t * t ; { t_t * t ; }").is_empty());
        let read = read(RECORD, "void ( * t ) ( int ) , t_t * x", "t_t * t ;");
        assert!(!read.contains_key("t"), "{read:?}");
        assert_eq!(read.get("x").map(String::as_str), Some("t"));
    }

    #[test]
    fn only_the_exact_single_declarator_is_read() {
        assert!(read(RECORD, "const t_t * t", "").is_empty());
        assert!(read(RECORD, "t_t * * t", "").is_empty());
        assert!(read(RECORD, "int n", "t_t * a , * b ;").is_empty());
        assert!(read(RECORD, "int n", "static t_t * a ;").is_empty());
        assert!(read(RECORD, "int n", "t_t * a [ 2 ] ;").is_empty());
    }

    #[test]
    fn disagreeing_union_pointer_and_incomplete_aliases_refuse() {
        let unit = "typedef struct a_s a_t ; typedef struct b_s { long v ; } a_t ; \
            struct a_s { long w ; } ;";
        assert!(read(unit, "a_t * r", "").is_empty());
        let unit = "typedef union u_s { long v ; char * p ; } u_t ;";
        assert!(read(unit, "u_t * r", "").is_empty());
        let unit = "typedef struct i_s i_t ;";
        assert!(read(unit, "i_t * r", "").is_empty());
        let unit = "struct p_s { long v ; } ; typedef struct p_s * p_t ;";
        assert!(read(unit, "p_t * r", "").is_empty());
        // A struct the shared record reader refused (a nested definition) is
        // not read by this rule.
        let unit = "typedef struct n_s { long v ; struct { long a ; } in ; } n_t ;";
        assert!(read(unit, "n_t * r", "").is_empty());
    }

    #[test]
    fn only_a_non_pointer_member_is_read() {
        let unit_texts: Vec<&str> = RECORD.split_ascii_whitespace().collect();
        let model = TypedAccessModel::read(&unit_texts);
        let parameters = ["t_t", "*", "t"];
        let types = FunctionTypes::read(&model, &parameters, &[], &BTreeSet::new());
        let bases = AliasRecordBases::read(&model, &types, &parameters, &[]);
        assert_eq!(bases.tag_for_member(&model, "t", "n"), Some("t"));
        // A pointer member's address is not this rule's.
        assert_eq!(bases.tag_for_member(&model, "t", "name"), None);
        assert_eq!(bases.tag_for_member(&model, "t", "missing"), None);
        assert_eq!(bases.tag_for_member(&model, "u", "n"), None);
    }

    fn parse(row: &crate::decision_vectors::VectorRow) -> AliasMemberFacts {
        AliasMemberFacts {
            alias_agrees: row.bool("alias_agrees"),
            record_complete: row.bool("record_complete"),
            exact_spelling: row.bool("exact_spelling"),
            unique: row.bool("unique"),
            shared_opaque: row.bool("shared_opaque"),
            member_classed: row.bool("member_classed"),
        }
    }

    /// The shared `decision-vectors/1` rows (`QCore.TypedefAliasMemberAddress`).
    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/typedef_alias_member_address.vectors.json"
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
