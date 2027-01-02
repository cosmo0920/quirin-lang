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

//! Card GATEWAY-ANALYSIS-PATH-OPTIMIZATION: lexical shape readers over
//! token texts: calls, arguments, conditions, places and declarators.
//!
//! Moved verbatim from `legacy_c.rs` (only visibility widened to
//! `pub(super)` where the parent or a sibling module reads an item).

use super::*;

/// Whether `tokens` is exactly one balanced parenthesized group carrying no
/// call, no assignment and no comma — the shape of a cast applied to the value
/// that follows it. An empty slice is not a cast; nor is anything with a
/// second top-level group.
pub(super) fn is_leading_cast(tokens: &[&str]) -> bool {
    if tokens.first() != Some(&"(") || tokens.last() != Some(&")") || tokens.len() < 3 {
        return false;
    }
    let mut depth = 0usize;
    for (index, text) in tokens.iter().enumerate() {
        match *text {
            "(" => depth += 1,
            ")" => {
                depth = match depth.checked_sub(1) {
                    Some(depth) => depth,
                    None => return false,
                };
                if depth == 0 && index + 1 != tokens.len() {
                    return false;
                }
            }
            "=" | "," | "[" | "]" | "{" | "}" | ";" => return false,
            _ => {}
        }
    }
    depth == 0 && find_call(tokens).is_none()
}

pub(super) fn find_call<'a>(tokens: &'a [&'a str]) -> Option<(usize, &'a str)> {
    tokens.windows(2).enumerate().find_map(|(index, pair)| {
        (is_identifier(pair[0]) && pair[1] == "(").then_some((index, pair[0]))
    })
}

/// C type-operator tokens, distinguished lexically from ordinary callees.
/// This list alone proves no operand unevaluated: sizeof can evaluate VLA
/// bounds. The fixed scalar query rule establishes its narrower typed premise.
pub(crate) const TYPE_OPERATORS: [&str; 6] = [
    "sizeof",
    "_Alignof",
    "alignof",
    "typeof",
    "__typeof",
    "__typeof__",
];

/// The name of a call in `texts` other than the one whose callee is at
/// `call_index`, ignoring the C type operators (card O04-B09B10).
///
/// [`find_call`] returns the *first* call of a statement and the modeling below
/// covers exactly that one, so any further call would have its acquisitions,
/// releases and transfers silently dropped. Reporting it is strictly more
/// refusing: this can only withdraw a projection, never create one.
pub(super) fn nested_call<'a>(texts: &[&'a str], call_index: usize) -> Option<&'a str> {
    texts.windows(2).enumerate().find_map(|(index, pair)| {
        (index != call_index
            && is_identifier(pair[0])
            && pair[1] == "("
            && !TYPE_OPERATORS.contains(&pair[0]))
        .then_some(pair[0])
    })
}

pub(super) fn contains_call(tokens: &[Token]) -> bool {
    let texts = tokens
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    find_call(&texts).is_some()
}

/// The tokens of `texts[from..]` that no admitted borrowed pointer-field
/// actual covers.
///
/// Every admitted span is a *whole* call argument, so deleting it leaves the
/// surrounding punctuation adjacent (`( ,` or `( )`) and can never manufacture
/// a unary `*` or a member `.` out of neighbours that did not have one.
/// Card **W43-INDIRECT-ACCESS-GENERAL**: the refusals after which the typed
/// scalar-access route is consulted. Each names the access, the destination
/// or the increment as the reason, never a call or a formal.
/// The formal-mutation gate's refusal (see `Parser::classify_simple_base`).
/// Card W43-INDEX-TRAVERSAL consults a recognised step of a non-formal, or a
/// stepped access none of whose stepped names is a formal, after it.
pub(super) const FORMAL_MUTATION_REFUSAL: &str =
    "unmodeled expression may mutate a formal resource identity";

/// Card CG02-ELABORATION-CORE: whether a lowered `return` is the position's
/// generic refusal (not a cast-return refusal, which stays).
pub(super) fn return_refused(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Return {
            expression_supported: false,
            returned_evaluation: None,
            ..
        }
    )
}
/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the plain name an element place
/// is renamed to while the ordinary classifier reads the call around it. A
/// reserved-looking identifier no C program of the corpus declares.
pub(super) const ELEMENT_TEMPORARY: &str = "__qcore_element__";

pub(super) const TYPED_SCALAR_CONSULTED: &[&str] = &[
    "indirect memory access is outside the resource projection",
    "unsupported assignment expression",
    "unrecognized assignment destination",
    "unmodeled increment or decrement expression",
];

pub(super) fn outside_spans<'a>(
    texts: &[&'a str],
    spans: &[(usize, usize)],
    from: usize,
) -> Vec<&'a str> {
    texts
        .iter()
        .enumerate()
        .skip(from)
        .filter(|(index, _)| {
            !spans
                .iter()
                .any(|(start, end)| index >= start && index < end)
        })
        .map(|(_, text)| *text)
        .collect()
}

/// Whether a declaration statement's every bracket group is an integer constant
/// bound (or an empty `[]`), so that the declaration allocates automatic
/// storage and evaluates nothing. A variable-length bound, a designator or a
/// function declarator is refused.
pub(super) fn constant_array_declaration(texts: &[&str]) -> bool {
    if texts
        .iter()
        .any(|text| matches!(*text, "(" | ")" | "{" | "}" | "="))
    {
        return false;
    }
    let mut cursor = 0usize;
    while cursor < texts.len() {
        if texts[cursor] != "[" {
            cursor += 1;
            continue;
        }
        let Some(close) = texts.iter().skip(cursor).position(|text| *text == "]") else {
            return false;
        };
        let bound = &texts[cursor + 1..cursor + close];
        if !bound
            .iter()
            .all(|text| text.bytes().all(|byte| byte.is_ascii_alphanumeric()) && is_numeric(text))
        {
            return false;
        }
        cursor += close + 1;
    }
    true
}

pub(super) fn is_numeric(text: &str) -> bool {
    text.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

/// This is a lexical exclusion boundary, not a proof of C memory safety.
/// Only multiplication with a plain left operand is identifiable here; a star
/// after a closing parenthesis may follow a typedef cast and remains unknown.
pub(super) fn contains_unmodeled_access(texts: &[&str]) -> bool {
    texts.windows(2).any(|pair| pair == ["-", ">"])
        || texts.iter().enumerate().any(|(index, text)| match *text {
            "[" | "]" => true,
            "." => {
                !texts
                    .get(index.wrapping_sub(1))
                    .is_some_and(|left| left.bytes().all(|byte| byte.is_ascii_digit()))
                    || !texts
                        .get(index + 1)
                        .is_some_and(|right| right.bytes().all(|byte| byte.is_ascii_digit()))
            }
            // Card W48-BU-SINGLE-LEAF-BODIES (rule 35, arm 1; its own package
            // since card RULE35-PILOT): a `*` applied to a literal that is
            // only read reads a constant of a static object, never a pointer
            // the projection names.
            "*" if crate::rule_hosts::literal_read(texts, index) => false,
            "*" => !texts.get(index.wrapping_sub(1)).is_some_and(|left| {
                (is_identifier(left) || left.bytes().all(|byte| byte.is_ascii_digit()))
                    && !matches!(
                        *left,
                        "sizeof"
                            | "_Alignof"
                            | "alignof"
                            | "__extension__"
                            | "__real__"
                            | "__real"
                            | "__imag__"
                            | "__imag"
                    )
            }),
            _ => false,
        })
}

pub(super) fn supported_neutral_expression(tokens: &[Token]) -> bool {
    !contains_call(tokens)
        && !contains_braces(tokens)
        && !contains_unmodeled_access(
            &tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>(),
        )
}

pub(super) fn contains_braces(tokens: &[Token]) -> bool {
    tokens
        .iter()
        .any(|token| matches!(token.text.as_str(), "{" | "}"))
}

/// Canonical C11 §6.4.4.1 integer-suffix spellings (empty, `u`/`U`, `l`/`L`,
/// `ll`/`LL`, and each legal `u`/`U` + `l`/`L`/`ll`/`LL` combination;
/// mixed-case `lL`/`Ll` is invalid in C11 and refused).
fn is_c11_integer_suffix(suffix: &str) -> bool {
    matches!(
        suffix,
        "" | "u"
            | "U"
            | "l"
            | "L"
            | "ll"
            | "LL"
            | "ul"
            | "uL"
            | "Ul"
            | "UL"
            | "lu"
            | "lU"
            | "Lu"
            | "LU"
            | "ull"
            | "uLL"
            | "Ull"
            | "ULL"
            | "llu"
            | "llU"
            | "LLu"
            | "LLU"
    )
}

/// Whether a single raw C literal token spelling is a canonical C11 integer or
/// character literal zero (`CONSTANT-DO-WHILE-ZERO-SPELLINGS`):
///
/// * Decimal or octal integer zero (`0`, `00`, `000`, …) with an optional C11
///   integer suffix (`u`, `U`, `l`, `L`, `ul`, `UL`, `lu`, `LU`, `ll`, `LL`,
///   `ull`, `ULL`, `llu`, `LLU`, and their legal C11 case combinations).
/// * Hexadecimal integer zero (`0x0`, `0X0`, `0x00`, …) with at least one `0`
///   digit and an optional C11 integer suffix.
/// * Canonical NUL character literal `'\0'`.
///
/// Every non-zero literal (`1`, `01`, `0x1`, `'0'`, `'a'`, `'\1'`), float
/// (`0.0`, `0e0`, `0x0p0`), identifier (`x`, `ZERO`), invalid suffix (`0lL`,
/// `0uu`, `0f`), and digitless prefix (`0x`, `0X`, `0xu`) is refused.
pub(super) fn is_literal_zero_spelling(text: &str) -> bool {
    if text == "'\\0'" {
        return true;
    }
    if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        let zeros = rest.bytes().take_while(|&byte| byte == b'0').count();
        return zeros >= 1 && is_c11_integer_suffix(&rest[zeros..]);
    }
    if text.starts_with('0') {
        let zeros = text.bytes().take_while(|&byte| byte == b'0').count();
        return zeros >= 1 && is_c11_integer_suffix(&text[zeros..]);
    }
    false
}

/// Is a controlling expression a canonical C11 literal zero (optionally wrapped
/// in balanced outer parentheses)?
///
/// This is the key of the constant `do … while (0)` rule (card
/// `C-GATEWAY-CONSTANT-DO-WHILE`, widened by card
/// `CONSTANT-DO-WHILE-ZERO-SPELLINGS`). It is deliberately a **token** test:
///
/// * Standing constraint 5a forbids deciding control flow from an *evaluated*
///   expression, so nothing here folds constants, reads a binding's value or
///   consults a scalar fact. `while (x)` with `x` known zero, `while (1 - 1)`,
///   `while (0 == 0)`, `while (0.0)` and calls all answer `false` and keep the
///   back edge.
/// * Answering `false` is the conservative answer. Keeping the back edge
///   over-approximates the paths, which can only *add* refusals and
///   accusations; answering `true` removes paths, which is the admitting
///   direction invariant 1 governs.
/// * Balanced outer parentheses around a single canonical literal zero token
///   (`(0)`, `(0U)`, `((0x0UL))`, `('\0')`) are stripped before checking the
///   single literal token; multi-token expressions such as `(0) + (0)` or
///   `(-0)` remain refused.
/// * Character literals collapse to `__qcore_literal__` in the tokenizer; only
///   a token whose original source span starts with the exact 4-byte NUL
///   character constant `'\0'` is admitted, and synthetic/unlocated tokens
///   fail closed.
pub(super) fn condition_is_literal_zero(tokens: &[Token]) -> bool {
    let inner = Token::strip_parentheses(tokens);
    let [token] = inner else {
        return false;
    };
    if token.text == "__qcore_literal__" {
        return token.offset.is_some_and(|offset| {
            crate::typed_access_path::analysed_source_starts_with(offset, "'\\0'")
        });
    }
    is_literal_zero_spelling(&token.text)
}

/// Split a `for` header into its three clauses.
/// Split a `for` header's token stream into `[init, condition, increment]`,
/// **with every grouping token `(`, `)`, `[`, `]` intact**.
///
/// Card **W45-FOR-CLAUSE-ORIGINAL-SPELLING**: all three `for` header clauses
/// keep their original token spelling so that calls, subscripts, and
/// parenthesised expressions in `init` and `increment` are classified through
/// the ordinary statement classifier, just as `condition` already is, rather
/// than being stripped into flat identifier lists.
pub(super) fn split_for_clauses(tokens: &[Token]) -> Option<[Vec<Token>; 3]> {
    let mut clauses = vec![Vec::new()];
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    for token in tokens {
        match token.text.as_str() {
            "(" => parentheses += 1,
            ")" => parentheses = parentheses.checked_sub(1)?,
            "[" => brackets += 1,
            "]" => brackets = brackets.checked_sub(1)?,
            ";" if parentheses == 0 && brackets == 0 => {
                clauses.push(Vec::new());
                continue;
            }
            _ => {}
        }
        clauses.last_mut()?.push(token.clone());
    }
    if parentheses != 0 || brackets != 0 {
        return None;
    }
    clauses.try_into().ok()
}

pub(super) fn pointer_null_condition(tokens: &[Token]) -> Option<PointerNullCondition> {
    if !supported_neutral_expression(tokens) {
        return None;
    }
    null_condition_tokens(tokens)
}

/// Card `SCALAR-ROUTE-ZERO-SPELLINGS`: token-preserving null-condition reader.
///
/// Mirrors [`null_condition_text`] while keeping `Token` offsets intact so a
/// C11 zero character constant (`'\0'`, tokenized to `__qcore_literal__`) is
/// recognized on `==` and `!=` operands via [`is_null_constant_tokens`].
pub(super) fn null_condition_tokens(tokens: &[Token]) -> Option<PointerNullCondition> {
    let tokens = strip_parentheses_tokens(tokens);
    if let Some((first, rest)) = tokens.split_first()
        && first.text == "!"
    {
        let mut condition = null_condition_tokens(rest)?;
        condition.true_is_null = !condition.true_is_null;
        return Some(condition);
    }
    let texts = tokens
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    if let Some(source) = canonical_place(&texts) {
        return Some(PointerNullCondition {
            source,
            true_is_null: false,
            validity: None,
            result_test: None,
        });
    }
    let mut depth = 0usize;
    for index in 0..tokens.len().saturating_sub(1) {
        match tokens[index].text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "=" | "!" if depth == 0 && tokens[index + 1].text == "=" => {
                let left = &tokens[..index];
                let right = &tokens[index + 2..];
                let source = if is_null_constant_tokens(left) {
                    canonical_place(&texts[index + 2..])?
                } else if is_null_constant_tokens(right) {
                    canonical_place(&texts[..index])?
                } else {
                    return None;
                };
                return Some(PointerNullCondition {
                    source,
                    true_is_null: tokens[index].text == "=",
                    validity: None,
                    result_test: None,
                });
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
pub(super) fn null_condition_text(texts: &[&str]) -> Option<PointerNullCondition> {
    let texts = strip_parentheses(texts);
    if let Some(rest) = texts.strip_prefix(&["!"]) {
        let mut condition = null_condition_text(rest)?;
        condition.true_is_null = !condition.true_is_null;
        return Some(condition);
    }
    if let Some(source) = canonical_place(texts) {
        return Some(PointerNullCondition {
            source,
            true_is_null: false,
            validity: None,
            result_test: None,
        });
    }
    let mut depth = 0usize;
    for index in 0..texts.len().saturating_sub(1) {
        match texts[index] {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "=" | "!" if depth == 0 && texts[index + 1] == "=" => {
                let left = &texts[..index];
                let right = &texts[index + 2..];
                let source = if is_null_constant(left) {
                    canonical_place(right)?
                } else if is_null_constant(right) {
                    canonical_place(left)?
                } else {
                    return None;
                };
                return Some(PointerNullCondition {
                    source,
                    true_is_null: texts[index] == "=",
                    validity: None,
                    result_test: None,
                });
            }
            _ => {}
        }
    }
    None
}

// Only erase parentheses that enclose the complete expression. In particular,
// `(p) + offset` must not become the resource place `p`.
pub(super) fn strip_parentheses<'a>(tokens: &'a [&'a str]) -> &'a [&'a str] {
    crate::composable_syntax::strip_outer_parens_in(
        tokens,
        |tok| *tok,
        crate::composable_syntax::SyntaxBudget::default(),
    )
    .unwrap_or(tokens)
}

pub(super) fn strip_parentheses_tokens(tokens: &[Token]) -> &[Token] {
    crate::composable_syntax::strip_outer_parens_in(
        tokens,
        |tok| tok.text.as_str(),
        crate::composable_syntax::SyntaxBudget::default(),
    )
    .unwrap_or(tokens)
}

/// C11 §6.4.4.1 `integer-suffix` spellings (empty suffix included).
/// Mixed-case `lL` / `Ll` is excluded per C11 §6.4.4.1.
const C11_INTEGER_SUFFIXES: &[&str] = &[
    "", "u", "U", "l", "L", "ll", "LL", "ul", "uL", "Ul", "UL", "lu", "lU", "Lu", "LU", "ull",
    "uLL", "Ull", "ULL", "llu", "llU", "LLu", "LLU",
];

/// Card `SCALAR-ROUTE-ZERO-SPELLINGS`: whether a single token is a canonical
/// C11 §6.4.4.1 integer constant whose value is `0`.
///
/// Admits decimal/octal zero (`0`, `00`, `000`, …) and hexadecimal zero
/// (`0x0`, `0X0`, `0x00`, …), each with any C11 integer suffix. Rejects
/// non-zero digits, floating-point literals (`0e0`, `0x0p0`, `0f`), binary
/// literals (`0b0`), bare prefixes (`0x`, `0X`), and invalid/mixed suffixes
/// (`0lL`, `0uu`, `0lll`).
pub(crate) fn is_c11_integer_zero(token: &str) -> bool {
    if let Some(rest) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        let zeros = rest.bytes().take_while(|&b| b == b'0').count();
        return zeros > 0 && C11_INTEGER_SUFFIXES.contains(&&rest[zeros..]);
    }
    let zeros = token.bytes().take_while(|&b| b == b'0').count();
    zeros > 0 && C11_INTEGER_SUFFIXES.contains(&&token[zeros..])
}

/// Byte length of a leading canonical C11 §6.4.4.4 zero character constant
/// (`'\0'`, `'\00'`, `'\000'`, `'\x0'`, `'\x00'`, …) at the start of `text`.
///
/// Rejects string literals (`"\0"`), non-zero character literals (`'0'`,
/// `'a'`, `'\1'`, `'\x01'`), multi-character constants (`'\0000'`, `'\0a'`),
/// uppercase `\X`, and bare `\x`.
fn c11_null_char_literal_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.len() < 4 || bytes[0] != b'\'' || bytes[1] != b'\\' {
        return None;
    }
    if bytes[2] == b'x' {
        let zeros = bytes[3..].iter().take_while(|&&b| b == b'0').count();
        if zeros >= 1 && bytes.get(3 + zeros) == Some(&b'\'') {
            return Some(4 + zeros);
        }
        return None;
    }
    let zeros = bytes[2..].iter().take_while(|&&b| b == b'0').count();
    if (1..=3).contains(&zeros) && bytes.get(2 + zeros) == Some(&b'\'') {
        return Some(3 + zeros);
    }
    None
}

/// Whether `source` starts with a canonical C11 §6.4.4.4 zero character
/// constant (`'\0'`, `'\00'`, `'\000'`, `'\x0'`, `'\x00'`, …).
pub(crate) fn is_c11_null_char_literal_prefix(source: &str) -> bool {
    c11_null_char_literal_len(source).is_some()
}

/// Whether `token` is a canonical C11 §6.4.4.4 zero character constant.
pub(crate) fn is_c11_null_char_literal(token: &str) -> bool {
    c11_null_char_literal_len(token) == Some(token.len())
}

/// Whether `token` is a canonical C11 integer or character literal zero.
pub(crate) fn is_c11_zero_literal(token: &str) -> bool {
    is_c11_integer_zero(token) || is_c11_null_char_literal(token)
}

fn is_zero_literal_token(token: &Token) -> bool {
    is_c11_zero_literal(&token.text)
        || (token.text == "__qcore_literal__"
            && token
                .offset
                .is_some_and(crate::typed_access_path::is_null_char_literal_at))
}

/// Card `SCALAR-ROUTE-ZERO-SPELLINGS`: whether a token-text slice spells a
/// C11 null/zero constant (`NULL`, `nullptr`, a canonical C11 integer/char
/// zero literal, or `(void *)` cast of one, with arbitrary enclosing
/// parentheses). Distinct from [`condition_is_literal_zero`].
pub(crate) fn is_null_constant(tokens: &[&str]) -> bool {
    let tokens = strip_parentheses(tokens);
    matches!(
        tokens,
        [token] if *token == "NULL" || *token == "nullptr" || is_c11_zero_literal(token)
    ) || tokens
        .strip_prefix(&["(", "void", "*", ")"])
        .is_some_and(|rest| {
            matches!(strip_parentheses(rest), [token] if is_c11_zero_literal(token))
        })
}

/// Card `SCALAR-ROUTE-ZERO-SPELLINGS`: [`is_null_constant`] over `&[Token]`,
/// additionally recognizing tokenized C11 zero character literals (`'\0'`
/// collapsed to `__qcore_literal__` by the gateway tokenizer) via their
/// source offset in the active analysed translation unit. Fail-closed when no
/// source scope or offset is available.
pub(crate) fn is_null_constant_tokens(tokens: &[Token]) -> bool {
    let tokens = strip_parentheses_tokens(tokens);
    if let [token] = tokens {
        return token.text == "NULL" || token.text == "nullptr" || is_zero_literal_token(token);
    }
    if tokens.len() > 4
        && tokens[0].text == "("
        && tokens[1].text == "void"
        && tokens[2].text == "*"
        && tokens[3].text == ")"
    {
        return matches!(
            strip_parentheses_tokens(&tokens[4..]),
            [token] if is_zero_literal_token(token)
        );
    }
    false
}

pub(crate) fn call_arguments<'a>(
    tokens: &'a [&'a str],
    call_index: usize,
) -> Option<Vec<&'a [&'a str]>> {
    Some(
        call_argument_spans(tokens, call_index)?
            .into_iter()
            .map(|(start, end)| &tokens[start..end])
            .collect(),
    )
}

/// The half-open token spans of one call's arguments, in order.
///
/// [`call_arguments`] is exactly this, resolved against `tokens`; card
/// O04-TRACE needs the indices themselves so an argument can be recognised as
/// *being* a nested call at a known position.
pub(crate) fn call_argument_spans(
    tokens: &[&str],
    call_index: usize,
) -> Option<Vec<(usize, usize)>> {
    let mut arguments = Vec::new();
    let mut start = call_index + 2;
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    let mut cursor = start;
    while cursor < tokens.len() {
        match tokens[cursor] {
            "(" => parentheses += 1,
            ")" if parentheses == 0 && brackets == 0 => {
                if cursor > start {
                    arguments.push((start, cursor));
                }
                return Some(arguments);
            }
            ")" => parentheses = parentheses.checked_sub(1)?,
            "[" => brackets += 1,
            "]" => brackets = brackets.checked_sub(1)?,
            "," if parentheses == 0 && brackets == 0 => {
                arguments.push((start, cursor));
                start = cursor + 1;
            }
            _ => {}
        }
        cursor += 1;
    }
    None
}

/// The modeled place of one actual at a declared `Borrowed` position.
pub(crate) fn borrowed_argument_place(argument: &[&str]) -> Option<String> {
    contract_argument_place(argument, ResourceParameterMode::Borrowed)
}

pub(super) fn contract_argument_place(
    argument: &[&str],
    mode: ResourceParameterMode,
) -> Option<String> {
    match mode {
        // Retain direct borrowed names for the enclosing Out-slot identity
        // guard; the callee's borrowed resource effect still consumes nothing.
        // A C-style pointer cast `(const uint8_t *)p` of a plain variable keeps
        // its address (C11 6.3.2.3p7) and preserves `p` as the borrowed place.
        ResourceParameterMode::Borrowed => canonical_place(argument)
            .or_else(|| {
                cast_place(argument)
                    .filter(|place| !place.contains(['.', '[', '*']) && !place.contains("->"))
            })
            .or_else(|| match strip_parentheses(argument) {
                [base, "+" | "-", "*", scalar_ptr]
                    if is_identifier(base) && is_identifier(scalar_ptr) =>
                {
                    Some((*base).to_owned())
                }
                [base, "+" | "-", scalar] if is_identifier(base) && is_identifier(scalar) => {
                    Some((*base).to_owned())
                }
                _ => None,
            }),
        ResourceParameterMode::Out { .. } => {
            let argument = strip_parentheses(argument);
            if argument.first() == Some(&"&") {
                canonical_place(&argument[1..])
            } else {
                // A bare pointer may forward the current function's out slot.
                // Naming *formal is not permission to write it: transfer must
                // find that exact slot sanctioned and its pointer unchanged.
                match argument {
                    [name] if is_identifier(name) && !matches!(*name, "NULL" | "nullptr") => {
                        Some(format!("*{name}"))
                    }
                    _ => None,
                }
            }
        }
        ResourceParameterMode::Owned { .. }
        | ResourceParameterMode::Consumed { .. }
        | ResourceParameterMode::Released { .. }
        | ResourceParameterMode::ReleasedIfHeap { .. }
        | ResourceParameterMode::Stored { .. }
        | ResourceParameterMode::Removed { .. } => canonical_place(argument),
    }
}

/// What the base actual of a declared derived result denotes (card
/// W43-LIBC-RESULT-ALIAS).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DerivedBase {
    /// A place, or a place plus or minus one offset token. C pointer arithmetic
    /// that is defined stays inside the object the place points to (C11
    /// 6.5.6p8), so the result is derived from the place's targets. `offset`
    /// records the second shape, whose value is not the place's own (card
    /// W43-RESULT-ALIAS-RETURNED reads it as interior).
    Place { place: String, offset: bool },
    /// A string literal or the address of a plain name: an object with static
    /// or automatic storage that no tracked identity can stand for.
    Untracked,
    /// Anything else.
    Unmodeled,
}

/// Read the base actual of a declared derived result. Structural only: no
/// value is computed, and every shape not listed on [`DerivedBase`] is
/// `Unmodeled`.
pub(super) fn derived_base(argument: &[&str]) -> DerivedBase {
    let argument = strip_parentheses(argument);
    if let Some(place) = canonical_place(argument) {
        return DerivedBase::Place {
            place,
            offset: false,
        };
    }
    match argument {
        [literal] if literal.starts_with('"') => return DerivedBase::Untracked,
        ["&", name] if is_identifier(name) && !matches!(*name, "NULL" | "nullptr") => {
            return DerivedBase::Untracked;
        }
        _ => {}
    }
    if let [place @ .., "+" | "-", offset] = argument
        && (is_identifier(offset) || offset.bytes().all(|byte| byte.is_ascii_digit()))
        && !matches!(place.last(), Some(&("+" | "-")))
        && let Some(place) = canonical_place(place)
    {
        return DerivedBase::Place {
            place,
            offset: true,
        };
    }
    DerivedBase::Unmodeled
}

/// Card **SLOT-MOVE-AND-INTERIOR-BORROW** (gateway rule 12y): the place a
/// borrowed result's base actual spelled `( T * qual* ) place` designates. A
/// conversion of a pointer to another object pointer type keeps its address
/// (C11 6.3.2.3p7), so the parent the result is borrowed from is the place's
/// object. Card **TOKEN-CAST-READERS-QUALIFIED-POINTER**: the type group is
/// read through [`crate::cast_semantics::is_qualified_pointer_cast_group`], so
/// non-`volatile`, non-`_Atomic` pointer qualifiers after each `*` are read
/// while `volatile`, `_Atomic`, non-pointer, and malformed groups stay
/// refused. Used only for a `Borrowed` extent (`legacy_classify.rs`); every
/// other derived result keeps [`derived_base`]'s reading
/// (`DERIVED-BASE-CAST-READING`).
pub(super) fn cast_place(argument: &[&str]) -> Option<String> {
    let argument = strip_parentheses(argument);
    if argument.first() != Some(&"(") {
        return None;
    }
    let close = argument.iter().position(|token| *token == ")")?;
    let group = &argument[1..close];
    if !crate::cast_semantics::is_qualified_pointer_cast_group(group) {
        return None;
    }
    canonical_place(strip_parentheses(&argument[close + 1..]))
}

/// Card **W43-RESULT-ALIAS-RETURNED**: `contract` with a derived result read at
/// the interior extent. Used for a base spelled `place ± offset`, whose value
/// is inside the place's object but is not the place's own value.
pub(super) fn interior_extent(mut contract: ResourceFunctionContract) -> ResourceFunctionContract {
    // Card SLOT-MOVE-AND-INTERIOR-BORROW (rule 12y): a borrowed result stays
    // borrowed; an offset changes only an exact alias.
    if let ResourceReturnMode::Derived { extent, .. } = &mut contract.result
        && *extent == DerivedExtent::Exact
    {
        *extent = DerivedExtent::Interior;
    }
    contract
}

/// The place an assignment's left-hand side `tokens` writes, when this
/// importer can name it.
///
/// Card **W44-ASSIGNMENT-DESTINATION-SUFFIX-PLACE**: a left-hand side not
/// headed by `*` is named only when its first place-spelling suffix
/// ([`first_suffix_place`]) **is** the whole left-hand side, or when the tokens
/// before that suffix are a declaration's specifiers and declarator stars
/// ([`is_declarator_prefix`]). Before the card the suffix was named wherever it
/// started, so `recs [ i ] . name` was named `name`: the analyzer bound the
/// stored identity to the local `name`, a different object, and certified a
/// body that leaks one object and frees another. Such a left-hand side is a
/// store into a sub-object; [`names_a_sub_object`] recognises it and the
/// lexical indirect-access gate refuses it. Every left-hand side named before
/// and still named is named identically
/// (`QCore.AssignmentDestinationSuffix.the_repair_names_nothing_new`).
pub(super) fn direct_assignment_destination(tokens: &[&str]) -> Option<String> {
    if tokens.first() == Some(&"*") {
        // A single dereference of a plain identifier is the only indirect
        // destination this importer names: `*out = …` becomes the place
        // `*out`. It is *not* modeled here — [`transfer`] rejects it unless the
        // analysis in force sanctions `*out` as an out-parameter slot — but
        // naming it is what lets an out-parameter contract describe the store.
        // Anything deeper (`*p->field`, `**p`, `*(p + 1)`) stays unnamed.
        return match tokens {
            ["*", name] if is_identifier(name) && !matches!(*name, "NULL" | "nullptr") => {
                Some(format!("*{name}"))
            }
            _ => None,
        };
    }
    let (start, place) = first_suffix_place(tokens)?;
    (start == 0 || is_declarator_prefix(&tokens[..start])).then_some(place)
}

/// Card **W44-ASSIGNMENT-DESTINATION-SUFFIX-PLACE**: whether a left-hand side
/// ends with a place-spelling suffix that [`direct_assignment_destination`]
/// does not name — a store into a sub-object (`recs [ i ] . name`,
/// `( * p ) - > name`, `f ( ) - > name`) whose last member name the reader
/// used to name. Such a store is refused by the lexical indirect-access gate
/// exactly as a named `a.b`, `a[0]` or `p->f` destination is.
pub(super) fn names_a_sub_object(tokens: &[&str]) -> bool {
    tokens.first() != Some(&"*")
        && first_suffix_place(tokens).is_some()
        && direct_assignment_destination(tokens).is_none()
}

/// Card **W44-ASSIGNMENT-DESTINATION-SUFFIX-PLACE**: the first suffix of a
/// left-hand side that spells a place, with the index it starts at.
///
/// This is the reader [`direct_assignment_destination`] has always used for a
/// left-hand side not headed by `*`. A suffix that starts after index 0 is the
/// declared object of a declaration (`struct T * p`) **or** the last member
/// name of a store into a sub-object (`recs [ i ] . name`), and only
/// [`is_declarator_prefix`] tells the two apart.
pub(crate) fn first_suffix_place(tokens: &[&str]) -> Option<(usize, String)> {
    (0..tokens.len())
        .find_map(|start| canonical_place(&tokens[start..]).map(|place| (start, place)))
}

/// Card **W44-ASSIGNMENT-DESTINATION-SUFFIX-PLACE**: whether `prefix`, the
/// tokens of a left-hand side before the place it ends with, is a
/// declaration's specifiers and declarator stars — so that the place is the
/// object the statement declares and initializes.
///
/// Positive and fail-closed: a nonempty run of identifiers (type names,
/// keywords, qualifiers, storage classes, a comma operand), `*` and `,` only.
/// Every token that could select, subscript, call or dereference into another
/// object (`.`, `-` `>`, `[` `]`, `(` `)`) is outside the set, so a prefix
/// carrying one names a sub-object and never the suffix it ends with.
pub(crate) fn is_declarator_prefix(prefix: &[&str]) -> bool {
    !prefix.is_empty()
        && prefix
            .iter()
            .all(|text| is_identifier(text) || matches!(*text, "*" | ","))
}

/// Whether `place` denotes a store through a pointer rather than a variable.
/// Such a place is modeled only when the contract in force declares it an
/// out-parameter slot; see [`EntryCustody::out_slots`].
pub(super) fn is_indirect_place(place: &str) -> bool {
    place.starts_with('*')
}

pub(super) fn canonical_place(tokens: &[&str]) -> Option<String> {
    let tokens = strip_parentheses(tokens);
    let first = tokens.first().copied()?;
    if !is_identifier(first) || matches!(first, "NULL" | "nullptr") {
        return None;
    }
    let mut place = first.to_owned();
    let mut cursor = 1;
    while cursor < tokens.len() {
        match tokens[cursor] {
            "." if tokens
                .get(cursor + 1)
                .is_some_and(|field| is_identifier(field)) =>
            {
                place.push('.');
                place.push_str(tokens[cursor + 1]);
                cursor += 2;
            }
            "-" if tokens.get(cursor + 1) == Some(&">")
                && tokens
                    .get(cursor + 2)
                    .is_some_and(|field| is_identifier(field)) =>
            {
                place.push_str("->");
                place.push_str(tokens[cursor + 2]);
                cursor += 3;
            }
            "[" if tokens
                .get(cursor + 1)
                .is_some_and(|index| index.bytes().all(|byte| byte.is_ascii_digit()))
                && tokens.get(cursor + 2) == Some(&"]") =>
            {
                place.push('[');
                place.push_str(tokens[cursor + 1]);
                place.push(']');
                cursor += 3;
            }
            _ => return None,
        }
    }
    Some(place)
}

/// Whether a token could be spelled as an identifier. Reserved words are
/// *included*: this is a lexical shape test, and `find_call` relies on it to
/// treat `sizeof (` as call-shaped. [`crate::neutral_position`] uses the same
/// test so that the occurrences it must account for are exactly the ones
/// [`contains_call`] refuses on.
pub(crate) fn is_identifier(text: &str) -> bool {
    text.as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(source: &str) -> Vec<&str> {
        source.split_whitespace().collect()
    }

    #[test]
    fn cast_place_reads_qualified_pointer_casts_and_refuses_controls() {
        for (input, expected) in [
            ("( T * ) p", "p"),
            ("( T * const ) p", "p"),
            ("( T * restrict ) p", "p"),
            ("( T * __restrict ) p", "p"),
            ("( T * __restrict__ ) p", "p"),
            ("( const char * const * restrict ) p", "p"),
            ("( struct box * const ) ctx - > item", "ctx->item"),
            ("( ( void * const ) ( p ) )", "p"),
        ] {
            assert_eq!(
                cast_place(&words(input)).as_deref(),
                Some(expected),
                "{input}"
            );
        }

        // Fail-closed controls: volatile, _Atomic, non-pointer, malformed.
        for input in [
            "( T * volatile ) p",
            "( T * __volatile ) p",
            "( T * __volatile__ ) p",
            "( volatile T * ) p",
            "( T * _Atomic ) p",
            "( _Atomic T * ) p",
            "( T * const volatile ) p",
            "( T ) p",
            "( * const ) p",
            "( ) p",
            "( T * foo ) p",
            "( T * foo * ) p",
            "( T * const )",
        ] {
            assert_eq!(cast_place(&words(input)), None, "{input}");
        }
    }

    #[test]
    fn scalar_route_zero_spellings_predicate_and_controls() {
        for zero in [
            "0", "0u", "0U", "0l", "0L", "0ll", "0LL", "0ul", "0uL", "0Ul", "0UL", "0lu", "0lU",
            "0Lu", "0LU", "0ull", "0uLL", "0Ull", "0ULL", "0llu", "0llU", "0LLu", "0LLU", "00",
            "000", "00u", "00L", "00ULL", "0x0", "0X0", "0x00", "0X0000", "0x0u", "0x0U", "0x0l",
            "0x0L", "0x0ul", "0x0UL", "0x0ll", "0x0LL", "0x0ull", "0x0ULL", "'\\0'", "'\\00'",
            "'\\000'", "'\\x0'", "'\\x00'",
        ] {
            assert!(is_c11_zero_literal(zero), "expected zero literal: {zero}");
            assert!(is_null_constant(&[zero]), "expected null constant: {zero}");
            assert!(
                is_null_constant(&["(", "void", "*", ")", zero]),
                "expected (void *){zero} null constant"
            );
        }

        for rejected in [
            "",
            "1",
            "1u",
            "01",
            "01L",
            "0x",
            "0X",
            "0xu",
            "0x1",
            "0X10",
            "0x0a",
            "0x0f",
            "0lL",
            "0Ll",
            "0ulL",
            "0uu",
            "0lll",
            "0f",
            "0e0",
            "0E0",
            "0x0p0",
            "0b0",
            "0B0",
            "'0'",
            "'a'",
            "'\\1'",
            "'\\x01'",
            "'\\0000'",
            "'\\0a'",
            "'\\X0'",
            "'\\x'",
            "''",
            "\"\\0\"",
            "__qcore_literal__",
            "zero",
            "flag",
        ] {
            assert!(
                !is_c11_zero_literal(rejected),
                "expected rejection for {rejected}"
            );
            assert!(
                !is_null_constant(&[rejected]),
                "expected is_null_constant rejection for {rejected}"
            );
        }

        // Token-based check is fail-closed for `__qcore_literal__` with no active source scope.
        let bare_literal = Token {
            text: "__qcore_literal__".to_owned(),
            line: 1,
            separated_sign: false,
            offset: Some(0),
        };
        assert!(!is_null_constant_tokens(&[bare_literal]));
    }
}
