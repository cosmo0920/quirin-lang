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

//! Card `W48-QRLIB-STATIC-REFERENCES`: a static archive's transitive external
//! undefined references are pinned as named premises in its `.qrlib` manifest
//! and verified fail-closed on check and link-plan verification.

#[cfg(unix)]
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use qcore_c_gateway::linkage::artifact::{StaticMember, static_external_undefined};

#[cfg(unix)]
#[path = "../../tests/support/qrlib.rs"]
mod qrlib;

fn member(
    origin: &str,
    offset: u64,
    defined: &[&str],
    indexed: &[&str],
    undef: &[&str],
) -> StaticMember {
    StaticMember {
        origin: origin.to_owned(),
        header_offset: offset,
        defined: defined
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<BTreeSet<_>>(),
        indexed_defined: indexed
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<BTreeSet<_>>(),
        undefined: undef
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<BTreeSet<_>>(),
    }
}

#[test]
fn transitive_closure_pulls_internal_helpers_and_excludes_unreachable_members() {
    let members = vec![
        member("libx.a(api.o)", 8, &["api_fn"], &["api_fn"], &["helper_a"]),
        member(
            "libx.a(helper_a.o)",
            128,
            &["helper_a"],
            &["helper_a"],
            &["helper_b", "ext_z"],
        ),
        member(
            "libx.a(helper_b.o)",
            256,
            &["helper_b"],
            &["helper_b"],
            &["helper_a", "ext_a"], // mutual recursion cycle + external dep
        ),
        member(
            "libx.a(unused.o)",
            384,
            &["unused_fn"],
            &["unused_fn"],
            &["ext_unreachable"],
        ),
        member(
            "libx.a(unindexed.o)",
            512,
            &["ext_z"],
            &[], // defined in member, but NOT listed in archive index -> linker won't pull it
            &["ext_from_unindexed"],
        ),
    ];
    let external = static_external_undefined(&members, &["api_fn".to_owned()]).unwrap();
    assert_eq!(external, vec!["ext_a".to_owned(), "ext_z".to_owned()]);
}

#[test]
fn missing_bound_symbol_in_static_members_fails_closed() {
    let members = vec![member("libx.a(api.o)", 8, &["api_fn"], &["api_fn"], &[])];
    let err = static_external_undefined(&members, &["missing_fn".to_owned()]).unwrap_err();
    assert!(err.contains("missing_fn"), "{err}");
}

#[cfg(unix)]
mod unix {
    use std::path::{Path, PathBuf};

    use qcore_c_gateway::linkage::artifact::ArtifactRefusal;
    use qcore_c_gateway::linkage::generate::{
        GenerationInputs, GenerationRefusal, check_stale, generate,
    };
    use qcore_c_gateway::linkage::link::{self, LinkRefusal};
    use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
    use qcore_compiler::{CompileOptions, SourceFile, compile_files_for_target};
    use qcore_core::native_library::{LinkageKind, load_native_library_manifest};

    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "qcore-w48-static-refs-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn host_target() -> RecordedTarget {
        let (compiler, triple) = qcore_c_gateway::ffi_layout::running_compiler()
            .expect("Clang is required for the FFI route");
        RecordedTarget {
            pointer_width: if cfg!(target_pointer_width = "64") {
                PointerWidth::W64
            } else {
                PointerWidth::W32
            },
            triple,
            compiler,
        }
    }

    fn contract(name: &str, parameters: &[(&str, &str)], result: &str) -> String {
        let mut text = format!(
            "[| quant #c_ffi |]\nextern fn {name}({}) -> {result}\ncontract {{\n    requires resource_contract_v1;\n",
            parameters
                .iter()
                .map(|(p, ty)| format!("{p}: {ty}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        for (p, _) in parameters {
            text.push_str(&format!("    ensures normal resource_borrowed({p});\n"));
        }
        text.push_str("    ensures normal resource_return_none();\n};\n");
        text
    }

    fn module(contracts: &[String]) -> String {
        format!("module contract;\n\n{}", contracts.join("\n"))
    }

    fn expected_object_name(symbol: &str) -> String {
        if cfg!(target_os = "macos") {
            format!("_{symbol}")
        } else {
            symbol.to_owned()
        }
    }

    #[test]
    fn transitive_archive_closure_records_external_undefined_and_excludes_unreachable() {
        let scratch = Scratch::new("transitive");
        let api_c = scratch.path().join("api.c");
        let helper_c = scratch.path().join("helper.c");
        let unused_c = scratch.path().join("unused.c");
        std::fs::write(
            &api_c,
            "#include <stdint.h>\nextern int32_t qr_internal_helper(int32_t x);\nint32_t qr_entry(int32_t x) { return qr_internal_helper(x); }\n",
        )
        .unwrap();
        std::fs::write(
            &helper_c,
            "#include <stdint.h>\nextern int32_t qr_ext_dep(int32_t x);\nint32_t qr_internal_helper(int32_t x) { return qr_ext_dep(x + 1); }\n",
        )
        .unwrap();
        std::fs::write(
            &unused_c,
            "#include <stdint.h>\nextern int32_t qr_unreachable_ext(int32_t x);\nint32_t qr_unused(int32_t x) { return qr_unreachable_ext(x); }\n",
        )
        .unwrap();
        let archive = qrlib::static_library(
            scratch.path(),
            "qr_transitive",
            &[api_c, helper_c, unused_c],
            &[],
        );
        let contracts = BTreeMap::from([(
            "trans.qv".to_owned(),
            module(&[contract("qr_entry", &[("x", "i32")], "i32")]),
        )]);
        let target = host_target();
        let generated = qrlib::manifest(
            "qr_transitive",
            LinkageKind::Static,
            &archive,
            None,
            &target,
            &contracts,
        );
        let manifest = load_native_library_manifest(&generated.text).unwrap();
        let linkage = manifest.linkage.as_ref().unwrap();
        let ext_dep = expected_object_name("qr_ext_dep");
        let internal_helper = expected_object_name("qr_internal_helper");
        let unreachable_ext = expected_object_name("qr_unreachable_ext");
        assert!(
            linkage.undefined_references.contains(&ext_dep),
            "expected `{ext_dep}` in {:?}",
            linkage.undefined_references
        );
        assert!(
            !linkage.undefined_references.contains(&internal_helper),
            "internal helper `{internal_helper}` should be satisfied inside the archive: {:?}",
            linkage.undefined_references
        );
        assert!(
            !linkage.undefined_references.contains(&unreachable_ext),
            "unreachable member's `{unreachable_ext}` must not be recorded: {:?}",
            linkage.undefined_references
        );
        assert!(
            generated.text.contains(&format!("undefined {ext_dep};\n")),
            "{}",
            generated.text
        );

        // `link::plan` succeeds on the unmodified generated manifest.
        let plan = generated.link_plan();
        assert_eq!(plan.input, archive);

        // The FFI certificate surfaces the external undefined reference premise.
        let source = "#import std.ffi.unsafe;\n#import std.extern;\n#import std.fmt;\n#import std.io;\nextern library qr_transitive;\nextern fn qr_entry(x: i32) -> i32;\nfn main() -> unit effects { io } {\n    let y = qr_entry(1) succeeds 2;\n    print dec y;\n    return;\n}\n";
        let compiled = compile_files_for_target(
            &[SourceFile::new(
                scratch.path().join("main.qr").display().to_string(),
                source,
            )],
            &CompileOptions {
                extern_contracts: Some(contracts.clone()),
                native_libraries: Some(generated.selection()),
                ..CompileOptions::default()
            },
            Some(&target),
        )
        .unwrap();
        let linked_text: Vec<String> = compiled
            .ffi_assumptions()
            .iter()
            .filter_map(|a| match a {
                qcore_core::ffi::FfiAssumption::Linked(link) => Some(link.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(linked_text.len(), 1);
        assert!(
            linked_text[0].contains(&format!("`{ext_dep}`")),
            "{}",
            linked_text[0]
        );
        assert!(
            !linked_text[0].contains(&unreachable_ext),
            "{}",
            linked_text[0]
        );

        // Tampering with the manifest's `undefined` premises fails closed on
        // BOTH `check_stale` and `link::plan`.
        let artifact_ref = archive.display().to_string();
        let inputs = GenerationInputs {
            library: "qr_transitive",
            version: "0.1.0",
            linkage: LinkageKind::Static,
            artifact: &artifact_ref,
            header: None,
            target: &target,
            unwinding: "abort",
            allocator_custody: "closed",
            thread_posture: "single_caller",
            contracts: &contracts,
            os_build: None,
        };
        let loader = |reference: &str| std::fs::read(reference).map_err(|e| e.to_string());
        let resolve = |reference: &str| PathBuf::from(reference);

        let omitted = generated
            .text
            .replace(&format!("undefined {ext_dep};\n"), "");
        assert!(matches!(
            check_stale(&omitted, &inputs, &loader, None),
            Err(GenerationRefusal::Stale { .. })
        ));
        let omitted_manifest = load_native_library_manifest(&omitted).unwrap();
        assert!(matches!(
            link::plan(&omitted_manifest, &resolve),
            Err(LinkRefusal::UndefinedReferencesMismatch { .. })
        ));

        let extra = generated.text.replace(
            &format!("undefined {ext_dep};\n"),
            &format!("undefined {ext_dep};\nundefined qr_stale_extra;\n"),
        );
        assert!(matches!(
            check_stale(&extra, &inputs, &loader, None),
            Err(GenerationRefusal::Stale { .. })
        ));
        let extra_manifest = load_native_library_manifest(&extra).unwrap();
        assert!(matches!(
            link::plan(&extra_manifest, &resolve),
            Err(LinkRefusal::UndefinedReferencesMismatch { .. })
        ));
    }

    #[test]
    fn self_contained_static_archive_records_no_external_undefined_premises() {
        let scratch = Scratch::new("self-contained");
        let self_c = scratch.path().join("self.c");
        std::fs::write(
            &self_c,
            "#include <stdint.h>\nint32_t qr_self_add(int32_t a, int32_t b) { return a + b; }\n",
        )
        .unwrap();
        let archive = qrlib::static_library(scratch.path(), "qr_self", &[self_c], &[]);
        let contracts = BTreeMap::from([(
            "self.qv".to_owned(),
            module(&[contract(
                "qr_self_add",
                &[("a", "i32"), ("b", "i32")],
                "i32",
            )]),
        )]);
        let target = host_target();
        let generated = qrlib::manifest(
            "qr_self",
            LinkageKind::Static,
            &archive,
            None,
            &target,
            &contracts,
        );
        let manifest = load_native_library_manifest(&generated.text).unwrap();
        assert!(
            manifest
                .linkage
                .as_ref()
                .unwrap()
                .undefined_references
                .is_empty(),
            "{:?}",
            manifest.linkage
        );
        assert!(!generated.text.contains("undefined "), "{}", generated.text);
        assert!(generated.link_plan().admit(&archive).is_ok());
    }

    #[test]
    fn unreadable_archive_member_fails_closed() {
        let scratch = Scratch::new("unreadable");
        // Construct a minimal `ar` archive with a single non-object member.
        let mut archive_bytes = b"!<arch>\n".to_vec();
        let body = b"not an object file!!";
        let header = format!(
            "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
            "bad.o/",
            0,
            0,
            0,
            100644,
            body.len()
        );
        assert_eq!(header.len(), 60);
        archive_bytes.extend_from_slice(header.as_bytes());
        archive_bytes.extend_from_slice(body);
        let archive_path = scratch.path().join("libbad.a");
        std::fs::write(&archive_path, &archive_bytes).unwrap();

        let contracts = BTreeMap::from([(
            "bad.qv".to_owned(),
            module(&[contract("qr_bad", &[], "i32")]),
        )]);
        let target = host_target();
        let artifact_ref = archive_path.display().to_string();
        let inputs = GenerationInputs {
            library: "qr_bad",
            version: "0.1.0",
            linkage: LinkageKind::Static,
            artifact: &artifact_ref,
            header: None,
            target: &target,
            unwinding: "abort",
            allocator_custody: "closed",
            thread_posture: "single_caller",
            contracts: &contracts,
            os_build: None,
        };
        let loader = |reference: &str| std::fs::read(reference).map_err(|e| e.to_string());
        assert!(matches!(
            generate(&inputs, &loader, None),
            Err(GenerationRefusal::Artifact(
                ArtifactRefusal::Malformed { .. }
            ))
        ));
    }
}
