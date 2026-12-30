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

//! Card CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND (rule 11ab): the units the
//! audit rebuilds from a preparation (the bounds, null and loop-measure view
//! and the data-only member view) answer `__builtin_FILE` as the unit was
//! admitted, from the map or from the copy, never `<stdin>`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use qcore_audit::compile_db::{
    CompileEntry, EffectiveInput, compile_task_identity, compiler_options,
};
use qcore_audit::projection::{
    AuditCounts, BOUNDS_SELECTION, PreparedAuditCertificateContext, project_prepared_unit,
};
use qcore_audit::report::AuditReport;
use qcore_c_gateway::ClangIdentity;
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyFunctionScope, prepare_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

/// Set in the child that runs with the bounds property selected.
const CHILD: &str = "QCORE_TEST_SOURCE_LOCATION_VIEWS_CHILD";

const CONTRACT: &str = r#"module contract;
extern fn serve(o: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(o);
    ensures normal resource_callback_member_invoked(o, other_s.cb, o);
    ensures normal resource_return_none();
};
"#;

struct Fixture(PathBuf);

impl Fixture {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-source-location-views-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        Self(root)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn compiler() -> Option<ClangIdentity> {
    match ClangIdentity::capture() {
        Ok(identity) => Some(identity),
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG is invalid: {reason}"
            );
            None
        }
    }
}

fn project(compiler: &ClangIdentity, tag: &str, source: &str) -> AuditReport {
    let fixture = Fixture::new(tag);
    fs::write(fixture.0.join("src/unit.c"), source).unwrap();
    let entry = CompileEntry {
        directory: fixture.0.clone(),
        command: format!("\"{}\" -std=c11 -c src/unit.c", compiler.program()),
        file: fixture.0.join("src/unit.c"),
    };
    let options = compiler_options(&entry).unwrap();
    let unit = C11TranslationUnit {
        source,
        include_paths: options.include_paths,
        definitions: options.definitions,
        preprocessor_options: options.preprocessor_options,
        dialect: options.dialect,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        input: options.input,
    };
    let prepared = prepare_translation_unit(&unit);
    let identity = compile_task_identity(
        &entry,
        &unit,
        EffectiveInput::Accepted(prepared.preprocessed_source().unwrap()),
        compiler,
        BTreeMap::new(),
    )
    .unwrap();
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "fixture.qv".to_owned(),
        CONTRACT.to_owned(),
    )]))
    .unwrap();
    let mut report = AuditReport::new("fixture-revision");
    project_prepared_unit(
        "fixture",
        "src/unit.c",
        &prepared,
        &contracts,
        PreparedAuditCertificateContext {
            compile_task_identity: &identity,
            source_profile_sha256: &"0".repeat(64),
        },
        &mut report,
        &mut AuditCounts::default(),
    )
    .unwrap();
    report
}

/// The two transports: the spelled input's answer, then a renamed unit's.
const TRANSPORTS: [(&str, &str, &str); 2] = [
    ("map", "", "src/unit.c"),
    ("copy", "#line 1 \"generated/unit.c\"\n", "generated/unit.c"),
];

/// An element past the extent `<stdin>` gives (`char[8]`) and inside the one
/// the direct compile gives is in bounds; the element after the last is not.
#[test]
fn the_bounds_view_folds_the_admitted_answer() {
    let Some(compiler) = compiler() else {
        return;
    };
    if std::env::var_os(CHILD).is_none() {
        // The property is selected by a process-wide variable.
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "the_bounds_view_folds_the_admitted_answer"])
            .env(CHILD, "1")
            .env(BOUNDS_SELECTION, "unwritten.jsonl")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    for (tag, rename, presumed) in TRANSPORTS {
        let verdict = |last: usize| {
            let report = project(
                &compiler,
                tag,
                &format!(
                    "{rename}int f(void) {{ char probe[__builtin_strlen(__builtin_FILE()) + 1]; \
                     probe[{last}] = 0; return 0; }}\n"
                ),
            );
            let [row] = report.bounds_rows() else {
                panic!("{:?}", report.bounds_rows());
            };
            assert_eq!(row["function"], "f", "{row}");
            row["bounds"]["verdict"].as_str().unwrap().to_owned()
        };
        assert_eq!(verdict(presumed.len()), "Safe", "{tag}");
        assert_eq!(verdict(presumed.len() + 1), "Unsafe", "{tag}");
    }
}

/// A data-only unit whose assertion holds only for the direct compile's
/// answer is read: a view answering `<stdin>` would be rejected by Clang and
/// leave no facts.
#[test]
fn the_data_only_view_reads_the_admitted_answer() {
    let Some(compiler) = compiler() else {
        return;
    };
    for (tag, rename, presumed) in TRANSPORTS {
        let report = project(
            &compiler,
            &format!("data-{tag}"),
            &format!(
                "{rename}_Static_assert(__builtin_strlen(__builtin_FILE()) == {}, \"answer\");\n\
                 struct other_s {{ void (*cb)(void *); }};\n\
                 void rogue(void *);\n\
                 struct other_s armed = {{ rogue }};\n",
                presumed.len()
            ),
        );
        let [unit] = report.callback_member_facts() else {
            panic!("{tag}: no member facts");
        };
        assert!(unit.facts.is_some(), "{tag}: the unit was not read");
    }
}

/// Card `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: rebuilt views (bounds and
/// data-only) answer `__builtin_LINE()` with the presumed source line (4, not
/// `-E -P` line 1) and preserve JSON offset/line indexing of the `-E -P` text.
#[test]
fn the_bounds_and_data_views_answer_builtin_line_from_marked_copy() {
    let Some(compiler) = compiler() else {
        return;
    };
    if std::env::var_os(CHILD).is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "the_bounds_and_data_views_answer_builtin_line_from_marked_copy",
            ])
            .env(CHILD, "1")
            .env(BOUNDS_SELECTION, "unwritten.jsonl")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    // Line 4 in source (3 leading blank lines dropped by `-E -P` -> line 1).
    let verdict = |index: usize| {
        let report = project(
            &compiler,
            "line-bounds",
            &format!(
                "\n\n\nint f(void) {{ char probe[__builtin_LINE()]; probe[{index}] = 0; return 0; }}\n"
            ),
        );
        let [row] = report.bounds_rows() else {
            panic!("{:?}", report.bounds_rows());
        };
        assert_eq!(row["function"], "f", "{row}");
        row["bounds"]["verdict"].as_str().unwrap().to_owned()
    };
    // `probe` has extent 4 (presumed line 4), so index 3 is Safe and 4 is Unsafe.
    assert_eq!(verdict(3), "Safe");
    assert_eq!(verdict(4), "Unsafe");

    // Data-only view: `_Static_assert(__builtin_LINE() == 4, ...)` succeeds.
    let report = project(
        &compiler,
        "line-data",
        "\n\n\n_Static_assert(__builtin_LINE() == 4, \"line 4\");\n\
         struct other_s { void (*cb)(void *); };\n\
         void rogue(void *);\n\
         struct other_s armed = { rogue };\n",
    );
    let [unit] = report.callback_member_facts() else {
        panic!("line-data: no member facts");
    };
    assert!(unit.facts.is_some(), "line-data: the unit was not read");
}
