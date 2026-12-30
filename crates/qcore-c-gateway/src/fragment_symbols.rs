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

//! Card **FRAGMENT-SYMBOL-TABLE**: what a `.qc` fragment defines, what it only
//! uses, where, and which obligation waits there.
//!
//! A [`SymbolTable`] is the fragment's object-file symbol table. It carries no
//! verdict and no reader of a verdict consults it.
//!
//! * **Kinds.** A function, a file-scope (or block-scope static) object, a
//!   record-field place, and a callback slot (a function pointer held in a
//!   field or a file-scope object).
//! * **A place names a field of a type.** `struct T.f` is that field in every
//!   `struct T`. Two uses of one place say nothing about two objects, so a
//!   store in this fragment never removes the place's other uses from
//!   [`SymbolTable::undefined`].
//! * **Open marks.** What the reader cannot read is an [`OpenMark`]. The list
//!   of a [`SymbolKind`] is complete only when no mark affects that kind
//!   ([`SymbolTable::complete_for`]). A table that was never read is marked
//!   [`OpenCause::UnitUnread`] and is complete for nothing.
//! * **Waiting obligations.** A use site names an obligation only when the
//!   Stage 1 typed audit records a structured [`WaitingObligationRecord`]
//!   naming the symbol and position, and the site is the only one it can mean
//!   ([`attribute`]). Every other site is [`Waits::Unattributed`].
//!
//! The reader is [`crate::fragment_symbol_reader`]; the link-stage summary is
//! [`crate::fragment_symbol_link`].

use std::collections::BTreeSet;
use std::fmt;

use qcore_schemas::verdict::Verdict;
use serde::{Deserialize, Serialize};

/// The four kinds of symbol a fragment can define or use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    Function,
    Global,
    RecordField,
    CallbackSlot,
}

impl SymbolKind {
    pub const ALL: [Self; 4] = [
        Self::Function,
        Self::Global,
        Self::RecordField,
        Self::CallbackSlot,
    ];
}

/// A field of a record type: never one object.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FieldPlace {
    /// `struct T`, `union U`, the typedef name of an untagged record, or a
    /// description in parentheses where the record has no name of its own.
    pub record: String,
    pub field: String,
    /// The field is a member of a union, directly or through an anonymous one.
    pub in_union: bool,
    pub bit_field: bool,
}

/// One symbol's identity inside a translation unit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Symbol {
    Function(String),
    Global(String),
    /// A block-scope `static` object: `owner` is its function.
    LocalStatic {
        owner: String,
        name: String,
        /// Its type is a function pointer (or an array of them).
        slot: bool,
    },
    Field(FieldPlace),
    /// A field whose type is a function pointer (or an array of them).
    FieldSlot(FieldPlace),
    /// An object whose type is a function pointer (or an array of them).
    GlobalSlot(String),
}

impl Symbol {
    #[must_use]
    pub fn kind(&self) -> SymbolKind {
        match self {
            Self::Function(_) => SymbolKind::Function,
            Self::Global(_) | Self::LocalStatic { slot: false, .. } => SymbolKind::Global,
            Self::Field(_) => SymbolKind::RecordField,
            Self::FieldSlot(_) | Self::GlobalSlot(_) | Self::LocalStatic { slot: true, .. } => {
                SymbolKind::CallbackSlot
            }
        }
    }

    /// The C name a linker would see, for the kinds a linker sees.
    #[must_use]
    pub fn linker_name(&self) -> Option<&str> {
        match self {
            Self::Function(name) | Self::Global(name) | Self::GlobalSlot(name) => Some(name),
            Self::LocalStatic { .. } | Self::Field(_) | Self::FieldSlot(_) => None,
        }
    }

    /// The identifier a diagnostic spells for this symbol.
    fn spelled(&self) -> &str {
        match self {
            Self::Function(name)
            | Self::Global(name)
            | Self::GlobalSlot(name)
            | Self::LocalStatic { name, .. } => name,
            Self::Field(place) | Self::FieldSlot(place) => &place.field,
        }
    }

    fn is_place(&self) -> bool {
        matches!(self, Self::Field(_) | Self::FieldSlot(_))
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Function(name) | Self::Global(name) | Self::GlobalSlot(name) => f.write_str(name),
            Self::LocalStatic { owner, name, .. } => write!(f, "{owner}::{name}"),
            Self::Field(place) | Self::FieldSlot(place) => {
                write!(f, "{}.{}", place.record, place.field)
            }
        }
    }
}

/// A symbol's linkage and strength, as far as Clang's AST shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Binding {
    Internal,
    External,
    Weak,
    /// `__attribute__((common))`.
    Common,
    /// A tentative definition. Whether it is a common symbol depends on
    /// `-fcommon`/`-fno-common`, which Clang's AST does not show.
    ExternalOrCommon,
    /// An `inline` definition that gives no external definition (C11 6.7.4p7).
    InlineOnly,
    /// Supplied by the compiler (`__builtin_*`, `__atomic_*`, `__sync_*`).
    Compiler,
    /// A record-field place: a linker has no binding for it.
    NotLinked,
    /// Clang's AST does not show it, or it was not read.
    NotShown,
}

/// What makes a [`DefinedSymbol`] a definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefinitionForm {
    FunctionBody,
    Object,
    Tentative,
    Alias,
    /// A store into a record-field place. It defines the field in the object
    /// it writes and in no other, on the paths that reach it.
    Store,
}

/// How a use site touches its symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Call,
    Read,
    Write,
    ReadWrite,
    /// The address is taken (`&x`, an array decay, a function used as a value).
    Address,
}

/// Where in its expression a use site stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operand {
    Callee,
    /// The zero-based actual argument of a call.
    Argument(u32),
    AssignTarget,
    AssignedValue,
    Initializer,
    ReturnValue,
    Condition,
    /// The base object or pointer of a member access.
    MemberBase,
    /// The array or pointer of a subscript.
    Element,
    /// The pointer of a unary `*`.
    Dereference,
    /// A `cleanup` attribute's function, called at scope exit.
    Cleanup,
    Other,
}

/// What waits at a use site.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waits {
    /// The obligation cannot be named reliably.
    Unattributed,
    /// The fragment's typed audit is `Safe` and no source observation stands:
    /// no obligation of that audit waits here.
    Nothing,
    /// Indices into [`SymbolTable::obligations`].
    Obligations(Vec<u32>),
}

/// Refusal family of a Stage 1 typed-audit waiting obligation.
///
/// Card **FRAGMENT-SITE-OBLIGATION-ATTRIBUTION**: classifies each symbol-bearing
/// refusal without scraping prose from diagnostic strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitingObligationFamily {
    /// Call whose declared contract is withheld for review, pin mismatch,
    /// refutation, caller-frame/conflict hold, or undecided retention.
    HeldCall,
    /// Uncontracted, withdrawn, mismatched, variadic, discarded-result, nested,
    /// or formal-expression call refusal.
    CallRefusal,
    /// Unresolved resource identity / alias (`LegacyDiagnosticKind::UnknownAlias`).
    UnknownAlias,
    /// Refused field / member / indirect memory access or store.
    IndirectAccess,
    /// Inferred summary contradicts a declared contract
    /// (`LegacyDiagnosticKind::SummaryConflict`).
    SummaryConflict,
    /// Other symbol-bearing `Unsupported` refusal.
    OtherRefusal,
}

/// Structured waiting-obligation metadata recorded by the Stage 1 typed audit
/// for one symbol-bearing refusal.
///
/// Card **FRAGMENT-SITE-OBLIGATION-ATTRIBUTION**: [`attribute`] reads these
/// records directly instead of scraping backquoted spans from diagnostic text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WaitingObligationRecord {
    /// Index into `TypedFunctionAudit::diagnostics` for the refusal diagnostic.
    pub diagnostic_index: u32,
    /// Refusal family that produced this waiting obligation.
    pub family: WaitingObligationFamily,
    /// C symbol identifier this refusal waits on (function/object name, or
    /// field name when [`Self::is_place`] is `true`).
    pub symbol: String,
    /// `true` when [`Self::symbol`] names a record-field place (`p->f`, `s.f`);
    /// `false` when it names a function or object identifier.
    pub is_place: bool,
    /// Line in the analysed (preprocessed) text (`0` when unavailable).
    pub line: u32,
    /// Line in the unit's primary source file (`0` when unavailable).
    #[serde(default)]
    pub source_line: u32,
}

/// One use of one symbol.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UseSite {
    /// Line in the analysed text (the space of `definition_line`); 0 when
    /// Clang gives no position in that text.
    pub line: u32,
    pub column: u32,
    /// Line in the unit's own source file; 0 when there is no such coordinate.
    pub source_line: u32,
    pub access: Access,
    pub operand: Operand,
    pub waits: Waits,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DefinedSymbol {
    pub symbol: Symbol,
    pub binding: Binding,
    pub form: DefinitionForm,
    /// Line of the definition; for a store, of the first store.
    pub line: u32,
    /// The assembler name where it differs from the C name (`__asm__("x")`).
    pub link_name: Option<String>,
    /// The stores for a place; the fragment's own uses for the other kinds.
    pub uses: Vec<UseSite>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UndefinedSymbol {
    pub symbol: Symbol,
    pub binding: Binding,
    /// Another part of the same translation unit defines it.
    pub defined_in_unit: bool,
    pub link_name: Option<String>,
    pub uses: Vec<UseSite>,
}

/// Why a table may be incomplete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenCause {
    /// Clang did not parse the unit, or its AST was not read.
    UnitUnread,
    /// The analysed text holds preprocessor directives or expands a macro, so
    /// other text may take its place.
    Preprocessor,
    InlineAssembly,
    /// The call's target is not a name, a field or a file-scope object.
    ComputedCall,
    /// The access goes through a union, whose members overlap.
    Union,
    /// A conversion between pointer types on a record or function pointer.
    PointerCast,
    /// An access through a pointer whose place has no name here.
    UnnamedPlace,
    /// A whole record is copied, filled or zero-initialised.
    WholeRecord,
    /// `offsetof`: Clang's AST does not name the field.
    OffsetOf,
    /// A record without a name of its own.
    UnnamedRecord,
    /// A variable array bound: Clang's AST does not dump its expression.
    VariableArrayBound,
    /// An alias, ifunc, weakref or unknown attribute.
    Attribute,
    /// An AST node this reader does not know.
    UnsupportedNode,
}

impl OpenCause {
    /// The kinds whose lists this cause may leave incomplete.
    #[must_use]
    pub fn affects(self, kind: SymbolKind) -> bool {
        match self {
            Self::UnitUnread
            | Self::Preprocessor
            | Self::InlineAssembly
            | Self::VariableArrayBound
            | Self::Attribute
            | Self::UnsupportedNode => true,
            Self::ComputedCall => matches!(kind, SymbolKind::Function | SymbolKind::CallbackSlot),
            Self::UnnamedPlace => kind != SymbolKind::Function,
            Self::Union
            | Self::PointerCast
            | Self::WholeRecord
            | Self::OffsetOf
            | Self::UnnamedRecord => {
                matches!(kind, SymbolKind::RecordField | SymbolKind::CallbackSlot)
            }
        }
    }
}

/// One thing the reader could not read, with its first site and its count.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OpenMark {
    pub cause: OpenCause,
    pub detail: String,
    pub line: u32,
    pub count: u32,
}

/// The symbols of one fragment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolTable {
    pub defined: Vec<DefinedSymbol>,
    pub undefined: Vec<UndefinedSymbol>,
    /// The diagnostics use sites wait for, as the typed audit spells them.
    pub obligations: Vec<String>,
    pub open: Vec<OpenMark>,
}

/// The symbols of a unit that no extracted fragment owns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSymbols {
    /// Every file-scope definition another unit can use, and each internal or
    /// inline-only one the unit's fragments, initialisers or exported
    /// definitions reach.
    pub defined: Vec<DefinedSymbol>,
    /// Internal and inline-only definitions nothing above reaches, by count.
    pub unreached: u32,
    /// Uses and stores in file-scope initialisers.
    pub file_scope: SymbolTable,
    /// Reached definitions with no fragment of their own (a `static inline`
    /// function of a header), by name.
    pub unextracted: Vec<(String, SymbolTable)>,
    /// What leaves the unit's own list of definitions open.
    pub open: Vec<OpenMark>,
}

/// A table nothing was read into: complete for no kind.
impl Default for SymbolTable {
    fn default() -> Self {
        Self::unread("no symbol table was read")
    }
}

/// Symbols nothing was read into: complete for no kind.
impl Default for UnitSymbols {
    fn default() -> Self {
        Self::unread("no symbol table was read")
    }
}

fn unread_mark(reason: &str) -> Vec<OpenMark> {
    vec![OpenMark {
        cause: OpenCause::UnitUnread,
        detail: reason.to_owned(),
        line: 0,
        count: 1,
    }]
}

fn complete(open: &[OpenMark], kind: SymbolKind) -> bool {
    !open.iter().any(|mark| mark.cause.affects(kind))
}

impl SymbolTable {
    #[must_use]
    pub fn unread(reason: &str) -> Self {
        Self {
            defined: Vec::new(),
            undefined: Vec::new(),
            obligations: Vec::new(),
            open: unread_mark(reason),
        }
    }

    /// A fragment whose unit Clang did not read: the token reader's callee
    /// names, kept as undefined functions, under a mark that opens every kind.
    #[must_use]
    pub fn from_callee_names(function: &str, line: usize, callees: &[String], why: &str) -> Self {
        Self {
            defined: vec![DefinedSymbol {
                symbol: Symbol::Function(function.to_owned()),
                binding: Binding::NotShown,
                form: DefinitionForm::FunctionBody,
                line: number(line),
                link_name: None,
                uses: Vec::new(),
            }],
            undefined: callees
                .iter()
                .filter(|callee| *callee != function)
                .map(|callee| UndefinedSymbol {
                    symbol: Symbol::Function(callee.clone()),
                    binding: Binding::NotShown,
                    defined_in_unit: false,
                    link_name: None,
                    uses: vec![UseSite {
                        line: 0,
                        column: 0,
                        source_line: 0,
                        access: Access::Call,
                        operand: Operand::Callee,
                        waits: Waits::Unattributed,
                    }],
                })
                .collect(),
            obligations: Vec::new(),
            open: unread_mark(why),
        }
    }

    /// Whether this table lists every symbol of `kind` the fragment uses.
    #[must_use]
    pub fn complete_for(&self, kind: SymbolKind) -> bool {
        complete(&self.open, kind)
    }

    /// Every use site with its symbol, stores included.
    pub fn sites(&self) -> impl Iterator<Item = (&Symbol, &UseSite)> {
        self.defined
            .iter()
            .flat_map(|d| d.uses.iter().map(move |site| (&d.symbol, site)))
            .chain(
                self.undefined
                    .iter()
                    .flat_map(|u| u.uses.iter().map(move |site| (&u.symbol, site))),
            )
    }

    fn sites_mut(&mut self) -> impl Iterator<Item = (&Symbol, &mut UseSite)> {
        self.defined
            .iter_mut()
            .map(|d| (&d.symbol, &mut d.uses))
            .chain(self.undefined.iter_mut().map(|u| (&u.symbol, &mut u.uses)))
            .flat_map(|(symbol, uses)| uses.iter_mut().map(move |site| (symbol, site)))
    }
}

impl UnitSymbols {
    #[must_use]
    pub fn unread(reason: &str) -> Self {
        Self {
            defined: Vec::new(),
            unreached: 0,
            file_scope: SymbolTable::unread(reason),
            unextracted: Vec::new(),
            open: unread_mark(reason),
        }
    }

    /// Whether this unit's list of definitions of `kind` is complete.
    #[must_use]
    pub fn complete_for(&self, kind: SymbolKind) -> bool {
        complete(&self.open, kind)
    }
}

pub(crate) fn number(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// The parts of a fragment's Stage 1 audit that say what still waits.
pub(crate) struct AuditFacts<'a> {
    pub verdict: Verdict,
    pub diagnostics: &'a [(usize, String)],
    pub waiting_obligations: &'a [WaitingObligationRecord],
    pub has_observations: bool,
}

/// Name the obligation behind each use site from structured typed-audit
/// metadata, or leave it unattributed.
///
/// A [`WaitingObligationRecord`] names a site only when exactly one candidate
/// remains: the sites of one symbol matching the record's analysed line (or
/// primary source line when the analysed line is `0`), or, when that line has
/// none, the symbol's only site in the fragment. A spelling two symbols share
/// at the same position, a symbol that is also an automatic object's name
/// (`locals`), or a refusal without a structured record names nothing.
pub(crate) fn attribute(
    table: &mut SymbolTable,
    audit: Option<AuditFacts<'_>>,
    locals: &BTreeSet<String>,
) {
    let Some(audit) = audit else { return };
    if audit.verdict == Verdict::Safe {
        if !audit.has_observations {
            for (_, site) in table.sites_mut() {
                site.waits = Waits::Nothing;
            }
        }
        return;
    }
    let mut obligations = Vec::new();
    for record in audit.waiting_obligations {
        let Some((_, message)) = audit.diagnostics.get(record.diagnostic_index as usize) else {
            continue;
        };
        if record.symbol.is_empty() || (!record.is_place && locals.contains(&record.symbol)) {
            continue;
        }
        let matches_pos = |site: &UseSite| {
            if record.line > 0 {
                site.line == record.line
            } else {
                record.source_line > 0 && site.source_line == record.source_line
            }
        };
        let matching_symbols: BTreeSet<&Symbol> = table
            .sites()
            .map(|(symbol, _)| symbol)
            .filter(|symbol| {
                symbol.is_place() == record.is_place && symbol.spelled() == record.symbol
            })
            .collect();
        if matching_symbols.is_empty() {
            continue;
        }
        let at_pos: BTreeSet<&Symbol> = table
            .sites()
            .filter(|(symbol, site)| matching_symbols.contains(symbol) && matches_pos(site))
            .map(|(symbol, _)| symbol)
            .collect();
        let target = if at_pos.len() == 1 {
            Some((
                at_pos.into_iter().next().expect("one candidate").clone(),
                true,
            ))
        } else if !at_pos.is_empty() {
            // Multiple distinct symbols match at this position (e.g., two
            // records sharing a field name on the same line): fail closed.
            None
        } else if matching_symbols.len() == 1 {
            let symbol = matching_symbols
                .into_iter()
                .next()
                .expect("one candidate")
                .clone();
            let all = table.sites().filter(|(s, _)| **s == symbol).count();
            (all == 1).then_some((symbol, false))
        } else {
            None
        };
        let Some((symbol, on_line)) = target else {
            continue;
        };
        let index = obligations
            .iter()
            .position(|known| known == message)
            .unwrap_or_else(|| {
                obligations.push(message.clone());
                obligations.len() - 1
            });
        let index = number(index);
        for (_, site) in table
            .sites_mut()
            .filter(|(s, site)| **s == symbol && (!on_line || matches_pos(site)))
        {
            match &mut site.waits {
                Waits::Obligations(known) if !known.contains(&index) => known.push(index),
                Waits::Obligations(_) => {}
                other => *other = Waits::Obligations(vec![index]),
            }
        }
    }
    table.obligations = obligations;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(line: u32) -> UseSite {
        UseSite {
            line,
            column: 1,
            source_line: line,
            access: Access::Call,
            operand: Operand::Callee,
            waits: Waits::Unattributed,
        }
    }

    fn field(record: &str, name: &str) -> Symbol {
        Symbol::Field(FieldPlace {
            record: record.to_owned(),
            field: name.to_owned(),
            in_union: false,
            bit_field: false,
        })
    }

    fn table(symbols: Vec<(Symbol, Vec<UseSite>)>) -> SymbolTable {
        SymbolTable {
            defined: Vec::new(),
            undefined: symbols
                .into_iter()
                .map(|(symbol, uses)| UndefinedSymbol {
                    symbol,
                    binding: Binding::External,
                    defined_in_unit: false,
                    link_name: None,
                    uses,
                })
                .collect(),
            obligations: Vec::new(),
            open: Vec::new(),
        }
    }

    fn waiting(
        family: WaitingObligationFamily,
        symbol: &str,
        is_place: bool,
        line: u32,
    ) -> WaitingObligationRecord {
        WaitingObligationRecord {
            diagnostic_index: 0,
            family,
            symbol: symbol.to_owned(),
            is_place,
            line,
            source_line: line,
        }
    }

    fn attributed(
        mut table: SymbolTable,
        verdict: Verdict,
        diagnostics: &[(usize, String)],
        waiting_obligations: &[WaitingObligationRecord],
        has_observations: bool,
        locals: &[&str],
    ) -> (SymbolTable, Vec<Waits>) {
        attribute(
            &mut table,
            Some(AuditFacts {
                verdict,
                diagnostics,
                waiting_obligations,
                has_observations,
            }),
            &locals.iter().map(|&s| s.to_owned()).collect(),
        );
        let waits = table.sites().map(|(_, s)| s.waits.clone()).collect();
        (table, waits)
    }

    #[test]
    fn an_obligation_is_named_only_where_one_site_can_be_meant() {
        let f = || Symbol::Function("f".to_owned());
        let on = |line, text: &str| vec![(line, format!("Unsupported {{ \"{text}\" }}"))];
        let named = Waits::Obligations(vec![0]);
        let call_f = waiting(WaitingObligationFamily::CallRefusal, "f", false, 9);
        // Its own line, among several sites.
        let (read, waits) = attributed(
            table(vec![(f(), vec![site(3), site(9)])]),
            Verdict::Unknown,
            &on(9, "call to `f`"),
            std::slice::from_ref(&call_f),
            false,
            &[],
        );
        assert_eq!(waits, [Waits::Unattributed, named.clone()]);
        assert_eq!(read.obligations.len(), 1);
        // Another line: only a lone site can be meant.
        for (lines, expected) in [
            (vec![3], vec![named.clone()]),
            (vec![3, 4], vec![Waits::Unattributed; 2]),
        ] {
            let uses = lines.into_iter().map(site).collect();
            let (_, waits) = attributed(
                table(vec![(f(), uses)]),
                Verdict::Unknown,
                &on(9, "call to `f`"),
                std::slice::from_ref(&call_f),
                false,
                &[],
            );
            assert_eq!(waits, expected);
        }
        // A name an automatic object shares, an unnamed symbol, or a diagnostic
        // whose text quotes `f` without a structured waiting-obligation record.
        let call_g = waiting(WaitingObligationFamily::CallRefusal, "g", false, 9);
        for (records, locals, label) in [
            (vec![call_f.clone()], &["f"][..], "shadowed by local"),
            (vec![call_g], &[][..], "other symbol"),
            (
                Vec::new(),
                &[][..],
                "no structured record despite backquotes",
            ),
        ] {
            let (read, waits) = attributed(
                table(vec![(f(), vec![site(9)])]),
                Verdict::Unknown,
                &on(9, "call to `f`"),
                &records,
                false,
                locals,
            );
            assert_eq!(waits, [Waits::Unattributed], "{label}");
            assert!(read.obligations.is_empty(), "{label}");
        }
        // A field spelling two records share on the same line names neither;
        // on distinct lines the structured line disambiguates cleanly.
        let field_x = waiting(WaitingObligationFamily::IndirectAccess, "x", true, 9);
        let shared = |records: &[(&str, u32)]| {
            attributed(
                table(
                    records
                        .iter()
                        .map(|(r, line)| (field(r, "x"), vec![site(*line)]))
                        .collect(),
                ),
                Verdict::Unknown,
                &on(
                    9,
                    "indirect memory access is outside the resource projection",
                ),
                std::slice::from_ref(&field_x),
                false,
                &[],
            )
            .1
        };
        assert_eq!(shared(&[("struct A", 9)]), std::slice::from_ref(&named));
        assert_eq!(
            shared(&[("struct A", 9), ("struct B", 9)]),
            vec![Waits::Unattributed; 2]
        );
        assert_eq!(
            shared(&[("struct A", 5), ("struct B", 9)]),
            vec![Waits::Unattributed, named]
        );
    }

    #[test]
    fn nothing_waits_only_in_a_safe_fragment_without_observations() {
        let one = || table(vec![(Symbol::Function("f".to_owned()), vec![site(1)])]);
        for (verdict, observations, expected) in [
            (Verdict::Safe, false, Waits::Nothing),
            (Verdict::Safe, true, Waits::Unattributed),
            (Verdict::Pending, false, Waits::Unattributed),
            (Verdict::Unknown, false, Waits::Unattributed),
            (Verdict::Unsafe, false, Waits::Unattributed),
        ] {
            let (_, waits) = attributed(one(), verdict, &[], &[], observations, &[]);
            assert_eq!(waits, [expected], "{verdict:?}");
        }
        let mut unaudited = one();
        attribute(&mut unaudited, None, &BTreeSet::new());
        assert_eq!(unaudited, one());
    }

    #[test]
    fn a_table_nobody_read_is_complete_for_no_kind() {
        let fallback = SymbolTable::from_callee_names("f", 1, &["g".to_owned()], "no AST");
        assert_eq!(fallback.undefined.len(), 1);
        for kind in SymbolKind::ALL {
            assert!(!SymbolTable::default().complete_for(kind));
            assert!(!UnitSymbols::default().complete_for(kind));
            assert!(!fallback.complete_for(kind));
        }
    }
}
