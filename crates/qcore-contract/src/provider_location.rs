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

//! Where a `quirin-bounds-provider-*` or `quirin-parallel-provider-*`
//! directory comes from.
//!
//! Contracts are trusted input, so Cargo's registry cache, which holds any
//! crate a build ever downloaded, is read only for a crate the user names.
//! Nothing here lists the cache by prefix. A default local directory the
//! audited project may supply is likewise used only for a crate the user names.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::audited_project::{AuditedProject, SuppliedByProject, resolve};

/// Where a loaded provider was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderOrigin {
    /// A directory given on the command line or in a configuration.
    Named,
    /// A directory listed in the provider environment variable.
    Environment,
    /// A default local `providers/` directory.
    Local,
    /// Cargo's registry cache, for a crate the user named.
    Registry,
    /// Contract text compiled into this executable.
    BuiltIn,
}

impl ProviderOrigin {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Named => "named",
            Self::Environment => "environment",
            Self::Local => "local",
            Self::Registry => "registry",
            Self::BuiltIn => "built-in",
        }
    }
}

/// One provider an audit loads: its directory, version and origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatedProvider {
    pub path: PathBuf,
    /// `None` when the provider states no version.
    pub version: Option<String>,
    pub origin: ProviderOrigin,
}

impl LocatedProvider {
    fn directory(path: PathBuf, origin: ProviderOrigin) -> Self {
        Self {
            version: manifest_version(&path),
            path,
            origin,
        }
    }

    /// The provider's row in a JSON report.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "path": self.path.display().to_string(),
            "version": self.version,
            "origin": self.origin.as_str(),
        })
    }
}

impl fmt::Display for LocatedProvider {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "`{}` (version: {}, origin: {})",
            self.path.display(),
            self.version.as_deref().unwrap_or("not stated"),
            self.origin.as_str()
        )
    }
}

/// A default local directory that holds providers and is not used, because the
/// audited project may supply it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoredLocation {
    pub path: PathBuf,
    pub why: SuppliedByProject,
}

impl IgnoredLocation {
    /// The location's row in a JSON report.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "path": self.path.display().to_string(),
            "reason": self.why.reason(),
        })
    }
}

/// The places a provider is looked for. Tests build one from their own
/// directories; [`ProviderSearch::from_process`] reads the process.
#[derive(Clone, Debug, Default)]
pub struct ProviderSearch {
    /// Entries of the provider environment variable, empty ones dropped.
    pub environment: Vec<PathBuf>,
    /// Default local `providers/` directories, in order.
    pub local_roots: Vec<PathBuf>,
    /// `$CARGO_HOME/registry/src`.
    pub registry_src: Option<PathBuf>,
    /// What is audited: it supplies no default local root.
    pub audited: AuditedProject,
}

impl ProviderSearch {
    /// The environment variable `variable` and Cargo's cache, without any
    /// local root.
    #[must_use]
    pub fn from_process(variable: &str) -> Self {
        let cargo_home = std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(|home| PathBuf::from(home).join(".cargo"))
            });
        Self {
            environment: std::env::var_os(variable)
                .map(|value| {
                    std::env::split_paths(&value)
                        .filter(|path| !path.as_os_str().is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            local_roots: Vec::new(),
            registry_src: cargo_home.map(|home| home.join("registry").join("src")),
            audited: AuditedProject::default(),
        }
    }

    /// Add the default local roots: `providers/` in the working directory, in
    /// the executable's ancestors and in the source tree this was built from.
    #[must_use]
    pub fn with_default_local_roots(mut self) -> Self {
        if let Ok(cwd) = std::env::current_dir() {
            self.local_roots.push(cwd.join("providers"));
        }
        if let Ok(exe) = std::env::current_exe() {
            for ancestor in exe.ancestors().skip(1).take(4) {
                self.local_roots.push(ancestor.join("providers"));
            }
        }
        self.local_roots.push(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("providers"),
        );
        self
    }

    /// Find the provider `selector` names: a directory, or a crate name with or
    /// without `prefix`, looked for in the environment variable's directories,
    /// the local roots and then Cargo's cache.
    ///
    /// # Errors
    ///
    /// The selector names two different providers; the message spells both.
    pub fn locate(&self, prefix: &str, selector: &Path) -> Result<Option<LocatedProvider>, String> {
        if selector.is_dir() {
            self.refuse_two_meanings(prefix, selector, selector)?;
            return Ok(Some(LocatedProvider::directory(
                selector.to_path_buf(),
                ProviderOrigin::Named,
            )));
        }
        match provider_name(selector) {
            Some(name) => self.named_crate(prefix, name),
            None => Ok(None),
        }
    }

    /// Refuse the bare name `name` when it is both `directory` and another
    /// known crate.
    ///
    /// # Errors
    ///
    /// It is both; the message spells both.
    pub fn refuse_two_meanings(
        &self,
        prefix: &str,
        name: &Path,
        directory: &Path,
    ) -> Result<(), String> {
        let Some(bare) = provider_name(name).filter(|_| directory.is_dir()) else {
            return Ok(());
        };
        match self.named_crate(prefix, bare)? {
            Some(known) if resolve(&known.path) != resolve(directory) => Err(two_meanings(
                bare,
                directory,
                &known.path.display().to_string(),
            )),
            _ => Ok(()),
        }
    }

    /// The crate `name`, with or without `prefix`.
    fn named_crate(&self, prefix: &str, name: &str) -> Result<Option<LocatedProvider>, String> {
        let crate_name = if name.starts_with(prefix) {
            name.to_owned()
        } else {
            format!("{prefix}{name}")
        };
        if let Some(path) = self.environment.iter().find(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .is_some_and(|last| last == crate_name.as_str() || last == name)
        }) {
            return Ok(Some(LocatedProvider::directory(
                path.clone(),
                ProviderOrigin::Environment,
            )));
        }
        let mut local = self
            .local_roots
            .iter()
            .map(|root| root.join(&crate_name))
            .filter(|path| path.is_dir());
        let Some(first) = local.next() else {
            return self.registry_crate(&crate_name);
        };
        // The name is enough for a crate only the audited project has; it does
        // not choose the project's copy over another.
        if self.audited.supplies(&first).is_some() {
            let other = match local.find(|path| resolve(path) != resolve(&first)) {
                Some(path) => Some(path),
                None => self.registry_crate(&crate_name)?.map(|found| found.path),
            };
            if let Some(other) = other {
                return Err(format!(
                    "provider `{name}` is both `{}`, which the audited project may supply, and `{}`; name one by its directory",
                    first.display(),
                    other.display()
                ));
            }
        }
        Ok(Some(LocatedProvider::directory(
            first,
            ProviderOrigin::Local,
        )))
    }

    /// Every `<prefix>*` directory of the first local root that has one the
    /// audited project does not supply.
    #[must_use]
    pub fn local_defaults(&self, prefix: &str) -> Vec<LocatedProvider> {
        self.scan_local_roots(prefix).0
    }

    /// The local directories [`ProviderSearch::local_defaults`] passed over
    /// because the audited project may supply them. Empty when a provider is
    /// `named` or in the environment variable: the defaults are not read then.
    #[must_use]
    pub fn ignored_defaults(&self, prefix: &str, named: &[PathBuf]) -> Vec<IgnoredLocation> {
        if named.is_empty() && self.environment.is_empty() {
            self.scan_local_roots(prefix).1
        } else {
            Vec::new()
        }
    }

    fn scan_local_roots(&self, prefix: &str) -> (Vec<LocatedProvider>, Vec<IgnoredLocation>) {
        let mut ignored: Vec<IgnoredLocation> = Vec::new();
        for root in &self.local_roots {
            let Ok(entries) = std::fs::read_dir(root) else {
                continue;
            };
            let mut paths: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.is_dir()
                        && path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.starts_with(prefix))
                })
                .collect();
            paths.sort();
            if paths.is_empty() {
                continue;
            }
            // The root itself, then a crate linked into it from the project.
            let mut ignore = |path: &Path| {
                let Some(why) = self.audited.supplies(path) else {
                    return false;
                };
                if !ignored
                    .iter()
                    .any(|seen| resolve(&seen.path) == resolve(path))
                {
                    ignored.push(IgnoredLocation {
                        path: path.to_path_buf(),
                        why,
                    });
                }
                true
            };
            if ignore(root) {
                continue;
            }
            paths.retain(|path| !ignore(path));
            if !paths.is_empty() {
                let used = paths
                    .into_iter()
                    .map(|path| LocatedProvider::directory(path, ProviderOrigin::Local))
                    .collect();
                return (used, ignored);
            }
        }
        (Vec::new(), ignored)
    }

    /// The newest cached release of exactly `crate_name`, which only one
    /// registry may have: another registry's crate is another crate.
    fn registry_crate(&self, crate_name: &str) -> Result<Option<LocatedProvider>, String> {
        let Some(registries) = self
            .registry_src
            .as_ref()
            .and_then(|cache| std::fs::read_dir(cache).ok())
        else {
            return Ok(None);
        };
        let mut found: Vec<_> = registries
            .filter_map(Result::ok)
            .filter_map(|registry| std::fs::read_dir(registry.path()).ok())
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                let version = path
                    .file_name()?
                    .to_str()?
                    .strip_prefix(crate_name)?
                    .strip_prefix('-')?
                    .to_owned();
                let order = release_order(&version)?;
                path.is_dir().then_some((order, path, version))
            })
            .collect();
        found.sort();
        let Some((_, path, version)) = found.pop() else {
            return Ok(None);
        };
        if let Some((_, other, _)) = found
            .iter()
            .rev()
            .find(|(_, other, _)| other.parent() != path.parent())
        {
            return Err(format!(
                "provider crate `{crate_name}` is cached from two registries, `{}` and `{}`; name one by its directory",
                path.display(),
                other.display()
            ));
        }
        Ok(Some(LocatedProvider {
            path,
            version: Some(version),
            origin: ProviderOrigin::Registry,
        }))
    }
}

/// The refusal of a bare name that is both a directory and the crate a user
/// would spell `known`.
pub(crate) fn two_meanings(name: &str, directory: &Path, known: &str) -> String {
    let directory = if directory.is_absolute() {
        directory.display().to_string()
    } else {
        format!("./{}", directory.display())
    };
    format!(
        "provider `{name}` is both a directory and a known provider; name the directory as `{directory}` or the provider as `{known}`"
    )
}

/// `selector` as a crate name, or `None` when it can only be a path (it has a
/// separator of either platform, a drive or a dot).
#[must_use]
pub fn provider_name(selector: &Path) -> Option<&str> {
    selector.to_str().filter(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    })
}

/// The order of a release `MAJOR.MINOR.PATCH[+BUILD]`. `None` for anything
/// else, so `<name>-extra-1.0.0` is not a version of `<name>`, and a
/// pre-release is used only by naming its directory.
fn release_order(version: &str) -> Option<[u64; 3]> {
    let core = version.split('+').next()?;
    let numbers = core
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    numbers.try_into().ok()
}

/// The `version = "..."` of the `[package]` table of `<dir>/Cargo.toml`, for
/// display only.
fn manifest_version(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let value = text
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[package]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            line.strip_prefix("version")?
                .trim_start()
                .strip_prefix('=')?
                .trim_start()
                .strip_prefix('"')
        })?;
    Some(value.split('"').next()?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_either_platform_is_not_a_crate_name() {
        for name in ["libc", "fluent-bit", "quirin-bounds-provider-libc"] {
            assert_eq!(provider_name(Path::new(name)), Some(name));
        }
        for path in [
            "",
            ".",
            "../libc",
            "vendor/quirin-bounds-provider-libc",
            r"vendor\quirin-bounds-provider-libc",
            r"C:\cargo\quirin-bounds-provider-libc",
            "C:libc",
            "quirin-bounds-provider-libc-0.1.0",
        ] {
            assert_eq!(provider_name(Path::new(path)), None, "{path}");
        }
    }

    #[test]
    fn only_a_release_of_the_exact_crate_has_an_order() {
        assert_eq!(release_order("1.2.3"), Some([1, 2, 3]));
        assert_eq!(release_order("1.2.3+windows"), Some([1, 2, 3]));
        assert!(release_order("0.10.0") > release_order("0.9.9"));
        for other in ["", "1.2", "1.2.3.4", "1.2.3-rc.1", "extra-1.2.3", "2-0.1.0"] {
            assert_eq!(release_order(other), None, "{other}");
        }
    }
}
