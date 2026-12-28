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

//! Integration tests for the `array_bounds` custody-trait capability
//! (`quant #via [NS::]TRAIT;`, contract specification §C04.23.5a).

use std::collections::BTreeMap;

use qcore_contract::array_bounds_contract::{ArrayBoundsClause, load_array_bounds_contracts};
use qcore_contract::contract_inclusion::{
    ContractLoadPath, PublishedContractCrate, derive_contract_namespace,
};
use qcore_contract::contract_loader::{
    PublishedModuleRef, check_source_assumptions, load_published_resource_contracts,
};
use qcore_schemas::contract::ResourceContracts;

const BOUNDS_PROVIDER: &str = "quirin-provider-bounds-provider";
const APP_PROVIDER: &str = "quirin-provider-bounds-app";

fn krate(
    name: &str,
    dependencies: &[&str],
    modules: BTreeMap<String, String>,
    published: &[&str],
) -> PublishedContractCrate {
    PublishedContractCrate {
        name: name.into(),
        namespace: derive_contract_namespace(name).unwrap(),
        version: "0.1.0".into(),
        dependencies: dependencies.iter().map(|d| (*d).into()).collect(),
        modules,
        published: published.iter().map(|p| (*p).into()).collect(),
    }
}

fn load(path: &ContractLoadPath, selected: &[(&str, &str)]) -> Result<ResourceContracts, String> {
    let refs: Vec<PublishedModuleRef> = selected
        .iter()
        .map(|(k, m)| PublishedModuleRef {
            crate_name: (*k).into(),
            module: (*m).into(),
        })
        .collect();
    load_published_resource_contracts(path, &refs)
}

fn load_single_app(text: String) -> Result<ResourceContracts, String> {
    let path = ContractLoadPath::new(vec![krate(
        APP_PROVIDER,
        &[],
        BTreeMap::from([("bounds_app/module.qv".to_owned(), text)]),
        &[],
    )])
    .unwrap();
    load(&path, &[(APP_PROVIDER, "bounds_app/module.qv")])
}

fn assert_code(result: Result<ResourceContracts, String>, code: &str) {
    let err = result.expect_err(&format!("expected refusal {code}"));
    assert!(err.contains(code), "expected refusal `{code}`, got: {err}");
}

#[test]
fn basic_buffer_bounds_trait_elaborates_and_parses_in_array_bounds_table() {
    let src = r#"module contract;

trait BufferBounds: array_bounds {
    buf: formal;
    len: formal;
    out_len: formal = none;
    in_block: int = none;
    out_block: int = none;
};

impl BufferBounds for copy_bytes {
    buf = dst;
    len = n;
};

extern fn copy_bytes(dst: ptr<mut, u8>, n: usize) -> i32
contract {
    requires resource_contract_v1;
    quant #via BufferBounds;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
"#;

    let contracts = load_single_app(src.to_owned()).expect("loads cleanly");
    check_source_assumptions(&contracts).expect("source assumptions replay");
    assert!(contracts.functions().contains_key("copy_bytes"));

    let key = format!("{APP_PROVIDER}:bounds_app/module.qv");
    let evidence = &contracts.inclusion_evidence()[&key];
    let binding = &evidence.trait_bindings["copy_bytes"];
    assert_eq!(binding.trait_name, "BufferBounds");
    assert_eq!(binding.capability, "array_bounds");
    assert_eq!(binding.supplied, vec!["buf", "len"]);
    assert_eq!(binding.items["buf"], "dst");
    assert_eq!(binding.items["len"], "n");
    assert_eq!(binding.items["out_len"], "none");
    assert_eq!(binding.items["in_block"], "none");
    assert_eq!(binding.items["out_block"], "none");

    let elaborated = &contracts.source_assumptions()[&key];
    assert!(
        elaborated.contains("quant #bounds extent #dst >= #n;"),
        "unexpected elaborated text:\n{elaborated}"
    );
    assert!(!elaborated.contains("quant #via"));
    assert!(!elaborated.contains("trait "));
    assert!(!elaborated.contains("impl "));

    // Verify the elaborated text parses cleanly through ArrayBoundsContractTable.
    let table = load_array_bounds_contracts(&BTreeMap::from([(
        "bounds_app/module.qv".to_owned(),
        elaborated.clone(),
    )]))
    .expect("elaborated quant #bounds parses cleanly");
    let fn_bounds = table
        .functions
        .get("copy_bytes")
        .expect("copy_bytes bounds present");
    assert_eq!(
        fn_bounds.clauses,
        vec![ArrayBoundsClause::ExtentGe {
            ptr_param: "dst".into(),
            ptr_index: 0,
            len_param: "n".into(),
            len_index: 1,
        }]
    );
}

#[test]
fn base64_decode_bounds_cross_namespace_via_elaborates_extent_and_out_le() {
    let provider_mod = r#"module contract;

trait Base64DecodeBounds: array_bounds {
    buf: formal = dst;
    len: formal = dlen;
    [[ quant #overwritable ]]
    out_len: formal = olen;
    [[ quant #overwritable ]]
    in_block: int = 4;
    [[ quant #overwritable ]]
    out_block: int = 3;
};
"#;

    let app_mod = r#"module contract;
#include "quirin-provider-bounds-provider:bounds_provider/base64.qv";

impl bounds_provider::Base64DecodeBounds for flb_base64_decode {};

extern fn flb_base64_decode(
    dst: ptr<mut, u8>,
    dlen: usize,
    olen: ptr<mut, u8>,
    src: ptr<const, u8>,
    slen: usize
) -> i32
contract {
    requires resource_contract_v1;
    quant #via bounds_provider::Base64DecodeBounds;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(dlen);
    ensures normal resource_borrowed(olen);
    ensures normal resource_borrowed(src);
    ensures normal resource_borrowed(slen);
    ensures normal resource_return_none();
};
"#;

    let path = ContractLoadPath::new(vec![
        krate(
            BOUNDS_PROVIDER,
            &[],
            BTreeMap::from([("bounds_provider/base64.qv".to_owned(), provider_mod.into())]),
            &["bounds_provider/base64.qv"],
        ),
        krate(
            APP_PROVIDER,
            &[BOUNDS_PROVIDER],
            BTreeMap::from([("bounds_app/decode.qv".to_owned(), app_mod.into())]),
            &[],
        ),
    ])
    .unwrap();

    let contracts = load(&path, &[(APP_PROVIDER, "bounds_app/decode.qv")]).expect("loads cleanly");
    check_source_assumptions(&contracts).expect("source assumptions replay");

    let key = format!("{APP_PROVIDER}:bounds_app/decode.qv");
    let binding = &contracts.inclusion_evidence()[&key].trait_bindings["flb_base64_decode"];
    assert_eq!(binding.trait_name, "Base64DecodeBounds");
    assert_eq!(binding.capability, "array_bounds");
    assert_eq!(
        binding.trait_module,
        format!("{BOUNDS_PROVIDER}:bounds_provider/base64.qv")
    );
    assert!(binding.supplied.is_empty());
    assert_eq!(binding.items["buf"], "dst");
    assert_eq!(binding.items["len"], "dlen");
    assert_eq!(binding.items["out_len"], "olen");
    assert_eq!(binding.items["in_block"], "4");
    assert_eq!(binding.items["out_block"], "3");

    let elaborated = &contracts.source_assumptions()[&key];
    assert!(
        elaborated.contains("quant #bounds { extent #dst >= #dlen; out_le #olen, #dlen; };"),
        "unexpected elaborated text:\n{elaborated}"
    );

    let table = load_array_bounds_contracts(&BTreeMap::from([(
        "bounds_app/decode.qv".to_owned(),
        elaborated.clone(),
    )]))
    .expect("elaborated quant #bounds block parses cleanly");
    let fn_bounds = table
        .functions
        .get("flb_base64_decode")
        .expect("flb_base64_decode bounds present");
    assert_eq!(
        fn_bounds.clauses,
        vec![
            ArrayBoundsClause::ExtentGe {
                ptr_param: "dst".into(),
                ptr_index: 0,
                len_param: "dlen".into(),
                len_index: 1,
            },
            ArrayBoundsClause::OutLeParam {
                out_param: "olen".into(),
                out_index: 2,
                len_param: "dlen".into(),
                len_index: 1,
            },
        ]
    );
}

#[test]
fn overwritable_override_and_sealed_reclosing_work_and_refuse_sealed_defaults() {
    // 1. Overriding `[[ quant #overwritable ]]` items and re-closing with `[[ quant #sealed ]]` succeeds.
    let valid_override = r#"module contract;

trait CodecBounds: array_bounds {
    buf: formal = dst;
    len: formal = dlen;
    [[ quant #overwritable ]]
    out_len: formal = none;
    [[ quant #overwritable ]]
    in_block: int = 4;
    [[ quant #overwritable ]]
    out_block: int = 3;
};

impl CodecBounds for hex_decode {
    [[ quant #sealed ]]
    out_len = written;
    [[ quant #sealed ]]
    in_block = 2;
    [[ quant #sealed ]]
    out_block = 1;
};

extern fn hex_decode(dst: ptr<mut, u8>, dlen: usize, written: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    quant #via CodecBounds;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(dlen);
    ensures normal resource_borrowed(written);
    ensures normal resource_return_none();
};
"#;
    let contracts =
        load_single_app(valid_override.to_owned()).expect("valid sealed override loads");
    let key = format!("{APP_PROVIDER}:bounds_app/module.qv");
    let binding = &contracts.inclusion_evidence()[&key].trait_bindings["hex_decode"];
    assert_eq!(binding.supplied, vec!["out_len", "in_block", "out_block"]);
    assert_eq!(binding.items["out_len"], "written");
    assert_eq!(binding.items["in_block"], "2");
    assert_eq!(binding.items["out_block"], "1");

    // 2. Overriding a non-overwritable (sealed by default) item refuses with QT008.
    let sealed_override = r#"module contract;

trait CodecBounds: array_bounds {
    buf: formal = dst;
    len: formal = dlen;
    out_len: formal = none;
    in_block: int = 4;
    out_block: int = 3;
};

impl CodecBounds for hex_decode {
    in_block = 2;
};

extern fn hex_decode(dst: ptr<mut, u8>, dlen: usize) -> i32
contract {
    requires resource_contract_v1;
    quant #via CodecBounds;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(dlen);
};
"#;
    assert_code(load_single_app(sealed_override.to_owned()), "QT008");

    // 3. `[[ quant #sealed ]]` on a trait item or on a required item supply refuses with QT014.
    let sealed_on_required = r#"module contract;

trait ReqBounds: array_bounds {
    buf: formal;
    len: formal;
    out_len: formal = none;
    in_block: int = none;
    out_block: int = none;
};

impl ReqBounds for f {
    [[ quant #sealed ]]
    buf = dst;
    len = n;
};

extern fn f(dst: ptr<mut, u8>, n: usize) -> i32
contract {
    requires resource_contract_v1;
    quant #via ReqBounds;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(n);
};
"#;
    assert_code(load_single_app(sealed_on_required.to_owned()), "QT014");
}

#[test]
fn fail_closed_refusals_for_invalid_formals_and_block_ratios() {
    let base_trait = r#"trait T: array_bounds {
    buf: formal;
    len: formal;
    [[ quant #overwritable ]]
    out_len: formal = none;
    [[ quant #overwritable ]]
    in_block: int = none;
    [[ quant #overwritable ]]
    out_block: int = none;
};"#;

    let mk = |impl_body: &str| {
        format!(
            "module contract;\n{base_trait}\nimpl T for f {{\n{impl_body}\n}};\n\
             extern fn f(dst: ptr<mut, u8>, n: usize, out_n: ptr<mut, usize>) -> i32\n\
             contract {{\n    requires resource_contract_v1;\n    quant #via T;\n    \
             ensures normal resource_borrowed(dst);\n    \
             ensures normal resource_borrowed(n);\n    \
             ensures normal resource_borrowed(out_n);\n}};\n"
        )
    };

    // Missing required formal (`len`) -> QT009.
    assert_code(load_single_app(mk("    buf = dst;")), "QT009");

    // Unknown formal parameter (`missing`) -> QT007.
    assert_code(
        load_single_app(mk("    buf = missing;\n    len = n;")),
        "QT007",
    );
    assert_code(
        load_single_app(mk("    buf = dst;\n    len = n;\n    out_len = missing;")),
        "QT007",
    );

    // `buf == len` -> QT010.
    assert_code(
        load_single_app(mk("    buf = dst;\n    len = dst;")),
        "QT010",
    );

    // `out_len == buf` or `out_len == len` -> QT010.
    assert_code(
        load_single_app(mk("    buf = dst;\n    len = n;\n    out_len = dst;")),
        "QT010",
    );
    assert_code(
        load_single_app(mk("    buf = dst;\n    len = n;\n    out_len = n;")),
        "QT010",
    );

    // Only one of `in_block`/`out_block` set -> QT010.
    assert_code(
        load_single_app(mk("    buf = dst;\n    len = n;\n    in_block = 4;")),
        "QT010",
    );
    assert_code(
        load_single_app(mk("    buf = dst;\n    len = n;\n    out_block = 3;")),
        "QT010",
    );

    // `in_block <= 0` or `out_block <= 0` -> QT010.
    assert_code(
        load_single_app(mk(
            "    buf = dst;\n    len = n;\n    in_block = 0;\n    out_block = 3;",
        )),
        "QT010",
    );
    assert_code(
        load_single_app(mk(
            "    buf = dst;\n    len = n;\n    in_block = 4;\n    out_block = 0;",
        )),
        "QT010",
    );
    assert_code(
        load_single_app(mk(
            "    buf = dst;\n    len = n;\n    in_block = -4;\n    out_block = 3;",
        )),
        "QT010",
    );
    assert_code(
        load_single_app(mk(
            "    buf = dst;\n    len = n;\n    in_block = 4;\n    out_block = -1;",
        )),
        "QT010",
    );
}
