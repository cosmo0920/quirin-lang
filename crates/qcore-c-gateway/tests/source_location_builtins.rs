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

//! Card CONF-08 (`CONF-GATEWAY-FILE-TRANSPORT`): a declared-file unit's
//! `__builtin_FILE`/`__builtin_FILE_NAME` are answered from the compile-task
//! identity, through Clang, and refused wherever that answer would not be the
//! direct compile's.
//!
//! Each admitted control carries a `_Static_assert` spelling the answer the
//! direct compile gives, character by character: the gateway's syntax phase
//! accepts the unit only if its frontend gives the same answer. A twin unit
//! asserting the `<stdin>` answer is rejected by that same phase.

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CSourceInput, LegacyCError, PreparationStageOutcome,
    prepare_translation_unit, validate_unrestricted_c11,
};

fn clang_available() -> bool {
    match std::env::var("QCORE_CLANG") {
        Ok(path) => !path.trim().is_empty(),
        Err(_) => std::process::Command::new("clang")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success()),
    }
}

struct Fixture {
    directory: std::path::PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "qcore-conf08-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(directory.join("src")).unwrap();
        Self { directory }
    }

    fn write(&self, name: &str, contents: &str) {
        std::fs::write(self.directory.join(name), contents).unwrap();
    }

    /// The unit Clang reads as `spelled` from the fixture directory.
    fn declared<'a>(&self, spelled: &str, source: &'a str) -> C11TranslationUnit<'a> {
        self.declared_from("", spelled, source)
    }

    /// The unit Clang reads as `spelled` from `working` under the fixture.
    fn declared_from<'a>(
        &self,
        working: &str,
        spelled: &str,
        source: &'a str,
    ) -> C11TranslationUnit<'a> {
        let directory = self.directory.join(working);
        std::fs::write(directory.join(spelled), source).unwrap();
        C11TranslationUnit {
            source,
            input: CSourceInput::DeclaredFile {
                spelled: spelled.to_owned(),
                directory,
            },
            ..C11TranslationUnit::default()
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// `_Static_assert` that `call` evaluates to exactly `answer`.
fn asserts_answer(call: &str, answer: &str) -> String {
    let mut conditions = answer
        .bytes()
        .enumerate()
        .map(|(index, byte)| format!("{call}[{index}] == {byte}"))
        .collect::<Vec<_>>();
    conditions.push(format!("{call}[{}] == 0", answer.len()));
    format!("_Static_assert({}, \"answer\");\n", conditions.join(" && "))
}

fn refusal(unit: &C11TranslationUnit<'_>) -> String {
    match validate_unrestricted_c11(unit) {
        Err(LegacyCError::UnsupportedInputIdentity(reason)) => reason,
        other => panic!("expected an input-identity refusal, got {other:?}"),
    }
}

#[test]
fn a_declared_file_answers_builtin_file_with_its_spelled_input() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("file");
    let source = format!(
        "{}const char *where(void) {{ return __builtin_FILE(); }}\n",
        asserts_answer("__builtin_FILE()", "src/unit.c")
    );
    let unit = fixture.declared("src/unit.c", &source);
    let preprocessed = validate_unrestricted_c11(&unit).unwrap();
    assert!(preprocessed.contains("__builtin_FILE()"));
    // The admission read the line-marked stream: one more Clang run than an
    // ordinary unit's plain preprocessing.
    let prepared = prepare_translation_unit(&unit);
    assert!(prepared.validation_error().is_none(), "{prepared:?}");
    let plain = prepared.metrics().plain_preprocessing;
    assert_eq!(plain.outcome, PreparationStageOutcome::Succeeded);
    assert_eq!(plain.clang_invocations, 2);

    // The same unit asserting the standard-input answer is rejected by the
    // syntax phase: the frontend no longer answers `<stdin>`.
    let stdin_answer = format!(
        "{}const char *where(void) {{ return __builtin_FILE(); }}\n",
        asserts_answer("__builtin_FILE()", "<stdin>")
    );
    let unit = fixture.declared("src/unit.c", &stdin_answer);
    assert!(matches!(
        validate_unrestricted_c11(&unit),
        Err(LegacyCError::ProductionParserRejected(_))
    ));
}

#[test]
fn the_typed_ast_phase_folds_the_spelled_answer() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("ast");
    // `src/unit.c` has 10 characters; `<stdin>` has 7.
    let source = "char probe[__builtin_strlen(__builtin_FILE()) + 1];\n";
    let unit = fixture.declared("src/unit.c", source);
    let preprocessed = validate_unrestricted_c11(&unit).unwrap();
    let ast = qcore_c_gateway::typed_c_ast::translation_unit_ast(&preprocessed, &unit).unwrap();
    let text = ast.to_string();
    assert!(text.contains("\"char[11]\""), "{text}");
    assert!(!text.contains("\"char[8]\""), "{text}");
}

#[test]
fn builtin_file_name_answers_a_bare_spelling_and_refuses_a_directory() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("name");
    let source = format!(
        "{}const char *name(void) {{ return __builtin_FILE_NAME(); }}\n",
        asserts_answer("__builtin_FILE_NAME()", "unit.c")
    );
    // Spelled `unit.c` from the `src` directory: the last component is the
    // whole spelling, so the mapped answer is the direct one.
    let unit = fixture.declared_from("src", "unit.c", &source);
    validate_unrestricted_c11(&unit).unwrap();
    // Spelled `src/unit.c`: the direct answer is `unit.c`, the mapped one
    // would be `src/unit.c`, so the unit is refused before any phase runs.
    let unit = fixture.declared("src/unit.c", &source);
    let reason = refusal(&unit);
    assert!(reason.contains("__builtin_FILE_NAME"), "{reason}");
    assert!(reason.contains("directory part"), "{reason}");
}

#[test]
fn an_occurrence_presumed_in_a_header_is_refused() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("header");
    fixture.write(
        "src/h.h",
        "static inline const char *in_header(void) { return __builtin_FILE(); }\n",
    );
    let unit = fixture.declared("src/unit.c", "#include \"h.h\"\nint unit;\n");
    let reason = refusal(&unit);
    assert!(reason.contains("__builtin_FILE"), "{reason}");
    assert!(reason.contains("other than the declared input"), "{reason}");

    // A macro defined in the header but expanded in the unit is presumed in
    // the unit, as the direct compile presumes it.
    fixture.write("src/m.h", "#define HERE __builtin_FILE()\n");
    let source = format!(
        "#include \"m.h\"\n{}const char *here(void) {{ return HERE; }}\n",
        asserts_answer("HERE", "src/unit.c")
    );
    let unit = fixture.declared("src/unit.c", &source);
    validate_unrestricted_c11(&unit).unwrap();
}

#[test]
fn a_line_rename_is_refused_and_a_renumbering_is_not() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("line");
    let renamed = "#line 40 \"other.c\"\nconst char *f(void) { return __builtin_FILE(); }\n";
    let reason = refusal(&fixture.declared("src/unit.c", renamed));
    assert!(reason.contains("`#line` rename"), "{reason}");
    let renumbered = format!(
        "#line 40\n{}const char *f(void) {{ return __builtin_FILE(); }}\n",
        asserts_answer("__builtin_FILE()", "src/unit.c")
    );
    validate_unrestricted_c11(&fixture.declared("src/unit.c", &renumbered)).unwrap();
}

#[test]
fn a_macro_made_marker_cannot_relabel_a_header_occurrence() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("forge");
    // The header forges a marker naming the unit. In the line-marked stream
    // the forgery lands where a reader might take it as a marker; in the
    // analysed `-E -P` text it is a stray `#`, and the unit is refused.
    fixture.write(
        "src/f.h",
        "#define HASH #\n#define FORGE HASH 1 \"src/unit.c\"\nFORGE\n\
         static inline const char *forged(void) { return __builtin_FILE(); }\n",
    );
    let reason = refusal(&fixture.declared("src/unit.c", "#include \"f.h\"\nint unit;\n"));
    assert!(reason.contains("macro-made `#`"), "{reason}");
}

#[test]
fn a_stdin_transported_unit_is_refused_and_the_pinned_route_is_unchanged() {
    if !clang_available() {
        return;
    }
    let source = "const char *where(void) { return __builtin_FILE(); }\n";
    let anonymous = C11TranslationUnit {
        source,
        input: CSourceInput::AnonymousText,
        ..C11TranslationUnit::default()
    };
    let reason = refusal(&anonymous);
    assert!(reason.contains("__builtin_FILE"), "{reason}");
    assert!(reason.contains("standard input"), "{reason}");
    // The pinned Cycle 19 compatibility route keeps its declared exemption
    // (constraint 11), with no extra Clang run.
    let historical = C11TranslationUnit {
        source,
        input: CSourceInput::HistoricalStdin,
        ..C11TranslationUnit::default()
    };
    validate_unrestricted_c11(&historical).unwrap();
    let prepared = prepare_translation_unit(&historical);
    assert_eq!(prepared.metrics().plain_preprocessing.clang_invocations, 1);
}

#[test]
fn an_ordinary_declared_unit_spends_no_extra_clang_run() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("plain");
    let unit = fixture.declared("src/unit.c", "int plain(void) { return 0; }\n");
    let prepared = prepare_translation_unit(&unit);
    assert!(prepared.validation_error().is_none());
    assert_eq!(prepared.metrics().plain_preprocessing.clang_invocations, 1);
}
