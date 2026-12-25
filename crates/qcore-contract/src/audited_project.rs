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

//! Which directories an audited project supplies.
//!
//! Contracts are trusted input, so a default location (one nobody named) must
//! not lie inside the project being audited. [`AuditedProject`] says what that
//! project is; a location it cannot place outside the project is refused.
//!
//! The one exception is `providers/` of the source tree this tool was built
//! from: those contracts are the tool's own, wherever the audited sources are.

use std::path::{Component, Path, PathBuf};

/// Why a default location is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuppliedByProject {
    /// It is in the project, or the directory that holds it holds the sources.
    Inside,
    /// Nothing marks where the project ends.
    ExtentUnknown,
}

impl SuppliedByProject {
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Inside => "it is in the audited project",
            Self::ExtentUnknown => {
                "it may be in the audited project, whose top no `.git` above its sources marks"
            }
        }
    }
}

/// The project an audit reads. The default value knows nothing about it, so
/// only the tool's own `providers/` is outside it.
#[derive(Clone, Debug)]
pub struct AuditedProject {
    /// Directories of the audited sources, as spelled and resolved.
    sources: Vec<PathBuf>,
    /// Tops of the project, and build directories.
    roots: Vec<PathBuf>,
    /// Every source has a known top.
    bounded: bool,
    /// The tool's own `providers/`, resolved.
    own: Option<PathBuf>,
}

impl Default for AuditedProject {
    fn default() -> Self {
        Self::of_sources([], [])
    }
}

impl AuditedProject {
    /// The project whose top the user states (`current --checkout`).
    #[must_use]
    pub fn checkout(directory: &Path) -> Self {
        let mut project = Self::of_sources([directory], []);
        project.roots.extend(spellings(directory));
        project.bounded = true;
        project
    }

    /// The project of `sources` (files or directories), built in `builds`. Its
    /// top is the directory above a source that holds a `.git` directory; a
    /// `.git` file (a submodule or a linked worktree) is a top too, and the
    /// search goes on above it.
    #[must_use]
    pub fn of_sources<'a>(
        sources: impl IntoIterator<Item = &'a Path>,
        builds: impl IntoIterator<Item = &'a Path>,
    ) -> Self {
        let mut directories = std::collections::BTreeSet::new();
        // The resolved directories, each of which needs a top.
        let mut resolved = std::collections::BTreeSet::new();
        for source in sources {
            let file = !source.is_dir();
            for (index, mut path) in spellings(source).into_iter().enumerate() {
                if file {
                    path.pop();
                }
                if index == 0 {
                    resolved.insert(path.clone());
                }
                directories.insert(path);
            }
        }
        let mut roots = std::collections::BTreeSet::new();
        let mut bounded = !resolved.is_empty();
        for directory in &directories {
            let top = checkout_top(directory);
            bounded &= top.is_some() || !resolved.contains(directory);
            roots.extend(top);
        }
        for build in builds {
            if !build.as_os_str().is_empty() {
                roots.extend(spellings(build));
            }
        }
        Self {
            sources: directories.into_iter().collect(),
            roots: roots.into_iter().collect(),
            bounded,
            own: own_providers(),
        }
    }

    /// Whether the project may supply the default location `directory`.
    #[must_use]
    pub fn supplies(&self, directory: &Path) -> Option<SuppliedByProject> {
        let spelled = spellings(directory);
        if self
            .own
            .as_deref()
            .is_some_and(|own| spelled.first().is_some_and(|path| within(path, own)))
        {
            return None;
        }
        let inside = spelled.iter().any(|path| {
            self.roots.iter().any(|root| within(path, root))
                || path
                    .parent()
                    .is_some_and(|holder| self.sources.iter().any(|source| within(source, holder)))
        });
        if inside {
            Some(SuppliedByProject::Inside)
        } else {
            (!self.bounded).then_some(SuppliedByProject::ExtentUnknown)
        }
    }
}

/// `providers/` of the source tree this was built from, while that tree is
/// still there.
fn own_providers() -> Option<PathBuf> {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    package
        .join("src")
        .join("provider_location.rs")
        .is_file()
        .then(|| resolve(&package.join("..").join("..").join("providers")))
}

fn checkout_top(directory: &Path) -> Option<PathBuf> {
    let mut top = None;
    for ancestor in directory.ancestors() {
        let marker = ancestor.join(".git");
        if marker.is_dir() {
            return Some(ancestor.to_path_buf());
        }
        if marker.is_file() {
            top = Some(ancestor.to_path_buf());
        }
    }
    top
}

/// `path` resolved, then as spelled when that differs: a link in the project
/// to a place outside it is still the project's choice.
fn spellings(path: &Path) -> Vec<PathBuf> {
    let resolved = resolve(path);
    let spelled = lexical(path);
    if spelled == resolved {
        vec![resolved]
    } else {
        vec![resolved, spelled]
    }
}

/// `path` with its links resolved as far as it exists.
pub(crate) fn resolve(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    for ancestor in absolute.ancestors() {
        if let Ok(resolved) = ancestor.canonicalize() {
            let rest = absolute.strip_prefix(ancestor).unwrap_or(Path::new(""));
            return lexical(&resolved.join(rest));
        }
    }
    lexical(&absolute)
}

fn lexical(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

fn within(path: &Path, directory: &Path) -> bool {
    text_within(
        &path.to_string_lossy(),
        &directory.to_string_lossy(),
        cfg!(windows),
        cfg!(any(windows, target_os = "macos")),
    )
}

/// Whether the absolute `path` is `directory` or below it, whole components
/// only. `windows` admits either separator and the `\\?\` forms; `fold`
/// ignores case. Two names that a case-sensitive volume keeps apart then
/// compare equal, which only refuses more.
fn text_within(path: &str, directory: &str, windows: bool, fold: bool) -> bool {
    let normal = |text: &str| {
        let mut text = text.to_owned();
        if windows {
            text = text.replace('\\', "/");
            if let Some(share) = text.strip_prefix("//?/UNC/") {
                text = format!("//{share}");
            } else if let Some(rest) = text.strip_prefix("//?/") {
                text = rest.to_owned();
            }
        }
        if fold {
            text = text.to_lowercase();
        }
        text.trim_end_matches('/').to_owned()
    };
    let (path, directory) = (normal(path), normal(directory));
    path.strip_prefix(directory.as_str())
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_spellings_of_one_directory_compare_equal() {
        let inside = |path: &str, directory: &str| text_within(path, directory, true, true);
        for path in [
            r"C:\work\Project\providers",
            r"c:\WORK\project\providers",
            "C:/work/project/providers",
            r"\\?\C:\work\project\providers",
            r"C:\work\project",
            r"C:\work\project\",
        ] {
            assert!(inside(path, r"C:\work\project"), "{path}");
            assert!(inside(path, r"\\?\c:\work\project\"), "{path}");
        }
        for path in [
            r"D:\work\project\providers",
            r"C:\work\project2\providers",
            r"C:\work\providers",
        ] {
            assert!(!inside(path, r"C:\work\project"), "{path}");
        }
        assert!(inside(r"\\?\UNC\host\share\p\providers", r"\\Host\share\p"));
        assert!(inside(r"C:\providers", r"C:\"));
    }

    #[test]
    fn unix_names_compare_exactly() {
        assert!(text_within("/a/b/c", "/a/b", false, false));
        assert!(text_within("/a", "/", false, false));
        assert!(!text_within("/a/B/c", "/a/b", false, false));
        assert!(!text_within("/a/bc", "/a/b", false, false));
        assert!(!text_within(r"/a\b", "/a", false, false));
    }

    #[test]
    fn an_unknown_project_leaves_only_the_tools_own_tree() {
        let elsewhere = std::env::temp_dir().join("providers");
        assert_eq!(
            AuditedProject::default().supplies(&elsewhere),
            Some(SuppliedByProject::ExtentUnknown)
        );
        let own = own_providers().unwrap();
        assert_eq!(AuditedProject::default().supplies(&own), None);
        let project = AuditedProject::of_sources([], []);
        assert_eq!(project.supplies(&own), None);
        assert_eq!(
            project.supplies(&elsewhere),
            Some(SuppliedByProject::ExtentUnknown)
        );
        // Its own tree even as the stated checkout; only `providers/` of it.
        let project = AuditedProject::checkout(own.parent().unwrap());
        assert_eq!(project.supplies(&own.join("x")), None);
        assert_eq!(
            project.supplies(&own.parent().unwrap().join("crates")),
            Some(SuppliedByProject::Inside)
        );
    }
}
