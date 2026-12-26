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

//! The custody-trait layer of a contract module (card **R130-INSTANCE-TRAIT**,
//! contract specification §C04.23).
//!
//! ```text
//! module contract;
//!
//! trait InstanceRegistry: resource_registration {
//!     owner: formal = config;
//!     quant #overwritable;
//!     list: field = inputs;
//!     ...
//! };
//!
//! impl InstanceRegistry for flb_output_new {
//!     list = outputs;
//! };
//!
//! extern fn flb_output_new(...) -> ptr<mut, u8>
//! contract {
//!     requires resource_contract_v1;
//!     quant #via InstanceRegistry;
//!     ...
//! };
//! ```
//!
//! This module only **reads** the forms (a `trait` item, an `impl` item, a
//! `quant #via TRAIT;` clause, the `quant #sealed;` attribute and the
//! `quant #note` / `quant #inject` injections): it checks their token shape and
//! reports their byte spans. It resolves nothing. Resolution, the item
//! checks (defaults, `quant #overwritable`, required items) and the
//! elaboration into ordinary contract text live in
//! `qcore_contract::contract_trait`, its only consumer. As with
//! [`crate::contract_inclusion`], the structural parser keeps refusing the
//! forms, so an unelaborated module parses for no consumer.
//!
//! **No reserved word** (constraint 14). `trait` and `impl` are read only at
//! a contract module's top level, followed by a name and then `:` or `for`
//! (where only an `extern fn` or `alias` item was admitted before), and
//! `#via`, `#overwritable`, `#sealed`, `#note` and `#inject` only directly
//! after `quant`. The census found no use of any of them in the tracked
//! `.qv`/`.qcore`/`.qc`/`.qr`/`.qcorelib` files
//! (`docs/reports/r130-instance-registration-trait/`).
//!
//! **Relation traits of the closed prelude** (card **R131-CONST-REFINES-MUT**,
//! contract specification §C04.23.6). A relation trait is declared only in
//! the refinement prelude the checker ships
//! (`qcore_contract::view_refinement`), whose names are
//! [`PRELUDE_RELATION_TRAITS`]. Enabling one for a declaration, `quant #via
//! RefinesView;`, is an ordinary contract clause that the structural parser
//! reads (`SourceContractClauseKind::QuantViaRelation`): it needs no load
//! path, so this scanner neither counts nor records it. Enabling one for a
//! whole module, `quant #use RefinesView;`, is a trait form: the elaborator
//! rewrites it into that clause in each declaration. The scanner also reads
//! the prelude's own forms: a trait's type parameters (`trait NAME<V>:`), an
//! impl's generics and trait arguments (`impl<'a, T, U> NAME<TYPE> for type
//! TYPE`), and an impl's `quant #witness THEOREM;` and `quant #role ROLE;`.

use crate::lexer::{Span, Symbol, Token, TokenKind, lex};

/// The relation traits of the closed refinement prelude (contract
/// specification §C04.23.6). The prelude declares exactly these, and no
/// other module may declare a trait of one of these names.
pub const PRELUDE_RELATION_TRAITS: [&str; 1] = ["RefinesView"];

/// Whether `name` is a relation trait of the closed prelude.
#[must_use]
pub fn is_prelude_relation(name: &str) -> bool {
    PRELUDE_RELATION_TRAITS.contains(&name)
}

/// One item of a trait: `NAME: KIND [= DEFAULT];`, optionally preceded by
/// `quant #overwritable;`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractTraitItem {
    pub name: String,
    pub kind: String,
    pub default: Option<String>,
    pub overwritable: bool,
    /// `quant #sealed;` before the item. On a trait item it closes nothing
    /// (nothing is open before the trait), so the elaborator refuses it; it
    /// is read so the refusal names it.
    pub sealed: bool,
}

/// One impl item, `[quant #sealed;] NAME = VALUE;`. `sealed` closes the
/// override again (USER DECISION 2026-12-06: `#sealed` re-closes what
/// `#overwritable` opened, like `final` after `open`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractImplItem {
    pub name: String,
    pub value: String,
    pub sealed: bool,
}

/// Card R130-INSTANCE-TRAIT (USER DECISION 2026-12-06, "inject a note or an
/// additional contract"): what a trait or an impl attaches to every
/// declaration it binds, besides its capability's lowering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContractInjection {
    /// `quant #note "TEXT";`: documentation only; recorded in the binding's
    /// evidence, never in the contract text, never read by a consumer.
    Note(String),
    /// `quant #inject CLAUSE;`: one contract clause (`requires …` or
    /// `ensures …` or `quant …`), appended to the bound declaration's
    /// contract and loaded, checked, like a clause written there by hand.
    Clause(String),
}

/// One `trait NAME: CAPABILITY { ITEM... };` item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractTraitDecl {
    /// From `trait` through the terminating `;`.
    pub span: Span,
    pub name: String,
    /// The type parameters of `trait NAME<V, ...>:`, as written (the
    /// prelude's relation traits; empty otherwise).
    pub params: Vec<String>,
    pub capability: String,
    pub items: Vec<ContractTraitItem>,
    /// Injections every binding of the trait receives, in source order.
    pub injections: Vec<ContractInjection>,
}

/// What an impl is for: an extensible sum (USER DECISION 2026-12-06, "trait
/// based built-in types extensions"). This card admits only the function
/// target; a type target is read and refused by the elaborator (`QT013`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContractImplTarget {
    /// `for FUNCTION`.
    Function(String),
    /// `for type TYPE` (`TYPE` as written, e.g. `ptr<mut, u8>`).
    Type(String),
}

impl ContractImplTarget {
    /// The bound function's name, or `None` for a type target.
    #[must_use]
    pub fn function(&self) -> Option<&str> {
        match self {
            Self::Function(name) => Some(name),
            Self::Type(_) => None,
        }
    }

    /// The target as written.
    #[must_use]
    pub fn written(&self) -> String {
        match self {
            Self::Function(name) => name.clone(),
            Self::Type(ty) => format!("type {ty}"),
        }
    }
}

/// One `impl [NS::]TRAIT for TARGET { NAME = VALUE; ... };` item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractImplDecl {
    /// From `impl` through the terminating `;`.
    pub span: Span,
    pub namespace: Option<String>,
    pub trait_name: String,
    /// The generics of `impl<'a, T, U> ...`, as written (`'a`, `T`).
    pub generics: Vec<String>,
    /// The trait arguments of `TRAIT<TYPE, ...>`, each as written.
    pub trait_args: Vec<String>,
    pub target: ContractImplTarget,
    /// `quant #witness THEOREM;`: the Lean theorem that proves a prelude
    /// impl lawful (C04.23.6).
    pub witness: Option<String>,
    /// `quant #role ROLE;`: the position role a prelude relation impl is
    /// stated at (`parameter` or `result`; C04.23.6 point 2).
    pub role: Option<String>,
    /// In source order, as written.
    pub items: Vec<ContractImplItem>,
    /// Injections this impl adds to its declaration, in source order.
    pub injections: Vec<ContractInjection>,
}

/// One `quant #via [NS::]TRAIT;` clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractViaSite {
    /// From `quant` through the terminating `;`.
    pub span: Span,
    pub namespace: Option<String>,
    pub trait_name: String,
}

impl ContractViaSite {
    /// The trait as written: `NAME` or `NAMESPACE::NAME`.
    #[must_use]
    pub fn written_trait(&self) -> String {
        match &self.namespace {
            Some(namespace) => format!("{namespace}::{}", self.trait_name),
            None => self.trait_name.clone(),
        }
    }
}

/// Every trait form in one module, in source order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContractTraitSyntax {
    pub traits: Vec<ContractTraitDecl>,
    pub impls: Vec<ContractImplDecl>,
    /// Every `quant #via` of a trait that is not a prelude relation trait
    /// (those are contract clauses; see the module documentation).
    pub vias: Vec<ContractViaSite>,
    /// Every module-scope `quant #use TRAIT;`.
    pub uses: Vec<ContractUseSite>,
}

impl ContractTraitSyntax {
    /// Whether the module uses any form at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.traits.is_empty()
            && self.impls.is_empty()
            && self.vias.is_empty()
            && self.uses.is_empty()
    }
}

/// One module-scope `quant #use TRAIT;` (card R131-CONST-REFINES-MUT): it
/// enables a prelude relation trait for every declaration of the module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractUseSite {
    /// From `quant` through the terminating `;`.
    pub span: Span,
    pub trait_name: String,
}

/// A malformed trait form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractTraitSyntaxError {
    pub span: Span,
    pub message: String,
}

impl std::fmt::Display for ContractTraitSyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} at bytes {}..{}",
            self.message, self.span.start, self.span.end
        )
    }
}

impl std::error::Error for ContractTraitSyntaxError {}

fn is_symbol(tokens: &[Token], index: usize, symbol: Symbol) -> bool {
    matches!(tokens.get(index).map(|t| &t.kind), Some(TokenKind::Symbol(s)) if *s == symbol)
}

fn is_word(tokens: &[Token], index: usize, word: &str) -> bool {
    matches!(tokens.get(index).map(|t| &t.kind), Some(TokenKind::Word(w)) if w == word)
}

fn word_at(tokens: &[Token], index: usize) -> Option<&str> {
    match tokens.get(index).map(|t| &t.kind) {
        Some(TokenKind::Word(word)) => Some(word.as_str()),
        _ => None,
    }
}

/// Read one trait or impl item value: a single word, an integer literal, or a
/// signed negative integer literal (`-1`), returning `(value, next_index)`.
fn item_value(
    tokens: &[Token],
    index: usize,
    expected: &str,
) -> Result<(String, usize), ContractTraitSyntaxError> {
    match tokens.get(index).map(|t| &t.kind) {
        Some(TokenKind::Word(w)) => Ok((w.clone(), index + 1)),
        Some(TokenKind::Integer(digits)) => Ok((digits.clone(), index + 1)),
        Some(TokenKind::Symbol(Symbol::Minus)) => {
            if let Some(TokenKind::Integer(digits)) = tokens.get(index + 1).map(|t| &t.kind) {
                Ok((format!("-{digits}"), index + 2))
            } else {
                let span = tokens
                    .get(index)
                    .map(|t| t.span)
                    .unwrap_or(Span { start: 0, end: 0 });
                Err(ContractTraitSyntaxError {
                    span,
                    message: format!("expected {expected}"),
                })
            }
        }
        _ => {
            let span = tokens
                .get(index)
                .map(|t| t.span)
                .unwrap_or(Span { start: 0, end: 0 });
            Err(ContractTraitSyntaxError {
                span,
                message: format!("expected {expected}"),
            })
        }
    }
}

/// The `#` attributes only the trait layer reads.
const ATTRIBUTES: [&str; 8] = [
    "via",
    "overwritable",
    "sealed",
    "note",
    "inject",
    "use",
    "witness",
    "role",
];

/// Whether the tokens at `index` are `quant # via NAME ;` with `NAME` a
/// prelude relation trait: a contract clause, not a trait form.
fn is_relation_via(tokens: &[Token], index: usize) -> bool {
    is_word(tokens, index, "quant")
        && is_symbol(tokens, index + 1, Symbol::Hash)
        && is_word(tokens, index + 2, "via")
        && word_at(tokens, index + 3).is_some_and(is_prelude_relation)
        && is_symbol(tokens, index + 4, Symbol::Semicolon)
}

/// Whether the tokens at `index` start a trait form: `trait NAME :` or
/// `trait NAME <`, `impl NAME for` / `impl NS :: NAME for` / `impl NAME <` /
/// `impl <`, or `quant # ATTRIBUTE` (except a prelude relation's `#via`).
fn starts_form(tokens: &[Token], index: usize) -> bool {
    (is_word(tokens, index, "trait")
        && word_at(tokens, index + 1).is_some()
        && (is_symbol(tokens, index + 2, Symbol::Colon)
            || is_symbol(tokens, index + 2, Symbol::Less)))
        || (is_word(tokens, index, "impl")
            && (is_symbol(tokens, index + 1, Symbol::Less)
                || (word_at(tokens, index + 1).is_some()
                    && (is_word(tokens, index + 2, "for")
                        || is_symbol(tokens, index + 2, Symbol::Less)
                        || (is_symbol(tokens, index + 2, Symbol::ColonColon)
                            && word_at(tokens, index + 3).is_some()
                            && is_word(tokens, index + 4, "for"))))))
        || (is_word(tokens, index, "quant")
            && is_symbol(tokens, index + 1, Symbol::Hash)
            && ATTRIBUTES
                .iter()
                .any(|word| is_word(tokens, index + 2, word))
            && !is_relation_via(tokens, index))
}

/// The comma-separated entries of the angle list opening at `open` (a `<`),
/// each as its source text, and the index after the closing `>`.
fn angle_list(
    tokens: &[Token],
    source: &str,
    open: usize,
) -> Result<(Vec<String>, usize), ContractTraitSyntaxError> {
    let malformed = |index: usize, message: &str| ContractTraitSyntaxError {
        span: tokens.get(index).map_or(
            Span {
                start: source.len(),
                end: source.len(),
            },
            |token| token.span,
        ),
        message: message.to_owned(),
    };
    let mut entries = Vec::new();
    let mut depth = 0_i64;
    let mut start = open + 1;
    let mut cursor = open + 1;
    loop {
        match tokens.get(cursor).map(|t| &t.kind) {
            None | Some(TokenKind::Symbol(Symbol::LeftBrace | Symbol::Semicolon)) => {
                return Err(malformed(cursor, "unclosed `<` list"));
            }
            Some(TokenKind::Symbol(Symbol::Less)) => depth += 1,
            Some(TokenKind::Symbol(Symbol::Greater)) if depth > 0 => depth -= 1,
            Some(TokenKind::Symbol(symbol @ (Symbol::Greater | Symbol::Comma))) if depth == 0 => {
                if cursor == start {
                    return Err(malformed(cursor, "an empty entry in a `<` list"));
                }
                entries
                    .push(source[tokens[start].span.start..tokens[cursor - 1].span.end].to_owned());
                if *symbol == Symbol::Greater {
                    return Ok((entries, cursor + 1));
                }
                start = cursor + 1;
            }
            _ => {}
        }
        cursor += 1;
    }
}

/// Whether `source` contains a trait form anywhere, by token shape alone. A
/// source the lexer rejects contains none. Deliberately broader than the
/// admitted shapes, so a malformed use still counts (the guard of every
/// entry point without a load path).
#[must_use]
pub fn contains_contract_trait_syntax(source: &str) -> bool {
    let Ok(tokens) = lex(source) else {
        return false;
    };
    (0..tokens.len()).any(|index| starts_form(&tokens, index))
}

/// Read every trait form in `source`, checking its shape.
///
/// Admitted shapes, each only in a module that begins with `module
/// contract;`:
///
/// * `trait NAME : CAPABILITY { BODY } ;` at the top level, each body entry
///   being `ATTR* NAME : KIND [= VALUE] ;` (`ATTR` is `quant # overwritable ;`
///   or `quant # sealed ;`) or an injection;
/// * `impl [NS ::] TRAIT for (FUNCTION | type TYPE) { ([quant # sealed ;]
///   NAME = VALUE ; | INJECTION)* } ;` at the top level;
/// * an injection, `quant # note "TEXT" ;` or `quant # inject CLAUSE ;`
///   (`CLAUSE` every token up to the `;` at bracket depth 0);
/// * `quant # via [NS ::] TRAIT ;` inside braces (the elaborator checks that
///   it lies in a declaration's contract block).
///
/// `VALUE`, `KIND`, `CAPABILITY` and every name are single words.
pub fn scan_contract_traits(source: &str) -> Result<ContractTraitSyntax, ContractTraitSyntaxError> {
    let mut result = ContractTraitSyntax::default();
    if !contains_contract_trait_syntax(source) {
        return Ok(result);
    }
    let mut tokens = lex(source).map_err(|error| ContractTraitSyntaxError {
        span: error.span,
        message: error.message,
    })?;
    tokens.pop();
    let span_at = |index: usize| {
        tokens.get(index).map_or(
            Span {
                start: source.len(),
                end: source.len(),
            },
            |token| token.span,
        )
    };
    let malformed = |index: usize, message: &str| ContractTraitSyntaxError {
        span: span_at(index),
        message: message.to_owned(),
    };
    if !(is_word(&tokens, 0, "module")
        && is_word(&tokens, 1, "contract")
        && is_symbol(&tokens, 2, Symbol::Semicolon))
    {
        return Err(malformed(
            0,
            "a custody trait is admitted only in a `module contract;` module",
        ));
    }
    let word = |index: usize, what: &str| -> Result<String, ContractTraitSyntaxError> {
        word_at(&tokens, index)
            .map(str::to_owned)
            .ok_or_else(|| malformed(index, &format!("expected {what}")))
    };
    let expect = |index: usize, symbol: Symbol, what: &str| {
        if is_symbol(&tokens, index, symbol) {
            Ok(())
        } else {
            Err(malformed(index, &format!("expected {what}")))
        }
    };
    // An injection at `cursor` (`quant # note|inject`): the injection and
    // the index after its `;`.
    let injection =
        |cursor: usize| -> Result<(ContractInjection, usize), ContractTraitSyntaxError> {
            if is_word(&tokens, cursor + 2, "note") {
                let Some(TokenKind::StringLiteral(text)) = tokens.get(cursor + 3).map(|t| &t.kind)
                else {
                    return Err(malformed(cursor + 3, "`quant #note` takes one string"));
                };
                expect(
                    cursor + 4,
                    Symbol::Semicolon,
                    "`;` after `quant #note \"TEXT\"`",
                )?;
                return Ok((ContractInjection::Note(text.clone()), cursor + 5));
            }
            // `quant # inject CLAUSE ;`
            let start = cursor + 3;
            let mut depth = 0_i64;
            let mut end = start;
            loop {
                match tokens.get(end).map(|t| &t.kind) {
                    None => {
                        return Err(malformed(end, "expected `;` after `quant #inject CLAUSE`"));
                    }
                    Some(TokenKind::Symbol(
                        Symbol::LeftParen | Symbol::LeftBracket | Symbol::LeftBrace,
                    )) => {
                        depth += 1;
                    }
                    Some(TokenKind::Symbol(
                        Symbol::RightParen | Symbol::RightBracket | Symbol::RightBrace,
                    )) => {
                        depth -= 1;
                        if depth < 0 {
                            return Err(malformed(end, "unbalanced `quant #inject` clause"));
                        }
                    }
                    Some(TokenKind::Symbol(Symbol::Semicolon)) if depth == 0 => break,
                    _ => {}
                }
                end += 1;
            }
            if end == start
                || !["requires", "ensures", "quant"]
                    .iter()
                    .any(|introducer| is_word(&tokens, start, introducer))
            {
                return Err(malformed(
                    start,
                    "`quant #inject` takes one `requires`, `ensures` or `quant` clause",
                ));
            }
            let text = source[tokens[start].span.start..tokens[end - 1].span.end].to_owned();
            Ok((ContractInjection::Clause(text), end + 1))
        };
    let is_injection = |cursor: usize| {
        is_word(&tokens, cursor, "quant")
            && is_symbol(&tokens, cursor + 1, Symbol::Hash)
            && (is_word(&tokens, cursor + 2, "note") || is_word(&tokens, cursor + 2, "inject"))
    };
    let mut depth = 0_i64;
    let mut index = 3;
    while index < tokens.len() {
        match &tokens[index].kind {
            TokenKind::Symbol(Symbol::LeftBrace | Symbol::LeftParen | Symbol::LeftBracket) => {
                depth += 1;
                index += 1;
            }
            TokenKind::Symbol(Symbol::RightBrace | Symbol::RightParen | Symbol::RightBracket) => {
                depth -= 1;
                index += 1;
            }
            TokenKind::Word(w) if w == "trait" && starts_form(&tokens, index) => {
                if depth != 0 {
                    return Err(malformed(index, "a `trait` item stands at the top level"));
                }
                let start = index;
                let name = word(index + 1, "a trait name")?;
                let (params, colon) = if is_symbol(&tokens, index + 2, Symbol::Less) {
                    angle_list(&tokens, source, index + 2)?
                } else {
                    (Vec::new(), index + 2)
                };
                expect(colon, Symbol::Colon, "`:` after the trait name")?;
                let capability = word(colon + 1, "the capability the trait refines")?;
                expect(
                    colon + 2,
                    Symbol::LeftBrace,
                    "`{` opening the trait's items",
                )?;
                let mut cursor = colon + 3;
                let mut items = Vec::new();
                let mut injections = Vec::new();
                let mut overwritable = false;
                let mut sealed = false;
                loop {
                    if is_symbol(&tokens, cursor, Symbol::RightBrace) {
                        if overwritable || sealed {
                            return Err(malformed(
                                cursor,
                                "an item attribute must precede the item it marks",
                            ));
                        }
                        break;
                    }
                    if is_injection(cursor) {
                        if overwritable || sealed {
                            return Err(malformed(
                                cursor,
                                "an item attribute marks an item, not an injection",
                            ));
                        }
                        let (injected, next) = injection(cursor)?;
                        injections.push(injected);
                        cursor = next;
                        continue;
                    }
                    if is_symbol(&tokens, cursor, Symbol::LeftBracket)
                        && is_symbol(&tokens, cursor + 1, Symbol::LeftBracket)
                    {
                        let well_formed = is_word(&tokens, cursor + 2, "quant")
                            && is_symbol(&tokens, cursor + 3, Symbol::Hash)
                            && is_symbol(&tokens, cursor + 5, Symbol::RightBracket)
                            && is_symbol(&tokens, cursor + 6, Symbol::RightBracket);
                        let flag = match word_at(&tokens, cursor + 4) {
                            Some("overwritable") if well_formed => &mut overwritable,
                            Some("sealed") if well_formed => &mut sealed,
                            _ => {
                                return Err(malformed(
                                    cursor,
                                    "a bracketed trait item attribute is `[[ quant #overwritable ]]` \
                                     or `[[ quant #sealed ]]`",
                                ));
                            }
                        };
                        if *flag {
                            return Err(malformed(cursor, "an item attribute marks one item once"));
                        }
                        *flag = true;
                        cursor += 7;
                        continue;
                    }
                    if is_word(&tokens, cursor, "quant") {
                        let well_formed = is_symbol(&tokens, cursor + 1, Symbol::Hash)
                            && is_symbol(&tokens, cursor + 3, Symbol::Semicolon);
                        let flag = match word_at(&tokens, cursor + 2) {
                            Some("overwritable") if well_formed => &mut overwritable,
                            Some("sealed") if well_formed => &mut sealed,
                            _ => {
                                return Err(malformed(
                                    cursor,
                                    "a trait item's attributes are `quant #overwritable;` and \
                                     `quant #sealed;`",
                                ));
                            }
                        };
                        if *flag {
                            return Err(malformed(cursor, "an item attribute marks one item once"));
                        }
                        *flag = true;
                        cursor += 4;
                        continue;
                    }
                    let item = word(cursor, "a trait item `NAME: KIND [= DEFAULT];` or `}`")?;
                    expect(cursor + 1, Symbol::Colon, "`:` after the item name")?;
                    let kind = word(cursor + 2, "the item's kind")?;
                    let (default, next) = if is_symbol(&tokens, cursor + 3, Symbol::Equal) {
                        let (val, after) = item_value(&tokens, cursor + 4, "a default value")?;
                        (Some(val), after)
                    } else {
                        (None, cursor + 3)
                    };
                    expect(next, Symbol::Semicolon, "`;` after the trait item")?;
                    items.push(ContractTraitItem {
                        name: item,
                        kind,
                        default,
                        overwritable,
                        sealed,
                    });
                    overwritable = false;
                    sealed = false;
                    cursor = next + 1;
                }
                expect(cursor + 1, Symbol::Semicolon, "`;` after the trait's `}`")?;
                result.traits.push(ContractTraitDecl {
                    span: Span {
                        start: tokens[start].span.start,
                        end: tokens[cursor + 1].span.end,
                    },
                    name,
                    params,
                    capability,
                    items,
                    injections,
                });
                index = cursor + 2;
            }
            TokenKind::Word(w) if w == "impl" && starts_form(&tokens, index) => {
                if depth != 0 {
                    return Err(malformed(index, "an `impl` item stands at the top level"));
                }
                let start = index;
                let (generics, head) = if is_symbol(&tokens, index + 1, Symbol::Less) {
                    angle_list(&tokens, source, index + 1)?
                } else {
                    (Vec::new(), index + 1)
                };
                let (namespace, trait_name, after) =
                    if is_symbol(&tokens, head + 1, Symbol::ColonColon) {
                        (
                            Some(word(head, "a namespace")?),
                            word(head + 2, "a trait name")?,
                            head + 3,
                        )
                    } else {
                        (None, word(head, "a trait name")?, head + 1)
                    };
                let (trait_args, after) = if is_symbol(&tokens, after, Symbol::Less) {
                    angle_list(&tokens, source, after)?
                } else {
                    (Vec::new(), after)
                };
                if !is_word(&tokens, after, "for") {
                    return Err(malformed(after, "expected `for` after the impl's trait"));
                }
                // `after` is the `for`. A type target is every token up to
                // the impl's `{`.
                let (target, open) = if is_word(&tokens, after + 1, "type") {
                    let mut open = after + 2;
                    while open < tokens.len() && !is_symbol(&tokens, open, Symbol::LeftBrace) {
                        open += 1;
                    }
                    if open == after + 2 || open >= tokens.len() {
                        return Err(malformed(after + 2, "expected a type after `for type`"));
                    }
                    let text =
                        source[tokens[after + 2].span.start..tokens[open - 1].span.end].to_owned();
                    (ContractImplTarget::Type(text), open)
                } else {
                    (
                        ContractImplTarget::Function(word(
                            after + 1,
                            "the function (or `type TYPE`) the impl binds",
                        )?),
                        after + 2,
                    )
                };
                expect(open, Symbol::LeftBrace, "`{` opening the impl's items")?;
                let mut cursor = open + 1;
                let mut items = Vec::new();
                let mut injections = Vec::new();
                let mut sealed = false;
                let mut witness = None;
                let mut role = None;
                while !is_symbol(&tokens, cursor, Symbol::RightBrace) {
                    if is_injection(cursor) && !sealed {
                        let (injected, next) = injection(cursor)?;
                        injections.push(injected);
                        cursor = next;
                        continue;
                    }
                    // Card R131-CONST-REFINES-MUT: `quant #witness THEOREM;`
                    // and `quant #role ROLE;`, each at most once.
                    if !sealed
                        && is_word(&tokens, cursor, "quant")
                        && is_symbol(&tokens, cursor + 1, Symbol::Hash)
                        && (is_word(&tokens, cursor + 2, "witness")
                            || is_word(&tokens, cursor + 2, "role"))
                    {
                        let slot = if is_word(&tokens, cursor + 2, "witness") {
                            &mut witness
                        } else {
                            &mut role
                        };
                        let value = word(cursor + 3, "one word after `quant #witness` or `#role`")?;
                        expect(cursor + 4, Symbol::Semicolon, "`;` after the attribute")?;
                        if slot.replace(value).is_some() {
                            return Err(malformed(
                                cursor,
                                "an impl states `quant #witness` and `quant #role` at most once \
                                 each",
                            ));
                        }
                        cursor += 5;
                        continue;
                    }
                    if is_symbol(&tokens, cursor, Symbol::LeftBracket)
                        && is_symbol(&tokens, cursor + 1, Symbol::LeftBracket)
                    {
                        if sealed
                            || !(is_word(&tokens, cursor + 2, "quant")
                                && is_symbol(&tokens, cursor + 3, Symbol::Hash)
                                && is_word(&tokens, cursor + 4, "sealed")
                                && is_symbol(&tokens, cursor + 5, Symbol::RightBracket)
                                && is_symbol(&tokens, cursor + 6, Symbol::RightBracket))
                        {
                            return Err(malformed(
                                cursor,
                                "an impl item's only bracketed attribute is `[[ quant #sealed ]]`, \
                                 once, before the item",
                            ));
                        }
                        sealed = true;
                        cursor += 7;
                        continue;
                    }
                    if is_word(&tokens, cursor, "quant") {
                        if sealed
                            || !(is_symbol(&tokens, cursor + 1, Symbol::Hash)
                                && is_word(&tokens, cursor + 2, "sealed")
                                && is_symbol(&tokens, cursor + 3, Symbol::Semicolon))
                        {
                            return Err(malformed(
                                cursor,
                                "an impl item's only attribute is `quant #sealed;`, once, \
                                 before the item",
                            ));
                        }
                        sealed = true;
                        cursor += 4;
                        continue;
                    }
                    let item = word(cursor, "an impl item `NAME = VALUE;`, an injection or `}`")?;
                    expect(cursor + 1, Symbol::Equal, "`=` after the impl item name")?;
                    let (value, after) = item_value(&tokens, cursor + 2, "an item value")?;
                    expect(after, Symbol::Semicolon, "`;` after the impl item")?;
                    items.push(ContractImplItem {
                        name: item,
                        value,
                        sealed,
                    });
                    sealed = false;
                    cursor = after + 1;
                }
                if sealed {
                    return Err(malformed(
                        cursor,
                        "`quant #sealed;` must precede the item it marks",
                    ));
                }
                expect(cursor + 1, Symbol::Semicolon, "`;` after the impl's `}`")?;
                result.impls.push(ContractImplDecl {
                    span: Span {
                        start: tokens[start].span.start,
                        end: tokens[cursor + 1].span.end,
                    },
                    namespace,
                    trait_name,
                    generics,
                    trait_args,
                    target,
                    witness,
                    role,
                    items,
                    injections,
                });
                index = cursor + 2;
            }
            TokenKind::Word(w) if w == "quant" && starts_form(&tokens, index) => {
                let attribute = word_at(&tokens, index + 2).unwrap_or_default();
                if attribute == "use" {
                    // Card R131-CONST-REFINES-MUT: `quant #use TRAIT;` at
                    // module scope.
                    if depth != 0 {
                        return Err(malformed(
                            index,
                            "`quant #use TRAIT;` stands at module scope, after the `#include` \
                             directives",
                        ));
                    }
                    let trait_name = word(index + 3, "the trait a `#use` enables")?;
                    expect(index + 4, Symbol::Semicolon, "`;` after `quant #use TRAIT`")?;
                    result.uses.push(ContractUseSite {
                        span: Span {
                            start: tokens[index].span.start,
                            end: tokens[index + 4].span.end,
                        },
                        trait_name,
                    });
                    index += 5;
                    continue;
                }
                if attribute != "via" {
                    return Err(malformed(
                        index,
                        "`quant #overwritable`, `#sealed`, `#note`, `#inject`, `#witness` and \
                         `#role` stand in a `trait` or an `impl`, nowhere else",
                    ));
                }
                if depth < 1 {
                    return Err(malformed(
                        index,
                        "`quant #via TRAIT;` is a clause of a declaration's contract",
                    ));
                }
                let first = word(index + 3, "the trait a `#via` clause binds")?;
                let (namespace, trait_name, last) =
                    if is_symbol(&tokens, index + 4, Symbol::ColonColon) {
                        (Some(first), word(index + 5, "a trait name")?, index + 5)
                    } else {
                        (None, first, index + 3)
                    };
                expect(last + 1, Symbol::Semicolon, "`;` after `quant #via TRAIT`")?;
                result.vias.push(ContractViaSite {
                    span: Span {
                        start: tokens[index].span.start,
                        end: tokens[last + 1].span.end,
                    },
                    namespace,
                    trait_name,
                });
                index = last + 2;
            }
            _ => index += 1,
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODULE: &str = "module contract;
trait T: resource_registration {
    owner: formal = config;
    quant #overwritable;
    list: field = inputs;
    teardown: function;
    quant #note \"every instance\";
};
impl T for f {
    quant #sealed;
    list = outputs;
    quant #inject ensures normal resource_borrowed(name);
};
impl T for type ptr<mut, u8> { };
extern fn f(config: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    quant #via T;
};
";

    #[test]
    fn reads_every_form() {
        let syntax = scan_contract_traits(MODULE).expect("well formed");
        assert_eq!(syntax.traits.len(), 1);
        let decl = &syntax.traits[0];
        assert!(MODULE[decl.span.start..].starts_with("trait T"));
        assert!(MODULE[decl.span.start..decl.span.end].ends_with("};"));
        let items = &decl.items;
        assert_eq!(items.len(), 3);
        assert!(!items[0].overwritable && items[1].overwritable && !items[2].overwritable);
        assert_eq!(items[2].default, None);
        assert_eq!(
            decl.injections,
            vec![ContractInjection::Note("every instance".into())]
        );
        assert_eq!(
            syntax.impls[0].items,
            vec![ContractImplItem {
                name: "list".into(),
                value: "outputs".into(),
                sealed: true,
            }]
        );
        assert_eq!(
            syntax.impls[0].injections,
            vec![ContractInjection::Clause(
                "ensures normal resource_borrowed(name)".into()
            )]
        );
        assert_eq!(
            syntax.impls[0].target,
            ContractImplTarget::Function("f".into())
        );
        assert_eq!(
            syntax.impls[1].target,
            ContractImplTarget::Type("ptr<mut, u8>".into())
        );
        assert_eq!(syntax.vias[0].written_trait(), "T");
    }

    #[test]
    fn refuses_malformed_forms() {
        for bad in [
            "module contract;\ntrait T: c { quant #overwritable; };\n",
            "module contract;\ntrait T: c { a: field = x y; };\n",
            "module contract;\nimpl T for f { a: x; };\n",
            "module contract;\nquant #via T;\n",
            "module contract;\nextern fn f() -> unit contract { quant #sealed; };\n",
            "module contract;\nimpl T for f { quant #sealed; };\n",
            "module contract;\nextern fn f() -> unit contract { quant #overwritable; };\n",
            "module contract;\nextern fn f() -> unit contract { quant #note \"x\"; };\n",
            "module contract;\nimpl T for f { quant #inject resource_borrowed(x); };\n",
            "module contract;\nimpl T for f { quant #note x; };\n",
            "trait T: c { };\n",
        ] {
            assert!(scan_contract_traits(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_bracketed_overwritable_sealed_and_signed_int_values() {
        let src = "\
module contract;
trait DelayedConsumeOnZero: quant_variant {
    subject: formal;
    [[ quant #overwritable ]]
    success_op: op = eq;
    [[ quant #overwritable ]]
    success_code: int = 0;
    success_fragment: fragment = none;
    failure_fragment: fragment = custody;
};
impl DelayedConsumeOnZero for qv_take {
    subject = p;
    [[ quant #sealed ]]
    success_code = -1;
};
extern fn qv_take(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
    quant #via DelayedConsumeOnZero;
};
";
        let syntax = scan_contract_traits(src).expect("bracketed attribute syntax parses");
        assert_eq!(syntax.traits.len(), 1);
        let items = &syntax.traits[0].items;
        assert_eq!(items.len(), 5);
        assert!(!items[0].overwritable && items[0].default.is_none());
        assert!(items[1].overwritable && items[1].default.as_deref() == Some("eq"));
        assert!(items[2].overwritable && items[2].default.as_deref() == Some("0"));
        assert!(!items[3].overwritable && !items[4].overwritable);
        assert_eq!(
            syntax.impls[0].items,
            vec![
                ContractImplItem {
                    name: "subject".into(),
                    value: "p".into(),
                    sealed: false,
                },
                ContractImplItem {
                    name: "success_code".into(),
                    value: "-1".into(),
                    sealed: true,
                },
            ]
        );
    }

    #[test]
    fn refuses_malformed_bracketed_attributes() {
        for bad in [
            "module contract;\ntrait T: c { [[ quant #overwritable ]] };\n",
            "module contract;\ntrait T: c { [[ quant #bogus ]] a: field = x; };\n",
            "module contract;\ntrait T: c { [[ quant #overwritable ]] [[ quant #overwritable ]] a: field = x; };\n",
            "module contract;\ntrait T: c { [[ quant #overwritable ]] quant #note \"n\"; };\n",
            "module contract;\nimpl T for f { [[ quant #overwritable ]] a = x; };\n",
            "module contract;\nimpl T for f { [[ quant #sealed ]] };\n",
        ] {
            assert!(scan_contract_traits(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn no_form_no_syntax() {
        assert!(!contains_contract_trait_syntax(
            "module contract;\nextern fn impl(trait: ptr<mut, u8>) -> unit contract { };\n"
        ));
    }
}
