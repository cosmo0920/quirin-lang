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

//! Body-verified pure read-only scalar-returning same-unit callees for the
//! pointer-return `may_bind` root check (W48-POINTER-RETURN-THROUGH-CALL-ACTUAL-ROOT).
//!
//! This is strictly narrower than a `Borrowed` contract mode: a `Borrowed`
//! contract or bodyless declaration is never trusted as a read-only frame.
//! Only a uniquely defined same-unit scalar-returning 1-parameter function
//! whose actual C body is verified to perform zero writes, zero calls, zero
//! address-taking, and zero escapes/releases — reading only its formal pointer
//! (for null checks) and its direct/embedded fields plus literals/constants —
//! is certified. At a call site, only a direct call passing `ROOT` or
//! `&ROOT->field[.field]*` is masked for the `may_bind` check; every other
//! occurrence and the ordinary call obligation remain in force.

use std::collections::{BTreeMap, BTreeSet};

use crate::legacy_c::{Token, find_function_body, matching};
use crate::typed_field_access::bound_names;

fn is_ident(text: &str) -> bool {
    text.as_bytes()
        .first()
        .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
        && text.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn is_keyword(text: &str) -> bool {
    matches!(
        text,
        "auto"
            | "break"
            | "case"
            | "char"
            | "const"
            | "continue"
            | "default"
            | "do"
            | "double"
            | "else"
            | "enum"
            | "extern"
            | "float"
            | "for"
            | "goto"
            | "if"
            | "inline"
            | "int"
            | "long"
            | "register"
            | "restrict"
            | "return"
            | "short"
            | "signed"
            | "sizeof"
            | "static"
            | "struct"
            | "switch"
            | "typedef"
            | "union"
            | "unsigned"
            | "void"
            | "volatile"
            | "while"
            | "_Alignas"
            | "_Alignof"
            | "_Atomic"
            | "_Bool"
            | "_Complex"
            | "_Generic"
            | "_Imaginary"
            | "_Noreturn"
            | "_Static_assert"
            | "_Thread_local"
            | "typeof"
            | "__typeof"
            | "__typeof__"
            | "__extension__"
            | "__inline"
            | "__inline__"
            | "__restrict"
            | "__restrict__"
            | "__attribute__"
            | "__asm"
            | "__asm__"
            | "asm"
    )
}

fn is_user_ident(text: &str) -> bool {
    is_ident(text) && !is_keyword(text)
}

fn is_literal(text: &str) -> bool {
    let bytes = text.as_bytes();
    matches!(bytes.first(), Some(b'0'..=b'9') | Some(b'\''))
}

/// Skip `__attribute__((...))` groups in a declaration prefix.
fn strip_attributes<'a>(prefix: &[&'a str]) -> Option<Vec<&'a str>> {
    let mut out = Vec::with_capacity(prefix.len());
    let mut i = 0;
    while i < prefix.len() {
        if prefix[i] == "__attribute__" {
            if prefix.get(i + 1) != Some(&"(") {
                return None;
            }
            let mut depth = 0usize;
            let mut j = i + 1;
            while j < prefix.len() {
                match prefix[j] {
                    "(" => depth += 1,
                    ")" => {
                        depth -= 1;
                        if depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if depth != 0 {
                return None;
            }
            i = j;
        } else {
            out.push(prefix[i]);
            i += 1;
        }
    }
    Some(out)
}

/// Check that the return-type prefix preceding a function name is a non-void,
/// non-pointer, non-aggregate scalar type (handling `static`, `inline`,
/// `__attribute__((...))`, typedefs, `enum Tag`, etc.).
fn valid_scalar_return_prefix(prefix: &[&str]) -> bool {
    let Some(cleaned) = strip_attributes(prefix) else {
        return false;
    };
    let mut type_tokens = Vec::new();
    for &tok in &cleaned {
        match tok {
            "static" | "inline" | "__inline" | "__inline__" | "extern" | "__extension__"
            | "const" => {}
            "*" | "void" | "struct" | "union" | "volatile" | "_Atomic" | "(" | ")" | "[" | "]"
            | "," | ";" | "=" | "typedef" => return false,
            _ if is_ident(tok) => type_tokens.push(tok),
            _ => return false,
        }
    }
    !type_tokens.is_empty()
}

/// Parse a single-parameter pointer signature `[const] [struct] T * [const] [restrict] param`.
/// Returns `Some(param_name)` if valid, `None` otherwise.
fn parse_single_pointer_param<'a>(params: &[&'a str]) -> Option<&'a str> {
    if params.is_empty() || params.contains(&",") || params.contains(&".") {
        return None;
    }
    let cleaned = strip_attributes(params)?;
    let star_positions: Vec<usize> = cleaned
        .iter()
        .enumerate()
        .filter_map(|(i, &t)| (t == "*").then_some(i))
        .collect();
    // Require exactly one `*` (a single-level pointer parameter).
    let [star] = star_positions.as_slice() else {
        return None;
    };
    let before = &cleaned[..*star];
    let after = &cleaned[*star + 1..];
    if before.is_empty() || after.is_empty() {
        return None;
    }
    // Pointee type tokens: identifiers/type-specifiers only, no volatile/_Atomic/punctuators.
    let mut has_type_name = false;
    for &tok in before {
        if matches!(tok, "volatile" | "_Atomic") || !is_ident(tok) {
            return None;
        }
        if !matches!(tok, "const" | "struct" | "union" | "enum") {
            has_type_name = true;
        }
    }
    if !has_type_name {
        return None;
    }
    // After `*`: optional `const`/`restrict` qualifiers followed by one parameter name.
    let (&param_name, quals) = after.split_last()?;
    if !is_user_ident(param_name) {
        return None;
    }
    for &q in quals {
        if !matches!(q, "const" | "restrict" | "__restrict" | "__restrict__") {
            return None;
        }
    }
    Some(param_name)
}

/// Strict recursive-descent validator for a pure, side-effect-free scalar
/// expression over `param` (zero writes, zero calls, zero unary `&`, zero
/// unary `*`, zero `++`/`--`, zero subscripts).
struct PureExprParser<'a> {
    words: &'a [&'a str],
    pos: usize,
    param: &'a str,
}

impl<'a> PureExprParser<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.words.get(self.pos).copied()
    }

    fn peek2(&self) -> Option<(&'a str, &'a str)> {
        Some((*self.words.get(self.pos)?, *self.words.get(self.pos + 1)?))
    }

    fn eat(&mut self, expected: &str) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat2(&mut self, a: &str, b: &str) -> bool {
        if self.peek2() == Some((a, b)) {
            self.pos += 2;
            true
        } else {
            false
        }
    }

    fn parse_all(words: &'a [&'a str], param: &'a str) -> bool {
        if words.is_empty() {
            return false;
        }
        // Reject a bare `return param;` as the entire expression.
        if words == [param] {
            return false;
        }
        let mut p = Self {
            words,
            pos: 0,
            param,
        };
        p.expr() && p.pos == words.len()
    }

    fn expr(&mut self) -> bool {
        self.ternary()
    }

    fn ternary(&mut self) -> bool {
        if !self.log_or() {
            return false;
        }
        if self.eat("?") {
            if !self.expr() || !self.eat(":") || !self.ternary() {
                return false;
            }
        }
        true
    }

    fn log_or(&mut self) -> bool {
        if !self.log_and() {
            return false;
        }
        while self.eat2("|", "|") {
            if !self.log_and() {
                return false;
            }
        }
        true
    }

    fn log_and(&mut self) -> bool {
        if !self.bit_or() {
            return false;
        }
        while self.eat2("&", "&") {
            if !self.bit_or() {
                return false;
            }
        }
        true
    }

    fn bit_or(&mut self) -> bool {
        if !self.bit_xor() {
            return false;
        }
        while self.peek() == Some("|")
            && !matches!(self.words.get(self.pos + 1), Some(&"|") | Some(&"="))
        {
            self.pos += 1;
            if !self.bit_xor() {
                return false;
            }
        }
        true
    }

    fn bit_xor(&mut self) -> bool {
        if !self.bit_and() {
            return false;
        }
        while self.peek() == Some("^") && self.words.get(self.pos + 1) != Some(&"=") {
            self.pos += 1;
            if !self.bit_and() {
                return false;
            }
        }
        true
    }

    fn bit_and(&mut self) -> bool {
        if !self.equality() {
            return false;
        }
        while self.peek() == Some("&")
            && !matches!(self.words.get(self.pos + 1), Some(&"&") | Some(&"="))
        {
            self.pos += 1;
            if !self.equality() {
                return false;
            }
        }
        true
    }

    fn equality(&mut self) -> bool {
        if !self.relational() {
            return false;
        }
        while self.eat2("=", "=") || self.eat2("!", "=") {
            if !self.relational() {
                return false;
            }
        }
        true
    }

    fn relational(&mut self) -> bool {
        if !self.shift() {
            return false;
        }
        loop {
            if self.eat2("<", "=") || self.eat2(">", "=") {
                if !self.shift() {
                    return false;
                }
            } else if self.peek() == Some("<") && self.words.get(self.pos + 1) != Some(&"<") {
                self.pos += 1;
                if !self.shift() {
                    return false;
                }
            } else if self.peek() == Some(">") && self.words.get(self.pos + 1) != Some(&">") {
                self.pos += 1;
                if !self.shift() {
                    return false;
                }
            } else {
                break;
            }
        }
        true
    }

    fn shift(&mut self) -> bool {
        if !self.additive() {
            return false;
        }
        loop {
            let is_shift = matches!(self.peek2(), Some(("<", "<")) | Some((">", ">")))
                && self.words.get(self.pos + 2) != Some(&"=");
            if !is_shift {
                break;
            }
            self.pos += 2;
            if !self.additive() {
                return false;
            }
        }
        true
    }

    fn additive(&mut self) -> bool {
        if !self.multiplicative() {
            return false;
        }
        loop {
            if self.peek() == Some("+")
                && !matches!(self.words.get(self.pos + 1), Some(&"+") | Some(&"="))
            {
                self.pos += 1;
                if !self.multiplicative() {
                    return false;
                }
            } else if self.peek() == Some("-")
                && !matches!(
                    self.words.get(self.pos + 1),
                    Some(&"-") | Some(&"=") | Some(&">")
                )
            {
                self.pos += 1;
                if !self.multiplicative() {
                    return false;
                }
            } else {
                break;
            }
        }
        true
    }

    fn multiplicative(&mut self) -> bool {
        if !self.unary() {
            return false;
        }
        while matches!(self.peek(), Some("*") | Some("/") | Some("%"))
            && self.words.get(self.pos + 1) != Some(&"=")
        {
            self.pos += 1;
            if !self.unary() {
                return false;
            }
        }
        true
    }

    fn unary(&mut self) -> bool {
        // Unary `&` (address-of), unary `*` (deref), `++`, and `--` are
        // intentionally excluded so they always fail closed.
        match self.peek() {
            Some("!") if self.words.get(self.pos + 1) != Some(&"=") => {
                self.pos += 1;
                self.unary()
            }
            Some("~") => {
                self.pos += 1;
                self.unary()
            }
            Some("+") if !matches!(self.words.get(self.pos + 1), Some(&"+") | Some(&"=")) => {
                self.pos += 1;
                self.unary()
            }
            Some("-")
                if !matches!(
                    self.words.get(self.pos + 1),
                    Some(&"-") | Some(&"=") | Some(&">")
                ) =>
            {
                self.pos += 1;
                self.unary()
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> bool {
        // Null pointer constant `(void *) 0` (e.g. expanded from `NULL`).
        if self.words.get(self.pos..self.pos + 5) == Some(&["(", "void", "*", ")", "0"]) {
            self.pos += 5;
            return true;
        }
        if self.eat("(") {
            return self.expr() && self.eat(")");
        }
        let Some(tok) = self.peek() else {
            return false;
        };
        if is_literal(tok) {
            self.pos += 1;
            return true;
        }
        if tok == self.param {
            self.pos += 1;
            if self.eat2("-", ">") {
                let Some(field) = self.peek() else {
                    return false;
                };
                if !is_user_ident(field) {
                    return false;
                }
                self.pos += 1;
                while self.eat(".") {
                    let Some(sub) = self.peek() else {
                        return false;
                    };
                    if !is_user_ident(sub) {
                        return false;
                    }
                    self.pos += 1;
                }
            }
            // Reject calls `p(...)`, subscripts `p[...]`, chained `->`, or `.` on `p`.
            return !matches!(self.peek(), Some("(") | Some("[") | Some("."))
                && self.peek2() != Some(("-", ">"));
        }
        // Constant / enum identifier (e.g. `NULL`, `true`, `false`, `cJSON_String`).
        // Reject calls (`ident(...)`), subscripts, and member accesses.
        if is_user_ident(tok) {
            self.pos += 1;
            return !matches!(self.peek(), Some("(") | Some("[") | Some("."))
                && self.peek2() != Some(("-", ">"));
        }
        false
    }
}

/// Validate that a callee body is either:
/// - `return <pure_expr> ;`
/// - `if ( <pure_expr> ) { return <pure_expr> ; } return <pure_expr> ;`
/// - `if ( <pure_expr> ) return <pure_expr> ; return <pure_expr> ;`
fn valid_read_only_body(body: &[&str], param: &str) -> bool {
    let rest = if body.first() == Some(&"if") {
        if body.get(1) != Some(&"(") {
            return false;
        }
        let mut depth = 0usize;
        let mut close_cond = None;
        for (i, &tok) in body.iter().enumerate().skip(1) {
            match tok {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        close_cond = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close_cond) = close_cond else {
            return false;
        };
        if !PureExprParser::parse_all(&body[2..close_cond], param) {
            return false;
        }
        let after_cond = &body[close_cond + 1..];
        if after_cond.first() == Some(&"{") {
            let Some(close_brace) = after_cond.iter().position(|&t| t == "}") else {
                return false;
            };
            let then_body = &after_cond[1..close_brace];
            if then_body.first() != Some(&"return") || then_body.last() != Some(&";") {
                return false;
            }
            if !PureExprParser::parse_all(&then_body[1..then_body.len() - 1], param) {
                return false;
            }
            &after_cond[close_brace + 1..]
        } else {
            let Some(semi) = after_cond.iter().position(|&t| t == ";") else {
                return false;
            };
            let then_stmt = &after_cond[..=semi];
            if then_stmt.first() != Some(&"return") {
                return false;
            }
            if !PureExprParser::parse_all(&then_stmt[1..semi], param) {
                return false;
            }
            &after_cond[semi + 1..]
        }
    } else {
        body
    };

    if rest.first() != Some(&"return") || rest.last() != Some(&";") {
        return false;
    }
    // Ensure there are no extra semicolons (no second statement).
    let expr = &rest[1..rest.len() - 1];
    if expr.contains(&";") {
        return false;
    }
    PureExprParser::parse_all(expr, param)
}

/// Scan the translation unit's token stream at file scope and return the set
/// of uniquely defined, body-verified pure read-only scalar-returning
/// 1-parameter callees.
///
/// Bodyless declarations (including `extern` functions with `Borrowed`
/// contracts) have no body and are never returned.
pub(crate) fn certified_callees(tokens: &[Token]) -> BTreeSet<String> {
    let mut candidates: BTreeMap<String, Option<bool>> = BTreeMap::new();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < tokens.len() {
        let text = tokens[i].text.as_str();
        if text == "{" {
            depth += 1;
            i += 1;
            continue;
        }
        if text == "}" {
            depth = depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if depth == 0
            && is_user_ident(text)
            && tokens.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close_paren) = matching(tokens, i + 1, "(", ")")
            && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
            && let Some(close_brace) = matching(tokens, close_paren + 1, "{", "}")
        {
            let name = text.to_owned();
            let entry = candidates.entry(name).or_insert(None);
            if entry.is_some() {
                // Duplicate file-scope definition: fail-closed.
                *entry = Some(false);
            } else {
                // Collect return-type prefix back to previous `;` or `}`.
                let prefix_start = (0..i)
                    .rev()
                    .find(|&k| matches!(tokens[k].text.as_str(), ";" | "}"))
                    .map_or(0, |k| k + 1);
                let prefix: Vec<&str> = tokens[prefix_start..i]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect();
                let params: Vec<&str> = tokens[i + 2..close_paren]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect();
                let body: Vec<&str> = tokens[close_paren + 2..close_brace]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect();
                let ok = valid_scalar_return_prefix(&prefix)
                    && parse_single_pointer_param(&params)
                        .is_some_and(|param| valid_read_only_body(&body, param));
                *entry = Some(ok);
            }
            // Skip past this function body.
            i = close_brace + 1;
            continue;
        }
        i += 1;
    }
    candidates
        .into_iter()
        .filter_map(|(name, ok)| (ok == Some(true)).then_some(name))
        .collect()
}

/// Match a certified call `callee(ROOT)` or `callee(&ROOT->field[.field]*)`.
/// Returns `(root_name, close_paren_index)`.
fn framed_actual<'a>(
    words: &[&'a str],
    at: usize,
    certified: &BTreeSet<String>,
) -> Option<(&'a str, usize)> {
    let callee = *words.get(at)?;
    if !certified.contains(callee) || words.get(at + 1) != Some(&"(") {
        return None;
    }
    // Shape 1: `callee ( ROOT )`
    if let (Some(&root), Some(&")")) = (words.get(at + 2), words.get(at + 3))
        && is_user_ident(root)
    {
        return Some((root, at + 3));
    }
    // Shape 2: `callee ( & ROOT - > field [.field]* )`
    if words.get(at + 2) != Some(&"&") {
        return None;
    }
    let root = *words.get(at + 3)?;
    if !is_user_ident(root) || words.get(at + 4..at + 6)? != ["-", ">"] {
        return None;
    }
    let mut cursor = at + 6;
    if !is_user_ident(*words.get(cursor)?) {
        return None;
    }
    cursor += 1;
    while words.get(cursor) == Some(&".") {
        cursor += 1;
        if !is_user_ident(*words.get(cursor)?) {
            return None;
        }
        cursor += 1;
    }
    (words.get(cursor) == Some(&")")).then_some((root, cursor))
}

/// The lexical bound-name reader with only certified read-only calls on `root`
/// masked out (masking the whole `callee(...)` span so a field with the same
/// spelling as `root`, such as `rd_list_cnt(&config->config)`, does not re-add
/// `root` inside `bound_names`). Any other write, address, or call occurrence
/// still names `root` and refuses.
pub(crate) fn lexical_root_clear(
    tokens: &[Token],
    function: &str,
    root: &str,
    protected_formals: &BTreeSet<String>,
    certified: &BTreeSet<String>,
) -> bool {
    if certified.is_empty() || protected_formals.contains(root) {
        return false;
    }
    let Some((start, _)) = find_function_body(tokens, function) else {
        return false;
    };
    let Some(end) = matching(tokens, start, "{", "}") else {
        return false;
    };
    let mut words = tokens[start + 1..end]
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    let mut found = false;
    let mut at = 0;
    while at < words.len() {
        if let Some((actual_root, close)) = framed_actual(&words, at, certified)
            && actual_root == root
        {
            for slot in &mut words[at..=close] {
                *slot = "0";
            }
            found = true;
            at = close + 1;
            continue;
        }
        at += 1;
    }
    found && !bound_names(&words, protected_formals).contains(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokenize(src: &str) -> Vec<Token> {
        src.split_whitespace()
            .map(|text| Token {
                text: text.to_owned(),
                line: 1,
                separated_sign: false,
                offset: None,
            })
            .collect()
    }

    fn stream(body: &str) -> Vec<Token> {
        tokenize(&format!(
            "static inline int rd_list_cnt ( const rd_list_t * rl ) \
             {{ return rl - > rl_cnt ; }} {}",
            body
        ))
    }

    #[test]
    fn the_exact_header_body_and_actual_are_framed() {
        let tokens = stream(
            "const void * f ( const box * rko ) { \
            int n = rd_list_cnt ( & rko - > list . results ) ; \
            return rko - > list . results . rl_elems ; }",
        );
        let certified = certified_callees(&tokens);
        assert!(certified.contains("rd_list_cnt"));
        assert!(lexical_root_clear(
            &tokens,
            "f",
            "rko",
            &BTreeSet::new(),
            &certified
        ));
    }

    #[test]
    fn field_sharing_formal_name_and_attribute_unused_are_framed() {
        let tokens = tokenize(
            "static inline int __attribute__ ( ( unused ) ) rd_list_cnt ( const rd_list_t * rl ) \
             { return rl - > rl_cnt ; } \
             const void * * rd_kafka_ConfigResource_configs ( const cfg * config , size_t * cntp ) \
             { * cntp = rd_list_cnt ( & config - > config ) ; \
             return ( const void * * ) config - > config . rl_elems ; }",
        );
        let certified = certified_callees(&tokens);
        assert!(certified.contains("rd_list_cnt"));
        assert!(lexical_root_clear(
            &tokens,
            "rd_kafka_ConfigResource_configs",
            "config",
            &BTreeSet::new(),
            &certified
        ));
    }

    #[test]
    fn cjson_is_string_shapes_are_certified_and_framed() {
        let single_ret = tokenize(
            "cJSON_bool cJSON_IsString ( const cJSON * const item ) \
             { return ( item ! = ( ( void * ) 0 ) ) & & ( ( item - > type & 0xFF ) = = cJSON_String ) ; } \
             char * cJSON_GetStringValue ( const cJSON * const item ) \
             { if ( ! cJSON_IsString ( item ) ) { return ( ( void * ) 0 ) ; } \
             return item - > valuestring ; }",
        );
        let certified = certified_callees(&single_ret);
        assert!(certified.contains("cJSON_IsString"));
        assert!(lexical_root_clear(
            &single_ret,
            "cJSON_GetStringValue",
            "item",
            &BTreeSet::new(),
            &certified
        ));

        let guarded_ret = tokenize(
            "cJSON_bool cJSON_IsString ( const cJSON * const item ) \
             { if ( item = = NULL ) { return 0 ; } \
             return ( item - > type & 0xFF ) = = cJSON_String ; } \
             char * cJSON_GetStringValue ( const cJSON * const item ) \
             { if ( ! cJSON_IsString ( item ) ) { return NULL ; } \
             return item - > valuestring ; }",
        );
        let certified = certified_callees(&guarded_ret);
        assert!(certified.contains("cJSON_IsString"));
        assert!(lexical_root_clear(
            &guarded_ret,
            "cJSON_GetStringValue",
            "item",
            &BTreeSet::new(),
            &certified
        ));
    }

    #[test]
    fn ternary_read_only_callee_is_certified() {
        let tokens = tokenize(
            "int get_flag ( const box * p ) { return p ? p - > flag : 0 ; } \
             void * f ( const box * b ) { int x = get_flag ( b ) ; return b - > ptr ; }",
        );
        let certified = certified_callees(&tokens);
        assert!(certified.contains("get_flag"));
        assert!(lexical_root_clear(
            &tokens,
            "f",
            "b",
            &BTreeSet::new(),
            &certified
        ));
    }

    #[test]
    fn mutating_calling_escaping_or_bodyless_callees_are_refused() {
        for bad in [
            "int bad_write ( box * p ) { p - > field = 0 ; return 0 ; }",
            "int bad_free ( box * p ) { free ( p ) ; return 0 ; }",
            "int bad_call ( const box * p ) { return helper ( p ) ; }",
            "int bad_addr ( const box * p ) { return & p - > field ! = 0 ; }",
            "void * bad_ret_ptr ( const box * p ) { return p - > ptr ; }",
            "extern int bodyless_extern ( const box * p ) ;",
        ] {
            let tokens = tokenize(bad);
            assert!(
                certified_callees(&tokens).is_empty(),
                "must refuse callee: {bad}"
            );
        }
    }

    #[test]
    fn any_other_binding_in_caller_still_refuses() {
        for extra in ["release ( rko ) ;", "rko = other ;", "& rko ;"] {
            let tokens = stream(&format!(
                "const void * f ( const box * rko ) {{ \
                int n = rd_list_cnt ( & rko - > list ) ; {} \
                return rko - > list . rl_elems ; }}",
                extra
            ));
            let certified = certified_callees(&tokens);
            assert!(
                !lexical_root_clear(&tokens, "f", "rko", &BTreeSet::new(), &certified),
                "other binding: {extra}"
            );
        }
    }

    #[test]
    fn a_different_actual_is_not_framed() {
        for actual in ["& rko", "& rko - > list [ i ]", "& rko - > list + 1"] {
            let tokens = stream(&format!(
                "const void * f ( const box * rko ) {{ \
                int n = rd_list_cnt ( {} ) ; return rko - > list . rl_elems ; }}",
                actual
            ));
            let certified = certified_callees(&tokens);
            assert!(
                !lexical_root_clear(&tokens, "f", "rko", &BTreeSet::new(), &certified),
                "different actual: {actual}"
            );
        }
    }
}
