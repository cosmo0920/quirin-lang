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

//! Standalone frontend parser for inline `quant variant { ... };` blocks
//! inside `contract { ... }` declarations.
//!
//! Grammar:
//! ```text
//! quant variant {
//!     on_return(OP, K) carries FRAGMENT;
//!     ...
//! };
//! ```
//! where:
//! - `OP` is one of `eq`, `ne`, `lt`, `le`, `gt`, `ge`
//! - `K` is a canonical signed 32-bit decimal integer (no `-0`, no leading zeros)
//! - `FRAGMENT` is one of:
//!   - `none`
//!   - `custody(IDENT)`
//!   - `out(IDENT, nonnull | nullable)`
//!   - `written(IDENT)`

use crate::lexer::{Span, Symbol as S, Token, TokenKind, lex};
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};

/// A resource or output fragment carried by one `quant variant` arm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedQuantVariantFragment {
    None,
    Custody(String),
    Out { param: String, nullable: bool },
    Written(String),
}

/// One `on_return(OP, K) carries FRAGMENT;` arm inside a `quant variant` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedQuantVariantArm {
    pub relation: ReturnRelation,
    pub fragment: ParsedQuantVariantFragment,
    pub span: Span,
}

/// A parsed inline `quant variant { ... };` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedQuantVariantBlock {
    pub arms: Vec<ParsedQuantVariantArm>,
    pub span: Span,
}

struct Reader<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<&TokenKind> {
        self.tokens.get(self.pos).map(|token| &token.kind)
    }

    fn peek_span(&self) -> Option<Span> {
        self.tokens.get(self.pos).map(|token| token.span)
    }

    fn eat_symbol(&mut self, symbol: S) -> bool {
        if self.peek() != Some(&TokenKind::Symbol(symbol)) {
            return false;
        }
        self.pos += 1;
        true
    }

    fn symbol(&mut self, symbol: S) -> Result<Span, String> {
        let Some(token) = self.tokens.get(self.pos) else {
            return Err(format!("expected {symbol:?}, found end of token stream"));
        };
        if token.kind != TokenKind::Symbol(symbol) {
            return Err(format!("expected {symbol:?}, found {:?}", token.kind));
        }
        self.pos += 1;
        Ok(token.span)
    }

    fn word(&mut self, expected: &str) -> Result<Span, String> {
        let Some(token) = self.tokens.get(self.pos) else {
            return Err(format!("expected `{expected}`, found end of token stream"));
        };
        if !matches!(&token.kind, TokenKind::Word(word) if word == expected) {
            return Err(format!("expected `{expected}`, found {:?}", token.kind));
        }
        self.pos += 1;
        Ok(token.span)
    }

    fn ident(&mut self) -> Result<String, String> {
        let Some(TokenKind::Word(word)) = self.peek() else {
            return Err("expected an identifier".into());
        };
        let name = word.clone();
        self.pos += 1;
        Ok(name)
    }

    fn parse_i32_constant(&mut self) -> Result<i64, String> {
        let negative = self.eat_symbol(S::Minus);
        let Some(TokenKind::Integer(digits)) = self.peek() else {
            return Err("expected a signed 32-bit decimal constant".into());
        };
        if digits.is_empty()
            || !digits.bytes().all(|b| b.is_ascii_digit())
            || (digits.starts_with('0') && (negative || digits.len() != 1))
        {
            return Err(format!(
                "expected a canonical signed 32-bit decimal constant, found `{}{digits}`",
                if negative { "-" } else { "" }
            ));
        }
        let magnitude = digits
            .parse::<i64>()
            .map_err(|_| "return-code constant overflows i32".to_string())?;
        let value = if negative { -magnitude } else { magnitude };
        i32::try_from(value).map_err(|_| "return-code constant overflows i32".to_string())?;
        self.pos += 1;
        Ok(value)
    }

    fn parse_relation(&mut self) -> Result<ReturnRelation, String> {
        self.symbol(S::LeftParen)?;
        let op_word = self.ident()?;
        let op = RelationOp::from_spelling(&op_word).ok_or_else(|| {
            format!(
                "expected a return-code relation (`eq`, `ne`, `lt`, `le`, `gt`, `ge`), found `{op_word}`"
            )
        })?;
        self.symbol(S::Comma)?;
        let constant = self.parse_i32_constant()?;
        self.symbol(S::RightParen)?;
        Ok(ReturnRelation::new(op, constant))
    }

    fn parse_fragment(&mut self) -> Result<ParsedQuantVariantFragment, String> {
        let kind = self.ident()?;
        match kind.as_str() {
            "none" => Ok(ParsedQuantVariantFragment::None),
            "custody" => {
                self.symbol(S::LeftParen)?;
                let param = self.ident()?;
                self.symbol(S::RightParen)?;
                Ok(ParsedQuantVariantFragment::Custody(param))
            }
            "out" => {
                self.symbol(S::LeftParen)?;
                let param = self.ident()?;
                self.symbol(S::Comma)?;
                let nullability = self.ident()?;
                let nullable = match nullability.as_str() {
                    "nonnull" => false,
                    "nullable" => true,
                    other => {
                        return Err(format!(
                            "expected `nonnull` or `nullable` in `out` fragment, found `{other}`"
                        ));
                    }
                };
                self.symbol(S::RightParen)?;
                Ok(ParsedQuantVariantFragment::Out { param, nullable })
            }
            "written" => {
                self.symbol(S::LeftParen)?;
                let param = self.ident()?;
                self.symbol(S::RightParen)?;
                Ok(ParsedQuantVariantFragment::Written(param))
            }
            other => Err(format!(
                "unknown quant variant fragment `{other}`; expected `none`, `custody`, `out`, or `written`"
            )),
        }
    }
}

/// Parses an inline `quant variant { on_return(OP, K) carries FRAGMENT; ... };`
/// block starting at `start` (the `quant` token) and returns the parsed block
/// together with the token index immediately after the closing semicolon.
pub fn parse_quant_variant_block(
    tokens: &[Token],
    start: usize,
) -> Result<(ParsedQuantVariantBlock, usize), String> {
    let mut r = Reader { tokens, pos: start };
    let block_start = r.word("quant")?.start;
    r.word("variant")?;
    r.symbol(S::LeftBrace)?;

    let mut arms = Vec::new();
    while !r.eat_symbol(S::RightBrace) {
        if matches!(r.peek(), None | Some(TokenKind::Eof)) {
            return Err("unexpected end of input in quant variant block; expected `}`".into());
        }
        let arm_start = r
            .peek_span()
            .ok_or_else(|| "unexpected end of input in quant variant block".to_string())?
            .start;
        r.word("on_return")?;
        let relation = r.parse_relation()?;
        r.word("carries")?;
        let fragment = r.parse_fragment()?;
        let arm_end = r.symbol(S::Semicolon)?.end;
        arms.push(ParsedQuantVariantArm {
            relation,
            fragment,
            span: Span {
                start: arm_start,
                end: arm_end,
            },
        });
    }

    let block_end = r.symbol(S::Semicolon)?.end;
    if arms.is_empty() {
        return Err("quant variant block requires at least one arm".into());
    }

    Ok((
        ParsedQuantVariantBlock {
            arms,
            span: Span {
                start: block_start,
                end: block_end,
            },
        },
        r.pos,
    ))
}

/// Lexes `source` and parses a single `quant variant { ... };` block,
/// rejecting any trailing tokens.
pub fn parse_quant_variant_block_source(source: &str) -> Result<ParsedQuantVariantBlock, String> {
    let tokens = lex(source).map_err(|err| err.to_string())?;
    let (block, next_pos) = parse_quant_variant_block(&tokens, 0)?;
    match tokens.get(next_pos) {
        None
        | Some(Token {
            kind: TokenKind::Eof,
            ..
        }) => Ok(block),
        Some(token) => Err(format!(
            "unexpected trailing token {:?} after quant variant block",
            token.kind
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_two_arm_custody_and_none_block() {
        let src = "\
quant variant {
    on_return(eq, 0) carries none;
    on_return(ne, 0) carries custody(handle);
};";
        let block = parse_quant_variant_block_source(src).expect("valid 2-arm block");
        assert_eq!(
            block.span,
            Span {
                start: 0,
                end: src.len()
            }
        );
        assert_eq!(block.arms.len(), 2);
        assert_eq!(
            block.arms[0].relation,
            ReturnRelation::new(RelationOp::Eq, 0)
        );
        assert_eq!(block.arms[0].fragment, ParsedQuantVariantFragment::None);
        assert_eq!(
            block.arms[1].relation,
            ReturnRelation::new(RelationOp::Ne, 0)
        );
        assert_eq!(
            block.arms[1].fragment,
            ParsedQuantVariantFragment::Custody("handle".into())
        );
    }

    #[test]
    fn parses_three_arm_out_and_written_block() {
        let src = "\
quant variant {
    on_return(gt, 0) carries written(buf);
    on_return(eq, 0) carries out(res, nonnull);
    on_return(lt, 0) carries out(err_info, nullable);
};";
        let block = parse_quant_variant_block_source(src).expect("valid 3-arm block");
        assert_eq!(block.arms.len(), 3);
        assert_eq!(
            block.arms[0].relation,
            ReturnRelation::new(RelationOp::Gt, 0)
        );
        assert_eq!(
            block.arms[0].fragment,
            ParsedQuantVariantFragment::Written("buf".into())
        );
        assert_eq!(
            block.arms[1].relation,
            ReturnRelation::new(RelationOp::Eq, 0)
        );
        assert_eq!(
            block.arms[1].fragment,
            ParsedQuantVariantFragment::Out {
                param: "res".into(),
                nullable: false,
            }
        );
        assert_eq!(
            block.arms[2].relation,
            ReturnRelation::new(RelationOp::Lt, 0)
        );
        assert_eq!(
            block.arms[2].fragment,
            ParsedQuantVariantFragment::Out {
                param: "err_info".into(),
                nullable: true,
            }
        );
    }

    #[test]
    fn parses_all_relation_ops_and_i32_bounds() {
        let src = "\
quant variant {
    on_return(le, -2147483648) carries none;
    on_return(ge, 2147483647) carries custody(p);
    on_return(eq, -1) carries written(out_buf);
};";
        let block = parse_quant_variant_block_source(src).expect("valid i32 bounds");
        assert_eq!(block.arms.len(), 3);
        assert_eq!(
            block.arms[0].relation,
            ReturnRelation::new(RelationOp::Le, i64::from(i32::MIN))
        );
        assert_eq!(
            block.arms[1].relation,
            ReturnRelation::new(RelationOp::Ge, i64::from(i32::MAX))
        );
        assert_eq!(
            block.arms[2].relation,
            ReturnRelation::new(RelationOp::Eq, -1)
        );
    }

    #[test]
    fn parses_embedded_block_at_nonzero_start_index() {
        let src = "contract { quant variant { on_return(eq, 0) carries none; }; }";
        let tokens = lex(src).expect("lex");
        // Tokens: `contract` (0), `{` (1), `quant` (2), ...
        let (block, next_pos) =
            parse_quant_variant_block(&tokens, 2).expect("parse embedded block");
        assert_eq!(block.arms.len(), 1);
        assert_eq!(
            tokens[next_pos].kind,
            TokenKind::Symbol(S::RightBrace),
            "next_pos should point immediately after the block's closing semicolon"
        );
        assert_eq!(
            &src[block.span.start..block.span.end],
            "quant variant { on_return(eq, 0) carries none; };"
        );
    }

    #[test]
    fn rejects_empty_block() {
        let err = parse_quant_variant_block_source("quant variant { };")
            .expect_err("empty block must fail");
        assert!(err.contains("at least one arm"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_bad_relation_op() {
        let err = parse_quant_variant_block_source(
            "quant variant { on_return(approx, 0) carries none; };",
        )
        .expect_err("bad op must fail");
        assert!(err.contains("relation"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_negative_zero() {
        let err =
            parse_quant_variant_block_source("quant variant { on_return(eq, -0) carries none; };")
                .expect_err("-0 must fail");
        assert!(err.contains("canonical"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_leading_zero() {
        let err =
            parse_quant_variant_block_source("quant variant { on_return(eq, 01) carries none; };")
                .expect_err("01 must fail");
        assert!(err.contains("canonical"), "unexpected error: {err}");

        let err_neg =
            parse_quant_variant_block_source("quant variant { on_return(eq, -01) carries none; };")
                .expect_err("-01 must fail");
        assert!(err_neg.contains("canonical"), "unexpected error: {err_neg}");
    }

    #[test]
    fn rejects_i32_overflow() {
        let err_pos = parse_quant_variant_block_source(
            "quant variant { on_return(eq, 2147483648) carries none; };",
        )
        .expect_err("i32::MAX + 1 must fail");
        assert!(
            err_pos.contains("overflows i32"),
            "unexpected error: {err_pos}"
        );

        let err_neg = parse_quant_variant_block_source(
            "quant variant { on_return(eq, -2147483649) carries none; };",
        )
        .expect_err("i32::MIN - 1 must fail");
        assert!(
            err_neg.contains("overflows i32"),
            "unexpected error: {err_neg}"
        );
    }

    #[test]
    fn rejects_missing_arm_semicolon() {
        let err =
            parse_quant_variant_block_source("quant variant { on_return(eq, 0) carries none };")
                .expect_err("missing arm semicolon must fail");
        assert!(err.contains("Semicolon"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_missing_closing_semicolon() {
        let err =
            parse_quant_variant_block_source("quant variant { on_return(eq, 0) carries none; }")
                .expect_err("missing closing semicolon must fail");
        assert!(err.contains("Semicolon"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_unknown_fragment() {
        let err = parse_quant_variant_block_source(
            "quant variant { on_return(eq, 0) carries protocol(p); };",
        )
        .expect_err("unknown fragment must fail");
        assert!(
            err.contains("unknown quant variant fragment"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn rejects_invalid_out_nullability() {
        let err = parse_quant_variant_block_source(
            "quant variant { on_return(eq, 0) carries out(p, maybe); };",
        )
        .expect_err("invalid out nullability must fail");
        assert!(err.contains("nonnull"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_trailing_tokens() {
        let err = parse_quant_variant_block_source(
            "quant variant { on_return(eq, 0) carries none; }; extra",
        )
        .expect_err("trailing tokens must fail");
        assert!(err.contains("trailing token"), "unexpected error: {err}");
    }
}
