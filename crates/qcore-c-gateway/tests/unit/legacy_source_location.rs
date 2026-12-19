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

//! Card CONF-08: the source-location admission's decision vectors and its
//! stream readers, without Clang.

use super::*;
use crate::decision_vectors;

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
        Decision::RefusedAnonymousText => "refusedAnonymousText",
        Decision::RefusedForgedMarker => "refusedForgedMarker",
        Decision::RefusedUnpairedStreams => "refusedUnpairedStreams",
        Decision::RefusedPresumedElsewhere => "refusedPresumedElsewhere",
        Decision::RefusedFileNameWithDirectory => "refusedFileNameWithDirectory",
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
                forged_marker: row.bool("forged_marker"),
                streams_pair: row.bool("streams_pair"),
                all_presumed_main: row.bool("all_presumed_main"),
                file_name_occurs: row.bool("file_name_occurs"),
                spelled_has_directory: row.bool("spelled_has_directory"),
            });
            // `Decision::admits` is `QCore.SourceLocationBuiltins.admits`.
            assert_eq!(
                decision.admits(),
                matches!(
                    decision,
                    Decision::NoOccurrence | Decision::HistoricalExemption | Decision::Answered
                )
            );
            decision_name(decision).to_owned()
        },
        |row| row.expected_str().to_owned(),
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
    // A different spelling of the same file is not the spelled input.
    assert_eq!(
        decide(declared_file_facts("./src/unit.c", &plain, Some(&marked))),
        Decision::RefusedPresumedElsewhere
    );
    // The header, `#line` and `FILE_NAME`-with-directory occurrences refuse.
    let plain = scan(&plain_of(MARKED), false).unwrap();
    let marked = scan(MARKED, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&marked))),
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
    // `__builtin_FILE_NAME` in the main file: a bare spelling answers, a
    // directory part does not.
    let name = "# 1 \"unit.c\"\nconst char *f(void) { return __builtin_FILE_NAME(); }\n";
    let plain = scan(&plain_of(name), false).unwrap();
    let marked = scan(name, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("unit.c", &plain, Some(&marked))),
        Decision::Answered
    );
    let name_dir = name.replace("\"unit.c\"", "\"src/unit.c\"");
    let marked = scan(&name_dir, true).unwrap();
    assert_eq!(
        decide(declared_file_facts("src/unit.c", &plain, Some(&marked))),
        Decision::RefusedFileNameWithDirectory
    );
}

#[test]
fn only_a_declared_file_carries_the_prefix_map() {
    assert_eq!(
        frontend_source_location_flag(&CSourceInput::DeclaredFile {
            spelled: "src/unit.c".to_owned(),
            directory: std::path::PathBuf::from("/work"),
        })
        .as_deref(),
        Some("-fmacro-prefix-map=<stdin>=src/unit.c")
    );
    assert_eq!(
        frontend_source_location_flag(&CSourceInput::AnonymousText),
        None
    );
    assert_eq!(
        frontend_source_location_flag(&CSourceInput::HistoricalStdin),
        None
    );
    for spelled in ["unit.c", "src/unit.c", "src\\unit.c", "C:unit.c"] {
        assert_eq!(
            has_directory_part(spelled),
            spelled != "unit.c",
            "{spelled}"
        );
    }
}
