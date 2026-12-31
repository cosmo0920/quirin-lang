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

//! Shared process, `PATH` lookup and file-digest helpers for external
//! `quirin-audit` subcommand plugins (card W48-PLUGIN-SDK-SHARED-HELPERS).
//!
//! Every child process closes standard input (`Stdio::null()`), so a plugin
//! never competes with its child for the JSON request stream, and never lets a
//! child's output leak onto the plugin's JSON response channel.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// SHA-256 hex digest of a file's bytes.
///
/// # Errors
///
/// An unreadable file (`<path>: <error>`).
pub fn file_digest(path: &Path) -> Result<String, String> {
    fs::read(path)
        .map(|bytes| qcore_schemas::sha256_hex(&bytes))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Find a program: a name with a path separator is checked as given; otherwise
/// the first executable, non-directory entry of `PATH` (duplicates skipped),
/// spelled as the directory joined with the name. Falls back to `/bin:/usr/bin`
/// when `PATH` is unset.
#[must_use]
pub fn which(name: &str) -> Option<String> {
    let search: OsString = std::env::var_os("PATH").unwrap_or_else(|| "/bin:/usr/bin".into());
    which_in(name, &search)
}

fn which_in(name: &str, search: &OsStr) -> Option<String> {
    let usable = |path: &Path| path.exists() && executable(path) && !path.is_dir();
    if name.chars().any(std::path::is_separator) {
        return usable(Path::new(name)).then(|| name.to_owned());
    }
    if search.is_empty() {
        return None;
    }
    let mut seen = BTreeSet::new();
    for directory in std::env::split_paths(search) {
        if !seen.insert(directory.clone()) {
            continue;
        }
        let candidate = directory.join(name);
        if usable(&candidate) {
            return candidate.to_str().map(str::to_owned);
        }
    }
    None
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(path: &Path) -> bool {
    path.is_file()
}

/// Run `program` with closed standard input and return its standard output as
/// strict UTF-8; a spawn failure or nonzero exit is an error carrying the
/// command, exit status and trimmed standard error.
///
/// # Errors
///
/// A spawn failure, a nonzero exit, or non-UTF-8 standard output.
pub fn captured(
    program: &str,
    arguments: &[&str],
    directory: Option<&Path>,
) -> Result<String, String> {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null());
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    let output = command
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "`{program} {}` failed ({}): {}",
            arguments.join(" "),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("{program}: {error}"))
}

/// Run `program` with standard output and error redirected to a newly created
/// `log` file; a nonzero exit is an error pointing to `log`.
///
/// # Errors
///
/// An unwritable log, a spawn failure, or a nonzero exit.
pub fn logged(
    program: &str,
    arguments: &[&str],
    directory: Option<&Path>,
    environment: &[(&str, &str)],
    log: &Path,
) -> Result<(), String> {
    let file = fs::File::create(log).map_err(|error| format!("{}: {error}", log.display()))?;
    let error_file = file
        .try_clone()
        .map_err(|error| format!("{}: {error}", log.display()))?;
    let mut command = Command::new(program);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(error_file);
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    for (name, value) in environment {
        command.env(name, value);
    }
    let status = command
        .status()
        .map_err(|error| format!("{program}: {error}"))?;
    if !status.success() {
        return Err(format!(
            "{program} {} failed ({status}); see {}",
            arguments.join(" "),
            log.display()
        ));
    }
    Ok(())
}

/// Run `command` with its standard output and error appended to `log`. Returns
/// its exit code (`-1` for a signal) without failing on a nonzero exit.
///
/// # Errors
///
/// A spawn failure or an unopenable log.
pub fn logged_append(command: &mut Command, log: &Path) -> Result<i32, String> {
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|error| format!("{}: {error}", log.display()))?;
    let error_file = file
        .try_clone()
        .map_err(|error| format!("{}: {error}", log.display()))?;
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(error_file))
        .status()
        .map_err(|error| format!("{:?}: {error}", command.get_program()))?;
    Ok(status.code().unwrap_or(-1))
}

/// Run `command` with standard output and error merged through one pipe into
/// `log`, decoded as strict UTF-8 with universal newlines (`\r\n` and `\r`
/// written as `\n`) whatever the exit status; a nonzero exit is then an error.
///
/// # Errors
///
/// An empty command, a pipe or spawn failure, non-UTF-8 output, an unwritable
/// log, or a nonzero exit.
pub fn logged_normalized(command: &[String], log: &Path) -> Result<(), String> {
    let Some((program, arguments)) = command.split_first() else {
        return Err("empty command".into());
    };
    let (mut reader, writer) = std::io::pipe().map_err(|error| error.to_string())?;
    let error_writer = writer.try_clone().map_err(|error| error.to_string())?;
    let mut child = {
        // The command owns both write ends; it is dropped once the child holds
        // them, so the read below ends with the child's output.
        let mut process = Command::new(program);
        process
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(writer)
            .stderr(error_writer);
        process
            .spawn()
            .map_err(|error| format!("{program}: {error}"))?
    };
    let mut bytes = Vec::new();
    let read = reader.read_to_end(&mut bytes);
    let status = child.wait().map_err(|error| error.to_string())?;
    read.map_err(|error| error.to_string())?;
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    let normalized = if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    };
    fs::write(log, normalized).map_err(|error| format!("{}: {error}", log.display()))?;
    if !status.success() {
        let code = status
            .code()
            .map_or_else(|| status.to_string(), |code| code.to_string());
        return Err(format!("command failed ({code}); see {}", log.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "quirin-audit-plugin-helpers-{tag}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    fn make_executable(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn file_digest_matches_known_sha256_vectors_and_reports_missing_file() {
        let scratch = Scratch::new("digest");
        let empty = scratch.path("empty");
        fs::write(&empty, b"").unwrap();
        assert_eq!(
            file_digest(&empty).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let abc = scratch.path("abc");
        fs::write(&abc, b"abc").unwrap();
        assert_eq!(
            file_digest(&abc).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let missing = scratch.path("does-not-exist");
        let error = file_digest(&missing).unwrap_err();
        assert!(
            error.contains(&missing.display().to_string()),
            "missing file error should name path: {error}"
        );
    }

    #[test]
    fn which_resolves_executables_and_skips_directories_and_non_executables() {
        let scratch = Scratch::new("which");
        let dir_a = scratch.path("a");
        let dir_b = scratch.path("b");
        fs::create_dir_all(dir_a.join("tool")).unwrap();
        fs::create_dir_all(&dir_b).unwrap();

        let non_exec = dir_a.join("plain");
        fs::write(&non_exec, "#!/bin/sh\n").unwrap();

        let exec_tool = dir_b.join("tool");
        fs::write(&exec_tool, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        make_executable(&exec_tool);

        let search = std::env::join_paths([&dir_a, &dir_a, &dir_b]).unwrap();
        // Skips the directory `a/tool` and finds `b/tool`.
        assert_eq!(
            which_in("tool", &search).as_deref(),
            Some(exec_tool.to_str().unwrap())
        );
        // Missing entry returns None, as does an empty search path.
        assert_eq!(which_in("no-such-tool-xyz", &search), None);
        assert_eq!(which_in("tool", OsStr::new("")), None);
        // Explicit path with separator.
        assert_eq!(
            which(exec_tool.to_str().unwrap()).as_deref(),
            Some(exec_tool.to_str().unwrap())
        );
        assert_eq!(which(dir_a.join("tool").to_str().unwrap()), None);
        assert_eq!(which(scratch.path("missing/tool").to_str().unwrap()), None);
        #[cfg(unix)]
        {
            assert_eq!(which_in("plain", &search), None);
            assert_eq!(which(non_exec.to_str().unwrap()), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn captured_returns_stdout_and_fails_on_nonzero_exit() {
        let scratch = Scratch::new("captured");
        let out = captured("sh", &["-c", "printf 'hello world\\n'"], Some(&scratch.0)).unwrap();
        assert_eq!(out, "hello world\n");

        let pwd = captured("pwd", &[], Some(&scratch.0)).unwrap();
        assert_eq!(
            Path::new(pwd.trim()).canonicalize().unwrap(),
            scratch.0.canonicalize().unwrap()
        );

        let error = captured("sh", &["-c", "printf 'boom\\n' >&2; exit 7"], None).unwrap_err();
        assert!(error.contains("failed"), "{error}");
        assert!(error.contains("boom"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn logged_writes_log_and_fails_on_nonzero_exit() {
        let scratch = Scratch::new("logged");
        let ok_log = scratch.path("ok.log");
        logged(
            "sh",
            &[
                "-c",
                "printf 'out=%s\\n' \"$HELPER_VAR\"; printf 'err\\n' >&2",
            ],
            Some(&scratch.0),
            &[("HELPER_VAR", "42")],
            &ok_log,
        )
        .unwrap();
        let text = fs::read_to_string(&ok_log).unwrap();
        assert!(text.contains("out=42\n"), "{text}");
        assert!(text.contains("err\n"), "{text}");

        let fail_log = scratch.path("fail.log");
        let error = logged(
            "sh",
            &["-c", "printf 'failure detail\\n' >&2; exit 3"],
            None,
            &[],
            &fail_log,
        )
        .unwrap_err();
        assert!(error.contains("failed"), "{error}");
        assert!(error.contains(&fail_log.display().to_string()), "{error}");
        assert_eq!(fs::read_to_string(&fail_log).unwrap(), "failure detail\n");
    }

    #[cfg(unix)]
    #[test]
    fn logged_append_appends_and_returns_exit_code() {
        let scratch = Scratch::new("logged-append");
        let log = scratch.path("run.log");
        let mut first = Command::new("sh");
        first.args(["-c", "printf 'line1\\n'"]);
        assert_eq!(logged_append(&mut first, &log).unwrap(), 0);

        let mut second = Command::new("sh");
        second.args(["-c", "printf 'line2\\n' >&2; exit 9"]);
        assert_eq!(logged_append(&mut second, &log).unwrap(), 9);

        assert_eq!(fs::read_to_string(&log).unwrap(), "line1\nline2\n");
    }

    #[cfg(unix)]
    #[test]
    fn logged_normalized_normalizes_newlines_and_reports_nonzero_exit() {
        let scratch = Scratch::new("logged-normalized");
        let ok_log = scratch.path("ok.log");
        let cmd = vec![
            "sh".to_owned(),
            "-c".to_owned(),
            "printf 'a\\r\\nb\\rc'".to_owned(),
        ];
        logged_normalized(&cmd, &ok_log).unwrap();
        assert_eq!(fs::read_to_string(&ok_log).unwrap(), "a\nb\nc");

        let fail_log = scratch.path("fail.log");
        let fail_cmd = vec![
            "sh".to_owned(),
            "-c".to_owned(),
            "printf 'bad\\r\\n' >&2; exit 5".to_owned(),
        ];
        let error = logged_normalized(&fail_cmd, &fail_log).unwrap_err();
        assert_eq!(
            error,
            format!("command failed (5); see {}", fail_log.display())
        );
        assert_eq!(fs::read_to_string(&fail_log).unwrap(), "bad\n");
    }
}
