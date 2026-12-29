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

//! The one reader of the declaration parts that no execution route reads
//! (follow-up `SOURCE-DECLARATION-BODY-TOKENS-UNREAD`, row R07): a constant, a
//! type alias, the bodies of an error type and a resource type, an extern
//! function's clauses, the separators of a parameter list, and what stands
//! between `if` and its condition. Follow-up `SOURCE-STATEMENT-HEAD-TOKENS-UNREAD`
//! adds the statement heads, from the first token after the keywords; one
//! `Body` is a statement's whole body, so what follows it is no part of it.
//!
//! The parser used to look for one symbol or word it needed and to skip the
//! rest, so `const C: i32 7 7 = 0;` compiled. Here an item is either asked for
//! by a [`Want`] or refused at its own index. `QCore.DeclarationBody` is the
//! same table, and shared vectors compare the two. This reads forms, not
//! meanings: whether a name is declared or a type exists is not decided here.

use crate::lexer::{Symbol, TokenKind};

/// One token of a declaration, or one group that has a reader of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    /// A word with no part of its own in these forms.
    Word,
    Member(Member),
    Noexcept,
    Use,
    Effects,
    Contract,
    Fn,
    Integer,
    /// A float, string or character literal.
    Literal,
    /// A whole `quant<…>` type, read by `crate::quant_index`.
    Quant,
    /// A whole `{ … }` contract block, read by the contract reader.
    Block,
    /// A whole `{ … }` body of a statement, read by `SourceParser::block`.
    Body,
    /// A whole `spawn` or `join` expression with its `?`, read by
    /// `frontend_tasks`.
    Task,
    As,
    Epoch,
    In,
    Share,
    Under,
    Dot,
    Colon,
    Equals,
    Semicolon,
    Comma,
    Less,
    Greater,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Ampersand,
    Star,
    Minus,
    Bang,
    Arrow,
    Apostrophe,
    /// Any other binary operator.
    Operator,
    Other,
}

impl Item {
    /// The item of one token. `Quant`, `Block`, `Body` and `Task` are groups
    /// the caller finds.
    pub(crate) fn of(token: &TokenKind) -> Self {
        let symbol = match token {
            TokenKind::Word(word) => {
                return match word.as_str() {
                    "repr" => Self::Member(Member::Repr),
                    "state" => Self::Member(Member::State),
                    "footprint" => Self::Member(Member::Footprint),
                    "destructor" => Self::Member(Member::Destructor),
                    "copy" => Self::Member(Member::Copy),
                    "move" => Self::Member(Member::Move),
                    "noexcept" => Self::Noexcept,
                    "use" => Self::Use,
                    "effects" => Self::Effects,
                    "contract" => Self::Contract,
                    "fn" => Self::Fn,
                    "as" => Self::As,
                    "epoch" => Self::Epoch,
                    "in" => Self::In,
                    "share" => Self::Share,
                    "under" => Self::Under,
                    _ => Self::Word,
                };
            }
            TokenKind::Integer(_) => return Self::Integer,
            TokenKind::Float(_) | TokenKind::StringLiteral(_) | TokenKind::CharLiteral(_) => {
                return Self::Literal;
            }
            TokenKind::Symbol(symbol) => symbol,
            TokenKind::Eof => return Self::Other,
        };
        match symbol {
            Symbol::Colon => Self::Colon,
            Symbol::Equal => Self::Equals,
            Symbol::Semicolon => Self::Semicolon,
            Symbol::Comma => Self::Comma,
            Symbol::Dot => Self::Dot,
            Symbol::Less => Self::Less,
            Symbol::Greater => Self::Greater,
            Symbol::LeftParen => Self::LeftParen,
            Symbol::RightParen => Self::RightParen,
            Symbol::LeftBrace => Self::LeftBrace,
            Symbol::RightBrace => Self::RightBrace,
            Symbol::LeftBracket => Self::LeftBracket,
            Symbol::RightBracket => Self::RightBracket,
            Symbol::Ampersand => Self::Ampersand,
            Symbol::Star => Self::Star,
            Symbol::Minus => Self::Minus,
            Symbol::Bang => Self::Bang,
            Symbol::Arrow => Self::Arrow,
            Symbol::Apostrophe => Self::Apostrophe,
            Symbol::Plus
            | Symbol::Slash
            | Symbol::Percent
            | Symbol::Caret
            | Symbol::Pipe
            | Symbol::PipePipe
            | Symbol::AndAnd
            | Symbol::EqualEqual
            | Symbol::NotEqual
            | Symbol::LessEqual
            | Symbol::GreaterEqual => Self::Operator,
            _ => Self::Other,
        }
    }
}

/// The members of a resource type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Member {
    Repr,
    State,
    Footprint,
    Destructor,
    Copy,
    Move,
}

/// The members of a resource type that were read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Seen(u8);

impl Seen {
    fn has(self, member: Member) -> bool {
        self.0 & (1 << member as u8) != 0
    }

    fn with(self, member: Member) -> Self {
        Self(self.0 | (1 << member as u8))
    }

    /// The first required member that was not read.
    fn missing(self) -> Option<&'static str> {
        [
            (Member::Repr, "repr"),
            (Member::Footprint, "footprint"),
            (Member::Destructor, "destructor"),
        ]
        .into_iter()
        .find(|(member, _)| !self.has(*member))
        .map(|(_, name)| name)
    }
}

/// What the reader asks for next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    /// Exactly this item.
    One(Item),
    Name,
    Type,
    /// `<…>` after a type's name, if written.
    Arguments,
    Argument,
    ArgumentsEnd,
    /// The names of an error set, up to `}`.
    NamesEnd,
    /// The types of a tuple or a function type, up to `)`.
    Types,
    TypesEnd,
    /// A constant's value: literals and names joined by operators.
    Value,
    ValueEnd,
    /// The variants of an error type, up to `}`.
    Variants,
    VariantEnd,
    Payload,
    PayloadTypes,
    PayloadTypesEnd,
    /// `use GRADE` after a payload's type, if written.
    Usage,
    Grade,
    Fields,
    FieldsEnd,
    /// The members of a resource type, up to `}`.
    Members(Seen),
    MemberEnd(Seen),
    /// `:` or `=` between a member and its value.
    Separator,
    Footprint,
    /// The axes of a footprint, up to `}`.
    Axes,
    AxesEnd,
    /// An integer or a name.
    Amount,
    /// `noexcept`, if written.
    Noexcept,
    /// The clauses an extern function may still have, up to `;`.
    Clauses {
        effects: bool,
        contract: bool,
    },
    /// The effects of a row, up to `}`.
    Effects,
    EffectsEnd,
    /// Parameters, up to `)`; one `Word` stands for a whole parameter.
    Parameters,
    ParametersEnd,
    /// The word a statement begins with.
    Statement,
    /// `.NAME`, any number of times.
    Path,
    /// `NAME` and its `Path`, if written.
    Place,
    /// `epoch`, or `under` or `share` and the `ScopeWords` after it, if written.
    ScopeClause,
    /// Names and integers; `crate::source_mutex`, the one route that gives them
    /// a meaning, counts them.
    ScopeWords,
    /// A loop's bound: a name, or an integer with or without a `-`.
    Bound,
}

/// The forms, each from its first item after what the parser read before.
pub(crate) const CONSTANT: &[Want] = &[
    Want::One(Item::Colon),
    Want::Type,
    Want::One(Item::Equals),
    Want::Value,
    Want::One(Item::Semicolon),
];
pub(crate) const ALIAS: &[Want] = &[
    Want::One(Item::Equals),
    Want::Type,
    Want::One(Item::Semicolon),
];
pub(crate) const ERROR: &[Want] = &[Want::One(Item::LeftBrace), Want::Variants];
pub(crate) const RESOURCE: &[Want] = &[Want::One(Item::LeftBrace), Want::Members(Seen(0))];
/// After the result type of an `extern fn`.
pub(crate) const EXTERN_TAIL: &[Want] = &[Want::Clauses {
    effects: true,
    contract: true,
}];
/// One type expression, read to its end (follow-up `SOURCE-CONTRACT-SIGNATURE-TYPES-UNREAD`).
pub(crate) const TYPE: &[Want] = &[Want::Type];
pub(crate) const PARAMETERS: &[Want] = &[Want::One(Item::LeftParen), Want::Parameters];
/// After the word `if`.
pub(crate) const CONDITION: &[Want] = &[Want::One(Item::LeftParen)];
/// The first token of a statement that no keyword or bracket opens.
pub(crate) const STATEMENT: &[Want] = &[Want::Statement];
/// After `drop`.
pub(crate) const DROP: &[Want] = &[Want::Name, Want::Path, Want::One(Item::Semicolon)];
/// After `move`; an epoch plan's capture clause is `move;`.
pub(crate) const MOVE: &[Want] = &[Want::Place, Want::One(Item::Semicolon)];
/// After `discharge`.
pub(crate) const DISCHARGE: &[Want] = &[Want::Name, Want::One(Item::Semicolon)];
/// After `unsafe`.
pub(crate) const BODY: &[Want] = &[Want::One(Item::Body)];
/// After `error region`; the `catch` clauses are statements' parts of their own.
pub(crate) const REGION: &[Want] = &[Want::Name, Want::One(Item::Body)];
/// After `thread scope`. Which clause a scope may have is each route's to decide.
pub(crate) const SCOPE: &[Want] = &[Want::Name, Want::ScopeClause, Want::One(Item::Body)];
/// After `with lock`.
pub(crate) const LOCK: &[Want] = &[
    Want::Name,
    Want::One(Item::As),
    Want::Name,
    Want::One(Item::Body),
];
/// After `for`. Which bounds a loop may have is `crate::source_loop`'s to decide.
pub(crate) const LOOP: &[Want] = &[
    Want::Name,
    Want::One(Item::In),
    Want::Bound,
    Want::One(Item::Dot),
    Want::One(Item::Dot),
    Want::Bound,
    Want::One(Item::Body),
];
/// After `let`, on a route whose locals are all task results.
pub(crate) const TASK_LOCAL: &[Want] = &[
    Want::Name,
    Want::One(Item::Equals),
    Want::One(Item::Task),
    Want::One(Item::Semicolon),
];

/// What one item does to the innermost want.
enum Step {
    /// The item is read, and these are wanted next.
    Take(Vec<Want>),
    /// The optional part is not written; the item goes to the next want.
    Skip,
    Refuse,
}

fn is_name(item: Item) -> bool {
    matches!(
        item,
        Item::Word
            | Item::Member(_)
            | Item::Noexcept
            | Item::Use
            | Item::Effects
            | Item::Contract
            | Item::As
            | Item::Epoch
            | Item::In
            | Item::Share
            | Item::Under
    )
}

/// The items that may begin a type.
fn type_step(item: Item) -> Option<Vec<Want>> {
    Some(match item {
        Item::Ampersand | Item::Star => vec![Want::Type],
        Item::Bang | Item::Quant => vec![],
        Item::Fn => vec![
            Want::One(Item::LeftParen),
            Want::Types,
            Want::One(Item::Arrow),
            Want::Type,
        ],
        Item::LeftParen => vec![Want::Types],
        Item::LeftBracket => vec![Want::Type, Want::One(Item::RightBracket)],
        _ if is_name(item) => vec![Want::Arguments],
        _ => return None,
    })
}

fn step(want: Want, item: Item) -> Step {
    use Item as I;
    use Step::{Refuse, Skip, Take};
    use Want as W;
    let type_then = |rest: &[Want]| match type_step(item) {
        Some(mut next) => {
            next.extend_from_slice(rest);
            Take(next)
        }
        None => Refuse,
    };
    match (want, item) {
        (W::One(expected), _) if expected == item => Take(vec![]),
        (W::Name, _) if is_name(item) => Take(vec![]),

        (W::Type, _) => type_then(&[]),
        (W::Arguments, I::Less) => Take(vec![W::Argument, W::ArgumentsEnd]),
        (W::Arguments, _) => Skip,
        (W::Argument, I::Integer) => Take(vec![]),
        (W::Argument, I::Apostrophe) => Take(vec![W::Name]),
        (W::Argument, I::LeftBrace) => Take(vec![W::Name, W::NamesEnd]),
        (W::Argument, _) => type_then(&[]),
        (W::ArgumentsEnd, I::Comma) => Take(vec![W::Argument, W::ArgumentsEnd]),
        (W::ArgumentsEnd, I::Greater) => Take(vec![]),
        (W::NamesEnd, I::Comma) => Take(vec![W::Name, W::NamesEnd]),
        (W::NamesEnd, I::RightBrace) => Take(vec![]),
        (W::Types, I::RightParen) => Take(vec![]),
        (W::Types, _) => type_then(&[W::TypesEnd]),
        (W::TypesEnd, I::Comma) => Take(vec![W::Type, W::TypesEnd]),
        (W::TypesEnd, I::RightParen) => Take(vec![]),

        (W::Value, I::Minus | I::Bang) => Take(vec![W::Value]),
        (W::Value, I::Integer | I::Literal) => Take(vec![W::ValueEnd]),
        (W::Value, I::LeftParen) => Take(vec![W::Value, W::One(I::RightParen), W::ValueEnd]),
        (W::Value, _) if is_name(item) => Take(vec![W::ValueEnd]),
        (W::ValueEnd, I::Operator | I::Minus | I::Star | I::Ampersand | I::Less | I::Greater) => {
            Take(vec![W::Value])
        }
        (W::ValueEnd, _) => Skip,

        (W::Variants, I::RightBrace) => Take(vec![]),
        (W::Variants, _) if is_name(item) => Take(vec![W::Payload, W::VariantEnd]),
        (W::VariantEnd, I::Semicolon) => Take(vec![W::Variants]),
        (W::VariantEnd, I::RightBrace) => Take(vec![]),
        (W::Payload, I::LeftParen) => Take(vec![W::PayloadTypes]),
        (W::Payload, I::LeftBrace) => Take(vec![W::Fields]),
        (W::Payload, _) => Skip,
        (W::PayloadTypes, I::RightParen) => Take(vec![]),
        (W::PayloadTypes, _) => type_then(&[W::Usage, W::PayloadTypesEnd]),
        (W::PayloadTypesEnd, I::Comma) => Take(vec![W::Type, W::Usage, W::PayloadTypesEnd]),
        (W::PayloadTypesEnd, I::RightParen) => Take(vec![]),
        (W::Usage, I::Use) => Take(vec![W::Grade]),
        (W::Usage, _) => Skip,
        (W::Grade | W::Amount, I::Integer) => Take(vec![]),
        (W::Grade | W::Amount, _) if is_name(item) => Take(vec![]),
        (W::Fields, I::RightBrace) => Take(vec![]),
        (W::Fields, _) if is_name(item) => Take(vec![W::One(I::Colon), W::Type, W::FieldsEnd]),
        (W::FieldsEnd, I::Comma) => Take(vec![W::Fields]),
        (W::FieldsEnd, I::RightBrace) => Take(vec![]),

        (W::Members(seen), I::Member(member)) if !seen.has(member) => {
            let mut next = vec![W::Separator];
            next.extend_from_slice(match member {
                Member::Repr => &[W::Type],
                Member::Footprint => &[W::Footprint],
                Member::Destructor => &[W::Name, W::Noexcept],
                Member::State | Member::Copy | Member::Move => &[W::Name],
            });
            next.push(W::MemberEnd(seen.with(member)));
            Take(next)
        }
        (W::MemberEnd(seen), I::Semicolon) => Take(vec![W::Members(seen)]),
        (W::Members(seen) | W::MemberEnd(seen), I::RightBrace) if seen.missing().is_none() => {
            Take(vec![])
        }
        (W::Separator, I::Colon | I::Equals) => Take(vec![]),
        (W::Footprint, I::LeftBrace) => Take(vec![W::Axes]),
        (W::Footprint, _) if is_name(item) => Take(vec![]),
        (W::Axes, _) if is_name(item) => Take(vec![W::One(I::Equals), W::Amount, W::AxesEnd]),
        (W::AxesEnd, I::Comma) => Take(vec![W::Axes]),
        (W::AxesEnd, I::RightBrace) => Take(vec![]),
        (W::Noexcept, I::Noexcept) => Take(vec![]),
        (W::Noexcept, _) => Skip,

        (W::Clauses { .. }, I::Semicolon) => Take(vec![]),
        (
            W::Clauses {
                effects: true,
                contract,
            },
            I::Effects,
        ) => Take(vec![
            W::One(I::LeftBrace),
            W::Effects,
            W::Clauses {
                effects: false,
                contract,
            },
        ]),
        (
            W::Clauses {
                effects,
                contract: true,
            },
            I::Contract,
        ) => Take(vec![
            W::One(I::Block),
            W::Clauses {
                effects,
                contract: false,
            },
        ]),
        (W::Effects, I::RightBrace) => Take(vec![]),
        (W::Effects, _) if is_name(item) => Take(vec![W::Arguments, W::EffectsEnd]),
        (W::EffectsEnd, I::Comma) => Take(vec![W::Effects]),
        (W::EffectsEnd, I::RightBrace) => Take(vec![]),

        (W::Parameters, I::RightParen) => Take(vec![]),
        (W::Parameters, I::Word) => Take(vec![W::ParametersEnd]),
        (W::ParametersEnd, I::Comma) => Take(vec![W::Parameters]),
        (W::ParametersEnd, I::RightParen) => Take(vec![]),

        (W::Statement, _) if is_name(item) => Take(vec![]),
        (W::Place, _) if is_name(item) => Take(vec![W::Path]),
        (W::Place, _) => Skip,
        (W::Path, I::Dot) => Take(vec![W::Name, W::Path]),
        (W::Path, _) => Skip,
        (W::ScopeClause, I::Epoch) => Take(vec![]),
        (W::ScopeClause, I::Under | I::Share) => Take(vec![W::ScopeWords]),
        (W::ScopeClause, _) => Skip,
        (W::ScopeWords, I::Integer) => Take(vec![W::ScopeWords]),
        (W::ScopeWords, _) if is_name(item) => Take(vec![W::ScopeWords]),
        (W::ScopeWords, _) => Skip,
        (W::Bound, I::Integer) => Take(vec![]),
        (W::Bound, I::Minus) => Take(vec![W::One(I::Integer)]),
        (W::Bound, _) if is_name(item) => Take(vec![]),
        _ => Refuse,
    }
}

/// Why an item is refused.
fn refusal(want: Want, found: Item) -> String {
    let expected = match want {
        Want::Members(seen) | Want::MemberEnd(seen)
            if found == Item::RightBrace
                && let Some(member) = seen.missing() =>
        {
            return format!("resource type requires `{member}` member");
        }
        Want::Clauses { effects: false, .. } if found == Item::Effects => {
            return "function has more than one effects block".to_owned();
        }
        Want::Clauses {
            contract: false, ..
        } if found == Item::Contract => {
            return "function has more than one contract block".to_owned();
        }
        Want::One(Item::Block) => return "function contract requires a block".to_owned(),
        Want::Members(_) => "a resource member not yet written or `}`",
        Want::MemberEnd(_) => "`;` after the resource member",
        Want::One(Item::Colon) => "`:`",
        Want::One(Item::Equals) => "`=`",
        Want::One(Item::Semicolon) => "`;`",
        Want::One(Item::LeftParen) => "`(`",
        Want::One(Item::RightParen) => "`)`",
        Want::One(Item::LeftBrace) => "`{`",
        Want::One(Item::RightBracket) => "`]`",
        Want::One(Item::Arrow) => "`->`",
        Want::Name => "a name",
        Want::Type | Want::Types | Want::PayloadTypes => "a type",
        Want::Argument => "a type argument",
        Want::ArgumentsEnd => "`,` or `>`",
        Want::TypesEnd | Want::PayloadTypesEnd | Want::ParametersEnd => "`,` or `)`",
        Want::NamesEnd | Want::FieldsEnd | Want::AxesEnd | Want::EffectsEnd => "`,` or `}`",
        Want::Value => "a value",
        Want::Variants => "an error variant or `}`",
        Want::VariantEnd => "`;` after the error variant",
        Want::Grade => "a usage grade",
        Want::Fields => "a field or `}`",
        Want::Separator => "`:` or `=`",
        Want::Footprint => "a footprint",
        Want::Axes => "a footprint axis",
        Want::Amount => "an amount",
        Want::Clauses { .. } => "one `effects { … }`, one `contract { … }` or `;`",
        Want::Effects => "an effect or `}`",
        Want::Parameters => "a parameter",
        Want::One(Item::Body) => "the block `{ … }` of this statement",
        Want::One(Item::Task) => "a `spawn` or `join` expression",
        Want::One(Item::As) => "`as`",
        Want::One(Item::In) => "`in`",
        Want::One(Item::Integer) => "an integer",
        Want::One(Item::Dot) => "`..`",
        Want::Statement => "a statement",
        Want::Bound => "a loop bound",
        // Optional parts never refuse; the other items are never wanted alone.
        Want::One(_)
        | Want::Arguments
        | Want::ValueEnd
        | Want::Payload
        | Want::Usage
        | Want::Noexcept
        | Want::Place
        | Want::Path
        | Want::ScopeClause
        | Want::ScopeWords => "another token",
    };
    format!("expected {expected}")
}

impl Want {
    /// Whether this part may be absent at the end of a bounded slice.
    fn is_optional(self) -> bool {
        matches!(
            self,
            Self::Arguments
                | Self::ValueEnd
                | Self::Payload
                | Self::Usage
                | Self::Noexcept
                | Self::Place
                | Self::Path
                | Self::ScopeClause
                | Self::ScopeWords
        )
    }
}

/// Reads one form whose items start at `cursor`; the index after its last item,
/// or the index where it stops and what was expected there.
///
/// `item` classifies the item at an index, given what is wanted, and says where
/// the next one starts; it is `None` at the end of the file or bounded slice.
pub(crate) fn read<E>(
    form: &[Want],
    mut cursor: usize,
    mut item: impl FnMut(usize, Want) -> Result<Option<(Item, usize)>, E>,
    refuse: impl FnOnce(usize, String) -> E,
) -> Result<usize, E> {
    let mut wanted = form.iter().rev().copied().collect::<Vec<_>>();
    while let Some(want) = wanted.pop() {
        let Some((found, next)) = item(cursor, want)? else {
            if want.is_optional() {
                continue;
            }
            return Err(refuse(cursor, "the declaration is not finished".to_owned()));
        };
        match step(want, found) {
            Step::Take(more) => {
                wanted.extend(more.into_iter().rev());
                cursor = next;
            }
            Step::Skip => {}
            Step::Refuse => return Err(refuse(cursor, refusal(want, found))),
        }
    }
    Ok(cursor)
}
