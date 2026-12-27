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
//! Card **PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE** (gateway rules 10e
//! and 38c amended): the writes of a declared member a token run spells.
//!
//! The counted-user pass recognised a write of a declared counter `F` only by
//! the literal tokens `NAME -> F` beside its operator. `(t)->users = 5`, what
//! a macro with a parenthesised argument expands to, matched nothing, so the
//! write was skipped and the exit was published `Safe`. So were
//! `(t->users)++`, `(*t).users = 5`, `t[0].users++` and `h->task->users++`.
//!
//! [`member_write`] starts at the operator instead (`=`, a compound
//! assignment, `++`, `--`) and reads the place next to it. The place is a
//! write of `F` when its last member is `F`, whatever its base is, so no base
//! can hide one. The base is then either one name read through `->`
//! ([`MemberWrite::base`]), any number of parentheses around the name or the
//! place included (C11 6.5.1p5: a parenthesised expression is that
//! expression), or not resolved. The caller must treat an unresolved base as
//! an operation on an unknown object, never as no operation.
//!
//! **Limits.** A designator (`{ .users = 1 }`) initialises a new object and is
//! no write. A store of a whole record (`*t = s`) and a write through a
//! pointer to the member (`int *u = &t->users; *u = 5;`) name no member at
//! their place; they are other gates' to refuse.
//!
//! Lean: `QCore.DeclaredMemberWrite`; vectors
//! `tests/vectors/declared_member_write.vectors.json`.

/// One write of a declared member. Indices are into the fused token run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MemberWrite<'a> {
    /// The first token of the write, a prefix operator included.
    pub(crate) start: usize,
    /// One past the last token of the place and its operator.
    pub(crate) end: usize,
    pub(crate) member: &'a str,
    /// The name the member is read through, `None` when it is not one name.
    pub(crate) base: Option<&'a str>,
    /// `1` or `-1` for a step, `None` for any other assignment.
    pub(crate) step: Option<i32>,
}

/// The assignment operators as [`crate::container_publication`]'s `fuse`
/// spells them.
const ASSIGNMENTS: [&str; 11] = [
    "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=",
];

/// Keywords after which a parenthesis opens no argument list.
const NO_CALLEE: [&str; 9] = [
    "if", "while", "for", "switch", "return", "sizeof", "do", "else", "case",
];

/// Keywords whose parenthesised group is a statement's header.
const HEADERS: [&str; 4] = ["if", "while", "for", "switch"];

/// Words that open a cast's type name.
const TYPE_WORDS: [&str; 14] = [
    "struct", "union", "enum", "void", "char", "short", "int", "long", "float", "double", "signed",
    "unsigned", "const", "_Bool",
];

fn is_name(text: &str) -> bool {
    text.bytes()
        .next()
        .is_some_and(|first| first == b'_' || first.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
}

/// The bracket matching the closing one at `close`, scanning backwards.
fn opening(texts: &[&str], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for index in (0..=close).rev() {
        match texts[index] {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => {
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

/// The bracket matching the opening one at `open`.
fn closing(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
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

/// The one name `group` spells inside any number of parentheses.
fn sole_name<'a>(mut group: &[&'a str]) -> Option<&'a str> {
    loop {
        match group {
            [name] if is_name(name) => return Some(name),
            ["(", inner @ .., ")"] => group = inner,
            _ => return None,
        }
    }
}

/// Whether the group opening at `open` is an argument list.
fn is_argument_list(texts: &[&str], open: usize) -> bool {
    open.checked_sub(1)
        .is_some_and(|at| is_name(texts[at]) && !NO_CALLEE.contains(&texts[at]))
}

/// Whether the `)` at `close` ends a statement's header, `if (…)`.
fn ends_a_header(texts: &[&str], close: usize) -> bool {
    opening(texts, close)
        .and_then(|open| open.checked_sub(1))
        .is_some_and(|at| HEADERS.contains(&texts[at]))
}

/// Whether the `)` at `close` ends a cast to a type spelled with a keyword.
fn ends_a_cast(texts: &[&str], close: usize) -> bool {
    opening(texts, close).is_some_and(|open| TYPE_WORDS.contains(&texts[open + 1]))
}

/// Where the postfix expression ending before `end` starts, or `None` for a
/// designator (`{ .a.users = 1 }`, `{ [0].users = 1 }`), which has no object.
pub(crate) fn base_start(texts: &[&str], end: usize) -> Option<usize> {
    let opens_a_list = |at: usize| at == 0 || matches!(texts[at - 1], "{" | ",");
    let mut end = end;
    loop {
        if opens_a_list(end) {
            return None;
        }
        let last = end - 1;
        match texts[last] {
            "]" => end = opening(texts, last)?,
            ")" => {
                let open = opening(texts, last)?;
                if !is_argument_list(texts, open) {
                    return Some(open);
                }
                end = open;
            }
            _ => match last.checked_sub(1) {
                Some(access) if matches!(texts[access], "->" | ".") => end = access,
                _ => return Some(last),
            },
        }
    }
}

/// A place that ends in a declared member.
struct Place<'a> {
    start: usize,
    member: &'a str,
    base: Option<&'a str>,
}

/// The place ending before `end`, when its last member is declared.
fn place_before<'a>(
    texts: &[&'a str],
    end: usize,
    declared: &dyn Fn(&str) -> bool,
) -> Option<Place<'a>> {
    let last = end.checked_sub(1)?;
    if texts[last] == ")" {
        let open = opening(texts, last)?;
        if is_argument_list(texts, open) || ends_a_header(texts, last) {
            return None;
        }
        // A cast's or a parenthesised place's content ends as the place does.
        let place = place_before(&texts[..last], last, declared)?;
        return (place.start > open).then_some(Place {
            start: open,
            ..place
        });
    }
    let access = last.checked_sub(1)?;
    if !matches!(texts[access], "->" | ".") || !declared(texts[last]) {
        return None;
    }
    let start = base_start(texts, access)?;
    // After another group the parentheses may be that group's arguments:
    // `(f)(t)->users` calls `f`. A header and a cast are no callee.
    let called = texts[start] == "("
        && start.checked_sub(1).is_some_and(|at| match texts[at] {
            ")" => !ends_a_header(texts, at) && !ends_a_cast(texts, at),
            "]" => true,
            _ => false,
        });
    let base = (texts[access] == "->" && !called)
        .then(|| sole_name(&texts[start..access]))
        .flatten();
    Some(Place {
        start,
        member: texts[last],
        base,
    })
}

/// Where the unary expression starting at `start` ends.
fn operand_end(texts: &[&str], start: usize) -> Option<usize> {
    let mut at = start;
    while matches!(texts.get(at), Some(&("*" | "&"))) {
        at += 1;
    }
    let mut end = match *texts.get(at)? {
        "(" => closing(texts, at)? + 1,
        name if is_name(name) => at + 1,
        _ => return None,
    };
    loop {
        end = match texts.get(end) {
            Some(&("->" | ".")) if texts.get(end + 1).is_some_and(|text| is_name(text)) => end + 2,
            Some(&("[" | "(")) => closing(texts, end)? + 1,
            _ => return Some(end),
        };
    }
}

/// The write of a declared member whose operator stands at `operator`.
pub(crate) fn member_write<'a>(
    texts: &[&'a str],
    operator: usize,
    declared: &dyn Fn(&str) -> bool,
) -> Option<MemberWrite<'a>> {
    let text = *texts.get(operator)?;
    let step = match text {
        "++" => Some(1),
        "--" => Some(-1),
        _ if ASSIGNMENTS.contains(&text) => None,
        _ => return None,
    };
    if let Some(place) = place_before(texts, operator, declared) {
        return Some(MemberWrite {
            start: place.start,
            end: operator + 1,
            member: place.member,
            base: place.base,
            step,
        });
    }
    step?;
    let end = operand_end(texts, operator + 1)?;
    let place = place_before(&texts[..end], end, declared)?;
    (place.start > operator).then_some(MemberWrite {
        start: operator,
        end,
        member: place.member,
        base: place.base,
        step,
    })
}

/// The base and the declared member of each comparison of a declared member,
/// read through one name, with a literal zero: `P->F == 0`, `P->F <= 0`,
/// `0 == P->F`, `0 >= P->F`.
pub(crate) fn zero_comparisons<'a>(
    texts: &[&'a str],
    declared: &dyn Fn(&str) -> bool,
) -> Vec<(&'a str, &'a str)> {
    let mut found = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let place = if matches!(*text, "==" | "<=") && texts.get(index + 1) == Some(&"0") {
            place_before(texts, index, declared)
        } else if matches!(*text, "==" | ">=") && index > 0 && texts[index - 1] == "0" {
            operand_end(texts, index + 1)
                .and_then(|end| place_before(&texts[..end], end, declared))
                .filter(|place| place.start > index)
        } else {
            None
        };
        if let Some(place) = place
            && let Some(base) = place.base
        {
            found.push((base, place.member));
        }
    }
    found
}

/// How a pass that tracks one named object must apply a write
/// (`QCore.DeclaredMemberWrite.Reading`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    Added,
    Dropped,
    Undecided,
}

/// `QCore.DeclaredMemberWrite.reading`: only a step through one name is a
/// known change of that name's object.
pub(crate) fn reading(named: bool, step: Option<i32>) -> Reading {
    match (named, step) {
        (true, Some(1)) => Reading::Added,
        (true, Some(-1)) => Reading::Dropped,
        _ => Reading::Undecided,
    }
}

/// `QCore.DeclaredMemberWrite.unread`: a write of a protocol's guard or cell
/// is refused unless it is a whole statement for which rule 38c recorded a
/// step.
pub(crate) fn unread(declared: bool, statement: bool, step_recorded: bool) -> bool {
    declared && !(statement && step_recorded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(source: &str) -> Vec<&str> {
        source.split_whitespace().collect()
    }

    fn only<'a>(texts: &[&'a str]) -> Option<MemberWrite<'a>> {
        let found = (0..texts.len())
            .filter_map(|at| member_write(texts, at, &|field| field == "users"))
            .collect::<Vec<_>>();
        assert!(found.len() < 2, "{texts:?}: {found:?}");
        found.into_iter().next()
    }

    /// Each base of the Lean model, spelled before `users`.
    fn place(base: &str) -> &'static str {
        match base {
            "plain" => "t -> users",
            "groupedName" => "( t ) -> users",
            "twiceGroupedName" => "( ( t ) ) -> users",
            "groupedPlace" => "( t -> users )",
            "groupedBoth" => "( ( t ) -> users )",
            "cast" => "( ( struct x * ) t ) -> users",
            "dereferenced" => "( * pp ) -> users",
            "conditional" => "( c ? a : b ) -> users",
            "address" => "( & s ) -> users",
            "starDot" => "( * t ) . users",
            "element" => "t [ 0 ] . users",
            "object" => "t . users",
            "chain" => "h -> t -> users",
            "groupedChain" => "( h -> t ) -> users",
            "call" => "f ( t ) -> users",
            "groupedCallee" => "( f ) ( t ) -> users",
            other => panic!("unknown base `{other}`"),
        }
    }

    #[test]
    fn the_shared_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/declared_member_write.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "write",
            |row| {
                let place = place(row.str("base"));
                let spellings = match row.str("operator") {
                    "increment" => vec![format!("{place} ++"), format!("++ {place}")],
                    "decrement" => vec![format!("{place} --"), format!("-- {place}")],
                    "assignment" => ["= 5", "+= 1", "-= 1", "<<= 1"]
                        .iter()
                        .map(|rest| format!("{place} {rest}"))
                        .collect(),
                    other => panic!("unknown operator `{other}`"),
                };
                let mut found = spellings.iter().map(|spelled| {
                    let spelled = format!("; {spelled} ;");
                    let texts = words(&spelled);
                    let write = only(&texts).unwrap_or_else(|| panic!("no write in `{spelled}`"));
                    match reading(write.base == Some("t"), write.step) {
                        Reading::Added => "added",
                        Reading::Dropped => "dropped",
                        Reading::Undecided => "undecided",
                    }
                });
                let first = found.next().expect("a spelling");
                assert!(found.all(|reading| reading == first), "{spellings:?}");
                first.to_owned()
            },
            |row| row.expected_str().to_owned(),
        );
        harness.assert_table(
            "cell",
            |row| {
                unread(
                    row.bool("declared"),
                    row.bool("statement"),
                    row.bool("step_recorded"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.finish();
    }

    #[test]
    fn a_group_before_the_base_is_read() {
        for (source, base) in [
            ("if ( c ) ( t ) -> users ++ ;", Some("t")),
            ("( void ) ( t ) -> users ++ ;", Some("t")),
            ("( ty ) ( t ) -> users ++ ;", None),
            ("f ( a ) ( t ) -> users ++ ;", None),
            ("v [ 0 ] ( t ) -> users ++ ;", None),
            ("return ( t ) -> users ++ ;", Some("t")),
            ("if ( c ) ++ ( t ) -> users ;", Some("t")),
            ("while ( t -> other ) -- t -> users ;", Some("t")),
        ] {
            assert_eq!(only(&words(source)).unwrap().base, base, "{source}");
        }
    }

    #[test]
    fn what_writes_no_declared_member_is_not_read() {
        for source in [
            "t -> other ++ ;",
            "x = t -> users ;",
            "x = ( t ) -> users + 1 ;",
            "if ( t -> users ) ++ x ;",
            "if ( ( t ) -> users == 0 ) x = 1 ;",
            "f ( t -> users ) ;",
            "s = { . users = 1 } ;",
            "s = { . in . users = 1 } ;",
            "s = { x , [ 0 ] . users = 1 } ;",
            "users = 1 ;",
            "x [ t -> users ] = 1 ;",
            "++ x ; t -> users ;",
        ] {
            assert_eq!(only(&words(source)), None, "{source}");
        }
    }

    #[test]
    fn zero_comparisons_read_the_same_base() {
        for source in [
            "t -> users == 0",
            "( t ) -> users <= 0",
            "( ( t ) -> users ) == 0",
            "0 == ( t ) -> users",
            "0 >= ( ( t ) -> users ) && c",
        ] {
            let found = zero_comparisons(&words(source), &|field| field == "users");
            assert_eq!(found, [("t", "users")], "{source}");
        }
        for source in ["( * t ) . users == 0", "t -> users > 0", "t -> users == 1"] {
            let found = zero_comparisons(&words(source), &|field| field == "users");
            assert!(found.is_empty(), "{source}");
        }
    }
}
