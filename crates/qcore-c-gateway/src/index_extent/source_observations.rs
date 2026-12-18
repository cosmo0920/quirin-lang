// SPDX-License-Identifier: Apache-2.0

//! Source review on the prepared function-linker route. These observations identify
//! unresolved obligations for review. They are never an input to a custody verdict.

use super::{
    ANALYSIS_STACK, BoundsContracts, C11TranslationUnit, Shape, address_actual, analyze_function,
    callee_name, decl_ref, index_unit, kids, kind, offset_of, qual, selected_ast, shape, strip,
    target_facts,
};
use crate::legacy_c::{PreparedTranslationUnit, ResourceContracts};
use crate::loop_walk_order::{LoopKind, PassEnd, rejoins_pass};
use qcore_schemas::contract::ResourceParameterMode;
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ObservationKind {
    FixedArrayWrite,
    UninitializedCallArgument,
    SourceReviewUnavailable,
}

/// A reason the local source check cannot establish a write bound or an argument's
/// initialization. Absence of observations carries no clearance for either property.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SourceObservation {
    pub status: qcore_schemas::verdict::Verdict,
    pub kind: ObservationKind,
    pub site: String,
    pub message: String,
}

pub(crate) fn collect(
    prepared: &PreparedTranslationUnit,
    contracts: &ResourceContracts,
    primary: &str,
) -> Result<BTreeMap<String, Vec<SourceObservation>>, String> {
    let source = prepared
        .preprocessed_source()
        .map_err(ToString::to_string)?;
    let names = prepared.inventory().definitions();
    if names.is_empty() {
        return Ok(BTreeMap::new());
    }
    let unit = C11TranslationUnit {
        source,
        preprocessor_options: prepared.preprocessor_options().to_vec(),
        dialect: prepared.dialect(),
        ..Default::default()
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(ANALYSIS_STACK)
            .spawn_scoped(scope, || {
                let ast = selected_ast(source, &unit, &names.iter().cloned().collect())?;
                let index = index_unit(&ast);
                let mut target = None;
                let mut by_function = BTreeMap::new();
                let lines = std::iter::once(0)
                    .chain(source.match_indices('\n').map(|(offset, _)| offset + 1))
                    .collect::<Vec<_>>();
                for name in names {
                    let mut review = Review {
                        contracts,
                        witnesses: BTreeSet::new(),
                        guard_decls: BTreeMap::new(),
                        arrays: BTreeSet::new(),
                        writes: BTreeMap::new(),
                        observations: BTreeSet::new(),
                        goto_targets: BTreeMap::new(),
                        break_exit: None,
                        continue_exit: None,
                    };
                    let decl = index.functions.get(name);
                    let Some(body) =
                        decl.and_then(|decl| kids(decl).find(|n| kind(n) == "CompoundStmt"))
                    else {
                        by_function.insert(
                            name.clone(),
                            vec![SourceObservation {
                                status: qcore_schemas::verdict::Verdict::Unknown,
                                kind: ObservationKind::SourceReviewUnavailable,
                                site: primary.to_owned(),
                                message: format!("missing typed definition for {name}"),
                            }],
                        );
                        continue;
                    };
                    review.witnesses = protected_witnesses(body);
                    review.guard_decls = guard_decls(
                        decl.into_iter()
                            .flat_map(|decl| kids(decl))
                            .filter(|n| kind(n) == "ParmVarDecl"),
                        body,
                    );
                    review.walk(body, &mut State::default());
                    if !review.writes.is_empty() {
                        if target.is_none() {
                            target = Some(target_facts(&unit)?);
                        }
                        let bounds = analyze_function(
                            &index,
                            target.as_ref().expect("loaded target"),
                            &BoundsContracts::default(),
                            source,
                            name,
                        );
                        for access in bounds.accesses {
                            if access.kind != "element-access"
                                || access.actual == "in-bounds"
                                || access.actual.starts_with("excluded:")
                            {
                                continue;
                            }
                            if let Some(offset) = access.offset
                                && let Some(array) = review.writes.get(&offset)
                            {
                                review.observations.insert((
                                    offset,
                                    ObservationKind::FixedArrayWrite,
                                    format!("write to automatic array {array}: {}", access.actual),
                                ));
                            }
                        }
                    }
                    if !review.observations.is_empty() {
                        by_function.insert(
                            name.clone(),
                            review
                                .observations
                                .into_iter()
                                .map(|(offset, kind, message)| {
                                    let line = lines.partition_point(|start| *start <= offset);
                                    SourceObservation {
                                        status: qcore_schemas::verdict::Verdict::Unknown,
                                        kind,
                                        site: prepared.locations().site(line, primary),
                                        message,
                                    }
                                })
                                .collect(),
                        );
                    }
                }
                Ok(by_function)
            })
            .map_err(|error| format!("cannot start the source review: {error}"))?
            .join()
            .map_err(|_| "source review worker panicked".to_owned())?
    })
}

/// Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb): the locals of a
/// body that [`status_witness::admitted`](crate::status_witness::admitted)
/// keeps as status witnesses: automatic (a `VarDecl` with no storage class),
/// not `volatile`, and never the base of a `&` anywhere in the body. Nothing
/// but a statement naming such a variable can change it, and the walk reads
/// every such statement.
fn protected_witnesses(body: &Value) -> BTreeSet<String> {
    local_decls(std::iter::empty(), body)
        .into_iter()
        .filter(|(_, decl)| crate::status_witness::admitted(*decl))
        .map(|(id, _)| id)
        .collect()
}

/// Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS (rule 11rb, clause 3): the
/// declaration facts of every parameter and local a correlated guard may key
/// on. A parameter is an automatic object of the activation, so it is
/// admitted on the same terms as a local.
fn guard_decls<'a>(
    params: impl Iterator<Item = &'a Value>,
    body: &Value,
) -> BTreeMap<String, crate::status_witness::WitnessDecl> {
    local_decls(params, body)
}

/// The parameters (`params`, automatic) and local `VarDecl`s of a body, with
/// storage, qualifier and address-taken facts.
fn local_decls<'a>(
    params: impl Iterator<Item = &'a Value>,
    body: &Value,
) -> BTreeMap<String, crate::status_witness::WitnessDecl> {
    fn visit<'a>(
        node: &'a Value,
        locals: &mut BTreeMap<&'a str, (bool, bool)>,
        taken: &mut BTreeSet<&'a str>,
    ) {
        match kind(node) {
            "VarDecl" => {
                if let Some(id) = node["id"].as_str() {
                    locals.insert(
                        id,
                        (
                            node["storageClass"].as_str().is_none(),
                            qual(node).contains("volatile"),
                        ),
                    );
                }
            }
            "UnaryOperator" if node["opcode"] == "&" => {
                if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                    taken.insert(id);
                }
            }
            _ => {}
        }
        for child in crate::typed_c_ast::children(node) {
            visit(child, locals, taken);
        }
    }
    let (mut locals, mut taken) = (BTreeMap::new(), BTreeSet::new());
    for param in params {
        if let Some(id) = param["id"].as_str() {
            locals.insert(id, (true, qual(param).contains("volatile")));
        }
    }
    visit(body, &mut locals, &mut taken);
    locals
        .into_iter()
        .map(|(id, (automatic, volatile))| {
            (
                id.to_owned(),
                crate::status_witness::WitnessDecl {
                    automatic,
                    volatile,
                    address_taken: taken.contains(id),
                },
            )
        })
        .collect()
}

/// Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb): every variable a
/// statement may write: an assignment's, compound assignment's or
/// increment's variable, a variable whose address is taken, and a declared
/// variable.
fn assigned_ids(node: &Value, out: &mut BTreeSet<String>) {
    match kind(node) {
        "BinaryOperator" if node["opcode"] == "=" => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "CompoundAssignOperator" => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--" | "&")) => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "VarDecl" => {
            if let Some(id) = node["id"].as_str() {
                out.insert(id.to_owned());
            }
        }
        _ => {}
    }
    for child in crate::typed_c_ast::children(node) {
        assigned_ids(child, out);
    }
}

/// Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb): the walk reads a
/// loop body once, from the incoming state, so a status recorded before the
/// loop would reach a later pass although a statement of the loop rewrote its
/// witness. On loop entry, every status whose witness the loop's statements
/// (`parts`: condition, increment and body) may write is dropped. Card
/// SOURCE-REVIEW-GUARD-WITNESS-ALIAS (rule 11rb, clause 3): so is every
/// correlated guard whose base the loop may write.
fn drop_loop_written_statuses(parts: &[Value], state: &mut State) {
    let mut assigned = BTreeSet::new();
    for part in parts {
        assigned_ids(part, &mut assigned);
    }
    state
        .statuses
        .retain(|id, _| crate::status_witness::survives_loop_entry(assigned.contains(id)));
    state.guarded_init.retain(|(key, _), _| {
        crate::status_witness::survives_loop_entry(assigned.contains(&key.base_id))
    });
}

/// One call whose result a condition may test: its callee, the slots a
/// relational disposition may fill (by address), and, card
/// OUT-PARAM-ON-RETURN-INIT (rule 123), the variables a standing
/// return-correlated write fills, each exactly `&x`, with its relation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CallStatus {
    callee: String,
    relational: bool,
    outputs: Vec<(usize, String)>,
    written: Vec<(String, ReturnRelation)>,
}

/// Card OUT-PARAM-ON-RETURN-INIT (rule 123): the variable `x` of an actual
/// that is exactly `&x`, allowing only a qualification cast, so the callee's
/// pointee type is `x`'s own.
fn exact_address_actual(node: &Value) -> Option<&str> {
    let mut node = strip(node);
    while kind(node) == "ImplicitCastExpr" && node["castKind"] == "NoOp" {
        node = strip(kids(node).next()?);
    }
    if kind(node) == "UnaryOperator" && node["opcode"] == "&" {
        let (id, decl_kind, _) = decl_ref(kids(node).next()?)?;
        if decl_kind == "VarDecl" {
            return Some(id);
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct GuardKey {
    base_id: String,
    fields: Vec<String>,
    /// Some member of the path is reached through `->`.
    through_pointer: bool,
}

#[derive(Default, Clone)]
struct State {
    missing: BTreeMap<String, String>,
    /// A named call result and the slots that call received directly by address.
    statuses: BTreeMap<String, CallStatus>,
    /// Automatic variables definitely initialized whenever a pure guard
    /// predicate (`x` or `p->f`) holds with the recorded truth value.
    guarded_init: BTreeMap<(GuardKey, bool), BTreeSet<String>>,
    returned: bool,
}

impl State {
    fn join(&mut self, other: Self) {
        if self.returned {
            *self = other;
        } else if !other.returned {
            self.missing.extend(other.missing);
            self.statuses
                .retain(|id, sites| other.statuses.get(id) == Some(sites));
            self.guarded_init.retain(|key, vars| {
                let Some(other_vars) = other.guarded_init.get(key) else {
                    return false;
                };
                vars.retain(|id| other_vars.contains(id));
                !vars.is_empty()
            });
        }
    }

    fn forget_status(&mut self, id: &str) {
        self.statuses.remove(id);
        for status in self.statuses.values_mut() {
            status.outputs.retain(|(_, output)| output != id);
            status.written.retain(|(output, _)| output != id);
        }
    }

    fn invalidate_guard_base(&mut self, base_id: &str) {
        self.guarded_init
            .retain(|(key, _), _| key.base_id != base_id);
    }

    fn invalidate_pointer_guards(&mut self, base_id: &str) {
        self.guarded_init
            .retain(|(key, _), _| !(key.base_id == base_id && !key.fields.is_empty()));
    }
}

fn guard_path(node: &Value) -> Option<GuardKey> {
    let node = operand(node);
    if let Some((id, _, _)) = decl_ref(node) {
        return Some(GuardKey {
            base_id: id.to_owned(),
            fields: Vec::new(),
            through_pointer: false,
        });
    }
    if kind(node) == "MemberExpr"
        && let Some(field) = node["name"].as_str()
        && let Some(base) = kids(node).next()
        && let Some(mut key) = guard_path(base)
    {
        key.fields.push(field.to_owned());
        key.through_pointer |= node["isArrow"].as_bool().unwrap_or(true);
        return Some(key);
    }
    None
}

fn extract_guard(node: &Value) -> Option<(GuardKey, bool)> {
    let value = status_operand(node);
    if kind(value) == "UnaryOperator"
        && value["opcode"] == "!"
        && let Some(inner) = kids(value).next()
    {
        let (key, truth) = extract_guard(inner)?;
        return Some((key, !truth));
    }
    if kind(value) == "BinaryOperator"
        && let [left, right] = crate::typed_c_ast::children(value)
    {
        match value["opcode"].as_str() {
            Some("==") => {
                if signed_int_literal(right) == Some(0) || is_null_expr(right) {
                    return guard_path(left).map(|key| (key, false));
                }
                if signed_int_literal(left) == Some(0) || is_null_expr(left) {
                    return guard_path(right).map(|key| (key, false));
                }
                return None;
            }
            Some("!=") => {
                if signed_int_literal(right) == Some(0) || is_null_expr(right) {
                    return guard_path(left).map(|key| (key, true));
                }
                if signed_int_literal(left) == Some(0) || is_null_expr(left) {
                    return guard_path(right).map(|key| (key, true));
                }
                return None;
            }
            _ => return None,
        }
    }
    guard_path(value).map(|key| (key, true))
}

fn is_null_expr(node: &Value) -> bool {
    let node = operand(node);
    matches!(kind(node), "GNUNullExpr") || signed_int_literal(node) == Some(0)
}

fn lvalue_base_id(node: &Value) -> Option<&str> {
    let node = operand(node);
    if let Some((id, _, _)) = decl_ref(node) {
        return Some(id);
    }
    if matches!(
        kind(node),
        "MemberExpr" | "ArraySubscriptExpr" | "UnaryOperator"
    ) {
        return kids(node).next().and_then(lvalue_base_id);
    }
    None
}

struct Review<'a> {
    contracts: &'a ResourceContracts,
    /// Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS: [`protected_witnesses`]
    /// of the body.
    witnesses: BTreeSet<String>,
    /// Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS: [`guard_decls`] of the
    /// function.
    guard_decls: BTreeMap<String, crate::status_witness::WitnessDecl>,
    arrays: BTreeSet<String>,
    writes: BTreeMap<usize, String>,
    observations: BTreeSet<(usize, ObservationKind, String)>,
    goto_targets: BTreeMap<String, State>,
    break_exit: Option<State>,
    /// Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): the joined states
    /// of the `continue` statements of the innermost enclosing loop; they
    /// reach a `for`'s increment and a `while`'s or `do`'s condition.
    continue_exit: Option<State>,
}

/// The `break` and `continue` states of the enclosing loop, saved while an
/// inner loop collects its own.
struct SavedExits {
    break_exit: Option<State>,
    continue_exit: Option<State>,
}

fn signed_int_literal(node: &Value) -> Option<i64> {
    let node = strip(node);
    if kind(node) == "IntegerLiteral" {
        return node["value"].as_str()?.parse::<i64>().ok();
    }
    if kind(node) == "UnaryOperator"
        && let [inner] = crate::typed_c_ast::children(node)
    {
        let inner = strip(inner);
        if kind(inner) == "IntegerLiteral" {
            let value = inner["value"].as_str()?.parse::<i128>().ok()?;
            return match node["opcode"].as_str() {
                Some("-") => i64::try_from(-value).ok(),
                Some("+") => i64::try_from(value).ok(),
                _ => None,
            };
        }
    }
    None
}

fn flip_relation(op: RelationOp) -> RelationOp {
    match op {
        RelationOp::Eq => RelationOp::Eq,
        RelationOp::Ne => RelationOp::Ne,
        RelationOp::Lt => RelationOp::Gt,
        RelationOp::Le => RelationOp::Ge,
        RelationOp::Gt => RelationOp::Lt,
        RelationOp::Ge => RelationOp::Le,
    }
}

fn operand(node: &Value) -> &Value {
    let mut value = strip(node);
    while matches!(kind(value), "ImplicitCastExpr" | "CStyleCastExpr") {
        let Some(inner) = kids(value).next() else {
            break;
        };
        value = strip(inner);
    }
    value
}

fn out_mode(mode: Option<&ResourceParameterMode>) -> bool {
    matches!(mode, Some(ResourceParameterMode::Out { .. }))
}

/// Card OUT-PARAM-UNCONDITIONAL-WRITERS (`resource_written(p)`, contract
/// specification §C04.2): whether a declared unconditional plain write
/// initializes the local `&NAME` designates. Every fact is needed: the callee
/// is named directly (a cast or indirect callee has no declaration to read),
/// the declaration has no return-code classes, its arity matches the call,
/// the position is declared written, and the actual is the uncast address.
/// The Lean model is `QCore.SourceReviewObservations.writtenDischarges`, bound
/// by the `decision-vectors/1` rows of
/// `tests/vectors/source_review_written.vectors.json`.
const fn written_discharges(
    direct_callee: bool,
    plain_declaration: bool,
    arity_matches: bool,
    declared_written: bool,
    uncast_address: bool,
) -> bool {
    direct_callee && plain_declaration && arity_matches && declared_written && uncast_address
}

/// Card OUT-PARAM-UNCONDITIONAL-WRITERS: a `resource_written` position
/// initializes `NAME` only when the actual is `&NAME` itself (through
/// parentheses), with no conversion: the stored value then has `NAME`'s own
/// type and covers the whole object. A cast address may cover less.
fn uncast_address(node: &Value) -> bool {
    let node = strip(node);
    kind(node) == "UnaryOperator" && node["opcode"] == "&"
}

// Result classes compare the actual returned integer. A narrowing or sign-changing
// cast does not identify the same set of values.
fn status_operand(node: &Value) -> &Value {
    let node = strip(node);
    if kind(node) == "ImplicitCastExpr"
        && node["castKind"] == "LValueToRValue"
        && let Some(inner) = kids(node).next()
    {
        return strip(inner);
    }
    node
}

impl Review<'_> {
    fn walk(&mut self, node: &Value, state: &mut State) {
        let node_kind = kind(node);
        let children = crate::typed_c_ast::children(node);
        if node_kind == "LabelStmt" {
            if let Some(id) = node["declId"].as_str()
                && let Some(incoming) = self.goto_targets.remove(id)
            {
                state.join(incoming);
            }
            if state.returned {
                return;
            }
            // A label may be reached from another path or backward jump; drop
            // prior call-status and guard correlations conservatively.
            state.statuses.clear();
            state.guarded_init.clear();
            for child in children {
                self.walk(child, state);
            }
            return;
        }
        if state.returned {
            return;
        }
        match (node_kind, children) {
            ("UnaryExprOrTypeTraitExpr" | "OffsetOfExpr", _) => {}
            ("VarDecl", _) => {
                let Some(id) = node["id"].as_str() else {
                    return;
                };
                if matches!(node["storageClass"].as_str(), Some("static" | "extern")) {
                    return;
                }
                let ty = qual(node);
                if matches!(shape(&ty), Shape::Fixed { .. }) {
                    self.arrays.insert(id.to_owned());
                } else if node.get("init").is_none()
                    && matches!(shape(&ty), Shape::NotArray)
                    && (ty.contains('*') || !ty.starts_with("struct ") && !ty.starts_with("union "))
                    && let Some(name) = node["name"].as_str()
                {
                    state.missing.insert(id.to_owned(), name.to_owned());
                }
                for child in children {
                    self.walk(child, state);
                    self.save_status(id, status_operand(child), state);
                }
            }
            ("BinaryOperator", [left, right]) if node["opcode"] == "=" => {
                self.walk(right, state);
                self.walk(left, state);
                if let Some((id, _, _)) = decl_ref(left) {
                    state.missing.remove(id);
                    state.forget_status(id);
                    state.invalidate_guard_base(id);
                    self.save_status(id, status_operand(right), state);
                } else if let Some(base_id) = lvalue_base_id(left) {
                    state.invalidate_guard_base(base_id);
                }
                let lhs = strip(left);
                if kind(lhs) == "ArraySubscriptExpr"
                    && let [base, index] = crate::typed_c_ast::children(lhs)
                    && kind(operand(index)) != "IntegerLiteral"
                    && let Some((id, _, name)) = decl_ref(operand(base))
                    && self.arrays.contains(id)
                    && let Some(offset) = offset_of(lhs)
                {
                    self.writes.insert(offset, name.to_owned());
                }
            }
            ("BinaryOperator", [left, right])
                if matches!(node["opcode"].as_str(), Some("&&" | "||")) =>
            {
                self.walk(left, state);
                let mut rhs_state = state.clone();
                let rhs_truth = node["opcode"] == "&&";
                self.on_edge(left, rhs_truth, &mut rhs_state);
                self.walk(right, &mut rhs_state);
                state.join(rhs_state);
            }
            ("IfStmt", [condition, yes, rest @ ..]) => {
                self.walk(condition, state);
                let before_missing: BTreeSet<String> = state.missing.keys().cloned().collect();
                const SENTINEL: &str = "";
                let guard = self.keyed_guard(condition);
                if let Some((ref key, truth)) = guard {
                    // Sentinel marker: removed if `yes` or `no` mutates `key.base_id`.
                    // Non-empty set ensures nested `IfStmt` joins preserve the sentinel.
                    state
                        .guarded_init
                        .entry((key.clone(), truth))
                        .or_default()
                        .insert(SENTINEL.to_owned());
                    state
                        .guarded_init
                        .entry((key.clone(), !truth))
                        .or_default()
                        .insert(SENTINEL.to_owned());
                }
                let mut other = state.clone();
                let known = strip(condition)["value"]
                    .as_str()
                    .and_then(|v| v.parse::<i64>().ok());
                state.returned = known == Some(0);
                other.returned = known.is_some_and(|v| v != 0);
                self.on_edge(condition, true, state);
                self.on_edge(condition, false, &mut other);
                self.walk(yes, state);
                if let [no] = rest {
                    self.walk(no, &mut other);
                }
                let mut learned: Vec<((GuardKey, bool), BTreeSet<String>)> = Vec::new();
                if let Some((key, truth)) = guard {
                    let yes_guard_ok = state
                        .guarded_init
                        .get_mut(&(key.clone(), truth))
                        .is_some_and(|vars| vars.remove(SENTINEL));
                    let no_guard_ok = other
                        .guarded_init
                        .get_mut(&(key.clone(), !truth))
                        .is_some_and(|vars| vars.remove(SENTINEL));
                    if let Some(vars) = state.guarded_init.get_mut(&(key.clone(), !truth)) {
                        vars.remove(SENTINEL);
                    }
                    if let Some(vars) = other.guarded_init.get_mut(&(key.clone(), truth)) {
                        vars.remove(SENTINEL);
                    }
                    state.guarded_init.retain(|_, vars| !vars.is_empty());
                    other.guarded_init.retain(|_, vars| !vars.is_empty());
                    // Soundness: only record a correlated guard when NEITHER
                    // branch mutated the guard's base object.
                    if yes_guard_ok && no_guard_ok {
                        if !state.returned {
                            let inited: BTreeSet<String> = before_missing
                                .iter()
                                .filter(|id| !state.missing.contains_key(id.as_str()))
                                .cloned()
                                .collect();
                            if !inited.is_empty() {
                                learned.push(((key.clone(), truth), inited));
                            }
                        }
                        if !other.returned {
                            let inited: BTreeSet<String> = before_missing
                                .iter()
                                .filter(|id| !other.missing.contains_key(id.as_str()))
                                .cloned()
                                .collect();
                            if !inited.is_empty() {
                                learned.push(((key, !truth), inited));
                            }
                        }
                    }
                }
                state.join(other);
                for (k, vars) in learned {
                    state.guarded_init.entry(k).or_default().extend(vars);
                }
                state.guarded_init.retain(|_, vars| !vars.is_empty());
            }
            ("ReturnStmt", _) => {
                for child in children {
                    self.walk(child, state);
                }
                state.returned = true;
            }
            ("BreakStmt", _) => {
                if let Some(exit) = &mut self.break_exit {
                    exit.join(state.clone());
                } else {
                    self.break_exit = Some(state.clone());
                }
                state.returned = true;
            }
            ("ContinueStmt", _) => {
                // Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): the
                // state reaches the loop's next part (`rejoins_pass`).
                if let Some(exit) = &mut self.continue_exit {
                    exit.join(state.clone());
                } else {
                    self.continue_exit = Some(state.clone());
                }
                state.returned = true;
            }
            ("GotoStmt", _) => {
                if let Some(id) = node["targetLabelDeclId"].as_str() {
                    let snapshot = state.clone();
                    self.goto_targets
                        .entry(id.to_owned())
                        .and_modify(|existing| existing.join(snapshot.clone()))
                        .or_insert(snapshot);
                }
                state.returned = true;
            }
            ("ConditionalOperator", [test, yes, no]) => {
                self.walk(test, state);
                let mut other = state.clone();
                self.on_edge(test, true, state);
                self.on_edge(test, false, &mut other);
                self.walk(yes, state);
                self.walk(no, &mut other);
                state.join(other);
            }
            ("BinaryOperator", [left, right])
                if matches!(node["opcode"].as_str(), Some("&&" | "||")) =>
            {
                self.walk(left, state);
                let skipped = state.clone();
                self.on_edge(left, node["opcode"] == "&&", state);
                self.walk(right, state);
                state.join(skipped);
            }
            ("UnaryOperator", [left]) | ("CompoundAssignOperator", [left, _])
                if kind(node) == "CompoundAssignOperator"
                    || matches!(node["opcode"].as_str(), Some("++" | "--")) =>
            {
                for child in children {
                    self.walk(child, state);
                }
                if let Some((id, _, _)) = decl_ref(left) {
                    state.forget_status(id);
                }
                // Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS: a named write to a
                // guard's base forgets the guard, as an assignment does.
                if let Some(base_id) = lvalue_base_id(left) {
                    state.invalidate_guard_base(base_id);
                }
            }
            ("WhileStmt", [condition, body]) => {
                drop_loop_written_statuses(children, state);
                self.walk(condition, state);
                let incoming = state.clone();
                let saved = self.enter_loop();
                self.on_edge(condition, true, state);
                self.walk(body, state);
                let break_exit = self.leave_loop(LoopKind::While, saved, state);
                state.join(incoming);
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            ("DoStmt", [body, condition]) => {
                drop_loop_written_statuses(children, state);
                let saved = self.enter_loop();
                self.walk(body, state);
                // Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): a
                // `continue` reaches the condition, and so the exit.
                let break_exit = self.leave_loop(LoopKind::Do, saved, state);
                if !state.returned {
                    self.walk(condition, state);
                    self.on_edge(condition, false, state);
                }
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            // Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): a first pass
            // runs the initializer, the condition, the body and only then the
            // increment, so the walk reads them in that order. Clang keeps
            // every part, an absent one as an empty child.
            ("ForStmt", [init, condition_variable, condition, increment, body]) => {
                self.walk(init, state);
                // Rule 11rb: after the initializer, before the condition.
                drop_loop_written_statuses(&children[1..], state);
                // The initializer of a `for` loop always executes before the
                // first condition test (C11 §6.8.5.3), so variables initialized
                // there remain initialized after the loop even on zero passes.
                let after_init = state.clone();
                self.walk(condition_variable, state);
                self.walk(condition, state);
                // The state at the first condition test.
                let entry = state.clone();
                let saved = self.enter_loop();
                // A later pass starts after the increment. Reading it from the
                // entry state keeps every observation the condition-order walk
                // made there, and joining its result into the body's state
                // keeps every status and guard it may invalidate invalidated;
                // its writes reach no first pass, and the join keeps the
                // entry's missing set.
                let mut after_increment = entry.clone();
                self.walk(increment, &mut after_increment);
                state.join(after_increment);
                self.walk(body, state);
                // A fall-through or a `continue` reaches the increment; a
                // `break` skips it.
                let break_exit = self.leave_loop(LoopKind::For, saved, state);
                self.walk(increment, state);
                // The loop exits at a condition test; `after_init` preserves
                // `init`'s guaranteed initializations while keeping loop-body
                // status facts weakened.
                state.join(entry);
                state.join(after_init);
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            ("ForStmt", _) => {
                // Fail closed on a `for` whose parts cannot be told apart: the
                // function's row is `Unknown` whatever the walk reads after.
                self.observations.insert((
                    offset_of(node).unwrap_or(0),
                    ObservationKind::SourceReviewUnavailable,
                    "for statement without its five parts".to_owned(),
                ));
                let incoming = state.clone();
                state.statuses.clear();
                let saved = self.enter_loop();
                for child in children {
                    self.walk(child, state);
                }
                let break_exit = self.leave_loop(LoopKind::For, saved, state);
                state.join(incoming);
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            ("SwitchStmt", [condition, body]) => {
                self.walk(condition, state);
                if kind(body) != "CompoundStmt" {
                    let incoming = state.clone();
                    let saved_break = self.break_exit.take();
                    self.walk(body, state);
                    let break_exit = std::mem::replace(&mut self.break_exit, saved_break);
                    state.join(incoming);
                    if let Some(exit) = break_exit {
                        state.join(exit);
                    }
                } else {
                    let incoming = state.clone();
                    let saved_break = self.break_exit.take();
                    let mut branch = State {
                        returned: true,
                        ..State::default()
                    };
                    let mut has_default = false;
                    for stmt in crate::typed_c_ast::children(body) {
                        self.walk_switch_stmt(stmt, &incoming, &mut branch, &mut has_default);
                    }
                    let break_exit = std::mem::replace(&mut self.break_exit, saved_break);
                    let mut out = State {
                        returned: true,
                        ..State::default()
                    };
                    if !branch.returned {
                        out.join(branch);
                    }
                    if let Some(exit) = break_exit {
                        out.join(exit);
                    }
                    if !has_default {
                        out.join(incoming);
                    }
                    *state = out;
                }
            }
            ("WhileStmt" | "DoStmt", _) => {
                // Preserve the incoming possibility around a possibly skipped assignment.
                let incoming = state.clone();
                drop_loop_written_statuses(children, state);
                let saved = self.enter_loop();
                for child in children {
                    self.walk(child, state);
                }
                let kind = if node_kind == "DoStmt" {
                    LoopKind::Do
                } else {
                    LoopKind::While
                };
                let break_exit = self.leave_loop(kind, saved, state);
                state.join(incoming);
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            ("SwitchStmt", _) => {
                // A `continue` in a `switch` targets the enclosing loop.
                let incoming = state.clone();
                let saved_break = self.break_exit.take();
                for child in children {
                    self.walk(child, state);
                }
                let break_exit = std::mem::replace(&mut self.break_exit, saved_break);
                state.join(incoming);
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            ("CallExpr", [_, args @ ..]) => {
                let callee = callee_name(node);
                for (i, arg) in args.iter().enumerate() {
                    self.walk(arg, state);
                    if let Some((id, _, _)) = decl_ref(operand(arg))
                        && let Some(name) = state.missing.get(id)
                        && let Some(offset) = offset_of(arg)
                    {
                        let target = callee.as_deref().unwrap_or("indirect call");
                        self.observations.insert((offset, ObservationKind::UninitializedCallArgument,
                            format!("argument {} of {target}: initialization of automatic {name} is unproved", i + 1)));
                    }
                }
                for (i, arg) in args.iter().enumerate() {
                    if let Some((id, _, _)) = decl_ref(operand(arg)) {
                        state.invalidate_pointer_guards(id);
                    }
                    if let Some(id) = address_actual(arg) {
                        state.forget_status(id);
                        state.invalidate_guard_base(id);
                        let Some(name) = &callee else {
                            continue;
                        };
                        let plain = self.contracts.relational_contract(name).is_none();
                        if let Some(contract) = self.contracts.functions().get(name)
                            && plain
                            && contract.parameters.len() == args.len()
                            && out_mode(contract.parameters.get(i))
                        {
                            state.missing.remove(id);
                            continue;
                        }
                        // Card OUT-PARAM-UNCONDITIONAL-WRITERS: a written
                        // position stands in the function map or, beside a
                        // retention or slot clause (`resource_out_derived`),
                        // in the retaining table, whose custody it does not
                        // change. A retaining declaration its unit's body
                        // withdrew is not read.
                        let declared = self.contracts.functions().get(name).or_else(|| {
                            self.contracts
                                .retaining_contract(name)
                                .filter(|retaining| !retaining.references_withdrawn)
                                .map(|retaining| &retaining.contract)
                        });
                        if let Some(contract) = declared
                            && written_discharges(
                                true,
                                plain,
                                contract.parameters.len() == args.len(),
                                contract.writes_on_every_return(i),
                                uncast_address(arg),
                            )
                        {
                            state.missing.remove(id);
                        }
                    }
                }
            }
            _ => {
                for child in children {
                    self.walk(child, state);
                }
            }
        }
    }

    /// Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): start collecting
    /// a loop's own `break` and `continue` states.
    fn enter_loop(&mut self) -> SavedExits {
        SavedExits {
            break_exit: self.break_exit.take(),
            continue_exit: self.continue_exit.take(),
        }
    }

    /// Restore the enclosing loop's exits, join the `continue` states into
    /// `state` (the state the loop's next part is read from, per
    /// [`rejoins_pass`]) and return the `break` states, which skip it.
    fn leave_loop(
        &mut self,
        kind: LoopKind,
        saved: SavedExits,
        state: &mut State,
    ) -> Option<State> {
        let continue_exit = std::mem::replace(&mut self.continue_exit, saved.continue_exit);
        let break_exit = std::mem::replace(&mut self.break_exit, saved.break_exit);
        if let Some(exit) = continue_exit
            && rejoins_pass(kind, PassEnd::Continue)
        {
            state.join(exit);
        }
        break_exit
    }

    fn walk_switch_stmt(
        &mut self,
        node: &Value,
        incoming: &State,
        branch: &mut State,
        has_default: &mut bool,
    ) {
        match kind(node) {
            "CaseStmt" => {
                branch.join(incoming.clone());
                // Clang nests the labelled statement as the last child of CaseStmt.
                if let Some(sub) = crate::typed_c_ast::children(node).last() {
                    self.walk_switch_stmt(sub, incoming, branch, has_default);
                }
            }
            "DefaultStmt" => {
                *has_default = true;
                branch.join(incoming.clone());
                if let Some(sub) = crate::typed_c_ast::children(node).last() {
                    self.walk_switch_stmt(sub, incoming, branch, has_default);
                }
            }
            _ => self.walk(node, branch),
        }
    }

    /// Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS (rule 11rb, clause 3): a
    /// correlated guard is keyed only on a protected witness reached without
    /// a pointer ([`status_witness::guard_admitted`](crate::status_witness::guard_admitted));
    /// a file-scope or other undeclared base is not automatic.
    fn keyed_guard(&self, node: &Value) -> Option<(GuardKey, bool)> {
        extract_guard(node).filter(|(key, _)| {
            let decl = self.guard_decls.get(&key.base_id).copied().unwrap_or(
                crate::status_witness::WitnessDecl {
                    automatic: false,
                    volatile: false,
                    address_taken: false,
                },
            );
            crate::status_witness::guard_admitted(decl, key.through_pointer)
        })
    }

    fn call_outputs(&self, node: &Value) -> Option<CallStatus> {
        if kind(node) != "CallExpr" {
            return None;
        }
        let name = callee_name(node)?;
        let arguments = &crate::typed_c_ast::children(node)[1..];
        let relational = self.contracts.relational_contract(&name);
        if let Some(relational) = relational
            && (relational.withdrawn.is_some()
                || relational
                    .classes
                    .iter()
                    .any(|class| class.contract.parameters.len() != arguments.len()))
        {
            return None;
        }
        // Card OUT-PARAM-ON-RETURN-INIT (rule 123): a return-correlated write
        // counts only while its declaration stands at this arity, and only
        // at an actual that is exactly `&x`.
        let written = self
            .contracts
            .standing_written_on_return(&name, arguments.len())
            .unwrap_or_default()
            .iter()
            .filter_map(|fact| {
                let id = exact_address_actual(arguments.get(fact.parameter)?)?;
                Some((id.to_owned(), fact.relation))
            })
            .collect::<Vec<_>>();
        if relational.is_none() && written.is_empty() {
            return None;
        }
        Some(CallStatus {
            callee: name,
            relational: relational.is_some(),
            outputs: if relational.is_some() {
                arguments
                    .iter()
                    .enumerate()
                    .filter_map(|(i, arg)| address_actual(arg).map(|id| (i, id.to_owned())))
                    .collect()
            } else {
                Vec::new()
            },
            written,
        })
    }

    fn save_status(&self, id: &str, value: &Value, state: &mut State) {
        if let Some(outputs) = self.call_outputs(value) {
            state.statuses.insert(id.to_owned(), outputs);
        }
    }

    fn on_edge(&self, condition: &Value, truth: bool, state: &mut State) {
        let value = status_operand(condition);
        if kind(value) == "UnaryOperator" && value["opcode"] == "!" {
            if let Some(inner) = kids(value).next() {
                self.on_edge(inner, !truth, state);
            }
            return;
        }
        if kind(value) == "BinaryOperator"
            && let [left, right] = crate::typed_c_ast::children(value)
        {
            match value["opcode"].as_str() {
                Some("&&") if truth => {
                    self.on_edge(left, true, state);
                    self.on_edge(right, true, state);
                    return;
                }
                Some("||") if !truth => {
                    self.on_edge(left, false, state);
                    self.on_edge(right, false, state);
                    return;
                }
                Some("&&" | "||") => return,
                _ => {}
            }
        }
        if let Some((key, key_truth)) = self.keyed_guard(value) {
            let effective = if truth { key_truth } else { !key_truth };
            if let Some(vars) = state.guarded_init.get(&(key, effective)).cloned() {
                for id in vars {
                    state.missing.remove(&id);
                }
            }
        }
        let (status, relation) = match crate::typed_c_ast::children(value) {
            [left, right] if kind(value) == "BinaryOperator" => {
                let Some(op) = value["opcode"].as_str().and_then(RelationOp::from_c) else {
                    return;
                };
                if let Some(constant) = signed_int_literal(right) {
                    (status_operand(left), ReturnRelation::new(op, constant))
                } else if let Some(constant) = signed_int_literal(left) {
                    (
                        status_operand(right),
                        ReturnRelation::new(flip_relation(op), constant),
                    )
                } else {
                    return;
                }
            }
            _ => (value, ReturnRelation::new(RelationOp::Ne, 0)),
        };
        let status_node = if kind(status) == "BinaryOperator" && status["opcode"] == "=" {
            crate::typed_c_ast::children(status)
                .get(1)
                .map(status_operand)
                .unwrap_or(status)
        } else {
            status
        };
        // Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb): a call
        // tested where it stands is its own witness; a named status is read
        // only through a protected witness (loop entry already dropped one
        // the loop may rewrite).
        // Card OUT-PARAM-ON-RETURN-INIT (rule 123) reads the same witness:
        // every status reaching here is a direct call or a protected local.
        let result = self.call_outputs(status_node).or_else(|| {
            decl_ref(status_node)
                .filter(|(id, _, _)| self.witnesses.contains(*id))
                .and_then(|(id, _, _)| state.statuses.get(id).cloned())
        });
        let Some(status) = result else {
            return;
        };
        let edge = if truth { relation } else { relation.negated() };
        if status.relational
            && let Some(relational) = self.contracts.relational_contract(&status.callee)
            && let Some(contract) = relational.select(edge)
        {
            for (i, id) in &status.outputs {
                if out_mode(contract.parameters.get(*i)) {
                    state.missing.remove(id);
                }
            }
        }
        for (id, fact) in &status.written {
            let site = crate::return_correlated_write::WriteSite {
                stands: true,
                exact_actual: true,
                witness: true,
            };
            if !crate::return_correlated_write::missing_after(true, site, Some(edge), *fact) {
                state.missing.remove(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::{C11TranslationUnit, prepare_translation_unit};
    use qcore_schemas::contract::{ResourceFunctionContract, ResourceReturnMode};
    use qcore_schemas::relational_post::{ExitClass, RelationalContract, RelationalOrigin};

    fn observe(
        source: &str,
        contracts: &ResourceContracts,
    ) -> BTreeMap<String, Vec<SourceObservation>> {
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let prepared = prepare_translation_unit(&unit);
        collect(&prepared, contracts, "test.c").expect("source observations")
    }

    /// Card OUT-PARAM-UNCONDITIONAL-WRITERS: the shared `decision-vectors/1`
    /// rows (`QCore.SourceReviewObservations.writtenDischarges`).
    #[test]
    fn written_decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../../tests/vectors/source_review_written.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "source_review_written",
            |row| {
                written_discharges(
                    row.bool("direct_callee"),
                    row.bool("plain_declaration"),
                    row.bool("arity_matches"),
                    row.bool("declared_written"),
                    row.bool("uncast_address"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 32);
        harness.finish();
    }

    #[test]
    fn switch_and_do_while_prove_initialization_only_when_every_branch_writes() {
        let source = r#"
void sink(int x);

void switch_all_branches(int k) {
    int v;
    switch (k) {
        case 0: v = 1; break;
        case 1: v = 2; break;
        default: return;
    }
    sink(v);
}

void switch_missing_default(int k) {
    int v;
    switch (k) {
        case 0: v = 1; break;
        case 1: v = 2; break;
    }
    sink(v);
}

void switch_uninitialized_arm(int k) {
    int v;
    switch (k) {
        case 0: v = 1; break;
        default: break;
    }
    sink(v);
}

void do_while_writes(void) {
    int v;
    do { v = 7; } while (0);
    sink(v);
}

void do_while_early_break(int c) {
    int v;
    do {
        if (c) break;
        v = 7;
    } while (0);
    sink(v);
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(!obs.contains_key("switch_all_branches"), "{obs:?}");
        assert!(obs.contains_key("switch_missing_default"), "{obs:?}");
        assert!(obs.contains_key("switch_uninitialized_arm"), "{obs:?}");
        assert!(!obs.contains_key("do_while_writes"), "{obs:?}");
        assert!(obs.contains_key("do_while_early_break"), "{obs:?}");
    }

    #[test]
    fn negative_return_status_guard_clears_conditional_out_parameter() {
        let source = r#"
int fill(int *out);
void sink(int x);

void guarded_negative(void) {
    int v;
    int ret = fill(&v);
    if (ret == -1) return;
    sink(v);
}

void unguarded(void) {
    int v;
    int ret = fill(&v);
    (void)ret;
    sink(v);
}
"#;
        let mut contracts = ResourceContracts::default();
        let ok_contract = ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Out { nullable: false }],
            result: ResourceReturnMode::None,
            ..Default::default()
        };
        let err_contract = ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Borrowed],
            result: ResourceReturnMode::None,
            ..Default::default()
        };
        contracts.insert_relational(
            "fill",
            RelationalContract {
                classes: vec![
                    ExitClass {
                        relation: ReturnRelation::new(RelationOp::Ne, -1),
                        contract: ok_contract,
                    },
                    ExitClass {
                        relation: ReturnRelation::new(RelationOp::Eq, -1),
                        contract: err_contract,
                    },
                ],
                origin: RelationalOrigin::Declared,
                withdrawn: None,
            },
        );
        let obs = observe(source, &contracts);
        assert!(!obs.contains_key("guarded_negative"), "{obs:?}");
        assert!(obs.contains_key("unguarded"), "{obs:?}");
    }

    #[test]
    fn correlated_guard_and_short_circuit_prove_init_only_when_guard_unmutated() {
        let source = r#"
struct ctx { const char *limit; };
void sink(int x);
void mutate(struct ctx *c);

void correlated_ok(struct ctx *c, int other) {
    int current_size;
    int max_size;
    const char *limit = c->limit;
    if (limit) {
        max_size = 100;
        if (max_size <= 0) {
            return;
        }
        current_size = 10;
        if (current_size >= max_size) {
            return;
        }
    }
    sink(other);
    if (limit && current_size < max_size) {
        sink(current_size);
        sink(max_size);
    }
    if (limit) {
        sink(max_size);
    }
}

void correlated_through_pointer(struct ctx *c, int other) {
    int current_size;
    int max_size;
    if (c->limit) {
        max_size = 100;
        if (max_size <= 0) {
            return;
        }
        current_size = 10;
        if (current_size >= max_size) {
            return;
        }
    }
    sink(other);
    if (c->limit && current_size < max_size) {
        sink(current_size);
        sink(max_size);
    }
    if (c->limit) {
        sink(max_size);
    }
}

void correlated_unguarded_use(struct ctx *c) {
    int max_size;
    if (c->limit) {
        max_size = 100;
    }
    sink(max_size);
}

void correlated_mutated_by_call(struct ctx *c) {
    int max_size;
    if (c->limit) {
        max_size = 100;
    }
    mutate(c);
    if (c->limit) {
        sink(max_size);
    }
}

void correlated_mutated_in_else(int flag) {
    int x;
    if (flag) {
        x = 1;
    } else {
        flag = 1;
    }
    if (flag) {
        sink(x);
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("correlated_ok"),
            "expected correlated_ok clean, got {:?}",
            obs.get("correlated_ok")
        );
        // Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS: `sink(other)` may rewrite
        // `c->limit`, so the pointer-member guard is not keyed.
        assert!(
            obs.contains_key("correlated_through_pointer"),
            "a guard through `->` must stay Unknown"
        );
        assert!(
            obs.contains_key("correlated_unguarded_use"),
            "unguarded use must stay Unknown"
        );
        assert!(
            obs.contains_key("correlated_mutated_by_call"),
            "pointer passed to call must invalidate guard"
        );
        assert!(
            obs.contains_key("correlated_mutated_in_else"),
            "guard mutated in else branch must stay Unknown"
        );
    }

    #[test]
    fn for_init_proves_post_loop_use_while_body_only_init_stays_unproved() {
        let source = r#"
void sink(unsigned int v);
void for_init_ok(unsigned int n) {
    unsigned int j;
    for (j = 0; j < n; j++) {
        sink(j);
    }
    sink(j);
}
void for_body_only_unproved(unsigned int n) {
    unsigned int j;
    unsigned int k;
    for (j = 0; j < n; j++) {
        k = j;
    }
    sink(k);
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("for_init_ok"),
            "expected for_init_ok clean, got {:?}",
            obs.get("for_init_ok")
        );
        assert!(
            obs.contains_key("for_body_only_unproved"),
            "variable initialized only inside loop body must stay unproved"
        );
    }
}
