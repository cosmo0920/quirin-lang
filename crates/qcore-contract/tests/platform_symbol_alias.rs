// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use qcore_contract::contract_loader::load_resource_contract_sources;

#[test]
fn loads_platform_extern_fn_alias_and_abi() {
    let source = include_str!(
        "../../../providers/quirin-provider-libc/contracts/libc/stream_path_helpers.qv"
    );
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "libc/stream_path_helpers.qv".to_owned(),
        source.to_owned(),
    )]))
    .expect("stream_path_helpers.qv loads");
    assert!(contracts.functions().contains_key("basename"));
    assert!(contracts.functions().contains_key("__xpg_basename"));
    assert_eq!(
        contracts.functions().get("basename"),
        contracts.functions().get("__xpg_basename")
    );
}
