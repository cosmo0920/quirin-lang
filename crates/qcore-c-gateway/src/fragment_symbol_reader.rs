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

//! Card **FRAGMENT-SYMBOL-TABLE**: read a translation unit's symbols from
//! Clang's typed AST into [`crate::fragment_symbols`] tables.
//!
//! The AST of the analysed text is streamed one file-scope declaration at a
//! time. A node this reader does not know, a construct Clang's JSON does not
//! describe (`offsetof`, inline assembly, a variable array bound) and an
//! access whose place has no name are open marks; nothing is dropped without
//! one. Everything here is raw transport: it decides no verdict.
//!
//! Boundary (rule 28): the lists describe the text Clang read, that is one
//! preprocessing configuration of the unit. Whether a tentative definition is
//! a common symbol, and what `-fvisibility` hides, is not in the AST.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use crate::fragment_symbols::{
    Access, Binding, DefinedSymbol, DefinitionForm, FieldPlace, OpenCause, OpenMark, Operand,
    Symbol, SymbolTable, UndefinedSymbol, UnitSymbols, UseSite, Waits, number,
};
use crate::legacy_c::{C11TranslationUnit, OriginFile, SourceLineMap};
use crate::typed_c_ast::{children, kind};

const READER_STACK: usize = 256 << 20;

/// One unit's symbols, before obligations are attributed.
pub(crate) struct UnitReading {
    pub functions: BTreeMap<String, FunctionReading>,
    file_scope: SymbolTable,
    file_scope_names: BTreeSet<String>,
    definitions: Vec<DefinedSymbol>,
    open: Vec<OpenMark>,
}

pub(crate) struct FunctionReading {
    pub table: SymbolTable,
    /// Automatic objects and parameters, whose names a diagnostic may spell.
    pub locals: BTreeSet<String>,
}

impl UnitReading {
    /// The unit's own symbols once `extracted` names the fragments: the
    /// definitions and unextracted bodies those reach.
    pub(crate) fn into_unit_symbols(mut self, extracted: &BTreeSet<String>) -> UnitSymbols {
        let mut reached: BTreeSet<String> = self.file_scope_names.clone();
        let mut queue: Vec<String> = extracted.iter().cloned().collect();
        for definition in &self.definitions {
            if !matches!(definition.binding, Binding::Internal | Binding::InlineOnly)
                && let Some(name) = definition.symbol.linker_name()
            {
                queue.push(name.to_owned());
            }
        }
        queue.extend(reached.iter().cloned());
        reached.extend(queue.iter().cloned());
        while let Some(name) = queue.pop() {
            let Some(reading) = self.functions.get(&name) else {
                continue;
            };
            for (symbol, _) in reading.table.sites() {
                if let Some(used) = symbol.linker_name()
                    && reached.insert(used.to_owned())
                {
                    queue.push(used.to_owned());
                }
            }
        }
        let total = self.definitions.len();
        self.definitions.retain(|definition| {
            definition
                .symbol
                .linker_name()
                .is_some_and(|name| reached.contains(name))
        });
        let unextracted = self
            .functions
            .into_iter()
            .filter(|(name, _)| reached.contains(name) && !extracted.contains(name))
            .map(|(name, reading)| (name, reading.table))
            .collect();
        UnitSymbols {
            unreached: number(total - self.definitions.len()),
            defined: self.definitions,
            file_scope: self.file_scope,
            unextracted,
            open: self.open,
        }
    }
}

/// Read `unit.source`'s symbols. `locations` gives the coordinates of the
/// unit's own file where the text was preprocessed; without it the text is
/// the file itself.
pub(crate) fn read_unit(
    unit: &C11TranslationUnit<'_>,
    locations: Option<&SourceLineMap>,
) -> Result<UnitReading, String> {
    let read = || {
        crate::typed_c_ast::translation_unit_ast_read(unit.source, unit, |input| {
            let mut reader = Reader::new(unit);
            let mut json = serde_json::Deserializer::from_reader(std::io::BufReader::new(
                crate::deep_unit_ast::DepthGuard::new(input),
            ));
            json.disable_recursion_limit();
            UnitSeed(&mut reader).deserialize(&mut json)?;
            json.end()?;
            Ok(reader)
        })
        .map(|reader| reader.finish(locations))
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(READER_STACK)
            .spawn_scoped(scope, read)
            .map_err(|error| format!("cannot start the symbol reader: {error}"))?
            .join()
            .map_err(|_| "symbol reader panicked".to_owned())?
    })
}

struct UnitSeed<'r, 'u>(&'r mut Reader<'u>);

impl<'de> DeserializeSeed<'de> for UnitSeed<'_, '_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for UnitSeed<'_, '_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a Clang translation-unit AST")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            if key == "inner" {
                map.next_value_seed(DeclarationsSeed(&mut *self.0))?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

struct DeclarationsSeed<'r, 'u>(&'r mut Reader<'u>);

impl<'de> DeserializeSeed<'de> for DeclarationsSeed<'_, '_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for DeclarationsSeed<'_, '_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Clang's file-scope declarations")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(declaration) = seq.next_element::<Value>()? {
            self.0.file_declaration(&declaration);
        }
        Ok(())
    }
}

/// A symbol as the AST identifies it; names are resolved once the unit ends.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RawSymbol {
    Function(String),
    Object(String),
    LocalStatic(String),
    Field(String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct RawSite {
    symbol: RawSymbol,
    /// Byte offset in the analysed text; `None` when Clang names no such one.
    offset: Option<usize>,
    access: Access,
    operand: Operand,
}

/// What one function body, or the file scope, uses.
#[derive(Default)]
struct Body {
    sites: BTreeSet<RawSite>,
    open: BTreeMap<(OpenCause, String), (Option<usize>, u32)>,
    locals: BTreeSet<String>,
    /// Block-scope statics by name, and those that hold function pointers.
    statics: BTreeMap<String, Option<usize>>,
    static_slots: BTreeSet<String>,
}

impl Body {
    fn mark(&mut self, cause: OpenCause, detail: &str, at: Option<usize>) {
        let site = self
            .open
            .entry((cause, detail.to_owned()))
            .or_insert((at, 0));
        site.1 += 1;
    }
}

/// Every declaration of one file-scope name.
#[derive(Default)]
struct Declared {
    function: bool,
    slot: bool,
    internal: bool,
    weak: bool,
    common: bool,
    alias: bool,
    gnu_inline: bool,
    inline: bool,
    /// Some declaration makes an inline definition external (C11 6.7.4p7).
    exported_inline: bool,
    link_name: Option<String>,
    definition: Option<(DefinitionForm, Option<usize>)>,
}

struct Field {
    name: String,
    record: String,
    bit_field: bool,
    slot: bool,
}

/// A member of a record in declaration order, unnamed bit-fields left out.
struct Member {
    field: String,
    anonymous: bool,
}

#[derive(Default)]
struct Record {
    name: Option<String>,
    union: bool,
    /// The record an anonymous member belongs to.
    owner: Option<String>,
    members: Vec<Member>,
}

#[derive(Clone, Copy)]
enum Object {
    Automatic,
    Static,
    External,
}

/// How the parent expression uses the node.
#[derive(Clone, Copy)]
struct Context {
    access: Access,
    operand: Operand,
    /// Inside an unevaluated operand: nothing is accessed.
    unevaluated: bool,
}

impl Context {
    fn read(self, operand: Operand) -> Self {
        self.with(Access::Read, operand)
    }
    fn with(self, access: Access, operand: Operand) -> Self {
        Self {
            access,
            operand,
            unevaluated: self.unevaluated,
        }
    }
}

const STATEMENT: Context = Context {
    access: Access::Read,
    operand: Operand::Other,
    unevaluated: false,
};

struct Reader<'u> {
    source: &'u str,
    gnu_inline_dialect: bool,
    declared: BTreeMap<String, Declared>,
    file_objects: HashMap<String, String>,
    fields: HashMap<String, Field>,
    records: HashMap<String, Record>,
    /// Type spelling to record id, and typedef name to its type's spelling.
    record_types: HashMap<String, String>,
    typedefs: HashMap<String, String>,
    /// The same two for the function being read; they shadow the file's.
    local_record_types: HashMap<String, String>,
    local_typedefs: HashMap<String, String>,
    objects: HashMap<String, (Object, String)>,
    /// The newest record defined without a tag, until a declaration names it.
    last_unnamed: Option<String>,
    functions: BTreeMap<String, Body>,
    file_scope: Body,
    unit: Body,
    /// The body being read, and the function that owns it.
    body: Body,
    function: Option<String>,
}

impl<'u> Reader<'u> {
    fn new(unit: &C11TranslationUnit<'u>) -> Self {
        let dialect = format!("{:?}", unit.dialect);
        let mut reader = Self {
            source: unit.source,
            gnu_inline_dialect: dialect.contains("89") || dialect.contains("90"),
            declared: BTreeMap::new(),
            file_objects: HashMap::new(),
            fields: HashMap::new(),
            records: HashMap::new(),
            record_types: HashMap::new(),
            typedefs: HashMap::new(),
            local_record_types: HashMap::new(),
            local_typedefs: HashMap::new(),
            objects: HashMap::new(),
            last_unnamed: None,
            functions: BTreeMap::new(),
            file_scope: Body::default(),
            unit: Body::default(),
            body: Body::default(),
            function: None,
        };
        if let Some(offset) = directive(unit.source) {
            let detail = "the analysed text holds a preprocessor directive";
            reader
                .unit
                .mark(OpenCause::Preprocessor, detail, Some(offset));
        }
        reader
    }

    fn file_declaration(&mut self, node: &Value) {
        match kind(node) {
            "FunctionDecl" => self.function_declaration(node),
            "VarDecl" => self.file_object(node),
            "RecordDecl" => self.record_declaration(node),
            "TypedefDecl" => self.typedef(node),
            "FileScopeAsmDecl" => {
                self.unit.mark(
                    OpenCause::InlineAssembly,
                    "file-scope assembly",
                    begin(node),
                );
            }
            "EnumDecl"
            | "EmptyDecl"
            | "StaticAssertDecl"
            | "PragmaCommentDecl"
            | "PragmaDetectMismatchDecl" => {}
            other => self
                .unit
                .mark(OpenCause::UnsupportedNode, other, begin(node)),
        }
    }

    /// Record what a declaration of `name` says, at file or block scope.
    fn declare(&mut self, node: &Value, function: bool) -> &mut Declared {
        let name = text(node, "name").to_owned();
        let slot = !function && self.is_slot(&type_of(node));
        let storage = text(node, "storageClass");
        let declared = self.declared.entry(name.clone()).or_default();
        declared.function = function;
        declared.slot |= slot;
        declared.internal |= storage == "static";
        declared.inline |= node["inline"] == true;
        declared.exported_inline |= node["inline"] != true || storage == "extern";
        if let Some(link) = node["mangledName"].as_str()
            && link != name
        {
            declared.link_name = Some(link.to_owned());
        }
        for attribute in children(node) {
            match kind(attribute) {
                "WeakAttr" => declared.weak = true,
                "CommonAttr" => declared.common = true,
                "GNUInlineAttr" => declared.gnu_inline = true,
                "AliasAttr" => {
                    declared.alias = true;
                    declared.definition = Some((DefinitionForm::Alias, position(&node["loc"])));
                }
                "IFuncAttr" | "WeakRefAttr" | "CPUDispatchAttr" | "CPUSpecificAttr"
                | "TargetClonesAttr" => {}
                _ => continue,
            }
            if !matches!(kind(attribute), "WeakAttr" | "CommonAttr" | "GNUInlineAttr") {
                let detail = format!("{} on {name}", kind(attribute));
                self.unit.mark(OpenCause::Attribute, &detail, begin(node));
            }
        }
        declared
    }

    fn function_declaration(&mut self, node: &Value) {
        let name = text(node, "name").to_owned();
        let at = position(&node["loc"]);
        let body = children(node).iter().find(|n| kind(n) == "CompoundStmt");
        let declared = self.declare(node, true);
        let Some(body) = body else { return };
        declared.definition = Some((DefinitionForm::FunctionBody, at));
        self.body = Body::default();
        self.function = Some(name.clone());
        self.objects.clear();
        self.local_record_types.clear();
        self.local_typedefs.clear();
        for parameter in children(node).iter().filter(|n| kind(n) == "ParmVarDecl") {
            self.body.locals.insert(text(parameter, "name").to_owned());
            self.array_bound(&type_of(parameter), begin(parameter));
            // `int v[n]` has the adjusted type `int *`: read its spelling.
            let spelled = self.source_text(parameter).unwrap_or_default().to_owned();
            self.array_bound(&spelled, begin(parameter));
        }
        self.visit(body, STATEMENT);
        self.function = None;
        self.local_record_types.clear();
        self.local_typedefs.clear();
        let read = std::mem::take(&mut self.body);
        self.functions.insert(name, read);
    }

    fn file_object(&mut self, node: &Value) {
        let name = text(node, "name").to_owned();
        let at = position(&node["loc"]);
        self.file_objects
            .insert(text(node, "id").to_owned(), name.clone());
        self.name_record_of(node);
        let external = text(node, "storageClass") == "extern";
        let initialised = node.get("init").is_some();
        let declared = self.declare(node, false);
        if initialised {
            declared.definition = Some((DefinitionForm::Object, at));
        } else if !external && declared.definition.is_none() {
            declared.definition = Some((DefinitionForm::Tentative, at));
        }
        if initialised {
            self.body = std::mem::take(&mut self.file_scope);
            self.initializer(node);
            self.file_scope = std::mem::take(&mut self.body);
        }
    }

    // --- types -----------------------------------------------------------

    fn typedef(&mut self, node: &Value) {
        let name = text(node, "name").to_owned();
        let spelled = node["type"]["qualType"].as_str().unwrap_or("").to_owned();
        let mut owned = None;
        owned_record(node, &mut owned);
        if let Some(id) = owned
            && let Some(record) = self.records.get_mut(&id)
        {
            if record.name.is_none() {
                let pointer = spelled.trim_end().ends_with('*');
                record.name = Some(if pointer {
                    format!("(pointee of {name})")
                } else {
                    name.clone()
                });
            }
            if self.function.is_some() {
                self.local_record_types.insert(name.clone(), id);
            } else {
                self.record_types.insert(name.clone(), id);
            }
        }
        if self.function.is_some() {
            self.local_typedefs.insert(name, spelled);
        } else {
            self.typedefs.insert(name, spelled);
        }
    }

    /// Index a record definition and the records nested in it.
    fn record(&mut self, node: &Value, owner: Option<&str>) -> Option<String> {
        if node["completeDefinition"] != true {
            return None;
        }
        let id = text(node, "id").to_owned();
        let tag = text(node, "tagUsed");
        let name = text(node, "name");
        let scope = self
            .function
            .as_ref()
            .map_or_else(String::new, |function| format!("{function}::"));
        let spelled = format!("{tag} {name}");
        let mut record = Record {
            name: (!name.is_empty()).then(|| format!("{scope}{spelled}")),
            union: tag == "union",
            ..Record::default()
        };
        if !name.is_empty() {
            self.record_type(spelled, &id);
        }
        let described = record
            .name
            .clone()
            .or_else(|| owner.map(str::to_owned))
            .unwrap_or_else(|| "unnamed record".to_owned());
        let mut nested = None;
        for member in children(node) {
            match kind(member) {
                "RecordDecl" => nested = self.record(member, Some(&described)).or(nested),
                "FieldDecl" => {
                    let field = text(member, "id").to_owned();
                    let field_name = text(member, "name").to_owned();
                    let ty = type_of(member);
                    let anonymous = field_name.is_empty() && member["isImplicit"] == true;
                    if field_name.is_empty() && !anonymous {
                        continue; // an unnamed bit-field: no place, no initialiser
                    }
                    if unnamed(&ty)
                        && let Some(inner) = nested.clone()
                        && let Some(inner_record) = self.records.get_mut(&inner)
                    {
                        if anonymous {
                            inner_record.owner = Some(id.clone());
                        } else if inner_record.name.is_none() {
                            inner_record.name = Some(format!("(type of {described}.{field_name})"));
                        }
                        self.record_type(base_spelling(&ty).to_owned(), &inner);
                    }
                    let slot = self.is_slot(&ty);
                    self.fields.insert(
                        field.clone(),
                        Field {
                            name: field_name,
                            record: id.clone(),
                            bit_field: member["isBitfield"] == true,
                            slot,
                        },
                    );
                    record.members.push(Member { field, anonymous });
                }
                _ => {}
            }
        }
        self.records.insert(id.clone(), record);
        Some(id)
    }

    fn record_type(&mut self, spelled: String, id: &str) {
        let types = if self.function.is_some() {
            &mut self.local_record_types
        } else {
            &mut self.record_types
        };
        types.insert(spelled, id.to_owned());
    }

    fn record_declaration(&mut self, node: &Value) {
        if let Some(id) = self.record(node, None)
            && self.records[&id].name.is_none()
        {
            self.last_unnamed = Some(id);
        }
    }

    /// `struct { ... } x;` has no name but the object it declares.
    fn name_record_of(&mut self, node: &Value) {
        let ty = type_of(node);
        let base = base_spelling(&ty);
        if !unnamed(&ty) || self.record_id(base).is_some() {
            return;
        }
        let Some(id) = self.last_unnamed.take() else {
            return;
        };
        let owner = self
            .function
            .as_ref()
            .map_or_else(String::new, |function| format!("{function}::"));
        if let Some(record) = self.records.get_mut(&id) {
            let name = text(node, "name");
            record
                .name
                .get_or_insert_with(|| format!("(type of {owner}{name})"));
        }
        self.record_type(base.to_owned(), &id);
    }

    fn alias<'s>(&'s self, name: &str) -> Option<&'s str> {
        self.local_typedefs
            .get(name)
            .or_else(|| self.typedefs.get(name))
            .map(String::as_str)
    }

    /// `ty` without top-level qualifiers and typedef names.
    fn resolved<'s>(&'s self, ty: &'s str) -> &'s str {
        let mut ty = strip_qualifiers(ty);
        for _ in 0..64 {
            match self.alias(ty) {
                Some(next) if next != ty => ty = strip_qualifiers(next),
                _ => break,
            }
        }
        ty
    }

    /// The record a type spelling names, through typedefs.
    fn record_id(&self, ty: &str) -> Option<String> {
        let ty = strip_qualifiers(ty);
        let known = |ty: &str| {
            self.local_record_types
                .get(ty)
                .or_else(|| self.record_types.get(ty))
                .cloned()
        };
        known(ty).or_else(|| known(self.resolved(ty)))
    }

    /// An object of record type, whether or not its record was read.
    fn is_record(&self, ty: &str) -> bool {
        let ty = strip_qualifiers(ty);
        if ty.ends_with(['*', ']', ')']) && !unnamed(ty) {
            return false;
        }
        let resolved = self.resolved(ty);
        (resolved.starts_with("struct ") || resolved.starts_with("union "))
            && !resolved.ends_with(['*', ']'])
            || self.record_id(ty).is_some()
    }

    fn pointee<'s>(&'s self, ty: &'s str) -> Option<&'s str> {
        self.resolved(ty).strip_suffix('*').map(str::trim_end)
    }

    /// A pointer to a record or to a function: what a cast can disguise.
    fn is_typed_pointer(&self, ty: &str) -> bool {
        self.is_slot(ty) || self.pointee(ty).is_some_and(|inner| self.is_record(inner))
    }

    /// A function pointer, or an array of them.
    fn is_slot(&self, ty: &str) -> bool {
        let ty = self.resolved(ty);
        if function_pointer_spelling(ty) {
            return true;
        }
        let element = self.resolved(ty.split('[').next().unwrap_or(ty));
        function_pointer_spelling(element)
            || self
                .pointee(element)
                .is_some_and(|inner| is_function_type(self.resolved(inner)))
    }

    // --- bodies ----------------------------------------------------------

    fn mark(&mut self, context: Context, cause: OpenCause, detail: &str, at: Option<usize>) {
        if !context.unevaluated {
            self.body.mark(cause, detail, at);
        }
    }

    fn site(&mut self, symbol: RawSymbol, offset: Option<usize>, context: Context) {
        self.body.sites.insert(RawSite {
            symbol,
            offset,
            access: context.access,
            operand: context.operand,
        });
    }

    /// Clang's JSON names an array's type but does not dump its bound.
    fn array_bound(&mut self, ty: &str, at: Option<usize>) {
        if variable_bound(ty) {
            self.body.mark(OpenCause::VariableArrayBound, ty, at);
        }
    }

    fn visit_children(&mut self, node: &Value, context: Context) {
        for child in children(node) {
            self.visit(child, context);
        }
    }

    fn visit(&mut self, node: &Value, context: Context) {
        if let Some(begin) = node["range"].get("begin")
            && begin.get("expansionLoc").is_some()
        {
            let detail = "a macro expansion in the analysed text";
            self.mark(context, OpenCause::Preprocessor, detail, position(begin));
        }
        let plain = context.read(Operand::Other);
        match kind(node) {
            "DeclRefExpr" => self.reference(node, context),
            "MemberExpr" => self.member(node, context),
            "ArraySubscriptExpr" => self.subscript(node, context),
            "UnaryOperator" => self.unary(node, context),
            "BinaryOperator" => self.binary(node, context),
            "CompoundAssignOperator" => {
                let target = context.with(Access::ReadWrite, Operand::AssignTarget);
                self.pair(node, target, context.read(Operand::AssignedValue));
            }
            "CallExpr" => {
                for (index, child) in children(node).iter().enumerate() {
                    if index == 0 {
                        self.callee(child, context);
                    } else {
                        self.visit(child, context.read(Operand::Argument(number(index - 1))));
                    }
                }
            }
            "ImplicitCastExpr" | "CStyleCastExpr" => self.cast(node, context),
            "ParenExpr" | "ConstantExpr" => self.visit_children(node, context),
            "ConditionalOperator" => {
                for (index, child) in children(node).iter().enumerate() {
                    let operand = if index == 0 {
                        Operand::Condition
                    } else {
                        context.operand
                    };
                    self.visit(child, context.read(operand));
                }
            }
            "BinaryConditionalOperator" => self.visit_children(node, context.read(context.operand)),
            "InitListExpr" => self.initializer_list(node, context),
            "CompoundLiteralExpr" => {
                self.array_bound(&type_of(node), begin(node));
                self.visit_children(node, context.read(Operand::Initializer));
            }
            "ReturnStmt" => self.visit_children(node, plain.read(Operand::ReturnValue)),
            "IfStmt" | "WhileStmt" | "SwitchStmt" => self.conditional(node, 0),
            "DoStmt" => self.conditional(node, 1),
            "ForStmt" => self.conditional(node, 2),
            "DeclStmt" => {
                for declaration in children(node) {
                    self.block_declaration(declaration);
                }
            }
            "UnaryExprOrTypeTraitExpr" => {
                let operand = node["argType"]["qualType"].as_str().map_or_else(
                    || children(node).first().map(type_of).unwrap_or_default(),
                    str::to_owned,
                );
                let unevaluated = context.unevaluated || !variable_bound(&operand);
                self.visit_children(
                    node,
                    Context {
                        unevaluated,
                        ..plain
                    },
                );
            }
            "GenericSelectionExpr" => self.generic_selection(node, context),
            "OffsetOfExpr" => {
                let spelled = self.spelling(node);
                self.mark(context, OpenCause::OffsetOf, &spelled, begin(node));
                self.visit_children(node, plain);
            }
            "GCCAsmStmt" | "MSAsmStmt" => {
                let detail = "an assembly statement";
                self.mark(context, OpenCause::InlineAssembly, detail, begin(node));
                self.visit_children(node, plain);
            }
            "VAArgExpr" => {
                self.array_bound(&type_of(node), begin(node));
                self.visit_children(node, plain);
            }
            "CompoundStmt" | "LabelStmt" | "CaseStmt" | "DefaultStmt" | "AttributedStmt"
            | "StmtExpr" | "IndirectGotoStmt" | "AtomicExpr" | "ChooseExpr" | "OpaqueValueExpr"
            | "PredefinedExpr" => self.visit_children(node, plain),
            "NullStmt"
            | "BreakStmt"
            | "ContinueStmt"
            | "GotoStmt"
            | "AddrLabelExpr"
            | "IntegerLiteral"
            | "CharacterLiteral"
            | "FloatingLiteral"
            | "ImaginaryLiteral"
            | "StringLiteral"
            | "ImplicitValueInitExpr"
            | "TypeTraitExpr"
            | "SourceLocExpr"
            | "CXXBoolLiteralExpr"
            | "CXXNullPtrLiteralExpr"
            | "FullComment" => {}
            // Clang prints an absent optional child as an empty object.
            "" if node.as_object().is_some_and(serde_json::Map::is_empty) => {}
            other if other.ends_with("Type") => {}
            other if other.ends_with("Attr") => self.attribute(node, context),
            other => {
                self.mark(context, OpenCause::UnsupportedNode, other, begin(node));
                self.visit_children(node, plain);
            }
        }
    }

    /// A statement whose child at `condition` is its controlling expression.
    fn conditional(&mut self, node: &Value, condition: usize) {
        for (index, child) in children(node).iter().enumerate() {
            let operand = if index == condition {
                Operand::Condition
            } else {
                Operand::Other
            };
            self.visit(child, STATEMENT.read(operand));
        }
    }

    fn pair(&mut self, node: &Value, left: Context, right: Context) {
        for (index, child) in children(node).iter().enumerate() {
            self.visit(child, if index == 0 { left } else { right });
        }
    }

    fn reference(&mut self, node: &Value, context: Context) {
        if unevaluated(node) {
            return;
        }
        let at = begin(node);
        let target = &node["referencedDecl"];
        let name = text(target, "name");
        match kind(target) {
            "FunctionDecl" => {
                let context = if context.access == Access::Call {
                    context
                } else {
                    context.with(Access::Address, context.operand)
                };
                self.site(RawSymbol::Function(name.to_owned()), at, context);
            }
            "VarDecl" => {
                let id = text(target, "id");
                let symbol = match self.objects.get(id) {
                    Some((Object::Automatic, _)) => return,
                    Some((Object::Static, name)) => RawSymbol::LocalStatic(name.clone()),
                    Some((Object::External, name)) => RawSymbol::Object(name.clone()),
                    None => match self.file_objects.get(id) {
                        Some(name) => RawSymbol::Object(name.clone()),
                        None => {
                            let detail = format!("object {name} without a read declaration");
                            self.mark(context, OpenCause::UnsupportedNode, &detail, at);
                            return;
                        }
                    },
                };
                self.site(symbol, at, context);
            }
            "ParmVarDecl" | "EnumConstantDecl" => {}
            other => {
                let detail = format!("reference to {other} {name}");
                self.mark(context, OpenCause::UnsupportedNode, &detail, at);
            }
        }
    }

    fn member(&mut self, node: &Value, context: Context) {
        if unevaluated(node) {
            return;
        }
        let id = text(node, "referencedMemberDecl").to_owned();
        let name = text(node, "name");
        let at = position(&node["range"]["end"]).or_else(|| begin(node));
        if !self.fields.contains_key(&id) {
            let detail = format!("member {name} of a record that was not read");
            self.mark(context, OpenCause::UnsupportedNode, &detail, at);
        } else if !name.is_empty() {
            if self.in_union(node) {
                self.mark(context, OpenCause::Union, name, at);
            }
            self.site(RawSymbol::Field(id), at, context);
        }
        let base = context.with(
            match context.access {
                Access::Call => Access::Read,
                access => access,
            },
            Operand::MemberBase,
        );
        for child in children(node) {
            self.visit(
                child,
                if node["isArrow"] == true {
                    context.read(Operand::MemberBase)
                } else {
                    base
                },
            );
        }
    }

    /// Whether a member access lies in a union, by its own record or by any
    /// base it reaches without following a pointer.
    fn in_union(&self, node: &Value) -> bool {
        let mut node = node;
        loop {
            match kind(node) {
                "MemberExpr" => {
                    let field = self.fields.get(text(node, "referencedMemberDecl"));
                    if field.is_none_or(|field| self.union_record(&field.record)) {
                        return true;
                    }
                    if node["isArrow"] == true {
                        return false;
                    }
                }
                "ParenExpr" | "ArraySubscriptExpr" => {}
                "ImplicitCastExpr" if text(node, "castKind") == "ArrayToPointerDecay" => {}
                _ => return false,
            }
            let Some(base) = children(node).first() else {
                return false;
            };
            node = base;
        }
    }

    fn union_record(&self, id: &str) -> bool {
        let mut id = Some(id);
        while let Some(record) = id.and_then(|id| self.records.get(id)) {
            if record.union {
                return true;
            }
            id = record.owner.as_deref();
        }
        false
    }

    fn subscript(&mut self, node: &Value, context: Context) {
        let operands = children(node);
        let pointer = operands
            .iter()
            .position(|child| self.pointee(&type_of(child)).is_some())
            .unwrap_or(0);
        for (index, child) in operands.iter().enumerate() {
            if index != pointer {
                self.visit(child, context.read(Operand::Other));
            } else {
                self.pointed(node, child, Operand::Element, context);
            }
        }
    }

    /// The object `pointer` leads to is accessed as `context` says; `node` is
    /// the access. An array's own elements stay in the array's place.
    fn pointed(&mut self, node: &Value, pointer: &Value, operand: Operand, context: Context) {
        let inner = without_parentheses(pointer);
        if text(inner, "castKind") == "ArrayToPointerDecay" {
            let access = match context.access {
                Access::Call => Access::Read,
                access => access,
            };
            self.visit_children(inner, context.with(access, Operand::Element));
            return;
        }
        // `(*p).f` and `p[i].f` are the named place `T.f`.
        let member = context.operand == Operand::MemberBase;
        let ty = type_of(node);
        if !member && context.access != Access::Address && !self.is_record(&ty) {
            self.mark(context, OpenCause::UnnamedPlace, &ty, begin(node));
        }
        self.visit(
            pointer,
            context.read(if member { Operand::MemberBase } else { operand }),
        );
    }

    fn unary(&mut self, node: &Value, context: Context) {
        let context = match text(node, "opcode") {
            "*" if is_function_type(self.resolved(&type_of(node))) => context,
            "*" => {
                for child in children(node) {
                    self.pointed(node, child, Operand::Dereference, context);
                }
                return;
            }
            "&" => context.with(Access::Address, context.operand),
            "++" | "--" => context.with(Access::ReadWrite, Operand::AssignTarget),
            "__extension__" | "__real" | "__imag" => context,
            "!" => context.read(Operand::Condition),
            _ => context.read(Operand::Other),
        };
        self.visit_children(node, context);
    }

    fn binary(&mut self, node: &Value, context: Context) {
        let plain = context.read(Operand::Other);
        let (left, right) = match text(node, "opcode") {
            "=" => {
                let ty = type_of(node);
                if self.is_record(&ty) {
                    self.mark(context, OpenCause::WholeRecord, &ty, begin(node));
                }
                (
                    context.with(Access::Write, Operand::AssignTarget),
                    context.read(Operand::AssignedValue),
                )
            }
            "," => (plain, context.read(context.operand)),
            "&&" | "||" => (
                context.read(Operand::Condition),
                context.read(Operand::Condition),
            ),
            _ => (plain, plain),
        };
        self.pair(node, left, right);
    }

    fn callee(&mut self, node: &Value, context: Context) {
        let call = context.with(Access::Call, Operand::Callee);
        let mut target = without_parentheses(node);
        loop {
            let transparent = match kind(target) {
                "ImplicitCastExpr" => matches!(
                    text(target, "castKind"),
                    "FunctionToPointerDecay" | "LValueToRValue" | "BuiltinFnToFnPtr" | "NoOp"
                ),
                // `*f`, `&f` and `*p` name the function `f` or `p` holds;
                // `**pp` and `*(p + 1)` do not.
                "UnaryOperator" => match text(target, "opcode") {
                    "*" => is_function_type(self.resolved(&type_of(target))),
                    "&" | "__extension__" => true,
                    _ => false,
                },
                _ => false,
            };
            match children(target).first() {
                Some(inner) if transparent => target = without_parentheses(inner),
                _ => break,
            }
        }
        let referenced = &target["referencedDecl"];
        match kind(target) {
            "DeclRefExpr" if kind(referenced) == "FunctionDecl" => self.reference(target, call),
            "DeclRefExpr" => {
                let id = text(referenced, "id");
                let external = match self.objects.get(id) {
                    Some((Object::Automatic, _)) => None,
                    Some((Object::Static, name)) => {
                        self.body.static_slots.insert(name.clone());
                        None
                    }
                    Some((Object::External, name)) => Some(name),
                    None => self.file_objects.get(id),
                };
                if let Some(declared) = external.and_then(|name| self.declared.get_mut(name)) {
                    declared.slot = true;
                }
                if matches!(self.objects.get(id), Some((Object::Automatic, _)))
                    || kind(referenced) != "VarDecl"
                {
                    let detail = format!("through {}", text(referenced, "name"));
                    self.mark(context, OpenCause::ComputedCall, &detail, begin(target));
                }
                self.reference(target, call);
            }
            "MemberExpr" => {
                if let Some(field) = self.fields.get_mut(text(target, "referencedMemberDecl")) {
                    field.slot = true;
                }
                self.member(target, call);
            }
            other => {
                let detail = format!("through {other}");
                self.mark(context, OpenCause::ComputedCall, &detail, begin(target));
                self.visit(node, context.read(Operand::Callee));
            }
        }
    }

    fn cast(&mut self, node: &Value, context: Context) {
        let to = type_of(node);
        self.array_bound(&to, begin(node));
        let from = children(node)
            .iter()
            .map(type_of)
            .find(|ty| !ty.is_empty())
            .unwrap_or_default();
        match text(node, "castKind") {
            "LValueToRValue" => {
                if self.is_record(&to) {
                    self.mark(context, OpenCause::WholeRecord, &to, begin(node));
                }
                self.visit_children(node, context.read(context.operand));
                return;
            }
            "ArrayToPointerDecay" => {
                let context = context.with(Access::Address, context.operand);
                self.visit_children(node, context);
                return;
            }
            "FunctionToPointerDecay"
            | "BuiltinFnToFnPtr"
            | "NoOp"
            | "ToVoid"
            | "NullToPointer"
            | "IntegralCast"
            | "IntegralToBoolean"
            | "PointerToBoolean"
            | "IntegralToFloating"
            | "FloatingToIntegral"
            | "FloatingToBoolean"
            | "FloatingCast"
            | "BooleanToSignedIntegral"
            | "NonAtomicToAtomic"
            | "AtomicToNonAtomic"
            | "FloatingRealToComplex"
            | "FloatingComplexToReal"
            | "FloatingComplexToBoolean"
            | "FloatingComplexCast"
            | "IntegralRealToComplex"
            | "IntegralComplexToReal"
            | "IntegralComplexCast"
            | "VectorSplat" => {}
            "BitCast" | "IntegralToPointer" | "PointerToIntegral" | "AddressSpaceConversion" => {
                if self.is_typed_pointer(&from) || self.is_typed_pointer(&to) {
                    let detail = format!("{from} -> {to}");
                    self.mark(context, OpenCause::PointerCast, &detail, begin(node));
                }
            }
            "ToUnion" => self.mark(context, OpenCause::Union, &to, begin(node)),
            other => {
                let detail = format!("{other} {from} -> {to}");
                self.mark(context, OpenCause::PointerCast, &detail, begin(node));
            }
        }
        self.visit_children(node, context);
    }

    /// Clang prints an initialiser's semantic form: one child per member, in
    /// order, with implicit zeros written out; a union names its one member.
    fn initializer_list(&mut self, node: &Value, context: Context) {
        let value = context.read(Operand::Initializer);
        let ty = type_of(node);
        let filler = node["array_filler"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        if !self.is_record(&ty) {
            for child in filler.iter().chain(children(node)) {
                self.visit(child, value);
            }
            return;
        }
        let members: Option<Vec<(String, bool)>> = if let Some(field) = node["field"]["id"].as_str()
        {
            let anonymous = text(&node["field"], "name").is_empty();
            Some(vec![(field.to_owned(), anonymous)])
        } else {
            self.record_id(&ty)
                .and_then(|id| self.records.get(&id))
                .filter(|record| !record.union)
                .map(|record| {
                    let members = record.members.iter();
                    members.map(|m| (m.field.clone(), m.anonymous)).collect()
                })
        };
        let values = children(node);
        let members = members.filter(|members| members.len() == values.len());
        if members.is_none() {
            let detail = format!("an initialiser of {ty} whose members were not matched");
            self.mark(context, OpenCause::WholeRecord, &detail, begin(node));
        }
        for (index, child) in values.iter().enumerate() {
            if kind(child) == "ImplicitValueInitExpr" {
                let detail = format!("members of {ty} set to zero");
                self.mark(context, OpenCause::WholeRecord, &detail, begin(node));
                continue;
            }
            if let Some((field, false)) = members.as_ref().map(|m| m[index].clone()) {
                if self
                    .fields
                    .get(&field)
                    .is_none_or(|field| self.union_record(&field.record))
                {
                    self.mark(context, OpenCause::Union, &ty, begin(child));
                }
                let write = context.with(Access::Write, Operand::Initializer);
                self.site(RawSymbol::Field(field), begin(child), write);
            }
            self.visit(child, value);
        }
    }

    fn generic_selection(&mut self, node: &Value, context: Context) {
        let selects = |child: &Value| child["selected"] == true;
        let known = children(node).iter().any(selects);
        for child in children(node) {
            if child.get("associationKind").is_none() {
                // The controlling expression is not evaluated.
                let unevaluated = Context {
                    unevaluated: true,
                    ..context.read(Operand::Other)
                };
                self.visit(child, unevaluated);
            } else if selects(child) || !known {
                self.visit_children(child, context);
            }
        }
        if !known {
            let detail = "_Generic without a selected association";
            self.mark(context, OpenCause::UnsupportedNode, detail, begin(node));
        }
    }

    fn block_declaration(&mut self, node: &Value) {
        match kind(node) {
            "VarDecl" => {
                let id = text(node, "id").to_owned();
                let name = text(node, "name").to_owned();
                self.name_record_of(node);
                self.array_bound(&type_of(node), begin(node));
                let object = match text(node, "storageClass") {
                    "static" => {
                        if self.is_slot(&type_of(node)) {
                            self.body.static_slots.insert(name.clone());
                        }
                        let at = position(&node["loc"]);
                        if self.body.statics.insert(name.clone(), at).is_some() {
                            let detail = format!("two block-scope statics named {name}");
                            self.mark(STATEMENT, OpenCause::UnsupportedNode, &detail, at);
                        }
                        Object::Static
                    }
                    "extern" => {
                        self.declare(node, false);
                        Object::External
                    }
                    _ => {
                        self.body.locals.insert(name.clone());
                        Object::Automatic
                    }
                };
                self.objects.insert(id, (object, name));
                self.initializer(node);
            }
            "FunctionDecl" => {
                self.declare(node, true);
            }
            "RecordDecl" => self.record_declaration(node),
            "TypedefDecl" => {
                let spelled = node["type"]["qualType"].as_str().unwrap_or("").to_owned();
                self.array_bound(&spelled, begin(node));
                self.typedef(node);
            }
            "EnumDecl" | "StaticAssertDecl" | "LabelDecl" | "EmptyDecl" => {}
            other => {
                self.mark(STATEMENT, OpenCause::UnsupportedNode, other, begin(node));
                self.visit_children(node, STATEMENT);
            }
        }
    }

    /// An object's initialiser and attributes.
    fn initializer(&mut self, node: &Value) {
        let ty = type_of(node);
        for child in children(node) {
            let name = kind(child);
            if !name.ends_with("Attr")
                && !name.ends_with("Type")
                && self.is_record(&ty)
                && kind(without_parentheses(child)) != "InitListExpr"
            {
                self.mark(STATEMENT, OpenCause::WholeRecord, &ty, begin(child));
            }
            self.visit(child, STATEMENT.read(Operand::Initializer));
        }
    }

    fn attribute(&mut self, node: &Value, context: Context) {
        match kind(node) {
            "CleanupAttr" => {
                let function = text(&node["cleanup_function"], "name");
                if function.is_empty() {
                    let detail = "a cleanup attribute without its function";
                    self.mark(context, OpenCause::Attribute, detail, begin(node));
                } else {
                    let call = context.with(Access::Call, Operand::Cleanup);
                    self.site(RawSymbol::Function(function.to_owned()), begin(node), call);
                }
            }
            // Attributes that name no symbol and transfer no control.
            "AlignedAttr" | "UnusedAttr" | "MaybeUnusedAttr" | "UsedAttr" | "RetainAttr"
            | "FallThroughAttr" | "SectionAttr" | "TLSModelAttr" | "VisibilityAttr"
            | "PackedAttr" | "MayAliasAttr" | "DeprecatedAttr" | "LikelyAttr" | "UnlikelyAttr"
            | "WeakAttr" | "CommonAttr" | "NoCommonAttr" | "LoopHintAttr" | "UnrollHintAttr"
            | "VectorSizeAttr" | "NonStringAttr" | "MSAllocatorAttr" => {}
            other => self.mark(context, OpenCause::Attribute, other, begin(node)),
        }
    }

    fn source_text(&self, node: &Value) -> Option<&'u str> {
        let end = &node["range"]["end"];
        let length = end["tokLen"].as_u64().and_then(|n| usize::try_from(n).ok());
        self.source.get(begin(node)?..position(end)? + length?)
    }

    /// The source text of a node, shortened.
    fn spelling(&self, node: &Value) -> String {
        let text = self.source_text(node).unwrap_or_else(|| kind(node));
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        text.chars().take(120).collect()
    }

    // --- names -----------------------------------------------------------

    fn finish(mut self, locations: Option<&SourceLineMap>) -> UnitReading {
        let lines = Lines::new(self.source, locations);
        let everywhere: Vec<OpenMark> = marks(&self.unit, &lines)
            .into_iter()
            .filter(|mark| mark.cause == OpenCause::Preprocessor)
            .collect();
        let functions = std::mem::take(&mut self.functions);
        let file_scope = std::mem::take(&mut self.file_scope);
        let file_scope_names = file_scope
            .sites
            .iter()
            .filter_map(|site| match &site.symbol {
                RawSymbol::Function(name) | RawSymbol::Object(name) => Some(name.clone()),
                RawSymbol::LocalStatic(_) | RawSymbol::Field(_) => None,
            })
            .collect();
        let functions = functions
            .into_iter()
            .map(|(name, body)| {
                let mut table = self.table(&body, Some(&name), &lines);
                table.open.extend(everywhere.iter().cloned());
                let locals = body.locals;
                (name, FunctionReading { table, locals })
            })
            .collect();
        let mut file_scope = self.table(&file_scope, None, &lines);
        file_scope.open.extend(everywhere);
        let definitions = self
            .declared
            .iter()
            .filter_map(|(name, declared)| {
                let (form, at) = declared.definition?;
                Some(DefinedSymbol {
                    symbol: declared.symbol(name),
                    binding: self.binding(name),
                    form,
                    line: lines.at(at).0,
                    link_name: declared.link_name.clone(),
                    uses: Vec::new(),
                })
            })
            .collect();
        UnitReading {
            functions,
            file_scope,
            file_scope_names,
            definitions,
            open: marks(&self.unit, &lines),
        }
    }

    fn table(&self, body: &Body, owner: Option<&str>, lines: &Lines<'_>) -> SymbolTable {
        let mut stores: BTreeMap<Symbol, Vec<UseSite>> = BTreeMap::new();
        let mut uses: BTreeMap<Symbol, Vec<UseSite>> = BTreeMap::new();
        let mut open = marks(body, lines);
        for site in &body.sites {
            let symbol = self.symbol(&site.symbol, owner, body);
            if let RawSymbol::Field(id) = &site.symbol
                && self.record_name(&self.fields[id].record).is_none()
            {
                open.push(OpenMark {
                    cause: OpenCause::UnnamedRecord,
                    detail: symbol.to_string(),
                    line: lines.at(site.offset).0,
                    count: 1,
                });
            }
            let store = site.access == Access::Write
                && matches!(site.operand, Operand::AssignTarget | Operand::Initializer)
                && matches!(site.symbol, RawSymbol::Field(_));
            let (line, column, source_line) = lines.at(site.offset);
            if store { &mut stores } else { &mut uses }
                .entry(symbol)
                .or_default()
                .push(UseSite {
                    line,
                    column,
                    source_line,
                    access: site.access,
                    operand: site.operand,
                    waits: Waits::Unattributed,
                });
        }
        let mut defined = Vec::new();
        if let Some(owner) = owner {
            let symbol = Symbol::Function(owner.to_owned());
            defined.push(DefinedSymbol {
                binding: self.binding(owner),
                form: DefinitionForm::FunctionBody,
                line: self
                    .declared
                    .get(owner)
                    .and_then(|declared| declared.definition)
                    .map_or(0, |(_, at)| lines.at(at).0),
                link_name: self.link_name(owner),
                uses: uses.remove(&symbol).unwrap_or_default(),
                symbol,
            });
            for (name, at) in &body.statics {
                let symbol = local_static(owner, name, body);
                defined.push(DefinedSymbol {
                    binding: Binding::Internal,
                    form: DefinitionForm::Object,
                    line: lines.at(*at).0,
                    link_name: None,
                    uses: uses.remove(&symbol).unwrap_or_default(),
                    symbol,
                });
            }
        }
        defined.extend(stores.into_iter().map(|(symbol, uses)| DefinedSymbol {
            symbol,
            binding: Binding::NotLinked,
            form: DefinitionForm::Store,
            line: uses.iter().map(|site| site.line).min().unwrap_or(0),
            link_name: None,
            uses,
        }));
        let undefined = uses
            .into_iter()
            .map(|(symbol, uses)| {
                let name = symbol.linker_name();
                UndefinedSymbol {
                    binding: name.map_or(Binding::NotLinked, |name| self.binding(name)),
                    defined_in_unit: name
                        .and_then(|name| self.declared.get(name))
                        .is_some_and(|declared| declared.definition.is_some()),
                    link_name: name.and_then(|name| self.link_name(name)),
                    uses,
                    symbol,
                }
            })
            .collect();
        SymbolTable {
            defined,
            undefined,
            obligations: Vec::new(),
            open,
        }
    }

    fn symbol(&self, raw: &RawSymbol, owner: Option<&str>, body: &Body) -> Symbol {
        match raw {
            RawSymbol::Function(name) => Symbol::Function(name.clone()),
            RawSymbol::Object(name) => self
                .declared
                .get(name)
                .map_or_else(|| Symbol::Global(name.clone()), |d| d.symbol(name)),
            RawSymbol::LocalStatic(name) => local_static(owner.unwrap_or(""), name, body),
            RawSymbol::Field(id) => {
                let field = &self.fields[id];
                let place = FieldPlace {
                    record: self
                        .record_name(&field.record)
                        .unwrap_or_else(|| "(unnamed record)".to_owned()),
                    field: field.name.clone(),
                    in_union: self.union_record(&field.record),
                    bit_field: field.bit_field,
                };
                if field.slot {
                    Symbol::FieldSlot(place)
                } else {
                    Symbol::Field(place)
                }
            }
        }
    }

    /// A record's own name, or that of the record its anonymous member is in.
    fn record_name(&self, id: &str) -> Option<String> {
        let mut id = id;
        loop {
            let record = self.records.get(id)?;
            if let Some(name) = &record.name {
                return Some(name.clone());
            }
            id = record.owner.as_deref()?;
        }
    }

    fn link_name(&self, name: &str) -> Option<String> {
        self.declared.get(name)?.link_name.clone()
    }

    fn binding(&self, name: &str) -> Binding {
        if ["__builtin_", "__atomic_", "__sync_", "__c11_atomic_"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            return Binding::Compiler;
        }
        let Some(declared) = self.declared.get(name) else {
            return Binding::NotShown;
        };
        if declared.internal {
            Binding::Internal
        } else if declared.weak {
            Binding::Weak
        } else if declared.common {
            Binding::Common
        } else if matches!(declared.definition, Some((DefinitionForm::Tentative, _))) {
            Binding::ExternalOrCommon
        } else if declared.inline && (declared.gnu_inline || self.gnu_inline_dialect) {
            Binding::NotShown
        } else if declared.inline && !declared.exported_inline {
            Binding::InlineOnly
        } else {
            Binding::External
        }
    }
}

impl Declared {
    fn symbol(&self, name: &str) -> Symbol {
        if self.function {
            Symbol::Function(name.to_owned())
        } else if self.slot {
            Symbol::GlobalSlot(name.to_owned())
        } else {
            Symbol::Global(name.to_owned())
        }
    }
}

fn local_static(owner: &str, name: &str, body: &Body) -> Symbol {
    Symbol::LocalStatic {
        slot: body.static_slots.contains(name),
        owner: owner.to_owned(),
        name: name.to_owned(),
    }
}

fn marks(body: &Body, lines: &Lines<'_>) -> Vec<OpenMark> {
    body.open
        .iter()
        .map(|((cause, detail), (at, count))| OpenMark {
            cause: *cause,
            detail: detail.clone(),
            line: lines.at(*at).0,
            count: *count,
        })
        .collect()
}

/// Byte offsets to lines, columns and the unit's own source lines.
struct Lines<'a> {
    starts: Vec<usize>,
    locations: Option<&'a SourceLineMap>,
}

impl<'a> Lines<'a> {
    fn new(source: &str, locations: Option<&'a SourceLineMap>) -> Self {
        Self {
            starts: std::iter::once(0)
                .chain(source.match_indices('\n').map(|(at, _)| at + 1))
                .collect(),
            locations,
        }
    }

    fn at(&self, offset: Option<usize>) -> (u32, u32, u32) {
        let Some(offset) = offset else {
            return (0, 0, 0);
        };
        let line = self.starts.partition_point(|start| *start <= offset);
        let source_line = match self.locations {
            None => line,
            Some(locations) => locations
                .original(line)
                .filter(|origin| origin.file == OriginFile::Primary)
                .map_or(0, |origin| origin.line),
        };
        (
            number(line),
            number(offset - self.starts[line - 1] + 1),
            number(source_line),
        )
    }
}

fn text<'v>(node: &'v Value, key: &str) -> &'v str {
    node[key].as_str().unwrap_or("")
}

/// The node's type without its outermost typedef names.
fn type_of(node: &Value) -> String {
    let ty = &node["type"];
    ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())
        .unwrap_or("")
        .to_owned()
}

fn unevaluated(node: &Value) -> bool {
    node["nonOdrUseReason"] == "unevaluated"
}

/// The byte offset of a location in the analysed text. A location inside an
/// included file has none; one from a macro is where the macro is expanded.
fn position(location: &Value) -> Option<usize> {
    let location = location.get("expansionLoc").unwrap_or(location);
    if location.get("includedFrom").is_some() {
        return None;
    }
    location["offset"]
        .as_u64()
        .and_then(|offset| usize::try_from(offset).ok())
}

fn begin(node: &Value) -> Option<usize> {
    position(&node["range"]["begin"])
}

fn without_parentheses(node: &Value) -> &Value {
    let mut node = node;
    while kind(node) == "ParenExpr" {
        match children(node).first() {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// The record a typedef's own type defines (`typedef struct { ... } T;`).
fn owned_record(node: &Value, found: &mut Option<String>) {
    let owned = &node["ownedTagDecl"];
    if kind(owned) == "RecordDecl" {
        *found = owned["id"].as_str().map(str::to_owned);
    }
    for child in children(node) {
        if found.is_none() {
            owned_record(child, found);
        }
    }
}

fn unnamed(ty: &str) -> bool {
    let ty = strip_qualifiers(ty);
    (ty.starts_with("struct ") || ty.starts_with("union "))
        && (ty.contains("(unnamed") || ty.contains("(anonymous"))
}

fn strip_qualifiers(ty: &str) -> &str {
    let mut ty = ty.trim();
    loop {
        let before = ty;
        for qualifier in ["const", "volatile", "restrict", "_Atomic"] {
            if let Some(rest) = ty.strip_prefix(qualifier)
                && rest.starts_with(' ')
            {
                ty = rest.trim_start();
            }
            if let Some(rest) = ty.strip_suffix(qualifier)
                && rest.ends_with([' ', '*'])
            {
                ty = rest.trim_end();
            }
        }
        if ty == before {
            return ty;
        }
    }
}

/// A type spelling without array bounds and pointers.
fn base_spelling(ty: &str) -> &str {
    let mut ty = strip_qualifiers(ty);
    loop {
        let next = match ty.strip_suffix('*') {
            Some(inner) => strip_qualifiers(inner),
            None if ty.ends_with(']') => match ty.rfind('[') {
                Some(at) => strip_qualifiers(&ty[..at]),
                None => return ty,
            },
            None => return ty,
        };
        ty = next;
    }
}

/// `R (*)(A)`, `R (*const)(A)`, `R (*[4])(A)`: the first group holds a
/// pointer and a parameter list follows it.
fn function_pointer_spelling(ty: &str) -> bool {
    let Some(open) = ty.find("(*") else {
        return false;
    };
    let mut depth = 0usize;
    for (index, byte) in ty.bytes().enumerate().skip(open) {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return ty[index + 1..].trim_start().starts_with('(');
                }
            }
            _ => {}
        }
    }
    false
}

fn is_function_type(ty: &str) -> bool {
    ty.ends_with(')') && !function_pointer_spelling(ty) && !unnamed(ty) && !ty.starts_with("typeof")
}

/// An array bound that is not a literal: its expression is not in the AST.
fn variable_bound(ty: &str) -> bool {
    ty.split('[').skip(1).any(|rest| {
        let bound = rest.split(']').next().unwrap_or("");
        let bound = strip_qualifiers(bound.trim().trim_start_matches("static").trim());
        !bound.is_empty() && !bound.bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// The first preprocessor directive but a line marker or a pragma.
fn directive(source: &str) -> Option<usize> {
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_start();
        if let Some(rest) = text.strip_prefix('#').or_else(|| text.strip_prefix("%:")) {
            let rest = rest.trim_start();
            let harmless = rest.is_empty()
                || rest.starts_with(|c: char| c.is_ascii_digit())
                || rest.starts_with("pragma");
            if !harmless {
                return Some(offset);
            }
        }
        offset += line.len();
    }
    None
}
