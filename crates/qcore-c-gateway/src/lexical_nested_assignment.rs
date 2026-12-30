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

//! Card **W47-LEXICAL-CLOSURE-NESTED-ASSIGNMENT** (gateway rule 10o): every
//! simple assignment of a body token run, wherever it stands.
//!
//! The lexical custody closure ([`crate::borrowed_actual::untracked_bases`])
//! read one assignment per statement: the first top-level `=` of a run
//! delimited by `;`, `{` and `}`. An assignment nested in a condition
//! (`if (!(p = f()))`, `while ((p = next(q)))`), in a `for` clause
//! (`for (p = f(); …)`, whose run starts at `for`), in a comma or `?:` operand,
//! a later declarator (`T *a = f(), *b = a;`), a parenthesised destination
//! (`(p) = f()`, the spelling of a macro-expanded assignment) and the value of
//! a brace initialiser (`struct s v = { f() };`, split off by the `{`) were
//! never read, so their destinations were called never bound although the
//! body binds them.
//!
//! [`assignments`] enumerates them all. It is a **superset** reader: the
//! caller keeps its own reading unchanged and adds these, so a name the old
//! reading bound stays bound (monotone, `QCore.LexicalClosureNestedAssignment`).
//!
//! * **Operator.** A `=` token neither preceded by `=`, `!`, `<`, `>` or an
//!   arithmetic/bitwise operator (a comparison or a compound assignment, whose
//!   destination the closures already seed) nor followed by `=`.
//! * **Destination.** The name immediately before the `=`, unless it is a
//!   member (`.` or `->` before it: a sub-object store, which binds no
//!   variable); or a parenthesised group before the `=` whose content, with
//!   every enclosing pair stripped, is one name. Anything else (`a[i] =`,
//!   `*p =`'s `p` is the name before the `=` and is read) names no destination.
//! * **Value.** The tokens after the `=` up to the first `)` or `]` that closes
//!   a group opened before it, or the first `;`, `{` or `}` outside every group
//!   it opened: exactly the statement run the old reader read for the first
//!   top-level `=`, and the rest of the enclosing group for a nested one. A
//!   `,` does not end it: a later operand only makes the value more opaque, as
//!   in the old reading. The one exception is a brace initialiser: a `{`
//!   directly after the `=` is read through its matching `}`. A statement
//!   expression value (`p = ({ … })`) is therefore read as its opening `(`
//!   only, as before (rule 5l's `container_of` reading); its inner statements
//!   are runs of their own and are read.
//!
//! Every function here is a pure reader of the analyzer's own token texts, so
//! W4 derivation, W4 validation and certificate rederivation repeat it from
//! the certificate's own content.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::typed_field_access::is_name;

/// Heads that make a following `=` a comparison or a compound assignment.
const COMPOUND_HEADS: &[&str] = &["=", "!", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^"];

/// One simple assignment of a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Assignment<'a> {
    /// The destination name.
    pub(crate) destination: &'a str,
    /// The value's token range in the body.
    pub(crate) value: Range<usize>,
    /// Whether the destination was spelled in parentheses (`(p) = …`).
    pub(crate) parenthesised: bool,
    /// The index of the `=` token in the body.
    pub(crate) operator: usize,
}

/// Whether the `=` at `index` is a simple assignment operator.
fn simple_operator(body: &[&str], index: usize) -> bool {
    body[index] == "="
        && body.get(index + 1) != Some(&"=")
        && index
            .checked_sub(1)
            .is_some_and(|at| !COMPOUND_HEADS.contains(&body[at]))
}

/// The index of the `(` that the `)` at `close` closes, scanning backwards.
fn opening_of(body: &[&str], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for index in (0..=close).rev() {
        match body[index] {
            ")" => depth += 1,
            "(" => {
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

/// The one name a parenthesised group spells, with every enclosing pair
/// stripped: `( p )`, `( ( p ) )`.
fn sole_name<'a>(mut group: &[&'a str]) -> Option<&'a str> {
    loop {
        match group {
            [name] if is_name(name) => return Some(name),
            ["(", inner @ .., ")"] => group = inner,
            _ => return None,
        }
    }
}

/// The destination of the simple `=` at `equal`, and whether it was
/// parenthesised.
fn destination<'a>(body: &[&'a str], equal: usize) -> Option<(&'a str, bool)> {
    let before = equal.checked_sub(1)?;
    let text = body[before];
    if is_name(text) {
        let member = before.checked_sub(1).is_some_and(|at| {
            body[at] == "." || (body[at] == ">" && at > 0 && body[at - 1] == "-")
        });
        return (!member).then_some((text, false));
    }
    if text == ")" {
        let open = opening_of(body, before)?;
        return sole_name(&body[open..=before]).map(|name| (name, true));
    }
    // An array declarator's brace initialiser, `T name [ N ] = { … }`: a
    // store `a [ i ] = v` never has a brace value.
    if text == "]" && body.get(equal + 1) == Some(&"{") {
        let mut depth = 0usize;
        for index in (0..=before).rev() {
            match body[index] {
                "]" => depth += 1,
                "[" => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        let name = *body.get(index.checked_sub(1)?)?;
                        if name == "]" {
                            // Another dimension: `name [ M ] [ N ] = { … }`.
                            continue;
                        }
                        return (is_name(name)).then_some((name, false));
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// The end (exclusive) of the value that starts at `start`.
fn value_end(body: &[&str], start: usize) -> usize {
    if body.get(start) == Some(&"{") {
        // A brace initialiser, through its matching `}`.
        let mut depth = 0usize;
        for (index, text) in body.iter().enumerate().skip(start) {
            match *text {
                "{" => depth += 1,
                "}" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return index + 1;
                    }
                }
                _ => {}
            }
        }
        return body.len();
    }
    let mut depth = 0usize;
    for (index, text) in body.iter().enumerate().skip(start) {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                if depth == 0 {
                    return index;
                }
                depth -= 1;
            }
            ";" | "{" | "}" if depth == 0 => return index,
            // A `{` or `}` inside a group is a statement expression's brace:
            // the value ends there, as the statement run did.
            "{" | "}" => return index,
            _ => {}
        }
    }
    body.len()
}

/// Every simple assignment of `body` whose destination is a variable name.
pub(crate) fn assignments<'a>(body: &[&'a str]) -> Vec<Assignment<'a>> {
    let mut out = Vec::new();
    for equal in 0..body.len() {
        if !simple_operator(body, equal) {
            continue;
        }
        let Some((destination, parenthesised)) = destination(body, equal) else {
            continue;
        };
        out.push(Assignment {
            destination,
            value: equal + 1..value_end(body, equal + 1),
            parenthesised,
            operator: equal,
        });
    }
    out
}

/// Whether `++` or `--` stands right before the operand at `start`.
fn stepped_before(body: &[&str], start: usize) -> bool {
    start >= 2 && matches!((body[start - 2], body[start - 1]), ("+", "+") | ("-", "-"))
}

/// Whether `text` begins an operand expression (identifier, literal, or `(`),
/// so a preceding `+ +` or `- -` is a binary operator followed by a unary sign
/// (`(p) - -1`, `(p) + +q`) rather than a postfix `++` or `--`.
fn starts_operand(text: &str) -> bool {
    text == "("
        || text
            .starts_with(|c: char| c == '_' || c == '"' || c == '\'' || c.is_ascii_alphanumeric())
}

/// Whether `++`, `--` or a compound assignment stands right after the operand
/// that ends at `end`.
///
/// Card GROUP-WRITE-READER-OVER-REFUSALS: `COMPOUND_HEADS[4..]` excludes `>`
/// (so `(p) >= 1` is not a compound assignment) and `+ +`/`- -` followed by an
/// operand (`(p) - -1`) is binary + unary, not a postfix step.
fn stepped_or_compounded_after(body: &[&str], end: usize) -> bool {
    let next = body.get(end + 1).copied();
    let after = body.get(end + 2).copied();
    (matches!(
        (next, after),
        (Some("+"), Some("+")) | (Some("-"), Some("-"))
    ) && !body.get(end + 3).is_some_and(|text| starts_operand(text)))
        || (next.is_some_and(|text| COMPOUND_HEADS[4..].contains(&text)) && after == Some("="))
        || (matches!(
            (next, after),
            (Some("<"), Some("<")) | (Some(">"), Some(">"))
        ) && body.get(end + 3) == Some(&"="))
}

/// Card FQ75-OTHER-ADJACENCY-WRITE-READERS: whether the group starting at
/// `open`, followed by a step or a compound assignment, is that operator's
/// operand although a `)` stands before it (a controlling expression's or a
/// cast's: `if (c) (p)++;`, `(void) (p)++;`).
fn statement_operand(body: &[&str], open: usize) -> bool {
    open.checked_sub(1).map(|at| body[at]) == Some(")")
}

/// Whether the group at `open` is a controlling expression or `sizeof`'s
/// operand: what follows it is no operator of the group (`if (p) ++q;`).
fn controlling_group(body: &[&str], open: usize) -> bool {
    open.checked_sub(1)
        .is_some_and(|at| matches!(body[at], "if" | "while" | "switch" | "for" | "sizeof"))
}

/// The names a parenthesised operand writes or addresses whole: `& ( p )`,
/// `++ ( p )`, `( p ) ++`, `( p ) op= …`. The unparenthesised forms are the
/// callers' own seeds; `( p ) = …` is an [`Assignment`].
pub(crate) fn parenthesised_writes(body: &[&str]) -> BTreeSet<String> {
    parenthesised_writes_reading(body, false)
}

/// [`parenthesised_writes`], and with `member_operands` (card
/// K1-CALL-ACTUAL-ACCESS, rule 75: the never-bound closure's reading only) a
/// group after a unary `&` that is the base of an arrow member, `& ( p ) -> f`,
/// is not an address of `p`
/// ([`crate::parenthesised_member_operand::member_operand`]).
pub(crate) fn parenthesised_writes_reading(
    body: &[&str],
    member_operands: bool,
) -> BTreeSet<String> {
    group_writes(body, member_operands)
}

/// The group reader. Card GROUP-WRITE-READER-OVER-REFUSALS narrows it so a
/// [`controlling_group`] (`if (p) ++q;`), `(p) >= 1`, and `(p) - -1` are not
/// misread as writes of `p`, while genuine writes remain caught.
fn group_writes(body: &[&str], member_operands: bool) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for close in 0..body.len() {
        if body[close] != ")" {
            continue;
        }
        let Some(open) = opening_of(body, close) else {
            continue;
        };
        let Some(name) = sole_name(&body[open..=close]) else {
            continue;
        };
        let previous = open.checked_sub(1).map(|at| body[at]);
        // A group right after a name or a `)` is an argument list or a
        // callee's, not an operand: `f (p)` does not address `p`.
        let applied = previous.is_some_and(|text| is_name(text) || text == ")" || text == "]");
        // Card CG10-READER-GAPS (rule 71): `X && (p)` is a logical AND, not
        // the address of `p`.
        let address = previous == Some("&")
            && !applied
            && !crate::logical_and_operand::logical_and_before(body, open - 1)
            // Rule 75 (K1-CALL-ACTUAL-ACCESS): `& ( p ) -> f` addresses the
            // member, as the plain reader reads `& p -> f`.
            && !(member_operands
                && crate::parenthesised_member_operand::member_operand(body, close));
        let written = stepped_before(body, open)
            || (stepped_or_compounded_after(body, close)
                && !controlling_group(body, open)
                && (!applied || statement_operand(body, open)));
        if address || written {
            out.insert(name.to_owned());
        }
    }
    out
}

/// Every name the body assigns or writes through any of the forms above:
/// each [`Assignment`] destination and each [`parenthesised_writes`] name.
pub(crate) fn written_names(body: &[&str]) -> BTreeSet<String> {
    let mut out = parenthesised_writes(body);
    out.extend(
        assignments(body)
            .into_iter()
            .map(|assignment| assignment.destination.to_owned()),
    );
    out
}

/// Card FQ-75 (W47-PARENTHESISED-WRITE-READERS, rule 10o amended): the names
/// the body writes through a parenthesised spelling only a group reader
/// sees: every [`parenthesised_writes`] name and every parenthesised
/// [`Assignment`] destination (`( p ) = …`, the macro-expanded spelling of
/// `TAILQ_FOREACH`'s `(var) = …`). The token-adjacency write readers
/// (`name =`, `name op=`, `name ++`, `& name`) take these as writes too, a
/// monotone refusal: a reader that admits a name only when it finds no write
/// of it admits nothing more.
pub(crate) fn parenthesised_names(body: &[&str]) -> BTreeSet<String> {
    with_parenthesised_destinations(parenthesised_writes(body), body)
}

/// Card FQ75-OTHER-ADJACENCY-WRITE-READERS / GROUP-WRITE-READER-OVER-REFUSALS:
/// alias of [`parenthesised_names`], which now excludes controlling groups
/// (`if (p) ++q;`), `(p) >= 1`, and `(p) - -1` for all callers.
pub(crate) fn written_in_parentheses(body: &[&str]) -> BTreeSet<String> {
    parenthesised_names(body)
}

fn with_parenthesised_destinations(mut out: BTreeSet<String>, body: &[&str]) -> BTreeSet<String> {
    out.extend(
        assignments(body)
            .into_iter()
            .filter(|assignment| assignment.parenthesised)
            .map(|assignment| assignment.destination.to_owned()),
    );
    out
}

/// Card FQ75-OTHER-ADJACENCY-WRITE-READERS: the stream with every fused
/// punctuator (`->`, `+=`, `<<=`) split into the lexer's one token per
/// character, which the readers of this module expect. Literals keep their
/// token.
pub(crate) fn unfused<'a>(body: &[&'a str]) -> Vec<&'a str> {
    unfused_with_offsets(body).0
}

/// Like [`unfused`], also returning the starting index in the unfused stream
/// for each token of `body`.
pub(crate) fn unfused_with_offsets<'a>(body: &[&'a str]) -> (Vec<&'a str>, Vec<usize>) {
    let mut out = Vec::with_capacity(body.len());
    let mut offsets = Vec::with_capacity(body.len());
    for text in body {
        offsets.push(out.len());
        if text.len() > 1 && text.chars().all(|c| "+-*/%&|^<>=!".contains(c)) {
            out.extend((0..text.len()).map(|at| &text[at..=at]));
        } else {
            out.push(*text);
        }
    }
    (out, offsets)
}

/// The first token of the postfix expression whose last member name stands at
/// `member`: `b` of `b . a [ i ] - > f`, the `(` of `( b ) - > f`.
pub(crate) fn postfix_start(body: &[&str], member: usize) -> usize {
    let mut start = member;
    loop {
        let Some(mut at) = start.checked_sub(1) else {
            return start;
        };
        if body[at] == ">" && at > 0 && body[at - 1] == "-" {
            at -= 1;
        } else if body[at] != "." {
            return start;
        }
        let Some(mut base) = at.checked_sub(1) else {
            return start;
        };
        // The groups a base ends in: indices, an argument list, or the base's
        // own parentheses.
        while matches!(body[base], ")" | "]") {
            let Some(open) = matching_open(body, base) else {
                return start;
            };
            match open.checked_sub(1) {
                Some(before) if is_name(body[before]) || matches!(body[before], ")" | "]") => {
                    base = before;
                }
                _ => return open,
            }
        }
        start = base;
        if !is_name(body[base]) {
            return start;
        }
    }
}

/// The opening bracket of the `)` or `]` at `close`.
fn matching_open(body: &[&str], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for index in (0..=close).rev() {
        match body[index] {
            ")" | "]" => depth += 1,
            "(" | "[" => {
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

/// Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: whether the expression
/// spanning `start..=end` is written in a spelling around it: `++ expr`,
/// `( expr ) = …`, `( expr ) op= …`, `( expr ) ++`, `++ ( expr )`.
pub(crate) fn expr_written_around(body: &[&str], mut start: usize, mut end: usize) -> bool {
    if stepped_before(body, start) {
        return true;
    }
    while start > 0 && body[start - 1] == "(" && body.get(end + 1) == Some(&")") {
        start -= 1;
        end += 1;
        let applied = start
            .checked_sub(1)
            .is_some_and(|at| is_name(body[at]) || matches!(body[at], ")" | "]"));
        let assigned = body.get(end + 1) == Some(&"=") && body.get(end + 2) != Some(&"=");
        if assigned
            || stepped_before(body, start)
            || (stepped_or_compounded_after(body, end)
                && !controlling_group(body, start)
                && (!applied || statement_operand(body, start)))
        {
            return true;
        }
    }
    false
}

/// Card FQ75-OTHER-ADJACENCY-WRITE-READERS: whether the member named at
/// `member` is written in a spelling the token after the name does not show:
/// `( b - > f ) = …`, `( b - > f ) op= …`, `( b - > f ) ++`, `++ b - > f`,
/// `++ ( b - > f )`.
pub(crate) fn member_written_around(body: &[&str], member: usize) -> bool {
    expr_written_around(body, postfix_start(body, member), member)
}

/// The index of the first `=` token of every `;{}` run: the one assignment a
/// statement reader that takes the run's first `=` saw (the protected-formal
/// alias closure of [`crate::legacy_c`]).
pub(crate) fn first_equals_of_runs(body: &[&str]) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let mut seen = false;
    for (index, text) in body.iter().enumerate() {
        match *text {
            ";" | "{" | "}" => seen = false,
            "=" if !seen => {
                seen = true;
                out.insert(index);
            }
            _ => {}
        }
    }
    out
}

/// Card 10o's census (parity only): how many assignments of a body the old
/// statement reader did not read, and how many sub-object stores stand
/// nested, which no destination reader here names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NestedCensus {
    /// Assignments the old reader did not read: not the first top-level `=`
    /// of their run, or a parenthesised destination.
    pub(crate) unread_by_statement: usize,
    /// Of those, the parenthesised destinations.
    pub(crate) parenthesised: BTreeSet<String>,
    /// Member stores (`x.f =`, `x->f =`) not first in their run.
    pub(crate) nested_member_stores: usize,
}

/// The census over one body.
pub(crate) fn census(body: &[&str]) -> NestedCensus {
    let mut first = BTreeSet::new();
    let mut start = 0usize;
    for (index, text) in body.iter().enumerate() {
        if matches!(*text, ";" | "{" | "}") {
            if let Some(equal) = first_top_level(&body[start..index]) {
                first.insert(start + equal);
            }
            start = index + 1;
        }
    }
    if let Some(equal) = first_top_level(&body[start..]) {
        first.insert(start + equal);
    }
    let mut census = NestedCensus::default();
    for equal in 0..body.len() {
        if !simple_operator(body, equal) {
            continue;
        }
        let first = first.contains(&equal);
        match destination(body, equal) {
            // The old reader named the first top-level destination only when
            // it was a bare name.
            Some((_, false)) if first => {}
            Some((name, parenthesised)) => {
                census.unread_by_statement += 1;
                if parenthesised {
                    census.parenthesised.insert(name.to_owned());
                }
            }
            None if !first
                && equal
                    .checked_sub(2)
                    .is_some_and(|at| body[at] == "." || body[at] == ">") =>
            {
                census.nested_member_stores += 1;
            }
            None => {}
        }
    }
    census
}

/// The first top-level simple `=` of one statement run, as the old reader
/// ([`crate::borrowed_actual`]) finds it.
fn first_top_level(run: &[&str]) -> Option<usize> {
    let mut depth = 0usize;
    for index in 0..run.len() {
        match run[index] {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "=" if depth == 0 && simple_operator(run, index) => return Some(index),
            _ => {}
        }
    }
    None
}

// --- Card FQ-78 (W47-PUBLICATION-NESTED-STORE-READER) hook: begin ---

/// One simple assignment whose destination is a **continued access** —
/// `x.f = v`, `x->f = v`, `x[i] = v`, `*x = v`, or any of these spelled
/// through a parenthesised or cast base — wherever it stands (card FQ-78,
/// follow-up W47-PUBLICATION-NESTED-STORE-READER). [`assignments`] names no
/// such store, because it binds no variable; the continued-access
/// publication reader ([`crate::publication`]) reads these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MemberStore<'a> {
    /// The base object the destination reaches into, when the reader models
    /// it: the destination's leading name (`x` in `x.f`, `x->f[i]`, `*x`), or
    /// the one name of a parenthesised base (`(x).f`). `None` when the base is
    /// an expression the reader does not model — a cast, a call result, a
    /// parenthesised dereference — and the caller must then refuse rather than
    /// admit on the names it can see.
    pub(crate) base: Option<&'a str>,
    /// The destination's token range in the body.
    pub(crate) destination: Range<usize>,
    /// The value's token range, read exactly as an [`Assignment`]'s.
    pub(crate) value: Range<usize>,
    /// The index of the `=` token in the body.
    pub(crate) operator: usize,
}

/// Tokens after which a `*` is a unary dereference rather than part of a
/// declarator's type (`struct t * p = …`, `char * p = …`).
const DEREFERENCE_CONTEXT: &[&str] = &[
    ";", "{", "}", "(", ")", ",", "=", "?", ":", "!", "&", "|", "else", "do", "return",
];

/// Keywords whose parenthesised header a statement follows.
const CONTROL_HEADS: &[&str] = &["if", "while", "for", "switch"];

/// The destination of the simple `=` at `equal`, read backwards as a postfix
/// expression with its unary `*` prefixes: its start, its modeled base, and
/// whether it is a continued access. `None` when the tokens before the `=`
/// are no such expression (a designated initialiser `.f = v`, a literal).
fn continued_destination<'a>(
    body: &[&'a str],
    equal: usize,
) -> Option<(usize, Option<&'a str>, bool)> {
    let mut index = equal.checked_sub(1)?;
    let mut postfix = false;
    let mut call = false;
    let (start, primary) = loop {
        let text = body[index];
        if text == "]" {
            let mut depth = 0usize;
            let mut open = None;
            for at in (0..=index).rev() {
                match body[at] {
                    "]" => depth += 1,
                    "[" => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            open = Some(at);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            postfix = true;
            index = open?.checked_sub(1)?;
            continue;
        }
        if text == ")" {
            let open = opening_of(body, index)?;
            let applied = open.checked_sub(1).is_some_and(|at| match body[at] {
                "]" => true,
                // `if ( c ) ( p ) . f = v`: a control header is no callee.
                ")" => opening_of(body, at)
                    .and_then(|head| head.checked_sub(1))
                    .is_none_or(|head| !CONTROL_HEADS.contains(&body[head])),
                before => is_name(before),
            });
            if applied {
                // An argument list: the destination is reached through a call.
                postfix = true;
                call = true;
                index = open - 1;
                continue;
            }
            break (open, sole_name(&body[open..=index]));
        }
        if is_name(text) {
            if index >= 2 && body[index - 1] == "." {
                postfix = true;
                index -= 2;
                continue;
            }
            if index >= 3 && body[index - 1] == ">" && body[index - 2] == "-" {
                postfix = true;
                index -= 3;
                continue;
            }
            break (index, Some(text));
        }
        return None;
    };
    // A sole name in parentheses is a variable destination spelled `( p )`
    // ([`Assignment::parenthesised`]); any other group is an unmodeled base.
    let group = body[start] == "(";
    let mut first = start;
    while first > 0 && body[first - 1] == "*" {
        first -= 1;
    }
    let dereference = first < start
        && first
            .checked_sub(1)
            .is_none_or(|at| DEREFERENCE_CONTEXT.contains(&body[at]));
    if !dereference {
        // The `*`s belong to a declarator's type.
        first = start;
    }
    let continued = postfix || dereference || (group && primary.is_none());
    let base = if call { None } else { primary };
    Some((first, base, continued))
}

/// Every simple assignment of `body` whose destination is a continued
/// access, wherever it stands: first in its statement, nested in a
/// condition, a loop header or a `for` clause, a comma or `?:` operand, or
/// the body of an unbraced `if`, `else` or `do`.
pub(crate) fn member_stores<'a>(body: &[&'a str]) -> Vec<MemberStore<'a>> {
    let mut out = Vec::new();
    for equal in 0..body.len() {
        if !simple_operator(body, equal) {
            continue;
        }
        let Some((start, base, true)) = continued_destination(body, equal) else {
            continue;
        };
        out.push(MemberStore {
            base,
            destination: start..equal,
            value: equal + 1..value_end(body, equal + 1),
            operator: equal,
        });
    }
    out
}

// --- Card FQ-78 hook: end ---

#[cfg(test)]
mod tests {
    use super::*;

    /// Split like the importer: identifiers and numbers are one token, every
    /// punctuator is its own token.
    fn texts(source: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let bytes = source.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            if byte.is_ascii_whitespace() {
                index += 1;
                continue;
            }
            let start = index;
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                while index < bytes.len()
                    && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
                {
                    index += 1;
                }
            } else {
                index += 1;
            }
            out.push(&source[start..index]);
        }
        out
    }

    fn read(source: &str) -> Vec<(String, String)> {
        let body = texts(source);
        assignments(&body)
            .into_iter()
            .map(|assignment| {
                (
                    assignment.destination.to_owned(),
                    body[assignment.value].join(" "),
                )
            })
            .collect()
    }

    fn pair(destination: &str, value: &str) -> (String, String) {
        (destination.to_owned(), value.to_owned())
    }

    #[test]
    fn every_nested_form_is_read_with_its_own_value() {
        assert_eq!(read("if (!(p = f())) return;"), vec![pair("p", "f ( )")]);
        assert_eq!(
            read("while ((p = next(q))) {}"),
            vec![pair("p", "next ( q )")]
        );
        assert_eq!(
            read("for (p = f(); p; p = p->next) {}"),
            vec![pair("p", "f ( )"), pair("p", "p - > next")]
        );
        assert_eq!(
            read("struct t *a = f(), *b = a;"),
            vec![pair("a", "f ( ) , * b = a"), pair("b", "a")]
        );
        assert_eq!(
            read("if ((n = 0, p = f())) {}"),
            vec![pair("n", "0 , p = f ( )"), pair("p", "f ( )")]
        );
        assert_eq!(
            read("x = c ? (p = f()) : 0;"),
            vec![pair("x", "c ? ( p = f ( ) ) : 0"), pair("p", "f ( )")]
        );
        assert_eq!(read("if (!((p) = f())) {}"), vec![pair("p", "f ( )")]);
        assert_eq!(
            read("struct s v = { f(), 0 };"),
            vec![pair("v", "{ f ( ) , 0 }")]
        );
        assert_eq!(
            read("t **m[2] = { &c->a, &c->b };"),
            vec![pair("m", "{ & c - > a , & c - > b }")]
        );
        assert_eq!(read("int m[2][3] = { 0 };"), vec![pair("m", "{ 0 }")]);
        // A subscripted store is not a declarator.
        assert_eq!(read("m[i] = f();"), Vec::new());
    }

    #[test]
    fn the_first_top_level_value_is_the_old_statement_run() {
        // The old reader's value of `p` is the rest of the run: `q ) x = f ( )`
        // is not what this reader returns for a nested `=`, but the first
        // top-level one of a plain statement is the whole run.
        assert_eq!(read("p = a, b;"), vec![pair("p", "a , b")]);
        // A statement-expression value is read as its opening `(` only
        // (rule 5l); its inner statements are read on their own.
        assert_eq!(
            read("e = ({ const t *m = (h); (t *)((char *)m - 8); });"),
            vec![pair("e", "("), pair("m", "( h )")]
        );
    }

    #[test]
    fn comparisons_compound_assignments_and_member_stores_name_nothing() {
        for source in [
            "if (p == q) {}",
            "if (p != q) {}",
            "if (p <= q) {}",
            "if (p >= q) {}",
            "p += 1;",
            "p <<= 1;",
            "s.f = g();",
            "s->f = g();",
            "a[i] = g();",
        ] {
            assert_eq!(read(source), Vec::new(), "{source}");
        }
    }

    #[test]
    fn parenthesised_writes_and_addresses_are_read() {
        let body = texts("q = &(a); (b)++; --(c); (d) += 1; (e) <<= 2; f(g); h(i)++; (j);");
        assert_eq!(
            parenthesised_writes(&body),
            ["a", "b", "c", "d", "e"]
                .map(str::to_owned)
                .into_iter()
                .collect()
        );
        let written = written_names(&texts("if (((k) = f())) {} m = 1;"));
        assert_eq!(written, ["k", "m"].map(str::to_owned).into_iter().collect());
    }

    #[test]
    fn parenthesised_names_are_the_group_spelled_writes_only() {
        // FQ-75: the adjacency readers already see `m = …`, `n ++` and `& o`;
        // these are the writes only a group reader sees.
        let body = texts(
            "if (((k) = f())) {} for ((v) = h; v; (v) = v->next) {} m = 1; n++; x = &o; \
             q = &(a); (b)++; (d) += 1; s.f = 2; (t).g = 3; f(u); (w);",
        );
        assert_eq!(
            parenthesised_names(&body),
            ["a", "b", "d", "k", "v"]
                .map(str::to_owned)
                .into_iter()
                .collect()
        );
        // Every parenthesised name is a written name.
        assert!(parenthesised_names(&body).is_subset(&written_names(&body)));
    }

    #[test]
    fn a_group_after_a_controlling_expression_or_a_cast_is_an_operand() {
        // FQ75-OTHER-ADJACENCY-WRITE-READERS: each is a write C sees.
        for body in [
            "((p)) = v;",
            "((p))++;",
            "--((p));",
            "++(p);",
            "(p) += v;",
            "(p) <<= 1;",
            "(p) >>= 1;",
            "if (c) (p)++;",
            "if (c) --(p);",
            "if (c) (p) += 1;",
            "if (c) { } else (p)--;",
            "do (p)++; while (c);",
            "while (c) (p) >>= 1;",
            "return (p)++;",
            "(void) (p)++;",
        ] {
            assert!(written_in_parentheses(&texts(body)).contains("p"), "{body}");
            assert!(parenthesised_names(&texts(body)).contains("p"), "{body}");
        }
        // Card GROUP-WRITE-READER-OVER-REFUSALS: reads not misread as writes.
        for body in [
            "if (p) ++q;",
            "if (p) --q;",
            "if (p) ++*q;",
            "while (p) --q;",
            "x = (p) >= 1;",
            "x = (p) <= 1;",
            "x = (p) == 1;",
            "x = (p) != 1;",
            "x = (p) - -1;",
            "x = (p) + +1;",
            "x = (p) - -q;",
            "x = f(p) - -1;",
            "x = (f)(p) - -1;",
            "x = (int) (p) >= 1;",
            "x = f(p) >= 1;",
        ] {
            assert!(written_in_parentheses(&texts(body)).is_empty(), "{body}");
            assert!(parenthesised_names(&texts(body)).is_empty(), "{body}");
            assert!(parenthesised_writes(&texts(body)).is_empty(), "{body}");
        }
        // `(p) - -(q)`: `p` is not written (while `q` stays conservatively
        // flagged because the token stream matches `if (c) --(q)`).
        assert!(!parenthesised_writes(&texts("x = (p) - -(q);")).contains("p"));
        // Genuine parenthesised writes remain caught by parenthesised_writes too.
        for body in [
            "(p) += v;",
            "(p)++;",
            "++(p);",
            "if (c) (p)++;",
            "if (c) (p) += 1;",
            "(p) >>= 1;",
        ] {
            assert!(parenthesised_writes(&texts(body)).contains("p"), "{body}");
        }
    }

    #[test]
    fn fused_punctuators_split_and_literals_stay() {
        assert_eq!(
            unfused(&[
                "(", "x", ")", "<<=", "1", ";", "p", "->", "f", "\"+=\"", "'-'"
            ]),
            [
                "(", "x", ")", "<", "<", "=", "1", ";", "p", "-", ">", "f", "\"+=\"", "'-'"
            ]
        );
    }

    #[test]
    fn a_member_write_is_read_around_its_expression() {
        let read = |source: &str| {
            let body = texts(source);
            let at = body.iter().position(|text| *text == "flag").unwrap();
            member_written_around(&body, at)
        };
        for body in [
            "(p->flag) = 1;",
            "((p->flag)) = 1;",
            "(p->flag) |= 1;",
            "(p->flag)++;",
            "if (c) (p->flag)++;",
            "++p->flag;",
            "--(p->flag);",
            "++a.b[i]->flag;",
            "++(p)->flag;",
            "++((struct s *) q)->flag;",
        ] {
            assert!(read(body), "{body}");
        }
        for body in [
            "x = p->flag;",
            "if (p->flag) ++q;",
            "if ((p->flag) == 1) { }",
            "f(p->flag);",
            "x = (p->flag) ? 1 : 0;",
            "if (p->flag) *q = 1;",
            "x = (p->flag);",
        ] {
            assert!(!read(body), "{body}");
        }
    }

    #[test]
    fn the_census_counts_what_the_statement_reader_skipped() {
        let body = texts("p = f(); if ((q = g())) { (r) = h(); } s.f = (t = 1); int a = 0, b = a;");
        let census = census(&body);
        // `q` (nested), `(r)` (first in its run, but the old reader names no
        // destination through parentheses), `t` (nested) and `b` (a later
        // declarator); `s.f` is first in its run.
        assert_eq!(census.unread_by_statement, 4);
        assert_eq!(census.nested_member_stores, 0);
        assert_eq!(census.parenthesised, BTreeSet::from(["r".to_owned()]));
        let nested_store = census_of("if ((s.f = x)) {}");
        assert_eq!(nested_store.nested_member_stores, 1);
    }

    fn census_of(source: &str) -> NestedCensus {
        census(&texts(source))
    }

    /// Card FQ-78: (base, destination, value) of every continued-access store.
    fn stores(source: &str) -> Vec<(Option<String>, String, String)> {
        let body = texts(source);
        member_stores(&body)
            .into_iter()
            .map(|store| {
                (
                    store.base.map(str::to_owned),
                    body[store.destination].join(" "),
                    body[store.value].join(" "),
                )
            })
            .collect()
    }

    fn store(
        base: Option<&str>,
        destination: &str,
        value: &str,
    ) -> (Option<String>, String, String) {
        (
            base.map(str::to_owned),
            destination.to_owned(),
            value.to_owned(),
        )
    }

    #[test]
    fn every_continued_access_store_is_read_wherever_it_stands() {
        assert_eq!(
            stores("if ((g.f = p) != 0) {}"),
            vec![store(Some("g"), "g . f", "p")]
        );
        assert_eq!(
            stores("if (n) g->a[i].f = p; else *q = r;"),
            vec![
                store(Some("g"), "g - > a [ i ] . f", "p"),
                store(Some("q"), "* q", "r")
            ]
        );
        assert_eq!(
            stores("x = 0, (g).f = p, y = 1;"),
            vec![store(Some("g"), "( g ) . f", "p , y = 1")]
        );
        assert_eq!(
            stores("((struct s *)g)->f = p; (*q).f = r; f(x)->f = y;"),
            vec![
                store(None, "( ( struct s * ) g ) - > f", "p"),
                store(None, "( * q ) . f", "r"),
                store(None, "f ( x ) - > f", "y")
            ]
        );
        // Variables, declarators and designated initialisers are no store.
        assert_eq!(
            stores(
                "p = q; (p) = q; struct s *p = q; char **c = 0; struct s v = { .f = p, [0] = q };"
            ),
            Vec::new()
        );
    }
}
