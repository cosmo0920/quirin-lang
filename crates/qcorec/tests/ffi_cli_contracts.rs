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

//! CLI integration tests for `--recorded-target` + `--contracts` on `#c_ffi`
//! FFI files, pinning `examples/ffi/header_sum.qr` end-to-end
//! (card `W48-QR-FFI-CLI-CONTRACT-SELECTION`).

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix_ffi_cli {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const DRIVER: &str = env!("CARGO_BIN_EXE_quirin");

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn header_sum_qr() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ffi/header_sum.qr")
    }

    fn qr_header_qv() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ffi/contracts/qr_header.qv")
    }

    fn qr_header_c() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ffi/qr_header.c")
    }

    fn qr_header_h() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ffi/qr_header.h")
    }

    fn host_triple() -> String {
        let version = Command::new("rustc").arg("-vV").output().unwrap();
        assert!(version.status.success(), "{version:?}");
        String::from_utf8(version.stdout)
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("host: "))
            .unwrap()
            .to_owned()
    }

    struct FfiFixture {
        dir: PathBuf,
        target: PathBuf,
        manifest: PathBuf,
    }

    impl FfiFixture {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "qcore-ffi-cli-contracts-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();

            // Record the host Clang target.
            let clang = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into());
            let version = Command::new(&clang).arg("--version").output().unwrap();
            assert!(version.status.success(), "{version:?}");
            let triple = Command::new(&clang).arg("-dumpmachine").output().unwrap();
            assert!(triple.status.success(), "{triple:?}");
            let compiler = String::from_utf8(version.stdout).unwrap();
            let pointer_width = if cfg!(target_pointer_width = "64") {
                64
            } else {
                32
            };
            let target = dir.join("host.target");
            fs::write(
                &target,
                format!(
                    "quirin-recorded-target v1\npointer_width = {pointer_width}\ntriple = {}\ncompiler = {}\n",
                    String::from_utf8(triple.stdout).unwrap().trim(),
                    compiler.lines().next().unwrap().trim()
                ),
            )
            .unwrap();

            // Build `libqr_header.a` and generate `qr_header.qrlib` via `quirin qrlib generate`.
            let header_dir = qr_header_h().parent().unwrap().to_owned();
            let host = host_triple();
            let mut build = cc::Build::new();
            build
                .host(&host)
                .target(&host)
                .out_dir(&dir)
                .opt_level(1)
                .debug(false)
                .cargo_metadata(false)
                .warnings(true)
                .warnings_into_errors(true)
                .compiler(&clang)
                .flag("-std=c11")
                .include(&header_dir)
                .file(qr_header_c());
            build.compile("qr_header");
            assert!(dir.join("libqr_header.a").is_file());

            fs::copy(qr_header_h(), dir.join("qr_header.h")).unwrap();
            let manifest = dir.join("qr_header.qrlib");
            let generated = Command::new(DRIVER)
                .args([
                    "qrlib",
                    "generate",
                    "--library",
                    "qr_header",
                    "--version",
                    "0.1.0",
                    "--linkage",
                    "static",
                    "--artifact",
                    "libqr_header.a",
                    "--header",
                    "qr_header.h",
                    "--unwinding",
                    "abort",
                    "--allocator-custody",
                    "closed",
                    "--thread-posture",
                    "single_caller",
                ])
                .arg("--contracts")
                .arg(qr_header_qv())
                .arg("--recorded-target")
                .arg(&target)
                .arg("-o")
                .arg(&manifest)
                .output()
                .unwrap();
            assert!(
                generated.status.success(),
                "quirin qrlib generate failed:\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&generated.stdout),
                String::from_utf8_lossy(&generated.stderr)
            );

            Self {
                dir,
                target,
                manifest,
            }
        }
    }

    impl Drop for FfiFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn header_sum_without_contracts_fails_closed_at_q023() {
        let fixture = FfiFixture::new("without-contracts");
        let source = header_sum_qr();
        let out_c = fixture.dir.join("should_not_change.c");
        fs::write(&out_c, "/* untouched sentinel */").unwrap();

        let checked = Command::new(DRIVER)
            .arg("check")
            .arg("--recorded-target")
            .arg(&fixture.target)
            .arg(&source)
            .output()
            .unwrap();
        assert!(!checked.status.success(), "{checked:?}");
        assert!(checked.stdout.is_empty(), "{checked:?}");
        let stderr = String::from_utf8_lossy(&checked.stderr);
        assert!(
            stderr.contains("Q065") || stderr.contains("Q023"),
            "{stderr}"
        );

        let checked_with_manifest = Command::new(DRIVER)
            .arg("check")
            .arg("--recorded-target")
            .arg(&fixture.target)
            .arg("--native-library")
            .arg(&fixture.manifest)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            !checked_with_manifest.status.success(),
            "{checked_with_manifest:?}"
        );
        let stderr = String::from_utf8_lossy(&checked_with_manifest.stderr);
        assert!(
            stderr.contains("Q065") || stderr.contains("Q023"),
            "{stderr}"
        );

        let emitted = Command::new(DRIVER)
            .arg("emit")
            .arg("--recorded-target")
            .arg(&fixture.target)
            .arg("--native-library")
            .arg(&fixture.manifest)
            .arg("-o")
            .arg(&out_c)
            .arg(&source)
            .output()
            .unwrap();
        assert!(!emitted.status.success(), "{emitted:?}");
        let stderr = String::from_utf8_lossy(&emitted.stderr);
        assert!(
            stderr.contains("Q065") || stderr.contains("Q023"),
            "{stderr}"
        );
        assert_eq!(
            fs::read_to_string(&out_c).unwrap(),
            "/* untouched sentinel */"
        );
    }

    #[test]
    fn header_sum_check_with_recorded_target_and_contracts_reports_unsafe_ffi_assumptions() {
        let fixture = FfiFixture::new("check-ok");
        let checked = Command::new(DRIVER)
            .arg("check")
            .arg("--recorded-target")
            .arg(&fixture.target)
            .arg("--contracts")
            .arg(qr_header_qv())
            .arg("--native-library")
            .arg(&fixture.manifest)
            .arg(header_sum_qr())
            .output()
            .unwrap();
        assert!(
            checked.status.success(),
            "quirin check failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&checked.stdout),
            String::from_utf8_lossy(&checked.stderr)
        );
        let stdout = String::from_utf8_lossy(&checked.stdout);
        assert!(
            stdout.contains("checked 1 function(s); entry `main`; source.ffi.v1"),
            "{stdout}"
        );
        assert!(
            stdout.contains("Safe under the unsafe-ffi assumption, never plain Safe"),
            "{stdout}"
        );
        assert!(stdout.contains("verdict: Safe under the "), "{stdout}");
        assert!(stdout.contains("unsafe FFI (unsafe-ffi)"), "{stdout}");
        assert!(
            stdout.contains("`Header = struct qr_header` from \"qr_header.h\""),
            "{stdout}"
        );
        assert!(stdout.contains("`qr_header_total`"), "{stdout}");
        assert!(stdout.contains("`qr_header_make`"), "{stdout}");
        assert!(
            stdout.contains("recorded compiler: the imported layouts are the ones"),
            "{stdout}"
        );
    }

    #[test]
    fn header_sum_emit_with_recorded_target_and_contracts_emits_layout_checks_and_ffi_calls() {
        let fixture = FfiFixture::new("emit-ok");
        let out_c = fixture.dir.join("header_sum.c");

        let emitted_stdout = Command::new(DRIVER)
            .arg("emit")
            .arg("--recorded-target")
            .arg(&fixture.target)
            .arg("--contracts")
            .arg(qr_header_qv())
            .arg("--native-library")
            .arg(&fixture.manifest)
            .arg(header_sum_qr())
            .output()
            .unwrap();
        assert!(
            emitted_stdout.status.success(),
            "quirin emit (stdout) failed:\nstderr: {}",
            String::from_utf8_lossy(&emitted_stdout.stderr)
        );
        let c = String::from_utf8_lossy(&emitted_stdout.stdout);
        assert!(c.contains("#include \"qr_header.h\"\n"), "{c}");
        assert!(
            !c.contains("struct qr_header {"),
            "the imported struct must not be re-declared"
        );
        assert!(
            c.contains("_Static_assert(sizeof(struct qr_header) == "),
            "{c}"
        );
        for field in ["len", "flags", "id", "valid"] {
            assert!(
                c.contains(&format!(
                    "_Static_assert(offsetof(struct qr_header, {field}) == "
                )),
                "missing offsetof _Static_assert for `{field}`:\n{c}"
            );
        }
        assert!(c.contains("qr_header_total("), "{c}");
        assert!(c.contains("qr_header_make("), "{c}");

        let emitted_file = Command::new(DRIVER)
            .arg("emit")
            .arg("--recorded-target")
            .arg(&fixture.target)
            .arg("--contracts")
            .arg(qr_header_qv())
            .arg("--native-library")
            .arg(&fixture.manifest)
            .arg("-o")
            .arg(&out_c)
            .arg(header_sum_qr())
            .output()
            .unwrap();
        assert!(
            emitted_file.status.success(),
            "quirin emit (-o) failed:\nstderr: {}",
            String::from_utf8_lossy(&emitted_file.stderr)
        );
        assert_eq!(fs::read_to_string(&out_c).unwrap(), c);
    }

    #[test]
    fn total_or_reject_on_mixed_valid_and_missing_or_invalid_contracts() {
        let fixture = FfiFixture::new("total-or-reject");
        let missing = fixture.dir.join("does_not_exist.qv");
        let invalid = fixture.dir.join("invalid.qv");
        fs::write(&invalid, "module contract; extern fn broken(").unwrap();
        let out_c = fixture.dir.join("sentinel.c");
        fs::write(&out_c, "/* untouched sentinel */").unwrap();

        for bad_contract in [&missing, &invalid] {
            let checked = Command::new(DRIVER)
                .arg("check")
                .arg("--recorded-target")
                .arg(&fixture.target)
                .arg("--contracts")
                .arg(qr_header_qv())
                .arg("--contracts")
                .arg(bad_contract)
                .arg("--native-library")
                .arg(&fixture.manifest)
                .arg(header_sum_qr())
                .output()
                .unwrap();
            assert!(
                !checked.status.success(),
                "check with {bad_contract:?} must fail closed: {checked:?}"
            );
            assert!(
                checked.stdout.is_empty(),
                "check with {bad_contract:?} must emit no partial stdout: {checked:?}"
            );
            assert!(
                !checked.stderr.is_empty(),
                "check with {bad_contract:?} must report error on stderr"
            );

            let emitted = Command::new(DRIVER)
                .arg("emit")
                .arg("--recorded-target")
                .arg(&fixture.target)
                .arg("--contracts")
                .arg(qr_header_qv())
                .arg("--contracts")
                .arg(bad_contract)
                .arg("--native-library")
                .arg(&fixture.manifest)
                .arg("-o")
                .arg(&out_c)
                .arg(header_sum_qr())
                .output()
                .unwrap();
            assert!(
                !emitted.status.success(),
                "emit with {bad_contract:?} must fail closed: {emitted:?}"
            );
            assert!(
                emitted.stdout.is_empty(),
                "emit with {bad_contract:?} must emit no partial stdout: {emitted:?}"
            );
            assert!(
                !emitted.stderr.is_empty(),
                "emit with {bad_contract:?} must report error on stderr"
            );
            assert_eq!(
                fs::read_to_string(&out_c).unwrap(),
                "/* untouched sentinel */",
                "emit with {bad_contract:?} must not overwrite existing output file"
            );
        }

        // Duplicate valid contract also fails closed without overwriting output.
        let duplicate = Command::new(DRIVER)
            .arg("emit")
            .arg("--recorded-target")
            .arg(&fixture.target)
            .arg("--contracts")
            .arg(qr_header_qv())
            .arg("--contracts")
            .arg(qr_header_qv())
            .arg("--native-library")
            .arg(&fixture.manifest)
            .arg("-o")
            .arg(&out_c)
            .arg(header_sum_qr())
            .output()
            .unwrap();
        assert!(!duplicate.status.success(), "{duplicate:?}");
        assert!(
            String::from_utf8_lossy(&duplicate.stderr).contains("selected more than once"),
            "{duplicate:?}"
        );
        assert_eq!(
            fs::read_to_string(&out_c).unwrap(),
            "/* untouched sentinel */"
        );
    }
}
