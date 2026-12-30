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

//! Card **SP1-SYMBOLIC-OPENSSL-PREMISES** (contract specification C04.18.9):
//! the symbolic premise statement, its reader's fail-closed arms, and the
//! binding of its decision vectors, vocabulary and the four OpenSSL formulas
//! to the Lean model `QCore.PremiseFormula`. Card
//! **SP4-SYMBOLIC-LIBEVENT-PREMISES**: the SP4 vocabulary block and decision
//! vectors, and the seven libevent formulas bound to
//! `QCore.PremiseFormula.Libevent`. Card
//! **SP8-OUTER-CONTRACT-SYMBOLIC-STATEMENTS**: the SP8 block, the candidate
//! inventory constants, the outer header vectors (`QF004`) and the two outer
//! contract statements bound to `QCore.PremiseFormula.Outer`.

use std::collections::BTreeMap;

use qcore_frontend::lexer::{TokenKind, lex};
use qcore_frontend::premise_formula::{
    CLASSES, CLAUSE_DECISION_VECTORS, DECISION_VECTORS, INERT_DEFINITION, MAX_DEPTH, MAX_TOKENS,
    PROSE_PREMISE, PremiseFormula, Raw, Sort, VOCABULARY, canonical, check, lean, parse_tokens,
    premise_clause, read_source, sort,
};

const LEAN: &str = include_str!("../../../proof/QCore/PremiseFormula.lean");

/// Card SP4-SYMBOLIC-LIBEVENT-PREMISES: the Lean definitions of the libevent
/// formulas.
const LEAN_LIBEVENT: &str = include_str!("../../../proof/QCore/PremiseFormula/Libevent.lean");

/// The one module of `qcore-provider-libevent` that states a premise.
const LIBEVENT_MODULES: &[(&str, &str)] = &[(
    "monkey/intrusive_list.qv",
    include_str!("../../../providers/qcore-provider-libevent/contracts/monkey/intrusive_list.qv"),
)];

/// Every module of the OpenSSL user crate (`user-crates-load-path.json`'s
/// 18 since OPENSSL-FREE-REMAINING-INDIRECT-CALLBACKS), as shipped.
const OPENSSL_MODULES: &[(&str, &str)] = &[
    (
        "bio.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/bio.qv"),
    ),
    (
        "bio_slots.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/bio_slots.qv"),
    ),
    // Card OPENSSL-CLIENT-CERT-ENGINE-SETTER.
    (
        "client_cert_engine.qv",
        include_str!(
            "../../../providers/quirin-provider-openssl/contracts/openssl/client_cert_engine.qv"
        ),
    ),
    (
        "engine.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/engine.qv"),
    ),
    (
        "err.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/err.qv"),
    ),
    (
        "evp.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/evp.qv"),
    ),
    (
        "evp_digest.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/evp_digest.qv"),
    ),
    (
        "init.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/init.qv"),
    ),
    (
        "lookup.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/lookup.qv"),
    ),
    (
        "pem.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/pem.qv"),
    ),
    (
        "pkcs12.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/pkcs12.qv"),
    ),
    (
        "ssl.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/ssl.qv"),
    ),
    (
        "ssl_ctx.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/ssl_ctx.qv"),
    ),
    (
        "ssl_handshake.qv",
        include_str!(
            "../../../providers/quirin-provider-openssl/contracts/openssl/ssl_handshake.qv"
        ),
    ),
    // Card OPENSSL-CT-ENABLE-DECLARATIONS: SSL_CTX_enable_ct and SSL_enable_ct
    // name `openssl_builtin_slot_callbacks`.
    (
        "ssl_handshake_setters.qv",
        include_str!(
            "../../../providers/quirin-provider-openssl/contracts/openssl/ssl_handshake_setters.qv"
        ),
    ),
    (
        "ssl_io.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/ssl_io.qv"),
    ),
    (
        "stack.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/stack.qv"),
    ),
    (
        "teardown_slots.qv",
        include_str!(
            "../../../providers/quirin-provider-openssl/contracts/openssl/teardown_slots.qv"
        ),
    ),
    (
        "x509.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/x509.qv"),
    ),
    (
        "x509_store.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/x509_store.qv"),
    ),
];

fn tokens(source: &str) -> Vec<TokenKind> {
    lex(source)
        .unwrap()
        .into_iter()
        .map(|token| token.kind)
        .filter(|kind| *kind != TokenKind::Eof)
        .collect()
}

fn raw(source: &str) -> Raw {
    parse_tokens(&tokens(source)).unwrap_or_else(|e| panic!("{source}: {e}"))
}

/// The rows of a Lean list definition, one per line, between its opening
/// line and the closing `]`. A `--` comment line (a card's block header,
/// card SP3-SYMBOLIC-FLUENT-BIT-LIBC-PREMISES) is not a row.
fn lean_rows(opening: &str) -> Vec<String> {
    let start = LEAN
        .find(opening)
        .unwrap_or_else(|| panic!("no `{opening}`"));
    LEAN[start + opening.len()..]
        .lines()
        .map(str::trim)
        .skip_while(|line| line.is_empty())
        .take_while(|line| *line != "]")
        // Card SP2-SYMBOLIC-LIBRDKAFKA-PREMISES: a `--` line delimits a
        // card's block and is not a row.
        .filter(|line| !line.starts_with("--"))
        .map(|line| line.trim_end_matches(',').to_owned())
        .collect()
}

/// The right-hand side of a one-line Lean definition.
fn lean_definition(opening: &str) -> String {
    lean_definition_in(LEAN, opening)
}

/// The right-hand side of a one-line Lean definition in `text`.
fn lean_definition_in(text: &str, opening: &str) -> String {
    let line = text
        .lines()
        .find(|line| line.starts_with(opening))
        .unwrap_or_else(|| panic!("no `{opening}`"));
    line[opening.len()..].trim().to_owned()
}

#[test]
fn the_decision_vectors_are_the_lean_table() {
    let rust = DECISION_VECTORS
        .iter()
        .map(|(source, decision)| {
            let tree = raw(source);
            assert_eq!(check(&tree).is_ok(), *decision, "{source}");
            // The canonical printing reads back as the same tree.
            assert_eq!(raw(&canonical(&tree)), tree, "{source}");
            format!("({}, {decision})", lean(&tree))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        lean_rows("def decisionVectors : List (Raw × Bool) := ["),
        rust
    );
}

/// Card SP5-GLOBAL-PROSE-PREMISE-BAN: the clause decision vectors are the
/// Lean `clauseVectors`, and each decision is the reader's: a statement
/// holding a string literal renders as `.str` (its first literal) and is
/// refused by name; any other statement renders as `.formula` of its tree and
/// is accepted exactly when the judgment accepts the tree.
#[test]
fn the_clause_vectors_are_the_lean_table() {
    let rust = CLAUSE_DECISION_VECTORS
        .iter()
        .map(|(source, decision)| {
            let kinds = tokens(source);
            let result = premise_clause(&kinds);
            assert_eq!(matches!(result, Ok(Some(_))), *decision, "{source}");
            let statement = &kinds[4..kinds.len() - 1];
            let rendered = if let Some(text) = statement.iter().find_map(|token| match token {
                TokenKind::StringLiteral(text) => Some(text),
                _ => None,
            }) {
                assert!(
                    result
                        .as_ref()
                        .is_err_and(|refusal| refusal.starts_with(PROSE_PREMISE)),
                    "{source}"
                );
                format!("(.str \"{text}\")")
            } else {
                let tree = parse_tokens(statement).unwrap_or_else(|e| panic!("{source}: {e}"));
                assert_eq!(check(&tree).is_ok(), *decision, "{source}");
                format!("(.formula {})", lean(&tree))
            };
            format!("({rendered}, {decision})")
        })
        .collect::<Vec<_>>();
    assert_eq!(
        lean_rows("def clauseVectors : List (Stmt × Bool) := ["),
        rust
    );
}

#[test]
fn the_vocabulary_is_the_lean_table() {
    let rust = VOCABULARY
        .iter()
        .map(|term| {
            format!(
                "(\"{}\", [{}], {})",
                term.name,
                term.arguments
                    .iter()
                    .map(|sort| sort.lean())
                    .collect::<Vec<_>>()
                    .join(", "),
                term.result.lean()
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        lean_rows("def vocab : List (String × List Srt × Srt) := ["),
        rust
    );
    let quoted = |opening: &str, closing: &str| {
        let start = LEAN.find(opening).unwrap() + opening.len();
        let end = start + LEAN[start..].find(closing).unwrap();
        LEAN[start..end]
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(quoted("def classes : List String :=", "\n\n"), CLASSES);
    // Every name is distinct, and no constant is a term.
    let mut names = VOCABULARY.iter().map(|t| t.name).collect::<Vec<_>>();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), VOCABULARY.len());
}

#[test]
fn inert_is_its_definition() {
    let tree = raw(INERT_DEFINITION);
    assert_eq!(sort(&tree), Ok(Sort::Eff));
    assert_eq!(canonical(&tree), INERT_DEFINITION);
    assert_eq!(lean(&tree), lean_definition("def inertDefinition : Raw :="));
}

/// Every `resource_premise` clause of the OpenSSL crate's modules, read by
/// the contract format's premise reader: `(module, name, statement)`.
fn openssl_premises() -> Vec<(&'static str, String, PremiseFormula)> {
    premises_of(OPENSSL_MODULES)
}

/// Every `resource_premise` clause of `modules`, read by the contract
/// format's premise reader: `(module, name, statement)`.
fn premises_of(
    modules: &[(&'static str, &'static str)],
) -> Vec<(&'static str, String, PremiseFormula)> {
    let mut out = Vec::new();
    for (module, text) in modules {
        let stripped = text
            .lines()
            .map(|line| line.split("//").next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n");
        let mut rest = stripped.as_str();
        while let Some(at) = rest.find("requires resource_premise(") {
            let clause = &rest[at + "requires ".len()..];
            let end = clause.find(';').unwrap();
            let (name, statement) = premise_clause(&tokens(&clause[..end]))
                .unwrap_or_else(|e| panic!("{module}: {e}"))
                .unwrap();
            out.push((*module, name, statement));
            rest = &clause[end..];
        }
    }
    out
}

#[test]
fn the_openssl_formulas_are_the_lean_definitions() {
    // Each premise name with the Lean definitions its statements may be, and
    // how many clauses state each.
    let lean_names: &[(&str, &[(&str, usize)])] = &[
        (
            // Card MISSING-CONTRACTS-53: EVP_default_properties_is_fips_enabled
            // (31). Card FQ-34: SSL_set_fd (32). Card K6: EVP_MD_fetch (33).
            // Card U7: BIO_new_mem_buf (34). Card U8: EVP_PKEY_sign_init (35).
            // Card R6-OpenSSL-U4-Harvest: SSL_set_connect_state (36).
            "openssl_ex_data_callbacks",
            &[("def exDataFormula : Raw :=", 36)],
        ),
        (
            "openssl_unstated_callback_slots",
            &[
                ("def unstatedFormula : Raw :=", 5),
                // Card OPENSSL-OBJECT-FREES-SILENT-METHOD-CALLBACKS: X509_free,
                // EVP_PKEY_free, PKCS12_free, ENGINE_free and EVP_MD_CTX_free
                // joined the three frees. Card
                // OPENSSL-INNER-FREES-SILENT-METHOD-CALLBACKS: the four
                // SSL_CTX_use_* loaders, the two PEM readers, d2i_PKCS12_bio
                // and the two verify-path calls (the handshake statement, on
                // the other five, conjoins the free statement). Card
                // OPENSSL-FREE-REMAINING-INDIRECT-CALLBACKS: X509_free,
                // EVP_PKEY_free and ENGINE_free state every item and drop
                // it. Card OPENSSL-RELEASED-PARAMETER-SLOTS: PKCS12_free and
                // EVP_MD_CTX_free state their slots through the released
                // argument; PKCS12_free names the free statement for a CRL's
                // method, EVP_MD_CTX_free drops it, and no declaration names
                // the released free's statement (`unstatedReleasedFreeFormula`).
                ("def unstatedFreeFormula : Raw :=", 13),
            ],
        ),
        (
            // Card FQ-34: SSL_set_fd (11).
            "openssl_builtin_bio_methods",
            &[("def builtinFormula : Raw :=", 11)],
        ),
        (
            "openssl_builtin_lookup_methods",
            // Card OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS: the statement
            // of a read on the four handshake and I/O calls, SSL_shutdown and
            // the two verify-path calls.
            &[
                ("def builtinLookupFormula : Raw :=", 3),
                ("def builtinLookupReadFormula : Raw :=", 7),
            ],
        ),
        (
            // Card FQ-34: SSL_set_fd (3).
            "openssl_bio_free_callbacks",
            &[("def bioFreeFormula : Raw :=", 3)],
        ),
        // Card OPENSSL-FREE-REMAINING-INDIRECT-CALLBACKS: on the eight frees
        // that run teardown functions and the fourteen calls that free inside.
        (
            "openssl_builtin_teardown_functions",
            &[("def builtinTeardownFormula : Raw :=", 22)],
        ),
        (
            "openssl_loaded_module_functions",
            &[
                ("def loadedTeardownFormula : Raw :=", 22),
                // Card OPENSSL-CLIENT-CERT-ENGINE-SETTER: over the slots of
                // SSL_CTX_set_client_cert_engine's engine.
                ("def loadedEngineFormula : Raw :=", 1),
            ],
        ),
        (
            "openssl_builtin_engine_functions",
            &[("def builtinEngineFormula : Raw :=", 1)],
        ),
        // Card FQ-32 (OPENSSL-CT-VALIDATION-LIBRARY-WRITER): on the four
        // handshake and I/O calls, which state the CT validation slot (4).
        // Card OPENSSL-CT-ENABLE-DECLARATIONS: plus SSL_CTX_enable_ct and
        // SSL_enable_ct (6).
        (
            "openssl_builtin_slot_callbacks",
            &[("def builtinSlotFormula : Raw :=", 6)],
        ),
        // Card U8 (OPENSSL-EVP-DISPATCH): EVP_PKEY_sign_init, EVP_DigestUpdate,
        // and EVP_DigestFinal_ex (3). Card Q6-OpenSSL-EVP-X509: EVP_PKEY_sign,
        // EVP_DigestFinalXOF, and EVP_DigestSqueeze (+3 -> 6).
        // Card R6-OpenSSL-U4-Harvest: EVP_PKEY_sign_message_update and
        // EVP_PKEY_sign_message_final (+2 -> 8). Waves AO + AP:
        // EVP_PKEY_get_raw_public_key, EVP_PKEY_get_raw_private_key and
        // EVP_MD_CTX_get_size_ex (+3 -> 11).
        (
            "openssl_evp_dispatch_callbacks",
            &[("def evpDispatchFormula : Raw :=", 11)],
        ),
    ];
    let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (_, name, formula) in openssl_premises() {
        assert_eq!(lean(&formula.raw), lean(&raw(&formula.canonical)));
        by_name.entry(name).or_default().push(lean(&formula.raw));
    }
    assert_eq!(by_name.len(), lean_names.len(), "{:?}", by_name.keys());
    let mut total = 0;
    for (name, definitions) in lean_names {
        let trees = &by_name[*name];
        for (definition, count) in *definitions {
            let tree = lean_definition(definition);
            assert_eq!(
                trees.iter().filter(|t| **t == tree).count(),
                *count,
                "{name} {definition}"
            );
            total += count;
        }
        assert_eq!(
            trees.len(),
            definitions.iter().map(|(_, count)| count).sum::<usize>(),
            "{name}: a statement matches no Lean definition"
        );
    }
    // Card OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS (115); card FQ-32: the
    // library-value premise on four calls (119); card
    // OPENSSL-CLIENT-CERT-ENGINE-SETTER: the two engine premises (121); card
    // FQ-34: SSL_set_fd's three premises (124 together); card K6:
    // EVP_MD_fetch's ex_data premise (125); card U7: BIO_new_mem_buf's ex_data
    // premise (126); card U8: EVP_PKEY_sign_init's ex_data premise + 3
    // evp_dispatch premises across EVP_PKEY_sign_init / EVP_DigestUpdate /
    // EVP_DigestFinal_ex (130); card Q6-OpenSSL-EVP-X509: +3 evp_dispatch
    // premises across EVP_PKEY_sign / EVP_DigestFinalXOF / EVP_DigestSqueeze
    // (133); card R6-OpenSSL-U4-Harvest: +1 ex_data (SSL_set_connect_state) +
    // +2 evp_dispatch (EVP_PKEY_sign_message_update /
    // EVP_PKEY_sign_message_final) (136); Waves AO + AP: +3 evp_dispatch
    // (EVP_PKEY_get_raw_public_key / EVP_PKEY_get_raw_private_key /
    // EVP_MD_CTX_get_size_ex) (139).
    // Card OPENSSL-CT-ENABLE-DECLARATIONS: +2 openssl_builtin_slot_callbacks
    // (SSL_CTX_enable_ct / SSL_enable_ct) (141).
    assert_eq!(total, 141);
}

/// Card SP3-SYMBOLIC-FLUENT-BIT-LIBC-PREMISES: the three modules of
/// `quirin-provider-fluent-bit` that state a premise (the crate's own test
/// refuses a prose premise in every one of its modules).
const FLUENT_BIT_MODULES: &[(&str, &str)] = &[
    (
        "input_chunk_name.qv",
        include_str!(
            "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/input_chunk_name.qv"
        ),
    ),
    (
        "loop_owner.qv",
        include_str!(
            "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/loop_owner.qv"
        ),
    ),
    (
        "output_singleplex.qv",
        include_str!(
            "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/output_singleplex.qv"
        ),
    ),
];

const LEAN_FLUENT_BIT: &str = include_str!("../../../proof/QCore/PremiseFormula/FluentBit.lean");

#[test]
fn the_fluent_bit_formulas_are_the_lean_definitions() {
    let expected = [
        (
            "input_chunk_name.qv",
            "untracked_handback",
            "def untrackedHandbackFormula : Raw :=",
        ),
        (
            "loop_owner.qv",
            "ingestion_active",
            "def ingestionActiveFormula : Raw :=",
        ),
        (
            "output_singleplex.qv",
            "synchronous_output_reachability",
            "def synchronousOutputFormula : Raw :=",
        ),
    ];
    let premises = premises_of(FLUENT_BIT_MODULES);
    assert_eq!(premises.len(), expected.len());
    for ((module, name, statement), (want_module, want_name, definition)) in
        premises.into_iter().zip(expected)
    {
        assert_eq!((module, name.as_str()), (want_module, want_name));
        let formula = statement;
        assert_eq!(raw(&formula.canonical), formula.raw, "{name}");
        assert_eq!(
            lean(&formula.raw),
            lean_definition_in(LEAN_FLUENT_BIT, definition),
            "{name}"
        );
    }
}

/// Card SP5-GLOBAL-PROSE-PREMISE-BAN (C04.18): a premise clause is a
/// formula; a string statement, quoted formula included, is refused by name
/// (`QF001`), never read as a premise.
#[test]
fn a_premise_clause_is_a_formula_and_a_string_is_refused() {
    let read = |source: &str| premise_clause(&tokens(source));
    assert_eq!(read("resource_borrowed(p)"), Ok(None));
    assert_eq!(read("resource_premise_all(a, b)"), Ok(None));
    let Ok(Some((name, formula))) =
        read("resource_premise(slots, quant  all #f in #stated :\n #f |-> #inert)")
    else {
        panic!("formula premise");
    };
    assert_eq!(name, "slots");
    // The statement is the canonical printing, whatever the spacing.
    assert_eq!(formula.canonical, "quant all #f in #stated: #f |-> #inert");
    for prose in [
        "resource_premise(served, \"a callback takes nothing\")",
        "resource_premise(name, \"\")",
        "resource_premise(name, \"a\", \"b\")",
        // A quoted formula is a string too.
        "resource_premise(name, \"#stated |-> #inert\")",
        // A string anywhere in the statement.
        "resource_premise(name, #stated |-> #inert && \"and more\")",
    ] {
        let refusal = read(prose).expect_err(prose);
        assert!(refusal.starts_with(PROSE_PREMISE), "{prose}: {refusal}");
        assert_eq!(PROSE_PREMISE, "QF001");
    }
    for malformed in [
        "resource_premise",
        "resource_premise()",
        "resource_premise(Name, #stated |-> #inert)",
        "resource_premise(Name, \"a sentence\")",
        "resource_premise(name)",
        "resource_premise(name, )",
        // Fail-closed: an unknown term, an ill-sorted or unbound formula.
        "resource_premise(name, #unknown |-> #inert)",
        "resource_premise(name, #freed |-> #inert)",
        "resource_premise(name, #x |-> #inert)",
    ] {
        let refusal = read(malformed).expect_err(malformed);
        assert!(
            !refusal.starts_with(PROSE_PREMISE),
            "{malformed}: {refusal}"
        );
    }
}

#[test]
fn malformed_syntax_is_refused() {
    for malformed in [
        "",
        "#args()",
        "#of(SSL, #args, #freed) |-> #inert",
        "#args | #created \\ #freed",
        "#args \\ #created \\ #freed",
        "#args \\ #created | #freed",
        // Set difference has one spelling, `\\`: `-` is refused.
        "#slots(#args) - #stated |-> #inert",
        "#args - #created",
        "#args | #created - #freed",
        "#stated |-> #inert |-> #inert",
        "#a in #b in #c",
        "#a == #b == #c",
        "quant #x in #args: #x in #freed",
        "quant all x in #args: #x in #freed",
        "quant all #x #args: #x in #freed",
        "quant all #x in #args #x in #freed",
        "quant all #X in #args: #X in #freed",
        "{#args}",
        "42 |-> #inert",
        "\"text\"",
        "ssl in #args",
        "#stated ||-> #inert",
        "#stated ->| #inert",
        "#stated !-> #inert",
        "#stated |-> #inert)",
        "(#stated |-> #inert",
        "#stated |-> #inert #inert",
        "#Stated |-> #inert",
        "#stated & #stated",
        "#stated || #stated",
        "!(#stated |-> #inert)",
    ] {
        let lexed = lex(malformed);
        let refused = match lexed {
            Err(_) => true,
            Ok(tokens) => {
                let kinds = tokens
                    .into_iter()
                    .map(|t| t.kind)
                    .filter(|k| *k != TokenKind::Eof)
                    .collect::<Vec<_>>();
                parse_tokens(&kinds).is_err()
            }
        };
        assert!(refused, "{malformed}");
    }
    // Bounds: nesting and length.
    let deep = format!(
        "{}#stated |-> #inert{}",
        "(".repeat(MAX_DEPTH + 1),
        ")".repeat(MAX_DEPTH + 1)
    );
    assert!(read_source(&deep).is_err());
    let long = vec!["#stated |-> #inert"; MAX_TOKENS / 3 + 1].join(" && ");
    assert!(read_source(&long).is_err());
    let fits = ["#stated |-> #inert"; 8].join(" && ");
    assert!(read_source(&fits).is_ok());
}

#[test]
fn the_printing_parenthesizes_exactly_where_needed() {
    for (source, printed) in [
        (
            "(#a |-> #inert) && (#b |-> #inert)",
            "#a |-> #inert && #b |-> #inert",
        ),
        (
            "#a |-> #inert && (#b |-> #inert && #c |-> #inert)",
            "#a |-> #inert && (#b |-> #inert && #c |-> #inert)",
        ),
        (
            "(quant all #x in #args: #x in #freed) && #stated |-> #inert",
            "(quant all #x in #args: #x in #freed) && #stated |-> #inert",
        ),
        (
            "#stated |-> #inert && (quant all #x in #args: #x in #freed)",
            "#stated |-> #inert && quant all #x in #args: #x in #freed",
        ),
        (
            "(#stated |-> #inert -> #stated |-> #inert) -> #stated |-> #inert",
            "(#stated |-> #inert -> #stated |-> #inert) -> #stated |-> #inert",
        ),
        ("((#args | #freed) | #created)", "#args | #freed | #created"),
        ("#args | (#freed | #created)", "#args | (#freed | #created)"),
        (
            "(#args | #freed) \\ #created",
            "(#args | #freed) \\ #created",
        ),
        (
            "#args \\ (#freed \\ #created)",
            "#args \\ (#freed \\ #created)",
        ),
    ] {
        let tree = raw(source);
        assert_eq!(canonical(&tree), printed, "{source}");
        assert_eq!(raw(printed), tree, "{source}");
    }
}

/// Card SP4-SYMBOLIC-LIBEVENT-PREMISES: each of the seven premises of
/// `mk_http_thread_destroy` is stated as a formula, once, and it is exactly
/// the Lean definition `QCore.PremiseFormula.Libevent` proves well-formed.
#[test]
fn the_libevent_formulas_are_the_lean_definitions() {
    let lean_names = [
        (
            "scheduler_exact_parent_embedding",
            "def parentEmbeddingFormula : Raw :=",
        ),
        (
            "scheduler_tls_params_owned",
            "def tlsParamsFormula : Raw :=",
        ),
        ("scheduler_callee_live", "def calleeLiveFormula : Raw :="),
        (
            "scheduler_borrowed_chain_live",
            "def borrowedChainFormula : Raw :=",
        ),
        (
            "scheduler_valid_membership",
            "def validMembershipFormula : Raw :=",
        ),
        (
            "scheduler_no_later_alias_use",
            "def noLaterAliasFormula : Raw :=",
        ),
        (
            "scheduler_valgrind_request_neutral",
            "def valgrindNeutralFormula : Raw :=",
        ),
    ];
    let premises = premises_of(LIBEVENT_MODULES);
    assert_eq!(premises.len(), lean_names.len());
    for (name, definition) in lean_names {
        let stated = premises
            .iter()
            .filter(|(_, premise, _)| premise == name)
            .collect::<Vec<_>>();
        assert_eq!(stated.len(), 1, "{name}");
        let formula = &stated[0].2;
        assert_eq!(raw(&formula.canonical), formula.raw, "{name}");
        assert_eq!(
            lean(&formula.raw),
            lean_definition_in(LEAN_LIBEVENT, definition),
            "{name}"
        );
        assert!(tokens(&formula.canonical).len() <= MAX_TOKENS, "{name}");
    }
}

// ---- Card SP8-OUTER-CONTRACT-SYMBOLIC-STATEMENTS. ----

const LEAN_OUTER: &str = include_str!("../../../proof/QCore/PremiseFormula/Outer.lean");
const FLUENT_BIT_OUTER: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/outer.qv");
const LIBRDKAFKA_OUTER: &str =
    include_str!("../../../providers/qcore-provider-librdkafka/contracts/librdkafka/outer.qv");

/// The rows of a Lean list definition in `text` (as [`lean_rows`]).
fn lean_rows_in(text: &str, opening: &str) -> Vec<String> {
    let start = text
        .find(opening)
        .unwrap_or_else(|| panic!("no `{opening}`"));
    text[start + opening.len()..]
        .lines()
        .map(str::trim)
        .skip_while(|line| line.is_empty())
        .take_while(|line| *line != "]")
        .filter(|line| !line.starts_with("--"))
        .map(|line| line.trim_end_matches(',').to_owned())
        .collect()
}

/// The outer header vectors are the Lean `outerVectors`, and each decision is
/// the reader's: a statement holding a string literal renders as `.str` and
/// is refused by name (`QF004`); any other renders as `.formula` of its tree,
/// accepted exactly when the judgment accepts it.
#[test]
fn the_outer_vectors_are_the_lean_table() {
    use qcore_frontend::premise_formula::{OUTER_DECISION_VECTORS, PROSE_OUTER, outer_header};
    let rust = OUTER_DECISION_VECTORS
        .iter()
        .map(|(source, decision)| {
            let kinds = tokens(source);
            let result = outer_header(&kinds);
            assert_eq!(
                matches!(result, Ok(Some((_, Some(_))))),
                *decision,
                "{source}"
            );
            // `# outer [ [ contract ] ] NAME ,` is nine tokens.
            let statement = &kinds[9..];
            let rendered = if let Some(text) = statement.iter().find_map(|token| match token {
                TokenKind::StringLiteral(text) => Some(text),
                _ => None,
            }) {
                assert!(
                    result
                        .as_ref()
                        .is_err_and(|refusal| refusal.starts_with(PROSE_OUTER)),
                    "{source}"
                );
                format!("(.str \"{text}\")")
            } else {
                let tree = parse_tokens(statement).unwrap_or_else(|e| panic!("{source}: {e}"));
                assert_eq!(check(&tree).is_ok(), *decision, "{source}");
                format!("(.formula {})", lean(&tree))
            };
            format!("({rendered}, {decision})")
        })
        .collect::<Vec<_>>();
    assert_eq!(
        lean_rows_in(LEAN_OUTER, "def outerVectors : List (Stmt × Bool) := ["),
        rust
    );
    assert_eq!(PROSE_OUTER, "QF004");
}

/// The registered candidate inventory constants are the Lean `inventories`,
/// each a well-shaped constant of sort `obj`, and a well-shaped constant that
/// is not registered is refused.
#[test]
fn the_inventory_constants_are_the_lean_table() {
    use qcore_frontend::premise_formula::{CANDIDATE_INVENTORIES, candidate_shaped};
    let start = LEAN.find("def inventories : List String :=").unwrap();
    let end = start + LEAN[start..].find("]").unwrap();
    let lean_constants = LEAN[start..end]
        .split('"')
        .skip(1)
        .step_by(2)
        .collect::<Vec<_>>();
    assert_eq!(lean_constants, CANDIDATE_INVENTORIES);
    for constant in CANDIDATE_INVENTORIES {
        assert!(candidate_shaped(constant), "{constant}");
        assert_eq!(sort(&raw(constant)), Ok(Sort::Obj));
    }
    let unregistered = format!("CANDIDATES_{}", "0".repeat(64));
    assert!(sort(&raw(&unregistered)).is_err());
    // A lower-case digest, a short one, or a constant over the 64-byte bound
    // with another prefix is no constant at all.
    assert!(parse_tokens(&tokens(&format!("CANDIDATES_{}", "a".repeat(64)))).is_err());
    assert!(parse_tokens(&tokens(&format!("CANDIDATES_{}", "0".repeat(63)))).is_err());
    assert!(parse_tokens(&tokens(&format!("INVENTORY_{}", "0".repeat(64)))).is_err());
}

/// The defining header's statement of an outer module.
fn outer_statement(text: &str) -> PremiseFormula {
    use qcore_frontend::frontend::{SourceContractClauseKind, parse_source_program};
    use qcore_frontend::premise_formula::outer_header;
    let program = parse_source_program(text).unwrap();
    let mut found = Vec::new();
    for declaration in &program.declarations {
        let Some(contract) = &declaration.value.function_contract else {
            continue;
        };
        for clause in &contract.clauses {
            if clause.value.kind == SourceContractClauseKind::QuantOuter
                && let Ok(Some((_, Some(formula)))) =
                    outer_header(&tokens(&clause.value.expression_source))
            {
                found.push(formula);
            }
        }
    }
    assert_eq!(found.len(), 1);
    found.pop().unwrap()
}

/// The two outer contract statements are the Lean definitions
/// `QCore.PremiseFormula.Outer` proves well-formed and related: the
/// librdkafka statement is `rkFormula`, and the Fluent Bit statement is
/// `fbOwnFormula && rkFormula` (`fbFormula`, so `fb_entails_rk`).
#[test]
fn the_outer_statements_are_the_lean_definitions() {
    let rk = outer_statement(LIBRDKAFKA_OUTER);
    let fb = outer_statement(FLUENT_BIT_OUTER);
    let rk_lean = lean_definition_in(LEAN_OUTER, "def rkFormula : Raw :=");
    let own_lean = lean_definition_in(LEAN_OUTER, "def fbOwnFormula : Raw :=");
    assert_eq!(lean(&rk.raw), rk_lean);
    assert_eq!(lean(&fb.raw), format!("(.bin .conj {own_lean} {rk_lean})"));
    assert_eq!(
        lean_definition_in(LEAN_OUTER, "def fbFormula : Raw :="),
        ".bin .conj fbOwnFormula rkFormula"
    );
    for formula in [&rk, &fb] {
        assert_eq!(raw(&formula.canonical), formula.raw);
        assert!(tokens(&formula.canonical).len() <= MAX_TOKENS);
    }
}
