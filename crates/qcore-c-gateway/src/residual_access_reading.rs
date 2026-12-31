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

//! Card **CG10-INDIRECT-ACCESS-SOLE-RESIDUALS** round 2 (gateway rules 14a, 14b and 14d):
//! the Clang readings of two statement shapes and one actual shape the lexical
//! gate refused and no older route read. The gateway half (the call's lowering, the hook
//! and the parity rows) is `legacy_residual_access.rs`.
//!
//! ## Rule 14a: one contracted scalar call inside a typed scalar statement
//!
//! `T x = E;`, `x = E;` or `P = E;` (`P` a typed scalar place) whose value `E`
//! holds **exactly one** call, as in `int64_t d = rd_atomic64_get(&rk->c) -
//! rk->h.c;` or `rkcg->ts = rd_clock();`. The statement is read by the typed
//! path reader exactly as a call-free scalar statement (every per-hop
//! obligation of each place it reads or stores), with that one call read as
//! an opaque scalar operand ([`crate::typed_access_path::Reader::opaque_call`]);
//! the gateway lowers the call itself through rule W44 and admits the
//! statement only when the call's contract has a `None` result and no
//! custody-taking position, so the call changes no binding the reads depend on
//! and the order C leaves unspecified between the call and the other operands
//! (C11 6.5p2, 6.5.2.2p10) cannot change any decision.
//!
//! ## Rule 14d: the same interior offset at a `Borrowed` actual
//!
//! `memcpy(cf->map + 2, …)`: an actual `P ± n` whose pointer operand is a
//! path or a plain pointer variable, read as rule 10n(1) reads an address
//! (every root never bound) through `StatementIndex::argument`. The callee is
//! handed a pointer into the object `P` reaches, which it could be handed as
//! `P` itself; W44's position premise and second obligation apply unchanged.
//!
//! ## Rule 14b: an interior pointer into an untracked object
//!
//! A pointer local (declared or assigned by name) given `&PATH` (`&s->iov[i]`,
//! `&msg->u.fetch.rkm`) or `PATH ± n` (`buf->data + buf->off`), `PATH` a
//! member or element path and `n` a scalar value, with **every root of
//! `PATH` never bound**. The value is a pointer into the object `PATH`
//! reaches (C11 6.5.6p8, 6.5.3.2p3), which the never-bound premise puts
//! outside the tracked graph, so the local becomes exactly the target-free
//! borrowed alias a pointer-valued path read (`p = s->iov;`) binds, with the
//! same per-hop obligations; a later release or store through it is decided
//! by its own rules. The address's place type must not be a pointer, an array
//! or a function (rule 10n(1)'s test, read here as a local alias, not handed
//! to a callee).
//!
//! Premises stated, not proved: faithful Clang extraction of the statement's
//! types and node shapes (trust boundary 28) and the never-bound closure the
//! statement route already reads (rule 10o). The Lean model is
//! `QCore.ResidualAccessReadings`.

use serde_json::Value;

use crate::typed_access_path::{Reader, StatementIndex, StatementPlan, is_pointer, qual, strip};
use crate::typed_c_ast::{children, kind};

/// Bounded maximum number of calls admitted in a single rule 14a / AG1
/// statement (`QCore.ResidualAccessReadings.maxScalarCalls`).
pub(crate) const MAX_SCALAR_CALLS: usize = 16;

/// Bounded maximum call nesting depth admitted in a single rule 14a / AG1
/// statement (`QCore.ResidualAccessReadings.maxCallDepth`).
pub(crate) const MAX_CALL_DEPTH: usize = 8;

/// Every `CallExpr` under `node`, outermost first.
fn calls<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
    if kind(node) == "CallExpr" {
        out.push(node);
    }
    for child in children(node) {
        calls(child, out);
    }
}

/// Every `CallExpr` under `node` in post-order (innermost-first, left-to-right),
/// recording for each call whether it contains at least one nested call inside
/// its children, and tracking the maximum call nesting depth.
fn calls_post_order<'a>(
    node: &'a Value,
    depth: usize,
    max_depth: &mut usize,
    out: &mut Vec<(&'a Value, bool)>,
) {
    let is_call = kind(node) == "CallExpr";
    let next_depth = if is_call { depth + 1 } else { depth };
    let before = out.len();
    for child in children(node) {
        calls_post_order(child, next_depth, max_depth, out);
    }
    if is_call {
        *max_depth = (*max_depth).max(next_depth);
        let has_nested = out.len() > before;
        out.push((node, has_nested));
    }
}

/// Whether `node` contains any `CallExpr`.
fn has_any_call(node: &Value) -> bool {
    if kind(node) == "CallExpr" {
        return true;
    }
    children(node).iter().any(has_any_call)
}

/// The callee's name when it is a plain function designator.
pub(crate) fn direct_callee(call: &Value) -> Option<&str> {
    let mut target = children(call).first()?;
    while kind(target) == "ImplicitCastExpr" {
        if target["castKind"].as_str()? != "FunctionToPointerDecay" {
            return None;
        }
        target = children(target).first()?;
    }
    (kind(target) == "DeclRefExpr"
        && target["referencedDecl"]["kind"].as_str() == Some("FunctionDecl"))
    .then(|| target["referencedDecl"]["name"].as_str())
    .flatten()
}

/// The statement shapes rule 14a reads: a single scalar declaration with an
/// initializer, a plain `=` whose destination is not a pointer, or a bare
/// nested call statement (`store(&d->x, load(&s->x))`) whose return type is
/// `void` or scalar.
fn scalar_statement_shape(node: &Value, reader: &Reader<'_>) -> bool {
    match kind(node) {
        "DeclStmt" => match children(node) {
            [decl] => {
                kind(decl) == "VarDecl"
                    && !is_pointer(decl)
                    && reader.scalar(decl)
                    && children(decl).len() == 1
            }
            _ => false,
        },
        "BinaryOperator" => {
            node["opcode"].as_str() == Some("=")
                && children(node).len() == 2
                && !is_pointer(&children(node)[0])
        }
        "CallExpr" => !is_pointer(node) && (qual(node) == Some("void") || reader.scalar(node)),
        _ => false,
    }
}

/// One argument of an outer call whose synthetic token list is built from
/// Clang's AST (card AG1-TWO-BORROWED-CALLS).
pub(crate) enum SyntheticArg {
    /// A call-free actual: its exact Clang tokens and line number.
    Plain(Vec<String>, usize),
    /// An actual containing one or more already-lowered nested calls: replaced
    /// with `"0"` after its own outer reads (if any) are verified and recorded.
    Placeholder,
}

/// Extra typed reads from an outer call's argument that mixes a nested call
/// with indirect accesses (e.g. `a->x + inner(&b->y)` or `&s->counts[inner(&s->n)]`).
pub(crate) struct NestedArgPlan {
    pub(crate) plan: StatementPlan,
    pub(crate) pointer_valued: bool,
}

/// One call in a rule 14a / rule 67 / AG1-TWO-BORROWED-CALLS reading, in
/// post-order (innermost-first).
pub(crate) struct ScalarCallEntry<'a> {
    pub(crate) node: &'a Value,
    pub(crate) callee: String,
    pub(crate) synthetic_args: Option<Vec<SyntheticArg>>,
    pub(crate) arg_plans: Vec<NestedArgPlan>,
}

/// Rule 14a's reading (rule 67 + card AG1-TWO-BORROWED-CALLS: bounded multiple
/// and nested `Borrowed`-only, `None`-result calls).
pub(crate) struct ScalarCallReading<'a> {
    /// The calls, post-order (innermost-first), each with its callee and
    /// optional synthetic arguments when it has nested calls.
    pub(crate) calls: Vec<ScalarCallEntry<'a>>,
    /// Maximum call nesting depth (`1` for flat/sibling calls, `>= 2` when nested).
    pub(crate) depth: usize,
    /// Whether the statement itself is a bare `CallExpr` (`store(&d->x, load(&s->x))`).
    pub(crate) bare_call: bool,
    /// The statement's reads and store, each call read as an opaque scalar.
    pub(crate) plan: StatementPlan,
}

/// Rule 14b's value forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InteriorForm {
    /// `&PATH`.
    Address,
    /// `PATH + n` or `PATH - n`.
    Offset,
}

impl InteriorForm {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Address => "address",
            Self::Offset => "offset",
        }
    }
}

/// Every root a plan reads, for the never-bound premise.
fn roots(plan: &StatementPlan) -> Vec<&str> {
    let mut names = plan
        .scalar
        .bases
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    for chain in &plan.chains {
        if !names.contains(&chain.root.as_str()) {
            names.push(&chain.root);
        }
    }
    names
}

/// Resolve a single-star pointer spelling whose pointee is an agreeing scalar
/// typedef (`u8_t *`, `const u8_t *`) using the unit's `scalar_typedefs` table
/// (rule 66). Any other spelling (multi-star, `volatile`, `_Atomic`,
/// `restrict`, struct, union, function, or disagreeing/unknown typedef) is
/// returned unchanged.
fn resolve_scalar_pointer_typedef(
    spelling: &str,
    scalar_typedefs: &std::collections::BTreeMap<String, Option<String>>,
) -> String {
    let trimmed = spelling.trim();
    if let Some(pointee) = trimmed.strip_suffix('*')
        && !pointee.contains(['*', '(', '['])
    {
        let words = pointee.split_whitespace().collect::<Vec<_>>();
        let (is_const, name) = match words.as_slice() {
            [name] => (false, *name),
            ["const", name] => (true, *name),
            _ => return trimmed.to_owned(),
        };
        if let Some(Some(builtin)) = scalar_typedefs.get(name) {
            return if is_const && !builtin.starts_with("const ") {
                format!("const {builtin} *")
            } else {
                format!("{builtin} *")
            };
        }
    }
    trimmed.to_owned()
}

/// A pointer value through parentheses, value-preserving implicit casts
/// (`LValueToRValue`, `NoOp`), and identity-preserving pointer casts
/// (`CStyleCastExpr` or implicit `BitCast` whose conversion class in rule 12h's
/// table is `ByteView`, `TypedView`, or `Qualifier`, with non-volatile,
/// non-atomic, positively classified pointees, and whose composed chain is
/// likewise admitted).
///
/// Any disallowed cast (punned, volatile, atomic, union, function pointer,
/// integer-to-pointer, null-pointer, or a chain whose composition is punned)
/// refuses fail-closed (`None`), keeping the gate's refusal.
fn peel_interior_value<'a>(
    mut node: &'a Value,
    scalar_typedefs: &std::collections::BTreeMap<String, Option<String>>,
) -> Option<&'a Value> {
    use crate::typed_actual_cast_sizeof::{
        ActualPosition, CastChainInput, admit_cast_chain, admit_pointer_cast_actual, cast_input,
    };

    let mut outermost_to: Option<String> = None;
    let mut innermost_from: Option<String> = None;
    loop {
        match kind(node) {
            "ParenExpr" => {
                node = children(node).first()?;
            }
            "ImplicitCastExpr"
                if matches!(node["castKind"].as_str()?, "LValueToRValue" | "NoOp") =>
            {
                node = children(node).first()?;
            }
            "CStyleCastExpr" => {
                let cast_kind = node["castKind"].as_str()?;
                let to_text = resolve_scalar_pointer_typedef(
                    crate::typed_access_path::qual(node)?,
                    scalar_typedefs,
                );
                let operand = children(node).first()?;
                let from_text = resolve_scalar_pointer_typedef(
                    crate::typed_access_path::qual(operand)?,
                    scalar_typedefs,
                );
                let class = crate::cast_semantics::classify(cast_kind, &from_text, &to_text);
                let input = cast_input(class, &from_text, &to_text, ActualPosition::Borrowed);
                if !admit_pointer_cast_actual(input) {
                    return None;
                }
                if outermost_to.is_none() {
                    outermost_to = Some(to_text);
                }
                innermost_from = Some(from_text);
                node = operand;
            }
            "ImplicitCastExpr" if node["castKind"].as_str() == Some("BitCast") => {
                let to_text = resolve_scalar_pointer_typedef(
                    crate::typed_access_path::qual(node)?,
                    scalar_typedefs,
                );
                let operand = children(node).first()?;
                let from_text = resolve_scalar_pointer_typedef(
                    crate::typed_access_path::qual(operand)?,
                    scalar_typedefs,
                );
                let class = crate::cast_semantics::classify("BitCast", &from_text, &to_text);
                let input = cast_input(class, &from_text, &to_text, ActualPosition::Borrowed);
                if !admit_pointer_cast_actual(input) {
                    return None;
                }
                if outermost_to.is_none() {
                    outermost_to = Some(to_text);
                }
                innermost_from = Some(from_text);
                node = operand;
            }
            _ => break,
        }
    }
    if let (Some(from_text), Some(to_text)) = (innermost_from, outermost_to) {
        let class = crate::cast_semantics::classify("BitCast", &from_text, &to_text);
        let composed = cast_input(class, &from_text, &to_text, ActualPosition::Borrowed);
        if !admit_cast_chain(CastChainInput {
            links_admitted: true,
            composed,
        }) {
            return None;
        }
    }
    Some(node)
}

/// Whether `value` is `P + n` or `P - n` with a pointer result: rule 14b's
/// offset form, and rule 14d's actual.
pub(crate) fn is_interior_offset(value: &Value) -> bool {
    kind(value) == "BinaryOperator"
        && matches!(value["opcode"].as_str(), Some("+") | Some("-"))
        && is_pointer(value)
}

/// Read `P ± n`: `P` a pointer-valued path read (or, at an actual only, a
/// plain pointer variable the closure proves never bound), `n` a scalar
/// value. The caller checks every root of the plan never bound.
pub(crate) fn read_interior_offset(
    reader: &mut Reader<'_>,
    value: &Value,
    actual: bool,
    never_bound: &dyn Fn(&str) -> bool,
) -> Option<()> {
    let [pointer, offset] = children(value) else {
        return None;
    };
    if !is_pointer(pointer) || !reader.scalar(offset) {
        return None;
    }
    let pointer = strip(pointer)?;
    let operand = match kind(pointer) {
        "MemberExpr" | "ArraySubscriptExpr" => OffsetOperand::Path,
        "UnaryOperator" if pointer["opcode"].as_str() == Some("*") => OffsetOperand::Path,
        "DeclRefExpr"
            if matches!(
                pointer["referencedDecl"]["kind"].as_str(),
                Some("VarDecl") | Some("ParmVarDecl")
            ) =>
        {
            OffsetOperand::Name(never_bound(pointer["referencedDecl"]["name"].as_str()?))
        }
        _ => OffsetOperand::Other,
    };
    if !offset_operand_admitted(operand, actual) {
        return None;
    }
    if operand == OffsetOperand::Path {
        reader.path(pointer, false, true)?;
    }
    reader.expression(offset)
}

/// The pointer operand of `P ± n`, as rules 14b and 14d read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OffsetOperand {
    /// A member, element or `*` path, read as a pointer-valued path read.
    Path,
    /// A plain pointer variable, with whether the closure proves it never
    /// bound.
    Name(bool),
    /// A cast, a call or anything else.
    Other,
}

/// Rule 14b reads a path operand; rule 14d, at an actual, also a plain
/// pointer variable the closure proves never bound: `out + n` is `out`'s
/// object, exactly as the plain actual `out` hands it.
pub(crate) fn offset_operand_admitted(operand: OffsetOperand, actual: bool) -> bool {
    match operand {
        OffsetOperand::Path => true,
        OffsetOperand::Name(never_bound) => actual && never_bound,
        OffsetOperand::Other => false,
    }
}

/// The table the Lean model mirrors: (operand, at an actual, admitted).
#[cfg(test)]
pub(crate) const OFFSET_VECTORS: &[(OffsetOperand, bool, bool)] = &[
    (OffsetOperand::Path, false, true),
    (OffsetOperand::Path, true, true),
    (OffsetOperand::Name(true), true, true),
    (OffsetOperand::Name(true), false, false),
    (OffsetOperand::Name(false), true, false),
    (OffsetOperand::Other, true, false),
    (OffsetOperand::Other, false, false),
];

impl StatementIndex {
    /// Shared helper building post-order [`ScalarCallEntry`] items for
    /// [`Self::scalar_call_statement`] and [`Self::scalar_call_return`].
    #[allow(clippy::too_many_arguments)]
    fn scalar_call_entries<'a, 'b>(
        &'b self,
        node: &'a Value,
        found: &[(&'a Value, bool)],
        bare_call: bool,
        reader: &Reader<'_>,
        never_bound: &'b dyn Fn(&str) -> bool,
        decisions: Option<&'b crate::consultation_decisions::Decisions>,
    ) -> Option<Vec<ScalarCallEntry<'a>>>
    where
        'a: 'b,
    {
        let mut entries = Vec::with_capacity(found.len());
        for &(call, has_nested) in found {
            let callee = direct_callee(call)?.to_owned();
            // Every call whose result is consumed by an outer call or scalar
            // expression must have a scalar C return type.
            if !(bare_call && std::ptr::eq(call, node))
                && (is_pointer(call) || !reader.scalar(call))
            {
                return None;
            }
            let (synthetic_args, arg_plans) = if has_nested {
                let mut synth = Vec::new();
                let mut plans = Vec::new();
                for arg in children(call).iter().skip(1) {
                    if !has_any_call(arg) {
                        let toks = self.node_tokens(arg)?;
                        let arg_line = self.node_line(arg)?;
                        synth.push(SyntheticArg::Plain(toks, arg_line));
                    } else {
                        let mut inner_calls = Vec::new();
                        calls(arg, &mut inner_calls);
                        let mut arg_reader = self.reader(never_bound).recording(decisions);
                        arg_reader.opaque_calls = inner_calls;
                        if arg_reader.scalar(arg) {
                            arg_reader.expression(arg)?;
                            plans.push(NestedArgPlan {
                                plan: arg_reader.plan,
                                pointer_valued: false,
                            });
                        } else {
                            let stripped = strip(arg)?;
                            if kind(stripped) == "UnaryOperator"
                                && stripped["opcode"].as_str() == Some("&")
                            {
                                arg_reader.address(stripped, true)?;
                            } else if is_interior_offset(stripped) {
                                read_interior_offset(&mut arg_reader, stripped, true, never_bound)?;
                            } else {
                                return None;
                            }
                            if !arg_reader.roots_admit(never_bound) {
                                return None;
                            }
                            plans.push(NestedArgPlan {
                                plan: arg_reader.plan,
                                pointer_valued: true,
                            });
                        }
                        synth.push(SyntheticArg::Placeholder);
                    }
                }
                (Some(synth), plans)
            } else {
                (None, Vec::new())
            };
            entries.push(ScalarCallEntry {
                node: call,
                callee,
                synthetic_args,
                arg_plans,
            });
        }
        Some(entries)
    }

    /// Rule 14a (amended by rule 67 and card AG1-TWO-BORROWED-CALLS): bounded
    /// multiple and nested `Borrowed`-only, `None`-result calls in a scalar
    /// statement or bare nested-call statement, ordered innermost-first.
    pub(crate) fn scalar_call_statement<'a>(
        &'a self,
        node: &'a Value,
        never_bound: &'a dyn Fn(&str) -> bool,
        decisions: Option<&'a crate::consultation_decisions::Decisions>,
    ) -> Option<ScalarCallReading<'a>> {
        let mut found = Vec::new();
        let mut depth = 0usize;
        calls_post_order(node, 0, &mut depth, &mut found);
        let bare_call = kind(node) == "CallExpr";
        if found.is_empty()
            || found.len() > MAX_SCALAR_CALLS
            || depth > MAX_CALL_DEPTH
            || (bare_call && found.len() < 2)
        {
            return None;
        }
        let mut reader = self.reader(never_bound).recording(decisions);
        if !scalar_statement_shape(node, &reader) {
            return None;
        }
        let entries =
            self.scalar_call_entries(node, &found, bare_call, &reader, never_bound, decisions)?;
        let plan = if bare_call {
            reader.plan
        } else {
            reader.opaque_calls = found.iter().map(|(call, _)| *call).collect();
            reader.statement(node)?;
            let plan = reader.plan;
            if plan.pointer_store.is_some() || plan.borrowed_destination || plan.readback.is_some()
            {
                return None;
            }
            plan
        };
        Some(ScalarCallReading {
            calls: entries,
            depth,
            bare_call,
            plan,
        })
    }

    /// Card **W43-RETURN-COMPOUND-CALL**: a compound scalar `return` expression
    /// holding bounded `Borrowed`-only, `None`-result calls alongside
    /// scalar-to-scalar casts and typed scalar reads (including union/member
    /// scalar reads such as `(int) d_len(s) - p->v.a`), ordered post-order
    /// (innermost-first). Pointer-typed expressions, pointer casts, indirect
    /// callees, pointer-returning callees, and conditionals/connectives return
    /// `None` (fail-closed).
    pub(crate) fn scalar_call_return<'a, 'b>(
        &'b self,
        node: &'a Value,
        never_bound: &'b dyn Fn(&str) -> bool,
        decisions: Option<&'b crate::consultation_decisions::Decisions>,
    ) -> Option<ScalarCallReading<'a>>
    where
        'a: 'b,
    {
        let mut found = Vec::new();
        let mut depth = 0usize;
        calls_post_order(node, 0, &mut depth, &mut found);
        if found.is_empty() || found.len() > MAX_SCALAR_CALLS || depth > MAX_CALL_DEPTH {
            return None;
        }
        let mut reader = self.reader(never_bound).recording(decisions);
        if is_pointer(node) || !reader.scalar(node) {
            return None;
        }
        let entries =
            self.scalar_call_entries(node, &found, false, &reader, never_bound, decisions)?;
        reader.opaque_calls = found.iter().map(|(call, _)| *call).collect();
        reader.expression(node)?;
        let plan = reader.plan;
        if plan.pointer_store.is_some() || plan.borrowed_destination || plan.readback.is_some() {
            return None;
        }
        Some(ScalarCallReading {
            calls: entries,
            depth,
            bare_call: false,
            plan,
        })
    }

    /// Rule 14b: a pointer local given an interior pointer of a path whose
    /// every root is never bound, read as the borrowed alias a pointer read
    /// binds.
    pub(crate) fn interior_pointer_statement(
        &self,
        node: &Value,
        never_bound: &dyn Fn(&str) -> bool,
        decisions: Option<&crate::consultation_decisions::Decisions>,
    ) -> Option<(StatementPlan, InteriorForm)> {
        let mut found = Vec::new();
        calls(node, &mut found);
        if !found.is_empty() {
            return None;
        }
        let (name, value) = match kind(node) {
            "DeclStmt" => {
                let [decl] = children(node) else {
                    return None;
                };
                if kind(decl) != "VarDecl" || !is_pointer(decl) {
                    return None;
                }
                let [value] = children(decl) else {
                    return None;
                };
                (decl["name"].as_str()?, value)
            }
            "BinaryOperator" if node["opcode"].as_str() == Some("=") => {
                let [destination, value] = children(node) else {
                    return None;
                };
                let destination = strip(destination)?;
                if kind(destination) != "DeclRefExpr"
                    || !is_pointer(destination)
                    || !matches!(
                        destination["referencedDecl"]["kind"].as_str(),
                        Some("VarDecl") | Some("ParmVarDecl")
                    )
                {
                    return None;
                }
                (destination["referencedDecl"]["name"].as_str()?, value)
            }
            _ => return None,
        };
        let mut reader = self.reader(never_bound).recording(decisions);
        let value = peel_interior_value(value, reader.scalar_typedefs())?;
        let form = match kind(value) {
            "UnaryOperator" if value["opcode"].as_str() == Some("&") => {
                reader.address(value, false)?;
                InteriorForm::Address
            }
            _ if is_interior_offset(value) => {
                read_interior_offset(&mut reader, value, false, never_bound)?;
                InteriorForm::Offset
            }
            _ => return None,
        };
        let mut plan = reader.plan;
        if plan.accesses == 0
            || plan.pointer_store.is_some()
            || !roots(&plan).iter().all(|root| never_bound(root))
        {
            return None;
        }
        plan.scalar.destination = Some(name.to_owned());
        plan.borrowed_destination = true;
        Some((plan, form))
    }
}

/// The shape table the Lean model mirrors: (statement shape, value form,
/// every root never bound, admitted by rule 14b).
#[cfg(test)]
pub(crate) const INTERIOR_VECTORS: &[(&str, &str, bool, bool)] = &[
    ("pointer-local", "address", true, true),
    ("pointer-local", "offset", true, true),
    ("pointer-local", "preserving-cast-address", true, true),
    ("pointer-local", "preserving-cast-offset", true, true),
    ("pointer-local", "address", false, false),
    ("pointer-local", "offset", false, false),
    ("pointer-local", "preserving-cast-address", false, false),
    ("pointer-local", "preserving-cast-offset", false, false),
    ("pointer-local", "call", true, false),
    ("pointer-local", "cast", true, false),
    ("member-place", "address", true, false),
    ("member-place", "preserving-cast-address", true, false),
    ("scalar-local", "address", true, false),
    ("scalar-local", "preserving-cast-address", true, false),
];

/// Rule 14b's decision on the table's terms.
#[cfg(test)]
pub(crate) fn interior_admitted(shape: &str, form: &str, roots_never_bound: bool) -> bool {
    shape == "pointer-local"
        && matches!(
            form,
            "address" | "offset" | "preserving-cast-address" | "preserving-cast-offset"
        )
        && roots_never_bound
}

/// Rule 14a's decision on a call's contract, amended by rule 67: (calls in
/// the value, every call's result is `None`, every declared position of every
/// call `Borrowed`, admitted). Rule 67 lifts rule 14a's one-call limit: any
/// positive number of sibling calls, each taking no custody.
#[cfg(test)]
pub(crate) const SCALAR_CALL_VECTORS: &[(usize, bool, bool, bool)] = &[
    (1, true, true, true),
    (0, true, true, false),
    (2, true, true, true),
    (3, true, true, true),
    (1, false, true, false),
    (1, true, false, false),
    (2, false, true, false),
    (2, true, false, false),
];

/// Rules 14a and 67's decision on the table's terms.
#[allow(dead_code)]
pub(crate) fn scalar_call_admitted(calls: usize, none_result: bool, all_borrowed: bool) -> bool {
    calls >= 1 && none_result && all_borrowed
}

/// Card AG1-TWO-BORROWED-CALLS: bounded multiple and nested call decision
/// mirrored in `QCore.ResidualAccessReadings.nestedScalarCallVectors`.
#[cfg(test)]
pub(crate) const NESTED_SCALAR_CALL_VECTORS: &[(usize, usize, bool, bool, bool, bool, bool)] = &[
    (1, 1, false, true, true, true, true),
    (0, 0, false, true, true, true, false),
    (2, 1, false, true, true, true, true),
    (2, 2, false, true, true, true, true),
    (2, 2, true, true, true, true, true),
    (1, 1, true, true, true, true, false),
    (16, 8, false, true, true, true, true),
    (17, 1, false, true, true, true, false),
    (2, 9, false, true, true, true, false),
    (2, 2, false, false, true, true, false),
    (2, 2, false, true, false, true, false),
    (2, 2, false, true, true, false, false),
    (2, 2, true, false, true, true, false),
    (2, 2, true, true, false, true, false),
    (2, 2, true, true, true, false, false),
];

/// Card AG1-TWO-BORROWED-CALLS: bounded decision for multiple and nested
/// `Borrowed`-only, `None`-result, custody-neutral calls.
pub(crate) fn nested_scalar_call_admitted(
    calls: usize,
    depth: usize,
    bare_call: bool,
    none_result: bool,
    all_borrowed: bool,
    custody_neutral: bool,
) -> bool {
    (1..=MAX_SCALAR_CALLS).contains(&calls)
        && depth <= MAX_CALL_DEPTH
        && (!bare_call || calls >= 2)
        && none_result
        && all_borrowed
        && custody_neutral
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::{CCompilerDialect, tokenize};
    use crate::typed_access_path::enter_source;

    #[test]
    fn the_decision_vectors_are_the_rust_decisions() {
        for (shape, form, never_bound, admitted) in INTERIOR_VECTORS {
            assert_eq!(interior_admitted(shape, form, *never_bound), *admitted);
        }
        for (operand, actual, admitted) in OFFSET_VECTORS {
            assert_eq!(offset_operand_admitted(*operand, *actual), *admitted);
        }
        for (calls, none_result, borrowed, admitted) in SCALAR_CALL_VECTORS {
            assert_eq!(
                scalar_call_admitted(*calls, *none_result, *borrowed),
                *admitted
            );
        }
        for &(calls, depth, bare, none_result, borrowed, neutral, admitted) in
            NESTED_SCALAR_CALL_VECTORS
        {
            assert_eq!(
                nested_scalar_call_admitted(calls, depth, bare, none_result, borrowed, neutral),
                admitted
            );
        }
    }

    fn with_node<T>(
        source: &str,
        statement: &str,
        body: impl FnOnce(&StatementIndex, &Value) -> T,
    ) -> T {
        let _scope = enter_source(source, CCompilerDialect::C11, None);
        let index = StatementIndex::read("f").expect("typed function");
        let wanted = tokenize(statement);
        let texts = wanted
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let node = index
            .statement_node(&texts, 1, &|| None)
            .expect("statement node");
        body(&index, node)
    }

    const S: &str = "struct V { char *base; long len; }; struct S { struct V *v; long n; char *buf; long off; struct V one; long *counts; }; long g(long *p); char *h(char *p); long outer_s(long x); void store_s(long *dst, long val); long two_s(long a, long b);";

    #[test]
    fn rule_14a_reads_one_scalar_call_and_the_rest() {
        let source = format!("{S} long f(struct S *s) {{ long d = g(&s->n) - s->off; return d; }}");
        with_node(&source, "long d = g(&s->n) - s->off", |index, node| {
            let never_bound = |_: &str| true;
            let reading = index
                .scalar_call_statement(node, &never_bound, None)
                .expect("one scalar call");
            assert_eq!(reading.calls.len(), 1);
            assert_eq!(reading.calls[0].callee, "g");
            assert_eq!(reading.depth, 1);
            assert!(!reading.bare_call);
            assert_eq!(reading.plan.scalar.bases, ["s"]);
            assert_eq!(reading.plan.scalar.destination.as_deref(), Some("d"));
        });
        // Rule 67: two sibling calls are each read opaque.
        let source = format!("{S} void f(struct S *s) {{ s->n = g(&s->n) + g(&s->off); }}");
        with_node(&source, "s->n = g(&s->n) + g(&s->off)", |index, node| {
            let never_bound = |_: &str| true;
            let reading = index
                .scalar_call_statement(node, &never_bound, None)
                .expect("two sibling calls");
            assert_eq!(reading.calls.len(), 2);
            assert_eq!(reading.depth, 1);
            assert!(!reading.bare_call);
            assert_eq!(reading.plan.scalar.bases, ["s"]);
        });
        // Card AG1-TWO-BORROWED-CALLS: a nested scalar call in a subscript is
        // read in post-order (inner first, then outer) with the outer argument's
        // address plan preserved.
        let source = format!("{S} void f(struct S *s) {{ s->n = g(&s->counts[g(&s->n)]); }}");
        with_node(&source, "s->n = g(&s->counts[g(&s->n)])", |index, node| {
            let never_bound = |_: &str| true;
            let reading = index
                .scalar_call_statement(node, &never_bound, None)
                .expect("nested scalar call in subscript");
            assert_eq!(reading.calls.len(), 2);
            assert_eq!(reading.depth, 2);
            assert!(!reading.bare_call);
            assert!(reading.calls[0].synthetic_args.is_none());
            assert!(reading.calls[1].synthetic_args.is_some());
            assert_eq!(reading.calls[1].arg_plans.len(), 1);
            assert!(reading.calls[1].arg_plans[0].pointer_valued);
            assert_eq!(reading.calls[1].arg_plans[0].plan.scalar.bases, ["s"]);
            // Bound root in &s->counts[...] stays refused fail-closed.
            let bound = |_: &str| false;
            assert!(index.scalar_call_statement(node, &bound, None).is_none());
        });
        // Card AG1-TWO-BORROWED-CALLS: nested scalar call `outer_s(g(&s->n))`
        // and bare nested call `store_s(&d->n, g(&s->n))`.
        let source = format!(
            "{S} void f(struct S *d, struct S *s) {{ \
             long y = outer_s(g(&s->n)); \
             store_s(&d->n, g(&s->n)); \
             store_s(&d->n, s->off); \
             long z = two_s(s->off + g(&s->n), outer_s(g(&d->n))); \
             (void)y; (void)z; }}"
        );
        with_node(&source, "long y = outer_s(g(&s->n))", |index, node| {
            let reading = index
                .scalar_call_statement(node, &|_| true, None)
                .expect("nested scalar decl");
            assert_eq!(reading.calls.len(), 2);
            assert_eq!(reading.calls[0].callee, "g");
            assert_eq!(reading.calls[1].callee, "outer_s");
            assert_eq!(reading.depth, 2);
            assert!(!reading.bare_call);
        });
        with_node(&source, "store_s(&d->n, g(&s->n))", |index, node| {
            let reading = index
                .scalar_call_statement(node, &|_| true, None)
                .expect("bare nested call statement");
            assert_eq!(reading.calls.len(), 2);
            assert_eq!(reading.calls[0].callee, "g");
            assert_eq!(reading.calls[1].callee, "store_s");
            assert_eq!(reading.depth, 2);
            assert!(reading.bare_call);
        });
        // A single bare call stays refused by rule 14a (W44 owns single calls).
        with_node(&source, "store_s(&d->n, s->off)", |index, node| {
            assert!(index.scalar_call_statement(node, &|_| true, None).is_none());
        });
        // Multiple nested calls + indirect scalar expression in an outer actual.
        with_node(
            &source,
            "long z = two_s(s->off + g(&s->n), outer_s(g(&d->n)))",
            |index, node| {
                let reading = index
                    .scalar_call_statement(node, &|_| true, None)
                    .expect("multi-nested call");
                assert_eq!(reading.calls.len(), 4);
                assert_eq!(reading.depth, 3);
                assert_eq!(
                    reading
                        .calls
                        .iter()
                        .map(|c| c.callee.as_str())
                        .collect::<Vec<_>>(),
                    ["g", "g", "outer_s", "two_s"]
                );
                // The first actual `s->off + g(&s->n)` kept its read of `s`.
                assert_eq!(reading.calls[3].arg_plans[0].plan.scalar.bases, ["s"]);
            },
        );
        // Negative fail-closed controls: pointer destination, pointer-returning
        // inner call, indirect callee (function pointer), and over-bound depth.
        let source = format!(
            "{S} void f(struct S *s, long (*fp)(long *)) {{ \
             char *p = h(s->buf); \
             long y = outer_s((long)h(s->buf)); \
             long w = fp(&s->n); \
             (void)p; (void)y; (void)w; }}"
        );
        with_node(&source, "char *p = h(s->buf)", |index, node| {
            assert!(index.scalar_call_statement(node, &|_| true, None).is_none());
        });
        with_node(
            &source,
            "long y = outer_s((long)h(s->buf))",
            |index, node| {
                assert!(index.scalar_call_statement(node, &|_| true, None).is_none());
            },
        );
        with_node(&source, "long w = fp(&s->n)", |index, node| {
            assert!(index.scalar_call_statement(node, &|_| true, None).is_none());
        });
    }

    #[test]
    fn rule_14b_reads_an_interior_pointer_of_a_never_bound_root() {
        let source = format!(
            "{S} void f(struct S *s) {{ struct V *v = &s->v[s->n]; char *p = s->buf + s->off; (void)v; (void)p; }}"
        );
        with_node(&source, "struct V *v = &s->v[s->n]", |index, node| {
            let (plan, form) = index
                .interior_pointer_statement(node, &|_| true, None)
                .expect("an interior address");
            assert_eq!(form, InteriorForm::Address);
            assert!(plan.borrowed_destination);
            assert_eq!(plan.scalar.destination.as_deref(), Some("v"));
            assert!(
                index
                    .interior_pointer_statement(node, &|_| false, None)
                    .is_none()
            );
        });
        with_node(&source, "char *p = s->buf + s->off", |index, node| {
            let (_, form) = index
                .interior_pointer_statement(node, &|_| true, None)
                .expect("an interior offset");
            assert_eq!(form, InteriorForm::Offset);
        });
        let source = format!(
            "{S} void f(struct S *s) {{ long *c = &s->counts[0]; struct V *o = &s->one; char **q = &s->buf; (void)c; (void)o; (void)q; }}"
        );
        with_node(&source, "struct V *o = &s->one", |index, node| {
            assert!(
                index
                    .interior_pointer_statement(node, &|_| true, None)
                    .is_some()
            );
        });
        // The address of a pointer member is refused (rule 10n(1)'s type test).
        with_node(&source, "char **q = &s->buf", |index, node| {
            assert!(
                index
                    .interior_pointer_statement(node, &|_| true, None)
                    .is_none()
            );
        });
    }

    #[test]
    fn rule_14b_reads_identity_preserving_pointer_casts_and_refuses_others() {
        let extra =
            "typedef unsigned char u8_t; struct Other { int x; }; union U { int x; char *p; };";
        // Positive: explicit byte-view cast around element address (assignment and declaration),
        // implicit byte-view cast to void *, explicit qualifier cast on interior offset,
        // and valid composed cast chain (char * -> void * -> unsigned char *).
        let source = format!(
            "{S} {extra} void f(struct S *s, char *map, __SIZE_TYPE__ off) {{ \
             u8_t *buffer; buffer = (u8_t *)&map[off]; \
             u8_t *decl = (u8_t *)&map[off]; \
             void *vp = &s->one; \
             const char *cp = (const char *)(s->buf + s->off); \
             u8_t *chained = (u8_t *)(void *)&map[off]; \
             (void)buffer; (void)decl; (void)vp; (void)cp; (void)chained; }}"
        );
        with_node(&source, "buffer = (u8_t *)&map[off]", |index, node| {
            let (plan, form) = index
                .interior_pointer_statement(node, &|_| true, None)
                .expect("cast of element address assignment");
            assert_eq!(form, InteriorForm::Address);
            assert!(plan.borrowed_destination);
            assert_eq!(plan.scalar.destination.as_deref(), Some("buffer"));
            assert_eq!(plan.scalar.bases, ["map"]);
            // Bound root stays refused fail-closed.
            assert!(
                index
                    .interior_pointer_statement(node, &|_| false, None)
                    .is_none()
            );
        });
        with_node(&source, "u8_t *decl = (u8_t *)&map[off]", |index, node| {
            let (plan, form) = index
                .interior_pointer_statement(node, &|_| true, None)
                .expect("cast of element address declaration");
            assert_eq!(form, InteriorForm::Address);
            assert!(plan.borrowed_destination);
            assert_eq!(plan.scalar.destination.as_deref(), Some("decl"));
        });
        with_node(&source, "void *vp = &s->one", |index, node| {
            let (plan, form) = index
                .interior_pointer_statement(node, &|_| true, None)
                .expect("implicit byte-view cast to void *");
            assert_eq!(form, InteriorForm::Address);
            assert!(plan.borrowed_destination);
            assert_eq!(plan.scalar.destination.as_deref(), Some("vp"));
        });
        with_node(
            &source,
            "const char *cp = (const char *)(s->buf + s->off)",
            |index, node| {
                let (plan, form) = index
                    .interior_pointer_statement(node, &|_| true, None)
                    .expect("qualifier cast on interior offset");
                assert_eq!(form, InteriorForm::Offset);
                assert!(plan.borrowed_destination);
                assert_eq!(plan.scalar.destination.as_deref(), Some("cp"));
            },
        );
        with_node(
            &source,
            "u8_t *chained = (u8_t *)(void *)&map[off]",
            |index, node| {
                let (plan, form) = index
                    .interior_pointer_statement(node, &|_| true, None)
                    .expect("composed byte-view cast chain");
                assert_eq!(form, InteriorForm::Address);
                assert!(plan.borrowed_destination);
                assert_eq!(plan.scalar.destination.as_deref(), Some("chained"));
            },
        );

        // Negative fail-closed controls: punned cast, punned cast laundered through void *,
        // volatile cast, union pointer cast, function pointer cast, slot address under cast,
        // plain-variable offset under cast, cast on inner offset operand, integer-to-pointer cast,
        // member destination, and call under cast.
        let refused_source = format!(
            "{S} {extra} void f(struct S *s, char *map, __SIZE_TYPE__ off) {{ \
             int *punned = (int *)&s->one; \
             struct Other *laundered = (struct Other *)(void *)&s->one; \
             volatile u8_t *vol = (volatile u8_t *)&map[off]; \
             union U *un = (union U *)&map[off]; \
             void (*fn_p)(void) = (void (*)(void))&map[off]; \
             void *slot = (void *)&s->buf; \
             u8_t *var_off = (u8_t *)(map + off); \
             char *inner_cast = (char *)s->v + s->n; \
             u8_t *int_ptr = (u8_t *)0x1000; \
             s->buf = (char *)&map[off]; \
             u8_t *call_cast = (u8_t *)h(s->buf); \
             (void)punned; (void)laundered; (void)vol; (void)un; (void)fn_p; \
             (void)slot; (void)var_off; (void)inner_cast; (void)int_ptr; (void)call_cast; }}"
        );
        for stmt in [
            "int *punned = (int *)&s->one",
            "struct Other *laundered = (struct Other *)(void *)&s->one",
            "volatile u8_t *vol = (volatile u8_t *)&map[off]",
            "union U *un = (union U *)&map[off]",
            "void (*fn_p)(void) = (void (*)(void))&map[off]",
            "void *slot = (void *)&s->buf",
            "u8_t *var_off = (u8_t *)(map + off)",
            "char *inner_cast = (char *)s->v + s->n",
            "u8_t *int_ptr = (u8_t *)0x1000",
            "s->buf = (char *)&map[off]",
            "u8_t *call_cast = (u8_t *)h(s->buf)",
        ] {
            with_node(&refused_source, stmt, |index, node| {
                assert!(
                    index
                        .interior_pointer_statement(node, &|_| true, None)
                        .is_none(),
                    "must refuse fail-closed: {stmt}"
                );
            });
        }
    }
}
