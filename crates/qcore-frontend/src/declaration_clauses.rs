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

//! Validation of declaration clauses that no route otherwise reads
//! (conformance card `SOURCE-DECLARATION-CLAUSES-WITHOUT-A-READER`, row R07):
//!
//! 1. Every `fn` and `extern fn` declaration's `effects { ... }` row is
//!    validated against the QCore effect vocabulary and comma-separated
//!    grammar, so malformed or unknown effect rows such as `effects { 7 7 }`
//!    and `effects { banana }` are refused fail-closed even on routes that
//!    model no effect (e.g. the sequential cleanup route, `source.epoch.bound.v1`,
//!    `source.mutex.guard.v1`) or on declarations a route does not call.
//! 2. Every `extern fn` declaration's inline `contract { ... }` clause text
//!    (`requires`, `ensures`, `quant`) is validated by a strict expression
//!    reader so unread stray tokens such as `requires 7 size > 0;` are refused
//!    fail-closed on routes that do not hand the contract to a loader.
//!
//! The verification driver runs [`module_refusals`] after route lowering
//! admits a module, so every route that already reads `effects { ... }` or
//! `extern fn` contracts keeps its own diagnostic code, span, and message.

use std::collections::BTreeSet;

use crate::frontend::{
    DeclarationKind, Located, SemanticPass, SourceContractClause, SourceContractClauseKind,
    SourceDeclaration, SourceDiagnostic, SourceProgram,
};
use crate::lexer::{Span, Symbol, Token, TokenKind};

/// The diagnostic code for invalid declaration clauses that no route read.
pub const INVALID_DECLARATION_CLAUSE: &str = "Q020";

/// Known single-word capability tokens in QCore `effects { ... }` rows
/// (spec §L2 / §L14 and provider contracts).
pub const KNOWN_EFFECT_WORDS: &[&str] = &[
    "io",
    "alloc",
    "mut",
    "unsafe",
    "spawn",
    "join",
    "may_block",
    "atomic",
    "partial_eq",
    "partial_ord",
];

/// Single-word qualitative effects modeled by the sequential cleanup route
/// (`qcore_core::typed_errors::Effect`: `io`, `alloc`, `mut`, `unsafe`, plus
/// `throws<Error>`). Card `W48-SEQUENTIAL-UNREAD-EFFECT-NAMES`.
pub const SEQUENTIAL_MODELED_EFFECT_WORDS: &[&str] = &["io", "alloc", "mut", "unsafe"];

/// Clause heads whose specialized syntax is validated by their own dedicated
/// readers (`frontend.rs` or `qcore-contract`).
const DEDICATED_CLAUSE_HEADS: &[&str] = &[
    "resource_premise",
    "resource_hypothesis",
    "resource_guarded_symbol_v1",
    "resource_guarded_document_v1",
    "resource_guarded_decomposition_v1",
    "resource_lifecycle_v1",
    "resource_premise_flow_v1",
    "resource_library_version",
];

/// Clause heads whose arguments may be value sets.
const SET_CLAUSE_HEADS: &[&str] = &["result_set", "written_set"];

/// Returns true if `word` is a recognized single-word QCore effect capability.
#[must_use]
pub fn is_known_effect_word(word: &str) -> bool {
    KNOWN_EFFECT_WORDS.contains(&word)
}

/// Returns true if `word` is a single-word qualitative effect modeled by the
/// sequential cleanup route (`W48-SEQUENTIAL-UNREAD-EFFECT-NAMES`).
#[must_use]
pub fn is_sequential_modeled_effect_word(word: &str) -> bool {
    SEQUENTIAL_MODELED_EFFECT_WORDS.contains(&word)
}

/// Validates every `fn` declaration's `effects { ... }` row against the effects
/// modeled by the sequential cleanup route (`io`, `alloc`, `mut`, `unsafe`, and
/// `throws<Error>`), refusing any unknown/unmodeled or duplicate effect name
/// fail-closed at `Q020` (`W48-SEQUENTIAL-UNREAD-EFFECT-NAMES`).
#[must_use]
pub fn check_sequential_declared_effects(program: &SourceProgram) -> Vec<SourceDiagnostic> {
    let tokens = program.lexical_tokens();
    let mut refusals = Vec::new();
    for declaration in &program.declarations {
        if declaration.value.kind != DeclarationKind::Function {
            continue;
        }
        if let Some((open_idx, close_idx)) = find_signature_effects_block(declaration, tokens) {
            validate_effects_tokens_against(
                &tokens[open_idx + 1..close_idx],
                SEQUENTIAL_MODELED_EFFECT_WORDS,
                "the sequential cleanup route models only `io`, `alloc`, `mut`, `unsafe`, \
                 and `throws<Error>` (each at most once)",
                &mut refusals,
            );
        }
    }
    refusals
}

/// Validates every declaration's `effects { ... }` row and every `extern fn`'s
/// inline `contract { ... }` clause text, returning any refusals in source
/// order.
#[must_use]
pub fn module_refusals(program: &SourceProgram) -> Vec<SourceDiagnostic> {
    let mut refusals = check_declared_effects(program);
    refusals.extend(check_extern_contract_clauses(program));
    refusals
}

/// Validates every `fn` and `extern fn` declaration's `effects { ... }` row
/// in `program`.
#[must_use]
pub fn check_declared_effects(program: &SourceProgram) -> Vec<SourceDiagnostic> {
    let tokens = program.lexical_tokens();
    let mut refusals = Vec::new();
    for declaration in &program.declarations {
        if !matches!(
            declaration.value.kind,
            DeclarationKind::Function | DeclarationKind::ExternFunction
        ) {
            continue;
        }
        if let Some((open_idx, close_idx)) = find_signature_effects_block(declaration, tokens) {
            validate_effects_tokens(&tokens[open_idx + 1..close_idx], &mut refusals);
        }
    }
    refusals
}

/// Validates every `extern fn` declaration's inline `contract { ... }` clause
/// expressions in `program`.
#[must_use]
pub fn check_extern_contract_clauses(program: &SourceProgram) -> Vec<SourceDiagnostic> {
    let tokens = program.lexical_tokens();
    let mut refusals = Vec::new();
    for declaration in &program.declarations {
        if declaration.value.kind != DeclarationKind::ExternFunction {
            continue;
        }
        let Some(contract) = &declaration.value.function_contract else {
            continue;
        };
        validate_clause_list(&contract.clauses, tokens, &mut refusals);
    }
    refusals
}

/// Finds the `(open_brace_index, close_brace_index)` into `all_tokens` of the
/// `effects { ... }` block in `declaration`'s signature, if one is present.
fn find_signature_effects_block(
    declaration: &Located<SourceDeclaration>,
    all_tokens: &[Token],
) -> Option<(usize, usize)> {
    let sig_start = declaration.span.start;
    let sig_end = match declaration.value.kind {
        DeclarationKind::Function => declaration
            .value
            .body
            .as_ref()
            .map_or(declaration.span.end, |body| body.span.start),
        DeclarationKind::ExternFunction => declaration.span.end,
        _ => return None,
    };

    let start_idx = all_tokens.partition_point(|t| t.span.start < sig_start);
    let end_idx = all_tokens.partition_point(|t| t.span.end <= sig_end);
    if start_idx >= end_idx {
        return None;
    }

    // Advance past the parameter list `(...)`.
    let mut cursor = start_idx;
    while cursor < end_idx {
        if matches!(
            all_tokens[cursor].kind,
            TokenKind::Symbol(Symbol::LeftParen)
        ) {
            cursor = skip_balanced(all_tokens, cursor, end_idx)?;
            break;
        }
        cursor += 1;
    }

    // Scan signature tail at depth 0 for `effects { ... }`, skipping any
    // `contract { ... }` block and balanced groups in the return type.
    while cursor < end_idx {
        match &all_tokens[cursor].kind {
            TokenKind::Word(word) if word == "effects" => {
                if cursor + 1 < end_idx
                    && matches!(
                        all_tokens[cursor + 1].kind,
                        TokenKind::Symbol(Symbol::LeftBrace)
                    )
                {
                    let open = cursor + 1;
                    let after_close = skip_balanced(all_tokens, open, end_idx)?;
                    return Some((open, after_close - 1));
                }
                cursor += 1;
            }
            TokenKind::Word(word) if word == "contract" => {
                if cursor + 1 < end_idx
                    && matches!(
                        all_tokens[cursor + 1].kind,
                        TokenKind::Symbol(Symbol::LeftBrace)
                    )
                {
                    cursor = skip_balanced(all_tokens, cursor + 1, end_idx)?;
                } else {
                    cursor += 1;
                }
            }
            TokenKind::Symbol(
                Symbol::LeftParen | Symbol::LeftBrace | Symbol::LeftBracket | Symbol::QuantOpen,
            ) => {
                cursor = skip_balanced(all_tokens, cursor, end_idx)?;
            }
            _ => cursor += 1,
        }
    }
    None
}

/// Skips a balanced delimited group starting at `open` (`(`, `{`, `[`, `[|`),
/// returning the index immediately after its matching closing delimiter.
fn skip_balanced(tokens: &[Token], open: usize, limit: usize) -> Option<usize> {
    let (open_sym, close_sym) = match tokens.get(open)?.kind {
        TokenKind::Symbol(Symbol::LeftParen) => (Symbol::LeftParen, Symbol::RightParen),
        TokenKind::Symbol(Symbol::LeftBrace) => (Symbol::LeftBrace, Symbol::RightBrace),
        TokenKind::Symbol(Symbol::LeftBracket) => (Symbol::LeftBracket, Symbol::RightBracket),
        TokenKind::Symbol(Symbol::QuantOpen) => (Symbol::QuantOpen, Symbol::QuantClose),
        _ => return Some(open + 1),
    };
    let mut depth = 0_u32;
    let mut cursor = open;
    while cursor < limit {
        match tokens[cursor].kind {
            TokenKind::Symbol(s) if s == open_sym => depth += 1,
            TokenKind::Symbol(s) if s == close_sym => {
                depth -= 1;
                if depth == 0 {
                    return Some(cursor + 1);
                }
            }
            _ => {}
        }
        cursor += 1;
    }
    None
}

fn validate_effects_tokens(inside: &[Token], refusals: &mut Vec<SourceDiagnostic>) {
    validate_effects_tokens_against(
        inside,
        KNOWN_EFFECT_WORDS,
        "expected one of `io`, `alloc`, `mut`, `unsafe`, `spawn`, `join`, `may_block`, \
         `atomic`, `partial_eq`, `partial_ord`, or `throws<Error>`",
        refusals,
    );
}

fn validate_effects_tokens_against(
    inside: &[Token],
    allowed_words: &[&str],
    expected_desc: &str,
    refusals: &mut Vec<SourceDiagnostic>,
) {
    if inside.is_empty() {
        return;
    }
    let mut seen = BTreeSet::new();
    let mut cursor = 0;
    while cursor < inside.len() {
        let token = &inside[cursor];
        let TokenKind::Word(name) = &token.kind else {
            refusals.push(refusal(
                token.span,
                "invalid token in `effects` row; expected an effect name",
            ));
            return;
        };
        let key = if name == "throws" {
            let Some(less) = inside.get(cursor + 1) else {
                refusals.push(refusal(
                    token.span,
                    "`throws` in `effects` row requires `<ErrorType>`",
                ));
                return;
            };
            if !matches!(less.kind, TokenKind::Symbol(Symbol::Less)) {
                refusals.push(refusal(
                    less.span,
                    "expected `<` after `throws` in `effects` row",
                ));
                return;
            }
            let Some(err_tok) = inside.get(cursor + 2) else {
                refusals.push(refusal(
                    less.span,
                    "expected an error type name after `throws<` in `effects` row",
                ));
                return;
            };
            let TokenKind::Word(err_name) = &err_tok.kind else {
                refusals.push(refusal(
                    err_tok.span,
                    "expected an error type name inside `throws<...>` in `effects` row",
                ));
                return;
            };
            let Some(greater) = inside.get(cursor + 3) else {
                refusals.push(refusal(
                    err_tok.span,
                    "expected `>` to close `throws<...>` in `effects` row",
                ));
                return;
            };
            if !matches!(greater.kind, TokenKind::Symbol(Symbol::Greater)) {
                refusals.push(refusal(
                    greater.span,
                    "expected `>` after error type name in `throws<...>`",
                ));
                return;
            }
            cursor += 4;
            format!("throws<{err_name}>")
        } else if allowed_words.contains(&name.as_str()) {
            cursor += 1;
            name.clone()
        } else {
            refusals.push(refusal(
                token.span,
                format!("unknown effect `{name}` in `effects` row; {expected_desc}"),
            ));
            return;
        };

        if !seen.insert(key.clone()) {
            refusals.push(refusal(
                token.span,
                format!("duplicate effect `{key}` in `effects` row"),
            ));
            return;
        }

        if cursor == inside.len() {
            break;
        }
        let sep = &inside[cursor];
        if !matches!(sep.kind, TokenKind::Symbol(Symbol::Comma)) {
            refusals.push(refusal(
                sep.span,
                "expected `,` or `}` after effect in `effects` row",
            ));
            return;
        }
        cursor += 1;
        if cursor == inside.len() {
            refusals.push(refusal(sep.span, "trailing comma in `effects` row"));
            return;
        }
    }
}

fn validate_clause_list(
    clauses: &[Located<SourceContractClause>],
    all_tokens: &[Token],
    refusals: &mut Vec<SourceDiagnostic>,
) {
    for clause in clauses {
        match &clause.value.kind {
            SourceContractClauseKind::QuantConditionBlock { clauses: inner, .. } => {
                validate_clause_list(inner, all_tokens, refusals);
            }
            SourceContractClauseKind::Requires
            | SourceContractClauseKind::Ensures(_)
            | SourceContractClauseKind::Quant(_) => {
                let expr_span = clause.value.expression_span;
                let start = all_tokens.partition_point(|t| t.span.start < expr_span.start);
                let end = all_tokens.partition_point(|t| t.span.end <= expr_span.end);
                let slice = &all_tokens[start..end];
                if slice.is_empty() {
                    refusals.push(refusal(expr_span, "contract clause expression is empty"));
                    continue;
                }
                if let TokenKind::Word(head) = &slice[0].kind
                    && DEDICATED_CLAUSE_HEADS.contains(&head.as_str())
                {
                    continue;
                }
                let mut parser = ClauseExprParser {
                    tokens: slice,
                    cursor: 0,
                    clause_span: expr_span,
                };
                if let Err(err) = parser.parse_whole() {
                    refusals.push(err);
                }
            }
            _ => {}
        }
    }
}

struct ClauseExprParser<'a> {
    tokens: &'a [Token],
    cursor: usize,
    clause_span: Span,
}

impl<'a> ClauseExprParser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.cursor)
    }

    fn peek_symbol(&self, sym: Symbol) -> bool {
        self.peek()
            .is_some_and(|t| matches!(t.kind, TokenKind::Symbol(s) if s == sym))
    }

    fn peek_word(&self, expected: &str) -> bool {
        self.peek()
            .is_some_and(|t| matches!(&t.kind, TokenKind::Word(w) if w == expected))
    }

    fn error_here(&self, message: &str) -> SourceDiagnostic {
        let span = self
            .peek()
            .or_else(|| self.tokens.last())
            .map_or(self.clause_span, |t| t.span);
        refusal(span, message)
    }

    fn parse_whole(&mut self) -> Result<(), SourceDiagnostic> {
        self.parse_expr()?;
        // The default arm of a set of `when` clauses ends in `otherwise`.
        if self.cursor + 1 == self.tokens.len() && self.peek_word("otherwise") {
            self.cursor += 1;
        }
        if let Some(extra) = self.peek() {
            return Err(refusal(
                extra.span,
                "unexpected token in extern contract clause expression",
            ));
        }
        Ok(())
    }

    fn parse_expr(&mut self) -> Result<(), SourceDiagnostic> {
        self.parse_or()?;
        while self.peek_word("when") || self.peek_word("where") {
            let qualifier = self.peek_word("where");
            self.cursor += 1;
            if !qualifier {
                self.skip_typed_subject();
            }
            if qualifier && self.peek_word("quant") {
                self.parse_quant_qualifier()?;
            } else {
                self.parse_or()?;
            }
        }
        Ok(())
    }

    fn parse_or(&mut self) -> Result<(), SourceDiagnostic> {
        self.parse_and()?;
        while self.peek_symbol(Symbol::PipePipe) || self.peek_word("or") {
            self.cursor += 1;
            self.parse_and()?;
        }
        Ok(())
    }

    fn parse_and(&mut self) -> Result<(), SourceDiagnostic> {
        self.parse_cmp()?;
        while self.peek_symbol(Symbol::AndAnd) || self.peek_word("and") {
            self.cursor += 1;
            self.parse_cmp()?;
        }
        Ok(())
    }

    fn parse_cmp(&mut self) -> Result<(), SourceDiagnostic> {
        self.parse_add()?;
        while matches!(
            self.peek().map(|t| &t.kind),
            Some(TokenKind::Symbol(
                Symbol::EqualEqual
                    | Symbol::NotEqual
                    | Symbol::Less
                    | Symbol::LessEqual
                    | Symbol::Greater
                    | Symbol::GreaterEqual
                    | Symbol::FatArrow
                    | Symbol::Arrow
                    | Symbol::MapsTo
                    | Symbol::Equal
            ))
        ) || self.peek_word("in")
        {
            self.cursor += 1;
            self.parse_add()?;
        }
        Ok(())
    }

    fn parse_add(&mut self) -> Result<(), SourceDiagnostic> {
        self.parse_mul()?;
        while self.peek_symbol(Symbol::Plus) || self.peek_symbol(Symbol::Minus) {
            self.cursor += 1;
            self.parse_mul()?;
        }
        Ok(())
    }

    fn parse_mul(&mut self) -> Result<(), SourceDiagnostic> {
        self.parse_unary()?;
        while matches!(
            self.peek().map(|t| &t.kind),
            Some(TokenKind::Symbol(
                Symbol::Star | Symbol::Slash | Symbol::Percent
            ))
        ) {
            self.cursor += 1;
            self.parse_unary()?;
        }
        Ok(())
    }

    fn parse_unary(&mut self) -> Result<(), SourceDiagnostic> {
        if matches!(
            self.peek().map(|t| &t.kind),
            Some(TokenKind::Symbol(
                Symbol::Bang | Symbol::Minus | Symbol::Ampersand | Symbol::Star
            ))
        ) || self.peek_word("not")
        {
            self.cursor += 1;
            return self.parse_unary();
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<(), SourceDiagnostic> {
        let set = SET_CLAUSE_HEADS.iter().any(|head| self.peek_word(head));
        self.parse_primary()?;
        if set && self.peek_symbol(Symbol::LeftParen) {
            return self.parse_set_arguments();
        }
        loop {
            if self.peek_symbol(Symbol::Dot) || self.peek_symbol(Symbol::ColonColon) {
                self.cursor += 1;
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Word(_))) {
                    self.cursor += 1;
                } else {
                    return Err(self.error_here(
                        "expected identifier after `.` or `::` in extern contract clause",
                    ));
                }
            } else if self.peek_symbol(Symbol::LeftParen) {
                self.cursor += 1;
                if !self.peek_symbol(Symbol::RightParen) {
                    loop {
                        self.parse_expr()?;
                        if self.peek_symbol(Symbol::Comma) {
                            self.cursor += 1;
                        } else {
                            break;
                        }
                    }
                }
                if !self.peek_symbol(Symbol::RightParen) {
                    return Err(
                        self.error_here("expected `)` to close call in extern contract clause")
                    );
                }
                self.cursor += 1;
            } else if self.peek_symbol(Symbol::LeftBracket) {
                self.cursor += 1;
                self.parse_expr()?;
                if !self.peek_symbol(Symbol::RightBracket) {
                    return Err(
                        self.error_here("expected `]` to close index in extern contract clause")
                    );
                }
                self.cursor += 1;
            } else {
                break;
            }
        }
        Ok(())
    }

    /// The parenthesised arguments of a [`SET_CLAUSE_HEADS`] clause: intervals
    /// `[LO, HI]` and single values joined by `|`, `&` and `^`. The operators
    /// and the interval are read here only; in any other clause they stay
    /// refused.
    fn parse_set_arguments(&mut self) -> Result<(), SourceDiagnostic> {
        self.cursor += 1;
        self.parse_set()?;
        while self.peek_symbol(Symbol::Comma) {
            self.cursor += 1;
            self.parse_set()?;
        }
        if !self.peek_symbol(Symbol::RightParen) {
            return Err(self.error_here("expected `)` to close a set clause"));
        }
        self.cursor += 1;
        Ok(())
    }

    fn parse_set(&mut self) -> Result<(), SourceDiagnostic> {
        self.parse_set_item()?;
        while self.peek_symbol(Symbol::Pipe)
            || self.peek_symbol(Symbol::Ampersand)
            || self.peek_symbol(Symbol::Caret)
        {
            self.cursor += 1;
            self.parse_set_item()?;
        }
        Ok(())
    }

    fn parse_set_item(&mut self) -> Result<(), SourceDiagnostic> {
        if self.peek_symbol(Symbol::LeftParen) {
            self.cursor += 1;
            self.parse_set()?;
            if !self.peek_symbol(Symbol::RightParen) {
                return Err(self.error_here("expected `)` to close a parenthesized set"));
            }
            self.cursor += 1;
            return Ok(());
        }
        if self.peek_symbol(Symbol::LeftBracket) {
            self.cursor += 1;
            self.parse_add()?;
            if !self.peek_symbol(Symbol::Comma) {
                return Err(self.error_here("expected `,` between the bounds of an interval"));
            }
            self.cursor += 1;
            self.parse_add()?;
            if !self.peek_symbol(Symbol::RightBracket) {
                return Err(self.error_here("expected `]` to close an interval"));
            }
            self.cursor += 1;
            return Ok(());
        }
        self.parse_add()
    }

    /// The subject `#NAME:` of a guard that reads a field of the record a
    /// parameter points at (`when #data: mk_event.fd == #r_fd`).
    fn skip_typed_subject(&mut self) {
        let subject = [
            |kind: &TokenKind| matches!(kind, TokenKind::Symbol(Symbol::Hash)),
            |kind: &TokenKind| matches!(kind, TokenKind::Word(_)),
            |kind: &TokenKind| matches!(kind, TokenKind::Symbol(Symbol::Colon)),
        ];
        let rest = &self.tokens[self.cursor..];
        if rest.len() > subject.len() && subject.iter().zip(rest).all(|(is, token)| is(&token.kind))
        {
            self.cursor += subject.len();
        }
    }

    /// The qualifier `quant #WORD [[WORD]]` after `where`
    /// (`where quant #scope [[stable]]`).
    fn parse_quant_qualifier(&mut self) -> Result<(), SourceDiagnostic> {
        self.cursor += 1;
        self.expect_qualifier_symbol(Symbol::Hash)?;
        self.expect_qualifier_word()?;
        self.expect_qualifier_symbol(Symbol::LeftBracket)?;
        self.expect_qualifier_symbol(Symbol::LeftBracket)?;
        self.expect_qualifier_word()?;
        self.expect_qualifier_symbol(Symbol::RightBracket)?;
        self.expect_qualifier_symbol(Symbol::RightBracket)
    }

    fn expect_qualifier_symbol(&mut self, symbol: Symbol) -> Result<(), SourceDiagnostic> {
        if !self.peek_symbol(symbol) {
            return Err(self.error_here("expected `quant #NAME [[VALUE]]` after `where`"));
        }
        self.cursor += 1;
        Ok(())
    }

    fn expect_qualifier_word(&mut self) -> Result<(), SourceDiagnostic> {
        if !matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Word(_))) {
            return Err(self.error_here("expected `quant #NAME [[VALUE]]` after `where`"));
        }
        self.cursor += 1;
        Ok(())
    }

    fn parse_primary(&mut self) -> Result<(), SourceDiagnostic> {
        let Some(token) = self.peek() else {
            return Err(self.error_here("unexpected end of extern contract clause expression"));
        };
        match &token.kind {
            TokenKind::Word(_)
            | TokenKind::Integer(_)
            | TokenKind::Float(_)
            | TokenKind::StringLiteral(_)
            | TokenKind::CharLiteral(_) => {
                self.cursor += 1;
                Ok(())
            }
            TokenKind::Symbol(Symbol::Hash | Symbol::At) => {
                self.cursor += 1;
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Word(_))) {
                    self.cursor += 1;
                    Ok(())
                } else {
                    Err(self.error_here(
                        "expected identifier after `#` or `@` in extern contract clause",
                    ))
                }
            }
            TokenKind::Symbol(Symbol::LeftParen) => {
                self.cursor += 1;
                self.parse_expr()?;
                if !self.peek_symbol(Symbol::RightParen) {
                    return Err(
                        self.error_here("expected `)` to close parenthesized contract expression")
                    );
                }
                self.cursor += 1;
                Ok(())
            }
            _ => Err(refusal(
                token.span,
                "unexpected token in extern contract clause expression",
            )),
        }
    }
}

fn refusal(span: Span, message: impl Into<String>) -> SourceDiagnostic {
    SourceDiagnostic {
        code: INVALID_DECLARATION_CLAUSE,
        pass: SemanticPass::OrdinaryTypes,
        span,
        message: message.into(),
    }
}
