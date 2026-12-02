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

//! Card **RELATIONAL-STORED-RETURN-OBJECT-TYPE** (gateway rule 11r amended,
//! (11)): a test of `(NAME = f(…))` is read as a test of `f`'s returned value
//! only when Clang types `NAME` as an object that holds every value of `f`'s
//! return type unchanged
//! ([`crate::relational_object_type::holds_every_value`]).
//!
//! Every assignment form reaches rule 11r's `if` plan as such a test: the
//! written `if ((NAME = f(…)) OP K)`, (2)'s stored-return rewrite of `NAME =
//! f(…); if (…NAME…)` and (10)'s split of `T NAME = f(…); if (…NAME…)`. The
//! types are read from the function's Clang AST at the call's own line: each
//! assignment `NAME = f(…)` (a `BinaryOperator` `=` whose left operand is a
//! reference to `NAME` and whose right operand is, through parentheses and
//! implicit conversions only, a call of `f`) and each declaration of `NAME`
//! initialized by such a call there. The object's type is the left operand's
//! (or the declaration's), the return type the call's, each as Clang resolves
//! it (`desugaredQualType`, so a typedef counts only through its resolved
//! type). The test is admitted only when at least one such node is found and
//! every one found is admitted; otherwise its plan is the refusal
//! `relational-untested`, naming both types.

use serde_json::Value;

use super::Parser;
use crate::relational_object_type::spellings_hold;
use crate::relational_post::UNTESTED;
use crate::typed_access_path::{StatementIndex, qual};
use crate::typed_c_ast::{children, kind};

/// The name a `DeclRefExpr` (through parentheses only) refers to.
fn referenced(mut node: &Value) -> Option<&str> {
    while kind(node) == "ParenExpr" {
        node = children(node).first()?;
    }
    (kind(node) == "DeclRefExpr")
        .then(|| node["referencedDecl"]["name"].as_str())
        .flatten()
}

/// The call of `callee` on `line` that `node` is, through parentheses and
/// implicit conversions (of any kind: the conversion to the object's type is
/// the subject, decided on the types afterwards).
fn call_of<'a>(
    mut node: &'a Value,
    callee: &str,
    line: usize,
    node_line: &dyn Fn(&Value) -> Option<usize>,
) -> Option<&'a Value> {
    while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") {
        node = children(node).first()?;
    }
    if kind(node) != "CallExpr" || node_line(node) != Some(line) {
        return None;
    }
    let mut target = children(node).first()?;
    while matches!(kind(target), "ParenExpr" | "ImplicitCastExpr") {
        target = children(target).first()?;
    }
    (referenced(target) == Some(callee)).then_some(node)
}

/// A type as written and as Clang resolves it, for the diagnostic.
fn shown(node: &Value) -> String {
    let written = node["type"]["qualType"].as_str().unwrap_or("?");
    match node["type"]["desugaredQualType"].as_str() {
        Some(resolved) if resolved != written => format!("{written}` (`{resolved}`)"),
        _ => format!("{written}`"),
    }
}

/// Every `(object, call)` pair storing a call of `callee` on `line` into
/// `name`: the object node carries the object's type, the call the return
/// type.
fn stores<'a>(
    node: &'a Value,
    name: &str,
    callee: &str,
    line: usize,
    node_line: &dyn Fn(&Value) -> Option<usize>,
    out: &mut Vec<(&'a Value, &'a Value)>,
) {
    match kind(node) {
        "BinaryOperator" if node["opcode"].as_str() == Some("=") => {
            if let [object, value] = children(node)
                && referenced(object) == Some(name)
                && let Some(call) = call_of(value, callee, line, node_line)
            {
                out.push((object, call));
            }
        }
        "VarDecl" if node["name"].as_str() == Some(name) && node.get("init").is_some() => {
            if let Some(call) = children(node)
                .iter()
                .find_map(|child| call_of(child, callee, line, node_line))
            {
                out.push((node, call));
            }
        }
        _ => {}
    }
    for child in children(node) {
        stores(child, name, callee, line, node_line, out);
    }
}

/// Why a test of `name` is not read as the returned value of the call of
/// `callee` (card HANDOFF-STORED-RETURN-OBJECT-TYPE: shared by rule 11r(11)
/// and rule 12m's hand-off reading, each naming it under its own refusal).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unheld {
    /// Clang shows no store of the call into `name` at the call's line.
    NotShown,
    /// A store whose object type (as written and resolved) does not hold the
    /// call's return type (likewise).
    Type { object: String, returned: String },
}

impl Unheld {
    /// The reason, `name` named: "tested through `NAME` …".
    pub(crate) fn detail(&self, name: &str) -> String {
        match self {
            Self::NotShown => {
                format!("tested through `{name}`, whose type Clang does not give at the call")
            }
            Self::Type { object, returned } => format!(
                "tested through `{name}` of type `{object}, which does not hold every value of \
                 its return type `{returned} unchanged"
            ),
        }
    }

    /// Rule 11r(11)'s description: "call to `CALLEE` is tested through …".
    fn describe(&self, callee: &str, name: &str) -> String {
        format!("call to `{callee}` is {}", self.detail(name))
    }
}

/// `None` when every store of a call of `callee` on `line` into `name` in
/// `function` is admitted by `admit(returned, object)` on Clang's resolved
/// spellings (at least one found); otherwise why not.
pub(crate) fn unheld(
    function: Option<&Value>,
    node_line: &dyn Fn(&Value) -> Option<usize>,
    name: &str,
    callee: &str,
    line: usize,
    admit: &dyn Fn(&str, &str) -> bool,
) -> Option<Unheld> {
    let mut found = Vec::new();
    if let Some(function) = function {
        stores(function, name, callee, line, node_line, &mut found);
    }
    if found.is_empty() {
        return Some(Unheld::NotShown);
    }
    found.into_iter().find_map(|(object, call)| {
        let admitted = match (qual(call), qual(object)) {
            (Some(returned), Some(held)) => admit(returned, held),
            _ => false,
        };
        (!admitted).then(|| Unheld::Type {
            object: shown(object),
            returned: shown(call),
        })
    })
}

/// Rule 11r(11): [`unheld`] under [`spellings_hold`], as the refusal's
/// description.
pub(super) fn refusal(
    function: Option<&Value>,
    node_line: &dyn Fn(&Value) -> Option<usize>,
    name: &str,
    callee: &str,
    line: usize,
) -> Option<String> {
    unheld(function, node_line, name, callee, line, &spellings_hold)
        .map(|unheld| format!("{} ({UNTESTED})", unheld.describe(callee, name)))
}

impl Parser<'_> {
    /// [`unheld`] over the analysed function's Clang AST (the parser's own
    /// `StatementIndex`) under `admit`.
    pub(crate) fn stored_object_unheld(
        &self,
        name: &str,
        callee: &str,
        line: usize,
        admit: &dyn Fn(&str, &str) -> bool,
    ) -> Option<Unheld> {
        let function = &self.typed_path_function;
        let index = self
            .typed_path_index
            .get_or_init(|| StatementIndex::read(function))
            .as_ref();
        unheld(
            index.map(|index| index.function.as_ref()),
            &|node| index.and_then(|index| index.node_line(node)),
            name,
            callee,
            line,
            admit,
        )
    }

    /// Rule 11r(11): the refusal of a test reading `name`'s value as the
    /// returned value of the call of `callee` on `line`, when Clang's types
    /// do not admit it.
    pub(super) fn stored_object_refusal(
        &self,
        name: &str,
        callee: &str,
        line: usize,
    ) -> Option<String> {
        self.stored_object_unheld(name, callee, line, &spellings_hold)
            .map(|unheld| format!("{} ({UNTESTED})", unheld.describe(callee, name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reference(name: &str, ty: Value) -> Value {
        json!({"kind": "DeclRefExpr", "type": ty, "referencedDecl": {"name": name}})
    }

    fn call(callee: &str, line: usize, returned: &str) -> Value {
        json!({
            "kind": "CallExpr",
            "line": line,
            "type": {"qualType": returned},
            "inner": [{
                "kind": "ImplicitCastExpr",
                "castKind": "FunctionToPointerDecay",
                "inner": [reference(callee, json!({"qualType": "int (void *)"}))]
            }]
        })
    }

    fn assignment(object: Value, value: Value) -> Value {
        json!({"kind": "BinaryOperator", "opcode": "=", "inner": [object, value]})
    }

    fn line(node: &Value) -> Option<usize> {
        node["line"].as_u64().map(|line| line as usize)
    }

    fn decide(function: &Value) -> Option<String> {
        refusal(Some(function), &line, "rc", "take", 7)
    }

    #[test]
    fn an_object_holding_every_value_is_admitted() {
        for object in [
            json!({"qualType": "int"}),
            json!({"qualType": "long long"}),
            json!({"qualType": "status_t", "desugaredQualType": "long"}),
        ] {
            let function = json!({"kind": "FunctionDecl", "inner": [assignment(
                reference("rc", object.clone()),
                json!({"kind": "ImplicitCastExpr", "castKind": "IntegralCast",
                       "inner": [call("take", 7, "int")]}),
            )]});
            assert_eq!(decide(&function), None, "{object}");
        }
        let declared = json!({"kind": "VarDecl", "name": "rc", "init": "c",
            "type": {"qualType": "const int"}, "inner": [call("take", 7, "int")]});
        assert_eq!(decide(&declared), None);
    }

    #[test]
    fn a_narrower_unsigned_or_unread_object_is_refused() {
        for object in [
            json!({"qualType": "char"}),
            json!({"qualType": "q_obj_t", "desugaredQualType": "unsigned char"}),
            json!({"qualType": "unsigned int"}),
            json!({"qualType": "_Bool"}),
            json!({"qualType": "short"}),
        ] {
            let function = json!({"kind": "FunctionDecl", "inner": [assignment(
                reference("rc", object.clone()),
                json!({"kind": "ImplicitCastExpr", "castKind": "IntegralCast",
                       "inner": [call("take", 7, "int")]}),
            )]});
            let refusal = decide(&function).expect("refused");
            assert!(refusal.contains(UNTESTED), "{refusal}");
            assert!(refusal.contains("of type `"), "{refusal}");
        }
        // No store found: another line, another callee, another object, a
        // written cast, no AST at all.
        for function in [
            json!({"kind": "FunctionDecl", "inner": [assignment(
                reference("rc", json!({"qualType": "int"})), call("take", 8, "int"))]}),
            json!({"kind": "FunctionDecl", "inner": [assignment(
                reference("rc", json!({"qualType": "int"})), call("other", 7, "int"))]}),
            json!({"kind": "FunctionDecl", "inner": [assignment(
                reference("x", json!({"qualType": "int"})), call("take", 7, "int"))]}),
            json!({"kind": "FunctionDecl", "inner": [assignment(
                reference("rc", json!({"qualType": "int"})),
                json!({"kind": "CStyleCastExpr", "inner": [call("take", 7, "int")]}))]}),
        ] {
            assert!(decide(&function).is_some(), "{function}");
        }
        assert!(refusal(None, &line, "rc", "take", 7).is_some());
        // One admitted and one refused store on the line: refused.
        let function = json!({"kind": "FunctionDecl", "inner": [
            assignment(reference("rc", json!({"qualType": "int"})), call("take", 7, "int")),
            assignment(reference("rc", json!({"qualType": "char"})), call("take", 7, "int")),
        ]});
        assert!(decide(&function).is_some());
    }

    /// Card HANDOFF-STORED-RETURN-OBJECT-TYPE: the same reader under rule
    /// 12m's admission. An object of the call's own enumeration type is
    /// admitted; every other object, and a store Clang does not show, is
    /// not, with both types named.
    #[test]
    fn the_handoff_admission_reads_the_same_stores() {
        use crate::relational_object_type::handoff_spellings_hold;
        let decide = |function: &Value| {
            unheld(
                Some(function),
                &line,
                "rc",
                "take",
                7,
                &handoff_spellings_hold,
            )
        };
        let enumerated = || {
            json!({"kind": "CallExpr", "line": 7,
                "type": {"qualType": "res_t", "desugaredQualType": "enum res"},
                "inner": [reference("take", json!({"qualType": "res_t (void *)"}))]})
        };
        let own = json!({"kind": "FunctionDecl", "inner": [assignment(
            reference("rc", json!({"qualType": "res_t", "desugaredQualType": "enum res"})),
            enumerated(),
        )]});
        assert_eq!(decide(&own), None);
        let narrowed = json!({"kind": "FunctionDecl", "inner": [assignment(
            reference("rc", json!({"qualType": "unsigned char"})),
            json!({"kind": "ImplicitCastExpr", "castKind": "IntegralCast",
                   "inner": [enumerated()]}),
        )]});
        let refused = decide(&narrowed).expect("refused");
        assert_eq!(
            refused,
            Unheld::Type {
                object: "unsigned char`".to_owned(),
                returned: "res_t` (`enum res`)".to_owned(),
            }
        );
        assert!(refused.detail("rc").contains("of type `unsigned char`"));
        let widened = json!({"kind": "FunctionDecl", "inner": [assignment(
            reference("rc", json!({"qualType": "int"})),
            json!({"kind": "ImplicitCastExpr", "castKind": "IntegralCast",
                   "inner": [enumerated()]}),
        )]});
        assert!(decide(&widened).is_some());
        assert_eq!(
            decide(&json!({"kind": "FunctionDecl", "inner": []})),
            Some(Unheld::NotShown)
        );
    }
}
