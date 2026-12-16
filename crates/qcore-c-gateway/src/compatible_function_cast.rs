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

//! Card **FQ-58** (follow-up CG22-CALLBACK-OPEN-ACTUALS, gateway rule 11p
//! amended): rule 11p's resolution reads Clang's implicit `BitCast` of an
//! unprototyped function designator to a pointer to a prototyped function
//! taking no parameters, and only that cast, as its designator.
//!
//! A K&R definition `static void f() { … }` has the type `void ()`: no
//! prototype. Passing `f` where `void (*)(void)` is expected (`pthread_once`'s
//! `init_routine`) makes Clang insert `ImplicitCastExpr <BitCast>` from
//! `void (*)()` to `void (*)(void)` above the decay. The cast changes the
//! pointer's type, never the function it designates (C11 6.3.2.3p8), so the
//! candidate is still `f`; a call through the converted pointer is defined
//! only when the two function types are compatible (6.3.2.3p8, 6.5.2.2p9).
//! This module admits the cast only when Clang's AST shows that compatibility
//! (6.7.6.3p15): the destination is `R (*)(void)` (a parameter type list with
//! no parameters and no ellipsis), the source is `R (*)()` with the same
//! return-type spelling, the designated function is **defined** in the unit,
//! and every file-scope declaration of it is `R ()` or `R (void)`. Then the
//! definition has an empty identifier list (or is the prototype itself), so
//! it agrees with the destination in the number of parameters (zero) and
//! there is no parameter to compare. Every other cast (a parameter list, an
//! ellipsis, a different return type, a function with no definition here, a
//! declaration with parameters, any other cast kind, any qualifier or
//! attribute in a spelling) keeps rule 11p's refusal (`implicit BitCast`).
//! An explicit cast stays [`crate::indirect_calls`]'s `Open::Cast`.
//!
//! The decision is [`admits`], bound to `QCore.CompatibleFunctionCast` by the
//! single-source vectors `tests/vectors/compatible_function_cast.vectors.json`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// The class of a function or pointer-to-function type spelling, as
/// `QCore.CompatibleFunctionCast.CastType` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CastType {
    /// `R (void)`: a parameter type list with no parameters.
    ZeroParamProto,
    /// `R (T, …)`: a parameter type list with parameters, no ellipsis.
    ProtoWithParams,
    /// A parameter type list ending in an ellipsis.
    VariadicProto,
    /// `R ()`: no parameter type list (an identifier list or none).
    NoProto,
    /// Any other spelling (a qualifier or attribute after the list, a
    /// function returning a function pointer or array, not a function).
    Other,
}

/// Every file-scope declaration of one function: the type spellings and
/// whether one of them is a definition.
#[derive(Clone, Debug, Default)]
pub(crate) struct FunctionDeclarations {
    types: BTreeSet<String>,
    defined: bool,
}

/// The file-scope function declarations of a unit, by name.
pub(crate) type FunctionFacts = BTreeMap<String, FunctionDeclarations>;

/// Collect one top-level declaration.
pub(crate) fn collect(node: &Value, facts: &mut FunctionFacts) {
    if kind(node) != "FunctionDecl" {
        return;
    }
    let Some(name) = node["name"].as_str() else {
        return;
    };
    let entry = facts.entry(name.to_owned()).or_default();
    entry.types.insert(spelling(node).to_owned());
    if children(node)
        .iter()
        .any(|child| kind(child) == "CompoundStmt")
    {
        entry.defined = true;
    }
}

fn spelling(node: &Value) -> &str {
    node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or("")
}

fn strip_parens(mut node: &Value) -> &Value {
    while kind(node) == "ParenExpr" {
        match children(node).first() {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// Split `PREFIX(PARAMS)` at its final parameter list; `None` when the
/// spelling does not end in one or the list nests parentheses.
fn split_parameters(spelling: &str) -> Option<(&str, &str)> {
    let body = spelling.trim().strip_suffix(')')?;
    let open = body.rfind('(')?;
    Some((body[..open].trim_end(), &body[open + 1..]))
}

fn class_of(prefix_return: &str, parameters: &str) -> CastType {
    if prefix_return.is_empty() || prefix_return.contains(['(', ')', '[', ']']) {
        return CastType::Other;
    }
    match parameters.trim() {
        "" => CastType::NoProto,
        "void" => CastType::ZeroParamProto,
        list if list.ends_with("...") => CastType::VariadicProto,
        _ => CastType::ProtoWithParams,
    }
}

/// The class and return-type spelling of a function type spelling `R (…)`.
pub(crate) fn function_class(spelling: &str) -> (CastType, &str) {
    match split_parameters(spelling) {
        Some((ret, parameters)) => (class_of(ret, parameters), ret),
        None => (CastType::Other, ""),
    }
}

/// The class and return-type spelling of a pointer-to-function spelling
/// `R (*)(…)`.
pub(crate) fn pointer_class(spelling: &str) -> (CastType, &str) {
    match split_parameters(spelling)
        .and_then(|(prefix, parameters)| Some((prefix.strip_suffix("(*)")?.trim_end(), parameters)))
    {
        Some((ret, parameters)) => (class_of(ret, parameters), ret),
        None => (CastType::Other, ""),
    }
}

/// `QCore.CompatibleFunctionCast.admitCast`: the cast is admitted only from
/// an unprototyped function pointer to one taking no parameters, with the
/// same return type, of a function this unit defines and declares only as
/// `R ()` or `R (void)`.
#[must_use]
pub(crate) fn admits(
    destination: CastType,
    source: CastType,
    same_return: bool,
    defined: bool,
    every_declaration_empty: bool,
) -> bool {
    destination == CastType::ZeroParamProto
        && source == CastType::NoProto
        && same_return
        && defined
        && every_declaration_empty
}

/// The function an implicit `BitCast` designates, when [`admits`] reads it
/// as its designator; `None` keeps rule 11p's refusal.
pub(crate) fn compatible_designator(cast: &Value, facts: &FunctionFacts) -> Option<String> {
    if kind(cast) != "ImplicitCastExpr" || cast["castKind"].as_str() != Some("BitCast") {
        return None;
    }
    let (destination, return_type) = pointer_class(spelling(cast));
    let pointer = strip_parens(children(cast).first()?);
    let designator = match kind(pointer) {
        "ImplicitCastExpr" if pointer["castKind"].as_str() == Some("FunctionToPointerDecay") => {
            strip_parens(children(pointer).first()?)
        }
        "UnaryOperator" if pointer["opcode"].as_str() == Some("&") => {
            strip_parens(children(pointer).first()?)
        }
        _ => return None,
    };
    if kind(designator) != "DeclRefExpr"
        || designator["referencedDecl"]["kind"].as_str() != Some("FunctionDecl")
    {
        return None;
    }
    let name = designator["referencedDecl"]["name"].as_str()?;
    let (source, source_return) = pointer_class(spelling(pointer));
    let declarations = facts.get(name)?;
    let every_declaration_empty = declarations.types.iter().all(|ty| {
        let (class, ret) = function_class(ty);
        matches!(class, CastType::NoProto | CastType::ZeroParamProto) && ret == return_type
    });
    admits(
        destination,
        source,
        return_type == source_return,
        declarations.defined,
        every_declaration_empty,
    )
    .then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn class(name: &str) -> CastType {
        match name {
            "zeroParamProto" => CastType::ZeroParamProto,
            "protoWithParams" => CastType::ProtoWithParams,
            "variadicProto" => CastType::VariadicProto,
            "noProto" => CastType::NoProto,
            "other" => CastType::Other,
            other => panic!("unknown CastType `{other}`"),
        }
    }

    /// A representative pointer spelling of each class, returning `ret`.
    fn pointer(class: CastType, ret: &str) -> String {
        match class {
            CastType::ZeroParamProto => format!("{ret} (*)(void)"),
            CastType::ProtoWithParams => format!("{ret} (*)(int)"),
            CastType::VariadicProto => format!("{ret} (*)(int, ...)"),
            CastType::NoProto => format!("{ret} (*)()"),
            CastType::Other => format!("{ret} (*)(void) __attribute__((stdcall))"),
        }
    }

    /// `pthread_once(&once, f)`'s actual as Clang 21 writes it, over a
    /// destination and source class, the source's return type, and `f`'s
    /// declarations.
    fn site(destination: CastType, source: CastType, source_return: &str) -> Value {
        json!({"kind": "ImplicitCastExpr", "castKind": "BitCast",
            "type": {"qualType": pointer(destination, "void")},
            "inner": [{"kind": "ImplicitCastExpr", "castKind": "FunctionToPointerDecay",
                "type": {"qualType": pointer(source, source_return)},
                "inner": [{"kind": "DeclRefExpr",
                    "type": {"qualType": "void ()"},
                    "referencedDecl": {"kind": "FunctionDecl", "name": "f",
                        "type": {"qualType": "void ()"}}}]}]})
    }

    fn facts(declarations: &[(&str, bool)]) -> FunctionFacts {
        let mut facts = FunctionFacts::new();
        for (ty, body) in declarations {
            let mut node = json!({"kind": "FunctionDecl", "name": "f", "type": {"qualType": ty}});
            if *body {
                node["inner"] = json!([{"kind": "CompoundStmt"}]);
            }
            collect(&node, &mut facts);
        }
        facts
    }

    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/compatible_function_cast.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "cast_admission",
            |row| {
                let destination = class(row.str("destination"));
                let source = class(row.str("source"));
                // The pure decision ...
                let decided = admits(
                    destination,
                    source,
                    row.bool("same_return"),
                    row.bool("defined"),
                    row.bool("every_declaration_empty"),
                );
                // ... is the AST reading's over a site with those facts.
                let ret = if row.bool("same_return") {
                    "void"
                } else {
                    "int"
                };
                let mut declarations = vec![("void ()", row.bool("defined"))];
                if !row.bool("every_declaration_empty") {
                    declarations.push(("void (int)", false));
                }
                let read =
                    compatible_designator(&site(destination, source, ret), &facts(&declarations));
                assert_eq!(read.is_some(), decided, "{}", row.str("destination"));
                decided
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 10);
        harness.finish();
    }

    #[test]
    fn the_spellings_are_classified() {
        assert_eq!(
            pointer_class("void (*)(void)"),
            (CastType::ZeroParamProto, "void")
        );
        assert_eq!(pointer_class("int *(*)()"), (CastType::NoProto, "int *"));
        assert_eq!(pointer_class("void (*)(int)").0, CastType::ProtoWithParams);
        assert_eq!(
            pointer_class("void (*)(int, ...)").0,
            CastType::VariadicProto
        );
        assert_eq!(
            pointer_class("void (*)(void) __attribute__((stdcall))").0,
            CastType::Other
        );
        assert_eq!(pointer_class("void (*(*)(void))(void)").0, CastType::Other);
        assert_eq!(pointer_class("void ()").0, CastType::Other);
        assert_eq!(function_class("void ()"), (CastType::NoProto, "void"));
        assert_eq!(
            function_class("int *(void)"),
            (CastType::ZeroParamProto, "int *")
        );
        assert_eq!(function_class("void (*)(void)").0, CastType::Other);
    }

    #[test]
    fn only_the_admitted_shape_reads_as_its_designator() {
        let defined = facts(&[("void ()", true)]);
        let admitted = site(CastType::ZeroParamProto, CastType::NoProto, "void");
        assert_eq!(
            compatible_designator(&admitted, &defined),
            Some("f".to_owned())
        );
        // A later prototype `void f(void);` is the same type.
        let prototyped = facts(&[("void ()", true), ("void (void)", false)]);
        assert_eq!(
            compatible_designator(&admitted, &prototyped),
            Some("f".to_owned())
        );
        // No definition in the unit: its parameters are unknown.
        assert_eq!(
            compatible_designator(&admitted, &facts(&[("void ()", false)])),
            None
        );
        // Unknown to the unit's facts.
        assert_eq!(
            compatible_designator(&admitted, &FunctionFacts::new()),
            None
        );
        // Another cast kind, or no decay below it.
        let mut no_op = admitted.clone();
        no_op["castKind"] = json!("NoOp");
        assert_eq!(compatible_designator(&no_op, &defined), None);
        let over_object = json!({"kind": "ImplicitCastExpr", "castKind": "BitCast",
            "type": {"qualType": "void (*)(void)"},
            "inner": [{"kind": "ImplicitCastExpr", "castKind": "LValueToRValue",
                "type": {"qualType": "void (*)()"},
                "inner": [{"kind": "DeclRefExpr",
                    "referencedDecl": {"kind": "VarDecl", "name": "p"}}]}]});
        assert_eq!(compatible_designator(&over_object, &defined), None);
        // `&f` reads as the decay does.
        let address = json!({"kind": "ImplicitCastExpr", "castKind": "BitCast",
            "type": {"qualType": "void (*)(void)"},
            "inner": [{"kind": "UnaryOperator", "opcode": "&",
                "type": {"qualType": "void (*)()"},
                "inner": [{"kind": "DeclRefExpr",
                    "referencedDecl": {"kind": "FunctionDecl", "name": "f"}}]}]});
        assert_eq!(
            compatible_designator(&address, &defined),
            Some("f".to_owned())
        );
    }
}
