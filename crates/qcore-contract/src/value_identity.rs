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

//! Card **RSCM-VALUE-IDENTITY-BUILTINS**: declared value-identity callees
//! whose result is the value of argument `result_is_argument` (0-indexed)
//! with declared argument count `arity`, read from a provider's literal-fact
//! module (the fact grammar G06, as [`crate::literal_facts`] and
//! [`crate::frame_effects`] read theirs).
//!
//! A module is a list of argument-free policy declarations:
//! ```text
//! extern fn value_identity_NAME() -> unit
//! contract {
//!     ensures normal callee == "C";
//!     ensures normal result_is_argument == P;
//!     ensures normal arity == N;
//! };
//! ```
//! The reader is **total or refused**: a declaration of any other name, shape
//! or clause count, a callee that is not a C identifier, an out-of-range
//! argument position (`P < 0` or `N <= P`), a callee declared twice (in one
//! module or across modules bound together), or no declaration at all refuses
//! the whole binding, and a refused binding admits no callee.
//!
//! `QCore.ValueIdentityBinding` models the binding ([`bind`]); the vectors
//! below are its `bindingVectors`, line for line.

use std::collections::BTreeMap;

use qcore_frontend::frontend::parse_source_program;

use crate::contract_observation::{ContractFact, contract_fact_literal};

/// The declaration-name prefix of a value-identity declaration.
pub const DECLARATION_PREFIX: &str = "value_identity_";

/// One declaration, read: `(callee, result_is_argument, arity)`.
/// `QCore.ValueIdentityBinding.Decl`.
pub type Decl = (String, i128, i128);

/// A validated value-identity fact for one callee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueIdentityFact {
    /// 0-based argument index whose value is the call's result.
    pub result_is_argument: usize,
    /// Declared total argument count (strictly greater than `result_is_argument`).
    pub arity: usize,
}

/// Bind the declarations to the map of value-identity callees, or refuse:
/// no declaration, an out-of-range index (`result_is_argument < 0` or
/// `arity <= result_is_argument`), or a callee declared twice.
/// `QCore.ValueIdentityBinding.bind`, clause for clause.
pub fn bind(declarations: &[Decl]) -> Result<BTreeMap<String, ValueIdentityFact>, &'static str> {
    if declarations.is_empty() {
        return Err("value-identity-empty");
    }
    let mut entries = BTreeMap::new();
    for (callee, arg_pos, arity) in declarations {
        if *arg_pos < 0 || *arity <= *arg_pos {
            return Err("value-identity-range");
        }
        let Ok(result_is_argument) = usize::try_from(*arg_pos) else {
            return Err("value-identity-range");
        };
        let Ok(arity) = usize::try_from(*arity) else {
            return Err("value-identity-range");
        };
        let fact = ValueIdentityFact {
            result_is_argument,
            arity,
        };
        if entries.insert(callee.clone(), fact).is_some() {
            return Err("value-identity-duplicate");
        }
    }
    Ok(entries)
}

fn is_c_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Read a module's value-identity declarations as [`Decl`]s, total or refused.
///
/// # Errors
///
/// A module that does not parse, or any declaration that is not of the
/// value-identity shape.
pub fn read_declarations(source: &str) -> Result<Vec<Decl>, String> {
    let parsed = parse_source_program(source).map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for declaration in &parsed.declarations {
        let name = &declaration.value.name;
        if !name.starts_with(DECLARATION_PREFIX) {
            return Err(format!("`{name}` is not a value-identity declaration"));
        }
        let clauses = declaration
            .value
            .function_contract
            .as_ref()
            .map_or(0, |contract| contract.clauses.len());
        if clauses != 3 {
            return Err(format!("`{name}` has {clauses} clauses, not 3"));
        }
        let callee = match contract_fact_literal(source, name, "callee")? {
            ContractFact::Text(callee) if is_c_identifier(&callee) => callee,
            other => return Err(format!("`{name}`: callee {other:?} is not a C identifier")),
        };
        let result_is_argument = match contract_fact_literal(source, name, "result_is_argument")? {
            ContractFact::Integer(value) => value,
            other => {
                return Err(format!(
                    "`{name}`: result_is_argument {other:?} is not an integer"
                ));
            }
        };
        let arity = match contract_fact_literal(source, name, "arity")? {
            ContractFact::Integer(value) => value,
            other => return Err(format!("`{name}`: arity {other:?} is not an integer")),
        };
        out.push((callee, result_is_argument, arity));
    }
    Ok(out)
}

/// The value-identity callees a set of modules declares, bound together, or
/// why the binding is refused. A refused binding admits no callee.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredValueIdentity {
    entries: BTreeMap<String, ValueIdentityFact>,
    refused: Option<String>,
}

impl DeclaredValueIdentity {
    /// Bind every declaration of `modules` together (a callee two modules
    /// declare refuses, as one declared twice in one module does).
    #[must_use]
    pub fn from_modules(modules: &[&str]) -> Self {
        let mut declarations = Vec::new();
        for module in modules {
            match read_declarations(module) {
                Ok(read) => declarations.extend(read),
                Err(error) => return Self::refused(error),
            }
        }
        match bind(&declarations) {
            Ok(entries) => Self {
                entries,
                refused: None,
            },
            Err(error) => Self::refused(error.to_owned()),
        }
    }

    fn refused(error: String) -> Self {
        Self {
            entries: BTreeMap::new(),
            refused: Some(error),
        }
    }

    /// The bound entries (empty when refused).
    #[must_use]
    pub fn entries(&self) -> &BTreeMap<String, ValueIdentityFact> {
        &self.entries
    }

    /// Why the binding was refused, if it was.
    #[must_use]
    pub fn refusal(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    /// The declared value-identity fact for `callee`, if bound.
    #[must_use]
    pub fn fact(&self, callee: &str) -> Option<ValueIdentityFact> {
        self.entries.get(callee).copied()
    }

    /// The 0-based argument index whose value is returned by `callee`, if
    /// declared.
    #[must_use]
    pub fn result_arg(&self, callee: &str) -> Option<usize> {
        self.fact(callee).map(|fact| fact.result_is_argument)
    }

    /// Whether `callee` is a declared 2-argument value-identity builtin whose
    /// result is argument 0 (e.g. `__builtin_expect(E, K)`).
    #[must_use]
    pub fn is_two_arg_first_result(&self, callee: &str) -> bool {
        self.fact(callee)
            == Some(ValueIdentityFact {
                result_is_argument: 0,
                arity: 2,
            })
    }

    /// Whether `callee` is a declared value-identity builtin with arity other
    /// than 2 (e.g. `__builtin_expect_with_probability`).
    #[must_use]
    pub fn is_other_arity(&self, callee: &str) -> bool {
        self.fact(callee).is_some_and(|fact| fact.arity != 2)
    }
}

/// One shared vector: `(name, declarations, expected code)`.
pub type BindingVector = (
    &'static str,
    &'static [(&'static str, i128, i128)],
    &'static str,
);

/// The binding's shared vectors: `(name, declarations, expected code)`,
/// where the code is the bound entries formatted as `callee:arg/arity`
/// joined by spaces (in sorted order), or the refusal.
/// `QCore.ValueIdentityBinding.bindingVectors`, line for line.
pub const BINDING_VECTORS: &[BindingVector] = &[
    (
        "two value-identity builtins",
        &[
            ("__builtin_expect", 0, 2),
            ("__builtin_expect_with_probability", 0, 3),
        ],
        "__builtin_expect:0/2 __builtin_expect_with_probability:0/3",
    ),
    ("no declaration", &[], "value-identity-empty"),
    (
        "negative result index",
        &[("a", -1, 2)],
        "value-identity-range",
    ),
    (
        "result index equals arity",
        &[("a", 2, 2)],
        "value-identity-range",
    ),
    (
        "result index exceeds arity",
        &[("a", 3, 2)],
        "value-identity-range",
    ),
    (
        "duplicate callee",
        &[("a", 0, 2), ("a", 0, 3)],
        "value-identity-duplicate",
    ),
];

/// The vector code of [`bind`] over `declarations`.
#[must_use]
pub fn code(declarations: &[(&str, i128, i128)]) -> String {
    let declarations: Vec<Decl> = declarations
        .iter()
        .map(|(callee, arg_pos, arity)| ((*callee).to_owned(), *arg_pos, *arity))
        .collect();
    match bind(&declarations) {
        Ok(entries) => entries
            .into_iter()
            .map(|(callee, fact)| format!("{callee}:{}/{}", fact.result_is_argument, fact.arity))
            .collect::<Vec<_>>()
            .join(" "),
        Err(refusal) => refusal.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_binding_vectors_hold() {
        for (name, declarations, expected) in BINDING_VECTORS {
            assert_eq!(code(declarations), *expected, "{name}");
        }
    }

    /// The vectors are Lean's `bindingVectors`, line for line.
    #[test]
    fn binding_vectors_are_lean_s() {
        let lean = include_str!("../../../proof/QCore/ValueIdentityBinding.lean");
        let rendered = BINDING_VECTORS
            .iter()
            .map(|(name, declarations, expected)| {
                let declarations = declarations
                    .iter()
                    .map(|(callee, arg_pos, arity)| format!("(\"{callee}\", {arg_pos}, {arity})"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("(\"{name}\", [{declarations}], \"{expected}\")")
            })
            .collect::<Vec<_>>()
            .join(", ");
        assert!(
            lean.contains(&format!(
                "def bindingVectors : List (String × List Decl × String) := [{rendered}]"
            )),
            "{rendered}"
        );
    }

    const ONE: &str = "module contract;\nextern fn value_identity_expect() -> unit\ncontract { ensures normal callee == \"__builtin_expect\"; ensures normal result_is_argument == 0; ensures normal arity == 2; };\n";

    #[test]
    fn a_module_reads_total_or_refused() {
        let bound = DeclaredValueIdentity::from_modules(&[ONE]);
        assert_eq!(bound.refusal(), None);
        assert_eq!(bound.result_arg("__builtin_expect"), Some(0));
        assert!(bound.is_two_arg_first_result("__builtin_expect"));
        assert!(!bound.is_other_arity("__builtin_expect"));
        assert_eq!(bound.result_arg("unknown_fn"), None);

        let refused = [
            ONE.replace("value_identity_expect", "expect_builtin"),
            ONE.replace("result_is_argument == 0", "result_is_argument == -1"),
            ONE.replace("result_is_argument == 0", "result_is_argument == 2"),
            ONE.replace("arity == 2", "arity == 0"),
            ONE.replace("\"__builtin_expect\"", "\"bad name\""),
            ONE.replace("; ensures normal arity == 2", ""),
            ONE.replace("};", "ensures normal extra == 0; };"),
            format!("{ONE}{}", ONE.replace("module contract;\n", "")),
            "module contract;\n".to_owned(),
        ];
        for text in refused {
            let bound = DeclaredValueIdentity::from_modules(&[&text]);
            assert!(bound.refusal().is_some(), "{text}");
            assert!(bound.entries().is_empty(), "{text}");
            assert_eq!(bound.result_arg("__builtin_expect"), None);
            assert!(!bound.is_two_arg_first_result("__builtin_expect"));
        }
        // Two modules declaring one callee refuse together.
        let twice = DeclaredValueIdentity::from_modules(&[ONE, ONE]);
        assert_eq!(twice.refusal(), Some("value-identity-duplicate"));
        assert!(twice.entries().is_empty());
    }
}
