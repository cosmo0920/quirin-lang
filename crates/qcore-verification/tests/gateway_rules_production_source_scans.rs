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

//! Card `GATEWAY-RULES-PRODUCTION-SOURCE-SCANS` — integration tests verifying
//! that production-source enumeration includes `crates/gateway-rules/*/src`
//! (including `rule-35-literal-decay` and every other gateway rule package),
//! top-level `crates/*/src`, and `compiler/src`, while excluding non-production
//! paths fail-closed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[path = "../../../tests/support/production_sources.rs"]
mod production_sources;
#[path = "../../../tests/support/tracked_files.rs"]
mod tracked_files;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn normalized_relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn production_source_scan_includes_rule35_and_every_gateway_rule_package() {
    let root = root();
    let tracked_crates = tracked_files::tracked_files(&root.join("crates"));
    let tracked_compiler_src = tracked_files::tracked_files(&root.join("compiler/src"));

    let scanned: BTreeSet<String> = production_sources::collect_production_sources(
        &root,
        tracked_crates.clone(),
        tracked_compiler_src,
    )
    .into_iter()
    .map(|path| normalized_relative(&root, &path))
    .collect();

    // Explicitly pin rule 35's package (introduced by RULE35-PILOT).
    for expected in [
        "crates/gateway-rules/rule-35-literal-decay/src/lib.rs",
        "crates/gateway-rules/rule-35-literal-decay/src/array_member_decay.rs",
        "crates/gateway-rules/rule-35-literal-decay/src/literal_read.rs",
        "crates/gateway-rules/rule-35-literal-decay/src/toy.rs",
    ] {
        assert!(
            scanned.contains(expected),
            "production-source scan must include `{expected}`"
        );
    }

    // Discover every tracked gateway-rules package from its Cargo.toml and
    // verify all of its tracked `src/**/*.rs` files are scanned.
    let gateway_rules_root = root.join("crates/gateway-rules");
    let mut rule_packages = BTreeSet::new();
    let mut expected_rule_sources = BTreeSet::new();
    for path in tracked_files::tracked_files(&gateway_rules_root) {
        let rel = normalized_relative(&root, &path);
        let suffix = rel
            .strip_prefix("crates/gateway-rules/")
            .expect("path under crates/gateway-rules/");
        let mut parts = suffix.split('/');
        let Some(pkg) = parts.next() else {
            continue;
        };
        match parts.next() {
            Some("Cargo.toml") if parts.next().is_none() => {
                rule_packages.insert(pkg.to_owned());
            }
            Some("src") if rel.ends_with(".rs") => {
                expected_rule_sources.insert(rel);
            }
            _ => {}
        }
    }

    assert!(
        rule_packages.contains("rule-35-literal-decay"),
        "expected rule-35-literal-decay in discovered gateway-rules packages: {rule_packages:?}"
    );
    assert!(
        rule_packages.len() >= 7,
        "expected at least 7 gateway-rules packages, found {}: {rule_packages:?}",
        rule_packages.len()
    );
    assert!(
        !expected_rule_sources.is_empty(),
        "expected non-empty gateway-rules src/*.rs set"
    );

    for pkg in &rule_packages {
        let lib_rs = format!("crates/gateway-rules/{pkg}/src/lib.rs");
        assert!(
            scanned.contains(&lib_rs),
            "gateway rule package `{pkg}` missing `{lib_rs}` from production-source scan"
        );
    }
    for source in &expected_rule_sources {
        assert!(
            scanned.contains(source),
            "gateway rule source `{source}` missing from production-source scan"
        );
    }

    // Top-level crates and compiler/src remain covered.
    for expected in [
        "crates/qcore-verification/src/lib.rs",
        "crates/qcore-c-gateway/src/lib.rs",
        "crates/qcore-gateway-rule-api/src/lib.rs",
        "compiler/src/lib.rs",
    ] {
        assert!(
            scanned.contains(expected),
            "top-level production source `{expected}` missing from scan"
        );
    }

    // Regression proof: the legacy `crates/*/src` filter (`components().nth(1) == "src"`)
    // skipped every gateway-rules source, while the updated scan is a strict superset.
    let crates_root = root.join("crates");
    let legacy_crates_only: BTreeSet<String> = tracked_crates
        .into_iter()
        .filter(|path| {
            let relative = path.strip_prefix(&crates_root).unwrap();
            relative
                .components()
                .nth(1)
                .is_some_and(|c| c.as_os_str() == "src")
                && path.extension().is_some_and(|ext| ext == "rs")
        })
        .map(|path| normalized_relative(&root, &path))
        .collect();

    for source in &expected_rule_sources {
        assert!(
            !legacy_crates_only.contains(source),
            "legacy crates/*/src filter should have skipped `{source}`"
        );
    }
    assert!(
        legacy_crates_only.is_subset(&scanned),
        "updated production-source scan must be a superset of the legacy crates/*/src scan"
    );
}

#[test]
fn production_source_scan_negative_controls_exclude_non_production_paths() {
    let root = root();
    let scanned: BTreeSet<String> = production_sources::collect_production_sources(
        &root,
        tracked_files::tracked_files(&root.join("crates")),
        tracked_files::tracked_files(&root.join("compiler/src")),
    )
    .into_iter()
    .map(|path| normalized_relative(&root, &path))
    .collect();

    // Live-tree negative controls: no test, manifest, or registry file is scanned.
    for forbidden in [
        "crates/gateway-rules/registry.toml",
        "crates/gateway-rules/rule-35-literal-decay/Cargo.toml",
        "crates/gateway-rules/rule-35-literal-decay/tests/unit/literal_read.rs",
        "crates/gateway-rules/rule-35-literal-decay/tests/unit/array_member_decay.rs",
        "crates/gateway-rules/rule-32a-caller-frame-hold/tests/unit/hold.rs",
        "crates/qcore-verification/tests/composition_bounds.rs",
        "crates/qcore-verification/tests/gateway_rules_production_source_scans.rs",
    ] {
        assert!(
            !scanned.contains(forbidden),
            "non-production file `{forbidden}` must not appear in production-source scan"
        );
    }
    for path in &scanned {
        assert!(
            path.ends_with(".rs"),
            "non-.rs file `{path}` must not appear in production-source scan"
        );
        assert!(
            production_sources::is_production_source(Path::new(path)),
            "scanned path `{path}` disagrees with is_production_source"
        );
    }

    // Synthetic positive controls (including nested modules under `src/`).
    for accepted in [
        "crates/gateway-rules/rule-35-literal-decay/src/lib.rs",
        "crates/gateway-rules/rule-35-literal-decay/src/nested/submod.rs",
        "crates/gateway-rules/rule-99-future/src/lib.rs",
        "crates/qcore-verification/src/lib.rs",
        "crates/qcore-verification/src/nested/submod.rs",
        "compiler/src/lib.rs",
        "compiler/src/verifier_plugins/chunkio/memory_close.rs",
    ] {
        assert!(
            production_sources::is_production_source(Path::new(accepted)),
            "expected `{accepted}` to be classified as a production source"
        );
    }

    // Synthetic negative controls (fail-closed rejection).
    for rejected in [
        "crates/gateway-rules/src/lib.rs",
        "crates/gateway-rules/src/src/lib.rs",
        "crates/gateway-rules/tests/src/fixture.rs",
        "crates/gateway-rules/rule-35-literal-decay/tests/src/fixture.rs",
        "crates/gateway-rules/rule-35-literal-decay/examples/demo.rs",
        "crates/gateway-rules/rule-35-literal-decay/benches/bench.rs",
        "crates/gateway-rules/rule-35-literal-decay/build.rs",
        "crates/gateway-rules/rule-35-literal-decay/src/notes.md",
        "crates/gateway-rules/rule-35-literal-decay/src",
        "crates/qcore-verification/tests/src/fixture.rs",
        "crates/qcore-verification/examples/demo.rs",
        "crates/qcore-verification/build.rs",
        "crates/qcore-verification/src",
        "compiler/tests/smoke.rs",
        "compiler/examples/demo.rs",
        "compiler/src/notes.txt",
        "providers/quirin-provider-libc/src/lib.rs",
        "docs/src/lib.rs",
        "crates/../crates/qcore-verification/src/lib.rs",
    ] {
        assert!(
            !production_sources::is_production_source(Path::new(rejected)),
            "expected `{rejected}` to be rejected as a non-production path"
        );
    }
}

#[test]
fn composition_bounds_uses_shared_production_source_collector() {
    let source = std::fs::read_to_string(
        root().join("crates/qcore-verification/tests/composition_bounds.rs"),
    )
    .expect("readable composition_bounds.rs");
    assert!(
        source.contains("production_sources::collect_production_sources"),
        "composition_bounds.rs must use the shared production_sources collector"
    );
    assert!(
        !source.contains(".nth(1)"),
        "composition_bounds.rs must not regress to the legacy crates/*/src nth(1) filter"
    );
}
