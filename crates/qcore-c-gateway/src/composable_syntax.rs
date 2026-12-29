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

//! Composable, depth-bounded recursive C syntax-checker components and
//! fail-closed verdict combinators (`QCore.ComposableSyntax`).
//!
//! This module provides three reusable layers shared across gateway checkers:
//! 1. **Depth-bounded recursive C syntax primitives**: outer-parenthesis
//!    peeling, cast-vs-value-group disambiguation (using declared type names),
//!    member-chain parsing, balanced argument splitting, and declarator
//!    recognition — all failing closed to [`SyntaxRefusal::DepthLimitExceeded`]
//!    when nesting exceeds [`SyntaxBudget::max_depth`].
//! 2. **Composable property-check combinators**: [`SyntaxCheck`], [`AllOf`],
//!    and [`Guarded`], combining component verdicts via the §L21.2 lattice
//!    `Safe < Pending < Unknown < Unsafe`.
//! 3. **Bounded recursive call-graph evaluation** ([`FixpointCallGraph`]):
//!    handles direct and mutual C function recursion over a finite verdict
//!    lattice, discharging contracted recursive cycles inductively and failing
//!    closed to `Unknown` on uncontracted or non-converging cycles.

use std::collections::{BTreeMap, BTreeSet};

/// Explicit recursion budget for syntactic and call-graph traversals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxBudget {
    pub max_depth: usize,
}

impl Default for SyntaxBudget {
    fn default() -> Self {
        Self { max_depth: 64 }
    }
}

impl SyntaxBudget {
    #[must_use]
    pub const fn new(max_depth: usize) -> Self {
        Self { max_depth }
    }

    /// Advance recursion depth by one, failing closed if `depth >= max_depth`.
    pub const fn descend(self, depth: usize) -> Result<usize, SyntaxRefusal> {
        if depth >= self.max_depth {
            Err(SyntaxRefusal::DepthLimitExceeded {
                limit: self.max_depth,
            })
        } else {
            Ok(depth + 1)
        }
    }
}

/// Structured fail-closed refusal reasons emitted by composable syntax
/// components.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SyntaxRefusal {
    DepthLimitExceeded { limit: usize },
    UnbalancedDelimiters,
    UncontractedRecursionCycle { function: String },
    UnmodeledSyntax { reason: String },
}

/// Four-value verdict lattice matching §L21.2 (`Safe < Pending < Unknown < Unsafe`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyntaxVerdict {
    Safe,
    Pending(String),
    Unknown(SyntaxRefusal),
    Unsafe(String),
}

impl SyntaxVerdict {
    /// Rank in the §L21.2 join-semilattice (`Safe < Pending < Unknown < Unsafe`).
    #[must_use]
    pub const fn rank(&self) -> u8 {
        match self {
            Self::Safe => 0,
            Self::Pending(_) => 1,
            Self::Unknown(_) => 2,
            Self::Unsafe(_) => 3,
        }
    }

    /// Fail-closed lattice join (`QCore.ComposableSyntax.join`).
    #[must_use]
    pub fn join(self, other: Self) -> Self {
        if other.rank() > self.rank() {
            other
        } else {
            self
        }
    }

    #[must_use]
    pub const fn is_safe(&self) -> bool {
        matches!(self, Self::Safe)
    }
}

/// Composable syntactic property check over an immutable context `Ctx`.
pub trait SyntaxCheck<Ctx> {
    fn check(&self, ctx: &Ctx) -> SyntaxVerdict;
}

impl<Ctx, F> SyntaxCheck<Ctx> for F
where
    F: Fn(&Ctx) -> SyntaxVerdict,
{
    fn check(&self, ctx: &Ctx) -> SyntaxVerdict {
        self(ctx)
    }
}

/// Parallel conjunction of composable checks joined by `Safe < Pending < Unknown < Unsafe`.
pub struct AllOf<Ctx> {
    checks: Vec<Box<dyn SyntaxCheck<Ctx>>>,
}

impl<Ctx> Default for AllOf<Ctx> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Ctx> AllOf<Ctx> {
    #[must_use]
    pub fn new() -> Self {
        Self { checks: Vec::new() }
    }

    #[must_use]
    pub fn with<C: SyntaxCheck<Ctx> + 'static>(mut self, check: C) -> Self {
        self.checks.push(Box::new(check));
        self
    }

    pub fn push<C: SyntaxCheck<Ctx> + 'static>(&mut self, check: C) {
        self.checks.push(Box::new(check));
    }
}

impl<Ctx> SyntaxCheck<Ctx> for AllOf<Ctx> {
    fn check(&self, ctx: &Ctx) -> SyntaxVerdict {
        self.checks
            .iter()
            .fold(SyntaxVerdict::Safe, |acc, check| acc.join(check.check(ctx)))
    }
}

/// Result of evaluating a syntactic guard predicate before running an inner check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuardOutcome {
    Holds,
    DoesNotHold,
    Undecided(SyntaxRefusal),
}

/// Conditional combinator: runs `inner` when `guard` holds, returns `Safe` when
/// `guard` definitively does not hold, and fails closed to `Unknown` when the
/// guard itself is undecided (`QCore.ComposableSyntax.guarded`).
pub struct Guarded<G, C> {
    guard: G,
    inner: C,
}

impl<G, C> Guarded<G, C> {
    #[must_use]
    pub const fn new(guard: G, inner: C) -> Self {
        Self { guard, inner }
    }
}

impl<Ctx, G, C> SyntaxCheck<Ctx> for Guarded<G, C>
where
    G: Fn(&Ctx) -> GuardOutcome,
    C: SyntaxCheck<Ctx>,
{
    fn check(&self, ctx: &Ctx) -> SyntaxVerdict {
        match (self.guard)(ctx) {
            GuardOutcome::Holds => self.inner.check(ctx),
            GuardOutcome::DoesNotHold => SyntaxVerdict::Safe,
            GuardOutcome::Undecided(refusal) => SyntaxVerdict::Unknown(refusal),
        }
    }
}

/// Classification of a balanced parenthesised token group `( ... )`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParenGroupKind {
    /// A C cast type-name group (e.g. `(long *)`, `(unsigned long)`, `(T)x`).
    CastType,
    /// A parenthesised value expression (e.g. `(p)`, `(p) + 1`, `((p))`).
    ValueGroup,
    /// Invalid or non-matching delimiters.
    Malformed,
}

/// Whether `word` is a built-in C type keyword / qualifier that can stand as a
/// cast type name even without an explicit `typedef` table entry.
#[must_use]
pub fn is_c_builtin_type_keyword(word: &str) -> bool {
    matches!(
        word,
        "void"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
            | "_Bool"
            | "bool"
            | "_Complex"
            | "_Imaginary"
            | "struct"
            | "union"
            | "enum"
            | "const"
            | "volatile"
            | "restrict"
            | "_Atomic"
            | "__int128"
            | "size_t"
            | "ssize_t"
            | "ptrdiff_t"
            | "intptr_t"
            | "uintptr_t"
            | "int8_t"
            | "int16_t"
            | "int32_t"
            | "int64_t"
            | "uint8_t"
            | "uint16_t"
            | "uint32_t"
            | "uint64_t"
    )
}

/// Classify a parenthesised group `texts[open..=close]` as a C cast type-name
/// group vs a value group (`QCore.ComposableSyntax.classifyParenGroup`).
///
/// Crucially, a single-identifier group `(ident)` is classified as
/// [`ParenGroupKind::CastType`] **only** when `ident` is a C type keyword or
/// `is_type_name(ident)` holds AND the following token may start a cast
/// operand. Otherwise `(p)` before `+ 1` or `* x` is a
/// [`ParenGroupKind::ValueGroup`], never a C-style cast.
pub fn classify_paren_group(
    texts: &[&str],
    open: usize,
    close: usize,
    is_type_name: impl Fn(&str) -> bool,
) -> ParenGroupKind {
    if open >= close
        || texts.get(open) != Some(&"(")
        || texts.get(close) != Some(&")")
        || close - open < 2
    {
        return ParenGroupKind::Malformed;
    }
    let inner = &texts[open + 1..close];
    if !inner.iter().all(|tok| *tok == "*" || is_c_ident(tok)) {
        return ParenGroupKind::ValueGroup;
    }
    let followed_by_operand_start = texts.get(close + 1).is_some_and(|tok| {
        is_c_ident(tok)
            || tok.as_bytes().first().is_some_and(u8::is_ascii_digit)
            || matches!(*tok, "(" | "*" | "&" | "+" | "-" | "!" | "~")
    });
    if inner.len() == 1 {
        let word = inner[0];
        if (is_c_builtin_type_keyword(word) || is_type_name(word)) && followed_by_operand_start {
            ParenGroupKind::CastType
        } else {
            ParenGroupKind::ValueGroup
        }
    } else {
        // Multi-token `(T *)`, `(unsigned long)`, `(struct s *)`, etc.
        let has_star_or_type_head = inner.contains(&"*")
            || inner
                .first()
                .is_some_and(|w| is_c_builtin_type_keyword(w) || is_type_name(w));
        if has_star_or_type_head {
            ParenGroupKind::CastType
        } else {
            ParenGroupKind::ValueGroup
        }
    }
}

/// Whether `tok` is a C control, storage-class, qualifier, or builtin type keyword
/// that cannot name a user variable or struct field.
#[must_use]
pub fn is_c_keyword(tok: &str) -> bool {
    matches!(
        tok,
        "if" | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "default"
            | "return"
            | "break"
            | "continue"
            | "goto"
            | "sizeof"
            | "struct"
            | "union"
            | "enum"
            | "typedef"
            | "static"
            | "extern"
            | "inline"
            | "const"
            | "volatile"
            | "void"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
            | "_Bool"
            | "bool"
            | "register"
            | "restrict"
    )
}

/// Whether `tok` is a C identifier that is NOT a C keyword (`parallel_race` /
/// `array_bounds` shared identifier predicate).
#[must_use]
pub fn is_c_non_keyword_ident(tok: &str) -> bool {
    is_c_ident(tok) && !is_c_keyword(tok)
}

/// Generic matching-delimiter finder over any token slice `T`.
pub fn matching_close_in<T>(
    tokens: &[T],
    open_idx: usize,
    open: &str,
    close: &str,
    text_of: impl Fn(&T) -> &str,
) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        let text = text_of(tok);
        if text == open {
            depth += 1;
        } else if text == close {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

/// Generic depth-bounded outer-parenthesis peeling `((expr))` over any token
/// slice `T`.
pub fn strip_outer_parens_in<T>(
    tokens: &[T],
    text_of: impl Fn(&T) -> &str,
    budget: SyntaxBudget,
) -> Result<&[T], SyntaxRefusal> {
    let mut slice = tokens;
    let mut depth = 0usize;
    while slice.len() >= 2
        && text_of(&slice[0]) == "("
        && text_of(&slice[slice.len() - 1]) == ")"
        && matching_close_in(slice, 0, "(", ")", &text_of) == Some(slice.len() - 1)
    {
        depth = budget.descend(depth)?;
        slice = &slice[1..slice.len() - 1];
    }
    Ok(slice)
}

/// Depth-bounded peeling of outer parentheses and leading pointer casts
/// (`(T *)expr`). Integer casts are preserved because they may change value.
pub fn strip_parens_and_pointer_casts_in<T>(
    tokens: &[T],
    text_of: impl Fn(&T) -> &str,
    budget: SyntaxBudget,
) -> Result<&[T], SyntaxRefusal> {
    let mut slice = tokens;
    let mut depth = 0usize;
    while slice.first().is_some_and(|t| text_of(t) == "(")
        && let Some(close) = matching_close_in(slice, 0, "(", ")", &text_of)
    {
        if close + 1 == slice.len() {
            depth = budget.descend(depth)?;
            slice = &slice[1..close];
        } else if close >= 2 && text_of(&slice[close - 1]) == "*" {
            depth = budget.descend(depth)?;
            slice = &slice[close + 1..];
        } else {
            break;
        }
    }
    Ok(slice)
}

/// Composable syntactic pre-check verifying balanced `()` / `[]` / `{}`
/// delimiters and maximum nesting depth on any C token slice
/// (`QCore.ComposableSyntax.checkDelimiters`).
#[must_use]
pub fn check_balanced_delimiters_in<T>(
    tokens: &[T],
    text_of: impl Fn(&T) -> &str,
    budget: SyntaxBudget,
) -> SyntaxVerdict {
    let mut stack: Vec<&'static str> = Vec::new();
    for tok in tokens {
        match text_of(tok) {
            "(" => {
                if let Err(refusal) = budget.descend(stack.len()) {
                    return SyntaxVerdict::Unknown(refusal);
                }
                stack.push(")");
            }
            "[" => {
                if let Err(refusal) = budget.descend(stack.len()) {
                    return SyntaxVerdict::Unknown(refusal);
                }
                stack.push("]");
            }
            "{" => {
                if let Err(refusal) = budget.descend(stack.len()) {
                    return SyntaxVerdict::Unknown(refusal);
                }
                stack.push("}");
            }
            close @ (")" | "]" | "}") if stack.pop() != Some(close) => {
                return SyntaxVerdict::Unknown(SyntaxRefusal::UnbalancedDelimiters);
            }
            _ => {}
        }
    }
    if stack.is_empty() {
        SyntaxVerdict::Safe
    } else {
        SyntaxVerdict::Unknown(SyntaxRefusal::UnbalancedDelimiters)
    }
}

/// Depth-bounded recursive peeling of balanced outer parentheses `((expr))`.
pub fn strip_outer_parens<'a>(
    texts: &'a [&'a str],
    budget: SyntaxBudget,
) -> Result<&'a [&'a str], SyntaxRefusal> {
    strip_outer_parens_at(texts, budget, 0)
}

fn strip_outer_parens_at<'a>(
    texts: &'a [&'a str],
    budget: SyntaxBudget,
    depth: usize,
) -> Result<&'a [&'a str], SyntaxRefusal> {
    if texts.len() >= 2
        && texts[0] == "("
        && texts[texts.len() - 1] == ")"
        && matching_close(texts, 0, "(", ")") == Some(texts.len() - 1)
    {
        let next = budget.descend(depth)?;
        return strip_outer_parens_at(&texts[1..texts.len() - 1], budget, next);
    }
    Ok(texts)
}

/// Generic depth-bounded splitter over any token slice, returning `(start, end)`
/// index ranges for each top-level comma-separated argument while respecting
/// nested `()`, `[]`, `{}` delimiters up to `budget.max_depth`.
pub fn split_balanced_ranges<T>(
    tokens: &[T],
    text_of: impl Fn(&T) -> &str,
    budget: SyntaxBudget,
) -> Result<Vec<(usize, usize)>, SyntaxRefusal> {
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let mut ranges = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match text_of(tok) {
            "(" | "[" | "{" => {
                depth = budget.descend(depth)?;
            }
            ")" | "]" | "}" => {
                depth = depth
                    .checked_sub(1)
                    .ok_or(SyntaxRefusal::UnbalancedDelimiters)?;
            }
            "," if depth == 0 => {
                ranges.push((start, idx));
                start = idx + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(SyntaxRefusal::UnbalancedDelimiters);
    }
    ranges.push((start, tokens.len()));
    Ok(ranges)
}

/// Split a token slice on top-level commas `,`, respecting nested `()`, `[]`,
/// `{}` up to `budget.max_depth`.
pub fn split_balanced_args<'a>(
    texts: &'a [&'a str],
    budget: SyntaxBudget,
) -> Result<Vec<&'a [&'a str]>, SyntaxRefusal> {
    let ranges = split_balanced_ranges(texts, |tok| *tok, budget)?;
    Ok(ranges
        .into_iter()
        .map(|(start, end)| &texts[start..end])
        .collect())
}

/// Normalized member-access chain extracted from a C expression (e.g.
/// `((ctx))->ins->log_level` → base `ctx`, fields `["ins", "log_level"]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberChain {
    pub base: String,
    pub fields: Vec<String>,
}

/// Depth-bounded recursive parser for plain or parenthesised member chains
/// (`a->b.c`, `(a)->b`, `((a)->b)->c`). Returns `Ok(None)` when the expression
/// is not a simple member chain (e.g. unread base like `arr[i].f` or `f()->x`),
/// and `Err(DepthLimitExceeded)` if nesting exceeds `budget.max_depth`.
pub fn parse_member_chain(
    texts: &[&str],
    budget: SyntaxBudget,
) -> Result<Option<MemberChain>, SyntaxRefusal> {
    parse_member_chain_at(texts, budget, 0)
}

fn parse_member_chain_at(
    texts: &[&str],
    budget: SyntaxBudget,
    depth: usize,
) -> Result<Option<MemberChain>, SyntaxRefusal> {
    let inner = strip_outer_parens_at(texts, budget, depth)?;
    if inner.is_empty() {
        return Ok(None);
    }
    // Find the rightmost top-level `.` or `->` selector.
    let mut paren = 0usize;
    let mut split: Option<(usize, usize)> = None;
    let mut i = 0usize;
    while i < inner.len() {
        match inner[i] {
            "(" | "[" | "{" => {
                paren = budget.descend(paren)?;
            }
            ")" | "]" | "}" => {
                paren = paren
                    .checked_sub(1)
                    .ok_or(SyntaxRefusal::UnbalancedDelimiters)?;
            }
            "." if paren == 0 => {
                split = Some((i, i + 1));
            }
            "->" if paren == 0 => {
                split = Some((i, i + 1));
            }
            "-" if paren == 0 && inner.get(i + 1) == Some(&">") => {
                split = Some((i, i + 2));
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    if paren != 0 {
        return Err(SyntaxRefusal::UnbalancedDelimiters);
    }
    let Some((lhs_end, rhs_start)) = split else {
        if inner.len() == 1 && is_c_ident(inner[0]) {
            return Ok(Some(MemberChain {
                base: inner[0].to_owned(),
                fields: Vec::new(),
            }));
        }
        return Ok(None);
    };
    if lhs_end == 0 || rhs_start + 1 != inner.len() || !is_c_ident(inner[rhs_start]) {
        return Ok(None);
    }
    let next = budget.descend(depth)?;
    let Some(mut chain) = parse_member_chain_at(&inner[..lhs_end], budget, next)? else {
        return Ok(None);
    };
    chain.fields.push(inner[rhs_start].to_owned());
    Ok(Some(chain))
}

/// Extract `(var_name, struct_or_typedef_type)` from a C declaration prefix
/// (e.g. `struct flb_ctx *ctx` → `Some(("ctx", "struct flb_ctx"))`,
/// `flb_ctx_t *ctx` → `Some(("ctx", "flb_ctx_t"))`), rejecting control keywords
/// and call expressions via [`parse_c_declarator_ident`].
#[must_use]
pub fn parse_c_declarator_type_and_ident(prefix: &[&str]) -> Option<(String, String)> {
    let name = parse_c_declarator_ident(prefix)?;
    let name_pos = prefix.iter().rposition(|&s| s == name)?;
    let lead = &prefix[..name_pos];
    if let Some(struct_pos) = lead.iter().position(|&s| matches!(s, "struct" | "union"))
        && let Some(&tag) = lead.get(struct_pos + 1)
        && is_c_ident(tag)
    {
        return Some((name, format!("{} {tag}", lead[struct_pos])));
    }
    if lead.contains(&"*")
        && let Some(&ty) = lead
            .iter()
            .find(|&&s| is_c_ident(s) && !is_c_builtin_type_keyword(s) && s != "static")
    {
        return Some((name, ty.to_owned()));
    }
    None
}

/// Extract the declared variable identifier from a C declaration prefix before
/// `=` or `;` (e.g. `static const struct s *p` → `Some("p")`,
/// `flb_sds_t name` → `Some("name")`), rejecting control-flow statements
/// (`return x`, `goto label`) and call expressions (`foo(x)`).
#[must_use]
pub fn parse_c_declarator_ident(prefix: &[&str]) -> Option<String> {
    if prefix.len() < 2 || !is_c_ident(prefix[0]) {
        return None;
    }
    if matches!(
        prefix[0],
        "return" | "goto" | "case" | "else" | "do" | "if" | "while" | "for" | "switch" | "sizeof"
    ) {
        return None;
    }
    if prefix
        .iter()
        .any(|t| matches!(*t, "(" | ")" | "." | "->" | "=" | ";"))
    {
        return None;
    }
    let last = *prefix.last()?;
    if !is_c_ident(last) || is_c_builtin_type_keyword(last) {
        return None;
    }
    let lead = &prefix[..prefix.len() - 1];
    if lead.iter().all(|t| *t == "*" || is_c_ident(t)) {
        Some(last.to_owned())
    } else {
        None
    }
}

/// Node in a C call graph for bounded recursive verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallGraphNode {
    /// Local syntactic verdict of this function's own body.
    pub local_verdict: SyntaxVerdict,
    /// Direct callees invoked by this function.
    pub callees: Vec<String>,
    /// Whether this function carries an explicit verified inductive contract
    /// discharging recursive self/mutual calls.
    pub has_verified_contract: bool,
}

/// Bounded recursive C call-graph evaluator (`QCore.ComposableSyntax.evalCallGraph`).
///
/// Evaluates `entry` over `nodes` with explicit recursion `budget`:
/// - Acyclic calls join local and callee verdicts via `Safe < Pending < Unknown < Unsafe`.
/// - Direct or mutual recursion (`f -> ... -> f`) is discharged inductively
///   (returns `Safe` for the back-edge) **only** when the cycle target has
///   `has_verified_contract == true`; otherwise it fails closed to
///   `SyntaxVerdict::Unknown(SyntaxRefusal::UncontractedRecursionCycle { .. })`.
/// - Exceeding `budget.max_depth` fails closed to
///   `SyntaxVerdict::Unknown(SyntaxRefusal::DepthLimitExceeded { .. })`.
pub struct FixpointCallGraph {
    nodes: BTreeMap<String, CallGraphNode>,
    budget: SyntaxBudget,
}

impl FixpointCallGraph {
    #[must_use]
    pub fn new(nodes: BTreeMap<String, CallGraphNode>, budget: SyntaxBudget) -> Self {
        Self { nodes, budget }
    }

    #[must_use]
    pub fn evaluate(&self, entry: &str) -> SyntaxVerdict {
        let mut active = BTreeSet::new();
        self.eval_node(entry, 0, &mut active)
    }

    fn eval_node(&self, func: &str, depth: usize, active: &mut BTreeSet<String>) -> SyntaxVerdict {
        let Some(node) = self.nodes.get(func) else {
            return SyntaxVerdict::Unknown(SyntaxRefusal::UnmodeledSyntax {
                reason: format!("missing body/contract for `{func}`"),
            });
        };
        if active.contains(func) {
            return if node.has_verified_contract {
                SyntaxVerdict::Safe
            } else {
                SyntaxVerdict::Unknown(SyntaxRefusal::UncontractedRecursionCycle {
                    function: func.to_owned(),
                })
            };
        }
        let next_depth = match self.budget.descend(depth) {
            Ok(d) => d,
            Err(refusal) => return SyntaxVerdict::Unknown(refusal),
        };
        active.insert(func.to_owned());
        let mut acc = node.local_verdict.clone();
        for callee in &node.callees {
            let sub = self.eval_node(callee, next_depth, active);
            acc = acc.join(sub);
        }
        active.remove(func);
        acc
    }
}

fn matching_close(texts: &[&str], open_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, tok) in texts.iter().enumerate().skip(open_idx) {
        if *tok == open {
            depth += 1;
        } else if *tok == close {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn is_c_ident(tok: &str) -> bool {
    let mut chars = tok.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_join_respects_four_value_lattice() {
        let safe = SyntaxVerdict::Safe;
        let pending = SyntaxVerdict::Pending("review".into());
        let unknown = SyntaxVerdict::Unknown(SyntaxRefusal::UnbalancedDelimiters);
        let unsafe_v = SyntaxVerdict::Unsafe("oob".into());

        assert_eq!(safe.clone().join(safe.clone()), safe);
        assert_eq!(safe.clone().join(pending.clone()), pending);
        assert_eq!(pending.clone().join(unknown.clone()), unknown);
        assert_eq!(unknown.clone().join(unsafe_v.clone()), unsafe_v);
        assert_eq!(unsafe_v.clone().join(safe), unsafe_v);
    }

    #[test]
    fn composable_all_of_and_guarded_fail_closed() {
        let pipeline = AllOf::new()
            .with(|_: &usize| SyntaxVerdict::Safe)
            .with(Guarded::new(
                |n: &usize| {
                    if *n == 0 {
                        GuardOutcome::DoesNotHold
                    } else if *n == 1 {
                        GuardOutcome::Holds
                    } else {
                        GuardOutcome::Undecided(SyntaxRefusal::DepthLimitExceeded { limit: 4 })
                    }
                },
                |_: &usize| SyntaxVerdict::Unsafe("violation".into()),
            ));

        assert_eq!(pipeline.check(&0), SyntaxVerdict::Safe);
        assert_eq!(
            pipeline.check(&1),
            SyntaxVerdict::Unsafe("violation".into())
        );
        assert_eq!(
            pipeline.check(&2),
            SyntaxVerdict::Unknown(SyntaxRefusal::DepthLimitExceeded { limit: 4 })
        );
    }

    #[test]
    fn classify_paren_group_distinguishes_cast_from_grouped_value() {
        // `return *(p) + 1;` -> `(p)` is a value group when `p` is not a typedef!
        let grouped_add = ["return", "*", "(", "p", ")", "+", "1", ";"];
        assert_eq!(
            classify_paren_group(&grouped_add, 2, 4, |_| false),
            ParenGroupKind::ValueGroup
        );
        // `return (my_t) + 1;` -> `(my_t)` is a cast when `my_t` IS a typedef!
        let typedef_cast = ["return", "(", "my_t", ")", "+", "1", ";"];
        assert_eq!(
            classify_paren_group(&typedef_cast, 1, 3, |w| w == "my_t"),
            ParenGroupKind::CastType
        );
        // `return *(long *)p;` -> multi-token pointer cast.
        let ptr_cast = ["return", "*", "(", "long", "*", ")", "p", ";"];
        assert_eq!(
            classify_paren_group(&ptr_cast, 2, 5, |_| false),
            ParenGroupKind::CastType
        );
    }

    #[test]
    fn depth_bounded_paren_peeling_and_member_chain() {
        let tokens = ["(", "(", "ctx", ")", "->", "ins", ")", "->", "log_level"];
        let chain = parse_member_chain(&tokens, SyntaxBudget::default())
            .unwrap()
            .expect("member chain");
        assert_eq!(chain.base, "ctx");
        assert_eq!(chain.fields, vec!["ins", "log_level"]);

        // Tight depth budget fails closed instead of overflowing or accepting.
        let err = parse_member_chain(&tokens, SyntaxBudget::new(1)).unwrap_err();
        assert_eq!(err, SyntaxRefusal::DepthLimitExceeded { limit: 1 });

        // Unread non-ident base returns None cleanly.
        let subscript = ["arr", "[", "0", "]", ".", "f"];
        assert_eq!(
            parse_member_chain(&subscript, SyntaxBudget::default()).unwrap(),
            None
        );
    }

    #[test]
    fn declarator_ident_rejects_keywords_and_calls() {
        assert_eq!(
            parse_c_declarator_ident(&["flb_sds_t", "name"]).as_deref(),
            Some("name")
        );
        assert_eq!(
            parse_c_declarator_ident(&["const", "struct", "ctx", "*", "p"]).as_deref(),
            Some("p")
        );
        assert_eq!(parse_c_declarator_ident(&["return", "x"]), None);
        assert_eq!(parse_c_declarator_ident(&["foo", "(", "x", ")"]), None);
    }

    #[test]
    fn recursive_call_graph_discharges_contracted_and_refuses_uncontracted_cycles() {
        let mut nodes = BTreeMap::new();
        // Direct uncontracted recursion: f -> f => Unknown(UncontractedRecursionCycle)
        nodes.insert(
            "uncontracted_rec".into(),
            CallGraphNode {
                local_verdict: SyntaxVerdict::Safe,
                callees: vec!["uncontracted_rec".into()],
                has_verified_contract: false,
            },
        );
        // Contracted mutual recursion: a -> b -> a => Safe
        nodes.insert(
            "a".into(),
            CallGraphNode {
                local_verdict: SyntaxVerdict::Safe,
                callees: vec!["b".into()],
                has_verified_contract: true,
            },
        );
        nodes.insert(
            "b".into(),
            CallGraphNode {
                local_verdict: SyntaxVerdict::Safe,
                callees: vec!["a".into()],
                has_verified_contract: false,
            },
        );
        // Unsafe body inside contracted recursion still propagates Unsafe.
        nodes.insert(
            "bad_rec".into(),
            CallGraphNode {
                local_verdict: SyntaxVerdict::Unsafe("null-deref".into()),
                callees: vec!["bad_rec".into()],
                has_verified_contract: true,
            },
        );

        let graph = FixpointCallGraph::new(nodes, SyntaxBudget::new(16));
        assert_eq!(
            graph.evaluate("uncontracted_rec"),
            SyntaxVerdict::Unknown(SyntaxRefusal::UncontractedRecursionCycle {
                function: "uncontracted_rec".into(),
            })
        );
        assert_eq!(graph.evaluate("a"), SyntaxVerdict::Safe);
        assert_eq!(
            graph.evaluate("bad_rec"),
            SyntaxVerdict::Unsafe("null-deref".into())
        );

        // Zero budget fails closed.
        let tight = FixpointCallGraph::new(graph.nodes, SyntaxBudget::new(0));
        assert_eq!(
            tight.evaluate("a"),
            SyntaxVerdict::Unknown(SyntaxRefusal::DepthLimitExceeded { limit: 0 })
        );
    }

    #[test]
    fn shared_delimiter_and_pointer_cast_components_fail_closed() {
        assert!(is_c_non_keyword_ident("ctx"));
        assert!(!is_c_non_keyword_ident("return"));
        assert!(!is_c_non_keyword_ident("void"));
        assert!(!is_c_non_keyword_ident("restrict"));

        let balanced = ["(", "a", "[", "0", "]", ",", "{", "1", "}", ")"];
        assert_eq!(
            check_balanced_delimiters_in(&balanced, |t| *t, SyntaxBudget::default()),
            SyntaxVerdict::Safe
        );
        let mismatched = ["(", "a", "]"];
        assert_eq!(
            check_balanced_delimiters_in(&mismatched, |t| *t, SyntaxBudget::default()),
            SyntaxVerdict::Unknown(SyntaxRefusal::UnbalancedDelimiters)
        );
        assert_eq!(
            check_balanced_delimiters_in(&balanced, |t| *t, SyntaxBudget::new(1)),
            SyntaxVerdict::Unknown(SyntaxRefusal::DepthLimitExceeded { limit: 1 })
        );

        let cast_expr = ["(", "(", "char", "*", ")", "p", ")"];
        assert_eq!(
            strip_parens_and_pointer_casts_in(&cast_expr, |t| *t, SyntaxBudget::default()).unwrap(),
            &["p"]
        );
        let int_cast = ["(", "int", ")", "p"];
        assert_eq!(
            strip_parens_and_pointer_casts_in(&int_cast, |t| *t, SyntaxBudget::default()).unwrap(),
            &["(", "int", ")", "p"]
        );
    }
}
