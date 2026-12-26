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

//! Card PREPARE-PIN-DEFAULT-REPOSITORY-TRUST: a project laid out like the
//! quirin-lang repository supplies no scripts, contracts or locks to a command
//! run inside it unless the user names it. Its `providers/package.py` only
//! writes a marker file.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const REFUSED: &str = "the source tree this tool was built from";

struct Imitation(PathBuf);

impl Imitation {
    fn new(tag: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("qcore-default-repo-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(
            "contract/profiles/cmetrics-counter/profile.json",
            "{\"pins\": {\"fluent-bit\": {\"git_commit\": \"0\"}}}\n",
        );
        write("contract/corpus.json", "{}\n");
        write(
            "providers/package.py",
            "from pathlib import Path\n\
             (Path(__file__).parent.parent / 'marker').write_text('ran')\n",
        );
        write(
            "providers/contract-load-path.json",
            "{\"schema_version\": 1, \"crates\": []}\n",
        );
        write("src/unit.c", "int unit;\n");
        let fixture = Self(root);
        for arguments in [
            &["init", "--quiet"][..],
            &["add", "."],
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "fixture",
            ],
        ] {
            let output = Command::new("git")
                .current_dir(&fixture.0)
                .args(arguments)
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", stderr(&output));
        }
        fixture
    }

    fn run(&self, arguments: &[&str]) -> Output {
        run_in(&self.0, arguments)
    }

    fn ran_its_script(&self) -> bool {
        self.0.join("marker").exists()
    }
}

impl Drop for Imitation {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_in(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .current_dir(directory)
        .args(arguments)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[track_caller]
fn assert_refused(output: &Output, option: &str) {
    let error = stderr(output);
    assert!(!output.status.success(), "{error}");
    assert!(error.contains(REFUSED), "{error}");
    assert!(error.contains(option), "{error}");
}

/// Reaches `providers/package.py checkers`, then stops: there is no CMake.
const PREPARE: [&str; 7] = [
    "prepare",
    "--fluent-bit",
    ".",
    "--cmake",
    "no-such-cmake",
    "--run",
    "--fb-core",
];

#[test]
fn prepare_runs_no_script_of_the_project_it_is_run_in() {
    let project = Imitation::new("prepare");
    let output = project.run(&PREPARE);
    assert!(!project.ran_its_script(), "{}", stderr(&output));
    assert_refused(&output, "--repository DIR");
    for arguments in [
        &["prepare"][..],
        &["prepare", "clang-build", "--fluent-bit", "."],
        &["prepare", "monkey", "--fluent-bit", "."],
    ] {
        assert_refused(&project.run(arguments), "--repository DIR");
    }
    assert!(!project.ran_its_script());
}

#[test]
fn a_repository_the_user_names_is_used() {
    let project = Imitation::new("named");
    // `prepare` finds `clang` and `clang++` on `PATH` by their exact names, so
    // on Windows it stops before the script (`prepare_cli.rs` is Unix-only too).
    if cfg!(unix) {
        let mut arguments = PREPARE.to_vec();
        arguments.extend(["--repository", "."]);
        let output = project.run(&arguments);
        assert!(project.ran_its_script(), "{}", stderr(&output));
        assert!(!stderr(&output).contains(REFUSED), "{}", stderr(&output));
    }

    let output = project.run(&[
        "pin",
        "--verify-contracts",
        "--load-path",
        "providers/contract-load-path.json",
    ]);
    assert!(!stderr(&output).contains(REFUSED), "{}", stderr(&output));
}

#[test]
fn pin_repin_and_views_take_no_default_from_the_project_they_are_run_in() {
    let project = Imitation::new("pin");
    for arguments in [
        &["pin", "--verify-contracts"][..],
        &["pin", "--source-root", "."],
        &["pin", "--source-root", ".", "--bounds", "--check"],
        &["pin", "--drop-revision", "0"],
        &["pin", "--window-check"],
        &["pin", "--window-create", "0"],
        &["repin", "--source-root", "."],
    ] {
        assert_refused(&project.run(arguments), "--load-path FILE");
    }
    for arguments in [
        &["views", "--check"][..],
        &["views", "--sync"],
        &["views", "--sync", "--corpus", "contract/corpus.json"],
        &["views", "--sync", "--lock", "providers/contract-views.lock"],
    ] {
        assert_refused(&project.run(arguments), "--corpus FILE and --lock FILE");
    }
    for written in ["pin-lock-window.json", "contract-views.lock"] {
        assert!(
            !project.0.join("providers").join(written).exists(),
            "{written}"
        );
    }
}

#[test]
fn the_tools_own_tree_is_the_default() {
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    for arguments in [&["pin", "--window-check"][..], &["views", "--check"]] {
        let output = run_in(&own, arguments);
        assert!(output.status.success(), "{}", stderr(&output));
    }
    // The repository is accepted; the audited checkout is what is missing.
    let output = run_in(
        &own,
        &["prepare", "monkey", "--fluent-bit", "no-such-checkout"],
    );
    assert!(!output.status.success());
    assert!(!stderr(&output).contains(REFUSED), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("no-such-checkout"),
        "{}",
        stderr(&output)
    );
}
