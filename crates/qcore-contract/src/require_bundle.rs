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

//! Syntax-level pinned requirement bundle shorthand for provider contracts
//! (conformance card **CONTRACT-REQUIRE-BUNDLE-SHORTHAND**).
//!
//! ```text
//! module contract;
//!
//! require_bundle contract_cfl_resource_v1(referenced: i32) {
//!     requires resource_literal_argument(referenced, 0);
//! };
//!
//! extern fn cfl_array_append_string_s(
//!     array: ptr<mut, u8>,
//!     str: ptr<mut, u8>,
//!     str_len: usize,
//!     referenced: i32
//! ) -> i32
//! contract {
//!     requires resource_contract_v1;
//!     require bundle contract_cfl_resource_v1(referenced);
//!     ensures normal resource_borrowed(array);
//!     ensures normal resource_borrowed(str);
//!     ensures normal resource_borrowed(str_len);
//!     ensures normal resource_borrowed(referenced);
//!     ensures normal resource_return_none();
//! };
//! ```
//!
//! # Semantics and hard boundaries
//!
//! A requirement bundle is **syntax-level requirement expansion only**:
//! - Expansion is deterministic, order-preserving, and provenance-preserving:
//!   every expanded `requires` clause records its exact canonical identity,
//!   0-based position, and the full provider/module/digest/bundle origin chain.
//! - A bundle is **never** an alias for executable `resource_contract_v1`,
//!   supplies **no** call permission (`grants_call_permission == false`), and
//!   cannot weaken `Unknown`.
//! - Missing, unknown, cyclic, duplicate, signature-mismatched, or
//!   `resource_contract_v1`-aliasing bundles refuse fail-closed with a
//!   loader-owned `QB***` diagnostic code.
//!
//! Lean parity: `proof/QCore/ContractRequireBundle.lean`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use qcore_frontend::lexer::{Span, Symbol, Token, TokenKind, lex};
use qcore_schemas::sha256_hex;

/// Executable resource-v1 selector marker that no requirement bundle may name,
/// emit, or alias.
pub const EXECUTABLE_RESOURCE_CONTRACT_MARKER: &str = "resource_contract_v1";

/// Maximum nested bundle expansion depth before failing closed as cyclic/exhausted.
pub const MAX_BUNDLE_EXPANSION_DEPTH: usize = 64;

/// Maximum identifier length for bundle and parameter names.
const MAX_IDENTIFIER_LEN: usize = 128;

/// Loader-owned diagnostic codes for requirement bundle parsing and expansion
/// (following the `QI`/`QL`/`QT` loader-namespace precedent; no `Q` route code
/// is allocated).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RequireBundleCode {
    /// Malformed `require_bundle` declaration or `require bundle` reference,
    /// empty bundle body, non-requirement clause inside a bundle, or a bundle
    /// reference outside a contract or bundle body.
    Qb001,
    /// Missing or unknown requirement bundle reference.
    Qb002,
    /// Cyclic requirement bundle reference (direct, transitive, or depth limit
    /// exhausted).
    Qb003,
    /// Duplicate requirement bundle declaration (same bundle name declared more
    /// than once in a module or catalog).
    Qb004,
    /// Duplicate expanded requirement clause (within a bundle, across nested
    /// bundles, or colliding with a direct `requires` clause on the declaration).
    Qb005,
    /// Signature or parameter mismatch against the target function or enclosing
    /// bundle (arity, unknown parameter, type mismatch, return type mismatch,
    /// or parameter capture).
    Qb006,
    /// Attempt to define, emit, or reference `resource_contract_v1` as or inside
    /// a requirement bundle (a bundle never aliases executable call permission).
    Qb007,
    /// Provider provenance or pin violation (empty/invalid provider or module
    /// identity, or SHA-256 digest mismatch).
    Qb008,
}

impl RequireBundleCode {
    /// Stable diagnostic code string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Qb001 => "QB001",
            Self::Qb002 => "QB002",
            Self::Qb003 => "QB003",
            Self::Qb004 => "QB004",
            Self::Qb005 => "QB005",
            Self::Qb006 => "QB006",
            Self::Qb007 => "QB007",
            Self::Qb008 => "QB008",
        }
    }
}

impl fmt::Display for RequireBundleCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Fail-closed refusal from requirement bundle parsing, validation, or expansion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequireBundleError {
    pub code: RequireBundleCode,
    pub message: String,
    pub span: Option<Span>,
}

impl RequireBundleError {
    fn new(code: RequireBundleCode, message: impl Into<String>, span: Option<Span>) -> Self {
        Self {
            code,
            message: message.into(),
            span,
        }
    }
}

impl fmt::Display for RequireBundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.span {
            Some(span) => write!(
                f,
                "{}: {} (bytes {}..{})",
                self.code, self.message, span.start, span.end
            ),
            None => write!(f, "{}: {}", self.code, self.message),
        }
    }
}

impl std::error::Error for RequireBundleError {}

/// A typed formal parameter of a requirement bundle or `extern fn`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleParam {
    pub name: String,
    pub ty: String,
}

/// A `require bundle <name>[(arg1, ...)];` reference site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequireBundleRef {
    pub name: String,
    pub args: Vec<String>,
    pub span: Span,
}

/// One item inside a `require_bundle` declaration body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequireBundleItem {
    /// A direct `requires <expression>;` clause.
    Clause {
        expression: String,
        clause_index: usize,
        span: Span,
    },
    /// A nested `require bundle <name>[(args...)];` reference.
    BundleRef(RequireBundleRef),
}

/// An explicit `require_bundle <name>[(params)] [-> ret_ty] { ... };` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequireBundleDecl {
    pub name: String,
    pub params: Vec<BundleParam>,
    pub return_type: Option<String>,
    pub items: Vec<RequireBundleItem>,
    pub span: Span,
}

/// Provider-owned provenance for a bundle declaration source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleProvenance {
    pub provider: String,
    pub module: String,
    pub source_sha256: String,
}

/// A bundle declaration paired with its pinned provider provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedBundle {
    pub decl: RequireBundleDecl,
    pub provenance: BundleProvenance,
}

/// One hop in the provenance chain of an expanded requirement clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleOrigin {
    pub provider: String,
    pub module: String,
    pub source_sha256: String,
    pub bundle_name: String,
    pub item_index: usize,
}

/// One expanded `requires` clause on a target `extern fn`, pinned by exact
/// clause identity, order, and provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpandedRequireClause {
    /// 0-based position in the declaration's expanded requirement list.
    pub clause_index: usize,
    /// Deterministic SHA-256 identity pinning the canonical expression and its
    /// exact provenance chain.
    pub clause_id: String,
    /// Canonical expanded requirement expression (after parameter substitution).
    pub expression: String,
    /// Exact origin chain from outermost bundle reference to declaring leaf
    /// bundle; empty for a directly written `requires` clause.
    pub origin_chain: Vec<BundleOrigin>,
    /// Always `false` for bundle-expanded clauses: a bundle supplies no
    /// executable call permission and is never an alias for `resource_contract_v1`.
    pub grants_call_permission: bool,
}

/// An `extern fn` declaration after syntax-level requirement bundle expansion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpandedDeclaration {
    pub fn_name: String,
    pub params: Vec<BundleParam>,
    pub return_type: String,
    pub clauses: Vec<ExpandedRequireClause>,
    pub expanded_bundle_refs: usize,
}

impl ExpandedDeclaration {
    /// Whether any bundle-expanded clause on this declaration grants executable
    /// call permission. Structurally always `false`.
    #[must_use]
    pub fn grants_call_permission_via_bundle(&self) -> bool {
        self.clauses
            .iter()
            .filter(|c| !c.origin_chain.is_empty())
            .any(|c| c.grants_call_permission)
    }
}

/// Result of elaborating a contract module containing requirement bundles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpandedContractModule {
    pub provider: String,
    pub module: String,
    pub source_sha256: String,
    pub elaborated_source: String,
    pub elaborated_sha256: String,
    pub declarations: Vec<ExpandedDeclaration>,
}

/// A pinned catalog of provider-owned requirement bundles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BundleCatalog {
    bundles: BTreeMap<String, PinnedBundle>,
}

impl BundleCatalog {
    /// Creates an empty bundle catalog.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers all `require_bundle` declarations from a provider-owned source
    /// module, optionally checking a pinned SHA-256 digest of `source`.
    pub fn register_source(
        &mut self,
        provider: &str,
        module: &str,
        source: &str,
        expected_sha256: Option<&str>,
    ) -> Result<Vec<String>, RequireBundleError> {
        validate_provenance_identity(provider, module)?;
        let actual_sha256 = sha256_hex(source.as_bytes());
        if let Some(pin) = expected_sha256
            && pin != actual_sha256
        {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb008,
                format!(
                    "bundle source `{provider}:{module}` digest mismatch: expected `{pin}`, got `{actual_sha256}`"
                ),
                None,
            ));
        }
        let decls = parse_bundle_declarations(source)?;
        let provenance = BundleProvenance {
            provider: provider.to_owned(),
            module: module.to_owned(),
            source_sha256: actual_sha256,
        };
        let mut names = Vec::with_capacity(decls.len());
        for decl in decls {
            if self.bundles.contains_key(&decl.name) {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb004,
                    format!("duplicate requirement bundle declaration `{}`", decl.name),
                    Some(decl.span),
                ));
            }
            names.push(decl.name.clone());
            self.bundles.insert(
                decl.name.clone(),
                PinnedBundle {
                    decl,
                    provenance: provenance.clone(),
                },
            );
        }
        Ok(names)
    }

    /// Looks up a pinned bundle by exact name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&PinnedBundle> {
        self.bundles.get(name)
    }

    /// Returns all registered pinned bundles in deterministic name order.
    #[must_use]
    pub fn bundles(&self) -> &BTreeMap<String, PinnedBundle> {
        &self.bundles
    }
}

/// Validates that `name` is a well-formed QCore identifier.
fn valid_identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_IDENTIFIER_LEN
        && name
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn validate_provenance_identity(provider: &str, module: &str) -> Result<(), RequireBundleError> {
    if provider.trim().is_empty() || provider.contains(['\n', '\r', ' ']) {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb008,
            format!("invalid bundle provider identity `{provider}`"),
            None,
        ));
    }
    if module.trim().is_empty()
        || module.contains(['\n', '\r', ' ', '\\'])
        || module
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb008,
            format!("invalid bundle module path `{module}`"),
            None,
        ));
    }
    Ok(())
}

/// Whether `source` contains any requirement bundle declaration or reference syntax.
#[must_use]
pub fn contains_require_bundle_syntax(source: &str) -> bool {
    let Ok(tokens) = lex(source) else {
        return source.contains("require_bundle") || source.contains("require bundle");
    };
    for window in tokens.windows(2) {
        if matches!(&window[0].kind, TokenKind::Word(w) if w == "require_bundle") {
            return true;
        }
        if matches!(&window[0].kind, TokenKind::Word(w) if w == "require")
            && matches!(&window[1].kind, TokenKind::Word(w) if w == "bundle")
        {
            return true;
        }
    }
    tokens
        .last()
        .is_some_and(|t| matches!(&t.kind, TokenKind::Word(w) if w == "require_bundle"))
}

/// Parses all top-level `require_bundle` declarations in `source`.
///
/// Refuses malformed syntax (`QB001`), duplicate bundle names (`QB004`), and
/// any attempt to declare, emit, or reference `resource_contract_v1` (`QB007`).
pub fn parse_bundle_declarations(
    source: &str,
) -> Result<Vec<RequireBundleDecl>, RequireBundleError> {
    let tokens = lex(source).map_err(|e| {
        RequireBundleError::new(
            RequireBundleCode::Qb001,
            format!("lex error: {e}"),
            Some(e.span),
        )
    })?;
    let mut decls = Vec::new();
    let mut seen_names = BTreeSet::new();
    let mut idx = 0usize;
    let mut brace_depth = 0usize;

    while idx < tokens.len() {
        match &tokens[idx].kind {
            TokenKind::Eof => break,
            TokenKind::Symbol(Symbol::LeftBrace) => {
                brace_depth += 1;
                idx += 1;
            }
            TokenKind::Symbol(Symbol::RightBrace) => {
                brace_depth = brace_depth.saturating_sub(1);
                idx += 1;
            }
            TokenKind::Word(w) if w == "require_bundle" => {
                if brace_depth != 0 {
                    return Err(RequireBundleError::new(
                        RequireBundleCode::Qb001,
                        "`require_bundle` declaration is only valid at module top level",
                        Some(tokens[idx].span),
                    ));
                }
                let (decl, next_idx) = parse_one_bundle_decl(&tokens, idx)?;
                if !seen_names.insert(decl.name.clone()) {
                    return Err(RequireBundleError::new(
                        RequireBundleCode::Qb004,
                        format!("duplicate requirement bundle declaration `{}`", decl.name),
                        Some(decl.span),
                    ));
                }
                decls.push(decl);
                idx = next_idx;
            }
            _ => {
                idx += 1;
            }
        }
    }

    Ok(decls)
}

fn parse_one_bundle_decl(
    tokens: &[Token],
    start_idx: usize,
) -> Result<(RequireBundleDecl, usize), RequireBundleError> {
    let kw_span = tokens[start_idx].span;
    let mut idx = start_idx + 1;

    let name = match tokens.get(idx) {
        Some(Token {
            kind: TokenKind::Word(w),
            span,
        }) => {
            if !valid_identifier(w) {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb001,
                    format!("invalid requirement bundle name `{w}`"),
                    Some(*span),
                ));
            }
            if w == EXECUTABLE_RESOURCE_CONTRACT_MARKER {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb007,
                    "requirement bundle cannot be named `resource_contract_v1`",
                    Some(*span),
                ));
            }
            idx += 1;
            w.clone()
        }
        other => {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb001,
                "expected requirement bundle name after `require_bundle`",
                other.map(|t| t.span).or(Some(kw_span)),
            ));
        }
    };

    // Optional parameter list: (p1: ty1, p2: ty2)
    let mut params = Vec::new();
    if matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::LeftParen))
    ) {
        let (parsed_params, next_idx) = parse_param_list(tokens, idx)?;
        params = parsed_params;
        idx = next_idx;
    }

    // Optional return type constraint: -> ty
    let mut return_type = None;
    if matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::Arrow))
    ) {
        idx += 1;
        let ty_start = idx;
        while let Some(tok) = tokens.get(idx) {
            if matches!(
                tok.kind,
                TokenKind::Symbol(Symbol::LeftBrace) | TokenKind::Eof
            ) {
                break;
            }
            idx += 1;
        }
        if idx == ty_start {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb001,
                format!("missing return type after `->` in `require_bundle {name}`"),
                tokens.get(idx).map(|t| t.span),
            ));
        }
        return_type = Some(canonicalize_tokens(&tokens[ty_start..idx]));
    }

    // Opening `{`
    if !matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::LeftBrace))
    ) {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb001,
            format!("expected `{{` to open body of `require_bundle {name}`"),
            tokens.get(idx).map(|t| t.span).or(Some(kw_span)),
        ));
    }
    let open_brace_span = tokens[idx].span;
    idx += 1;

    let mut items = Vec::new();
    let mut clause_index = 0usize;
    let close_brace_span = loop {
        match tokens.get(idx) {
            None
            | Some(Token {
                kind: TokenKind::Eof,
                ..
            }) => {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb001,
                    format!("unclosed `require_bundle {name}` body"),
                    Some(open_brace_span),
                ));
            }
            Some(Token {
                kind: TokenKind::Symbol(Symbol::RightBrace),
                span,
            }) => {
                idx += 1;
                break *span;
            }
            Some(Token {
                kind: TokenKind::Word(w),
                span,
            }) if w == "requires" => {
                let stmt_start = span.start;
                idx += 1;
                let expr_start = idx;
                let mut paren_depth = 0usize;
                while let Some(tok) = tokens.get(idx) {
                    match tok.kind {
                        TokenKind::Symbol(Symbol::LeftParen) => {
                            paren_depth += 1;
                            idx += 1;
                        }
                        TokenKind::Symbol(Symbol::RightParen) => {
                            if paren_depth == 0 {
                                return Err(RequireBundleError::new(
                                    RequireBundleCode::Qb001,
                                    "unmatched `)` in `requires` clause inside `require_bundle`",
                                    Some(tok.span),
                                ));
                            }
                            paren_depth -= 1;
                            idx += 1;
                        }
                        TokenKind::Symbol(Symbol::Semicolon) if paren_depth == 0 => {
                            break;
                        }
                        TokenKind::Symbol(Symbol::RightBrace) | TokenKind::Eof => {
                            return Err(RequireBundleError::new(
                                RequireBundleCode::Qb001,
                                "missing `;` terminating `requires` clause inside `require_bundle`",
                                Some(tok.span),
                            ));
                        }
                        _ => idx += 1,
                    }
                }
                let semi_span = tokens[idx].span;
                let expr_tokens = &tokens[expr_start..idx];
                if expr_tokens.is_empty() {
                    return Err(RequireBundleError::new(
                        RequireBundleCode::Qb001,
                        format!("empty `requires` clause inside `require_bundle {name}`"),
                        Some(Span {
                            start: stmt_start,
                            end: semi_span.end,
                        }),
                    ));
                }
                if is_resource_contract_v1_tokens(expr_tokens) {
                    return Err(RequireBundleError::new(
                        RequireBundleCode::Qb007,
                        format!(
                            "`require_bundle {name}` cannot contain `requires resource_contract_v1;`: \
                             a bundle is syntax-level requirement expansion only and never grants call permission"
                        ),
                        Some(Span {
                            start: stmt_start,
                            end: semi_span.end,
                        }),
                    ));
                }
                let expression = canonicalize_tokens(expr_tokens);
                items.push(RequireBundleItem::Clause {
                    expression,
                    clause_index,
                    span: Span {
                        start: stmt_start,
                        end: semi_span.end,
                    },
                });
                clause_index += 1;
                idx += 1; // skip `;`
            }
            Some(Token {
                kind: TokenKind::Word(w),
                ..
            }) if w == "require" => {
                let (bundle_ref, next_idx) = parse_bundle_ref(tokens, idx)?;
                items.push(RequireBundleItem::BundleRef(bundle_ref));
                clause_index += 1;
                idx = next_idx;
            }
            Some(other) => {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb001,
                    format!(
                        "`require_bundle {name}` admits only `requires <expr>;` and `require bundle <name>;` items"
                    ),
                    Some(other.span),
                ));
            }
        }
    };

    if items.is_empty() {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb001,
            format!("`require_bundle {name}` must declare at least one requirement item"),
            Some(Span {
                start: kw_span.start,
                end: close_brace_span.end,
            }),
        ));
    }

    // Optional trailing semicolon after `}`
    let end_offset = if matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::Semicolon))
    ) {
        let end = tokens[idx].span.end;
        idx += 1;
        end
    } else {
        close_brace_span.end
    };

    Ok((
        RequireBundleDecl {
            name,
            params,
            return_type,
            items,
            span: Span {
                start: kw_span.start,
                end: end_offset,
            },
        },
        idx,
    ))
}

fn parse_param_list(
    tokens: &[Token],
    open_paren_idx: usize,
) -> Result<(Vec<BundleParam>, usize), RequireBundleError> {
    let open_span = tokens[open_paren_idx].span;
    let mut idx = open_paren_idx + 1;
    let mut params = Vec::new();
    let mut seen_params = BTreeSet::new();

    if matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::RightParen))
    ) {
        return Ok((params, idx + 1));
    }

    loop {
        let param_name = match tokens.get(idx) {
            Some(Token {
                kind: TokenKind::Word(w),
                span,
            }) => {
                if !valid_identifier(w) {
                    return Err(RequireBundleError::new(
                        RequireBundleCode::Qb001,
                        format!("invalid parameter name `{w}`"),
                        Some(*span),
                    ));
                }
                if !seen_params.insert(w.clone()) {
                    return Err(RequireBundleError::new(
                        RequireBundleCode::Qb001,
                        format!("duplicate parameter `{w}` in signature"),
                        Some(*span),
                    ));
                }
                idx += 1;
                w.clone()
            }
            other => {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb001,
                    "expected parameter name in parameter list",
                    other.map(|t| t.span).or(Some(open_span)),
                ));
            }
        };

        if !matches!(
            tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::Colon))
        ) {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb001,
                format!("expected `:` after parameter `{param_name}`"),
                tokens.get(idx).map(|t| t.span),
            ));
        }
        idx += 1;

        let ty_start = idx;
        let mut angle_depth = 0usize;
        let mut paren_depth = 0usize;
        while let Some(tok) = tokens.get(idx) {
            match tok.kind {
                TokenKind::Symbol(Symbol::Less) => {
                    angle_depth += 1;
                    idx += 1;
                }
                TokenKind::Symbol(Symbol::Greater) => {
                    angle_depth = angle_depth.saturating_sub(1);
                    idx += 1;
                }
                TokenKind::Symbol(Symbol::LeftParen) => {
                    paren_depth += 1;
                    idx += 1;
                }
                TokenKind::Symbol(Symbol::RightParen) if paren_depth > 0 => {
                    paren_depth -= 1;
                    idx += 1;
                }
                TokenKind::Symbol(Symbol::Comma | Symbol::RightParen)
                    if angle_depth == 0 && paren_depth == 0 =>
                {
                    break;
                }
                TokenKind::Eof => {
                    return Err(RequireBundleError::new(
                        RequireBundleCode::Qb001,
                        "unclosed parameter list",
                        Some(open_span),
                    ));
                }
                _ => idx += 1,
            }
        }
        if idx == ty_start {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb001,
                format!("missing type for parameter `{param_name}`"),
                tokens.get(idx).map(|t| t.span),
            ));
        }
        let ty = canonicalize_tokens(&tokens[ty_start..idx]);
        params.push(BundleParam {
            name: param_name,
            ty,
        });

        match tokens.get(idx).map(|t| &t.kind) {
            Some(TokenKind::Symbol(Symbol::Comma)) => {
                idx += 1;
                if matches!(
                    tokens.get(idx).map(|t| &t.kind),
                    Some(TokenKind::Symbol(Symbol::RightParen))
                ) {
                    idx += 1;
                    break;
                }
            }
            Some(TokenKind::Symbol(Symbol::RightParen)) => {
                idx += 1;
                break;
            }
            _ => {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb001,
                    "expected `,` or `)` in parameter list",
                    tokens.get(idx).map(|t| t.span).or(Some(open_span)),
                ));
            }
        }
    }

    Ok((params, idx))
}

fn parse_bundle_ref(
    tokens: &[Token],
    start_idx: usize,
) -> Result<(RequireBundleRef, usize), RequireBundleError> {
    let start_span = tokens[start_idx].span;
    let mut idx = start_idx + 1;
    if !matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Word(w)) if w == "bundle"
    ) {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb001,
            "expected `bundle` after `require`",
            tokens.get(idx).map(|t| t.span).or(Some(start_span)),
        ));
    }
    idx += 1;

    let name = match tokens.get(idx) {
        Some(Token {
            kind: TokenKind::Word(w),
            span,
        }) => {
            if !valid_identifier(w) {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb001,
                    format!("invalid bundle reference name `{w}`"),
                    Some(*span),
                ));
            }
            if w == EXECUTABLE_RESOURCE_CONTRACT_MARKER {
                return Err(RequireBundleError::new(
                    RequireBundleCode::Qb007,
                    "`require bundle resource_contract_v1;` is forbidden: `resource_contract_v1` is an executable selector, not a requirement bundle",
                    Some(*span),
                ));
            }
            idx += 1;
            w.clone()
        }
        other => {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb001,
                "expected bundle name after `require bundle`",
                other.map(|t| t.span).or(Some(start_span)),
            ));
        }
    };

    let mut args = Vec::new();
    if matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::LeftParen))
    ) {
        let open_span = tokens[idx].span;
        idx += 1;
        if !matches!(
            tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::RightParen))
        ) {
            loop {
                match tokens.get(idx) {
                    Some(Token {
                        kind: TokenKind::Word(w),
                        span,
                    }) => {
                        if !valid_identifier(w) {
                            return Err(RequireBundleError::new(
                                RequireBundleCode::Qb001,
                                format!("invalid bundle argument `{w}`"),
                                Some(*span),
                            ));
                        }
                        args.push(w.clone());
                        idx += 1;
                    }
                    other => {
                        return Err(RequireBundleError::new(
                            RequireBundleCode::Qb001,
                            format!(
                                "expected parameter identifier in `require bundle {name}(...)`"
                            ),
                            other.map(|t| t.span).or(Some(open_span)),
                        ));
                    }
                }
                match tokens.get(idx).map(|t| &t.kind) {
                    Some(TokenKind::Symbol(Symbol::Comma)) => {
                        idx += 1;
                        if matches!(
                            tokens.get(idx).map(|t| &t.kind),
                            Some(TokenKind::Symbol(Symbol::RightParen))
                        ) {
                            break;
                        }
                    }
                    Some(TokenKind::Symbol(Symbol::RightParen)) => break,
                    _ => {
                        return Err(RequireBundleError::new(
                            RequireBundleCode::Qb001,
                            format!("expected `,` or `)` in `require bundle {name}(...)`"),
                            tokens.get(idx).map(|t| t.span).or(Some(open_span)),
                        ));
                    }
                }
            }
        }
        if !matches!(
            tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::RightParen))
        ) {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb001,
                format!("unclosed argument list in `require bundle {name}(...)`"),
                Some(open_span),
            ));
        }
        idx += 1;
    }

    let end_offset = match tokens.get(idx) {
        Some(Token {
            kind: TokenKind::Symbol(Symbol::Semicolon),
            span,
        }) => {
            idx += 1;
            span.end
        }
        other => {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb001,
                format!("expected `;` after `require bundle {name}`"),
                other.map(|t| t.span).or(Some(start_span)),
            ));
        }
    };

    Ok((
        RequireBundleRef {
            name,
            args,
            span: Span {
                start: start_span.start,
                end: end_offset,
            },
        },
        idx,
    ))
}

fn is_resource_contract_v1_tokens(tokens: &[Token]) -> bool {
    matches!(
        tokens,
        [Token {
            kind: TokenKind::Word(w),
            ..
        }] if w == EXECUTABLE_RESOURCE_CONTRACT_MARKER
    )
}

/// Canonicalizes a token slice into a deterministic string representation for
/// exact clause identity, signature comparison, and formatting.
fn canonicalize_tokens(tokens: &[Token]) -> String {
    let mut out = String::new();
    for (i, tok) in tokens.iter().enumerate() {
        let piece = format_token(&tok.kind);
        if i > 0 {
            let prev = &tokens[i - 1].kind;
            if needs_space_between(prev, &tok.kind) {
                out.push(' ');
            }
        }
        out.push_str(&piece);
    }
    out
}

fn format_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Word(w) => w.clone(),
        TokenKind::Integer(n) => n.clone(),
        TokenKind::Float(f) => f.clone(),
        TokenKind::StringLiteral(s) => format!("\"{s}\""),
        TokenKind::CharLiteral(c) => format!("'{c}'"),
        TokenKind::Symbol(s) => symbol_str(*s).to_owned(),
        TokenKind::Eof => String::new(),
    }
}

fn symbol_str(s: Symbol) -> &'static str {
    match s {
        Symbol::Colon => ":",
        Symbol::Semicolon => ";",
        Symbol::Comma => ",",
        Symbol::Dot => ".",
        Symbol::Plus => "+",
        Symbol::Minus => "-",
        Symbol::Star => "*",
        Symbol::Slash => "/",
        Symbol::Percent => "%",
        Symbol::Bang => "!",
        Symbol::Ampersand => "&",
        Symbol::Caret => "^",
        Symbol::Hash => "#",
        Symbol::At => "@",
        Symbol::Backslash => "\\",
        Symbol::Question => "?",
        Symbol::Less => "<",
        Symbol::Greater => ">",
        Symbol::Equal => "=",
        Symbol::LeftParen => "(",
        Symbol::RightParen => ")",
        Symbol::LeftBrace => "{",
        Symbol::RightBrace => "}",
        Symbol::LeftBracket => "[",
        Symbol::RightBracket => "]",
        Symbol::QuantOpen => "[|",
        Symbol::QuantClose => "|]",
        Symbol::PipeInto => "|>",
        Symbol::Pipe => "|",
        Symbol::PipePipe => "||",
        Symbol::AndAnd => "&&",
        Symbol::Arrow => "->",
        Symbol::MapsTo => "|->",
        Symbol::FlowOr => "||->",
        Symbol::FlowExcept => "!->",
        Symbol::FlowTerminal => "->|",
        Symbol::LifecycleCreate => "|^+",
        Symbol::LifecycleRetire => "|^-",
        Symbol::FatArrow => "=>",
        Symbol::ColonColon => "::",
        Symbol::Define => ":=",
        Symbol::EqualEqual => "==",
        Symbol::NotEqual => "!=",
        Symbol::LessEqual => "<=",
        Symbol::GreaterEqual => ">=",
        Symbol::Apostrophe => "'",
    }
}

fn needs_space_between(prev: &TokenKind, next: &TokenKind) -> bool {
    match (prev, next) {
        (
            _,
            TokenKind::Symbol(
                Symbol::Comma
                | Symbol::Semicolon
                | Symbol::RightParen
                | Symbol::RightBracket
                | Symbol::Greater
                | Symbol::Dot
                | Symbol::Colon
                | Symbol::ColonColon,
            ),
        ) => false,
        (
            TokenKind::Symbol(
                Symbol::LeftParen
                | Symbol::LeftBracket
                | Symbol::Less
                | Symbol::Dot
                | Symbol::ColonColon
                | Symbol::Bang
                | Symbol::Hash
                | Symbol::At
                | Symbol::Apostrophe,
            ),
            _,
        ) => false,
        (
            TokenKind::Word(_),
            TokenKind::Symbol(Symbol::LeftParen | Symbol::Less | Symbol::LeftBracket),
        ) => false,
        (TokenKind::Symbol(Symbol::Comma), _) => true,
        (TokenKind::Symbol(Symbol::Colon), _) => true,
        (
            TokenKind::Symbol(
                Symbol::EqualEqual
                | Symbol::NotEqual
                | Symbol::LessEqual
                | Symbol::GreaterEqual
                | Symbol::AndAnd
                | Symbol::PipePipe
                | Symbol::FatArrow
                | Symbol::Arrow
                | Symbol::Plus
                | Symbol::Minus
                | Symbol::Star
                | Symbol::Slash
                | Symbol::Equal,
            ),
            _,
        ) => true,
        (
            _,
            TokenKind::Symbol(
                Symbol::EqualEqual
                | Symbol::NotEqual
                | Symbol::LessEqual
                | Symbol::GreaterEqual
                | Symbol::AndAnd
                | Symbol::PipePipe
                | Symbol::FatArrow
                | Symbol::Arrow
                | Symbol::Plus
                | Symbol::Minus
                | Symbol::Star
                | Symbol::Slash
                | Symbol::Equal,
            ),
        ) => true,
        (TokenKind::Word(_), TokenKind::Word(_)) => true,
        (TokenKind::Word(_), TokenKind::Integer(_) | TokenKind::Float(_)) => true,
        (TokenKind::Integer(_) | TokenKind::Float(_), TokenKind::Word(_)) => true,
        _ => false,
    }
}

/// Formats one `require bundle ...;` reference canonically.
#[must_use]
pub fn format_bundle_ref(bundle_ref: &RequireBundleRef) -> String {
    if bundle_ref.args.is_empty() {
        format!("require bundle {};", bundle_ref.name)
    } else {
        format!(
            "require bundle {}({});",
            bundle_ref.name,
            bundle_ref.args.join(", ")
        )
    }
}

/// Formats one `require_bundle` declaration canonically.
///
/// The output round-trips identically through [`parse_bundle_declarations`].
#[must_use]
pub fn format_bundle_decl(decl: &RequireBundleDecl) -> String {
    let mut out = String::new();
    out.push_str("require_bundle ");
    out.push_str(&decl.name);
    if !decl.params.is_empty() {
        out.push('(');
        for (i, p) in decl.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&p.name);
            out.push_str(": ");
            out.push_str(&p.ty);
        }
        out.push(')');
    }
    if let Some(ret) = &decl.return_type {
        out.push_str(" -> ");
        out.push_str(ret);
    }
    out.push_str(" {\n");
    for item in &decl.items {
        out.push_str("    ");
        match item {
            RequireBundleItem::Clause { expression, .. } => {
                out.push_str("requires ");
                out.push_str(expression);
                out.push(';');
            }
            RequireBundleItem::BundleRef(r) => {
                out.push_str(&format_bundle_ref(r));
            }
        }
        out.push('\n');
    }
    out.push_str("};");
    out
}

/// Formats a list of `require_bundle` declarations canonically.
#[must_use]
pub fn format_bundle_declarations(decls: &[RequireBundleDecl]) -> String {
    let mut out = String::new();
    for (i, decl) in decls.iter().enumerate() {
        if i > 0 {
            out.push_str("\n\n");
        }
        out.push_str(&format_bundle_decl(decl));
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Internal parsed view of an `extern fn ... contract { ... };` block.
struct ScannedExternFn {
    fn_name: String,
    params: Vec<BundleParam>,
    return_type: String,
    items: Vec<ExternContractRequireItem>,
}

enum ExternContractRequireItem {
    DirectRequires { expression: String },
    BundleRef(RequireBundleRef),
}

/// Expands all `require_bundle` declarations and `require bundle` references in
/// `source` against `catalog`, returning the elaborated `.qv` source and full
/// per-clause provenance.
///
/// Expansion is strictly syntax-level: it preserves exact clause identity,
/// declaration order, and provenance, refuses missing/unknown, cyclic,
/// duplicate, signature-mismatched, or `resource_contract_v1`-aliasing bundles,
/// and grants no executable call permission.
pub fn expand_module(
    provider: &str,
    module: &str,
    source: &str,
    catalog: &BundleCatalog,
) -> Result<ExpandedContractModule, RequireBundleError> {
    validate_provenance_identity(provider, module)?;
    let source_sha256 = sha256_hex(source.as_bytes());
    let local_decls = parse_bundle_declarations(source)?;

    // Merge catalog bundles with local declarations, refusing duplicates.
    let mut all_bundles = catalog.bundles.clone();
    let local_provenance = BundleProvenance {
        provider: provider.to_owned(),
        module: module.to_owned(),
        source_sha256: source_sha256.clone(),
    };
    for decl in &local_decls {
        if all_bundles.contains_key(&decl.name) {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb004,
                format!("duplicate requirement bundle declaration `{}`", decl.name),
                Some(decl.span),
            ));
        }
        all_bundles.insert(
            decl.name.clone(),
            PinnedBundle {
                decl: decl.clone(),
                provenance: local_provenance.clone(),
            },
        );
    }

    // Validate all bundles in the combined graph (cycles, unknown nested refs,
    // signature mismatches on nested refs, duplicate clauses inside a bundle).
    for name in all_bundles.keys() {
        validate_bundle_definition(name, &all_bundles)?;
    }

    // Scan extern fn declarations and detect any stray `require bundle` outside
    // contract or bundle blocks.
    let extern_fns = scan_extern_fns(source, &local_decls)?;

    // Expand each extern fn and record source text edits.
    let mut edits: Vec<(Span, String)> = Vec::new();
    for decl in &local_decls {
        edits.push((decl.span, String::new()));
    }

    let mut expanded_declarations = Vec::with_capacity(extern_fns.len());
    for ext in extern_fns {
        let mut seen_clauses = BTreeSet::new();
        let mut expanded_clauses = Vec::new();
        let mut expanded_bundle_refs = 0usize;

        for item in ext.items {
            match item {
                ExternContractRequireItem::DirectRequires { expression } => {
                    if !seen_clauses.insert(expression.clone()) {
                        return Err(RequireBundleError::new(
                            RequireBundleCode::Qb005,
                            format!(
                                "duplicate requirement clause `{expression}` on `{}`",
                                ext.fn_name
                            ),
                            None,
                        ));
                    }
                    let clause_index = expanded_clauses.len();
                    let clause_id = compute_clause_id(&expression, &[]);
                    expanded_clauses.push(ExpandedRequireClause {
                        clause_index,
                        clause_id,
                        expression,
                        origin_chain: Vec::new(),
                        grants_call_permission: false,
                    });
                }
                ExternContractRequireItem::BundleRef(bundle_ref) => {
                    expanded_bundle_refs += 1;
                    let mut visiting = Vec::new();
                    let mut origin_prefix = Vec::new();
                    let mut newly_expanded = Vec::new();
                    expand_bundle_ref_recursive(
                        &bundle_ref,
                        &ext.fn_name,
                        &ext.params,
                        &ext.return_type,
                        &all_bundles,
                        &mut visiting,
                        &mut origin_prefix,
                        MAX_BUNDLE_EXPANSION_DEPTH,
                        &mut newly_expanded,
                    )?;

                    let mut replacement_lines = Vec::with_capacity(newly_expanded.len());
                    for (expr, origin_chain) in newly_expanded {
                        if !seen_clauses.insert(expr.clone()) {
                            return Err(RequireBundleError::new(
                                RequireBundleCode::Qb005,
                                format!(
                                    "duplicate expanded requirement clause `{expr}` on `{}` via bundle `{}`",
                                    ext.fn_name, bundle_ref.name
                                ),
                                Some(bundle_ref.span),
                            ));
                        }
                        let clause_index = expanded_clauses.len();
                        let clause_id = compute_clause_id(&expr, &origin_chain);
                        replacement_lines.push(format!("requires {expr};"));
                        expanded_clauses.push(ExpandedRequireClause {
                            clause_index,
                            clause_id,
                            expression: expr,
                            origin_chain,
                            grants_call_permission: false,
                        });
                    }
                    edits.push((bundle_ref.span, replacement_lines.join("\n    ")));
                }
            }
        }

        expanded_declarations.push(ExpandedDeclaration {
            fn_name: ext.fn_name,
            params: ext.params,
            return_type: ext.return_type,
            clauses: expanded_clauses,
            expanded_bundle_refs,
        });
    }

    let elaborated_source = apply_edits(source, edits);
    let elaborated_sha256 = sha256_hex(elaborated_source.as_bytes());

    Ok(ExpandedContractModule {
        provider: provider.to_owned(),
        module: module.to_owned(),
        source_sha256,
        elaborated_source,
        elaborated_sha256,
        declarations: expanded_declarations,
    })
}

fn validate_bundle_definition(
    bundle_name: &str,
    all_bundles: &BTreeMap<String, PinnedBundle>,
) -> Result<(), RequireBundleError> {
    let pinned = all_bundles.get(bundle_name).ok_or_else(|| {
        RequireBundleError::new(
            RequireBundleCode::Qb002,
            format!("unknown requirement bundle `{bundle_name}`"),
            None,
        )
    })?;
    let synthetic_args: Vec<String> = pinned.decl.params.iter().map(|p| p.name.clone()).collect();
    let synthetic_ref = RequireBundleRef {
        name: bundle_name.to_owned(),
        args: synthetic_args,
        span: pinned.decl.span,
    };
    let ret_ty = pinned
        .decl
        .return_type
        .as_deref()
        .unwrap_or("unit")
        .to_owned();
    let mut visiting = Vec::new();
    let mut origin_prefix = Vec::new();
    let mut expanded = Vec::new();
    expand_bundle_ref_recursive(
        &synthetic_ref,
        bundle_name,
        &pinned.decl.params,
        &ret_ty,
        all_bundles,
        &mut visiting,
        &mut origin_prefix,
        MAX_BUNDLE_EXPANSION_DEPTH,
        &mut expanded,
    )?;
    let mut seen = BTreeSet::new();
    for (expr, _) in expanded {
        if !seen.insert(expr.clone()) {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb005,
                format!(
                    "duplicate expanded requirement clause `{expr}` inside bundle `{bundle_name}`"
                ),
                Some(pinned.decl.span),
            ));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn expand_bundle_ref_recursive(
    bundle_ref: &RequireBundleRef,
    target_name: &str,
    caller_params: &[BundleParam],
    caller_return_type: &str,
    all_bundles: &BTreeMap<String, PinnedBundle>,
    visiting: &mut Vec<String>,
    origin_prefix: &mut Vec<BundleOrigin>,
    fuel: usize,
    out: &mut Vec<(String, Vec<BundleOrigin>)>,
) -> Result<(), RequireBundleError> {
    if bundle_ref.name == EXECUTABLE_RESOURCE_CONTRACT_MARKER {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb007,
            "`resource_contract_v1` is not a requirement bundle",
            Some(bundle_ref.span),
        ));
    }
    if visiting.iter().any(|v| v == &bundle_ref.name) {
        let mut cycle = visiting.clone();
        cycle.push(bundle_ref.name.clone());
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb003,
            format!(
                "cyclic requirement bundle reference: {}",
                cycle.join(" -> ")
            ),
            Some(bundle_ref.span),
        ));
    }
    if fuel == 0 {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb003,
            format!(
                "requirement bundle expansion depth exceeded limit ({MAX_BUNDLE_EXPANSION_DEPTH}) at `{}`",
                bundle_ref.name
            ),
            Some(bundle_ref.span),
        ));
    }

    let pinned = all_bundles.get(&bundle_ref.name).ok_or_else(|| {
        RequireBundleError::new(
            RequireBundleCode::Qb002,
            format!(
                "unknown requirement bundle `{}` referenced by `{target_name}`",
                bundle_ref.name
            ),
            Some(bundle_ref.span),
        )
    })?;

    // Signature check: arity, parameter existence, parameter types, return type.
    if bundle_ref.args.len() != pinned.decl.params.len() {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb006,
            format!(
                "bundle `{}` expects {} parameter(s), but `{target_name}` supplied {}",
                bundle_ref.name,
                pinned.decl.params.len(),
                bundle_ref.args.len()
            ),
            Some(bundle_ref.span),
        ));
    }

    let mut param_map: BTreeMap<&str, &str> = BTreeMap::new();
    for (arg_name, expected_param) in bundle_ref.args.iter().zip(&pinned.decl.params) {
        let Some(caller_param) = caller_params.iter().find(|p| &p.name == arg_name) else {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb006,
                format!("bundle argument `{arg_name}` is not a parameter of `{target_name}`"),
                Some(bundle_ref.span),
            ));
        };
        if caller_param.ty != expected_param.ty {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb006,
                format!(
                    "signature mismatch for bundle `{}` parameter `{}`: expected type `{}`, but `{target_name}` parameter `{arg_name}` has type `{}`",
                    bundle_ref.name, expected_param.name, expected_param.ty, caller_param.ty
                ),
                Some(bundle_ref.span),
            ));
        }
        param_map.insert(expected_param.name.as_str(), arg_name.as_str());
    }

    if let Some(expected_ret) = &pinned.decl.return_type
        && expected_ret != caller_return_type
    {
        return Err(RequireBundleError::new(
            RequireBundleCode::Qb006,
            format!(
                "return type mismatch for bundle `{}`: expected `{expected_ret}`, but `{target_name}` returns `{caller_return_type}`",
                bundle_ref.name
            ),
            Some(bundle_ref.span),
        ));
    }

    visiting.push(bundle_ref.name.clone());

    for (item_index, item) in pinned.decl.items.iter().enumerate() {
        origin_prefix.push(BundleOrigin {
            provider: pinned.provenance.provider.clone(),
            module: pinned.provenance.module.clone(),
            source_sha256: pinned.provenance.source_sha256.clone(),
            bundle_name: pinned.decl.name.clone(),
            item_index,
        });

        match item {
            RequireBundleItem::Clause {
                expression, span, ..
            } => {
                let substituted = substitute_clause_params(expression, &param_map, *span)?;
                let subst_tokens = lex(&substituted).map_err(|e| {
                    RequireBundleError::new(
                        RequireBundleCode::Qb001,
                        format!("expanded clause lex error: {e}"),
                        Some(*span),
                    )
                })?;
                let non_eof: Vec<Token> = subst_tokens
                    .into_iter()
                    .filter(|t| !matches!(t.kind, TokenKind::Eof))
                    .collect();
                if is_resource_contract_v1_tokens(&non_eof) {
                    return Err(RequireBundleError::new(
                        RequireBundleCode::Qb007,
                        format!(
                            "expanded clause from bundle `{}` cannot produce `resource_contract_v1`",
                            pinned.decl.name
                        ),
                        Some(*span),
                    ));
                }
                let canonical = canonicalize_tokens(&non_eof);
                out.push((canonical, origin_prefix.clone()));
            }
            RequireBundleItem::BundleRef(nested_ref) => {
                let mut mapped_args = Vec::with_capacity(nested_ref.args.len());
                for arg in &nested_ref.args {
                    let Some(mapped) = param_map.get(arg.as_str()) else {
                        return Err(RequireBundleError::new(
                            RequireBundleCode::Qb006,
                            format!(
                                "nested bundle argument `{arg}` is not a parameter of bundle `{}`",
                                pinned.decl.name
                            ),
                            Some(nested_ref.span),
                        ));
                    };
                    mapped_args.push((*mapped).to_owned());
                }
                let mapped_ref = RequireBundleRef {
                    name: nested_ref.name.clone(),
                    args: mapped_args,
                    span: nested_ref.span,
                };
                expand_bundle_ref_recursive(
                    &mapped_ref,
                    target_name,
                    caller_params,
                    caller_return_type,
                    all_bundles,
                    visiting,
                    origin_prefix,
                    fuel - 1,
                    out,
                )?;
            }
        }

        origin_prefix.pop();
    }

    visiting.pop();
    Ok(())
}

/// Substitutes bundle parameter identifiers with target argument identifiers,
/// refusing variable capture when a target argument name already appears as a
/// free (non-parameter) word in `expression`.
fn substitute_clause_params(
    expression: &str,
    param_map: &BTreeMap<&str, &str>,
    span: Span,
) -> Result<String, RequireBundleError> {
    if param_map.is_empty() {
        return Ok(expression.to_owned());
    }
    let tokens = lex(expression).map_err(|e| {
        RequireBundleError::new(
            RequireBundleCode::Qb001,
            format!("clause lex error: {e}"),
            Some(span),
        )
    })?;
    let target_names: BTreeSet<&str> = param_map.values().copied().collect();
    let mut out_tokens = Vec::with_capacity(tokens.len());
    for tok in tokens {
        match tok.kind {
            TokenKind::Eof => break,
            TokenKind::Word(ref w) => {
                if let Some(replacement) = param_map.get(w.as_str()) {
                    out_tokens.push(Token {
                        kind: TokenKind::Word((*replacement).to_owned()),
                        span: tok.span,
                    });
                } else {
                    if target_names.contains(w.as_str()) {
                        return Err(RequireBundleError::new(
                            RequireBundleCode::Qb006,
                            format!(
                                "parameter substitution capture: target parameter `{w}` already occurs free in clause `{expression}`"
                            ),
                            Some(span),
                        ));
                    }
                    out_tokens.push(tok);
                }
            }
            _ => out_tokens.push(tok),
        }
    }
    Ok(canonicalize_tokens(&out_tokens))
}

/// Computes a deterministic SHA-256 identity pinning the canonical clause
/// expression and its full origin chain.
fn compute_clause_id(expression: &str, origin_chain: &[BundleOrigin]) -> String {
    let mut payload = String::new();
    payload.push_str("clause:");
    payload.push_str(expression);
    for origin in origin_chain {
        payload.push_str("\norigin:");
        payload.push_str(&origin.provider);
        payload.push(':');
        payload.push_str(&origin.module);
        payload.push(':');
        payload.push_str(&origin.source_sha256);
        payload.push(':');
        payload.push_str(&origin.bundle_name);
        payload.push('#');
        payload.push_str(&origin.item_index.to_string());
    }
    sha256_hex(payload.as_bytes())
}

fn scan_extern_fns(
    source: &str,
    local_decls: &[RequireBundleDecl],
) -> Result<Vec<ScannedExternFn>, RequireBundleError> {
    let tokens = lex(source).map_err(|e| {
        RequireBundleError::new(
            RequireBundleCode::Qb001,
            format!("lex error: {e}"),
            Some(e.span),
        )
    })?;
    let mut result = Vec::new();
    let mut idx = 0usize;

    while idx < tokens.len() {
        if matches!(tokens[idx].kind, TokenKind::Eof) {
            break;
        }
        // Skip already-parsed `require_bundle` declaration spans.
        if let Some(decl) = local_decls
            .iter()
            .find(|d| tokens[idx].span.start >= d.span.start && tokens[idx].span.end <= d.span.end)
        {
            while idx < tokens.len()
                && !matches!(tokens[idx].kind, TokenKind::Eof)
                && tokens[idx].span.end <= decl.span.end
            {
                idx += 1;
            }
            continue;
        }

        // Refuse stray `require bundle` outside `extern fn ... contract { ... }`
        // and `require_bundle { ... }`.
        if matches!(&tokens[idx].kind, TokenKind::Word(w) if w == "require")
            && matches!(tokens.get(idx + 1).map(|t| &t.kind), Some(TokenKind::Word(w)) if w == "bundle")
        {
            return Err(RequireBundleError::new(
                RequireBundleCode::Qb001,
                "`require bundle` is only valid inside an `extern fn` contract block or `require_bundle` declaration",
                Some(tokens[idx].span),
            ));
        }

        if matches!(&tokens[idx].kind, TokenKind::Word(w) if w == "extern")
            && matches!(tokens.get(idx + 1).map(|t| &t.kind), Some(TokenKind::Word(w)) if w == "fn")
        {
            let (scanned, next_idx) = scan_one_extern_fn(&tokens, idx)?;
            if let Some(ext) = scanned {
                result.push(ext);
            }
            idx = next_idx;
            continue;
        }

        idx += 1;
    }

    Ok(result)
}

fn scan_one_extern_fn(
    tokens: &[Token],
    start_idx: usize,
) -> Result<(Option<ScannedExternFn>, usize), RequireBundleError> {
    let mut idx = start_idx + 2; // skip `extern fn`
    let fn_name = match tokens.get(idx) {
        Some(Token {
            kind: TokenKind::Word(w),
            ..
        }) => {
            idx += 1;
            w.clone()
        }
        _ => return Ok((None, idx)),
    };

    // Parse parameter list
    let params = if matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::LeftParen))
    ) {
        let (p, next_idx) = parse_param_list(tokens, idx)?;
        idx = next_idx;
        p
    } else {
        return Ok((None, idx));
    };

    // Optional `-> ReturnType`
    let return_type = if matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::Arrow))
    ) {
        idx += 1;
        let ty_start = idx;
        while let Some(tok) = tokens.get(idx) {
            if matches!(
                &tok.kind,
                TokenKind::Word(w) if w == "contract" || w == "effects"
            ) || matches!(
                tok.kind,
                TokenKind::Symbol(Symbol::Semicolon | Symbol::LeftBrace) | TokenKind::Eof
            ) {
                break;
            }
            idx += 1;
        }
        canonicalize_tokens(&tokens[ty_start..idx])
    } else {
        "unit".to_owned()
    };

    // Skip optional `effects { ... }`
    if matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Word(w)) if w == "effects"
    ) {
        idx += 1;
        if matches!(
            tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::Symbol(Symbol::LeftBrace))
        ) {
            let mut depth = 1usize;
            idx += 1;
            while idx < tokens.len() && depth > 0 {
                match tokens[idx].kind {
                    TokenKind::Symbol(Symbol::LeftBrace) => depth += 1,
                    TokenKind::Symbol(Symbol::RightBrace) => depth -= 1,
                    TokenKind::Eof => break,
                    _ => {}
                }
                idx += 1;
            }
        }
    }

    // Look for `contract { ... }`
    if !matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Word(w)) if w == "contract"
    ) {
        return Ok((None, idx));
    }
    idx += 1;
    if !matches!(
        tokens.get(idx).map(|t| &t.kind),
        Some(TokenKind::Symbol(Symbol::LeftBrace))
    ) {
        return Ok((None, idx));
    }
    idx += 1; // enter `{`

    let mut items = Vec::new();
    let mut brace_depth = 1usize;
    while idx < tokens.len() && brace_depth > 0 {
        match &tokens[idx].kind {
            TokenKind::Eof => break,
            TokenKind::Symbol(Symbol::LeftBrace) => {
                brace_depth += 1;
                idx += 1;
            }
            TokenKind::Symbol(Symbol::RightBrace) => {
                brace_depth -= 1;
                idx += 1;
            }
            TokenKind::Word(w) if brace_depth == 1 && w == "requires" => {
                idx += 1;
                let expr_start = idx;
                let mut paren_depth = 0usize;
                while let Some(tok) = tokens.get(idx) {
                    match tok.kind {
                        TokenKind::Symbol(Symbol::LeftParen) => {
                            paren_depth += 1;
                            idx += 1;
                        }
                        TokenKind::Symbol(Symbol::RightParen) => {
                            paren_depth = paren_depth.saturating_sub(1);
                            idx += 1;
                        }
                        TokenKind::Symbol(Symbol::Semicolon) if paren_depth == 0 => break,
                        TokenKind::Symbol(Symbol::RightBrace) | TokenKind::Eof => break,
                        _ => idx += 1,
                    }
                }
                let expr_tokens = &tokens[expr_start..idx];
                if !expr_tokens.is_empty() {
                    items.push(ExternContractRequireItem::DirectRequires {
                        expression: canonicalize_tokens(expr_tokens),
                    });
                }
                if matches!(
                    tokens.get(idx).map(|t| &t.kind),
                    Some(TokenKind::Symbol(Symbol::Semicolon))
                ) {
                    idx += 1;
                }
            }
            TokenKind::Word(w) if brace_depth == 1 && w == "require" => {
                let (bundle_ref, next_idx) = parse_bundle_ref(tokens, idx)?;
                items.push(ExternContractRequireItem::BundleRef(bundle_ref));
                idx = next_idx;
            }
            _ => {
                idx += 1;
            }
        }
    }

    Ok((
        Some(ScannedExternFn {
            fn_name,
            params,
            return_type,
            items,
        }),
        idx,
    ))
}

fn apply_edits(source: &str, mut edits: Vec<(Span, String)>) -> String {
    edits.sort_by_key(|(span, _)| span.start);
    let mut out = String::with_capacity(source.len());
    let mut cursor = 0usize;
    for (span, replacement) in edits {
        if span.start >= cursor && span.end <= source.len() {
            out.push_str(&source[cursor..span.start]);
            out.push_str(&replacement);
            cursor = span.end;
        }
    }
    if cursor <= source.len() {
        out.push_str(&source[cursor..]);
    }
    out
}
