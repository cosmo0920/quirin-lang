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

//! C translation-unit value-overflow audit pass backed by
//! `qcore_core::value_refinement::{BaseRefinementType, ValueRefinementType}`
//! and `crate::composable_syntax`.
//!
//! Tracks fixed-width integer declarations, constant initializers, `if`-guard
//! range narrowings (`>=`, `>`, `<=`, `<`, `!= 0`), and checks binary
//! arithmetic (`+`, `-`, `*`, `/`, `<<`) plus narrowing assignments/casts
//! fail-closed (`Safe < Unknown < Unsafe`).

use std::collections::BTreeMap;

use qcore_contract::array_bounds_contract::ArrayBoundsContractTable;
use qcore_core::array_refinement::RefinementVerdict;
use qcore_core::value_refinement::{
    DerivedRefinementType, IntDomain, OverflowKind, OverflowVerdict, ValueInterval,
    ValueRefinementType,
};

use crate::composable_syntax::{SyntaxBudget, is_c_non_keyword_ident, strip_outer_parens_in};
use crate::legacy_c::{Token, matching, tokenize_with_conditionals};

/// One diagnostic emitted by [`analyze_c_units_value_overflow`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ValueOverflowDiagnostic {
    pub unit_path: String,
    pub function: String,
    pub line: usize,
    pub verdict: RefinementVerdict,
    pub kind: Option<OverflowKind>,
    pub operation: String,
    pub reason: String,
}

/// Aggregate report returned by [`analyze_c_units_value_overflow`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueOverflowReport {
    pub verdict: RefinementVerdict,
    pub checked_functions: usize,
    pub checked_ops: usize,
    pub safe_ops: usize,
    pub unknown_ops: usize,
    pub unsafe_ops: usize,
    pub diagnostics: Vec<ValueOverflowDiagnostic>,
}

/// Analyze a set of C translation units `(unit_path, source)` for integer
/// arithmetic overflows, division-by-zero, invalid shifts, and narrowing
/// truncation using [`ValueRefinementType`] with no external bounds contracts.
#[must_use]
pub fn analyze_c_units_value_overflow(units: &[(String, String)]) -> ValueOverflowReport {
    analyze_c_units_value_overflow_with_contracts(units, &ArrayBoundsContractTable::default())
}

/// Analyze a set of C translation units `(unit_path, source)` for integer
/// arithmetic overflows using [`ValueRefinementType`] composed with shared
/// `quant #bounds` contracts from [`ArrayBoundsContractTable`]
/// (`quirin-bounds-provider-*`).
#[must_use]
pub fn analyze_c_units_value_overflow_with_contracts(
    units: &[(String, String)],
    contracts: &ArrayBoundsContractTable,
) -> ValueOverflowReport {
    let mut report = ValueOverflowReport {
        verdict: RefinementVerdict::Safe,
        checked_functions: 0,
        checked_ops: 0,
        safe_ops: 0,
        unknown_ops: 0,
        unsafe_ops: 0,
        diagnostics: Vec::new(),
    };

    for (unit_path, source) in units {
        let (tokens, _) = tokenize_with_conditionals(source);
        let mut idx = 0usize;
        while idx < tokens.len() {
            if is_c_non_keyword_ident(&tokens[idx].text)
                && tokens.get(idx + 1).is_some_and(|t| t.text == "(")
                && let Some(close_paren) = matching(&tokens, idx + 1, "(", ")")
                && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
                && let Some(close_brace) = matching(&tokens, close_paren + 1, "{", "}")
            {
                let func_name = tokens[idx].text.clone();
                let ret_domain = parse_leading_return_domain(&tokens, idx);
                let params = parse_params(&tokens[idx + 2..close_paren]);
                let body = &tokens[close_paren + 2..close_brace];
                report.checked_functions += 1;
                analyze_function_body(
                    unit_path,
                    &func_name,
                    ret_domain,
                    params,
                    body,
                    contracts,
                    &mut report,
                );
                idx = close_brace + 1;
                continue;
            }
            idx += 1;
        }
    }

    report.diagnostics.sort();
    report.diagnostics.dedup();
    report
}

fn parse_leading_return_domain(tokens: &[Token], fn_idx: usize) -> Option<IntDomain> {
    let start = fn_idx.saturating_sub(4);
    let mut slice_start = fn_idx;
    for i in (start..fn_idx).rev() {
        if matches!(tokens[i].text.as_str(), ";" | "}" | "{") {
            break;
        }
        slice_start = i;
    }
    let prefix: Vec<&str> = tokens[slice_start..fn_idx]
        .iter()
        .map(|t| t.text.as_str())
        .collect();
    if prefix.contains(&"*") {
        return None;
    }
    parse_int_domain(&prefix)
}

fn parse_int_domain(words: &[&str]) -> Option<IntDomain> {
    if words.contains(&"*") {
        return None;
    }
    let core: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| {
            !matches!(
                *w,
                "const" | "static" | "extern" | "inline" | "volatile" | "register"
            )
        })
        .collect();
    match core.as_slice() {
        ["int8_t"] | ["signed", "char"] => Some(IntDomain::I8),
        ["uint8_t"] | ["unsigned", "char"] => Some(IntDomain::U8),
        ["int16_t"]
        | ["short"]
        | ["short", "int"]
        | ["signed", "short"]
        | ["signed", "short", "int"] => Some(IntDomain::I16),
        ["uint16_t"] | ["unsigned", "short"] | ["unsigned", "short", "int"] => Some(IntDomain::U16),
        ["int32_t"] | ["int"] | ["signed"] | ["signed", "int"] => Some(IntDomain::I32),
        ["uint32_t"] | ["unsigned"] | ["unsigned", "int"] => Some(IntDomain::U32),
        ["int64_t"] | ["long", "long"] | ["long", "long", "int"] | ["signed", "long", "long"] => {
            Some(IntDomain::I64)
        }
        ["uint64_t"] | ["unsigned", "long", "long"] | ["unsigned", "long", "long", "int"] => {
            Some(IntDomain::U64)
        }
        _ => None,
    }
}

fn parse_params(param_tokens: &[Token]) -> BTreeMap<String, ValueRefinementType> {
    let mut env = BTreeMap::new();
    let Ok(ranges) = crate::composable_syntax::split_balanced_ranges(
        param_tokens,
        |t| t.text.as_str(),
        SyntaxBudget::default(),
    ) else {
        return env;
    };
    for (start, end) in ranges {
        let slice = &param_tokens[start..end];
        if slice.len() < 2 {
            continue;
        }
        let Some(last) = slice.last() else {
            continue;
        };
        if !is_c_non_keyword_ident(&last.text) {
            continue;
        }
        let type_words: Vec<&str> = slice[..slice.len() - 1]
            .iter()
            .map(|t| t.text.as_str())
            .collect();
        if let Some(domain) = parse_int_domain(&type_words) {
            env.insert(last.text.clone(), ValueRefinementType::of_domain(domain));
        }
    }
    env
}

fn analyze_function_body(
    unit_path: &str,
    func_name: &str,
    ret_domain: Option<IntDomain>,
    mut env: BTreeMap<String, ValueRefinementType>,
    body: &[Token],
    contracts: &ArrayBoundsContractTable,
    report: &mut ValueOverflowReport,
) {
    walk_block(
        unit_path, func_name, ret_domain, body, &mut env, contracts, report,
    );
}

fn walk_block(
    unit_path: &str,
    func_name: &str,
    ret_domain: Option<IntDomain>,
    tokens: &[Token],
    env: &mut BTreeMap<String, ValueRefinementType>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ValueOverflowReport,
) {
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens[i].text == "if"
            && tokens.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close_cond) = matching(tokens, i + 1, "(", ")")
        {
            let cond = &tokens[i + 2..close_cond];
            let mut then_env = env.clone();
            apply_if_guards(cond, &mut then_env);

            let body_start = close_cond + 1;
            let (then_returns, next_after_then) =
                if tokens.get(body_start).is_some_and(|t| t.text == "{")
                    && let Some(close_then) = matching(tokens, body_start, "{", "}")
                {
                    let then_slice = &tokens[body_start + 1..close_then];
                    walk_block(
                        unit_path,
                        func_name,
                        ret_domain,
                        then_slice,
                        &mut then_env,
                        contracts,
                        report,
                    );
                    (block_always_exits(then_slice), close_then + 1)
                } else if let Some(semi) = find_top_level_semi(tokens, body_start) {
                    let then_slice = &tokens[body_start..semi];
                    analyze_statement(
                        unit_path,
                        func_name,
                        ret_domain,
                        then_slice,
                        &mut then_env,
                        contracts,
                        report,
                    );
                    (block_always_exits(then_slice), semi + 1)
                } else {
                    (false, tokens.len())
                };

            if tokens
                .get(next_after_then)
                .is_some_and(|t| t.text == "else")
            {
                let else_start = next_after_then + 1;
                let mut else_env = env.clone();
                if tokens.get(else_start).is_some_and(|t| t.text == "{")
                    && let Some(close_else) = matching(tokens, else_start, "{", "}")
                {
                    walk_block(
                        unit_path,
                        func_name,
                        ret_domain,
                        &tokens[else_start + 1..close_else],
                        &mut else_env,
                        contracts,
                        report,
                    );
                    join_envs(env, &then_env, &else_env);
                    i = close_else + 1;
                    continue;
                } else if let Some(semi) = find_top_level_semi(tokens, else_start) {
                    analyze_statement(
                        unit_path,
                        func_name,
                        ret_domain,
                        &tokens[else_start..semi],
                        &mut else_env,
                        contracts,
                        report,
                    );
                    join_envs(env, &then_env, &else_env);
                    i = semi + 1;
                    continue;
                }
            }
            if then_returns {
                apply_negated_if_guard(cond, env);
            } else {
                let base_env = env.clone();
                join_envs(env, &then_env, &base_env);
            }
            i = next_after_then;
            continue;
        }

        if tokens[i].text == "{"
            && let Some(close) = matching(tokens, i, "{", "}")
        {
            let mut inner_env = env.clone();
            walk_block(
                unit_path,
                func_name,
                ret_domain,
                &tokens[i + 1..close],
                &mut inner_env,
                contracts,
                report,
            );
            i = close + 1;
            continue;
        }

        if let Some(semi) = find_top_level_semi(tokens, i) {
            analyze_statement(
                unit_path,
                func_name,
                ret_domain,
                &tokens[i..semi],
                env,
                contracts,
                report,
            );
            i = semi + 1;
        } else {
            break;
        }
    }
}

fn block_always_exits(tokens: &[Token]) -> bool {
    tokens
        .iter()
        .any(|t| matches!(t.text.as_str(), "return" | "goto"))
}

fn apply_negated_if_guard(cond: &[Token], env: &mut BTreeMap<String, ValueRefinementType>) {
    let Ok(slice) = strip_outer_parens_in(cond, |t| t.text.as_str(), SyntaxBudget::default())
    else {
        return;
    };
    let texts: Vec<&str> = slice.iter().map(|t| t.text.as_str()).collect();
    let parsed = match texts.as_slice() {
        [var, "<=", rest @ ..] | [var, "<", "=", rest @ ..] => {
            parse_int_lit(rest).and_then(|c| c.checked_add(1)).map(|c| {
                (
                    *var,
                    ValueInterval {
                        lo: Some(c),
                        hi: None,
                    },
                )
            })
        }
        [var, "<", rest @ ..] => parse_int_lit(rest).map(|c| {
            (
                *var,
                ValueInterval {
                    lo: Some(c),
                    hi: None,
                },
            )
        }),
        [var, ">=", rest @ ..] | [var, ">", "=", rest @ ..] => {
            parse_int_lit(rest).and_then(|c| c.checked_sub(1)).map(|c| {
                (
                    *var,
                    ValueInterval {
                        lo: None,
                        hi: Some(c),
                    },
                )
            })
        }
        [var, ">", rest @ ..] => parse_int_lit(rest).map(|c| {
            (
                *var,
                ValueInterval {
                    lo: None,
                    hi: Some(c),
                },
            )
        }),
        _ => None,
    };
    if let Some((var, guard)) = parsed
        && let Some(cur) = env.get(var).copied()
    {
        env.insert(var.to_owned(), cur.narrow_derived(guard));
    }
}

fn join_envs(
    target: &mut BTreeMap<String, ValueRefinementType>,
    a: &BTreeMap<String, ValueRefinementType>,
    b: &BTreeMap<String, ValueRefinementType>,
) {
    let keys: Vec<String> = target.keys().cloned().collect();
    for key in keys {
        if let (Some(va), Some(vb)) = (a.get(&key), b.get(&key))
            && let Some(joined) = va.join_derived(vb)
        {
            target.insert(key, joined);
        }
    }
}

fn find_top_level_semi(tokens: &[Token], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(start) {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            ";" if depth == 0 => return Some(idx),
            _ => {}
        }
    }
    None
}

fn apply_if_guards(cond: &[Token], env: &mut BTreeMap<String, ValueRefinementType>) {
    // Split top-level `&&` conjuncts.
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < cond.len() {
        match cond[i].text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "&" if depth == 0 && cond.get(i + 1).is_some_and(|t| t.text == "&") => {
                apply_single_guard(&cond[start..i], env);
                i += 2;
                start = i;
                continue;
            }
            "&&" if depth == 0 => {
                apply_single_guard(&cond[start..i], env);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    apply_single_guard(&cond[start..], env);
}

fn apply_single_guard(tokens: &[Token], env: &mut BTreeMap<String, ValueRefinementType>) {
    let Ok(slice) = strip_outer_parens_in(tokens, |t| t.text.as_str(), SyntaxBudget::default())
    else {
        return;
    };
    let texts: Vec<&str> = slice.iter().map(|t| t.text.as_str()).collect();
    // Handle `var >= C`, `var > C`, `var <= C`, `var < C`, `var == C`.
    let parsed = match texts.as_slice() {
        [var, ">", "=", rest @ ..] => parse_int_lit(rest).map(|c| {
            (
                *var,
                ValueInterval {
                    lo: Some(c),
                    hi: None,
                },
            )
        }),
        [var, ">=", rest @ ..] => parse_int_lit(rest).map(|c| {
            (
                *var,
                ValueInterval {
                    lo: Some(c),
                    hi: None,
                },
            )
        }),
        [var, ">", rest @ ..] => parse_int_lit(rest).and_then(|c| c.checked_add(1)).map(|c| {
            (
                *var,
                ValueInterval {
                    lo: Some(c),
                    hi: None,
                },
            )
        }),
        [var, "<", "=", rest @ ..] => parse_int_lit(rest).map(|c| {
            (
                *var,
                ValueInterval {
                    lo: None,
                    hi: Some(c),
                },
            )
        }),
        [var, "<=", rest @ ..] => parse_int_lit(rest).map(|c| {
            (
                *var,
                ValueInterval {
                    lo: None,
                    hi: Some(c),
                },
            )
        }),
        [var, "<", rest @ ..] => parse_int_lit(rest).and_then(|c| c.checked_sub(1)).map(|c| {
            (
                *var,
                ValueInterval {
                    lo: None,
                    hi: Some(c),
                },
            )
        }),
        [var, "=", "=", rest @ ..] | [var, "==", rest @ ..] => {
            parse_int_lit(rest).map(|c| (*var, ValueInterval::exact(c)))
        }
        _ => None,
    };
    if let Some((var, guard)) = parsed
        && let Some(cur) = env.get(var).copied()
    {
        env.insert(var.to_owned(), cur.narrow_derived(guard));
    }
}

fn analyze_statement(
    unit_path: &str,
    func_name: &str,
    ret_domain: Option<IntDomain>,
    stmt: &[Token],
    env: &mut BTreeMap<String, ValueRefinementType>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ValueOverflowReport,
) {
    if stmt.is_empty() {
        return;
    }
    let line = stmt[0].line;
    if stmt[0].text == "return" {
        if let Some(domain) = ret_domain
            && stmt.len() > 1
        {
            let _ = eval_and_check_expr(
                unit_path,
                func_name,
                line,
                &stmt[1..],
                domain,
                env,
                contracts,
                report,
            );
        }
        return;
    }
    // Look for top-level `=` assignment/declaration.
    if let Some(eq_pos) = find_top_level_assign(stmt) {
        let lhs = &stmt[..eq_pos];
        let rhs = &stmt[eq_pos + 1..];
        if lhs.is_empty() || rhs.is_empty() {
            return;
        }
        // Declaration with initializer: `<type...> <name> = <rhs>`
        if lhs.len() >= 2
            && is_c_non_keyword_ident(&lhs[lhs.len() - 1].text)
            && let Some(domain) = parse_int_domain(
                &lhs[..lhs.len() - 1]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<Vec<_>>(),
            )
        {
            let name = lhs[lhs.len() - 1].text.clone();
            let val = eval_and_check_expr(
                unit_path, func_name, line, rhs, domain, env, contracts, report,
            );
            env.insert(name, val);
            return;
        }
        // Assignment to existing refined variable: `<name> = <rhs>`
        if lhs.len() == 1
            && let Some(existing) = env.get(&lhs[0].text).copied()
        {
            let val = eval_and_check_expr(
                unit_path,
                func_name,
                line,
                rhs,
                existing.domain(),
                env,
                contracts,
                report,
            );
            env.insert(lhs[0].text.clone(), val);
        }
        return;
    }
    // Uninitialized declaration: `<type...> <name>`
    if stmt.len() >= 2 && is_c_non_keyword_ident(&stmt[stmt.len() - 1].text) {
        let type_words: Vec<&str> = stmt[..stmt.len() - 1]
            .iter()
            .map(|t| t.text.as_str())
            .collect();
        if let Some(domain) = parse_int_domain(&type_words) {
            env.insert(
                stmt[stmt.len() - 1].text.clone(),
                ValueRefinementType::of_domain(domain),
            );
        }
    }
}

fn find_top_level_assign(tokens: &[Token]) -> Option<usize> {
    let mut depth = 0usize;
    for (i, tok) in tokens.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "=" if depth == 0 => {
                let prev_is_op = i > 0
                    && matches!(
                        tokens[i - 1].text.as_str(),
                        "=" | "!" | "<" | ">" | "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"
                    );
                let next_is_eq = tokens.get(i + 1).is_some_and(|t| t.text == "=");
                if !prev_is_op && !next_is_eq {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn eval_and_check_expr(
    unit_path: &str,
    func_name: &str,
    line: usize,
    expr: &[Token],
    target: IntDomain,
    env: &BTreeMap<String, ValueRefinementType>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ValueOverflowReport,
) -> ValueRefinementType {
    let Ok(slice) = strip_outer_parens_in(expr, |t| t.text.as_str(), SyntaxBudget::default())
    else {
        return ValueRefinementType::of_domain(target);
    };
    if slice.len() >= 3
        && is_c_non_keyword_ident(&slice[0].text)
        && slice[1].text == "("
        && matching(slice, 1, "(", ")") == Some(slice.len() - 1)
        && let Some((lo, hi)) = contracts.ret_value_interval_of(&slice[0].text)
    {
        let iv = ValueInterval { lo, hi };
        let v = ValueRefinementType::check_interval(target, iv, OverflowKind::NarrowingTruncation);
        record_verdict(
            unit_path,
            func_name,
            line,
            v,
            &format!("call `{}` return in {target:?}", slice[0].text),
            report,
        );
        return match v {
            OverflowVerdict::Safe => ValueRefinementType::of_domain(target).narrow(iv),
            _ => ValueRefinementType::of_domain(target),
        };
    }
    let texts: Vec<&str> = slice.iter().map(|t| t.text.as_str()).collect();
    if let Some(lit) = parse_int_lit(&texts) {
        let v = ValueRefinementType::check_interval(
            target,
            ValueInterval::exact(lit),
            OverflowKind::NarrowingTruncation,
        );
        record_verdict(unit_path, func_name, line, v, "literal", report);
        return match v {
            OverflowVerdict::Safe => ValueRefinementType::exact(target, lit),
            _ => ValueRefinementType::of_domain(target),
        };
    }
    if slice.len() == 1
        && let Some(var_ty) = env.get(&slice[0].text).copied()
    {
        if var_ty.domain() != target {
            let (v, cast_ty) = var_ty.check_cast(target);
            record_verdict(
                unit_path,
                func_name,
                line,
                v,
                &format!("narrowing cast of `{}`", slice[0].text),
                report,
            );
            return cast_ty;
        }
        return var_ty;
    }
    // Find a top-level binary arithmetic operator (`+`, `-`, `*`, `/`, `<<`).
    if let Some((op_pos, op_len, op_str)) = find_binary_arith_op(slice) {
        let lhs = eval_operand(&slice[..op_pos], env);
        let rhs = eval_operand(&slice[op_pos + op_len..], env);
        let (verdict, res_ty) = match op_str {
            "+" => ValueRefinementType::check_add(lhs, rhs, target),
            "-" => ValueRefinementType::check_sub(lhs, rhs, target),
            "*" => ValueRefinementType::check_mul(lhs, rhs, target),
            "/" => (
                ValueRefinementType::check_div(lhs, rhs, target),
                ValueRefinementType::of_domain(target),
            ),
            "<<" => (
                ValueRefinementType::check_shl(lhs, rhs, target),
                ValueRefinementType::of_domain(target),
            ),
            _ => (
                OverflowVerdict::Unknown,
                ValueRefinementType::of_domain(target),
            ),
        };
        record_verdict(
            unit_path,
            func_name,
            line,
            verdict,
            &format!("`{op_str}` in {target:?}"),
            report,
        );
        return res_ty;
    }
    ValueRefinementType::of_domain(target)
}

fn eval_operand(tokens: &[Token], env: &BTreeMap<String, ValueRefinementType>) -> ValueInterval {
    let Ok(slice) = strip_outer_parens_in(tokens, |t| t.text.as_str(), SyntaxBudget::default())
    else {
        return ValueInterval::top();
    };
    let texts: Vec<&str> = slice.iter().map(|t| t.text.as_str()).collect();
    if let Some(lit) = parse_int_lit(&texts) {
        return ValueInterval::exact(lit);
    }
    if slice.len() == 1
        && let Some(var_ty) = env.get(&slice[0].text)
    {
        return var_ty.interval();
    }
    ValueInterval::top()
}

fn find_binary_arith_op(tokens: &[Token]) -> Option<(usize, usize, &'static str)> {
    let mut depth = 0usize;
    let mut mul_div = None;
    let mut shift = None;
    for (i, tok) in tokens.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "+" if depth == 0 && i > 0 => return Some((i, 1, "+")),
            "-" if depth == 0 && i > 0 => return Some((i, 1, "-")),
            "*" if depth == 0 && i > 0 && mul_div.is_none() => mul_div = Some((i, 1, "*")),
            "/" if depth == 0 && i > 0 && mul_div.is_none() => mul_div = Some((i, 1, "/")),
            "<<" if depth == 0 && i > 0 && shift.is_none() => shift = Some((i, 1, "<<")),
            "<" if depth == 0
                && i > 0
                && tokens.get(i + 1).is_some_and(|t| t.text == "<")
                && shift.is_none() =>
            {
                shift = Some((i, 2, "<<"));
            }
            _ => {}
        }
    }
    mul_div.or(shift)
}

fn parse_int_lit(texts: &[&str]) -> Option<i128> {
    match texts {
        [digits] => parse_unsigned_or_hex(digits),
        ["-", digits] => parse_unsigned_or_hex(digits).and_then(i128::checked_neg),
        ["+", digits] => parse_unsigned_or_hex(digits),
        _ => None,
    }
}

fn parse_unsigned_or_hex(tok: &str) -> Option<i128> {
    let trimmed = tok.trim_end_matches(['u', 'U', 'l', 'L']);
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        i128::from_str_radix(hex, 16).ok()
    } else {
        trimmed.parse::<i128>().ok()
    }
}

fn record_verdict(
    unit_path: &str,
    func_name: &str,
    line: usize,
    verdict: OverflowVerdict,
    operation: &str,
    report: &mut ValueOverflowReport,
) {
    report.checked_ops += 1;
    let rv = verdict.to_refinement_verdict();
    report.verdict = report.verdict.join(rv);
    match verdict {
        OverflowVerdict::Safe => report.safe_ops += 1,
        OverflowVerdict::Unknown => {
            report.unknown_ops += 1;
            report.diagnostics.push(ValueOverflowDiagnostic {
                unit_path: unit_path.to_owned(),
                function: func_name.to_owned(),
                line,
                verdict: RefinementVerdict::Unknown,
                kind: None,
                operation: operation.to_owned(),
                reason: format!("{operation}: overflow freedom unproved"),
            });
        }
        OverflowVerdict::Unsafe(kind) => {
            report.unsafe_ops += 1;
            report.diagnostics.push(ValueOverflowDiagnostic {
                unit_path: unit_path.to_owned(),
                function: func_name.to_owned(),
                line,
                verdict: RefinementVerdict::Unsafe,
                kind: Some(kind),
                operation: operation.to_owned(),
                reason: format!("{operation}: definite {kind:?}"),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proves_guarded_and_constant_arithmetic_safe() {
        let src = r#"
uint8_t add_const(void) {
    uint8_t a = 100;
    uint8_t b = 155;
    uint8_t c = a + b;
    return c;
}

int32_t guarded_inc(int32_t x) {
    if (x >= 0 && x <= 1000) {
        int32_t y = x + 500;
        return y;
    }
    return 0;
}
"#;
        let report = analyze_c_units_value_overflow(&[("safe.c".into(), src.into())]);
        assert_eq!(
            report.verdict,
            RefinementVerdict::Safe,
            "{:?}",
            report.diagnostics
        );
        assert_eq!(report.checked_functions, 2);
        assert_eq!(report.unsafe_ops, 0);
        assert_eq!(report.unknown_ops, 0);
    }

    #[test]
    fn detects_definite_overflow_div_zero_and_invalid_shift_unsafe() {
        let src = r#"
uint8_t wrap_u8(void) {
    uint8_t a = 200;
    uint8_t b = 100;
    uint8_t c = a + b;
    return c;
}

int32_t bad_shift_and_div(void) {
    int32_t x = 1;
    int32_t s = x << 32;
    int32_t d = x / 0;
    return s;
}
"#;
        let report = analyze_c_units_value_overflow(&[("unsafe.c".into(), src.into())]);
        assert_eq!(report.verdict, RefinementVerdict::Unsafe);
        assert_eq!(report.unsafe_ops, 3, "{:?}", report.diagnostics);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.kind == Some(OverflowKind::UnsignedWrap))
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.kind == Some(OverflowKind::InvalidShift))
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.kind == Some(OverflowKind::DivisionByZero))
        );
    }

    #[test]
    fn keeps_unrefined_parameter_arithmetic_unknown_fail_closed() {
        let src = r#"
int32_t unrefined_add(int32_t x) {
    return x + 1;
}
"#;
        let report = analyze_c_units_value_overflow(&[("unknown.c".into(), src.into())]);
        assert_eq!(report.verdict, RefinementVerdict::Unknown);
        assert_eq!(report.unknown_ops, 1);
        assert_eq!(report.unsafe_ops, 0);
    }

    #[test]
    fn shared_bounds_provider_contract_proves_guarded_size_cast_and_flags_unguarded() {
        let mut sources = BTreeMap::new();
        sources.insert(
            "shared_bounds.qv".into(),
            r#"module contract;
#import std.contract.bounds;
extern fn parse_size(s: ptr<const, u8>) -> i64
contract {
    requires bounds_contract_v1;
    quant #bounds ret_range -1..9223372036854775807;
};
"#
            .into(),
        );
        let contracts =
            qcore_contract::array_bounds_contract::load_array_bounds_contracts(&sources).unwrap();

        let guarded = r#"
uint64_t ok_parse(const char *s) {
    int64_t n = parse_size(s);
    if (n < 0) {
        return 0;
    }
    uint64_t out = n;
    return out;
}
"#;
        let ok_report = analyze_c_units_value_overflow_with_contracts(
            &[("ok.c".into(), guarded.into())],
            &contracts,
        );
        assert_eq!(
            ok_report.verdict,
            RefinementVerdict::Safe,
            "{:?}",
            ok_report.diagnostics
        );

        let unguarded = r#"
uint64_t bad_parse(const char *s) {
    int64_t n = parse_size(s);
    uint64_t out = n;
    return out;
}
"#;
        let bad_report = analyze_c_units_value_overflow_with_contracts(
            &[("bad.c".into(), unguarded.into())],
            &contracts,
        );
        assert_eq!(bad_report.verdict, RefinementVerdict::Unknown);
    }
}
