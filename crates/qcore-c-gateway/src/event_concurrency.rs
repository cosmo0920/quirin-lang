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

//! C translation-unit audit pass for **libevent**, **mk_core (`mk_event`)**,
//! and **libco (`flb_coro`)** concurrency backed by
//! [`EventConcurrencyRefinementType`] (`qcore_core::event_concurrency_refinement`)
//! and [`EventConcurrencyContractTable`] (`qcore_contract::event_concurrency_contract`).

use std::collections::BTreeMap;

use qcore_contract::event_concurrency_contract::{
    EventConcurrencyContractTable, EventConcurrencyRole,
};
use qcore_core::array_refinement::RefinementVerdict;
use qcore_core::event_concurrency_refinement::{
    CoroLifecycleState, DEFAULT_EVENT_LOOP_SEAT_CAPACITY, EventBackendKind,
    EventConcurrencyDecision, EventConcurrencyRefinementType, EventConcurrencyVerdict,
    LoopLifecycleState, YieldBorrowState,
};
use qcore_core::value_refinement::QuirinRefinement;

use crate::composable_syntax::{
    SyntaxBudget, is_c_non_keyword_ident, split_balanced_ranges, strip_outer_parens_in,
};
use crate::legacy_c::{Token, matching, tokenize_with_conditionals};

/// One diagnostic emitted by [`analyze_c_units_event_concurrency`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EventConcurrencyDiagnostic {
    pub unit_path: String,
    pub function: String,
    pub line: usize,
    pub verdict: RefinementVerdict,
    pub violation: String,
    pub operation: String,
    pub reason: String,
}

/// Aggregate report returned by [`analyze_c_units_event_concurrency`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventConcurrencyReport {
    pub verdict: RefinementVerdict,
    pub checked_functions: usize,
    pub checked_ops: usize,
    pub safe_ops: usize,
    pub unknown_ops: usize,
    pub unsafe_ops: usize,
    pub diagnostics: Vec<EventConcurrencyDiagnostic>,
}

fn to_refinement_verdict(v: EventConcurrencyVerdict) -> RefinementVerdict {
    match v {
        EventConcurrencyVerdict::Safe => RefinementVerdict::Safe,
        EventConcurrencyVerdict::Unknown => RefinementVerdict::Unknown,
        EventConcurrencyVerdict::Unsafe => RefinementVerdict::Unsafe,
    }
}

#[derive(Clone, Debug, Default)]
struct FnEventState {
    evthread_locked: bool,
    loops: BTreeMap<String, EventConcurrencyRefinementType>,
    /// Owner/event root ident -> (loop_name, refinement)
    events: BTreeMap<String, (String, EventConcurrencyRefinementType)>,
    /// Return variable of a fallible event registration (`ret = mk_event_add(...)`
    /// or `fd = mk_event_timeout_create(...)`) -> `(ev_name, loop_name, pre_reg_state)`.
    /// Used to roll back registration inside failure branches (`if (ret == -1)`,
    /// `if (ret < 0)`, `if (ret != 0)`, `if (ret)`).
    reg_ret_vars: BTreeMap<String, (String, String, EventConcurrencyRefinementType)>,
    coros: BTreeMap<String, EventConcurrencyRefinementType>,
    borrows: BTreeMap<String, YieldBorrowState>,
}

impl FnEventState {
    fn join(&self, other: &Self) -> Self {
        let mut out = Self {
            evthread_locked: self.evthread_locked && other.evthread_locked,
            loops: BTreeMap::new(),
            events: BTreeMap::new(),
            reg_ret_vars: BTreeMap::new(),
            coros: BTreeMap::new(),
            borrows: BTreeMap::new(),
        };
        for (k, v) in &self.loops {
            if let Some(ov) = other.loops.get(k) {
                out.loops.insert(k.clone(), v.join(ov));
            } else {
                out.loops.insert(k.clone(), *v);
            }
        }
        for (k, ov) in &other.loops {
            out.loops.entry(k.clone()).or_insert(*ov);
        }

        for (k, (l, v)) in &self.events {
            if let Some((ol, ov)) = other.events.get(k) {
                let loop_name = if l == ol { l.clone() } else { String::new() };
                out.events.insert(k.clone(), (loop_name, v.join(ov)));
            } else {
                // Registered on one arm only -> join with unregistered
                let unreg = EventConcurrencyRefinementType::mk_core_loop(v.seat_capacity);
                out.events.insert(k.clone(), (l.clone(), v.join(&unreg)));
            }
        }
        for (k, (ol, ov)) in &other.events {
            if !self.events.contains_key(k) {
                let unreg = EventConcurrencyRefinementType::mk_core_loop(ov.seat_capacity);
                out.events.insert(k.clone(), (ol.clone(), unreg.join(ov)));
            }
        }

        for (k, v) in &self.coros {
            if let Some(ov) = other.coros.get(k) {
                out.coros.insert(k.clone(), v.join(ov));
            } else {
                out.coros.insert(k.clone(), *v);
            }
        }
        for (k, ov) in &other.coros {
            out.coros.entry(k.clone()).or_insert(*ov);
        }

        for (k, v) in &self.borrows {
            if let Some(ov) = other.borrows.get(k) {
                out.borrows.insert(k.clone(), v.join(*ov));
            } else {
                out.borrows.insert(k.clone(), *v);
            }
        }
        for (k, ov) in &other.borrows {
            out.borrows.entry(k.clone()).or_insert(*ov);
        }

        out
    }
}

/// Analyze C translation units `(unit_path, source)` using the standard
/// `libevent`, `mk_core`, and `libco` contracts.
#[must_use]
pub fn analyze_c_units_event_concurrency(units: &[(String, String)]) -> EventConcurrencyReport {
    analyze_c_units_event_concurrency_with_contracts(
        units,
        &EventConcurrencyContractTable::standard_models(),
    )
}

/// Analyze C translation units `(unit_path, source)` using `contracts`.
#[must_use]
pub fn analyze_c_units_event_concurrency_with_contracts(
    units: &[(String, String)],
    contracts: &EventConcurrencyContractTable,
) -> EventConcurrencyReport {
    let mut report = EventConcurrencyReport {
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
        // Unit-level scan for `evthread_use_pthreads` / `evthread_use_windows_threads`
        let tu_evthread_locked = tokens.iter().any(|t| {
            matches!(
                contracts.role_of(&t.text),
                Some(EventConcurrencyRole::LoopEnableThreadSafety)
            )
        });

        let mut idx = 0usize;
        while idx < tokens.len() {
            if is_c_non_keyword_ident(&tokens[idx].text)
                && tokens.get(idx + 1).is_some_and(|t| t.text == "(")
                && let Some(close_paren) = matching(&tokens, idx + 1, "(", ")")
                && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
                && let Some(close_brace) = matching(&tokens, close_paren + 1, "{", "}")
            {
                let func_name = tokens[idx].text.clone();
                let params = parse_pointer_params(&tokens[idx + 2..close_paren]);
                let body = &tokens[close_paren + 2..close_brace];
                report.checked_functions += 1;

                let mut state = FnEventState {
                    evthread_locked: tu_evthread_locked,
                    ..FnEventState::default()
                };
                for p in params {
                    state.borrows.insert(p, YieldBorrowState::BorrowedFresh);
                }

                analyze_block(
                    unit_path,
                    &func_name,
                    body,
                    contracts,
                    &mut state,
                    &mut report,
                    0,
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

fn parse_pointer_params(param_tokens: &[Token]) -> Vec<String> {
    let mut out = Vec::new();
    let ranges = split_balanced_ranges(param_tokens, |t| t.text.as_str(), SyntaxBudget::default())
        .unwrap_or_default();
    for (s, e) in ranges {
        let slice = &param_tokens[s..e];
        let has_star = slice.iter().any(|t| t.text == "*");
        if !has_star {
            continue;
        }
        if let Some(last) = slice.iter().rev().find(|t| is_c_non_keyword_ident(&t.text)) {
            out.push(last.text.clone());
        }
    }
    out
}

fn record_decision(
    unit_path: &str,
    func_name: &str,
    line: usize,
    op: &str,
    decision: EventConcurrencyDecision,
    reason: String,
    report: &mut EventConcurrencyReport,
) {
    report.checked_ops += 1;
    let rv = to_refinement_verdict(decision.verdict);
    report.verdict = report.verdict.join(rv);
    match rv {
        RefinementVerdict::Safe => report.safe_ops += 1,
        RefinementVerdict::Unknown => {
            report.unknown_ops += 1;
            report.diagnostics.push(EventConcurrencyDiagnostic {
                unit_path: unit_path.to_owned(),
                function: func_name.to_owned(),
                line,
                verdict: rv,
                violation: decision.violation.as_str().to_owned(),
                operation: op.to_owned(),
                reason,
            });
        }
        RefinementVerdict::Unsafe => {
            report.unsafe_ops += 1;
            report.diagnostics.push(EventConcurrencyDiagnostic {
                unit_path: unit_path.to_owned(),
                function: func_name.to_owned(),
                line,
                verdict: rv,
                violation: decision.violation.as_str().to_owned(),
                operation: op.to_owned(),
                reason,
            });
        }
    }
}

/// Extract the root C identifier of an argument expression (e.g. `&owner->ev` -> `"owner"`,
/// `(struct mk_event *) ev` -> `"ev"`).
fn extract_root_ident(tokens: &[Token]) -> Option<String> {
    let stripped = strip_outer_parens_in(tokens, |t| t.text.as_str(), SyntaxBudget::default())
        .unwrap_or(tokens);
    let mut i = 0usize;
    while i < stripped.len() {
        let t = stripped[i].text.as_str();
        if t == "&" || t == "*" {
            i += 1;
            continue;
        }
        // Skip leading C-style cast `(type *)`
        if t == "("
            && let Some(close) = matching(stripped, i, "(", ")")
            && close + 1 < stripped.len()
        {
            i = close + 1;
            continue;
        }
        if is_c_non_keyword_ident(t) {
            return Some(t.to_owned());
        }
        break;
    }
    None
}

fn extract_const_int(tokens: &[Token]) -> Option<i128> {
    let stripped = strip_outer_parens_in(tokens, |t| t.text.as_str(), SyntaxBudget::default())
        .unwrap_or(tokens);
    if stripped.len() == 1 {
        stripped[0]
            .text
            .trim_end_matches(['u', 'U', 'l', 'L'])
            .parse::<i128>()
            .ok()
    } else {
        None
    }
}

fn reg_failure_branch_rollback(
    cond: &[Token],
    reg_ret_vars: &BTreeMap<String, (String, String, EventConcurrencyRefinementType)>,
) -> Option<(String, String, EventConcurrencyRefinementType)> {
    let stripped =
        strip_outer_parens_in(cond, |t| t.text.as_str(), SyntaxBudget::default()).unwrap_or(cond);
    let texts: Vec<&str> = stripped.iter().map(|t| t.text.as_str()).collect();
    let var = match texts.as_slice() {
        [v] => Some(*v),
        [v, "!=", "0"] | ["0", "!=", v] | [v, "!", "=", "0"] | ["0", "!", "=", v] => Some(*v),
        [v, "<", "0"] | ["0", ">", v] => Some(*v),
        [v, "==", "-", "1"]
        | ["-", "1", "==", v]
        | [v, "=", "=", "-", "1"]
        | ["-", "1", "=", "=", v] => Some(*v),
        [v, "<=", "-", "1"] | [v, "<", "=", "-", "1"] => Some(*v),
        _ => None,
    }?;
    reg_ret_vars.get(var).cloned()
}

fn block_ends_with_early_exit(tokens: &[Token]) -> bool {
    let mut i = 0usize;
    while i < tokens.len() {
        let t = tokens[i].text.as_str();
        if t == "{"
            && let Some(close) = matching(tokens, i, "{", "}")
        {
            i = close + 1;
            continue;
        }
        if matches!(t, "return" | "goto") {
            return true;
        }
        i += 1;
    }
    false
}

fn analyze_block(
    unit_path: &str,
    func_name: &str,
    body: &[Token],
    contracts: &EventConcurrencyContractTable,
    state: &mut FnEventState,
    report: &mut EventConcurrencyReport,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    let mut i = 0usize;
    while i < body.len() {
        // Handle `if (cond) { then } [else { else }]`
        if body[i].text == "if"
            && body.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close_cond) = matching(body, i + 1, "(", ")")
            && body.get(close_cond + 1).is_some_and(|t| t.text == "{")
            && let Some(close_then) = matching(body, close_cond + 1, "{", "}")
        {
            let cond = &body[i + 2..close_cond];
            let then_body = &body[close_cond + 2..close_then];

            // If condition tests a previously yield-invalidated borrow (`if (!p)` or `if (p != NULL)`),
            // treat that borrow as re-validated on the surviving path.
            let cond_revalidated: Vec<String> = cond
                .iter()
                .filter(|t| is_c_non_keyword_ident(&t.text))
                .filter(|t| {
                    state.borrows.get(&t.text) == Some(&YieldBorrowState::InvalidatedAcrossYield)
                })
                .map(|t| t.text.clone())
                .collect();

            let mut then_state = state.clone();
            // If `cond` is a registration-failure check on a tracked return var
            // (`ret`, `ret != 0`, `ret < 0`, `ret == -1`, `fd < 0`, `fd == -1`),
            // roll back that event's registration on `then_state`.
            if let Some((ev_name, loop_name, pre_st)) =
                reg_failure_branch_rollback(cond, &state.reg_ret_vars)
            {
                then_state.events.insert(ev_name, (loop_name, pre_st));
            }
            analyze_block(
                unit_path,
                func_name,
                then_body,
                contracts,
                &mut then_state,
                report,
                depth + 1,
            );
            let then_exits = block_ends_with_early_exit(then_body);

            if body.get(close_then + 1).is_some_and(|t| t.text == "else")
                && body.get(close_then + 2).is_some_and(|t| t.text == "{")
                && let Some(close_else) = matching(body, close_then + 2, "{", "}")
            {
                let else_body = &body[close_then + 3..close_else];
                let mut else_state = state.clone();
                analyze_block(
                    unit_path,
                    func_name,
                    else_body,
                    contracts,
                    &mut else_state,
                    report,
                    depth + 1,
                );
                let else_exits = block_ends_with_early_exit(else_body);
                *state = match (then_exits, else_exits) {
                    (true, false) => else_state,
                    (false, true) => then_state,
                    _ => then_state.join(&else_state),
                };
                i = close_else + 1;
                continue;
            }

            if then_exits {
                for name in cond_revalidated {
                    state.borrows.insert(name, YieldBorrowState::Revalidated);
                }
            } else {
                *state = state.join(&then_state);
            }
            i = close_then + 1;
            continue;
        }

        // Check dereference of yield-invalidated borrow (`p->field`, supporting
        // both single-token `->` and two-token `-` `>`).
        let is_arrow = body.get(i + 1).is_some_and(|t| t.text == "->")
            || (body.get(i + 1).is_some_and(|t| t.text == "-")
                && body.get(i + 2).is_some_and(|t| t.text == ">"));
        if is_c_non_keyword_ident(&body[i].text)
            && is_arrow
            && let Some(&YieldBorrowState::InvalidatedAcrossYield) =
                state.borrows.get(&body[i].text)
        {
            let var = &body[i].text;
            let st = EventConcurrencyRefinementType {
                borrow_state: YieldBorrowState::InvalidatedAcrossYield,
                ..EventConcurrencyRefinementType::libco_coro(true, CoroLifecycleState::Running)
            };
            let decision = st.check_yield_borrow_use();
            record_decision(
                unit_path,
                func_name,
                body[i].line,
                &format!("{var}->..."),
                decision,
                format!(
                    "borrowed pointer `{var}` dereferenced across cooperative yield without re-validation"
                ),
                report,
            );
            // Only report once per invalidation epoch
            state.borrows.insert(var.clone(), YieldBorrowState::Unknown);
        }

        // Check call expressions `callee(args...)` (optionally assigned `lhs = callee(args...)`)
        if is_c_non_keyword_ident(&body[i].text)
            && body.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close_paren) = matching(body, i + 1, "(", ")")
        {
            let callee = &body[i].text;
            if let Some(role) = contracts.role_of(callee) {
                let lhs_var = if i >= 2
                    && body[i - 1].text == "="
                    && is_c_non_keyword_ident(&body[i - 2].text)
                {
                    Some(body[i - 2].text.clone())
                } else {
                    None
                };
                let arg_tokens = &body[i + 2..close_paren];
                let arg_ranges =
                    split_balanced_ranges(arg_tokens, |t| t.text.as_str(), SyntaxBudget::default())
                        .unwrap_or_default();
                let args: Vec<&[Token]> = arg_ranges
                    .into_iter()
                    .map(|(s, e)| &arg_tokens[s..e])
                    .collect();

                apply_contracted_call(
                    unit_path,
                    func_name,
                    body[i].line,
                    callee,
                    role,
                    lhs_var.as_deref(),
                    &args,
                    state,
                    report,
                );
                i = close_paren + 1;
                continue;
            }
        }

        i += 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_contracted_call(
    unit_path: &str,
    func_name: &str,
    line: usize,
    callee: &str,
    role: &EventConcurrencyRole,
    lhs_var: Option<&str>,
    args: &[&[Token]],
    state: &mut FnEventState,
    report: &mut EventConcurrencyReport,
) {
    match role {
        EventConcurrencyRole::LoopEnableThreadSafety => {
            state.evthread_locked = true;
            record_decision(
                unit_path,
                func_name,
                line,
                callee,
                EventConcurrencyDecision::SAFE,
                String::new(),
                report,
            );
        }
        EventConcurrencyRole::LoopCreate {
            backend,
            default_capacity,
            capacity_arg,
        } => {
            let cap = capacity_arg
                .and_then(|idx| args.get(idx))
                .and_then(|toks| extract_const_int(toks))
                .filter(|&c| c > 0)
                .unwrap_or(*default_capacity);
            let st = match backend {
                EventBackendKind::Libevent { .. } => {
                    EventConcurrencyRefinementType::libevent_loop(state.evthread_locked, cap)
                }
                _ => EventConcurrencyRefinementType::mk_core_loop(cap),
            };
            if let Some(lhs) = lhs_var {
                state.loops.insert(lhs.to_owned(), st);
            }
            let _ = st.refinement_verdict();
            record_decision(
                unit_path,
                func_name,
                line,
                callee,
                EventConcurrencyDecision::SAFE,
                String::new(),
                report,
            );
        }
        EventConcurrencyRole::LoopDestroy { loop_arg, .. } => {
            let loop_name = args
                .get(*loop_arg)
                .and_then(|t| extract_root_ident(t))
                .unwrap_or_default();
            if let Some(loop_st) = state.loops.get(&loop_name).copied() {
                let (decision, next) = loop_st.check_loop_destroy();
                state.loops.insert(loop_name.clone(), next);
                record_decision(
                    unit_path,
                    func_name,
                    line,
                    callee,
                    decision,
                    format!(
                        "loop `{loop_name}` destroy: {}",
                        decision.violation.as_str()
                    ),
                    report,
                );
                // Mark all events bound to this loop as having a destroyed loop
                for (ev_loop, ev_st) in state.events.values_mut() {
                    if *ev_loop == loop_name {
                        ev_st.loop_state = LoopLifecycleState::Destroyed;
                    }
                }
            }
        }
        EventConcurrencyRole::EventRegister {
            backend,
            loop_arg,
            event_arg,
        } => {
            let loop_name = args
                .get(*loop_arg)
                .and_then(|t| extract_root_ident(t))
                .unwrap_or_default();
            let ev_name = args
                .get(*event_arg)
                .and_then(|t| extract_root_ident(t))
                .unwrap_or_default();
            if ev_name.is_empty() {
                return;
            }
            let loop_st = state
                .loops
                .get(&loop_name)
                .copied()
                .unwrap_or_else(|| match backend {
                    EventBackendKind::Libevent { .. } => {
                        EventConcurrencyRefinementType::libevent_loop(
                            state.evthread_locked,
                            DEFAULT_EVENT_LOOP_SEAT_CAPACITY,
                        )
                    }
                    _ => EventConcurrencyRefinementType::mk_core_loop(
                        DEFAULT_EVENT_LOOP_SEAT_CAPACITY,
                    ),
                });
            let (decision, next_loop) = loop_st.check_register();
            if !loop_name.is_empty() {
                state.loops.insert(loop_name.clone(), next_loop);
            }
            if let Some(lhs) = lhs_var {
                state.reg_ret_vars.insert(
                    lhs.to_owned(),
                    (ev_name.clone(), loop_name.clone(), loop_st),
                );
            }
            state.events.insert(ev_name.clone(), (loop_name, next_loop));
            record_decision(
                unit_path,
                func_name,
                line,
                callee,
                decision,
                format!(
                    "event `{ev_name}` register via `{callee}`: {}",
                    decision.violation.as_str()
                ),
                report,
            );
        }
        EventConcurrencyRole::EventUnregister {
            loop_arg,
            event_arg,
            ..
        } => {
            let call_loop = loop_arg
                .and_then(|idx| args.get(idx))
                .and_then(|t| extract_root_ident(t));
            let Some(ev_name) = args.get(*event_arg).and_then(|t| extract_root_ident(t)) else {
                return;
            };
            if let Some((reg_loop, ev_st)) = state.events.get(&ev_name).cloned() {
                let same_loop = match (&call_loop, reg_loop.is_empty()) {
                    (Some(cl), false) => *cl == reg_loop,
                    _ => true,
                };
                let (decision, next_ev) = ev_st.check_unregister(same_loop);
                state
                    .events
                    .insert(ev_name.clone(), (reg_loop.clone(), next_ev));
                if same_loop && !reg_loop.is_empty() {
                    state.loops.insert(reg_loop, next_ev);
                }
                record_decision(
                    unit_path,
                    func_name,
                    line,
                    callee,
                    decision,
                    format!(
                        "event `{ev_name}` unregister via `{callee}`: {}",
                        decision.violation.as_str()
                    ),
                    report,
                );
            }
        }
        EventConcurrencyRole::OwnerFree { ptr_arg } => {
            let Some(ptr_name) = args.get(*ptr_arg).and_then(|t| extract_root_ident(t)) else {
                return;
            };
            if let Some((_, ev_st)) = state.events.get(&ptr_name) {
                let decision = ev_st.check_owner_free();
                record_decision(
                    unit_path,
                    func_name,
                    line,
                    callee,
                    decision,
                    format!(
                        "freeing `{ptr_name}` while event registration state is {:?} on {:?} loop",
                        ev_st.reg_state, ev_st.loop_state
                    ),
                    report,
                );
            }
        }
        EventConcurrencyRole::CoroCreate { mp_tls } => {
            if let Some(lhs) = lhs_var {
                state.coros.insert(
                    lhs.to_owned(),
                    EventConcurrencyRefinementType::libco_coro(
                        *mp_tls,
                        CoroLifecycleState::Created,
                    ),
                );
            }
            record_decision(
                unit_path,
                func_name,
                line,
                callee,
                EventConcurrencyDecision::SAFE,
                String::new(),
                report,
            );
        }
        EventConcurrencyRole::CoroActive => {
            if let Some(lhs) = lhs_var {
                state.coros.insert(
                    lhs.to_owned(),
                    EventConcurrencyRefinementType::libco_coro(true, CoroLifecycleState::Primary),
                );
            }
            record_decision(
                unit_path,
                func_name,
                line,
                callee,
                EventConcurrencyDecision::SAFE,
                String::new(),
                report,
            );
        }
        EventConcurrencyRole::CoroSwitch { coro_arg } => {
            let coro_name = args
                .get(*coro_arg)
                .and_then(|t| extract_root_ident(t))
                .unwrap_or_default();
            let coro_st = state.coros.get(&coro_name).copied().unwrap_or_else(|| {
                EventConcurrencyRefinementType::libco_coro(true, CoroLifecycleState::Suspended)
            });
            let (decision, next_coro) = coro_st.check_coro_switch(false);
            if !coro_name.is_empty() {
                state.coros.insert(coro_name.clone(), next_coro);
            }
            // Invalidate borrowed pointers across cooperative yield boundary
            for b in state.borrows.values_mut() {
                if matches!(
                    b,
                    YieldBorrowState::BorrowedFresh | YieldBorrowState::Revalidated
                ) {
                    *b = YieldBorrowState::InvalidatedAcrossYield;
                }
            }
            record_decision(
                unit_path,
                func_name,
                line,
                callee,
                decision,
                format!(
                    "coroutine `{coro_name}` switch via `{callee}`: {}",
                    decision.violation.as_str()
                ),
                report,
            );
        }
        EventConcurrencyRole::CoroDelete { coro_arg } => {
            let Some(coro_name) = args.get(*coro_arg).and_then(|t| extract_root_ident(t)) else {
                return;
            };
            // Direct nested call `co_delete(co_active())`
            let is_direct_active = args
                .get(*coro_arg)
                .is_some_and(|toks| toks.iter().any(|t| t.text == "co_active"));
            let coro_st = if is_direct_active {
                EventConcurrencyRefinementType::libco_coro(true, CoroLifecycleState::Primary)
            } else {
                state.coros.get(&coro_name).copied().unwrap_or_else(|| {
                    EventConcurrencyRefinementType::libco_coro(true, CoroLifecycleState::Suspended)
                })
            };
            let (decision, next_coro) = coro_st.check_coro_delete();
            state.coros.insert(coro_name.clone(), next_coro);
            record_decision(
                unit_path,
                func_name,
                line,
                callee,
                decision,
                format!(
                    "coroutine `{coro_name}` delete via `{callee}`: {}",
                    decision.violation.as_str()
                ),
                report,
            );
        }
        EventConcurrencyRole::EventWait { .. } | EventConcurrencyRole::ChannelSync { .. } => {
            record_decision(
                unit_path,
                func_name,
                line,
                callee,
                EventConcurrencyDecision::SAFE,
                String::new(),
                report,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mk_core_safe_lifecycle_and_uaf_detection() {
        let src = r#"
void safe_owner(struct owner *o) {
    void *evl = mk_event_loop_create(256);
    mk_event_add(evl, 3, 1, 1, &o->ev);
    mk_event_del(evl, &o->ev);
    free(o);
    mk_event_loop_destroy(evl);
}

void unsafe_uaf_owner(struct owner *o) {
    void *evl = mk_event_loop_create(256);
    mk_event_add(evl, 3, 1, 1, &o->ev);
    free(o);
    mk_event_loop_destroy(evl);
}
"#;
        let report = analyze_c_units_event_concurrency(&[("t.c".to_owned(), src.to_owned())]);
        assert_eq!(report.verdict, RefinementVerdict::Unsafe);
        assert_eq!(report.checked_functions, 2);
        assert!(report.diagnostics.iter().any(|d| {
            d.function == "unsafe_uaf_owner"
                && d.verdict == RefinementVerdict::Unsafe
                && d.violation == "use-after-release"
        }));
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.function == "safe_owner")
        );
    }

    #[test]
    fn libco_primary_delete_destroyed_resume_and_yield_borrow() {
        let src = r#"
void bad_coro_ops(struct item *p) {
    void *main_co = co_active();
    co_delete(main_co);

    void *c = co_create(4096, entry, 0);
    co_delete(c);
    co_switch(c);
}

void bad_yield_borrow(struct item *p) {
    void *c = co_create(4096, entry, 0);
    co_switch(c);
    int x = p->val;
}

void safe_revalidated_yield_borrow(struct item *p) {
    void *c = co_create(4096, entry, 0);
    co_switch(c);
    if (!p) {
        return;
    }
    int x = p->val;
}
"#;
        let report = analyze_c_units_event_concurrency(&[("c.c".to_owned(), src.to_owned())]);
        assert_eq!(report.verdict, RefinementVerdict::Unsafe);
        assert!(report.diagnostics.iter().any(|d| {
            d.function == "bad_coro_ops"
                && d.verdict == RefinementVerdict::Unsafe
                && d.violation == "delete-active-or-primary-coro"
        }));
        assert!(report.diagnostics.iter().any(|d| {
            d.function == "bad_coro_ops"
                && d.verdict == RefinementVerdict::Unsafe
                && d.violation == "resume-destroyed-coro"
        }));
        assert!(report.diagnostics.iter().any(|d| {
            d.function == "bad_yield_borrow"
                && d.verdict == RefinementVerdict::Unknown
                && d.violation == "yield-invalidated-borrow"
        }));
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.function == "safe_revalidated_yield_borrow")
        );
    }

    #[test]
    fn libevent_seat_budget_and_unmatched_del_poisoning() {
        let src = r#"
void bad_unmatched_del(struct owner *o) {
    void *evl1 = mk_event_loop_create(256);
    void *evl2 = mk_event_loop_create(256);
    mk_event_add(evl1, 3, 1, 1, &o->ev);
    mk_event_del(evl2, &o->ev);
    free(o);
}

void safe_libevent_cycle(struct event *ev) {
    evthread_use_pthreads();
    void *base = event_base_new();
    event_add(ev, 0);
    event_del(ev);
    free(ev);
    event_base_free(base);
}
"#;
        let report = analyze_c_units_event_concurrency(&[("le.c".to_owned(), src.to_owned())]);
        assert_eq!(report.verdict, RefinementVerdict::Unsafe);
        assert!(report.diagnostics.iter().any(|d| {
            d.function == "bad_unmatched_del" && d.violation == "unmatched-removal-poisoned"
        }));
        assert!(
            report.diagnostics.iter().any(|d| {
                d.function == "bad_unmatched_del" && d.violation == "use-after-release"
            })
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.function == "safe_libevent_cycle")
        );
    }

    #[test]
    fn registration_failure_branch_rolls_back_registration_before_free() {
        let src = r#"
void safe_on_reg_failure(struct owner *o) {
    void *evl = mk_event_loop_create(256);
    int fd = mk_event_timeout_create(evl, 1, 0, &o->ev);
    if (fd == -1) {
        free(o);
        return;
    }
    mk_event_timeout_destroy(evl, &o->ev);
    free(o);
    mk_event_loop_destroy(evl);
}

void safe_on_nonzero_ret(struct owner *o) {
    void *evl = mk_event_loop_create(256);
    int ret = mk_event_add(evl, 3, 1, 1, &o->ev);
    if (ret) {
        free(o);
        return;
    }
    mk_event_del(evl, &o->ev);
    free(o);
    mk_event_loop_destroy(evl);
}

void still_unsafe_after_success(struct owner *o) {
    void *evl = mk_event_loop_create(256);
    int ret = mk_event_add(evl, 3, 1, 1, &o->ev);
    if (ret == -1) {
        free(o);
        return;
    }
    free(o);
}
"#;
        let report = analyze_c_units_event_concurrency(&[("regfail.c".to_owned(), src.to_owned())]);
        assert_eq!(report.verdict, RefinementVerdict::Unsafe);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.function == "safe_on_reg_failure")
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.function == "safe_on_nonzero_ret")
        );
        assert!(report.diagnostics.iter().any(|d| {
            d.function == "still_unsafe_after_success"
                && d.verdict == RefinementVerdict::Unsafe
                && d.violation == "use-after-release"
        }));
    }
}
