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

//! Card **RUST-SIDE-CONTRACT-MIGRATION** phase 2 (gateway rule 48 as
//! amended): declared frame effects of C callees, read from a literal-fact
//! module (the fact grammar G06, as `libc/callee_effects.qv` uses it).
//!
//! A module is a list of argument-free policy declarations
//! `extern fn frame_effect_N() -> unit contract { ensures normal callee ==
//! "C"; ensures normal object_writes == 0; };`. Each states that the C
//! function `C` writes no object of the program (it may set `errno`, C11
//! 7.5p3). The reader is **total or refused**: a declaration of any other
//! name, shape or clause count, a callee that is not a C identifier, a value
//! other than `0`, a callee declared twice, or a module with no declaration
//! refuses the whole module, and a refused module admits no function.
//!
//! `QCore.FrameEffectBinding` models the binding (`bind`); the vectors below
//! are its `bindingVectors`, line for line.

use std::collections::BTreeSet;

use qcore_frontend::frontend::parse_source_program;

use crate::contract_observation::{ContractFact, contract_fact_literal};

/// The declaration-name prefix of a frame-effect declaration.
pub const DECLARATION_PREFIX: &str = "frame_effect_";

/// One declaration, read: `(callee, object_writes)`. The input of
/// [`bind`], and `QCore.FrameEffectBinding.Decl`.
pub type Decl = (String, i128);

/// Bind the declarations to the set of callees that write no object, or
/// refuse: no declaration, a nonzero fact, or a callee declared twice.
/// `QCore.FrameEffectBinding.bind`, clause for clause.
pub fn bind(declarations: &[Decl]) -> Result<BTreeSet<String>, &'static str> {
    if declarations.is_empty() {
        return Err("frame-effect-empty");
    }
    let mut callees = BTreeSet::new();
    for (callee, writes) in declarations {
        if *writes != 0 {
            return Err("frame-effect-writes");
        }
        if !callees.insert(callee.clone()) {
            return Err("frame-effect-duplicate");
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

/// Read a module's declarations as [`Decl`]s, total or refused.
pub fn read_declarations(source: &str) -> Result<Vec<Decl>, String> {
    let parsed = parse_source_program(source).map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for declaration in &parsed.declarations {
        let name = &declaration.value.name;
        if !name.starts_with(DECLARATION_PREFIX) {
            return Err(format!("`{name}` is not a frame-effect declaration"));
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
        let writes = match contract_fact_literal(source, name, "object_writes")? {
            ContractFact::Integer(value) => value,
            other => {
                return Err(format!(
                    "`{name}`: object_writes {other:?} is not an integer"
                ));
            }
        };
        out.push((callee, writes));
    }
    Ok(out)
}

/// The callees a module declares to write no object, total or refused.
pub fn read_only_callees(source: &str) -> Result<BTreeSet<String>, String> {
    let declarations = read_declarations(source)?;
    bind(&declarations).map_err(str::to_owned)
}

/// One shared vector: `(name, declarations, expected code)`.
pub type BindingVector = (&'static str, &'static [(&'static str, i128)], &'static str);

/// The binding's shared vectors: `(name, declarations, expected code)`,
/// where the code is the bound callees joined by a space, or the refusal.
/// `QCore.FrameEffectBinding.bindingVectors`, line for line.
pub const BINDING_VECTORS: &[BindingVector] = &[
    ("two read-only callees", &[("a", 0), ("b", 0)], "a b"),
    ("no declaration", &[], "frame-effect-empty"),
    (
        "a callee that writes",
        &[("a", 0), ("b", 1)],
        "frame-effect-writes",
    ),
    (
        "a callee declared twice",
        &[("a", 0), ("a", 0)],
        "frame-effect-duplicate",
    ),
];

/// The vector code of [`bind`] over `declarations`.
pub fn code(declarations: &[(&str, i128)]) -> String {
    let declarations: Vec<Decl> = declarations
        .iter()
        .map(|(callee, writes)| ((*callee).to_owned(), *writes))
        .collect();
    match bind(&declarations) {
        Ok(callees) => callees.into_iter().collect::<Vec<_>>().join(" "),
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
        let lean = include_str!("../../../proof/QCore/FrameEffectBinding.lean");
        let rendered = BINDING_VECTORS
            .iter()
            .map(|(name, declarations, expected)| {
                let declarations = declarations
                    .iter()
                    .map(|(callee, writes)| format!("(\"{callee}\", {writes})"))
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

    const ONE: &str = "module contract;\nextern fn frame_effect_strlen() -> unit\ncontract { ensures normal callee == \"strlen\"; ensures normal object_writes == 0; };\n";

    #[test]
    fn a_module_reads_total_or_refused() {
        assert_eq!(
            read_only_callees(ONE).unwrap(),
            BTreeSet::from(["strlen".to_owned()])
        );
        let refused = [
            ONE.replace("frame_effect_strlen", "effect_strlen"),
            ONE.replace("object_writes == 0", "object_writes == 1"),
            ONE.replace("\"strlen\"", "\"str len\""),
            ONE.replace("; ensures normal object_writes == 0", ""),
            ONE.replace("};", "ensures normal defer == 0; };"),
            format!("{ONE}{}", ONE.replace("module contract;\n", "")),
            "module contract;\n".to_owned(),
        ];
        for text in refused {
            assert!(read_only_callees(&text).is_err(), "{text}");
        }
    }
}
