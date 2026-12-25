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
    // Both are declared for some platforms and have no default declaration, so
    // each stands only under a target its scope admits (card
    // PLATFORM-ONLY-DECLARATION-SCOPE).
    assert!(contracts.functions().is_empty());
    let linux = contracts.specialize_for_target("x86_64-pc-linux-gnu");
    assert!(linux.functions().contains_key("basename"));
    assert_eq!(
        linux.functions().get("basename"),
        linux.functions().get("__xpg_basename")
    );
    let darwin = contracts.specialize_for_target("x86_64-apple-darwin");
    assert_eq!(darwin.functions().keys().collect::<Vec<_>>(), ["basename"]);
    let windows = contracts.specialize_for_target("x86_64-pc-windows-msvc");
    assert!(windows.functions().is_empty());
}
