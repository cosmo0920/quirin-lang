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

//! Card **RUST-SIDE-CONTRACT-MIGRATION** phase 3 (gateway rules 14e and 38c
//! as amended): one-fact callee declarations read from a provider's
//! literal-fact module (the fact grammar G06, as phase 2's
//! [`crate::frame_effects`] reads `libc/frame_effects.qv`).
//!
//! A [`FactShape`] names a declaration prefix, a fact and the one value the
//! consumer reads. A module of that shape is a list of argument-free policy
//! declarations `extern fn PREFIX_N() -> unit contract { ensures normal
//! callee == "C"; ensures normal FACT == V; };`. The reader is **total or
//! refused**: a declaration of any other name, shape or clause count, a
//! callee that is not a C identifier, a value other than the shape's, a
//! callee declared twice (in one module or across the modules bound
//! together), or no declaration at all refuses the whole binding, and a
//! refused binding admits no callee.
//!
//! `QCore.LiteralFactBinding` models the binding ([`bind`]); the vectors
//! below are its `bindingVectors`, line for line.

use std::collections::BTreeSet;

use qcore_frontend::frontend::parse_source_program;

use crate::contract_observation::{ContractFact, contract_fact_literal};

/// The shape of one literal-fact module: the declaration-name prefix, the
/// fact's name and the one value a declaration of it may carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FactShape {
    /// Every declaration's name starts with it.
    pub prefix: &'static str,
    /// The fact beside `callee`.
    pub fact: &'static str,
    /// The only value the binding admits.
    pub value: i128,
}

/// Rule 14e: the call's result is a fresh object every byte of which is
/// zero (C11 7.22.3.2 for `calloc`), stated as `result_zero_filled == 1`.
pub const ZERO_FILLED_RESULT: FactShape = FactShape {
    prefix: "zero_filled_",
    fact: "result_zero_filled",
    value: 1,
};

/// Rule 38c: the call closes the descriptor its argument 0 names (POSIX
/// `close`), stated as `closes_descriptor_argument == 0`.
pub const DESCRIPTOR_CLOSE: FactShape = FactShape {
    prefix: "descriptor_close_",
    fact: "closes_descriptor_argument",
    value: 0,
};

/// One declaration, read: `(callee, value)`. `QCore.LiteralFactBinding.Decl`.
pub type Decl = (String, i128);

/// Bind the declarations to the set of callees declared with `value`, or
/// refuse: no declaration, another value, or a callee declared twice.
/// `QCore.LiteralFactBinding.bind`, clause for clause.
pub fn bind(value: i128, declarations: &[Decl]) -> Result<BTreeSet<String>, &'static str> {
    if declarations.is_empty() {
        return Err("literal-fact-empty");
    }
    let mut callees = BTreeSet::new();
    for (callee, declared) in declarations {
        if *declared != value {
            return Err("literal-fact-value");
        }
        if !callees.insert(callee.clone()) {
            return Err("literal-fact-duplicate");
        }
    }
    Ok(callees)
}

fn is_c_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Read a module's declarations of `shape` as [`Decl`]s, total or refused.
///
/// # Errors
///
/// A module that does not parse, or any declaration that is not of the shape.
pub fn read_declarations(source: &str, shape: FactShape) -> Result<Vec<Decl>, String> {
    let parsed = parse_source_program(source).map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for declaration in &parsed.declarations {
        let name = &declaration.value.name;
        if !name.starts_with(shape.prefix) {
            return Err(format!("`{name}` is not a `{}` declaration", shape.fact));
        }
        let clauses = declaration
            .value
            .function_contract
            .as_ref()
            .map_or(0, |contract| contract.clauses.len());
        if clauses != 2 {
            return Err(format!("`{name}` has {clauses} clauses, not 2"));
        }
        let callee = match contract_fact_literal(source, name, "callee")? {
            ContractFact::Text(callee) if is_c_identifier(&callee) => callee,
            other => return Err(format!("`{name}`: callee {other:?} is not a C identifier")),
        };
        let value = match contract_fact_literal(source, name, shape.fact)? {
            ContractFact::Integer(value) => value,
            other => {
                return Err(format!(
                    "`{name}`: {} {other:?} is not an integer",
                    shape.fact
                ));
            }
        };
        out.push((callee, value));
    }
    Ok(out)
}

/// The callees a set of modules declares with `shape`, bound together, or
/// why the binding is refused. A refused binding admits no callee.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredCallees {
    shape: FactShape,
    callees: BTreeSet<String>,
    refused: Option<String>,
}

impl DeclaredCallees {
    /// Bind every declaration of `modules` together (a callee two modules
    /// declare refuses, as one declared twice in one module does).
    #[must_use]
    pub fn from_modules(shape: FactShape, modules: &[&str]) -> Self {
        let mut declarations = Vec::new();
        for module in modules {
            match read_declarations(module, shape) {
                Ok(read) => declarations.extend(read),
                Err(error) => return Self::refused(shape, error),
            }
        }
        match bind(shape.value, &declarations) {
            Ok(callees) => Self {
                shape,
                callees,
                refused: None,
            },
            Err(error) => Self::refused(shape, error.to_owned()),
        }
    }

    fn refused(shape: FactShape, error: String) -> Self {
        Self {
            shape,
            callees: BTreeSet::new(),
            refused: Some(error),
        }
    }

    /// The bound callees (empty when refused).
    #[must_use]
    pub fn callees(&self) -> &BTreeSet<String> {
        &self.callees
    }

    /// Why the binding was refused, if it was.
    #[must_use]
    pub fn refusal(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    /// Whether `callee` is declared with the shape's fact.
    #[must_use]
    pub fn admits(&self, callee: &str) -> bool {
        self.callees.contains(callee)
    }

    /// The shape bound.
    #[must_use]
    pub const fn shape(&self) -> FactShape {
        self.shape
    }
}

/// One shared vector: `(name, value, declarations, expected code)`.
pub type BindingVector = (
    &'static str,
    i128,
    &'static [(&'static str, i128)],
    &'static str,
);

/// The binding's shared vectors: `(name, value, declarations, expected
/// code)`, where the code is the bound callees joined by a space, or the
/// refusal. `QCore.LiteralFactBinding.bindingVectors`, line for line.
pub const BINDING_VECTORS: &[BindingVector] = &[
    ("two callees at one", 1, &[("a", 1), ("b", 1)], "a b"),
    ("one callee at zero", 0, &[("close", 0)], "close"),
    ("no declaration", 1, &[], "literal-fact-empty"),
    (
        "a callee at another value",
        1,
        &[("a", 1), ("b", 0)],
        "literal-fact-value",
    ),
    (
        "a callee declared twice",
        0,
        &[("a", 0), ("a", 0)],
        "literal-fact-duplicate",
    ),
];

/// The vector code of [`bind`] over `declarations`.
#[must_use]
pub fn code(value: i128, declarations: &[(&str, i128)]) -> String {
    let declarations: Vec<Decl> = declarations
        .iter()
        .map(|(callee, declared)| ((*callee).to_owned(), *declared))
        .collect();
    match bind(value, &declarations) {
        Ok(callees) => callees.into_iter().collect::<Vec<_>>().join(" "),
        Err(refusal) => refusal.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_binding_vectors_hold() {
        for (name, value, declarations, expected) in BINDING_VECTORS {
            assert_eq!(code(*value, declarations), *expected, "{name}");
        }
    }

    /// The vectors are Lean's `bindingVectors`, line for line.
    #[test]
    fn binding_vectors_are_lean_s() {
        let lean = include_str!("../../../proof/QCore/LiteralFactBinding.lean");
        let rendered = BINDING_VECTORS
            .iter()
            .map(|(name, value, declarations, expected)| {
                let declarations = declarations
                    .iter()
                    .map(|(callee, declared)| format!("(\"{callee}\", {declared})"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("(\"{name}\", {value}, [{declarations}], \"{expected}\")")
            })
            .collect::<Vec<_>>()
            .join(", ");
        assert!(
            lean.contains(&format!(
                "def bindingVectors : List (String × Int × List Decl × String) := [{rendered}]"
            )),
            "{rendered}"
        );
    }

    const ONE: &str = "module contract;\nextern fn zero_filled_calloc() -> unit\ncontract { ensures normal callee == \"calloc\"; ensures normal result_zero_filled == 1; };\n";

    #[test]
    fn a_module_reads_total_or_refused() {
        let bound = DeclaredCallees::from_modules(ZERO_FILLED_RESULT, &[ONE]);
        assert_eq!(bound.refusal(), None);
        assert!(bound.admits("calloc"));
        assert!(!bound.admits("malloc"));
        let refused = [
            ONE.replace("zero_filled_calloc", "filled_calloc"),
            ONE.replace("result_zero_filled == 1", "result_zero_filled == 0"),
            ONE.replace("result_zero_filled == 1", "result_zero_filled == \"1\""),
            ONE.replace("\"calloc\"", "\"cal loc\""),
            ONE.replace("; ensures normal result_zero_filled == 1", ""),
            ONE.replace("};", "ensures normal defer == 0; };"),
            format!("{ONE}{}", ONE.replace("module contract;\n", "")),
            "module contract;\n".to_owned(),
        ];
        for text in refused {
            let bound = DeclaredCallees::from_modules(ZERO_FILLED_RESULT, &[&text]);
            assert!(bound.refusal().is_some(), "{text}");
            assert!(bound.callees().is_empty(), "{text}");
        }
        // Two modules declaring one callee refuse together.
        let twice = DeclaredCallees::from_modules(ZERO_FILLED_RESULT, &[ONE, ONE]);
        assert_eq!(twice.refusal(), Some("literal-fact-duplicate"));
        // A module of another shape refuses.
        let other = DeclaredCallees::from_modules(DESCRIPTOR_CLOSE, &[ONE]);
        assert!(other.refusal().is_some());
    }
}
