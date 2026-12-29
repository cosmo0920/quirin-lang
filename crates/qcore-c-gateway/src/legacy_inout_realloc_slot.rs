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

//! Card **R134-5** (gateway rule 117): route-G adapter for
//! [`crate::inout_realloc_slot`].
//!
//! Recognizes a function whose pointer formal `p` (e.g. `flb_sds_t *buffer` or
//! `T **p`) is used exclusively as an in-out reallocated buffer slot:
//!
//! * `*p = f(*p, ...)` where `f` has `ResourceReturnMode::Reallocated` at `*p`
//!   and no other actual of `f` mentions `p`;
//! * `tmp = f(*p, ...)` with `*p = tmp`;
//! * null tests (`*p == NULL`, `*p != NULL`, `!*p`) and `Borrowed` reads of `*p`.
//!
//! Inside the body, every `*p` mention is rewritten to a fresh synthetic local
//! `__qcore_inout_slot_<p>` initialized at entry with a live non-null tracked
//! identity `s0` (representing the caller's owned object in `*p`). Every normal
//! exit checks [`crate::inout_realloc_slot::decide_exit`]:
//!
//! * one live non-null identity (not held elsewhere): exempts that identity
//!   from exit-leak reporting (discharged back to the caller in `*p`);
//! * empty/NULL binding: exempts nothing, so any still-live `s0` (e.g. after
//!   `*p = flb_sds_cat(*p, ...)` failed and overwrote `*p` with `NULL` while
//!   `flb_sds_cat` left `s0` owned) is reported as `Leak` (`Unsafe`), and an
//!   exit with no live site refuses fail-closed (`Unknown`);
//! * anything else: refuses fail-closed (`Unknown`).
//!
//! When a non-recursive body validates `Safe` with zero diagnostics and no
//! returned custody, W4 publishes a derived `resource_slot_moved(p, nonnull)`
//! retaining summary (reusing rule 12x's caller-side transfer at `&local`).

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::retained_by::RetainingContract;

use super::slot_move_summary::SlotSummary;
use super::{
    AbstractPointer, AbstractState, AnalysisStatus, EntryCustody, LegacyCfg, LegacyDiagnostic,
    LegacyDiagnosticKind, LegacyFunctionSummary, ReturnedValue, Token, analyze_cfg_with_entry,
    build_function_cfg, find_function_body, first_free_site, function_parameters,
};
use crate::inout_realloc_slot::{
    SlotExitOutcome, SlotExitState, SlotMention, SlotPublication, classify_formal, decide_exit,
    decide_publication,
};

pub(super) const SLOT_PREFIX: &str = "__qcore_inout_slot_";
pub(super) const UNDECIDED: &str = "inout-realloc-slot-undecided";

/// One eligible in-out reallocated slot formal in a function body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InOutSlot {
    /// 0-based parameter index.
    pub(crate) index: usize,
    /// Original formal parameter name (e.g. `buffer`).
    pub(crate) formal: String,
    /// Synthetic local name replacing `*formal` in the body.
    pub(crate) local: String,
    /// Token indices (relative to `body_start + 1`) of the `*` token in each
    /// `*formal` occurrence to rewrite.
    star_indices: Vec<usize>,
}

/// Complete rewrite plan for one function's in-out reallocated slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotPlan {
    pub(crate) body_start: usize,
    pub(crate) body_end: usize,
    pub(crate) body_line: usize,
    pub(crate) param_count: usize,
    pub(crate) slots: Vec<InOutSlot>,
    mentions_by_formal: Vec<Vec<SlotMention>>,
}

fn is_identifier(text: &str) -> bool {
    super::token_shapes::is_identifier(text)
}

fn matching_delim(tokens: &[Token], start: usize, open: &str, close: &str) -> Option<usize> {
    if tokens.get(start)?.text != open {
        return None;
    }
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        if token.text == open {
            depth += 1;
        } else if token.text == close {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

fn is_member_name(body: &[&str], at: usize) -> bool {
    (at >= 1 && body[at - 1] == ".") || (at >= 2 && body[at - 2] == "-" && body[at - 1] == ">")
}

/// Whether `body[star]` is a unary dereference `*` (not binary multiplication,
/// not a pointer declarator after a type name, and not `&*p`).
fn is_unary_deref(body: &[&str], star: usize) -> bool {
    if body.get(star) != Some(&"*") {
        return false;
    }
    if star == 0 {
        return true;
    }
    match body[star - 1] {
        ";" | "{" | "}" | "(" | "," | "!" | "=" | "|" | "?" | ":" => true,
        // Allow `&& *p`, reject `& *p` (address-of dereference).
        "&" => star >= 2 && body[star - 2] == "&",
        _ => false,
    }
}

/// Check if the token immediately following `at` disqualifies `*p` as a plain
/// slot value (e.g. `(*p)->x`, `*p[i]`, `*p++`, `*p--`, compound assignment).
fn followed_by_disallowed_op(body: &[&str], at: usize) -> bool {
    let Some(&next) = body.get(at + 1) else {
        return false;
    };
    let next2 = body.get(at + 2).copied();
    matches!(next, "." | "[")
        || (next == "-" && next2 == Some(">"))
        || (next == "+" && next2 == Some("+"))
        || (next == "-" && next2 == Some("-"))
        || (matches!(next, "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^") && next2 == Some("="))
}

/// If `body[star..=at]` (`*p`) is the whole actual at argument index `arg_idx`
/// of a direct call `callee(...)`, return `(callee, arg_idx, callee_idx, close_paren)`.
fn whole_deref_call_actual<'a>(
    body: &[&'a str],
    star: usize,
    at: usize,
) -> Option<(&'a str, usize, usize, usize)> {
    let prev = star.checked_sub(1).map(|i| body[i])?;
    let next = body.get(at + 1).copied()?;
    if !matches!(prev, "(" | ",") || !matches!(next, "," | ")") {
        return None;
    }
    let mut depth = 0usize;
    let mut commas = 0usize;
    let mut open_paren = None;
    for index in (0..star).rev() {
        match body[index] {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" if depth > 0 => depth -= 1,
            "(" => {
                open_paren = Some(index);
                break;
            }
            "[" | "{" => return None,
            "," if depth == 0 => commas += 1,
            _ => {}
        }
    }
    let open = open_paren?;
    let callee_idx = open.checked_sub(1)?;
    let callee = body[callee_idx];
    if !is_identifier(callee) {
        return None;
    }
    // Find matching `)` for `open`.
    let mut close_depth = 0usize;
    let mut close_paren = None;
    for (index, token) in body.iter().enumerate().skip(open) {
        match *token {
            "(" | "[" | "{" => close_depth += 1,
            ")" | "]" | "}" => {
                close_depth = close_depth.checked_sub(1)?;
                if close_depth == 0 {
                    close_paren = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    Some((callee, commas, callee_idx, close_paren?))
}

/// Whether `formal` appears anywhere in `slice` other than as a member name.
fn slice_mentions_formal(slice: &[&str], formal: &str) -> bool {
    for (i, &tok) in slice.iter().enumerate() {
        if tok == formal && !is_member_name(slice, i) {
            return true;
        }
    }
    false
}

fn is_null_token(tok: &str) -> bool {
    matches!(tok, "NULL" | "0" | "nullptr")
}

/// Whether `body[start..]` begins with a null pointer constant: `NULL`, `0`,
/// `nullptr`, or parenthesized / `(void *)`-cast forms such as `((void *)0)`
/// produced by `<stddef.h>` preprocessing.
fn starts_with_null_expr(body: &[&str], mut i: usize) -> bool {
    while body.get(i) == Some(&"(") {
        i += 1;
    }
    if body.get(i) == Some(&"void")
        && body.get(i + 1) == Some(&"*")
        && body.get(i + 2) == Some(&")")
    {
        i += 3;
        while body.get(i) == Some(&"(") {
            i += 1;
        }
    }
    body.get(i).is_some_and(|tok| is_null_token(tok))
}

/// Whether `body[..=end]` ends with a null pointer constant (including `((void *)0)`).
fn ends_with_null_expr(body: &[&str], mut i: usize) -> bool {
    while i > 0 && body.get(i) == Some(&")") {
        i -= 1;
    }
    body.get(i).is_some_and(|tok| is_null_token(tok))
}

/// Whether `body[star..=at]` (`*p`) is part of a null comparison (`*p == NULL`,
/// `*p != NULL`, `NULL == *p`, `NULL != *p`, `!*p`, including preprocessed
/// `((void *)0)`) or boolean condition test (`if (*p)`, `while (*p)`).
fn is_null_or_bool_test(body: &[&str], star: usize, at: usize) -> bool {
    // `!*p`
    if star >= 1 && body[star - 1] == "!" {
        return true;
    }
    // `*p == NULL` / `*p != NULL` / `*p == ((void *)0)`
    if let (Some(&op1), Some(&op2)) = (body.get(at + 1), body.get(at + 2))
        && matches!((op1, op2), ("=", "=") | ("!", "="))
        && starts_with_null_expr(body, at + 3)
    {
        return true;
    }
    // `NULL == *p` / `NULL != *p` / `((void *)0) == *p`
    if star >= 3
        && matches!((body[star - 2], body[star - 1]), ("=", "=") | ("!", "="))
        && ends_with_null_expr(body, star - 3)
    {
        return true;
    }
    // `if (*p)` / `while (*p)`
    if star >= 2
        && matches!(body[star - 2], "if" | "while")
        && body[star - 1] == "("
        && body.get(at + 1) == Some(&")")
    {
        return true;
    }
    false
}

/// Whether `body[star..=at]` is the LHS of a plain assignment `*p = rhs` (not `==`).
fn is_plain_assignment_lhs(body: &[&str], star: usize, at: usize) -> bool {
    let preceded_by_stmt_boundary = star == 0 || matches!(body[star - 1], ";" | "{" | "}" | ")");
    preceded_by_stmt_boundary && body.get(at + 1) == Some(&"=") && body.get(at + 2) != Some(&"=")
}

/// Check whether `formal`'s parameter declaration in the function header has at
/// least one `*` (pointer declarator, e.g. `flb_sds_t *buffer` or `char **buf`).
fn formal_is_pointer(tokens: &[Token], body_start: usize, function: &str, index: usize) -> bool {
    let Some(name_idx) = (0..body_start)
        .rev()
        .find(|&i| tokens[i].text == function && tokens.get(i + 1).is_some_and(|t| t.text == "("))
    else {
        return false;
    };
    let Some(close) = matching_delim(tokens, name_idx + 1, "(", ")") else {
        return false;
    };
    if close + 1 != body_start {
        return false;
    }
    let groups = tokens[name_idx + 2..close]
        .split(|t| t.text == ",")
        .collect::<Vec<_>>();
    groups
        .get(index)
        .is_some_and(|group| group.iter().any(|t| t.text == "*"))
}

/// Scan all mentions of `formal` in `body` (tokens inside `{ ... }`).
/// Returns `(mentions, star_indices_to_rewrite)`.
fn scan_formal_mentions(
    body: &[&str],
    formal: &str,
    contracts: &ResourceContracts,
) -> (Vec<SlotMention>, Vec<usize>) {
    let mut mentions = Vec::new();
    let mut stars = Vec::new();
    let mut skip_lhs_at = BTreeSet::<usize>::new();

    // Pass 1: locate all occurrences of `formal` (excluding member names).
    let occurrences: Vec<usize> = body
        .iter()
        .enumerate()
        .filter_map(|(i, &tok)| (tok == formal && !is_member_name(body, i)).then_some(i))
        .collect();

    // Identify direct realloc pairs `*p = f(*p, ...);` first so we don't double-count
    // the LHS `*p` as a separate `SlotStore`.
    let mut direct_realloc_rhs = BTreeMap::<usize, (usize, bool)>::new();
    for &at in &occurrences {
        if at == 0 || !is_unary_deref(body, at - 1) || followed_by_disallowed_op(body, at) {
            continue;
        }
        let star = at - 1;
        if let Some((callee, arg_idx, callee_idx, close_paren)) =
            whole_deref_call_actual(body, star, at)
            && let Some(contract) = contracts.contract(callee)
            && let ResourceReturnMode::Reallocated {
                parameter,
                nullable,
            } = contract.result
            && parameter == arg_idx
        {
            // Ensure no other mention of `formal` inside `callee(...)`'s argument list.
            let open_paren = callee_idx + 1;
            let before_arg = &body[open_paren + 1..star];
            let after_arg = &body[at + 1..close_paren];
            if slice_mentions_formal(before_arg, formal) || slice_mentions_formal(after_arg, formal)
            {
                continue;
            }
            // Check if immediately preceded by `*formal = ` and followed by `;`.
            if callee_idx >= 3
                && body[callee_idx - 1] == "="
                && body[callee_idx - 2] == formal
                && is_unary_deref(body, callee_idx - 3)
                && is_plain_assignment_lhs(body, callee_idx - 3, callee_idx - 2)
                && body.get(close_paren + 1) == Some(&";")
            {
                let lhs_at = callee_idx - 2;
                skip_lhs_at.insert(lhs_at);
                direct_realloc_rhs.insert(at, (lhs_at - 1, nullable));
            }
        }
    }

    // Pass 2: classify every occurrence.
    for &at in &occurrences {
        if skip_lhs_at.contains(&at) {
            stars.push(at - 1);
            continue;
        }
        if at == 0 || !is_unary_deref(body, at - 1) || followed_by_disallowed_op(body, at) {
            mentions.push(SlotMention::Other);
            continue;
        }
        let star = at - 1;

        if let Some(&(_lhs_star, nullable)) = direct_realloc_rhs.get(&at) {
            mentions.push(SlotMention::DirectRealloc { nullable });
            stars.push(star);
            continue;
        }

        if let Some((callee, arg_idx, callee_idx, close_paren)) =
            whole_deref_call_actual(body, star, at)
        {
            if let Some(contract) = contracts.contract(callee) {
                let open_paren = callee_idx + 1;
                let co_alias = slice_mentions_formal(&body[open_paren + 1..star], formal)
                    || slice_mentions_formal(&body[at + 1..close_paren], formal);
                if let ResourceReturnMode::Reallocated {
                    parameter,
                    nullable,
                } = contract.result
                    && parameter == arg_idx
                    && !co_alias
                {
                    mentions.push(SlotMention::ReadRealloc { nullable });
                    stars.push(star);
                    continue;
                }
                if contract.parameters.get(arg_idx) == Some(&ResourceParameterMode::Borrowed)
                    && contracts.retaining_contract(callee).is_none()
                {
                    mentions.push(SlotMention::SlotRead);
                    stars.push(star);
                    continue;
                }
            }
            mentions.push(SlotMention::Other);
            continue;
        }

        if is_plain_assignment_lhs(body, star, at) {
            mentions.push(SlotMention::SlotStore);
            stars.push(star);
            continue;
        }

        if is_null_or_bool_test(body, star, at) {
            mentions.push(SlotMention::SlotRead);
            stars.push(star);
            continue;
        }

        mentions.push(SlotMention::Other);
    }

    stars.sort_unstable();
    stars.dedup();
    (mentions, stars)
}

/// Build an in-out reallocated slot plan for `function`, if at least one
/// pointer formal qualifies under rule 117.
pub(crate) fn plan(
    tokens: &[Token],
    function: &str,
    contracts: &ResourceContracts,
) -> Option<SlotPlan> {
    let (body_start, body_line) = find_function_body(tokens, function)?;
    let body_end = matching_delim(tokens, body_start, "{", "}")?;
    let parameters = function_parameters(tokens, function)?;
    let body_texts: Vec<&str> = tokens[body_start + 1..body_end]
        .iter()
        .map(|t| t.text.as_str())
        .collect();

    let mut slots = Vec::new();
    let mut mentions_by_formal = Vec::with_capacity(parameters.len());

    for (index, param) in parameters.iter().enumerate() {
        let Some(formal) = param.as_deref() else {
            mentions_by_formal.push(Vec::new());
            continue;
        };
        if !is_identifier(formal)
            || formal == "void"
            || !formal_is_pointer(tokens, body_start, function, index)
        {
            mentions_by_formal.push(Vec::new());
            continue;
        }
        let local = format!("{SLOT_PREFIX}{formal}");
        if tokens.iter().any(|t| t.text == local) {
            mentions_by_formal.push(vec![SlotMention::Other]);
            continue;
        }
        let (mentions, star_indices) = scan_formal_mentions(&body_texts, formal, contracts);
        if classify_formal(&mentions) {
            slots.push(InOutSlot {
                index,
                formal: formal.to_owned(),
                local,
                star_indices,
            });
        }
        mentions_by_formal.push(mentions);
    }

    if slots.is_empty() {
        return None;
    }

    Some(SlotPlan {
        body_start,
        body_end,
        body_line,
        param_count: parameters.len(),
        slots,
        mentions_by_formal,
    })
}

/// Rewrite every planned `*formal` inside `function`'s body to its synthetic
/// local `__qcore_inout_slot_<formal>`, preserving monotonic token line numbers.
pub(crate) fn rewrite_tokens(tokens: &[Token], plan: &SlotPlan) -> Vec<Token> {
    let mut star_to_local = BTreeMap::<usize, &str>::new();
    for slot in &plan.slots {
        for &rel_star in &slot.star_indices {
            star_to_local.insert(plan.body_start + 1 + rel_star, slot.local.as_str());
        }
    }
    let mut out = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        if let Some(&local) = star_to_local.get(&i)
            && i + 1 < plan.body_end
        {
            out.push(Token {
                text: local.to_owned(),
                line: tokens[i + 1].line,
                separated_sign: false,
                offset: None,
            });
            i += 2;
        } else {
            out.push(tokens[i].clone());
            i += 1;
        }
    }
    out
}

/// Build the [`EntryCustody`] for an in-out reallocated slot analysis: each
/// slot local starts bound to a fresh live non-null tracked identity `s0`.
fn build_entry(cfg: &LegacyCfg, plan: &SlotPlan) -> EntryCustody {
    let mut entry = EntryCustody::default();
    let base_site = first_free_site(cfg);
    for (offset, slot) in plan.slots.iter().enumerate() {
        let site = base_site + offset;
        entry.state.pointers.insert(
            slot.local.clone(),
            AbstractPointer {
                targets: BTreeSet::from([site]),
                unknown: false,
                may_be_null: false,
                derivation: super::Derivation::Identity,
            },
        );
        entry.state.resources.insert(site, super::LIVE);
        entry
            .inout_realloc_slots
            .push((slot.local.clone(), slot.formal.clone()));
        entry.inout_slot_entry_lines.insert(site, plan.body_line);
    }
    entry
}

/// Classify what `slot_var` holds at an exit state.
pub(super) fn classify_exit_slot(
    state: &AbstractState,
    slot_var: &str,
) -> (SlotExitState, Option<usize>) {
    let Some(pointer) = state.pointers.get(slot_var) else {
        return (SlotExitState::Other, None);
    };
    if pointer.unknown {
        return (SlotExitState::Other, None);
    }
    if pointer.targets.is_empty() {
        return (SlotExitState::NullOrEmpty, None);
    }
    if pointer.targets.len() == 1 && !pointer.may_be_null && pointer.derivation.is_identity() {
        let site = *pointer.targets.first().expect("single target");
        let site_is_live = state.resources.get(&site) == Some(&super::LIVE)
            && !state.nullable_sites.contains(&site)
            && !state.unresolved_effect_sites.contains(&site);
        let held = super::slot_move_route::held_elsewhere(state, site);
        return (
            SlotExitState::OneLiveNonNull {
                site_is_live,
                held_elsewhere: held,
            },
            Some(site),
        );
    }
    (SlotExitState::Other, None)
}

/// Return the sites exempted from exit-leak reporting for `slot_var`.
///
/// * `Discharge`: exempts the slot's single live non-null identity.
/// * `NoDischarge` (`NullOrEmpty`): exempts nothing, so a leaked pre-call
///   buffer is reported as `Leak` (`Unsafe`).
/// * `Refuse`: `report_exit` emits `Unsupported (inout-realloc-slot-undecided)`
///   (`Unknown`); exempting the slot's own entry/target site prevents
///   `report_leaks` from promoting an undecided `Unknown` into a false-positive
///   `Unsafe` leak.
pub(super) fn exempt_sites(
    state: &AbstractState,
    slot_var: &str,
    entry_lines: &BTreeMap<usize, usize>,
) -> Vec<usize> {
    let (exit_state, site) = classify_exit_slot(state, slot_var);
    match decide_exit(exit_state) {
        SlotExitOutcome::Discharge => site.into_iter().collect(),
        SlotExitOutcome::NoDischarge => Vec::new(),
        SlotExitOutcome::Refuse => {
            let mut exempted: Vec<usize> = site.into_iter().collect();
            if let Some(pointer) = state.pointers.get(slot_var) {
                exempted.extend(pointer.targets.iter().copied());
            }
            exempted.extend(entry_lines.keys().copied());
            exempted
        }
    }
}

/// Report any undecided exit for an in-out reallocated slot.
///
/// When a slot holds `NullOrEmpty` and at least one live site remains (e.g.
/// the pre-call buffer `s0` leaked after `*buffer = flb_sds_cat(*buffer, ...)`
/// returned `NULL`), `report_leaks` reports the `Leak` (`Unsafe`) without
/// adding a redundant `Unsupported` diagnostic. If no site is live at a
/// `NullOrEmpty` exit, or the slot is `Other` / not live / held elsewhere,
/// emit a fail-closed `Unsupported` diagnostic (`Unknown`).
pub(super) fn report_exit(
    function: &str,
    line: usize,
    slots: &[(String, String)],
    state: &AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (slot_var, formal) in slots {
        let (exit_state, _) = classify_exit_slot(state, slot_var);
        match decide_exit(exit_state) {
            SlotExitOutcome::Discharge => {}
            SlotExitOutcome::NoDischarge => {
                let has_reportable_live_site = state.resources.iter().any(|(site, status)| {
                    status & super::LIVE != 0 && !state.unresolved_effect_sites.contains(site)
                });
                if !has_reportable_live_site {
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line,
                        kind: LegacyDiagnosticKind::Unsupported {
                            description: format!(
                                "in-out reallocated slot `*{formal}`: {UNDECIDED}: slot is empty at exit with no tracked live obligation"
                            ),
                        },
                    });
                }
            }
            SlotExitOutcome::Refuse => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "in-out reallocated slot `*{formal}`: {UNDECIDED}: slot does not hold a single live non-null identity at exit"
                        ),
                    },
                });
            }
        }
    }
}

/// Analyze a function's own row under its rule-117 in-out reallocated slot plan.
pub(crate) fn analyze_row(
    tokens: &[Token],
    function: &str,
    contracts: &ResourceContracts,
    plan: &SlotPlan,
) -> Option<(LegacyFunctionSummary, Vec<super::ExitObservation>)> {
    let rewritten = rewrite_tokens(tokens, plan);
    let cfg = build_function_cfg(&rewritten, function, contracts).ok()?;
    let entry = build_entry(&cfg, plan);
    Some(analyze_cfg_with_entry(cfg, &entry))
}

/// Rule 117 W4 summary derivation: publish `resource_slot_moved(slot, nonnull)`
/// when a non-recursive body with in-out reallocated slot(s) validates `Safe`
/// with zero diagnostics and no returned custody; otherwise publish nothing
/// (so an `Unsafe` or `Unknown` body never publishes an ordinary `Borrowed`
/// summary).
pub(crate) fn infer(
    tokens: &[Token],
    function: &str,
    environment: &ResourceContracts,
    recursive: bool,
) -> SlotSummary {
    let Some(plan) = plan(tokens, function, environment) else {
        return SlotSummary::Ordinary;
    };
    let validated = if recursive {
        false
    } else {
        analyze_row(tokens, function, environment, &plan).is_some_and(|(summary, observations)| {
            summary.status == AnalysisStatus::Safe
                && summary.diagnostics.is_empty()
                && !observations.is_empty()
                && observations
                    .iter()
                    .all(|obs| matches!(obs.returned, ReturnedValue::None))
        })
    };
    match decide_publication(&plan.mentions_by_formal, recursive, validated) {
        SlotPublication::Ordinary => SlotSummary::Ordinary,
        SlotPublication::Nothing => SlotSummary::Nothing,
        SlotPublication::SlotMove(moves) => {
            let contract = ResourceFunctionContract::new(
                vec![ResourceParameterMode::Borrowed; plan.param_count],
                ResourceReturnMode::None,
            );
            let mut retaining = RetainingContract::custody_only(contract);
            retaining.slot_moves = moves;
            SlotSummary::Published(Box::new(retaining))
        }
    }
}
