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

//! Exact source lowering for `source.rc.v1` — single-threaded reference-counted
//! shared ownership (`std.rc`).
//!
//! ```text
//! module    ::= import* (record-decl | entry)*
//! import    ::= "#import" ("std.rc" | "std.buffer" | "std.fmt" | "std.io" | "std.logger") ";"
//! record    ::= "type" NAME "{" FIELD ":" TYPE { "," FIELD ":" TYPE } [","] "}"
//! entry     ::= "fn" NAME "(" ")" "->" "unit"
//!               ["effects" "{" EFFECT {"," EFFECT} "}"] "{" stmt* "}"
//! TYPE      ::= SCALAR | "bytes" | NAME | "Rc" "<" TYPE ">"
//! stmt      ::= "let" NAME [":" TYPE] "=" expr ";"
//!             | NAME "." FIELD "=" expr ";"          -- refused on Rc<T>
//!             | "drop" NAME ";"
//!             | "print" RENDERING NAME ";"
//!             | "log" LEVEL RENDERING NAME ";"
//!             | "flush" ";"
//!             | "return" ";"
//! expr      ::= "rc_new" "(" expr ")"
//!             | "rc_clone" "(" NAME ")"
//!             | "rc_get" "(" NAME ")"
//!             | "bytes" "(" INTEGER ")"
//!             | NAME "{" FIELD ":" expr { "," FIELD ":" expr } [","] "}"
//!             | NAME "." FIELD
//!             | ["-"] INTEGER | FLOAT | "true" | "false" | NAME
//! ```

use std::collections::BTreeSet;

use crate::frontend::{
    DeclarationKind, SemanticPass, SourceBlock, SourceDiagnostic, SourceProgram, StatementKind,
};
use crate::lexer::{Span, Symbol, Token, TokenKind};
use qcore_core::module_imports::ModuleImports;
use qcore_core::scalar_types::ScalarType;
use qcore_core::std_io::{Level, Rendering};
use qcore_core::std_rc::{
    RcCertificate, RcCmpOp, RcEffect, RcExpr, RcFunction, RcOutput, RcParam, RcProgram,
    RcRecordDef, RcRecordField, RcRefusal, RcRefusalKind, RcReturnType, RcStmt, RcType,
    check_rc_program,
};

/// Lowered and certified `source.rc.v1` module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoweredRcModule {
    pub program: RcProgram,
    pub certificate: RcCertificate,
}

fn is_rc_keyword(word: &str) -> bool {
    matches!(word, "Rc" | "rc_new" | "rc_clone" | "rc_get")
}

/// First token span using `std.rc` vocabulary (`Rc<...>`, `rc_new`, `rc_clone`,
/// `rc_get`) in any function body or record declaration, for the `Q015` import
/// gate.
#[must_use]
pub fn rc_span(program: &SourceProgram) -> Option<Span> {
    for decl in &program.declarations {
        if decl.value.kind == DeclarationKind::Record {
            for token in tokens_in_span(program, decl.span) {
                if let TokenKind::Word(word) = &token.kind
                    && is_rc_keyword(word)
                {
                    return Some(token.span);
                }
            }
        }
        if decl.value.kind == DeclarationKind::Function {
            for token in tokens_in_span(program, decl.span) {
                if let TokenKind::Word(word) = &token.kind
                    && is_rc_keyword(word)
                {
                    return Some(token.span);
                }
            }
        }
    }
    None
}

/// Whether `program` selects the `source.rc.v1` route.
#[must_use]
pub fn has_source_rc(program: &SourceProgram) -> bool {
    program.imports().iter().any(|i| i.value == "std.rc") || rc_span(program).is_some()
}

/// Lower and type/custody-check a `source.rc.v1` program.
pub fn lower_source_rc(
    program: &SourceProgram,
    imports: ModuleImports,
) -> Result<LoweredRcModule, Vec<SourceDiagnostic>> {
    let mut records = Vec::new();
    let mut fn_decls = Vec::new();

    for decl in &program.declarations {
        match decl.value.kind {
            DeclarationKind::Record => {
                records.push(parse_record_decl(program, decl.span)?);
            }
            DeclarationKind::Function => {
                fn_decls.push(decl);
            }
            _ => {
                return Err(vec![diag(
                    "Q051",
                    decl.span,
                    "declaration kind is outside `source.rc.v1`",
                )]);
            }
        }
    }

    if fn_decls.is_empty() {
        return Err(vec![diag(
            "Q051",
            Span { start: 0, end: 0 },
            "`source.rc.v1` requires an entry function",
        )]);
    }

    let entry_decl = if fn_decls.len() == 1 {
        fn_decls[0]
    } else {
        fn_decls
            .iter()
            .copied()
            .find(|d| d.value.name == "main")
            .ok_or_else(|| {
                vec![diag(
                    "Q051",
                    fn_decls[0].span,
                    "`source.rc.v1` module with multiple functions requires a `main` entry function",
                )]
            })?
    };

    let mut functions = Vec::with_capacity(fn_decls.len());
    for decl in &fn_decls {
        let body = decl.value.body.as_ref().ok_or_else(|| {
            vec![diag(
                "Q051",
                decl.span,
                "`source.rc.v1` function requires a body",
            )]
        })?;
        let (params, return_type, declared_effects) =
            parse_fn_header(program, decl.span, body.span)?;
        if decl.value.name == entry_decl.value.name {
            if !params.is_empty() {
                return Err(vec![diag(
                    "Q051",
                    decl.span,
                    "`source.rc.v1` entry function must take no parameters",
                )]);
            }
            if return_type != RcReturnType::Unit {
                return Err(vec![diag(
                    "Q051",
                    decl.span,
                    "`source.rc.v1` entry function must return `unit`",
                )]);
            }
        }
        let statements = parse_block_statements(program, body)?;
        let line = line_of_offset(program.source(), decl.span.start);
        functions.push(RcFunction {
            name: decl.value.name.clone(),
            params,
            return_type,
            declared_effects,
            statements,
            line,
        });
    }

    let rc_program = RcProgram {
        entry: entry_decl.value.name.clone(),
        records,
        functions,
        imports_buffer: imports.buffer(),
        imports_io: imports.io(),
        imports_logger: imports.logger(),
        imports_fmt: imports.fmt(),
    };

    let certificate = check_rc_program(&rc_program).map_err(|refusals| {
        refusals
            .into_iter()
            .map(|r| refusal_to_diagnostic(program, entry_decl.span, r))
            .collect::<Vec<_>>()
    })?;

    Ok(LoweredRcModule {
        program: rc_program,
        certificate,
    })
}

fn diag(code: &'static str, span: Span, message: impl Into<String>) -> SourceDiagnostic {
    SourceDiagnostic {
        code,
        pass: SemanticPass::StandardBuffer,
        span,
        message: message.into(),
    }
}

fn refusal_to_diagnostic(
    program: &SourceProgram,
    fallback_span: Span,
    refusal: RcRefusal,
) -> SourceDiagnostic {
    let code = match refusal.kind {
        RcRefusalKind::MalformedShape => "Q051",
        RcRefusalKind::TypeOrAccessError => "Q052",
        RcRefusalKind::CustodyError => "Q054",
        RcRefusalKind::EffectError => "Q057",
    };
    let span = span_for_line(program, refusal.line).unwrap_or(fallback_span);
    diag(code, span, refusal.message)
}

fn span_for_line(program: &SourceProgram, line: usize) -> Option<Span> {
    if line == 0 {
        return None;
    }
    let source = program.source();
    let mut current_line = 1usize;
    let mut line_start = 0usize;
    for (idx, ch) in source.char_indices() {
        if current_line == line {
            let line_end = source[line_start..]
                .find('\n')
                .map_or(source.len(), |off| line_start + off);
            return Some(Span {
                start: line_start,
                end: line_end,
            });
        }
        if ch == '\n' {
            current_line += 1;
            line_start = idx + 1;
        }
    }
    if current_line == line {
        Some(Span {
            start: line_start,
            end: source.len(),
        })
    } else {
        None
    }
}

fn line_of_offset(source: &str, offset: usize) -> usize {
    1 + source[..offset.min(source.len())]
        .bytes()
        .filter(|b| *b == b'\n')
        .count()
}

fn tokens_in_span(program: &SourceProgram, span: Span) -> Vec<&Token> {
    crate::source_record::window(program.token_stream(), span)
}

fn parse_fn_header(
    program: &SourceProgram,
    decl_span: Span,
    body_span: Span,
) -> Result<(Vec<RcParam>, RcReturnType, BTreeSet<RcEffect>), Vec<SourceDiagnostic>> {
    let header_span = Span {
        start: decl_span.start,
        end: body_span.start,
    };
    let tokens = tokens_in_span(program, header_span);
    let open_paren = tokens
        .iter()
        .position(|t| matches!(t.kind, TokenKind::Symbol(Symbol::LeftParen)))
        .ok_or_else(|| vec![diag("Q051", decl_span, "expected `(` in function header")])?;
    let mut i = open_paren + 1;
    let mut params = Vec::new();
    while i < tokens.len() {
        if matches!(tokens[i].kind, TokenKind::Symbol(Symbol::RightParen)) {
            i += 1;
            break;
        }
        let TokenKind::Word(pname) = &tokens[i].kind else {
            return Err(vec![diag(
                "Q051",
                tokens[i].span,
                "expected parameter name",
            )]);
        };
        i += 1;
        if !matches!(
            tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::Colon))
        ) {
            return Err(vec![diag(
                "Q051",
                tokens.get(i).map_or(decl_span, |t| t.span),
                "expected `:` after parameter name",
            )]);
        }
        i += 1;
        let (pty, next) = parse_type(&tokens, i, decl_span)?;
        i = next;
        params.push(RcParam {
            name: pname.clone(),
            ty: pty,
        });
        if matches!(
            tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::Comma))
        ) {
            i += 1;
        }
    }

    // Optional `-> RetType` (defaults to `unit` if omitted).
    let return_type = if matches!(
        tokens.get(i).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::Arrow))
    ) {
        i += 1;
        if matches!(tokens.get(i).map(|t| &t.kind), Some(TokenKind::Word(w)) if w == "unit") {
            i += 1;
            RcReturnType::Unit
        } else {
            let (ty, next) = parse_type(&tokens, i, decl_span)?;
            i = next;
            RcReturnType::Value(ty)
        }
    } else {
        RcReturnType::Unit
    };

    let mut effects = BTreeSet::new();
    if let Some(pos) = tokens[i..]
        .iter()
        .position(|t| matches!(&t.kind, TokenKind::Word(w) if w == "effects"))
    {
        let mut e = i + pos + 1;
        if !matches!(
            tokens.get(e).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::LeftBrace))
        ) {
            return Err(vec![diag(
                "Q051",
                tokens[i + pos].span,
                "expected `{` after `effects`",
            )]);
        }
        e += 1;
        let mut closed = false;
        while e < tokens.len() {
            match &tokens[e].kind {
                TokenKind::Symbol(Symbol::RightBrace) => {
                    closed = true;
                    break;
                }
                TokenKind::Symbol(Symbol::Comma) => e += 1,
                TokenKind::Word(w) => {
                    let eff = match w.as_str() {
                        "alloc" => RcEffect::Alloc,
                        "io" => RcEffect::Io,
                        "mut" => RcEffect::Mut,
                        other => {
                            return Err(vec![diag(
                                "Q057",
                                tokens[e].span,
                                format!("unsupported effect `{other}` in `source.rc.v1`"),
                            )]);
                        }
                    };
                    effects.insert(eff);
                    e += 1;
                }
                _ => {
                    return Err(vec![diag(
                        "Q051",
                        tokens[e].span,
                        "unexpected token in `effects { ... }`",
                    )]);
                }
            }
        }
        if !closed {
            return Err(vec![diag(
                "Q051",
                tokens[i + pos].span,
                "unterminated `effects { ... }` clause",
            )]);
        }
    }

    Ok((params, return_type, effects))
}

fn parse_record_decl(
    program: &SourceProgram,
    span: Span,
) -> Result<RcRecordDef, Vec<SourceDiagnostic>> {
    let tokens = tokens_in_span(program, span);
    if tokens.len() < 4 {
        return Err(vec![diag("Q051", span, "malformed record declaration")]);
    }
    if !matches!(&tokens[0].kind, TokenKind::Word(w) if w == "type") {
        return Err(vec![diag("Q051", tokens[0].span, "expected `type`")]);
    }
    let TokenKind::Word(name) = &tokens[1].kind else {
        return Err(vec![diag("Q051", tokens[1].span, "expected record name")]);
    };
    if !matches!(tokens[2].kind, TokenKind::Symbol(Symbol::LeftBrace)) {
        return Err(vec![diag(
            "Q051",
            tokens[2].span,
            "expected `{` in record declaration (type aliases are outside `source.rc.v1`)",
        )]);
    }
    let mut i = 3;
    let mut fields = Vec::new();
    while i < tokens.len() {
        if matches!(tokens[i].kind, TokenKind::Symbol(Symbol::RightBrace)) {
            return Ok(RcRecordDef {
                name: name.clone(),
                fields,
            });
        }
        let TokenKind::Word(fname) = &tokens[i].kind else {
            return Err(vec![diag("Q051", tokens[i].span, "expected field name")]);
        };
        i += 1;
        if !matches!(
            tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::Colon))
        ) {
            return Err(vec![diag(
                "Q051",
                tokens.get(i).map_or(span, |t| t.span),
                "expected `:` after field name",
            )]);
        }
        i += 1;
        let (fty, next) = parse_type(&tokens, i, span)?;
        i = next;
        fields.push(RcRecordField {
            name: fname.clone(),
            ty: fty,
        });
        if matches!(
            tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::Comma))
        ) {
            i += 1;
        }
    }
    Err(vec![diag("Q051", span, "unterminated record declaration")])
}

fn parse_type(
    tokens: &[&Token],
    start: usize,
    fallback: Span,
) -> Result<(RcType, usize), Vec<SourceDiagnostic>> {
    let tok = tokens
        .get(start)
        .ok_or_else(|| vec![diag("Q051", fallback, "expected type")])?;
    let TokenKind::Word(word) = &tok.kind else {
        return Err(vec![diag("Q051", tok.span, "expected type name")]);
    };
    if word == "Rc" {
        if !matches!(
            tokens.get(start + 1).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::Less))
        ) {
            return Err(vec![diag("Q051", tok.span, "expected `<T>` after `Rc`")]);
        }
        let (inner, after_inner) = parse_type(tokens, start + 2, tok.span)?;
        if !matches!(
            tokens.get(after_inner).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::Greater))
        ) {
            return Err(vec![diag(
                "Q051",
                tokens.get(after_inner).map_or(tok.span, |t| t.span),
                "expected `>` to close `Rc<...>`",
            )]);
        }
        return Ok((RcType::Rc(Box::new(inner)), after_inner + 1));
    }
    if word == "bytes" {
        return Ok((RcType::Bytes, start + 1));
    }
    if let Some(scalar) = ScalarType::parse_admitting_floats(word) {
        return Ok((RcType::Scalar(scalar), start + 1));
    }
    Ok((RcType::Record(word.clone()), start + 1))
}

fn parse_block_statements(
    program: &SourceProgram,
    block: &SourceBlock,
) -> Result<Vec<RcStmt>, Vec<SourceDiagnostic>> {
    let mut out = Vec::new();
    for stmt in &block.statements {
        if let StatementKind::Block { body } = &stmt.value {
            let line = line_of_offset(program.source(), stmt.span.start);
            let inner = parse_block_statements(program, body)?;
            out.push(RcStmt::Block {
                statements: inner,
                line,
            });
            continue;
        }
        if let StatementKind::If {
            conditions,
            branches,
        } = &stmt.value
        {
            let line = line_of_offset(program.source(), stmt.span.start);
            out.push(parse_if_chain(program, conditions, branches, line)?);
            continue;
        }
        if matches!(
            stmt.value,
            StatementKind::Match { .. } | StatementKind::While { .. } | StatementKind::For { .. }
        ) {
            return Err(vec![diag(
                "Q051",
                stmt.span,
                "nested control blocks are outside `source.rc.v1`",
            )]);
        }
        let tokens = tokens_in_span(program, stmt.span);
        let tokens = match tokens.last() {
            Some(last) if matches!(last.kind, TokenKind::Symbol(Symbol::Semicolon)) => {
                &tokens[..tokens.len() - 1]
            }
            _ => &tokens[..],
        };
        if tokens.is_empty() {
            continue;
        }
        let line = line_of_offset(program.source(), stmt.span.start);
        out.push(parse_statement(tokens, stmt.span, line)?);
    }
    Ok(out)
}

fn parse_statement(
    tokens: &[&Token],
    span: Span,
    line: usize,
) -> Result<RcStmt, Vec<SourceDiagnostic>> {
    let TokenKind::Word(head) = &tokens[0].kind else {
        return Err(vec![diag("Q051", tokens[0].span, "unexpected statement")]);
    };
    match head.as_str() {
        "let" => {
            let TokenKind::Word(name) = tokens
                .get(1)
                .map(|t| &t.kind)
                .ok_or_else(|| vec![diag("Q051", span, "expected binding name after `let`")])?
            else {
                return Err(vec![diag("Q051", tokens[1].span, "expected binding name")]);
            };
            let mut i = 2;
            let annotation = if matches!(
                tokens.get(i).map(|t| &t.kind),
                Some(TokenKind::Symbol(Symbol::Colon))
            ) {
                let (ty, next) = parse_type(tokens, i + 1, span)?;
                i = next;
                Some(ty)
            } else {
                None
            };
            if !matches!(
                tokens.get(i).map(|t| &t.kind),
                Some(TokenKind::Symbol(Symbol::Equal))
            ) {
                return Err(vec![diag(
                    "Q051",
                    tokens.get(i).map_or(span, |t| t.span),
                    "expected `=` in `let` statement",
                )]);
            }
            let (expr, end) = parse_expr(tokens, i + 1, span)?;
            if end != tokens.len() {
                return Err(vec![diag(
                    "Q051",
                    tokens[end].span,
                    "unexpected trailing tokens in `let` statement",
                )]);
            }
            Ok(RcStmt::Let {
                name: name.clone(),
                annotation,
                expr,
                line,
            })
        }
        "drop" => {
            if tokens.len() != 2 {
                return Err(vec![diag("Q051", span, "expected `drop NAME;`")]);
            }
            let TokenKind::Word(name) = &tokens[1].kind else {
                return Err(vec![diag("Q051", tokens[1].span, "expected binding name")]);
            };
            Ok(RcStmt::Drop {
                name: name.clone(),
                line,
            })
        }
        "print" => {
            if tokens.len() != 3 {
                return Err(vec![diag("Q051", span, "expected `print dec|hex NAME;`")]);
            }
            let TokenKind::Word(fmt_word) = &tokens[1].kind else {
                return Err(vec![diag(
                    "Q051",
                    tokens[1].span,
                    "expected `dec` or `hex`",
                )]);
            };
            let rendering = Rendering::parse(fmt_word).ok_or_else(|| {
                vec![diag(
                    "Q051",
                    tokens[1].span,
                    format!("unknown rendering `{fmt_word}`"),
                )]
            })?;
            let TokenKind::Word(operand) = &tokens[2].kind else {
                return Err(vec![diag("Q051", tokens[2].span, "expected operand name")]);
            };
            Ok(RcStmt::Output {
                output: RcOutput::Print {
                    rendering,
                    operand: operand.clone(),
                },
                line,
            })
        }
        "log" => {
            if tokens.len() != 4 {
                return Err(vec![diag(
                    "Q051",
                    span,
                    "expected `log LEVEL dec|hex NAME;`",
                )]);
            }
            let TokenKind::Word(lvl_word) = &tokens[1].kind else {
                return Err(vec![diag("Q051", tokens[1].span, "expected log level")]);
            };
            let level = Level::parse(lvl_word).ok_or_else(|| {
                vec![diag(
                    "Q051",
                    tokens[1].span,
                    format!("unknown log level `{lvl_word}`"),
                )]
            })?;
            let TokenKind::Word(fmt_word) = &tokens[2].kind else {
                return Err(vec![diag(
                    "Q051",
                    tokens[2].span,
                    "expected `dec` or `hex`",
                )]);
            };
            let rendering = Rendering::parse(fmt_word).ok_or_else(|| {
                vec![diag(
                    "Q051",
                    tokens[2].span,
                    format!("unknown rendering `{fmt_word}`"),
                )]
            })?;
            let TokenKind::Word(operand) = &tokens[3].kind else {
                return Err(vec![diag("Q051", tokens[3].span, "expected operand name")]);
            };
            Ok(RcStmt::Output {
                output: RcOutput::Log {
                    level,
                    rendering,
                    operand: operand.clone(),
                },
                line,
            })
        }
        "flush" => {
            if tokens.len() != 1 {
                return Err(vec![diag("Q051", span, "expected `flush;`")]);
            }
            Ok(RcStmt::Output {
                output: RcOutput::Flush,
                line,
            })
        }
        "return" => {
            if tokens.len() == 1 {
                return Ok(RcStmt::Return { value: None, line });
            }
            let (expr, end) = parse_expr(tokens, 1, span)?;
            if end != tokens.len() {
                return Err(vec![diag(
                    "Q051",
                    tokens[end].span,
                    "unexpected trailing tokens in `return` statement",
                )]);
            }
            Ok(RcStmt::Return {
                value: Some(expr),
                line,
            })
        }
        _ => {
            // Check for `NAME.FIELD = expr;` so mutation through `Rc<T>` is
            // explicitly caught and refused at `Q052`.
            if tokens.len() >= 5
                && matches!(tokens[1].kind, TokenKind::Symbol(Symbol::Dot))
                && let TokenKind::Word(field) = &tokens[2].kind
                && matches!(tokens[3].kind, TokenKind::Symbol(Symbol::Equal))
            {
                let (value, end) = parse_expr(tokens, 4, span)?;
                if end != tokens.len() {
                    return Err(vec![diag(
                        "Q051",
                        tokens[end].span,
                        "unexpected trailing tokens in field write",
                    )]);
                }
                return Ok(RcStmt::FieldWrite {
                    target: head.clone(),
                    field: field.clone(),
                    value,
                    line,
                });
            }
            // Unit-returning function call statement: `callee(arg1, ...);`
            if matches!(
                tokens.get(1).map(|t| &t.kind),
                Some(TokenKind::Symbol(Symbol::LeftParen))
            ) && !is_rc_keyword(head)
                && head != "bytes"
            {
                let (args, end) = parse_call_args(tokens, 2, span)?;
                if end != tokens.len() {
                    return Err(vec![diag(
                        "Q051",
                        tokens[end].span,
                        "unexpected trailing tokens after call statement",
                    )]);
                }
                return Ok(RcStmt::Call {
                    callee: head.clone(),
                    args,
                    line,
                });
            }
            Err(vec![diag(
                "Q051",
                span,
                format!("unsupported statement starting with `{head}` in `source.rc.v1`"),
            )])
        }
    }
}

fn parse_if_chain(
    program: &SourceProgram,
    conditions: &[Span],
    branches: &[SourceBlock],
    line: usize,
) -> Result<RcStmt, Vec<SourceDiagnostic>> {
    if conditions.is_empty() || branches.len() < conditions.len() {
        return Err(vec![diag(
            "Q051",
            Span { start: 0, end: 0 },
            "malformed `if` statement",
        )]);
    }
    let cond_tokens = tokens_in_span(program, conditions[0]);
    let (cond, end) = parse_expr(&cond_tokens, 0, conditions[0])?;
    if end != cond_tokens.len() {
        return Err(vec![diag(
            "Q051",
            cond_tokens[end].span,
            "unexpected trailing tokens in `if` condition",
        )]);
    }
    let then_branch = parse_block_statements(program, &branches[0])?;
    let else_branch = if conditions.len() > 1 {
        let nested_line = line_of_offset(program.source(), conditions[1].start);
        Some(vec![parse_if_chain(
            program,
            &conditions[1..],
            &branches[1..],
            nested_line,
        )?])
    } else if branches.len() == 2 {
        Some(parse_block_statements(program, &branches[1])?)
    } else {
        None
    };
    Ok(RcStmt::If {
        cond,
        then_branch,
        else_branch,
        line,
    })
}

fn parse_call_args(
    tokens: &[&Token],
    start: usize,
    fallback: Span,
) -> Result<(Vec<RcExpr>, usize), Vec<SourceDiagnostic>> {
    let mut i = start;
    let mut args = Vec::new();
    while i < tokens.len() {
        if matches!(tokens[i].kind, TokenKind::Symbol(Symbol::RightParen)) {
            return Ok((args, i + 1));
        }
        let (arg, next) = parse_expr(tokens, i, fallback)?;
        args.push(arg);
        i = next;
        if matches!(
            tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::Comma))
        ) {
            i += 1;
        } else if !matches!(
            tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::RightParen))
        ) {
            return Err(vec![diag(
                "Q051",
                tokens.get(i).map_or(fallback, |t| t.span),
                "expected `,` or `)` in argument list",
            )]);
        }
    }
    Err(vec![diag(
        "Q051",
        fallback,
        "unterminated call argument list",
    )])
}

fn parse_expr(
    tokens: &[&Token],
    start: usize,
    fallback: Span,
) -> Result<(RcExpr, usize), Vec<SourceDiagnostic>> {
    let (lhs, next) = parse_primary_expr(tokens, start, fallback)?;
    if let Some(op_tok) = tokens.get(next) {
        let cmp = match &op_tok.kind {
            TokenKind::Symbol(Symbol::EqualEqual) => Some(RcCmpOp::Eq),
            TokenKind::Symbol(Symbol::NotEqual) => Some(RcCmpOp::Ne),
            TokenKind::Symbol(Symbol::Less) => Some(RcCmpOp::Lt),
            TokenKind::Symbol(Symbol::LessEqual) => Some(RcCmpOp::Le),
            TokenKind::Symbol(Symbol::Greater) => Some(RcCmpOp::Gt),
            TokenKind::Symbol(Symbol::GreaterEqual) => Some(RcCmpOp::Ge),
            _ => None,
        };
        if let Some(op) = cmp {
            let (rhs, after_rhs) = parse_primary_expr(tokens, next + 1, op_tok.span)?;
            return Ok((
                RcExpr::Compare {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                after_rhs,
            ));
        }
    }
    Ok((lhs, next))
}

fn parse_primary_expr(
    tokens: &[&Token],
    start: usize,
    fallback: Span,
) -> Result<(RcExpr, usize), Vec<SourceDiagnostic>> {
    let tok = tokens
        .get(start)
        .ok_or_else(|| vec![diag("Q051", fallback, "expected expression")])?;
    match &tok.kind {
        TokenKind::Symbol(Symbol::Minus) => {
            let next = tokens
                .get(start + 1)
                .ok_or_else(|| vec![diag("Q051", tok.span, "expected literal after `-`")])?;
            match &next.kind {
                TokenKind::Integer(digits) => {
                    let parsed = format!("-{digits}").parse::<i128>().map_err(|_| {
                        vec![diag("Q051", next.span, "integer literal out of i128 range")]
                    })?;
                    Ok((RcExpr::IntLiteral(parsed), start + 2))
                }
                TokenKind::Float(digits) => {
                    Ok((RcExpr::FloatLiteral(format!("-{digits}")), start + 2))
                }
                _ => Err(vec![diag(
                    "Q051",
                    next.span,
                    "expected numeric literal after `-`",
                )]),
            }
        }
        TokenKind::Integer(digits) => {
            let parsed = digits
                .parse::<i128>()
                .map_err(|_| vec![diag("Q051", tok.span, "integer literal out of i128 range")])?;
            Ok((RcExpr::IntLiteral(parsed), start + 1))
        }
        TokenKind::Float(digits) => Ok((RcExpr::FloatLiteral(digits.clone()), start + 1)),
        TokenKind::Word(word) => {
            if word == "true" {
                return Ok((RcExpr::BoolLiteral(true), start + 1));
            }
            if word == "false" {
                return Ok((RcExpr::BoolLiteral(false), start + 1));
            }
            if word == "rc_new" {
                if !matches!(
                    tokens.get(start + 1).map(|t| &t.kind),
                    Some(TokenKind::Symbol(Symbol::LeftParen))
                ) {
                    return Err(vec![diag("Q051", tok.span, "expected `(` after `rc_new`")]);
                }
                let (inner, after_inner) = parse_expr(tokens, start + 2, tok.span)?;
                if !matches!(
                    tokens.get(after_inner).map(|t| &t.kind),
                    Some(TokenKind::Symbol(Symbol::RightParen))
                ) {
                    return Err(vec![diag(
                        "Q051",
                        tokens.get(after_inner).map_or(tok.span, |t| t.span),
                        "expected `)` to close `rc_new(...)`",
                    )]);
                }
                return Ok((RcExpr::RcNew(Box::new(inner)), after_inner + 1));
            }
            if word == "rc_clone" || word == "rc_get" {
                if !matches!(
                    tokens.get(start + 1).map(|t| &t.kind),
                    Some(TokenKind::Symbol(Symbol::LeftParen))
                ) {
                    return Err(vec![diag(
                        "Q051",
                        tok.span,
                        format!("expected `(` after `{word}`"),
                    )]);
                }
                let Some(Token {
                    kind: TokenKind::Word(arg),
                    ..
                }) = tokens.get(start + 2)
                else {
                    return Err(vec![diag(
                        "Q051",
                        tokens.get(start + 2).map_or(tok.span, |t| t.span),
                        format!("expected handle name inside `{word}(...)`"),
                    )]);
                };
                if !matches!(
                    tokens.get(start + 3).map(|t| &t.kind),
                    Some(TokenKind::Symbol(Symbol::RightParen))
                ) {
                    return Err(vec![diag(
                        "Q051",
                        tokens.get(start + 3).map_or(tok.span, |t| t.span),
                        format!("expected `)` to close `{word}(...)`"),
                    )]);
                }
                let expr = if word == "rc_clone" {
                    RcExpr::RcClone(arg.clone())
                } else {
                    RcExpr::RcGet(arg.clone())
                };
                return Ok((expr, start + 4));
            }
            if word == "bytes"
                && matches!(
                    tokens.get(start + 1).map(|t| &t.kind),
                    Some(TokenKind::Symbol(Symbol::LeftParen))
                )
            {
                let Some(Token {
                    kind: TokenKind::Integer(digits),
                    span: len_span,
                }) = tokens.get(start + 2)
                else {
                    return Err(vec![diag(
                        "Q051",
                        tokens.get(start + 2).map_or(tok.span, |t| t.span),
                        "expected positive integer extent inside `bytes(...)`",
                    )]);
                };
                let len = digits
                    .parse::<usize>()
                    .map_err(|_| vec![diag("Q051", *len_span, "bytes extent out of range")])?;
                if !matches!(
                    tokens.get(start + 3).map(|t| &t.kind),
                    Some(TokenKind::Symbol(Symbol::RightParen))
                ) {
                    return Err(vec![diag(
                        "Q051",
                        tokens.get(start + 3).map_or(tok.span, |t| t.span),
                        "expected `)` to close `bytes(...)`",
                    )]);
                }
                return Ok((RcExpr::BytesAlloc(len), start + 4));
            }
            // Record literal: `RecordName { field: expr, ... }`
            if matches!(
                tokens.get(start + 1).map(|t| &t.kind),
                Some(TokenKind::Symbol(Symbol::LeftBrace))
            ) {
                let mut i = start + 2;
                let mut fields = Vec::new();
                while i < tokens.len() {
                    if matches!(tokens[i].kind, TokenKind::Symbol(Symbol::RightBrace)) {
                        return Ok((
                            RcExpr::RecordLit {
                                record: word.clone(),
                                fields,
                            },
                            i + 1,
                        ));
                    }
                    let TokenKind::Word(fname) = &tokens[i].kind else {
                        return Err(vec![diag(
                            "Q051",
                            tokens[i].span,
                            "expected field name in record literal",
                        )]);
                    };
                    i += 1;
                    if !matches!(
                        tokens.get(i).map(|t| &t.kind),
                        Some(TokenKind::Symbol(Symbol::Colon))
                    ) {
                        return Err(vec![diag(
                            "Q051",
                            tokens.get(i).map_or(tok.span, |t| t.span),
                            "expected `:` after field name",
                        )]);
                    }
                    i += 1;
                    let (fexpr, next) = parse_expr(tokens, i, tok.span)?;
                    i = next;
                    fields.push((fname.clone(), fexpr));
                    if matches!(
                        tokens.get(i).map(|t| &t.kind),
                        Some(TokenKind::Symbol(Symbol::Comma))
                    ) {
                        i += 1;
                    }
                }
                return Err(vec![diag("Q051", tok.span, "unterminated record literal")]);
            }
            // Field read: `target.field`
            if matches!(
                tokens.get(start + 1).map(|t| &t.kind),
                Some(TokenKind::Symbol(Symbol::Dot))
            ) {
                let Some(Token {
                    kind: TokenKind::Word(field),
                    ..
                }) = tokens.get(start + 2)
                else {
                    return Err(vec![diag(
                        "Q051",
                        tokens.get(start + 2).map_or(tok.span, |t| t.span),
                        "expected field name after `.`",
                    )]);
                };
                return Ok((
                    RcExpr::FieldRead {
                        target: word.clone(),
                        field: field.clone(),
                    },
                    start + 3,
                ));
            }
            // Function call: `callee(arg1, ...)`
            if matches!(
                tokens.get(start + 1).map(|t| &t.kind),
                Some(TokenKind::Symbol(Symbol::LeftParen))
            ) {
                let (args, after_args) = parse_call_args(tokens, start + 2, tok.span)?;
                return Ok((
                    RcExpr::Call {
                        callee: word.clone(),
                        args,
                    },
                    after_args,
                ));
            }
            Ok((RcExpr::Var(word.clone()), start + 1))
        }
        _ => Err(vec![diag(
            "Q051",
            tok.span,
            "unexpected token in expression",
        )]),
    }
}
