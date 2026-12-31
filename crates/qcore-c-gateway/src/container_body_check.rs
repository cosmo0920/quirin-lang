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

//! Card **W45-CONTAINER-CLAUSE-BODY-CHECK**: per-path body check for declared
//! container clauses (`resource_published` and `resource_unpublished`, contract
//! spec §C04.8 / §C06.4).
//!
//! # Why
//!
//! Before this card, `resource_published(elem, container)` and
//! `resource_unpublished(elem)` were applied at call sites only: no pass
//! checked a declared container clause against the defining C body it names,
//! so a contradicting body (no-op, early return skipping the link/unlink, or
//! linking instead of unlinking) could stay unchecked and never be refuted.
//!
//! # Three-way verdict (fail-closed)
//!
//! For each declared `ContainerEffect::Published` or
//! `ContainerEffect::Unpublished` clause on a function defined in the current
//! translation unit, every normal exit path of the body is classified into one
//! of three outcomes:
//!
//! * **`Satisfied`** — the path has no opaque effects and performs the
//!   intrusive-list link of `elem` into `container` (direct stores or via a
//!   same-TU helper such as `__mk_list_add` / `__cfl_list_add` or a contracted
//!   `resource_published` callee) or unlink of `elem` (direct stores or via a
//!   same-TU helper such as `__mk_list_del` / `__cfl_list_del` or a contracted
//!   `resource_unpublished` callee).
//! * **`Contradicted`** — the path has no opaque effects and reaches a normal
//!   exit without performing the declared link/unlink.
//! * **`Opaque`** — the path encounters complex, unrecognized, or unmodeled
//!   constructs (unknown calls, loops, switches, gotos, arbitrary pointer
//!   stores, etc.).
//!
//! Across all normal exit paths:
//!
//! * If **any** reachable normal exit path is `Contradicted` →
//!   [`ContainerBodyVerdict::Refuted`] (withdrawn as the third refutation arm
//!   of §C06.4 alongside counted-user and custody-duty refutations).
//! * Else if **every** normal exit path is `Satisfied` (and there is at least
//!   one normal exit path) → [`ContainerBodyVerdict::Verified`].
//! * Else → [`ContainerBodyVerdict::Undecided`] (fail-closed: never silently
//!   verified and never falsely refuted).
//!
//! The Lean 4 parity model is `QCore.ContainerClauseBodyCheck`.

use std::collections::BTreeMap;

use qcore_schemas::contract::{ContainerEffect, ResourceContracts};
use qcore_schemas::contract_refutation::RefutationKind;

use crate::legacy_c::refuted_contract::BodyRefutation;
use crate::legacy_c::{Token, find_function_body, function_parameters, matching, tokenize};

/// Maximum number of active paths explored per function body before failing
/// closed to `Opaque` (`Undecided`).
const MAX_PATHS: usize = 64;

/// Maximum helper-inlining depth for same-TU helpers such as `__mk_list_add`
/// / `__cfl_list_add` / `__mk_list_del` / `__cfl_list_del`.
const MAX_INLINE_DEPTH: usize = 2;

/// A declared container clause being checked against a defining body.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContainerClause {
    /// `resource_published(entry, container)`
    Published {
        entry_param: usize,
        container_param: usize,
    },
    /// `resource_unpublished(entry[, link_member])`
    Unpublished {
        entry_param: usize,
        link_member: Option<String>,
    },
}

/// Three-way verdict of checking a declared container clause against its
/// defining C body (mirrors `QCore.ContainerClauseBodyCheck.ContainerBodyVerdict`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContainerBodyVerdict {
    /// Every normal exit path performs the declared intrusive-list link or
    /// unlink.
    Verified,
    /// A reachable normal exit path contradicts the declared container clause.
    Refuted,
    /// Complex, opaque, or unrecognized body shape: fail-closed (neither
    /// verified nor falsely refuted).
    Undecided,
}

/// Per-path exit outcome (mirrors `QCore.ContainerClauseBodyCheck.PathOutcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PathOutcome {
    Satisfied,
    Contradicted,
    Opaque,
}

/// Result of checking one declared container clause against one function body.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContainerClauseCheckResult {
    pub clause: ContainerClause,
    pub clause_spelling: String,
    pub verdict: ContainerBodyVerdict,
    pub line: usize,
    pub reason: String,
}

/// Combine per-path exit outcomes into the three-way verdict (mirrors
/// `QCore.ContainerClauseBodyCheck.checkPaths`).
#[must_use]
pub fn combine_path_outcomes(outcomes: &[PathOutcome]) -> ContainerBodyVerdict {
    if outcomes.is_empty() {
        return ContainerBodyVerdict::Undecided;
    }
    if outcomes.contains(&PathOutcome::Contradicted) {
        return ContainerBodyVerdict::Refuted;
    }
    if outcomes
        .iter()
        .all(|outcome| *outcome == PathOutcome::Satisfied)
    {
        return ContainerBodyVerdict::Verified;
    }
    ContainerBodyVerdict::Undecided
}

/// Check every declared container clause of `function` against its body in
/// `source`. Convenience wrapper over [`check_function_tokens`] for callers
/// holding C source text directly.
#[must_use]
pub fn check_function_source(
    source: &str,
    function: &str,
    contracts: &ResourceContracts,
) -> Vec<ContainerClauseCheckResult> {
    let tokens = tokenize(source);
    check_function_tokens(&tokens, function, contracts)
}

/// Check every declared container clause of `function` against its defining
/// body in `tokens`. Returns empty when `function` has no contract, declares
/// no `resource_published`/`resource_unpublished` clause, or has no body in
/// `tokens`.
#[must_use]
pub(crate) fn check_function_tokens(
    tokens: &[Token],
    function: &str,
    contracts: &ResourceContracts,
) -> Vec<ContainerClauseCheckResult> {
    let Some(contract) = contracts.contract(function) else {
        return Vec::new();
    };
    let clauses = declared_clauses(contract);
    if clauses.is_empty() {
        return Vec::new();
    }
    let Some((open_brace, fn_line)) = find_function_body(tokens, function) else {
        return Vec::new();
    };
    let Some(close_brace) = matching(tokens, open_brace, "{", "}") else {
        return clauses
            .into_iter()
            .map(|clause| ContainerClauseCheckResult {
                clause_spelling: clause_spelling(&clause),
                clause,
                verdict: ContainerBodyVerdict::Undecided,
                line: fn_line,
                reason: "unbalanced function body braces; container clause check is undecided"
                    .to_owned(),
            })
            .collect();
    };
    let body_tokens = fuse_tokens(&tokens[open_brace + 1..close_brace]);
    let close_line = tokens.get(close_brace).map_or(fn_line, |token| token.line);
    let params = function_parameters(tokens, function);

    clauses
        .into_iter()
        .map(|clause| {
            check_single_clause(
                tokens,
                function,
                fn_line,
                close_line,
                &body_tokens,
                params.as_deref(),
                contracts,
                clause,
            )
        })
        .collect()
}

/// The refuted container clauses of `function`'s own body, formatted as
/// [`BodyRefutation`] records for `legacy_refuted_contract`.
#[must_use]
pub(crate) fn refuted_own_clauses(
    tokens: &[Token],
    function: &str,
    contracts: &ResourceContracts,
) -> Vec<BodyRefutation> {
    check_function_tokens(tokens, function, contracts)
        .into_iter()
        .filter(|result| result.verdict == ContainerBodyVerdict::Refuted)
        .map(|result| BodyRefutation {
            kind: RefutationKind::ContainerClause,
            clause: result.clause_spelling,
            line: result.line,
            reason: result.reason,
        })
        .collect()
}

fn declared_clauses(
    contract: &qcore_schemas::contract::ResourceFunctionContract,
) -> Vec<ContainerClause> {
    contract
        .container_effects
        .iter()
        .filter_map(|(&entry_param, effect)| match effect {
            ContainerEffect::Published {
                container_parameter,
            } => Some(ContainerClause::Published {
                entry_param,
                container_param: *container_parameter,
            }),
            ContainerEffect::Unpublished => Some(ContainerClause::Unpublished {
                entry_param,
                link_member: contract.link_members.get(&entry_param).cloned(),
            }),
            ContainerEffect::ElementsReleased => None,
        })
        .collect()
}

fn clause_spelling(clause: &ContainerClause) -> String {
    match clause {
        ContainerClause::Published {
            entry_param,
            container_param,
        } => format!("resource_published(#{entry_param}, #{container_param})"),
        ContainerClause::Unpublished {
            entry_param,
            link_member: Some(member),
        } => format!("resource_unpublished(#{entry_param}, {member})"),
        ContainerClause::Unpublished {
            entry_param,
            link_member: None,
        } => format!("resource_unpublished(#{entry_param})"),
    }
}

#[derive(Clone, Debug)]
struct FusedToken {
    text: String,
    line: usize,
}

fn fuse_tokens(tokens: &[Token]) -> Vec<FusedToken> {
    let texts = tokens.iter().map(|t| t.text.as_str()).collect::<Vec<_>>();
    crate::legacy_c::container_publication::fuse(&texts)
        .into_iter()
        .map(|(text, start_idx)| FusedToken {
            text,
            line: tokens.get(start_idx).map_or(0, |t| t.line),
        })
        .collect()
}

fn is_identifier(token: &str) -> bool {
    token
        .chars()
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && token.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ExprAtom {
    Entry,
    Container,
    EntryPrev,
    EntryNext,
    ContainerPrev,
    ContainerNext,
    OtherParam(usize),
    OtherParamPrev(usize),
    OtherParamNext(usize),
    NullLit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct LinkWrites {
    elem_prev_linked: bool,
    elem_next_linked: bool,
    container_prev_to_elem: bool,
    container_next_to_elem: bool,
    elem_prev_cleared: bool,
    elem_next_cleared: bool,
    elem_self_init: bool,
    unlinked_prev_next: bool,
    unlinked_next_prev: bool,
    delegated_linked: bool,
    delegated_unlinked: bool,
}

impl LinkWrites {
    fn is_linked(&self) -> bool {
        self.delegated_linked
            || (self.elem_prev_linked
                && self.elem_next_linked
                && (self.container_prev_to_elem || self.container_next_to_elem)
                && !self.elem_prev_cleared
                && !self.elem_next_cleared
                && !self.elem_self_init)
    }

    fn is_unlinked(&self) -> bool {
        self.delegated_unlinked
            || (self.unlinked_prev_next
                && self.unlinked_next_prev
                && !self.elem_prev_linked
                && !self.elem_next_linked)
    }

    fn absorb(&mut self, other: &Self) {
        self.elem_prev_linked |= other.elem_prev_linked;
        self.elem_next_linked |= other.elem_next_linked;
        self.container_prev_to_elem |= other.container_prev_to_elem;
        self.container_next_to_elem |= other.container_next_to_elem;
        if other.elem_prev_linked {
            self.elem_prev_cleared = false;
        }
        if other.elem_next_linked {
            self.elem_next_cleared = false;
        }
        self.elem_prev_cleared |= other.elem_prev_cleared;
        self.elem_next_cleared |= other.elem_next_cleared;
        self.elem_self_init |= other.elem_self_init;
        self.unlinked_prev_next |= other.unlinked_prev_next;
        self.unlinked_next_prev |= other.unlinked_next_prev;
        self.delegated_linked |= other.delegated_linked;
        self.delegated_unlinked |= other.delegated_unlinked;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PathState {
    aliases: BTreeMap<String, ExprAtom>,
    writes: LinkWrites,
    opaque: bool,
}

impl PathState {
    fn classify(&self, clause: &ContainerClause) -> PathOutcome {
        if self.opaque {
            return PathOutcome::Opaque;
        }
        let satisfied = match clause {
            ContainerClause::Published { .. } => self.writes.is_linked(),
            ContainerClause::Unpublished { .. } => self.writes.is_unlinked(),
        };
        if satisfied {
            PathOutcome::Satisfied
        } else {
            PathOutcome::Contradicted
        }
    }
}

struct CheckContext<'a> {
    unit_tokens: &'a [Token],
    function: &'a str,
    contracts: &'a ResourceContracts,
    clause: &'a ContainerClause,
    link_member: Option<&'a str>,
}

#[allow(clippy::too_many_arguments)]
fn check_single_clause(
    unit_tokens: &[Token],
    function: &str,
    fn_line: usize,
    close_line: usize,
    body_tokens: &[FusedToken],
    params: Option<&[Option<String>]>,
    contracts: &ResourceContracts,
    clause: ContainerClause,
) -> ContainerClauseCheckResult {
    let spelling = clause_spelling(&clause);
    let Some(params) = params else {
        return ContainerClauseCheckResult {
            clause,
            clause_spelling: spelling,
            verdict: ContainerBodyVerdict::Undecided,
            line: fn_line,
            reason: "unreadable function parameter list; container clause check is undecided"
                .to_owned(),
        };
    };

    let mut initial = PathState::default();
    let link_member = match &clause {
        ContainerClause::Published {
            entry_param,
            container_param,
        } => {
            if *entry_param >= params.len() || *container_param >= params.len() {
                return ContainerClauseCheckResult {
                    clause,
                    clause_spelling: spelling,
                    verdict: ContainerBodyVerdict::Undecided,
                    line: fn_line,
                    reason:
                        "declared container clause parameter index out of range; check is undecided"
                            .to_owned(),
                };
            }
            for (idx, param) in params.iter().enumerate() {
                if let Some(name) = param {
                    let atom = if idx == *entry_param {
                        ExprAtom::Entry
                    } else if idx == *container_param {
                        ExprAtom::Container
                    } else {
                        ExprAtom::OtherParam(idx)
                    };
                    initial.aliases.insert(name.clone(), atom);
                }
            }
            None
        }
        ContainerClause::Unpublished {
            entry_param,
            link_member,
        } => {
            if *entry_param >= params.len() {
                return ContainerClauseCheckResult {
                    clause,
                    clause_spelling: spelling,
                    verdict: ContainerBodyVerdict::Undecided,
                    line: fn_line,
                    reason:
                        "declared container clause parameter index out of range; check is undecided"
                            .to_owned(),
                };
            }
            for (idx, param) in params.iter().enumerate() {
                if let Some(name) = param {
                    let atom = if idx == *entry_param {
                        ExprAtom::Entry
                    } else {
                        ExprAtom::OtherParam(idx)
                    };
                    initial.aliases.insert(name.clone(), atom);
                }
            }
            link_member.as_deref()
        }
    };

    let ctx = CheckContext {
        unit_tokens,
        function,
        contracts,
        clause: &clause,
        link_member,
    };

    let mut exits: Vec<(PathOutcome, usize)> = Vec::new();
    let survivors = walk_block(&ctx, body_tokens, vec![initial], &mut exits, 0);
    for state in survivors {
        exits.push((state.classify(&clause), close_line));
    }

    let outcomes = exits.iter().map(|(o, _)| *o).collect::<Vec<_>>();
    let verdict = combine_path_outcomes(&outcomes);
    let (line, reason) = match verdict {
        ContainerBodyVerdict::Verified => (
            fn_line,
            format!("every normal exit path of `{function}` satisfies declared `{spelling}`"),
        ),
        ContainerBodyVerdict::Refuted => {
            let refuting_line = exits
                .iter()
                .find(|(o, _)| *o == PathOutcome::Contradicted)
                .map_or(fn_line, |(_, l)| *l);
            let action = match clause {
                ContainerClause::Published { .. } => {
                    "does not link the entry into the declared container"
                }
                ContainerClause::Unpublished { .. } => "does not unlink the declared entry",
            };
            (
                refuting_line,
                format!(
                    "reachable normal exit path of `{function}` {action}, refuting declared `{spelling}`"
                ),
            )
        }
        ContainerBodyVerdict::Undecided => (
            fn_line,
            format!(
                "body of `{function}` contains complex or opaque constructs; declared `{spelling}` is undecided (fail-closed)"
            ),
        ),
    };

    ContainerClauseCheckResult {
        clause,
        clause_spelling: spelling,
        verdict,
        line,
        reason,
    }
}

/// Walk a sequence of statements in `tokens` starting from `states`, recording
/// any `return` exits into `exits` and returning the surviving fallthrough
/// states.
fn walk_block(
    ctx: &CheckContext<'_>,
    tokens: &[FusedToken],
    mut states: Vec<PathState>,
    exits: &mut Vec<(PathOutcome, usize)>,
    depth: usize,
) -> Vec<PathState> {
    let mut cursor = 0usize;
    while cursor < tokens.len() && !states.is_empty() {
        let (next_cursor, next_states) = step_statement(ctx, tokens, cursor, states, exits, depth);
        cursor = next_cursor;
        states = next_states;
    }
    states
}

fn step_statement(
    ctx: &CheckContext<'_>,
    tokens: &[FusedToken],
    start: usize,
    mut states: Vec<PathState>,
    exits: &mut Vec<(PathOutcome, usize)>,
    depth: usize,
) -> (usize, Vec<PathState>) {
    let tok = tokens[start].text.as_str();
    match tok {
        ";" => (start + 1, states),
        "{" => {
            if let Some(close) = matching_fused(tokens, start, "{", "}") {
                let next = walk_block(ctx, &tokens[start + 1..close], states, exits, depth);
                (close + 1, next)
            } else {
                mark_all_opaque(&mut states);
                (tokens.len(), states)
            }
        }
        "if" => step_if(ctx, tokens, start, states, exits, depth),
        "return" => {
            let line = tokens[start].line;
            let end = find_semicolon(tokens, start + 1).unwrap_or(tokens.len());
            let expr = &tokens[start + 1..end];
            let expr_has_effect = expr_has_call_or_assign(expr);
            for mut state in states {
                if expr_has_effect {
                    state.opaque = true;
                }
                exits.push((state.classify(ctx.clause), line));
            }
            (end.saturating_add(1).min(tokens.len()), Vec::new())
        }
        "while" | "for" | "switch" => {
            mark_all_opaque(&mut states);
            let next = skip_header_and_body(tokens, start);
            (next, states)
        }
        "do" => {
            mark_all_opaque(&mut states);
            let after_body = skip_statement(tokens, start + 1);
            let next = if tokens.get(after_body).map(|t| t.text.as_str()) == Some("while") {
                find_semicolon(tokens, after_body + 1)
                    .map_or(tokens.len(), |s| (s + 1).min(tokens.len()))
            } else {
                after_body
            };
            (next, states)
        }
        "goto" | "break" | "continue" => {
            mark_all_opaque(&mut states);
            let end = find_semicolon(tokens, start + 1)
                .map_or(tokens.len(), |s| (s + 1).min(tokens.len()));
            (end, states)
        }
        "asm" | "__asm" | "__asm__" => {
            mark_all_opaque(&mut states);
            let end = find_semicolon(tokens, start + 1)
                .map_or(tokens.len(), |s| (s + 1).min(tokens.len()));
            (end, states)
        }
        _ => {
            // Label `ident:` or `case ...:` or `default:`
            if is_identifier(tok) && tokens.get(start + 1).map(|t| t.text.as_str()) == Some(":") {
                mark_all_opaque(&mut states);
                return (start + 2, states);
            }
            let end = find_semicolon(tokens, start).unwrap_or(tokens.len());
            let stmt = &tokens[start..end];
            let next_states = eval_simple_statement(ctx, stmt, states, depth);
            (end.saturating_add(1).min(tokens.len()), next_states)
        }
    }
}

fn step_if(
    ctx: &CheckContext<'_>,
    tokens: &[FusedToken],
    start: usize,
    mut states: Vec<PathState>,
    exits: &mut Vec<(PathOutcome, usize)>,
    depth: usize,
) -> (usize, Vec<PathState>) {
    if tokens.get(start + 1).map(|t| t.text.as_str()) != Some("(") {
        mark_all_opaque(&mut states);
        return (tokens.len(), states);
    }
    let Some(cond_close) = matching_fused(tokens, start + 1, "(", ")") else {
        mark_all_opaque(&mut states);
        return (tokens.len(), states);
    };
    let cond = &tokens[start + 2..cond_close];
    if expr_has_call_or_assign(cond) {
        mark_all_opaque(&mut states);
    }
    let then_start = cond_close + 1;
    if then_start >= tokens.len() {
        mark_all_opaque(&mut states);
        return (tokens.len(), states);
    }
    let then_end = skip_statement(tokens, then_start);
    let has_else = tokens.get(then_end).map(|t| t.text.as_str()) == Some("else");
    let (else_slice, after_if) = if has_else {
        let else_start = then_end + 1;
        let else_end = skip_statement(tokens, else_start);
        (Some(&tokens[else_start..else_end]), else_end)
    } else {
        (None, then_end)
    };

    if states.len() * 2 > MAX_PATHS {
        mark_all_opaque(&mut states);
        return (after_if, states);
    }

    let then_states = walk_block(
        ctx,
        &tokens[then_start..then_end],
        states.clone(),
        exits,
        depth,
    );
    let else_states = if let Some(else_tokens) = else_slice {
        walk_block(ctx, else_tokens, states, exits, depth)
    } else {
        states
    };

    let mut combined = then_states;
    combined.extend(else_states);
    if combined.len() > MAX_PATHS {
        combined.truncate(MAX_PATHS);
        mark_all_opaque(&mut combined);
    }
    (after_if, combined)
}

fn eval_simple_statement(
    ctx: &CheckContext<'_>,
    stmt: &[FusedToken],
    mut states: Vec<PathState>,
    depth: usize,
) -> Vec<PathState> {
    if stmt.is_empty() {
        return states;
    }

    // Recognized no-op: `(void) ident`
    if is_void_cast_noop(stmt) {
        return states;
    }

    // Top-level simple assignment: `LHS = RHS`
    if let Some(eq_idx) = find_top_level_assign(stmt) {
        let lhs = &stmt[..eq_idx];
        let rhs = &stmt[eq_idx + 1..];
        for state in &mut states {
            eval_assignment(state, lhs, rhs, ctx.link_member);
        }
        return states;
    }

    // Direct function call statement: `callee(args...)`
    if let Some((callee, args)) = parse_direct_call(stmt) {
        let mut out = Vec::with_capacity(states.len());
        for state in states {
            out.extend(eval_call_statement(ctx, callee, &args, state, depth));
        }
        if out.len() > MAX_PATHS {
            out.truncate(MAX_PATHS);
            mark_all_opaque(&mut out);
        }
        return out;
    }

    // Pure uninitialized local declaration: e.g. `struct mk_list *prev` or `int x`
    if is_pure_local_decl_without_init(stmt) {
        return states;
    }

    // Pure scalar side-effect-free expression or increment on a non-aliased local
    if is_simple_scalar_stmt(stmt, &states) {
        return states;
    }

    mark_all_opaque(&mut states);
    states
}

fn eval_assignment(
    state: &mut PathState,
    lhs: &[FusedToken],
    rhs: &[FusedToken],
    link_member: Option<&str>,
) {
    if expr_has_call_or_assign(rhs) {
        state.opaque = true;
        return;
    }

    // Case 1: Pointer field store `BASE -> FIELD = RHS`
    if let Some((base_tokens, field)) = split_arrow_target(lhs) {
        if let Some(base_atom) = resolve_atom(base_tokens, state, link_member)
            && let Some(rhs_atom) = resolve_atom(rhs, state, link_member)
        {
            apply_field_store(state, &base_atom, field, &rhs_atom);
            return;
        }
        state.opaque = true;
        return;
    }

    // Case 2: Local variable declaration with initializer or plain variable assignment
    if let Some(var_name) = extract_assigned_var_name(lhs) {
        if let Some(rhs_atom) = resolve_atom(rhs, state, link_member) {
            state.aliases.insert(var_name.to_owned(), rhs_atom);
            return;
        }
        // If assigning a pure scalar literal/expression to a non-tracked local,
        // remove any stale alias and keep `opaque` unchanged.
        if !state.aliases.contains_key(var_name) && is_pure_scalar_expr(rhs, state) {
            return;
        }
        state.aliases.remove(var_name);
        state.opaque = true;
        return;
    }

    state.opaque = true;
}

fn apply_field_store(state: &mut PathState, base: &ExprAtom, field: &str, rhs: &ExprAtom) {
    match (base, field, rhs) {
        // Linking `entry->prev` to container or its predecessor
        (
            ExprAtom::Entry,
            "prev",
            ExprAtom::Container | ExprAtom::ContainerPrev | ExprAtom::ContainerNext,
        ) => {
            state.writes.elem_prev_linked = true;
            state.writes.elem_prev_cleared = false;
        }
        // Linking `entry->next` to container or its successor
        (
            ExprAtom::Entry,
            "next",
            ExprAtom::Container | ExprAtom::ContainerNext | ExprAtom::ContainerPrev,
        ) => {
            state.writes.elem_next_linked = true;
            state.writes.elem_next_cleared = false;
        }
        // Clearing `entry->prev` or `entry->next` to NULL/0
        (ExprAtom::Entry, "prev", ExprAtom::NullLit) => {
            state.writes.elem_prev_cleared = true;
            state.writes.elem_prev_linked = false;
        }
        (ExprAtom::Entry, "next", ExprAtom::NullLit) => {
            state.writes.elem_next_cleared = true;
            state.writes.elem_next_linked = false;
        }
        // Self-init `entry->prev = entry` / `entry->next = entry`
        (ExprAtom::Entry, "prev", ExprAtom::Entry) => {
            state.writes.elem_self_init = true;
            state.writes.elem_prev_linked = false;
        }
        (ExprAtom::Entry, "next", ExprAtom::Entry) => {
            state.writes.elem_self_init = true;
            state.writes.elem_next_linked = false;
        }
        // Linking `entry` into another parameter (e.g. a body that links instead
        // of unlinking under `resource_unpublished(entry)`)
        (
            ExprAtom::Entry,
            "prev" | "next",
            ExprAtom::OtherParam(_) | ExprAtom::OtherParamPrev(_) | ExprAtom::OtherParamNext(_),
        ) => {
            // Recognized link write into another parameter: not an unlink, not opaque.
        }
        // Updating container / neighbor pointers to point to `entry`
        (ExprAtom::Container | ExprAtom::ContainerNext, "prev", ExprAtom::Entry) => {
            state.writes.container_prev_to_elem = true;
        }
        (ExprAtom::Container | ExprAtom::ContainerPrev, "next", ExprAtom::Entry) => {
            state.writes.container_next_to_elem = true;
        }
        // Updating another parameter's list pointers to `entry` (linking instead of unlinking)
        (
            ExprAtom::OtherParam(_) | ExprAtom::OtherParamPrev(_) | ExprAtom::OtherParamNext(_),
            "prev" | "next",
            ExprAtom::Entry,
        ) => {
            // Recognized link write into another parameter: not an unlink, not opaque.
        }
        // Unlinking `entry->prev->next = entry->next` and `entry->next->prev = entry->prev`
        (ExprAtom::EntryPrev, "next", ExprAtom::EntryNext) => {
            state.writes.unlinked_prev_next = true;
        }
        (ExprAtom::EntryNext, "prev", ExprAtom::EntryPrev) => {
            state.writes.unlinked_next_prev = true;
        }
        _ => {
            state.opaque = true;
        }
    }
}

fn eval_call_statement(
    ctx: &CheckContext<'_>,
    callee: &str,
    args: &[&[FusedToken]],
    mut state: PathState,
    depth: usize,
) -> Vec<PathState> {
    // Never self-verify recursion.
    if callee == ctx.function {
        state.opaque = true;
        return vec![state];
    }

    // 1. Check declared contract delegation on `callee`.
    if let Some(callee_contract) = ctx.contracts.contract(callee) {
        match ctx.clause {
            ContainerClause::Published { .. } => {
                for (&e_idx, effect) in &callee_contract.container_effects {
                    if let ContainerEffect::Published {
                        container_parameter,
                    } = effect
                    {
                        let e_ok = args
                            .get(e_idx)
                            .and_then(|a| resolve_atom(a, &state, ctx.link_member))
                            == Some(ExprAtom::Entry);
                        let c_ok = args
                            .get(*container_parameter)
                            .and_then(|a| resolve_atom(a, &state, ctx.link_member))
                            == Some(ExprAtom::Container);
                        if e_ok && c_ok {
                            state.writes.delegated_linked = true;
                            return vec![state];
                        }
                    }
                }
            }
            ContainerClause::Unpublished { .. } => {
                for (&e_idx, effect) in &callee_contract.container_effects {
                    if matches!(effect, ContainerEffect::Unpublished) {
                        let e_ok = args
                            .get(e_idx)
                            .and_then(|a| resolve_atom(a, &state, ctx.link_member))
                            == Some(ExprAtom::Entry);
                        if e_ok {
                            state.writes.delegated_unlinked = true;
                            return vec![state];
                        }
                    }
                }
            }
        }
    }

    // 2. Inline a same-TU helper (e.g. `__mk_list_add`, `__cfl_list_add`,
    //    `__mk_list_del`, `__cfl_list_del`) up to `MAX_INLINE_DEPTH`.
    if depth < MAX_INLINE_DEPTH
        && let Some((open_brace, _)) = find_function_body(ctx.unit_tokens, callee)
        && let Some(close_brace) = matching(ctx.unit_tokens, open_brace, "{", "}")
        && let Some(callee_params) = function_parameters(ctx.unit_tokens, callee)
        && callee_params.len() == args.len()
    {
        let helper_body = fuse_tokens(&ctx.unit_tokens[open_brace + 1..close_brace]);
        let mut helper_state = PathState::default();
        for (param, arg) in callee_params.iter().zip(args.iter()) {
            if let Some(name) = param
                && let Some(atom) = resolve_atom(arg, &state, ctx.link_member)
            {
                helper_state.aliases.insert(name.clone(), atom);
            }
        }
        let helper_ctx = CheckContext {
            unit_tokens: ctx.unit_tokens,
            function: callee,
            contracts: ctx.contracts,
            clause: ctx.clause,
            link_member: ctx.link_member,
        };
        let mut helper_exits = Vec::new();
        let survivors = walk_block(
            &helper_ctx,
            &helper_body,
            vec![helper_state],
            &mut helper_exits,
            depth + 1,
        );
        // Only propagate cleanly when the helper has no early `return` splits
        // (all real `__mk_list_add` / `__cfl_list_add` / `__mk_list_del` /
        // `__cfl_list_del` helpers are straight-line void functions).
        if helper_exits.is_empty() && !survivors.is_empty() {
            return survivors
                .into_iter()
                .map(|hs| {
                    let mut next = state.clone();
                    next.writes.absorb(&hs.writes);
                    next.opaque |= hs.opaque;
                    next
                })
                .collect();
        }
    }

    // 3. Unknown / unmodeled call: fail closed (`Opaque`).
    state.opaque = true;
    vec![state]
}

fn resolve_atom(
    expr: &[FusedToken],
    state: &PathState,
    link_member: Option<&str>,
) -> Option<ExprAtom> {
    let expr = strip_outer_parens(expr);
    if expr.is_empty() {
        return None;
    }

    // Null pointer constants: `NULL`, `0`, `(void *)0`, `((void *)0)`
    if is_null_literal(expr) {
        return Some(ExprAtom::NullLit);
    }

    // Single identifier: `entry`, `head`, `prev`, `next`
    if expr.len() == 1 {
        let name = expr[0].text.as_str();
        if is_identifier(name) {
            return state.aliases.get(name).cloned();
        }
        return None;
    }

    // Embedded member address: `&base->field`
    if expr.len() == 4
        && expr[0].text == "&"
        && is_identifier(&expr[1].text)
        && expr[2].text == "->"
        && is_identifier(&expr[3].text)
    {
        let base = state.aliases.get(&expr[1].text)?;
        let field = expr[3].text.as_str();
        return match base {
            ExprAtom::Entry if link_member.is_none_or(|m| m == field) => Some(ExprAtom::Entry),
            ExprAtom::Container => Some(ExprAtom::Container),
            ExprAtom::OtherParam(i) => Some(ExprAtom::OtherParam(*i)),
            _ => None,
        };
    }

    // Member arrow: `base -> prev` / `base -> next`
    if let Some((base_tokens, field)) = split_arrow_target(expr) {
        let base = resolve_atom(base_tokens, state, link_member)?;
        return match (base, field) {
            (ExprAtom::Entry, "prev") => Some(ExprAtom::EntryPrev),
            (ExprAtom::Entry, "next") => Some(ExprAtom::EntryNext),
            (ExprAtom::Container, "prev") => Some(ExprAtom::ContainerPrev),
            (ExprAtom::Container, "next") => Some(ExprAtom::ContainerNext),
            (ExprAtom::OtherParam(i), "prev") => Some(ExprAtom::OtherParamPrev(i)),
            (ExprAtom::OtherParam(i), "next") => Some(ExprAtom::OtherParamNext(i)),
            _ => None,
        };
    }

    None
}

fn strip_outer_parens(mut expr: &[FusedToken]) -> &[FusedToken] {
    while expr.len() >= 2
        && expr[0].text == "("
        && matching_fused(expr, 0, "(", ")") == Some(expr.len() - 1)
    {
        expr = &expr[1..expr.len() - 1];
    }
    expr
}

fn is_null_literal(expr: &[FusedToken]) -> bool {
    let expr = strip_outer_parens(expr);
    if expr.len() == 1 && matches!(expr[0].text.as_str(), "NULL" | "0" | "nullptr") {
        return true;
    }
    // `(void *) 0`
    if expr.len() == 5
        && expr[0].text == "("
        && expr[1].text == "void"
        && expr[2].text == "*"
        && expr[3].text == ")"
        && expr[4].text == "0"
    {
        return true;
    }
    false
}

fn split_arrow_target(expr: &[FusedToken]) -> Option<(&[FusedToken], &str)> {
    let expr = strip_outer_parens(expr);
    if expr.len() < 3 {
        return None;
    }
    let last = expr.last()?;
    if !is_identifier(&last.text) {
        return None;
    }
    if expr[expr.len() - 2].text == "->" {
        return Some((&expr[..expr.len() - 2], last.text.as_str()));
    }
    None
}

fn is_void_cast_noop(stmt: &[FusedToken]) -> bool {
    // `(void) ident`
    stmt.len() == 4
        && stmt[0].text == "("
        && stmt[1].text == "void"
        && stmt[2].text == ")"
        && is_identifier(&stmt[3].text)
}

fn find_top_level_assign(stmt: &[FusedToken]) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, tok) in stmt.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "=" if depth == 0 => return Some(idx),
            _ => {}
        }
    }
    None
}

fn parse_direct_call(stmt: &[FusedToken]) -> Option<(&str, Vec<&[FusedToken]>)> {
    if stmt.len() < 3 || !is_identifier(&stmt[0].text) || stmt[1].text != "(" {
        return None;
    }
    let close = matching_fused(stmt, 1, "(", ")")?;
    if close != stmt.len() - 1 {
        return None;
    }
    let inner = &stmt[2..close];
    if inner.is_empty() {
        return Some((stmt[0].text.as_str(), Vec::new()));
    }
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, tok) in inner.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                args.push(&inner[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    args.push(&inner[start..]);
    Some((stmt[0].text.as_str(), args))
}

fn extract_assigned_var_name(lhs: &[FusedToken]) -> Option<&str> {
    if lhs.is_empty() {
        return None;
    }
    let last = lhs.last()?.text.as_str();
    if !is_identifier(last) {
        return None;
    }
    // Single identifier `x`
    if lhs.len() == 1 {
        return Some(last);
    }
    // Declaration `struct mk_list *prev`, `int x`, `const struct cfl_list *next`
    let prefix = &lhs[..lhs.len() - 1];
    let valid_decl = prefix.iter().all(|t| {
        matches!(t.text.as_str(), "*" | "const" | "struct" | "volatile") || is_identifier(&t.text)
    });
    if valid_decl { Some(last) } else { None }
}

fn is_pure_local_decl_without_init(stmt: &[FusedToken]) -> bool {
    if stmt.len() < 2 {
        return false;
    }
    let last = stmt.last().map_or("", |t| t.text.as_str());
    if !is_identifier(last) {
        return false;
    }
    stmt[..stmt.len() - 1].iter().all(|t| {
        matches!(
            t.text.as_str(),
            "*" | "const" | "struct" | "unsigned" | "signed" | "long" | "short"
        ) || is_identifier(&t.text)
    })
}

fn is_pure_scalar_expr(expr: &[FusedToken], state: &PathState) -> bool {
    !expr.is_empty()
        && !expr_has_call_or_assign(expr)
        && expr.iter().all(|t| {
            let s = t.text.as_str();
            if is_identifier(s) {
                !state.aliases.contains_key(s)
            } else {
                s.chars().all(|c| c.is_ascii_digit())
                    || matches!(
                        s,
                        "+" | "-"
                            | "*"
                            | "/"
                            | "%"
                            | "("
                            | ")"
                            | "=="
                            | "!="
                            | "<"
                            | ">"
                            | "<="
                            | ">="
                    )
            }
        })
}

fn is_simple_scalar_stmt(stmt: &[FusedToken], states: &[PathState]) -> bool {
    // e.g. `x++` or `++x` where `x` is not a tracked pointer alias.
    if stmt.len() == 2 {
        let (a, b) = (stmt[0].text.as_str(), stmt[1].text.as_str());
        let var = match (a, b) {
            (v, "++" | "--") if is_identifier(v) => Some(v),
            ("++" | "--", v) if is_identifier(v) => Some(v),
            _ => None,
        };
        if let Some(v) = var {
            return states.iter().all(|s| !s.aliases.contains_key(v));
        }
    }
    false
}

fn expr_has_call_or_assign(expr: &[FusedToken]) -> bool {
    for (idx, tok) in expr.iter().enumerate() {
        let s = tok.text.as_str();
        if matches!(
            s,
            "=" | "+="
                | "-="
                | "*="
                | "/="
                | "%="
                | "&="
                | "|="
                | "^="
                | "<<="
                | ">>="
                | "++"
                | "--"
        ) {
            return true;
        }
        if is_identifier(s)
            && !matches!(s, "sizeof" | "if" | "while" | "for" | "switch" | "return")
            && expr.get(idx + 1).map(|t| t.text.as_str()) == Some("(")
        {
            return true;
        }
    }
    false
}

fn matching_fused(tokens: &[FusedToken], start: usize, open: &str, close: &str) -> Option<usize> {
    if tokens.get(start).map(|t| t.text.as_str()) != Some(open) {
        return None;
    }
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(start) {
        if tok.text == open {
            depth += 1;
        } else if tok.text == close {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn find_semicolon(tokens: &[FusedToken], start: usize) -> Option<usize> {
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

fn skip_statement(tokens: &[FusedToken], start: usize) -> usize {
    if start >= tokens.len() {
        return tokens.len();
    }
    match tokens[start].text.as_str() {
        "{" => matching_fused(tokens, start, "{", "}").map_or(tokens.len(), |c| c + 1),
        "if" => {
            let after_then = skip_header_and_body(tokens, start);
            if tokens.get(after_then).map(|t| t.text.as_str()) == Some("else") {
                skip_statement(tokens, after_then + 1)
            } else {
                after_then
            }
        }
        "while" | "for" | "switch" => skip_header_and_body(tokens, start),
        "do" => {
            let after_body = skip_statement(tokens, start + 1);
            if tokens.get(after_body).map(|t| t.text.as_str()) == Some("while") {
                find_semicolon(tokens, after_body + 1)
                    .map_or(tokens.len(), |s| (s + 1).min(tokens.len()))
            } else {
                after_body
            }
        }
        _ => find_semicolon(tokens, start).map_or(tokens.len(), |s| (s + 1).min(tokens.len())),
    }
}

fn skip_header_and_body(tokens: &[FusedToken], start: usize) -> usize {
    if tokens.get(start + 1).map(|t| t.text.as_str()) != Some("(") {
        return tokens.len();
    }
    let Some(close) = matching_fused(tokens, start + 1, "(", ")") else {
        return tokens.len();
    };
    skip_statement(tokens, close + 1)
}

fn mark_all_opaque(states: &mut [PathState]) {
    for state in states {
        state.opaque = true;
    }
}
