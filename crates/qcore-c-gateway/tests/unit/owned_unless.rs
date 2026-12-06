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

//! Unit pins for card R130-CFL-ARENA-EXT (rule 111): the owned-unless result
//! on each arm, the undecided join, a release on both arms, a hand-off to a
//! parent, the arena's end, and the absence of a summary. Synthetic trusted
//! test assumptions (`ou_*`), not facts about any library.

use std::collections::BTreeMap;

use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

use crate::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyInstruction,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};

const CONTRACTS: &str = "module contract;

extern fn ou_new_in(arena: ptr<mut, u8>, n: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned_unless(arena, nullable);
};

extern fn ou_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn ou_arena() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn ou_arena_free(arena: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(arena, nullable);
    ensures normal resource_return_none();
};

extern fn ou_insert(list: ptr<mut, u8>, value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_on_return(eq, 0, resource_consumed(value, nullable));
    ensures normal resource_on_return(ne, 0, resource_owned(value, nullable));
    ensures normal resource_return_none();
};

extern fn ou_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

const DECLARATIONS: &str = "\
void *ou_new_in(void *arena, int n); void ou_free(void *p);
void *ou_arena(void); void ou_arena_free(void *arena);
int ou_insert(void *list, void *value); void ou_use(void *p);
";

fn contracts() -> ResourceContracts {
    let sources = BTreeMap::from([("ou.qv".to_owned(), CONTRACTS.to_owned())]);
    load_resource_contract_sources(&sources).expect("the owned-unless fixture loads")
}

struct Outcome {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
    calls: Vec<String>,
}

impl Outcome {
    fn has(&self, fragment: &str) -> bool {
        self.diagnostics.iter().any(|d| d.contains(fragment))
    }
}

fn subject(source: &str) -> Option<Outcome> {
    if !crate::test_support::clang_available() {
        return None;
    }
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` not projected: {outcome:?}"));
    Some(Outcome {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
        calls: result
            .cfg
            .nodes
            .iter()
            .filter_map(|node| match &node.instruction {
                LegacyInstruction::ContractCall { function, .. } => Some(function.clone()),
                _ => None,
            })
            .collect(),
    })
}

const UNDECIDED: &str = "which an arena may keep";

#[test]
fn the_declaration_loads_beside_the_function_map() {
    let contracts = contracts();
    assert!(contracts.contract("ou_new_in").is_none());
    let declaration = contracts
        .owned_unless("ou_new_in")
        .expect("in its own table");
    assert_eq!(declaration.parameter, 0);
    assert!(declaration.nullable());
    assert!(contracts.has_guarded_interface("ou_new_in"));
}

#[test]
fn a_null_constant_arena_is_the_heap_arm_and_keeps_every_accusation() {
    let Some(released) = subject("void subject(void) { void *v = ou_new_in(0, 1); ou_free(v); }")
    else {
        return;
    };
    assert_eq!(
        released.status,
        AnalysisStatus::Safe,
        "{:?}",
        released.diagnostics
    );
    let dropped = subject("void subject(void) { void *v = ou_new_in(0, 1); }").unwrap();
    assert_eq!(
        dropped.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        dropped.diagnostics
    );
    assert!(dropped.has("Leak"), "{:?}", dropped.diagnostics);
    let twice =
        subject("void subject(void) { void *v = ou_new_in(0, 1); ou_free(v); ou_free(v); }")
            .unwrap();
    assert_eq!(
        twice.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        twice.diagnostics
    );
}

#[test]
fn a_name_bound_to_null_is_the_heap_arm() {
    let Some(dropped) =
        subject("void subject(void) { void *arena = 0; void *v = ou_new_in(arena, 1); }")
    else {
        return;
    };
    assert_eq!(
        dropped.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        dropped.diagnostics
    );
    assert!(dropped.has("Leak"), "{:?}", dropped.diagnostics);
}

#[test]
fn an_undecided_arena_keeps_both_arms() {
    let Some(released) =
        subject("void subject(void *arena) { void *v = ou_new_in(arena, 1); ou_free(v); }")
    else {
        return;
    };
    assert_eq!(
        released.status,
        AnalysisStatus::Safe,
        "{:?}",
        released.diagnostics
    );
    assert!(released.calls.iter().any(|call| call == "ou_new_in"));
    // Live at the exit: a leak on the heap arm, nothing on the arena arm.
    let dropped = subject("void subject(void *arena) { void *v = ou_new_in(arena, 1); }").unwrap();
    assert_eq!(
        dropped.status,
        AnalysisStatus::Unknown,
        "{:?}",
        dropped.diagnostics
    );
    assert!(dropped.has(UNDECIDED), "{:?}", dropped.diagnostics);
    assert!(!dropped.has("Leak"), "{:?}", dropped.diagnostics);
    // A second release is not accused on an undecided arm.
    let twice = subject(
        "void subject(void *arena) { void *v = ou_new_in(arena, 1); ou_free(v); ou_free(v); }",
    )
    .unwrap();
    assert_eq!(
        twice.status,
        AnalysisStatus::Unknown,
        "{:?}",
        twice.diagnostics
    );
    assert!(twice.has(UNDECIDED), "{:?}", twice.diagnostics);
}

#[test]
fn the_undecided_join_is_never_safe_on_an_unproven_arm() {
    // Released on one path, dropped on the other.
    let Some(joined) = subject(
        "void subject(void *arena, int c) { void *v = ou_new_in(arena, 1); \
         if (c) { ou_free(v); } }",
    ) else {
        return;
    };
    assert_ne!(
        joined.status,
        AnalysisStatus::Safe,
        "{:?}",
        joined.diagnostics
    );
    assert_ne!(
        joined.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        joined.diagnostics
    );
}

#[test]
fn a_tracked_arena_is_the_arena_arm() {
    // The block dies with the arena: nothing is owed for it.
    let Some(kept) = subject(
        "void subject(void) { void *a = ou_arena(); void *v = ou_new_in(a, 1); ou_use(v); \
         ou_arena_free(a); }",
    ) else {
        return;
    };
    assert_eq!(kept.status, AnalysisStatus::Safe, "{:?}", kept.diagnostics);
    // A release of the block returns it to the arena and is never accused.
    let released = subject(
        "void subject(void) { void *a = ou_arena(); void *v = ou_new_in(a, 1); ou_free(v); \
         ou_arena_free(a); }",
    )
    .unwrap();
    assert_eq!(
        released.status,
        AnalysisStatus::Safe,
        "{:?}",
        released.diagnostics
    );
    // The arena's end invalidates the block: a later use is never Safe (the
    // result is tested non-null first, so the use reads one settled identity).
    let used = subject(
        "void subject(void) { void *a = ou_arena(); void *v = ou_new_in(a, 1); \
         if (!v) { ou_arena_free(a); return; } ou_arena_free(a); ou_use(v); }",
    )
    .unwrap();
    assert_ne!(used.status, AnalysisStatus::Safe, "{:?}", used.diagnostics);
    assert_ne!(
        used.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        used.diagnostics
    );
    let freed = subject(
        "void subject(void) { void *a = ou_arena(); void *v = ou_new_in(a, 1); \
         ou_arena_free(a); ou_free(v); }",
    )
    .unwrap();
    assert_ne!(
        freed.status,
        AnalysisStatus::Safe,
        "{:?}",
        freed.diagnostics
    );
    assert_ne!(
        freed.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        freed.diagnostics
    );
}

#[test]
fn an_identity_leaving_custody_beside_an_untracked_arena_refuses() {
    let Some(refused) = subject(
        "void subject(void *arena) { void *v = ou_new_in(arena, 1); void *o = ou_arena(); \
         ou_arena_free(o); ou_free(v); }",
    ) else {
        return;
    };
    assert_eq!(
        refused.status,
        AnalysisStatus::Unknown,
        "{:?}",
        refused.diagnostics
    );
    assert!(
        refused.has("may be the arena of `ou_new_in`"),
        "{:?}",
        refused.diagnostics
    );
}

#[test]
fn a_store_into_a_parent_is_sound_on_both_arms() {
    let Some(stored) = subject(
        "void subject(void *arena, void *list) { void *v = ou_new_in(arena, 1); \
         if (ou_insert(list, v) != 0) { ou_free(v); } }",
    ) else {
        return;
    };
    assert_eq!(
        stored.status,
        AnalysisStatus::Safe,
        "{:?}",
        stored.diagnostics
    );
}

#[test]
fn a_returned_result_is_no_summary() {
    let Some(returned) = subject("void *subject(void *arena) { return ou_new_in(arena, 1); }")
    else {
        return;
    };
    assert_ne!(
        returned.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        returned.diagnostics
    );
    assert!(returned.calls.iter().any(|call| call == "ou_new_in"));
}

#[test]
fn a_call_outside_the_direct_reading_stays_undeclared() {
    // Inside a larger expression the call keeps the classifier's refusal.
    let Some(nested) = subject("void subject(void *arena) { ou_use(ou_new_in(arena, 1)); }") else {
        return;
    };
    assert_eq!(
        nested.status,
        AnalysisStatus::Unknown,
        "{:?}",
        nested.diagnostics
    );
}

#[test]
fn a_malformed_owned_unless_declaration_rejects_the_module() {
    let module = |parameters: &str, result: &str, clauses: &str| {
        format!(
            "module contract;\n\nextern fn ou_bad({parameters}) -> {result}\ncontract {{\n    \
             requires resource_contract_v1;\n{clauses}}};\n"
        )
    };
    let load = |text: String| {
        load_resource_contract_sources(&BTreeMap::from([("bad.qv".to_owned(), text)]))
    };
    let borrowed = "    ensures normal resource_borrowed(arena);\n";
    let unless = "    ensures normal resource_return_owned_unless(arena, nullable);\n";
    let cases = [
        // A scalar selecting parameter.
        module("arena: i32", "ptr<mut, u8>", &format!("{borrowed}{unless}")),
        // A const result.
        module(
            "arena: ptr<mut, u8>",
            "ptr<const, u8>",
            &format!("{borrowed}{unless}"),
        ),
        // A custody-bearing parameter beside it.
        module(
            "arena: ptr<mut, u8>, p: ptr<mut, u8>",
            "ptr<mut, u8>",
            &format!("{borrowed}    ensures normal resource_released(p, nullable);\n{unless}"),
        ),
        // A custody-bearing selecting parameter.
        module(
            "arena: ptr<mut, u8>",
            "ptr<mut, u8>",
            &format!("    ensures normal resource_owned(arena, nullable);\n{unless}"),
        ),
        // A second result mode.
        module(
            "arena: ptr<mut, u8>",
            "ptr<mut, u8>",
            &format!("{borrowed}    ensures normal resource_return_owned(nullable);\n{unless}"),
        ),
        // A non-heap result kind.
        module(
            "arena: ptr<mut, u8>",
            "ptr<mut, u8>",
            &format!("{borrowed}    ensures normal resource_return_kind(stream);\n{unless}"),
        ),
        // An unknown parameter, a malformed nullability.
        module(
            "arena: ptr<mut, u8>",
            "ptr<mut, u8>",
            &format!(
                "{borrowed}    ensures normal resource_return_owned_unless(other, nullable);\n"
            ),
        ),
        module(
            "arena: ptr<mut, u8>",
            "ptr<mut, u8>",
            &format!("{borrowed}    ensures normal resource_return_owned_unless(arena, maybe);\n"),
        ),
        // Beside a variadic tail.
        module(
            "arena: ptr<mut, u8>",
            "ptr<mut, u8>",
            &format!("{borrowed}    ensures normal resource_variadic_data_tail();\n{unless}"),
        ),
    ];
    for text in cases {
        assert!(load(text.clone()).is_err(), "admitted:\n{text}");
    }
    // The well-formed declaration, with a literal premise, loads.
    let premise = module(
        "arena: ptr<const, u8>, flag: i32",
        "ptr<mut, u8>",
        "    requires resource_literal_argument(flag, 0);\n    \
         ensures normal resource_borrowed(arena);\n    \
         ensures normal resource_borrowed(flag);\n    \
         ensures normal resource_return_owned_unless(arena, nonnull);\n",
    );
    let loaded = load(premise).expect("a well-formed declaration loads");
    assert!(loaded.contract("ou_bad").is_none());
    assert!(!loaded.owned_unless("ou_bad").expect("loaded").nullable());
}

/// A literal-argument premise the call site does not meet leaves the callee
/// undeclared.
#[test]
fn an_unmet_literal_premise_stays_undeclared() {
    let text = "module contract;\n\nextern fn ou_copy_in(arena: ptr<mut, u8>, referenced: i32) \
                -> ptr<mut, u8>\ncontract {\n    requires resource_contract_v1;\n    \
                requires resource_literal_argument(referenced, 0);\n    \
                ensures normal resource_borrowed(arena);\n    \
                ensures normal resource_borrowed(referenced);\n    \
                ensures normal resource_return_owned_unless(arena, nullable);\n};\n";
    let mut sources = BTreeMap::from([("ou.qv".to_owned(), CONTRACTS.to_owned())]);
    sources.insert("copy.qv".to_owned(), text.to_owned());
    let contracts = load_resource_contract_sources(&sources).expect("loads");
    if !crate::test_support::clang_available() {
        return;
    }
    let run = |body: &str| {
        let source = format!(
            "{DECLARATIONS}void *ou_copy_in(void *arena, int referenced);\n\
             void subject(void *arena) {{ {body} }}\n"
        );
        let outcome = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "subject",
            &contracts,
        )
        .expect("fixture");
        match &outcome {
            UnrestrictedLegacyResult::Safe(_) => AnalysisStatus::Safe,
            UnrestrictedLegacyResult::Unsafe(_) => AnalysisStatus::Unsafe,
            UnrestrictedLegacyResult::Unknown { .. } => AnalysisStatus::Unknown,
        }
    };
    assert_eq!(
        run("void *v = ou_copy_in(arena, 0); ou_free(v);"),
        AnalysisStatus::Safe
    );
    assert_eq!(
        run("void *v = ou_copy_in(arena, 1); ou_free(v);"),
        AnalysisStatus::Unknown
    );
}
