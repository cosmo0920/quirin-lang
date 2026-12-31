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

//! Integration and mutation-control tests for card
//! `CONTRACT-REQUIRE-BUNDLE-SHORTHAND`.

use std::collections::BTreeMap;

use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_contract::require_bundle::{
    BundleCatalog, BundleOrigin, RequireBundleCode, RequireBundleDecl, RequireBundleItem,
    contains_require_bundle_syntax, expand_module, format_bundle_declarations,
    parse_bundle_declarations,
};
use qcore_frontend::frontend::parse_source_program;
use qcore_schemas::sha256_hex;

/// Strips byte spans so AST equality can be asserted across formatter round-trips.
fn strip_spans(mut decls: Vec<RequireBundleDecl>) -> Vec<RequireBundleDecl> {
    let zero = qcore_frontend::lexer::Span { start: 0, end: 0 };
    for d in &mut decls {
        d.span = zero;
        for item in &mut d.items {
            match item {
                RequireBundleItem::Clause { span, .. } => *span = zero,
                RequireBundleItem::BundleRef(r) => r.span = zero,
            }
        }
    }
    decls
}

#[test]
fn cfl_and_cmetrics_bundles_preserve_exact_identity_order_and_provenance() {
    let provider_bundles_src = r#"
module contract;

require_bundle contract_cmetrics_base_v1(ctx: ptr<mut, u8>) {
    requires resource_literal_argument(ctx, 0);
};

require_bundle contract_cmetrics_resource_v1(ctx: ptr<mut, u8>, flag: i32) -> i32 {
    require bundle contract_cmetrics_base_v1(ctx);
    requires resource_literal_argument(flag, 1);
};

require_bundle contract_cfl_resource_v1(referenced: i32) -> i32 {
    requires resource_literal_argument(referenced, 0);
};
"#;
    let pin = sha256_hex(provider_bundles_src.as_bytes());
    let mut catalog = BundleCatalog::new();
    let registered = catalog
        .register_source(
            "quirin-provider-cmetrics",
            "cmetrics/require_bundles.qv",
            provider_bundles_src,
            Some(&pin),
        )
        .expect("provider bundles should register with matching SHA-256 pin");
    assert_eq!(
        registered,
        vec![
            "contract_cmetrics_base_v1",
            "contract_cmetrics_resource_v1",
            "contract_cfl_resource_v1",
        ]
    );

    let consumer_src = r#"
module contract;

extern fn cmt_metric_demo(cmt: ptr<mut, u8>, mode: i32) -> i32
contract {
    requires resource_contract_v1;
    require bundle contract_cmetrics_resource_v1(cmt, mode);
    ensures normal resource_borrowed(cmt);
    ensures normal resource_borrowed(mode);
    ensures normal resource_return_none();
};

extern fn cfl_array_append_string_s(
    array: ptr<mut, u8>,
    str: ptr<mut, u8>,
    str_len: usize,
    referenced: i32
) -> i32
contract {
    requires resource_contract_v1;
    require bundle contract_cfl_resource_v1(referenced);
    ensures normal resource_borrowed(array);
    ensures normal resource_borrowed(str);
    ensures normal resource_borrowed(str_len);
    ensures normal resource_borrowed(referenced);
    ensures normal resource_return_none();
};
"#;

    let expanded = expand_module(
        "quirin-provider-cfl",
        "cfl/cfl_array.qv",
        consumer_src,
        &catalog,
    )
    .expect("valid bundle expansion should succeed");

    assert!(!contains_require_bundle_syntax(&expanded.elaborated_source));
    assert_eq!(expanded.declarations.len(), 2);

    // 1. Check cmt_metric_demo exact order, substitution, provenance chain, and non-permission.
    let cmt_decl = &expanded.declarations[0];
    assert_eq!(cmt_decl.fn_name, "cmt_metric_demo");
    assert_eq!(cmt_decl.expanded_bundle_refs, 1);
    assert!(!cmt_decl.grants_call_permission_via_bundle());
    assert_eq!(cmt_decl.clauses.len(), 3);

    assert_eq!(cmt_decl.clauses[0].clause_index, 0);
    assert_eq!(cmt_decl.clauses[0].expression, "resource_contract_v1");
    assert!(cmt_decl.clauses[0].origin_chain.is_empty());

    assert_eq!(cmt_decl.clauses[1].clause_index, 1);
    assert_eq!(
        cmt_decl.clauses[1].expression,
        "resource_literal_argument(cmt, 0)"
    );
    assert!(!cmt_decl.clauses[1].grants_call_permission);
    assert_eq!(
        cmt_decl.clauses[1].origin_chain,
        vec![
            BundleOrigin {
                provider: "quirin-provider-cmetrics".into(),
                module: "cmetrics/require_bundles.qv".into(),
                source_sha256: pin.clone(),
                bundle_name: "contract_cmetrics_resource_v1".into(),
                item_index: 0,
            },
            BundleOrigin {
                provider: "quirin-provider-cmetrics".into(),
                module: "cmetrics/require_bundles.qv".into(),
                source_sha256: pin.clone(),
                bundle_name: "contract_cmetrics_base_v1".into(),
                item_index: 0,
            },
        ]
    );

    assert_eq!(cmt_decl.clauses[2].clause_index, 2);
    assert_eq!(
        cmt_decl.clauses[2].expression,
        "resource_literal_argument(mode, 1)"
    );
    assert!(!cmt_decl.clauses[2].grants_call_permission);
    assert_eq!(
        cmt_decl.clauses[2].origin_chain,
        vec![BundleOrigin {
            provider: "quirin-provider-cmetrics".into(),
            module: "cmetrics/require_bundles.qv".into(),
            source_sha256: pin.clone(),
            bundle_name: "contract_cmetrics_resource_v1".into(),
            item_index: 1,
        }]
    );
    assert_ne!(cmt_decl.clauses[1].clause_id, cmt_decl.clauses[2].clause_id);

    // 2. Check cfl_array_append_string_s exact expansion and resource-v1 loader parity.
    let cfl_decl = &expanded.declarations[1];
    assert_eq!(cfl_decl.fn_name, "cfl_array_append_string_s");
    assert!(!cfl_decl.grants_call_permission_via_bundle());
    assert_eq!(cfl_decl.clauses.len(), 2);
    assert_eq!(
        cfl_decl.clauses[1].expression,
        "resource_literal_argument(referenced, 0)"
    );

    // Elaborated source must parse as standard QCore and load via load_resource_contract_sources.
    parse_source_program(&expanded.elaborated_source)
        .expect("elaborated source must be valid QCore contract syntax");
    let mut sources = BTreeMap::new();
    sources.insert(
        "cfl/cfl_array.qv".to_owned(),
        expanded.elaborated_source.clone(),
    );
    let loaded = load_resource_contract_sources(&sources)
        .expect("elaborated source with explicit resource_contract_v1 must load");
    assert!(loaded.functions().contains_key("cmt_metric_demo"));
    assert!(loaded.functions().contains_key("cfl_array_append_string_s"));
}

#[test]
fn formatter_round_trips_deterministically() {
    let raw = r#"
module contract;

require_bundle   contract_cfl_base_v1 (  arr : ptr < mut , u8 > ) {
    requires resource_literal_argument( arr , 0 );
}

require_bundle contract_cfl_resource_v1(array: ptr<mut, u8>, referenced: i32) -> i32 {
    require bundle contract_cfl_base_v1(array);
    requires resource_literal_argument(referenced, 0);
};
"#;
    let parsed_first = parse_bundle_declarations(raw).expect("initial parse");
    let formatted_first = format_bundle_declarations(&parsed_first);
    let parsed_second = parse_bundle_declarations(&formatted_first).expect("round-trip parse");
    let formatted_second = format_bundle_declarations(&parsed_second);

    assert_eq!(strip_spans(parsed_first), strip_spans(parsed_second));
    assert_eq!(formatted_first, formatted_second);
    assert!(formatted_first.contains("require_bundle contract_cfl_base_v1(arr: ptr<mut, u8>)"));
    assert!(formatted_first.contains("require bundle contract_cfl_base_v1(array);"));
}

#[test]
fn refuses_missing_and_unknown_bundles() {
    let catalog = BundleCatalog::new();
    let src_unknown = r#"
module contract;
extern fn f(x: i32) -> i32
contract {
    requires resource_contract_v1;
    require bundle contract_nonexistent_v1(x);
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
"#;
    let err = expand_module("quirin-provider-cfl", "cfl/test.qv", src_unknown, &catalog)
        .expect_err("unknown bundle must refuse");
    assert_eq!(err.code, RequireBundleCode::Qb002);

    // Nested unknown bundle inside a local declaration must also refuse even if unreferenced.
    let src_nested_unknown = r#"
module contract;
require_bundle contract_outer_v1(x: i32) {
    require bundle contract_missing_inner_v1(x);
};
"#;
    let err_nested = expand_module(
        "quirin-provider-cfl",
        "cfl/test.qv",
        src_nested_unknown,
        &catalog,
    )
    .expect_err("nested unknown bundle must refuse");
    assert_eq!(err_nested.code, RequireBundleCode::Qb002);
}

#[test]
fn refuses_direct_and_indirect_cyclic_bundles() {
    let catalog = BundleCatalog::new();

    // Direct self-cycle: A -> A
    let self_cycle = r#"
module contract;
require_bundle bundle_self_v1(x: i32) {
    require bundle bundle_self_v1(x);
};
"#;
    let err = expand_module("quirin-provider-cfl", "cfl/cycle.qv", self_cycle, &catalog)
        .expect_err("self-cycle must refuse");
    assert_eq!(err.code, RequireBundleCode::Qb003);

    // Indirect 3-node cycle: A -> B -> C -> A
    let indirect_cycle = r#"
module contract;
require_bundle bundle_a_v1(x: i32) {
    require bundle bundle_b_v1(x);
};
require_bundle bundle_b_v1(x: i32) {
    require bundle bundle_c_v1(x);
};
require_bundle bundle_c_v1(x: i32) {
    require bundle bundle_a_v1(x);
};
extern fn f(x: i32) -> i32
contract {
    requires resource_contract_v1;
    require bundle bundle_a_v1(x);
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
"#;
    let err3 = expand_module(
        "quirin-provider-cmetrics",
        "cmetrics/cycle.qv",
        indirect_cycle,
        &catalog,
    )
    .expect_err("3-node cycle must refuse");
    assert_eq!(err3.code, RequireBundleCode::Qb003);
}

#[test]
fn refuses_duplicate_bundle_declarations_and_duplicate_expanded_clauses() {
    let catalog = BundleCatalog::new();

    // 1. Duplicate declaration in the same module -> QB004
    let dup_decl = r#"
module contract;
require_bundle contract_cfl_resource_v1(x: i32) {
    requires resource_literal_argument(x, 0);
};
require_bundle contract_cfl_resource_v1(x: i32) {
    requires resource_literal_argument(x, 1);
};
"#;
    let err_dup_decl = expand_module("quirin-provider-cfl", "cfl/dup.qv", dup_decl, &catalog)
        .expect_err("duplicate bundle declaration must refuse");
    assert_eq!(err_dup_decl.code, RequireBundleCode::Qb004);

    // 2. Duplicate declaration across catalog and local module -> QB004
    let mut populated = BundleCatalog::new();
    populated
        .register_source(
            "quirin-provider-cfl",
            "cfl/base.qv",
            "require_bundle contract_cfl_resource_v1(x: i32) { requires resource_literal_argument(x, 0); };",
            None,
        )
        .unwrap();
    let dup_across_catalog = r#"
module contract;
require_bundle contract_cfl_resource_v1(x: i32) {
    requires resource_literal_argument(x, 0);
};
"#;
    let err_dup_cat = expand_module(
        "quirin-provider-cfl",
        "cfl/override.qv",
        dup_across_catalog,
        &populated,
    )
    .expect_err("duplicate bundle across catalog and module must refuse");
    assert_eq!(err_dup_cat.code, RequireBundleCode::Qb004);

    // 3. Duplicate clause inside a single bundle -> QB005
    let dup_in_bundle = r#"
module contract;
require_bundle contract_dup_clause_v1(x: i32) {
    requires resource_literal_argument(x, 0);
    requires resource_literal_argument(x, 0);
};
"#;
    let err_dup_clause = expand_module(
        "quirin-provider-cfl",
        "cfl/dup_clause.qv",
        dup_in_bundle,
        &catalog,
    )
    .expect_err("duplicate clause inside bundle must refuse");
    assert_eq!(err_dup_clause.code, RequireBundleCode::Qb005);

    // 4. Expanded clause colliding with direct `requires` on extern fn -> QB005
    let dup_with_direct = r#"
module contract;
extern fn f(x: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_literal_argument(x, 0);
    require bundle contract_cfl_resource_v1(x);
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
"#;
    let err_collide = expand_module(
        "quirin-provider-cfl",
        "cfl/collide.qv",
        dup_with_direct,
        &populated,
    )
    .expect_err("bundle clause colliding with direct requires must refuse");
    assert_eq!(err_collide.code, RequireBundleCode::Qb005);

    // 5. Same bundle referenced twice on one extern fn -> QB005
    let dup_ref = r#"
module contract;
extern fn f(x: i32) -> i32
contract {
    requires resource_contract_v1;
    require bundle contract_cfl_resource_v1(x);
    require bundle contract_cfl_resource_v1(x);
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
"#;
    let err_dup_ref = expand_module("quirin-provider-cfl", "cfl/dup_ref.qv", dup_ref, &populated)
        .expect_err("duplicate bundle reference must refuse");
    assert_eq!(err_dup_ref.code, RequireBundleCode::Qb005);
}

#[test]
fn refuses_signature_and_parameter_mismatches() {
    let mut catalog = BundleCatalog::new();
    catalog
        .register_source(
            "quirin-provider-cmetrics",
            "cmetrics/bundles.qv",
            r#"
require_bundle contract_cmetrics_resource_v1(ctx: ptr<mut, u8>, flag: i32) -> i32 {
    requires resource_literal_argument(flag, 0);
};
"#,
            None,
        )
        .unwrap();

    // 1. Arity mismatch (too few arguments)
    let bad_arity = r#"
module contract;
extern fn f(ctx: ptr<mut, u8>, flag: i32) -> i32
contract {
    requires resource_contract_v1;
    require bundle contract_cmetrics_resource_v1(ctx);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_none();
};
"#;
    let err = expand_module(
        "quirin-provider-cmetrics",
        "cmetrics/a.qv",
        bad_arity,
        &catalog,
    )
    .expect_err("arity mismatch must refuse");
    assert_eq!(err.code, RequireBundleCode::Qb006);

    // 2. Unknown parameter name
    let bad_param = r#"
module contract;
extern fn f(ctx: ptr<mut, u8>, flag: i32) -> i32
contract {
    requires resource_contract_v1;
    require bundle contract_cmetrics_resource_v1(ctx, nonexistent);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_none();
};
"#;
    let err = expand_module(
        "quirin-provider-cmetrics",
        "cmetrics/b.qv",
        bad_param,
        &catalog,
    )
    .expect_err("unknown parameter must refuse");
    assert_eq!(err.code, RequireBundleCode::Qb006);

    // 3. Parameter type mismatch (ptr<const, u8> instead of ptr<mut, u8>)
    let bad_type = r#"
module contract;
extern fn f(ctx: ptr<const, u8>, flag: i32) -> i32
contract {
    requires resource_contract_v1;
    require bundle contract_cmetrics_resource_v1(ctx, flag);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_none();
};
"#;
    let err = expand_module(
        "quirin-provider-cmetrics",
        "cmetrics/c.qv",
        bad_type,
        &catalog,
    )
    .expect_err("parameter type mismatch must refuse");
    assert_eq!(err.code, RequireBundleCode::Qb006);

    // 4. Return type mismatch (usize instead of i32)
    let bad_ret = r#"
module contract;
extern fn f(ctx: ptr<mut, u8>, flag: i32) -> usize
contract {
    requires resource_contract_v1;
    require bundle contract_cmetrics_resource_v1(ctx, flag);
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_none();
};
"#;
    let err = expand_module(
        "quirin-provider-cmetrics",
        "cmetrics/d.qv",
        bad_ret,
        &catalog,
    )
    .expect_err("return type mismatch must refuse");
    assert_eq!(err.code, RequireBundleCode::Qb006);

    // 5. Parameter capture during substitution (target parameter collides with clause word)
    let capture_src = r#"
module contract;
require_bundle capture_test_v1(p: i32) {
    requires resource_literal_argument(p, 0);
};
extern fn f(resource_literal_argument: i32) -> i32
contract {
    requires resource_contract_v1;
    require bundle capture_test_v1(resource_literal_argument);
    ensures normal resource_borrowed(resource_literal_argument);
    ensures normal resource_return_none();
};
"#;
    let err = expand_module(
        "quirin-provider-cmetrics",
        "cmetrics/capture.qv",
        capture_src,
        &BundleCatalog::new(),
    )
    .expect_err("parameter capture must refuse");
    assert_eq!(err.code, RequireBundleCode::Qb006);
}

#[test]
fn refuses_resource_contract_v1_alias_and_grants_no_call_permission() {
    let catalog = BundleCatalog::new();

    // 1. Declaring a bundle named `resource_contract_v1` -> QB007
    let named_alias = r#"
module contract;
require_bundle resource_contract_v1(x: i32) {
    requires resource_literal_argument(x, 0);
};
"#;
    let err1 = parse_bundle_declarations(named_alias)
        .expect_err("bundle named resource_contract_v1 must refuse");
    assert_eq!(err1.code, RequireBundleCode::Qb007);

    // 2. Putting `requires resource_contract_v1;` inside a bundle body -> QB007
    let body_alias = r#"
module contract;
require_bundle contract_cfl_resource_v1(x: i32) {
    requires resource_contract_v1;
    requires resource_literal_argument(x, 0);
};
"#;
    let err2 = parse_bundle_declarations(body_alias)
        .expect_err("bundle containing requires resource_contract_v1 must refuse");
    assert_eq!(err2.code, RequireBundleCode::Qb007);

    // 3. Writing `require bundle resource_contract_v1;` -> QB007
    let ref_alias = r#"
module contract;
extern fn f(x: i32) -> i32
contract {
    require bundle resource_contract_v1;
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
"#;
    let err3 = expand_module("quirin-provider-cfl", "cfl/alias.qv", ref_alias, &catalog)
        .expect_err("require bundle resource_contract_v1 must refuse");
    assert_eq!(err3.code, RequireBundleCode::Qb007);

    // 4. End-to-end non-permission control: a contract with ONLY a requirement
    //    bundle (no explicit `requires resource_contract_v1;`) expands cleanly
    //    at the syntax level, grants no call permission, and is REFUSED by the
    //    executable resource-v1 loader (cannot weaken Unknown).
    let no_marker_src = r#"
module contract;
require_bundle contract_cfl_resource_v1(referenced: i32) -> i32 {
    requires resource_literal_argument(referenced, 0);
};
extern fn cfl_unmarked(array: ptr<mut, u8>, referenced: i32) -> i32
contract {
    require bundle contract_cfl_resource_v1(referenced);
    ensures normal resource_borrowed(array);
    ensures normal resource_borrowed(referenced);
    ensures normal resource_return_none();
};
"#;
    let expanded = expand_module(
        "quirin-provider-cfl",
        "cfl/unmarked.qv",
        no_marker_src,
        &catalog,
    )
    .expect("syntax expansion itself succeeds");
    assert!(!expanded.declarations[0].grants_call_permission_via_bundle());
    assert!(
        expanded.declarations[0]
            .clauses
            .iter()
            .all(|c| !c.grants_call_permission && c.expression != "resource_contract_v1")
    );

    let mut sources = BTreeMap::new();
    sources.insert("cfl/unmarked.qv".to_owned(), expanded.elaborated_source);
    let loader_err = load_resource_contract_sources(&sources)
        .expect_err("resource-v1 loader must refuse a contract that only has a requirement bundle");
    assert!(
        loader_err.contains("resource_contract_v1"),
        "expected missing resource_contract_v1 refusal, got: {loader_err}"
    );
}

#[test]
fn refuses_malformed_syntax_and_provenance_pin_mutations() {
    let catalog = BundleCatalog::new();

    // Empty bundle body -> QB001
    let empty = "module contract;\nrequire_bundle empty_v1 { };\n";
    assert_eq!(
        parse_bundle_declarations(empty).unwrap_err().code,
        RequireBundleCode::Qb001
    );

    // Non-requirement (`ensures`) clause inside bundle -> QB001
    let ensures_in_bundle = r#"
module contract;
require_bundle bad_ensures_v1(x: i32) {
    ensures normal resource_borrowed(x);
};
"#;
    assert_eq!(
        parse_bundle_declarations(ensures_in_bundle)
            .unwrap_err()
            .code,
        RequireBundleCode::Qb001
    );

    // Stray `require bundle` at top level -> QB001
    let stray = "module contract;\nrequire bundle contract_cfl_resource_v1;\n";
    assert_eq!(
        expand_module("quirin-provider-cfl", "cfl/stray.qv", stray, &catalog)
            .unwrap_err()
            .code,
        RequireBundleCode::Qb001
    );

    // Mutated SHA-256 pin -> QB008
    let mut cat = BundleCatalog::new();
    let src = "require_bundle contract_cfl_resource_v1(x: i32) { requires resource_literal_argument(x, 0); };";
    let bad_pin = "0".repeat(64);
    let err_pin = cat
        .register_source("quirin-provider-cfl", "cfl/bundles.qv", src, Some(&bad_pin))
        .expect_err("mismatched SHA-256 pin must refuse");
    assert_eq!(err_pin.code, RequireBundleCode::Qb008);

    // Invalid module path traversal -> QB008
    let err_path = cat
        .register_source("quirin-provider-cfl", "../escape.qv", src, None)
        .expect_err("path traversal in module identity must refuse");
    assert_eq!(err_path.code, RequireBundleCode::Qb008);
}
