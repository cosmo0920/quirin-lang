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

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_contract::load_path_manifest::{
    ProviderFunctionSignature, load_contract_load_path_manifest,
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A path as a JSON string literal, quotes included. Spliced raw, a Windows
/// path's backslashes would read as JSON escapes.
fn json_path(path: &Path) -> String {
    serde_json::to_string(&path.to_string_lossy()).unwrap()
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qcore-composable-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_shipped(root: &Path) -> PathBuf {
    let contracts = root.join("quirin-provider-base/contracts/base");
    fs::create_dir_all(&contracts).unwrap();
    fs::write(
        contracts.join("core.qv"),
        r#"module contract;
extern fn base_ping(x: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
"#,
    )
    .unwrap();
    let manifest = root.join("contract-load-path.json");
    fs::write(
        &manifest,
        r#"{
  "schema_version": 1,
  "crates": [
    {
      "name": "quirin-provider-base",
      "namespace": "base",
      "version": "0.1.0",
      "contracts": "quirin-provider-base/contracts",
      "dependencies": [],
      "modules": ["base/core.qv"],
      "published": {},
      "resource_view": ["base/core.qv"]
    }
  ]
}
"#,
    )
    .unwrap();
    manifest
}

fn write_provider(
    dir: &Path,
    crate_name: &str,
    ns: &str,
    fn_name: &str,
    arity_override: Option<usize>,
    provider_class: &str,
) -> PathBuf {
    let contracts = dir.join("contracts").join(ns);
    let checker_pkg = dir.join("checkers/pkg");
    fs::create_dir_all(&contracts).unwrap();
    fs::create_dir_all(&checker_pkg).unwrap();
    let module = format!("{ns}/api.qv");
    fs::write(
        contracts.join("api.qv"),
        format!(
            r#"module contract;
extern fn {fn_name}(p: ptr<mut, u8>, n: u32) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
}};
"#
        ),
    )
    .unwrap();
    let arity = arity_override.unwrap_or(2);
    let settings = dir.join("quirin-provider-settings.json");
    fs::write(
        &settings,
        format!(
            r#"{{
  "schema_version": 1,
  "provider_class": "{provider_class}",
  "crate": {{
    "name": "{crate_name}",
    "namespace": "{ns}",
    "version": "0.1.0",
    "contracts": "contracts",
    "dependencies": [],
    "modules": ["{module}"],
    "published": {{}},
    "resource_view": ["{module}"]
  }},
  "functions": [
    {{
      "function": "{fn_name}",
      "module": "{module}",
      "arity": {arity},
      "variadic": false,
      "parameters": ["ptr<mut, u8>", "u32"],
      "result": "i32"
    }}
  ],
  "checkers": [
    {{
      "module": "{module}",
      "functions": ["{fn_name}"],
      "package": "checkers/pkg"
    }}
  ],
  "overrides": []
}}
"#
        ),
    )
    .unwrap();
    settings
}

#[test]
fn composes_multiple_self_contained_providers_with_verified_arities() {
    let root = temp_dir("compose-ok");
    let shipped = write_shipped(&root);
    let prov_a = write_provider(
        &root.join("external_a"),
        "quirin-provider-alpha",
        "alpha",
        "alpha_run",
        None,
        "repository_provider",
    );
    let prov_b = write_provider(
        &root.join("external_b"),
        "quirin-provider-beta",
        "beta",
        "beta_run",
        None,
        "repository_provider",
    );
    let central = root.join("central-load-path.json");
    fs::write(
        &central,
        format!(
            r#"{{
  "schema_version": 1,
  "extends": {},
  "includes": [
    {},
    {}
  ]
}}
"#,
            json_path(&shipped),
            json_path(&prov_a),
            json_path(&prov_b)
        ),
    )
    .unwrap();

    let loaded = load_contract_load_path_manifest(&central).expect("composed manifest loads");
    let ext = loaded.extension.as_ref().expect("extending manifest");
    assert!(ext.user_crates.contains("quirin-provider-alpha"));
    assert!(ext.user_crates.contains("quirin-provider-beta"));
    assert_eq!(ext.checkers.len(), 2);
    assert_eq!(
        loaded.provider_functions["quirin-provider-alpha"],
        vec![ProviderFunctionSignature {
            function: "alpha_run".into(),
            module: "alpha/api.qv".into(),
            arity: 2,
            variadic: false,
            parameters: vec!["ptr<mut, u8>".into(), "u32".into()],
            result: "i32".into(),
        }]
    );
    assert_eq!(
        loaded.provider_functions["quirin-provider-beta"][0].function,
        "beta_run"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn refuses_third_party_user_provider_in_composable_settings() {
    let root = temp_dir("third-party-refused");
    let shipped = write_shipped(&root);
    let prov = write_provider(
        &root.join("third_party"),
        "quirin-provider-gamma",
        "gamma",
        "gamma_run",
        None,
        "third_party_user",
    );
    let central = root.join("central-load-path.json");
    fs::write(
        &central,
        format!(
            r#"{{
  "schema_version": 1,
  "extends": {},
  "includes": [{}]
}}
"#,
            json_path(&shipped),
            json_path(&prov)
        ),
    )
    .unwrap();

    let err = load_contract_load_path_manifest(&central).unwrap_err();
    assert!(
        err.to_string().contains(
            "third-party user-defined contract provider `quirin-provider-gamma` is refused"
        ),
        "unexpected error: {err}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn refuses_stale_arity_and_includes_on_shipped_manifest() {
    let root = temp_dir("stale-arity");
    let shipped = write_shipped(&root);
    let prov = write_provider(
        &root.join("stale"),
        "quirin-provider-delta",
        "delta",
        "delta_run",
        Some(99),
        "repository_provider",
    );
    let central = root.join("central-load-path.json");
    fs::write(
        &central,
        format!(
            r#"{{
  "schema_version": 1,
  "extends": {},
  "includes": [{}]
}}
"#,
            json_path(&shipped),
            json_path(&prov)
        ),
    )
    .unwrap();
    let err = load_contract_load_path_manifest(&central).unwrap_err();
    assert!(
        err.to_string().contains("arity/ABI table"),
        "expected arity mismatch refusal, got: {err}"
    );

    let non_extending = root.join("bad-shipped.json");
    fs::write(
        &non_extending,
        format!(
            r#"{{
  "schema_version": 1,
  "crates": [],
  "includes": [{}]
}}
"#,
            json_path(&prov)
        ),
    )
    .unwrap();
    let err2 = load_contract_load_path_manifest(&non_extending).unwrap_err();
    assert!(
        err2.to_string().contains("extends another"),
        "expected non-extending refusal, got: {err2}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn composable_root_works_without_central_manifest_and_enforces_extension_taint() {
    let root = temp_dir("composable-root-taint");
    let prov_dir = root.join("standalone_prov");
    let contracts = prov_dir.join("contracts/simd");
    fs::create_dir_all(&contracts).unwrap();
    fs::write(
        contracts.join("ops.qv"),
        r#"module contract;
extern fn simd_op(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#,
    )
    .unwrap();
    let settings = prov_dir.join("quirin-provider-settings.json");
    fs::write(
        &settings,
        r#"{
  "schema_version": 1,
  "provider_class": "repository_provider",
  "crate": {
    "name": "quirin-provider-simd",
    "namespace": "simd",
    "version": "0.1.0",
    "contracts": "contracts",
    "dependencies": [],
    "modules": ["simd/ops.qv"],
    "published": {},
    "resource_view": ["simd/ops.qv"]
  },
  "functions": [
    {
      "function": "simd_op",
      "module": "simd/ops.qv",
      "arity": 1,
      "variadic": false,
      "parameters": ["ptr<mut, u8>"],
      "result": "i32"
    }
  ],
  "extension_elements": [
    {
      "name": "simd.cell_alignment_16",
      "description": "16-byte SIMD alignment cell guardrail without Lean 4 proof",
      "lean_theorem_family": null,
      "taint": ["plugin_extension_no_lean_proof"]
    }
  ],
  "checkers": [],
  "overrides": []
}
"#,
    )
    .unwrap();

    // Standalone composable root: NO `extends` and NO central contract-load-path.json!
    let standalone = root.join("standalone-composable.json");
    fs::write(
        &standalone,
        format!(
            r#"{{
  "schema_version": 1,
  "composable_root": true,
  "includes": [{}]
}}
"#,
            json_path(&settings)
        ),
    )
    .unwrap();
    let loaded = load_contract_load_path_manifest(&standalone).expect("composable root loads");
    assert!(loaded.extension.is_none());
    assert!(
        loaded
            .taint
            .contains(qcore_schemas::taint::TaintFlag::PluginExtensionNoLeanProof)
    );
    assert_eq!(loaded.taint.to_string(), "TAINT[P]");
    assert_eq!(loaded.extension_elements["quirin-provider-simd"].len(), 1);

    // A standalone root must never discard either kind of obligation.
    let original = fs::read_to_string(&settings).unwrap();
    for (key, binding) in [
        (
            "checkers",
            serde_json::json!({"module": "simd/ops.qv", "functions": ["simd_op"], "package": "checkers/simd"}),
        ),
        (
            "overrides",
            serde_json::json!({"function": "simd_op", "shipped_crate": "quirin-provider-base", "reason": "reviewed"}),
        ),
    ] {
        let mut changed: serde_json::Value = serde_json::from_str(&original).unwrap();
        changed[key] = serde_json::json!([binding]);
        fs::write(&settings, changed.to_string()).unwrap();
        let err = load_contract_load_path_manifest(&standalone).unwrap_err();
        assert!(
            err.to_string().contains("require an extending load path"),
            "{err}"
        );
    }
    fs::write(&settings, original).unwrap();
    // Stripping taint from an unproved extension element must refuse fail-closed.
    let untainted_settings = fs::read_to_string(&settings)
        .unwrap()
        .replace("[\"plugin_extension_no_lean_proof\"]", "[]");
    fs::write(&settings, untainted_settings).unwrap();
    let err = load_contract_load_path_manifest(&standalone).unwrap_err();
    assert!(
        err.to_string().contains("lacks a Lean 4 theorem family"),
        "expected missing-taint refusal, got: {err}"
    );
    let _ = fs::remove_dir_all(&root);
}
