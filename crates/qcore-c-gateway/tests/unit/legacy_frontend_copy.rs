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
        let path = std::env::temp_dir().join(format!(
            "qcore-copy-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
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
    if placement(presumed).is_none() {
        // A temporary directory outside the portable alphabet is refused.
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
    assert_eq!(admitted(&input, TEXT), Ok(Some("inc/g.h".to_owned())));
    // A probe after the admitted bytes, naming no FILE builtin.
    let probed = format!("{TEXT}\nenum probe {{ one = 1 }};\n");
    assert_eq!(admitted(&input, &probed), Ok(Some("inc/g.h".to_owned())));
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
        Ok(Some("inc/a.h".to_owned()))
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
    assert_eq!(admitted(&input, text), Ok(Some("inc/a.h".to_owned())));
}

#[test]
fn one_input_and_text_keep_one_transport() {
    let text = "const char *one_transport(void) { return __builtin_FILE(); }\n";
    let input = declared("/qcore-copy-test/conflict");
    record(&input, text, copy_of("inc/a.h")).unwrap();
    record(&input, text, copy_of("inc/a.h")).unwrap();
    assert!(record(&input, text, copy_of("inc/b.h")).is_err());
    assert!(record(&input, text, Transport::MappedStdin).is_err());
    assert_eq!(admitted(&input, text), Ok(Some("inc/a.h".to_owned())));
    // The longest admitted prefix is the text the launch reads.
    let longer = format!("{text}const char *second(void) {{ return __builtin_FILE(); }}\n");
    record(&input, &longer, copy_of("inc/c.h")).unwrap();
    assert_eq!(admitted(&input, &longer), Ok(Some("inc/c.h".to_owned())));
    assert_eq!(admitted(&input, text), Ok(Some("inc/a.h".to_owned())));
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
