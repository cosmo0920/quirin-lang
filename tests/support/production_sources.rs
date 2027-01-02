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

//! Production-source path classification shared by repository census tests
//! (card `GATEWAY-RULES-PRODUCTION-SOURCE-SCANS`).
//!
//! Workspace production Rust sources live in three trees:
//!
//! - `crates/<package>/src/**/*.rs` (top-level workspace crates, where
//!   `<package> != "gateway-rules"`),
//! - `crates/gateway-rules/<package>/src/**/*.rs` (gateway rule packages
//!   introduced by `RULE35-PILOT`), and
//! - `compiler/src/**/*.rs`.
//!
//! Every other path (including `tests/`, `examples/`, `benches/`, `build.rs`,
//! non-`.rs` files, `providers/`, and paths with non-normal components) is
//! excluded fail-closed. Included with `#[path]`; this directory is not a test
//! target.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

fn normal_components(path: &Path) -> Option<Vec<&OsStr>> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part),
            _ => return None,
        }
    }
    Some(parts)
}

/// True iff `relative_to_crates` (a path stripped of `<repo>/crates/`) is a
/// production Rust source file: either `<package>/src/.../*.rs` for a
/// top-level crate (`<package> != "gateway-rules"`), or
/// `gateway-rules/<package>/src/.../*.rs` for a gateway rule package.
#[allow(dead_code)]
pub fn is_crates_production_source(relative_to_crates: &Path) -> bool {
    if relative_to_crates.extension().is_none_or(|ext| ext != "rs") {
        return false;
    }
    let Some(parts) = normal_components(relative_to_crates) else {
        return false;
    };
    match parts.as_slice() {
        [first, second, third, _, ..]
            if *first == "gateway-rules"
                && *second != "src"
                && *second != "tests"
                && *third == "src" =>
        {
            true
        }
        [first, second, _, ..] if *first != "gateway-rules" && *second == "src" => true,
        _ => false,
    }
}

/// True iff `relative_to_root` (a path stripped of `<repo>/`) is a production
/// Rust source file under `crates/*/src`, `crates/gateway-rules/*/src`, or
/// `compiler/src`.
#[allow(dead_code)]
pub fn is_production_source(relative_to_root: &Path) -> bool {
    if relative_to_root.extension().is_none_or(|ext| ext != "rs") {
        return false;
    }
    if let Ok(relative_to_crates) = relative_to_root.strip_prefix("crates") {
        return is_crates_production_source(relative_to_crates);
    }
    let Some(parts) = normal_components(relative_to_root) else {
        return false;
    };
    matches!(
        parts.as_slice(),
        [first, second, _, ..] if *first == "compiler" && *second == "src"
    )
}

/// Filters tracked files under `<root>/crates` and `<root>/compiler/src` down
/// to production `.rs` sources.
#[allow(dead_code)]
pub fn collect_production_sources(
    root: &Path,
    tracked_crates: impl IntoIterator<Item = PathBuf>,
    tracked_compiler_src: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let crates_root = root.join("crates");
    let compiler_src_root = root.join("compiler/src");
    tracked_crates
        .into_iter()
        .filter(|path| {
            path.strip_prefix(&crates_root)
                .is_ok_and(is_crates_production_source)
        })
        .chain(tracked_compiler_src.into_iter().filter(|path| {
            path.strip_prefix(&compiler_src_root)
                .ok()
                .and_then(normal_components)
                .is_some_and(|parts| !parts.is_empty())
                && path.extension().is_some_and(|ext| ext == "rs")
        }))
        .collect()
}
