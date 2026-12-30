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

//! Card CONF-08: the source-location admission's decision vectors, its
//! stream readers, and its Clang controls.
//!
//! Each admitted Clang control carries a `_Static_assert` spelling the answer
//! the direct compile gives, character by character: the gateway's syntax
//! phase accepts the unit only if its frontend gives the same answer. A twin
//! unit asserting the `<stdin>` answer is rejected by that same phase. These
//! controls decide admission, not a verdict, so they live here rather than in
//! a verdict-locked integration suite.

use super::*;
use crate::decision_vectors;
use crate::legacy_c::{
    PreparationStageOutcome, prepare_translation_unit, validate_unrestricted_c11,
};

fn input_class(name: &str) -> InputClass {
    match name {
        "anonymousText" => InputClass::AnonymousText,
        "declaredFile" => InputClass::DeclaredFile,
        "historicalStdin" => InputClass::HistoricalStdin,
        other => panic!("unknown InputClass `{other}`"),
    }
}

fn decision_name(decision: Decision) -> &'static str {
    match decision {
        Decision::NoOccurrence => "noOccurrence",
        Decision::HistoricalExemption => "historicalExemption",
        Decision::Answered => "answered",
        Decision::AnsweredByCopy => "answeredByCopy",
        Decision::AnsweredByMarkedCopy => "answeredByMarkedCopy",
        Decision::RefusedAnonymousText => "refusedAnonymousText",
        Decision::RefusedForgedMarker => "refusedForgedMarker",
        Decision::RefusedUnpairedStreams => "refusedUnpairedStreams",
        Decision::RefusedPresumedElsewhere => "refusedPresumedElsewhere",
        Decision::RefusedFileNameWithDirectory => "refusedFileNameWithDirectory",
        Decision::RefusedLineColumnCoordinates => "refusedLineColumnCoordinates",
    }
}

/// Single-source binding of `QCore.SourceLocationBuiltins.admission`.
#[test]
fn decide_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/source_location_builtins.vectors.json"
    ));
    let mut harness = vf.harness();
    harness.assert_table(
        "decide",
        |row| {
            let decision = decide(Facts {
                input: input_class(row.str("input")),
                occurs: row.bool("occurs"),
                line_occurs: row.bool("line_occurs"),
                column_occurs: row.bool("column_occurs"),
                forged_marker: row.bool("forged_marker"),
                streams_pair: row.bool("streams_pair"),
                all_presumed_main: row.bool("all_presumed_main"),
                file_name_occurs: row.bool("file_name_occurs"),
                spelled_has_directory: row.bool("spelled_has_directory"),
                file_name_only: row.bool("file_name_only"),
                last_component_portable: row.bool("last_component_portable"),
                one_presumed_file: row.bool("one_presumed_file"),
                copy_transportable: row.bool("copy_transportable"),
                all_presumed_transportable: row.bool("all_presumed_transportable"),
            });
            // `Decision::admits` is `QCore.SourceLocationBuiltins.admits`.
            assert_eq!(
                decision.admits(),
                matches!(
                    decision,
                    Decision::NoOccurrence
                        | Decision::HistoricalExemption
                        | Decision::Answered
                        | Decision::AnsweredByCopy
                        | Decision::AnsweredByMarkedCopy
                )
            );
            decision_name(decision).to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "escape_levels",
        |row| {
            let steps = row
                .str_list("steps")
                .into_iter()
                .map(|step| match step {
                    "down" => frontend_copy::Step::Down,
                    "up" => frontend_copy::Step::Up,
                    other => panic!("unknown step `{other}`"),
                })
                .collect::<Vec<_>>();
            frontend_copy::escape_levels(&steps) as u64
        },
        |row| row.expected_nat(),
    );
    harness.finish();
}

const MARKED: &str = "# 1 \"src/unit.c\"\n\
# 1 \"<built-in>\" 1\n\
# 1 \"src/unit.c\" 2\n\
# 1 \"src/h.h\" 1\n\
const char *h(void) { return __builtin_FILE(); }\n\
# 2 \"src/unit.c\" 2\n\
const char *m(void) { return __builtin_FILE_NAME(); }\n\
# 40 \"other.c\"\n\
const char *o(void) { return __builtin_FILE(); }\n";

#[test]
fn the_marked_reader_presumes_each_occurrence_in_the_latest_marker() {
    let scan = scan(MARKED, true).unwrap();
    let presumed = scan
        .occurrences
        .iter()
        .map(|occurrence| (occurrence.builtin, occurrence.presumed.as_deref()))
        .collect::<Vec<_>>();
    assert_eq!(
        presumed,
        [
            (Builtin::File, Some("src/h.h")),
            (Builtin::FileName, Some("src/unit.c")),
            (Builtin::File, Some("other.c")),
        ]
    );
    assert_eq!(scan.stray_hash_lines, 0);
}

#[test]
fn literals_comments_and_longer_names_are_not_occurrences() {
    let text = "const char *a = \"__builtin_FILE()\"; char b = '_';\n\
                int __builtin_FILEx; /* __builtin_FILE */ int c = 0x1__builtin_FILE;\n\
                // __builtin_FILE_NAME\n\
                int d = 1'000;\n";
    let scan = scan(text, false).unwrap();
    assert!(scan.occurrences.is_empty(), "{:?}", scan.occurrences);
    assert_eq!(scan.stray_hash_lines, 0);
    // Card CONF-11: the same holds for the coordinate builtins.
    let text = "const char *a = \"__builtin_LINE()\"; int __builtin_LINEx;\n\
                /* __builtin_COLUMN */ int __builtin_COLUMN_; // __builtin_LINE\n";
    let scan_coordinates = super::scan(text, false).unwrap();
    assert!(
        scan_coordinates.occurrences.is_empty(),
        "{:?}",
        scan_coordinates.occurrences
    );
    // An unterminated literal is not guessed past.
    assert!(scan_failure("char e = '\n"));
}

fn scan_failure(text: &str) -> bool {
    scan(text, false).is_none()
}

#[test]
fn a_macro_made_hash_in_the_analysed_text_is_counted_and_a_pragma_is_not() {
    let plain = "# 1 \"src/unit.c\"\nconst char *f(void) { return __builtin_FILE(); }\n";
    assert_eq!(scan(plain, false).unwrap().stray_hash_lines, 1);
    let indented = "int x; # 1 \"src/unit.c\"\n";
    assert_eq!(scan(indented, false).unwrap().stray_hash_lines, 1);
    let pragma = "#pragma GCC diagnostic push\nint y;\n";
    assert_eq!(scan(pragma, false).unwrap().stray_hash_lines, 0);
    let stringified = "const char *s = \"#x\";\n";
    assert_eq!(scan(stringified, false).unwrap().stray_hash_lines, 0);
}

fn plain_of(marked: &str) -> String {
    marked
        .split('\n')
        .filter(|line| !line.starts_with("# "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn declared_file_facts_follow_both_streams() {
    let main_only = "# 1 \"src/unit.c\"\nconst char *f(void) { return __builtin_FILE(); }\n";
    let plain = scan(&plain_of(main_only), false).unwrap();
    let marked = scan(main_only, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&marked))),
        Decision::Answered
    );
    // The spelling is compared as Clang escapes it inside a marker.
    let windows = "# 1 \"src\\\\unit.c\"\nconst char *f(void) { return __builtin_FILE(); }\n";
    let marked_windows = scan(windows, true).unwrap();
    assert_eq!(
        decide(declared_file_facts(
            "src\\unit.c",
            &plain,
            Some(&marked_windows)
        )),
        Decision::Answered
    );
    // A different spelling of the same file is not the spelled input, so the
    // map does not answer it; the copy presents the presumed spelling.
    assert_eq!(
        decide(declared_file_facts("./src/unit.c", &plain, Some(&marked))),
        Decision::AnsweredByCopy
    );
    // Occurrences presumed in more than one presentable file are answered via
    // `#line`-marked copy; if any presumed file is unpresentable, they refuse.
    let plain = scan(&plain_of(MARKED), false).unwrap();
    let marked = scan(MARKED, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&marked))),
        Decision::AnsweredByMarkedCopy
    );
    let marked_unpresentable = MARKED.replace("\"other.c\"", "\"a b.c\"");
    let marked_bad = scan(&marked_unpresentable, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&marked_bad))),
        Decision::RefusedPresumedElsewhere
    );
    // No marked stream, or a different occurrence sequence, does not pair.
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, None)),
        Decision::RefusedUnpairedStreams
    );
    let shorter = scan(main_only, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&shorter))),
        Decision::RefusedUnpairedStreams
    );
    // `__builtin_FILE_NAME` in the main file: a bare spelling answers, and
    // (card CONF-17) so does a directory part when the text names only
    // `__builtin_FILE_NAME` and the last component is portable.
    let name = "# 1 \"unit.c\"\nconst char *f(void) { return __builtin_FILE_NAME(); }\n";
    let plain = scan(&plain_of(name), false).unwrap();
    let marked = scan(name, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("unit.c", &plain, Some(&marked))),
        Decision::Answered
    );
    let name_dir = name.replace("\"unit.c\"", "\"src/unit.c\"");
    let marked = scan(&name_dir, true).unwrap();
    assert!(plain.file_name_only);
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&marked))),
        Decision::Answered
    );
    // A last component two hosts would split differently is not the map's;
    // the copy lets this host's Clang answer it, as the direct compile does.
    let name_backslash = name.replace("\"unit.c\"", "\"src/a\\\\unit.c\"");
    let marked = scan(&name_backslash, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/a\\unit.c", &plain, Some(&marked))),
        Decision::AnsweredByCopy
    );
    // Both builtins against a directory part: one map cannot answer both,
    // the copy can, unless it cannot present the input's spelling.
    let both = "# 1 \"src/unit.c\"\nconst char *f(void) { return __builtin_FILE_NAME(); }\n\
                const char *g(void) { return __builtin_FILE(); }\n";
    let plain = scan(&plain_of(both), false).unwrap();
    assert!(!plain.file_name_only);
    let marked = scan(both, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&marked))),
        Decision::AnsweredByCopy
    );
    let unplaced = both.replace("src/unit.c", "a dir/unit.c");
    let marked = scan(&unplaced, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("a dir/unit.c", &plain, Some(&marked))),
        Decision::RefusedFileNameWithDirectory
    );
    // A `__builtin_FILE` spelled only in a literal is no occurrence, but the
    // substring test still sees it, so the map's answer stays the whole
    // spelling and the unit takes the copy: the admission and every launch
    // read the same test.
    let literal = "# 1 \"src/unit.c\"\nconst char *f(void) { return __builtin_FILE_NAME(); }\n\
                   const char *s = \"__builtin_FILE\";\n";
    let plain = scan(&plain_of(literal), false).unwrap();
    assert_eq!(plain.occurrences.len(), 1);
    assert!(!plain.file_name_only);
    let marked = scan(literal, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&marked))),
        Decision::AnsweredByCopy
    );
}

/// Card CONF-17: the substring test the admission and every launch share.
#[test]
fn file_name_only_reads_every_builtin_file_spelling() {
    assert!(file_name_only("__builtin_FILE_NAME()"));
    assert!(file_name_only(
        "a = __builtin_FILE_NAME(); b = __builtin_FILE_NAME();"
    ));
    assert!(!file_name_only(""));
    assert!(!file_name_only("int plain;"));
    assert!(!file_name_only("__builtin_FILE()"));
    assert!(!file_name_only("__builtin_FILE_NAME(); __builtin_FILE();"));
    assert!(!file_name_only("__builtin_FILEX; __builtin_FILE_NAME();"));
    assert!(!file_name_only("__builtin_FILE"));
}

/// Card CONF-17: the last component every host's Clang takes alike.
#[test]
fn the_portable_last_component_is_the_part_after_the_last_slash() {
    for (spelled, expected) in [
        ("unit.c", Some("unit.c")),
        ("src/unit.c", Some("unit.c")),
        ("/abs/src/unit.c", Some("unit.c")),
        ("./unit.c", Some("unit.c")),
        ("src//unit.c", Some("unit.c")),
        ("C:/work/src/unit.c", Some("unit.c")),
        // Windows splits at `\`, POSIX does not.
        ("src\\unit.c", None),
        ("src/a\\unit.c", None),
        // A drive-relative name: Windows strips `C:`, POSIX does not.
        ("C:unit.c", None),
        ("src/", None),
        ("src/.", None),
        ("src/..", None),
        ("", None),
    ] {
        assert_eq!(portable_last_component(spelled), expected, "{spelled}");
    }
    assert_eq!(
        answer_spelling("src/unit.c", "__builtin_FILE_NAME()"),
        "unit.c"
    );
    assert_eq!(
        answer_spelling("src/unit.c", "__builtin_FILE()"),
        "src/unit.c"
    );
    assert_eq!(answer_spelling("src/unit.c", "int plain;"), "src/unit.c");
    assert_eq!(
        answer_spelling("src\\unit.c", "__builtin_FILE_NAME()"),
        "src\\unit.c"
    );
}

#[test]
fn only_a_declared_file_carries_the_prefix_map() {
    // Card FIX-WIN-BUILTIN-FILE: the map is always followed by
    // `-fno-file-reproducible`, which keeps Clang from rewriting the remapped
    // name with the target's separator (`src\unit.c` under a Windows target).
    let declared = CSourceInput::DeclaredFile {
        spelled: "src/unit.c".to_owned(),
        directory: std::path::PathBuf::from("/work"),
    };
    for text in ["", "int plain;", "__builtin_FILE()"] {
        assert_eq!(
            frontend_source_location_flags(&declared, text),
            Some([
                "-fmacro-prefix-map=<stdin>=src/unit.c".to_owned(),
                "-fno-file-reproducible".to_owned(),
            ])
        );
    }
    // Card CONF-17: a text naming only `__builtin_FILE_NAME` maps to the
    // last component.
    assert_eq!(
        frontend_source_location_flags(&declared, "__builtin_FILE_NAME()"),
        Some([
            "-fmacro-prefix-map=<stdin>=unit.c".to_owned(),
            "-fno-file-reproducible".to_owned(),
        ])
    );
    for text in ["", "__builtin_FILE()", "__builtin_FILE_NAME()"] {
        assert_eq!(
            frontend_source_location_flags(&CSourceInput::AnonymousText, text),
            None
        );
        assert_eq!(
            frontend_source_location_flags(&CSourceInput::HistoricalStdin, text),
            None
        );
    }
    for spelled in ["unit.c", "src/unit.c", "src\\unit.c", "C:unit.c"] {
        assert_eq!(
            has_directory_part(spelled),
            spelled != "unit.c",
            "{spelled}"
        );
    }
}

// --- Clang controls ---

fn clang_available() -> bool {
    match std::env::var("QCORE_CLANG") {
        Ok(path) => !path.trim().is_empty(),
        Err(_) => crate::clang::command().is_ok(),
    }
}

struct Fixture {
    directory: std::path::PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let directory =
            std::env::temp_dir().join(format!("qcore-conf08-{tag}-{}", std::process::id()));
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

/// Card FIX-WIN-BUILTIN-FILE: the answer keeps the spelling exactly, `./`
/// and doubled separators included, as the direct compile answers it. Without
/// `-fno-file-reproducible`, `-fmacro-prefix-map` turns on Clang's
/// `UseTargetPathSeparator`, which answered `src/unit.c` for `./src/unit.c`
/// under a POSIX target and `src\unit.c` for `src/unit.c` under a Windows
/// target (measured with Clang 21.1.8), while the direct compile answers the
/// spelling.
#[test]
fn the_answer_keeps_the_spelling_without_target_separator_rewriting() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("spelling");
    for spelled in ["./src/unit.c", "src//unit.c", "src/./unit.c"] {
        let source = format!(
            "{}const char *where(void) {{ return __builtin_FILE(); }}\n",
            asserts_answer("__builtin_FILE()", spelled)
        );
        let unit = fixture.declared(spelled, &source);
        if let Err(error) = validate_unrestricted_c11(&unit) {
            panic!("{spelled}: {error:?}");
        }
    }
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
    let ast = crate::typed_c_ast::translation_unit_ast(&preprocessed, &unit).unwrap();
    let text = ast.to_string();
    assert!(text.contains("\"char[11]\""), "{text}");
    assert!(!text.contains("\"char[8]\""), "{text}");
}

#[test]
fn builtin_file_name_answers_a_bare_spelling_and_a_directory() {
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
    // Card CONF-17: spelled `src/unit.c`, the direct answer is `unit.c`.
    // The text names only `__builtin_FILE_NAME`, so the frontend's map
    // answers the last component, and the syntax phase checks it.
    let unit = fixture.declared("src/unit.c", &source);
    assert!(direct_compile_accepts(&fixture.directory, "src/unit.c"));
    validate_unrestricted_c11(&unit).unwrap();
    // The same from an absolute spelling, as a compilation database writes it.
    let absolute = fixture.directory.join("src/unit.c");
    let absolute = absolute.to_str().unwrap();
    if portable_last_component(absolute) == Some("unit.c") {
        validate_unrestricted_c11(&fixture.declared(absolute, &source)).unwrap();
    } else if copies_absolute_paths() {
        // A Windows host's temporary directory spells `\\`: the copy answers.
        answers_as_the_direct_compile(&fixture, absolute, &source);
    }
    // The twin asserting the CONF-08 answer, the whole spelling, is rejected
    // by the syntax phase: the frontend no longer answers it.
    let whole = format!(
        "{}const char *name(void) {{ return __builtin_FILE_NAME(); }}\n",
        asserts_answer("__builtin_FILE_NAME()", "src/unit.c")
    );
    assert!(matches!(
        validate_unrestricted_c11(&fixture.declared("src/unit.c", &whole)),
        Err(LegacyCError::ProductionParserRejected(_))
    ));
    // Both builtins against a directory part: one map cannot answer both, so
    // the frontend phases read the copy.
    let both = format!(
        "{source}{}const char *file(void) {{ return __builtin_FILE(); }}\n",
        asserts_answer("__builtin_FILE()", "src/unit.c")
    );
    answers_as_the_direct_compile(&fixture, "src/unit.c", &both);
    // An input the copy cannot present (a space in its spelling) refuses.
    std::fs::create_dir(fixture.directory.join("a dir")).unwrap();
    let reason = refusal(&fixture.declared("a dir/unit.c", &both));
    assert!(reason.contains("__builtin_FILE_NAME"), "{reason}");
    assert!(reason.contains("directory part"), "{reason}");
}

/// The direct compile accepts the unit, whose assertions spell its answers,
/// and so do the gateway's phases, reading the copy.
fn answers_as_the_direct_compile(fixture: &Fixture, spelled: &str, source: &str) -> String {
    let unit = fixture.declared(spelled, source);
    assert!(
        direct_compile_accepts(&fixture.directory, spelled),
        "{spelled}: the control is wrong\n{source}"
    );
    let preprocessed =
        validate_unrestricted_c11(&unit).unwrap_or_else(|error| panic!("{spelled}: {error:?}"));
    assert!(
        frontend_copy::admitted(&unit.input, &preprocessed)
            .unwrap()
            .is_some(),
        "{spelled}: not the copy transport"
    );
    preprocessed
}

/// Card CONF-17: the typed AST folds the last component for a text naming
/// only `__builtin_FILE_NAME` (`unit.c`, 6 characters; the CONF-08 map would
/// fold `src/unit.c`, 10).
#[test]
fn the_typed_ast_phase_folds_the_last_component() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("ast-name");
    let source = "char probe[__builtin_strlen(__builtin_FILE_NAME()) + 1];\n";
    let unit = fixture.declared("src/unit.c", source);
    let preprocessed = validate_unrestricted_c11(&unit).unwrap();
    let ast = crate::typed_c_ast::translation_unit_ast(&preprocessed, &unit).unwrap();
    let text = ast.to_string();
    assert!(text.contains("\"char[7]\""), "{text}");
    assert!(!text.contains("\"char[11]\""), "{text}");
}

/// Card CONF-17 (rule 11ab's "do not read a declared unit's text in a
/// frontend phase without `append_frontend_text`"): the analysed source
/// context's own Clang reads carry the request's input identity. At base
/// they were built with the default (anonymous) input, so the analysis AST
/// answered `<stdin>` (7 characters, `char[8]`) for a unit admitted with
/// `src/unit.c` (10, `char[11]`).
#[test]
fn the_analysed_source_context_answers_as_the_admitted_frontend() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("context");
    let source = "void f(void) { char probe[__builtin_strlen(__builtin_FILE()) + 1]; \
                  probe[0] = 0; }\n";
    let unit = fixture.declared("src/unit.c", source);
    let preprocessed = validate_unrestricted_c11(&unit).unwrap();
    let request = crate::legacy_c::LegacyCertificateRequest {
        include_paths: Vec::new(),
        definitions: Vec::new(),
        preprocessor_options: Vec::new(),
        input: unit.input.clone(),
    };
    let _scope = crate::typed_access_path::enter_source(
        &preprocessed,
        crate::legacy_c::CCompilerDialect::C11,
        Some(&request),
    );
    let definition = crate::typed_access_path::definition_ast("f").unwrap();
    let text = definition.to_string();
    assert!(text.contains("\"char[11]\""), "{text}");
    assert!(!text.contains("\"char[8]\""), "{text}");
}

/// Whether the temporary directory's own path is one the copy transport
/// presents. The fixtures add only characters it accepts, so a control that
/// asks this is skipped for the host's spelling and never for its own.
fn copies_absolute_paths() -> bool {
    let probe = std::env::temp_dir().join("unit.c");
    probe
        .to_str()
        .is_some_and(|probe| frontend_copy::placement(probe).is_some())
}

/// How Clang names `file`, included by a quoted name from a unit in
/// `directory`: it joins the two with the host's separator, so a Windows host
/// answers `src\h.h` (`HeaderSearch::LookupFile`, `llvm::sys::path::append`).
fn included(directory: &str, file: &str) -> String {
    format!("{directory}{}{file}", std::path::MAIN_SEPARATOR)
}

/// The declarations every copy control uses: the two answers, asserted, an
/// anonymous record, and an array whose extent folds the answer.
fn presumed_body(file: &str, name: &str) -> String {
    format!(
        "{}{}struct {{ int a; }} anonymous;\n\
         char probe[__builtin_strlen(__builtin_FILE()) + 1];\n\
         static inline const char *in_header(void) {{ return __builtin_FILE(); }}\n",
        asserts_answer("__builtin_FILE()", file),
        asserts_answer("__builtin_FILE_NAME()", name),
    )
}

/// The type Clang spells for `variable` in the typed AST of `unit`.
fn spelled_type(preprocessed: &str, unit: &C11TranslationUnit<'_>, variable: &str) -> String {
    let ast = crate::typed_c_ast::translation_unit_ast(preprocessed, unit).unwrap();
    let node = ast["inner"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["name"] == variable)
        .unwrap();
    node["type"]["qualType"].as_str().unwrap().to_owned()
}

#[test]
fn an_occurrence_presumed_in_a_header_is_answered_from_the_copy() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("header");
    std::fs::create_dir(fixture.directory.join("inc")).unwrap();
    std::fs::create_dir(fixture.directory.join("work")).unwrap();
    let extent = |presumed: &str| format!("char[{}]", presumed.len() + 1);
    // Clang names a quoted include by its includer's directory.
    for (include, header) in [("h.h", "src/h.h"), ("../inc/g.h", "inc/g.h")] {
        let presumed = &included("src", include);
        fixture.write(header, &presumed_body(presumed, &header[4..]));
        let source = format!("#include \"{include}\"\nint unit;\n");
        let preprocessed = answers_as_the_direct_compile(&fixture, "src/unit.c", &source);
        let unit = fixture.declared("src/unit.c", &source);
        assert_eq!(
            spelled_type(&preprocessed, &unit, "probe"),
            extent(presumed)
        );
        // An anonymous record is spelled in the presumed file, at the analysed
        // text's coordinates. Clang's type printer writes a relative file with
        // `/` on every host.
        let printed = presumed.replace('\\', "/");
        assert!(
            spelled_type(&preprocessed, &unit, "anonymous").contains(&format!(" at {printed}:")),
            "{presumed}"
        );
    }

    // A unit built from another directory presumes a climbing path.
    let climbing = &included("../src", "h.h");
    fixture.write("src/h.h", &presumed_body(climbing, "h.h"));
    let source = "#include \"h.h\"\nint unit;\n";
    let unit = fixture.declared_from("work", "../src/unit.c", source);
    assert!(direct_compile_accepts(
        &fixture.directory.join("work"),
        "../src/unit.c"
    ));
    let preprocessed = validate_unrestricted_c11(&unit).unwrap();
    assert_eq!(
        spelled_type(&preprocessed, &unit, "probe"),
        extent(climbing)
    );

    // An absolute header is remapped, and the header itself is not read: its
    // bytes are not the analysed text's.
    let absolute = fixture.directory.join("inc/abs.h");
    let absolute = absolute.to_str().unwrap();
    if copies_absolute_paths() {
        fixture.write("inc/abs.h", &presumed_body(absolute, "abs.h"));
        let source = format!("#include \"{absolute}\"\nint only_in_the_unit;\n");
        let preprocessed = answers_as_the_direct_compile(&fixture, "src/unit.c", &source);
        let unit = fixture.declared("src/unit.c", &source);
        assert_eq!(
            spelled_type(&preprocessed, &unit, "probe"),
            extent(absolute)
        );
        assert_eq!(
            spelled_type(&preprocessed, &unit, "only_in_the_unit"),
            "int"
        );
    }
}

/// The twin asserting the map's answer is rejected: the frontend no longer
/// answers the unit's spelling for a header's occurrence.
#[test]
fn a_header_occurrence_is_not_answered_with_the_unit() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("header-twin");
    for wrong in ["src/unit.c", "<stdin>"] {
        fixture.write("src/h.h", &asserts_answer("__builtin_FILE()", wrong));
        let unit = fixture.declared("src/unit.c", "#include \"h.h\"\nint unit;\n");
        assert!(!direct_compile_accepts(&fixture.directory, "src/unit.c"));
        assert!(
            matches!(
                validate_unrestricted_c11(&unit),
                Err(LegacyCError::ProductionParserRejected(_))
            ),
            "{wrong}"
        );
    }
}

/// Every frontend phase of a copied unit reads the copy: the analysis
/// context's reads, a probe appended to the unit, the layout dump, the link
/// reader's view and a reader that lost the unit's input.
#[test]
fn every_phase_of_a_copied_unit_reads_the_copy() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("copy-phases");
    fixture.write(
        "src/h.h",
        "struct box { char name[__builtin_strlen(__builtin_FILE()) + 1]; };\n\
         int take(char (*p)[__builtin_strlen(__builtin_FILE()) + 1]);\n\
         static inline void f(void) { char probe[__builtin_strlen(__builtin_FILE()) + 1]; \
         probe[0] = 0; }\n",
    );
    // `src/h.h` has 7 characters, as `<stdin>` has; name the unit so that no
    // wrong answer has the right length.
    let source = "#include \"../src/h.h\"\nint unit;\n";
    let presumed = "src/../src/h.h";
    let unit = fixture.declared("src/unit.c", source);
    let preprocessed = validate_unrestricted_c11(&unit).unwrap();
    let extent = presumed.len() + 1;
    let request = crate::legacy_c::LegacyCertificateRequest {
        include_paths: Vec::new(),
        definitions: Vec::new(),
        preprocessor_options: Vec::new(),
        input: unit.input.clone(),
    };
    let expected = format!("\"char[{extent}]\"");
    {
        let _scope = crate::typed_access_path::enter_source(
            &preprocessed,
            crate::legacy_c::CCompilerDialect::C11,
            Some(&request),
        );
        let definition = crate::typed_access_path::definition_ast("f").unwrap();
        assert!(definition.to_string().contains(&expected), "{definition}");
        assert_eq!(
            crate::typed_access_path::analysed_unit_constants(&["sizeof(struct box)".to_owned()])
                .get("sizeof(struct box)"),
            Some(&(extent as i128))
        );
        let layouts = crate::typed_access_path::record_layout_dump().unwrap();
        assert!(layouts.contains(&format!("[sizeof={extent},")), "{layouts}");
        assert!(crate::typed_access_path::appended_declarations("int added;", "added").is_some());
    }
    let call = crate::link_call_type::read(
        &preprocessed,
        &request,
        crate::legacy_c::CCompilerDialect::C11,
        "take",
    )
    .unwrap();
    assert!(call.signature.contains(&extent.to_string()), "{call:?}");
    let anonymous = C11TranslationUnit {
        source: &preprocessed,
        ..C11TranslationUnit::default()
    };
    let ast = crate::typed_c_ast::translation_unit_ast(&preprocessed, &anonymous).unwrap();
    assert!(ast.to_string().contains(&expected));
    let numeric = crate::c_numeric_obligations::typed_ast(
        &C11TranslationUnit {
            source: &preprocessed,
            input: unit.input.clone(),
            ..C11TranslationUnit::default()
        },
        crate::c_numeric_obligations::NumericTarget::Default,
    )
    .unwrap();
    assert!(numeric.to_string().contains(&expected));
    // A text of the same unit that is not the admitted one is refused.
    let changed = preprocessed.replace("unit", "other");
    let error = crate::typed_c_ast::translation_unit_ast(&changed, &unit).unwrap_err();
    assert!(error.contains("digest differs"), "{error}");
}

/// A copied unit's certificate context is reproducible, and one analysed text
/// of one input cannot be admitted under two presumed files.
#[test]
fn a_copied_unit_binds_its_presumed_file() {
    if !clang_available() {
        return;
    }
    let body = "static inline int in_header(void) { return __builtin_FILE()[0] != 0; }\n";
    let context = |fixture: &Fixture, header: &str| {
        fixture.write(header, body);
        let source = format!("#include \"{}\"\nint unit;\n", &header[4..]);
        let unit = fixture.declared("src/unit.c", &source);
        crate::legacy_c::legacy_certificate_expected_context(&unit)
            .unwrap()
            .input_identity
    };
    let fixture = Fixture::new("copy-identity");
    let first = context(&fixture, "src/a.h");
    assert_eq!(first, context(&fixture, "src/a.h"));
    // The same analysed text presumed elsewhere is refused in this process:
    // a launch cache keyed on input and text could not tell the two apart.
    fixture.write("src/b.h", body);
    let source = "#include \"b.h\"\nint unit;\n";
    let reason = refusal(&fixture.declared("src/unit.c", source));
    assert!(reason.contains("another presumed file"), "{reason}");
}

/// A reader that rebuilds a prepared unit takes its input from the
/// preparation: the declared one when the analysed text names the builtin,
/// and the anonymous one such readers always used otherwise.
#[test]
fn a_rebuilt_unit_answers_as_the_prepared_one() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("rebuilt");
    let rebuilt = |source: &str| {
        let prepared =
            crate::legacy_c::prepare_translation_unit(&fixture.declared("src/unit.c", source));
        let text = prepared.preprocessed_source().unwrap().to_owned();
        let input = prepared.frontend_input();
        let unit = C11TranslationUnit {
            source,
            input: input.clone(),
            ..C11TranslationUnit::default()
        };
        (input, spelled_type(&text, &unit, "probe"))
    };
    let probe = "char probe[__builtin_strlen(__builtin_FILE()) + 1];\n";
    // The map's answer, then the copy's.
    assert_eq!(rebuilt(probe).1, "char[11]");
    // Another text: one input and text keep one presumed file per process.
    let renamed = format!("#line 1 \"generated/unit.c\"\n{probe}int renamed;\n");
    assert_eq!(rebuilt(&renamed).1, "char[17]");
    assert_eq!(
        rebuilt("char probe[3];\n"),
        (CSourceInput::AnonymousText, "char[3]".to_owned())
    );
}

/// What the copy changes in the typed AST: node ids aside, only the spelling
/// of the analysed text's file (`<stdin>` before, the presumed file now), in
/// locations and in anonymous type names. Offsets, lines, columns and every
/// other type are the standard-input frontend's.
#[test]
fn the_copy_changes_only_the_file_spelling() {
    if !clang_available() {
        return;
    }
    // `file` as a JSON string spells it, and as the type printer does.
    fn normal(node: &serde_json::Value, file: &str) -> String {
        fn strip(node: &mut serde_json::Value) {
            match node {
                serde_json::Value::Object(map) => {
                    map.retain(|key, _| {
                        !matches!(
                            key.as_str(),
                            "id" | "previousDecl" | "parentDeclContextId" | "referencedMemberDecl"
                        )
                    });
                    map.values_mut().for_each(strip);
                }
                serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
                _ => {}
            }
        }
        let mut node = node.clone();
        strip(&mut node);
        node.to_string()
            .replace(&file.replace('\\', "\\\\"), "@")
            .replace(&file.replace('\\', "/"), "@")
    }
    let fixture = Fixture::new("copy-ast");
    let body = "struct { int a; } anonymous;\nenum { ONE = 1 } one;\n\
                struct outer { union { int x; char y; } in; } outer;\n\
                static inline int get(struct outer *o) { return o->in.x + anonymous.a; }\n";
    fixture.write(
        "src/h.h",
        &format!("{body}const char *where(void) {{ return __builtin_FILE(); }}\n"),
    );
    let unit = fixture.declared("src/unit.c", "#include \"h.h\"\nint unit;\n");
    let preprocessed = validate_unrestricted_c11(&unit).unwrap();
    let copied = crate::typed_c_ast::translation_unit_ast(&preprocessed, &unit).unwrap();
    let historical = C11TranslationUnit {
        source: &preprocessed,
        input: CSourceInput::HistoricalStdin,
        ..C11TranslationUnit::default()
    };
    let piped = crate::typed_c_ast::translation_unit_ast(&preprocessed, &historical).unwrap();
    assert!(normal(&copied, &included("src", "h.h")) == normal(&piped, "<stdin>"));
    assert!(
        copied
            .to_string()
            .contains("(unnamed struct at src/h.h:1:1)")
    );
    assert!(!copied.to_string().contains("<stdin>"));
}

/// Card `CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES`: occurrences presumed in
/// several presentable files (two headers, header and unit, unit and `#line`
/// rename, or same-line occurrences) are answered from a `#line`-marked copy
/// exactly as the direct compile answers them.
#[test]
fn occurrences_presumed_in_several_files_are_answered_from_the_marked_copy() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("two-files");
    let a_presumed = included("src", "a.h");
    let b_presumed = included("src", "b.h");
    fixture.write(
        "src/a.h",
        &format!(
            "{}{}char probe_a[__builtin_strlen(__builtin_FILE()) + 1];\n\
             static inline const char *a(void) {{ return __builtin_FILE(); }}\n",
            asserts_answer("__builtin_FILE()", &a_presumed),
            asserts_answer("__builtin_FILE_NAME()", "a.h"),
        ),
    );
    fixture.write(
        "src/b.h",
        &format!(
            "{}{}char probe_b[__builtin_strlen(__builtin_FILE()) + 1];\n\
             static inline const char *b(void) {{ return __builtin_FILE_NAME(); }}\n",
            asserts_answer("__builtin_FILE()", &b_presumed),
            asserts_answer("__builtin_FILE_NAME()", "b.h"),
        ),
    );

    // 1. Two headers.
    let two_headers = "#include \"a.h\"\n#include \"b.h\"\nint unit;\n";
    let preprocessed = answers_as_the_direct_compile(&fixture, "src/unit.c", two_headers);
    let unit = fixture.declared("src/unit.c", two_headers);
    assert_eq!(
        spelled_type(&preprocessed, &unit, "probe_a"),
        format!("char[{}]", a_presumed.len() + 1)
    );
    assert_eq!(
        spelled_type(&preprocessed, &unit, "probe_b"),
        format!("char[{}]", b_presumed.len() + 1)
    );

    // 2. A header and the main unit, mixing `__builtin_FILE` and `__builtin_FILE_NAME`.
    let header_and_unit = format!(
        "#include \"a.h\"\n{}{}char probe_unit[__builtin_strlen(__builtin_FILE()) + 1];\n\
         const char *own(void) {{ return __builtin_FILE(); }}\n",
        asserts_answer("__builtin_FILE()", "src/unit.c"),
        asserts_answer("__builtin_FILE_NAME()", "unit.c"),
    );
    let preprocessed = answers_as_the_direct_compile(&fixture, "src/unit.c", &header_and_unit);
    let unit = fixture.declared("src/unit.c", &header_and_unit);
    assert_eq!(
        spelled_type(&preprocessed, &unit, "probe_a"),
        format!("char[{}]", a_presumed.len() + 1)
    );
    assert_eq!(
        spelled_type(&preprocessed, &unit, "probe_unit"),
        format!("char[{}]", "src/unit.c".len() + 1)
    );

    // 3. Main unit and a `#line` rename.
    let unit_and_line = format!(
        "{}const char *own(void) {{ return __builtin_FILE_NAME(); }}\n\
         #line 9 \"gen/other.c\"\n{}{}const char *other(void) {{ return __builtin_FILE(); }}\n",
        asserts_answer("__builtin_FILE_NAME()", "unit.c"),
        asserts_answer("__builtin_FILE()", "gen/other.c"),
        asserts_answer("__builtin_FILE_NAME()", "other.c"),
    );
    answers_as_the_direct_compile(&fixture, "src/unit.c", &unit_and_line);

    // 4. Twin asserting the wrong presumed file in the second header is
    // rejected by Clang, just as in direct compile.
    fixture.write(
        "src/wrong_b.h",
        &asserts_answer("__builtin_FILE()", &a_presumed),
    );
    let wrong_unit = fixture.declared(
        "src/unit.c",
        "#include \"a.h\"\n#include \"wrong_b.h\"\nint u;\n",
    );
    assert!(!direct_compile_accepts(&fixture.directory, "src/unit.c"));
    assert!(matches!(
        validate_unrestricted_c11(&wrong_unit),
        Err(LegacyCError::ProductionParserRejected(_))
    ));
}

/// Card `CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES`: when occurrences are
/// presumed in several files and ANY presumed file has an unpresentable
/// spelling (or absent absolute path), the unit is refused fail-closed.
#[test]
fn several_presumed_files_with_any_unpresentable_spelling_are_refused() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("two-files-unpresentable");
    fixture.write(
        "src/a.h",
        "static inline const char *a(void) { return __builtin_FILE(); }\n",
    );
    for bad in [
        "/no/such/dir/x.c",
        "<stdin>",
        "-x.c",
        "@x.c",
        "a b.c",
        "",
        "caf\\351.c",
    ] {
        let source = format!(
            "#include \"a.h\"\n\
             #line 9 \"{bad}\"\n\
             const char *other(void) {{ return __builtin_FILE(); }}\n"
        );
        let reason = refusal(&fixture.declared("src/unit.c", &source));
        assert!(reason.contains("__builtin_FILE"), "{bad}: {reason}");
        assert!(
            reason.contains("other than the declared input"),
            "{bad}: {reason}"
        );
        assert!(reason.contains("cannot be presented"), "{bad}: {reason}");
    }
}

/// A macro defined in a header is presumed where it is expanded.
#[test]
fn a_header_macro_is_presumed_in_the_unit() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("header-macro");
    fixture.write("src/m.h", "#define HERE __builtin_FILE()\n");
    let source = format!(
        "#include \"m.h\"\n{}const char *here(void) {{ return HERE; }}\n",
        asserts_answer("HERE", "src/unit.c")
    );
    let unit = fixture.declared("src/unit.c", &source);
    validate_unrestricted_c11(&unit).unwrap();
}

#[test]
fn a_line_rename_is_answered_from_the_copy_and_a_renumbering_from_the_map() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("line");
    for (renamed, name) in [
        ("other.c", "other.c"),
        ("gen/../lib/parse.y", "parse.y"),
        // The rename is source text: it climbs, and nothing is written there.
        ("../../../../escaped.c", "escaped.c"),
    ] {
        let source = format!("#line 40 \"{renamed}\"\n{}", presumed_body(renamed, name));
        let preprocessed = answers_as_the_direct_compile(&fixture, "src/unit.c", &source);
        let unit = fixture.declared("src/unit.c", &source);
        assert_eq!(
            spelled_type(&preprocessed, &unit, "probe"),
            format!("char[{}]", renamed.len() + 1)
        );
    }
    let mut above = fixture.directory.clone();
    while above.pop() {
        assert!(!above.join("escaped.c").exists(), "{}", above.display());
    }
    // A rename the transport cannot present keeps its refusal: an absolute
    // file the host has not, standard input's own name, an option.
    for renamed in [
        "/no/such/dir/x.c",
        "<stdin>",
        "-x.c",
        "@x.c",
        "a b.c",
        "",
        "caf\\351.c",
    ] {
        let source =
            format!("#line 40 \"{renamed}\"\nconst char *f(void) {{ return __builtin_FILE(); }}\n");
        let reason = refusal(&fixture.declared("src/unit.c", &source));
        assert!(reason.contains("`#line` rename"), "{renamed}: {reason}");
    }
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

// --- Card CONF-11: `__builtin_LINE` / `__builtin_COLUMN` ---

#[test]
fn the_scan_reads_the_coordinate_builtins() {
    let text = "int l = __builtin_LINE();\nint c = __builtin_COLUMN(); const char *f = __builtin_FILE();\n";
    let plain = scan(text, false).unwrap();
    let read = plain
        .occurrences
        .iter()
        .map(|occurrence| (occurrence.builtin, occurrence.line))
        .collect::<Vec<_>>();
    assert_eq!(
        read,
        [(Builtin::Line, 1), (Builtin::Column, 2), (Builtin::File, 2)]
    );
    assert!(Builtin::Line.is_coordinate() && Builtin::Column.is_coordinate());
    assert!(!Builtin::File.is_coordinate() && !Builtin::FileName.is_coordinate());
    // Even with every FILE check passing, `__builtin_COLUMN` refuses.
    let marked = "# 1 \"src/unit.c\"\nint l = __builtin_LINE();\n\
                  int c = __builtin_COLUMN(); const char *f = __builtin_FILE();\n";
    let facts = declared_file_facts("src/unit.c", &plain, scan(marked, true).as_ref());
    assert!(
        facts.streams_pair && facts.all_presumed_main && facts.line_occurs && facts.column_occurs
    );
    assert_eq!(decide(facts), Decision::RefusedLineColumnCoordinates);
    assert!(!decide(facts).admits());

    // `__builtin_LINE` alone (without `__builtin_COLUMN`) tracks its presumed
    // line from the line-marked stream and is answered via a `#line`-marked copy.
    let line_plain_text = "int l = __builtin_LINE();\n";
    let line_marked_text = "# 1 \"src/unit.c\"\n\n\n\nint l = __builtin_LINE();\n";
    let line_plain = scan(line_plain_text, false).unwrap();
    let line_marked = scan(line_marked_text, true).unwrap();
    assert_eq!(line_marked.occurrences[0].presumed_line, Some(4));
    let line_facts = declared_file_facts("src/unit.c", &line_plain, Some(&line_marked));
    assert!(
        line_facts.line_occurs
            && !line_facts.column_occurs
            && line_facts.streams_pair
            && line_facts.all_presumed_transportable
    );
    assert_eq!(decide(line_facts), Decision::AnsweredByMarkedCopy);
    assert!(decide(line_facts).admits());

    // An unmarked or zero-line occurrence keeps the fail-closed refusal.
    let zero_marked = scan("# 0 \"src/unit.c\"\nint l = __builtin_LINE();\n", true).unwrap();
    assert_eq!(zero_marked.occurrences[0].presumed_line, None);
    let zero_facts = declared_file_facts("src/unit.c", &line_plain, Some(&zero_marked));
    assert!(!zero_facts.all_presumed_transportable);
    assert_eq!(decide(zero_facts), Decision::RefusedLineColumnCoordinates);
}

/// Whether a direct compile of `spelled` from `directory` accepts the unit.
fn direct_compile_accepts(directory: &std::path::Path, spelled: &str) -> bool {
    crate::clang::command()
        .unwrap()
        .args(["-x", "c", "-std=c11", "-fsyntax-only", spelled])
        .current_dir(directory)
        .output()
        .unwrap()
        .status
        .success()
}

/// The CONF-08 measurement: a line-4 occurrence after an include and two
/// blank lines. The direct compile answers 4; the `-E -P` text puts it on
/// line 2. Card `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND` answers this via a
/// `#line`-marked copy.
const LINE_UNIT: &str =
    "#include \"h.h\"\n\n\n_Static_assert(__builtin_LINE() == 4, \"line\");\nint unit;\n";

/// Twin asserting the wrong `-E -P` line (2): rejected by both direct compile
/// and the marked-copy frontend.
const LINE_UNIT_WRONG_LINE: &str =
    "#include \"h.h\"\n\n\n_Static_assert(__builtin_LINE() == 2, \"line\");\nint unit;\n";

/// A column-32 occurrence after a comment `-E -P` drops (it answers 17).
const COLUMN_UNIT: &str =
    "_Static_assert(/* a comment */ __builtin_COLUMN() == 32, \"col\");\nint unit;\n";

#[test]
fn a_declared_line_builtin_is_answered_from_the_marked_copy_and_column_stays_refused() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("conf11-declared");
    fixture.write("src/h.h", "int in_header;\n");

    // Positive control: `__builtin_LINE` is answered with the presumed line 4
    // (not the `-E -P` line 2), matching the direct compile.
    let line_unit = fixture.declared("src/unit.c", LINE_UNIT);
    assert!(direct_compile_accepts(&fixture.directory, "src/unit.c"));
    validate_unrestricted_c11(&line_unit).unwrap();

    // Negative control: asserting the `-E -P` line (2) is rejected by Clang.
    let wrong_unit = fixture.declared("src/unit.c", LINE_UNIT_WRONG_LINE);
    assert!(!direct_compile_accepts(&fixture.directory, "src/unit.c"));
    assert!(matches!(
        validate_unrestricted_c11(&wrong_unit),
        Err(LegacyCError::ProductionParserRejected(_))
    ));

    // Fail-closed control: `__builtin_COLUMN` stays refused with no marked run.
    let column_unit = fixture.declared("src/unit.c", COLUMN_UNIT);
    assert!(direct_compile_accepts(&fixture.directory, "src/unit.c"));
    let reason = refusal(&column_unit);
    assert!(reason.contains("__builtin_COLUMN"), "{reason}");
    assert!(reason.contains("coordinates"), "{reason}");
    let prepared = prepare_translation_unit(&column_unit);
    assert!(prepared.validation_error().is_some());
    let plain = prepared.metrics().plain_preprocessing;
    assert_eq!(plain.outcome, PreparationStageOutcome::Failed);
    assert_eq!(plain.clang_invocations, 1);
}

#[test]
fn a_line_builtin_in_headers_macros_and_multiple_sites_matches_direct_compile() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("line-marked-multi");
    fixture.write(
        "src/h.h",
        "/* header comment */\n\n\
         _Static_assert(__builtin_LINE() == 3, \"header line 3\");\n\
         #define HERE_LINE __builtin_LINE()\n\
         static inline unsigned in_header_line(void) { return __builtin_LINE(); }\n",
    );
    let source = "\
#include \"h.h\"


_Static_assert(__builtin_LINE() == 4, \"unit line 4\");
/* blank and comment lines dropped by -E -P */

_Static_assert(HERE_LINE == 7, \"macro expanded on line 7\");
_Static_assert(__builtin_LINE() + __builtin_LINE() == 16, \"same line 8\");
#line 42 \"gen/out.c\"
_Static_assert(__builtin_LINE() == 42, \"#line 42\");
int probe_line_len[__builtin_LINE()];
";
    let preprocessed = answers_as_the_direct_compile(&fixture, "src/unit.c", source);
    let unit = fixture.declared("src/unit.c", source);
    assert_eq!(
        spelled_type(&preprocessed, &unit, "probe_line_len"),
        "int[43]"
    );
}

#[test]
fn a_line_builtin_with_untransportable_file_or_forged_marker_is_refused() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("line-marked-refused");
    for bad in ["/no/such/dir/x.c", "<stdin>", "-x.c", "a b.c", "caf\\351.c"] {
        let source = format!(
            "#line 40 \"{bad}\"\n\
             unsigned f(void) {{ return __builtin_LINE(); }}\n"
        );
        let reason = refusal(&fixture.declared("src/unit.c", &source));
        assert!(reason.contains("__builtin_LINE"), "{bad}: {reason}");
        assert!(reason.contains("coordinates"), "{bad}: {reason}");
    }
    // Forged marker in `-E -P` refuses `__builtin_LINE` fail-closed.
    fixture.write(
        "src/f.h",
        "#define HASH #\n#define FORGE HASH 1 \"src/unit.c\"\nFORGE\n\
         static inline unsigned forged(void) { return __builtin_LINE(); }\n",
    );
    let reason = refusal(&fixture.declared("src/unit.c", "#include \"f.h\"\nint unit;\n"));
    assert!(reason.contains("macro-made `#`"), "{reason}");
}

#[test]
fn a_line_builtin_reached_through_a_header_or_macro_is_refused() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("conf11-header");
    fixture.write(
        "src/h.h",
        "#define HERE __builtin_LINE()\n\
         static inline unsigned in_header(void) { return __builtin_COLUMN(); }\n",
    );
    let reason = refusal(&fixture.declared(
        "src/unit.c",
        "#include \"h.h\"\nunsigned here(void) { return HERE; }\n",
    ));
    assert!(reason.contains("__builtin_COLUMN"), "{reason}");
    assert!(reason.contains("coordinates"), "{reason}");
}

#[test]
fn a_unit_mixing_file_and_line_is_answered_and_column_still_refuses() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("conf11-mixed");
    // Mixing `__builtin_FILE` and `__builtin_LINE` is answered via the
    // `#line`-marked copy, with both builtins matching the direct compile.
    let source = format!(
        "\n\n{}const char *f(void) {{ return __builtin_FILE(); }}\n\
         _Static_assert(__builtin_LINE() == 5, \"line 5\");\n\
         unsigned l(void) {{ return __builtin_LINE(); }}\n",
        asserts_answer("__builtin_FILE()", "src/unit.c")
    );
    answers_as_the_direct_compile(&fixture, "src/unit.c", &source);

    // Mixing `__builtin_FILE`, `__builtin_LINE`, and `__builtin_COLUMN`
    // refuses and names `__builtin_COLUMN`.
    let with_column = format!("{source}unsigned c(void) {{ return __builtin_COLUMN(); }}\n");
    let reason = refusal(&fixture.declared("src/unit.c", &with_column));
    assert!(reason.contains("`__builtin_COLUMN`"), "{reason}");
    assert!(reason.contains("coordinates"), "{reason}");
}

#[test]
fn an_anonymous_line_builtin_is_refused_and_the_pinned_route_is_unchanged() {
    if !clang_available() {
        return;
    }
    for source in [
        "unsigned line(void) { return __builtin_LINE(); }\n",
        "unsigned line(void) { return __builtin_LINE() + __builtin_COLUMN(); }\n",
    ] {
        let anonymous = C11TranslationUnit {
            source,
            input: CSourceInput::AnonymousText,
            ..C11TranslationUnit::default()
        };
        let reason = refusal(&anonymous);
        assert!(reason.contains("coordinates"), "{reason}");
    }
    let source = "unsigned line(void) { return __builtin_LINE() + __builtin_COLUMN(); }\n";
    // Constraint 11: the historical route keeps its declared exemption, with
    // no extra Clang run.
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
fn the_line_macro_is_expanded_before_the_frontend_and_stays_admitted() {
    if !clang_available() {
        return;
    }
    // `__LINE__` is answered by the preprocessor, from the source file's own
    // coordinates, so it is not a deferred builtin and is admitted.
    let fixture = Fixture::new("conf11-macro");
    fixture.write("src/h.h", "int in_header;\n");
    let source = "#include \"h.h\"\n\n\n_Static_assert(__LINE__ == 4, \"line\");\nint unit;\n";
    let unit = fixture.declared("src/unit.c", source);
    assert!(direct_compile_accepts(&fixture.directory, "src/unit.c"));
    validate_unrestricted_c11(&unit).unwrap();
    assert_eq!(
        prepare_translation_unit(&unit)
            .metrics()
            .plain_preprocessing
            .clang_invocations,
        1
    );
}

/// Card `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: a `#line`-marked copy
/// must not break JSON AST offset/line indexing of the analysed `-E -P` text,
/// and `PreparedTranslationUnit::frontend_input` must retain the declared
/// input for `__builtin_LINE`-only units.
#[test]
fn marked_copy_preserves_json_ast_offset_and_line_indexing_of_plain_text() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new("line-marked-json-offsets");
    fixture.write("src/h.h", "int in_header;\n");
    let source = "\
#include \"h.h\"


int compute(int x) {
    unsigned line = __builtin_LINE();
    return x + (int)line;
}
";
    let unit = fixture.declared("src/unit.c", source);
    let prepared = prepare_translation_unit(&unit);
    assert!(prepared.validation_error().is_none(), "{prepared:?}");
    assert_eq!(prepared.frontend_input(), unit.input);
    let preprocessed = prepared.preprocessed_source().unwrap();

    // Check `translation_unit_ast`: `compute`'s `loc.offset`, `loc.line`, and
    // `range` must index `preprocessed` (the `-E -P` text), not the shifted
    // `#line`-marked copy.
    let ast = crate::typed_c_ast::translation_unit_ast(preprocessed, &unit).unwrap();
    let func = ast["inner"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["kind"] == "FunctionDecl" && node["name"] == "compute")
        .unwrap();
    let name_offset = func["loc"]["offset"].as_u64().unwrap() as usize;
    assert_eq!(
        preprocessed.get(name_offset..name_offset + "compute".len()),
        Some("compute"),
        "AST offset must index analysed -E -P text: {func}"
    );
    let begin = func["range"]["begin"]["offset"].as_u64().unwrap() as usize;
    let end = func["range"]["end"]["offset"].as_u64().unwrap() as usize
        + func["range"]["end"]["tokLen"].as_u64().unwrap() as usize;
    let slice = preprocessed.get(begin..end).unwrap();
    assert!(
        slice.starts_with("int compute") && slice.ends_with('}'),
        "{slice}"
    );

    let expected_line = preprocessed[..name_offset]
        .bytes()
        .filter(|&b| b == b'\n')
        .count() as u64
        + 1;
    assert_eq!(func["loc"]["line"].as_u64(), Some(expected_line));

    // Check `typed_access_path` (`translation_unit_ast_read` + `node_tokens`
    // + `node_line`) on the same `__builtin_LINE` unit.
    let request = crate::legacy_c::LegacyCertificateRequest {
        include_paths: Vec::new(),
        definitions: Vec::new(),
        preprocessor_options: Vec::new(),
        input: unit.input.clone(),
    };
    let _scope = crate::typed_access_path::enter_source(
        preprocessed,
        crate::legacy_c::CCompilerDialect::C11,
        Some(&request),
    );
    let def = crate::typed_access_path::definition_ast("compute").unwrap();
    let def_offset = def["loc"]["offset"].as_u64().unwrap() as usize;
    assert_eq!(
        preprocessed.get(def_offset..def_offset + "compute".len()),
        Some("compute"),
        "definition_ast offset must index analysed -E -P text"
    );
}
