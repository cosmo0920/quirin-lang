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

//! Card **W43-INDEX-TRAVERSAL**: the syntactic half of index and pointer
//! traversal.
//!
//! Code that walks a buffer or a string does so by index (`s[i]`, `i++`) or by
//! pointer increment (`p++`, `p += k`, `*p++ = c`). The typed scalar-access
//! rule of card W43-INDIRECT-ACCESS-GENERAL already reads one access; this
//! module recognises the statements that **move** the pointer or the index,
//! so the flow analysis can follow them. Every function here is a pure
//! recogniser over the analyzer's own token texts and the declaration facts
//! of [`crate::typed_field_access`]; none of them admits anything by itself.
//! What a recognised statement does to the abstract state is decided in
//! [`crate::legacy_c`], where it is checked flow-sensitively.
//!
//! The recognisers are deliberately narrow:
//!
//! * a **pointer step** is `P++`, `++P`, `P--`, `--P`, `P += E`, `P -= E`,
//!   `P = Q + E` or `P = Q - E` (the last two also as a declaration
//!   `T * P = Q ± E`), where `P` is a declared `SCALAR *` or `struct T *`
//!   name, `Q` any declared single-level pointer object and `E` a scalar value
//!   with no memory access;
//! * a **stepped access** is one typed scalar access statement in which
//!   `* P ++`/`* P --` (also `* ( P ++ )`) or an index `[ X ++ ]`/`[ ++ X ]`
//!   (and the decrements) appears, with the stepped name nowhere else in the
//!   statement: the access is admitted over the old value and the step or the
//!   index's forgotten fact follows it, which is the order C sequences them
//!   in (C11 6.5.2.4p2: the value computation precedes the side effect, and
//!   the statement's end is a sequence point).
//!
//! Nothing here decides bounds. An offset is a scalar the rule does not
//! evaluate; the only fact kept about it is whether it is a positive integer
//! literal, which is what lets a stepped pointer be told apart from its base.

pub(crate) use crate::legacy_c::StepOffset;
use crate::typed_field_access::{
    FunctionTypes, PointerKind, TypedAccessModel, TypedScalarPlan, is_name,
    is_scalar_value_expression, is_scalar_value_expression_tokens,
    is_step_scalar_value_expression_tokens, typed_scalar_condition, typed_scalar_statement,
    typed_scalar_value_tokens,
};

/// One recognised pointer step: `destination = source ± offset`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PointerStepPlan {
    pub(crate) destination: String,
    pub(crate) source: String,
    pub(crate) offset: StepOffset,
}

/// Card **W43-INDEX-TRAVERSAL-STEP-COMPUTED**: what kind of offset a computed
/// pointer step (`p += E`, `p -= E`, `p = q ± E`, `end = &buf[E]`) carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ComputedOffsetKind<'a> {
    /// A plain scalar value expression with no memory access or call (used for
    /// address-of-subscript formation `end = &buf[len]`, since `p += len` and
    /// `p = q ± len` are already recognised by [`pointer_step`]).
    PlainScalar,
    /// A typed scalar access expression (`hdr->len`, `arr[i]`, `*n`,
    /// `hdr->len + 1`). Its full dereference/read obligations are emitted
    /// before the pointer step.
    TypedScalarAccess(TypedScalarPlan),
    /// A direct call expression (`strlen(s)`, `measure(ctx)`, optionally with
    /// a plain scalar additive tail like `strlen(s) + 1`). The caller verifies
    /// that the callee has a strictly custody-free `ResourceReturnMode::None`
    /// contract with all-`Borrowed` parameters and emits its `ContractCall`
    /// before the pointer step.
    DirectCall {
        callee: &'a str,
        call_start: usize,
        call_end: usize,
    },
}

/// Card **W43-INDEX-TRAVERSAL-STEP-COMPUTED**: one recognised pointer step
/// carrying a computed offset or address-of-subscript formation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ComputedPointerStepPlan<'a> {
    pub(crate) destination: String,
    pub(crate) source: String,
    pub(crate) offset: StepOffset,
    pub(crate) offset_kind: ComputedOffsetKind<'a>,
}

/// One side effect a stepped access performs after its access.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TraversalEffect {
    /// `* P ++`: the pointer moves after the access through its old value.
    Step(PointerStepPlan),
    /// `[ X ++ ]`: the declared scalar index's old fact is forgotten.
    Forget(String),
}

/// Card **W43-INDEX-TRAVERSAL-CONDITION-WRITE**: one recognised call-free
/// controlling expression (or condition leaf) that writes a scalar or steps a
/// scalar pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConditionWritePlan {
    /// Typed scalar read obligations evaluated BEFORE the write/step effects.
    /// `None` when the expression performs no memory access (e.g. `while (n--)`).
    pub(crate) read: Option<TypedScalarPlan>,
    /// Sequenced effects executed AFTER the read obligations and BEFORE the
    /// branch decision.
    pub(crate) effects: Vec<TraversalEffect>,
    /// For local scalar assignment (`(c = *p) == ':'`), the destination scalar
    /// variable name (the caller verifies it is a local, not a formal or
    /// descriptor).
    pub(crate) assigned_local: Option<String>,
}

/// Card **W43-INDEX-TRAVERSAL-CONDITION-ADDRESS**: one recognised read-only
/// pointer-equality/inequality comparison against the address of an
/// addressable non-union struct member (`p != &base->field`,
/// `p == &base->field`, `&base->field != p`, `p != &obj.field`,
/// `p != &a->b->head`, optionally parenthesized).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConditionAddressPlan {
    /// The declared pointer operand `p`.
    pub(crate) pointer: String,
    /// The root record pointer or record object name (`base` or `obj`).
    pub(crate) root: String,
    /// Dereferenced root base (present iff the root is dereferenced via `->`).
    pub(crate) bases: Vec<String>,
    /// Multi-hop member chain obligations (empty for single-hop `base->field`
    /// and `obj.field`).
    pub(crate) chains: Vec<crate::indirect_chain_access::AccessChain>,
}

/// Strip parentheses that enclose the whole run.
fn strip_enclosing<'a, 'b>(mut texts: &'b [&'a str]) -> &'b [&'a str] {
    while texts.len() >= 2 && texts[0] == "(" && closes_at(texts, 0) == Some(texts.len() - 1) {
        texts = &texts[1..texts.len() - 1];
    }
    texts
}

fn closes_at(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "(" => depth += 1,
            ")" => {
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

/// A positive decimal integer literal, with an optional integer suffix:
/// `1`, `2u`, `16UL`. `0`, `00`, octal-looking and hexadecimal spellings are
/// not claimed.
fn is_positive_literal(texts: &[&str]) -> bool {
    let [literal] = strip_enclosing(texts) else {
        return false;
    };
    let digits = literal.trim_end_matches(['u', 'U', 'l', 'L']);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && !digits.starts_with('0')
}

/// A name the rule may step in place: `SCALAR *` or `struct T *`.
fn steppable(name: &str, types: &FunctionTypes) -> bool {
    matches!(
        types.pointer_kind(name),
        Some(PointerKind::Scalar | PointerKind::Record)
    )
}

/// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: a name steppable in place via
/// per-variable [`FunctionTypes::step_pointer_kind`] (`SCALAR *` or
/// `struct T *`, including `const`-/`restrict`-qualified and typedef'd
/// pointers, excluding `void *`, multi-star, `volatile`/`_Atomic`, arrays, and
/// unreadable/conflicting declarations).
fn steppable_untyped(name: &str, types: &FunctionTypes) -> bool {
    matches!(
        types.step_pointer_kind(name),
        Some(PointerKind::Scalar | PointerKind::Record)
    )
}

/// The one name a `++`/`--` applies to, and whether it increments, checking
/// [`crate::legacy_c::Token::is_step_pair`] so separated `+ +` / `- -` are
/// never misread as a step.
fn unary_step_tokens(tokens: &[crate::legacy_c::Token]) -> Option<(&str, bool)> {
    let stripped = crate::legacy_c::Token::strip_parentheses(tokens);
    let (operand, increment) =
        if stripped.len() >= 3 && crate::legacy_c::Token::is_step_pair(&stripped[..2]) {
            (&stripped[2..], stripped[0].text == "+")
        } else if stripped.len() >= 3
            && crate::legacy_c::Token::is_step_pair(&stripped[stripped.len() - 2..])
        {
            (
                &stripped[..stripped.len() - 2],
                stripped[stripped.len() - 1].text == "+",
            )
        } else {
            return None;
        };
    match crate::legacy_c::Token::strip_parentheses(operand) {
        [name] if is_name(name.text.as_str()) => Some((name.text.as_str(), increment)),
        _ => None,
    }
}

/// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: recognise one complete scalar
/// counter step (`i++`, `++i`, `i--`, `--i`, `i += E`, `i -= E`) where the
/// stepped variable is cleanly declared as a non-`volatile`, non-`_Atomic`
/// scalar (`__SIZE_TYPE__`, typedef'd scalar, defining `enum` typedef, or
/// arithmetic/`enum`), even when an unrelated sibling declaration made
/// [`FunctionTypes::is_readable`] false.
///
/// The caller enforces descriptor and protected-formal exclusion before
/// lowering to `LegacyInstruction::ForgetScalar`.
pub(crate) fn counter_step(
    tokens: &[crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<String> {
    if tokens.is_empty() {
        return None;
    }
    let texts: Vec<&str> = tokens.iter().map(|t| t.text.as_str()).collect();
    if texts
        .iter()
        .any(|text| matches!(*text, "{" | "}" | ";" | "," | "[" | "]" | "&"))
    {
        return None;
    }
    if let Some((name, _)) = unary_step_tokens(tokens) {
        return types.step_is_scalar(name).then(|| name.to_owned());
    }
    // `i += E` and `i -= E`.
    if let [name, "+" | "-", "=", amount @ ..] = texts.as_slice()
        && is_name(name)
        && !amount.is_empty()
        && amount.first() != Some(&"=")
        && types.step_is_scalar(name)
        && is_step_scalar_value_expression_tokens(&tokens[3..], model, types)
    {
        return Some((*name).to_owned());
    }
    None
}

/// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: recognise one complete pointer
/// step (`P++`, `++P`, `P--`, `--P`, `P += E`, `P -= E`, `P = Q ± E`, or
/// `T * [const|restrict]* P = Q ± E`) using per-variable
/// [`FunctionTypes::step_pointer_kind`], even when an unrelated sibling
/// declaration made [`FunctionTypes::is_readable`] false.
///
/// Strictly refuses `void *`, multi-star pointers (`char **`), `volatile` /
/// `_Atomic` pointers, arrays stepped in place, and unreadable/conflicting
/// declarations.
pub(crate) fn pointer_step_untyped(
    tokens: &[crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<PointerStepPlan> {
    if tokens.is_empty() {
        return None;
    }
    let texts: Vec<&str> = tokens.iter().map(|t| t.text.as_str()).collect();
    if texts
        .iter()
        .any(|text| matches!(*text, "{" | "}" | ";" | "," | "[" | "]" | "&"))
    {
        return None;
    }
    if let Some((name, increment)) = unary_step_tokens(tokens) {
        return steppable_untyped(name, types).then(|| PointerStepPlan {
            destination: name.to_owned(),
            source: name.to_owned(),
            offset: if increment {
                StepOffset::Forward
            } else {
                StepOffset::Unknown
            },
        });
    }
    // `P += E` and `P -= E`.
    if let [name, operator @ ("+" | "-"), "=", amount @ ..] = texts.as_slice()
        && is_name(name)
        && !amount.is_empty()
        && amount.first() != Some(&"=")
    {
        if !steppable_untyped(name, types)
            || !is_step_scalar_value_expression_tokens(&tokens[3..], model, types)
        {
            return None;
        }
        return Some(PointerStepPlan {
            destination: (*name).to_owned(),
            source: (*name).to_owned(),
            offset: if *operator == "+" && is_positive_literal(amount) {
                StepOffset::Forward
            } else {
                StepOffset::Unknown
            },
        });
    }
    // `P = Q + E`, `P = Q - E`, and `T * [const|restrict]* P = Q ± E`.
    let equal = texts.iter().position(|text| *text == "=")?;
    let (left, right) = (&texts[..equal], &texts[equal + 1..]);
    let (&destination, specifiers) = left.split_last()?;
    if !is_name(destination)
        || !steppable_untyped(destination, types)
        || right.first() == Some(&"=")
        || matches!(left.last(), Some(&("+" | "-" | "=" | "!" | "<" | ">")))
    {
        return None;
    }
    if !specifiers.is_empty() {
        let star_pos = specifiers.iter().position(|text| *text == "*")?;
        if specifiers[star_pos + 1..].contains(&"*")
            || !specifiers[..star_pos]
                .iter()
                .all(|text| crate::legacy_c::is_identifier(text))
            || !specifiers[star_pos + 1..]
                .iter()
                .all(|text| matches!(*text, "const" | "restrict" | "__restrict" | "__restrict__"))
            || specifiers
                .iter()
                .any(|text| matches!(*text, "volatile" | "_Atomic"))
        {
            return None;
        }
    }
    let [source, operator @ ("+" | "-"), amount @ ..] = right else {
        return None;
    };
    if !is_name(source)
        || types.step_pointer_kind(source).is_none()
        || amount.is_empty()
        || !is_step_scalar_value_expression_tokens(&tokens[equal + 3..], model, types)
    {
        return None;
    }
    Some(PointerStepPlan {
        destination: destination.to_owned(),
        source: (*source).to_owned(),
        offset: if *operator == "+" && is_positive_literal(amount) {
            StepOffset::Forward
        } else {
            StepOffset::Unknown
        },
    })
}

/// The one name a `++`/`--` applies to, and whether it increments.
fn unary_step<'a>(texts: &[&'a str]) -> Option<(&'a str, bool)> {
    let texts = strip_enclosing(texts);
    let (operand, increment) = match texts {
        ["+", "+", rest @ ..] => (rest, true),
        ["-", "-", rest @ ..] => (rest, false),
        [rest @ .., "+", "+"] => (rest, true),
        [rest @ .., "-", "-"] => (rest, false),
        _ => return None,
    };
    match strip_enclosing(operand) {
        [name] if is_name(name) => Some((name, increment)),
        _ => None,
    }
}

/// Card **W43-INDEX-TRAVERSAL**: recognise one complete statement (or `for`
/// clause) that moves a pointer. See the module documentation for the forms.
pub(crate) fn pointer_step(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<PointerStepPlan> {
    if !types.is_readable()
        || texts
            .iter()
            .any(|text| matches!(*text, "{" | "}" | ";" | "," | "[" | "]" | "&"))
    {
        return None;
    }
    if let Some((name, increment)) = unary_step(texts) {
        return steppable(name, types).then(|| PointerStepPlan {
            destination: name.to_owned(),
            source: name.to_owned(),
            offset: if increment {
                StepOffset::Forward
            } else {
                StepOffset::Unknown
            },
        });
    }
    // `P += E` and `P -= E`, tokenized one character at a time.
    if let [name, operator @ ("+" | "-"), "=", amount @ ..] = texts
        && is_name(name)
        && amount.first() != Some(&"=")
    {
        if !steppable(name, types) || !is_scalar_value_expression(amount, model, types) {
            return None;
        }
        return Some(PointerStepPlan {
            destination: (*name).to_owned(),
            source: (*name).to_owned(),
            offset: if *operator == "+" && is_positive_literal(amount) {
                StepOffset::Forward
            } else {
                StepOffset::Unknown
            },
        });
    }
    // `P = Q + E`, `P = Q - E`, and the declaration `T * P = Q ± E`.
    let equal = texts.iter().position(|text| *text == "=")?;
    let (left, right) = (&texts[..equal], &texts[equal + 1..]);
    let (&destination, specifiers) = left.split_last()?;
    if !is_name(destination)
        || !steppable(destination, types)
        || right.first() == Some(&"=")
        || matches!(left.last(), Some(&("+" | "-" | "=" | "!" | "<" | ">")))
    {
        return None;
    }
    if !specifiers.is_empty()
        && (specifiers.iter().filter(|text| **text == "*").count() != 1
            || specifiers.last() != Some(&"*")
            || !specifiers
                .iter()
                .all(|text| *text == "*" || crate::legacy_c::is_identifier(text)))
    {
        return None;
    }
    let [source, operator @ ("+" | "-"), amount @ ..] = right else {
        return None;
    };
    if !is_name(source)
        || types.pointer_kind(source).is_none()
        || !is_scalar_value_expression(amount, model, types)
    {
        return None;
    }
    Some(PointerStepPlan {
        destination: destination.to_owned(),
        source: (*source).to_owned(),
        offset: if *operator == "+" && is_positive_literal(amount) {
            StepOffset::Forward
        } else {
            StepOffset::Unknown
        },
    })
}

fn closes_bracket_at(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "[" => depth += 1,
            "]" => {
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

fn strip_enclosing_range(texts: &[&str], mut start: usize, mut end: usize) -> (usize, usize) {
    while end >= start + 2 && texts[start] == "(" && closes_at(texts, start) == Some(end - 1) {
        start += 1;
        end -= 1;
    }
    (start, end)
}

fn has_top_level_comma(texts: &[&str]) -> bool {
    let mut depth = 0usize;
    for text in texts {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "," if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

fn top_level_assignment(texts: &[&str]) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "=" if depth == 0 => {
                let next = texts.get(index + 1).copied();
                let prev = index.checked_sub(1).map(|i| texts[i]);
                if next == Some("=")
                    || matches!(
                        prev,
                        Some("+" | "-" | "=" | "!" | "<" | ">" | "*" | "/" | "%" | "&" | "|" | "^")
                    )
                {
                    return None;
                }
                return Some(index);
            }
            _ => {}
        }
    }
    None
}

/// Card **W43-INDEX-TRAVERSAL-STEP-COMPUTED**: recognise a pointer step
/// (`p += E`, `p -= E`, `p = q + E`, `p = q - E`, `T *p = q ± E`, or
/// address-of-subscript formation `end = &buf[E]` / `T *end = &buf[E]`) whose
/// offset `E` is:
/// - a plain scalar value (for `&buf[E]`),
/// - a typed scalar access (`hdr->len`, `arr[i]`, `*n`), or
/// - a direct call (`strlen(s)`, `measure(ctx)`, optionally with `± scalar`).
///
/// Pure syntactic + type recogniser: contract/custody verification for
/// `DirectCall` and flow-sensitive obligation checking happen in the parser
/// and transfer function.
pub(crate) fn computed_pointer_step<'a>(
    tokens: &'a [crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<ComputedPointerStepPlan<'a>> {
    if !types.is_readable() || tokens.is_empty() {
        return None;
    }
    let texts = tokens
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    if texts.iter().any(|text| matches!(*text, "{" | "}" | ";")) || has_top_level_comma(&texts) {
        return None;
    }

    let (destination, source, is_add, is_addr_subscript, offset_start, offset_end) =
        // `P += E` and `P -= E`.
        if let [name, operator @ ("+" | "-"), "=", ..] = texts.as_slice()
            && tokens.len() > 3
            && texts[3] != "="
            && is_name(name)
            && steppable(name, types)
        {
            (*name, *name, *operator == "+", false, 3usize, tokens.len())
        } else {
            // `P = Q ± E`, `T * P = Q ± E`, `P = &Q[E]`, `T * P = &Q[E]`.
            let equal = top_level_assignment(&texts)?;
            let left = &texts[..equal];
            let (&destination, specifiers) = left.split_last()?;
            if !is_name(destination) || !steppable(destination, types) {
                return None;
            }
            if !specifiers.is_empty()
                && (specifiers.iter().filter(|text| **text == "*").count() != 1
                    || specifiers.last() != Some(&"*")
                    || !specifiers
                        .iter()
                        .all(|text| *text == "*" || crate::legacy_c::is_identifier(text)))
            {
                return None;
            }
            let (right_start, right_end) = strip_enclosing_range(&texts, equal + 1, tokens.len());
            if right_start >= right_end {
                return None;
            }
            if texts[right_start] == "&" {
                // Address-of-subscript formation `&Q[E]` or `&(Q[E])` (C11 6.5.3.2p3).
                let (inner_start, inner_end) =
                    strip_enclosing_range(&texts, right_start + 1, right_end);
                if inner_end < inner_start + 4 {
                    return None;
                }
                let source = texts[inner_start];
                if !is_name(source)
                    || types.pointer_kind(source).is_none()
                    || texts[inner_start + 1] != "["
                    || closes_bracket_at(&texts, inner_start + 1) != Some(inner_end - 1)
                {
                    return None;
                }
                (
                    destination,
                    source,
                    true,
                    true,
                    inner_start + 2,
                    inner_end - 1,
                )
            } else {
                // Binary pointer arithmetic `Q + E` or `Q - E`.
                if right_end < right_start + 3 {
                    return None;
                }
                let source = texts[right_start];
                let operator = texts[right_start + 1];
                if !is_name(source)
                    || types.pointer_kind(source).is_none()
                    || !matches!(operator, "+" | "-")
                {
                    return None;
                }
                (
                    destination,
                    source,
                    operator == "+",
                    false,
                    right_start + 2,
                    right_end,
                )
            }
        };

    let (off_start, off_end) = strip_enclosing_range(&texts, offset_start, offset_end);
    if off_start >= off_end {
        return None;
    }
    let off_tokens = &tokens[off_start..off_end];
    let off_texts = &texts[off_start..off_end];

    // 1. Plain scalar offset (for `&buf[len]` / `&buf[4]`).
    if is_addr_subscript && is_scalar_value_expression_tokens(off_tokens, model, types) {
        let forward = is_add && is_positive_literal(off_texts);
        return Some(ComputedPointerStepPlan {
            destination: destination.to_owned(),
            source: source.to_owned(),
            offset: if forward {
                StepOffset::Forward
            } else {
                StepOffset::Unknown
            },
            offset_kind: ComputedOffsetKind::PlainScalar,
        });
    }

    // 2. Typed scalar access offset (`hdr->len`, `arr[i]`, `*n`, `hdr->len + 1`).
    if let Some(plan) = typed_scalar_value_tokens(off_tokens, model, types) {
        return Some(ComputedPointerStepPlan {
            destination: destination.to_owned(),
            source: source.to_owned(),
            offset: StepOffset::Unknown,
            offset_kind: ComputedOffsetKind::TypedScalarAccess(plan),
        });
    }

    // 3. Direct call offset (`strlen(s)`, `measure(ctx)`, or `strlen(s) ± scalar`).
    if off_texts.len() >= 3 && is_name(off_texts[0]) && off_texts[1] == "(" {
        let close = closes_at(&texts, off_start + 1)?;
        let trailing_ok = close + 1 == off_end
            || (close + 2 < off_end
                && matches!(texts[close + 1], "+" | "-")
                && is_scalar_value_expression_tokens(&tokens[close + 2..off_end], model, types));
        if trailing_ok {
            return Some(ComputedPointerStepPlan {
                destination: destination.to_owned(),
                source: source.to_owned(),
                offset: StepOffset::Unknown,
                offset_kind: ComputedOffsetKind::DirectCall {
                    callee: off_texts[0],
                    call_start: off_start,
                    call_end: close + 1,
                },
            });
        }
    }

    None
}

/// Card **W43-INDEX-TRAVERSAL**: recognise one typed scalar access statement
/// that also steps a pointer it dereferences or an index it subscripts with,
/// and split it into the access over the old values and the effects that
/// follow. See the module documentation.
#[cfg(any(test, feature = "indirect-census"))]
pub(crate) fn stepped_access(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<(TypedScalarPlan, Vec<TraversalEffect>)> {
    stepped_access_inner(texts, None, model, types)
}

/// Card **TOKENIZER-STEP-ADJACENCY-OTHER-READERS**: [`stepped_access`] over
/// the tokens themselves, so a separated `- -` or `+ +` (e.g. `*p++ = a - -1`)
/// is never misread as a step.
pub(crate) fn stepped_access_tokens(
    tokens: &[crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<(TypedScalarPlan, Vec<TraversalEffect>)> {
    let texts = tokens
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    stepped_access_inner(&texts, Some(tokens), model, types)
}

fn stepped_access_inner(
    texts: &[&str],
    tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<(TypedScalarPlan, Vec<TraversalEffect>)> {
    if !types.is_readable() {
        return None;
    }
    let is_step_at = |at: usize| -> bool {
        if let Some(tokens) = tokens {
            tokens
                .get(at..at + 2)
                .is_some_and(crate::legacy_c::Token::is_step_pair)
        } else {
            matches!(texts.get(at..at + 2), Some(["+", "+"] | ["-", "-"]))
        }
    };
    let mut rewritten: Vec<&str> = Vec::with_capacity(texts.len());
    let mut rewritten_tokens: Option<Vec<crate::legacy_c::Token>> =
        tokens.map(|t| Vec::with_capacity(t.len()));
    let mut effects = Vec::new();
    let mut stepped: Vec<&str> = Vec::new();
    let mut index = 0usize;
    while index < texts.len() {
        let rest = &texts[index..];
        // `* P ++`, `* P --`, `* ( P ++ )`, `* ( P -- )`.
        let deref = match rest {
            ["*", name, "+", "+", ..] if is_step_at(index + 2) => Some((*name, true, 4, 1)),
            ["*", name, "-", "-", ..] if is_step_at(index + 2) => Some((*name, false, 4, 1)),
            ["*", "(", name, "+", "+", ")", ..] if is_step_at(index + 3) => {
                Some((*name, true, 6, 2))
            }
            ["*", "(", name, "-", "-", ")", ..] if is_step_at(index + 3) => {
                Some((*name, false, 6, 2))
            }
            _ => None,
        };
        if let Some((name, increment, width, name_offset)) = deref {
            if !is_name(name) || types.pointer_kind(name) != Some(PointerKind::Scalar) {
                return None;
            }
            rewritten.extend(["*", name]);
            if let (Some(out), Some(toks)) = (&mut rewritten_tokens, tokens) {
                out.push(toks[index].clone());
                out.push(toks[index + name_offset].clone());
            }
            effects.push(TraversalEffect::Step(PointerStepPlan {
                destination: name.to_owned(),
                source: name.to_owned(),
                offset: if increment {
                    StepOffset::Forward
                } else {
                    StepOffset::Unknown
                },
            }));
            stepped.push(name);
            index += width;
            continue;
        }
        // `[ X ++ ]`, `[ X -- ]`, `[ ++ X ]`, `[ -- X ]`.
        let subscript = match rest {
            ["[", name, "+", "+", "]", ..] | ["[", name, "-", "-", "]", ..]
                if is_step_at(index + 2) =>
            {
                Some((*name, 1))
            }
            ["[", "+", "+", name, "]", ..] | ["[", "-", "-", name, "]", ..]
                if is_step_at(index + 1) =>
            {
                Some((*name, 3))
            }
            _ => None,
        };
        if let Some((name, name_offset)) = subscript {
            if !is_name(name) || !types.declared_is_scalar(name) {
                return None;
            }
            rewritten.extend(["[", name, "]"]);
            if let (Some(out), Some(toks)) = (&mut rewritten_tokens, tokens) {
                out.push(toks[index].clone());
                out.push(toks[index + name_offset].clone());
                out.push(toks[index + 4].clone());
            }
            effects.push(TraversalEffect::Forget(name.to_owned()));
            stepped.push(name);
            index += 5;
            continue;
        }
        rewritten.push(texts[index]);
        if let (Some(out), Some(toks)) = (&mut rewritten_tokens, tokens) {
            out.push(toks[index].clone());
        }
        index += 1;
    }
    let rewritten_has_step = rewritten_tokens.as_deref().map_or_else(
        || {
            rewritten
                .windows(2)
                .any(|pair| matches!(pair, ["+", "+"] | ["-", "-"]))
        },
        crate::legacy_c::Token::contains_step,
    );
    if effects.is_empty() || rewritten_has_step {
        return None;
    }
    // A stepped name read or written anywhere else in the statement is an
    // unsequenced access to it (C11 6.5p2), and two steps of one name are
    // two unsequenced side effects: both are refused rather than ordered.
    for name in &stepped {
        if rewritten.iter().filter(|text| *text == name).count() != 1 {
            return None;
        }
    }
    let plan = if let Some(out) = rewritten_tokens.as_deref() {
        crate::typed_field_access::typed_scalar_statement_tokens(out, model, types)?
    } else {
        typed_scalar_statement(&rewritten, model, types)?
    };
    if plan
        .destination
        .as_deref()
        .is_some_and(|destination| stepped.contains(&destination))
    {
        return None;
    }
    Some((plan, effects))
}

fn is_plain_assignment_at(texts: &[&str], index: usize) -> bool {
    if texts.get(index) != Some(&"=") || texts.get(index + 1) == Some(&"=") {
        return false;
    }
    let prev = index.checked_sub(1).map(|i| texts[i]);
    !matches!(
        prev,
        Some("=" | "!" | "<" | ">" | "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^")
    )
}

fn has_compound_assignment(texts: &[&str]) -> bool {
    texts.iter().enumerate().any(|(i, text)| {
        *text == "="
            && texts.get(i + 1) != Some(&"=")
            && i.checked_sub(1).is_some_and(|p| {
                matches!(texts[p], "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^")
                    || (matches!(texts[p], "<" | ">")
                        && p.checked_sub(1).map(|q| texts[q]) == Some(texts[p]))
            })
    })
}

fn split_top_level_comparison(texts: &[&str]) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut found: Option<(usize, usize)> = None;
    let mut i = 0usize;
    while i < texts.len() {
        match texts[i] {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "=" | "!" if depth == 0 && texts.get(i + 1) == Some(&"=") => {
                if found.is_some() {
                    return None;
                }
                found = Some((i, i + 2));
                i += 2;
                continue;
            }
            "<" | ">" if depth == 0 => {
                if texts.get(i + 1) == Some(&texts[i]) {
                    // Shift operator `<<` / `>>`, not a comparison.
                    i += 2;
                    continue;
                }
                if found.is_some() {
                    return None;
                }
                let end = if texts.get(i + 1) == Some(&"=") {
                    i + 2
                } else {
                    i + 1
                };
                found = Some((i, end));
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    found
}

/// Rewrite stepped pointer dereferences (`*p++`, `*p--`, `*(p++)`, `*(p--)`),
/// stepped subscripts (`[i++]`, `[i--]`, `[++i]`, `[--i]`), and bare declared
/// scalar steps (`n++`, `n--`, `++n`, `--n`) into their pre-step read forms,
/// collecting the corresponding [`TraversalEffect`]s and stepped variable
/// names. Uses [`crate::legacy_c::Token::is_step_pair`] so separated `- -` /
/// `+ +` is never misread as a step.
fn rewrite_condition_steps<'a>(
    tokens: &'a [crate::legacy_c::Token],
    types: &FunctionTypes,
) -> Option<(
    Vec<crate::legacy_c::Token>,
    Vec<TraversalEffect>,
    Vec<&'a str>,
)> {
    let texts: Vec<&str> = tokens.iter().map(|t| t.text.as_str()).collect();
    let is_step_at = |at: usize| -> bool {
        tokens
            .get(at..at + 2)
            .is_some_and(crate::legacy_c::Token::is_step_pair)
    };
    let mut rewritten = Vec::with_capacity(tokens.len());
    let mut effects = Vec::new();
    let mut stepped = Vec::new();
    let mut index = 0usize;
    while index < texts.len() {
        let rest = &texts[index..];
        // `* P ++`, `* P --`, `* ( P ++ )`, `* ( P -- )`.
        let deref = match rest {
            ["*", name, "+", "+", ..] if is_step_at(index + 2) => Some((*name, true, 4, 1)),
            ["*", name, "-", "-", ..] if is_step_at(index + 2) => Some((*name, false, 4, 1)),
            ["*", "(", name, "+", "+", ")", ..] if is_step_at(index + 3) => {
                Some((*name, true, 6, 2))
            }
            ["*", "(", name, "-", "-", ")", ..] if is_step_at(index + 3) => {
                Some((*name, false, 6, 2))
            }
            _ => None,
        };
        if let Some((name, increment, width, name_offset)) = deref {
            if !is_name(name) || types.pointer_kind(name) != Some(PointerKind::Scalar) {
                return None;
            }
            rewritten.push(tokens[index].clone());
            rewritten.push(tokens[index + name_offset].clone());
            effects.push(TraversalEffect::Step(PointerStepPlan {
                destination: name.to_owned(),
                source: name.to_owned(),
                offset: if increment {
                    StepOffset::Forward
                } else {
                    StepOffset::Unknown
                },
            }));
            stepped.push(name);
            index += width;
            continue;
        }
        // `[ X ++ ]`, `[ X -- ]`, `[ ++ X ]`, `[ -- X ]`.
        let subscript = match rest {
            ["[", name, "+", "+", "]", ..] | ["[", name, "-", "-", "]", ..]
                if is_step_at(index + 2) =>
            {
                Some((*name, 1))
            }
            ["[", "+", "+", name, "]", ..] | ["[", "-", "-", name, "]", ..]
                if is_step_at(index + 1) =>
            {
                Some((*name, 3))
            }
            _ => None,
        };
        if let Some((name, name_offset)) = subscript {
            if !is_name(name) || !types.declared_is_scalar(name) {
                return None;
            }
            rewritten.push(tokens[index].clone());
            rewritten.push(tokens[index + name_offset].clone());
            rewritten.push(tokens[index + 4].clone());
            effects.push(TraversalEffect::Forget(name.to_owned()));
            stepped.push(name);
            index += 5;
            continue;
        }
        // Bare declared scalar step: `n++`, `n--`, `++n`, `--n` (never a member
        // `r->n++` / `s.n++`, never a dereference `*++p` / `*p++`).
        let prev = index.checked_sub(1).map(|i| texts[i]);
        let member_or_deref_prev = matches!(prev, Some("." | ">" | "*"));
        let scalar_step = if !member_or_deref_prev {
            match rest {
                [name, "+", "+", ..] | [name, "-", "-", ..] if is_step_at(index + 1) => {
                    Some((*name, 0, 3))
                }
                ["+", "+", name, ..] | ["-", "-", name, ..] if is_step_at(index) => {
                    Some((*name, 2, 3))
                }
                _ => None,
            }
        } else {
            None
        };
        if let Some((name, name_offset, width)) = scalar_step {
            if !is_name(name) || !types.declared_is_scalar(name) {
                return None;
            }
            rewritten.push(tokens[index + name_offset].clone());
            effects.push(TraversalEffect::Forget(name.to_owned()));
            stepped.push(name);
            index += width;
            continue;
        }
        rewritten.push(tokens[index].clone());
        index += 1;
    }
    if crate::legacy_c::Token::contains_step(&rewritten) {
        return None;
    }
    Some((rewritten, effects, stepped))
}

/// Card **W43-INDEX-TRAVERSAL-CONDITION-WRITE**: pure syntactic + type
/// recogniser for a call-free controlling expression (or condition leaf) that
/// performs a narrow, sequenced scalar or pointer-deref write:
///
/// * `while (n--)`, `while (--n > 0)`, `while (n++ < limit)` (declared scalar);
/// * `while (*p++)`, `while (*p++ != '\0')`, `while (*(p--))` (declared
///   single-level scalar pointer);
/// * `if ((c = *p) == ':')`, `while ((c = *p++) != '\0')` (declared scalar
///   assigned from a typed scalar read, optionally compared to a scalar).
///
/// Any call, brace, comma, connective, compound assignment, unsequenced
/// read/write of a stepped/assigned name, or untyped/non-scalar root returns
/// `None` (fail-closed). Custody and formal-parameter checks happen in the
/// caller and flow transfer.
pub(crate) fn condition_write_tokens(
    tokens: &[crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<ConditionWritePlan> {
    if !types.is_readable() || tokens.is_empty() {
        return None;
    }
    let texts: Vec<&str> = tokens.iter().map(|t| t.text.as_str()).collect();
    if texts
        .iter()
        .any(|t| matches!(*t, "{" | "}" | ";" | "," | "?" | ":"))
        || texts
            .windows(2)
            .any(|pair| matches!(pair, ["&", "&"] | ["|", "|"]))
        || texts
            .windows(2)
            .any(|pair| is_name(pair[0]) && pair[1] == "(")
        || has_compound_assignment(&texts)
    {
        return None;
    }

    let plain_assigns: Vec<usize> = (0..texts.len())
        .filter(|&i| is_plain_assignment_at(&texts, i))
        .collect();

    if !plain_assigns.is_empty() {
        // Assignment form: `(c = E)` / `!(c = E)` / `(c = E) <cmp> S` / `S <cmp> (c = E)`.
        if plain_assigns.len() != 1 {
            return None;
        }
        let (mut start, mut end) = strip_enclosing_range(&texts, 0, tokens.len());
        if start < end && texts[start] == "!" {
            (start, end) = strip_enclosing_range(&texts, start + 1, end);
        }
        if start >= end {
            return None;
        }
        let slice_texts = &texts[start..end];
        let (assign_start, assign_end, peer_range) =
            if let Some((cmp_start, cmp_end)) = split_top_level_comparison(slice_texts) {
                let left_has_eq = slice_texts[..cmp_start]
                    .iter()
                    .enumerate()
                    .any(|(i, _)| is_plain_assignment_at(&slice_texts[..cmp_start], i));
                let right_has_eq = slice_texts[cmp_end..]
                    .iter()
                    .enumerate()
                    .any(|(i, _)| is_plain_assignment_at(&slice_texts[cmp_end..], i));
                match (left_has_eq, right_has_eq) {
                    (true, false) => (start, start + cmp_start, Some((start + cmp_end, end))),
                    (false, true) => (start + cmp_end, end, Some((start, start + cmp_start))),
                    _ => return None,
                }
            } else {
                (start, end, None)
            };

        // Check comparison peer (if any) is a plain scalar expression with no
        // steps and no assignments.
        if let Some((ps, pe)) = peer_range {
            let peer_tokens = &tokens[ps..pe];
            if crate::legacy_c::Token::contains_step(peer_tokens)
                || !is_scalar_value_expression_tokens(peer_tokens, model, types)
            {
                return None;
            }
        }

        let (as_start, as_end) = strip_enclosing_range(&texts, assign_start, assign_end);
        let assign_texts = &texts[as_start..as_end];
        let eq_rel = top_level_assignment(assign_texts)?;
        let (lhs_start, lhs_end) = strip_enclosing_range(&texts, as_start, as_start + eq_rel);
        let [dest] = &texts[lhs_start..lhs_end] else {
            return None;
        };
        if !is_name(dest) || !types.declared_is_scalar(dest) {
            return None;
        }
        let rhs_tokens = &tokens[as_start + eq_rel + 1..as_end];
        if rhs_tokens.is_empty() {
            return None;
        }
        let (rewritten_rhs, mut effects, stepped) = rewrite_condition_steps(rhs_tokens, types)?;
        let rewritten_rhs_texts: Vec<&str> =
            rewritten_rhs.iter().map(|t| t.text.as_str()).collect();
        // `dest` may not appear anywhere in RHS or the comparison peer.
        let peer_texts = peer_range.map_or(&[][..], |(ps, pe)| &texts[ps..pe]);
        if rewritten_rhs_texts.contains(dest) || peer_texts.contains(dest) {
            return None;
        }
        // Every stepped name must appear exactly once across the whole leaf.
        for name in &stepped {
            if name == dest {
                return None;
            }
            let count_rhs = rewritten_rhs_texts.iter().filter(|t| *t == name).count();
            let count_peer = peer_texts.iter().filter(|t| *t == name).count();
            if count_rhs != 1 || count_peer != 0 {
                return None;
            }
        }
        let read = if let Some(plan) = typed_scalar_value_tokens(&rewritten_rhs, model, types) {
            Some(plan)
        } else if is_scalar_value_expression_tokens(&rewritten_rhs, model, types) {
            None
        } else {
            return None;
        };
        effects.push(TraversalEffect::Forget((*dest).to_owned()));
        return Some(ConditionWritePlan {
            read,
            effects,
            assigned_local: Some((*dest).to_owned()),
        });
    }

    // Step-only form (`n--`, `--n > 0`, `*p++`, `*p++ != '\0'`, `s[i++] != 0`).
    if !crate::legacy_c::Token::contains_step(tokens) {
        return None;
    }
    let (rewritten, effects, stepped) = rewrite_condition_steps(tokens, types)?;
    if effects.is_empty() {
        return None;
    }
    let rewritten_texts: Vec<&str> = rewritten.iter().map(|t| t.text.as_str()).collect();
    for name in &stepped {
        if rewritten_texts.iter().filter(|t| *t == name).count() != 1 {
            return None;
        }
    }
    let read = if let Some(plan) = typed_scalar_condition(&rewritten_texts, model, types) {
        Some(plan)
    } else if is_scalar_value_expression_tokens(&rewritten, model, types) {
        None
    } else {
        return None;
    };
    Some(ConditionWritePlan {
        read,
        effects,
        assigned_local: None,
    })
}

/// W48 bottom-up batch 2 / W43-INDEX-TRAVERSAL-FORMAL-STEP: a scalar-pointer
/// formal that the body only reads through (dereference `*s` or subscript
/// `s[i]`), compares/tests as a pointer (`if (s)`, `s != 0`, `s < end`), and
/// self-steps with the result discarded (`s++`, `++s`, `s--`, `--s`,
/// `s += k`, `s -= k`, `s = s + k`, `s = s - k`). No copy, address, call
/// actual, pointee store, release, escape, or reassignment to another pointer
/// is admitted. The caller additionally checks its own contract has no entry
/// custody/out-slot mode and the declaration is a scalar pointer.
pub(crate) fn read_only_formal(function: &serde_json::Value, name: &str) -> bool {
    use crate::typed_c_ast::{children, kind};
    use serde_json::Value;

    fn peel(mut node: &Value) -> &Value {
        while matches!(kind(node), "ImplicitCastExpr" | "ParenExpr") && children(node).len() == 1 {
            node = &children(node)[0];
        }
        node
    }
    fn reference(node: &Value, id: &str) -> bool {
        let node = peel(node);
        kind(node) == "DeclRefExpr" && node["referencedDecl"]["id"].as_str() == Some(id)
    }
    fn walk(node: &Value, name: &str, id: &str, discarded: bool) -> bool {
        if kind(node) == "DeclRefExpr" && node["referencedDecl"]["name"].as_str() == Some(name) {
            return false;
        }
        // Clang's lvalue-to-rvalue conversion is the distinction between a
        // scalar read (`*s`, `s[i]`) and a store/address of the dereferenced
        // object (`*s = ...`, `s[i] = ...`, `&*s`, `&s[i]`).
        if kind(node) == "ImplicitCastExpr"
            && node["castKind"].as_str() == Some("LValueToRValue")
            && children(node).len() == 1
        {
            let operand = peel(&children(node)[0]);
            if kind(operand) == "UnaryOperator"
                && operand["opcode"].as_str() == Some("*")
                && children(operand).len() == 1
                && reference(&children(operand)[0], id)
            {
                return true;
            }
            if kind(operand) == "ArraySubscriptExpr"
                && children(operand).len() == 2
                && reference(&children(operand)[0], id)
            {
                return walk(&children(operand)[1], name, id, false);
            }
        }
        // Read-only nullness test (`if (s)`, `!s`, `while (s && *s)`).
        if kind(node) == "ImplicitCastExpr"
            && node["castKind"].as_str() == Some("PointerToBoolean")
            && children(node).len() == 1
            && reference(&children(node)[0], id)
        {
            return true;
        }
        // Read-only pointer comparison (`s == 0`, `s != 0`, `s < end`, etc.).
        if kind(node) == "BinaryOperator"
            && matches!(
                node["opcode"].as_str(),
                Some("==" | "!=" | "<" | "<=" | ">" | ">=")
            )
            && children(node).len() == 2
        {
            let left = &children(node)[0];
            let right = &children(node)[1];
            if reference(left, id) && reference(right, id) {
                return true;
            }
            if reference(left, id) {
                return walk(right, name, id, false);
            }
            if reference(right, id) {
                return walk(left, name, id, false);
            }
        }
        // Unary self-step (`s++`, `++s`, `s--`, `--s`) with discarded result.
        if kind(node) == "UnaryOperator"
            && matches!(node["opcode"].as_str(), Some("++" | "--"))
            && children(node).len() == 1
            && reference(&children(node)[0], id)
        {
            return discarded;
        }
        // Compound-assignment self-step (`s += k`, `s -= k`) with discarded
        // result and read-only offset expression.
        if kind(node) == "CompoundAssignOperator"
            && matches!(node["opcode"].as_str(), Some("+=" | "-="))
            && children(node).len() == 2
            && reference(&children(node)[0], id)
        {
            return discarded && walk(&children(node)[1], name, id, false);
        }
        // Plain-assignment self-step (`s = s + k`, `s = s - k`) with discarded
        // result and read-only offset expression. Any other assignment
        // (`s = other`, `s = other + 1`, `s = 0`) falls through and refuses.
        if kind(node) == "BinaryOperator"
            && node["opcode"].as_str() == Some("=")
            && children(node).len() == 2
            && reference(&children(node)[0], id)
        {
            let rhs = peel(&children(node)[1]);
            if kind(rhs) == "BinaryOperator"
                && matches!(rhs["opcode"].as_str(), Some("+" | "-"))
                && children(rhs).len() == 2
                && reference(&children(rhs)[0], id)
            {
                return discarded && walk(&children(rhs)[1], name, id, false);
            }
        }
        // A step's pointer result may not be handed to a call, binding,
        // return or store. Track only whole discarded statement positions;
        // nested steps (including `*s++`) are outside this bounded frame.
        let inner = children(node);
        inner.iter().enumerate().all(|(index, child)| {
            let statement = discarded
                && match kind(node) {
                    "CompoundStmt" => true,
                    "IfStmt" => {
                        let arms = if node["hasElse"].as_bool() == Some(true) {
                            2
                        } else {
                            1
                        };
                        index >= inner.len().saturating_sub(arms)
                    }
                    "ForStmt" => inner.len() == 5 && matches!(index, 0 | 3 | 4),
                    "WhileStmt" | "SwitchStmt" | "LabelStmt" | "CaseStmt" | "DefaultStmt"
                    | "AttributedStmt" => index + 1 == inner.len(),
                    "DoStmt" => index == 0,
                    "ParenExpr" => inner.len() == 1,
                    _ => false,
                };
            walk(child, name, id, statement)
        })
    }
    let formals = children(function)
        .iter()
        .filter(|node| kind(node) == "ParmVarDecl" && node["name"].as_str() == Some(name))
        .collect::<Vec<_>>();
    let [formal] = formals.as_slice() else {
        return false;
    };
    let Some(id) = formal["id"].as_str() else {
        return false;
    };
    let Some(body) = children(function)
        .iter()
        .find(|node| kind(node) == "CompoundStmt")
    else {
        return false;
    };
    walk(body, name, id, true)
}

/// `QCore.IndexTraversal.formalStepEligible`, after exact self-step matching.
pub(crate) fn formal_step_eligible(scalar_pointer: bool, fixed: bool, read_only: bool) -> bool {
    scalar_pointer && !fixed && read_only
}

/// Card **W43-INDEX-TRAVERSAL-CONDITION-ADDRESS**: whether `field` of complete
/// non-union struct `tag` is an addressable non-union member (scalar, complete
/// non-union embedded struct, or fixed-size non-pointer-element array).
fn is_addressable_non_union_member(model: &TypedAccessModel, tag: &str, field: &str) -> bool {
    if !model.record_definition_is_complete(tag) {
        return false;
    }
    model.scalar_field(tag, field)
        || model
            .record_field(tag, field)
            .is_some_and(|embedded| model.record_definition_is_complete(embedded))
        || model.scalar_array_field(tag, field)
        || model
            .record_array_field(tag, field)
            .is_some_and(|embedded| model.record_definition_is_complete(embedded))
}

/// Parse an address-of-member operand `&base->field`, `&obj.field`, or
/// `&a->b->field` (optionally parenthesized around the operand, the place, or
/// a plain root identifier).
fn parse_member_address(
    operand: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    untracked_bases: &crate::borrowed_actual::UntrackedBases,
) -> Option<(
    String,
    Vec<String>,
    Vec<crate::indirect_chain_access::AccessChain>,
)> {
    let operand = strip_enclosing(operand);
    let rest = operand.strip_prefix(&["&"])?;
    if rest.is_empty() || rest[0] == "&" {
        return None;
    }
    let place = strip_enclosing(rest);
    if place.is_empty() {
        return None;
    }
    // Normalise a parenthesised plain root identifier: `(base)->...` or
    // `(obj).field` -> `base->...` / `obj.field`. Any non-identifier inside
    // parens (e.g. `(list + 1)->head`, `(*p).head`) stays refused.
    let normalized_vec: Vec<&str>;
    let place: &[&str] = if place[0] == "(" {
        let close = closes_at(place, 0)?;
        let [root] = strip_enclosing(&place[1..close]) else {
            return None;
        };
        if !is_name(root) {
            return None;
        }
        let mut rebuilt = Vec::with_capacity(1 + place.len() - (close + 1));
        rebuilt.push(*root);
        rebuilt.extend_from_slice(&place[close + 1..]);
        normalized_vec = rebuilt;
        &normalized_vec
    } else {
        place
    };

    // Single-hop `base -> field` or `obj . field`.
    match place {
        [base, "-", ">", field] if is_name(base) && is_name(field) => {
            let ty = types
                .declared_type(base)
                .or_else(|| model.file_scope_declared_type(base))?;
            let crate::typed_field_access::DeclaredType::RecordPointer(tag) = ty else {
                return None;
            };
            if !is_addressable_non_union_member(model, tag, field) {
                return None;
            }
            return Some(((*base).to_owned(), vec![(*base).to_owned()], Vec::new()));
        }
        [obj, ".", field] if is_name(obj) && is_name(field) => {
            let ty = types
                .declared_type(obj)
                .or_else(|| model.file_scope_declared_type(obj))?;
            let crate::typed_field_access::DeclaredType::Record(tag) = ty else {
                return None;
            };
            if !is_addressable_non_union_member(model, tag, field) {
                return None;
            }
            return Some(((*obj).to_owned(), Vec::new(), Vec::new()));
        }
        _ => {}
    }

    // Multi-hop bounded member chain (`&a->b->head`, `&obj.inner.head`).
    let chain = crate::indirect_chain_access::parse_chain(place, 0, model, types).ok()?;
    if chain.end != place.len() || !chain.addressable_non_union {
        return None;
    }
    let root = chain.root.clone();
    let bases = if chain.dereferenced_root {
        vec![root.clone()]
    } else {
        Vec::new()
    };
    let access_chain = crate::indirect_chain_access::AccessChain {
        root_never_bound: untracked_bases.never_bound(&chain.root),
        root_bound_untracked: false,
        root_untracked_only: false,
        root: chain.root,
        dereferenced_root: chain.dereferenced_root,
        links: chain.links,
        member: chain.member,
    };
    Some((root, bases, vec![access_chain]))
}

/// Card **W43-INDEX-TRAVERSAL-CONDITION-ADDRESS**: recognise a read-only
/// pointer-equality/inequality comparison (`p != &base->field`,
/// `p == &base->field`, `&base->field != p`, `p != &obj.field`,
/// `p != &a->b->head`, optionally parenthesized) in a controlling expression.
///
/// Calls, braces, writes, increments/decrements, non-equality operators,
/// union members, undeclared pointers, and pointer-arithmetic address
/// expressions stay strictly refused fail-closed.
pub(crate) fn condition_address_comparison(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    untracked_bases: &crate::borrowed_actual::UntrackedBases,
) -> Option<ConditionAddressPlan> {
    if !types.is_readable()
        || texts
            .iter()
            .any(|text| matches!(*text, "{" | "}" | ";" | "," | "?" | ":"))
        || texts
            .windows(2)
            .any(|pair| pair == ["+", "+"] || pair == ["-", "-"])
    {
        return None;
    }
    let mut slice = strip_enclosing(texts);
    while let Some(rest) = slice.strip_prefix(&["!"]) {
        if rest.first() == Some(&"(") && closes_at(rest, 0) == Some(rest.len() - 1) {
            slice = strip_enclosing(rest);
        } else {
            break;
        }
    }
    // Locate the unique top-level `==` or `!=` operator.
    let mut depth = 0usize;
    let mut op_index = None;
    let mut index = 0usize;
    while index < slice.len() {
        match slice[index] {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "=" | "!" if depth == 0 && slice.get(index + 1) == Some(&"=") => {
                if op_index.replace(index).is_some() {
                    return None;
                }
                index += 2;
                continue;
            }
            _ => {}
        }
        index += 1;
    }
    if depth != 0 {
        return None;
    }
    let op = op_index?;
    let left = strip_enclosing(&slice[..op]);
    let right = strip_enclosing(&slice[op + 2..]);
    if left.is_empty() || right.is_empty() {
        return None;
    }

    let try_pair = |ptr_side: &[&str], addr_side: &[&str]| -> Option<ConditionAddressPlan> {
        let [ptr_name] = ptr_side else {
            return None;
        };
        if !is_name(ptr_name) || types.pointer_kind(ptr_name).is_none() {
            return None;
        }
        let (root, bases, chains) = parse_member_address(addr_side, model, types, untracked_bases)?;
        Some(ConditionAddressPlan {
            pointer: (*ptr_name).to_owned(),
            root,
            bases,
            chains,
        })
    };

    try_pair(left, right).or_else(|| try_pair(right, left))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> Vec<&str> {
        let bytes = source.as_bytes();
        let mut tokens = Vec::new();
        let mut cursor = 0;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if byte.is_ascii_whitespace() {
                cursor += 1;
            } else if byte.is_ascii_alphanumeric() || byte == b'_' {
                let start = cursor;
                while cursor < bytes.len()
                    && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'_')
                {
                    cursor += 1;
                }
                tokens.push(&source[start..cursor]);
            } else {
                tokens.push(&source[cursor..cursor + 1]);
                cursor += 1;
            }
        }
        tokens
    }

    fn facts(parameters: &str, body: &str) -> (TypedAccessModel, FunctionTypes) {
        let unit = "struct rec { int count; struct rec *next; };";
        let model = TypedAccessModel::read(&texts(unit));
        let types = FunctionTypes::read(
            &model,
            &texts(parameters),
            &texts(body),
            &std::collections::BTreeSet::new(),
        );
        (model, types)
    }

    const PARAMETERS: &str = "char * s , unsigned long n , struct rec * r , int * v";
    const BODY: &str = "char * p ; char buf [ 8 ] ; unsigned long i ; int k ;";

    fn step(statement: &str) -> Option<(String, String, StepOffset)> {
        let (model, types) = facts(PARAMETERS, BODY);
        pointer_step(&texts(statement), &model, &types)
            .map(|plan| (plan.destination, plan.source, plan.offset))
    }

    #[test]
    fn the_step_forms_are_recognised() {
        let forward = StepOffset::Forward;
        let unknown = StepOffset::Unknown;
        let own = |name: &str, offset| Some((name.to_owned(), name.to_owned(), offset));
        assert_eq!(step("p ++"), own("p", forward));
        assert_eq!(step("++ p"), own("p", forward));
        assert_eq!(step("( p ) ++"), own("p", forward));
        assert_eq!(step("p --"), own("p", unknown));
        assert_eq!(step("-- s"), own("s", unknown));
        assert_eq!(step("r ++"), own("r", forward));
        assert_eq!(step("p += 2"), own("p", forward));
        assert_eq!(step("p += 2UL"), own("p", forward));
        assert_eq!(step("p += 0"), own("p", unknown));
        assert_eq!(step("p += n"), own("p", unknown));
        assert_eq!(step("p -= 1"), own("p", unknown));
        assert_eq!(step("p += ( unsigned long ) k * 2"), own("p", unknown));
        assert_eq!(
            step("p = s + 1"),
            Some(("p".to_owned(), "s".to_owned(), forward))
        );
        assert_eq!(
            step("p = buf + n"),
            Some(("p".to_owned(), "buf".to_owned(), unknown))
        );
        assert_eq!(
            step("char * p = s - 1"),
            Some(("p".to_owned(), "s".to_owned(), unknown))
        );
        assert_eq!(
            step("const char * p = s + 3"),
            Some(("p".to_owned(), "s".to_owned(), forward))
        );
    }

    #[test]
    fn everything_else_is_refused() {
        for statement in [
            "i ++",            // a scalar: the existing ForgetScalar route
            "buf ++",          // an array is not stepped in place
            "v ++",            // `int *` is SCALAR *: steppable
            "p = s",           // a copy is the Alias route
            "p = s + * v",     // an access in the offset
            "p = s + i ++",    // a write in the offset
            "p = f ( s ) + 1", // a call
            "p += n , i ++",   // a comma
            "p = s + 1 + 2",   // still a scalar amount: `1 + 2`
            "p = ( char * ) s + 1",
            "p = & buf [ 1 ]",
            "* p ++",
            "q ++",      // undeclared
            "p = n + 1", // the source is a scalar
            "char * p , * q = s + 1",
        ] {
            let got = step(statement);
            let expected_admitted = matches!(statement, "v ++" | "p = s + 1 + 2");
            assert_eq!(got.is_some(), expected_admitted, "{statement}: {got:?}");
        }
    }

    fn stepped(statement: &str) -> Option<(Vec<String>, Vec<TraversalEffect>)> {
        let (model, types) = facts(PARAMETERS, BODY);
        stepped_access(&texts(statement), &model, &types)
            .map(|(plan, effects)| (plan.bases, effects))
    }

    #[test]
    fn a_stepped_access_splits_into_the_access_and_its_steps() {
        let step_p = TraversalEffect::Step(PointerStepPlan {
            destination: "p".to_owned(),
            source: "p".to_owned(),
            offset: StepOffset::Forward,
        });
        assert_eq!(
            stepped("* p ++ = 0"),
            Some((vec!["p".to_owned()], vec![step_p.clone()]))
        );
        assert_eq!(
            stepped("* ( p ++ ) = k"),
            Some((vec!["p".to_owned()], vec![step_p.clone()]))
        );
        assert_eq!(
            stepped("k = * p ++"),
            Some((vec!["p".to_owned()], vec![step_p.clone()]))
        );
        assert_eq!(
            stepped("* p ++ = * s ++"),
            Some((
                vec!["p".to_owned(), "s".to_owned()],
                vec![
                    step_p,
                    TraversalEffect::Step(PointerStepPlan {
                        destination: "s".to_owned(),
                        source: "s".to_owned(),
                        offset: StepOffset::Forward,
                    })
                ]
            ))
        );
        assert_eq!(
            stepped("buf [ i ++ ] = 0"),
            Some((
                vec!["buf".to_owned()],
                vec![TraversalEffect::Forget("i".to_owned())]
            ))
        );
        assert_eq!(
            stepped("k = s [ -- i ]"),
            Some((
                vec!["s".to_owned()],
                vec![TraversalEffect::Forget("i".to_owned())]
            ))
        );
    }

    #[test]
    fn an_unsequenced_or_untyped_stepped_access_is_refused() {
        for statement in [
            "* p ++ = p [ 0 ]", // the stepped pointer read again
            "* p ++ = * p ++",  // stepped twice
            "buf [ i ++ ] = i", // the index read again
            "i = s [ i ++ ]",   // the index is the destination
            "* r ++ = 0",       // not a scalar pointer
            "* p ++",           // no assignment: not a typed statement form
            "p ++",             // no access
            "* p ++ = f ( 0 )", // a call
            "buf [ i ++ + 1 ] = 0",
        ] {
            assert_eq!(stepped(statement), None, "{statement}");
        }
    }
}

#[cfg(test)]
mod formal_tests {
    #[test]
    fn a_formal_frame_requires_each_step_result_to_be_discarded() {
        if let Err(reason) = crate::clang::command() {
            assert!(std::env::var_os("QCORE_CLANG").is_none(), "{reason}");
            eprintln!("skipping Clang-dependent formal frame test: {reason}");
            return;
        }
        for (definition, expected) in [
            ("void w(char *s) { while (*s) s++; }", true),
            ("void w(char *s) { while (*s) ++s; }", true),
            ("void w(char *s) { for (; *s; s++) {} }", true),
            ("void w(char *s) { if (*s) s++; else s--; }", true),
            ("void w(char *s) { do { s++; } while (*s); }", true),
            ("void w(char *s, int k) { while (*s) s += k; }", true),
            ("void w(char *s, int k) { while (*s) s -= k; }", true),
            ("void w(char *s, int k) { while (*s) s = s + k; }", true),
            ("void w(char *s, int k) { while (*s) s = s - k; }", true),
            ("void w(char *s, int k) { for (; s[0]; s += k) {} }", true),
            (
                "void w(char *s, char *end) { while (s < end && *s) s = s + 1; }",
                true,
            ),
            // C spells `!s` as `!` over the value read, with no
            // `PointerToBoolean` cast: not read as a nullness test, refused.
            (
                "void w(char *s, char *end) { if (!s) return; while (s < end && *s) s = s + 1; }",
                false,
            ),
            ("void w(char *s) { note(s++); }", false),
            ("void w(char *s) { note(s += 1); }", false),
            ("void w(char *s) { note(s = s + 1); }", false),
            ("void w(char *s) { char *q = s++; }", false),
            ("void w(char *s) { char *q = (s += 1); }", false),
            ("void w(char *s) { char *q = (s = s + 1); }", false),
            ("void w(char *s) { global = s++; }", false),
            ("char *w(char *s) { return s++; }", false),
            ("char *w(char *s) { while (*s) s += 1; return s; }", false),
            ("void w(char *s) { int x = *s++; }", false),
            ("void w(char *s) { while (*s) { *s = 0; s += 1; } }", false),
            (
                "void w(char *s) { while (*s) { s[0] = 0; s = s + 1; } }",
                false,
            ),
            (
                "void w(char *s, char *other) { while (*s) s = other + 1; }",
                false,
            ),
            (
                "void w(char *s, char *other) { while (*s) s++; s = other; }",
                false,
            ),
            (
                "void w(char *s) { while (*s) s += (int)(s - global); }",
                false,
            ),
        ] {
            let source = format!("void note(char *); char *global; {definition}");
            let _scope = crate::typed_access_path::enter_source(
                &source,
                crate::legacy_c::CCompilerDialect::Gnu17,
                None,
            );
            let index = crate::typed_access_path::StatementIndex::read("w")
                .unwrap_or_else(|| panic!("no function AST: {source}"));
            assert_eq!(
                super::read_only_formal(&index.function, "s"),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn formal_step_vectors_match_lean_and_cover_every_boolean_input() {
        let lean = include_str!("../../../proof/QCore/IndexTraversal.lean");
        let rows = lean
            .split("def formalStepVectors")
            .nth(1)
            .unwrap()
            .split("theorem formal_step_vectors_hold")
            .next()
            .unwrap();
        let bits = rows
            .split(|c: char| !c.is_alphabetic())
            .filter_map(|word| match word {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(bits.len(), 32);
        for (index, row) in bits.as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(
                [row[0], row[1], row[2]],
                [index & 4 != 0, index & 2 != 0, index & 1 != 0]
            );
            assert_eq!(super::formal_step_eligible(row[0], row[1], row[2]), row[3]);
        }
    }
}
