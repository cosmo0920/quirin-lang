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

//! A declared body that is one scalar store (gateway rule 8, exemption of card
//! **DECLARED-BODY-UNREAD-BASE-KEEPS-CONTRACT**).
//!
//! That card withdraws a declaration whose body yields no summary and reads a
//! member through an unread base, because such a body may contradict it. One
//! shape cannot, whatever its base is:
//!
//! ```c
//! static inline void flb_sds_len_set(flb_sds_t s, size_t len)
//! { ((struct flb_sds *) (s - 16))->len = len; }
//! ```
//!
//! The whole body is one assignment to a member. It makes no call, so it
//! releases, acquires and registers nothing; the stored value is an integer
//! literal or an integer formal, so it keeps no pointer; it returns nothing. A
//! declaration that only says "borrowed, returns nothing" is then no weaker than
//! the body, as it is for the same store through a plain name, which that card
//! leaves in force.
//!
//! Everything here is an allow-list. A token, type, declaration or member it
//! does not know leaves the declaration withdrawn. Mirrors
//! `QCore.DeclaredBodyUnreadBase.isScalarStore`.

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};

use super::super::{Token, is_identifier};

/// How many typedefs a formal's type may go through.
const TYPEDEF_DEPTH: usize = 8;

/// Whether `function`'s body is one scalar member store and `declared` states
/// borrows and no result only, so the body cannot contradict it.
pub(super) fn keeps_a_borrowing_declaration(
    tokens: &[Token],
    function: &str,
    declared: &ResourceFunctionContract,
    contracts: &ResourceContracts,
) -> bool {
    if !states_borrows_only(declared)
        || contracts.relational_contract(function).is_some()
        || contracts.retaining().contains_key(function)
        || contracts.has_guarded_interface(function)
    {
        return false;
    }
    let Some((open, close)) = super::own_body_range(tokens, function) else {
        return false;
    };
    let body = texts(&tokens[open + 1..close]);
    let Some((member, value)) = member_store(&body) else {
        return false;
    };
    if is_tracked_member(member, contracts) {
        return false;
    }
    is_integer_literal(value)
        || (is_identifier(value) && is_integer_formal(tokens, open, function, value))
}

fn texts(tokens: &[Token]) -> Vec<&str> {
    tokens.iter().map(|token| token.text.as_str()).collect()
}

/// Every parameter `resource_borrowed`, no result, and no other clause but
/// `resource_user_neutral()`, which [`is_tracked_member`] answers for.
fn states_borrows_only(declared: &ResourceFunctionContract) -> bool {
    let mut custody = declared.clone();
    custody.counted_users.neutral = false;
    custody
        == ResourceFunctionContract::new(
            vec![ResourceParameterMode::Borrowed; declared.parameters.len()],
            ResourceReturnMode::None,
        )
}

/// `PLACE.member = VALUE;` or `PLACE->member = VALUE;` as a whole body: the
/// member and the one token of the value.
fn member_store<'a>(body: &[&'a str]) -> Option<(&'a str, &'a str)> {
    let [store @ .., value, ";"] = body else {
        return None;
    };
    let [place @ .., "="] = store else {
        return None;
    };
    let base = match place {
        [base @ .., "-", ">", member] | [base @ .., ".", member] if is_identifier(member) => base,
        _ => return None,
    };
    let member = place.last()?;
    (!base.is_empty() && is_effect_free(base)).then_some((*member, *value))
}

/// Whether evaluating `base` calls nothing and writes nothing.
fn is_effect_free(base: &[&str]) -> bool {
    base.iter().enumerate().all(|(at, text)| match *text {
        "(" => match at.checked_sub(1).map(|before| base[before]) {
            None => true,
            // `(struct TAG *) (...)` is a cast; any other `) (` may be a call.
            Some(")") => ends_with_a_record_cast(&base[..at]),
            Some("]") => false,
            Some(before) => !is_identifier(before),
        },
        "+" | "-" => base.get(at + 1) != Some(text),
        ")" | "[" | "]" | "*" | ">" | "." => true,
        text => is_identifier(text) || is_integer_literal(text),
    })
}

/// Whether `texts` ends with `(struct TAG *...)` or `(union TAG *...)`.
fn ends_with_a_record_cast(texts: &[&str]) -> bool {
    let [rest @ .., ")"] = texts else {
        return false;
    };
    let stars = rest.iter().rev().take_while(|text| **text == "*").count();
    stars > 0
        && matches!(
            &rest[..rest.len() - stars],
            [.., "(", "struct" | "union", tag] if is_identifier(tag)
        )
}

fn is_integer_literal(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Whether a contract tracks `member`: a counted user, or a member any selected
/// contract source names as `TAG.member`.
fn is_tracked_member(member: &str, contracts: &ResourceContracts) -> bool {
    contracts.functions().values().any(|contract| {
        let mut effects = contract.counted_users.effects.values();
        effects.any(|operation| operation.counter == member)
    }) || contracts
        .source_assumptions()
        .values()
        .flat_map(|source| source.lines())
        .map(|line| line.split("//").next().unwrap_or(line))
        .any(|line| names_member(line, member))
}

/// Whether contract text `line` holds `.member` as a whole word.
fn names_member(line: &str, member: &str) -> bool {
    line.match_indices(member).any(|(at, _)| {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        line[..at].trim_end().ends_with('.') && !line[at + member.len()..].starts_with(word)
    })
}

/// Whether `value` is a formal of the definition whose body opens at `open`,
/// declared with an integer type.
fn is_integer_formal(tokens: &[Token], open: usize, function: &str, value: &str) -> bool {
    let Some(name) = tokens[..open].iter().rposition(|t| t.text == function) else {
        return false;
    };
    let [first, formals @ .., last] = &texts(&tokens[name + 1..open])[..] else {
        return false;
    };
    // A nested parenthesis is a function-pointer or an attribute: not read.
    if *first != "(" || *last != ")" || formals.iter().any(|text| matches!(*text, "(" | ")")) {
        return false;
    }
    formals.split(|text| *text == ",").any(|formal| {
        matches!(formal, [ty @ .., name] if *name == value
            && is_integer_type(tokens, ty, TYPEDEF_DEPTH))
    })
}

/// Whether `ty` is a builtin integer type or a typedef of one that the unit
/// declares once.
fn is_integer_type(tokens: &[Token], ty: &[&str], depth: usize) -> bool {
    let builtin = |text: &&str| {
        matches!(
            *text,
            "char" | "short" | "int" | "long" | "signed" | "unsigned" | "__SIZE_TYPE__"
        )
    };
    if ty.iter().any(builtin) {
        return ty.iter().all(|text| builtin(text) || *text == "const");
    }
    let names: Vec<&&str> = ty.iter().filter(|text| **text != "const").collect();
    let ([name], Some(depth)) = (&names[..], depth.checked_sub(1)) else {
        return false;
    };
    let mut aliases = tokens
        .iter()
        .enumerate()
        .filter(|(_, token)| token.text == "typedef");
    let mut found = false;
    aliases.all(|(at, _)| {
        let Some(length) = tokens[at..].iter().position(|token| token.text == ";") else {
            return false;
        };
        let alias = texts(&tokens[at + 1..at + length]);
        if !alias.contains(name) {
            return true;
        }
        match &alias[..] {
            [target @ .., last] if last == *name && !target.contains(name) => {
                found = true;
                is_integer_type(tokens, target, depth)
            }
            // The name inside another alias (`typedef T U;`) declares no `T`.
            [.., last] => is_identifier(last) && last != *name,
            [] => false,
        }
    }) && found
}

#[cfg(test)]
mod tests {
    use super::{TYPEDEF_DEPTH, Token, is_integer_type, member_store};

    fn stream(text: &str) -> Vec<Token> {
        super::super::super::tokenize(text)
    }

    #[test]
    fn only_a_typedef_that_ends_in_an_integer_is_one() {
        let unit = stream(
            "typedef unsigned long size; typedef const size len; typedef void *ptr; \
             typedef ptr handle; typedef struct { int n; } record; typedef double real; \
             typedef int *cells, word; typedef int (*callback)(int);",
        );
        for name in ["size", "len"] {
            assert!(is_integer_type(&unit, &[name], TYPEDEF_DEPTH), "{name}");
        }
        for name in [
            "ptr", "handle", "record", "real", "cells", "callback", "n", "absent",
        ] {
            assert!(!is_integer_type(&unit, &[name], TYPEDEF_DEPTH), "{name}");
        }
        assert!(!is_integer_type(&unit, &["len"], 1));
        assert!(!is_integer_type(&unit, &["int", "*"], TYPEDEF_DEPTH));
    }

    #[test]
    fn a_store_is_read_only_as_the_whole_body() {
        let read = |text: &str| {
            let tokens = stream(text);
            let body = super::texts(&tokens);
            member_store(&body).map(|(member, value)| (member.to_owned(), value.to_owned()))
        };
        let store = Some(("n".to_owned(), "v".to_owned()));
        for text in [
            "p->n = v;",
            "(*p).n = v;",
            "((struct s *) p)->n = v;",
            "((union s **) (p - 1))[0]->n = v;",
        ] {
            assert_eq!(read(text), store, "{text}");
        }
        for text in [
            "n = v;",
            "f(p)->n = v;",
            "(*f)(p)->n = v;",
            "((t) (p))->n = v;",
            "t[0](p)->n = v;",
            "p++->n = v;",
            "p->n == v;",
            "p->n = -v;",
            "p->n = v; p->n = v;",
            "(q = p)->n = v;",
            "(q ? p : r)->n = v;",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
