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

//! Card **QVI2**: standalone C-gateway extension for delayed `quant variant`
//! analysis covering:
//!
//! 1. **`static inline` wrapper forwarding** ([`forward_static_inline_wrapper`]):
//!    recognizes C `static inline` wrappers of the forms
//!    * `return callee(ARGS);`
//!    * `T rc = callee(ARGS); <0..N disjoint intervening statements>; return rc;`
//!    * `T rc; rc = callee(ARGS); <0..N disjoint intervening statements>; return rc;`
//!
//!    where `callee` carries a [`QuantVariantContract`] and `T` is an admitted
//!    signed integer type. Every intervening statement is certified via
//!    [`crate::quant_variant_delayed::check_intervening_statements`], the
//!    callee's subject parameter index is remapped to the wrapper's
//!    corresponding formal parameter index, and all non-subject positions must
//!    be [`ResourceParameterMode::Borrowed`]. Fails closed on every violation.
//! 2. **Broader signed return declarators** ([`is_admitted_signed_return_type`]):
//!    recognizes `int`, `signed`, `signed int`, `int32_t`, `int64_t`,
//!    `ssize_t`, and `ptrdiff_t` while rejecting unsigned, narrow, boolean,
//!    and platform-width `long` types.
//! 3. **`switch (rc)` delayed-test lowering helper** ([`plan_delayed_switch`]):
//!    validates intervening statements before `switch (rc)` via
//!    [`crate::quant_variant_delayed::check_intervening_statements`], checks
//!    that the scrutinee is `pkg.rc_var`, and delegates case/default unpacking
//!    to [`crate::quant_variant_delayed::unpack_switch_cases`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use qcore_schemas::contract::{
    ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::quant_variant_contract::{
    QuantVariantArm, QuantVariantContract, QuantVariantFragment,
};

use crate::quant_variant_delayed::{
    DelayedFragment, DelayedVariantSpec, InterveningVerdict, SealedPackage, SwitchUnpackResult,
    check_intervening_statements, unpack_switch_cases,
};

/// Whether `tokens` spells an admitted signed integer return / local
/// return-code declarator for `quant variant` wrappers and delayed-test
/// bindings.
///
/// Admits only: `int`, `signed`, `signed int`, `int32_t`, `int64_t`,
/// `ssize_t`, and `ptrdiff_t`. Fails closed on `unsigned`, `size_t`,
/// `uint32_t`, `uint64_t`, `char`, `short`, `bool`, `long`, pointers,
/// qualifiers, and any other token sequence.
#[must_use]
pub fn is_admitted_signed_return_type(tokens: &[&str]) -> bool {
    matches!(
        tokens,
        ["int"]
            | ["signed"]
            | ["signed", "int"]
            | ["int32_t"]
            | ["int64_t"]
            | ["ssize_t"]
            | ["ptrdiff_t"]
    )
}

/// Convert a [`QuantVariantFragment`] into the corresponding
/// [`DelayedFragment`] used by [`crate::quant_variant_delayed`].
#[must_use]
pub const fn quant_variant_fragment_to_delayed(fragment: QuantVariantFragment) -> DelayedFragment {
    match fragment {
        QuantVariantFragment::None => DelayedFragment::None,
        QuantVariantFragment::Custody { .. } => DelayedFragment::Custody,
        QuantVariantFragment::Out { nullable, .. } => DelayedFragment::Out { nullable },
        QuantVariantFragment::Written { .. } => DelayedFragment::Written,
    }
}

/// Project a [`QuantVariantContract`] into a [`DelayedVariantSpec`] for
/// delayed-test sealing.
#[must_use]
pub fn quant_variant_to_delayed_spec(contract: &QuantVariantContract) -> DelayedVariantSpec {
    DelayedVariantSpec {
        subject_arg_index: contract.subject_param,
        arms: contract
            .arms
            .iter()
            .map(|arm| {
                (
                    arm.relation,
                    quant_variant_fragment_to_delayed(arm.fragment),
                )
            })
            .collect(),
    }
}

/// Input description of a candidate C `static inline` wrapper function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineWrapperSpec<'a> {
    /// Tokens of the wrapper's declared return type (e.g. `&["int"]`,
    /// `&["signed", "int"]`, `&["int32_t"]`).
    pub return_type: &'a [&'a str],
    /// Ordered formal parameter names of the wrapper.
    pub formals: &'a [&'a str],
    /// Tokenized body of the wrapper, with or without a single enclosing
    /// `{ ... }` block.
    pub body_tokens: &'a [&'a str],
}

/// Result of successfully forwarding a callee's [`QuantVariantContract`]
/// through a `static inline` wrapper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwardedWrapper {
    /// Name of the inner `quant variant`-bearing callee invoked by the wrapper.
    pub callee: String,
    /// Subject parameter index in the callee's signature, if any.
    pub callee_subject_param: Option<usize>,
    /// Remapped subject parameter index in the wrapper's signature, if any.
    pub wrapper_subject_param: Option<usize>,
    /// Number of disjoint intervening statements verified between the call and
    /// `return rc;`.
    pub intervening_statements: usize,
    /// Forwarded `quant variant` contract synthesized for the wrapper.
    pub contract: QuantVariantContract,
}

/// Fail-closed refusal reasons for [`forward_static_inline_wrapper`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrapperForwardError {
    /// Wrapper return type or local `rc` declarator is not an admitted signed
    /// integer type.
    UnsupportedReturnType(String),
    /// Wrapper formal parameter list contains an invalid or duplicate name.
    InvalidFormals(String),
    /// Wrapper body does not match one of the three admitted forwarding forms.
    UnsupportedBodyForm(String),
    /// Called function has no `QuantVariantContract` in `callee_contracts`.
    UnknownCallee(String),
    /// Callee's `QuantVariantContract` failed partition or structural checks.
    InvalidCalleeContract(String),
    /// Call-site argument count does not match the callee's contract arity.
    ArityMismatch { expected: usize, actual: usize },
    /// Callee's subject argument is not a direct wrapper formal parameter (or
    /// aliases another argument in the same call).
    SubjectNotDirectFormal(String),
    /// A non-subject callee position has a non-`Borrowed` parameter mode (or
    /// the callee base contract has a non-`None` return mode).
    NonBorrowedNonSubjectParameter(String),
    /// An intervening statement between `rc = callee(...)` and `return rc;`
    /// failed [`check_intervening_statements`].
    UnsafeInterveningStatement(InterveningVerdict),
}

impl fmt::Display for WrapperForwardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedReturnType(msg) => write!(f, "unsupported return type: {msg}"),
            Self::InvalidFormals(msg) => write!(f, "invalid wrapper formals: {msg}"),
            Self::UnsupportedBodyForm(msg) => write!(f, "unsupported wrapper body: {msg}"),
            Self::UnknownCallee(name) => {
                write!(f, "callee `{name}` has no quant variant contract")
            }
            Self::InvalidCalleeContract(msg) => write!(f, "invalid callee contract: {msg}"),
            Self::ArityMismatch { expected, actual } => write!(
                f,
                "callee arity mismatch: expected {expected} argument(s), found {actual}"
            ),
            Self::SubjectNotDirectFormal(msg) => write!(f, "invalid subject actual: {msg}"),
            Self::NonBorrowedNonSubjectParameter(msg) => {
                write!(f, "non-borrowed non-subject parameter: {msg}")
            }
            Self::UnsafeInterveningStatement(verdict) => {
                write!(f, "unsafe intervening statement in wrapper: {verdict:?}")
            }
        }
    }
}

impl std::error::Error for WrapperForwardError {}

/// Fail-closed refusal reasons for [`plan_delayed_switch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DelayedSwitchError {
    /// An intervening statement before `switch (rc)` failed
    /// [`check_intervening_statements`].
    UnsafeIntervening(InterveningVerdict),
    /// The `switch (...)` scrutinee expression is not `pkg.rc_var`.
    InvalidScrutinee(String),
    /// [`unpack_switch_cases`] refused the switch arms (missing default,
    /// duplicate cases, ambiguous arms, infeasible default, or empty package).
    UnpackFailed(String),
}

impl fmt::Display for DelayedSwitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsafeIntervening(verdict) => {
                write!(f, "unsafe intervening statement before switch: {verdict:?}")
            }
            Self::InvalidScrutinee(msg) => write!(f, "invalid switch scrutinee: {msg}"),
            Self::UnpackFailed(msg) => write!(f, "switch unpack refused: {msg}"),
        }
    }
}

impl std::error::Error for DelayedSwitchError {}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

fn close_of(tokens: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, &tok) in tokens.iter().enumerate().skip(open) {
        match tok {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_parens<'a>(tokens: &'a [&'a str]) -> &'a [&'a str] {
    crate::composable_syntax::strip_outer_parens_in(
        tokens,
        |tok| *tok,
        crate::composable_syntax::SyntaxBudget::default(),
    )
    .unwrap_or(tokens)
}

/// Strip a single balanced outer `{ ... }` block if present, and split the
/// body into top-level `;`-terminated statements. Fails closed on nested
/// braces, unbalanced delimiters, empty statements, or trailing tokens.
fn split_flat_body_statements<'a>(
    body_tokens: &'a [&'a str],
) -> Result<Vec<&'a [&'a str]>, WrapperForwardError> {
    let inner = if body_tokens.first() == Some(&"{") {
        if close_of(body_tokens, 0) != Some(body_tokens.len() - 1) {
            return Err(WrapperForwardError::UnsupportedBodyForm(
                "unbalanced outer `{ ... }` block in wrapper body".to_string(),
            ));
        }
        &body_tokens[1..body_tokens.len() - 1]
    } else {
        body_tokens
    };

    if inner.is_empty() {
        return Err(WrapperForwardError::UnsupportedBodyForm(
            "empty wrapper body".to_string(),
        ));
    }

    let mut stmts = Vec::new();
    let mut stmt_start = 0usize;
    let mut depth = 0usize;

    for (idx, &tok) in inner.iter().enumerate() {
        match tok {
            "{" | "}" => {
                return Err(WrapperForwardError::UnsupportedBodyForm(
                    "nested block braces inside wrapper body are not supported".to_string(),
                ));
            }
            "(" | "[" => depth += 1,
            ")" | "]" => {
                depth = depth.checked_sub(1).ok_or_else(|| {
                    WrapperForwardError::UnsupportedBodyForm(
                        "unbalanced closing delimiter in wrapper body".to_string(),
                    )
                })?;
            }
            ";" if depth == 0 => {
                let slice = &inner[stmt_start..idx];
                if slice.is_empty() {
                    return Err(WrapperForwardError::UnsupportedBodyForm(
                        "empty statement in wrapper body".to_string(),
                    ));
                }
                stmts.push(slice);
                stmt_start = idx + 1;
            }
            _ => {}
        }
    }

    if depth != 0 {
        return Err(WrapperForwardError::UnsupportedBodyForm(
            "unclosed delimiter in wrapper body".to_string(),
        ));
    }
    if stmt_start != inner.len() {
        return Err(WrapperForwardError::UnsupportedBodyForm(
            "missing terminating `;` in wrapper body".to_string(),
        ));
    }

    Ok(stmts)
}

/// Parse a direct call expression `callee(arg0, arg1, ...)` (with optional
/// enclosing parentheses around the entire call). Returns `(callee, actuals)`.
fn parse_direct_call<'a>(
    expr: &'a [&'a str],
) -> Result<(&'a str, Vec<&'a [&'a str]>), WrapperForwardError> {
    let expr = strip_parens(expr);
    if expr.len() < 3 || !is_identifier(expr[0]) || expr[1] != "(" {
        return Err(WrapperForwardError::UnsupportedBodyForm(format!(
            "expected direct call `callee(ARGS)`, found `{}`",
            expr.join(" ")
        )));
    }
    if close_of(expr, 1) != Some(expr.len() - 1) {
        return Err(WrapperForwardError::UnsupportedBodyForm(format!(
            "expected direct call `callee(ARGS)` without trailing operators, found `{}`",
            expr.join(" ")
        )));
    }

    let callee = expr[0];
    let args_slice = &expr[2..expr.len() - 1];
    if args_slice.is_empty() {
        return Ok((callee, Vec::new()));
    }

    let mut actuals = Vec::new();
    let mut arg_start = 0usize;
    let mut depth = 0usize;
    for (idx, &tok) in args_slice.iter().enumerate() {
        match tok {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                depth = depth.checked_sub(1).ok_or_else(|| {
                    WrapperForwardError::UnsupportedBodyForm(
                        "unbalanced delimiter in callee argument list".to_string(),
                    )
                })?;
            }
            "," if depth == 0 => {
                let arg = &args_slice[arg_start..idx];
                if arg.is_empty() {
                    return Err(WrapperForwardError::UnsupportedBodyForm(
                        "empty argument in callee call".to_string(),
                    ));
                }
                actuals.push(arg);
                arg_start = idx + 1;
            }
            _ => {}
        }
    }
    let last_arg = &args_slice[arg_start..];
    if last_arg.is_empty() {
        return Err(WrapperForwardError::UnsupportedBodyForm(
            "trailing comma in callee argument list".to_string(),
        ));
    }
    actuals.push(last_arg);

    Ok((callee, actuals))
}

/// Find the unique top-level plain assignment `=` (not `==`) in `stmt`.
fn find_top_level_assign(stmt: &[&str]) -> Option<usize> {
    let mut depth = 0usize;
    let mut found = None;
    let mut idx = 0usize;
    while idx < stmt.len() {
        match stmt[idx] {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                depth = depth.checked_sub(1)?;
            }
            "=" if depth == 0 => {
                // Skip unfused `==` and reject compound assignments like `+=` or
                // comparisons like `!=`, `<=`, `>=`.
                let prev = idx.checked_sub(1).map(|p| stmt[p]);
                let next = stmt.get(idx + 1).copied();
                if next == Some("=") {
                    idx += 2;
                    continue;
                }
                if matches!(
                    prev,
                    Some("!" | "<" | ">" | "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^")
                ) {
                    return None;
                }
                if found.replace(idx).is_some() {
                    return None;
                }
            }
            _ => {}
        }
        idx += 1;
    }
    found
}

/// Parse `return <rc>;` (allowing optional balanced parentheses around `rc`).
fn is_return_of_var(stmt: &[&str], rc_var: &str) -> bool {
    if stmt.first() != Some(&"return") || stmt.len() < 2 {
        return false;
    }
    let returned = strip_parens(&stmt[1..]);
    returned == [rc_var]
}

struct ParsedWrapperBody<'a> {
    callee: &'a str,
    actuals: Vec<&'a [&'a str]>,
    rc_var: Option<&'a str>,
    intervening: Vec<&'a [&'a str]>,
}

fn parse_wrapper_body<'a>(
    stmts: &[&'a [&'a str]],
    formals: &[&str],
) -> Result<ParsedWrapperBody<'a>, WrapperForwardError> {
    // Form 1: `return callee(ARGS);`
    if stmts.len() == 1 {
        let stmt = stmts[0];
        if stmt.first() != Some(&"return") || stmt.len() < 2 {
            return Err(WrapperForwardError::UnsupportedBodyForm(format!(
                "single-statement wrapper must be `return callee(ARGS);`, found `{}`",
                stmt.join(" ")
            )));
        }
        let (callee, actuals) = parse_direct_call(&stmt[1..])?;
        return Ok(ParsedWrapperBody {
            callee,
            actuals,
            rc_var: None,
            intervening: Vec::new(),
        });
    }

    // Form 2: `T rc = callee(ARGS); <0..N stmts>; return rc;`
    if let Some(eq_idx) = find_top_level_assign(stmts[0]) {
        let lhs = &stmts[0][..eq_idx];
        let rhs = &stmts[0][eq_idx + 1..];
        if lhs.len() < 2 {
            return Err(WrapperForwardError::UnsupportedBodyForm(format!(
                "expected typed declaration `T rc = callee(ARGS);`, found `{}`",
                stmts[0].join(" ")
            )));
        }
        let decl_ty = &lhs[..lhs.len() - 1];
        let rc_var = lhs[lhs.len() - 1];
        if !is_admitted_signed_return_type(decl_ty) {
            return Err(WrapperForwardError::UnsupportedReturnType(format!(
                "local return-code declarator `{}` is not an admitted signed integer type",
                decl_ty.join(" ")
            )));
        }
        if !is_identifier(rc_var) || formals.contains(&rc_var) {
            return Err(WrapperForwardError::UnsupportedBodyForm(format!(
                "invalid or formal-shadowing local return-code name `{rc_var}`"
            )));
        }
        let (callee, actuals) = parse_direct_call(rhs)?;
        let last = stmts[stmts.len() - 1];
        if !is_return_of_var(last, rc_var) {
            return Err(WrapperForwardError::UnsupportedBodyForm(format!(
                "expected final statement `return {rc_var};`, found `{}`",
                last.join(" ")
            )));
        }
        return Ok(ParsedWrapperBody {
            callee,
            actuals,
            rc_var: Some(rc_var),
            intervening: stmts[1..stmts.len() - 1].to_vec(),
        });
    }

    // Form 3: `T rc; rc = callee(ARGS); <0..N stmts>; return rc;`
    if stmts.len() >= 3 && stmts[0].len() >= 2 {
        let decl = stmts[0];
        let decl_ty = &decl[..decl.len() - 1];
        let rc_var = decl[decl.len() - 1];
        if !is_admitted_signed_return_type(decl_ty) {
            return Err(WrapperForwardError::UnsupportedReturnType(format!(
                "local return-code declarator `{}` is not an admitted signed integer type",
                decl_ty.join(" ")
            )));
        }
        if !is_identifier(rc_var) || formals.contains(&rc_var) {
            return Err(WrapperForwardError::UnsupportedBodyForm(format!(
                "invalid or formal-shadowing local return-code name `{rc_var}`"
            )));
        }
        let assign_stmt = stmts[1];
        let Some(eq_idx) = find_top_level_assign(assign_stmt) else {
            return Err(WrapperForwardError::UnsupportedBodyForm(format!(
                "expected `{rc_var} = callee(ARGS);`, found `{}`",
                assign_stmt.join(" ")
            )));
        };
        if assign_stmt[..eq_idx] != [rc_var] {
            return Err(WrapperForwardError::UnsupportedBodyForm(format!(
                "expected assignment to `{rc_var}`, found `{}`",
                assign_stmt.join(" ")
            )));
        }
        let (callee, actuals) = parse_direct_call(&assign_stmt[eq_idx + 1..])?;
        let last = stmts[stmts.len() - 1];
        if !is_return_of_var(last, rc_var) {
            return Err(WrapperForwardError::UnsupportedBodyForm(format!(
                "expected final statement `return {rc_var};`, found `{}`",
                last.join(" ")
            )));
        }
        return Ok(ParsedWrapperBody {
            callee,
            actuals,
            rc_var: Some(rc_var),
            intervening: stmts[2..stmts.len() - 1].to_vec(),
        });
    }

    Err(WrapperForwardError::UnsupportedBodyForm(
        "wrapper body does not match any admitted forwarding pattern".to_string(),
    ))
}

fn remap_fragment(
    fragment: QuantVariantFragment,
    expected_callee_subject: Option<usize>,
    wrapper_subject: Option<usize>,
) -> Result<QuantVariantFragment, WrapperForwardError> {
    match fragment {
        QuantVariantFragment::None => Ok(QuantVariantFragment::None),
        QuantVariantFragment::Custody { param } => {
            if expected_callee_subject != Some(param) {
                return Err(WrapperForwardError::InvalidCalleeContract(format!(
                    "arm custody param {param} disagrees with subject_param {expected_callee_subject:?}"
                )));
            }
            let mapped = wrapper_subject.ok_or_else(|| {
                WrapperForwardError::InvalidCalleeContract(
                    "custody arm has no mapped wrapper subject parameter".to_string(),
                )
            })?;
            Ok(QuantVariantFragment::Custody { param: mapped })
        }
        QuantVariantFragment::Out { param, nullable } => {
            if expected_callee_subject != Some(param) {
                return Err(WrapperForwardError::InvalidCalleeContract(format!(
                    "arm out param {param} disagrees with subject_param {expected_callee_subject:?}"
                )));
            }
            let mapped = wrapper_subject.ok_or_else(|| {
                WrapperForwardError::InvalidCalleeContract(
                    "out arm has no mapped wrapper subject parameter".to_string(),
                )
            })?;
            Ok(QuantVariantFragment::Out {
                param: mapped,
                nullable,
            })
        }
        QuantVariantFragment::Written { param } => {
            if expected_callee_subject != Some(param) {
                return Err(WrapperForwardError::InvalidCalleeContract(format!(
                    "arm written param {param} disagrees with subject_param {expected_callee_subject:?}"
                )));
            }
            let mapped = wrapper_subject.ok_or_else(|| {
                WrapperForwardError::InvalidCalleeContract(
                    "written arm has no mapped wrapper subject parameter".to_string(),
                )
            })?;
            Ok(QuantVariantFragment::Written { param: mapped })
        }
    }
}

/// Analyze a C `static inline` wrapper function and forward its inner callee's
/// [`QuantVariantContract`] when every soundness precondition holds.
///
/// Fails closed if:
/// * the wrapper return type (or local `rc` declarator) is not an admitted
///   signed integer type ([`is_admitted_signed_return_type`]);
/// * the wrapper formal list has invalid or duplicate parameter names;
/// * the body does not match one of the three admitted forwarding shapes;
/// * `callee` is absent from `callee_contracts` or its partition is invalid;
/// * the call arity does not match `callee`'s base contract;
/// * `callee`'s subject actual is not a direct wrapper formal parameter (or
///   that formal is also passed in another actual position);
/// * any non-subject callee parameter is not [`ResourceParameterMode::Borrowed`]
///   or the callee's base return mode is not [`ResourceReturnMode::None`];
/// * any intervening statement between the call and `return rc;` fails
///   [`check_intervening_statements`].
pub fn forward_static_inline_wrapper(
    spec: &InlineWrapperSpec<'_>,
    callee_contracts: &BTreeMap<String, QuantVariantContract>,
    known_safe_callees: &BTreeSet<String>,
) -> Result<ForwardedWrapper, WrapperForwardError> {
    if !is_admitted_signed_return_type(spec.return_type) {
        return Err(WrapperForwardError::UnsupportedReturnType(format!(
            "wrapper return type `{}` is not an admitted signed integer type",
            spec.return_type.join(" ")
        )));
    }

    let mut seen_formals = BTreeSet::new();
    for &formal in spec.formals {
        if !is_identifier(formal) {
            return Err(WrapperForwardError::InvalidFormals(format!(
                "formal `{formal}` is not a valid C identifier"
            )));
        }
        if !seen_formals.insert(formal) {
            return Err(WrapperForwardError::InvalidFormals(format!(
                "duplicate formal parameter `{formal}`"
            )));
        }
    }

    let stmts = split_flat_body_statements(spec.body_tokens)?;
    let parsed = parse_wrapper_body(&stmts, spec.formals)?;

    let callee_contract = callee_contracts
        .get(parsed.callee)
        .ok_or_else(|| WrapperForwardError::UnknownCallee(parsed.callee.to_string()))?;

    callee_contract
        .validate_partition()
        .map_err(WrapperForwardError::InvalidCalleeContract)?;

    if callee_contract.base_contract.result != ResourceReturnMode::None {
        return Err(WrapperForwardError::NonBorrowedNonSubjectParameter(
            format!(
                "callee `{}` has non-None base return mode {:?}",
                parsed.callee, callee_contract.base_contract.result
            ),
        ));
    }

    let expected_arity = callee_contract.base_contract.parameters.len();
    if parsed.actuals.len() != expected_arity {
        return Err(WrapperForwardError::ArityMismatch {
            expected: expected_arity,
            actual: parsed.actuals.len(),
        });
    }

    // Verify all non-subject callee parameters are strictly Borrowed.
    for (param_idx, &mode) in callee_contract.base_contract.parameters.iter().enumerate() {
        if callee_contract.subject_param == Some(param_idx) {
            continue;
        }
        if mode != ResourceParameterMode::Borrowed {
            return Err(WrapperForwardError::NonBorrowedNonSubjectParameter(
                format!(
                    "callee `{}` parameter {param_idx} has non-Borrowed mode {mode:?}",
                    parsed.callee
                ),
            ));
        }
    }

    // Map callee's subject parameter to a direct wrapper formal parameter.
    let (wrapper_subject_param, subject_formal_name) = match callee_contract.subject_param {
        Some(callee_subj_idx) => {
            let actual = parsed.actuals.get(callee_subj_idx).ok_or_else(|| {
                WrapperForwardError::InvalidCalleeContract(format!(
                    "subject_param {callee_subj_idx} out of range for arity {expected_arity}"
                ))
            })?;
            if actual.len() != 1 || !is_identifier(actual[0]) {
                return Err(WrapperForwardError::SubjectNotDirectFormal(format!(
                    "subject actual `{}` is not a direct wrapper formal",
                    actual.join(" ")
                )));
            }
            let formal_name = actual[0];
            let wrapper_idx = spec
                .formals
                .iter()
                .position(|&f| f == formal_name)
                .ok_or_else(|| {
                    WrapperForwardError::SubjectNotDirectFormal(format!(
                        "subject actual `{formal_name}` is not a formal parameter of the wrapper"
                    ))
                })?;

            // Refuse if the subject formal also appears in any other actual
            // argument of the same call (potential intra-call aliasing).
            for (other_idx, other_actual) in parsed.actuals.iter().enumerate() {
                if other_idx != callee_subj_idx && other_actual.contains(&formal_name) {
                    return Err(WrapperForwardError::SubjectNotDirectFormal(format!(
                        "subject formal `{formal_name}` is also referenced in argument {other_idx}"
                    )));
                }
            }

            (Some(wrapper_idx), Some(formal_name))
        }
        None => (None, None),
    };

    // Certify intervening statements (when present) using QV6's exact engine.
    if let Some(rc_var) = parsed.rc_var
        && !parsed.intervening.is_empty()
    {
        let pkg = quant_variant_to_delayed_spec(callee_contract)
            .seal(rc_var, subject_formal_name.map(str::to_string));
        let verdict = check_intervening_statements(&pkg, &parsed.intervening, known_safe_callees);
        if !verdict.is_safe() {
            return Err(WrapperForwardError::UnsafeInterveningStatement(verdict));
        }
    }

    // Remap arms and construct the wrapper's forwarded QuantVariantContract.
    let mut forwarded_arms = Vec::with_capacity(callee_contract.arms.len());
    for arm in &callee_contract.arms {
        let fragment = remap_fragment(
            arm.fragment,
            callee_contract.subject_param,
            wrapper_subject_param,
        )?;
        forwarded_arms.push(QuantVariantArm {
            relation: arm.relation,
            fragment,
        });
    }

    let mut base_contract = ResourceFunctionContract::new(
        std::iter::repeat_n(ResourceParameterMode::Borrowed, spec.formals.len()),
        ResourceReturnMode::None,
    );
    if let (Some(callee_subj_idx), Some(wrapper_subj_idx)) =
        (callee_contract.subject_param, wrapper_subject_param)
        && let Some(kind) = callee_contract
            .base_contract
            .parameter_kinds
            .get(&callee_subj_idx)
    {
        base_contract
            .parameter_kinds
            .insert(wrapper_subj_idx, *kind);
    }

    let contract = QuantVariantContract {
        subject_param: wrapper_subject_param,
        arms: forwarded_arms,
        base_contract,
    };
    contract
        .validate_partition()
        .map_err(WrapperForwardError::InvalidCalleeContract)?;

    Ok(ForwardedWrapper {
        callee: parsed.callee.to_string(),
        callee_subject_param: callee_contract.subject_param,
        wrapper_subject_param,
        intervening_statements: parsed.intervening.len(),
        contract,
    })
}

/// Validate intervening statements before `switch (rc)` and unpack each
/// `case K:` and `default:` fragment against `pkg`.
///
/// Wraps [`check_intervening_statements`] and [`unpack_switch_cases`], failing
/// closed if:
/// * any intervening statement before the `switch` is unsafe (alias touch,
///   `rc` mutation, opaque call, or early exit while holding a live
///   obligation);
/// * `switch_expr_tokens` (after stripping balanced outer parentheses) is not
///   exactly `pkg.rc_var`;
/// * [`unpack_switch_cases`] refuses the switch (missing `default:` when
///   uncovered values remain, duplicate `case` values, ambiguous `case` or
///   `default:` arms, infeasible `default:`, or empty `pkg.arms`).
pub fn plan_delayed_switch(
    pkg: &SealedPackage,
    intervening_stmts: &[&[&str]],
    known_safe_callees: &BTreeSet<String>,
    switch_expr_tokens: &[&str],
    case_values: &[i64],
    has_default: bool,
) -> Result<SwitchUnpackResult, DelayedSwitchError> {
    let verdict = check_intervening_statements(pkg, intervening_stmts, known_safe_callees);
    if !verdict.is_safe() {
        return Err(DelayedSwitchError::UnsafeIntervening(verdict));
    }

    let scrutinee = strip_parens(switch_expr_tokens);
    if scrutinee != [pkg.rc_var.as_str()] {
        return Err(DelayedSwitchError::InvalidScrutinee(format!(
            "expected switch scrutinee `{}`, found `{}`",
            pkg.rc_var,
            switch_expr_tokens.join(" ")
        )));
    }

    let cases = unpack_switch_cases(pkg, case_values, has_default)
        .map_err(DelayedSwitchError::UnpackFailed)?;

    Ok(SwitchUnpackResult::new(cases))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_schemas::relational_post::{RelationOp, ReturnRelation};

    fn safe_callees(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| (*s).to_string()).collect()
    }

    fn base_borrowed(arity: usize) -> ResourceFunctionContract {
        ResourceFunctionContract::new(
            std::iter::repeat_n(ResourceParameterMode::Borrowed, arity),
            ResourceReturnMode::None,
        )
    }

    fn custody_callee_contract(arity: usize, subject: usize) -> QuantVariantContract {
        QuantVariantContract {
            subject_param: Some(subject),
            arms: vec![
                QuantVariantArm {
                    relation: ReturnRelation::new(RelationOp::Eq, 0),
                    fragment: QuantVariantFragment::Custody { param: subject },
                },
                QuantVariantArm {
                    relation: ReturnRelation::new(RelationOp::Ne, 0),
                    fragment: QuantVariantFragment::None,
                },
            ],
            base_contract: base_borrowed(arity),
        }
    }

    fn out_callee_contract(arity: usize, subject: usize, nullable: bool) -> QuantVariantContract {
        QuantVariantContract {
            subject_param: Some(subject),
            arms: vec![
                QuantVariantArm {
                    relation: ReturnRelation::new(RelationOp::Eq, 0),
                    fragment: QuantVariantFragment::Out {
                        param: subject,
                        nullable,
                    },
                },
                QuantVariantArm {
                    relation: ReturnRelation::new(RelationOp::Ne, 0),
                    fragment: QuantVariantFragment::None,
                },
            ],
            base_contract: base_borrowed(arity),
        }
    }

    fn trichotomy_sealed_package() -> SealedPackage {
        SealedPackage {
            rc_var: "rc".to_string(),
            subject_var: Some("out".to_string()),
            arms: vec![
                (
                    ReturnRelation::new(RelationOp::Eq, 0),
                    DelayedFragment::Out { nullable: false },
                ),
                (
                    ReturnRelation::new(RelationOp::Eq, 1),
                    DelayedFragment::Written,
                ),
                (
                    ReturnRelation::new(RelationOp::Lt, 0),
                    DelayedFragment::None,
                ),
                (
                    ReturnRelation::new(RelationOp::Gt, 1),
                    DelayedFragment::None,
                ),
            ],
        }
    }

    fn callee_map(
        entries: Vec<(&str, QuantVariantContract)>,
    ) -> BTreeMap<String, QuantVariantContract> {
        entries
            .into_iter()
            .map(|(name, contract)| (name.to_string(), contract))
            .collect()
    }

    // ---------------------------------------------------------------------
    // 1. Admitted signed return declarators
    // ---------------------------------------------------------------------

    #[test]
    fn admitted_signed_return_types_accept_all_seven_forms() {
        for ty in [
            &["int"][..],
            &["signed"][..],
            &["signed", "int"][..],
            &["int32_t"][..],
            &["int64_t"][..],
            &["ssize_t"][..],
            &["ptrdiff_t"][..],
        ] {
            assert!(
                is_admitted_signed_return_type(ty),
                "expected `{}` to be admitted",
                ty.join(" ")
            );
        }
    }

    #[test]
    fn admitted_signed_return_types_reject_unsigned_narrow_bool_and_long() {
        for ty in [
            &[][..],
            &["unsigned"][..],
            &["unsigned", "int"][..],
            &["size_t"][..],
            &["uint32_t"][..],
            &["uint64_t"][..],
            &["char"][..],
            &["signed", "char"][..],
            &["short"][..],
            &["bool"][..],
            &["_Bool"][..],
            &["long"][..],
            &["signed", "long"][..],
            &["long", "long"][..],
            &["void"][..],
            &["int", "*"][..],
        ] {
            assert!(
                !is_admitted_signed_return_type(ty),
                "expected `{}` to be rejected",
                ty.join(" ")
            );
        }
    }

    // ---------------------------------------------------------------------
    // 2. Positive static inline wrapper forwarding
    // ---------------------------------------------------------------------

    #[test]
    fn positive_direct_return_forwards_and_remaps_subject_index() {
        // Wrapper: static inline int wrap(void *p, struct ctx *c) { return inner_take(c, p); }
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(2, 1))]);
        let spec = InlineWrapperSpec {
            return_type: &["int"],
            formals: &["p", "c"],
            body_tokens: &[
                "{",
                "return",
                "inner_take",
                "(",
                "c",
                ",",
                "p",
                ")",
                ";",
                "}",
            ],
        };

        let fwd = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect("direct return wrapper should forward");
        assert_eq!(fwd.callee, "inner_take");
        assert_eq!(fwd.callee_subject_param, Some(1));
        assert_eq!(fwd.wrapper_subject_param, Some(0));
        assert_eq!(fwd.intervening_statements, 0);
        assert_eq!(fwd.contract.subject_param, Some(0));
        assert_eq!(
            fwd.contract.arms[0].fragment,
            QuantVariantFragment::Custody { param: 0 }
        );
        assert_eq!(fwd.contract.arms[1].fragment, QuantVariantFragment::None);
        assert_eq!(fwd.contract.base_contract.parameters.len(), 2);
    }

    #[test]
    fn positive_delayed_init_return_with_disjoint_logging_and_unlock() {
        // Wrapper:
        // static inline int32_t wrap_alloc(struct ctx *c, void **out) {
        //     int32_t rc = inner_alloc(c, out);
        //     log_debug("alloc", rc);
        //     mutex_unlock(c);
        //     return rc;
        // }
        let contracts = callee_map(vec![("inner_alloc", out_callee_contract(2, 1, false))]);
        let spec = InlineWrapperSpec {
            return_type: &["int32_t"],
            formals: &["c", "out"],
            body_tokens: &[
                "{",
                "int32_t",
                "rc",
                "=",
                "inner_alloc",
                "(",
                "c",
                ",",
                "out",
                ")",
                ";",
                "log_debug",
                "(",
                "\"alloc\"",
                ",",
                "rc",
                ")",
                ";",
                "mutex_unlock",
                "(",
                "c",
                ")",
                ";",
                "return",
                "rc",
                ";",
                "}",
            ],
        };

        let safe = safe_callees(&["log_debug", "mutex_unlock"]);
        let fwd = forward_static_inline_wrapper(&spec, &contracts, &safe)
            .expect("delayed wrapper with disjoint logging/unlock should forward");
        assert_eq!(fwd.wrapper_subject_param, Some(1));
        assert_eq!(fwd.intervening_statements, 2);
        assert_eq!(
            fwd.contract.arms[0].fragment,
            QuantVariantFragment::Out {
                param: 1,
                nullable: false
            }
        );
    }

    #[test]
    fn positive_separate_decl_and_assign_with_ssize_t_and_disjoint_stmt() {
        // Wrapper:
        // static inline ssize_t wrap_split(void *buf) {
        //     ssize_t rc;
        //     rc = inner_take(buf);
        //     trace_counter = trace_counter + 1;
        //     return (rc);
        // }
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(1, 0))]);
        let spec = InlineWrapperSpec {
            return_type: &["ssize_t"],
            formals: &["buf"],
            body_tokens: &[
                "ssize_t",
                "rc",
                ";",
                "rc",
                "=",
                "inner_take",
                "(",
                "buf",
                ")",
                ";",
                "trace_counter",
                "=",
                "trace_counter",
                "+",
                "1",
                ";",
                "return",
                "(",
                "rc",
                ")",
                ";",
            ],
        };

        let fwd = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect("separate decl+assign wrapper should forward");
        assert_eq!(fwd.wrapper_subject_param, Some(0));
        assert_eq!(fwd.intervening_statements, 1);
    }

    #[test]
    fn positive_signed_int_two_token_declarator_zero_intervening() {
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(1, 0))]);
        let spec = InlineWrapperSpec {
            return_type: &["signed", "int"],
            formals: &["p"],
            body_tokens: &[
                "{",
                "signed",
                "int",
                "rc",
                "=",
                "inner_take",
                "(",
                "p",
                ")",
                ";",
                "return",
                "rc",
                ";",
                "}",
            ],
        };

        let fwd = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect("signed int two-token declarator should forward");
        assert_eq!(fwd.wrapper_subject_param, Some(0));
        assert_eq!(fwd.intervening_statements, 0);
    }

    // ---------------------------------------------------------------------
    // 3. Negative static inline wrapper forwarding (fail-closed)
    // ---------------------------------------------------------------------

    #[test]
    fn negative_alias_touch_inside_wrapper_refused() {
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(2, 1))]);
        let spec = InlineWrapperSpec {
            return_type: &["int"],
            formals: &["c", "p"],
            body_tokens: &[
                "{",
                "int",
                "rc",
                "=",
                "inner_take",
                "(",
                "c",
                ",",
                "p",
                ")",
                ";",
                "log_ptr",
                "(",
                "p",
                ")",
                ";",
                "return",
                "rc",
                ";",
                "}",
            ],
        };

        let err = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&["log_ptr"]))
            .expect_err("subject alias touch inside wrapper must be refused");
        assert!(
            matches!(
                err,
                WrapperForwardError::UnsafeInterveningStatement(
                    InterveningVerdict::RefusedAliasTouch(_)
                )
            ),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_rc_mutation_inside_wrapper_refused() {
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(1, 0))]);
        let spec = InlineWrapperSpec {
            return_type: &["int"],
            formals: &["p"],
            body_tokens: &[
                "{",
                "int",
                "rc",
                "=",
                "inner_take",
                "(",
                "p",
                ")",
                ";",
                "rc",
                "=",
                "0",
                ";",
                "return",
                "rc",
                ";",
                "}",
            ],
        };

        let err = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect_err("rc mutation inside wrapper must be refused");
        assert!(
            matches!(
                err,
                WrapperForwardError::UnsafeInterveningStatement(
                    InterveningVerdict::RefusedRcMutation(_)
                )
            ),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_opaque_call_inside_wrapper_refused() {
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(1, 0))]);
        let spec = InlineWrapperSpec {
            return_type: &["int64_t"],
            formals: &["p"],
            body_tokens: &[
                "{",
                "int64_t",
                "rc",
                "=",
                "inner_take",
                "(",
                "p",
                ")",
                ";",
                "opaque_hook",
                "(",
                ")",
                ";",
                "return",
                "rc",
                ";",
                "}",
            ],
        };

        let err = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&["log_debug"]))
            .expect_err("opaque call inside wrapper must be refused");
        assert!(
            matches!(
                err,
                WrapperForwardError::UnsafeInterveningStatement(
                    InterveningVerdict::RefusedOpaqueCall(_)
                )
            ),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_early_exit_inside_wrapper_refused() {
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(1, 0))]);
        let spec = InlineWrapperSpec {
            return_type: &["int"],
            formals: &["p"],
            body_tokens: &[
                "{",
                "int",
                "rc",
                "=",
                "inner_take",
                "(",
                "p",
                ")",
                ";",
                "goto",
                "cleanup",
                ";",
                "return",
                "rc",
                ";",
                "}",
            ],
        };

        let err = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect_err("early exit inside wrapper must be refused");
        assert!(
            matches!(
                err,
                WrapperForwardError::UnsafeInterveningStatement(
                    InterveningVerdict::RefusedEarlyExit(_)
                )
            ),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_unsigned_wrapper_return_type_refused() {
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(1, 0))]);
        let spec = InlineWrapperSpec {
            return_type: &["unsigned", "int"],
            formals: &["p"],
            body_tokens: &["{", "return", "inner_take", "(", "p", ")", ";", "}"],
        };

        let err = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect_err("unsigned return type must be refused");
        assert!(
            matches!(err, WrapperForwardError::UnsupportedReturnType(_)),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_unsigned_local_rc_declarator_refused() {
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(1, 0))]);
        let spec = InlineWrapperSpec {
            return_type: &["int"],
            formals: &["p"],
            body_tokens: &[
                "{",
                "size_t",
                "rc",
                "=",
                "inner_take",
                "(",
                "p",
                ")",
                ";",
                "return",
                "rc",
                ";",
                "}",
            ],
        };

        let err = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect_err("size_t local rc declarator must be refused");
        assert!(
            matches!(err, WrapperForwardError::UnsupportedReturnType(_)),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_subject_not_direct_formal_refused() {
        let contracts = callee_map(vec![("inner_take", custody_callee_contract(1, 0))]);
        let spec = InlineWrapperSpec {
            return_type: &["int"],
            formals: &["ctx"],
            body_tokens: &["{", "return", "inner_take", "(", "&", "ctx", ")", ";", "}"],
        };

        let err = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect_err("non-direct subject actual must be refused");
        assert!(
            matches!(err, WrapperForwardError::SubjectNotDirectFormal(_)),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_non_subject_non_borrowed_position_refused() {
        let mut contract = custody_callee_contract(2, 1);
        contract.base_contract.parameters[0] = ResourceParameterMode::Consumed { nullable: false };
        let contracts = callee_map(vec![("inner_take", contract)]);
        let spec = InlineWrapperSpec {
            return_type: &["int"],
            formals: &["owner", "p"],
            body_tokens: &[
                "{",
                "return",
                "inner_take",
                "(",
                "owner",
                ",",
                "p",
                ")",
                ";",
                "}",
            ],
        };

        let err = forward_static_inline_wrapper(&spec, &contracts, &safe_callees(&[]))
            .expect_err("non-borrowed non-subject parameter must be refused");
        assert!(
            matches!(err, WrapperForwardError::NonBorrowedNonSubjectParameter(_)),
            "unexpected error: {err:?}"
        );
    }

    // ---------------------------------------------------------------------
    // 4. Delayed `switch (rc)` lowering helper (`plan_delayed_switch`)
    // ---------------------------------------------------------------------

    #[test]
    fn positive_plan_delayed_switch_unpacks_cases_and_default_after_disjoint_stmts() {
        let pkg = trichotomy_sealed_package();
        let stmts: &[&[&str]] = &[
            &["log_debug", "(", "\"before switch\"", ",", "rc", ")"],
            &["mutex_unlock", "(", "lock", ")"],
        ];
        let safe = safe_callees(&["log_debug", "mutex_unlock"]);

        let plan = plan_delayed_switch(&pkg, stmts, &safe, &["rc"], &[0, 1], true)
            .expect("disjoint intervening stmts + complete switch should unpack");
        assert_eq!(
            plan.case_fragment(0),
            Some(DelayedFragment::Out { nullable: false })
        );
        assert_eq!(plan.case_fragment(1), Some(DelayedFragment::Written));
        assert_eq!(plan.default_fragment(), Some(DelayedFragment::None));
    }

    #[test]
    fn negative_plan_delayed_switch_refuses_missing_default() {
        let pkg = trichotomy_sealed_package();
        let err = plan_delayed_switch(&pkg, &[], &safe_callees(&[]), &["rc"], &[0, 1], false)
            .expect_err("missing default with uncovered arms must be refused");
        assert!(
            matches!(err, DelayedSwitchError::UnpackFailed(_)),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_plan_delayed_switch_refuses_duplicate_cases() {
        let pkg = trichotomy_sealed_package();
        let err = plan_delayed_switch(&pkg, &[], &safe_callees(&[]), &["rc"], &[0, 0, 1], true)
            .expect_err("duplicate switch case must be refused");
        assert!(
            matches!(err, DelayedSwitchError::UnpackFailed(_)),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_plan_delayed_switch_refuses_ambiguous_default() {
        let pkg = trichotomy_sealed_package();
        // Only `case 0:` is explicit; `default:` covers both `Eq(1) -> Written`
        // and `Lt(0) / Gt(1) -> None`, which disagree.
        let err = plan_delayed_switch(&pkg, &[], &safe_callees(&[]), &["rc"], &[0], true)
            .expect_err("ambiguous default arm must be refused");
        assert!(
            matches!(err, DelayedSwitchError::UnpackFailed(_)),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_plan_delayed_switch_refuses_unsafe_intervening_statement() {
        let pkg = trichotomy_sealed_package();
        let stmts: &[&[&str]] = &[&["touch_out", "(", "out", ")"]];
        let err = plan_delayed_switch(
            &pkg,
            stmts,
            &safe_callees(&["touch_out"]),
            &["rc"],
            &[0, 1],
            true,
        )
        .expect_err("alias touch before switch must be refused");
        assert!(
            matches!(
                err,
                DelayedSwitchError::UnsafeIntervening(InterveningVerdict::RefusedAliasTouch(_))
            ),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn negative_plan_delayed_switch_refuses_wrong_scrutinee() {
        let pkg = trichotomy_sealed_package();
        let err = plan_delayed_switch(&pkg, &[], &safe_callees(&[]), &["other_rc"], &[0, 1], true)
            .expect_err("non-rc scrutinee must be refused");
        assert!(
            matches!(err, DelayedSwitchError::InvalidScrutinee(_)),
            "unexpected error: {err:?}"
        );
    }
}
