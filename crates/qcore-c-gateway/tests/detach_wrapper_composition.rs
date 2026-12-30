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

//! Card DETACH-RESULT-WRAPPER-COMPOSITION (gateway rule 33): checked
//! removed-selection frames over the retained production cJSON wrappers, the
//! decimal-constant caller transport and independent source replay.

use qcore_c_gateway::legacy_c::{AnalysisStatus, LegacyProgramSummary, ResourceContracts};

const FRAME: &str = include_str!("fixtures/detach-wrapper-composition/cjson_wrapper_frame.h");

#[path = "support/retained_frame.rs"]
mod retained_frame;

/// The retained frame as the target's preprocessor prints it.
fn frame() -> String {
    retained_frame::for_target(FRAME)
}
const PRODUCTION_MODULE: &str =
    include_str!("../../../providers/qcore-provider-librdkafka/contracts/librdkafka/cjson.qv");
const HELPERS: &str = r#"module contract;
extern fn dt_alloc() -> ptr<mut, u8> contract {
 requires resource_contract_v1; ensures normal resource_return_owned(nonnull);
};
extern fn dt_free(p: ptr<mut, u8>) -> unit contract {
 requires resource_contract_v1; ensures normal resource_released(p, nullable); ensures normal resource_return_none();
};
extern fn free(p: ptr<mut, u8>) -> unit contract {
 requires resource_contract_v1; ensures normal resource_released(p, nullable); ensures normal resource_return_none();
};
extern fn dt_store(parent: ptr<mut, u8>, item: ptr<mut, u8>) -> unit contract {
 requires resource_contract_v1; ensures normal resource_owned(parent, nonnull);
 ensures normal resource_stored(item, parent, nonnull); ensures normal resource_return_none();
};
extern fn dt_touch(parent: ptr<mut, u8>) -> unit contract {
 requires resource_contract_v1; ensures normal resource_borrowed(parent); ensures normal resource_return_none();
};
extern fn strcmp(s1: ptr<const, u8>, s2: ptr<const, u8>) -> i32 contract {
 requires resource_contract_v1; ensures normal resource_borrowed(s1);
 ensures normal resource_borrowed(s2); ensures normal resource_return_none();
};
extern fn tolower(c: i32) -> i32 contract {
 requires resource_contract_v1; ensures normal resource_borrowed(c);
 ensures normal resource_return_none();
};
"#;
const DECLARATIONS: &str = "struct cJSON *dt_alloc(void); void dt_free(struct cJSON*); void free(void*); void dt_store(struct cJSON*,struct cJSON*); void dt_touch(struct cJSON*);";
const REPRESENTATION: &str = "#parent in #live && (quant all #c in #owned(#parent): #c in #children(#parent)) && (quant all #c in #children(#parent): #c in #owned(#parent) && #c in #live) && (quant all #c in #child(#parent): #c in #first(#parent)) && (quant all #c in #first(#parent): #c in #child(#parent)) && (quant all #b in #children(#parent): quant all #a in #pred(#parent, #b): #b in #next(#a)) && (quant all #c in #children(#parent): #c in #next_reach(#c) -> #false) && ((quant all #c in #child(#parent): #false) -> quant all #c in #children(#parent): #false) && ((quant all #c in #children(#parent): #false) -> quant all #c in #child(#parent): #false) && (quant all #b in #children(#parent): quant all #a in #pred(#parent, #b): #a in #prev(#b)) && (quant all #f in #first(#parent): quant all #l in #last(#parent): #l in #prev(#f)) && #nodup(#parent) && (quant all #c in #children(#parent): quant all #y in #next(#c) | #prev(#c): #y in #children(#parent) && #y in #live) && (quant all #l in #last(#parent): quant all #y in #next(#l): #false) && (#parent in #children(#parent) -> #false) && #concurrent |-> #keeps_links(#parent)";
const ARRAY_WRAPPERS: [&str; 2] = ["cJSON_DetachItemFromArray", "cJSON_DeleteItemFromArray"];
const OBJECT_WRAPPERS: [&str; 4] = [
    "cJSON_DetachItemFromObject",
    "cJSON_DetachItemFromObjectCaseSensitive",
    "cJSON_DeleteItemFromObject",
    "cJSON_DeleteItemFromObjectCaseSensitive",
];
const UNCHANGED: [&str; 1] = ["cJSON_DetachItemViaPointer"];

fn environment_from(module: &str) -> ResourceContracts {
    qcore_contract::contract_loader::load_resource_contract_sources(
        &std::collections::BTreeMap::from([
            ("cjson.qv".to_owned(), module.to_owned()),
            ("helpers.qv".to_owned(), HELPERS.to_owned()),
        ]),
    )
    .unwrap()
}

fn environment() -> ResourceContracts {
    environment_from(PRODUCTION_MODULE)
}

fn unit(source: &str, entry: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    qcore_c_gateway::legacy_c::analyze_legacy_c_translation_unit(source, entry, contracts).unwrap()
}

fn status(program: &LegacyProgramSummary, function: &str) -> AnalysisStatus {
    program.functions[function].status
}

#[test]
fn retained_frames_promote_exactly_the_two_array_wrappers() {
    let mut sources = vec![("retained frame".to_owned(), frame())];
    if let Some(path) = std::env::var_os("QCORE_SELECTION_PRODUCTION_INPUT") {
        let source = std::fs::read_to_string(&path).expect("explicit production source");
        sources.push((format!("explicit production source {path:?}"), source));
    }
    for (label, source) in sources {
        let program = unit(&source, "cJSON_DetachItemFromArray", &environment());
        for wrapper in ARRAY_WRAPPERS.into_iter().chain(OBJECT_WRAPPERS) {
            let row = &program.functions[wrapper];
            assert_eq!(
                row.status,
                AnalysisStatus::Safe,
                "{label} {wrapper}: {row:?}"
            );
            assert!(row.diagnostics.is_empty(), "{label} {wrapper}");
        }
        for function in UNCHANGED {
            let row = &program.functions[function];
            assert_eq!(row.status, AnalysisStatus::Unknown, "{label} {function}");
            assert!(!row.diagnostics.is_empty(), "{label} {function}");
        }
        // The rows run the frame's own constituent calls: the declared detach
        // (with its named representation premise) and the checked lookup.
        let cfg = &program.functions["cJSON_DeleteItemFromArray"].cfg;
        let callees = qcore_c_gateway::contract_dependencies::cfg_callees(cfg);
        for callee in [
            "get_array_item",
            "cJSON_DetachItemViaPointer",
            "cJSON_Delete",
        ] {
            assert!(callees.contains(callee), "{label}: {callees:?}");
        }
        let obj_cfg = &program.functions["cJSON_DeleteItemFromObject"].cfg;
        let obj_callees = qcore_c_gateway::contract_dependencies::cfg_callees(obj_cfg);
        for callee in [
            "cJSON_GetObjectItem",
            "cJSON_DetachItemViaPointer",
            "cJSON_Delete",
        ] {
            assert!(obj_callees.contains(callee), "{label}: {obj_callees:?}");
        }
        let obj_cs_cfg = &program.functions["cJSON_DeleteItemFromObjectCaseSensitive"].cfg;
        let obj_cs_callees = qcore_c_gateway::contract_dependencies::cfg_callees(obj_cs_cfg);
        for callee in [
            "cJSON_GetObjectItemCaseSensitive",
            "cJSON_DetachItemViaPointer",
            "cJSON_Delete",
        ] {
            assert!(
                obj_cs_callees.contains(callee),
                "{label}: {obj_cs_callees:?}"
            );
        }
    }
}

#[test]
fn frame_mutations_and_contract_changes_keep_the_old_refusals() {
    let mutations = [
        ("if (which < 0)", "if (which < 1)"),
        ("if (which < 0)", "if (which <= 0)"),
        ("(size_t)which));", "(size_t)which + 1));"),
        (
            "cJSON * cJSON_DetachItemFromArray(cJSON *array, int which)",
            "cJSON * cJSON_DetachItemFromArray(cJSON *array, long which)",
        ),
        (
            "cJSON * cJSON_DetachItemFromArray(cJSON *array, int which)",
            "cJSON * cJSON_DetachItemFromArray(const cJSON *array, int which)",
        ),
        (
            "return cJSON_DetachItemViaPointer(array, get_array_item(array, (size_t)which));",
            "return cJSON_DetachItemViaPointer(array, cJSON_GetArrayItem(array, which));",
        ),
        (
            "cJSON * cJSON_DetachItemFromArray(cJSON *array, int which)",
            "inline cJSON * cJSON_DetachItemFromArray(cJSON *array, int which)",
        ),
        ("index--;", "index++;"),
        ("item->next = ((void*)0);\n    return item;", "return item;"),
        (
            retained_frame::size_t_typedef(),
            retained_frame::signed_size_t_typedef(),
        ),
    ];
    let frame = frame();
    for (from, to) in mutations {
        let changed = frame.replace(from, to);
        assert_ne!(
            changed, frame,
            "control must edit the retained source: {from}"
        );
        let program = unit(&changed, "cJSON_DetachItemFromArray", &environment());
        for wrapper in ARRAY_WRAPPERS {
            assert_ne!(
                status(&program, wrapper),
                AnalysisStatus::Safe,
                "{from} -> {to}: {wrapper}"
            );
        }
    }
    let release_mutations = [
        (
            "cJSON_Delete(cJSON_DetachItemFromArray(array, which));",
            "cJSON_Delete(cJSON_DetachItemFromArray(array, 0));",
        ),
        (
            "cJSON_Delete(cJSON_DetachItemFromArray(array, which));",
            "cJSON_Delete(cJSON_DetachItemFromArray(array, which)); cJSON_Delete(cJSON_DetachItemFromArray(array, which));",
        ),
    ];
    for (from, to) in release_mutations {
        let changed = frame.replace(from, to);
        assert_ne!(changed, frame);
        let program = unit(&changed, "cJSON_DeleteItemFromArray", &environment());
        assert_ne!(
            status(&program, "cJSON_DeleteItemFromArray"),
            AnalysisStatus::Safe,
            "{to}"
        );
        assert_eq!(
            status(&program, "cJSON_DetachItemFromArray"),
            AnalysisStatus::Safe
        );
    }
    // Minimal declared environments: the positive one promotes both rows;
    // each single change to the detach premise or the release mode refuses.
    let module = |premise: &str, release: &str| {
        format!(
            r#"module contract;
extern fn cJSON_Delete(item: ptr<mut, u8>) -> unit contract {{
 requires resource_contract_v1; ensures normal resource_released(item, {release}); ensures normal resource_return_none();
}};
extern fn cJSON_DetachItemViaPointer(parent: ptr<mut, u8>, item: ptr<mut, u8>) -> ptr<mut, u8> contract {{
 requires resource_contract_v1;
 requires resource_premise({premise}, {REPRESENTATION});
 ensures normal resource_owned(parent, nonnull); ensures normal resource_removed(item, parent, nullable);
 ensures normal resource_return_removed(item, nullable);
}};
"#
        )
    };
    for (premise, release, promoted) in [
        ("detach_list_representation", "nullable", true),
        ("other_representation", "nullable", false),
        ("detach_list_representation", "nonnull", false),
    ] {
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &std::collections::BTreeMap::from([("cjson.qv".to_owned(), module(premise, release))]),
        )
        .expect("minimal declared environment loads");
        let program = unit(&frame, "cJSON_DeleteItemFromArray", &contracts);
        let delete = status(&program, "cJSON_DeleteItemFromArray") == AnalysisStatus::Safe;
        let detach = status(&program, "cJSON_DetachItemFromArray") == AnalysisStatus::Safe;
        assert_eq!(delete, promoted, "{premise} {release}");
        assert_eq!(
            detach,
            premise == "detach_list_representation",
            "{premise} {release}"
        );
    }
}

fn subject(body: &str) -> LegacyProgramSummary {
    unit(
        &format!(
            "{frame}\n{DECLARATIONS}\nvoid subject(void) {{ {body} }}",
            frame = frame()
        ),
        "subject",
        &environment(),
    )
}

#[test]
fn decimal_constant_callers_transport_the_existing_identity() {
    // Re-pinned by da68f6e89 (rule 124, P-B08-SHALLOW amended for a plain
    // non-raw destructor): `p->child` still links the detached live item when
    // `dt_free(p)` runs, and `dt_free` states nothing about members, so the
    // item is withdrawn there (`Unknown`). The raw `free(p)` twin below is
    // the `Safe` transport this row pinned.
    let linked = "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; struct cJSON *r=cJSON_DetachItemFromArray(p,0); dt_free(p); dt_free(r);";
    let program = subject(linked);
    assert_eq!(
        status(&program, "subject"),
        AnalysisStatus::Unknown,
        "{linked}: {program:?}"
    );
    for body in [
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; struct cJSON *r=cJSON_DetachItemFromArray(p,0); free(p); dt_free(r);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); struct cJSON *r; dt_store(p,i); p->child=i; r=cJSON_DetachItemFromArray(p,0); dt_free(r); p->child=0; dt_free(p);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(p,0); p->child=0; dt_free(p);",
        "struct cJSON *p=dt_alloc(); p->child=0; cJSON_DeleteItemFromArray(p,0); dt_free(p);",
        "struct cJSON *p=dt_alloc(); p->child=0; struct cJSON *r=cJSON_DetachItemFromArray(p,255); dt_free(r); dt_free(p);",
    ] {
        let program = subject(body);
        assert_eq!(
            status(&program, "subject"),
            AnalysisStatus::Safe,
            "{body}: {program:?}"
        );
    }
}

#[test]
fn every_other_caller_shape_or_missing_fact_refuses() {
    for body in [
        // Nonliteral, negative, octal-looking and out-of-range indices.
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); int k=0; dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(p,k); dt_free(p);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(p,-1); dt_free(p);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(p,00); dt_free(p);",
        "struct cJSON *p=dt_alloc(); p->child=0; cJSON_DeleteItemFromArray(p,256); dt_free(p);",
        // No physical link, a wrong position, an intervening call.
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); cJSON_DeleteItemFromArray(p,0); dt_free(p);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(p,1); dt_free(p);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; dt_touch(p); cJSON_DeleteItemFromArray(p,0); dt_free(p);",
        // The same identity cannot be released twice through an alias.
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; struct cJSON *r=cJSON_DetachItemFromArray(p,0); dt_free(p); dt_free(r); dt_free(i);",
        // Rule 124: the plain destructor may release the member still linked
        // to the released item.
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); struct cJSON *r; dt_store(p,i); p->child=i; r=cJSON_DetachItemFromArray(p,0); dt_free(r); dt_free(p);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(p,0); dt_free(p);",
        // A dropped detached child is not discharged.
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DetachItemFromArray(p,0); dt_free(p);",
        // Nested, wrong-parent and unknown-parent uses keep their refusals.
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; dt_free(cJSON_DetachItemFromArray(p,0)); dt_free(p);",
        "struct cJSON *p=dt_alloc(); struct cJSON *q=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(q,0); dt_free(p); dt_free(q);",
        "struct cJSON *p; cJSON_DeleteItemFromArray(p,0);",
    ] {
        let program = subject(body);
        assert_ne!(
            status(&program, "subject"),
            AnalysisStatus::Safe,
            "{body}: {program:?}"
        );
    }
}

#[test]
fn a_spelled_reserved_place_disables_every_expansion() {
    let source = format!(
        "{frame}\n{DECLARATIONS}\nvoid subject(void) {{ struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(p,0); dt_free(p); }}\nint __qcore_selection_item_0;",
        frame = frame()
    );
    let program = unit(&source, "subject", &environment());
    assert_ne!(status(&program, "subject"), AnalysisStatus::Safe);
    for wrapper in ARRAY_WRAPPERS {
        assert_ne!(status(&program, wrapper), AnalysisStatus::Safe, "{wrapper}");
    }
}

#[test]
fn transported_identity_and_frames_replay_independently() {
    use qcore_c_gateway::legacy_c::{
        C11TranslationUnit, LegacyFunctionScope, UnrestrictedLegacyResult,
        analyze_unrestricted_c11, check_legacy_safety_certificate,
    };
    let root = retained_frame::include_root(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/detach-wrapper-composition"),
        &["selection_replay.h"],
    );
    let source = format!(
        "#include \"selection_replay.h\"\n{DECLARATIONS}\nvoid subject(void) {{ struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromArray(p,0); p->child=0; dt_free(p); }}"
    );
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            include_paths: vec![root.to_string_lossy().into_owned()],
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        "subject",
        &environment(),
    )
    .unwrap();
    let UnrestrictedLegacyResult::Safe(certificate) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(
        certificate
            .contracts
            .source_assumptions()
            .values()
            .any(|s| s.contains("detach_list_representation"))
    );
    check_legacy_safety_certificate(&certificate).expect("selection transport must replay");
    for (from, to) in [
        ("if (which < 0)", "if (which < 1)"),
        ("index--", "index++"),
        ("p->child=i;", "p->child=0;"),
    ] {
        let mut changed = certificate.clone();
        changed.preprocessed_source = changed.preprocessed_source.replace(from, to);
        assert_ne!(
            changed.preprocessed_source, certificate.preprocessed_source,
            "{from}"
        );
        assert!(
            check_legacy_safety_certificate(&changed).is_err(),
            "edited source cannot replay the original proof: {from}"
        );
    }
}

#[test]
fn keyed_object_wrappers_mutations_and_callers_stay_fail_closed() {
    let base = frame();
    // Mutating the keyed lookup frame or record field rejects all four object wrappers.
    for (from, to) in [
        (
            "current_element = object->child;",
            "current_element = object->next;",
        ),
        (
            "current_element = current_element->next;",
            "current_element = object->next;",
        ),
        ("char *string;", "const char *string;"),
        (
            "strcmp(name, current_element->string)",
            "strcmp(name, name)",
        ),
        (
            "static cJSON *get_object_item(",
            "inline cJSON *get_object_item(",
        ),
    ] {
        let changed = base.replace(from, to);
        assert_ne!(changed, base, "mutation must edit source: {from}");
        let program = unit(&changed, "cJSON_DetachItemFromObject", &environment());
        for wrapper in OBJECT_WRAPPERS {
            assert_eq!(
                status(&program, wrapper),
                AnalysisStatus::Unknown,
                "{wrapper} must refuse after {from} -> {to}"
            );
        }
    }
    // Mutating one wrapper rejects its own detach/delete pair while leaving the sibling intact.
    for (from, to, refused) in [
        (
            "return get_object_item(object, string, ((cJSON_bool)0));",
            "return get_object_item(object, string, ((cJSON_bool)2));",
            ["cJSON_DetachItemFromObject", "cJSON_DeleteItemFromObject"],
        ),
        (
            "return get_object_item(object, string, ((cJSON_bool)0));",
            "return get_object_item(object, string, ((float)0));",
            ["cJSON_DetachItemFromObject", "cJSON_DeleteItemFromObject"],
        ),
        (
            "return get_object_item(object, string, ((cJSON_bool)1));",
            "return get_object_item(object, string, (cJSON_bool)1);",
            [
                "cJSON_DetachItemFromObjectCaseSensitive",
                "cJSON_DeleteItemFromObjectCaseSensitive",
            ],
        ),
        (
            "cJSON * cJSON_GetObjectItem(",
            "inline cJSON * cJSON_GetObjectItem(",
            ["cJSON_DetachItemFromObject", "cJSON_DeleteItemFromObject"],
        ),
        (
            "cJSON * cJSON_DetachItemFromObject(",
            "inline cJSON * cJSON_DetachItemFromObject(",
            ["cJSON_DetachItemFromObject", "cJSON_DeleteItemFromObject"],
        ),
    ] {
        let changed = base.replace(from, to);
        assert_ne!(changed, base, "mutation must edit source: {from}");
        let program = unit(&changed, "cJSON_DetachItemFromObject", &environment());
        for wrapper in refused {
            assert_eq!(
                status(&program, wrapper),
                AnalysisStatus::Unknown,
                "{wrapper} must refuse after {from} -> {to}"
            );
        }
    }
    // Renaming the detach representation premise refuses all four object wrappers.
    let renamed_premise =
        PRODUCTION_MODULE.replace("detach_list_representation", "other_representation");
    assert_ne!(renamed_premise, PRODUCTION_MODULE);
    let without_premise = environment_from(&renamed_premise);
    let program = unit(&base, "cJSON_DetachItemFromObject", &without_premise);
    for wrapper in OBJECT_WRAPPERS {
        assert_eq!(
            status(&program, wrapper),
            AnalysisStatus::Unknown,
            "{wrapper} must refuse without detach_list_representation"
        );
    }
    // Callers of keyed object wrappers never expand and stay Unknown (fail-closed).
    for body in [
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; struct cJSON *r=cJSON_DetachItemFromObject(p,\"k\"); dt_free(p); dt_free(r);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromObject(p,\"k\"); dt_free(p);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; struct cJSON *r=cJSON_DetachItemFromObjectCaseSensitive(p,\"k\"); dt_free(p); dt_free(r);",
        "struct cJSON *p=dt_alloc(); struct cJSON *i=dt_alloc(); dt_store(p,i); p->child=i; cJSON_DeleteItemFromObjectCaseSensitive(p,\"k\"); dt_free(p);",
    ] {
        let source = format!("{base}\n{DECLARATIONS}\nvoid subject(void) {{ {body} }}");
        let program = unit(&source, "subject", &environment());
        assert_eq!(
            status(&program, "subject"),
            AnalysisStatus::Unknown,
            "keyed caller must stay Unknown (no string-key membership): {body}"
        );
    }
}

/// Card KEYED-LOOKUP-COMPARATOR-EFFECTS: each comparator in `get_object_item`
/// must be verified chain-preserving (either an in-force pure borrowed-args
/// scalar-result declaration or a checked read-only same-unit body). Any
/// uncontracted external comparator, or any comparator that mutates, releases,
/// or retains, is refused fail-closed.
#[test]
fn keyed_lookup_comparator_effects_positive_and_negative_controls() {
    let base = frame();

    // Positive 1: production libc `string.qv` (`strcmp`) + `stdlib.qv` (`tolower`)
    // + retained same-unit `case_insensitive_strcmp` -> all 4 keyed object wrappers Safe.
    let prod_libc_env = qcore_contract::contract_loader::load_resource_contract_sources(
        &std::collections::BTreeMap::from([
            ("cjson.qv".to_owned(), PRODUCTION_MODULE.to_owned()),
            (
                "libc_string.qv".to_owned(),
                include_str!("../../../providers/quirin-provider-libc/contracts/libc/string.qv")
                    .to_owned(),
            ),
            (
                "libc_stdlib.qv".to_owned(),
                include_str!("../../../providers/quirin-provider-libc/contracts/libc/stdlib.qv")
                    .to_owned(),
            ),
        ]),
    )
    .expect("production cjson + libc modules load");
    let program = unit(&base, "cJSON_DetachItemFromObject", &prod_libc_env);
    for wrapper in OBJECT_WRAPPERS {
        assert_eq!(
            status(&program, wrapper),
            AnalysisStatus::Safe,
            "production libc + pure same-unit comparator must admit {wrapper}"
        );
    }

    // Positive 2: pure same-unit `case_insensitive_strcmp` with inline ASCII folding
    // (no external helper calls) + declared `strcmp` -> all 4 keyed object wrappers Safe.
    let original_ci_body = "    for(; tolower(*string1) == tolower(*string2); (void)string1++, string2++)\n    {\n        if (*string1 == '\\0')\n        {\n            return 0;\n        }\n    }\n\n    return tolower(*string1) - tolower(*string2);";
    let inline_fold_ci_body = "    while (*string1 != 0 && *string2 != 0) {\n        unsigned char c1 = *string1;\n        unsigned char c2 = *string2;\n        if (c1 >= 'A' && c1 <= 'Z') { c1 = (unsigned char)(c1 + 32); }\n        if (c2 >= 'A' && c2 <= 'Z') { c2 = (unsigned char)(c2 + 32); }\n        if (c1 != c2) { return (int)c1 - (int)c2; }\n        string1++;\n        string2++;\n    }\n    return (int)*string1 - (int)*string2;";
    let pure_inline_src = base.replace(original_ci_body, inline_fold_ci_body);
    assert_ne!(pure_inline_src, base);
    let strcmp_only_env = qcore_contract::contract_loader::load_resource_contract_sources(
        &std::collections::BTreeMap::from([
            ("cjson.qv".to_owned(), PRODUCTION_MODULE.to_owned()),
            (
                "strcmp_only.qv".to_owned(),
                r#"module contract;
extern fn strcmp(s1: ptr<const, u8>, s2: ptr<const, u8>) -> i32 contract {
 requires resource_contract_v1; ensures normal resource_borrowed(s1);
 ensures normal resource_borrowed(s2); ensures normal resource_return_none();
};
"#
                .to_owned(),
            ),
        ]),
    )
    .unwrap();
    let program = unit(
        &pure_inline_src,
        "cJSON_DetachItemFromObject",
        &strcmp_only_env,
    );
    for wrapper in OBJECT_WRAPPERS {
        assert_eq!(
            status(&program, wrapper),
            AnalysisStatus::Safe,
            "pure inline-folding comparator must admit {wrapper}"
        );
    }

    // Negative 1: undeclared external comparator (`strcmp` absent from contracts) -> refused.
    let no_strcmp_env = qcore_contract::contract_loader::load_resource_contract_sources(
        &std::collections::BTreeMap::from([
            ("cjson.qv".to_owned(), PRODUCTION_MODULE.to_owned()),
            (
                "tolower_only.qv".to_owned(),
                r#"module contract;
extern fn tolower(c: i32) -> i32 contract {
 requires resource_contract_v1; ensures normal resource_borrowed(c);
 ensures normal resource_return_none();
};
"#
                .to_owned(),
            ),
        ]),
    )
    .unwrap();
    let program = unit(&base, "cJSON_DetachItemFromObject", &no_strcmp_env);
    for wrapper in OBJECT_WRAPPERS {
        assert_eq!(
            status(&program, wrapper),
            AnalysisStatus::Unknown,
            "undeclared strcmp must refuse {wrapper}"
        );
    }

    // Negative 2: comparator contract that releases an argument -> refused.
    let releasing_cmp_env = qcore_contract::contract_loader::load_resource_contract_sources(
        &std::collections::BTreeMap::from([
            ("cjson.qv".to_owned(), PRODUCTION_MODULE.to_owned()),
            (
                "bad_cmp.qv".to_owned(),
                r#"module contract;
extern fn strcmp(s1: ptr<const, u8>, s2: ptr<const, u8>) -> i32 contract {
 requires resource_contract_v1; ensures normal resource_borrowed(s1);
 ensures normal resource_released(s2, nullable); ensures normal resource_return_none();
};
extern fn tolower(c: i32) -> i32 contract {
 requires resource_contract_v1; ensures normal resource_borrowed(c);
 ensures normal resource_return_none();
};
"#
                .to_owned(),
            ),
        ]),
    )
    .unwrap();
    let program = unit(&base, "cJSON_DetachItemFromObject", &releasing_cmp_env);
    for wrapper in OBJECT_WRAPPERS {
        assert_eq!(
            status(&program, wrapper),
            AnalysisStatus::Unknown,
            "releasing comparator contract must refuse {wrapper}"
        );
    }

    // Negative 3: comparator contract with an unconditional write effect -> refused.
    let writing_cmp_env = qcore_contract::contract_loader::load_resource_contract_sources(
        &std::collections::BTreeMap::from([
            ("cjson.qv".to_owned(), PRODUCTION_MODULE.to_owned()),
            (
                "write_cmp.qv".to_owned(),
                r#"module contract;
extern fn strcmp(s1: ptr<mut, u8>, s2: ptr<const, u8>) -> i32 contract {
 requires resource_contract_v1; ensures normal resource_borrowed(s1);
 ensures normal resource_written(s1);
 ensures normal resource_borrowed(s2); ensures normal resource_return_none();
};
extern fn tolower(c: i32) -> i32 contract {
 requires resource_contract_v1; ensures normal resource_borrowed(c);
 ensures normal resource_return_none();
};
"#
                .to_owned(),
            ),
        ]),
    )
    .unwrap();
    let program = unit(&base, "cJSON_DetachItemFromObject", &writing_cmp_env);
    for wrapper in OBJECT_WRAPPERS {
        assert_eq!(
            status(&program, wrapper),
            AnalysisStatus::Unknown,
            "writing comparator contract must refuse {wrapper}"
        );
    }

    // Negative 4..9: same-unit comparator body mutations that must all refuse fail-closed.
    let full_ci_def = "static int case_insensitive_strcmp(const unsigned char *string1, const unsigned char *string2)\n{\n    if ((string1 == ((void*)0)) || (string2 == ((void*)0)))\n    {\n        return 1;\n    }\n\n    if (string1 == string2)\n    {\n        return 0;\n    }\n\n    for(; tolower(*string1) == tolower(*string2); (void)string1++, string2++)\n    {\n        if (*string1 == '\\0')\n        {\n            return 0;\n        }\n    }\n\n    return tolower(*string1) - tolower(*string2);\n}";
    for (label, from, to) in [
        (
            "undeclared external comparator name",
            "strcmp(name, current_element->string)",
            "ext_cmp(name, current_element->string)",
        ),
        (
            "bodyless static comparator with no contract",
            full_ci_def,
            "static int case_insensitive_strcmp(const unsigned char *string1, const unsigned char *string2);",
        ),
        (
            "pointer store inside comparator body",
            "if (string1 == string2)\n    {\n        return 0;\n    }",
            "if (string1 == string2)\n    {\n        *(char *)string1 = 0;\n        return 0;\n    }",
        ),
        (
            "global variable write inside comparator body",
            "extern int tolower(int __c);",
            "extern int tolower(int __c);\nstatic int g_mutated = 0;",
        ),
        (
            "uncontracted helper call inside comparator body",
            "return tolower(*string1) - tolower(*string2);",
            "return unknown_lower(*string1) - tolower(*string2);",
        ),
        (
            "releasing helper call inside comparator body",
            "if (string1 == string2)\n    {\n        return 0;\n    }",
            "if (string1 == string2)\n    {\n        cJSON_Delete(((void*)0));\n        return 0;\n    }",
        ),
        (
            "external-linkage inline comparator body",
            "static int case_insensitive_strcmp(",
            "inline int case_insensitive_strcmp(",
        ),
    ] {
        let mut changed = base.replace(from, to);
        if label == "global variable write inside comparator body" {
            changed = changed.replace(
                "return 0;\n    }",
                "g_mutated = 1;\n        return 0;\n    }",
            );
        }
        assert_ne!(changed, base, "control must edit source: {label}");
        let program = unit(&changed, "cJSON_DetachItemFromObject", &environment());
        for wrapper in OBJECT_WRAPPERS {
            assert_eq!(
                status(&program, wrapper),
                AnalysisStatus::Unknown,
                "{label}: must refuse {wrapper}"
            );
        }
    }
}
