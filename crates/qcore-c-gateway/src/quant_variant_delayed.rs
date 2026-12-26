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

//! Card **QV6**: standalone C-gateway delayed-test sealing/unpacking engine for
//! `quant variant`-bearing callees.
//!
//! When a C caller stores the return code of a `quant variant`-bearing callee
//! into a local scalar `rc_var` and performs one or more intervening statements
//! before branching on `rc_var` (`if` or `switch`), the callee's postcondition
//! arms remain **sealed** in a [`SealedPackage`].
//!
//! This module is pure and fail-closed:
//!
//! * [`check_intervening_statement`] certifies that an intervening statement
//!   neither exits early while any arm carries a live obligation, nor touches
//!   the sealed subject variable (strict alias/use protection matching
//!   `QCore.QuantVariant.sealed_alias_release_refuses`), nor mutates or takes
//!   the address of `rc_var`, nor invokes any callee outside
//!   `known_safe_callees`.
//! * [`unpack_if_condition`] reads an `if` condition over `rc_var` using the
//!   exact §C04.13 relation forms (`rc`, `!rc`, `rc OP K`, `K OP rc`) and
//!   intersects both edges with the sealed arms, failing closed on empty or
//!   disagreeing arm sets.
//! * [`unpack_switch_cases`] resolves each `case K:` and the `default:`
//!   complement against the sealed arms, failing closed on duplicates,
//!   ambiguity, infeasible defaults, or missing defaults when uncovered arms
//!   remain.

use std::collections::BTreeSet;

use qcore_schemas::relational_post::{RelationOp, ReturnRelation};

/// The delayed resource-effect fragment attached to one return-code arm of a
/// `quant variant`-bearing callee.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DelayedFragment {
    /// No resource obligation or initialization effect on this arm.
    None,
    /// Custody transfer/acquisition obligation on the subject variable.
    Custody,
    /// Out-parameter initialization obligation on the subject variable.
    Out { nullable: bool },
    /// Plain non-custody write initialization (`resource_written`).
    Written,
}

impl DelayedFragment {
    /// Whether this fragment carries a live resource obligation that must not
    /// be abandoned across an early exit while sealed.
    #[must_use]
    pub const fn has_live_obligation(self) -> bool {
        matches!(self, Self::Custody | Self::Out { .. })
    }
}

/// Specification of a `quant variant`-bearing callee's delayed postcondition
/// arms prior to sealing at a call site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelayedVariantSpec {
    /// Index of the subject argument in the callee's parameter list, if any.
    pub subject_arg_index: Option<usize>,
    /// Return-code relation arms and their corresponding delayed fragments.
    pub arms: Vec<(ReturnRelation, DelayedFragment)>,
}

impl DelayedVariantSpec {
    /// Seal this specification at a call site storing the return code into
    /// `rc_var` with optional `subject_var`.
    #[must_use]
    pub fn seal(&self, rc_var: impl Into<String>, subject_var: Option<String>) -> SealedPackage {
        SealedPackage {
            rc_var: rc_var.into(),
            subject_var,
            arms: self.arms.clone(),
        }
    }
}

/// A sealed delayed-test obligation waiting for `rc_var` to be unpacked by an
/// `if` or `switch` statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedPackage {
    /// Local variable holding the callee's return code.
    pub rc_var: String,
    /// Subject variable protected while the package remains sealed, if any.
    pub subject_var: Option<String>,
    /// Return-code relation arms and their corresponding delayed fragments.
    pub arms: Vec<(ReturnRelation, DelayedFragment)>,
}

impl SealedPackage {
    /// Whether any arm of this sealed package carries a live obligation
    /// (`Custody` or `Out`).
    #[must_use]
    pub fn has_live_obligation(&self) -> bool {
        self.arms.iter().any(|(_, frag)| frag.has_live_obligation())
    }
}

/// Verdict of checking one intervening statement between a sealed call and its
/// unpacking branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterveningVerdict {
    /// Statement is disjoint from the sealed subject, `rc_var` mutations,
    /// early exits, and opaque calls.
    DisjointSafe,
    /// Statement mentions the sealed subject variable (read, write, call
    /// argument, or address-of).
    RefusedAliasTouch(String),
    /// Statement mutates `rc_var` or takes its address.
    RefusedRcMutation(String),
    /// Statement invokes a callee not proven safe in `known_safe_callees`
    /// (including indirect calls).
    RefusedOpaqueCall(String),
    /// Statement contains an early-exit control transfer while a sealed arm
    /// holds a live obligation.
    RefusedEarlyExit(String),
}

impl InterveningVerdict {
    /// Whether the statement is accepted as disjoint and safe.
    #[must_use]
    pub const fn is_safe(&self) -> bool {
        matches!(self, Self::DisjointSafe)
    }
}

/// Unpacked fragments for the true and false edges of an `if` condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelayedUnpackResult {
    pub true_edge: DelayedFragment,
    pub false_edge: DelayedFragment,
}

/// Unpacked fragments for a `switch` statement's explicit `case K:` arms
/// (`Some(K)`) and optional `default:` arm (`None`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchUnpackResult {
    pub cases: Vec<(Option<i64>, DelayedFragment)>,
}

impl SwitchUnpackResult {
    /// Wrap the case list returned by [`unpack_switch_cases`].
    #[must_use]
    pub fn new(cases: Vec<(Option<i64>, DelayedFragment)>) -> Self {
        Self { cases }
    }

    /// Look up the unpacked fragment for an explicit `case value:`.
    #[must_use]
    pub fn case_fragment(&self, value: i64) -> Option<DelayedFragment> {
        self.cases
            .iter()
            .find_map(|(k, frag)| (*k == Some(value)).then_some(*frag))
    }

    /// Look up the unpacked fragment for `default:`, if present.
    #[must_use]
    pub fn default_fragment(&self) -> Option<DelayedFragment> {
        self.cases
            .iter()
            .find_map(|(k, frag)| k.is_none().then_some(*frag))
    }
}

/// Early-exit control-flow keywords refused while any arm holds a live
/// obligation.
const EARLY_EXIT_KEYWORDS: &[&str] = &["return", "goto", "break", "continue"];

/// C keywords that may precede `(` without naming a function callee.
const NON_CALL_KEYWORDS: &[&str] = &[
    "if",
    "else",
    "while",
    "for",
    "switch",
    "return",
    "sizeof",
    "_Alignof",
    "alignof",
    "typeof",
    "__typeof__",
    "__typeof",
    "_Generic",
    "_Static_assert",
    "defined",
];

/// C keywords that never denote a value-ending operand before a single `&`.
const NON_VALUE_KEYWORDS: &[&str] = &[
    "return", "case", "else", "do", "sizeof", "_Alignof", "alignof", "goto",
];

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

fn is_number_or_literal_end(text: &str) -> bool {
    text.bytes()
        .next()
        .is_some_and(|b| b.is_ascii_digit() || b == b'\'' || b == b'"')
}

fn close_of(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => {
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

fn open_of(texts: &[&str], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for index in (0..=close).rev() {
        match texts[index] {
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

/// Strip parentheses enclosing the entire span `[start, end)`.
fn strip_parens(texts: &[&str], mut start: usize, mut end: usize) -> (usize, usize) {
    while end > start + 1 && texts[start] == "(" && close_of(texts, start) == Some(end - 1) {
        start += 1;
        end -= 1;
    }
    (start, end)
}

/// Expand `(start, end)` (inclusive) outward across any directly enclosing
/// balanced `(` ... `)` pairs.
fn expand_enclosing_parens(texts: &[&str], mut start: usize, mut end: usize) -> (usize, usize) {
    while start > 0 && texts[start - 1] == "(" && texts.get(end + 1) == Some(&")") {
        start -= 1;
        end += 1;
    }
    (start, end)
}

/// Whether the `&` run ending immediately before `at` denotes a unary
/// address-of operator (supporting both fused and unfused token streams).
fn has_unary_address_before(texts: &[&str], at: usize) -> bool {
    if at == 0 {
        return false;
    }
    let run = texts[..at]
        .iter()
        .rev()
        .take_while(|tok| **tok == "&")
        .count();
    if run == 0 || run % 2 == 0 {
        return false;
    }
    // If `run >= 3` (e.g. unfused `&& &rc`), the final `&` follows `&&` and is
    // unambiguously unary address-of.
    if run >= 3 {
        return true;
    }
    // Single `&` at `at - 1`: binary bitwise AND only when preceded by a
    // value-ending token (non-keyword identifier, literal, or `]`). A `)`
    // before `&` may close a cast (fail-closed: treated as unary `&`).
    let Some(&prev) = texts.get(at.wrapping_sub(2)) else {
        return true;
    };
    if prev == "]" || is_number_or_literal_end(prev) {
        return false;
    }
    if is_identifier(prev) && !NON_VALUE_KEYWORDS.contains(&prev) {
        return false;
    }
    true
}

/// Whether `texts` has a prefix `++` or `--` immediately before `start`.
fn has_prefix_inc_dec(texts: &[&str], start: usize) -> bool {
    if start >= 1 && matches!(texts[start - 1], "++" | "--") {
        return true;
    }
    if start >= 2
        && ((texts[start - 2] == "+" && texts[start - 1] == "+")
            || (texts[start - 2] == "-" && texts[start - 1] == "-"))
    {
        return true;
    }
    false
}

/// Whether `texts` has a postfix `++` or `--` immediately after `end`.
fn has_postfix_inc_dec(texts: &[&str], end: usize) -> bool {
    if matches!(texts.get(end + 1), Some(&("++" | "--"))) {
        return true;
    }
    matches!(
        (texts.get(end + 1), texts.get(end + 2)),
        (Some(&"+"), Some(&"+")) | (Some(&"-"), Some(&"-"))
    )
}

/// Whether `texts` has an assignment operator (`=`, `+=`, `<<=`, etc., fused
/// or unfused) immediately after `end`. Does not match `==`, `!=`, `<=`, `>=`.
fn has_assignment_after(texts: &[&str], end: usize) -> bool {
    let Some(&next) = texts.get(end + 1) else {
        return false;
    };
    if matches!(
        next,
        "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="
    ) {
        return true;
    }
    if next == "=" {
        // Unfused `==` is a comparison, not an assignment.
        return texts.get(end + 2) != Some(&"=");
    }
    // Unfused two-token compound assignment (`+ =`, `- =`, etc.).
    if matches!(next, "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^")
        && texts.get(end + 2) == Some(&"=")
    {
        return true;
    }
    // Unfused three-token shift-assignment (`< < =`, `> > =`).
    if matches!(
        (next, texts.get(end + 2), texts.get(end + 3)),
        ("<", Some(&"<"), Some(&"=")) | (">", Some(&">"), Some(&"="))
    ) {
        return true;
    }
    false
}

/// Whether `texts[open..=close]` followed by `(` looks like an indirect
/// function call (e.g. `(*fp)(...)` or `get_fn()(...)`) rather than a C cast
/// `(int)(x)` or `(void *)(x)`.
fn looks_like_indirect_call_target(texts: &[&str], open: usize, close: usize) -> bool {
    if close <= open + 1 {
        return false;
    }
    let inner = &texts[open + 1..close];
    // `(*fp)(...)` or `(*a[0])(...)`: starts with `*` followed by an identifier
    // or `(`, unlike a pointer cast `(int *)` where `*` is trailing.
    if inner[0] == "*" && inner.len() >= 2 {
        return true;
    }
    // Contains a call or dereference/subscript/member access inside the group.
    inner
        .iter()
        .any(|tok| matches!(*tok, "(" | "[" | "." | "->"))
}

/// Check a single intervening statement between a sealed call and its
/// unpacking `if` or `switch` test.
///
/// Fails closed on:
/// 1. Early exit (`return`, `goto`, `break`, `continue`) while any arm holds a
///    live obligation (`Custody` or `Out`).
/// 2. Any mention of `pkg.subject_var` (strict alias/use protection).
/// 3. Any mutation or address-of on `pkg.rc_var`.
/// 4. Any function call whose callee is not in `known_safe_callees` (including
///    indirect calls).
#[must_use]
pub fn check_intervening_statement(
    pkg: &SealedPackage,
    stmt_tokens: &[&str],
    known_safe_callees: &BTreeSet<String>,
) -> InterveningVerdict {
    // 1. Early exit while any arm has a live obligation.
    if pkg.has_live_obligation() {
        for &tok in stmt_tokens {
            if EARLY_EXIT_KEYWORDS.contains(&tok) {
                return InterveningVerdict::RefusedEarlyExit(format!(
                    "early exit `{tok}` while sealed package for `{}` has a live obligation",
                    pkg.rc_var
                ));
            }
        }
    }

    // 2. Strict subject alias/use protection.
    if let Some(subject) = &pkg.subject_var
        && stmt_tokens.contains(&subject.as_str())
    {
        return InterveningVerdict::RefusedAliasTouch(format!(
            "intervening statement touches sealed subject `{subject}`"
        ));
    }

    // 3. Mutation or address-of on `pkg.rc_var`.
    for (idx, &tok) in stmt_tokens.iter().enumerate() {
        if tok != pkg.rc_var.as_str() {
            continue;
        }
        let (start, end) = expand_enclosing_parens(stmt_tokens, idx, idx);
        if has_unary_address_before(stmt_tokens, start) {
            return InterveningVerdict::RefusedRcMutation(format!(
                "intervening statement takes address of return-code variable `{}`",
                pkg.rc_var
            ));
        }
        if has_prefix_inc_dec(stmt_tokens, start)
            || has_postfix_inc_dec(stmt_tokens, end)
            || has_assignment_after(stmt_tokens, end)
        {
            return InterveningVerdict::RefusedRcMutation(format!(
                "intervening statement mutates return-code variable `{}`",
                pkg.rc_var
            ));
        }
    }

    // 4. Opaque or indirect function calls.
    for (idx, &tok) in stmt_tokens.iter().enumerate() {
        if stmt_tokens.get(idx + 1) != Some(&"(") {
            continue;
        }
        if is_identifier(tok) && !NON_CALL_KEYWORDS.contains(&tok) {
            if !known_safe_callees.contains(tok) {
                return InterveningVerdict::RefusedOpaqueCall(format!(
                    "intervening call to `{tok}` is not in known_safe_callees"
                ));
            }
        } else if tok == "]" {
            return InterveningVerdict::RefusedOpaqueCall(
                "intervening indirect call through subscript expression".to_string(),
            );
        } else if tok == ")"
            && let Some(open) = open_of(stmt_tokens, idx)
            && looks_like_indirect_call_target(stmt_tokens, open, idx)
        {
            return InterveningVerdict::RefusedOpaqueCall(
                "intervening indirect call through parenthesized target".to_string(),
            );
        }
    }

    InterveningVerdict::DisjointSafe
}

/// Check a sequence of intervening statements in order, returning the first
/// refusal or [`InterveningVerdict::DisjointSafe`] when every statement passes.
#[must_use]
pub fn check_intervening_statements(
    pkg: &SealedPackage,
    stmts: &[&[&str]],
    known_safe_callees: &BTreeSet<String>,
) -> InterveningVerdict {
    for stmt in stmts {
        let verdict = check_intervening_statement(pkg, stmt, known_safe_callees);
        if !verdict.is_safe() {
            return verdict;
        }
    }
    InterveningVerdict::DisjointSafe
}

/// Parse a plain decimal integer constant over `[start, end)`, matching
/// §C04.13 (`relational_post::integer`): optional unary `-` (either separate
/// token or fused), ASCII digits with no leading zero (except `0`), no base
/// prefix or type suffix, fitting in `i32`.
fn parse_integer(texts: &[&str], start: usize, end: usize) -> Option<i64> {
    if start >= end {
        return None;
    }
    let (start, end) = strip_parens(texts, start, end);
    let (negative, digits) = match &texts[start..end] {
        ["-", digits] => (true, *digits),
        [single] => match single.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, *single),
        },
        _ => return None,
    };
    if digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0'))
    {
        return None;
    }
    let magnitude = digits.parse::<i64>().ok()?;
    let value = if negative { -magnitude } else { magnitude };
    i32::try_from(value).ok()?;
    Some(value)
}

/// Whether `[start, end)` (after stripping balanced outer parentheses) is
/// exactly the return-code variable `rc_var`.
fn is_rc_var(texts: &[&str], start: usize, end: usize, rc_var: &str) -> bool {
    if start >= end {
        return false;
    }
    let (start, end) = strip_parens(texts, start, end);
    end == start + 1 && texts[start] == rc_var
}

/// Read a comparison operator at `index` (fused or unfused) as
/// `(RelationOp, token_count)`, matching `relational_post::comparison_at`.
fn comparison_at(texts: &[&str], index: usize) -> Option<(RelationOp, usize)> {
    let two = texts
        .get(index + 1)
        .map(|next| format!("{}{next}", texts[index]));
    if let Some(op) = two.as_deref().and_then(RelationOp::from_c) {
        return Some((op, 2));
    }
    let op = RelationOp::from_c(texts[index])?;
    (!matches!(texts.get(index + 1), Some(&("<" | ">" | "=")))).then_some((op, 1))
}

/// Parse an `if` condition over `rc_var` in the exact §C04.13 forms:
/// `rc`, `!rc`, `rc OP K`, `K OP rc` (with optional enclosing parentheses).
fn parse_rc_condition(rc_var: &str, cond_tokens: &[&str]) -> Option<ReturnRelation> {
    if cond_tokens.is_empty() {
        return None;
    }
    let (start, end) = strip_parens(cond_tokens, 0, cond_tokens.len());
    if cond_tokens[start] == "!" && is_rc_var(cond_tokens, start + 1, end, rc_var) {
        return Some(ReturnRelation::new(RelationOp::Eq, 0));
    }
    if is_rc_var(cond_tokens, start, end, rc_var) {
        return Some(ReturnRelation::new(RelationOp::Ne, 0));
    }
    // Scan for exactly one top-level comparison operator.
    let mut depth = 0usize;
    let mut found = None;
    let mut index = start;
    while index < end {
        match cond_tokens[index] {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            _ if depth > 0 => {}
            "<" | ">" | "-" if matches!(cond_tokens.get(index + 1), Some(&("<" | ">"))) => {
                index += 2;
                continue;
            }
            _ => {
                if let Some((op, width)) = comparison_at(cond_tokens, index) {
                    if found.replace((index, op, width)).is_some() {
                        return None;
                    }
                    index += width;
                    continue;
                }
            }
        }
        index += 1;
    }
    let (at, op, width) = found?;
    if is_rc_var(cond_tokens, start, at, rc_var)
        && let Some(k) = parse_integer(cond_tokens, at + width, end)
    {
        return Some(ReturnRelation::new(op, k));
    }
    if is_rc_var(cond_tokens, at + width, end, rc_var)
        && let Some(k) = parse_integer(cond_tokens, start, at)
    {
        return Some(ReturnRelation::new(op.mirrored(), k));
    }
    None
}

/// Select the unique [`DelayedFragment`] agreed upon by all arms of `arms`
/// whose relation meets `edge`. Fails closed if 0 arms match or if matching
/// arms disagree.
fn select_fragment(
    arms: &[(ReturnRelation, DelayedFragment)],
    edge: ReturnRelation,
    edge_label: &str,
) -> Result<DelayedFragment, String> {
    let mut matching = arms
        .iter()
        .filter(|(rel, _)| rel.meets(edge))
        .map(|(_, frag)| *frag);
    let Some(first) = matching.next() else {
        return Err(format!(
            "{edge_label} ({:?} {}) matches 0 arms of sealed package",
            edge.op, edge.constant
        ));
    };
    for other in matching {
        if other != first {
            return Err(format!(
                "{edge_label} ({:?} {}) is ambiguous: matching arms disagree ({first:?} vs {other:?})",
                edge.op, edge.constant
            ));
        }
    }
    Ok(first)
}

/// Unpack a [`SealedPackage`] at an `if (cond_tokens)` branch.
///
/// Parses `cond_tokens` as `rc`, `!rc`, `rc OP K`, or `K OP rc` into
/// `true_rel` and `false_rel = true_rel.negated()`, then intersects each edge
/// with `pkg.arms`. Fails closed if the condition is unsupported or if either
/// edge matches 0 arms or disagreeing fragments.
pub fn unpack_if_condition(
    pkg: &SealedPackage,
    cond_tokens: &[&str],
) -> Result<DelayedUnpackResult, String> {
    let true_rel = parse_rc_condition(&pkg.rc_var, cond_tokens).ok_or_else(|| {
        format!(
            "unsupported if-condition over `{}`: {:?}",
            pkg.rc_var, cond_tokens
        )
    })?;
    let false_rel = true_rel.negated();
    let true_edge = select_fragment(&pkg.arms, true_rel, "true edge")?;
    let false_edge = select_fragment(&pkg.arms, false_rel, "false edge")?;
    Ok(DelayedUnpackResult {
        true_edge,
        false_edge,
    })
}

/// Whether `rel` holds for at least one mathematical integer not in `excluded`.
///
/// Exact over `Z`: `Eq(k)` holds outside `excluded` iff `k` is not in
/// `excluded`; every other relation (`Ne`, `Lt`, `Le`, `Gt`, `Ge`) is satisfied
/// by infinitely many integers, so removing any finite `excluded` set leaves
/// infinitely many witnesses.
fn relation_has_value_outside(rel: ReturnRelation, excluded: &BTreeSet<i64>) -> bool {
    match rel.op {
        RelationOp::Eq => !excluded.contains(&rel.constant),
        RelationOp::Ne | RelationOp::Lt | RelationOp::Le | RelationOp::Gt | RelationOp::Ge => true,
    }
}

/// Unpack a [`SealedPackage`] at a `switch (rc)` statement with explicit
/// `case_values` and optional `default:` (`has_default`).
///
/// Returns `(Some(k), fragment)` for each `case k:` in `case_values` order,
/// followed by `(None, default_fragment)` when `has_default` is `true`.
///
/// Fails closed if:
/// * `pkg.arms` is empty;
/// * `case_values` contains duplicate values;
/// * any `case k:` matches 0 arms or disagreeing fragments;
/// * uncovered values remain outside `case_values` and `has_default` is `false`;
/// * `has_default` is `true` and the complement matches 0 arms or disagreeing
///   fragments.
pub fn unpack_switch_cases(
    pkg: &SealedPackage,
    case_values: &[i64],
    has_default: bool,
) -> Result<Vec<(Option<i64>, DelayedFragment)>, String> {
    if pkg.arms.is_empty() {
        return Err("sealed package has no arms".to_string());
    }

    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(case_values.len() + usize::from(has_default));

    for &k in case_values {
        if !seen.insert(k) {
            return Err(format!("duplicate switch case value {k}"));
        }
        let edge = ReturnRelation::new(RelationOp::Eq, k);
        let frag = select_fragment(&pkg.arms, edge, &format!("case {k}"))?;
        out.push((Some(k), frag));
    }

    let mut uncovered = pkg
        .arms
        .iter()
        .filter(|(rel, _)| relation_has_value_outside(*rel, &seen))
        .map(|(_, frag)| *frag);

    if has_default {
        let Some(first) = uncovered.next() else {
            return Err("switch default arm is infeasible (0 uncovered arms)".to_string());
        };
        for other in uncovered {
            if other != first {
                return Err(format!(
                    "switch default arm is ambiguous: uncovered arms disagree ({first:?} vs {other:?})"
                ));
            }
        }
        out.push((None, first));
    } else if uncovered.next().is_some() {
        return Err(
            "switch has no default arm while sealed package has uncovered return values"
                .to_string(),
        );
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn safe_callees(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| (*s).to_string()).collect()
    }

    fn eq0_custody_ne0_none() -> SealedPackage {
        SealedPackage {
            rc_var: "rc".to_string(),
            subject_var: Some("p".to_string()),
            arms: vec![
                (
                    ReturnRelation::new(RelationOp::Eq, 0),
                    DelayedFragment::Custody,
                ),
                (
                    ReturnRelation::new(RelationOp::Ne, 0),
                    DelayedFragment::None,
                ),
            ],
        }
    }

    fn eq0_out_ne0_none() -> SealedPackage {
        DelayedVariantSpec {
            subject_arg_index: Some(0),
            arms: vec![
                (
                    ReturnRelation::new(RelationOp::Eq, 0),
                    DelayedFragment::Out { nullable: false },
                ),
                (
                    ReturnRelation::new(RelationOp::Ne, 0),
                    DelayedFragment::None,
                ),
            ],
        }
        .seal("rc", Some("out_ptr".to_string()))
    }

    // ---------------------------------------------------------------------
    // Positive tests: 0, 1, 3 intervening statements + if / switch unpack
    // ---------------------------------------------------------------------

    #[test]
    fn positive_zero_intervening_if_eq_zero() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&["log_debug"]);
        assert_eq!(
            check_intervening_statements(&pkg, &[], &safe),
            InterveningVerdict::DisjointSafe
        );
        let unpacked = unpack_if_condition(&pkg, &["rc", "==", "0"]).expect("unpacks");
        assert_eq!(
            unpacked,
            DelayedUnpackResult {
                true_edge: DelayedFragment::Custody,
                false_edge: DelayedFragment::None,
            }
        );
    }

    #[test]
    fn positive_one_intervening_disjoint_log_if_ne_zero() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&["log_info"]);
        let stmt = &["log_info", "(", "\"called\"", ",", "rc", ")", ";"];
        assert_eq!(
            check_intervening_statement(&pkg, stmt, &safe),
            InterveningVerdict::DisjointSafe
        );
        let unpacked = unpack_if_condition(&pkg, &["rc", "!=", "0"]).expect("unpacks");
        assert_eq!(
            unpacked,
            DelayedUnpackResult {
                true_edge: DelayedFragment::None,
                false_edge: DelayedFragment::Custody,
            }
        );
    }

    #[test]
    fn positive_three_intervening_statements_then_not_rc() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&["log_info", "free"]);
        let s1: &[&str] = &["log_info", "(", "\"step 1\"", ",", "rc", ")", ";"];
        let s2: &[&str] = &["attempts", "+=", "1", ";"];
        let s3: &[&str] = &["free", "(", "other_buf", ")", ";"];
        assert_eq!(
            check_intervening_statements(&pkg, &[s1, s2, s3], &safe),
            InterveningVerdict::DisjointSafe
        );
        let unpacked = unpack_if_condition(&pkg, &["!", "rc"]).expect("unpacks");
        assert_eq!(
            unpacked,
            DelayedUnpackResult {
                true_edge: DelayedFragment::Custody,
                false_edge: DelayedFragment::None,
            }
        );
    }

    #[test]
    fn positive_unfused_tokens_and_mirrored_if_conditions() {
        let pkg = eq0_out_ne0_none();
        // Unfused `0 == rc`
        let u1 = unpack_if_condition(&pkg, &["0", "=", "=", "rc"]).expect("unpacks");
        assert_eq!(
            u1,
            DelayedUnpackResult {
                true_edge: DelayedFragment::Out { nullable: false },
                false_edge: DelayedFragment::None,
            }
        );
        // Bare `rc` (truthy => rc != 0)
        let u2 = unpack_if_condition(&pkg, &["(", "rc", ")"]).expect("unpacks");
        assert_eq!(
            u2,
            DelayedUnpackResult {
                true_edge: DelayedFragment::None,
                false_edge: DelayedFragment::Out { nullable: false },
            }
        );
        // Bitwise AND reading `rc` is not `&rc`.
        let safe = safe_callees(&[]);
        let stmt = &["int", "masked", "=", "mask", "&", "rc", ";"];
        assert_eq!(
            check_intervening_statement(&pkg, stmt, &safe),
            InterveningVerdict::DisjointSafe
        );
    }

    #[test]
    fn positive_switch_with_default_and_exhaustive_without_default() {
        let pkg = eq0_custody_ne0_none();
        let cases = unpack_switch_cases(&pkg, &[0], true).expect("switch unpacks");
        assert_eq!(
            cases,
            vec![
                (Some(0), DelayedFragment::Custody),
                (None, DelayedFragment::None),
            ]
        );
        let result = SwitchUnpackResult::new(cases);
        assert_eq!(result.case_fragment(0), Some(DelayedFragment::Custody));
        assert_eq!(result.default_fragment(), Some(DelayedFragment::None));

        // Exhaustive finite arms without default: `eq 0` and `eq -1`.
        let finite_pkg = SealedPackage {
            rc_var: "rc".to_string(),
            subject_var: Some("p".to_string()),
            arms: vec![
                (
                    ReturnRelation::new(RelationOp::Eq, 0),
                    DelayedFragment::Custody,
                ),
                (
                    ReturnRelation::new(RelationOp::Eq, -1),
                    DelayedFragment::None,
                ),
            ],
        };
        let exhaustive = unpack_switch_cases(&finite_pkg, &[0, -1], false).expect("exhaustive");
        assert_eq!(
            exhaustive,
            vec![
                (Some(0), DelayedFragment::Custody),
                (Some(-1), DelayedFragment::None),
            ]
        );
    }

    #[test]
    fn positive_early_exit_allowed_when_no_arm_has_live_obligation() {
        let written_pkg = SealedPackage {
            rc_var: "rc".to_string(),
            subject_var: Some("out".to_string()),
            arms: vec![
                (
                    ReturnRelation::new(RelationOp::Eq, 0),
                    DelayedFragment::Written,
                ),
                (
                    ReturnRelation::new(RelationOp::Ne, 0),
                    DelayedFragment::None,
                ),
            ],
        };
        let safe = safe_callees(&[]);
        assert_eq!(
            check_intervening_statement(&written_pkg, &["return", "-1", ";"], &safe),
            InterveningVerdict::DisjointSafe
        );
    }

    // ---------------------------------------------------------------------
    // Negative tests: alias touch, rc mutation, opaque call, early exit,
    // ambiguous conditions, and switch failures
    // ---------------------------------------------------------------------

    #[test]
    fn negative_intervening_use_of_subject() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&["log_ptr"]);
        let stmt = &["int", "x", "=", "p", "->", "len", ";"];
        assert!(matches!(
            check_intervening_statement(&pkg, stmt, &safe),
            InterveningVerdict::RefusedAliasTouch(_)
        ));
    }

    #[test]
    fn negative_intervening_free_of_subject() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&["free"]);
        let stmt = &["free", "(", "p", ")", ";"];
        assert!(matches!(
            check_intervening_statement(&pkg, stmt, &safe),
            InterveningVerdict::RefusedAliasTouch(_)
        ));
    }

    #[test]
    fn negative_intervening_rc_assignment_and_compound_and_inc() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&[]);
        for stmt in [
            &["rc", "=", "1", ";"][..],
            &["(", "rc", ")", "=", "0", ";"][..],
            &["rc", "+=", "1", ";"][..],
            &["rc", "+", "=", "1", ";"][..],
            &["rc", "++", ";"][..],
            &["+", "+", "rc", ";"][..],
            &["rc", "--", ";"][..],
            &["-", "-", "rc", ";"][..],
            &["rc", "<", "<", "=", "1", ";"][..],
        ] {
            assert!(
                matches!(
                    check_intervening_statement(&pkg, stmt, &safe),
                    InterveningVerdict::RefusedRcMutation(_)
                ),
                "expected RefusedRcMutation for {stmt:?}"
            );
        }
    }

    #[test]
    fn negative_intervening_address_of_rc() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&["observe"]);
        for stmt in [
            &["int", "*", "q", "=", "&", "rc", ";"][..],
            &["observe", "(", "&", "rc", ")", ";"][..],
            &["observe", "(", "&", "(", "rc", ")", ")", ";"][..],
            &["a", "&", "&", "&", "rc", ";"][..],
        ] {
            assert!(
                matches!(
                    check_intervening_statement(&pkg, stmt, &safe),
                    InterveningVerdict::RefusedRcMutation(_)
                ),
                "expected RefusedRcMutation for {stmt:?}"
            );
        }
    }

    #[test]
    fn negative_intervening_opaque_or_indirect_call() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&["log_info"]);
        let opaque = &["unknown_helper", "(", "42", ")", ";"];
        assert!(matches!(
            check_intervening_statement(&pkg, opaque, &safe),
            InterveningVerdict::RefusedOpaqueCall(_)
        ));
        let indirect = &["(", "*", "cb", ")", "(", "42", ")", ";"];
        assert!(matches!(
            check_intervening_statement(&pkg, indirect, &safe),
            InterveningVerdict::RefusedOpaqueCall(_)
        ));
    }

    #[test]
    fn negative_intervening_early_exit_while_sealed() {
        let pkg = eq0_custody_ne0_none();
        let safe = safe_callees(&[]);
        for stmt in [
            &["return", "-1", ";"][..],
            &["goto", "cleanup", ";"][..],
            &["break", ";"][..],
            &["continue", ";"][..],
        ] {
            assert!(
                matches!(
                    check_intervening_statement(&pkg, stmt, &safe),
                    InterveningVerdict::RefusedEarlyExit(_)
                ),
                "expected RefusedEarlyExit for {stmt:?}"
            );
        }
    }

    #[test]
    fn negative_ambiguous_if_ge_zero_on_eq0_ne0_arms() {
        let pkg = eq0_custody_ne0_none();
        let err = unpack_if_condition(&pkg, &["rc", ">=", "0"])
            .expect_err("rc >= 0 meets both eq 0 and ne 0 and must fail closed");
        assert!(err.contains("ambiguous"), "unexpected error: {err}");
    }

    #[test]
    fn negative_unsupported_if_condition_shapes() {
        let pkg = eq0_custody_ne0_none();
        for cond in [
            &["rc", "==", "0", "&&", "x"][..],
            &["rc", "+", "1", "==", "0"][..],
            &["other", "==", "0"][..],
            &["rc", "==", "0x0"][..],
            &["rc", "==", "0U"][..],
            &[][..],
        ] {
            assert!(
                unpack_if_condition(&pkg, cond).is_err(),
                "expected Err for {cond:?}"
            );
        }
    }

    #[test]
    fn negative_switch_missing_default_and_ambiguous_default() {
        let pkg = eq0_custody_ne0_none();
        // Missing default when `ne 0` is uncovered.
        assert!(unpack_switch_cases(&pkg, &[0], false).is_err());
        // Duplicate case.
        assert!(unpack_switch_cases(&pkg, &[0, 0], true).is_err());

        // Ambiguous default: `lt 0` -> None, `eq 0` -> Custody, `gt 0` -> Out.
        let tri_pkg = SealedPackage {
            rc_var: "rc".to_string(),
            subject_var: Some("p".to_string()),
            arms: vec![
                (
                    ReturnRelation::new(RelationOp::Lt, 0),
                    DelayedFragment::None,
                ),
                (
                    ReturnRelation::new(RelationOp::Eq, 0),
                    DelayedFragment::Custody,
                ),
                (
                    ReturnRelation::new(RelationOp::Gt, 0),
                    DelayedFragment::Out { nullable: true },
                ),
            ],
        };
        let err = unpack_switch_cases(&tri_pkg, &[0], true)
            .expect_err("default covers both lt 0 and gt 0 with disagreeing fragments");
        assert!(err.contains("ambiguous"), "unexpected error: {err}");
    }
}
