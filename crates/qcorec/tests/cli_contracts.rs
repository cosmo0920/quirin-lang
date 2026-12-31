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

//! CLI integration tests for `--contracts` on `quirin check` and `quirin emit`
//! (card `W48-QRLIB-CLI-CONTRACTS`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DRIVER: &str = env!("CARGO_BIN_EXE_quirin");

fn examples_extern() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extern")
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qcore-cli-contracts-{}-{label}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn check_and_emit_refuse_extern_calls_at_q023_without_contracts() {
    let dir = temp_dir("q023-omitted");
    let source = examples_extern().join("scalar_results.qr");
    let out_c = dir.join("should_not_change.c");
    fs::write(&out_c, "/* existing */").unwrap();

    let checked = Command::new(DRIVER)
        .arg("check")
        .arg(&source)
        .output()
        .unwrap();
    assert!(!checked.status.success(), "{checked:?}");
    let stderr = String::from_utf8_lossy(&checked.stderr);
    assert!(
        stderr.contains("Q023") && stderr.contains("there is no default environment"),
        "{stderr}"
    );

    let emitted = Command::new(DRIVER)
        .arg("emit")
        .arg(&source)
        .arg("-o")
        .arg(&out_c)
        .output()
        .unwrap();
    assert!(!emitted.status.success(), "{emitted:?}");
    let stderr = String::from_utf8_lossy(&emitted.stderr);
    assert!(
        stderr.contains("Q023") && stderr.contains("there is no default environment"),
        "{stderr}"
    );
    assert_eq!(fs::read_to_string(&out_c).unwrap(), "/* existing */");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_and_emit_succeed_with_contracts_flag() {
    let dir = temp_dir("single-contract");
    let source = examples_extern().join("scalar_results.qr");
    let contract = examples_extern().join("contracts/buffer_api.qv");
    let out_c = dir.join("scalar_results.c");

    let checked = Command::new(DRIVER)
        .arg("check")
        .arg("--contracts")
        .arg(&contract)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let stdout = String::from_utf8_lossy(&checked.stdout);
    assert!(
        stdout.contains("checked 1 function(s); entry `main`"),
        "{stdout}"
    );
    assert!(stdout.contains("declared assumption"), "{stdout}");

    let emitted_stdout = Command::new(DRIVER)
        .arg("emit")
        .arg("--contracts")
        .arg(&contract)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        emitted_stdout.status.success(),
        "{}",
        String::from_utf8_lossy(&emitted_stdout.stderr)
    );
    let c_stdout = String::from_utf8_lossy(&emitted_stdout.stdout);
    assert!(c_stdout.contains("demo_alloc("), "{c_stdout}");
    assert!(c_stdout.contains("demo_scale("), "{c_stdout}");
    assert!(c_stdout.contains("demo_release("), "{c_stdout}");

    let emitted_file = Command::new(DRIVER)
        .arg("emit")
        .arg("--contracts")
        .arg(&contract)
        .arg("-o")
        .arg(&out_c)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        emitted_file.status.success(),
        "{}",
        String::from_utf8_lossy(&emitted_file.stderr)
    );
    let c_file = fs::read_to_string(&out_c).unwrap();
    assert_eq!(c_file, c_stdout);

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_and_emit_fail_closed_on_missing_invalid_or_duplicate_contracts() {
    let dir = temp_dir("fail-closed");
    let source = examples_extern().join("scalar_results.qr");
    let contract = examples_extern().join("contracts/buffer_api.qv");
    let missing = dir.join("does_not_exist.qv");
    let invalid = dir.join("invalid.qv");
    fs::write(&invalid, "module contract; extern fn broken(").unwrap();

    for verb in ["check", "emit"] {
        let missing_out = Command::new(DRIVER)
            .arg(verb)
            .arg("--contracts")
            .arg(&missing)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            !missing_out.status.success(),
            "{verb} missing: {missing_out:?}"
        );
        assert!(
            missing_out.stdout.is_empty(),
            "{verb} missing stdout: {missing_out:?}"
        );
        assert!(
            !missing_out.stderr.is_empty(),
            "{verb} missing stderr: {missing_out:?}"
        );

        let invalid_out = Command::new(DRIVER)
            .arg(verb)
            .arg("--contracts")
            .arg(&invalid)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            !invalid_out.status.success(),
            "{verb} invalid: {invalid_out:?}"
        );
        assert!(
            invalid_out.stdout.is_empty(),
            "{verb} invalid stdout: {invalid_out:?}"
        );
        assert!(
            !invalid_out.stderr.is_empty(),
            "{verb} invalid stderr: {invalid_out:?}"
        );

        let duplicate_out = Command::new(DRIVER)
            .arg(verb)
            .arg("--contracts")
            .arg(&contract)
            .arg("--contracts")
            .arg(&contract)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            !duplicate_out.status.success(),
            "{verb} duplicate: {duplicate_out:?}"
        );
        let stderr = String::from_utf8_lossy(&duplicate_out.stderr);
        assert!(
            stderr.contains("selected more than once"),
            "{verb} duplicate: {stderr}"
        );
    }

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_and_emit_accept_multiple_contracts_flags() {
    let dir = temp_dir("multiple-contracts");
    let source = dir.join("multi.qr");
    let part_a = dir.join("part_a.qv");
    let part_b = dir.join("part_b.qv");

    fs::write(
        &source,
        r#"
#import std.extern;
#import std.logger;

error Failure { Failed; }

extern fn multi_alloc(size: usize) -> ptr<mut, u8>;
extern fn multi_scale(value: i32, factor: i32) -> i32;
extern fn multi_release(buffer: ptr<mut, u8>) -> unit;

fn main() -> unit effects { io, alloc, mut } {
    log_level trace;
    let b = multi_alloc(4) succeeds true else raise Failure;
    let scaled = multi_scale(21, 2) succeeds 42;
    multi_release(move b);
    return;
}
"#,
    )
    .unwrap();

    fs::write(
        &part_a,
        r#"
module contract;

extern fn multi_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn multi_release(buffer: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(buffer, nonnull);
    ensures normal resource_return_none();
};
"#,
    )
    .unwrap();

    fs::write(
        &part_b,
        r#"
module contract;

extern fn multi_scale(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
"#,
    )
    .unwrap();

    // Passing only one of the two contract files must fail closed.
    let partial = Command::new(DRIVER)
        .arg("check")
        .arg("--contracts")
        .arg(&part_a)
        .arg(&source)
        .output()
        .unwrap();
    assert!(!partial.status.success(), "{partial:?}");

    // Passing both `--contracts` flags succeeds for both `check` and `emit`.
    let checked = Command::new(DRIVER)
        .arg("check")
        .arg("--contracts")
        .arg(&part_a)
        .arg("--contracts")
        .arg(&part_b)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let stdout = String::from_utf8_lossy(&checked.stdout);
    assert!(
        stdout.contains("checked 1 function(s); entry `main`"),
        "{stdout}"
    );

    let emitted = Command::new(DRIVER)
        .arg("emit")
        .arg("--contracts")
        .arg(&part_a)
        .arg("--contracts")
        .arg(&part_b)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        emitted.status.success(),
        "{}",
        String::from_utf8_lossy(&emitted.stderr)
    );
    let c_source = String::from_utf8_lossy(&emitted.stdout);
    assert!(c_source.contains("multi_alloc("), "{c_source}");
    assert!(c_source.contains("multi_scale("), "{c_source}");
    assert!(c_source.contains("multi_release("), "{c_source}");

    fs::remove_dir_all(&dir).unwrap();
}
