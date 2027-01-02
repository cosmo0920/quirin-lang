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

//! Unit tests of card AG2-UNRESOLVED-ALIAS (gateway rule 62): the decision
//! table, the type reader and the copy admission.

use super::*;

#[test]
fn a_copy_handed_back_or_escaping_withholds() {
    for used in [Use::Return, Use::Write, Use::Address, Use::Other] {
        assert_eq!(decide(Subject::Copy, used), Decision::Withhold);
    }
    for used in [Use::Rebind, Use::Write, Use::Address, Use::Other] {
        assert_eq!(decide(Subject::Formal, used), Decision::Withhold);
    }
}

#[test]
fn object_pointer_reads_the_type_spelling() {
    assert!(object_pointer("struct x_rec *"));
    assert!(object_pointer("const void *"));
    assert!(object_pointer("const rd_kafka_topic_partition_t *"));
    assert!(!object_pointer("int"));
    assert!(!object_pointer("int (*)(void *)"));
    assert!(!object_pointer("char [8]"));
    assert!(!object_pointer("struct x_rec *volatile"));
    assert!(!object_pointer("_Atomic(struct x_rec *)"));
}

#[test]
fn a_pointer_to_pointer_formal_is_not_single_level() {
    assert!(single_level_pointer("const void *"));
    assert!(single_level_pointer("struct x_rec *"));
    // A top-level-qualified pointer spelling is not read (narrow, as rule 54).
    assert!(!single_level_pointer("const char *const"));
    assert!(!single_level_pointer("void **"));
    assert!(!single_level_pointer("struct x_rec *const *"));
    assert!(!single_level_pointer("char * *"));
    assert!(!single_level_pointer("int"));
}

fn sample() -> CustodyFreeCopies {
    CustodyFreeCopies {
        literals: true,
        constants: ["X_OK".to_owned()].into(),
        formals: ["ctx".to_owned()].into(),
        copies: ["r".to_owned(), "s".to_owned()].into(),
        locals: ["r".to_owned(), "s".to_owned(), "err".to_owned()].into(),
        const_cursors: BTreeSet::new(),
        literal_fallback_formals: BTreeSet::new(),
        scalar_formals: ["bsid".to_owned()].into(),
        formal_cursor_copies: BTreeSet::new(),
    }
}

#[test]
fn admits_reads_each_reading_and_nothing_else() {
    let copies = sample();
    assert_eq!(copies.admits("r", "ctx"), Some(Reading::FormalCopy));
    assert_eq!(copies.admits("s", "r"), Some(Reading::FormalCopy));
    assert_eq!(copies.admits("err", LITERAL), Some(Reading::Literal));
    assert_eq!(copies.admits("err", "X_OK"), Some(Reading::Constant));
    // A formal destination, an unknown source, a non-copy destination of a
    // formal: no reading.
    assert_eq!(copies.admits("ctx", LITERAL), None);
    assert_eq!(copies.admits("err", "ctx"), None);
    assert_eq!(copies.admits("err", "other"), None);
    let ambiguous = CustodyFreeCopies {
        literals: false,
        ..sample()
    };
    assert_eq!(ambiguous.admits("err", LITERAL), None);
    assert!(CustodyFreeCopies::default().is_empty());
    assert!(!sample().is_empty());
}

use crate::decision_vectors;

fn parse_subject(name: &str) -> Subject {
    match name {
        "formal" => Subject::Formal,
        "copy" => Subject::Copy,
        other => panic!("unknown Subject `{other}`"),
    }
}

fn parse_use(name: &str) -> Use {
    match name {
        "copyToLocal" => Use::CopyToLocal,
        "initLocal" => Use::InitLocal,
        "nullTest" => Use::NullTest,
        "dereference" => Use::Dereference,
        "callArgument" => Use::CallArgument,
        "rebind" => Use::Rebind,
        "return" => Use::Return,
        "write" => Use::Write,
        "address" => Use::Address,
        "other" => Use::Other,
        other => panic!("unknown Use `{other}`"),
    }
}

fn parse_decision(name: &str) -> Decision {
    match name {
        "admit" => Decision::Admit,
        "withhold" => Decision::Withhold,
        other => panic!("unknown Decision `{other}`"),
    }
}

/// Single-source decision-vector test for `custody_free_copy.vectors.json`
/// (legacy `DECISION_VECTORS` retired in card TA-5 after side-by-side parity).
#[test]
fn decision_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/custody_free_copy.vectors.json"
    ));
    let mut harness = vf.harness();
    let actuals = harness.assert_table(
        "decision",
        |row| {
            let subject = parse_subject(row.str("subject"));
            let used = parse_use(row.str("used"));
            let decision = decide(subject, used);
            let (s, u) = spelled(subject, used);
            let d = match decision {
                Decision::Admit => "admit",
                Decision::Withhold => "withhold",
            };
            (s, u, d)
        },
        |row| {
            let d = match parse_decision(row.expected_str()) {
                Decision::Admit => "admit",
                Decision::Withhold => "withhold",
            };
            (row.str("subject"), row.str("used"), d)
        },
    );
    let expected_pairs: Vec<(&str, &str)> = [Subject::Formal, Subject::Copy]
        .into_iter()
        .flat_map(|subject| ALL_USES.into_iter().map(move |used| spelled(subject, used)))
        .collect();
    let observed_pairs: Vec<(&str, &str)> = actuals.iter().map(|&(s, u, _)| (s, u)).collect();
    assert_eq!(observed_pairs, expected_pairs);
    harness.finish();
}

/// Pure mirror of `cursor_use_admitted`'s `Use` decision boundary for
/// `QCore.ConstScalarCursor` single-source vectors (card TA-3).
fn eval_const_scalar_cursor_use(is_formal: bool, cursor_use: &str) -> bool {
    match cursor_use {
        "copyToLocal" | "nullTest" | "derefRead" | "borrowedCallArg" | "stepOrArith" => true,
        "returnBorrowed" => !is_formal,
        "addrTaken" | "storeToMemory" | "custodyCallArg" => false,
        other => panic!("unknown CursorUse `{other}`"),
    }
}

/// Additive single-source decision-vector test for `QCore.ConstScalarCursor`
/// (`const_scalar_cursor.vectors.json`, card TA-3).
#[test]
fn const_scalar_cursor_vectors_hold() {
    assert!(const_scalar_byte_pointer("const char *"));
    assert!(const_scalar_byte_pointer("const uint8_t *"));
    assert!(!const_scalar_byte_pointer("char *"));
    assert!(!const_scalar_byte_pointer("const struct s *"));

    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/const_scalar_cursor.vectors.json"
    ));
    let mut harness = vf.harness();

    let use_results = harness.assert_table(
        "use_admitted",
        |row| eval_const_scalar_cursor_use(row.bool("is_formal"), row.str("cursor_use")),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(use_results.len(), 18);

    let cursor_results = harness.assert_table(
        "cursor_admitted",
        |row| {
            let pointee_ok = match row.str("pointee") {
                "constScalarByte" => const_scalar_byte_pointer("const char *"),
                "mutableOrAggregate" => const_scalar_byte_pointer("char *"),
                other => panic!("unknown PointeeKind `{other}`"),
            };
            let never_bound = row.bool("never_bound");
            let uses = row.bool_str_pairs("uses");
            pointee_ok
                && never_bound
                && uses
                    .into_iter()
                    .all(|(is_formal, u)| eval_const_scalar_cursor_use(is_formal, u))
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(cursor_results.len(), 7);

    harness.finish();
}

/// Fail-closed self-test: unknown JSON fields are rejected by `VectorFile::from_json`.
#[test]
#[should_panic(expected = "unknown field")]
fn decision_vectors_harness_rejects_unknown_field() {
    let bad = r#"{
        "schema_version": 1,
        "module": "x",
        "lean_module": "QCore.X",
        "lean_audit": "AuditX.lean",
        "unexpected_key": true,
        "tables": []
    }"#;
    let _ = decision_vectors::VectorFile::from_json(bad);
}

/// Fail-closed self-test: `VectorHarness::finish` panics if any table is unexercised.
#[test]
#[should_panic(expected = "unexercised table")]
fn decision_vectors_harness_rejects_unexercised_table() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/const_scalar_cursor.vectors.json"
    ));
    let mut harness = vf.harness();
    let _ = harness.assert_table(
        "use_admitted",
        |row| eval_const_scalar_cursor_use(row.bool("is_formal"), row.str("cursor_use")),
        decision_vectors::VectorRow::expected_bool,
    );
    // Deliberately omit `cursor_admitted`: must fail closed.
    harness.finish();
}

/// Card **GROUPED-READ-INFERS-NONNULL-FORMAL**: `classify` peels enclosing
/// `ParenExpr` wrappers around a `DeclRefExpr` before reading its immediate
/// parent, so `(p)->n`, `((p))->n`, `&(p)`, `(p)++`, `(p) = f`, and
/// `return (p)` classify identically to their unparenthesised spellings.
#[test]
fn classify_peels_enclosing_paren_exprs() {
    use serde_json::json;

    let decl_ref = |name: &str| {
        json!({
            "kind": "DeclRefExpr",
            "referencedDecl": { "kind": "VarDecl", "name": name }
        })
    };
    let paren = |inner: Value| json!({ "kind": "ParenExpr", "inner": [inner] });
    let l2r = |inner: Value| {
        json!({
            "kind": "ImplicitCastExpr",
            "castKind": "LValueToRValue",
            "inner": [inner]
        })
    };
    let copies_into = |node: &Value| -> Option<String> {
        let node = strip_paren_expr(node);
        (kind(node) == "DeclRefExpr")
            .then(|| node["referencedDecl"]["name"].as_str().map(str::to_owned))
            .flatten()
    };

    let classify_ref = |tree: &Value, name: &str| -> (Use, Option<String>) {
        let mut visits = Vec::new();
        visit(tree, &mut Vec::new(), &mut visits);
        let at = visits
            .iter()
            .find(|v| {
                kind(v.node) == "DeclRefExpr"
                    && v.node["referencedDecl"]["name"].as_str() == Some(name)
            })
            .expect("DeclRefExpr present");
        classify(at, &copies_into)
    };

    // `(p)->n` and `((p))->n` classify as `Use::Dereference`.
    let single_paren_arrow = json!({
        "kind": "MemberExpr",
        "isArrow": true,
        "inner": [l2r(paren(decl_ref("p")))]
    });
    assert_eq!(
        classify_ref(&single_paren_arrow, "p"),
        (Use::Dereference, None)
    );
    let double_paren_arrow = json!({
        "kind": "MemberExpr",
        "isArrow": true,
        "inner": [l2r(paren(paren(decl_ref("p"))))]
    });
    assert_eq!(
        classify_ref(&double_paren_arrow, "p"),
        (Use::Dereference, None)
    );

    // Fail-closed negative controls: grouped address, write, and return still
    // classify to their withheld `Use` variants.
    let grouped_addr = json!({
        "kind": "UnaryOperator",
        "opcode": "&",
        "inner": [paren(decl_ref("p"))]
    });
    assert_eq!(classify_ref(&grouped_addr, "p"), (Use::Address, None));
    assert_eq!(decide(Subject::Copy, Use::Address), Decision::Withhold);

    let grouped_inc = json!({
        "kind": "UnaryOperator",
        "opcode": "++",
        "inner": [paren(decl_ref("p"))]
    });
    assert_eq!(classify_ref(&grouped_inc, "p"), (Use::Write, None));
    assert_eq!(decide(Subject::Copy, Use::Write), Decision::Withhold);

    let grouped_return = json!({
        "kind": "ReturnStmt",
        "inner": [l2r(paren(decl_ref("p")))]
    });
    assert_eq!(classify_ref(&grouped_return, "p"), (Use::Return, None));
    assert_eq!(decide(Subject::Copy, Use::Return), Decision::Withhold);

    // Grouped LHS rebind `(p) = f`: `p` is `Rebind`, `f` is `CopyToLocal("p")`.
    let grouped_assign = json!({
        "kind": "BinaryOperator",
        "opcode": "=",
        "inner": [paren(decl_ref("p")), l2r(decl_ref("f"))]
    });
    assert_eq!(classify_ref(&grouped_assign, "p"), (Use::Rebind, None));
    assert_eq!(
        classify_ref(&grouped_assign, "f"),
        (Use::CopyToLocal, Some("p".to_owned()))
    );
}

#[test]
fn scalar_formal_eligibility_and_transfer_guards_fail_closed() {
    // Only when all four static premises hold is a scalar formal admitted.
    assert!(admits_scalar_formal(true, true, true, true));
    assert!(!admits_scalar_formal(false, true, true, true));
    assert!(!admits_scalar_formal(true, false, true, true));
    assert!(!admits_scalar_formal(true, true, false, true));
    assert!(!admits_scalar_formal(true, true, true, false));

    // Dynamic guard refuses any bound source or bound destination.
    assert!(admits_scalar_formal_transfer(false, false, true));
    assert!(!admits_scalar_formal_transfer(true, false, true));
    assert!(!admits_scalar_formal_transfer(false, true, true));
    assert!(!admits_scalar_formal_transfer(true, true, true));
    assert!(!admits_scalar_formal_transfer(false, false, false));

    let copies = sample();
    assert!(copies.admits_scalar_formal_constant("bsid", "X_OK"));
    assert!(copies.admits_scalar_formal_constant("bsid", LITERAL));
    // Non-constant RHS and non-scalar-formal destinations stay refused.
    assert!(!copies.admits_scalar_formal_constant("bsid", "other"));
    assert!(!copies.admits_scalar_formal_constant("ctx", "X_OK"));
    assert!(!copies.admits_scalar_formal_constant("ctx", LITERAL));
    assert!(!copies.admits_scalar_formal_constant("err", "X_OK"));

    let no_literals = CustodyFreeCopies {
        literals: false,
        ..sample()
    };
    assert!(!no_literals.admits_scalar_formal_constant("bsid", LITERAL));
    assert!(no_literals.admits_scalar_formal_constant("bsid", "X_OK"));
}
