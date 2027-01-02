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

//! Card **FB-LEDGER-LOOP-SITES** (gateway rule 92, route T): the region
//! import of one safe intrusive-list iteration's body.
//!
//! Route T's product is a finite set of whole paths, so it refuses every
//! general loop by name (rule 11l, CG27). This module does not change that.
//! It is a separate entry, asked for only by rule 92
//! (`ledger_loop::import_ledger_iteration`), that reads **one iteration** of
//! a recognised list loop as a region and reports, for each of the region's
//! paths, whether it leaves the loop. It neither unrolls the loop nor bounds
//! it: the consumer composes the iterations (rule 92: a transition only on a
//! path that leaves the loop, so the loop changes the ledger at most once).
//!
//! **The recognised function.** A `void` function whose body is only
//! declarations without initialisers (one local each), then one `for`, then
//! nothing. The `for` is the Monkey/CFL safe iteration as Clang reads its
//! expansion, `for (C = (H)->next, N = C->next; C != (H); C = N, N =
//! C->next)`: `C` and `N` are distinct locals of one list-node pointer type
//! (the type of `next`), and both `H` are the same head built only from a
//! parameter, `->`/`.` member accesses and `&` (rule 5l(1)'s head family, on
//! the typed AST). The loop body's first statement binds the element: `E =
//! ({ const typeof(..) *__mptr = (C); (T *)((char *)__mptr -
//! __builtin_offsetof(T, F)); })` with `E` a third local of type `T *` (rule
//! 5l(2)'s `container_of` over the active cursor).
//!
//! **The region.** The rest of the loop body, read by route T's ordinary
//! importer under the consumer's node admission and a control admission
//! listing only `break` ([`LIST_ITERATION_CONTROL`]), with the function's
//! parameters and `E` as one more parameter: the element is untracked list
//! memory, as rule 5l binds it. A path whose `break` is pending at the end
//! of the region (or that ends in a nonreturning call) **leaves** the loop;
//! one that falls off the end **continues** to the next iteration. Since the
//! loop is the function's last statement and the function returns `void`, a
//! leaving path then returns.
//!
//! **Refused by name** (fail-closed; the function stays `Unknown`): any
//! other function shape or header (the plain iteration, the `prev` forms, a
//! head through a call or a local), any statement before the loop with an
//! initialiser or an effect, any statement after it; in the region, any use
//! of `C` or `N` (the saved successor handed on or unlinked), an assignment,
//! increment or address of `E` or of the head's parameter, a store to a
//! member of a list node (the list's links), the head handed to a call, a
//! `return`, and everything route T refuses (a nested loop is a back-edge,
//! `continue`, `goto` and `switch` are not admitted).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{
    ControlAdmission, Importer, NodeAdmission, Path, SourceExpression, SourceImportProfile,
    SourceOperation, SourcePath, SourceSummary, array_types, c_type, check_path_symbols,
    control::{self, Jump},
    enum_constants, execute, normalize_result_type, ordering, selected_fields, value,
};
use crate::legacy_c::{C11TranslationUnit, validate_unrestricted_c11};
use crate::typed_c_ast::{children, function_ast, kind};

/// The control forms an iteration region admits: only `break`, which leaves
/// the loop (or a `do … while (0)` inside the body, which takes it).
pub const LIST_ITERATION_CONTROL: ControlAdmission =
    ControlAdmission::new("rule 92 list iteration region", &["break"]);

/// One iteration of a recognised safe list loop, read as a region. The
/// summary's paths are the region's, not the function's: path `i` leaves
/// the loop exactly when `exits()[i]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListIteration {
    iteration: SourceSummary,
    exits: Vec<bool>,
    element: usize,
}

impl ListIteration {
    /// The region's paths. The function's parameters keep their indices; the
    /// element is the parameter [`Self::element`].
    pub fn iteration(&self) -> &SourceSummary {
        &self.iteration
    }

    /// Per region path: whether it leaves the loop.
    pub fn exits(&self) -> &[bool] {
        &self.exits
    }

    /// The parameter index the element is read as.
    pub fn element(&self) -> usize {
        self.element
    }
}

fn refusal(what: &str) -> String {
    format!("list iteration region: {what}")
}

/// Import `function`'s one safe list iteration as a region, under
/// `admission` and [`LIST_ITERATION_CONTROL`], with route T's ordering
/// reading over the getter bodies in `unit` and `bodies` (rule 92's import).
pub fn import_list_iteration(
    unit: &C11TranslationUnit<'_>,
    source_revision: &str,
    function: &str,
    profile: &SourceImportProfile<'_>,
    admission: &NodeAdmission,
    bodies: &[&C11TranslationUnit<'_>],
) -> Result<ListIteration, String> {
    admission.validate()?;
    LIST_ITERATION_CONTROL.validate()?;
    crate::c_frontend_identity::CTargetIdentity::admit_flags(
        unit.preprocessor_options
            .iter()
            .filter_map(|option| match option {
                crate::legacy_c::CPreprocessorOption::FrontendFlag(flag) => Some(flag),
                _ => None,
            }),
    )?;
    let source = validate_unrestricted_c11(unit).map_err(|error| error.to_string())?;
    let fields = selected_fields(&source, unit, profile.records)?;
    let mut ast = function_ast(&source, unit, function)?;
    if let Some(refusal) = crate::c_frontend_identity::typed_source_refusal(unit.dialect, &ast) {
        return Err(refusal);
    }
    normalize_result_type(&mut ast, &source, unit)?;
    let constants = enum_constants(&ast, &source, unit)?;
    let arrays = array_types(&ast, &source, unit)?;
    let getters = ordering::prove_getters(&source, unit, bodies, &[&ast]);
    let shape = recognise(&ast)?;
    let expected = profile
        .signature_constraints
        .iter()
        .find(|(name, _, _)| *name == function);
    let signature = c_type(&ast)?;
    if ast["variadic"] == true
        || signature.split('(').next().map(str::trim) != Some("void")
        || expected.is_some_and(|(_, result, _)| *result != "void")
    {
        return Err(refusal("the function does not return `void`"));
    }
    let mut importer = Importer {
        function,
        admission,
        control: &LIST_ITERATION_CONTROL,
        labels: BTreeSet::new(),
        fields: &fields,
        constants: &constants,
        allowed_calls: expected.map(|_| profile.restricted_calls),
        sizeof_types: profile.sizeof_types,
        arrays: &arrays,
        locals: BTreeSet::new(),
        nodes: 0,
    };
    let element = shape.parameters.len();
    let mut path = Path {
        next_local: element + 1,
        getters: std::rc::Rc::new(getters),
        ..Path::default()
    };
    if expected.is_some_and(|(_, _, types)| types.len() != shape.parameters.len()) {
        return Err("unmodeled function parameters/attributes".into());
    }
    for (index, parameter) in shape.parameters.iter().enumerate() {
        if kind(parameter) != "ParmVarDecl" || !children(parameter).is_empty() {
            return Err("unmodeled callback parameter".into());
        }
        let id = parameter["id"].as_str().ok_or("missing parameter ID")?;
        let ty = c_type(parameter)?;
        if expected.map_or_else(
            || !(ty.ends_with('*') || matches!(ty.as_str(), "int" | "unsigned int" | "long")),
            |(_, _, types)| ty != types[index],
        ) {
            return Err("callback parameter type outside selected Unix profile".into());
        }
        importer.locals.insert(id.to_owned());
        path.locals.insert(
            id.to_owned(),
            (
                index,
                ty.clone(),
                Some(value(ty, SourceExpression::Parameter { index })),
            ),
        );
    }
    importer.locals.insert(shape.element.clone());
    path.locals.insert(
        shape.element.clone(),
        (
            element,
            shape.element_type.clone(),
            Some(value(
                shape.element_type.clone(),
                SourceExpression::Parameter { index: element },
            )),
        ),
    );
    let statement = importer.statement(&shape.region, 0)?;
    let mut paths = Vec::new();
    let mut exits = Vec::new();
    for mut path in execute(&statement, vec![path])? {
        let leaves = match path.jump.take() {
            Some(Jump::Break) => true,
            Some(other) => return Err(control::untaken(&other)),
            None if path.returned => return Err(refusal("a `return` inside the iteration")),
            None => path.terminated,
        };
        if path.terminated {
            path.push(SourceOperation::Terminate)?;
        } else if leaves {
            // The loop is the last statement of a `void` function.
            path.push(SourceOperation::Return)?;
        }
        let path = SourcePath {
            operations: path.operations,
        };
        check_path_symbols(&path)?;
        LIST_ITERATION_CONTROL.check_local_lifetimes(&path)?;
        paths.push(path);
        exits.push(leaves);
    }
    Ok(ListIteration {
        iteration: SourceSummary {
            function: function.into(),
            source_revision: source_revision.into(),
            signature,
            paths,
            profile_assumptions: BTreeMap::new(),
        },
        exits,
        element,
    })
}

/// What [`recognise`] found.
struct Shape {
    parameters: Vec<Value>,
    /// The element local's Clang declaration ID and type.
    element: String,
    element_type: String,
    /// The loop body without the element binding.
    region: Value,
}

fn is_absent(node: &Value) -> bool {
    node.is_null() || node.as_object().is_some_and(serde_json::Map::is_empty)
}

/// Strip implicit casts and parentheses.
fn strip(mut node: &Value) -> &Value {
    while matches!(kind(node), "ImplicitCastExpr" | "ParenExpr") && children(node).len() == 1 {
        node = &children(node)[0];
    }
    node
}

/// Strip implicit and explicit casts and parentheses.
fn strip_casts(mut node: &Value) -> &Value {
    while matches!(
        kind(node),
        "ImplicitCastExpr" | "ParenExpr" | "CStyleCastExpr"
    ) && children(node).len() == 1
    {
        node = &children(node)[0];
    }
    node
}

/// The declaration a (stripped) reference names, with its kind.
fn reference(node: &Value) -> Option<(&str, &str)> {
    let node = strip(node);
    (kind(node) == "DeclRefExpr").then_some(())?;
    let declaration = &node["referencedDecl"];
    Some((declaration["id"].as_str()?, declaration["kind"].as_str()?))
}

fn references_local(node: &Value, local: &str) -> bool {
    reference(node).is_some_and(|(id, _)| id == local)
}

/// `L = R`.
fn assignment(node: &Value) -> Option<(&Value, &Value)> {
    match (kind(node), children(node)) {
        ("BinaryOperator", [left, right]) if node["opcode"] == "=" => Some((left, right)),
        _ => None,
    }
}

/// `A , B`.
fn comma(node: &Value) -> Option<(&Value, &Value)> {
    match (kind(node), children(node)) {
        ("BinaryOperator", [left, right]) if node["opcode"] == "," => Some((left, right)),
        _ => None,
    }
}

/// `B->next`: the base.
fn next_of(node: &Value) -> Option<&Value> {
    let node = strip(node);
    match (kind(node), children(node)) {
        ("MemberExpr", [base]) if node["name"] == "next" && node["isArrow"] == true => Some(base),
        _ => None,
    }
}

/// A head built only from a parameter, member accesses and `&`, in a
/// canonical spelling, with the parameter's declaration ID.
fn head(node: &Value) -> Option<(String, String)> {
    let node = strip(node);
    match (kind(node), children(node)) {
        ("DeclRefExpr", _) => {
            let (id, declared) = reference(node)?;
            (declared == "ParmVarDecl").then(|| (format!("parameter {id}"), id.to_owned()))
        }
        ("MemberExpr", [base]) => {
            let (spelling, root) = head(base)?;
            let link = if node["isArrow"] == true { "->" } else { "." };
            Some((
                format!("({spelling}){link}{}", node["name"].as_str()?),
                root,
            ))
        }
        ("UnaryOperator", [operand]) if node["opcode"] == "&" => {
            let (spelling, root) = head(operand)?;
            Some((format!("&({spelling})"), root))
        }
        _ => None,
    }
}

fn walk<'v>(
    node: &'v Value,
    visit: &mut dyn FnMut(&'v Value) -> Result<(), String>,
) -> Result<(), String> {
    visit(node)?;
    for child in children(node) {
        walk(child, visit)?;
    }
    Ok(())
}

/// Recognise the function shape and the element binding; see the module
/// documentation.
fn recognise(ast: &Value) -> Result<Shape, String> {
    let Some((body, parameters)) = children(ast).split_last() else {
        return Err("missing function body".into());
    };
    if kind(body) != "CompoundStmt" {
        return Err("missing function body".into());
    }
    let statements = children(body);
    let Some(position) = statements
        .iter()
        .position(|statement| kind(statement) != "DeclStmt")
    else {
        return Err(refusal("the function has no loop"));
    };
    let (declarations, rest) = statements.split_at(position);
    let [for_statement] = rest else {
        return Err(refusal(
            "the function is not declarations then one loop as its last statement",
        ));
    };
    let mut locals = BTreeMap::new();
    for declaration in declarations {
        match children(declaration) {
            [variable]
                if kind(variable) == "VarDecl"
                    && variable.get("storageClass").is_none()
                    && children(variable).is_empty() =>
            {
                locals.insert(
                    variable["id"].as_str().ok_or("missing declaration ID")?,
                    c_type(variable)?,
                );
            }
            _ => {
                return Err(refusal(
                    "a declaration before the loop has an initialiser or declares more than one local",
                ));
            }
        }
    }
    let [init, variable, condition, increment, loop_body] = children(for_statement) else {
        return Err(refusal("the last statement is not a `for` loop"));
    };
    if kind(for_statement) != "ForStmt" || !is_absent(variable) {
        return Err(refusal("the last statement is not a `for` loop"));
    }
    let header = || {
        refusal(
            "the loop header is not the safe list iteration `for (C = (H)->next, N = C->next; C != (H); C = N, N = C->next)`",
        )
    };
    let local = |node: &Value| -> Option<String> {
        let (id, declared) = reference(node)?;
        (declared == "VarDecl" && locals.contains_key(id)).then(|| id.to_owned())
    };
    // init: C = (H)->next, N = C->next
    let (first, second) = comma(init).ok_or_else(header)?;
    let (cursor, start) = assignment(first).ok_or_else(header)?;
    let cursor = local(cursor).ok_or_else(header)?;
    let (head_spelling, head_root) = next_of(start).and_then(head).ok_or_else(header)?;
    let (saved, step) = assignment(second).ok_or_else(header)?;
    let saved = local(saved).ok_or_else(header)?;
    if cursor == saved || !next_of(step).is_some_and(|base| references_local(base, &cursor)) {
        return Err(header());
    }
    // condition: C != (H)
    match (kind(condition), children(condition)) {
        ("BinaryOperator", [left, right])
            if condition["opcode"] == "!="
                && references_local(left, &cursor)
                && head(right).is_some_and(|(spelling, _)| spelling == head_spelling) => {}
        _ => return Err(header()),
    }
    // increment: C = N, N = C->next
    let (first, second) = comma(increment).ok_or_else(header)?;
    let (left, right) = assignment(first).ok_or_else(header)?;
    let (left_next, right_next) = assignment(second).ok_or_else(header)?;
    if !(references_local(left, &cursor)
        && references_local(right, &saved)
        && references_local(left_next, &saved)
        && next_of(right_next).is_some_and(|base| references_local(base, &cursor)))
    {
        return Err(header());
    }
    let node_type = &locals[cursor.as_str()];
    // C, N and the `next` link share one list-node pointer type.
    if locals[saved.as_str()] != *node_type
        || !node_type.ends_with(" *")
        || c_type(strip(start)).ok().as_ref() != Some(node_type)
    {
        return Err(header());
    }
    let list_node = node_type.trim_end_matches(" *").to_owned();
    // body: { E = container_of(C); REGION }
    if kind(loop_body) != "CompoundStmt" {
        return Err(refusal("the loop body is not a block"));
    }
    let Some((binding, region_statements)) = children(loop_body).split_first() else {
        return Err(refusal("the loop body does not bind its element"));
    };
    let (element, element_type) = element_binding(binding, &cursor, &locals).ok_or_else(|| {
        refusal("the loop body's first statement is not the element binding `E = container_of(C)`")
    })?;
    if element == cursor || element == saved {
        return Err(refusal("the element is a cursor"));
    }
    for statement in region_statements {
        walk(statement, &mut |node| {
            region_check(
                node,
                (&cursor, &saved),
                (&element, &head_root),
                &head_spelling,
                &list_node,
            )
        })?;
    }
    let mut region = loop_body.clone();
    region["inner"] = Value::Array(region_statements.to_vec());
    Ok(Shape {
        parameters: parameters.to_vec(),
        element,
        element_type,
        region,
    })
}

/// `E = ({ const typeof(..) *__mptr = (C); (T *)((char *)__mptr -
/// __builtin_offsetof(T, F)); })` with `E` a local of type `T *`.
fn element_binding(
    binding: &Value,
    cursor: &str,
    locals: &BTreeMap<&str, String>,
) -> Option<(String, String)> {
    let (left, right) = assignment(binding)?;
    let (element, declared) = reference(left)?;
    let element_type = locals.get(element)?.clone();
    if declared != "VarDecl" || !element_type.ends_with(" *") {
        return None;
    }
    let expression = strip(right);
    let [compound] = children(expression) else {
        return None;
    };
    if kind(expression) != "StmtExpr" || kind(compound) != "CompoundStmt" {
        return None;
    }
    let [declaration, result] = children(compound) else {
        return None;
    };
    let [pointer] = children(declaration) else {
        return None;
    };
    let [initial] = children(pointer) else {
        return None;
    };
    if kind(declaration) != "DeclStmt"
        || kind(pointer) != "VarDecl"
        || !references_local(initial, cursor)
    {
        return None;
    }
    let pointer = pointer["id"].as_str()?;
    let cast = strip(result);
    let [difference] = children(cast) else {
        return None;
    };
    if kind(cast) != "CStyleCastExpr" || c_type(cast).ok()? != element_type {
        return None;
    }
    let difference = strip(difference);
    match (kind(difference), children(difference)) {
        ("BinaryOperator", [base, offset])
            if difference["opcode"] == "-"
                && reference(strip_casts(base)).is_some_and(|(id, _)| id == pointer)
                && kind(strip(offset)) == "OffsetOfExpr" =>
        {
            Some((element.to_owned(), element_type))
        }
        _ => None,
    }
}

/// One node of the region, against the lexical refusals in the module
/// documentation.
fn region_check(
    node: &Value,
    (cursor, saved): (&str, &str),
    (element, root): (&str, &str),
    head_spelling: &str,
    list_node: &str,
) -> Result<(), String> {
    if reference(node).is_some_and(|(id, _)| id == cursor || id == saved)
        && kind(node) == "DeclRefExpr"
    {
        return Err(refusal("the body uses the cursor or the saved successor"));
    }
    let target = match (kind(node), children(node)) {
        ("BinaryOperator", [left, _]) if node["opcode"] == "=" => Some(left),
        ("CompoundAssignOperator", [left, _]) => Some(left),
        ("UnaryOperator", [operand])
            if matches!(node["opcode"].as_str(), Some("++" | "--" | "&")) =>
        {
            Some(operand)
        }
        _ => None,
    };
    if let Some(target) = target {
        if reference(target).is_some_and(|(id, _)| id == element || id == root) {
            return Err(refusal(
                "the body assigns, increments or takes the address of the element or the head's parameter",
            ));
        }
        let place = strip(target);
        // A store, compound store or increment (not an address) of a member
        // of a list node.
        if (kind(node) != "UnaryOperator" || node["opcode"] != "&")
            && let ("MemberExpr", [base]) = (kind(place), children(place))
            && c_type(base).is_ok_and(|ty| ty == list_node || ty == format!("{list_node} *"))
        {
            return Err(refusal("the body stores to a list node's links"));
        }
    }
    if kind(node) == "CallExpr" {
        for argument in children(node).iter().skip(1) {
            walk(argument, &mut |inner| {
                if head(inner).is_some_and(|(spelling, _)| spelling == head_spelling) {
                    Err(refusal("the body hands the iterated list to a call"))
                } else {
                    Ok(())
                }
            })?;
        }
    }
    Ok(())
}
