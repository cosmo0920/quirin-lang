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

//! Elements one loop tests and a later loop reads: `for (i = 0; i < n; i++)`
//! leaves the function when `p[i] > MAX`, and `for (; i > 0; i--, p++)` uses
//! `*p` as an index.
//!
//! The first loop gives the fact `p -> (i, MAX)`: every `p[k]`, `k < i`, is at
//! most `MAX`. It speaks of memory, so it ends like every other bound of an
//! element: at a store through any pointer, a call, assembly, a label, and a
//! write of `p` or `i` (rule 11rd). Neither loop may hold such an event. Any
//! statement this module does not read as harmless gives no fact. Lean:
//! `two_pass_validated_prefix_in_bounds`, `store_ends_a_validated_prefix`.

use super::*;

/// The prefixes the `for` loop `init; parts` validates, entered with `state`.
pub(in crate::array_bounds) fn validated_by(
    init: &[Token],
    parts: Loop<'_>,
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
) -> Vec<(String, (String, i128))> {
    let facts = &state.facts;
    let [(counter, 1)] = &step_sites(parts.step)[..] else {
        return Vec::new();
    };
    let effects = |tokens: &[Token]| facts.unit.effects(tokens);
    if parts.body_first
        || !starts_at_zero(init, counter)
        || !only_steps(&effects(parts.step), 1)
        || !effects(parts.condition).changes_nothing()
        || !keeps_memory(&effects(parts.body), state)
        || !is_plain_local(state, counter)
        || facts.int_type(counter).is_none()
        || hides_control(facts, parts.body)
        || declares_inside(parts.body, counter)
    {
        return Vec::new();
    }
    let body = without_braces(parts.body);
    state
        .ptr_elem_types
        .iter()
        .filter(|(pointer, element)| {
            element.lo == Some(0)
                && is_plain_local(state, pointer)
                && !facts.unstable(&format!("*{pointer}"))
                && !declares_inside(parts.body, pointer)
                && !effects(parts.body).writes(pointer)
        })
        .filter_map(|(pointer, _)| {
            let element = Element {
                pointer,
                counter,
                defines,
                constants: &state.line_char_literals,
            };
            let max = element.bound_of_pass(body, state)?;
            Some((pointer.clone(), (counter.clone(), max)))
        })
        .collect()
}

/// `for (...; n > 0; n--, p++)` over a validated prefix `p -> (n, max)`: the
/// key `*p` and its range at the start of the body.
pub(super) fn consumed_by(
    parts: Loop<'_>,
    entry: &FlowState,
    effects: &Effects,
) -> Option<(String, IndexRefinement)> {
    if parts.body_first || !keeps_memory(effects, entry) {
        return None;
    }
    let steps = step_sites(parts.step);
    let (length, pointer) = match &steps[..] {
        [(length, -1), (pointer, 1)] | [(pointer, 1), (length, -1)] => (length, pointer),
        _ => return None,
    };
    let (validated, max) = entry.validated_prefixes.get(pointer)?;
    let unit = &entry.facts.unit;
    let writes = |name: &str| effects.named.iter().filter(|(n, _)| n == name).count();
    let condition: Vec<&str> = parts.condition.iter().map(|t| t.text.as_str()).collect();
    (validated == length
        && condition == [length.as_str(), ">", "0"]
        && only_steps(&unit.effects(parts.step), 2)
        && writes(length) == 1
        && writes(pointer) == 1
        && !hides_control(&entry.facts, parts.body)
        && [length, pointer]
            .iter()
            .all(|name| is_plain_local(entry, name) && !declares_inside(parts.body, name)))
    .then(|| (format!("*{pointer}"), IndexRefinement::range(0, *max)))
}

/// The values of the character constants of each line, for the lines whose
/// literals the lexer read as this function does. A constant of another
/// spelling than one character or a simple escape has no value here, and its
/// line is left out.
pub(in crate::array_bounds) fn character_constants(
    source: &str,
    tokens: &[Token],
) -> BTreeMap<usize, Vec<i128>> {
    let bytes = source.as_bytes();
    let splice = |at: usize| crate::legacy_c::line_splice_width(bytes, at);
    // The literals of a line, and their values while all are known.
    let mut found: BTreeMap<usize, (usize, Option<Vec<i128>>)> = BTreeMap::new();
    let mut line = 1usize;
    let mut line_start = true;
    let mut at = 0usize;
    while let Some(&byte) = bytes.get(at) {
        if let Some(width) = splice(at) {
            line += 1;
            at += width;
            continue;
        }
        let next = bytes.get(at + 1);
        match byte {
            b'\n' => {
                line += 1;
                line_start = true;
                at += 1;
            }
            b'/' if next == Some(&b'*') => {
                at += 2;
                while at < bytes.len() && !bytes[at..].starts_with(b"*/") {
                    line += usize::from(bytes[at] == b'\n');
                    line_start |= bytes[at] == b'\n';
                    at += 1;
                }
                at += 2;
            }
            // A comment, or a directive, to the end of its line.
            b'/' | b'#' if byte == b'#' && line_start || byte == b'/' && next == Some(&b'/') => {
                while at < bytes.len() && bytes[at] != b'\n' {
                    let width = splice(at);
                    line += usize::from(width.is_some());
                    at += width.unwrap_or(1);
                }
            }
            b'"' | b'\'' => {
                line_start = false;
                let (start, first_line) = (at, line);
                at += 1;
                while at < bytes.len() && bytes[at] != byte {
                    line += usize::from(bytes[at] == b'\n');
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
                let value = source
                    .get(start..at)
                    .filter(|_| byte == b'\'')
                    .and_then(parse_c_int_literal);
                let known = found.entry(first_line).or_insert((0, Some(Vec::new())));
                known.0 += 1;
                match (value, &mut known.1) {
                    (Some(value), Some(values)) => values.push(value),
                    _ => known.1 = None,
                }
            }
            _ => {
                line_start &= byte.is_ascii_whitespace();
                at += 1;
            }
        }
    }
    let mut read: BTreeMap<usize, usize> = BTreeMap::new();
    for token in tokens.iter().filter(|t| t.text == "__qcore_literal__") {
        *read.entry(token.line).or_default() += 1;
    }
    found
        .into_iter()
        .filter(|(line, (count, _))| read.get(line) == Some(count))
        .filter_map(|(line, (_, values))| Some((line, values?)))
        .collect()
}

/// `p[i]`, the element a pass of the first loop tests.
struct Element<'a> {
    pointer: &'a str,
    counter: &'a str,
    defines: &'a BTreeMap<String, i128>,
    constants: &'a BTreeMap<usize, Vec<i128>>,
}

impl Element<'_> {
    /// The bound every element a pass steps over keeps: a pass ends at the end
    /// of `body`, after a test that leaves the function for a greater element,
    /// or at a `continue`, or an inner `while` steps the counter, each for an
    /// element equal to a constant within the bound. A `break` steps over
    /// nothing.
    fn bound_of_pass(&self, body: &[Token], state: &FlowState) -> Option<i128> {
        let mut tested: Option<i128> = None;
        // The greatest constant an element is stepped over for.
        let mut skipped = 0i128;
        let writes = |tokens: &[Token]| state.facts.unit.effects(tokens).writes(self.counter);
        let mut at = 0usize;
        while at < body.len() {
            let head = body[at].text.as_str();
            let close = matches!(head, "if" | "while")
                .then(|| matching(body, at + 1, "(", ")"))
                .flatten();
            let start = close.map_or(at, |close| close + 1);
            let mut end = find_stmt_end(body, start).max(at + 1);
            let statement = &body[start..end];
            match (head, close) {
                ("if", Some(close)) => {
                    let condition = &body[at + 2..close];
                    if writes(condition) || writes(statement) {
                        return None;
                    }
                    if text_at(body, end) == Some("else") {
                        let other = end + 1;
                        end = find_stmt_end(body, other).max(other);
                        if writes(&body[other..end]) || names(&body[at..end], "continue") {
                            return None;
                        }
                    } else if names(statement, "continue") {
                        skipped = skipped.max(self.equal_to(condition)?);
                    } else if returns(statement)
                        && let Some(max) = self.greater_than(condition)
                    {
                        tested = Some(tested.map_or(max, |known| known.min(max)));
                    }
                }
                ("while", Some(close)) if writes(&body[at..end]) => {
                    let condition = &body[at + 2..close];
                    if writes(condition)
                        || state
                            .facts
                            .unit
                            .effects(statement)
                            .named
                            .iter()
                            .filter(|(name, _)| name == self.counter)
                            .count()
                            != 1
                        || count_unit_increments_only(statement, self.counter) != Some(1)
                    {
                        return None;
                    }
                    skipped = skipped.max(self.equal_to(condition)?);
                    // The counter names another element now.
                    tested = None;
                }
                _ if writes(&body[at..end]) || names(&body[at..end], "continue") => return None,
                _ => {}
            }
            at = end;
        }
        tested.filter(|max| skipped <= *max)
    }

    /// `tokens` starts with `p[i]`: what follows it.
    fn after<'t>(&self, tokens: &'t [Token]) -> Option<&'t [Token]> {
        let [pointer, open, index, close, rest @ ..] = tokens else {
            return None;
        };
        (pointer.text == self.pointer
            && open.text == "["
            && index.text == self.counter
            && close.text == "]")
            .then_some(rest)
    }

    /// `condition` fails only for an element of at most the result.
    fn greater_than(&self, condition: &[Token]) -> Option<i128> {
        let condition = without_parens(condition);
        let either = operands(condition, "|")?;
        if either.len() > 1 {
            return either.iter().find_map(|part| self.greater_than(part));
        }
        let max = match self.after(condition)? {
            [greater, equal, rest @ ..] if greater.text == ">" && equal.text == "=" => {
                eval_const_expr(rest, self.defines)?.checked_sub(1)?
            }
            [greater, rest @ ..] if greater.text == ">" => eval_const_expr(rest, self.defines)?,
            _ => return None,
        };
        (0..=i128::from(i32::MAX)).contains(&max).then_some(max)
    }

    /// `condition` holds only for an element equal to a constant: the greatest
    /// it may be.
    fn equal_to(&self, condition: &[Token]) -> Option<i128> {
        let condition = without_parens(condition);
        let either = operands(condition, "|")?;
        if either.len() > 1 {
            return either
                .iter()
                .map(|part| self.equal_to(part))
                .try_fold(0, |most, one| Some(most.max(one?)));
        }
        let both = operands(condition, "&")?;
        if both.len() > 1 {
            return both.iter().find_map(|part| self.equal_to(part));
        }
        let [first, second, constant @ ..] = self.after(condition)? else {
            return None;
        };
        if first.text != "=" || second.text != "=" {
            return None;
        }
        let value = match constant {
            [literal] if literal.text == "__qcore_literal__" => {
                self.constants.get(&literal.line)?.iter().copied().max()?
            }
            _ => eval_const_expr(constant, self.defines)?,
        };
        (0..=i128::from(i32::MAX)).contains(&value).then_some(value)
    }
}

/// The operands of a top-level `||` or `&&`, spelled by its one character;
/// `None` when a looser operator than both stands beside it.
fn operands<'t>(tokens: &'t [Token], operator: &str) -> Option<Vec<&'t [Token]>> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut at = 0usize;
    while at < tokens.len() {
        if depth_at(tokens, at) == 0 {
            let text = tokens[at].text.as_str();
            if matches!(text, "?" | ",") || text == "=" && is_assignment(tokens, at) {
                return None;
            }
            if text == operator && text_at(tokens, at + 1) == Some(operator) {
                out.push(&tokens[start..at]);
                start = at + 2;
                at = start;
                continue;
            }
        }
        at += 1;
    }
    out.push(&tokens[start..]);
    Some(out)
}

fn without_parens(mut tokens: &[Token]) -> &[Token] {
    while text_at(tokens, 0) == Some("(") && matching(tokens, 0, "(", ")") == Some(tokens.len() - 1)
    {
        tokens = &tokens[1..tokens.len() - 1];
    }
    tokens
}

fn without_braces(tokens: &[Token]) -> &[Token] {
    if text_at(tokens, 0) == Some("{") && matching(tokens, 0, "{", "}") == Some(tokens.len() - 1) {
        &tokens[1..tokens.len() - 1]
    } else {
        tokens
    }
}

/// `statement` is a `return`, alone or first in its block.
fn returns(statement: &[Token]) -> bool {
    text_at(without_braces(statement), 0) == Some("return")
}

/// `init` leaves zero in `counter`: `i = 0`, `size_t i = 0`, `i = n = 0`. The
/// operand after a comma is another one.
fn starts_at_zero(init: &[Token], counter: &str) -> bool {
    let mut writers = init
        .split(|t| t.text == ",")
        .filter(|part| names(part, counter));
    let (Some(part), None) = (writers.next(), writers.next()) else {
        return false;
    };
    let [names @ .., equal, zero] = part else {
        return false;
    };
    equal.text == "="
        && zero.text == "0"
        && names.last().is_some_and(|t| is_ident(&t.text))
        && names
            .iter()
            .position(|t| t.text == counter)
            .is_some_and(|at| {
                names[at + 1..].iter().enumerate().all(|(k, t)| {
                    if k % 2 == 0 {
                        t.text == "="
                    } else {
                        is_ident(&t.text)
                    }
                })
            })
        && names.iter().all(|t| t.text == "=" || is_ident(&t.text))
}

/// An automatic object nothing else names or changes.
fn is_plain_local(state: &FlowState, name: &str) -> bool {
    state.facts.survives(name, Event::Call) && !state.facts.unit.macro_mentions(name)
}

/// Nothing in `effects` may change an element some pointer reaches.
fn keeps_memory(effects: &Effects, state: &FlowState) -> bool {
    !effects.calls()
        && !effects.pointer_store
        && !effects.asm
        && !effects.entry
        && effects.stored.is_empty()
        && effects.elements.is_empty()
        && effects
            .named
            .iter()
            .all(|(name, _)| state.facts.survives(name, Event::PointerStore))
}

/// `effects` are the steps of `count` names and nothing else.
fn only_steps(effects: &Effects, count: usize) -> bool {
    let mut rest = effects.clone();
    rest.named.clear();
    rest.changes_nothing() && effects.named.len() == count
}

/// `body` jumps in a way its tokens do not show in place: a macro's own jump,
/// a statement inside an expression, a `goto`.
fn hides_control(facts: &FunctionFacts, body: &[Token]) -> bool {
    body.iter().enumerate().any(|(at, token)| {
        token.text == "goto"
            || token.text == "{" && text_before(body, at) == Some("(")
            || facts
                .unit
                .expands_to(&token.text, &mut BTreeSet::new(), &|macro_body| {
                    macro_body.iter().any(|t| {
                        matches!(
                            t.text.as_str(),
                            "goto"
                                | "continue"
                                | "break"
                                | "return"
                                | "if"
                                | "else"
                                | "while"
                                | "for"
                                | "do"
                                | "switch"
                                | "{"
                                | "}"
                                | ";"
                        )
                    })
                })
    })
}

/// A declaration anywhere in `body` hides `name`.
fn declares_inside(body: &[Token], name: &str) -> bool {
    (0..body.len()).any(|at| {
        text_before(body, at).is_none_or(|t| matches!(t, ";" | "{" | "}" | ")" | "(" | ":"))
            && declares(&body[at..], name)
    })
}
