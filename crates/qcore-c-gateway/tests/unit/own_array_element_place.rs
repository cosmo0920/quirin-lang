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

//! Card K7-OWN-ARRAY-ELEMENT-PLACES: unit tests for the decision table, its
//! Lean parity vectors, storage classification, and escaping/address-taken
//! detection.

use super::*;

fn storage(code: &str) -> ArrayStorage {
    match code {
        "automatic" => ArrayStorage::Automatic,
        "block-static" => ArrayStorage::BlockStatic,
        "parameter" => ArrayStorage::Parameter,
        "other-specified" => ArrayStorage::OtherSpecified,
        "outside" => ArrayStorage::Outside,
        other => panic!("unknown storage {other}"),
    }
}

fn access(code: &str) -> ElementAccess {
    match code {
        "scalar-read" => ElementAccess::ScalarRead,
        "scalar-store" => ElementAccess::ScalarStore,
        "other" => ElementAccess::Other,
        other => panic!("unknown access {other}"),
    }
}

#[test]
fn the_decision_vectors_hold() {
    for &(no_hop_dot, root, use_, no_union, no_qual, not_addr, expected) in DECISION_VECTORS {
        assert_eq!(
            decide(
                no_hop_dot,
                storage(root),
                access(use_),
                no_union,
                no_qual,
                not_addr
            )
            .code(),
            expected,
            "{no_hop_dot} {root} {use_} {no_union} {no_qual} {not_addr}"
        );
    }
}

#[test]
fn exhaustive_decision_matches_conjunctive_specification() {
    for no_hop_dot in [false, true] {
        for root in [
            "automatic",
            "block-static",
            "parameter",
            "other-specified",
            "outside",
        ] {
            for use_ in ["scalar-read", "scalar-store", "other"] {
                for no_union in [false, true] {
                    for no_qual in [false, true] {
                        for not_addr in [false, true] {
                            let admitted = decide(
                                no_hop_dot,
                                storage(root),
                                access(use_),
                                no_union,
                                no_qual,
                                not_addr,
                            ) == Decision::Admit;
                            let expected = no_hop_dot
                                && matches!(root, "automatic" | "block-static")
                                && use_ == "scalar-read"
                                && no_union
                                && no_qual
                                && not_addr;
                            assert_eq!(
                                admitted, expected,
                                "{no_hop_dot} {root} {use_} {no_union} {no_qual} {not_addr}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// `camelCase` Lean constructor to the Rust kebab-case code.
fn kebab(name: &str) -> String {
    let mut code = String::new();
    for character in name.trim().trim_start_matches('.').chars() {
        if character.is_ascii_uppercase() {
            code.push('-');
            code.push(character.to_ascii_lowercase());
        } else {
            code.push(character);
        }
    }
    code
}

#[test]
fn the_lean_decision_vectors_are_the_rust_table() {
    let lean =
        include_str!("../../../../proof/QCore/OwnArrayElementPlace.lean").replace("\r\n", "\n");
    let block = lean
        .split("def decisionVectors ")
        .nth(1)
        .expect("decisionVectors in the Lean model");
    let block = &block[block.find(":=").expect("definition") + 2..];
    let block = &block[..block.find(" ]\n").expect("end of list")];
    let rows = block
        .lines()
        .map(|line| line.trim().trim_start_matches(['[', ',']).trim().to_owned())
        .filter(|line| line.starts_with('('))
        .map(|row| {
            let fields = row
                .trim_start_matches('(')
                .trim_end_matches(')')
                .split(',')
                .map(str::trim)
                .collect::<Vec<_>>();
            assert_eq!(fields.len(), 7, "{row}");
            (
                fields[0] == "true",
                kebab(fields[1]),
                kebab(fields[2]),
                fields[3] == "true",
                fields[4] == "true",
                fields[5] == "true",
                kebab(fields[6]),
            )
        })
        .collect::<Vec<_>>();
    let rust = DECISION_VECTORS
        .iter()
        .map(|&(m, s, a, u, q, n, d)| (m, s.to_owned(), a.to_owned(), u, q, n, d.to_owned()))
        .collect::<Vec<_>>();
    assert_eq!(rows, rust);
}

#[test]
fn array_storage_distinguishes_block_static_from_other_specified() {
    let function = serde_json::json!({
        "kind": "FunctionDecl",
        "inner": [
            {"kind": "ParmVarDecl", "id": "0x1", "name": "a"},
            {"kind": "CompoundStmt", "inner": [
                {"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "id": "0x2", "name": "auto_arr"},
                    {"kind": "VarDecl", "id": "0x3", "name": "static_arr", "storageClass": "static"},
                    {"kind": "VarDecl", "id": "0x4", "name": "extern_arr", "storageClass": "extern"},
                    {"kind": "VarDecl", "id": "0x5", "name": "reg_arr", "storageClass": "register"},
                    {"kind": "VarDecl", "id": "0x6", "name": "tls_arr", "storageClass": "static", "tls": "static"}
                ]}
            ]}
        ]
    });
    assert_eq!(array_storage(&function, "0x1"), ArrayStorage::Parameter);
    assert_eq!(array_storage(&function, "0x2"), ArrayStorage::Automatic);
    assert_eq!(array_storage(&function, "0x3"), ArrayStorage::BlockStatic);
    assert_eq!(
        array_storage(&function, "0x4"),
        ArrayStorage::OtherSpecified
    );
    assert_eq!(
        array_storage(&function, "0x5"),
        ArrayStorage::OtherSpecified
    );
    assert_eq!(
        array_storage(&function, "0x6"),
        ArrayStorage::OtherSpecified
    );
    assert_eq!(array_storage(&function, "0x9"), ArrayStorage::Outside);
}

#[test]
fn address_taken_detection_whitelists_only_direct_subscript_and_sizeof() {
    let subscript_and_sizeof = serde_json::json!({
        "kind": "FunctionDecl",
        "inner": [
            {"kind": "UnaryExprOrTypeTraitExpr", "name": "sizeof", "inner": [
                {"kind": "DeclRefExpr", "referencedDecl": {"id": "0x10"}}
            ]},
            {"kind": "MemberExpr", "name": "in", "inner": [
                {"kind": "ArraySubscriptExpr", "inner": [
                    {"kind": "ImplicitCastExpr", "castKind": "ArrayToPointerDecay", "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"id": "0x10"}}
                    ]},
                    {"kind": "DeclRefExpr", "referencedDecl": {"id": "0x20"}}
                ]}
            ]}
        ]
    });
    assert!(!array_is_address_taken(&subscript_and_sizeof, "0x10"));

    let addr_of_element = serde_json::json!({
        "kind": "FunctionDecl",
        "inner": [
            {"kind": "UnaryOperator", "opcode": "&", "inner": [
                {"kind": "ArraySubscriptExpr", "inner": [
                    {"kind": "ImplicitCastExpr", "castKind": "ArrayToPointerDecay", "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"id": "0x10"}}
                    ]},
                    {"kind": "IntegerLiteral", "value": "0"}
                ]}
            ]}
        ]
    });
    assert!(array_is_address_taken(&addr_of_element, "0x10"));

    let call_decay = serde_json::json!({
        "kind": "FunctionDecl",
        "inner": [
            {"kind": "CallExpr", "inner": [
                {"kind": "ImplicitCastExpr", "castKind": "ArrayToPointerDecay", "inner": [
                    {"kind": "DeclRefExpr", "referencedDecl": {"id": "0x10"}}
                ]}
            ]}
        ]
    });
    assert!(array_is_address_taken(&call_decay, "0x10"));

    let index_escapes = serde_json::json!({
        "kind": "FunctionDecl",
        "inner": [
            {"kind": "ArraySubscriptExpr", "inner": [
                {"kind": "ImplicitCastExpr", "castKind": "ArrayToPointerDecay", "inner": [
                    {"kind": "DeclRefExpr", "referencedDecl": {"id": "0x10"}}
                ]},
                {"kind": "CallExpr", "inner": [
                    {"kind": "ImplicitCastExpr", "castKind": "ArrayToPointerDecay", "inner": [
                        {"kind": "DeclRefExpr", "referencedDecl": {"id": "0x10"}}
                    ]}
                ]}
            ]}
        ]
    });
    assert!(array_is_address_taken(&index_escapes, "0x10"));
}

#[test]
fn real_clang_end_to_end_own_array_element_places() {
    use std::collections::BTreeMap;

    use crate::legacy_c::{
        AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
        UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
    };

    if crate::clang_command().is_err() {
        return;
    }

    let contracts =
        qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([
            (
                "descriptor_generic.qv".to_owned(),
                include_str!("../fixtures/contracts/descriptor_generic.qv").to_owned(),
            ),
            (
                "derived_result_generic.qv".to_owned(),
                include_str!("../fixtures/contracts/derived_result_generic.qv").to_owned(),
            ),
        ]))
        .expect("the fixtures load");

    let decls = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__SIZE_TYPE__ d_len(const char *s); \
int unknown_call(void); \
void take_ptr(const void *p);";

    let run = |body: &str| -> (&'static str, Vec<String>) {
        let source = format!("{decls} {body}");
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "w",
            &contracts,
        )
        .unwrap_or_else(|err| panic!("fixture rejected by Clang: {err:?}\n{source}"));
        let status = match &result {
            UnrestrictedLegacyResult::Safe(cert) => {
                check_legacy_safety_certificate(cert).expect("certificate rechecks");
                "Safe"
            }
            UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
            UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
        };
        let summary: &LegacyProgramSummary = match &result {
            UnrestrictedLegacyResult::Safe(c) => &c.summary,
            UnrestrictedLegacyResult::Unsafe(s) => s,
            UnrestrictedLegacyResult::Unknown {
                partial: Some(s), ..
            } => s,
            other => panic!("no projection: {other:?}"),
        };
        let func = summary.functions.get("w").expect("w analysed");
        if status == "Safe" {
            assert_eq!(func.status, AnalysisStatus::Safe);
        }
        let mut keys = func
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::UnknownAlias { variable } => {
                    format!("unknown_alias:{variable}")
                }
                LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
                LegacyDiagnosticKind::Unsupported { description } => {
                    format!("unsupported:{description}")
                }
                other => format!("{other:?}")
                    .split([' ', '{'])
                    .next()
                    .unwrap_or("")
                    .to_owned(),
            })
            .collect::<Vec<_>>();
        keys.sort();
        keys.dedup();
        (status, keys)
    };

    // Safe cases: block-scope static and automatic record arrays.
    for safe_case in [
        "int w(int i) { \
             static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             if (exp[i].in == 1) return exp[i].out; \
             return 0; \
         }",
        "int w(int x) { \
             static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             __SIZE_TYPE__ i; \
             for (i = 0; i < sizeof(exp) / sizeof(exp[0]); i++) { \
                 if (exp[i].in == x) return exp[i].out; \
             } \
             return 0; \
         }",
        "int w(int i) { \
             struct inner { int a; int b; }; \
             static const struct { struct inner pair; int out; } exp[] = { {{1, 2}, 3}, {{4, 5}, 6} }; \
             int v = exp[i].pair.a + exp[i].out; \
             return v; \
         }",
        "int w(int i) { \
             static const struct { const char *label; int in; int out; } exp[] = { {\"a\", 1, 2}, {\"b\", 3, 4} }; \
             if (exp[i].in == 3) return exp[i].out; \
             return 0; \
         }",
        "int w(int i) { \
             const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             int x = exp[i].in; \
             if (x == 1) return exp[i].out; \
             return 0; \
         }",
        "int w(int i) { \
             static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             void *p = k_alloc(16); \
             if (!p) return 0; \
             if (exp[i].in == 1) { k_free(p); return exp[i].out; } \
             k_free(p); \
             return 0; \
         }",
    ] {
        assert_eq!(run(safe_case), ("Safe", Vec::new()), "{safe_case}");
    }

    // Unsafe cases preserved: leak and use-after-release in subscript index.
    let (status, keys) = run("int w(int i) { \
             static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             void *p = k_alloc(16); \
             if (!p) return 0; \
             if (exp[i].in == 1) return exp[i].out; \
             k_free(p); \
             return 0; \
         }");
    assert_eq!(status, "Unsafe");
    assert!(keys.iter().any(|k| k == "leak"), "{keys:?}");

    let (status, keys) = run("int w(void) { \
             static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             int *p = (int *)k_alloc(sizeof(int)); \
             if (!p) return 0; \
             k_free(p); \
             return exp[*p].in; \
         }");
    assert_eq!(status, "Unsafe");
    assert!(keys.iter().any(|k| k == "UseAfterRelease"), "{keys:?}");

    // Fail-closed refusals (must remain Unknown).
    for (label, case) in [
        (
            "static pointer field read",
            "int w(int i) { \
                 static const struct { const char *name; int in; } exp[] = { {\"a\", 1} }; \
                 const char *s = exp[i].name; \
                 return s != 0; \
             }",
        ),
        (
            "automatic pointer field read",
            "int w(int i) { \
                 const struct { const char *name; int in; } exp[] = { {\"a\", 1} }; \
                 const char *s = exp[i].name; \
                 return s != 0; \
             }",
        ),
        (
            "static record array write",
            "int w(int i) { \
                 static struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
                 exp[i].in = 9; \
                 return 0; \
             }",
        ),
        (
            "volatile field",
            "int w(int i) { \
                 static struct { volatile int in; int out; } exp[] = { {1, 2} }; \
                 return exp[i].in; \
             }",
        ),
        (
            "volatile array",
            "int w(int i) { \
                 static volatile struct { int in; int out; } exp[] = { {1, 2} }; \
                 return exp[i].in; \
             }",
        ),
        (
            "atomic field",
            "int w(int i) { \
                 static struct { _Atomic int in; int out; } exp[] = { {1, 2} }; \
                 return exp[i].in; \
             }",
        ),
        (
            "static union array",
            "int w(int i) { \
                 static const union { int in; int *p; } exp[] = { {1} }; \
                 return exp[i].in; \
             }",
        ),
        (
            "automatic union array",
            "int w(int i) { \
                 const union { int in; int *p; } exp[] = { {1} }; \
                 return exp[i].in; \
             }",
        ),
        (
            "struct with union member",
            "int w(int i) { \
                 static const struct { union { int in; int *p; } u; } exp[] = { {{1}} }; \
                 return exp[i].u.in; \
             }",
        ),
        (
            "static address taken &exp[0]",
            "int w(int i) { \
                 static const struct { int in; int out; } exp[] = { {1, 2} }; \
                 const void *p = &exp[0]; \
                 if (p) return exp[i].in; \
                 return 0; \
             }",
        ),
        (
            "automatic address taken &exp[0]",
            "int w(int i) { \
                 const struct { int in; int out; } exp[] = { {1, 2} }; \
                 const void *p = &exp[0]; \
                 if (p) return exp[i].in; \
                 return 0; \
             }",
        ),
        (
            "static call decay take_ptr(exp)",
            "int w(int i) { \
                 static const struct { int in; int out; } exp[] = { {1, 2} }; \
                 take_ptr(exp); \
                 return exp[i].in; \
             }",
        ),
        (
            "automatic contracted call decay",
            "int w(int i) { \
                 const struct { int in; int out; } exp[] = { {1, 2} }; \
                 __SIZE_TYPE__ n = d_len((const char *)exp); \
                 if (n > 0) return exp[i].in; \
                 return 0; \
             }",
        ),
        (
            "call in subscript index",
            "int w(void) { \
                 static const struct { int in; int out; } exp[] = { {1, 2} }; \
                 return exp[unknown_call()].in; \
             }",
        ),
        (
            "thread-local record array",
            "int w(int i) { \
                 static _Thread_local struct { int in; int out; } exp[2]; \
                 return exp[i].in; \
             }",
        ),
    ] {
        let (status, keys) = run(case);
        assert_eq!(
            status, "Unknown",
            "{label}: expected Unknown, got {status} ({keys:?})\n{case}"
        );
    }
}
