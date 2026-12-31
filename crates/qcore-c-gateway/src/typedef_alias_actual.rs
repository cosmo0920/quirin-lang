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
//! * the alias agrees and its struct has one non-union definition: rule 61's
//!   facts (one complete definition), or, (2), where the shared record reader
//!   refused the body (librdkafka's writer holds a nested
//!   `struct { … } msetw_firstmsg;`), the unit's own `typedef` statements of
//!   `A`, each exactly `typedef struct TAG A ;` or
//!   `typedef struct TAG { … } A ;`, and exactly one `struct TAG { … }` and no
//!   `union TAG { … }` definition ([`PartialRecords`]);
//! * the base's declaration is exactly `A * B` (a formal parameter group, or a
//!   body statement `A * B ;` / `A * B = … ;`): one declarator, one `*`, no
//!   qualifier, storage class or array;
//! * the base is declared exactly once in the function, formals and locals
//!   together, by the shared declaration reader's own count;
//! * the shared reader committed to no type for it (`Opaque`), so a base it
//!   already reads as a struct pointer is never read twice;
//! * the member `F` is a pointer member of `TAG`: W44's own member test over
//!   a completely read struct, or, (2), a top-level member declared exactly
//!   `T * F ;` or `struct T * F ;` whose name the body spells exactly once, so
//!   no nested or anonymous member answers to `F`
//!   ([`top_level_pointer_members`]).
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
    /// That struct has exactly one non-union definition, read completely by
    /// the shared reader or, (2), by [`PartialRecords`].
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

/// Card **CG10-W44-NESTED-RECORD-KEYWORD-BASE**: the facts that decide whether
/// rule W44's `B->F` arm reads a top-level pointer member through a
/// keyword-spelled `struct TAG *` base whose body the shared record reader did
/// not read completely (e.g., due to a nested member definition), sharing rule
/// 61a (2)'s [`unique_struct_body`] and [`top_level_pointer_members`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeywordPartialFacts {
    /// The shared declaration reader typed `B` as
    /// `DeclaredType::RecordPointer(TAG)`.
    pub(crate) shared_record_pointer: bool,
    /// The shared record reader did not read `struct TAG`'s body completely
    /// (`!model.record_definition_is_complete(tag)`), so completely-read
    /// structs keep W44's shared `pointer_member` as their sole authority.
    pub(crate) shared_body_incomplete: bool,
    /// The unit holds exactly one `struct TAG { … }` definition and no
    /// `union TAG { … }` definition ([`unique_struct_body`]).
    pub(crate) unique_struct_definition: bool,
    /// `F` is a top-level `T * F ;` or `struct T * F ;` member whose name the
    /// body spells exactly once ([`top_level_pointer_members`]).
    pub(crate) top_level_pointer_member: bool,
    /// The call position admits a read (`Borrowed` or variadic `Tail`), and
    /// the statement is not being lowered uncast by hook H-U.
    pub(crate) position_admits: bool,
}

/// The keyword-base partial-record decision: admitted only when every fact
/// holds.
pub(crate) const fn admits_keyword_partial(facts: KeywordPartialFacts) -> bool {
    facts.shared_record_pointer
        && facts.shared_body_incomplete
        && facts.unique_struct_definition
        && facts.top_level_pointer_member
        && facts.position_admits
}

/// The bases of one function rule 61a reads, each mapped to the struct tag its
/// alias names. Empty for a function whose declarations the shared reader did
/// not read.
#[derive(Clone, Debug, Default)]
pub(crate) struct AliasBases {
    tags: BTreeMap<String, String>,
    /// (2) For a base whose struct the shared reader did not read completely:
    /// the struct's pointer members read by [`top_level_pointer_members`]. A
    /// base absent here has a completely read struct, whose members the
    /// shared reader decides.
    partial: BTreeMap<String, BTreeSet<String>>,
    /// Card **CG10-W44-NESTED-RECORD-KEYWORD-BASE**: for a struct tag
    /// referenced by a keyword-spelled `struct TAG *` base in this function
    /// whose body the shared record reader did not read completely, the tag's
    /// top-level pointer members read by [`top_level_pointer_members`] over
    /// [`unique_struct_body`].
    keyword_partial: BTreeMap<String, BTreeSet<String>>,
}

impl AliasBases {
    /// No base is read: the answer at a position that admits no read.
    pub(crate) const EMPTY: Self = Self {
        tags: BTreeMap::new(),
        partial: BTreeMap::new(),
        keyword_partial: BTreeMap::new(),
    };

    /// Read the alias-spelled bases of one function: `parameters` is the token
    /// slice between the definition's parentheses, `body` the slice between its
    /// braces (as [`FunctionTypes::read`] takes them).
    pub(crate) fn read(
        model: &TypedAccessModel,
        types: &FunctionTypes,
        unit: &[&str],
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
        let candidates = candidates
            .into_iter()
            .filter_map(|(name, alias)| alias.map(|alias| (name, alias)))
            // A name any parenthesised formal group mentions (a
            // function-pointer formal, which the unique count does not read)
            // is never read.
            .filter(|(name, _)| {
                !groups.iter().any(|group| {
                    group.iter().any(|text| matches!(*text, "(" | ")")) && group.contains(name)
                })
            })
            .collect::<Vec<_>>();
        // (2) The aliases whose struct the shared reader did not read
        // completely, read once from the unit's own tokens.
        let unread = candidates
            .iter()
            .filter(|(_, alias)| model.struct_alias_tag(alias).is_none())
            .map(|(_, alias)| *alias)
            .collect::<BTreeSet<_>>();
        let partial_records = PartialRecords::read(unit, &unread);
        let mut tags = BTreeMap::new();
        let mut partial = BTreeMap::new();
        for (name, alias) in candidates {
            let (tag, members) = match model.struct_alias_tag(alias) {
                Some(tag) => (Some(tag), None),
                None => match partial_records.get(alias) {
                    Some((tag, members)) => (Some(tag.as_str()), Some(members)),
                    None => (None, None),
                },
            };
            let facts = AliasBaseFacts {
                alias_agrees: tag.is_some(),
                record_complete: tag.is_some(),
                exact_spelling: true,
                unique: unique.contains(name),
                shared_opaque: match (types.declared_type(name), tag) {
                    (Some(DeclaredType::Opaque), _) => true,
                    (Some(DeclaredType::RecordPointer(declared_tag)), Some(t)) => declared_tag == t,
                    _ => false,
                },
                // Decided per actual in [`Self::tag_for_member`].
                pointer_member: true,
            };
            if let Some(tag) = tag
                && admits(facts)
            {
                tags.insert(name.to_owned(), tag.to_owned());
                if let Some(members) = members {
                    partial.insert(name.to_owned(), members.clone());
                }
            }
        }
        // Card CG10-W44-NESTED-RECORD-KEYWORD-BASE: keyword-spelled
        // `struct TAG *` bases whose struct body the shared record reader did
        // not read completely (e.g., due to a nested member definition),
        // sharing rule 61a (2)'s `unique_struct_body` and
        // `top_level_pointer_members`.
        let mut keyword_partial = BTreeMap::new();
        for (_name, tag) in types.record_pointer_names() {
            if model.record_definition_is_complete(tag) || keyword_partial.contains_key(tag) {
                continue;
            }
            if let Some(record_body) = unique_struct_body(unit, tag) {
                keyword_partial.insert(tag.to_owned(), top_level_pointer_members(record_body));
            }
        }
        Self {
            tags,
            partial,
            keyword_partial,
        }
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
        let member = match self.partial.get(base) {
            Some(members) => members.contains(field),
            None => pointer_member(tag, field),
        };
        member.then_some(tag.as_str())
    }

    /// Card **CG10-W44-NESTED-RECORD-KEYWORD-BASE**: whether `field` is a
    /// top-level pointer member of `tag` for a keyword-spelled `struct TAG *`
    /// base whose body the shared record reader did not read completely.
    ///
    /// Always `false` for [`Self::EMPTY`] (a non-admitting position or hook
    /// H-U's uncast lowering) and for any `tag` the shared record reader read
    /// completely.
    pub(crate) fn keyword_pointer_member(
        &self,
        model: &TypedAccessModel,
        tag: &str,
        field: &str,
    ) -> bool {
        let partial = self.keyword_partial.get(tag);
        let facts = KeywordPartialFacts {
            shared_record_pointer: true,
            shared_body_incomplete: !model.record_definition_is_complete(tag),
            unique_struct_definition: partial.is_some(),
            top_level_pointer_member: partial.is_some_and(|members| members.contains(field)),
            position_admits: true,
        };
        admits_keyword_partial(facts)
    }
}

/// Card FQ-12, rule 61a (2): the structs of aliases the shared record reader
/// did not read completely (librdkafka's writer holds a nested
/// `struct { … } msetw_firstmsg;`, which refuses its whole body there), read
/// from the unit's tokens for one question only: which members are pointers.
/// Per alias: the struct tag and its top-level pointer members.
struct PartialRecords {
    records: BTreeMap<String, (String, BTreeSet<String>)>,
}

impl PartialRecords {
    fn read(unit: &[&str], aliases: &BTreeSet<&str>) -> Self {
        let mut records = BTreeMap::new();
        if aliases.is_empty() {
            return Self { records };
        }
        // Every `typedef` statement at file scope that declares an alias of
        // interest; each must be exactly `typedef struct TAG A ;` or
        // `typedef struct TAG { … } A ;`, all naming one `TAG`.
        let mut heads: BTreeMap<&str, Option<&str>> = BTreeMap::new();
        let mut depth = 0usize;
        let mut index = 0usize;
        while index < unit.len() {
            match unit[index] {
                "{" => depth += 1,
                "}" => depth = depth.saturating_sub(1),
                "typedef" if depth == 0 => {
                    let Some(end) = statement_end(unit, index) else {
                        return Self { records };
                    };
                    let statement = &unit[index..end];
                    for declared in declared_names(statement) {
                        if aliases.contains(declared) {
                            let head = exact_struct_head(statement, declared);
                            heads
                                .entry(declared)
                                .and_modify(|existing| {
                                    if *existing != head {
                                        *existing = None;
                                    }
                                })
                                .or_insert(head);
                        }
                    }
                    index = end;
                    continue;
                }
                _ => {}
            }
            index += 1;
        }
        for (alias, head) in heads {
            let Some(tag) = head else {
                continue;
            };
            if let Some(body) = unique_struct_body(unit, tag) {
                records.insert(
                    alias.to_owned(),
                    (tag.to_owned(), top_level_pointer_members(body)),
                );
            }
        }
        Self { records }
    }

    fn get(&self, alias: &str) -> Option<&(String, BTreeSet<String>)> {
        self.records.get(alias)
    }
}

/// The index of the `;` that ends the statement starting at `start`, at brace
/// and parenthesis depth zero.
fn statement_end(texts: &[&str], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, text) in texts.iter().enumerate().skip(start) {
        match *text {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth = depth.checked_sub(1)?,
            ";" if depth == 0 => return Some(offset),
            _ => {}
        }
    }
    None
}

/// Every name a `typedef` statement declares: the last name of each
/// top-level, comma-separated declarator after the braces of a definition.
fn declared_names<'a>(statement: &[&'a str]) -> Vec<&'a str> {
    let mut names = Vec::new();
    let mut depth = 0usize;
    let mut last: Option<&str> = None;
    for text in statement {
        match *text {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                names.extend(last.take());
            }
            name if depth == 0 && is_name(name) => last = Some(name),
            _ => {}
        }
    }
    names.extend(last);
    names
}

/// `TAG` when the statement is exactly `typedef struct TAG A` or
/// `typedef struct TAG { … } A` (without its `;`).
fn exact_struct_head<'a>(statement: &[&'a str], alias: &str) -> Option<&'a str> {
    match statement {
        ["typedef", "struct", tag, name] if is_name(tag) && *name == alias => Some(tag),
        ["typedef", "struct", tag, "{", .., "}", name] if is_name(tag) && *name == alias => {
            // The braces must close exactly before the alias.
            let close = matching_brace(statement, 3)?;
            (close + 2 == statement.len()).then_some(*tag)
        }
        _ => None,
    }
}

fn matching_brace(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "{" => depth += 1,
            "}" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// The body of the one definition `struct TAG { … }` in the unit; `None` when
/// there is none, more than one, or a `union TAG` definition.
fn unique_struct_body<'a, 'b>(unit: &'b [&'a str], tag: &str) -> Option<&'b [&'a str]> {
    let mut found = None;
    for index in 0..unit.len().saturating_sub(2) {
        if unit[index + 1] != tag || unit[index + 2] != "{" {
            continue;
        }
        match unit[index] {
            "union" => return None,
            "struct" => {
                if found.is_some() {
                    return None;
                }
                let close = matching_brace(unit, index + 2)?;
                found = Some(&unit[index + 3..close]);
            }
            _ => {}
        }
    }
    found
}

/// The members of a struct body declared at its top level exactly
/// `T * F ;` or `struct T * F ;` (one `*`, no qualifier, array, parenthesis or
/// width) whose name `F` is spelled exactly once in the whole body, so no
/// nested or anonymous member can also answer to `F`.
fn top_level_pointer_members(body: &[&str]) -> BTreeSet<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for text in body {
        *counts.entry(text).or_default() += 1;
    }
    let mut members = BTreeSet::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, text) in body.iter().enumerate() {
        match *text {
            "{" => depth += 1,
            "}" => {
                depth = depth.saturating_sub(1);
            }
            ";" if depth == 0 => {
                let member = &body[start..index];
                start = index + 1;
                let field = match member {
                    [name, "*", field] if is_name(name) => *field,
                    ["struct", tag, "*", field] if is_name(tag) => *field,
                    _ => continue,
                };
                if is_name(field) && counts.get(field) == Some(&1) {
                    members.insert(field.to_owned());
                }
            }
            _ => {}
        }
    }
    members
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
        AliasBases::read(&model, &types, &unit_texts, &parameter_texts, &body_texts).tags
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
        let bases = AliasBases::read(&model, &types, &unit_texts, &parameters, &[]);
        let pointer = |tag: &str, field: &str| {
            model.borrowable_field(tag, field) && !model.scalar_field(tag, field)
        };
        assert_eq!(bases.tag_for_member("w", "w_rkb", pointer), Some("w_s"));
        assert_eq!(bases.tag_for_member("w", "w_level", pointer), None);
        assert_eq!(bases.tag_for_member("w", "missing", pointer), None);
        assert_eq!(bases.tag_for_member("x", "w_rkb", pointer), None);
    }

    /// Rule 61a (2): librdkafka's writer holds a nested member definition, so
    /// the shared reader reads none of its members; its top-level pointer
    /// members are read from the unit's tokens.
    const NESTED: &str = "typedef struct b_s b_t ; \
        typedef struct w_s { b_t * w_rkb ; int w_level ; \
        struct { int of ; b_t * inner ; } w_first ; struct { b_t * hidden ; } ; \
        b_t * twice ; struct { b_t * twice ; } w_other ; \
        const b_t * qualified ; b_t * * deep ; } w_t ;";

    fn nested_bases(unit: &str, parameters: &[&str]) -> AliasBases {
        let unit_texts: Vec<&str> = unit.split_ascii_whitespace().collect();
        let model = TypedAccessModel::read(&unit_texts);
        let types = FunctionTypes::read(&model, parameters, &[], &BTreeSet::new());
        AliasBases::read(&model, &types, &unit_texts, parameters, &[])
    }

    #[test]
    fn a_partly_read_struct_answers_its_top_level_pointer_members_only() {
        let unit_texts: Vec<&str> = NESTED.split_ascii_whitespace().collect();
        let model = TypedAccessModel::read(&unit_texts);
        assert_eq!(
            model.struct_alias_tag("w_t"),
            None,
            "the shared reader refuses it"
        );
        let bases = nested_bases(NESTED, &["w_t", "*", "w"]);
        let never = |_: &str, _: &str| false;
        assert_eq!(bases.tag_for_member("w", "w_rkb", never), Some("w_s"));
        // A scalar, a nested or anonymous member, a name spelled twice, a
        // qualified or two-star member: none is read.
        for field in [
            "w_level",
            "inner",
            "hidden",
            "twice",
            "qualified",
            "deep",
            "w_first",
        ] {
            assert_eq!(bases.tag_for_member("w", field, never), None, "{field}");
        }
    }

    #[test]
    fn a_partly_read_struct_needs_one_agreeing_struct_definition() {
        // Two definitions, a union of the tag, a disagreeing alias.
        let twice = "typedef struct w_s { char * p ; struct { int a ; } n ; } w_t ; \
            struct w_s { char * p ; } ;";
        assert!(nested_bases(twice, &["w_t", "*", "w"]).tags.is_empty());
        let union = "typedef struct w_s w_t ; union w_s { char * p ; struct { int a ; } n ; } ;";
        assert!(nested_bases(union, &["w_t", "*", "w"]).tags.is_empty());
        let disagree = "typedef struct w_s { b_t * p ; struct { int a ; } n ; } w_t ; \
            typedef struct v_s w_t ;";
        assert!(nested_bases(disagree, &["w_t", "*", "w"]).tags.is_empty());
        // A second declarator of the same typedef statement.
        let pointer = "typedef struct w_s { b_t * p ; struct { int a ; } n ; } w_t , * w_p ;";
        let bases = nested_bases(pointer, &["w_t", "*", "w"]);
        assert!(bases.tags.is_empty(), "{:?}", bases.tags);
    }

    #[test]
    fn a_keyword_base_of_a_nested_struct_reads_top_level_pointer_members_only() {
        let unit_texts: Vec<&str> = NESTED.split_ascii_whitespace().collect();
        let model = TypedAccessModel::read(&unit_texts);
        assert!(!model.record_definition_is_complete("w_s"));
        let bases = nested_bases(NESTED, &["struct", "w_s", "*", "w"]);
        assert!(bases.keyword_pointer_member(&model, "w_s", "w_rkb"));
        // Non-pointer, nested, anonymous, duplicate-name, qualified, and
        // multi-star members stay refused.
        for field in [
            "w_level",
            "inner",
            "hidden",
            "twice",
            "qualified",
            "deep",
            "w_first",
            "missing",
        ] {
            assert!(
                !bases.keyword_pointer_member(&model, "w_s", field),
                "{field}"
            );
        }
        // EMPTY (non-admitting position or hook H-U uncast lowering) refuses.
        assert!(!AliasBases::EMPTY.keyword_pointer_member(&model, "w_s", "w_rkb"));
    }

    #[test]
    fn a_keyword_base_refuses_complete_incomplete_duplicate_and_union_structs() {
        // Completely read struct: shared reader is sole authority; keyword_partial
        // never populates or overrides it.
        let writer_texts: Vec<&str> = WRITER.split_ascii_whitespace().collect();
        let writer_model = TypedAccessModel::read(&writer_texts);
        assert!(writer_model.record_definition_is_complete("w_s"));
        let writer_bases = nested_bases(WRITER, &["struct", "w_s", "*", "w"]);
        assert!(!writer_bases.keyword_pointer_member(&writer_model, "w_s", "w_rkb"));

        // Incomplete (forward-declared only) struct.
        let incomplete = "struct inc_s ;";
        let inc_texts: Vec<&str> = incomplete.split_ascii_whitespace().collect();
        let inc_model = TypedAccessModel::read(&inc_texts);
        let inc_bases = nested_bases(incomplete, &["struct", "inc_s", "*", "w"]);
        assert!(!inc_bases.keyword_pointer_member(&inc_model, "inc_s", "p"));

        // Duplicate struct definition.
        let dup = "struct w_s { char * p ; struct { int a ; } n ; } ; \
            struct w_s { char * p ; } ;";
        let dup_texts: Vec<&str> = dup.split_ascii_whitespace().collect();
        let dup_model = TypedAccessModel::read(&dup_texts);
        let dup_bases = nested_bases(dup, &["struct", "w_s", "*", "w"]);
        assert!(!dup_bases.keyword_pointer_member(&dup_model, "w_s", "p"));

        // Union of the same tag.
        let union = "union w_s { char * p ; struct { int a ; } n ; } ;";
        let union_texts: Vec<&str> = union.split_ascii_whitespace().collect();
        let union_model = TypedAccessModel::read(&union_texts);
        let union_bases = nested_bases(union, &["struct", "w_s", "*", "w"]);
        assert!(!union_bases.keyword_pointer_member(&union_model, "w_s", "p"));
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

    fn parse_keyword_partial(row: &crate::decision_vectors::VectorRow) -> KeywordPartialFacts {
        KeywordPartialFacts {
            shared_record_pointer: row.bool("shared_record_pointer"),
            shared_body_incomplete: row.bool("shared_body_incomplete"),
            unique_struct_definition: row.bool("unique_struct_definition"),
            top_level_pointer_member: row.bool("top_level_pointer_member"),
            position_admits: row.bool("position_admits"),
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
        let kw_rows = harness.assert_table(
            "admits_keyword_partial",
            |row| admits_keyword_partial(parse_keyword_partial(row)),
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(kw_rows.len(), 32);
        harness.finish();
    }
}
