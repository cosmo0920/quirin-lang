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

//! The value statement's source reader, shared by the extern, task, and buffer
//! routes (cards `W48-QR-SCALAR-TYPES-R3`, `W48-QR-SCALAR-TYPES-R4`,
//! `W48-QR-SCALAR-TYPES-R5`, and `W48-QR-VALUE-STATEMENT-EXPRESSIONS`).
//!
//! ```ebnf
//! value_expr = cmp_expr ;
//! cmp_expr   = add_expr [ ("==" | "!=" | "<" | "<=" | ">" | ">=") add_expr ] ;
//! add_expr   = mul_expr { ("+" | "-") mul_expr } ;
//! mul_expr   = cast_expr { ("*" | "/" | "%") cast_expr } ;
//! cast_expr  = unary_expr { "as" SCALAR } ;
//! unary_expr = "-", INTEGER | "-", FLOAT | "-", unary_expr | primary ;
//! primary    = "(", value_expr, ")" | NAME | INTEGER | FLOAT | "true" | "false" ;
//! ```
//!
//! Precedence and associativity match `source.scalar-calls.v1`: unary `-` binds
//! tightest, then `as TYPE` (left-associated, so `-x as u8` is `(-x) as u8`),
//! then `* / %` (left-associated), then `+ -` (left-associated), then
//! comparisons (non-chaining).
//!
//! Card `W48-QR-FLOATING-POINT`: a route that admits floats reads with
//! [`parse_value_expression_admitting_floats`], where an operand may also be
//! `["-"] FLOAT` and `as` may name `f32`/`f64`; [`parse_value_expression`]
//! reads integer and `bool` spellings only.

use crate::lexer::{Symbol, Token, TokenKind};
use qcore_core::scalar_floats::FloatLiteral;
use qcore_core::scalar_types::{Cmp, Op, ScalarType};

/// Maximum expression nesting depth accepted by the value-statement reader,
/// matching `source.scalar-calls.v1`.
const MAX_DEPTH: usize = 64;

/// Maximum operator/node count accepted in a single value-statement expression.
const MAX_NODES: usize = 1024;

/// One leaf operand as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueOperandSyntax<V> {
    Value(V),
    Integer(i128),
    Bool(bool),
    /// `["-"] FLOAT` (card `W48-QR-FLOATING-POINT`), read only on a route
    /// that admits floats.
    Float(FloatLiteral),
}

/// A value-statement expression as written (card
/// `W48-QR-VALUE-STATEMENT-EXPRESSIONS`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueExpressionSyntax<V> {
    Operand(ValueOperandSyntax<V>),
    Binary(Op, Box<Self>, Box<Self>),
    Compare(Cmp, Box<Self>, Box<Self>),
    Negate(Box<Self>),
    Convert(Box<Self>, ScalarType),
}

impl<V> ValueExpressionSyntax<V> {
    /// Whether any leaf operand is a float literal (card
    /// `W48-QR-FLOATING-POINT`), which only
    /// [`parse_value_expression_admitting_floats`] reads.
    pub fn has_float_literal(&self) -> bool {
        match self {
            Self::Operand(ValueOperandSyntax::Float(_)) => true,
            Self::Operand(_) => false,
            Self::Binary(_, a, b) | Self::Compare(_, a, b) => {
                a.has_float_literal() || b.has_float_literal()
            }
            Self::Negate(a) | Self::Convert(a, _) => a.has_float_literal(),
        }
    }
}

fn word(token: Option<&Token>) -> Option<&str> {
    match token.map(|token| &token.kind) {
        Some(TokenKind::Word(word)) => Some(word.as_str()),
        _ => None,
    }
}

fn symbol(token: Option<&Token>, expected: Symbol) -> bool {
    matches!(token.map(|token| &token.kind), Some(TokenKind::Symbol(found)) if *found == expected)
}

fn is_binary_or_as(token: Option<&Token>) -> bool {
    matches!(
        token.map(|token| &token.kind),
        Some(TokenKind::Symbol(
            Symbol::Plus
                | Symbol::Minus
                | Symbol::Star
                | Symbol::Slash
                | Symbol::Percent
                | Symbol::EqualEqual
                | Symbol::NotEqual
                | Symbol::Less
                | Symbol::LessEqual
                | Symbol::Greater
                | Symbol::GreaterEqual
        ))
    ) || word(token) == Some("as")
}

/// Whether `tokens` (the right-hand side of `let NAME = ...;`, including the
/// closing `;`) has the shape of a value expression rather than a bare literal,
/// bare name, call, index, field read, or record construction.
fn is_value_expression_shape(tokens: &[Token], floats: bool) -> bool {
    let Some(first) = tokens.first() else {
        return false;
    };
    match &first.kind {
        TokenKind::Symbol(Symbol::LeftParen) => true,
        TokenKind::Symbol(Symbol::Minus) => match tokens.get(1).map(|t| &t.kind) {
            Some(TokenKind::Integer(_)) => is_binary_or_as(tokens.get(2)),
            Some(TokenKind::Float(_)) if floats => is_binary_or_as(tokens.get(2)),
            Some(TokenKind::Symbol(Symbol::LeftParen | Symbol::Minus)) => true,
            Some(TokenKind::Word(name)) => {
                if matches!(name.as_str(), "true" | "false") {
                    is_binary_or_as(tokens.get(2))
                } else {
                    symbol(tokens.get(2), Symbol::Semicolon) || is_binary_or_as(tokens.get(2))
                }
            }
            _ => false,
        },
        TokenKind::Integer(_) | TokenKind::Word(_) => is_binary_or_as(tokens.get(1)),
        TokenKind::Float(_) if floats => is_binary_or_as(tokens.get(1)),
        _ => false,
    }
}

struct Parser<'a, V, F> {
    tokens: &'a [Token],
    at: usize,
    nodes: usize,
    lookup: F,
    floats: bool,
    _marker: std::marker::PhantomData<V>,
}

impl<'a, V, F: Fn(&str) -> Option<V>> Parser<'a, V, F> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.at)
    }

    fn take_symbol(&mut self, expected: Symbol) -> bool {
        if symbol(self.peek(), expected) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn bump_node(&mut self) -> Result<(), String> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err("value expression node bound exceeded".to_owned());
        }
        Ok(())
    }

    fn parse_integer(&mut self, negative: bool) -> Result<ValueExpressionSyntax<V>, String> {
        let Some(TokenKind::Integer(text)) = self.peek().map(|t| &t.kind) else {
            return Err("expected an integer literal".to_owned());
        };
        let value = text
            .parse::<i128>()
            .ok()
            .and_then(|n| if negative { n.checked_neg() } else { Some(n) })
            .ok_or_else(|| "integer literal outside every scalar type".to_owned())?;
        self.at += 1;
        self.bump_node()?;
        Ok(ValueExpressionSyntax::Operand(ValueOperandSyntax::Integer(
            value,
        )))
    }

    fn parse_float(&mut self, negative: bool) -> Result<ValueExpressionSyntax<V>, String> {
        let Some(TokenKind::Float(text)) = self.peek().map(|t| &t.kind) else {
            return Err("expected a float literal".to_owned());
        };
        let literal = FloatLiteral::read(text, negative)
            .ok_or_else(|| format!("`{text}` is not a valid float literal"))?;
        self.at += 1;
        self.bump_node()?;
        Ok(ValueExpressionSyntax::Operand(ValueOperandSyntax::Float(
            literal,
        )))
    }

    fn primary(&mut self, depth: usize) -> Result<ValueExpressionSyntax<V>, String> {
        if depth > MAX_DEPTH {
            return Err("value expression depth bound exceeded".to_owned());
        }
        if self.take_symbol(Symbol::LeftParen) {
            let inner = self.expression(0, depth + 1)?;
            if !self.take_symbol(Symbol::RightParen) {
                return Err("expected `)` to close parenthesized value expression".to_owned());
            }
            return Ok(inner);
        }
        match self.peek().map(|t| &t.kind) {
            Some(TokenKind::Integer(_)) => self.parse_integer(false),
            Some(TokenKind::Float(_)) if self.floats => self.parse_float(false),
            Some(TokenKind::Word(name)) => {
                let name = name.as_str();
                self.at += 1;
                self.bump_node()?;
                match name {
                    "true" => Ok(ValueExpressionSyntax::Operand(ValueOperandSyntax::Bool(
                        true,
                    ))),
                    "false" => Ok(ValueExpressionSyntax::Operand(ValueOperandSyntax::Bool(
                        false,
                    ))),
                    _ => match (self.lookup)(name) {
                        Some(value) => Ok(ValueExpressionSyntax::Operand(
                            ValueOperandSyntax::Value(value),
                        )),
                        None => Err(format!(
                            "`{name}` is not a bound scalar in this body; a value statement reads \
                             bound values, `true`/`false` and integer literals"
                        )),
                    },
                }
            }
            _ => Err(
                "a value statement's operator takes a bound value, `true`/`false`, a literal, or \
                 a parenthesized expression on each side"
                    .to_owned(),
            ),
        }
    }

    fn unary(&mut self, depth: usize) -> Result<ValueExpressionSyntax<V>, String> {
        if depth > MAX_DEPTH {
            return Err("value expression depth bound exceeded".to_owned());
        }
        if self.take_symbol(Symbol::Minus) {
            match self.peek().map(|t| &t.kind) {
                Some(TokenKind::Integer(_)) => return self.parse_integer(true),
                Some(TokenKind::Float(_)) if self.floats => return self.parse_float(true),
                _ => {
                    let inner = self.unary(depth + 1)?;
                    self.bump_node()?;
                    return Ok(ValueExpressionSyntax::Negate(Box::new(inner)));
                }
            }
        }
        self.primary(depth)
    }

    /// `unary {"as" SCALAR}`: binds tighter than every binary operator and
    /// looser than unary minus, so `-x as u8` is `(-x) as u8`.
    fn cast(&mut self, depth: usize) -> Result<ValueExpressionSyntax<V>, String> {
        let mut expr = self.unary(depth)?;
        while word(self.peek()) == Some("as") {
            self.at += 1;
            let to = if self.floats {
                word(self.peek()).and_then(ScalarType::parse_admitting_floats)
            } else {
                word(self.peek()).and_then(ScalarType::parse)
            };
            let Some(to) = to else {
                if self.floats {
                    return Err(
                        "`as` converts to one scalar type (bool, i8, i16, i32, i64, isize, u8, \
                         u16, u32, u64, usize, f32, f64)"
                            .to_owned(),
                    );
                }
                return Err(
                    "`as` converts to one fixed-width scalar type (bool, i8, i16, i32, i64, \
                     isize, u8, u16, u32, u64, usize)"
                        .to_owned(),
                );
            };
            self.at += 1;
            self.bump_node()?;
            expr = ValueExpressionSyntax::Convert(Box::new(expr), to);
        }
        Ok(expr)
    }

    fn expression(&mut self, min: u8, depth: usize) -> Result<ValueExpressionSyntax<V>, String> {
        if depth > MAX_DEPTH {
            return Err("value expression depth bound exceeded".to_owned());
        }
        let mut lhs = self.cast(depth)?;
        let mut operators = 0usize;
        let mut compared = false;
        loop {
            let op = match self.peek().map(|t| &t.kind) {
                Some(TokenKind::Symbol(Symbol::EqualEqual)) => Some((Err(Cmp::Eq), 1)),
                Some(TokenKind::Symbol(Symbol::NotEqual)) => Some((Err(Cmp::Ne), 1)),
                Some(TokenKind::Symbol(Symbol::Less)) => Some((Err(Cmp::Lt), 1)),
                Some(TokenKind::Symbol(Symbol::LessEqual)) => Some((Err(Cmp::Le), 1)),
                Some(TokenKind::Symbol(Symbol::Greater)) => Some((Err(Cmp::Gt), 1)),
                Some(TokenKind::Symbol(Symbol::GreaterEqual)) => Some((Err(Cmp::Ge), 1)),
                Some(TokenKind::Symbol(Symbol::Plus)) => Some((Ok(Op::Add), 2)),
                Some(TokenKind::Symbol(Symbol::Minus)) => Some((Ok(Op::Sub), 2)),
                Some(TokenKind::Symbol(Symbol::Star)) => Some((Ok(Op::Mul), 3)),
                Some(TokenKind::Symbol(Symbol::Slash)) => Some((Ok(Op::Div), 3)),
                Some(TokenKind::Symbol(Symbol::Percent)) => Some((Ok(Op::Rem), 3)),
                _ => None,
            };
            let Some((op, prec)) = op else { break };
            if prec < min {
                break;
            }
            if op.is_err() {
                if compared {
                    return Err(
                        "comparisons do not chain; compare two values and bind the `bool`"
                            .to_owned(),
                    );
                }
                compared = true;
            }
            operators += 1;
            if operators > MAX_DEPTH {
                return Err("value expression depth bound exceeded".to_owned());
            }
            self.at += 1;
            let rhs = self.expression(prec + 1, depth + 1)?;
            self.bump_node()?;
            lhs = match op {
                Ok(op) => ValueExpressionSyntax::Binary(op, Box::new(lhs), Box::new(rhs)),
                Err(cmp) => ValueExpressionSyntax::Compare(cmp, Box::new(lhs), Box::new(rhs)),
            };
        }
        Ok(lhs)
    }
}

/// The right-hand side of `let NAME = VALUE_EXPRESSION;`, given as the tokens
/// after `=` including the closing `;`. `None` when the tokens are not a value
/// expression at all (so a literal binding, bare copy, call, load, or field
/// read keeps its own reading), `Some(Err)` when they are and are malformed.
pub fn parse_value_expression<V>(
    tokens: &[Token],
    lookup: impl Fn(&str) -> Option<V>,
) -> Option<Result<ValueExpressionSyntax<V>, String>> {
    parse(tokens, lookup, false)
}

/// [`parse_value_expression`] on a route that admits floats (card
/// `W48-QR-FLOATING-POINT`): an operand may be `["-"] FLOAT`, and `as` may name
/// `f32` or `f64`.
pub fn parse_value_expression_admitting_floats<V>(
    tokens: &[Token],
    lookup: impl Fn(&str) -> Option<V>,
) -> Option<Result<ValueExpressionSyntax<V>, String>> {
    parse(tokens, lookup, true)
}

fn parse<V>(
    tokens: &[Token],
    lookup: impl Fn(&str) -> Option<V>,
    floats: bool,
) -> Option<Result<ValueExpressionSyntax<V>, String>> {
    if !is_value_expression_shape(tokens, floats) {
        return None;
    }
    let mut parser = Parser {
        tokens,
        at: 0,
        nodes: 0,
        lookup,
        floats,
        _marker: std::marker::PhantomData,
    };
    let expr = match parser.expression(0, 0) {
        Ok(expr) => expr,
        Err(message) => return Some(Err(message)),
    };
    if !symbol(tokens.get(parser.at), Symbol::Semicolon) || tokens.len() != parser.at + 1 {
        return Some(Err(
            "expected `;` at the end of the value expression".to_owned(),
        ));
    }
    Some(Ok(expr))
}
