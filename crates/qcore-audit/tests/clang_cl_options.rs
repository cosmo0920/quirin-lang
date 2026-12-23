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

//! Windows `clang-cl` + Ninja compile-database option parsing and fail-closed
//! refusals (`compile_db::compiler_options` and `select_object_prefix`).

use std::path::PathBuf;

use qcore_audit::compile_db::{
    CompileEntry, compiler_options, is_clang_cl_driver, select_object_prefix,
};
use qcore_c_gateway::legacy_c::{CCompilerDialect, CFrontendFlag, CPreprocessorOption};

fn clang_cl_driver() -> Option<String> {
    let command = qcore_c_gateway::clang_command().ok()?;
    let program = PathBuf::from(command.get_program());
    let dir = program.parent()?;
    for candidate in ["clang-cl.exe", "clang-cl"] {
        let path = dir.join(candidate);
        if path.is_file() {
            return Some(path.to_string_lossy().replace('\\', "/"));
        }
    }
    None
}

fn entry(driver: &str, flags: &str) -> CompileEntry {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let file = directory.join("Cargo.toml");
    let source = file.to_string_lossy().replace('\\', "/");
    CompileEntry {
        directory,
        file,
        command: format!("'{driver}' {flags} -- '{source}'"),
    }
}

#[test]
fn clang_cl_driver_detection_matches_cl_variants_only() {
    assert!(is_clang_cl_driver("clang-cl"));
    assert!(is_clang_cl_driver("clang-cl.exe"));
    assert!(is_clang_cl_driver("C:/Program Files/LLVM/bin/clang-cl.exe"));
    assert!(!is_clang_cl_driver("clang"));
    assert!(!is_clang_cl_driver("clang.exe"));
    assert!(!is_clang_cl_driver("clang++"));
    assert!(!is_clang_cl_driver("cl.exe"));
}

#[test]
fn clang_cl_ninja_flags_are_preserved_and_crt_macros_recorded() {
    let Some(driver) = clang_cl_driver() else {
        eprintln!("skipping: no clang-cl beside configured Clang");
        return;
    };
    let options = compiler_options(&entry(
        &driver,
        "/nologo /TC /Iinclude /imsvc external/inc /DWIN32 /D_WINDOWS /UOLD_DEF \
         /W3 /wd4996 /MD /O2 /Ob2 /Zi /std:c17 -fPIC --target=x86_64-pc-windows-msvc \
         /FoCMakeFiles/in_winevtlog.dir/winevtlog.c.obj /FdCMakeFiles/in_winevtlog.dir/ /c",
    ))
    .expect("clang-cl Ninja flags admitted");

    assert_eq!(options.dialect, CCompilerDialect::C17);
    assert!(
        options
            .preprocessor_options
            .contains(&CPreprocessorOption::Define("WIN32".into()))
    );
    assert!(
        options
            .preprocessor_options
            .contains(&CPreprocessorOption::Define("_MT".into()))
    );
    assert!(
        options
            .preprocessor_options
            .contains(&CPreprocessorOption::Define("_DLL".into()))
    );
    assert!(
        options
            .preprocessor_options
            .contains(&CPreprocessorOption::Undefine("OLD_DEF".into()))
    );
    assert!(options.preprocessor_options.iter().any(|opt| matches!(
        opt,
        CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(t))
            if t.spelled() == "x86_64-pc-windows-msvc"
    )));
    assert!(
        !options
            .preprocessor_options
            .contains(&CPreprocessorOption::FrontendFlag(
                CFrontendFlag::PositionIndependentCode
            ))
    );
}

#[test]
fn clang_cl_refuses_cpp_msvc_and_unknown_flags() {
    let Some(driver) = clang_cl_driver() else {
        eprintln!("skipping: no clang-cl beside configured Clang");
        return;
    };
    for bad in [
        "/c /TP",
        "/c /std:c++20",
        "/c /EHsc",
        "/c /openmp",
        "/c /unknownFlag",
        "/c --target=i686-pc-windows-msvc",
    ] {
        assert!(
            compiler_options(&entry(&driver, bad)).is_err(),
            "{bad} must be refused"
        );
    }
}

#[test]
fn select_object_prefix_recognises_clang_cl_fo() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let file = directory.join("Cargo.toml");
    let entries = vec![
        CompileEntry {
            directory: directory.clone(),
            file: file.clone(),
            command: "clang-cl /c /FoCMakeFiles/a.dir/x.c.obj x.c".into(),
        },
        CompileEntry {
            directory,
            file,
            command: "clang-cl /c /FoCMakeFiles/b.dir/x.c.obj x.c".into(),
        },
    ];
    let kept = select_object_prefix(entries, "CMakeFiles/a.dir/").expect("matches /Fo");
    assert_eq!(kept.len(), 1);
    assert!(kept[0].command.contains("a.dir"));
}
