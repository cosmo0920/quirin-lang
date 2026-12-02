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

//! Card **MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL** (gateway rule 12n,
//! amended in place; `QCore.MemberVoidSetterFormal`): a `void *` formal
//! stored into a callback member.
//!
//! Card LOG-PRINT-BODY-CONTRACTS opened a member stored from a formal that is
//! not a function pointer, because the facts recorded only function-pointer
//! actuals and a `void *` formal can carry anything. This module records what
//! that formal can carry, so its store can join the closed world soundly:
//!
//! * a store of a formal whose type is a pointer to (qualified) `void` is an
//!   erased formal ([`crate::callback_member_closure::Flow::ErasedFormal`]);
//! * every direct call records each actual whose converted type is such a
//!   pointer, and every actual of a call through an unprototyped callee
//!   (whose actuals are not converted), as [`actual_flows`] reads it: a
//!   function designator, through casts to another pointer type
//!   (`(void *) fn`), joins; a null pointer constant adds nothing; a read of
//!   a function-pointer member adds that member's own closed set (rule 12n's
//!   member reading, so `cio_create`'s `options->log_cb` reads
//!   `cio_options.log_cb` itself); anything else opens: a formal, a
//!   variable, a data member, a call's result, a dereference, any other
//!   cast;
//! * a formal that its function writes (`=`, a compound assignment, `++`,
//!   `--`) or whose address it takes no longer holds its callers' actuals,
//!   so its store is open ([`note_write`]);
//! * the closure (premise `P-CG22-MEMBER-CLOSED-WORLD`) reads an erased
//!   formal's values as every recorded actual at that position of every
//!   call, opens on an address-taken function as for a function-pointer
//!   formal, and the pre-pass reads every unit naming the setter.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::callback_member_closure::{Flow, MemberFacts, designator, null_constant};
use crate::typed_c_ast::{children, kind};

/// Whether a type spelling is a pointer to (qualified) `void`: `void *`,
/// `const void *`, and Clang's `void (*)` (a `void (*f)` declarator, whose
/// parentheses Clang keeps as sugar). A pointer to a pointer, a function
/// pointer and an array pointer are not.
#[must_use]
pub fn spells_void_pointer(text: &str) -> bool {
    let mut tokens = text
        .split(|ch: char| ch.is_whitespace() || ch == '(' || ch == ')')
        .filter(|token| !token.is_empty())
        .flat_map(|token| {
            // `void*` splits into `void` and `*`.
            let mut parts = Vec::new();
            let mut rest = token;
            while let Some(at) = rest.find('*') {
                if at > 0 {
                    parts.push(&rest[..at]);
                }
                parts.push("*");
                rest = &rest[at + 1..];
            }
            if !rest.is_empty() {
                parts.push(rest);
            }
            parts
        })
        .filter(|token| {
            !matches!(
                *token,
                "const" | "volatile" | "restrict" | "__restrict" | "__restrict__"
            )
        });
    matches!(
        (tokens.next(), tokens.next(), tokens.next()),
        (Some("void"), Some("*"), None)
    ) && !text.contains('[')
}

fn texts(node: &Value) -> [&str; 2] {
    [
        node["type"]["qualType"].as_str().unwrap_or(""),
        node["type"]["desugaredQualType"].as_str().unwrap_or(""),
    ]
}

/// Whether a node's type, as spelled or desugared, is a pointer to `void`.
#[must_use]
pub fn void_pointer(node: &Value) -> bool {
    texts(node).iter().any(|text| spells_void_pointer(text))
}

/// Whether a direct call's callee is unprototyped (`R ()`): its actuals keep
/// their own types, so every one is recorded.
#[must_use]
pub fn unprototyped(call: &Value) -> bool {
    children(call)
        .first()
        .is_some_and(|callee| texts(callee).iter().any(|text| text.ends_with("(*)()")))
}

/// Strip parentheses, implicit casts and explicit casts between pointer
/// types (`(void *) fn`, castKind `BitCast` or `NoOp`); any other explicit
/// cast stays.
fn strip_pointer_casts(mut node: &Value) -> &Value {
    loop {
        let through = match kind(node) {
            "ParenExpr" | "ImplicitCastExpr" => true,
            "CStyleCastExpr" => matches!(node["castKind"].as_str(), Some("BitCast" | "NoOp")),
            _ => false,
        };
        match children(node).first() {
            Some(inner) if through => node = inner,
            _ => return node,
        }
    }
}

/// What an actual handed at a `void *` position (or to an unprototyped
/// callee) contributes to the closure of a member that position's formal is
/// stored into.
#[must_use]
pub fn actual_flows(facts: &MemberFacts, actual: &Value) -> BTreeSet<Flow> {
    if null_constant(actual) {
        return BTreeSet::from([Flow::Null]);
    }
    let node = strip_pointer_casts(actual);
    if let Some(name) = designator(node) {
        return BTreeSet::from([Flow::Function {
            name: name.to_owned(),
        }]);
    }
    if null_constant(node) {
        return BTreeSet::from([Flow::Null]);
    }
    let open = |why: &str| {
        BTreeSet::from([Flow::Open {
            why: format!("{why} handed to a `void *` formal"),
        }])
    };
    match kind(node) {
        "MemberExpr" if facts.function_pointer(node) => BTreeSet::from([Flow::Member {
            member: facts.callback_key(node),
        }]),
        "MemberExpr" => open("a member that is not a function pointer"),
        "ConditionalOperator" if children(node).len() == 3 => children(node)
            .iter()
            .skip(1)
            .flat_map(|arm| actual_flows(facts, arm))
            .collect(),
        "DeclRefExpr" if node["referencedDecl"]["kind"].as_str() == Some("ParmVarDecl") => {
            open("a formal")
        }
        "DeclRefExpr" => open("a variable"),
        other => open(&format!("a `{other}`")),
    }
}

/// The formal of the enclosing function a node names, by its position.
fn formal_index(node: &Value, parameters: &[&str]) -> Option<usize> {
    let mut node = node;
    while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") {
        node = children(node).first()?;
    }
    if kind(node) != "DeclRefExpr" || node["referencedDecl"]["kind"].as_str() != Some("ParmVarDecl")
    {
        return None;
    }
    let id = node["referencedDecl"]["id"].as_str()?;
    parameters.iter().position(|parameter| *parameter == id)
}

/// Record a write of a formal of `function` (an assignment or compound
/// assignment to it, `++`/`--` of it, its address taken): its store then
/// reads a value its callers did not hand it.
pub fn note_write(facts: &mut MemberFacts, node: &Value, function: &str, parameters: &[&str]) {
    let target = match kind(node) {
        "BinaryOperator" if node["opcode"].as_str() == Some("=") => children(node).first(),
        "CompoundAssignOperator" => children(node).first(),
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("&" | "++" | "--")) => {
            children(node).first()
        }
        _ => None,
    };
    if let Some(index) = target.and_then(|target| formal_index(target, parameters)) {
        facts
            .written_formals
            .entry(function.to_owned())
            .or_default()
            .insert(index);
    }
}

/// Record the actuals of a direct call of `callee` at its `void *`
/// positions (every position of an unprototyped callee).
pub fn record_actuals(facts: &mut MemberFacts, call: &Value, callee: &str) {
    let every = unprototyped(call);
    for (index, argument) in children(call).iter().skip(1).enumerate() {
        if every || void_pointer(argument) {
            let flows = actual_flows(facts, argument);
            facts
                .erased_calls
                .entry(callee.to_owned())
                .or_default()
                .entry(index)
                .or_default()
                .extend(flows);
        }
    }
}

/// Each function name with the units that define a function of that name
/// with internal linkage.
#[must_use]
pub fn internal_units(units: &[&MemberFacts]) -> BTreeMap<String, BTreeSet<usize>> {
    let mut out: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (unit, facts) in units.iter().enumerate() {
        for name in &facts.internal {
            out.entry(name.clone()).or_default().insert(unit);
        }
    }
    out
}

/// Whether a designator `name` stored or handed in `unit` may denote more
/// than one function of the run: candidates are named, and a candidate's
/// contract or summary is found by its name, so a static function of
/// another unit with the same name would be read through this one's.
/// Ambiguous when `unit` defines `name` with internal linkage and another
/// unit does too, or when `unit` does not and some unit does (the name then
/// denotes an external function, or a static of a unit the store cannot
/// reach). `Some(why)`: card MEMBER-CLOSURE-DEFINITION-IDENTITY qualifies
/// the candidate by its definition
/// ([`crate::member_definition_identity::candidate`]), and opens the member
/// only when that definition is not resolved.
#[must_use]
pub fn ambiguous_designator(
    internal: &BTreeMap<String, BTreeSet<usize>>,
    unit: usize,
    name: &str,
) -> Option<String> {
    let defining = internal.get(name)?;
    // Both cases are one: another unit defines a static of that name
    // (`QCore.MemberVoidSetterFormal.ambiguous`).
    let ambiguous = defining.iter().any(|other| *other != unit);
    ambiguous.then(|| {
        format!(
            "`{name}` names a static function of {} unit(s), so one name stands for several functions",
            defining.len()
        )
    })
}

/// `ERASED_VECTORS` (`QCore.MemberVoidSetterFormal.vectors`): an erased
/// formal stored into `T.f`, whether its function's address is taken or the
/// formal written, and the actuals its calls hand it (`fn:N` a designator,
/// `null`, `member:closed:N...`/`member:open` a function-pointer member read
/// whose own set is closed over `N...` or open, `formal`, `other`), with the
/// closure: `Some(names)` closed, `None` open.
#[cfg(test)]
#[allow(clippy::type_complexity)]
pub(crate) const ERASED_VECTORS: &[(bool, bool, &[&str], Option<&[&str]>)] = &[
    // No call hands it anything: nothing flows through it.
    (false, false, &[], Some(&[])),
    // Fluent Bit's shape: directly named functions.
    (false, false, &["fn:a", "fn:b"], Some(&["a", "b"])),
    (false, false, &["fn:a", "null"], Some(&["a"])),
    // `cio_create`'s shape: a read of a closed member adds its set.
    (
        false,
        false,
        &["member:closed:a", "fn:b"],
        Some(&["a", "b"]),
    ),
    (false, false, &["member:open", "fn:b"], None),
    // Anything else opens.
    (false, false, &["fn:a", "formal"], None),
    (false, false, &["other"], None),
    // An address-taken setter or a written formal opens.
    (true, false, &["fn:a"], None),
    (false, true, &["fn:a"], None),
];

/// `STATIC_VECTORS` (`QCore.MemberVoidSetterFormal.staticVectors`): the
/// units defining a static `name`, the storing unit, and whether the
/// designator is ambiguous.
#[cfg(test)]
pub(crate) const STATIC_VECTORS: &[(&[usize], usize, bool)] = &[
    (&[], 0, false),
    (&[0], 0, false),
    (&[0, 1], 0, true),
    (&[1], 0, true),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::callback_member_closure::{closure, vector_units};

    #[test]
    fn spellings() {
        for (text, expected) in [
            ("void *", true),
            ("void (*)", true),
            ("const void *", true),
            ("void *const", true),
            ("void*", true),
            ("void **", false),
            ("void (*)(void)", false),
            ("int (*)[4]", false),
            ("char *", false),
            ("void", false),
        ] {
            assert_eq!(spells_void_pointer(text), expected, "{text}");
        }
    }

    #[test]
    fn static_vectors_hold() {
        for (defining, unit, expected) in STATIC_VECTORS {
            let internal = BTreeMap::from([(
                "log_cb".to_owned(),
                defining.iter().copied().collect::<BTreeSet<_>>(),
            )])
            .into_iter()
            .filter(|(_, units)| !units.is_empty())
            .collect();
            assert_eq!(
                ambiguous_designator(&internal, *unit, "log_cb").is_some(),
                *expected,
                "{defining:?} {unit}"
            );
        }
        // Two units storing their own static `log_cb`: the run opens.
        let units = vector_units(&[
            (0, "T.f", "fn:log_cb"),
            (0, "static:log_cb", ""),
            (1, "T.f", "fn:log_cb"),
            (1, "static:log_cb", ""),
        ]);
        let views = units.iter().collect::<Vec<_>>();
        assert!(closure(&views, "T.f").is_err());
        // One unit alone closes over its own.
        assert_eq!(
            closure(&views[..1], "T.f"),
            Ok(BTreeSet::from(["log_cb".to_owned()]))
        );
    }

    #[test]
    fn erased_vectors_hold() {
        for (address_taken, written, actuals, expected) in ERASED_VECTORS {
            let mut facts: Vec<(usize, String, String)> =
                vec![(0, "T.f".to_owned(), "erased:reg:0".to_owned())];
            if *address_taken {
                facts.push((1, "addr:reg".to_owned(), String::new()));
            }
            if *written {
                facts.push((0, "written:reg:0".to_owned(), String::new()));
            }
            for actual in *actuals {
                match actual.split(':').collect::<Vec<_>>().as_slice() {
                    ["member", "closed", names @ ..] => {
                        facts.push((1, "ecall:reg:0".to_owned(), "member:U.g".to_owned()));
                        for name in names {
                            facts.push((1, "U.g".to_owned(), format!("fn:{name}")));
                        }
                        if names.is_empty() {
                            facts.push((1, "U.g".to_owned(), "null".to_owned()));
                        }
                    }
                    ["member", "open"] => {
                        facts.push((1, "ecall:reg:0".to_owned(), "member:U.g".to_owned()));
                        facts.push((1, "U.g".to_owned(), "open".to_owned()));
                    }
                    _ => facts.push((1, "ecall:reg:0".to_owned(), (*actual).to_owned())),
                }
            }
            let borrowed = facts
                .iter()
                .map(|(unit, key, value)| (*unit, key.as_str(), value.as_str()))
                .collect::<Vec<_>>();
            let units = vector_units(&borrowed);
            let views = units.iter().collect::<Vec<_>>();
            let got = closure(&views, "T.f").ok();
            let want = expected.map(|names| {
                names
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect::<BTreeSet<_>>()
            });
            assert_eq!(got, want, "{address_taken} {written} {actuals:?}");
        }
    }
}
