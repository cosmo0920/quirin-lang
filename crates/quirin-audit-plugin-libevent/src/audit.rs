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

//! The process, path and text operations of the libevent preparation, each
//! where it reaches a prepared byte: running a command for its stripped
//! output or into a merged log, program lookup on `PATH`, path resolution,
//! the final `.`-suffix of a name, strict UTF-8 decoding with universal
//! newlines, and the CMake cache reader. `quirin-audit prepare` has the same
//! operations
//! (`crates/qcore-audit/src/prepare.rs`, card W44-QUIRIN-AUDIT-PREPARE).

use std::path::{Component, Path, PathBuf};

pub use quirin_audit_plugin::helpers::{
    file_digest as digest, logged_normalized as logged, which,
};

pub fn text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| format!("non-UTF-8 path {}", path.display()))
}

pub fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read(path)
        .map_err(|error| format!("{}: {error}", path.display()))
        .and_then(decode)
}

pub fn write_text(path: &Path, contents: &str) -> Result<(), String> {
    std::fs::write(path, contents).map_err(|error| format!("{}: {error}", path.display()))
}

/// Strict UTF-8 with universal newlines (`\r\n` and `\r` read as `\n`).
pub fn decode(bytes: Vec<u8>) -> Result<String, String> {
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    Ok(if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    })
}

/// Trim Unicode whitespace and the ASCII information separators U+001C–U+001F
/// from both ends.
pub fn strip_whitespace(text: &str) -> &str {
    text.trim_matches(|character: char| {
        character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
    })
}

/// Run a command to completion and return its standard output, decoded and
/// stripped; a nonzero exit is an error carrying its standard error. Standard
/// input is closed; none of the commands reads it.
pub fn capture(program: &str, arguments: &[&str]) -> Result<String, String> {
    let output = quirin_audit_plugin::helpers::captured(program, arguments, None)?;
    let normalized = if output.contains('\r') {
        output.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        output
    };
    Ok(strip_whitespace(&normalized).to_owned())
}

/// Resolve a path without requiring it to exist: symbolic links resolved for
/// the components that exist, the rest applied lexically, a relative path
/// against `base`.
pub fn resolve(path: &Path, base: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        base.join(path)
    };
    let mut resolved = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => resolved.push(component),
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                let candidate = resolved.join(name);
                resolved = candidate.canonicalize().unwrap_or(candidate);
            }
        }
    }
    resolved
}

/// The final component's last `.`-suffix, empty for a name that starts with
/// its only dot or ends with a dot.
#[must_use]
pub fn suffix(path: &Path) -> &str {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return "";
    };
    match name.rfind('.') {
        Some(index) if index > 0 && index < name.len() - 1 => &name[index..],
        _ => "",
    }
}

/// The `KEY=VALUE` entries of a CMake cache, comments (`#`, `//`) skipped;
/// the last value of a repeated key wins.
#[must_use]
pub fn cmake_cache(text: &str) -> Vec<(String, String)> {
    let mut values: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match values.iter_mut().find(|(name, _)| name == key) {
            Some((_, slot)) => value.clone_into(slot),
            None => values.push((key.to_owned(), value.to_owned())),
        }
    }
    values
}

/// The value of `key`, if present.
#[must_use]
pub fn lookup<'a>(values: &'a [(String, String)], key: &str) -> Option<&'a str> {
    values
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_is_the_final_dot_suffix() {
        assert_eq!(suffix(Path::new("/a/buffer.c")), ".c");
        assert_eq!(suffix(Path::new("/a/.c")), "");
        assert_eq!(suffix(Path::new("/a/x.")), "");
        assert_eq!(suffix(Path::new("/a/x.tar.c")), ".c");
        assert_eq!(suffix(Path::new("/a/x")), "");
    }

    #[test]
    fn the_cache_keeps_the_last_value_and_skips_comments() {
        let values = cmake_cache("# c\n//d=e\nA:STRING=1\nB=2\nA:STRING=3\nnoequals\n");
        assert_eq!(lookup(&values, "A:STRING"), Some("3"));
        assert_eq!(lookup(&values, "B"), Some("2"));
        assert_eq!(lookup(&values, "//d"), None);
    }

    #[test]
    fn strip_and_decode_normalise_text() {
        assert_eq!(
            strip_whitespace("\u{1c} clang version 21\n"),
            "clang version 21"
        );
        assert_eq!(decode(b"a\r\nb\rc".to_vec()).unwrap(), "a\nb\nc");
    }
}
