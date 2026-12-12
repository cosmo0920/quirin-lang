// SPDX-License-Identifier: Apache-2.0

use super::*;
use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};
use qcore_schemas::witness::{
    USER_CONTRACT_BODY_PROFILE, UserContractBodyWitness, UserContractMode,
};

const CONTRACT: &str =
    include_str!("../../../../providers/quirin-provider-plugin/tests/fixtures/body-replay/pool.qv");
const BODY: &str = include_str!(
    "../../../../providers/quirin-provider-plugin/tests/fixtures/body-replay/implementation.c"
);
const CALLER: &str = include_str!(
    "../../../../providers/quirin-provider-plugin/tests/fixtures/body-replay/pool_user.c"
);

fn pin(tree: &Tree, catalog: &mut Value, body: &str) {
    fs::write(tree.0.join("user/implementation.c"), body).unwrap();
    catalog["replay_sources"] = json!([{
        "crate": "quirin-provider-acme", "module": "acme/pool.qv",
        "source": "implementation.c", "sha256": sha256_hex(body.as_bytes()),
        "linkage": "The pool symbols resolve to implementation.c in the test build."
    }]);
    fs::write(tree.load_path(), catalog.to_string()).unwrap();
}

fn response(tree: &Tree, change: impl FnOnce(&mut UserContractBodyWitness)) {
    let ext = load_contract_load_path_manifest(&tree.load_path())
        .unwrap()
        .extension
        .unwrap();
    let task = checker_task(&ext.checkers[0]);
    let manifest = ProcessProvider::from_package(tree.package())
        .unwrap()
        .manifest()
        .clone();
    let request = checker_request(&manifest.plugin_id, &task);
    let mut evidence = proposal(&request, &manifest);
    let mut body = UserContractBodyWitness {
        task_digest: request.task_digest.clone(),
        implementation_sha256: request.unit.source_digest.clone(),
        modes: vec![
            UserContractMode {
                function: "acme_pool_get".into(),
                parameters: vec![],
                result: ResourceReturnMode::None,
            },
            UserContractMode {
                function: "acme_pool_put".into(),
                parameters: vec![ResourceParameterMode::Borrowed],
                result: ResourceReturnMode::None,
            },
        ],
    };
    change(&mut body);
    evidence.witness = SemanticWitness::UserContractBody(body);
    let response = VerificationResponseV2 {
        protocol_version: request.protocol_version,
        request_id: request.request_id,
        plugin_id: request.plugin_id,
        verdict: ProposedVerdict::Safe,
        diagnostics: vec![],
        evidence: Some(evidence),
        taint: Default::default(),
    };
    tree.write_response(&response);
}

fn run_binding(tree: &Tree) -> Value {
    let manifest = load_contract_load_path_manifest(&tree.load_path()).unwrap();
    qcore_audit::user_plugins::run(manifest.extension.as_ref(), PluginCheckers::default())
        .unwrap()
        .section["bindings"][0]
        .clone()
}

fn assert_refuted(tree: &Tree) {
    let row = run_binding(tree);
    assert_eq!(row["verdict"], "Unknown", "{row}");
    assert_eq!(row["code"], "QP009", "{row}");
    assert!(row["replay"]["witness"].is_null());
}

#[test]
fn only_independently_replayed_modes_can_certify_a_caller() {
    if !NATIVE_ISOLATION || !clang_available() {
        return;
    }
    let (tree, mut catalog) = reviewed_module(Some(CONTRACT));
    fs::write(tree.0.join("src/pool_user.c"), CALLER).unwrap();
    pin(&tree, &mut catalog, BODY);
    response(&tree, |_| {});
    succeeded(&tree.audit("body.json"));
    let sidecar = tree.read("body.contracts.json");
    let row = &sidecar["plugin_checks"]["bindings"][0];
    assert_eq!(row["verdict"], "Safe", "{row}");
    assert_eq!(
        row["replay"]["task"]["obligations"][0]["property"],
        "user_contract_body_modes"
    );
    assert_eq!(
        row["replay"]["task"]["semantic_profile"],
        USER_CONTRACT_BODY_PROFILE
    );
    assert_eq!(
        row["replay"]["witness"]["implementation_sha256"],
        sha256_hex(BODY.as_bytes())
    );
    assert_eq!(
        row["replay"]["task"]["obligations"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let report = tree.read("body.json");
    let unit = Tree::unit(&report, "pool_user.c");
    assert_eq!(Tree::status(unit, "use_pool"), "Safe", "{unit}");
    assert_eq!(
        unit["taint"],
        json!(["out_of_tree_provider", "unpinned_contract"])
    );
    assert_rollup(&report);

    // Source, ABI and summaries still match. A different
    // operator statement alone invalidates the previous approval's response.
    catalog["replay_sources"][0]["linkage"] = json!("Another build");
    fs::write(tree.load_path(), catalog.to_string()).unwrap();
    let stale = run_binding(&tree);
    assert_eq!(stale["verdict"], "Unknown", "{stale}");
    assert_ne!(stale["task_digest"], row["task_digest"]);
    response(&tree, |w| {
        w.modes[1].parameters[0] = ResourceParameterMode::Released { nullable: false }
    });
    assert_refuted(&tree);
    response(&tree, |w| {
        w.modes.pop();
    });
    assert_refuted(&tree);
    response(&tree, |w| w.modes.swap(0, 1));
    assert_refuted(&tree);
    response(&tree, |w| w.implementation_sha256 = "0".repeat(64));
    assert_refuted(&tree);

    // Mint a fresh, exactly bound witness in every case. Hash and symbol
    // equality alone cannot discharge any of these obligations.
    for body in [
        BODY.replace("void *item", "int item"),
        BODY.replace("void acme_pool_put(void *item) { (void)item; }", ""),
        BODY.replace("(void)item;", "extern void opaque(void *); opaque(item);"),
        format!("{BODY}extern void opaque(void); void extra(void) {{ opaque(); }}"),
        format!("#include <stddef.h>\n{BODY}"),
    ] {
        pin(&tree, &mut catalog, &body);
        response(&tree, |_| {});
        assert_refuted(&tree);
    }
    succeeded(&tree.audit("refused.json"));
    let refused = tree.read("refused.json");
    assert_eq!(
        Tree::status(Tree::unit(&refused, "pool_user.c"), "use_pool"),
        "Unknown"
    );
    pin(&tree, &mut catalog, BODY);
    response(&tree, |_| {});
    assert_eq!(run_binding(&tree)["verdict"], "Safe");
}

#[test]
fn matching_claim_and_declaration_cannot_replace_inference() {
    if !NATIVE_ISOLATION || !clang_available() {
        return;
    }
    let released = CONTRACT.replace(
        "resource_borrowed(item)",
        "resource_released(item, nonnull)",
    );
    let (tree, mut catalog) = reviewed_module(Some(&released));
    pin(&tree, &mut catalog, BODY);
    response(&tree, |w| {
        w.modes[1].parameters[0] = ResourceParameterMode::Released { nullable: false }
    });
    assert_refuted(&tree);
}

#[test]
fn replay_requires_an_unambiguous_operator_snapshot() {
    let (tree, mut catalog) = reviewed_module(Some(CONTRACT));
    pin(&tree, &mut catalog, BODY);
    let path = tree.load_path();
    let record = catalog["replay_sources"][0].clone();
    let original = fs::read(&path).unwrap();
    fs::write(tree.0.join("user/implementation.c"), "changed").unwrap();
    assert!(load_contract_load_path_manifest(&path).is_err());
    fs::write(tree.0.join("user/implementation.c"), BODY).unwrap();
    let inside = tree.0.join("user/quirin-provider-acme/alias.c");
    fs::hard_link(tree.0.join("user/implementation.c"), &inside).unwrap();
    assert!(load_contract_load_path_manifest(&path).is_err());
    fs::remove_file(inside).unwrap();
    std::os::unix::fs::symlink("implementation.c", tree.0.join("user/alias.c")).unwrap();
    fs::write(tree.0.join("user/quirin-provider-acme/mine.c"), BODY).unwrap();
    for (field, bad) in [
        ("linkage", " "),
        ("module", "acme/missing.qv"),
        ("crate", "quirin-provider-libc"),
        ("source", "alias.c"),
        ("source", "../user/implementation.c"),
        ("source", "quirin-provider-acme/mine.c"),
    ] {
        let mut changed = catalog.clone();
        changed["replay_sources"][0][field] = json!(bad);
        fs::write(&path, changed.to_string()).unwrap();
        assert!(
            load_contract_load_path_manifest(&path).is_err(),
            "{field} {bad}"
        );
    }
    catalog["replay_sources"] = json!([record, record]);
    fs::write(&path, catalog.to_string()).unwrap();
    assert!(load_contract_load_path_manifest(&path).is_err());
    fs::write(&path, &original).unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(load_contract_load_path_manifest(&path).is_ok());
}
