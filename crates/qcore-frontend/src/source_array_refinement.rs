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

//! Quirin language frontend for the array-size refinement type subset:
//! - `array<u8, N>` / `array<i64, N>` (fixed compile-time length `N`)
//! - `slice<u8, n>` / `slice<i64, n>` (runtime length-indexed slice)
//! - `index<N>` / `index<n>` (refined index `{ i: usize | i < N }`)
//! - `if (i < len(a)) { ... }` / `if (i < N) { ... }` (branch narrowing)
//! - `a[i] = val;` / `let v = a[i];` (statically verified bounds)
//!
//! Elaborates directly to [`qcore_core::array_refinement_c_emit::RefinedArrayProgram`]
//! for static verification and C11 runtime emission.

use crate::lexer::{Symbol, Token, TokenKind, lex};
use qcore_core::array_refinement_c_emit::{
    RefinedArrayProgram, RefinedBound, RefinedElemType, RefinedExpr, RefinedFunction, RefinedParam,
    RefinedParamType, RefinedStmt, emit_refined_array_c,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceArrayRefinementError {
    pub message: String,
}

impl std::fmt::Display for SourceArrayRefinementError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Parse, statically check, and emit C11 for a Quirin array-refinement source unit.
pub fn compile_refined_array_source_to_c(
    source: &str,
) -> Result<String, SourceArrayRefinementError> {
    let program = parse_refined_array_source(source)?;
    emit_refined_array_c(&program).map_err(|e| SourceArrayRefinementError {
        message: e.to_string(),
    })
}

/// Parse a Quirin array-refinement source unit into [`RefinedArrayProgram`].
pub fn parse_refined_array_source(
    source: &str,
) -> Result<RefinedArrayProgram, SourceArrayRefinementError> {
    let tokens = lex(source).map_err(|e| SourceArrayRefinementError {
        message: format!("lex error: {e:?}"),
    })?;
    let mut parser = Parser { tokens, pos: 0 };
    let mut functions = Vec::new();
    while !parser.is_eof() {
        if parser.peek_word("module") {
            parser.skip_until_symbol(Symbol::Semicolon)?;
            continue;
        }
        functions.push(parser.parse_function()?);
    }
    Ok(RefinedArrayProgram { functions })
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn is_eof(&self) -> bool {
        matches!(self.peek(), None | Some(TokenKind::Eof))
    }

    fn peek(&self) -> Option<&TokenKind> {
        self.tokens.get(self.pos).map(|t| &t.kind)
    }

    fn peek_word(&self, expected: &str) -> bool {
        matches!(self.peek(), Some(TokenKind::Word(w)) if w == expected)
    }

    fn peek_symbol(&self, expected: Symbol) -> bool {
        matches!(self.peek(), Some(TokenKind::Symbol(s)) if *s == expected)
    }

    fn bump(&mut self) -> Result<TokenKind, SourceArrayRefinementError> {
        let tok = self
            .tokens
            .get(self.pos)
            .ok_or_else(|| SourceArrayRefinementError {
                message: "unexpected end of input".to_owned(),
            })?
            .kind
            .clone();
        self.pos += 1;
        Ok(tok)
    }

    fn expect_word(&mut self, expected: &str) -> Result<(), SourceArrayRefinementError> {
        match self.bump()? {
            TokenKind::Word(w) if w == expected => Ok(()),
            other => Err(SourceArrayRefinementError {
                message: format!("expected `{expected}`, got `{other:?}`"),
            }),
        }
    }

    fn expect_ident(&mut self) -> Result<String, SourceArrayRefinementError> {
        match self.bump()? {
            TokenKind::Word(w) => Ok(w),
            other => Err(SourceArrayRefinementError {
                message: format!("expected identifier, got `{other:?}`"),
            }),
        }
    }

    fn expect_symbol(&mut self, expected: Symbol) -> Result<(), SourceArrayRefinementError> {
        match self.bump()? {
            TokenKind::Symbol(s) if s == expected => Ok(()),
            other => Err(SourceArrayRefinementError {
                message: format!("expected symbol `{expected:?}`, got `{other:?}`"),
            }),
        }
    }

    fn skip_until_symbol(&mut self, target: Symbol) -> Result<(), SourceArrayRefinementError> {
        while !self.is_eof() {
            if matches!(self.bump()?, TokenKind::Symbol(s) if s == target) {
                return Ok(());
            }
        }
        Err(SourceArrayRefinementError {
            message: format!("expected `{target:?}` before end of input"),
        })
    }

    fn parse_function(&mut self) -> Result<RefinedFunction, SourceArrayRefinementError> {
        self.expect_word("fn")?;
        let name = self.expect_ident()?;
        self.expect_symbol(Symbol::LeftParen)?;
        let mut params = Vec::new();
        while !self.peek_symbol(Symbol::RightParen) {
            let pname = self.expect_ident()?;
            self.expect_symbol(Symbol::Colon)?;
            let ty = self.parse_param_type(&pname)?;
            params.push(RefinedParam { name: pname, ty });
            if self.peek_symbol(Symbol::Comma) {
                self.bump()?;
            } else {
                break;
            }
        }
        self.expect_symbol(Symbol::RightParen)?;
        let return_type = if self.peek_symbol(Symbol::Arrow) {
            self.bump()?;
            match self.expect_ident()?.as_str() {
                "unit" | "void" => None,
                "u8" => Some(RefinedElemType::U8),
                "i64" => Some(RefinedElemType::I64),
                other => {
                    return Err(SourceArrayRefinementError {
                        message: format!("unsupported return type `{other}`"),
                    });
                }
            }
        } else {
            None
        };
        let body = self.parse_block()?;
        Ok(RefinedFunction {
            name,
            params,
            return_type,
            body,
        })
    }

    fn parse_elem_type(&mut self) -> Result<RefinedElemType, SourceArrayRefinementError> {
        match self.expect_ident()?.as_str() {
            "u8" => Ok(RefinedElemType::U8),
            "i64" => Ok(RefinedElemType::I64),
            other => Err(SourceArrayRefinementError {
                message: format!("unsupported array element type `{other}`"),
            }),
        }
    }

    fn parse_bound(&mut self) -> Result<RefinedBound, SourceArrayRefinementError> {
        match self.bump()? {
            TokenKind::Integer(s) => {
                let len = s.parse::<u64>().map_err(|_| SourceArrayRefinementError {
                    message: format!("invalid array length `{s}`"),
                })?;
                Ok(RefinedBound::Const(len))
            }
            TokenKind::Word(name) => Ok(RefinedBound::Symbolic(name)),
            other => Err(SourceArrayRefinementError {
                message: format!("expected array bound, got `{other:?}`"),
            }),
        }
    }

    fn parse_param_type(
        &mut self,
        param_name: &str,
    ) -> Result<RefinedParamType, SourceArrayRefinementError> {
        let head = self.expect_ident()?;
        match head.as_str() {
            "array" => {
                self.expect_symbol(Symbol::Less)?;
                let elem = self.parse_elem_type()?;
                self.expect_symbol(Symbol::Comma)?;
                let len = match self.parse_bound()? {
                    RefinedBound::Const(n) => n,
                    RefinedBound::Symbolic(s) => {
                        return Err(SourceArrayRefinementError {
                            message: format!(
                                "fixed `array<T, N>` requires constant length, got `{s}`"
                            ),
                        });
                    }
                };
                self.expect_symbol(Symbol::Greater)?;
                Ok(RefinedParamType::FixedArray { elem, len })
            }
            "slice" => {
                self.expect_symbol(Symbol::Less)?;
                let elem = self.parse_elem_type()?;
                let len_name = if self.peek_symbol(Symbol::Comma) {
                    self.bump()?;
                    self.expect_ident()?
                } else {
                    param_name.to_owned()
                };
                self.expect_symbol(Symbol::Greater)?;
                Ok(RefinedParamType::Slice { elem, len_name })
            }
            "index" => {
                self.expect_symbol(Symbol::Less)?;
                let bound = self.parse_bound()?;
                self.expect_symbol(Symbol::Greater)?;
                Ok(RefinedParamType::RefinedIndex { bound })
            }
            "usize" => Ok(RefinedParamType::Usize),
            "i64" => Ok(RefinedParamType::I64),
            other => Err(SourceArrayRefinementError {
                message: format!("unsupported refined parameter type `{other}`"),
            }),
        }
    }

    fn parse_block(&mut self) -> Result<Vec<RefinedStmt>, SourceArrayRefinementError> {
        self.expect_symbol(Symbol::LeftBrace)?;
        let mut stmts = Vec::new();
        while !self.peek_symbol(Symbol::RightBrace) {
            stmts.push(self.parse_stmt()?);
        }
        self.expect_symbol(Symbol::RightBrace)?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<RefinedStmt, SourceArrayRefinementError> {
        if self.peek_word("let") {
            self.bump()?;
            let name = self.expect_ident()?;
            if self.peek_symbol(Symbol::Colon) {
                self.bump()?;
                let ty_word = self.expect_ident()?;
                if ty_word == "array" {
                    self.expect_symbol(Symbol::Less)?;
                    let elem = self.parse_elem_type()?;
                    self.expect_symbol(Symbol::Comma)?;
                    let RefinedBound::Const(len) = self.parse_bound()? else {
                        return Err(SourceArrayRefinementError {
                            message: "local `array<T, N>` requires constant length".to_owned(),
                        });
                    };
                    self.expect_symbol(Symbol::Greater)?;
                    self.expect_symbol(Symbol::Semicolon)?;
                    return Ok(RefinedStmt::LetFixedArray { name, elem, len });
                }
                if ty_word == "index" {
                    self.expect_symbol(Symbol::Less)?;
                    let bound = self.parse_bound()?;
                    self.expect_symbol(Symbol::Greater)?;
                    self.expect_symbol(Symbol::Equal)?;
                    let value = self.parse_expr()?;
                    self.expect_symbol(Symbol::Semicolon)?;
                    return Ok(RefinedStmt::LetIndex {
                        name,
                        bound: Some(bound),
                        value,
                    });
                }
                return Err(SourceArrayRefinementError {
                    message: format!("unsupported local type `{ty_word}`"),
                });
            }
            self.expect_symbol(Symbol::Equal)?;
            let first = self.parse_expr()?;
            if let RefinedExpr::Var(array) = &first
                && self.peek_symbol(Symbol::LeftBracket)
            {
                self.bump()?;
                let index = self.parse_expr()?;
                self.expect_symbol(Symbol::RightBracket)?;
                self.expect_symbol(Symbol::Semicolon)?;
                return Ok(RefinedStmt::ArrayRead {
                    binding: name,
                    array: array.clone(),
                    index,
                });
            }
            self.expect_symbol(Symbol::Semicolon)?;
            return Ok(RefinedStmt::LetIndex {
                name,
                bound: None,
                value: first,
            });
        }

        if self.peek_word("if") {
            self.bump()?;
            let has_paren = self.peek_symbol(Symbol::LeftParen);
            if has_paren {
                self.bump()?;
            }
            let var = self.expect_ident()?;
            self.expect_symbol(Symbol::Less)?;
            let bound = if self.peek_word("len") {
                self.bump()?;
                self.expect_symbol(Symbol::LeftParen)?;
                let arr = self.expect_ident()?;
                self.expect_symbol(Symbol::RightParen)?;
                RefinedBound::Symbolic(arr)
            } else {
                self.parse_bound()?
            };
            if has_paren {
                self.expect_symbol(Symbol::RightParen)?;
            }
            let then_body = self.parse_block()?;
            let else_body = if self.peek_word("else") {
                self.bump()?;
                self.parse_block()?
            } else {
                Vec::new()
            };
            return Ok(RefinedStmt::IfLt {
                var,
                bound,
                then_body,
                else_body,
            });
        }

        if self.peek_word("return") {
            self.bump()?;
            let expr = if self.peek_symbol(Symbol::Semicolon) {
                None
            } else {
                Some(self.parse_expr()?)
            };
            self.expect_symbol(Symbol::Semicolon)?;
            return Ok(RefinedStmt::Return(expr));
        }

        // Array write: `a[i] = val;`
        let array = self.expect_ident()?;
        self.expect_symbol(Symbol::LeftBracket)?;
        let index = self.parse_expr()?;
        self.expect_symbol(Symbol::RightBracket)?;
        self.expect_symbol(Symbol::Equal)?;
        let value = self.parse_expr()?;
        self.expect_symbol(Symbol::Semicolon)?;
        Ok(RefinedStmt::ArrayWrite {
            array,
            index,
            value,
        })
    }

    fn parse_expr(&mut self) -> Result<RefinedExpr, SourceArrayRefinementError> {
        match self.bump()? {
            TokenKind::Integer(s) => {
                let v = s.parse::<i64>().map_err(|_| SourceArrayRefinementError {
                    message: format!("integer literal out of range: `{s}`"),
                })?;
                Ok(RefinedExpr::IntLit(v))
            }
            TokenKind::Word(w) => Ok(RefinedExpr::Var(w)),
            other => Err(SourceArrayRefinementError {
                message: format!("expected expression, got `{other:?}`"),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_checks_and_emits_refined_array_and_slice_program() {
        let src = r#"
module demo;

fn write_fixed(buf: array<u8, 64>, i: index<64>) -> u8 {
    buf[i] = 9;
    let out = buf[i];
    return out;
}

fn write_slice(s: slice<u8, s>, i: usize) -> u8 {
    if (i < len(s)) {
        s[i] = 5;
        let out = s[i];
        return out;
    }
    return 0;
}
"#;
        let c =
            compile_refined_array_source_to_c(src).expect("valid refined program should compile");
        assert!(c.contains("uint8_t write_fixed(uint8_t buf[64], size_t i)"));
        assert!(c.contains("uint8_t write_slice(qcore_u8_slice_t s, size_t i)"));
        assert!(c.contains("if (i < s.len)"));
    }

    #[test]
    fn refuses_unrefined_index_fail_closed() {
        let src = r#"
fn bad(buf: array<u8, 16>, i: usize) -> u8 {
    let out = buf[i];
    return out;
}
"#;
        let err = compile_refined_array_source_to_c(src).expect_err("unrefined index must fail");
        assert!(err.message.contains("unproved"));
    }
}
