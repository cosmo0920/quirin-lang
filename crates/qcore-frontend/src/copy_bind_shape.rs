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

//! Card `COPY-BIND-SOCKET-SHAPE-COLLISION`: the copy bind and
//! `source.socket.v1`'s creation form told apart by a **token**, not by which
//! route was selected.
//!
//! `let NAME = NAME;` is the copy bind (`source.buffer.v1`, card
//! `OWNED-FIELD-ROUTE-REACH`) and the value bind of the task and scalar-call
//! routes; `let NAME = tcp;` / `let NAME = udp;` is the socket route's
//! creation form. Before this card the two were the same four tokens and the
//! only thing that told them apart was the route the module reached. That was
//! not only a dispatch-order hazard: a module that **bound** a transport word
//! (`let tcp = 5;`, or a parameter named `tcp`) had its `let c = tcp;`
//! classified as a creation by `source_socket::socket_uses` — so the `Q015`
//! gate demanded `#import std.socket;` — and, in the same module, admitted as a
//! copy of the binding by the buffer, task and scalar-call routes (measured,
//! `docs/reports/copy-bind-socket-shape-collision/`).
//!
//! The guard has two halves, both keyed on the token:
//!
//! 1. [`created_word_spelled_elsewhere`], called by the driver before any route
//!    lowers the module, beside `route_selection::ambiguous_selector_use`: a
//!    module that spells the creation form for a transport word `W` and also
//!    spells `W` **anywhere else** in its token stream — a binding, a
//!    parameter, a declaration name, a use — is refused at `Q020`, the
//!    route-selection band's "names both, refused rather than routed"
//!    condition, extended. In every admitted module a created transport word
//!    is therefore bound nowhere, so no reader on any route can resolve it to a
//!    value: whichever route the module reaches, the statement is a creation or
//!    it is refused.
//! 2. [`is_creation_word`], read by the buffer route's copy bind: a transport
//!    word is never that statement's source, so the buffer reader refuses the
//!    creation form by its own name (`Q051`) instead of reading it as a copy of
//!    an unbound name.
//!
//! The token set is the socket route's own (`TCP_KEYWORD`, `UDP_KEYWORD`,
//! reserved since `QUIRIN-SOCKET-V1`), so the two readers cannot disagree about
//! it; no word is reserved and no code allocated here. The Lean model is
//! `QCore.CopyBindSocketShape` (`AuditCopyBindSocketShape`).
use std::collections::BTreeSet;

use crate::frontend::{
    DeclarationKind, SemanticPass, SourceBlock, SourceDiagnostic, SourceProgram,
};
use crate::lexer::{Span, Symbol, Token, TokenKind};
use crate::source_socket::{TCP_KEYWORD, UDP_KEYWORD};

/// Whether `word` is a transport word: the source of `source.socket.v1`'s
/// creation form, and so never a copy bind's source.
#[must_use]
pub fn is_creation_word(word: &str) -> bool {
    matches!(word, TCP_KEYWORD | UDP_KEYWORD)
}

/// The transport-word token of a creation-form statement window, if the
/// window is one: `let`, any token, `=`, then a transport word — exactly the
/// window `source_socket::socket_uses` classifies as `SocketUse::Create`.
fn creation_source<'a>(window: &[&'a Token]) -> Option<&'a Token> {
    let is_word = |at: usize, expected: Option<&str>| match window.get(at).map(|token| &token.kind)
    {
        Some(TokenKind::Word(word)) => expected.is_none_or(|expected| word == expected),
        _ => false,
    };
    let source = window.get(3).copied()?;
    let creation = is_word(0, Some("let"))
        && matches!(
            window.get(2).map(|token| &token.kind),
            Some(TokenKind::Symbol(Symbol::Equal))
        )
        && matches!(&source.kind, TokenKind::Word(word) if is_creation_word(word));
    creation.then_some(source)
}

fn creation_sources(block: &SourceBlock, program: &SourceProgram, found: &mut Vec<(Span, String)>) {
    let tokens = program.token_stream();
    for statement in &block.statements {
        let window: Vec<&Token> = tokens
            .near(statement.span)
            .iter()
            .filter(|token| {
                statement.span.start <= token.span.start && token.span.end <= statement.span.end
            })
            .collect();
        if let Some(source) = creation_source(&window)
            && let TokenKind::Word(word) = &source.kind
        {
            found.push((source.span, word.clone()));
        }
        for nested in statement.value.nested_blocks() {
            creation_sources(nested, program, found);
        }
    }
}

/// A module that spells `source.socket.v1`'s creation form for a transport
/// word and spells that word anywhere else: the other spelling would let a
/// reader on some route take the creation for a copy of it, so the module is
/// refused before any route reads it (half 1 of the module doc).
#[must_use]
pub fn created_word_spelled_elsewhere(program: &SourceProgram) -> Option<SourceDiagnostic> {
    let mut sources = Vec::new();
    for declaration in &program.declarations {
        if declaration.value.kind == DeclarationKind::Function
            && let Some(body) = &declaration.value.body
        {
            creation_sources(body, program, &mut sources);
        }
    }
    if sources.is_empty() {
        return None;
    }
    let created: BTreeSet<&str> = sources.iter().map(|(_, word)| word.as_str()).collect();
    program.lexical_tokens().iter().find_map(|token| {
        let TokenKind::Word(word) = &token.kind else {
            return None;
        };
        if !created.contains(word.as_str()) || sources.iter().any(|(span, _)| *span == token.span) {
            return None;
        }
        Some(SourceDiagnostic {
            code: "Q020",
            pass: SemanticPass::OrdinaryTypes,
            span: token.span,
            message: format!(
                "route selection: `let NAME = {word};` is `source.socket.v1`'s creation form, and this module also spells `{word}` here, so a reader could take a creation for a copy of `{word}`; a transport word is a creation's source and nothing else, and the module is refused rather than routed"
            ),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{created_word_spelled_elsewhere, creation_sources, is_creation_word};
    use crate::frontend::{DeclarationKind, parse_source_program};
    use crate::source_socket::{SocketUse, socket_uses};

    fn refusal(source: &str) -> Option<String> {
        let program = parse_source_program(source).expect("parses");
        created_word_spelled_elsewhere(&program).map(|diagnostic| {
            assert_eq!(diagnostic.code, "Q020");
            source[diagnostic.span.start..diagnostic.span.end].to_owned()
        })
    }

    #[test]
    fn the_token_set_is_the_socket_routes() {
        assert!(is_creation_word("tcp") && is_creation_word("udp"));
        for word in ["p", "listener", "accept", "recv", "bytes", "Tcp", "TCP"] {
            assert!(!is_creation_word(word), "{word}");
        }
    }

    /// The guard's creation windows are exactly the socket classifier's
    /// `Create` windows, so the two readers cannot disagree about which
    /// statement is a creation.
    #[test]
    fn a_creation_is_what_the_socket_classifier_calls_one() {
        for (body, creates) in [
            ("let s = tcp;", true),
            ("let s = udp;", true),
            ("let s = p;", false),
            ("let s = accept l;", false),
            ("let tcp = 5;", false),
            ("let s = 5;", false),
            ("let s = tcp + 1;", true),
        ] {
            let source = format!("fn main() -> unit {{\n    {body}\n    return;\n}}\n");
            let program = parse_source_program(&source).expect("parses");
            let mut found = Vec::new();
            for declaration in &program.declarations {
                if declaration.value.kind == DeclarationKind::Function
                    && let Some(body) = &declaration.value.body
                {
                    creation_sources(body, &program, &mut found);
                }
            }
            assert_eq!(found.is_empty(), !creates, "{body}");
            assert_eq!(
                socket_uses(&program).contains_key(&SocketUse::Create),
                creates,
                "{body}"
            );
        }
    }

    #[test]
    fn every_other_spelling_of_a_created_word_refuses() {
        for (source, at) in [
            (
                "fn main() -> unit {\n    let tcp = 5;\n    let c = tcp;\n    return;\n}\n",
                "tcp",
            ),
            (
                "fn f(tcp: i32) -> i32 {\n    return 1;\n}\nfn main() -> unit {\n    let c = tcp;\n    return;\n}\n",
                "tcp",
            ),
            (
                "type udp { x: i32 }\nfn main() -> unit {\n    let c = udp;\n    return;\n}\n",
                "udp",
            ),
            (
                "fn main() -> unit {\n    let c = tcp;\n    print dec tcp;\n    return;\n}\n",
                "tcp",
            ),
        ] {
            assert_eq!(refusal(source).as_deref(), Some(at), "{source}");
        }
    }

    #[test]
    fn a_module_with_no_collision_is_untouched() {
        for source in [
            // A socket program: each created word appears only at its creations.
            "fn main() -> unit {\n    let l = tcp;\n    let c = tcp;\n    let u = udp;\n    return;\n}\n",
            // A bound transport word that no creation spells.
            "fn main() -> unit {\n    let udp = 3;\n    let c = tcp;\n    return;\n}\n",
            // A copy bind with no transport word.
            "fn main() -> unit {\n    let p = 1;\n    let q = p;\n    return;\n}\n",
            // A bound transport word with no creation at all.
            "fn main() -> unit {\n    let tcp = 5;\n    print dec tcp;\n    return;\n}\n",
        ] {
            assert_eq!(refusal(source), None, "{source}");
        }
    }
}
