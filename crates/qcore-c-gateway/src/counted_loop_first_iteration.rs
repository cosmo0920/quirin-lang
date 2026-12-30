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

//! Card **COUNTED-LOOP-CONSTANT-FIRST-ITERATION**: deciding whether a `for`
//! loop's first evaluation of its controlling expression is statically true.
//!
//! For a `for (INIT; COND; INC) BODY` loop, C11 §6.8.5.3 evaluates `INIT`
//! once and immediately evaluates `COND` before the first execution of `BODY`.
//! Previously the CFG builder linked `INIT` directly to the loop's shared
//! `header` node, whose successors `[body_entry, continuation]` admitted a
//! zero-iteration exit even for `for (i = 0; i < 2; i++)`. On nullable owned
//! allocations released inside the loop (FQ-27 `LOOP-NULL-STORE-AFTER-RELEASE`),
//! that impossible zero-iteration edge reported a provisional `Unsafe` leak.
//!
//! This module proves the entry condition true only under fail-closed premises:
//!
//! 1. `INIT` (read from the unstripped token stream with grouping intact) is a
//!    single plain-name integer assignment `I = C` or single-declarator
//!    declaration-initializer `<specifiers> I = C` with no comma, pointer
//!    indirection, subscript, or call.
//! 2. `COND` (read from the unstripped token stream) is a single relational or
//!    equality comparison `I <op> B` or `B <op> I` (with optional balanced
//!    outer parentheses) where `B` is an integer constant literal.
//! 3. `I` is a frame-protected local or formal (`frame_protected`) whose
//!    declared type (`CollectionTypes::integer`) is an unambiguous non-volatile,
//!    non-atomic integer of rank at least `int` (`rank >= 3`: `int`, `unsigned
//!    int`, `long`, `unsigned long`, `long long`, `unsigned long long`, or a
//!    typedef thereof such as `size_t`).
//! 4. Both `C` and `B` are decimal integer literals whose mathematical values
//!    lie in `[-2_147_483_647, 2_147_483_647]` (`|v| <= i32::MAX`), avoiding
//!    truncation and width dependence across LP64 and LLP64.
//! 5. If either `C < 0` or `B < 0`, the index type must be signed and neither
//!    literal may carry an unsigned (`u`/`U`) suffix; any negative-with-unsigned
//!    combination is refused because C11 usual arithmetic conversions wrap
//!    negative values modulo `2^W`.
//! 6. When `C >= 0` and `B >= 0`, both values fit without conversion in every
//!    signed and unsigned integer type of rank `>= 3` on LP64 and LLP64, so
//!    usual arithmetic conversions preserve both values identically.
//! 7. Under those premises, `C <op> B` evaluates to `true`.
//!
//! Everything else returns `false` and keeps the zero-iteration exit unchanged.
//! Lean 4 parity: `proof/QCore/CountedLoopFirstIteration.lean`
//! (`proof/AuditCountedLoopFirstIteration.lean`).

use crate::typed_field_access::IntegerClass;

/// Relational or equality comparison operator in a loop condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RelOp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

impl RelOp {
    /// Flip operands: `a <op> b` iff `b <op.flip()> a`.
    pub(crate) const fn flip(self) -> Self {
        match self {
            Self::Lt => Self::Gt,
            Self::Le => Self::Ge,
            Self::Gt => Self::Lt,
            Self::Ge => Self::Le,
            Self::Eq => Self::Eq,
            Self::Ne => Self::Ne,
        }
    }

    /// Mathematical integer comparison.
    pub(crate) const fn eval(self, lhs: i64, rhs: i64) -> bool {
        match self {
            Self::Lt => lhs < rhs,
            Self::Le => lhs <= rhs,
            Self::Gt => lhs > rhs,
            Self::Ge => lhs >= rhs,
            Self::Eq => lhs == rhs,
            Self::Ne => lhs != rhs,
        }
    }
}

/// A parsed decimal integer literal in `[-i32::MAX, i32::MAX]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IntLiteral {
    pub(crate) value: i64,
    pub(crate) unsigned_suffix: bool,
}

/// Maximum magnitude admitted for both start and bound (`2_147_483_647`).
/// Every value in `[-MAX_SAFE, MAX_SAFE]` fits in signed 32-bit `int` (and
/// avoids the C `-2147483648` literal type quirk), and every value in
/// `[0, MAX_SAFE]` fits unchanged in every signed or unsigned type of rank >= 3
/// on both LP64 and LLP64.
pub(crate) const MAX_SAFE: i64 = i32::MAX as i64;

fn is_plain_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Parse an unsigned decimal integer token with an optional C integer suffix
/// (`u`/`U`, `l`/`L`, `ll`/`LL`, and their standard combinations).
/// Rejects octal (`010`), hex (`0x10`), binary (`0b10`), floats, and unknown
/// suffixes.
fn parse_decimal_token(token: &str) -> Option<(u64, bool)> {
    let bytes = token.as_bytes();
    let digit_end = bytes
        .iter()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(bytes.len());
    if digit_end == 0 {
        return None;
    }
    let digits = &token[..digit_end];
    // Reject multi-digit literals with a leading zero (octal in C).
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    let suffix = &token[digit_end..];
    let unsigned_suffix = match suffix {
        "" | "l" | "L" | "ll" | "LL" => false,
        "u" | "U" | "ul" | "UL" | "uL" | "Ul" | "lu" | "LU" | "lU" | "Lu" | "ull" | "ULL"
        | "uLL" | "Ull" | "llu" | "LLU" | "llU" | "LLu" => true,
        _ => return None,
    };
    let value: u64 = digits.parse().ok()?;
    if value > MAX_SAFE as u64 {
        return None;
    }
    Some((value, unsigned_suffix))
}

/// Strip matched balanced outer parentheses around a token slice.
fn strip_outer_parens<'a, 'b>(mut tokens: &'a [&'b str]) -> &'a [&'b str] {
    while tokens.len() >= 2 && tokens[0] == "(" && tokens[tokens.len() - 1] == ")" {
        let mut depth = 0usize;
        let mut closes_at_end = true;
        for (idx, &tok) in tokens.iter().enumerate() {
            match tok {
                "(" => depth += 1,
                ")" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && idx + 1 < tokens.len() {
                        closes_at_end = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if closes_at_end && depth == 0 {
            tokens = &tokens[1..tokens.len() - 1];
        } else {
            break;
        }
    }
    tokens
}

/// Parse a constant decimal integer literal (optionally parenthesised and
/// optionally preceded by unary `+` or `-`).
///
/// Unary `-` on an unsigned-suffixed literal (e.g., `-1U`) is refused because
/// in C it wraps modulo `2^W` rather than yielding a negative mathematical
/// integer.
pub(crate) fn parse_int_literal(tokens: &[&str]) -> Option<IntLiteral> {
    let tokens = strip_outer_parens(tokens);
    match tokens {
        [tok] => {
            let (magnitude, unsigned_suffix) = parse_decimal_token(tok)?;
            Some(IntLiteral {
                value: magnitude as i64,
                unsigned_suffix,
            })
        }
        ["+", tok] => {
            let (magnitude, unsigned_suffix) = parse_decimal_token(tok)?;
            Some(IntLiteral {
                value: magnitude as i64,
                unsigned_suffix,
            })
        }
        ["-", tok] => {
            let (magnitude, unsigned_suffix) = parse_decimal_token(tok)?;
            if unsigned_suffix {
                return None;
            }
            Some(IntLiteral {
                value: -(magnitude as i64),
                unsigned_suffix: false,
            })
        }
        _ => None,
    }
}

/// Parse a `for` init clause of the form `I = C` or `<specifiers> I = C` from
/// the unstripped token slice. Refuses commas, pointers, subscripts, calls,
/// compound assignments, and non-constant initializers.
pub(crate) fn parse_constant_init<'a>(init: &[&'a str]) -> Option<(&'a str, IntLiteral)> {
    if init.is_empty() {
        return None;
    }
    // Reject any grouping, comma, indirection, or member punctuation before `=`.
    let eq_pos = init.iter().position(|&tok| tok == "=")?;
    // Reject a second `=` (e.g. `i == 0` or `a = b = 0`).
    if init[eq_pos + 1..].contains(&"=") {
        return None;
    }
    let lhs = &init[..eq_pos];
    let rhs = &init[eq_pos + 1..];
    if lhs.is_empty() || rhs.is_empty() {
        return None;
    }
    // Every token on the LHS must be a plain identifier/keyword (specifiers
    // plus the final variable name). This excludes `*p = 0`, `a[0] = 0`,
    // `i += 0`, `s.i = 0`, `i = 0, j = 0`, etc.
    if !lhs.iter().all(|&tok| is_plain_name(tok)) {
        return None;
    }
    let index = *lhs.last()?;
    let start = parse_int_literal(rhs)?;
    Some((index, start))
}

/// Parse a `for` condition clause of the form `I <op> B` or `B <op> I` from
/// the unstripped token slice, where `<op>` is one of `<`, `<=`, `>`, `>=`,
/// `==`, `!=` (tokenized by `legacy_tokens` as single-character punctuators).
pub(crate) fn parse_constant_condition<'a>(
    condition: &[&'a str],
) -> Option<(&'a str, RelOp, IntLiteral)> {
    let tokens = strip_outer_parens(condition);
    if tokens.len() < 3 {
        return None;
    }
    // Find a unique top-level comparison operator.
    let mut found: Option<(usize, usize, RelOp)> = None;
    let mut depth = 0usize;
    let mut idx = 0usize;
    while idx < tokens.len() {
        match tokens[idx] {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "<" | ">" | "=" | "!" if depth == 0 => {
                let (width, op) = match (tokens[idx], tokens.get(idx + 1).copied()) {
                    ("<", Some("=")) => (2, RelOp::Le),
                    (">", Some("=")) => (2, RelOp::Ge),
                    ("=", Some("=")) => (2, RelOp::Eq),
                    ("!", Some("=")) => (2, RelOp::Ne),
                    ("<", _) => (1, RelOp::Lt),
                    (">", _) => (1, RelOp::Gt),
                    _ => return None,
                };
                if found.is_some() {
                    return None;
                }
                found = Some((idx, width, op));
                idx += width;
                continue;
            }
            _ => {}
        }
        idx += 1;
    }
    if depth != 0 {
        return None;
    }
    let (op_pos, op_width, op) = found?;
    let lhs = strip_outer_parens(&tokens[..op_pos]);
    let rhs = strip_outer_parens(&tokens[op_pos + op_width..]);
    if let [name] = lhs
        && is_plain_name(name)
        && let Some(bound) = parse_int_literal(rhs)
    {
        return Some((*name, op, bound));
    }
    if let [name] = rhs
        && is_plain_name(name)
        && let Some(bound) = parse_int_literal(lhs)
    {
        return Some((*name, op.flip(), bound));
    }
    None
}

/// Core semantic decision (mirrored 1-to-1 in
/// `QCore.CountedLoopFirstIteration.firstIterationHolds`): whether `start <op>
/// bound` is guaranteed to evaluate to `true` in C11 for an index of type
/// `index_class`.
pub(crate) fn first_iteration_holds(
    index_class: Option<IntegerClass>,
    start: IntLiteral,
    op: RelOp,
    bound: IntLiteral,
) -> bool {
    let Some(class) = index_class else {
        return false;
    };
    if class.rank < 3 {
        return false;
    }
    if start.value < -MAX_SAFE
        || start.value > MAX_SAFE
        || bound.value < -MAX_SAFE
        || bound.value > MAX_SAFE
    {
        return false;
    }
    if (start.value < 0 || bound.value < 0)
        && (!class.signed || start.unsigned_suffix || bound.unsigned_suffix)
    {
        return false;
    }
    op.eval(start.value, bound.value)
}

/// End-to-end check on the unstripped `init` and `condition` clauses of a
/// `for` loop, given a lookup for the index's frame protection and declared
/// integer class.
pub(crate) fn for_first_iteration_guaranteed(
    init: &[&str],
    condition: &[&str],
    is_frame_protected: impl FnOnce(&str) -> bool,
    integer_class: impl FnOnce(&str) -> Option<IntegerClass>,
) -> bool {
    let Some((init_name, start)) = parse_constant_init(init) else {
        return false;
    };
    let Some((cond_name, op, bound)) = parse_constant_condition(condition) else {
        return false;
    };
    if init_name != cond_name || !is_frame_protected(init_name) {
        return false;
    }
    first_iteration_holds(integer_class(init_name), start, op, bound)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNED_INT: IntegerClass = IntegerClass {
        signed: true,
        rank: 3,
    };
    const UNSIGNED_INT: IntegerClass = IntegerClass {
        signed: false,
        rank: 3,
    };
    const UNSIGNED_LONG: IntegerClass = IntegerClass {
        signed: false,
        rank: 4,
    };
    const SIGNED_CHAR: IntegerClass = IntegerClass {
        signed: true,
        rank: 1,
    };
    const UNSIGNED_SHORT: IntegerClass = IntegerClass {
        signed: false,
        rank: 2,
    };

    #[test]
    fn admits_true_constant_entry_conditions() {
        assert!(for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(for_first_iteration_guaranteed(
            &["int", "i", "=", "0"],
            &["i", "<", "=", "1"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(for_first_iteration_guaranteed(
            &["size_t", "i", "=", "0"],
            &["i", "<", "2U"],
            |_| true,
            |_| Some(UNSIGNED_LONG),
        ));
        assert!(for_first_iteration_guaranteed(
            &["i", "=", "5"],
            &["i", ">", "0"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["2", ">", "i"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(for_first_iteration_guaranteed(
            &["int", "i", "=", "-", "1"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["(", "i", "<", "2", ")"],
            |_| true,
            |_| Some(UNSIGNED_INT),
        ));
    }

    #[test]
    fn refuses_false_non_constant_and_ambiguous_cases() {
        // False entry conditions.
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "2"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "2"],
            &["i", "<", "=", "1"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        // Non-constant bound or start.
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "n"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "k"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        // Mismatched variables.
        assert!(!for_first_iteration_guaranteed(
            &["j", "=", "0"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        // Negative value with unsigned index or unsigned literal.
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "-", "1"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(UNSIGNED_INT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "-", "1"],
            &["i", "<", "2U"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "-", "1"],
            |_| true,
            |_| Some(UNSIGNED_INT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "-", "1U"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        // Narrow rank or unknown type (e.g. volatile, char, short, float).
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_CHAR),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(UNSIGNED_SHORT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "2"],
            |_| true,
            |_| None,
        ));
        // Not frame-protected (e.g. global, static, address-taken).
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "2"],
            |_| false,
            |_| Some(SIGNED_INT),
        ));
        // Octal / hex / compound init / comma.
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "010"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0"],
            &["i", "<", "0x2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "+", "=", "0"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
        assert!(!for_first_iteration_guaranteed(
            &["i", "=", "0", ",", "j", "=", "0"],
            &["i", "<", "2"],
            |_| true,
            |_| Some(SIGNED_INT),
        ));
    }
}
