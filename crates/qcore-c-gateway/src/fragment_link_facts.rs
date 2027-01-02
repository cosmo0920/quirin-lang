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

//! Card **FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET** — what a unit manifest
//! states so that the function linker can decide a cross-unit import: the
//! unit's target, its link configuration, and Clang's type of every function
//! it exports or calls elsewhere.
//!
//! # The link configuration
//!
//! `compile_task_sha256` names one compile task: it holds the file name, so it
//! never agrees between two files. It stays the unit's identity. Two units may
//! be linked when their **link configurations** agree, which are everything
//! the compile command fixes that can change what a shared header declares:
//!
//! - the target triple (explicit, or the frontend's own default): sizes,
//!   alignments, calling convention;
//! - the C dialect: `__STDC_VERSION__`, `__STRICT_ANSI__`, keywords;
//! - every option that changes the ABI or a predefined macro
//!   ([`interface_option`]);
//! - the final state of every `-D` and `-U`: any macro may select a record's
//!   member or a prototype, so none is assumed harmless.
//!
//! Warnings, `-g` and the section flags change none of these and are left out.
//! Include search paths are left out too, because every directory of a project
//! has its own: a header they change shows in the compared type and in the
//! layouts of the records it names, as in rule 40. A record reached only
//! through a member pointer is compared by tag, rule 40's own limit
//! (`LINK-STANDING-INDIRECT-RECORD-IDENTITY`).
//!
//! Rule 40 requires no equal configuration of the two units (its artifact
//! shows that one executable links both). This route has no such artifact, so
//! this condition is in addition to rule 40's type conditions (14) and (15),
//! never in place of them.
//!
//! # The types
//!
//! Types come from Clang ([`crate::link_call_type`]), never from token text.
//! Clang's typed AST of the unit gives each callee's declarations, linkage and
//! attributes, and which declaration each call names. What it does not give is
//! left out of the manifest, and the import is refused.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fragment_link_standing::{
    CalleeExportStanding, CallerLinkExpectation, FragmentCallSignature, RecordLayout,
};
use crate::legacy_c::{
    C11TranslationUnit, CCompilerDialect, CFrontendFlag, COptimizationLevel, CPreprocessorOption,
    LegacyCertificateRequest,
};
use crate::typed_c_ast::{children, kind};

/// A unit's target and link configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkUnitFacts {
    /// The target triple the unit was analysed for; `None` when it is not
    /// known, and then no declaration with a platform variant is read.
    pub target: Option<String>,
    /// The link configuration as readable text, without the target.
    pub configuration: String,
}

impl LinkUnitFacts {
    /// Read the facts of a unit compiled in `dialect` under `definitions` and
    /// then `options`, the order in which Clang receives them.
    #[must_use]
    pub fn read(
        dialect: CCompilerDialect,
        definitions: &[String],
        options: &[CPreprocessorOption],
    ) -> Self {
        // The last action on a name decides it: `-DA -UA` leaves it undefined.
        let mut macros = BTreeMap::<String, String>::new();
        let mut switches = BTreeSet::new();
        for definition in definitions {
            let (name, action) = definition_of(definition);
            macros.insert(name, action);
        }
        for option in options {
            match option {
                CPreprocessorOption::Define(text) => {
                    let (name, action) = definition_of(text);
                    macros.insert(name, action);
                }
                CPreprocessorOption::Undefine(name) => {
                    macros.insert(name.clone(), format!("-U{name}"));
                }
                CPreprocessorOption::FrontendFlag(flag) => {
                    switches.extend(interface_option(flag));
                }
                CPreprocessorOption::Include(_)
                | CPreprocessorOption::SystemInclude(_)
                | CPreprocessorOption::QuoteInclude(_) => {}
            }
        }
        Self {
            target: crate::legacy_c::unit_target(options),
            configuration: serde_json::json!({
                "dialect": format!("{dialect:?}"),
                "options": switches,
                "macros": macros.values().collect::<Vec<_>>(),
            })
            .to_string(),
        }
    }

    /// The identity two units compare. Empty, which agrees with nothing, when
    /// the target is not known.
    #[must_use]
    pub fn config_id(&self) -> String {
        self.target.as_ref().map_or_else(String::new, |target| {
            qcore_schemas::sha256_hex(
                format!("link-configuration/1\0{target}\0{}", self.configuration).as_bytes(),
            )
        })
    }
}

/// The macro a `-D` names and its action, a bare `NAME` meaning `NAME=1`.
fn definition_of(text: &str) -> (String, String) {
    let name = text[..text.find(['=', '(']).unwrap_or(text.len())].to_owned();
    let action = if text.contains('=') {
        format!("-D{text}")
    } else {
        format!("-D{text}=1")
    };
    (name, action)
}

/// The option as part of the link configuration: `Some` when it changes the
/// ABI or a macro Clang predefines (a header may branch on either), `None`
/// when it changes neither. A new flag does not compile until it is placed.
fn interface_option(flag: &CFrontendFlag) -> Option<String> {
    match flag {
        // The target is stated on its own.
        CFrontendFlag::Target(_) => None,
        CFrontendFlag::Abi(abi) => Some(format!("abi={}", abi.name())),
        CFrontendFlag::Architecture(name) => Some(format!("arch={name}")),
        CFrontendFlag::PositionIndependentCode => Some("pic".into()),
        CFrontendFlag::PositionIndependentExecutable => Some("pie".into()),
        CFrontendFlag::AddressUndefinedSanitizers => Some("sanitize=address,undefined".into()),
        // Only the macros a level predefines count.
        CFrontendFlag::Optimization(level) => match level {
            COptimizationLevel::None => None,
            COptimizationLevel::Level1
            | COptimizationLevel::Level2
            | COptimizationLevel::Level3
            | COptimizationLevel::Debug => Some("optimize".into()),
            COptimizationLevel::Size | COptimizationLevel::MinimumSize => {
                Some("optimize-size".into())
            }
        },
        CFrontendFlag::AllWarnings
        | CFrontendFlag::ExtraWarnings
        | CFrontendFlag::UndefPrefix(_)
        | CFrontendFlag::DebugInformation
        | CFrontendFlag::AssemblerNoExecStack
        | CFrontendFlag::StrictAliasingWarnings
        | CFrontendFlag::StrictPrototypes
        | CFrontendFlag::UndefinedIdentifierWarnings
        | CFrontendFlag::MissingPrototypes
        | CFrontendFlag::InitSelf
        | CFrontendFlag::MissingFieldInitializers
        | CFrontendFlag::DeclarationAfterStatement
        | CFrontendFlag::AddressComparisons
        | CFrontendFlag::OverrideInit
        | CFrontendFlag::WriteStrings
        | CFrontendFlag::VariableLengthArrays
        | CFrontendFlag::FormatWarnings
        | CFrontendFlag::FormatSecurityWarnings
        | CFrontendFlag::NoPedantic
        | CFrontendFlag::NoUnusedParameter
        | CFrontendFlag::NoUnusedFunction
        | CFrontendFlag::NoPragmas
        | CFrontendFlag::NoVoidPointerToEnumCast
        | CFrontendFlag::NoStrictAliasing
        | CFrontendFlag::FunctionSections
        | CFrontendFlag::DataSections => None,
    }
}

/// One function fragment as the standing reader needs it.
pub(crate) struct FragmentCalls<'a> {
    pub(crate) function: &'a str,
    pub(crate) external: bool,
    pub(crate) callees: &'a [String],
}

/// The unit text Clang reads and how it reads it.
pub(crate) struct LinkUnitText<'a> {
    pub(crate) text: &'a str,
    pub(crate) request: LegacyCertificateRequest,
    pub(crate) dialect: CCompilerDialect,
}

type Exports = BTreeMap<String, CalleeExportStanding>;
type Expectations = BTreeMap<String, Vec<CallerLinkExpectation>>;

/// Rule 40's data for one unit: the standing of each defined function, and
/// what each function expects of the callees it does not define. A type Clang
/// does not give is `None`, which refuses the import.
pub(crate) fn standing(
    unit_label: &str,
    facts: &LinkUnitFacts,
    unit: &LinkUnitText<'_>,
    functions: &[FragmentCalls<'_>],
) -> (Exports, Expectations) {
    let config_id = facts.config_id();
    let defined = functions
        .iter()
        .map(|entry| entry.function)
        .collect::<BTreeSet<_>>();
    let mut wanted = functions
        .iter()
        .filter(|entry| entry.external)
        .map(|entry| entry.function)
        .collect::<BTreeSet<_>>();
    wanted.extend(
        functions
            .iter()
            .flat_map(|entry| entry.callees)
            .map(String::as_str)
            .filter(|callee| !defined.contains(callee)),
    );
    let types = if facts.target.is_some() && !wanted.is_empty() {
        UnitTypes::read(unit, &defined, &wanted).unwrap_or_default()
    } else {
        UnitTypes::default()
    };

    let mut exports = Exports::new();
    for entry in functions {
        let known = types.declarations.get(entry.function);
        exports.insert(
            entry.function.to_owned(),
            CalleeExportStanding {
                symbol: entry.function.to_owned(),
                unit_label: unit_label.to_owned(),
                config_id: config_id.clone(),
                external_linkage: entry.external && !known.is_some_and(|known| known.is_static),
                binding: known.and_then(|known| known.binding.clone()),
                defined_signature: types.signatures.get(entry.function).cloned(),
            },
        );
    }
    // A definition the fragments leave out (an included `.c` file) still
    // defines its symbol: another unit's definition is then a duplicate.
    for name in &types.external_definitions {
        exports
            .entry(name.clone())
            .or_insert_with(|| CalleeExportStanding {
                symbol: name.clone(),
                unit_label: unit_label.to_owned(),
                config_id: config_id.clone(),
                external_linkage: true,
                binding: None,
                defined_signature: None,
            });
    }

    let mut expectations = Expectations::new();
    for entry in functions {
        let rows = entry
            .callees
            .iter()
            .filter(|callee| !defined.contains(callee.as_str()))
            .map(|callee| CallerLinkExpectation {
                callee: callee.clone(),
                declared_signature: types.called_signature(entry.function, callee),
                config_id: config_id.clone(),
            })
            .collect::<Vec<_>>();
        if !rows.is_empty() {
            expectations.insert(entry.function.to_owned(), rows);
        }
    }
    (exports, expectations)
}

/// What Clang's typed AST says of one wanted function name.
#[derive(Clone, Debug, Default)]
struct Declarations {
    nodes: Vec<Value>,
    is_static: bool,
    has_body: bool,
    /// Why the symbol is not a plain strong function of that name.
    binding: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct UnitTypes {
    declarations: BTreeMap<String, Declarations>,
    /// Each defined function's references: name to whether every reference of
    /// that name is to a function (a parameter or variable may hide one).
    references: BTreeMap<String, BTreeMap<String, bool>>,
    external_definitions: BTreeSet<String>,
    signatures: BTreeMap<String, FragmentCallSignature>,
}

impl UnitTypes {
    fn read(
        unit: &LinkUnitText<'_>,
        defined: &BTreeSet<&str>,
        wanted: &BTreeSet<&str>,
    ) -> Result<Self, String> {
        let view = C11TranslationUnit {
            source: unit.text,
            include_paths: unit.request.include_paths.clone(),
            definitions: unit.request.definitions.clone(),
            preprocessor_options: unit.request.preprocessor_options.clone(),
            dialect: unit.dialect,
            input: unit.request.input.clone(),
            ..C11TranslationUnit::default()
        };
        let mut types = Self::default();
        crate::typed_c_ast::translation_unit_ast_read(unit.text, &view, |reader| {
            crate::deep_unit_ast::for_each_declaration(reader, |declaration| {
                types.declaration(declaration, defined, wanted);
            })
        })?;
        let nodes = types
            .declarations
            .iter()
            .map(|(name, known)| (name.clone(), known.nodes.clone()))
            .collect();
        let prototypes =
            crate::link_call_type::read_prototypes(unit.text, &unit.request, unit.dialect, &nodes)?;
        let prototypes = prototypes
            .into_iter()
            .filter_map(|(name, read)| Some((name, read.ok()?)))
            .collect::<BTreeMap<_, _>>();
        let layouts = if prototypes.values().any(|read| !read.records.is_empty()) {
            crate::link_call_type::record_layouts(unit.text, &unit.request, unit.dialect)?
        } else {
            crate::link_call_type::Layouts::new()
        };
        types.signatures = prototypes
            .into_iter()
            .map(|(name, read)| {
                let (reachable, indirect) = crate::link_call_type::transitive_records_with_indirect(
                    &read.records,
                    &layouts,
                );
                let records = reachable
                    .into_iter()
                    .map(|record| {
                        let layout = match layouts.get(&record) {
                            None if indirect.contains(&record) => RecordLayout::Ambiguous,
                            None => RecordLayout::Incomplete,
                            Some(None) => RecordLayout::Ambiguous,
                            Some(Some(text)) => {
                                RecordLayout::Complete(qcore_schemas::sha256_hex(text.as_bytes()))
                            }
                        };
                        (record, layout)
                    })
                    .collect();
                let signature = FragmentCallSignature {
                    return_type: read.result,
                    param_types: read.parameters,
                    variadic: read.variadic,
                    attributes: read.attributes,
                    records,
                };
                (name, signature)
            })
            .collect();
        Ok(types)
    }

    /// Read one file-scope declaration.
    fn declaration(&mut self, node: Value, defined: &BTreeSet<&str>, wanted: &BTreeSet<&str>) {
        if kind(&node) != "FunctionDecl" {
            return;
        }
        let name = node["name"].as_str().unwrap_or("").to_owned();
        let has_body = children(&node)
            .iter()
            .any(|child| kind(child) == "CompoundStmt");
        if has_body && defined.contains(name.as_str()) {
            let mut references = BTreeMap::new();
            self.body(&node, wanted, &mut references);
            self.references.insert(name.clone(), references);
        }
        // An alias defines its name without a body. An inline definition may or
        // may not be an external one; it is counted, which can only refuse.
        let defines = has_body
            || children(&node)
                .iter()
                .any(|child| matches!(kind(child), "AliasAttr" | "IFuncAttr"));
        if defines && node["storageClass"].as_str() != Some("static") {
            self.external_definitions.insert(name.clone());
        }
        if wanted.contains(name.as_str()) {
            self.keep(node, has_body);
        }
    }

    /// Collect a definition's references and block-scope declarations.
    fn body(
        &mut self,
        node: &Value,
        wanted: &BTreeSet<&str>,
        references: &mut BTreeMap<String, bool>,
    ) {
        for child in children(node) {
            if kind(child) == "DeclRefExpr" {
                let to = &child["referencedDecl"];
                if let Some(name) = to["name"].as_str().filter(|name| wanted.contains(name)) {
                    let function = kind(to) == "FunctionDecl";
                    *references.entry(name.to_owned()).or_insert(true) &= function;
                }
            }
            if kind(child) == "FunctionDecl"
                && child["name"]
                    .as_str()
                    .is_some_and(|name| wanted.contains(name))
            {
                let mut nested = child.clone();
                // The mark by which `link_call_type` refuses a block-scope
                // declaration.
                nested["parentDeclContextId"] = "block".into();
                self.keep(nested, false);
            }
            self.body(child, wanted, references);
        }
    }

    fn keep(&mut self, mut node: Value, has_body: bool) {
        // Clang's own declaration of a library function is not the unit's.
        if node["isImplicit"].as_bool() == Some(true) {
            return;
        }
        let name = node["name"].as_str().unwrap_or("").to_owned();
        let binding = binding_refusal(&node);
        let known = self.declarations.entry(name).or_default();
        known.is_static |= node["storageClass"].as_str() == Some("static");
        known.has_body |= has_body;
        if known.binding.is_none() {
            known.binding = binding;
        }
        node["inner"] = Value::Null;
        known.nodes.push(node);
    }

    /// The type `function` calls `callee` with, when every reference is to a
    /// function that the unit only declares, by its own name.
    fn called_signature(&self, function: &str, callee: &str) -> Option<FragmentCallSignature> {
        let known = self.declarations.get(callee)?;
        let named = self
            .references
            .get(function)?
            .get(callee)
            .copied()
            .unwrap_or(false);
        if !named || known.is_static || known.has_body || known.binding.is_some() {
            return None;
        }
        self.signatures.get(callee).cloned()
    }
}

/// Why a declaration's symbol is not a plain strong function of its own name
/// (rule 40 conditions (6) and (7)): an inline definition may provide no
/// external one, and these attributes rename, weaken, alias or hide the symbol
/// or give it more than one body.
fn binding_refusal(node: &Value) -> Option<String> {
    if node["inline"].as_bool() == Some(true) {
        return Some("inline definition".into());
    }
    children(node).iter().find_map(|child| {
        let name = kind(child).strip_suffix("Attr")?;
        let refused = match name {
            "Visibility" => child["visibility"].as_str() != Some("default"),
            _ => matches!(
                name,
                "Alias"
                    | "AsmLabel"
                    | "CPUDispatch"
                    | "CPUSpecific"
                    | "DLLImport"
                    | "GNUInline"
                    | "IFunc"
                    | "InternalLinkage"
                    | "Overloadable"
                    | "SelectAny"
                    | "Target"
                    | "TargetClones"
                    | "TargetVersion"
                    | "Weak"
                    | "WeakImport"
                    | "WeakRef"
            ),
        };
        refused.then(|| format!("{name} attribute"))
    })
}
