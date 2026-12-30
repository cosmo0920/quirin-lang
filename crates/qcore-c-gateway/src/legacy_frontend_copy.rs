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

//! Card CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND (rule 11ab): the copy
//! transport of a declared unit's analysed text.
//!
//! The frontend reads the `-E -P` text from standard input, and one
//! `-fmacro-prefix-map` target per launch answers a source-location builtin.
//! That cannot answer an occurrence presumed in another file (a header, a
//! `#line` rename), nor `__builtin_FILE` and `__builtin_FILE_NAME` together
//! against a directory part. When every occurrence is presumed in **one**
//! file `P`, the frontend phases of that unit read a copy of the same text
//! that Clang opens as `P`, so Clang itself answers each occurrence as the
//! direct compile does, with no map:
//!
//! * a relative `P`: Clang runs inside a fresh private directory that holds
//!   the copy at `P` ([`Placement::Relative`]);
//! * an absolute `P` the host has: `-Xclang -remap-file -Xclang <P>;<copy>`
//!   makes Clang read the copy's bytes for `P` ([`Placement::Absolute`]).
//!   Nothing is written at `P`.
//!
//! **`P` is source text**, so it is never trusted with a write. A relative
//! `P` is walked lexically ([`escape_levels`]): the working directory sits as
//! many levels below the private root as `P` climbs, so no prefix of `P`
//! leaves the root. The root is created with `create_dir` (it fails on an
//! existing entry, a planted symlink included) and holds no symlink, so the
//! lexical walk is the file system's. A spelling outside a small portable
//! alphabet, a response-file or option spelling, or a trailing separator is
//! not placed at all, and the unit keeps its refusal.
//!
//! # The admission record
//!
//! The launch sites hold a unit (input identity and options) and a text. The
//! presumed file is known only to the admission, which read the line-marked
//! stream. [`record`] keeps what was admitted, keyed by the input identity
//! and the text's SHA-256, and [`admitted`] reads it at every launch:
//!
//! * a text that names no `__builtin_FILE` never consults it: every unit
//!   without the builtin launches byte for byte as before;
//! * a launch text must *begin* with the admitted bytes, by length and
//!   digest; what follows (a gateway probe) may name no `__builtin_FILE`;
//! * a text naming the builtin under an input whose admission needs a copy,
//!   but which is not that admitted text, is refused;
//! * one `(input, text)` has one transport for the life of the process. A
//!   second admission that disagrees is refused, so a launch cache that keys
//!   on the input and the text (`clang_reuse::UnitKey`) can never answer one
//!   presumption with another's result.

use super::CSourceInput;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

const FILE: &str = "__builtin_FILE";
const LINE: &str = "__builtin_LINE";
const COLUMN: &str = "__builtin_COLUMN";

fn names_source_location_builtin(text: &str) -> bool {
    text.contains(FILE) || text.contains(LINE) || text.contains(COLUMN)
}

/// One occurrence's location in the admitted `-E -P` text and the file and
/// line Clang presumes it at, used by [`Transport::MarkedCopy`] when
/// occurrences are presumed in several distinct files or include
/// `__builtin_LINE`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PresumedOccurrence {
    pub(crate) byte_offset: usize,
    pub(crate) line: usize,
    pub(crate) presumed: String,
    pub(crate) presumed_line: usize,
}

/// How an admitted unit's frontend phases read its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Transport {
    /// Standard input under the prefix map (cards CONF-08 and CONF-17).
    MappedStdin,
    /// A copy Clang opens as this one presumed file.
    Copy { presumed: String },
    /// A `#line`-marked copy Clang opens when occurrences are presumed in
    /// several distinct files.
    MarkedCopy {
        occurrences: Vec<PresumedOccurrence>,
    },
}

/// The copy plan returned by [`admitted`] for a frontend launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CopyPlan {
    /// Every occurrence is presumed in one file; Clang opens the exact bytes as
    /// `presumed`.
    SingleFile { presumed: String },
    /// Occurrences are presumed in several files; Clang opens a `#line`-marked
    /// copy whose first `admitted_len` bytes are annotated with `occurrences`.
    Marked {
        admitted_len: usize,
        occurrences: Vec<PresumedOccurrence>,
    },
}

struct Admission {
    spelled: String,
    directory: PathBuf,
    bytes: usize,
    sha256: String,
    transport: Transport,
}

/// Admissions of units that name a FILE builtin (almost none), for the life
/// of the process.
static ADMISSIONS: Mutex<Vec<Admission>> = Mutex::new(Vec::new());

/// Whether `text` begins with the admitted bytes. `digests` keeps the prefix
/// digests already computed for this text.
fn begins_with(admission: &Admission, text: &str, digests: &mut Vec<(usize, String)>) -> bool {
    let Some(prefix) = text.as_bytes().get(..admission.bytes) else {
        return false;
    };
    let known = digests.iter().position(|(len, _)| *len == admission.bytes);
    let index = known.unwrap_or_else(|| {
        digests.push((admission.bytes, qcore_schemas::sha256_hex(prefix)));
        digests.len() - 1
    });
    digests[index].1 == admission.sha256
}

/// Record that `text`, the `-E -P` text of the declared file `input`, was
/// admitted under `transport`.
///
/// # Errors
/// The same input and text were admitted under another transport earlier in
/// this process: one launch identity would have two answers.
pub(crate) fn record(
    input: &CSourceInput,
    text: &str,
    transport: Transport,
) -> Result<(), &'static str> {
    let CSourceInput::DeclaredFile { spelled, directory } = input else {
        return Ok(());
    };
    let sha256 = qcore_schemas::sha256_hex(text.as_bytes());
    let mut admissions = ADMISSIONS
        .lock()
        .map_err(|_| "the source-location admission record is unavailable")?;
    if let Some(known) = admissions.iter().find(|known| {
        known.bytes == text.len()
            && known.sha256 == sha256
            && known.spelled == *spelled
            && known.directory == *directory
    }) {
        return if known.transport == transport {
            Ok(())
        } else {
            Err(
                "the same input and text were admitted under another presumed file \
                 earlier in this process, so one launch identity has two answers",
            )
        };
    }
    admissions.push(Admission {
        spelled: spelled.clone(),
        directory: directory.clone(),
        bytes: text.len(),
        sha256,
        transport,
    });
    Ok(())
}

/// The copy plan a launch over `text` must read; `None` when the launch reads
/// standard input exactly as before.
///
/// A declared input consults its own admissions. An anonymous input can only
/// reach here with a FILE builtin when a reader rebuilt an admitted unit
/// without its input (the admission refuses an anonymous occurrence), so it
/// is matched by the text alone and copied when that text was admitted so.
///
/// # Errors
/// The text names a FILE builtin but is not the admitted text of a unit that
/// needs a copy, or a probe appended to it names one.
pub(crate) fn admitted(input: &CSourceInput, text: &str) -> Result<Option<CopyPlan>, String> {
    if *input == CSourceInput::HistoricalStdin || !names_source_location_builtin(text) {
        return Ok(None);
    }
    let declared = match input {
        CSourceInput::DeclaredFile { spelled, directory } => Some((spelled, directory)),
        _ => None,
    };
    let admissions = ADMISSIONS
        .lock()
        .map_err(|_| "the source-location admission record is unavailable".to_owned())?;
    let mut digests = Vec::new();
    let mut longest = 0;
    let mut found: Vec<&Transport> = Vec::new();
    let mut copied_input = false;
    for admission in admissions.iter() {
        if let Some((spelled, directory)) = declared {
            if admission.spelled != *spelled || admission.directory != *directory {
                continue;
            }
            copied_input |= matches!(
                admission.transport,
                Transport::Copy { .. } | Transport::MarkedCopy { .. }
            );
        }
        if admission.bytes < longest || !begins_with(admission, text, &mut digests) {
            continue;
        }
        if admission.bytes > longest {
            found.clear();
            longest = admission.bytes;
        }
        if !found.contains(&&admission.transport) {
            found.push(&admission.transport);
        }
    }
    match found.as_slice() {
        [Transport::MappedStdin] => Ok(None),
        [Transport::Copy { presumed }] => {
            if names_source_location_builtin(&text[longest..]) {
                return Err(format!(
                    "text appended to the admitted unit names a source-location builtin, \
                     which its copy would answer as `{presumed}` (rule 11ab)"
                ));
            }
            Ok(Some(CopyPlan::SingleFile {
                presumed: presumed.clone(),
            }))
        }
        [Transport::MarkedCopy { occurrences }] => {
            if names_source_location_builtin(&text[longest..]) {
                return Err(
                    "text appended to the admitted unit names a source-location builtin, \
                     which its marked copy would answer under the last presumed location \
                     (rule 11ab)"
                        .to_owned(),
                );
            }
            Ok(Some(CopyPlan::Marked {
                admitted_len: longest,
                occurrences: occurrences.clone(),
            }))
        }
        [] if copied_input => Err(
            "the frontend text names a source-location builtin but is not the admitted \
             text of this unit: its digest differs (rule 11ab)"
                .to_owned(),
        ),
        // No admission needs a copy: the launch is the one it always was.
        [] => Ok(None),
        _ if found.iter().all(|found| **found == Transport::MappedStdin) => Ok(None),
        _ => Err(
            "the frontend text names a source-location builtin and was admitted under \
             more than one transport (rule 11ab)"
                .to_owned(),
        ),
    }
}

/// The identity bytes a unit read through a copy adds to its recorded
/// request: the presumed file(s) its frontend answered with. Empty for every
/// other unit, whose identity bytes are unchanged.
pub(crate) fn identity_bytes(input: &CSourceInput, text: &str) -> Vec<u8> {
    match admitted(input, text) {
        Ok(None) => Vec::new(),
        Ok(Some(CopyPlan::SingleFile { presumed })) => {
            format!("\nqcore.presumed-copy.v1:{presumed}").into_bytes()
        }
        Ok(Some(CopyPlan::Marked { occurrences, .. })) => {
            let mut out = String::from("\nqcore.presumed-marked-copy.v1:");
            for occ in occurrences {
                use std::fmt::Write;
                let _ = write!(
                    out,
                    "\n{}:{}:{}:{}:{}",
                    occ.byte_offset,
                    occ.line,
                    occ.presumed_line,
                    occ.presumed.len(),
                    occ.presumed
                );
            }
            out.into_bytes()
        }
        // Never equal to an admitted unit's identity.
        Err(reason) => format!("\nqcore.presumed-copy.refused:{reason}").into_bytes(),
    }
}

/// One step of a relative path, as the lexical walk reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Down,
    Up,
}

/// How many levels the walk climbs above its start at its highest point
/// (`QCore.SourceLocationBuiltins.escapeLevels`). A working directory that
/// many levels below the private root keeps every prefix of the walk inside
/// it (`the_walk_stays_inside_the_root`).
pub(crate) fn escape_levels(steps: &[Step]) -> usize {
    steps.iter().rev().fold(0, |above, step| match step {
        Step::Down => above.saturating_sub(1),
        Step::Up => above + 1,
    })
}

/// The most path components the copy transport creates.
const MAX_COMPONENTS: usize = 64;

/// Where a presumed file's copy goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// Inside the private root, from a working directory `levels` below it.
    Relative { levels: usize },
    /// Remapped onto an absolute path; nothing is written there.
    Absolute,
}

/// Where the copy of a file presumed as `presumed` goes, or `None` when the
/// spelling is not one the transport reproduces. Reads no file.
pub(crate) fn placement(presumed: &str) -> Option<Placement> {
    let portable = |byte: u8| byte.is_ascii_alphanumeric() || b"_-./+=,~%\\:".contains(&byte);
    if presumed.is_empty()
        // A leading `-` is an option.
        || presumed.starts_with('-')
        || !presumed.bytes().all(portable)
    {
        return None;
    }
    // `components` drops a trailing separator or `.`, which Clang keeps.
    let last = presumed
        .rsplit(std::path::is_separator)
        .next()
        .unwrap_or_default();
    if matches!(last, "" | "." | "..") {
        return None;
    }
    let path = Path::new(presumed);
    if path.is_absolute() {
        return Some(Placement::Absolute);
    }
    let mut steps = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => {
                if cfg!(windows) && !windows_file_name(name.to_str()?) {
                    return None;
                }
                steps.push(Step::Down);
            }
            Component::ParentDir => steps.push(Step::Up),
            Component::CurDir => {}
            // A Windows drive-relative or rooted path is neither.
            Component::Prefix(_) | Component::RootDir => return None,
        }
    }
    (steps.len() <= MAX_COMPONENTS).then(|| Placement::Relative {
        levels: escape_levels(&steps),
    })
}

/// Whether Windows takes `name` as an ordinary file name: no stream or drive
/// colon, no trailing dot (dropped silently), no device name.
fn windows_file_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let numbered = |device: &str| {
        stem.strip_prefix(device)
            .is_some_and(|rest| rest.len() == 1 && rest.bytes().all(|byte| byte.is_ascii_digit()))
    };
    !(name.contains(':')
        || name.ends_with('.')
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || numbered("COM")
        || numbered("LPT"))
}

/// Whether the transport can present the text as `presumed` on this host: a
/// placeable spelling, and an absolute one only when the host has the file
/// (Clang's driver opens its input before the remapping applies).
pub(crate) fn transportable(presumed: &str) -> bool {
    match placement(presumed) {
        None => false,
        Some(Placement::Relative { .. }) => true,
        Some(Placement::Absolute) => Path::new(presumed).is_file(),
    }
}

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A private directory, removed with everything in it on drop: on success,
/// on failure and while unwinding.
#[derive(Debug)]
struct PrivateRoot(PathBuf);

impl PrivateRoot {
    /// Fresh for every launch, so concurrent launches and processes share
    /// nothing. `create_dir` never follows or reuses an existing entry.
    fn create(parent: &Path) -> std::io::Result<Self> {
        loop {
            let path = parent.join(format!(
                "quirin-frontend-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            #[allow(unused_mut)]
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for PrivateRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One launch's copy of its text. It must outlive the Clang child.
#[derive(Debug)]
pub(crate) struct FrontendCopy {
    /// Held for its `Drop`, which removes the copy.
    _root: PrivateRoot,
    file: PathBuf,
    working: PathBuf,
    presumed: String,
    absolute: bool,
    marked_map: Option<MarkedSourceMap>,
}

/// One `#line` directive insertion in a [`Transport::MarkedCopy`] buffer,
/// recording cumulative byte and physical-line shifts so Clang's JSON AST
/// offsets and lines map back to the analysed `-E -P` text.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MarkedInsertion {
    marked_byte_end: usize,
    cum_inserted_bytes: usize,
    marked_line_after: usize,
    cum_inserted_lines: usize,
}

/// Piecewise-linear inverse map from a `#line`-marked copy's physical byte
/// offsets and lines back to the analysed `-E -P` text
/// (`QCore.SourceLocationBuiltins.remapCoord`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MarkedSourceMap {
    insertions: Vec<MarkedInsertion>,
}

impl MarkedSourceMap {
    /// Map a byte offset in the `#line`-marked copy back to the analysed
    /// `-E -P` text.
    pub(crate) fn remap_offset(&self, marked_offset: u64) -> u64 {
        let Ok(offset) = usize::try_from(marked_offset) else {
            return marked_offset;
        };
        let count = self
            .insertions
            .partition_point(|entry| entry.marked_byte_end <= offset);
        if count == 0 {
            marked_offset
        } else {
            marked_offset.saturating_sub(self.insertions[count - 1].cum_inserted_bytes as u64)
        }
    }

    /// Map a 1-based physical line in the `#line`-marked copy back to the
    /// analysed `-E -P` text.
    pub(crate) fn remap_line(&self, marked_line: u64) -> u64 {
        let Ok(line) = usize::try_from(marked_line) else {
            return marked_line;
        };
        let count = self
            .insertions
            .partition_point(|entry| entry.marked_line_after <= line);
        if count == 0 {
            marked_line
        } else {
            marked_line.saturating_sub(self.insertions[count - 1].cum_inserted_lines as u64)
        }
    }

    /// Rewrite Clang JSON AST `"offset"` and `"line"` coordinates inside
    /// `"loc"`, `"range"` (`"begin"`, `"end"`), `"spellingLoc"`, and
    /// `"expansionLoc"` back to the analysed `-E -P` text. Uses an explicit
    /// worklist so deeply nested ASTs do not overflow the stack.
    pub(crate) fn remap_ast_value(&self, root: &mut serde_json::Value) {
        if self.insertions.is_empty() {
            return;
        }
        let mut worklist = vec![root];
        while let Some(node) = worklist.pop() {
            match node {
                serde_json::Value::Object(map) => {
                    for (key, value) in map.iter_mut() {
                        match key.as_str() {
                            "loc" => self.remap_location(value),
                            "range" => {
                                if let Some(range) = value.as_object_mut() {
                                    if let Some(begin) = range.get_mut("begin") {
                                        self.remap_location(begin);
                                    }
                                    if let Some(end) = range.get_mut("end") {
                                        self.remap_location(end);
                                    }
                                }
                            }
                            _ => worklist.push(value),
                        }
                    }
                }
                serde_json::Value::Array(items) => {
                    for item in items {
                        worklist.push(item);
                    }
                }
                _ => {}
            }
        }
    }

    fn remap_location(&self, location: &mut serde_json::Value) {
        let mut worklist = vec![location];
        while let Some(loc) = worklist.pop() {
            let Some(map) = loc.as_object_mut() else {
                continue;
            };
            if let Some(offset) = map.get("offset").and_then(serde_json::Value::as_u64) {
                map.insert(
                    "offset".to_owned(),
                    serde_json::Value::from(self.remap_offset(offset)),
                );
            }
            if let Some(line) = map.get("line").and_then(serde_json::Value::as_u64) {
                map.insert(
                    "line".to_owned(),
                    serde_json::Value::from(self.remap_line(line)),
                );
            }
            for (key, value) in map.iter_mut() {
                if matches!(key.as_str(), "spellingLoc" | "expansionLoc") {
                    worklist.push(value);
                }
            }
        }
    }
}

/// Escape a presumed file spelling for a C `#line <num> "<file>"` directive.
fn escape_line_string(presumed: &str) -> String {
    let mut escaped = String::with_capacity(presumed.len());
    for character in presumed.chars() {
        if matches!(character, '\\' | '"') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Render `text` with `#line` directives so Clang presumes each admitted
/// occurrence at its recorded file and line. Any non-builtin suffix after
/// `admitted_len` is preserved verbatim.
///
/// # Errors
/// Any presumed file is untransportable, an occurrence offset/line/presumed
/// line is invalid or out of order, or an occurrence lies on a `#pragma` line.
#[cfg(test)]
pub(crate) fn render_marked_text(
    text: &str,
    admitted_len: usize,
    occurrences: &[PresumedOccurrence],
) -> Result<String, String> {
    render_marked_text_with_map(text, admitted_len, occurrences).map(|(marked, _)| marked)
}

/// Like [`render_marked_text`], also returning the [`MarkedSourceMap`] that
/// maps byte offsets and physical lines in the rendered copy back to `text`.
pub(crate) fn render_marked_text_with_map(
    text: &str,
    admitted_len: usize,
    occurrences: &[PresumedOccurrence],
) -> Result<(String, MarkedSourceMap), String> {
    if occurrences.is_empty() {
        return Err("marked copy requires at least one presumed occurrence".to_owned());
    }
    if admitted_len > text.len() || !text.is_char_boundary(admitted_len) {
        return Err("marked copy admitted length is out of bounds".to_owned());
    }
    let admitted = &text[..admitted_len];
    let mut out = String::with_capacity(text.len() + occurrences.len() * 32);
    let mut cursor = 0usize;
    let mut orig_line_at_cursor = 1usize;
    let mut cum_inserted_bytes = 0usize;
    let mut cum_inserted_lines = 0usize;
    let mut insertions = Vec::new();
    let mut last_occ_offset = 0usize;
    let mut last_occ_line = 0usize;
    let mut current_presumed: Option<&str> = None;
    let mut current_line = 0usize;

    for occ in occurrences {
        if !transportable(&occ.presumed) {
            return Err(format!(
                "`{}` is not a path the copy transport presents",
                occ.presumed
            ));
        }
        if occ.line == 0
            || occ.presumed_line == 0
            || occ.byte_offset > admitted.len()
            || !admitted.is_char_boundary(occ.byte_offset)
            || occ.byte_offset < last_occ_offset
            || occ.line < last_occ_line
        {
            return Err("marked copy occurrence coordinates are invalid".to_owned());
        }
        let line_start = admitted[..occ.byte_offset]
            .rfind('\n')
            .map_or(0, |pos| pos + 1);
        let line_end = admitted[line_start..]
            .find('\n')
            .map_or(admitted.len(), |pos| line_start + pos);
        if admitted[line_start..line_end]
            .trim_start()
            .starts_with("#pragma")
        {
            return Err(
                "marked copy refuses a source-location builtin on a `#pragma` line".to_owned(),
            );
        }
        if occ.line > last_occ_line {
            let newlines = admitted[cursor..line_start]
                .bytes()
                .filter(|&byte| byte == b'\n')
                .count();
            let projected_line = current_line.checked_add(newlines);
            if current_presumed != Some(occ.presumed.as_str())
                || projected_line != Some(occ.presumed_line)
            {
                let escaped = escape_line_string(&occ.presumed);
                let directive = format!("#line {} \"{escaped}\"\n", occ.presumed_line);
                out.push_str(&admitted[cursor..line_start]);
                orig_line_at_cursor += newlines;
                out.push_str(&directive);
                cum_inserted_bytes += directive.len();
                cum_inserted_lines += 1;
                insertions.push(MarkedInsertion {
                    marked_byte_end: out.len(),
                    cum_inserted_bytes,
                    marked_line_after: orig_line_at_cursor + cum_inserted_lines,
                    cum_inserted_lines,
                });
                cursor = line_start;
                current_presumed = Some(&occ.presumed);
                current_line = occ.presumed_line;
            }
        } else if current_presumed != Some(occ.presumed.as_str())
            || current_line != occ.presumed_line
        {
            let escaped = escape_line_string(&occ.presumed);
            let directive = format!("\n#line {} \"{escaped}\"\n", occ.presumed_line);
            let slice = &admitted[cursor..occ.byte_offset];
            orig_line_at_cursor += slice.bytes().filter(|&byte| byte == b'\n').count();
            out.push_str(slice);
            out.push_str(&directive);
            cum_inserted_bytes += directive.len();
            cum_inserted_lines += 2;
            insertions.push(MarkedInsertion {
                marked_byte_end: out.len(),
                cum_inserted_bytes,
                marked_line_after: orig_line_at_cursor + cum_inserted_lines,
                cum_inserted_lines,
            });
            cursor = occ.byte_offset;
            current_presumed = Some(&occ.presumed);
            current_line = occ.presumed_line;
        }
        last_occ_offset = occ.byte_offset;
        last_occ_line = occ.line;
    }

    out.push_str(&admitted[cursor..]);
    out.push_str(&text[admitted_len..]);
    Ok((out, MarkedSourceMap { insertions }))
}

impl FrontendCopy {
    /// Write `text` where Clang opens it as `presumed`.
    ///
    /// # Errors
    /// The spelling cannot be placed, a write failed, or the bytes read back
    /// do not have the text's digest.
    pub(crate) fn create(presumed: &str, text: &str) -> Result<Self, String> {
        Self::create_in(&std::env::temp_dir(), presumed, text)
    }

    /// Write a `#line`-marked copy of `text` for occurrences presumed in
    /// several distinct files.
    ///
    /// # Errors
    /// Any presumed file cannot be presented, rendering fails, a write fails,
    /// or the bytes read back do not match the rendered digest.
    pub(crate) fn create_marked(
        text: &str,
        admitted_len: usize,
        occurrences: &[PresumedOccurrence],
    ) -> Result<Self, String> {
        Self::create_marked_in(&std::env::temp_dir(), text, admitted_len, occurrences)
    }

    pub(crate) fn create_marked_in(
        parent: &Path,
        text: &str,
        admitted_len: usize,
        occurrences: &[PresumedOccurrence],
    ) -> Result<Self, String> {
        let failed = |error: std::io::Error| format!("the marked copy was not written: {error}");
        let (marked_text, marked_map) =
            render_marked_text_with_map(text, admitted_len, occurrences)?;
        let parent = std::path::absolute(parent).map_err(failed)?;
        let root = PrivateRoot::create(&parent).map_err(failed)?;
        let file = root.0.join("copy.c");
        let copy = Self {
            working: root.0.clone(),
            file,
            _root: root,
            presumed: "copy.c".to_owned(),
            absolute: false,
            marked_map: Some(marked_map),
        };
        let mut handle = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&copy.file)
            .map_err(failed)?;
        std::io::Write::write_all(&mut handle, marked_text.as_bytes()).map_err(failed)?;
        drop(handle);
        copy.verify(&qcore_schemas::sha256_hex(marked_text.as_bytes()))?;
        Ok(copy)
    }

    pub(crate) fn create_in(parent: &Path, presumed: &str, text: &str) -> Result<Self, String> {
        let failed =
            |error: std::io::Error| format!("the copy of `{presumed}` was not written: {error}");
        let place = placement(presumed)
            .ok_or_else(|| format!("`{presumed}` is not a path the copy transport places"))?;
        // Clang resolves an operand from its working directory.
        let parent = std::path::absolute(parent).map_err(failed)?;
        let root = PrivateRoot::create(&parent).map_err(failed)?;
        let copy = match place {
            Placement::Absolute => {
                let file = root.0.join("copy.c");
                // `-remap-file` splits at `;` and is a Clang argument.
                if file.to_str().is_none_or(|path| path.contains(';')) {
                    return Err(format!(
                        "the temporary directory cannot be named in a remapping of `{presumed}`"
                    ));
                }
                Self {
                    working: root.0.clone(),
                    file,
                    _root: root,
                    presumed: presumed.to_owned(),
                    absolute: true,
                    marked_map: None,
                }
            }
            Placement::Relative { levels } => {
                let mut working = root.0.clone();
                working.extend(std::iter::repeat_n("w", levels));
                std::fs::create_dir_all(&working).map_err(failed)?;
                let mut names = Vec::new();
                for component in Path::new(presumed).components() {
                    match component {
                        Component::Normal(name) => names.push(Some(name.to_owned())),
                        Component::ParentDir => names.push(None),
                        _ => {}
                    }
                }
                let Some(Some(name)) = names.pop() else {
                    return Err(format!("`{presumed}` names no file"));
                };
                // Every directory the operand walks through must exist, `x`
                // of `x/../y.h` included.
                let mut directory = working.clone();
                for step in names {
                    match step {
                        Some(name) => {
                            directory.push(name);
                            std::fs::create_dir_all(&directory).map_err(failed)?;
                        }
                        None => {
                            directory.pop();
                        }
                    }
                    if !directory.starts_with(&root.0) {
                        return Err(format!("`{presumed}` leaves the private directory"));
                    }
                }
                Self {
                    file: directory.join(name),
                    working,
                    _root: root,
                    presumed: presumed.to_owned(),
                    absolute: false,
                    marked_map: None,
                }
            }
        };
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&copy.file)
            .map_err(failed)?;
        std::io::Write::write_all(&mut file, text.as_bytes()).map_err(failed)?;
        drop(file);
        copy.verify(&qcore_schemas::sha256_hex(text.as_bytes()))?;
        Ok(copy)
    }

    /// Read the copy back and require `sha256`.
    pub(crate) fn verify(&self, sha256: &str) -> Result<(), String> {
        let bytes = std::fs::read(&self.file)
            .map_err(|error| format!("the copy of `{}` is unreadable: {error}", self.presumed))?;
        if qcore_schemas::sha256_hex(&bytes) == sha256 {
            Ok(())
        } else {
            Err(format!(
                "the copy of `{}` does not hold the analysed bytes: its digest differs",
                self.presumed
            ))
        }
    }

    /// The operand, last on the command line, and the directory it is
    /// resolved from. A command with a working directory is never stored by
    /// `clang_reuse::LaunchCache`.
    fn append_operand(&self, command: &mut Command) {
        command.current_dir(&self.working);
        if self.absolute {
            let mut remap = OsString::from(&self.presumed);
            remap.push(";");
            remap.push(&self.file);
            command.args(["-Xclang", "-remap-file", "-Xclang"]);
            command.arg(remap);
        }
        command.arg(&self.presumed);
    }

    #[cfg(test)]
    pub(crate) fn root(&self) -> &Path {
        &self._root.0
    }

    #[cfg(test)]
    pub(crate) fn file(&self) -> &Path {
        &self.file
    }
}

/// The text of one frontend launch and how Clang reads it. Keep it until the
/// child has exited: dropping it removes the copy.
#[must_use]
pub(crate) struct FrontendText<'t> {
    text: &'t str,
    copy: Option<FrontendCopy>,
}

impl<'t> FrontendText<'t> {
    /// The launch of `text` for a unit whose input is `input`.
    ///
    /// # Errors
    /// [`admitted`] refuses the text or the copy cannot be written.
    pub(crate) fn new(input: &CSourceInput, text: &'t str) -> Result<Self, String> {
        let copy = admitted(input, text)?
            .map(|plan| match plan {
                CopyPlan::SingleFile { presumed } => FrontendCopy::create(&presumed, text),
                CopyPlan::Marked {
                    admitted_len,
                    occurrences,
                } => FrontendCopy::create_marked(text, admitted_len, &occurrences),
            })
            .transpose()?;
        Ok(Self { text, copy })
    }

    /// Whether Clang reads a copy, so the prefix map is not passed.
    pub(crate) fn is_copied(&self) -> bool {
        self.copy.is_some()
    }

    /// Coordinate inverse map when Clang reads a `#line`-marked copy, so JSON
    /// AST byte offsets and physical lines index the analysed `-E -P` text.
    pub(crate) fn marked_map(&self) -> Option<&MarkedSourceMap> {
        self.copy.as_ref()?.marked_map.as_ref()
    }

    /// The input operand: `-`, or the copy's presumed file.
    pub(crate) fn append_operand(&self, command: &mut Command) {
        match &self.copy {
            None => {
                command.arg("-");
            }
            Some(copy) => copy.append_operand(command),
        }
    }

    /// The bytes to pipe: the text, or nothing when Clang reads the copy.
    pub(crate) fn stdin(&self) -> &'t [u8] {
        if self.copy.is_some() {
            &[]
        } else {
            self.text.as_bytes()
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_frontend_copy.rs"]
mod tests;
