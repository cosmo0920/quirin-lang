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

//! Shared verified provider-package directory for conformance integration tests.
//!
//! Card GATE-THROUGHPUT: avoids rebuilding and re-checking the five provider
//! packages once per conformance test binary.
//!
//! 1. If `QCORE_PROVIDER_PACKAGES` is set, runs `providers/package.py verify-dir`
//!    against that directory (verifying every package with `package.py verify`
//!    and checking that `lock_sha256`, `rustc`, and `inputs_sha256` match the
//!    current source tree). Fails closed on any error; never falls back to
//!    building.
//! 2. Otherwise invokes `providers/package.py ensure-shared` to build once into
//!    `providers/target/conformance-packages/<inputs_sha256>` under an
//!    exclusive file lock, so concurrent or sequential test binaries reuse the
//!    same verified directory. Never writes under `build/`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Environment variable pointing at a prebuilt, verified provider packages
/// directory (as produced by `providers/package.py build --output <DIR>`).
pub const PROVIDER_PACKAGES_ENV: &str = "QCORE_PROVIDER_PACKAGES";

static VERIFIED_PACKAGES_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Absolute path to the `providers/` workspace root.
pub fn providers_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("conformance crate has a parent workspace directory")
        .to_path_buf()
}

/// Resolve and verify the provider packages directory without process-wide
/// caching. Exposed so unit tests can exercise fail-closed error paths
/// directly.
pub fn resolve_packages_dir(
    env_override: Option<&OsStr>,
    cache_dir: &Path,
) -> Result<PathBuf, String> {
    let root = providers_root();
    let package_py = root.join("package.py");
    if let Some(raw) = env_override {
        if raw.is_empty() {
            return Err(format!(
                "{PROVIDER_PACKAGES_ENV} is set but empty; refusing to fall back to building"
            ));
        }
        let dir = PathBuf::from(raw);
        let output = Command::new("python3")
            .arg(&package_py)
            .arg("verify-dir")
            .arg(&dir)
            .output()
            .map_err(|error| format!("failed to run package.py verify-dir: {error}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "{PROVIDER_PACKAGES_ENV} ({}) failed verification (refusing to fall back): {}",
                dir.display(),
                stderr.trim()
            ));
        }
        return Ok(dir);
    }

    let output = Command::new("python3")
        .arg(&package_py)
        .arg("ensure-shared")
        .arg("--cache-dir")
        .arg(cache_dir)
        .arg("--target-dir")
        .arg(root.join("target/conformance-artifacts"))
        .output()
        .map_err(|error| format!("failed to run package.py ensure-shared: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "package.py ensure-shared failed: {}",
            stderr.trim()
        ));
    }
    let stdout = String::from_utf8(output.stdout)
        .map_err(|error| format!("non-UTF-8 path from package.py ensure-shared: {error}"))?;
    let path = PathBuf::from(stdout.trim());
    if stdout.trim().is_empty() || !path.is_dir() {
        return Err(format!(
            "package.py ensure-shared did not return a directory: {:?}",
            stdout.trim()
        ));
    }
    Ok(path)
}

/// Return a verified provider packages directory, cached once per test binary
/// process. Panics fail-closed if `QCORE_PROVIDER_PACKAGES` is invalid/stale
/// or if the shared build fails.
pub fn verified_packages_dir() -> PathBuf {
    VERIFIED_PACKAGES_DIR
        .get_or_init(|| {
            let cache_dir = providers_root().join("target/conformance-packages");
            resolve_packages_dir(
                std::env::var_os(PROVIDER_PACKAGES_ENV).as_deref(),
                &cache_dir,
            )
            .unwrap_or_else(|error| panic!("{error}"))
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "qcore-shared-packages-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn empty_env_override_fails_closed_without_fallback() {
        let cache = temp_dir("empty-env-cache");
        std::fs::remove_dir(&cache).unwrap();
        let err = resolve_packages_dir(Some(OsStr::new("")), &cache)
            .expect_err("empty override must fail closed");
        assert!(err.contains("empty"), "unexpected error: {err}");
        assert!(
            !cache.exists(),
            "cache directory must not be created on override failure"
        );
    }

    #[test]
    fn missing_dir_override_fails_closed_without_fallback() {
        let base = temp_dir("missing-override");
        let missing = base.join("does-not-exist");
        let cache = base.join("unused-cache");
        let err = resolve_packages_dir(Some(missing.as_os_str()), &cache)
            .expect_err("missing override directory must fail closed");
        assert!(
            err.contains("failed verification"),
            "unexpected error: {err}"
        );
        assert!(
            !cache.exists(),
            "cache directory must not be created on override failure"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn directory_without_packages_json_fails_closed() {
        let base = temp_dir("no-index");
        let pkg_dir = base.join("empty-packages");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        let cache = base.join("unused-cache");
        let err = resolve_packages_dir(Some(pkg_dir.as_os_str()), &cache)
            .expect_err("directory without packages.json must fail closed");
        assert!(
            err.contains("failed verification"),
            "unexpected error: {err}"
        );
        assert!(!cache.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn stale_inputs_hash_fails_closed() {
        let base = temp_dir("stale-inputs");
        let pkg_dir = base.join("stale-packages");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        let root = providers_root();
        let lock_sha = Command::new("python3")
            .args([
                "-c",
                "import hashlib, pathlib, sys; print(hashlib.sha256(pathlib.Path(sys.argv[1]).read_bytes()).hexdigest())",
            ])
            .arg(root.join("Cargo.lock"))
            .output()
            .unwrap();
        assert!(lock_sha.status.success());
        let lock_sha = String::from_utf8(lock_sha.stdout).unwrap();
        let rustc = Command::new("rustc").arg("-vV").output().unwrap();
        assert!(rustc.status.success());
        let rustc = String::from_utf8(rustc.stdout).unwrap();
        let stale_index = serde_json::json!({
            "schema_version": 1,
            "protocol_version": 1,
            "evidence_versions": [1, 2],
            "semantic_profile": "per_package_declared_profiles",
            "artifacts": [],
            "rustc": rustc,
            "lock_sha256": lock_sha.trim(),
            "inputs_sha256": "0000000000000000000000000000000000000000000000000000000000000000"
        });
        std::fs::write(
            pkg_dir.join("packages.json"),
            serde_json::to_string_pretty(&stale_index).unwrap(),
        )
        .unwrap();
        let cache = base.join("unused-cache");
        let err = resolve_packages_dir(Some(pkg_dir.as_os_str()), &cache)
            .expect_err("stale inputs_sha256 must fail closed");
        assert!(
            err.contains("do not match current source tree"),
            "unexpected error: {err}"
        );
        assert!(!cache.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
