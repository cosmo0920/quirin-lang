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

//! Card CONF-08 (`CONF-GATEWAY-FILE-TRANSPORT`): `__builtin_FILE` and
//! `__builtin_FILE_NAME` answered from the compile-task identity.
//!
//! Both builtins survive preprocessing and are answered by the frontend, which
//! reads the authoritative `-E -P` text through standard input and so names
//! every location `<stdin>`. A declared-file unit now gives each frontend
//! phase `-fmacro-prefix-map=<stdin>=<spelled> -fno-file-reproducible`
//! ([`frontend_source_location_flags`], appended by
//! `C11TranslationUnit::append_frontend_text`), so the frontend answers with
//! the input word the compilation database spells. That answer is the
//! direct compile's answer only for an occurrence whose presumed file *is* the
//! spelled input, and for `__builtin_FILE_NAME` only when the spelled input has
//! no directory part (Clang remaps after taking the last component of
//! `<stdin>`, which has none). [`admit_source_location_builtins`] therefore
//! reads the line-marked preprocessing, where each occurrence's presumed file
//! is the latest marker's name, and admits a unit only when every occurrence
//! is answered correctly. Everything else is refused, never guessed:
//!
//! * an anonymous text has no file to answer with (unchanged);
//! * a `#` outside a literal in the `-E -P` text, other than a `#pragma`
//!   line, is macro-made (Clang emits no marker there) and could be read as a
//!   marker in the line-marked stream, so it is refused as a forgery;
//! * the two streams must carry the same occurrence sequence;
//! * occurrences presumed in more than one file, or in one other file (a
//!   header, a `#line` rename) the copy transport cannot present;
//! * `__builtin_FILE_NAME` when the spelled input has a directory part the
//!   copy transport cannot present, unless (card CONF-17) the text names only `__builtin_FILE_NAME`
//!   ([`file_name_only`]) and the last component is the same on every host
//!   ([`portable_last_component`]): then the map's target is that component
//!   ([`answer_spelling`]), which every launch computes from the text it
//!   reads by the same substring test.
//!
//! Card CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND: when every occurrence is
//! presumed in one file and the map cannot answer them all, the unit's
//! frontend phases read a copy of the same text that Clang opens as that file
//! ([`super::frontend_copy`]), so Clang answers each occurrence as the direct
//! compile does ([`Decision::AnsweredByCopy`]). A unit the map answers keeps
//! standard input and its arguments.
//!
//! Card CONF-17 also made the analysed source context's own Clang reads
//! (`typed_access_path`'s unit AST, definition and declaration reads, layout
//! dump and constants, and `link_call_type`'s view) carry the request's input
//! identity: they were built with the default anonymous input, so their
//! frontend answered `<stdin>` for a unit admitted under the map.
//!
//! Card CONF-11 (`CONF-GATEWAY-SOURCE-LINE-BUILTINS`): `__builtin_LINE` and
//! `__builtin_COLUMN` also survive preprocessing, and the frontend answers them
//! from the coordinates of the `-E -P` text it reads, which are not the source
//! file's (`-E -P` drops blank lines, comments and markers and reflows
//! spacing; measured with Clang 21.1.8: a line 4 occurrence answers 2, a
//! column 32 occurrence answers 17). No prefix map rewrites a coordinate, so
//! every occurrence of either builtin is refused on every route but the
//! historical one, before any other check and with no line-marked run.
//!
//! The pinned Cycle 19 compatibility route (`CSourceInput::HistoricalStdin`)
//! keeps its declared exemption (constraint 11). The decision is
//! [`decide`], modelled as `QCore.SourceLocationBuiltins.decide` and bound by
//! `tests/vectors/source_location_builtins.vectors.json`.

use super::enumeration::{line_marker, preprocess_with_line_markers_counted};
use super::frontend_copy::{self, PresumedOccurrence, Transport};
use super::{C11TranslationUnit, CSourceInput, LegacyCError};

const FILE: &str = "__builtin_FILE";
const FILE_NAME: &str = "__builtin_FILE_NAME";
const LINE: &str = "__builtin_LINE";
const COLUMN: &str = "__builtin_COLUMN";

/// The arguments a declared-file unit's frontend phases carry, so a
/// source-location builtin read from standard input answers with the spelled
/// input. `None` for every other transport, which keeps its argument list.
///
/// `text` is the text this launch pipes to Clang's standard input. Card
/// CONF-17: when every `__builtin_FILE` it spells is a `__builtin_FILE_NAME`
/// ([`file_name_only`]), the map's target is the spelled input's last
/// component ([`answer_spelling`]), because Clang answers
/// `__builtin_FILE_NAME` by remapping the last component of `<stdin>`, which
/// is `<stdin>` itself. Any other text keeps the CONF-08 target, the whole
/// spelling, so a text without the builtin launches exactly as before.
///
/// Card FIX-WIN-BUILTIN-FILE: `-fmacro-prefix-map` alone also sets Clang's
/// `UseTargetPathSeparator` (`CompilerInvocation.cpp`: it is on when any of
/// `-ffile-compilation-dir`, `-fmacro-prefix-map` or `-ffile-reproducible` is
/// given and `-fno-file-reproducible` is not), and then
/// `Preprocessor::processPathForFileMacro` rewrites the remapped name with
/// `llvm::sys::path::remove_dots` in the target's style: every `/` becomes
/// `\` under a Windows target, and `./` and `//` are dropped under a POSIX
/// one. The direct compile carries none of those flags (the closed
/// frontend-flag vocabulary admits none), so it answers the presumed name as
/// spelled. `-fno-file-reproducible` turns the rewrite off, leaving the remap
/// as the frontend's only difference from the direct compile.
pub(crate) fn frontend_source_location_flags(
    input: &CSourceInput,
    text: &str,
) -> Option<[String; 2]> {
    match input {
        CSourceInput::DeclaredFile { spelled, .. } => Some([
            format!(
                "-fmacro-prefix-map=<stdin>={}",
                answer_spelling(spelled, text)
            ),
            NO_TARGET_PATH_SEPARATOR.to_owned(),
        ]),
        CSourceInput::AnonymousText | CSourceInput::HistoricalStdin => None,
    }
}

/// Card CONF-17: the name the map answers for a declared input `spelled`
/// read through `text`: its portable last component when `text` names only
/// `__builtin_FILE_NAME` ([`file_name_only`]) and that component is portable
/// ([`portable_last_component`]), else the whole spelling (card CONF-08).
pub(crate) fn answer_spelling<'a>(spelled: &'a str, text: &str) -> &'a str {
    if file_name_only(text) {
        portable_last_component(spelled).unwrap_or(spelled)
    } else {
        spelled
    }
}

/// Card CONF-17: whether `text` spells `__builtin_FILE` at least once and
/// every such spelling is the start of `__builtin_FILE_NAME`. A substring
/// test, not a lexer: a `__builtin_FILE` in a literal or a longer name
/// (`__builtin_FILEX`) makes it `false`, so the answer stays the whole
/// spelling and the admission, which reads the same test over the same text,
/// refuses a `__builtin_FILE_NAME` against a directory part as before.
pub(crate) fn file_name_only(text: &str) -> bool {
    let mut found = false;
    for (index, _) in text.match_indices(FILE) {
        if !text[index + FILE.len()..].starts_with("_NAME") {
            return false;
        }
        found = true;
    }
    found
}

/// Card CONF-17: the last component of `spelled`, when every host's Clang
/// takes the same one. `llvm::sys::path::filename` splits at `/` only under
/// POSIX and at `/` and `\` (after a drive's `:`) under Windows, so the part
/// after the last `/` is the answer on both exactly when it holds no `\`
/// and no `:`. It must also be a file name: not empty, `.` or `..`. `None`
/// otherwise, which keeps the whole spelling and the refusal.
pub(crate) fn portable_last_component(spelled: &str) -> Option<&str> {
    let last = spelled.rsplit('/').next()?;
    (!last.is_empty() && last != "." && last != ".." && !last.contains(['\\', ':'])).then_some(last)
}

/// Keeps Clang's `UseTargetPathSeparator` off beside the prefix map.
pub(crate) const NO_TARGET_PATH_SEPARATOR: &str = "-fno-file-reproducible";

/// One deferred source-location builtin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Builtin {
    File,
    FileName,
    /// Card CONF-11: answered from the analysed text's coordinates.
    Line,
    Column,
}

impl Builtin {
    fn named(name: &str) -> Option<Self> {
        match name {
            FILE => Some(Self::File),
            FILE_NAME => Some(Self::FileName),
            LINE => Some(Self::Line),
            COLUMN => Some(Self::Column),
            _ => None,
        }
    }

    const fn spelling(self) -> &'static str {
        match self {
            Self::File => FILE,
            Self::FileName => FILE_NAME,
            Self::Line => LINE,
            Self::Column => COLUMN,
        }
    }

    /// Whether the frontend answers it from a coordinate of the text it reads.
    #[cfg(test)]
    pub(crate) const fn is_coordinate(self) -> bool {
        matches!(self, Self::Line | Self::Column)
    }
}

/// The input class the decision reads (`QCore.SourceLocationBuiltins.InputClass`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InputClass {
    AnonymousText,
    DeclaredFile,
    HistoricalStdin,
}

impl From<&CSourceInput> for InputClass {
    fn from(input: &CSourceInput) -> Self {
        match input {
            CSourceInput::AnonymousText => Self::AnonymousText,
            CSourceInput::DeclaredFile { .. } => Self::DeclaredFile,
            CSourceInput::HistoricalStdin => Self::HistoricalStdin,
        }
    }
}

/// The measured facts the decision reads (`QCore.SourceLocationBuiltins.Facts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Facts {
    pub(crate) input: InputClass,
    /// The `-E -P` text holds at least one occurrence of any of the four.
    pub(crate) occurs: bool,
    /// Card `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: an occurrence is
    /// `__builtin_LINE`.
    pub(crate) line_occurs: bool,
    /// Card CONF-11: an occurrence is `__builtin_COLUMN`.
    pub(crate) column_occurs: bool,
    /// The `-E -P` text holds a stray `#` that a marked stream could read as
    /// a marker.
    pub(crate) forged_marker: bool,
    /// The line-marked stream was produced, scanned, and carries the same
    /// occurrence sequence as the `-E -P` text.
    pub(crate) streams_pair: bool,
    /// Every marked occurrence is presumed in the spelled input.
    pub(crate) all_presumed_main: bool,
    pub(crate) file_name_occurs: bool,
    /// The spelled input has a directory (or drive) part.
    pub(crate) spelled_has_directory: bool,
    /// Card CONF-17: the `-E -P` text names only `__builtin_FILE_NAME`
    /// ([`file_name_only`]), so its frontend's map answers the last component.
    pub(crate) file_name_only: bool,
    /// Card CONF-17: the spelled input's last component is the same on every
    /// host ([`portable_last_component`]).
    pub(crate) last_component_portable: bool,
    /// Every marked occurrence is presumed in one and the same file.
    pub(crate) one_presumed_file: bool,
    /// The copy transport can present the text as that file
    /// ([`frontend_copy::transportable`]).
    pub(crate) copy_transportable: bool,
    /// Card `CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES` and
    /// `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: every marked occurrence is
    /// attributed to a presentable presumed file and non-zero presumed line
    /// and can be placed in a `#line`-marked copy.
    pub(crate) all_presumed_transportable: bool,
}

/// The outcome (`QCore.SourceLocationBuiltins.Decision`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    NoOccurrence,
    HistoricalExemption,
    Answered,
    /// Every occurrence is presumed in one file, and the frontend phases read
    /// a copy of the text as that file.
    AnsweredByCopy,
    /// Card `CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES`: occurrences are
    /// presumed in several presentable files, and the frontend phases read a
    /// `#line`-marked copy of the text.
    AnsweredByMarkedCopy,
    RefusedAnonymousText,
    RefusedForgedMarker,
    RefusedUnpairedStreams,
    RefusedPresumedElsewhere,
    RefusedFileNameWithDirectory,
    /// Card CONF-11.
    RefusedLineColumnCoordinates,
}

impl Decision {
    pub(crate) const fn admits(self) -> bool {
        matches!(
            self,
            Self::NoOccurrence
                | Self::HistoricalExemption
                | Self::Answered
                | Self::AnsweredByCopy
                | Self::AnsweredByMarkedCopy
        )
    }

    fn reason(self) -> &'static str {
        match self {
            Self::NoOccurrence
            | Self::HistoricalExemption
            | Self::Answered
            | Self::AnsweredByCopy
            | Self::AnsweredByMarkedCopy => "admitted",
            Self::RefusedAnonymousText => {
                "this unit declares no input file, so the frontend can only answer `<stdin>`"
            }
            Self::RefusedForgedMarker => {
                "the `-E -P` text holds a macro-made `#`, which a line-marked stream could \
                 read as a marker, so the occurrence cannot be attributed"
            }
            Self::RefusedUnpairedStreams => {
                "the line-marked preprocessing is unavailable or does not carry the same \
                 occurrences as the analysed text"
            }
            Self::RefusedPresumedElsewhere => {
                "an occurrence is presumed in a file other than the declared input (a header \
                 or a `#line` rename), which the frontend reading standard input cannot name, \
                 and at least one presumed file cannot be presented by the copy transport"
            }
            Self::RefusedFileNameWithDirectory => {
                "`__builtin_FILE_NAME` names the last path component, and the declared input \
                 has a directory part the standard-input frontend cannot strip while the \
                 text also names `__builtin_FILE` or the last component is not the same \
                 on every host, and the copy transport cannot present that input"
            }
            Self::RefusedLineColumnCoordinates => {
                "the frontend answers `__builtin_LINE`/`__builtin_COLUMN` from the coordinates \
                 of the `-E -P` text it reads, which are not the source file's, unless \
                 `__builtin_LINE` is transported through a line-marked copy"
            }
        }
    }
}

/// The admission decision. Pure: every fact is measured by the caller.
pub(crate) const fn decide(facts: Facts) -> Decision {
    if !facts.occurs {
        return Decision::NoOccurrence;
    }
    match facts.input {
        InputClass::HistoricalStdin => Decision::HistoricalExemption,
        InputClass::AnonymousText => {
            if facts.column_occurs || facts.line_occurs {
                Decision::RefusedLineColumnCoordinates
            } else {
                Decision::RefusedAnonymousText
            }
        }
        InputClass::DeclaredFile => {
            if facts.column_occurs {
                Decision::RefusedLineColumnCoordinates
            } else if facts.forged_marker {
                Decision::RefusedForgedMarker
            } else if !facts.streams_pair {
                Decision::RefusedUnpairedStreams
            } else if facts.line_occurs {
                if facts.all_presumed_transportable {
                    Decision::AnsweredByMarkedCopy
                } else {
                    Decision::RefusedLineColumnCoordinates
                }
            } else if !facts.all_presumed_main {
                if facts.one_presumed_file && facts.copy_transportable {
                    Decision::AnsweredByCopy
                } else if facts.all_presumed_transportable {
                    Decision::AnsweredByMarkedCopy
                } else {
                    Decision::RefusedPresumedElsewhere
                }
            } else if facts.file_name_occurs
                && facts.spelled_has_directory
                && !(facts.file_name_only && facts.last_component_portable)
            {
                // Card CONF-17: a text naming only `__builtin_FILE_NAME` is
                // answered with the portable last component instead.
                if facts.one_presumed_file && facts.copy_transportable {
                    Decision::AnsweredByCopy
                } else if facts.all_presumed_transportable {
                    Decision::AnsweredByMarkedCopy
                } else {
                    Decision::RefusedFileNameWithDirectory
                }
            } else {
                Decision::Answered
            }
        }
    }
}

/// One occurrence: which builtin, the `-E -P` (or marked) line and byte offset
/// it is at, whether it lies on a `#pragma` line, and, in the marked stream,
/// the escaped body and presumed line of the latest marker before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Occurrence {
    pub(crate) builtin: Builtin,
    pub(crate) line: usize,
    pub(crate) byte_offset: usize,
    pub(crate) on_pragma_line: bool,
    pub(crate) presumed: Option<String>,
    pub(crate) presumed_line: Option<usize>,
}

/// A stream's occurrences, or `None` when a line cannot be lexed.
#[derive(Debug, Default)]
pub(crate) struct Scan {
    pub(crate) occurrences: Vec<Occurrence>,
    /// Lines holding a `#` outside a literal that are not `#pragma` lines.
    pub(crate) stray_hash_lines: usize,
    /// Card CONF-17: [`file_name_only`] over the scanned text.
    pub(crate) file_name_only: bool,
}

/// Scan preprocessed output line by line. Comments are gone from it and no C
/// string literal spans a line, so a physical line is a logical one. With
/// `read_markers`, a line-initial marker sets the presumed file and is not
/// scanned. Without, a `#` that is not a `#pragma` line's is counted: Clang
/// prints no directive but `#pragma` into `-E -P` output, so any other `#` was
/// made by a macro and could forge a marker in the marked stream, where the
/// same tokens may land at a line start.
pub(crate) fn scan(text: &str, read_markers: bool) -> Option<Scan> {
    let mut result = Scan {
        file_name_only: file_name_only(text),
        ..Scan::default()
    };
    let mut presumed: Option<String> = None;
    let mut presumed_line: Option<usize> = None;
    let mut line_offset = 0usize;
    for (index, line) in text.split('\n').enumerate() {
        let current_line_offset = line_offset;
        line_offset += line.len() + 1;
        if read_markers
            && line.starts_with('#')
            && let Some(marker) = line_marker(line)
        {
            presumed = Some(marker.file);
            presumed_line = (marker.number > 0).then_some(marker.number);
            continue;
        }
        let current_presumed_line = presumed_line;
        if read_markers {
            presumed_line = presumed_line.and_then(|line| line.checked_add(1));
        }
        let (names, hash) = identifiers(line)?;
        let on_pragma_line = line.trim_start().starts_with("#pragma");
        if !read_markers && hash && !on_pragma_line {
            result.stray_hash_lines += 1;
        }
        for (offset_in_line, name) in names {
            if let Some(builtin) = Builtin::named(name) {
                result.occurrences.push(Occurrence {
                    builtin,
                    line: index + 1,
                    byte_offset: current_line_offset + offset_in_line,
                    on_pragma_line,
                    presumed: presumed.clone(),
                    presumed_line: current_presumed_line,
                });
            }
        }
    }
    Some(result)
}

/// The identifiers of one line (with their byte offsets in `line`), skipping
/// literals, pp-numbers and comments, and whether a `#` occurs outside them.
/// `None` for a line this lexer cannot finish (an unterminated literal or block
/// comment), which the caller refuses.
fn identifiers(line: &str) -> Option<(Vec<(usize, &str)>, bool)> {
    let bytes = line.as_bytes();
    let mut names = Vec::new();
    let mut hash = false;
    let mut cursor = 0;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if byte == b'/' && bytes.get(cursor + 1) == Some(&b'/') {
            break;
        } else if byte == b'/' && bytes.get(cursor + 1) == Some(&b'*') {
            let close = line[cursor + 2..].find("*/")?;
            cursor += 2 + close + 2;
        } else if byte == b'"' || byte == b'\'' {
            cursor += 1;
            loop {
                match bytes.get(cursor)? {
                    b'\\' => cursor += 2,
                    quote if *quote == byte => break,
                    _ => cursor += 1,
                }
            }
            cursor += 1;
        } else if byte.is_ascii_digit()
            || (byte == b'.' && bytes.get(cursor + 1).is_some_and(u8::is_ascii_digit))
        {
            cursor += 1;
            // A pp-number: digits, letters, `_`, `.`, a sign after an
            // exponent letter, and a C23 digit separator.
            while let Some(&next) = bytes.get(cursor) {
                let signed_exponent = matches!(next, b'+' | b'-')
                    && matches!(bytes[cursor - 1], b'e' | b'E' | b'p' | b'P');
                let separator =
                    next == b'\'' && bytes.get(cursor + 1).is_some_and(u8::is_ascii_alphanumeric);
                if signed_exponent
                    || separator
                    || next.is_ascii_alphanumeric()
                    || matches!(next, b'_' | b'.')
                {
                    cursor += 1;
                } else {
                    break;
                }
            }
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            let start = cursor;
            while bytes
                .get(cursor)
                .is_some_and(|next| next.is_ascii_alphanumeric() || *next == b'_')
            {
                cursor += 1;
            }
            names.push((start, &line[start..cursor]));
        } else {
            hash |= byte == b'#';
            cursor += 1;
        }
    }
    Some((names, hash))
}

/// Clang's spelling of a file name inside a line marker: `\` and `"` are
/// escaped. Any other character Clang would escape (a control or non-ASCII
/// byte) is left raw here, so such a name never equals a marker and refuses.
fn marker_spelling(spelled: &str) -> String {
    let mut escaped = String::with_capacity(spelled.len());
    for character in spelled.chars() {
        if matches!(character, '\\' | '"') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// The file name a marker's escaped body spells: [`marker_spelling`] undone.
/// `None` for any other escape (a control or non-ASCII byte), which is never
/// guessed.
fn presumed_name(escaped: &str) -> Option<String> {
    let mut name = String::with_capacity(escaped.len());
    let mut characters = escaped.chars();
    while let Some(character) = characters.next() {
        name.push(match character {
            '\\' => characters
                .next()
                .filter(|next| matches!(next, '\\' | '"'))?,
            other => other,
        });
    }
    Some(name)
}

/// The one file every marked occurrence is presumed in, or `None` when there
/// is no occurrence, one is unattributed, or two files are presumed.
fn one_presumed_file(marked: &Scan) -> Option<String> {
    let (first, rest) = marked.occurrences.split_first()?;
    let presumed = first.presumed.as_deref()?;
    rest.iter()
        .all(|occurrence| occurrence.presumed.as_deref() == Some(presumed))
        .then(|| presumed_name(presumed))?
}

/// Build the per-occurrence presumed-location plan for a `#line`-marked copy,
/// or `None` when streams do not pair, any occurrence is unattributed or lies
/// on a `#pragma` line, or any presumed file spelling is untransportable.
fn marked_presumed_occurrences(plain: &Scan, marked: &Scan) -> Option<Vec<PresumedOccurrence>> {
    if plain.occurrences.is_empty() || marked.occurrences.len() != plain.occurrences.len() {
        return None;
    }
    let mut out = Vec::with_capacity(plain.occurrences.len());
    for (p, m) in plain.occurrences.iter().zip(&marked.occurrences) {
        if p.builtin != m.builtin || p.on_pragma_line {
            return None;
        }
        let raw = m.presumed.as_deref()?;
        let presumed = presumed_name(raw)?;
        let presumed_line = m.presumed_line.filter(|&line| line > 0)?;
        if !frontend_copy::transportable(&presumed) {
            return None;
        }
        out.push(PresumedOccurrence {
            byte_offset: p.byte_offset,
            line: p.line,
            presumed,
            presumed_line,
        });
    }
    Some(out)
}

/// Whether the spelled input has a part `__builtin_FILE_NAME` would strip.
/// Both separators and a drive colon count on every host, so the decision
/// does not depend on where the audit runs.
fn has_directory_part(spelled: &str) -> bool {
    spelled.contains(['/', '\\', ':'])
}

/// The facts for a declared-file unit, from both streams. `marked` is `None`
/// when the line-marked preprocessing failed.
pub(crate) fn declared_file_facts(spelled: &str, plain: &Scan, marked: Option<&Scan>) -> Facts {
    let marked_occurrences = marked.map(|scan| scan.occurrences.as_slice());
    let streams_pair = marked_occurrences.is_some_and(|occurrences| {
        occurrences.len() == plain.occurrences.len()
            && occurrences
                .iter()
                .zip(&plain.occurrences)
                .all(|(marked, plain)| marked.builtin == plain.builtin)
    });
    let main = marker_spelling(spelled);
    let one_file = marked.and_then(one_presumed_file);
    let all_transportable = marked
        .and_then(|m| marked_presumed_occurrences(plain, m))
        .is_some();
    Facts {
        input: InputClass::DeclaredFile,
        occurs: !plain.occurrences.is_empty(),
        line_occurs: line_occurs(plain),
        column_occurs: column_occurs(plain),
        forged_marker: plain.stray_hash_lines != 0,
        streams_pair,
        all_presumed_main: marked_occurrences.is_some_and(|occurrences| {
            occurrences
                .iter()
                .all(|occurrence| occurrence.presumed.as_deref() == Some(main.as_str()))
        }),
        file_name_occurs: plain
            .occurrences
            .iter()
            .any(|occurrence| occurrence.builtin == Builtin::FileName),
        spelled_has_directory: has_directory_part(spelled),
        file_name_only: plain.file_name_only,
        last_component_portable: portable_last_component(spelled).is_some(),
        one_presumed_file: one_file.is_some(),
        copy_transportable: one_file
            .as_deref()
            .is_some_and(frontend_copy::transportable),
        all_presumed_transportable: all_transportable,
    }
}

/// Whether the `-E -P` text holds a `__builtin_LINE`.
fn line_occurs(plain: &Scan) -> bool {
    plain
        .occurrences
        .iter()
        .any(|occurrence| occurrence.builtin == Builtin::Line)
}

/// Whether the `-E -P` text holds a `__builtin_COLUMN`.
fn column_occurs(plain: &Scan) -> bool {
    plain
        .occurrences
        .iter()
        .any(|occurrence| occurrence.builtin == Builtin::Column)
}

/// Admit or refuse the unit's deferred source-location builtins, given its
/// authoritative `-E -P` text, with whether a line-marked Clang run was
/// spawned (only a declared-file unit that holds an occurrence needs one).
///
/// The error is `UnsupportedInputIdentity`, naming the first occurrence and
/// the reason.
pub(crate) fn admit_source_location_builtins(
    unit: &C11TranslationUnit<'_>,
    preprocessed: &str,
) -> (Result<(), LegacyCError>, bool) {
    // The FILE names both start with `__builtin_FILE`: text naming none of
    // `__builtin_FILE`, `__builtin_LINE` and `__builtin_COLUMN` holds no
    // occurrence, whatever a lexer would make of it, and is left exactly as
    // before.
    if ![FILE, LINE, COLUMN]
        .iter()
        .any(|name| preprocessed.contains(name))
    {
        return (Ok(()), false);
    }
    let Some(plain) = scan(preprocessed, false) else {
        return (
            Err(LegacyCError::UnsupportedInputIdentity(
                "the preprocessed text names a source-location builtin but could not be \
                 scanned for source-location builtins"
                    .into(),
            )),
            false,
        );
    };
    let Some(first) = plain.occurrences.first() else {
        return (Ok(()), false);
    };
    let mut spawned = false;
    let mut presumed = None;
    let mut marked_plan = None;
    let has_line = line_occurs(&plain);
    let has_column = column_occurs(&plain);
    let facts = match &unit.input {
        // Card CONF-11 / CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND:
        // `__builtin_COLUMN` refuses whatever the marked stream says, so no
        // line-marked run is spent on it. `__builtin_LINE` alone reads the
        // line-marked stream so it can be transported in a `#line`-marked copy.
        CSourceInput::DeclaredFile { spelled, .. } if has_column => Facts {
            streams_pair: false,
            all_presumed_main: false,
            ..declared_file_facts(spelled, &plain, None)
        },
        CSourceInput::DeclaredFile { spelled, .. } => {
            let (marked, invoked) = preprocess_with_line_markers_counted(unit);
            spawned = invoked;
            let marked = marked.ok().and_then(|text| scan(&text, true));
            presumed = marked.as_ref().and_then(one_presumed_file);
            marked_plan = marked
                .as_ref()
                .and_then(|m| marked_presumed_occurrences(&plain, m));
            declared_file_facts(spelled, &plain, marked.as_ref())
        }
        input => Facts {
            input: InputClass::from(input),
            occurs: true,
            line_occurs: has_line,
            column_occurs: has_column,
            forged_marker: plain.stray_hash_lines != 0,
            streams_pair: false,
            all_presumed_main: false,
            file_name_occurs: plain
                .occurrences
                .iter()
                .any(|occurrence| occurrence.builtin == Builtin::FileName),
            spelled_has_directory: false,
            file_name_only: plain.file_name_only,
            last_component_portable: false,
            one_presumed_file: false,
            copy_transportable: false,
            all_presumed_transportable: false,
        },
    };
    let decision = decide(facts);
    // Bind what every frontend launch over this text reads.
    let transport = match decision {
        Decision::Answered => Some(Transport::MappedStdin),
        Decision::AnsweredByCopy => presumed.map(|presumed| Transport::Copy { presumed }),
        Decision::AnsweredByMarkedCopy => {
            marked_plan.map(|occurrences| Transport::MarkedCopy { occurrences })
        }
        _ => None,
    };
    if let Some(transport) = transport
        && let Err(reason) = frontend_copy::record(&unit.input, preprocessed, transport)
    {
        return (
            Err(LegacyCError::UnsupportedInputIdentity(format!(
                "preprocessed line {}: `{}` is answered after preprocessing, and {reason}",
                first.line,
                first.builtin.spelling(),
            ))),
            spawned,
        );
    }
    // Name the occurrence the refusal is about.
    let named = if decision == Decision::RefusedLineColumnCoordinates {
        plain
            .occurrences
            .iter()
            .find(|occurrence| occurrence.builtin == Builtin::Column)
            .or_else(|| {
                plain
                    .occurrences
                    .iter()
                    .find(|occurrence| occurrence.builtin == Builtin::Line)
            })
            .unwrap_or(first)
    } else {
        first
    };
    let result = if decision.admits() {
        Ok(())
    } else {
        Err(LegacyCError::UnsupportedInputIdentity(format!(
            "preprocessed line {}: `{}` is answered after preprocessing, and {}",
            named.line,
            named.builtin.spelling(),
            decision.reason()
        )))
    };
    (result, spawned)
}

#[cfg(test)]
#[path = "../tests/unit/legacy_source_location.rs"]
mod tests;
