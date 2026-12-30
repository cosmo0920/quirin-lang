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

//! Card CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND: where a presumed file's
//! copy goes, that nothing is ever written outside its private directory,
//! that the copy is bound by digest and removed, and the admission record the
//! launches read. The Clang controls are in `legacy_source_location.rs`.

use super::*;
use std::collections::BTreeSet;

const TEXT: &str = "const char *f(void) { return __builtin_FILE(); }\n";

/// A parent directory of one test, with a neighbour that must stay as it is.
struct Parent(PathBuf);

impl Parent {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("qcore-copy-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("private")).unwrap();
        std::fs::write(path.join("victim.h"), "untouched\n").unwrap();
        Self(path)
    }

    fn private(&self) -> PathBuf {
        self.0.join("private")
    }

    fn entries(&self) -> BTreeSet<PathBuf> {
        fn walk(directory: &Path, out: &mut BTreeSet<PathBuf>) {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if std::fs::symlink_metadata(&path).unwrap().is_dir() {
                    walk(&path, out);
                }
                out.insert(path);
            }
        }
        let mut out = BTreeSet::new();
        walk(&self.0, &mut out);
        out
    }
}

impl Drop for Parent {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn declared(directory: &str) -> CSourceInput {
    CSourceInput::DeclaredFile {
        spelled: "src/unit.c".to_owned(),
        directory: PathBuf::from(directory),
    }
}

fn copy_of(presumed: &str) -> Transport {
    Transport::Copy {
        presumed: presumed.to_owned(),
    }
}

#[test]
fn a_spelling_the_transport_cannot_reproduce_is_not_placed() {
    let relative = |levels| Some(Placement::Relative { levels });
    for (presumed, expected) in [
        ("unit.c", relative(0)),
        ("./unit.c", relative(0)),
        ("src//unit.c", relative(0)),
        ("src/../inc/g.h", relative(0)),
        ("../inc/g.h", relative(1)),
        ("../../../g.h", relative(3)),
        ("a/../../g.h", relative(1)),
        ("", None),
        ("-include", None),
        ("@response", None),
        ("<stdin>", None),
        ("<built-in>", None),
        ("a;b.c", None),
        ("a b.c", None),
        ("a(b).c", None),
        ("a\nb.c", None),
        ("a\0b.c", None),
        ("caf\u{e9}.c", None),
        ("src/", None),
        ("src/.", None),
        ("src/..", None),
        ("..", None),
    ] {
        assert_eq!(placement(presumed), expected, "{presumed:?}");
    }
    assert_eq!(
        placement(&format!("{}x.c", "d/".repeat(MAX_COMPONENTS))),
        None
    );
    let absolute = if cfg!(windows) {
        "C:\\a\\x.c"
    } else {
        "/a/x.c"
    };
    assert_eq!(placement(absolute), Some(Placement::Absolute));
    // An absolute file the host does not have is not presented.
    assert!(!transportable(if cfg!(windows) {
        "C:/no/such/quirin.h"
    } else {
        "/no/such/quirin.h"
    }));
    for (name, ordinary) in [
        ("unit.c", true),
        ("console.c", true),
        ("com10.c", true),
        ("CON", false),
        ("nul.h", false),
        ("com1.c", false),
        ("a:b", false),
        ("a.", false),
    ] {
        assert_eq!(windows_file_name(name), ordinary, "{name}");
    }
}

/// The presumed path comes from source text (`#line 1 "../../victim.h"`): a
/// path that climbs is written inside the private directory, from a deeper
/// working directory, and Clang's operand still resolves to the copy.
#[test]
fn a_climbing_path_never_writes_outside_the_private_directory() {
    let parent = Parent::new("climb");
    let before = parent.entries();
    for presumed in [
        "../victim.h",
        "../../victim.h",
        "../../../../../../../../victim.h",
        "a/../../b/../../victim.h",
        "x/../victim.h",
        "victim.h",
    ] {
        let copy = FrontendCopy::create_in(&parent.private(), presumed, TEXT).unwrap();
        let added = parent
            .entries()
            .difference(&before)
            .cloned()
            .collect::<Vec<_>>();
        assert!(
            added.iter().all(|path| path.starts_with(copy.root())),
            "{presumed}: {added:?}"
        );
        // The operand, resolved by the host as Clang resolves it.
        let opened = std::fs::canonicalize(copy.working.join(presumed)).unwrap();
        assert_eq!(opened, std::fs::canonicalize(copy.file()).unwrap());
        assert_eq!(std::fs::read_to_string(opened).unwrap(), TEXT);
        drop(copy);
        assert_eq!(parent.entries(), before, "{presumed}");
    }
    assert_eq!(
        std::fs::read_to_string(parent.0.join("victim.h")).unwrap(),
        "untouched\n"
    );
}

/// An absolute presumed file is remapped, never written.
#[test]
fn an_absolute_path_is_never_written() {
    let parent = Parent::new("absolute");
    let victim = parent.0.join("victim.h");
    let presumed = victim.to_str().unwrap();
    let host = std::env::temp_dir().join("victim.h");
    if placement(host.to_str().unwrap()).is_none() {
        // The host's temporary directory is outside the portable alphabet.
        assert!(FrontendCopy::create_in(&parent.private(), presumed, TEXT).is_err());
        return;
    }
    let copy = FrontendCopy::create_in(&parent.private(), presumed, TEXT).unwrap();
    assert!(copy.file().starts_with(copy.root()));
    assert_eq!(std::fs::read_to_string(copy.file()).unwrap(), TEXT);
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "untouched\n");
    let mut command = Command::new("clang");
    copy.append_operand(&mut command);
    let arguments = command.get_args().collect::<Vec<_>>();
    assert_eq!(arguments[..3], ["-Xclang", "-remap-file", "-Xclang"]);
    assert_eq!(*arguments.last().unwrap(), presumed);
}

/// A symlink planted where the next private directory would go is neither
/// followed nor reused, and removing a copy does not follow one either.
#[cfg(unix)]
#[test]
fn a_planted_symlink_is_not_followed() {
    let parent = Parent::new("symlink");
    let target = parent.0.join("target");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("kept"), "kept\n").unwrap();
    // The counter is shared, so plant links over a range of coming names.
    let next = NEXT.load(Ordering::Relaxed);
    for index in next..next + 64 {
        std::os::unix::fs::symlink(
            &target,
            parent
                .private()
                .join(format!("quirin-frontend-{}-{index}", std::process::id())),
        )
        .unwrap();
    }
    let copy = FrontendCopy::create_in(&parent.private(), "src/unit.c", TEXT).unwrap();
    assert!(
        !std::fs::symlink_metadata(copy.root())
            .unwrap()
            .file_type()
            .is_symlink()
    );
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(copy.root()).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
    std::os::unix::fs::symlink(&target, copy.root().join("inside")).unwrap();
    drop(copy);
    assert_eq!(
        std::fs::read_to_string(target.join("kept")).unwrap(),
        "kept\n"
    );
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 1);
}

#[test]
fn a_copy_that_changes_is_refused_by_its_digest() {
    let parent = Parent::new("digest");
    let copy = FrontendCopy::create_in(&parent.private(), "inc/g.h", TEXT).unwrap();
    let digest = qcore_schemas::sha256_hex(TEXT.as_bytes());
    copy.verify(&digest).unwrap();
    std::fs::write(copy.file(), "int other;\n").unwrap();
    assert!(copy.verify(&digest).unwrap_err().contains("digest differs"));
    std::fs::remove_file(copy.file()).unwrap();
    assert!(copy.verify(&digest).unwrap_err().contains("unreadable"));
}

#[test]
fn a_failed_copy_and_an_unwinding_launch_leave_nothing() {
    let parent = Parent::new("cleanup");
    let before = parent.entries();
    // `a` must be a directory to walk `a/..` and is then also the file.
    assert!(FrontendCopy::create_in(&parent.private(), "a/../a", TEXT).is_err());
    let long = format!("dir/{}.h", "n".repeat(400));
    assert!(FrontendCopy::create_in(&parent.private(), &long, TEXT).is_err());
    assert_eq!(parent.entries(), before);
    let private = parent.private();
    let unwound = std::panic::catch_unwind(|| {
        let _copy = FrontendCopy::create_in(&private, "../g.h", TEXT).unwrap();
        panic!("a reader failed");
    });
    assert!(unwound.is_err());
    assert_eq!(parent.entries(), before);
    // A parent that does not exist is an error, not a directory made there.
    assert!(FrontendCopy::create_in(&parent.0.join("missing"), "g.h", TEXT).is_err());
    assert!(!parent.0.join("missing").exists());
}

#[test]
fn concurrent_copies_of_one_path_share_nothing() {
    let parent = Parent::new("concurrent");
    let before = parent.entries();
    let private = parent.private();
    std::thread::scope(|scope| {
        for worker in 0..8 {
            let private = &private;
            scope.spawn(move || {
                for round in 0..20 {
                    let text = format!("int w{worker}_{round};\n");
                    let copy = FrontendCopy::create_in(private, "../inc/g.h", &text).unwrap();
                    assert_eq!(std::fs::read_to_string(copy.file()).unwrap(), text);
                    copy.verify(&qcore_schemas::sha256_hex(text.as_bytes()))
                        .unwrap();
                }
            });
        }
    });
    assert_eq!(parent.entries(), before);
}

#[test]
fn a_launch_reads_only_the_admitted_text_of_its_unit() {
    let input = declared("/qcore-copy-test/bound");
    // Nothing admitted: the launch is the one it always was.
    assert_eq!(admitted(&input, TEXT), Ok(None));
    record(&input, TEXT, copy_of("inc/g.h")).unwrap();
    assert_eq!(
        admitted(&input, TEXT),
        Ok(Some(CopyPlan::SingleFile {
            presumed: "inc/g.h".to_owned()
        }))
    );
    // A probe after the admitted bytes, naming no FILE builtin.
    let probed = format!("{TEXT}\nenum probe {{ one = 1 }};\n");
    assert_eq!(
        admitted(&input, &probed),
        Ok(Some(CopyPlan::SingleFile {
            presumed: "inc/g.h".to_owned()
        }))
    );
    let naming = format!("{TEXT}\nint probe[sizeof __builtin_FILE()];\n");
    assert!(admitted(&input, &naming).unwrap_err().contains("appended"));
    // Any other text of the unit that names the builtin: a digest mismatch.
    for other in [
        TEXT.replace('f', "g"),
        format!(" {TEXT}"),
        TEXT[..TEXT.len() - 1].to_owned(),
    ] {
        assert!(
            admitted(&input, &other)
                .unwrap_err()
                .contains("digest differs"),
            "{other}"
        );
    }
    // A text with no FILE builtin never consults the record.
    assert_eq!(admitted(&input, ""), Ok(None));
    assert_eq!(admitted(&input, "int plain;\n"), Ok(None));
    // Another unit's input is not affected, and the pinned route never is.
    assert_eq!(
        admitted(&declared("/qcore-copy-test/elsewhere"), &naming),
        Ok(None)
    );
    assert_eq!(admitted(&CSourceInput::HistoricalStdin, TEXT), Ok(None));
}

#[test]
fn a_reader_without_the_input_is_matched_by_the_text() {
    let text = "const char *anonymous_reader(void) { return __builtin_FILE(); }\n";
    let input = declared("/qcore-copy-test/anonymous");
    assert_eq!(admitted(&CSourceInput::AnonymousText, text), Ok(None));
    record(&input, text, copy_of("inc/a.h")).unwrap();
    assert_eq!(
        admitted(&CSourceInput::AnonymousText, text),
        Ok(Some(CopyPlan::SingleFile {
            presumed: "inc/a.h".to_owned()
        }))
    );
    // Two units, one text, two presumed files: not guessed.
    record(
        &declared("/qcore-copy-test/anonymous-2"),
        text,
        copy_of("inc/b.h"),
    )
    .unwrap();
    assert!(
        admitted(&CSourceInput::AnonymousText, text)
            .unwrap_err()
            .contains("more than one transport")
    );
    assert_eq!(
        admitted(&input, text),
        Ok(Some(CopyPlan::SingleFile {
            presumed: "inc/a.h".to_owned()
        }))
    );
}

#[test]
fn one_input_and_text_keep_one_transport() {
    let text = "const char *one_transport(void) { return __builtin_FILE(); }\n";
    let input = declared("/qcore-copy-test/conflict");
    record(&input, text, copy_of("inc/a.h")).unwrap();
    record(&input, text, copy_of("inc/a.h")).unwrap();
    assert!(record(&input, text, copy_of("inc/b.h")).is_err());
    assert!(record(&input, text, Transport::MappedStdin).is_err());
    assert_eq!(
        admitted(&input, text),
        Ok(Some(CopyPlan::SingleFile {
            presumed: "inc/a.h".to_owned()
        }))
    );
    // The longest admitted prefix is the text the launch reads.
    let longer = format!("{text}const char *second(void) {{ return __builtin_FILE(); }}\n");
    record(&input, &longer, copy_of("inc/c.h")).unwrap();
    assert_eq!(
        admitted(&input, &longer),
        Ok(Some(CopyPlan::SingleFile {
            presumed: "inc/c.h".to_owned()
        }))
    );
    assert_eq!(
        admitted(&input, text),
        Ok(Some(CopyPlan::SingleFile {
            presumed: "inc/a.h".to_owned()
        }))
    );
}

#[test]
fn marked_copy_renders_multi_file_and_same_line_occurrences() {
    let parent = Parent::new("marked-copy");
    let before = parent.entries();
    let multi_line = "const char *a(void) { return __builtin_FILE(); }\n\
                      const char *b(void) { return __builtin_FILE_NAME(); }\n";
    let occ_a = multi_line.find("__builtin_FILE()").unwrap();
    let occ_b = multi_line.find("__builtin_FILE_NAME()").unwrap();
    let occurrences = vec![
        PresumedOccurrence {
            byte_offset: occ_a,
            line: 1,
            presumed: "src/a.h".to_owned(),
            presumed_line: 1,
        },
        PresumedOccurrence {
            byte_offset: occ_b,
            line: 2,
            presumed: "src/b.h".to_owned(),
            presumed_line: 2,
        },
    ];
    let probed = format!("{multi_line}int added;\n");
    let copy =
        FrontendCopy::create_marked_in(&parent.private(), &probed, multi_line.len(), &occurrences)
            .unwrap();
    let rendered = std::fs::read_to_string(copy.file()).unwrap();
    assert_eq!(
        rendered,
        "#line 1 \"src/a.h\"\n\
         const char *a(void) { return __builtin_FILE(); }\n\
         #line 2 \"src/b.h\"\n\
         const char *b(void) { return __builtin_FILE_NAME(); }\n\
         int added;\n"
    );
    drop(copy);
    assert_eq!(parent.entries(), before);

    // Two occurrences on the same line presumed in different files.
    let same_line = "const char *x(void) { return __builtin_FILE(); } \
                     const char *y(void) { return __builtin_FILE(); }\n";
    let first = same_line.find("__builtin_FILE()").unwrap();
    let second = same_line.rfind("__builtin_FILE()").unwrap();
    let same_line_rendered = render_marked_text(
        same_line,
        same_line.len(),
        &[
            PresumedOccurrence {
                byte_offset: first,
                line: 1,
                presumed: "inc/one.h".to_owned(),
                presumed_line: 1,
            },
            PresumedOccurrence {
                byte_offset: second,
                line: 1,
                presumed: "inc/two.h".to_owned(),
                presumed_line: 1,
            },
        ],
    )
    .unwrap();
    assert_eq!(
        same_line_rendered,
        "#line 1 \"inc/one.h\"\n\
         const char *x(void) { return __builtin_FILE(); } const char *y(void) { return \n\
         #line 1 \"inc/two.h\"\n\
         __builtin_FILE(); }\n"
    );

    // Same file with non-contiguous presumed lines (e.g., blank lines dropped
    // by `-E -P`) emits a `#line` directive at each line jump.
    let line_jump = "int a = __builtin_LINE();\nint b = __builtin_LINE();\n";
    let first_line = line_jump.find("__builtin_LINE()").unwrap();
    let second_line = line_jump.rfind("__builtin_LINE()").unwrap();
    let line_jump_rendered = render_marked_text(
        line_jump,
        line_jump.len(),
        &[
            PresumedOccurrence {
                byte_offset: first_line,
                line: 1,
                presumed: "src/unit.c".to_owned(),
                presumed_line: 4,
            },
            PresumedOccurrence {
                byte_offset: second_line,
                line: 2,
                presumed: "src/unit.c".to_owned(),
                presumed_line: 10,
            },
        ],
    )
    .unwrap();
    assert_eq!(
        line_jump_rendered,
        "#line 4 \"src/unit.c\"\n\
         int a = __builtin_LINE();\n\
         #line 10 \"src/unit.c\"\n\
         int b = __builtin_LINE();\n"
    );
}

#[test]
fn marked_copy_refuses_unpresentable_spellings_and_probes_naming_builtin() {
    let text = "const char *a(void) { return __builtin_FILE(); }\n\
                const char *b(void) { return __builtin_FILE(); }\n";
    let occ_a = text.find("__builtin_FILE()").unwrap();
    let occ_b = text.rfind("__builtin_FILE()").unwrap();
    for bad in [
        "<stdin>",
        "-x.c",
        "@x.c",
        "a b.c",
        "",
        "src/",
        if cfg!(windows) {
            "C:/no/such/quirin.h"
        } else {
            "/no/such/quirin.h"
        },
    ] {
        let error = render_marked_text(
            text,
            text.len(),
            &[
                PresumedOccurrence {
                    byte_offset: occ_a,
                    line: 1,
                    presumed: "src/a.h".to_owned(),
                    presumed_line: 1,
                },
                PresumedOccurrence {
                    byte_offset: occ_b,
                    line: 2,
                    presumed: bad.to_owned(),
                    presumed_line: 2,
                },
            ],
        )
        .unwrap_err();
        assert!(error.contains("not a path"), "{bad}: {error}");
    }

    // `#pragma` line holding a builtin is refused fail-closed.
    let pragma = "#pragma message(__builtin_FILE())\n";
    let pragma_occ = pragma.find("__builtin_FILE()").unwrap();
    assert!(
        render_marked_text(
            pragma,
            pragma.len(),
            &[PresumedOccurrence {
                byte_offset: pragma_occ,
                line: 1,
                presumed: "src/a.h".to_owned(),
                presumed_line: 1,
            }],
        )
        .unwrap_err()
        .contains("#pragma")
    );

    // Presumed line 0 is refused fail-closed.
    assert!(
        render_marked_text(
            text,
            text.len(),
            &[PresumedOccurrence {
                byte_offset: occ_a,
                line: 1,
                presumed: "src/a.h".to_owned(),
                presumed_line: 0,
            }],
        )
        .unwrap_err()
        .contains("invalid")
    );

    // Admission record binds marked copy and refuses appended probe naming the builtin.
    let input = declared("/qcore-copy-test/marked-bound");
    let occurrences = vec![
        PresumedOccurrence {
            byte_offset: occ_a,
            line: 1,
            presumed: "src/a.h".to_owned(),
            presumed_line: 1,
        },
        PresumedOccurrence {
            byte_offset: occ_b,
            line: 2,
            presumed: "src/b.h".to_owned(),
            presumed_line: 2,
        },
    ];
    record(
        &input,
        text,
        Transport::MarkedCopy {
            occurrences: occurrences.clone(),
        },
    )
    .unwrap();
    assert_eq!(
        admitted(&input, text),
        Ok(Some(CopyPlan::Marked {
            admitted_len: text.len(),
            occurrences: occurrences.clone(),
        }))
    );
    let probe_naming = format!("{text}const char *c(void) {{ return __builtin_FILE(); }}\n");
    assert!(
        admitted(&input, &probe_naming)
            .unwrap_err()
            .contains("appended")
    );
    let probe_naming_line = format!("{text}unsigned d(void) {{ return __builtin_LINE(); }}\n");
    assert!(
        admitted(&input, &probe_naming_line)
            .unwrap_err()
            .contains("appended")
    );
    let identity = String::from_utf8(identity_bytes(&input, text)).unwrap();
    assert!(
        identity.contains("qcore.presumed-marked-copy.v1:"),
        "{identity}"
    );
    assert!(
        identity.contains("src/a.h") && identity.contains("src/b.h"),
        "{identity}"
    );
}

#[test]
fn marked_source_map_remaps_offsets_lines_and_ast_locations_back_to_plain_text() {
    let text = "int a = __builtin_LINE();\nint b = __builtin_LINE(); int c = __builtin_LINE();\nint tail = 7;\n";
    let occ_a = text.find("__builtin_LINE").unwrap();
    let occ_b = text[occ_a + 1..].find("__builtin_LINE").unwrap() + occ_a + 1;
    let occ_c = text[occ_b + 1..].find("__builtin_LINE").unwrap() + occ_b + 1;
    let occurrences = vec![
        PresumedOccurrence {
            byte_offset: occ_a,
            line: 1,
            presumed: "src/unit.c".to_owned(),
            presumed_line: 10,
        },
        PresumedOccurrence {
            byte_offset: occ_b,
            line: 2,
            presumed: "src/unit.c".to_owned(),
            presumed_line: 20,
        },
        PresumedOccurrence {
            byte_offset: occ_c,
            line: 2,
            presumed: "src/other.h".to_owned(),
            presumed_line: 30,
        },
    ];
    let (marked, map) = render_marked_text_with_map(text, text.len(), &occurrences).unwrap();
    // Every token from the original text maps back to its exact `-E -P` byte
    // offset and 1-based line number.
    for (needle, expected_line) in [
        ("int a", 1u64),
        ("int b", 2u64),
        ("__builtin_LINE();", 1u64),
        ("int tail", 3u64),
    ] {
        let orig_off = text.find(needle).unwrap() as u64;
        let marked_off = marked.find(needle).unwrap() as u64;
        let marked_line = (marked[..marked_off as usize]
            .bytes()
            .filter(|&b| b == b'\n')
            .count()
            + 1) as u64;
        assert_eq!(map.remap_offset(marked_off), orig_off, "{needle}");
        assert_eq!(map.remap_line(marked_line), expected_line, "{needle}");
    }
    // Check the third occurrence after the same-line `\n#line ...\n` split.
    let marked_c = marked.rfind("__builtin_LINE").unwrap() as u64;
    let marked_c_line = (marked[..marked_c as usize]
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
        + 1) as u64;
    assert_eq!(map.remap_offset(marked_c), occ_c as u64);
    assert_eq!(map.remap_line(marked_c_line), 2);

    // `remap_ast_value` rewrites `loc`, `range.begin`, `range.end`,
    // `spellingLoc`, and `expansionLoc`, leaving non-location fields alone.
    let marked_tail = marked.find("int tail").unwrap() as u64;
    let marked_tail_line = (marked[..marked_tail as usize]
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
        + 1) as u64;
    let mut ast = serde_json::json!({
        "kind": "TranslationUnitDecl",
        "inner": [{
            "kind": "VarDecl",
            "name": "tail",
            "loc": { "offset": marked_tail, "line": marked_tail_line, "presumedLine": 31 },
            "range": {
                "begin": { "offset": marked_tail, "line": marked_tail_line },
                "end": { "expansionLoc": { "offset": marked_c, "line": marked_c_line } }
            }
        }]
    });
    map.remap_ast_value(&mut ast);
    let orig_tail = text.find("int tail").unwrap() as u64;
    assert_eq!(ast["inner"][0]["loc"]["offset"], orig_tail);
    assert_eq!(ast["inner"][0]["loc"]["line"], 3);
    assert_eq!(ast["inner"][0]["loc"]["presumedLine"], 31);
    assert_eq!(ast["inner"][0]["range"]["begin"]["offset"], orig_tail);
    assert_eq!(ast["inner"][0]["range"]["begin"]["line"], 3);
    assert_eq!(
        ast["inner"][0]["range"]["end"]["expansionLoc"]["offset"],
        occ_c as u64
    );
    assert_eq!(ast["inner"][0]["range"]["end"]["expansionLoc"]["line"], 2);
}

#[test]
fn only_a_copied_unit_adds_identity_bytes() {
    let text = "const char *identity(void) { return __builtin_FILE(); }\n";
    let mapped = declared("/qcore-copy-test/identity-mapped");
    record(&mapped, text, Transport::MappedStdin).unwrap();
    assert!(identity_bytes(&mapped, text).is_empty());
    assert!(identity_bytes(&mapped, "int plain;\n").is_empty());
    let copied = declared("/qcore-copy-test/identity-copied");
    record(&copied, text, copy_of("inc/a.h")).unwrap();
    let bytes = identity_bytes(&copied, text);
    assert!(String::from_utf8(bytes).unwrap().ends_with("v1:inc/a.h"));
    assert!(!identity_bytes(&copied, "__builtin_FILE").is_empty());
}
