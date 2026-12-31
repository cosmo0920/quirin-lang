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

//! Card **CG10-CALLED-FUNCTION-POINTER-FORMALS**: fail-closed lowering of
//! direct calls through a function-pointer formal `R (*f)(A)` (`f(...)` or
//! `(*f)(...)`) as a callback invocation of the formal.
//!
//! Rule 74b (`function_pointer_formal.rs`) keeps `function_parameters`
//! refusing any function whose body calls through a function-pointer formal,
//! so no plain custody summary (such as an unsound `Borrowed`-only summary) is
//! ever published for such a body. Inside the function's own CFG, however, a
//! call through an **unrebound, non-volatile, non-atomic, unshadowed**
//! `R (*f)(A)` formal is lowered to [`super::LegacyInstruction::CallbackFormalCall`]:
//!
//! * **Null-guard requirement (flow-sensitive):** `f` must be proven non-null
//!   on every reaching path (`state.guarded_nonnull.contains(f)`). An
//!   unguarded call through a nullable function-pointer formal refuses
//!   fail-closed (`Unknown`).
//! * **Custody-bearing arguments (flow-sensitive):** no argument may name a
//!   variable bound in `state.pointers` (local allocation, tracked alias,
//!   entry-custody formal, or tracked descriptor), and no argument may use `&`,
//!   indirect memory access (`*`, `->`, `[`, `.`), or nested calls.
//! * **Destination safety (flow-sensitive):** an assignment destination may
//!   not overwrite a variable bound in `state.pointers`.
//! * **No contracted-name hijacking:** any formal declared `R (*f)(A)` that is
//!   called in the body — whether eligible or refused (rebound/volatile/etc.) —
//!   is intercepted before `contracts.contract(f)`, so a formal named `q_free`
//!   is never misread as the contracted function `q_free`.
//! * **Local leak soundness:** when all obligations discharge, the callback
//!   invocation preserves live local allocations that were never passed to it,
//!   so a forgotten local allocation is still reported as `ResourceLeak`
//!   (`Unsafe`).
//!
//! Lean parity: `QCore.CalledFunctionPointerFormal`
//! (`AuditCalledFunctionPointerFormal.lean`), bound to [`DECISION_VECTORS`].

use std::collections::{BTreeMap, BTreeSet};

use super::function_pointer_formal::function_pointer_name;
use super::{
    AbstractPointer, DECLARATION_SPECIFIERS, TYPE_OPERATORS, Token, direct_assignment_destination,
    find_call, is_identifier, matching,
};

/// The decision of the called-function-pointer-formal lowering and transfer.
/// Bound 1-to-1 to `QCore.CalledFunctionPointerFormal.CallDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallDecision {
    /// Every static and flow obligation discharged.
    Admit,
    /// The function-pointer formal is rebound (assigned or address-taken).
    RefuseRebound,
    /// The function-pointer formal is `volatile` or `_Atomic`.
    RefuseVolatile,
    /// The function-pointer formal is not proven non-null on all reaching paths.
    RefuseUnguardedNull,
    /// A tracked pointer or descriptor is passed to the unknown callback.
    RefuseTrackedArgument,
    /// The callback return overwrites a tracked pointer or descriptor.
    RefuseTrackedDestination,
    /// An argument expression is outside the modeled scalar/value subset.
    RefuseUnmodeledArgument,
}

/// Pure decision function corresponding to
/// `QCore.CalledFunctionPointerFormal.decide`.
#[allow(clippy::fn_params_excessive_bools)]
pub(crate) fn decide(
    rebound: bool,
    volatile: bool,
    unmodeled_arg: bool,
    guarded_nonnull: bool,
    tracked_arg: bool,
    tracked_dest: bool,
) -> CallDecision {
    if volatile {
        return CallDecision::RefuseVolatile;
    }
    if rebound {
        return CallDecision::RefuseRebound;
    }
    if unmodeled_arg {
        return CallDecision::RefuseUnmodeledArgument;
    }
    if !guarded_nonnull {
        return CallDecision::RefuseUnguardedNull;
    }
    if tracked_arg {
        return CallDecision::RefuseTrackedArgument;
    }
    if tracked_dest {
        return CallDecision::RefuseTrackedDestination;
    }
    CallDecision::Admit
}

/// Plain summary publication is always withheld for a body that calls through
/// a function-pointer formal (`QCore.CalledFunctionPointerFormal.summaryPublicationAllowed`).
#[cfg(test)]
pub(crate) const fn summary_publication_allowed(has_called_fp_formal: bool) -> bool {
    !has_called_fp_formal
}

/// Test vectors bound 1-to-1 to `QCore.CalledFunctionPointerFormal.decisionVectors`.
/// Tuple: `(rebound, volatile, unmodeled_arg, guarded_nonnull, tracked_arg, tracked_dest, expected)`.
#[cfg(test)]
pub(crate) const DECISION_VECTORS: &[(bool, bool, bool, bool, bool, bool, CallDecision)] = &[
    // All obligations discharged: admitted.
    (false, false, false, true, false, false, CallDecision::Admit),
    // Volatile takes precedence.
    (
        false,
        true,
        false,
        true,
        false,
        false,
        CallDecision::RefuseVolatile,
    ),
    (
        true,
        true,
        false,
        true,
        false,
        false,
        CallDecision::RefuseVolatile,
    ),
    // Rebound formal refused even when null-guarded.
    (
        true,
        false,
        false,
        true,
        false,
        false,
        CallDecision::RefuseRebound,
    ),
    // Unmodeled argument refused even when null-guarded.
    (
        false,
        false,
        true,
        true,
        false,
        false,
        CallDecision::RefuseUnmodeledArgument,
    ),
    // Unguarded nullable formal refused.
    (
        false,
        false,
        false,
        false,
        false,
        false,
        CallDecision::RefuseUnguardedNull,
    ),
    // Tracked pointer passed to unknown callback refused.
    (
        false,
        false,
        false,
        true,
        true,
        false,
        CallDecision::RefuseTrackedArgument,
    ),
    // Tracked destination overwritten by callback refused.
    (
        false,
        false,
        false,
        true,
        false,
        true,
        CallDecision::RefuseTrackedDestination,
    ),
];

/// Called function-pointer formals extracted for one function definition.
#[derive(Clone, Debug, Default)]
pub(crate) struct CalledFpFormals {
    /// Eligible unrebound, non-volatile, unshadowed, uniquely named `R (*f)(A)`
    /// formals that are called in the body.
    pub(crate) admitted: BTreeSet<String>,
    /// Other called function-pointer formals (rebound, volatile, atomic,
    /// qualified, or shadowed) mapped to their refusal reason. Intercepted so
    /// they never fall through to `contracts.contract(f)`.
    pub(crate) refused: BTreeMap<String, &'static str>,
}

impl CalledFpFormals {
    /// Whether `name` is any called function-pointer formal (admitted or
    /// refused) of the current function.
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.admitted.contains(name) || self.refused.contains_key(name)
    }

    /// Whether the function has no called function-pointer formals at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.admitted.is_empty() && self.refused.is_empty()
    }
}

/// Result of parsing a statement or return expression as a callback-formal call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ParsedCallbackCall {
    /// An eligible call through an admitted function-pointer formal.
    Admitted {
        formal: String,
        dereferenced: bool,
        destination: Option<String>,
        argument_names: Vec<String>,
    },
    /// A call through a called function-pointer formal that must refuse
    /// fail-closed at CFG construction time.
    Refused { description: String },
}

/// Split `texts` at top-level commas; `None` on unbalanced brackets.
fn split_top_level<'a>(texts: &'a [&'a str]) -> Option<Vec<&'a [&'a str]>> {
    let mut groups = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "," if depth == 0 => {
                groups.push(&texts[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    (depth == 0).then_some(())?;
    groups.push(&texts[start..]);
    Some(groups)
}

/// Extract a qualified function-pointer formal name such as
/// `void (* volatile f)(int)` or `void (* const f)(int)` so that even a
/// disqualified formal cannot be misread as a contracted callee of the same
/// name. Returns `(name, is_volatile_or_atomic)`.
fn qualified_fp_name<'a>(group: &[&'a str]) -> Option<(&'a str, bool)> {
    let open = group.iter().position(|text| *text == "(")?;
    let specifiers = &group[..open];
    if specifiers.is_empty()
        || !specifiers
            .iter()
            .all(|text| *text == "*" || is_identifier(text))
        || !specifiers.iter().any(|text| is_identifier(text))
    {
        return None;
    }
    let rest = &group[open..];
    if rest.first() != Some(&"(") || rest.get(1) != Some(&"*") {
        return None;
    }
    let close_star = rest.iter().position(|text| *text == ")")?;
    if close_star < 3 {
        return None;
    }
    let quals = &rest[2..close_star - 1];
    let name = rest[close_star - 1];
    if !is_identifier(name) || DECLARATION_SPECIFIERS.contains(&name) {
        return None;
    }
    if !quals
        .iter()
        .all(|q| matches!(*q, "const" | "volatile" | "restrict" | "_Atomic"))
    {
        return None;
    }
    let after = &rest[close_star + 1..];
    if after.first() != Some(&"(") || after.last() != Some(&")") {
        return None;
    }
    let volatile_or_atomic = quals.iter().any(|q| matches!(*q, "volatile" | "_Atomic"))
        || specifiers
            .iter()
            .any(|s| matches!(*s, "volatile" | "_Atomic"));
    Some((name, volatile_or_atomic))
}

/// Whether `body` spells a call through `name`: `name(` (not preceded by `.`
/// or `->`) or `(*name)(`.
pub(crate) fn called_as_formal_in(body: &[&str], name: &str) -> bool {
    body.iter().enumerate().any(|(index, text)| {
        if *text != name {
            return false;
        }
        let member_access = index > 0 && matches!(body[index - 1], "." | "->");
        if !member_access && body.get(index + 1) == Some(&"(") {
            return true;
        }
        index >= 2
            && body[index - 1] == "*"
            && body[index - 2] == "("
            && body.get(index + 1) == Some(&")")
            && body.get(index + 2) == Some(&"(")
    })
}

/// Whether `name` appears to be locally redeclared (shadowed) in `body`.
fn shadowed_in(body: &[&str], name: &str) -> bool {
    body.iter().enumerate().any(|(index, text)| {
        if *text != name || index == 0 {
            return false;
        }
        let prev = body[index - 1];
        // `T name` where `T` is a declaration specifier (e.g. `int f;`, `void *f;`).
        if DECLARATION_SPECIFIERS.contains(&prev) {
            return true;
        }
        // `(* name)(` is a dereferenced call, not a declaration; otherwise
        // `T *name` where the token before `*` is a specifier or `*` is a decl.
        if prev == "*" && index >= 2 {
            let is_deref_call = body[index - 2] == "("
                && body.get(index + 1) == Some(&")")
                && body.get(index + 2) == Some(&"(");
            if !is_deref_call
                && (DECLARATION_SPECIFIERS.contains(&body[index - 2]) || body[index - 2] == "*")
            {
                return true;
            }
        }
        false
    })
}

/// Check Clang's AST `ParmVarDecl` (when available) to reject `volatile` or
/// `_Atomic` hidden behind a typedef.
fn ast_param_is_volatile(function: &str, name: &str) -> bool {
    crate::typed_access_path::with_indirect_call_unit(|unit| {
        let ast = unit.function(function)?;
        let params = ast["inner"].as_array()?;
        for param in params {
            if param["kind"].as_str() != Some("ParmVarDecl") {
                continue;
            }
            if param["name"].as_str() != Some(name) {
                continue;
            }
            let ty = &param["type"];
            let spelled = ty["desugaredQualType"]
                .as_str()
                .or_else(|| ty["qualType"].as_str())
                .unwrap_or("");
            if spelled.contains("volatile") || spelled.contains("_Atomic") {
                return Some(true);
            }
        }
        Some(false)
    })
    .flatten()
    .unwrap_or(false)
}

/// Extract all called function-pointer formals of `function` from `tokens`.
pub(crate) fn extract(tokens: &[Token], function: &str) -> CalledFpFormals {
    let mut out = CalledFpFormals::default();
    for (index, token) in tokens.iter().enumerate() {
        if token.text != function || tokens.get(index + 1).map(|t| t.text.as_str()) != Some("(") {
            continue;
        }
        let Some(close) = matching(tokens, index + 1, "(", ")") else {
            continue;
        };
        if tokens.get(close + 1).map(|t| t.text.as_str()) != Some("{") {
            continue;
        }
        let Some(end) = matching(tokens, close + 1, "{", "}") else {
            continue;
        };
        let param_texts: Vec<&str> = tokens[index + 2..close]
            .iter()
            .map(|t| t.text.as_str())
            .collect();
        if !param_texts.contains(&"(") || param_texts.iter().any(|text| matches!(*text, "{" | "}"))
        {
            return out;
        }
        let body_texts: Vec<&str> = tokens[close + 2..end]
            .iter()
            .map(|t| t.text.as_str())
            .collect();
        let Some(groups) = split_top_level(&param_texts) else {
            return out;
        };

        // Track name uniqueness across all parameter groups.
        let mut name_counts: BTreeMap<&str, usize> = BTreeMap::new();
        for group in &groups {
            if group.contains(&"(") {
                if let Some(name) = function_pointer_name(group) {
                    *name_counts.entry(name).or_insert(0) += 1;
                } else if let Some((name, _)) = qualified_fp_name(group) {
                    *name_counts.entry(name).or_insert(0) += 1;
                }
            } else if let Some(last) = group.last().copied().filter(|t| is_identifier(t)) {
                *name_counts.entry(last).or_insert(0) += 1;
            }
        }

        for group in &groups {
            if !group.contains(&"(") {
                continue;
            }
            if let Some(name) = function_pointer_name(group) {
                if !called_as_formal_in(&body_texts, name) {
                    continue;
                }
                let spec_volatile = group
                    .iter()
                    .take_while(|t| **t != "(")
                    .any(|t| matches!(*t, "volatile" | "_Atomic"));
                if spec_volatile || ast_param_is_volatile(function, name) {
                    out.refused.insert(name.to_owned(), "volatile");
                    continue;
                }
                if name_counts.get(name).copied().unwrap_or(0) > 1 {
                    out.refused.insert(name.to_owned(), "duplicate");
                    continue;
                }
                if super::callback_route::rebound(&body_texts, name) {
                    out.refused.insert(name.to_owned(), "rebound");
                    continue;
                }
                if shadowed_in(&body_texts, name) {
                    out.refused.insert(name.to_owned(), "shadowed");
                    continue;
                }
                out.admitted.insert(name.to_owned());
            } else if let Some((name, is_volatile)) = qualified_fp_name(group) {
                if !called_as_formal_in(&body_texts, name) {
                    continue;
                }
                let reason = if is_volatile || ast_param_is_volatile(function, name) {
                    "volatile"
                } else {
                    "qualified"
                };
                out.refused.insert(name.to_owned(), reason);
            }
        }
        return out;
    }
    out
}

/// Match `expr` as either `f ( args )` or `( * f ) ( args )` spanning the
/// entire slice. Returns `(formal_name, dereferenced, args_slice)`.
fn match_whole_call<'a>(expr: &'a [&'a str]) -> Option<(&'a str, bool, &'a [&'a str])> {
    if expr.len() >= 3 && is_identifier(expr[0]) && expr[1] == "(" && expr.last() == Some(&")") {
        // Verify the `(` at index 1 matches the final `)`.
        let mut depth = 0usize;
        for (i, tok) in expr[1..].iter().enumerate() {
            match *tok {
                "(" => depth += 1,
                ")" => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 && i + 2 != expr.len() {
                        return None;
                    }
                }
                _ => {}
            }
        }
        if depth == 0 {
            return Some((expr[0], false, &expr[2..expr.len() - 1]));
        }
    }
    if expr.len() >= 6
        && expr[0] == "("
        && expr[1] == "*"
        && is_identifier(expr[2])
        && expr[3] == ")"
        && expr[4] == "("
        && expr.last() == Some(&")")
    {
        let mut depth = 0usize;
        for (i, tok) in expr[4..].iter().enumerate() {
            match *tok {
                "(" => depth += 1,
                ")" => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 && i + 5 != expr.len() {
                        return None;
                    }
                }
                _ => {}
            }
        }
        if depth == 0 {
            return Some((expr[2], true, &expr[5..expr.len() - 1]));
        }
    }
    None
}

/// Validate the argument token slice of a callback-formal call and collect
/// all referenced variable names. Returns `None` if any argument contains a
/// nested call, address-of `&`, or indirect memory access (`*`, `->`, `[`, `.`).
fn collect_modeled_arguments(args: &[&str]) -> Option<Vec<String>> {
    if args.is_empty() {
        return Some(Vec::new());
    }
    let groups = split_top_level(args)?;
    let mut names = Vec::new();
    for group in groups {
        if group.is_empty() {
            return None;
        }
        // Reject nested function calls (other than C type operators).
        if let Some((_, callee)) = find_call(group)
            && !TYPE_OPERATORS.contains(&callee)
        {
            return None;
        }
        // Reject address-of (`&`), indirect dereference/member/subscript, or
        // assignment inside an argument.
        for (i, tok) in group.iter().enumerate() {
            match *tok {
                "&" | "*" | "->" | "." | "[" | "]" | "=" | "+=" | "-=" | "*=" | "/=" | "++"
                | "--" | "{" | "}" | ";" => {
                    return None;
                }
                "-" if group.get(i + 1) == Some(&">") => return None,
                _ => {}
            }
            if is_identifier(tok)
                && !DECLARATION_SPECIFIERS.contains(tok)
                && !TYPE_OPERATORS.contains(tok)
                && !matches!(*tok, "NULL" | "true" | "false" | "sizeof")
                && !names.iter().any(|n| n == tok)
            {
                names.push((*tok).to_owned());
            }
        }
    }
    Some(names)
}

/// Find the top-level `=` assignment operator (not `==`, `!=`, `<=`, `>=`).
fn find_top_level_assignment(texts: &[&str]) -> Option<usize> {
    let mut depth = 0usize;
    for (i, tok) in texts.iter().enumerate() {
        match *tok {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "=" if depth == 0
                && texts.get(i + 1) != Some(&"=")
                && (i == 0 || !matches!(texts[i - 1], "=" | "!" | "<" | ">")) =>
            {
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

/// Parse a whole expression (statement or RHS of assignment) against `formals`.
fn parse_call_expr(
    expr: &[&str],
    destination: Option<String>,
    formals: &CalledFpFormals,
) -> Option<ParsedCallbackCall> {
    let (formal, dereferenced, args) = match_whole_call(expr)?;
    if let Some(reason) = formals.refused.get(formal) {
        return Some(ParsedCallbackCall::Refused {
            description: format!("call through {reason} function-pointer formal `{formal}`"),
        });
    }
    if !formals.admitted.contains(formal) {
        return None;
    }
    let Some(argument_names) = collect_modeled_arguments(args) else {
        return Some(ParsedCallbackCall::Refused {
            description: format!(
                "callback invocation through `{formal}` has unmodeled argument expression"
            ),
        });
    };
    Some(ParsedCallbackCall::Admitted {
        formal: formal.to_owned(),
        dereferenced,
        destination,
        argument_names,
    })
}

/// Try to parse a simple statement (`f(args)`, `(*f)(args)`, `lhs = f(args)`,
/// `T lhs = (*f)(args)`, etc.) as a callback-formal call.
pub(crate) fn parse_statement(
    texts: &[&str],
    formals: &CalledFpFormals,
) -> Option<ParsedCallbackCall> {
    if formals.is_empty() || texts.is_empty() {
        return None;
    }
    if let Some(eq) = find_top_level_assignment(texts) {
        let lhs = &texts[..eq];
        let rhs = &texts[eq + 1..];
        let (formal, _, _) = match_whole_call(rhs)?;
        if !formals.contains(formal) {
            return None;
        }
        // Only plain scalar/local variable destinations are admitted (no
        // dereference `*p = f(...)`, member `s->x = f(...)`, or subscript).
        let dest = direct_assignment_destination(lhs);
        let plain_dest = dest.filter(|place| {
            !place.contains('.')
                && !place.contains('[')
                && !place.contains("->")
                && !place.contains('*')
                && is_identifier(place)
        });
        let Some(destination) = plain_dest else {
            return Some(ParsedCallbackCall::Refused {
                description: format!(
                    "callback invocation through `{formal}` assigns to unmodeled destination"
                ),
            });
        };
        return parse_call_expr(rhs, Some(destination), formals);
    }
    parse_call_expr(texts, None, formals)
}

/// Try to parse a `return` expression (`f(args)` or `(*f)(args)`) as a
/// callback-formal call.
pub(crate) fn parse_return(
    texts: &[&str],
    formals: &CalledFpFormals,
) -> Option<ParsedCallbackCall> {
    if formals.is_empty() || texts.is_empty() {
        return None;
    }
    parse_call_expr(texts, None, formals)
}

/// Flow-sensitive transfer decision for `LegacyInstruction::CallbackFormalCall`.
///
/// Returns `Ok(destination)` when every flow obligation discharges (the formal
/// is proven non-null on all reaching paths, no argument is bound in
/// `pointers`, and no destination overwrites a binding in `pointers`), or
/// `Err(description)` for a fail-closed `LegacyInstruction::Unknown` refusal.
pub(crate) fn decide_at_transfer(
    formal: &str,
    destination: Option<&str>,
    argument_names: &[String],
    guarded_nonnull: &BTreeSet<String>,
    pointers: &BTreeMap<String, AbstractPointer>,
) -> Result<Option<String>, String> {
    let is_guarded = guarded_nonnull.contains(formal);
    let is_tracked = |name: &str| {
        pointers
            .get(name)
            .is_some_and(|p| !p.targets.is_empty() || p.unknown)
    };
    let tracked_arg = argument_names.iter().find(|arg| is_tracked(arg.as_str()));
    let tracked_dest = destination.filter(|dest| is_tracked(dest));
    match decide(
        false,
        false,
        false,
        is_guarded,
        tracked_arg.is_some(),
        tracked_dest.is_some(),
    ) {
        CallDecision::Admit => Ok(destination.map(str::to_owned)),
        CallDecision::RefuseUnguardedNull => Err(format!(
            "call through unguarded nullable function-pointer formal `{formal}`"
        )),
        CallDecision::RefuseTrackedArgument => {
            let arg = tracked_arg.map_or("?", String::as_str);
            Err(format!(
                "tracked pointer `{arg}` passed to unknown callback formal `{formal}`"
            ))
        }
        CallDecision::RefuseTrackedDestination => {
            let dest = tracked_dest.unwrap_or("?");
            Err(format!(
                "callback invocation through `{formal}` overwrites tracked pointer `{dest}`"
            ))
        }
        CallDecision::RefuseRebound
        | CallDecision::RefuseVolatile
        | CallDecision::RefuseUnmodeledArgument => {
            unreachable!("static refusals are rejected before transfer")
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/called_function_pointer_formal.rs"]
mod tests;
