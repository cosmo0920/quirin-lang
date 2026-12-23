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

//! Standalone existing-C array-bounds refinement auditor (`c.array.refinement.v1`).
//!
//! Tracks fixed-size C array declarations (`T arr[N]`, including `#define`
//! integer extents), narrows integer index variables through type bounds,
//! `for`-loop bounds, `if` / early-return guards, `sizeof(arr)` idioms,
//! bitmasks (`& M`), and modulo (`% K`), and delegates every subscript check to
//! the Lean-verified [`qcore_core::array_refinement::IndexRefinement::check_bounds`]
//! kernel (`proof/QCore/ArrayRefinement.lean`).
//!
//! Fail-closed (`Safe < Unknown < Unsafe`):
//! - `Unsafe`: provably out-of-bounds (`hi < 0` or `lo >= N`).
//! - `Safe`: provably in-bounds (`0 <= lo` and `hi < N`).
//! - `Unknown`: unproved index bound (e.g. unguarded `snprintf` return or
//!   unconstrained variable).

use std::collections::BTreeMap;

use qcore_contract::array_bounds_contract::ArrayBoundsContractTable;
pub use qcore_core::array_refinement::{ArrayExtent, IndexRefinement, RefinementVerdict};

use crate::legacy_c::{Token, matching, tokenize_with_conditionals};

const C_KEYWORDS: &[&str] = &[
    "if", "else", "for", "while", "do", "switch", "case", "default", "return", "break", "continue",
    "goto", "sizeof", "struct", "union", "enum", "typedef", "static", "extern", "inline", "const",
    "volatile", "void", "char", "short", "int", "long", "float", "double", "signed", "unsigned",
    "_Bool", "bool", "register", "restrict",
];

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !C_KEYWORDS.contains(&s)
}

/// One fixed-size array declaration visible in scope.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ArrayDecl {
    extent: u64,
    is_byte_elem: bool,
}

/// One diagnostic emitted by [`analyze_c_units_array_bounds`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArrayBoundsDiagnostic {
    pub unit_path: String,
    pub function: String,
    pub line: usize,
    pub array: String,
    pub extent: u64,
    pub verdict: RefinementVerdict,
    pub index_summary: String,
    pub reason: String,
}

/// Complete array-bounds refinement audit result across one or more C units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrayBoundsReport {
    pub verdict: RefinementVerdict,
    pub checked_functions: usize,
    pub checked_arrays: usize,
    pub checked_accesses: usize,
    pub safe_accesses: usize,
    pub unknown_accesses: usize,
    pub unsafe_accesses: usize,
    pub diagnostics: Vec<ArrayBoundsDiagnostic>,
}

#[derive(Clone, Debug, Default)]
struct FlowState {
    /// Refined bounds for scalar integer variables currently in scope.
    vars: BTreeMap<String, IndexRefinement>,
    /// Base type refinement (e.g. `non_negative()` for unsigned, `top()` for signed)
    /// used when a variable is overwritten by an unmodeled expression.
    base_types: BTreeMap<String, IndexRefinement>,
    /// Fixed-size arrays declared in this scope.
    arrays: BTreeMap<String, ArrayDecl>,
}

impl FlowState {
    fn join_with(&mut self, other: &Self) {
        let keys: Vec<String> = self.vars.keys().cloned().collect();
        for k in keys {
            if let Some(other_ref) = other.vars.get(&k) {
                if let Some(my_ref) = self.vars.get_mut(&k) {
                    *my_ref = my_ref.join(other_ref);
                }
            } else if let Some(base) = self.base_types.get(&k).cloned() {
                self.vars.insert(k, base);
            } else {
                self.vars.insert(k, IndexRefinement::top());
            }
        }
    }

    fn reset_var(&mut self, name: &str) {
        let base = self
            .base_types
            .get(name)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
        self.vars.insert(name.to_owned(), base);
    }
}

/// Parse simple object-like `#define NAME INTEGER` constants from raw C source.
fn extract_integer_defines(source: &str) -> BTreeMap<String, i128> {
    let mut out = BTreeMap::new();
    for raw_line in source.lines() {
        let line = raw_line.trim();
        let Some(rest) = line.strip_prefix('#') else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix("define") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let rest = rest.trim_start();
        let name_end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if name_end == 0 {
            continue;
        }
        let name = &rest[..name_end];
        let after = &rest[name_end..];
        // Skip function-like macros `#define FOO(x) ...`.
        if after.starts_with('(') {
            continue;
        }
        let val_str = after
            .split("//")
            .next()
            .unwrap_or("")
            .split("/*")
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim();
        if let Some(v) = parse_c_int_literal(val_str) {
            out.insert(name.to_owned(), v);
        }
    }
    out
}

fn parse_c_int_literal(s: &str) -> Option<i128> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (neg, body) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest.trim())
    } else {
        (false, trimmed)
    };
    let body = body.trim_end_matches(['u', 'U', 'l', 'L']);
    if body.is_empty() {
        return None;
    }
    let parsed = if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        i128::from_str_radix(hex, 16).ok()?
    } else if body.len() > 1 && body.starts_with('0') && body.bytes().all(|b| b.is_ascii_digit()) {
        i128::from_str_radix(&body[1..], 8).ok()?
    } else {
        body.parse::<i128>().ok()?
    };
    Some(if neg { -parsed } else { parsed })
}

fn base_refinement_for_type(type_tokens: &[&str]) -> Option<IndexRefinement> {
    if type_tokens.is_empty() || type_tokens.contains(&"*") {
        return None;
    }
    if type_tokens.contains(&"uint8_t") {
        return Some(IndexRefinement::range(0, 255));
    }
    if type_tokens.contains(&"uint16_t") {
        return Some(IndexRefinement::range(0, 65535));
    }
    if type_tokens.contains(&"unsigned") {
        if type_tokens.contains(&"char") {
            return Some(IndexRefinement::range(0, 255));
        }
        if type_tokens.contains(&"short") {
            return Some(IndexRefinement::range(0, 65535));
        }
        return Some(IndexRefinement::non_negative());
    }
    if type_tokens.iter().any(|t| {
        matches!(
            *t,
            "size_t" | "uint32_t" | "uint64_t" | "uintptr_t" | "u_int" | "u_long" | "u32" | "u64"
        )
    }) {
        return Some(IndexRefinement::non_negative());
    }
    if type_tokens.iter().any(|t| {
        matches!(
            *t,
            "int"
                | "long"
                | "short"
                | "char"
                | "ssize_t"
                | "ptrdiff_t"
                | "int8_t"
                | "int16_t"
                | "int32_t"
                | "int64_t"
                | "intptr_t"
        )
    }) {
        return Some(IndexRefinement::top());
    }
    None
}

fn is_byte_elem_type(type_tokens: &[&str]) -> bool {
    !type_tokens.contains(&"*")
        && type_tokens
            .iter()
            .any(|t| matches!(*t, "char" | "uint8_t" | "int8_t" | "u8" | "i8"))
}

fn eval_const_extent(expr: &[Token], defines: &BTreeMap<String, i128>) -> Option<u64> {
    let val = eval_const_expr(expr, defines)?;
    u64::try_from(val).ok().filter(|&n| n > 0)
}

fn eval_const_expr(expr: &[Token], defines: &BTreeMap<String, i128>) -> Option<i128> {
    let mut slice = expr;
    while slice.len() >= 2
        && slice.first().is_some_and(|t| t.text == "(")
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if slice.is_empty() {
        return None;
    }
    if slice.len() == 1 {
        return parse_c_int_literal(&slice[0].text)
            .or_else(|| defines.get(&slice[0].text).copied());
    }
    if slice.len() == 2 && slice[0].text == "-" {
        return eval_const_expr(&slice[1..], defines)?.checked_neg();
    }
    // Simple binary constant expressions (`N + 1`, `N - 1`, `N * 2`, `1 << 8`).
    let mut depth = 0usize;
    for (idx, tok) in slice.iter().enumerate() {
        if tok.text == "(" {
            depth += 1;
        } else if tok.text == ")" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && idx > 0 && idx + 1 < slice.len() {
            match tok.text.as_str() {
                "+" => {
                    let l = eval_const_expr(&slice[..idx], defines)?;
                    let r = eval_const_expr(&slice[idx + 1..], defines)?;
                    return l.checked_add(r);
                }
                "-" => {
                    let l = eval_const_expr(&slice[..idx], defines)?;
                    let r = eval_const_expr(&slice[idx + 1..], defines)?;
                    return l.checked_sub(r);
                }
                "*" => {
                    let l = eval_const_expr(&slice[..idx], defines)?;
                    let r = eval_const_expr(&slice[idx + 1..], defines)?;
                    return l.checked_mul(r);
                }
                "/" => {
                    let l = eval_const_expr(&slice[..idx], defines)?;
                    let r = eval_const_expr(&slice[idx + 1..], defines)?;
                    if r == 0 {
                        return None;
                    }
                    return l.checked_div(r);
                }
                _ => {}
            }
        }
    }
    None
}

fn eval_sizeof_const(
    slice: &[Token],
    arrays: &BTreeMap<String, ArrayDecl>,
) -> Option<(i128, usize)> {
    if slice.len() >= 4
        && slice[0].text == "sizeof"
        && slice[1].text == "("
        && let Some(close) = matching(slice, 1, "(", ")")
    {
        let inner = &slice[2..close];
        if inner.len() == 1
            && let Some(decl) = arrays.get(&inner[0].text)
        {
            // Check `sizeof(arr) / sizeof(arr[0])` or `sizeof(arr) / sizeof(*arr)`.
            if close + 5 < slice.len()
                && slice[close + 1].text == "/"
                && slice[close + 2].text == "sizeof"
                && slice[close + 3].text == "("
                && let Some(close2) = matching(slice, close + 3, "(", ")")
            {
                let denom = &slice[close + 4..close2];
                let matches_elem = (denom.len() == 4
                    && denom[0].text == inner[0].text
                    && denom[1].text == "["
                    && denom[2].text == "0"
                    && denom[3].text == "]")
                    || (denom.len() == 2 && denom[0].text == "*" && denom[1].text == inner[0].text);
                if matches_elem {
                    return Some((i128::from(decl.extent), close2 + 1));
                }
            }
            if decl.is_byte_elem {
                return Some((i128::from(decl.extent), close + 1));
            }
        }
    }
    None
}

/// Split a parenthesized argument list into top-level comma-separated slices.
fn split_call_args(tokens: &[Token]) -> Vec<&[Token]> {
    let mut args = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    for (i, tok) in tokens.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                args.push(&tokens[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < tokens.len() {
        args.push(&tokens[start..]);
    }
    args
}

/// Extract a canonical key for a variable or member-access chain (`x`, `a.b.c`, `a->b.c`).
fn extract_path_key(tokens: &[Token]) -> Option<String> {
    if tokens.is_empty() || !is_ident(&tokens[0].text) {
        return None;
    }
    let mut out = tokens[0].text.clone();
    let mut i = 1usize;
    while i < tokens.len() {
        if tokens[i].text == "." && i + 1 < tokens.len() && is_ident(&tokens[i + 1].text) {
            out.push('.');
            out.push_str(&tokens[i + 1].text);
            i += 2;
        } else if tokens[i].text == "-"
            && i + 2 < tokens.len()
            && tokens[i + 1].text == ">"
            && is_ident(&tokens[i + 2].text)
        {
            out.push('.');
            out.push_str(&tokens[i + 2].text);
            i += 3;
        } else {
            return None;
        }
    }
    Some(out)
}

/// Evaluate an index expression to a conservative [`IndexRefinement`].
fn eval_index_expr(
    expr: &[Token],
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) -> IndexRefinement {
    let mut slice = expr;
    // Strip outer parentheses and leading C casts `(size_t) x`.
    loop {
        if slice.len() >= 2
            && slice[0].text == "("
            && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
        {
            slice = &slice[1..slice.len() - 1];
            continue;
        }
        if slice.first().is_some_and(|t| t.text == "(")
            && let Some(close) = matching(slice, 0, "(", ")")
            && close + 1 < slice.len()
        {
            let cast_tokens: Vec<&str> = slice[1..close].iter().map(|t| t.text.as_str()).collect();
            if let Some(cast_base) = base_refinement_for_type(&cast_tokens) {
                let inner = eval_index_expr(&slice[close + 1..], state, defines, contracts);
                if cast_base.lo == Some(0)
                    && let Some(hi) = cast_base.hi
                {
                    // Unsigned narrow cast (e.g. `(unsigned char)`, `(uint8_t)`):
                    // C11 §6.3.1.3 reduces modulo 2^N into `[0, hi]`.
                    if inner.lo.is_some_and(|l| l >= 0) && inner.hi.is_some_and(|h| h <= hi) {
                        return inner;
                    }
                    return cast_base;
                }
                if cast_base.lo == Some(0) && inner.lo.is_none() {
                    return inner.narrow_ge(0);
                }
                return inner;
            }
        }
        break;
    }
    if slice.is_empty() {
        return IndexRefinement::top();
    }

    // Contracted call result refinement (`quant #bounds ret_range` / `ret_le` / `ret_lt`).
    if slice.len() >= 3
        && is_ident(&slice[0].text)
        && slice[1].text == "("
        && matching(slice, 1, "(", ")") == Some(slice.len() - 1)
    {
        let callee = slice[0].text.as_str();
        if let Some((lo, hi)) = contracts.ret_range_of(callee) {
            return IndexRefinement::range(lo, hi);
        }
        if let Some((len_idx, strict_lt, may_be_neg_one)) = contracts.ret_bound_param_of(callee) {
            let args = split_call_args(&slice[2..slice.len() - 1]);
            if let Some(arg) = args.get(len_idx)
                && let Some(bound) = eval_bound_const(arg, state, defines, contracts)
            {
                let hi = if strict_lt { bound - 1 } else { bound };
                let lo = if may_be_neg_one { -1 } else { 0 };
                if hi >= lo {
                    return IndexRefinement::range(lo, hi);
                }
            }
        }
        return IndexRefinement::top();
    }

    // Exact `sizeof(arr)` or `sizeof(arr) / sizeof(arr[0])`.
    if let Some((val, consumed)) = eval_sizeof_const(slice, &state.arrays) {
        if consumed == slice.len() {
            return IndexRefinement::exact(val);
        }
        if consumed + 2 <= slice.len() {
            let op = slice[consumed].text.as_str();
            if let Some(rhs) = eval_const_expr(&slice[consumed + 1..], defines) {
                if op == "-"
                    && let Some(res) = val.checked_sub(rhs)
                {
                    return IndexRefinement::exact(res);
                }
                if op == "+"
                    && let Some(res) = val.checked_add(rhs)
                {
                    return IndexRefinement::exact(res);
                }
            }
        }
    }

    // Pure constant expression.
    if let Some(c) = eval_const_expr(slice, defines) {
        return IndexRefinement::exact(c);
    }

    // Single variable / member path (`x`, `v->via.str.size`) or `x++` / `++x` / `x--` / `--x`.
    if let Some(key) = extract_path_key(slice) {
        return state
            .vars
            .get(&key)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
    }
    if slice.len() == 3
        && ((slice[0].text == "+" && slice[1].text == "+" && is_ident(&slice[2].text))
            || (is_ident(&slice[0].text) && slice[1].text == "+" && slice[2].text == "+"))
    {
        let name = if is_ident(&slice[0].text) {
            &slice[0].text
        } else {
            &slice[2].text
        };
        let base = state
            .vars
            .get(name)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
        return if slice[0].text == "+" {
            base.add_const(1)
        } else {
            base
        };
    }
    if slice.len() == 3
        && ((slice[0].text == "-" && slice[1].text == "-" && is_ident(&slice[2].text))
            || (is_ident(&slice[0].text) && slice[1].text == "-" && slice[2].text == "-"))
    {
        let name = if is_ident(&slice[0].text) {
            &slice[0].text
        } else {
            &slice[2].text
        };
        let base = state
            .vars
            .get(name)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
        return if slice[0].text == "-" {
            base.add_const(-1)
        } else {
            base
        };
    }

    // Top-level ternary `cond ? a : b` -> sound join of both branches.
    {
        let mut depth = 0usize;
        let mut q_pos = None;
        let mut nested_q = 0usize;
        let mut c_pos = None;
        for (idx, tok) in slice.iter().enumerate() {
            if tok.text == "(" || tok.text == "[" {
                depth += 1;
            } else if tok.text == ")" || tok.text == "]" {
                depth = depth.saturating_sub(1);
            } else if depth == 0 {
                if tok.text == "?" {
                    if q_pos.is_none() {
                        q_pos = Some(idx);
                    } else {
                        nested_q += 1;
                    }
                } else if tok.text == ":" && q_pos.is_some() {
                    if nested_q == 0 {
                        c_pos = Some(idx);
                        break;
                    }
                    nested_q -= 1;
                }
            }
        }
        if let (Some(q), Some(c)) = (q_pos, c_pos)
            && q + 1 < c
            && c + 1 < slice.len()
        {
            let a = eval_index_expr(&slice[q + 1..c], state, defines, contracts);
            let b = eval_index_expr(&slice[c + 1..], state, defines, contracts);
            return a.join(&b);
        }
    }

    // Top-level binary operators in precedence order:
    // 1. Additive (`+`, `-`) first so `i * 2 + 1` splits as `(i * 2) + 1`.
    let mut depth = 0usize;
    for (idx, tok) in slice.iter().enumerate() {
        if tok.text == "(" || tok.text == "[" {
            depth += 1;
        } else if tok.text == ")" || tok.text == "]" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && idx > 0 && idx + 1 < slice.len() {
            match tok.text.as_str() {
                "+" if slice.get(idx + 1).is_none_or(|t| t.text != "+")
                    && slice
                        .get(idx.saturating_sub(1))
                        .is_none_or(|t| t.text != "+") =>
                {
                    if let Some(k) = eval_const_expr(&slice[idx + 1..], defines) {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        return lhs.add_const(k);
                    }
                }
                "-" if slice
                    .get(idx + 1)
                    .is_none_or(|t| t.text != "-" && t.text != ">")
                    && slice
                        .get(idx.saturating_sub(1))
                        .is_none_or(|t| t.text != "-") =>
                {
                    if let Some(k) = eval_const_expr(&slice[idx + 1..], defines) {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        return lhs.add_const(-k);
                    }
                }
                _ => {}
            }
        }
    }

    // 2. Bitwise `&`, modulo `%`, and positive-constant multiplication `*`.
    let mut depth = 0usize;
    for (idx, tok) in slice.iter().enumerate() {
        if tok.text == "(" || tok.text == "[" {
            depth += 1;
        } else if tok.text == ")" || tok.text == "]" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && idx > 0 && idx + 1 < slice.len() {
            match tok.text.as_str() {
                "&" if slice.get(idx + 1).is_none_or(|t| t.text != "&")
                    && slice
                        .get(idx.saturating_sub(1))
                        .is_none_or(|t| t.text != "&") =>
                {
                    if let Some(mask) = eval_const_expr(&slice[idx + 1..], defines)
                        && mask >= 0
                    {
                        return IndexRefinement::range(0, mask);
                    }
                    if let Some(mask) = eval_const_expr(&slice[..idx], defines)
                        && mask >= 0
                    {
                        return IndexRefinement::range(0, mask);
                    }
                }
                "%" => {
                    if let Some(modulus) = eval_const_expr(&slice[idx + 1..], defines)
                        && modulus > 0
                    {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        if lhs.lo.is_some_and(|lo| lo >= 0) {
                            return IndexRefinement::range(0, modulus - 1);
                        }
                    }
                }
                "*" => {
                    if let Some(k) = eval_const_expr(&slice[idx + 1..], defines)
                        && k > 0
                    {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        return IndexRefinement {
                            lo: lhs.lo.and_then(|l| l.checked_mul(k)),
                            hi: lhs.hi.and_then(|h| h.checked_mul(k)),
                            symbolic_lt: Vec::new(),
                        };
                    }
                    if let Some(k) = eval_const_expr(&slice[..idx], defines)
                        && k > 0
                    {
                        let rhs = eval_index_expr(&slice[idx + 1..], state, defines, contracts);
                        return IndexRefinement {
                            lo: rhs.lo.and_then(|l| l.checked_mul(k)),
                            hi: rhs.hi.and_then(|h| h.checked_mul(k)),
                            symbolic_lt: Vec::new(),
                        };
                    }
                }
                _ => {}
            }
        }
    }

    IndexRefinement::top()
}

/// Evaluate a constant upper/lower bound appearing in a comparison (`N`, `sizeof(arr)`, etc.).
fn eval_bound_const(
    expr: &[Token],
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) -> Option<i128> {
    let r = eval_index_expr(expr, state, defines, contracts);
    match (r.lo, r.hi) {
        (Some(lo), Some(hi)) if lo == hi => Some(lo),
        _ => None,
    }
}

/// Narrow `state` assuming `cond` evaluates to `truth`.
fn narrow_state_by_condition(
    cond: &[Token],
    truth: bool,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) {
    let mut slice = cond;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if slice.is_empty() {
        return;
    }

    // Conjunction `A && B` (when `truth == true`) or disjunction `A || B` (when `truth == false`,
    // via De Morgan: `!(A || B) == !A && !B`).
    let (op0, op1) = if truth { ("&", "&") } else { ("|", "|") };
    let mut depth = 0usize;
    for i in 0..slice.len().saturating_sub(1) {
        if slice[i].text == "(" {
            depth += 1;
        } else if slice[i].text == ")" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && slice[i].text == op0 && slice[i + 1].text == op1 {
            narrow_state_by_condition(&slice[..i], truth, state, defines, contracts);
            narrow_state_by_condition(&slice[i + 2..], truth, state, defines, contracts);
            return;
        }
    }

    // Single comparison `var <op> bound` (or `bound <op> var`).
    let mut depth = 0usize;
    for i in 0..slice.len() {
        if slice[i].text == "(" {
            depth += 1;
        } else if slice[i].text == ")" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && i > 0 {
            let (op, op_len) = match (
                slice[i].text.as_str(),
                slice.get(i + 1).map(|t| t.text.as_str()),
            ) {
                ("<", Some("=")) => ("<=", 2),
                (">", Some("=")) => (">=", 2),
                ("=", Some("=")) => ("==", 2),
                ("!", Some("=")) => ("!=", 2),
                ("<", _) => ("<", 1),
                (">", _) => (">", 1),
                _ => continue,
            };
            let lhs = &slice[..i];
            let rhs = &slice[i + op_len..];
            let eff_op = if truth {
                op
            } else {
                match op {
                    "<" => ">=",
                    "<=" => ">",
                    ">" => "<=",
                    ">=" => "<",
                    "==" => "!=",
                    "!=" => "==",
                    _ => return,
                }
            };
            if let Some(lhs_key) = extract_path_key(lhs) {
                let rhs_ref = eval_index_expr(rhs, state, defines, contracts);
                let entry = state
                    .vars
                    .entry(lhs_key)
                    .or_insert_with(IndexRefinement::top);
                match eff_op {
                    "<" => {
                        if let Some(hi) = rhs_ref.hi {
                            *entry = entry.narrow_lt(hi);
                        }
                    }
                    "<=" => {
                        if let Some(hi) = rhs_ref.hi {
                            *entry = entry.narrow_le(hi);
                        }
                    }
                    ">" => {
                        if let Some(lo) = rhs_ref.lo {
                            *entry = entry.narrow_gt(lo);
                        }
                    }
                    ">=" => {
                        if let Some(lo) = rhs_ref.lo {
                            *entry = entry.narrow_ge(lo);
                        }
                    }
                    "==" => {
                        if let (Some(lo), Some(hi)) = (rhs_ref.lo, rhs_ref.hi)
                            && lo == hi
                        {
                            *entry = IndexRefinement::exact(lo);
                        }
                    }
                    _ => {}
                }
            } else if lhs.len() >= 3
                && let Some(op_idx) = lhs
                    .iter()
                    .rposition(|t| t.text == "-" || t.text == "+")
                    .filter(|&p| p > 0 && p + 1 < lhs.len())
                && let Some(base_key) = extract_path_key(&lhs[..op_idx])
                && let Some(k) = eval_const_expr(&lhs[op_idx + 1..], defines)
            {
                // Shifted comparison `x - K < B` <=> `x < B + K`, `x + K < B` <=> `x < B - K`.
                let shift = if lhs[op_idx].text == "-" { k } else { -k };
                let rhs_ref = eval_index_expr(rhs, state, defines, contracts);
                let entry = state
                    .vars
                    .entry(base_key)
                    .or_insert_with(IndexRefinement::top);
                match eff_op {
                    "<" => {
                        if let Some(hi) = rhs_ref.hi.and_then(|h| h.checked_add(shift)) {
                            *entry = entry.narrow_lt(hi);
                        }
                    }
                    "<=" => {
                        if let Some(hi) = rhs_ref.hi.and_then(|h| h.checked_add(shift)) {
                            *entry = entry.narrow_le(hi);
                        }
                    }
                    ">" => {
                        if let Some(lo) = rhs_ref.lo.and_then(|l| l.checked_add(shift)) {
                            *entry = entry.narrow_gt(lo);
                        }
                    }
                    ">=" => {
                        if let Some(lo) = rhs_ref.lo.and_then(|l| l.checked_add(shift)) {
                            *entry = entry.narrow_ge(lo);
                        }
                    }
                    _ => {}
                }
            } else if let Some(rhs_key) = extract_path_key(rhs) {
                let lhs_ref = eval_index_expr(lhs, state, defines, contracts);
                let entry = state
                    .vars
                    .entry(rhs_key)
                    .or_insert_with(IndexRefinement::top);
                match eff_op {
                    "<" => {
                        if let Some(lo) = lhs_ref.lo {
                            *entry = entry.narrow_gt(lo);
                        }
                    }
                    "<=" => {
                        if let Some(lo) = lhs_ref.lo {
                            *entry = entry.narrow_ge(lo);
                        }
                    }
                    ">" => {
                        if let Some(hi) = lhs_ref.hi {
                            *entry = entry.narrow_lt(hi);
                        }
                    }
                    ">=" => {
                        if let Some(hi) = lhs_ref.hi {
                            *entry = entry.narrow_le(hi);
                        }
                    }
                    "==" => {
                        if let (Some(lo), Some(hi)) = (lhs_ref.lo, lhs_ref.hi)
                            && lo == hi
                        {
                            *entry = IndexRefinement::exact(lo);
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
    }
}

fn block_always_exits_function(tokens: &[Token]) -> bool {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut depth = 0usize;
    for tok in inner {
        if tok.text == "{" {
            depth += 1;
        } else if tok.text == "}" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && matches!(tok.text.as_str(), "return" | "goto") {
            return true;
        }
    }
    false
}

/// True when `tokens` terminates the enclosing sequential block via `break` or
/// `continue` without mutating any local variables (so narrowing the
/// fall-through state by `!cond` is sound without losing loop-exit assignments).
fn block_is_pure_loop_exit(tokens: &[Token]) -> bool {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut depth = 0usize;
    let mut has_loop_exit = false;
    for (idx, tok) in inner.iter().enumerate() {
        if tok.text == "{" {
            depth += 1;
        } else if tok.text == "}" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            if tok.text == "="
                && inner.get(idx + 1).is_none_or(|t| t.text != "=")
                && inner
                    .get(idx.saturating_sub(1))
                    .is_none_or(|t| !matches!(t.text.as_str(), "=" | "!" | "<" | ">"))
            {
                return false;
            }
            if matches!(tok.text.as_str(), "break" | "continue") {
                has_loop_exit = true;
            }
        }
    }
    has_loop_exit
}

/// True when `tokens` contains a `break` at loop level (outside nested loops/switches).
fn block_has_top_level_break(tokens: &[Token]) -> bool {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut i = 0usize;
    while i < inner.len() {
        match inner[i].text.as_str() {
            "for" | "while" | "switch" if inner.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close) = matching(inner, i + 1, "(", ")") {
                    i = find_stmt_end(inner, close + 1);
                    continue;
                }
            }
            "do" => {
                let body_end = find_stmt_end(inner, i + 1);
                if inner.get(body_end).is_some_and(|t| t.text == "while")
                    && inner.get(body_end + 1).is_some_and(|t| t.text == "(")
                    && let Some(close) = matching(inner, body_end + 1, "(", ")")
                {
                    i = if inner.get(close + 1).is_some_and(|t| t.text == ";") {
                        close + 2
                    } else {
                        close + 1
                    };
                    continue;
                }
            }
            "break" => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

/// True when `tokens` assigns to or increments/decrements `var`.
fn block_mutates_var(tokens: &[Token], var: &str) -> bool {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.text != var {
            continue;
        }
        let next = tokens.get(idx + 1).map(|t| t.text.as_str());
        let next2 = tokens.get(idx + 2).map(|t| t.text.as_str());
        let prev = idx
            .checked_sub(1)
            .and_then(|p| tokens.get(p))
            .map(|t| t.text.as_str());
        let prev2 = idx
            .checked_sub(2)
            .and_then(|p| tokens.get(p))
            .map(|t| t.text.as_str());
        if (next == Some("=") && next2 != Some("="))
            || (matches!(next, Some("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"))
                && next2 == Some("="))
            || (next == Some("+") && next2 == Some("+"))
            || (next == Some("-") && next2 == Some("-"))
            || (prev == Some("+") && prev2 == Some("+"))
            || (prev == Some("-") && prev2 == Some("-"))
        {
            return true;
        }
    }
    false
}

/// Check every `arr[idx]` subscript inside `tokens` where `arr` has a known
/// declared extent in `state.arrays`.
fn check_subscripts_in_expr(
    tokens: &[Token],
    unit_path: &str,
    function: &str,
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    let mut i = 0usize;
    while i < tokens.len() {
        // Skip `sizeof(...)` — operands are never evaluated at runtime.
        if tokens[i].text == "sizeof"
            && tokens.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close) = matching(tokens, i + 1, "(", ")")
        {
            i = close + 1;
            continue;
        }
        // Skip member accesses `x->arr[i]` / `x.arr[i]` (different namespace from local `arr`).
        let is_member = (i >= 2 && tokens[i - 2].text == "-" && tokens[i - 1].text == ">")
            || (i >= 1 && tokens[i - 1].text == ".");
        if !is_member
            && is_ident(&tokens[i].text)
            && tokens.get(i + 1).is_some_and(|t| t.text == "[")
            && let Some(close) = matching(tokens, i + 1, "[", "]")
            && let Some(decl) = state.arrays.get(&tokens[i].text)
        {
            let idx_tokens = &tokens[i + 2..close];
            let idx_ref = eval_index_expr(idx_tokens, state, defines, contracts);
            let verdict = if let (Some(lo), Some(hi)) = (idx_ref.lo, idx_ref.hi)
                && lo > hi
            {
                // Empty/contradictory refinement from an unmodeled branch -> fail-closed Unknown.
                RefinementVerdict::Unknown
            } else {
                idx_ref.check_bounds(&ArrayExtent::Const(decl.extent))
            };
            report.checked_accesses += 1;
            report.verdict = report.verdict.join(verdict);
            match verdict {
                RefinementVerdict::Safe => report.safe_accesses += 1,
                RefinementVerdict::Unknown => {
                    report.unknown_accesses += 1;
                    report.diagnostics.push(ArrayBoundsDiagnostic {
                        unit_path: unit_path.to_owned(),
                        function: function.to_owned(),
                        line: tokens[i].line,
                        array: tokens[i].text.clone(),
                        extent: decl.extent,
                        verdict,
                        index_summary: format_refinement(&idx_ref),
                        reason: format!(
                            "index into `{}[{}]` unproved ({})",
                            tokens[i].text,
                            decl.extent,
                            format_refinement(&idx_ref)
                        ),
                    });
                }
                RefinementVerdict::Unsafe => {
                    report.unsafe_accesses += 1;
                    report.diagnostics.push(ArrayBoundsDiagnostic {
                        unit_path: unit_path.to_owned(),
                        function: function.to_owned(),
                        line: tokens[i].line,
                        array: tokens[i].text.clone(),
                        extent: decl.extent,
                        verdict,
                        index_summary: format_refinement(&idx_ref),
                        reason: format!(
                            "out-of-bounds index into `{}[{}]` ({})",
                            tokens[i].text,
                            decl.extent,
                            format_refinement(&idx_ref)
                        ),
                    });
                }
            }
            // Also check any nested subscripts inside `idx_tokens`.
            check_subscripts_in_expr(
                idx_tokens, unit_path, function, state, defines, contracts, report,
            );
            i = close + 1;
            continue;
        }
        i += 1;
    }
}

fn format_refinement(r: &IndexRefinement) -> String {
    match (r.lo, r.hi) {
        (Some(lo), Some(hi)) if lo == hi => format!("exact {lo}"),
        (Some(lo), Some(hi)) => format!("[{lo}, {hi}]"),
        (Some(lo), None) => format!("[{lo}, +inf)"),
        (None, Some(hi)) => format!("(-inf, {hi}]"),
        (None, None) => "unconstrained".to_owned(),
    }
}

/// Try to parse a local fixed-size array declaration (`T arr[N];` or `T arr[N] = ...;`).
fn try_parse_array_decl(
    stmt: &[Token],
    defines: &BTreeMap<String, i128>,
) -> Option<(String, ArrayDecl, Option<usize>)> {
    let eq_or_end = stmt
        .iter()
        .position(|t| t.text == "=")
        .unwrap_or(stmt.len());
    let head = &stmt[..eq_or_end];
    let lbrack = head.iter().position(|t| t.text == "[")?;
    let rbrack = matching(head, lbrack, "[", "]")?;
    if lbrack < 2 || !is_ident(&head[lbrack - 1].text) {
        return None;
    }
    let type_tokens: Vec<&str> = head[..lbrack - 1].iter().map(|t| t.text.as_str()).collect();
    // Reject expressions like `a[i] = 1` where nothing before `a` is a type keyword/name.
    if type_tokens.is_empty()
        || type_tokens.iter().any(|t| {
            matches!(
                *t,
                "=" | "+" | "-" | "*" | "/" | "return" | "if" | "while" | "for" | "(" | ")"
            )
        })
    {
        return None;
    }
    let name = head[lbrack - 1].text.clone();
    let extent = eval_const_extent(&head[lbrack + 1..rbrack], defines)?;
    let is_byte_elem = is_byte_elem_type(&type_tokens);
    let init_start = (eq_or_end + 1 < stmt.len()).then_some(eq_or_end + 1);
    Some((
        name,
        ArrayDecl {
            extent,
            is_byte_elem,
        },
        init_start,
    ))
}

fn analyze_simple_stmt(
    stmt: &[Token],
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    if stmt.is_empty() {
        return;
    }
    // 1. Fixed-size array declaration `T arr[N] [= init];`.
    if let Some((name, decl, init_start)) = try_parse_array_decl(stmt, defines) {
        state.arrays.insert(name, decl);
        report.checked_arrays += 1;
        if let Some(start) = init_start {
            check_subscripts_in_expr(
                &stmt[start..],
                unit_path,
                function,
                state,
                defines,
                contracts,
                report,
            );
        }
        return;
    }

    // 2. Check all subscripts in the statement under the current state.
    check_subscripts_in_expr(stmt, unit_path, function, state, defines, contracts, report);

    // 2b. Apply `quant #bounds out_le #OUT, #LEN;` contracts on direct calls
    //     (e.g. `flb_base64_encode(tmp, sizeof(tmp) - 1, &olen, ...)` -> `olen in [0, sizeof(tmp)-1]`).
    for idx in 0..stmt.len().saturating_sub(2) {
        if is_ident(&stmt[idx].text)
            && stmt[idx + 1].text == "("
            && let Some(close) = matching(stmt, idx + 1, "(", ")")
            && let Some((out_idx, len_idx)) = contracts.out_le_param_of(&stmt[idx].text)
        {
            let args = split_call_args(&stmt[idx + 2..close]);
            if let (Some(out_arg), Some(len_arg)) = (args.get(out_idx), args.get(len_idx))
                && out_arg.len() == 2
                && out_arg[0].text == "&"
                && is_ident(&out_arg[1].text)
                && let Some(bound) = eval_bound_const(len_arg, state, defines, contracts)
                && bound >= 0
            {
                state
                    .vars
                    .insert(out_arg[1].text.clone(), IndexRefinement::range(0, bound));
            }
        }
    }

    // 3. Scalar variable declaration `T x [= expr];` or assignment `x = expr;`.
    let eq_pos = stmt.iter().position(|t| t.text == "=");
    if let Some(eq) = eq_pos
        && stmt.get(eq + 1).is_none_or(|t| t.text != "=")
        && eq >= 1
    {
        let prev = stmt[eq - 1].text.as_str();
        // Compound assignment `x += k`, `x -= k`, etc.
        if matches!(prev, "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^")
            && eq >= 2
            && is_ident(&stmt[eq - 2].text)
        {
            let name = stmt[eq - 2].text.clone();
            let rhs = &stmt[eq + 1..];
            if prev == "+"
                && let Some(k) = eval_const_expr(rhs, defines)
                && let Some(cur) = state.vars.get(&name).cloned()
            {
                state.vars.insert(name, cur.add_const(k));
            } else if prev == "-"
                && let Some(k) = eval_const_expr(rhs, defines)
                && let Some(cur) = state.vars.get(&name).cloned()
            {
                state.vars.insert(name, cur.add_const(-k));
            } else {
                state.reset_var(&name);
            }
            return;
        }
        if is_ident(prev) {
            let lhs_slice = &stmt[..eq - 1];
            let is_member_lhs = (lhs_slice.len() >= 2
                && lhs_slice[lhs_slice.len() - 2].text == "-"
                && lhs_slice[lhs_slice.len() - 1].text == ">")
                || lhs_slice.last().is_some_and(|t| t.text == ".");
            if !is_member_lhs {
                let type_tokens: Vec<&str> = lhs_slice.iter().map(|t| t.text.as_str()).collect();
                if let Some(base) = base_refinement_for_type(&type_tokens) {
                    state.base_types.insert(prev.to_owned(), base);
                }
                let rhs = &stmt[eq + 1..];
                let mut val = eval_index_expr(rhs, state, defines, contracts);
                if let Some(base) = state.base_types.get(prev)
                    && base.lo == Some(0)
                    && val.lo.is_none()
                {
                    val = val.narrow_ge(0);
                }
                state.vars.insert(prev.to_owned(), val);
            }
            return;
        }
    } else if eq_pos.is_none() {
        // Bare scalar declaration `size_t i;` or `int idx;`.
        if stmt.len() >= 2 && is_ident(&stmt[stmt.len() - 1].text) {
            let type_tokens: Vec<&str> = stmt[..stmt.len() - 1]
                .iter()
                .map(|t| t.text.as_str())
                .collect();
            if let Some(base) = base_refinement_for_type(&type_tokens) {
                let name = stmt[stmt.len() - 1].text.clone();
                state.base_types.insert(name.clone(), base.clone());
                state.vars.insert(name, base);
            }
        }
    }

    // 4. Standalone `x++` / `++x` / `x--` / `--x`: shift when provably overflow-free,
    //    otherwise widen conservatively.
    for i in 0..stmt.len().saturating_sub(2) {
        let inc_var =
            if stmt[i].text == "+" && stmt[i + 1].text == "+" && is_ident(&stmt[i + 2].text) {
                Some(&stmt[i + 2].text)
            } else if is_ident(&stmt[i].text) && stmt[i + 1].text == "+" && stmt[i + 2].text == "+"
            {
                Some(&stmt[i].text)
            } else {
                None
            };
        if let Some(var) = inc_var {
            if let Some(cur) = state.vars.get(var).cloned()
                && cur.hi.is_some_and(|h| h < i128::from(i32::MAX))
            {
                state.vars.insert(var.clone(), cur.add_const(1));
            } else if let Some(cur) = state.vars.get(var).cloned()
                && let Some(lo) = cur.lo
                && lo >= 0
            {
                state.vars.insert(
                    var.clone(),
                    IndexRefinement {
                        lo: Some(lo),
                        hi: None,
                        symbolic_lt: Vec::new(),
                    },
                );
            } else {
                state.reset_var(var);
            }
        }
        let dec_var =
            if stmt[i].text == "-" && stmt[i + 1].text == "-" && is_ident(&stmt[i + 2].text) {
                Some(&stmt[i + 2].text)
            } else if is_ident(&stmt[i].text) && stmt[i + 1].text == "-" && stmt[i + 2].text == "-"
            {
                Some(&stmt[i].text)
            } else {
                None
            };
        if let Some(var) = dec_var {
            if let Some(cur) = state.vars.get(var).cloned()
                && cur.lo.is_some_and(|l| l > i128::from(i32::MIN))
            {
                state.vars.insert(var.clone(), cur.add_const(-1));
            } else {
                state.reset_var(var);
            }
        }
    }
}

fn find_stmt_end(tokens: &[Token], start: usize) -> usize {
    if start >= tokens.len() {
        return tokens.len();
    }
    if tokens[start].text == "{"
        && let Some(close) = matching(tokens, start, "{", "}")
    {
        return close + 1;
    }
    // `if (...) stmt [else stmt]` is a single statement so `else if` chains stay intact.
    if tokens[start].text == "if"
        && tokens.get(start + 1).is_some_and(|t| t.text == "(")
        && let Some(close) = matching(tokens, start + 1, "(", ")")
    {
        let then_end = find_stmt_end(tokens, close + 1);
        if tokens.get(then_end).is_some_and(|t| t.text == "else") {
            return find_stmt_end(tokens, then_end + 1);
        }
        return then_end;
    }
    if tokens[start].text == "do" {
        let body_end = find_stmt_end(tokens, start + 1);
        if tokens.get(body_end).is_some_and(|t| t.text == "while")
            && tokens.get(body_end + 1).is_some_and(|t| t.text == "(")
            && let Some(close) = matching(tokens, body_end + 1, "(", ")")
        {
            return if tokens.get(close + 1).is_some_and(|t| t.text == ";") {
                close + 2
            } else {
                close + 1
            };
        }
        return body_end;
    }
    let mut i = start;
    while i < tokens.len() {
        if tokens[i].text == "("
            && let Some(close) = matching(tokens, i, "(", ")")
        {
            i = close + 1;
            continue;
        }
        if tokens[i].text == "{"
            && let Some(close) = matching(tokens, i, "{", "}")
        {
            return close + 1;
        }
        if tokens[i].text == ";" {
            return i + 1;
        }
        i += 1;
    }
    tokens.len()
}

fn walk_block(
    tokens: &[Token],
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    let mut i = 0usize;
    while i < tokens.len() {
        match tokens[i].text.as_str() {
            "if" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let cond = &tokens[i + 2..close_paren];
                    check_subscripts_in_expr(
                        cond, unit_path, function, state, defines, contracts, report,
                    );
                    let then_start = close_paren + 1;
                    let then_end = find_stmt_end(tokens, then_start);
                    let then_slice = &tokens[then_start..then_end];

                    let mut then_state = state.clone();
                    narrow_state_by_condition(cond, true, &mut then_state, defines, contracts);
                    walk_stmt_or_block(
                        then_slice,
                        unit_path,
                        function,
                        &mut then_state,
                        defines,
                        contracts,
                        report,
                    );

                    if tokens.get(then_end).is_some_and(|t| t.text == "else") {
                        let else_start = then_end + 1;
                        let else_end = find_stmt_end(tokens, else_start);
                        let else_slice = &tokens[else_start..else_end];
                        let mut else_state = state.clone();
                        narrow_state_by_condition(cond, false, &mut else_state, defines, contracts);
                        walk_stmt_or_block(
                            else_slice,
                            unit_path,
                            function,
                            &mut else_state,
                            defines,
                            contracts,
                            report,
                        );
                        let then_exits = block_always_exits_function(then_slice);
                        let else_exits = block_always_exits_function(else_slice);
                        if then_exits && !else_exits {
                            *state = else_state;
                        } else if else_exits && !then_exits {
                            *state = then_state;
                        } else {
                            then_state.join_with(&else_state);
                            *state = then_state;
                        }
                        i = else_end;
                        continue;
                    }
                    if block_always_exits_function(then_slice)
                        || block_is_pure_loop_exit(then_slice)
                    {
                        narrow_state_by_condition(cond, false, state, defines, contracts);
                    } else {
                        // Implicit `else` path satisfies `!cond`: narrow before joining
                        // so clamp-in-place idioms (`if (len > MAX) len = MAX;`) retain
                        // `hi <= MAX`.
                        let mut else_state = state.clone();
                        narrow_state_by_condition(cond, false, &mut else_state, defines, contracts);
                        else_state.join_with(&then_state);
                        *state = else_state;
                    }
                    i = then_end;
                    continue;
                }
            }
            "for" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let header = &tokens[i + 2..close_paren];
                    let body_start = close_paren + 1;
                    let body_end = find_stmt_end(tokens, body_start);
                    let body_slice = &tokens[body_start..body_end];

                    // Split `for (init; cond; step)` on top-level `;`.
                    let semis: Vec<usize> = header
                        .iter()
                        .enumerate()
                        .filter_map(|(idx, t)| (t.text == ";").then_some(idx))
                        .collect();
                    let mut loop_state = state.clone();
                    let mut post_for_var: Option<(String, IndexRefinement)> = None;
                    if semis.len() >= 2 {
                        let init = &header[..semis[0]];
                        let cond = &header[semis[0] + 1..semis[1]];
                        let step = &header[semis[1] + 1..];
                        analyze_simple_stmt(
                            init,
                            unit_path,
                            function,
                            &mut loop_state,
                            defines,
                            contracts,
                            report,
                        );
                        let mut loop_var_and_lo: Option<(String, i128)> = None;
                        if let Some(eq) = init.iter().position(|t| t.text == "=")
                            && eq >= 1
                            && is_ident(&init[eq - 1].text)
                        {
                            let var = &init[eq - 1].text;
                            let is_inc = step.iter().any(|t| t.text == "+");
                            let is_dec = step.iter().any(|t| t.text == "-");
                            let is_unit_inc = step.len() == 3
                                && ((step[0].text == var.as_str()
                                    && step[1].text == "+"
                                    && step[2].text == "+")
                                    || (step[0].text == "+"
                                        && step[1].text == "+"
                                        && step[2].text == var.as_str()));
                            if is_inc
                                && let Some(init_ref) = loop_state.vars.get(var).cloned()
                                && let Some(lo) = init_ref.lo
                            {
                                if is_unit_inc {
                                    loop_var_and_lo = Some((var.clone(), lo));
                                }
                                loop_state.vars.insert(
                                    var.clone(),
                                    IndexRefinement {
                                        lo: Some(lo),
                                        hi: None,
                                        symbolic_lt: Vec::new(),
                                    },
                                );
                            } else if is_dec
                                && let Some(init_ref) = loop_state.vars.get(var).cloned()
                                && let Some(hi) = init_ref.hi
                            {
                                loop_state.vars.insert(
                                    var.clone(),
                                    IndexRefinement {
                                        lo: None,
                                        hi: Some(hi),
                                        symbolic_lt: Vec::new(),
                                    },
                                );
                            } else {
                                loop_state.reset_var(var);
                            }
                        }
                        narrow_state_by_condition(cond, true, &mut loop_state, defines, contracts);
                        if let Some((var, lo)) = loop_var_and_lo
                            && !block_mutates_var(body_slice, &var)
                            && let Some(in_loop) = loop_state.vars.get(&var)
                            && let Some(in_hi) = in_loop.hi
                            && let Some(exit_hi) = in_hi.checked_add(1)
                            && exit_hi >= lo
                        {
                            post_for_var = Some((var, IndexRefinement::range(lo, exit_hi)));
                        }
                    }
                    walk_stmt_or_block(
                        body_slice,
                        unit_path,
                        function,
                        &mut loop_state,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&loop_state);
                    if let Some((var, exit_ref)) = post_for_var {
                        state.vars.insert(var, exit_ref);
                    }
                    i = body_end;
                    continue;
                }
            }
            "while" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let cond = &tokens[i + 2..close_paren];
                    let body_start = close_paren + 1;
                    let body_end = find_stmt_end(tokens, body_start);
                    let body_slice = &tokens[body_start..body_end];
                    let mut loop_state = state.clone();
                    narrow_state_by_condition(cond, true, &mut loop_state, defines, contracts);
                    walk_stmt_or_block(
                        body_slice,
                        unit_path,
                        function,
                        &mut loop_state,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&loop_state);
                    if !block_has_top_level_break(body_slice) {
                        narrow_state_by_condition(cond, false, state, defines, contracts);
                    }
                    i = body_end;
                    continue;
                }
            }
            "do" => {
                let body_start = i + 1;
                let body_end = find_stmt_end(tokens, body_start);
                let body_slice = &tokens[body_start..body_end];
                let mut loop_state = state.clone();
                walk_stmt_or_block(
                    body_slice,
                    unit_path,
                    function,
                    &mut loop_state,
                    defines,
                    contracts,
                    report,
                );
                state.join_with(&loop_state);
                if tokens.get(body_end).is_some_and(|t| t.text == "while")
                    && tokens.get(body_end + 1).is_some_and(|t| t.text == "(")
                    && let Some(close_paren) = matching(tokens, body_end + 1, "(", ")")
                {
                    let cond = &tokens[body_end + 2..close_paren];
                    check_subscripts_in_expr(
                        cond, unit_path, function, state, defines, contracts, report,
                    );
                    i = if tokens.get(close_paren + 1).is_some_and(|t| t.text == ";") {
                        close_paren + 2
                    } else {
                        close_paren + 1
                    };
                } else {
                    i = body_end;
                }
                continue;
            }
            "switch" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let expr = &tokens[i + 2..close_paren];
                    check_subscripts_in_expr(
                        expr, unit_path, function, state, defines, contracts, report,
                    );
                    let body_start = close_paren + 1;
                    let body_end = find_stmt_end(tokens, body_start);
                    let body_slice = &tokens[body_start..body_end];
                    let mut switch_state = state.clone();
                    walk_stmt_or_block(
                        body_slice,
                        unit_path,
                        function,
                        &mut switch_state,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&switch_state);
                    i = body_end;
                    continue;
                }
            }
            "case" => {
                // Skip `case EXPR:` label so the following statements are walked normally.
                if let Some(colon) = tokens[i + 1..].iter().position(|t| t.text == ":") {
                    i += colon + 2;
                    continue;
                }
            }
            "default" if tokens.get(i + 1).is_some_and(|t| t.text == ":") => {
                i += 2;
                continue;
            }
            "{" => {
                if let Some(close) = matching(tokens, i, "{", "}") {
                    let mut inner = state.clone();
                    walk_block(
                        &tokens[i + 1..close],
                        unit_path,
                        function,
                        &mut inner,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&inner);
                    i = close + 1;
                    continue;
                }
            }
            _ => {}
        }

        let end = find_stmt_end(tokens, i);
        let stmt = if end > i && tokens[end - 1].text == ";" {
            &tokens[i..end - 1]
        } else {
            &tokens[i..end]
        };
        analyze_simple_stmt(stmt, unit_path, function, state, defines, contracts, report);
        i = end.max(i + 1);
    }
}

fn walk_stmt_or_block(
    tokens: &[Token],
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    if tokens.len() >= 2
        && tokens[0].text == "{"
        && matching(tokens, 0, "{", "}") == Some(tokens.len() - 1)
    {
        walk_block(
            &tokens[1..tokens.len() - 1],
            unit_path,
            function,
            state,
            defines,
            contracts,
            report,
        );
    } else {
        walk_block(
            tokens, unit_path, function, state, defines, contracts, report,
        );
    }
}

fn seed_param_types(param_tokens: &[Token], state: &mut FlowState) {
    let mut start = 0usize;
    let mut depth = 0usize;
    for i in 0..=param_tokens.len() {
        let is_sep = i == param_tokens.len() || (depth == 0 && param_tokens[i].text == ",");
        if i < param_tokens.len() {
            if param_tokens[i].text == "(" {
                depth += 1;
            } else if param_tokens[i].text == ")" {
                depth = depth.saturating_sub(1);
            }
        }
        if is_sep {
            let slice = &param_tokens[start..i];
            if slice.len() >= 2 && is_ident(&slice[slice.len() - 1].text) {
                let name = slice[slice.len() - 1].text.clone();
                let type_tokens: Vec<&str> = slice[..slice.len() - 1]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect();
                if let Some(base) = base_refinement_for_type(&type_tokens) {
                    state.base_types.insert(name.clone(), base.clone());
                    state.vars.insert(name, base);
                }
            }
            start = i + 1;
        }
    }
}

/// Analyze one or more C translation units `(unit_path, source)` for fixed-size
/// array boundary conditions under `c.array.refinement.v1`.
#[must_use]
pub fn analyze_c_units_array_bounds(units: &[(String, String)]) -> ArrayBoundsReport {
    analyze_c_units_array_bounds_with_contracts(units, &ArrayBoundsContractTable::default())
}

/// Analyze one or more C translation units using explicit `quant #bounds`
/// contracts (from `#import std.contract.bounds;` / `--contracts`).
#[must_use]
pub fn analyze_c_units_array_bounds_with_contracts(
    units: &[(String, String)],
    contracts: &ArrayBoundsContractTable,
) -> ArrayBoundsReport {
    let mut report = ArrayBoundsReport {
        verdict: RefinementVerdict::Safe,
        checked_functions: 0,
        checked_arrays: 0,
        checked_accesses: 0,
        safe_accesses: 0,
        unknown_accesses: 0,
        unsafe_accesses: 0,
        diagnostics: Vec::new(),
    };

    for (unit_path, source) in units {
        let defines = extract_integer_defines(source);
        let (tokens, _) = tokenize_with_conditionals(source);

        // Collect file-scope static/global fixed-size arrays (`static char buf[64];`).
        let mut file_arrays: BTreeMap<String, ArrayDecl> = BTreeMap::new();
        let mut idx = 0usize;
        while idx < tokens.len() {
            // Top-level function definition: `NAME ( params ) { body }`.
            if is_ident(&tokens[idx].text)
                && tokens.get(idx + 1).is_some_and(|t| t.text == "(")
                && let Some(close_paren) = matching(&tokens, idx + 1, "(", ")")
                && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
                && let Some(close_brace) = matching(&tokens, close_paren + 1, "{", "}")
            {
                let func_name = tokens[idx].text.clone();
                let param_tokens = &tokens[idx + 2..close_paren];
                let body = &tokens[close_paren + 2..close_brace];
                let mut state = FlowState {
                    arrays: file_arrays.clone(),
                    ..Default::default()
                };
                seed_param_types(param_tokens, &mut state);
                report.checked_functions += 1;
                walk_block(
                    body,
                    unit_path,
                    &func_name,
                    &mut state,
                    &defines,
                    contracts,
                    &mut report,
                );
                idx = close_brace + 1;
                continue;
            }
            // Check file-scope array declaration before semicolon.
            if tokens[idx].text == ";" {
                idx += 1;
                continue;
            }
            let stmt_end = find_stmt_end(&tokens, idx);
            if stmt_end > idx && tokens[stmt_end - 1].text == ";" {
                let stmt = &tokens[idx..stmt_end - 1];
                if let Some((name, decl, _)) = try_parse_array_decl(stmt, &defines) {
                    file_arrays.insert(name, decl);
                    report.checked_arrays += 1;
                }
                idx = stmt_end;
                continue;
            }
            idx += 1;
        }
    }

    report.diagnostics.sort();
    report.diagnostics.dedup();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proves_const_loop_guard_sizeof_and_bitmask_safe() {
        let src = r#"
#define BUF_LEN 64
void ok_patterns(int idx, unsigned int u, uint8_t byte) {
    char buf[BUF_LEN];
    int table[256];
    int i;

    buf[0] = 'a';
    buf[sizeof(buf) - 1] = '\0';
    table[byte] = 1;
    buf[u & 63] = 'b';
    buf[u % 64] = 'c';

    for (i = 0; i < BUF_LEN; i++) {
        buf[i] = 0;
    }
    if (idx >= 0 && idx < BUF_LEN) {
        buf[idx] = 'd';
    }
    if (idx < 0 || idx >= BUF_LEN) {
        return;
    }
    buf[idx] = 'e';
}
"#;
        let report = analyze_c_units_array_bounds(&[("ok.c".into(), src.into())]);
        assert_eq!(
            report.verdict,
            RefinementVerdict::Safe,
            "all guarded accesses must be Safe: {:?}",
            report.diagnostics
        );
        assert_eq!(report.safe_accesses, 8);
        assert_eq!(report.unsafe_accesses, 0);
        assert_eq!(report.unknown_accesses, 0);
    }

    #[test]
    fn detects_off_by_one_and_negative_index_unsafe() {
        let src = r#"
void bad_patterns(void) {
    char buf[16];
    buf[16] = '\0';
    buf[sizeof(buf)] = '\0';
    buf[-1] = 'x';
}
"#;
        let report = analyze_c_units_array_bounds(&[("bad.c".into(), src.into())]);
        assert_eq!(report.verdict, RefinementVerdict::Unsafe);
        assert_eq!(report.unsafe_accesses, 3);
        assert_eq!(report.safe_accesses, 0);
    }

    #[test]
    fn keeps_unguarded_snprintf_and_unbounded_index_unknown_fail_closed() {
        let src = r#"
void unguarded(int idx) {
    char buf[32];
    int n = snprintf(buf, sizeof(buf), "hi");
    buf[n] = '\0';
    buf[idx] = 'x';
}
"#;
        let report = analyze_c_units_array_bounds(&[("unknown.c".into(), src.into())]);
        assert_eq!(report.verdict, RefinementVerdict::Unknown);
        assert_eq!(report.unknown_accesses, 2);
        assert_eq!(report.unsafe_accesses, 0);
    }

    #[test]
    fn quant_bounds_contract_refines_strnlen_while_keeping_snprintf_unknown() {
        let qv = r#"
module contract;
#import std.contract.bounds;

extern fn strnlen(s: ptr<const, u8>, maxlen: usize) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_le #maxlen;
};

extern fn fread(ptr: ptr<mut, u8>, size: usize, nmemb: usize, stream: ptr<mut, u8>) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_le #nmemb;
};

extern fn strftime(s: ptr<mut, u8>, max: usize, fmt: ptr<const, u8>, tm: ptr<const, u8>) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_lt #max;
};

extern fn read(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_signed_le #count;
};

extern fn encode_out(dst: ptr<mut, u8>, dlen: usize, olen: ptr<mut, usize>, src: ptr<const, u8>, slen: usize) -> i32
contract {
    requires array_bounds_contract_v1;
    quant #bounds out_le #olen, #dlen;
};
"#;
        let contracts =
            qcore_contract::array_bounds_contract::load_array_bounds_contracts(&BTreeMap::from([
                ("test_bounds.qv".into(), qv.into()),
            ]))
            .unwrap();
        let src = r#"
void bounded_call(const char *src) {
    char buf[32];
    size_t n = strnlen(src, sizeof(buf) - 1);
    buf[n] = '\0';
}
"#;
        let ok = analyze_c_units_array_bounds_with_contracts(
            &[("strnlen.c".into(), src.into())],
            &contracts,
        );
        assert_eq!(
            ok.verdict,
            RefinementVerdict::Safe,
            "strnlen(src, sizeof(buf) - 1) must be proved Safe via quant #bounds: {:?}",
            ok.diagnostics
        );

        let posix_and_out = r#"
void posix_patterns(int fd, void *f, const void *tm, const unsigned char *h) {
    char buf[64];
    char out[256];
    size_t olen = 0;
    size_t n = fread(buf, 1, sizeof(buf) - 1, f);
    buf[n] = '\0';
    size_t t = strftime(buf, sizeof(buf), "%Y", tm);
    buf[t] = '\0';
    ssize_t r = read(fd, buf, sizeof(buf) - 1);
    if (r <= 0) {
        return;
    }
    buf[r] = '\0';
    encode_out(out, sizeof(out) - 1, &olen, h, 32);
    out[olen] = '\0';
}
"#;
        let ok2 = analyze_c_units_array_bounds_with_contracts(
            &[("posix.c".into(), posix_and_out.into())],
            &contracts,
        );
        assert_eq!(
            ok2.verdict,
            RefinementVerdict::Safe,
            "fread/strftime/guarded-read/out_le must be proved Safe: {:?}",
            ok2.diagnostics
        );

        // Unguarded `read` can return -1 -> must stay Unknown (fail-closed)!
        let unguarded_read = r#"
void bad_read(int fd) {
    char buf[64];
    ssize_t r = read(fd, buf, sizeof(buf) - 1);
    buf[r] = '\0';
}
"#;
        let unk = analyze_c_units_array_bounds_with_contracts(
            &[("unguarded_read.c".into(), unguarded_read.into())],
            &contracts,
        );
        assert_eq!(unk.verdict, RefinementVerdict::Unknown);
    }

    #[test]
    fn proves_clamp_switch_ternary_mul_cast_break_and_post_for_safe() {
        let src = r#"
void refined_idioms(size_t len, uint32_t value, int kind, const char *s, size_t n) {
    char buf[32];
    char hex_out[64];
    int tbl[256];
    int pair[2];

    /* 1. Clamp-in-place inside switch/case */
    switch (kind) {
    case 1:
        if (len > sizeof(buf) - 1) {
            len = sizeof(buf) - 1;
        }
        buf[len] = '\0';
        break;
    default:
        break;
    }

    /* 2. Positive-constant scaling `i * 2` and `i * 2 + 1` */
    for (size_t i = 0; i < 32; i++) {
        hex_out[i * 2] = '0';
        hex_out[i * 2 + 1] = '1';
    }

    /* 3. Ternary branch join */
    pair[kind < 0 ? 0 : 1] = 1;

    /* 4. Unsigned byte cast `(unsigned char)` -> [0, 255] */
    int v = tbl[(unsigned char) s[0]];
    (void) v;

    /* 5. Pure loop-exit `break` guard */
    while (n > 0) {
        int m = kind;
        if (m <= 0 || m >= sizeof(buf)) {
            break;
        }
        buf[m] = '\0';
        n--;
    }

    /* 6. Post-`for` NUL termination */
    if (len < sizeof(buf)) {
        size_t j;
        for (j = 0; j < len && s[j] != '\0'; j++) {
            buf[j] = s[j];
        }
        buf[j] = '\0';
    }

    /* 7. While-exit narrowing + scaling */
    char digits[201];
    while (value >= 100) {
        int k = (value % 100) * 2;
        digits[k] = 'a';
        digits[k + 1] = 'b';
        value /= 100;
    }
    if (value < 10) {
        buf[value] = '0';
    } else {
        int k2 = value * 2;
        digits[k2] = 'a';
        digits[k2 + 1] = 'b';
    }
}
"#;
        let report = analyze_c_units_array_bounds(&[("refined.c".into(), src.into())]);
        assert_eq!(
            report.verdict,
            RefinementVerdict::Safe,
            "expected all refined idioms to prove Safe, got: {:?}",
            report.diagnostics
        );
        assert_eq!(report.unsafe_accesses, 0);
        assert_eq!(report.unknown_accesses, 0);
    }
}
