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

//! Card CONTRACT-INHERIT: an inherited contract's parent is part of the
//! audit trust-context identity, and an environment that inherited nothing
//! derives exactly the identity it derived before the card.

use std::collections::{BTreeMap, BTreeSet};

use qcore_audit::certificate_context::{AuditContractTrustPolicy, AuditTrustContextIdentity};
use qcore_contract::contract_inclusion::{ContractLoadPath, PublishedContractCrate};
use qcore_contract::contract_loader::{
    PublishedModuleRef, inclusion_provenance, load_published_resource_contracts,
    load_resource_contract_sources,
};
use qcore_schemas::contract::ResourceContracts;

const PARENT: &str = "module contract;\n\
extern fn free(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(ptr, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";

const CHILD: &str = "module contract;\n\
#include \"quirin-provider-libc:libc/heap.qcore\";\n\
extern fn flb_free(p: ptr<mut, u8>) -> unit\n\
contract inherit libc::free;\n";

const HAND_WRITTEN: &str = "module contract;\n\
extern fn flb_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";

const PROFILE: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn inherited(parent: &str) -> ResourceContracts {
    let libc = PublishedContractCrate {
        name: "quirin-provider-libc".into(),
        namespace: "libc".into(),
        version: "0.1.0".into(),
        dependencies: BTreeSet::new(),
        modules: BTreeMap::from([("libc/heap.qcore".into(), parent.into())]),
        published: BTreeSet::from(["libc/heap.qcore".into()]),
    };
    let flb = PublishedContractCrate {
        name: "quirin-provider-fluent-bit".into(),
        namespace: "fluent_bit".into(),
        version: "0.1.0".into(),
        dependencies: BTreeSet::from(["quirin-provider-libc".into()]),
        modules: BTreeMap::from([("fluent_bit/memory.qv".into(), CHILD.into())]),
        published: BTreeSet::new(),
    };
    load_published_resource_contracts(
        &ContractLoadPath::new([libc, flb]).unwrap(),
        &[PublishedModuleRef::new(
            "quirin-provider-fluent-bit",
            "fluent_bit/memory.qv",
        )],
    )
    .unwrap()
}

fn identity(contracts: &ResourceContracts) -> AuditTrustContextIdentity {
    AuditTrustContextIdentity::derive(
        contracts,
        PROFILE,
        AuditContractTrustPolicy::DeclaredSourcesAreTrustedAssumptions,
    )
    .unwrap()
}

#[test]
fn the_parent_text_is_part_of_the_trust_context_identity() {
    let before = inherited(PARENT);
    let after = inherited(&format!("{PARENT}// reviewed\n"));
    // Same modes, same elaborated source; different parent bytes.
    assert_eq!(before.functions(), after.functions());
    assert_eq!(before.source_assumptions(), after.source_assumptions());
    assert_ne!(identity(&before), identity(&after));
    let provenance = inclusion_provenance(&before).unwrap();
    let chain = &provenance["modules"]["quirin-provider-fluent-bit:fluent_bit/memory.qv"]["inherited"]
        ["flb_free"];
    assert_eq!(chain[0]["declaration"], "free");
    assert_eq!(chain[0]["module"]["crate_name"], "quirin-provider-libc");
    assert_eq!(chain[0]["module"]["crate_version"], "0.1.0");
    assert_eq!(chain[0]["module"]["module"], "libc/heap.qcore");
    assert_eq!(
        chain[0]["module"]["sha256"],
        qcore_schemas::sha256_hex(PARENT.as_bytes())
    );
}

#[test]
fn an_environment_without_inclusion_derives_the_identity_it_always_did() {
    let written = load_resource_contract_sources(&BTreeMap::from([(
        "memory.qcore".to_owned(),
        HAND_WRITTEN.to_owned(),
    )]))
    .unwrap();
    assert!(inclusion_provenance(&written).is_none());
    // The serialized environment has exactly the two pre-card fields, so its
    // digest is the pre-card digest.
    let json = serde_json::to_value(&written).unwrap();
    assert_eq!(
        json.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["functions", "source_assumptions"]
    );
    let inherited = inherited(PARENT);
    assert_eq!(written.functions(), inherited.functions());
    assert_ne!(identity(&written), identity(&inherited));
}

/// Card R130-INSTANCE-TRAIT (contract specification C04.23, rule 112): an
/// impl that leaves out a required item invalidates the contract, and the
/// audit fails: `quirin-audit pin --check` over a load path whose crate holds
/// that module exits non-zero naming `QT009`; the complete impl loads.
#[test]
fn a_missing_required_trait_item_fails_the_audit() {
    use std::process::Command;
    let module = |items: &str| {
        format!(
            "module contract;\n\
             trait Registry: resource_registration {{\n    \
             owner: formal = config;\n    owner_slot: field = config;\n    \
             retained: formal = data;\n    retained_slot: field = data;\n    \
             list: field;\n    owner_keeper: field = none;\n    teardown: function;\n}};\n\
             impl Registry for ins_new {{ {items} }};\n\
             extern fn ins_new(config: ptr<mut, u8>, data: ptr<mut, u8>) -> ptr<mut, u8>\n\
             contract {{\n    requires resource_contract_v1;\n    quant #via Registry;\n}};\n"
        )
    };
    let root = std::env::temp_dir().join(format!("qcore-trait-audit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("traitfix/contracts/traitfix")).unwrap();
    std::fs::write(root.join("src/unit.c"), "int unit(void) { return 0; }\n").unwrap();
    std::fs::write(
        root.join("load-path.json"),
        serde_json::json!({
            "schema_version": 1,
            "crates": [{
                "name": "quirin-provider-traitfix", "namespace": "traitfix",
                "version": "0.1.0", "contracts": "traitfix/contracts",
                "dependencies": [], "modules": ["traitfix/registry.qv"], "published": {},
                "resource_view": ["traitfix/registry.qv"], "bounds_view": [], "outer_view": [],
            }],
        })
        .to_string(),
    )
    .unwrap();
    let audit = || {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&root)
            .args([
                "pin",
                "--source-root",
                "src",
                "--load-path",
                "load-path.json",
                "--crate",
                "quirin-provider-traitfix",
                "--check",
            ])
            .output()
            .unwrap()
    };
    let write = |text: String| {
        std::fs::write(root.join("traitfix/contracts/traitfix/registry.qv"), text).unwrap()
    };
    // `teardown` has no default and the impl leaves it out.
    write(module("list = outputs;"));
    let refused = audit();
    let stderr = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(!refused.status.success(), "stderr: {stderr}");
    assert!(
        stderr.contains("QT009") && stderr.contains("teardown") && stderr.contains("ins_new"),
        "stderr: {stderr}"
    );
    // Overriding a sealed default fails the audit the same way.
    write(module(
        "list = outputs; teardown = ins_exit; owner_slot = cfg;",
    ));
    let sealed = audit();
    assert!(!sealed.status.success());
    assert!(String::from_utf8_lossy(&sealed.stderr).contains("QT008"));
    // `#sealed` with nothing an `#overwritable` opened fails it too.
    write(module(
        "list = outputs; [[ quant #sealed ]] teardown = ins_exit;",
    ));
    let closes_nothing = audit();
    assert!(!closes_nothing.status.success());
    assert!(String::from_utf8_lossy(&closes_nothing.stderr).contains("QT014"));
    // Supplied, the contract loads: no trait refusal.
    write(module("list = outputs; teardown = ins_exit;"));
    let loaded = audit();
    assert!(
        !String::from_utf8_lossy(&loaded.stderr).contains("QT0"),
        "stderr: {}",
        String::from_utf8_lossy(&loaded.stderr)
    );
    let _ = std::fs::remove_dir_all(&root);
}
