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

//! The quirin-lang source tree a tool was built from.
//!
//! `quirin-audit` and its plugins read profiles and contracts from a
//! quirin-lang repository and run its scripts. A command that is given no
//! repository takes the working directory only when that is the tool's own
//! source tree or another checkout of the same Git repository. Any other
//! directory may belong to the project being audited, so the user names it.

use std::fs;
use std::path::{Path, PathBuf};

/// Accept `directory`, which nobody named, as the quirin-lang repository.
///
/// # Errors
///
/// It is not a checkout of the repository this was built from; the message
/// says how to name it, with `option`.
pub fn accept_default(directory: &Path, option: &str) -> Result<(), String> {
    accept(&source_tree(), directory, option)
}

/// The source tree this was built from, whether or not it is still there.
fn source_tree() -> PathBuf {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tree = package.ancestors().nth(2).unwrap_or(package);
    tree.to_path_buf()
}

fn accept(tree: &Path, directory: &Path, option: &str) -> Result<(), String> {
    let gone = !tree.join(THIS_FILE).is_file();
    if !gone && is_checkout_of(tree, directory) {
        return Ok(());
    }
    Err(format!(
        "the working directory {} is not used as the quirin-lang repository: it is not the source \
         tree this tool was built from ({}{}), so its contracts and scripts may be those of an \
         audited project; to trust it, name it with {option}",
        directory.display(),
        tree.display(),
        if gone { ", which is gone" } else { "" },
    ))
}

/// Tells the source tree from whatever else is at its path later.
const THIS_FILE: &str = "crates/quirin-audit-plugin/src/tool_checkout.rs";

/// Whether `directory` is `tree`, or the main or a linked worktree of the
/// repository `tree` is a checkout of. That repository decides: a `.git` file
/// in `directory` alone proves nothing, because any project can write one.
fn is_checkout_of(tree: &Path, directory: &Path) -> bool {
    if same(tree, directory) {
        return true;
    }
    let Some(common) = common_directory(tree) else {
        return false;
    };
    let marker = directory.join(".git");
    if marker.is_dir() {
        // The main worktree holds the Git directory itself, not a link to it.
        let holder = common.canonicalize().ok();
        let holder = holder.as_deref().and_then(Path::parent);
        return same(&marker, &common) && holder.is_some_and(|main| same(main, directory));
    }
    let Some(administrative) = pointed_to(&marker) else {
        return false;
    };
    fs::read_dir(common.join("worktrees"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|entry| same(entry, &administrative))
        .any(|entry| {
            // `gitdir` is the path of the worktree's `.git` file.
            path_in(&entry.join("gitdir"), "")
                .is_some_and(|file| file.parent().is_some_and(|tree| same(tree, directory)))
        })
}

/// The Git directory the worktrees of `tree`'s repository share.
fn common_directory(tree: &Path) -> Option<PathBuf> {
    let marker = tree.join(".git");
    if marker.is_dir() {
        return Some(marker);
    }
    let administrative = pointed_to(&marker)?;
    Some(path_in(&administrative.join("commondir"), "").unwrap_or(administrative))
}

/// The directory a `.git` file names.
fn pointed_to(marker: &Path) -> Option<PathBuf> {
    path_in(marker, "gitdir:")
}

/// The path `file` holds after `prefix`, relative to the file's directory.
fn path_in(file: &Path, prefix: &str) -> Option<PathBuf> {
    let text = fs::read_to_string(file).ok()?;
    let path = text.strip_prefix(prefix)?.trim();
    (!path.is_empty()).then(|| file.parent().map(|at| at.join(path)))?
}

/// Whether both exist and are one directory. Resolving gives a directory one
/// spelling, whatever links, letter case (Windows, macOS), separators or
/// `\\?\` prefix the paths were written with.
fn same(left: &Path, right: &Path) -> bool {
    matches!((left.canonicalize(), right.canonicalize()), (Ok(left), Ok(right)) if left == right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// `tool` is a repository that holds this file, `linked` its worktree.
    struct Trees(PathBuf);

    impl Trees {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("quirin-tool-checkout-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let trees = Self(root);
            let file = trees.at("tool").join(THIS_FILE);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
            trees.git(&["init", "--quiet"]);
            trees.git(&["add", "."]);
            trees.git(&[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "fixture",
            ]);
            trees.git(&["worktree", "add", "--quiet", "--detach", "../linked"]);
            trees
        }

        fn at(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }

        fn git(&self, arguments: &[&str]) {
            let output = Command::new("git")
                .current_dir(self.at("tool"))
                .args(arguments)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        fn accepts(&self, tree: &str, directory: &str) -> bool {
            accept(&self.at(tree), &self.at(directory), "--repository DIR").is_ok()
        }
    }

    impl Drop for Trees {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn every_checkout_of_the_tools_repository_is_its_own() {
        let trees = Trees::new("own");
        trees.git(&["worktree", "add", "--quiet", "--detach", "../second"]);
        for tree in ["tool", "linked"] {
            for directory in ["tool", "linked", "second", "tool/../linked"] {
                assert!(trees.accepts(tree, directory), "{tree} {directory}");
            }
            // The repository is a whole checkout, not a directory in one.
            assert!(!trees.accepts(tree, "tool/crates"));
        }
        // Git can write the links between them as relative paths.
        let entry = trees.at("tool/.git/worktrees/linked");
        fs::write(
            trees.at("linked/.git"),
            "gitdir: ../tool/.git/worktrees/linked\n",
        )
        .unwrap();
        fs::write(entry.join("gitdir"), "../../../../linked/.git\n").unwrap();
        assert!(trees.accepts("tool", "linked"));
        assert!(trees.accepts("linked", "tool"));
    }

    #[test]
    fn a_project_cannot_claim_to_be_a_checkout_of_the_tool() {
        let trees = Trees::new("claim");
        let project = trees.at("project");
        fs::create_dir_all(project.join("crates")).unwrap();
        assert!(!trees.accepts("tool", "project"));
        for target in ["tool/.git", "tool/.git/worktrees/linked"] {
            let text = format!("gitdir: {}\n", trees.at(target).display());
            fs::write(project.join(".git"), text).unwrap();
            assert!(!trees.accepts("tool", "project"), "{target}");
            assert!(!trees.accepts("linked", "project"), "{target}");
        }
        // A path the repository still lists, now held by something else.
        fs::remove_file(trees.at("linked/.git")).unwrap();
        assert!(!trees.accepts("tool", "linked"));
        fs::create_dir(trees.at("linked/.git")).unwrap();
        assert!(!trees.accepts("tool", "linked"));
    }

    #[test]
    fn a_tool_whose_source_tree_is_gone_has_no_default() {
        let trees = Trees::new("gone");
        fs::remove_file(trees.at("tool").join(THIS_FILE)).unwrap();
        for directory in ["tool", "linked"] {
            let error =
                accept(&trees.at("tool"), &trees.at(directory), "--repository DIR").unwrap_err();
            assert!(error.contains("which is gone"), "{error}");
            assert!(error.contains("--repository DIR"), "{error}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_tools_tree_is_that_tree_and_a_link_elsewhere_is_not() {
        let trees = Trees::new("link");
        let link = |target: &str, name: &str| {
            std::os::unix::fs::symlink(trees.at(target), trees.at(name)).unwrap();
        };
        link("tool", "alias");
        assert!(trees.accepts("tool", "alias"));
        assert!(trees.accepts("alias", "linked"));
        fs::create_dir(trees.at("project")).unwrap();
        link("project", "other");
        assert!(!trees.accepts("tool", "other"));
        // The tool's Git directory linked into a project: another tree.
        link("tool/.git", "project/.git");
        assert!(!trees.accepts("tool", "project"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_spellings_of_the_tree_are_one_tree() {
        let trees = Trees::new("windows");
        let tree = trees.at("tool");
        let text = tree.to_str().unwrap();
        for spelling in [
            text.to_uppercase(),
            text.replace('\\', "/"),
            format!(r"\\?\{text}"),
        ] {
            assert!(
                accept(&tree, Path::new(&spelling), "--repository DIR").is_ok(),
                "{spelling}"
            );
        }
    }
}
