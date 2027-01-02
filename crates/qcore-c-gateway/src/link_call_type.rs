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

//! Card **LINK-STANDING** (rule 40): Clang's type of a cross-unit callee in
//! one translation unit, read so that a derived link resolution can compare
//! the caller's declaration in force with the home definition.
//!
//! The executable's symbol tables say which definition a reference binds to;
//! they carry no type. Whether the call and the definition agree on the
//! function type, and so on calling convention, is read from the two units
//! the route already preprocesses:
//!
//! 1. **Declarations.** Clang's name-filtered dump of the unit, with one
//!    appended probe `typedef __typeof__(NAME) __quirin_link_call_type_NAME;`
//!    (the probe's name contains `NAME`, so one launch returns both). Every
//!    `FunctionDecl` of exactly `NAME` must be at file scope (no
//!    `parentDeclContextId`: a block-scope declaration could put another type
//!    in force at some call) and must spell one type. Then the declaration in
//!    force at every call in the unit, and the definition in the home unit,
//!    has the probe's type.
//! 2. **Canonical signature.** The probe's type tree is rendered with every
//!    sugar node removed (typedefs, elaboration, parentheses, `typeof`,
//!    decayed parameters), the parameters' top-level qualifiers dropped (C11
//!    6.7.6.3p15) and the prototype's own attributes (`variadic`, `cc`, ...)
//!    kept. A node kind outside the rendered set, a function without a
//!    prototype, or an unnamed record or enumeration refuses.
//! 3. **Records.** A tagged record named anywhere in the signature is
//!    compared by tag. Where both units complete it, Clang's canonical
//!    record layout (`-fdump-record-layouts-complete
//!    -fdump-record-layouts-canonical`: offsets, member names and canonical
//!    member types, embedded records expanded) must be equal. A direct
//!    signature record that only one unit completes is opaque to the other,
//!    which cannot read its members. Card **LINK-STANDING-INDIRECT-RECORD-IDENTITY**
//!    extends this check transitively: every tagged record referenced through
//!    a member of a completed record (member pointers, pointer arrays,
//!    function-pointer members, etc.) must be complete in both units and have
//!    identical canonical layout; differing, ambiguous/unprovable, or
//!    opaque/incomplete indirect records refuse fail-closed.
//!
//! Premises: faithful Clang extraction (trust boundary 28); C11 6.2.7 and
//! 6.5.2.2p9: a call through a type compatible with the definition's is
//! defined, and equal canonical types are compatible. The comparison is
//! `QCore.CrossUnitSummary.typeAgrees`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::Value;

use crate::legacy_c::{C11TranslationUnit, CCompilerDialect, LegacyCertificateRequest};
use crate::typed_c_ast::{children, kind};

/// The probe typedef's name prefix.
pub const PROBE_PREFIX: &str = "__quirin_link_call_type_";

/// Card `LINK-STANDING-MEMBER-CALL-TYPE`: the member-type probe typedef's name
/// prefix.
pub const MEMBER_PROBE_PREFIX: &str = "__quirin_link_member_type_";

/// Refusal: the unit gives no type for the callee.
pub const TYPE_UNAVAILABLE: &str = "call type unavailable";
/// Refusal: the caller's type and the home definition's type differ.
pub const TYPE_DIFFERS: &str = "call type differs from the home definition's type";

/// Prefix of a canonical signature for a zero-parameter function without a
/// prototype (C11 6.7.6.3p14 & 6.5.2.2p6), disjoint from prototyped `fn(`.
pub const NO_PROTO_ZERO_PARAMS_PREFIX: &str = "fn-noproto-0(";

/// One unit's reading of a callee's type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallType {
    /// The canonical signature.
    pub signature: String,
    /// The tagged records the signature names (`struct T`, `union T`).
    pub records: BTreeSet<String>,
}

/// A unit's canonical record layouts by record name; `None` for a name the
/// dump lays out more than once with different text.
pub type Layouts = BTreeMap<String, Option<String>>;

fn view<'a>(
    source: &'a str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
) -> C11TranslationUnit<'a> {
    C11TranslationUnit {
        source,
        include_paths: request.include_paths.clone(),
        definitions: request.definitions.clone(),
        preprocessor_options: request.preprocessor_options.clone(),
        dialect,
        // Card CONF-17: the unit's own input identity (rule 11ab).
        input: request.input.clone(),
        ..C11TranslationUnit::default()
    }
}

fn validate_identifier(name: &str) -> Result<(), String> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
        || name.as_bytes()[0].is_ascii_digit()
    {
        return Err(format!("{TYPE_UNAVAILABLE}: `{name}` is not an identifier"));
    }
    Ok(())
}

fn probe_declarations(
    preprocessed: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    name: &str,
) -> Result<Vec<Value>, String> {
    validate_identifier(name)?;
    let probe = format!("{PROBE_PREFIX}{name}");
    let source = format!("{preprocessed}\ntypedef __typeof__({name}) {probe};\n");
    let unit = view(&source, request, dialect);
    crate::typed_c_ast::filtered_declarations_uncached(&source, &unit, name)
        .map_err(|error| format!("{TYPE_UNAVAILABLE}: {error}"))
}

fn parse_member_key(member: &str) -> Result<(&str, Vec<&str>), String> {
    let mut parts = member.split('.');
    let Some(tag) = parts.next() else {
        return Err(format!("{TYPE_UNAVAILABLE}: empty member key"));
    };
    let fields: Vec<&str> = parts.collect();
    if fields.is_empty() {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: member key `{member}` has no field segment"
        ));
    }
    validate_identifier(tag).map_err(|_| {
        format!("{TYPE_UNAVAILABLE}: member key `{member}` has non-identifier record tag `{tag}`")
    })?;
    for &field in &fields {
        validate_identifier(field).map_err(|_| {
            format!("{TYPE_UNAVAILABLE}: member key `{member}` has non-identifier field `{field}`")
        })?;
    }
    Ok((tag, fields))
}

fn probe_member_declarations(
    preprocessed: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    member: &str,
) -> Result<(Vec<Value>, String), String> {
    let (tag, fields) = parse_member_key(member)?;
    let field_chain = fields.join(".");
    let probe = format!("{MEMBER_PROBE_PREFIX}{tag}_{}", fields.join("_"));
    let source = format!(
        "{preprocessed}\ntypedef __typeof__(((struct {tag} *)0)->{field_chain}) {probe};\n"
    );
    let unit = view(&source, request, dialect);
    let values = crate::typed_c_ast::filtered_declarations_uncached(&source, &unit, &probe)
        .map_err(|error| format!("{TYPE_UNAVAILABLE}: member `{member}`: {error}"))?;
    Ok((values, probe))
}

/// Read the canonical function-pointer pointee type of a record member
/// (`TAG.FIELD` or `TAG.f1.f2`) in a preprocessed unit (card
/// `LINK-STANDING-MEMBER-CALL-TYPE`, rule 40).
///
/// Fails closed (`TYPE_UNAVAILABLE`) if `member` is not a valid `TAG.FIELD...`
/// path, if `struct TAG` is missing or incomplete, if the field is absent, if
/// the member is not a pointer to a prototyped function (`FunctionProtoType`),
/// or if its pointee signature names an untagged record/enum or unsupported
/// Clang type node.
pub fn read_member(
    preprocessed: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    member: &str,
) -> Result<CallType, String> {
    let (values, probe) = probe_member_declarations(preprocessed, request, dialect, member)?;
    from_member_declarations(&values, &probe, member)
}

fn from_member_declarations(
    values: &[Value],
    probe: &str,
    member: &str,
) -> Result<CallType, String> {
    let probes = values
        .iter()
        .filter(|value| kind(value) == "TypedefDecl" && value["name"].as_str() == Some(probe))
        .collect::<Vec<_>>();
    let [typedef] = probes.as_slice() else {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: member `{member}` has no single type probe"
        ));
    };
    let [tree] = children(typedef) else {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: member `{member}` type probe has no type tree"
        ));
    };
    let field_type = strip_sugar(tree)?;
    // C11 6.3.2.1p2: lvalue conversion drops top-level qualifiers on the
    // function-pointer member itself (e.g. `void (* const cb)(int)`).
    let field_type = if kind(field_type) == "QualType" {
        strip_sugar(first(field_type)?)?
    } else {
        field_type
    };
    if kind(field_type) != "PointerType" {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: member `{member}` is not a function pointer ({})",
            kind(field_type)
        ));
    }
    let pointee = strip_sugar(first(field_type)?)?;
    if kind(pointee) != "FunctionProtoType" {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: member `{member}` pointee is not a prototyped function ({})",
            kind(pointee)
        ));
    }
    let mut records = BTreeSet::new();
    let signature = canonical(pointee, &mut records)?;
    Ok(CallType { signature, records })
}

/// Read `name`'s prototype type in a preprocessed unit (step 1 and 2).
///
/// Prototype-only: refuses `FunctionNoProtoType`. For rule 40's role-aware
/// narrow zero-parameter no-prototype admission (C11 6.7.6.3p14 & 6.5.2.2p6),
/// use [`read_home`] and [`read_caller`].
pub fn read(
    preprocessed: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    name: &str,
) -> Result<CallType, String> {
    let values = probe_declarations(preprocessed, request, dialect, name)?;
    from_declarations(&values, name)
}

/// Read `name`'s type in a **home** translation unit (card
/// `LINK-STANDING-NO-PROTOTYPE-ZERO-PARAMETERS`).
///
/// Accepts either a `FunctionProtoType` or, under C11 6.7.6.3p14, a
/// `FunctionNoProtoType` when the home unit contains exactly one defining
/// `FunctionDecl` of `name` and that definition has zero `ParmVarDecl`
/// parameters. Any K&R definition with parameters, missing definition, or
/// unsupported type fails closed.
pub fn read_home(
    preprocessed: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    name: &str,
) -> Result<CallType, String> {
    let values = probe_declarations(preprocessed, request, dialect, name)?;
    from_declarations_home(&values, name)
}

/// Read `name`'s type in a **caller** translation unit (card
/// `LINK-STANDING-NO-PROTOTYPE-ZERO-PARAMETERS`).
///
/// Accepts either a `FunctionProtoType` or, under C11 6.5.2.2p6, a
/// `FunctionNoProtoType` when every reference to `name` in the caller's AST
/// is a direct zero-argument call (`name()`) with no address taken and no
/// non-zero-argument calls. Any non-zero-argument call, address-taken use,
/// or indirect use fails closed.
pub fn read_caller(
    preprocessed: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    name: &str,
) -> Result<CallType, String> {
    let values = probe_declarations(preprocessed, request, dialect, name)?;
    let (_, function) = function_node(&values, name)?;
    let mut records = BTreeSet::new();
    match kind(function) {
        "FunctionProtoType" => {
            let signature = canonical(function, &mut records)?;
            Ok(CallType { signature, records })
        }
        "FunctionNoProtoType" => {
            verify_caller_no_proto_zero_args(preprocessed, request, dialect, name)?;
            let signature = no_prototype_signature(function, &mut records)?;
            Ok(CallType { signature, records })
        }
        other => Err(format!(
            "{TYPE_UNAVAILABLE}: `{name}` has no prototype ({other})"
        )),
    }
}

/// Steps 1 and 2 over the filtered dump (prototype-only).
pub(crate) fn from_declarations(values: &[Value], name: &str) -> Result<CallType, String> {
    let mut records = BTreeSet::new();
    let signature = canonical(prototype_node(values, name)?, &mut records)?;
    Ok(CallType { signature, records })
}

/// Steps 1 and 2 for a home unit over the filtered dump.
fn from_declarations_home(values: &[Value], name: &str) -> Result<CallType, String> {
    let (declarations, function) = function_node(values, name)?;
    let mut records = BTreeSet::new();
    match kind(function) {
        "FunctionProtoType" => {
            let signature = canonical(function, &mut records)?;
            Ok(CallType { signature, records })
        }
        "FunctionNoProtoType" => {
            verify_home_no_proto_zero_params(&declarations, name)?;
            let signature = no_prototype_signature(function, &mut records)?;
            Ok(CallType { signature, records })
        }
        other => Err(format!(
            "{TYPE_UNAVAILABLE}: `{name}` has no prototype ({other})"
        )),
    }
}

/// Step 1: validate file-scope declarations of `name` and extract the
/// desugared function type node from the single `__typeof__(name)` probe.
fn function_node<'a>(values: &'a [Value], name: &str) -> Result<(Vec<&'a Value>, &'a Value), String> {
    let probe = format!("{PROBE_PREFIX}{name}");
    let declarations = values
        .iter()
        .filter(|value| kind(value) == "FunctionDecl" && value["name"].as_str() == Some(name))
        .collect::<Vec<_>>();
    if declarations.is_empty() {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: the unit declares no function `{name}`"
        ));
    }
    if declarations
        .iter()
        .any(|declaration| declaration.get("parentDeclContextId").is_some())
    {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: `{name}` has a block-scope declaration"
        ));
    }
    let spelled = declarations
        .iter()
        .map(|declaration| declaration["type"]["qualType"].as_str().unwrap_or(""))
        .collect::<BTreeSet<_>>();
    if spelled.len() != 1 || spelled.contains("") {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: the declarations of `{name}` spell {} types",
            spelled.len()
        ));
    }
    let probes = values
        .iter()
        .filter(|value| kind(value) == "TypedefDecl" && value["name"].as_str() == Some(&probe))
        .collect::<Vec<_>>();
    let [typedef] = probes.as_slice() else {
        return Err(format!("{TYPE_UNAVAILABLE}: no single type probe"));
    };
    let [tree] = children(typedef) else {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: the type probe has no type tree"
        ));
    };
    let function = strip_sugar(tree)?;
    Ok((declarations, function))
}

/// Step 1 (prototype-only): require `FunctionProtoType`.
fn prototype_node<'a>(values: &'a [Value], name: &str) -> Result<&'a Value, String> {
    let (_, function) = function_node(values, name)?;
    if kind(function) != "FunctionProtoType" {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: `{name}` has no prototype ({})",
            kind(function)
        ));
    }
    Ok(function)
}

/// C11 6.7.6.3p14: an empty parameter list in a function definition specifies
/// that the function has no parameters. Require exactly one body-bearing
/// definition of `name` in the home unit and zero `ParmVarDecl` children.
fn verify_home_no_proto_zero_params(declarations: &[&Value], name: &str) -> Result<(), String> {
    let definitions = declarations
        .iter()
        .copied()
        .filter(|decl| children(decl).iter().any(|child| kind(child) == "CompoundStmt"))
        .collect::<Vec<_>>();
    let [definition] = definitions.as_slice() else {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: `{name}` has no prototype and {} home definition(s) (expected 1)",
            definitions.len()
        ));
    };
    let param_count = children(definition)
        .iter()
        .filter(|child| kind(child) == "ParmVarDecl")
        .count();
    if param_count != 0 {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: `{name}` has no prototype and its home definition takes {param_count} parameter(s), not 0"
        ));
    }
    Ok(())
}

/// C11 6.5.2.2p6: every reference to an unprototyped zero-parameter callee in
/// the caller unit must be a direct zero-argument call (`name()`), with no
/// address taken and no non-zero-argument calls.
fn verify_caller_no_proto_zero_args(
    preprocessed: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    name: &str,
) -> Result<(), String> {
    let unit = view(preprocessed, request, dialect);
    let mut violation: Option<String> = None;
    crate::typed_c_ast::translation_unit_ast_read(preprocessed, &unit, |reader| {
        crate::deep_unit_ast::for_each_declaration(reader, |declaration| {
            if violation.is_none() {
                if let Err(err) = check_caller_uses(&declaration, name) {
                    violation = Some(err);
                }
            }
        })
    })
    .map_err(|error| format!("{TYPE_UNAVAILABLE}: {error}"))?;
    if let Some(err) = violation {
        return Err(err);
    }
    Ok(())
}

fn is_function_decl_ref(node: &Value, name: &str) -> bool {
    kind(node) == "DeclRefExpr"
        && node["referencedDecl"]["kind"].as_str() == Some("FunctionDecl")
        && node["referencedDecl"]["name"].as_str() == Some(name)
}

fn is_direct_callee_ref(node: &Value, name: &str) -> bool {
    if kind(node) != "ImplicitCastExpr"
        || node["castKind"].as_str() != Some("FunctionToPointerDecay")
    {
        return false;
    }
    let [first] = children(node) else {
        return false;
    };
    let mut inner = first;
    while kind(inner) == "ParenExpr" {
        let [next] = children(inner) else {
            return false;
        };
        inner = next;
    }
    is_function_decl_ref(inner, name)
}

fn check_caller_uses(node: &Value, name: &str) -> Result<(), String> {
    if kind(node) == "CallExpr" {
        if let Some((callee, args)) = children(node).split_first() {
            if is_direct_callee_ref(callee, name) {
                if !args.is_empty() {
                    return Err(format!(
                        "{TYPE_UNAVAILABLE}: `{name}` has no prototype and is called with {} argument(s)",
                        args.len()
                    ));
                }
                return Ok(());
            }
        }
    }
    if is_function_decl_ref(node, name) {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: `{name}` has no prototype and is used outside a zero-argument direct call (address taken or indirect use)"
        ));
    }
    for child in children(node) {
        check_caller_uses(child, name)?;
    }
    Ok(())
}

/// Render a `FunctionNoProtoType`'s canonical zero-parameter signature.
fn no_prototype_signature(node: &Value, records: &mut BTreeSet<String>) -> Result<String, String> {
    let [result] = children(node) else {
        return Err(format!(
            "{TYPE_UNAVAILABLE}: unprototyped function type does not have a single return type"
        ));
    };
    let result = canonical(result, records)?;
    let attributes = function_attributes(node);
    Ok(format!("{NO_PROTO_ZERO_PARAMS_PREFIX}{result}; {attributes})"))
}

fn function_attributes(node: &Value) -> String {
    let mut attributes = node
        .as_object()
        .map(|object| {
            object
                .iter()
                .filter(|(key, _)| !matches!(key.as_str(), "id" | "kind" | "type" | "inner"))
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    attributes.sort();
    attributes.join(" ")
}

/// Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET: a prototype's canonical
/// parts, as [`CallType::signature`] renders them in one text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Prototype {
    pub(crate) result: String,
    pub(crate) parameters: Vec<String>,
    /// The prototype's own attributes (`variadic`, `cc`, ...).
    pub(crate) attributes: String,
    pub(crate) variadic: bool,
    pub(crate) records: BTreeSet<String>,
}

/// Steps 1 and 2 for many callees of one unit, with one launch: every probe is
/// appended to the unit and the dump is filtered by the probes' prefix.
/// `declarations` holds each callee's `FunctionDecl`s, read from the unit's
/// own typed AST.
pub(crate) fn read_prototypes(
    text: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    declarations: &BTreeMap<String, Vec<Value>>,
) -> Result<BTreeMap<String, Result<Prototype, String>>, String> {
    if declarations.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut source = format!("{text}\n");
    for name in declarations.keys() {
        source.push_str(&format!(
            "typedef __typeof__({name}) {PROBE_PREFIX}{name};\n"
        ));
    }
    let unit = view(&source, request, dialect);
    let mut probes = BTreeMap::<String, Vec<Value>>::new();
    for value in crate::typed_c_ast::filtered_declarations_uncached(&source, &unit, PROBE_PREFIX)
        .map_err(|error| format!("{TYPE_UNAVAILABLE}: {error}"))?
    {
        if let Some(name) = value["name"]
            .as_str()
            .and_then(|name| name.strip_prefix(PROBE_PREFIX))
        {
            probes.entry(name.to_owned()).or_default().push(value);
        }
    }
    Ok(declarations
        .iter()
        .map(|(name, known)| {
            let mut values = known.clone();
            values.extend(probes.remove(name).unwrap_or_default());
            let read = prototype_node(&values, name).and_then(|node| {
                let mut records = BTreeSet::new();
                prototype(node, &mut records).map(|read| Prototype { records, ..read })
            });
            (name.clone(), read)
        })
        .collect())
}

/// Render a `FunctionProtoType`'s parts; records named are collected.
fn prototype(node: &Value, records: &mut BTreeSet<String>) -> Result<Prototype, String> {
    let (result, inner) = children(node)
        .split_first()
        .ok_or_else(|| format!("{TYPE_UNAVAILABLE}: prototype without a result"))?;
    let result = canonical(result, records)?;
    let mut parameters = Vec::with_capacity(inner.len());
    for parameter in inner {
        // C11 6.7.6.3p15: a parameter's own qualifiers are not part of the
        // function type.
        let parameter = strip_sugar(parameter)?;
        let parameter = if kind(parameter) == "QualType" {
            first(parameter)?
        } else {
            parameter
        };
        parameters.push(canonical(parameter, records)?);
    }
    Ok(Prototype {
        result,
        parameters,
        attributes: function_attributes(node),
        variadic: node["variadic"].as_bool().unwrap_or(false),
        records: BTreeSet::new(),
    })
}

/// The first node under `node` that is not sugar.
fn strip_sugar(node: &Value) -> Result<&Value, String> {
    let mut node = node;
    loop {
        node = match kind(node) {
            "ElaboratedType" | "ParenType" | "MacroQualifiedType" => first(node)?,
            "TypedefType" | "DecayedType" | "TypeOfExprType" | "TypeOfType" => last_type(node)?,
            _ => return Ok(node),
        };
    }
}

fn first(node: &Value) -> Result<&Value, String> {
    children(node)
        .first()
        .ok_or_else(|| format!("{TYPE_UNAVAILABLE}: `{}` has no inner type", kind(node)))
}

/// The last child that is a type node (a `typeof` expression's operand is an
/// expression, its type follows it).
fn last_type(node: &Value) -> Result<&Value, String> {
    children(node)
        .iter()
        .rev()
        .find(|child| kind(child).ends_with("Type"))
        .ok_or_else(|| format!("{TYPE_UNAVAILABLE}: `{}` has no inner type", kind(node)))
}

fn tag(node: &Value, keyword: &[&str]) -> Result<String, String> {
    let spelled = node["type"]["qualType"].as_str().unwrap_or("");
    let words = spelled.split_whitespace().collect::<Vec<_>>();
    match words.as_slice() {
        [word, name]
            if keyword.contains(word)
                && !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte == b'_' || byte.is_ascii_alphanumeric()) =>
        {
            Ok(format!("{word} {name}"))
        }
        _ => Err(format!(
            "{TYPE_UNAVAILABLE}: unnamed or unreadable tag type `{spelled}`"
        )),
    }
}

fn qualifiers(node: &Value) -> String {
    let mut words = node["qualifiers"]
        .as_str()
        .unwrap_or("")
        .split_whitespace()
        .map(|word| match word {
            "__restrict" | "__restrict__" => "restrict",
            other => other,
        })
        .collect::<Vec<_>>();
    words.sort_unstable();
    words.dedup();
    words.join(" ")
}

/// Render a type node canonically; records named are collected.
fn canonical(node: &Value, records: &mut BTreeSet<String>) -> Result<String, String> {
    let node = strip_sugar(node)?;
    Ok(match kind(node) {
        "BuiltinType" => {
            let spelled = node["type"]["qualType"].as_str().unwrap_or("");
            if spelled.is_empty() {
                return Err(format!("{TYPE_UNAVAILABLE}: unnamed builtin type"));
            }
            spelled.to_owned()
        }
        "PointerType" => format!("ptr({})", canonical(first(node)?, records)?),
        "QualType" => format!(
            "{}({})",
            qualifiers(node),
            canonical(first(node)?, records)?
        ),
        "RecordType" => {
            let name = tag(node, &["struct", "union"])?;
            records.insert(name.clone());
            name
        }
        "EnumType" => tag(node, &["enum"])?,
        "ConstantArrayType" => {
            let size = node["size"]
                .as_u64()
                .ok_or_else(|| format!("{TYPE_UNAVAILABLE}: array without a constant size"))?;
            format!("array({}, {size})", canonical(first(node)?, records)?)
        }
        "IncompleteArrayType" => format!("array({})", canonical(first(node)?, records)?),
        "FunctionProtoType" => {
            let read = prototype(node, records)?;
            let mut rendered = vec![read.result];
            rendered.extend(read.parameters);
            format!("fn({}; {})", rendered.join(", "), read.attributes)
        }
        other => {
            return Err(format!(
                "{TYPE_UNAVAILABLE}: unsupported Clang type node `{other}`"
            ));
        }
    })
}

/// Clang's canonical record layouts of a preprocessed unit (step 3).
pub fn record_layouts(
    preprocessed: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
) -> Result<Layouts, String> {
    let unit = view(preprocessed, request, dialect);
    let text = crate::typed_c_ast::canonical_record_layout_dump(preprocessed, &unit)
        .map_err(|error| format!("{TYPE_UNAVAILABLE}: {error}"))?;
    Ok(parse_layouts(&text))
}

/// Replace every `(unnamed at …)` / `(anonymous at …)` location, which names
/// a position in this unit's own text, by its kind alone.
fn without_locations(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    loop {
        let found = ["(unnamed at ", "(anonymous at "]
            .iter()
            .filter_map(|marker| rest.find(marker).map(|at| (at, *marker)))
            .min();
        let Some((at, marker)) = found else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..at]);
        out.push_str(&marker[..marker.len() - " at ".len()]);
        out.push(')');
        rest = rest[at..]
            .find(')')
            .map_or("", |close| &rest[at + close + 1..]);
    }
}

/// Leading space count after `|` on a Clang canonical record-layout member
/// line; returns `None` for the `[sizeof=...]` trailer or malformed lines.
fn member_indent(line: &str) -> Option<usize> {
    if line.contains("[sizeof=") {
        return None;
    }
    let (_, after) = line.split_once('|')?;
    Some(after.bytes().take_while(|byte| *byte == b' ').count())
}

/// Returns `true` when a parsed canonical record-layout block contains any
/// member line referencing an `(unnamed` or `(anonymous` record/enum whose
/// fields are not expanded inline immediately beneath it (e.g., a member
/// pointer `struct { ... } *p`, an array `struct { ... } a[N]`, a function
/// pointer mentioning an unnamed record, or an unnamed `enum` member).
///
/// Card **LINK-STANDING-UNNAMED-RECORD-LAYOUT**: stripping the unit-local
/// source location (`without_locations`) from such a line would collapse
/// distinct unnamed definitions in different translation units into identical
/// text. Marking the enclosing record's layout as unprovable (`None`) keeps
/// cross-unit layout agreement fail-closed.
fn has_unexpanded_unnamed_member(block: &[String]) -> bool {
    for index in 1..block.len() {
        let line = &block[index];
        if !(line.contains("(unnamed") || line.contains("(anonymous")) {
            continue;
        }
        let Some(indent) = member_indent(line) else {
            return true;
        };
        let expanded_inline = block
            .get(index + 1)
            .and_then(|next| member_indent(next))
            .is_some_and(|next_indent| next_indent > indent);
        if !expanded_inline {
            return true;
        }
    }
    false
}

pub(crate) fn parse_layouts(text: &str) -> Layouts {
    let mut layouts = Layouts::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim() != "*** Dumping AST Record Layout" {
            continue;
        }
        let mut block = Vec::new();
        for line in lines.by_ref() {
            if line.trim().is_empty() {
                break;
            }
            block.push(without_locations(line.trim_end()));
            if line.contains("[sizeof=") {
                break;
            }
        }
        let Some(name) = block
            .first()
            .and_then(|first| first.split_once('|'))
            .map(|(_, name)| name.trim().to_owned())
        else {
            continue;
        };
        if has_unexpanded_unnamed_member(&block) {
            layouts.insert(name, None);
            continue;
        }
        let text = block.join("\n");
        layouts
            .entry(name)
            .and_modify(|known| {
                if known.as_deref() != Some(text.as_str()) {
                    *known = None;
                }
            })
            .or_insert(Some(text));
    }
    layouts
}

/// Extract every tagged record (`struct T`, `union U`) referenced by members
/// of a Clang canonical record-layout block (card
/// **LINK-STANDING-INDIRECT-RECORD-IDENTITY**).
///
/// Skips the header line (`0 | struct outer`) and the `[sizeof=...]` trailer,
/// and skips Clang's qualified embedded-unnamed syntax (`struct outer::(unnamed)`),
/// whose member fields are already expanded inline on subsequent lines.
pub fn referenced_records_in_layout(layout: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for line in layout.lines().skip(1) {
        if line.contains("[sizeof=") {
            continue;
        }
        let Some((_, rhs)) = line.split_once('|') else {
            continue;
        };
        let bytes = rhs.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if !is_ident_start(bytes[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let token = &rhs[start..i];
            if token != "struct" && token != "union" {
                continue;
            }
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j == i || j >= bytes.len() || !is_ident_start(bytes[j]) {
                continue;
            }
            let name_start = j;
            while j < bytes.len() && is_ident_continue(bytes[j]) {
                j += 1;
            }
            // Skip Clang's qualified unnamed/anonymous record prefix
            // (`struct outer::(unnamed)`): its fields are expanded inline.
            if rhs[j..].starts_with("::") {
                i = j;
                continue;
            }
            let name = &rhs[name_start..j];
            found.insert(format!("{token} {name}"));
            i = j;
        }
    }
    found
}

fn is_ident_start(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphabetic()
}

fn is_ident_continue(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphanumeric()
}

/// Compute the transitive closure of tagged records reachable from `roots`
/// through `layouts`, returning `(all_reachable, indirect_records)` where
/// `indirect_records` are those referenced inside any complete reachable
/// record's canonical layout (card **LINK-STANDING-INDIRECT-RECORD-IDENTITY**).
pub fn transitive_records_with_indirect(
    roots: &BTreeSet<String>,
    layouts: &Layouts,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut reachable = BTreeSet::new();
    let mut indirect = BTreeSet::new();
    let mut queue: VecDeque<String> = roots.iter().cloned().collect();
    while let Some(record) = queue.pop_front() {
        if !reachable.insert(record.clone()) {
            continue;
        }
        if let Some(Some(text)) = layouts.get(&record) {
            for nested in referenced_records_in_layout(text) {
                indirect.insert(nested.clone());
                if !reachable.contains(&nested) {
                    queue.push_back(nested);
                }
            }
        }
    }
    (reachable, indirect)
}

/// Compute the transitive closure of tagged records reachable from `roots`
/// through `layouts` (card **LINK-STANDING-INDIRECT-RECORD-IDENTITY**).
pub fn transitive_records(roots: &BTreeSet<String>, layouts: &Layouts) -> BTreeSet<String> {
    transitive_records_with_indirect(roots, layouts).0
}

/// Rule 40's type condition: both units give a type, the signatures are
/// equal, every direct named record that both units lay out has one layout,
/// and every transitively reachable indirect record (reached through a member
/// pointer or other member reference of a completed record) is complete in
/// both units with identical canonical layout
/// (`QCore.CrossUnitSummary.typeAgrees`,
/// `QCore.LinkStandingIndirectRecordIdentity`).
pub fn agree(
    caller: Result<&CallType, &str>,
    caller_layouts: &dyn Fn(&str) -> Option<Option<String>>,
    home: Result<&CallType, &str>,
    home_layouts: &dyn Fn(&str) -> Option<Option<String>>,
) -> Result<(), String> {
    let caller = caller.map_err(|error| format!("caller: {error}"))?;
    let home = home.map_err(|error| format!("home: {error}"))?;
    if caller.signature != home.signature {
        let caller_no_proto = caller.signature.starts_with(NO_PROTO_ZERO_PARAMS_PREFIX);
        let home_no_proto = home.signature.starts_with(NO_PROTO_ZERO_PARAMS_PREFIX);
        if caller_no_proto != home_no_proto {
            return Err(format!(
                "{TYPE_DIFFERS}: caller `{}` and home `{}` do not both have or omit a prototype (no prototype mismatch)",
                caller.signature, home.signature
            ));
        }
        return Err(format!(
            "{TYPE_DIFFERS}: caller `{}`, home `{}`",
            caller.signature, home.signature
        ));
    }
    let mut expanded = BTreeSet::new();
    let mut direct_checked = BTreeSet::new();
    let mut queue: VecDeque<(String, bool)> = caller
        .records
        .iter()
        .map(|record| (record.clone(), false))
        .collect();
    while let Some((record, is_indirect)) = queue.pop_front() {
        if expanded.contains(&record) {
            continue;
        }
        if !is_indirect && !direct_checked.insert(record.clone()) {
            continue;
        }
        match (caller_layouts(&record), home_layouts(&record)) {
            (Some(Some(left)), Some(Some(right))) => {
                if left != right {
                    return Err(format!(
                        "{TYPE_DIFFERS}: `{record}` has different layouts in the two units"
                    ));
                }
                expanded.insert(record);
                for nested in referenced_records_in_layout(&left) {
                    if !expanded.contains(&nested) {
                        queue.push_back((nested, true));
                    }
                }
            }
            (Some(None), _) | (_, Some(None)) => {
                return Err(format!(
                    "{TYPE_DIFFERS}: `{record}` has an ambiguous or unprovable layout in a unit"
                ));
            }
            (None, _) | (_, None) if is_indirect => {
                return Err(format!(
                    "{TYPE_DIFFERS}: indirect record `{record}` is opaque or incomplete in a unit"
                ));
            }
            (None, _) | (_, None) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_type(source: &str, name: &str) -> Result<CallType, String> {
        let request = LegacyCertificateRequest {
            include_paths: Vec::new(),
            definitions: Vec::new(),
            preprocessor_options: Vec::new(),
            input: crate::legacy_c::CSourceInput::default(),
        };
        read(source, &request, CCompilerDialect::Gnu17, name)
    }

    #[test]
    fn typedefs_desugar_and_parameter_qualifiers_drop() {
        if crate::clang_command().is_err() {
            return;
        }
        let home = unit_type(
            "typedef unsigned long sz; typedef char *sds; struct s { int a; }; typedef struct s s_t;\n\
             int f(s_t *p, sds *q, sz n, const char *fmt, ...);\n\
             int f(s_t *p, sds *q, sz n, const char *fmt, ...) { return 0; }\n",
            "f",
        )
        .unwrap();
        let caller = unit_type(
            "struct s { int a; };\n\
             int f(struct s *p, char **q, const unsigned long n, const char *fmt, ...);\n\
             void g(void) { f(0, 0, 0, 0); }\n",
            "f",
        )
        .unwrap();
        assert_eq!(caller.signature, home.signature, "{caller:?}");
        assert_eq!(
            home.records,
            BTreeSet::from(["struct s".to_owned()]),
            "{home:?}"
        );
        assert!(home.signature.contains("variadic=true"), "{home:?}");
        let narrower = unit_type(
            "int f(struct s *, char **, unsigned int, const char *, ...);\n",
            "f",
        )
        .unwrap();
        assert_ne!(narrower.signature, home.signature);
    }

    #[test]
    fn unprototyped_block_scope_and_disagreeing_declarations_refuse() {
        if crate::clang_command().is_err() {
            return;
        }
        let none = unit_type("int f();\n", "f").unwrap_err();
        assert!(none.contains("no prototype"), "{none}");
        let block = unit_type(
            "int f(int);\nvoid g(void) { extern int f(int); f(1); }\n",
            "f",
        )
        .unwrap_err();
        assert!(block.contains("block-scope"), "{block}");
        let missing = unit_type("int other(int);\n", "f").unwrap_err();
        assert!(missing.starts_with(TYPE_UNAVAILABLE), "{missing}");
    }

    #[test]
    fn layouts_compare_where_both_units_complete_a_record() {
        let one = parse_layouts(
            "\n*** Dumping AST Record Layout\n         0 | struct s\n         0 |   int a\n           | [sizeof=4, align=4]\n\n\
             *** Dumping AST Record Layout\n         0 | union o::(unnamed at <stdin>:3:9)\n         0 |   int x\n           | [sizeof=4, align=4]\n",
        );
        assert_eq!(one.len(), 2);
        assert!(one.contains_key("union o::(unnamed)"), "{one:?}");
        let other = parse_layouts(
            "*** Dumping AST Record Layout\n         0 | struct s\n         0 |   long a\n           | [sizeof=8, align=8]\n",
        );
        let call = CallType {
            signature: "fn(void, ptr(struct s); )".into(),
            records: BTreeSet::from(["struct s".into()]),
        };
        let get = |layouts: &Layouts| {
            let layouts = layouts.clone();
            move |name: &str| layouts.get(name).cloned()
        };
        let empty = Layouts::new();
        assert!(agree(Ok(&call), &get(&one), Ok(&call), &get(&one)).is_ok());
        assert!(agree(Ok(&call), &get(&one), Ok(&call), &get(&empty)).is_ok());
        let differs = agree(Ok(&call), &get(&one), Ok(&call), &get(&other)).unwrap_err();
        assert!(differs.starts_with(TYPE_DIFFERS), "{differs}");
        let missing = agree(Err(TYPE_UNAVAILABLE), &get(&one), Ok(&call), &get(&one)).unwrap_err();
        assert!(missing.contains(TYPE_UNAVAILABLE), "{missing}");
    }
}
