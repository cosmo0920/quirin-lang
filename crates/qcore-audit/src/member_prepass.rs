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

//! Card **OP-APP-RK-CALLBACKS-VIA-POLL-CB** (gateway rule 12n, amended in
//! place): the member-facts pre-pass of the pinned route.
//!
//! USER DECISION 2026-10-14 ("Build the agent's recommended set"), **R1** and
//! **F1**: before any unit is analysed, member facts are read from every
//! unit of Fluent Bit's production compile database (and the Monkey units the
//! run analyses), so a unit decides a member invocation over the run's set;
//! the fold stays demote-only.
//!
//! Every unit is preprocessed. A unit whose preprocessed text names no token
//! of any invoked member's closure graph (the member's record tags and path
//! segments, the setters whose formals the graph reaches, every function a
//! formal of the graph belongs to) is skipped: C reaches a member only through
//! its record's declaration and a function only through its name, so such a
//! unit holds no store, registration or address that the closure reads
//! (`QCore.AppRkCallbacks.skipping_a_silent_unit_keeps_the_run_set`). Every
//! other C unit is read whole for its facts
//! ([`qcore_c_gateway::callback_member_closure::read_unit`]); reading may add
//! tokens (a formal's function), so the selection is iterated to a fixed
//! point. A unit that names a token but cannot be read as C (a C++ or
//! assembly unit, a failed preprocessing or Clang run) is unread and opens
//! every member, except where the profile's `member-facts-scope.json` names
//! it outside the program with recorded evidence.
//!
//! Token matching uses 32-bit hashes of the unit's identifiers: a collision
//! only reads one more unit, never skips one.
//!
//! Card **CALLBACK-MEMBER-NON-C-UNITS** (rule 12n, amended in place): an
//! unread C++ unit whose `-E` text is the whole unit (no precompiled header
//! or module in its command or text) opens only the members whose own
//! closure-graph tokens its text names: the skipping reading above, applied
//! to each member's graph. An assembly unit, a failed preprocessing and a C
//! unit whose AST is not read still open every member.
//!
//! Card **MEMBER-PREPASS-OTHER-ROUTES** (rule 12n, amended in place): the
//! current and no-build routes run the same pre-pass over their own compile
//! databases, and the scope file's exclusions are re-checked at run time. The
//! scope file names the revision its evidence was taken at, and every entry a
//! typed evidence ([`Evidence`]) the pre-pass re-verifies against the run's
//! own sources inside the token fixed point, against the final tokens. An
//! exclusion whose evidence does not hold, or cannot be checked, is dropped:
//! the unit is preprocessed and read like any other, and a unit that then
//! cannot be read opens every member
//! (`QCore.MemberPrepassRoutes.a_stale_exclusion_never_closes_a_member`).
//!
//! Card **CONF-16** (`MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK`, rule 12n,
//! amended in place): a unit the gateway's preprocessing does not read falls
//! back to its own `-E -P` text only when that text names no deferred
//! source-location builtin ([`read_unit_text`]); otherwise it is unread.
//!
//! Card **MEMBER-PREPASS-MIXED-SPELLING** (rule 12n, amended in place):
//! evidence files of a `TokensAbsent` exclusion are deduplicated and ordered
//! by located path ([`crate::input_paths::locate`]) while keeping the spelled
//! path for publication, scope fragment matching uses located paths, and
//! generator sources / link-line paths resolving outside their declared root
//! are refused fail-closed (`QCore.MemberPrepassMixedSpelling`).
//!
//! Card **MEMBER-PREPASS-ASSEMBLY-UNITS** (rule 12n, amended in place): C's
//! token-skipping premise does not hold for assembly (`.S`, `.s`) or other
//! non-C/non-C++ units, which write through offsets and symbols no record
//! names (and whose `-E` output for `.s` is empty). Every non-C unit that is
//! not a whole-text C++ unit ([`non_c_prepass_action`]) is recorded as unread
//! without scoping and opens every member, even when its `-E` text names no
//! watched token (`QCore.MemberPrepassAssemblyUnits`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use qcore_c_gateway::callback_member_closure::{MemberFacts, closure_tokens, read_unit};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, LegacyFunctionScope};
use qcore_c_gateway::member_run_facts::{RunMemberFacts, declarations_unit};
use qcore_schemas::contract::ResourceContracts;
use serde_json::{Value, json};

use crate::compile_db::{CompileEntry, compiler_options, shell_words};

/// The profile file naming units outside the program.
pub const SCOPE_FILE: &str = "member-facts-scope.json";

/// The scope file's schema: 2 names the evidence revision and each entry's
/// typed evidence (card MEMBER-PREPASS-OTHER-ROUTES).
pub const SCOPE_SCHEMA: u64 = 2;

/// How an exclusion is re-verified at run time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// The unit's raw text (when it exists), every file Clang resolves for it
    /// under its own command (`-M -MG`), and the named generator `sources`
    /// (files, read with the files Clang resolves for their preprocessor
    /// directives under the unit's command, or directories, every file under
    /// them) name no token of the pre-pass; every include Clang leaves
    /// unresolved is one of `generated`, generated at build time from the
    /// sources. A unit absent from the inputs needs at least one source.
    TokensAbsent {
        sources: Vec<String>,
        generated: BTreeSet<String>,
    },
    /// The program's link lines (`links`, relative to the CMake build root
    /// holding `CMakeCache.txt` above the unit's compile directory) name
    /// `linked` and never `unlinked`: the unit's target is not linked into the
    /// audited program.
    NotLinked {
        links: Vec<String>,
        linked: String,
        unlinked: String,
    },
}

/// One unit the profile names outside the program: a path fragment, the
/// recorded evidence and how it is re-verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outside {
    pub fragment: String,
    pub why: String,
    pub evidence: Evidence,
}

/// The profile's scope file: the revision its evidence was taken at, and its
/// entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    pub evidence_revision: Option<String>,
    pub outside: Vec<Outside>,
}

fn text_list(entry: &Value, key: &str, path: &Path) -> Result<Vec<String>, String> {
    match &entry[key] {
        Value::Null => Ok(Vec::new()),
        Value::Array(items) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{}: `{key}` holds a non-text item", path.display()))
            })
            .collect(),
        _ => Err(format!("{}: `{key}` is not a list", path.display())),
    }
}

/// Read the profile's scope file (empty when absent). A file of another
/// schema, without its evidence revision, or with an entry whose evidence is
/// missing or unknown is refused: an exclusion that cannot be re-verified is
/// never taken.
pub fn load_scope(directory: &Path) -> Result<Scope, String> {
    let path = directory.join(SCOPE_FILE);
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(Scope::default());
    };
    let value: Value =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    if value["schema_version"].as_u64() != Some(SCOPE_SCHEMA) {
        return Err(format!(
            "{}: schema_version must be {SCOPE_SCHEMA} (the evidence revision and each \
             entry's re-checked evidence)",
            path.display()
        ));
    }
    let evidence_revision = value["evidence_revision"]
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "{}: no `evidence_revision` (the revision its evidence was taken at)",
                path.display()
            )
        })?;
    let outside = value["outside_program"]
        .as_array()
        .ok_or_else(|| format!("{}: no `outside_program` list", path.display()))?
        .iter()
        .map(|entry| {
            let text = |value: &Value, key: &str| {
                value[key]
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{}: an entry has no `{key}`", path.display()))
            };
            let fragment = text(entry, "fragment")?;
            let evidence = &entry["evidence"];
            let evidence = match evidence["kind"].as_str() {
                Some("tokens-absent") => Evidence::TokensAbsent {
                    sources: text_list(evidence, "sources", &path)?,
                    generated: text_list(evidence, "generated", &path)?
                        .into_iter()
                        .collect(),
                },
                Some("not-linked") => {
                    let links = text_list(evidence, "links", &path)?;
                    if links.is_empty() {
                        return Err(format!(
                            "{}: `{fragment}`: a not-linked evidence names no link line",
                            path.display()
                        ));
                    }
                    Evidence::NotLinked {
                        links,
                        linked: text(evidence, "linked")?,
                        unlinked: text(evidence, "unlinked")?,
                    }
                }
                other => {
                    return Err(format!(
                        "{}: `{fragment}`: evidence kind {other:?} is not `tokens-absent` or \
                         `not-linked`",
                        path.display()
                    ));
                }
            };
            Ok(Outside {
                why: text(entry, "why")?,
                fragment,
                evidence,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Scope {
        evidence_revision: Some(evidence_revision),
        outside,
    })
}

fn hash(word: &str) -> u32 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    word.hash(&mut hasher);
    let value = hasher.finish();
    (value ^ (value >> 32)) as u32
}

/// The identifiers of `text`, hashed, sorted and deduplicated. C translation
/// phase-2 line continuations (`\\\r\n`, `\\\n`) are spliced before scanning
/// so raw-text token checks never miss a line-spliced identifier (card
/// MEMBER-SCOPE-RECHECK-RAW-TEXT). Words inside literals are kept: an extra
/// word only reads one more unit.
fn identifiers(text: &str) -> Vec<u32> {
    let spliced;
    let text = if text.contains("\\\n") || text.contains("\\\r\n") {
        spliced = text.replace("\\\r\n", "").replace("\\\n", "");
        spliced.as_str()
    } else {
        text
    };
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if byte == b'_' || byte.is_ascii_alphabetic() {
            let start = at;
            while at < bytes.len() && (bytes[at] == b'_' || bytes[at].is_ascii_alphanumeric()) {
                at += 1;
            }
            out.push(hash(&text[start..at]));
        } else if byte.is_ascii_digit() {
            while at < bytes.len() && (bytes[at] == b'_' || bytes[at].is_ascii_alphanumeric()) {
                at += 1;
            }
        } else {
            at += 1;
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// How one unit was preprocessed.
enum Reading {
    /// A C unit: its identifiers.
    C(Vec<u32>),
    /// A unit that is not C (C++, assembly): its identifiers, from its own
    /// command with `-E`, why it is not read, and (card
    /// CALLBACK-MEMBER-NON-C-UNITS) whether its reading is scoped to the
    /// members whose tokens it names: a C++ unit whose text is the whole
    /// unit ([`scoped_cxx`]).
    Other(Vec<u32>, String, bool),
    /// Preprocessing failed: why.
    Failed(String),
    /// The profile names it outside the program: the scope entry's index.
    Outside(usize),
}

pub(crate) fn c_unit<'a>(
    entry: &CompileEntry,
    source: &'a str,
) -> Result<C11TranslationUnit<'a>, String> {
    let options = compiler_options(entry)?;
    Ok(C11TranslationUnit {
        source,
        include_paths: options.include_paths,
        definitions: options.definitions,
        preprocessor_options: options.preprocessor_options,
        dialect: options.dialect,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        input: options.input,
    })
}

fn is_c(entry: &CompileEntry) -> bool {
    entry.file.extension().and_then(|ext| ext.to_str()) == Some("c")
}

/// A unit's own recorded command as a program and its arguments: `-c` and
/// `-o FILE` dropped and, with `drop_input`, the unit's own input as well
/// (card MEMBER-PREPASS-OTHER-ROUTES: and every dependency-file flag, so a
/// dependency listing prints to standard output and writes nothing beside
/// the build).
fn own_arguments(entry: &CompileEntry, drop_input: bool) -> Result<(String, Vec<String>), String> {
    let words = shell_words(&entry.command)?;
    let (program, rest) = words.split_first().ok_or("empty command")?;
    let input = |word: &str| {
        let path = Path::new(word);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            entry.directory.join(path)
        };
        crate::compile_db::same_existing_path(&path, &entry.file)
    };
    let mut args = Vec::new();
    let mut skip = false;
    for word in rest {
        if skip {
            skip = false;
            continue;
        }
        match word.as_str() {
            "-c" | "-MD" | "-MMD" | "-MP" | "-M" | "-MM" | "-MG" => {}
            "-o" | "-MF" | "-MT" | "-MQ" => skip = true,
            _ if word.starts_with("-o") && word.len() > 2 => {}
            _ if ["-MF", "-MT", "-MQ"]
                .iter()
                .any(|flag| word.starts_with(flag) && word.len() > 3) => {}
            _ if drop_input && input(word) => {}
            _ => args.push(word.clone()),
        }
    }
    Ok((program.clone(), args))
}

/// Run `program args` from the unit's directory, `stdin` fed when given;
/// standard output, or the first line of standard error.
fn run_own(
    entry: &CompileEntry,
    program: &str,
    args: &[String],
    stdin: Option<&str>,
) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(&entry.directory)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    if let Some(text) = stdin {
        let mut pipe = child.stdin.take().ok_or("no standard input")?;
        pipe.write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .next()
            .unwrap_or("preprocessing failed")
            .to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Preprocess a unit with its own recorded command: `-c` and `-o FILE`
/// dropped, `extra` added, run from its directory. The command the build
/// compiled the unit with, so what it includes is what the program includes.
pub(crate) fn preprocess_own(entry: &CompileEntry, extra: &[&str]) -> Result<String, String> {
    let (program, mut args) = own_arguments(entry, false)?;
    args.extend(extra.iter().map(|word| (*word).to_owned()));
    run_own(entry, &program, &args, None)
}

/// The files of a Make dependency rule (`-M` output), target dropped.
fn dependency_files(rule: &str) -> Vec<String> {
    let joined = rule.replace("\\\r\n", " ").replace("\\\n", " ");
    let mut out = Vec::new();
    for line in joined.lines() {
        // The target ends at the first `:` followed by whitespace or the end.
        let bytes = line.as_bytes();
        let Some(colon) = (0..bytes.len())
            .find(|&at| bytes[at] == b':' && bytes.get(at + 1).is_none_or(u8::is_ascii_whitespace))
        else {
            continue;
        };
        let mut word = String::new();
        let mut chars = line[colon + 1..].chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' if chars.peek() == Some(&' ') => {
                    word.push(' ');
                    chars.next();
                }
                ch if ch.is_whitespace() => {
                    if !word.is_empty() {
                        out.push(std::mem::take(&mut word));
                    }
                }
                ch => word.push(ch),
            }
        }
        if !word.is_empty() {
            out.push(word);
        }
    }
    out
}

/// Split a dependency listing into the files Clang resolved (from the unit's
/// directory) and the names it left unresolved (`-MG`).
fn resolve_dependencies(entry: &CompileEntry, rule: &str) -> (Vec<PathBuf>, BTreeSet<String>) {
    let mut found = Vec::new();
    let mut missing = BTreeSet::new();
    for name in dependency_files(rule) {
        let path = Path::new(&name);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            entry.directory.join(path)
        };
        if path.is_file() {
            found.push(path);
        } else if name != "-" {
            missing.insert(name);
        }
    }
    (found, missing)
}

/// The preprocessor directive lines of a generator source (a grammar, a
/// header template), continuation lines kept: what its generated C includes.
fn directive_lines(text: &str) -> String {
    let mut out = String::new();
    let mut continued = false;
    for line in text.lines() {
        if continued || line.trim_start().starts_with('#') {
            out.push_str(line);
            out.push('\n');
            continued = line.ends_with('\\');
        }
    }
    out
}

/// Every regular file under `directory`, sorted, without following links.
fn files_under(directory: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries = fs::read_dir(directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    entries.sort();
    for path in entries {
        let kind = fs::symlink_metadata(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .file_type();
        if kind.is_dir() {
            files_under(&path, out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// The CMake build root above a unit's compile directory: the nearest
/// ancestor holding `CMakeCache.txt`, falling back to the directory's located
/// path when the compile directory is reached through a symlink outside the
/// build tree (card MEMBER-PREPASS-MIXED-SPELLING).
fn cmake_root(directory: &Path) -> Option<PathBuf> {
    if let Some(root) = directory
        .ancestors()
        .find(|dir| dir.join("CMakeCache.txt").is_file())
    {
        return Some(root.to_path_buf());
    }
    let located = crate::input_paths::locate(directory);
    located
        .path()
        .ancestors()
        .find(|dir| dir.join("CMakeCache.txt").is_file())
        .map(Path::to_path_buf)
}

/// Card **MEMBER-PREPASS-MIXED-SPELLING**: match a compile entry's file
/// against `scope` using its located path (`crate::input_paths::locate`), so
/// symlinked and relative compile-database spellings agree with canonical
/// spellings, while an escaping symlink placed under an excluded directory is
/// never falsely excluded.
#[must_use]
pub fn matching_outside_index(file: &Path, scope: &[Outside]) -> Option<usize> {
    let located = crate::input_paths::locate(file);
    let path = located.path().to_string_lossy().replace('\\', "/");
    scope
        .iter()
        .position(|outside| path.contains(&outside.fragment))
}

/// Card **CHECKPOINT-RESUME-REPAYS-PREPASSES**: digest any external CMake link
/// line files referenced by `Evidence::NotLinked` scope entries for `entries`,
/// so a build-directory link-line change invalidates a cached pre-pass.
/// Returns `None` when no `NotLinked` scope entry matches any unit.
pub(crate) fn scope_external_sha256(
    entries: &[CompileEntry],
    scope: &Scope,
) -> Result<Option<String>, String> {
    let mut records = Vec::new();
    for entry in entries {
        let Some(index) = matching_outside_index(&entry.file, &scope.outside) else {
            continue;
        };
        let outside = &scope.outside[index];
        if let Evidence::NotLinked { links, .. } = &outside.evidence {
            let root = cmake_root(&entry.directory);
            let link_digests = links
                .iter()
                .map(|link| {
                    let digest = root
                        .as_deref()
                        .and_then(|dir| {
                            let file = dir.join(link);
                            matches!(
                                crate::input_paths::place(&file, dir),
                                crate::input_paths::Placement::Inside(_)
                            )
                            .then_some(file)
                        })
                        .and_then(|file| fs::read(&file).ok())
                        .map(|bytes| qcore_schemas::sha256_hex(&bytes));
                    json!([link, digest])
                })
                .collect::<Vec<_>>();
            let path = entry.file.to_string_lossy().replace('\\', "/");
            records.push(json!([path, link_digests]));
        }
    }
    if records.is_empty() {
        return Ok(None);
    }
    crate::checkpoint::json_sha256(&Value::Array(records)).map(Some)
}

/// Card **MEMBER-PREPASS-MIXED-SPELLING**: one evidence file of a
/// `TokensAbsent` exclusion, pairing its located path
/// (`crate::input_paths::locate`, for deduplication and deterministic ordering
/// across symlinked or relative checkout spellings) with its spelled path (for
/// publication in dropped-exclusion reasons).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceFile {
    pub located: PathBuf,
    pub spelled: PathBuf,
}

/// Card **MEMBER-PREPASS-MIXED-SPELLING**: deduplicate and order a
/// `TokensAbsent` exclusion's evidence files by located path
/// (`crate::input_paths::locate`), keeping the first spelled path seen for
/// each located file for publication.
#[must_use]
pub fn dedupe_evidence_files(raw: Vec<PathBuf>) -> Vec<EvidenceFile> {
    let mut by_located: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
    for spelled in raw {
        let located = crate::input_paths::locate(&spelled).path().to_path_buf();
        by_located.entry(located).or_insert(spelled);
    }
    by_located
        .into_iter()
        .map(|(located, spelled)| EvidenceFile { located, spelled })
        .collect()
}

/// Card MEMBER-PREPASS-OTHER-ROUTES: re-verify one excluded unit's evidence
/// Card MEMBER-SCOPE-RECHECK-RAW-TEXT: the re-verification evidence for one
/// excluded unit. When a `tokens-absent` unit exists on disk with no
/// unresolved includes, its own `-E` preprocessed text is also scanned
/// (`preprocessed_ids`) so macro `##` token pasting cannot hide a final token.
/// When the unit is absent or has unresolved generated includes, `preprocessed_ids`
/// is `None` and the check rests on the raw-text files under the stated
/// no-synthesis premise (`QCore.MemberScopeRecheckRawText`).
struct ExclusionEvidence {
    files: Vec<EvidenceFile>,
    preprocessed_ids: Option<Vec<u32>>,
}

/// Card MEMBER-PREPASS-OTHER-ROUTES / MEMBER-SCOPE-RECHECK-RAW-TEXT:
/// re-verify one excluded unit's evidence against the run's sources, up to the
/// token test: the files whose text must name no token (none for a linkage
/// evidence) plus any available preprocessed identifiers, or why the evidence
/// cannot hold whatever the tokens.
fn exclusion_evidence(
    entry: &CompileEntry,
    outside: &Outside,
    source_root: Option<&Path>,
) -> Result<ExclusionEvidence, String> {
    match &outside.evidence {
        Evidence::NotLinked {
            links,
            linked,
            unlinked,
        } => {
            let root = cmake_root(&entry.directory).ok_or_else(|| {
                format!(
                    "no CMakeCache.txt above {} to read the link lines from",
                    entry.directory.display()
                )
            })?;
            for link in links {
                let path = root.join(link);
                if !matches!(
                    crate::input_paths::place(&path, &root),
                    crate::input_paths::Placement::Inside(_)
                ) {
                    return Err(format!(
                        "link line {} resolves outside CMake build root {}",
                        path.display(),
                        root.display()
                    ));
                }
                let text = fs::read_to_string(&path)
                    .map_err(|error| format!("link line {}: {error}", path.display()))?;
                if !text.contains(linked.as_str()) {
                    return Err(format!(
                        "link line {} does not name `{linked}`",
                        path.display()
                    ));
                }
                if text.contains(unlinked.as_str()) {
                    return Err(format!("link line {} names `{unlinked}`", path.display()));
                }
            }
            Ok(ExclusionEvidence {
                files: Vec::new(),
                preprocessed_ids: None,
            })
        }
        Evidence::TokensAbsent { sources, generated } => {
            let mut files = Vec::new();
            let mut missing = BTreeSet::new();
            if entry.file.is_file() {
                let rule = preprocess_own(entry, &["-M", "-MG"])
                    .map_err(|why| format!("its includes could not be listed: {why}"))?;
                let (found, unresolved) = resolve_dependencies(entry, &rule);
                files.push(entry.file.clone());
                files.extend(found);
                missing.extend(unresolved);
            } else if sources.is_empty() {
                return Err(
                    "the unit is absent and the scope names no source it is generated from".into(),
                );
            }
            if !sources.is_empty() {
                let root = source_root
                    .ok_or("the scope names generator sources but the route has no source root")?;
                let (program, mut base) = own_arguments(entry, true)?;
                base.extend(["-M", "-MG"].map(str::to_owned));
                for source in sources {
                    let path = root.join(source);
                    if !matches!(
                        crate::input_paths::place(&path, root),
                        crate::input_paths::Placement::Inside(_)
                    ) {
                        return Err(format!(
                            "source {} resolves outside source root {}",
                            path.display(),
                            root.display()
                        ));
                    }
                    if path.is_dir() {
                        files_under(&path, &mut files)?;
                        continue;
                    }
                    let text = fs::read(&path)
                        .map_err(|error| format!("source {}: {error}", path.display()))?;
                    files.push(path.clone());
                    let directives = directive_lines(&String::from_utf8_lossy(&text));
                    if directives.is_empty() {
                        continue;
                    }
                    let mut args = base.clone();
                    if let Some(parent) = path.parent() {
                        args.push("-iquote".into());
                        args.push(parent.display().to_string());
                    }
                    args.extend(["-x", "c", "-"].map(str::to_owned));
                    let rule =
                        run_own(entry, &program, &args, Some(&directives)).map_err(|why| {
                            format!(
                                "the includes of source {} could not be listed: {why}",
                                path.display()
                            )
                        })?;
                    let (found, unresolved) = resolve_dependencies(entry, &rule);
                    files.extend(found);
                    missing.extend(unresolved);
                }
            }
            if let Some(name) = missing.iter().find(|name| !generated.contains(*name)) {
                return Err(format!(
                    "`{name}` is not resolved and the scope does not name it as generated"
                ));
            }
            if let (Some(name), true) = (missing.iter().next(), sources.is_empty()) {
                return Err(format!(
                    "`{name}` is generated but the scope names no source it is generated from"
                ));
            }
            let preprocessed_ids = if entry.file.is_file() && missing.is_empty() {
                let preprocessed = preprocess_own(entry, &["-E"]).map_err(|why| {
                    format!("its preprocessing failed despite no unresolved includes: {why}")
                })?;
                Some(identifiers(&preprocessed))
            } else {
                None
            };
            let files = dedupe_evidence_files(files);
            Ok(ExclusionEvidence {
                files,
                preprocessed_ids,
            })
        }
    }
}

#[cfg(test)]
fn exclusion_files(
    entry: &CompileEntry,
    outside: &Outside,
    source_root: Option<&Path>,
) -> Result<Vec<PathBuf>, String> {
    exclusion_evidence(entry, outside, source_root)
        .map(|ev| ev.files.into_iter().map(|file| file.spelled).collect())
}

fn read_identifiers(entry: &CompileEntry, scope: &[Outside]) -> Reading {
    if let Some(index) = matching_outside_index(&entry.file, scope) {
        return Reading::Outside(index);
    }
    match preprocess_own(entry, &["-E"]) {
        Ok(text) if is_c(entry) => Reading::C(identifiers(&text)),
        Ok(text) => {
            let mut why = format!(
                "a unit that is not C (`{}`)",
                entry
                    .file
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or("?")
            );
            let scoped = match scoped_cxx(entry, &text) {
                Ok(scoped) => scoped,
                Err(reason) => {
                    why.push_str(&format!("; {reason}"));
                    false
                }
            };
            Reading::Other(identifiers(&text), why, scoped)
        }
        Err(error) => Reading::Failed(format!("its preprocessing failed: {error}")),
    }
}

/// Card **MEMBER-PREPASS-ASSEMBLY-UNITS** (rule 12n, amended in place):
/// how the member pre-pass classifies a preprocessed non-C unit
/// (`QCore.MemberPrepassAssemblyUnits.NonCAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NonCPrepassAction {
    /// Whole-text C++ unit naming no watched token: skipped under C/C++'s
    /// record-definition premise.
    Skip,
    /// Whole-text C++ unit naming at least one watched token: recorded as
    /// unread and scoped to the watched tokens it names.
    UnreadScoped,
    /// Assembly unit (`.S`, `.s`, etc.), other non-C/non-C++ unit, or C++
    /// unit whose `-E` text is not the whole unit: recorded as unread
    /// without scoping, opening every member fail-closed regardless of
    /// whether its `-E` text names any watched token.
    UnreadOpenAll,
}

/// Pure decision function for a preprocessed non-C unit
/// (`QCore.MemberPrepassAssemblyUnits.nonCAction`).
#[must_use]
pub const fn non_c_prepass_action(whole_text_cxx: bool, names_any_token: bool) -> NonCPrepassAction {
    if !whole_text_cxx {
        NonCPrepassAction::UnreadOpenAll
    } else if names_any_token {
        NonCPrepassAction::UnreadScoped
    } else {
        NonCPrepassAction::Skip
    }
}

/// The extensions of a C++ unit (the driver's own).
const CXX_EXTENSIONS: &[&str] = &["cc", "cp", "cxx", "cpp", "CPP", "c++", "C"];

/// The flags under which a unit's `-E` text may not be the whole unit: a
/// precompiled header or a module stands in for text, and `-Xclang` may pass
/// either.
const NOT_TEXTUAL_FLAGS: &[&str] = &[
    "-include",
    "-fmodule",
    "-fcxx-modules",
    "-fprebuilt-module-path",
    "-fimplicit-module",
    "-fbuiltin-module-map",
    "-emit-pch",
    "-emit-module",
    "--precompile",
    "-Xclang",
];

/// Card CALLBACK-MEMBER-NON-C-UNITS (rule 12n): whether an unread unit's
/// reading is scoped to the members whose closure-graph tokens its
/// preprocessed text names. `Ok(true)` for a C++ unit whose `-E` text is the
/// whole unit: C++, like C, reaches a member only through its record's
/// definition (a member access, an initializer and a whole-object write all
/// need the complete type, so its tag or a typedef the text spells) and a
/// function only through its name. `Ok(false)` for an assembly or other unit,
/// which writes through offsets and symbols no record names; `Err` for a C++
/// unit whose command reads a precompiled header or a module, or whose text
/// declares or imports a module (the text is then not the whole unit). Every
/// unit that is not scoped opens every member when it names a token.
fn scoped_cxx(entry: &CompileEntry, text: &str) -> Result<bool, String> {
    let cxx = entry
        .file
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| CXX_EXTENSIONS.contains(&ext));
    if !cxx {
        return Ok(false);
    }
    let words = shell_words(&entry.command)?;
    if let Some(flag) = words.iter().skip(1).find(|word| {
        NOT_TEXTUAL_FLAGS
            .iter()
            .any(|flag| word.as_str() == *flag || word.starts_with(flag))
    }) {
        return Err(format!(
            "its command may read a precompiled header or module (`{flag}`)"
        ));
    }
    if let Some(line) = text.lines().find(|line| module_line(line)) {
        return Err(format!(
            "its text declares or imports a module (`{}`)",
            line.trim()
        ));
    }
    Ok(true)
}

/// A line of preprocessed C++ that declares or imports a module, or a
/// module pragma Clang leaves in `-E` output.
fn module_line(line: &str) -> bool {
    let line = line.trim_start();
    if line.starts_with("#pragma") {
        return line
            .split_whitespace()
            .nth(1)
            .is_some_and(|word| word == "clang")
            && line.split_whitespace().nth(2) == Some("module");
    }
    let line = line.strip_prefix("export").map_or(line, str::trim_start);
    ["module", "import"].iter().any(|word| {
        line.strip_prefix(word).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|next| !(next == '_' || next.is_ascii_alphanumeric()))
        })
    })
}

/// The C dialect a command names (`-std=`), for reading preprocessed text.
pub(crate) fn dialect_of(entry: &CompileEntry) -> qcore_c_gateway::legacy_c::CCompilerDialect {
    use qcore_c_gateway::legacy_c::CCompilerDialect;
    let words = shell_words(&entry.command).unwrap_or_default();
    match words
        .iter()
        .rev()
        .find_map(|word| word.strip_prefix("-std="))
    {
        Some("gnu90") => CCompilerDialect::Gnu90,
        Some("c99") => CCompilerDialect::C99,
        Some("c11") => CCompilerDialect::C11,
        Some("gnu99") => CCompilerDialect::Gnu99,
        Some("gnu11") => CCompilerDialect::Gnu11,
        _ => CCompilerDialect::Gnu17,
    }
}

/// A unit's facts: read through the gateway's own preprocessing where its
/// compile command is one the gateway reads (the analysis's input), and
/// otherwise from the text its recorded command preprocesses (`-E -P`).
pub fn read_facts(entry: &CompileEntry) -> Result<MemberFacts, String> {
    read_facts_in(entry, None, None)
}

struct HandoffRetain<'a> {
    functions: &'a BTreeSet<String>,
    constants: &'a BTreeSet<String>,
}

fn read_facts_in(
    entry: &CompileEntry,
    lifetime: Option<&ResourceContracts>,
    handoff_retain: Option<&HandoffRetain<'_>>,
) -> Result<MemberFacts, String> {
    let read = |source: &str, unit: &C11TranslationUnit<'_>| -> Result<MemberFacts, String> {
        let mut facts = read_unit(source, unit)?;
        if let Some(contracts) = lifetime {
            facts.lifetime_source = Some(qcore_c_gateway::loop_lifetime_source::read_unit(
                source, unit, contracts,
            )?);
        }
        facts.clear_build_state();
        if let Some(retain) = handoff_retain {
            // `RunMemberFacts::units` never consults `parameter_types` (parameter
            // guards read the analysing unit's own AST) and only consults
            // `result_types` / `typed_constants` for declared hand-off guards.
            // Dropping unreferenced header prototypes/enumerators avoids retaining
            // thousands of duplicated system-header declarations per unit.
            facts.parameter_types.clear();
            facts
                .result_types
                .retain(|name, _| retain.functions.contains(name));
            facts
                .typed_constants
                .retain(|constant, _| retain.constants.contains(constant));
        }
        Ok(facts)
    };
    read_unit_text(entry, read)
}

/// Card CONF-16 (`MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK`, rule 12n): the
/// route a unit's text is read through (`QCore.MemberPrepassSourceLocation.Route`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FallbackRoute {
    /// The gateway's own preprocessing read the unit, with its admissions.
    Gateway,
    /// The unit's own `-E -P` text, read as an anonymous text.
    OwnText,
    /// No facts: the own text names a deferred source-location builtin.
    Refused,
}

/// The route decision (`QCore.MemberPrepassSourceLocation.route`), bound by
/// `tests/vectors/member_prepass_source_location.vectors.json`. Pure: the
/// caller measures whether the gateway read the unit and whether the own
/// text names a deferred source-location builtin.
pub(crate) const fn fallback_route(
    gateway_read: bool,
    names_source_location: bool,
) -> FallbackRoute {
    if gateway_read {
        FallbackRoute::Gateway
    } else if names_source_location {
        FallbackRoute::Refused
    } else {
        FallbackRoute::OwnText
    }
}

/// The spellings every deferred source-location builtin starts with
/// (`__builtin_FILE` also covers `__builtin_FILE_NAME`).
const SOURCE_LOCATION_PREFIXES: [&str; 3] =
    ["__builtin_FILE", "__builtin_LINE", "__builtin_COLUMN"];

/// Whether a text names a deferred source-location builtin anywhere, a
/// literal or a longer identifier included. The fallback text is read as an
/// anonymous text, for which the gateway's admission
/// (`legacy_c::source_location::decide`) refuses every occurrence, and it
/// skips the scan only for a text naming none of these spellings; this
/// substring test is true of every text the gateway's scan finds an
/// occurrence in, so it refuses at least what the gateway refuses
/// (`QCore.MemberPrepassSourceLocation.own_text_is_admitted_by_the_gateway`).
pub(crate) fn names_source_location_builtin(text: &str) -> bool {
    SOURCE_LOCATION_PREFIXES
        .iter()
        .any(|name| text.contains(name))
}

/// Read a unit's text for the pre-passes (this one and the outer selection's
/// record graph, `outer_selection::read_graph`): through the gateway's own
/// preprocessing where its compile command is one the gateway reads (with
/// every admission, rule 11ab among them), and otherwise from the text its
/// recorded command preprocesses (`-E -P`), read as an anonymous text.
///
/// Card CONF-16: the frontend that reads that anonymous text from standard
/// input answers a deferred source-location builtin from the text's
/// coordinates (`__builtin_LINE`, `__builtin_COLUMN`) or with `<stdin>`
/// (`__builtin_FILE`, `__builtin_FILE_NAME`), not as the build does. The
/// gateway refuses every such occurrence in an anonymous text, and the
/// fallback now refuses the same way: a text naming one yields no facts, so
/// the unit is unread and opens every member (rule 12n) or reaches every
/// record (rule 31), never a fact from wrong coordinates.
pub(crate) fn read_unit_text<T>(
    entry: &CompileEntry,
    read: impl FnOnce(&str, &C11TranslationUnit<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let source = fs::read_to_string(&entry.file).map_err(|error| error.to_string())?;
    let gateway = c_unit(entry, &source).and_then(|unit| {
        qcore_c_gateway::legacy_c::preprocess_unrestricted_c11(&unit)
            .map(|preprocessed| (preprocessed, unit))
            .map_err(|error| error.to_string())
    });
    let gateway_refusal = match gateway {
        Ok((preprocessed, unit)) => return read(&preprocessed, &unit),
        Err(why) => why,
    };
    let preprocessed = preprocess_own(entry, &["-E", "-P"])?;
    match fallback_route(false, names_source_location_builtin(&preprocessed)) {
        FallbackRoute::Refused => Err(format!(
            "the gateway did not read it ({gateway_refusal}), and its own `-E -P` text \
             names a deferred source-location builtin (`__builtin_FILE`, \
             `__builtin_FILE_NAME`, `__builtin_LINE` or `__builtin_COLUMN`), which the \
             standard-input frontend would answer from that text's coordinates or with \
             `<stdin>` (card CONF-16, rule 11ab)"
        )),
        FallbackRoute::Gateway | FallbackRoute::OwnText => read(
            &preprocessed,
            &C11TranslationUnit {
                source: &preprocessed,
                dialect: dialect_of(entry),
                ..Default::default()
            },
        ),
    }
}

/// What the pre-pass read, and its evidence for the sidecar.
pub struct Prepass {
    pub facts: Arc<RunMemberFacts>,
    pub section: Value,
}

/// Run the pre-pass over `entries` for the members `contracts` invoke;
/// `None` when no declaration invokes a member. `source_root` resolves the
/// scope's generator sources (card MEMBER-PREPASS-OTHER-ROUTES).
pub fn run(
    entries: &[CompileEntry],
    contracts: &ResourceContracts,
    scope: &Scope,
    source_root: Option<&Path>,
    jobs: usize,
) -> Option<Prepass> {
    let members = crate::callback_member_fold::member_declarations(contracts)
        .into_values()
        .flatten()
        .collect::<BTreeSet<_>>();
    let lifetime = contracts
        .lifetime_declarations()
        .filter_map(|(_, d)| d.lifetime.as_ref())
        .collect::<Vec<_>>();
    let mut lifetime_tokens = BTreeSet::new();
    for declared in &lifetime {
        for p in declared
            .registered
            .iter()
            .chain(declared.blocks.iter().flat_map(|b| {
                b.clauses.iter().filter_map(|c| {
                    if let qcore_schemas::loop_lifetime::LocalClause::Registered(p) = c {
                        Some(p)
                    } else {
                        None
                    }
                })
            }))
        {
            lifetime_tokens.insert(p.record.clone());
            lifetime_tokens.extend(p.interior.iter().chain(&p.holder).cloned());
        }
        for b in &declared.bindings {
            lifetime_tokens.extend(b.members.iter().cloned());
        }
    }
    if members.is_empty() && lifetime.is_empty() {
        return None;
    }
    let mut handoff_functions = BTreeSet::new();
    let mut handoff_constants = BTreeSet::new();
    for (name, declared) in contracts.retaining() {
        if let Some(handoff) = &declared.handoff {
            handoff_functions.insert(name.clone());
            handoff_constants.insert(handoff.guard.constant.clone());
        }
    }
    let handoff_retain = HandoffRetain {
        functions: &handoff_functions,
        constants: &handoff_constants,
    };
    let declared = crate::callback_member_fold::declared_stores(contracts);
    let declarations = declarations_unit(&declared);
    let label = |entry: &CompileEntry| entry.file.to_string_lossy().replace('\\', "/");
    // Every unit's identifiers, once (in parallel, consumed in order).
    let mut readings = Vec::with_capacity(entries.len());
    let _ = crate::parallel::run_ordered(
        entries.iter().collect::<Vec<_>>(),
        jobs,
        None,
        |entry| read_identifiers(entry, &scope.outside),
        |reading| {
            readings.push(reading);
            Ok::<(), ()>(())
        },
    );
    // Card MEMBER-PREPASS-OTHER-ROUTES: every excluded unit's evidence,
    // re-verified against the run's sources up to the token test, and the
    // identifiers of every file the test reads (once each).
    let excluded = readings
        .iter()
        .enumerate()
        .filter_map(|(index, reading)| match reading {
            Reading::Outside(entry) => Some((index, *entry)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut evidence: BTreeMap<usize, Result<ExclusionEvidence, String>> = BTreeMap::new();
    let _ = crate::parallel::run_ordered(
        excluded,
        jobs,
        None,
        |(index, outside)| {
            (
                index,
                exclusion_evidence(&entries[index], &scope.outside[outside], source_root),
            )
        },
        |(index, files)| {
            evidence.insert(index, files);
            Ok::<(), ()>(())
        },
    );
    let paths = evidence
        .values()
        .filter_map(|ev| ev.as_ref().ok())
        .flat_map(|ev| ev.files.iter().map(|file| &file.located))
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut file_ids: BTreeMap<PathBuf, Result<Vec<u32>, String>> = BTreeMap::new();
    let _ = crate::parallel::run_ordered(
        paths.into_iter().collect::<Vec<_>>(),
        jobs,
        None,
        |located| {
            let ids = fs::read(&located)
                .map(|bytes| identifiers(&String::from_utf8_lossy(&bytes)))
                .map_err(|error| error.to_string());
            (located, ids)
        },
        |(located, ids)| {
            file_ids.insert(located, ids);
            Ok::<(), ()>(())
        },
    );
    let mut dropped: BTreeMap<String, String> = BTreeMap::new();
    let mut read: BTreeMap<usize, MemberFacts> = BTreeMap::new();
    let mut seen_records: std::collections::HashMap<
        String,
        Vec<Option<qcore_c_gateway::callback_member_closure::RecordKeys>>,
    > = std::collections::HashMap::new();
    let mut seen_layouts: std::collections::HashMap<
        String,
        Vec<qcore_c_gateway::callback_member_closure::UnionLayout>,
    > = std::collections::HashMap::new();
    let mut unread: BTreeMap<String, String> = BTreeMap::new();
    let mut outside = BTreeMap::new();
    let mut tokens;
    let mut rounds = 0usize;
    let mut failed_asts = BTreeMap::new();
    // Read every C unit naming a token of the closures over what is read so
    // far, until no unread C unit names one. The tokens are recomputed each
    // round (the records read refine a member's keys, which may drop a
    // member name the bootstrap round used); the read set only grows, so the
    // loop ends, and at its end every C unit naming a final token is read.
    // Card MEMBER-PREPASS-OTHER-ROUTES: at each fixed point of the reading
    // (no unread C unit names a token), every remaining exclusion is
    // re-checked against the tokens of that fixed point (the bootstrap
    // round's tokens, before the records refine the members' keys, are never
    // used); a dropped exclusion is read like any other unit, the reading
    // resumes, and an exclusion is never restored, so the loop still ends,
    // and at its end every exclusion holds against the final tokens.
    loop {
        rounds += 1;
        tokens = lifetime_tokens.clone();
        {
            // Retain only references while computing this round's closure.
            // No duplicate facts remain live during the next unit reads.
            let mut views = read.values().collect::<Vec<_>>();
            views.push(&declarations);
            for member in &members {
                tokens.extend(closure_tokens(&views, member));
            }
        }
        let hashes = tokens
            .iter()
            .map(|token| hash(token))
            .collect::<BTreeSet<_>>();
        let names = |ids: &[u32]| hashes.iter().any(|token| ids.binary_search(token).is_ok());
        let selected = readings
            .iter()
            .enumerate()
            .filter(|(index, reading)| {
                !read.contains_key(index) && matches!(reading, Reading::C(ids) if names(ids))
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if selected.is_empty() {
            // The fixed point of the reading: re-check every remaining
            // exclusion against these (final) tokens; a dropped one is read
            // like any other unit and the reading resumes.
            let stale = readings
                .iter()
                .enumerate()
                .filter_map(|(index, reading)| {
                    let Reading::Outside(_) = reading else {
                        return None;
                    };
                    let why = match &evidence[&index] {
                        Err(why) => why.clone(),
                        Ok(ev) => {
                            let named = ev
                                .files
                                .iter()
                                .find_map(|file| match &file_ids[&file.located] {
                                    Err(why) => Some(format!("{}: {why}", file.spelled.display())),
                                    Ok(ids) if names(ids) => Some(format!(
                                        "{} names a token of the pre-pass ({})",
                                        file.spelled.display(),
                                        tokens
                                            .iter()
                                            .filter(|token| ids.binary_search(&hash(token)).is_ok())
                                            .take(3)
                                            .map(|token| format!("`{token}`"))
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    )),
                                    Ok(_) => None,
                                })
                                .or_else(|| {
                                    ev.preprocessed_ids
                                        .as_ref()
                                        .filter(|ids| names(ids.as_slice()))
                                        .map(|ids| {
                                            format!(
                                                "{} preprocessed text names a token of the pre-pass ({})",
                                                entries[index].file.display(),
                                                tokens
                                                    .iter()
                                                    .filter(|token| {
                                                        ids.binary_search(&hash(token)).is_ok()
                                                    })
                                                    .take(3)
                                                    .map(|token| format!("`{token}`"))
                                                    .collect::<Vec<_>>()
                                                    .join(", ")
                                            )
                                        })
                                });
                            named?
                        }
                    };
                    Some((index, why))
                })
                .collect::<Vec<_>>();
            if stale.is_empty() {
                break;
            }
            let mut fresh = Vec::with_capacity(stale.len());
            let _ = crate::parallel::run_ordered(
                stale,
                jobs,
                None,
                |(index, why)| (index, why, read_identifiers(&entries[index], &[])),
                |result| {
                    fresh.push(result);
                    Ok::<(), ()>(())
                },
            );
            for (index, why, reading) in fresh {
                dropped.insert(label(&entries[index]), why);
                readings[index] = reading;
            }
            continue;
        }
        let round_progress = crate::route_progress::Phase::begin(
            format!("member facts pre-pass round {rounds}"),
            selected.len(),
            jobs,
        );
        let _ = crate::parallel::run_ordered(
            selected,
            jobs,
            None,
            |index| {
                let unit_label = label(&entries[index]);
                (
                    index,
                    round_progress.unit(&unit_label, || {
                        read_facts_in(
                            &entries[index],
                            (!lifetime.is_empty()).then_some(contracts),
                            Some(&handoff_retain),
                        )
                    }),
                )
            },
            |(index, result)| {
                match result {
                    Ok(mut facts) => {
                        // `Tables::of` folds `records` and `union_layouts` by
                        // distinct readings per tag/union across units. Keep
                        // every new reading and drop exact duplicates already
                        // recorded by an earlier unit so ~1,000+ units do not
                        // retain identical copies of every system-header struct.
                        facts.records.retain(|tag, keys| {
                            let seen = seen_records.entry(tag.clone()).or_default();
                            if seen.contains(keys) {
                                false
                            } else {
                                seen.push(keys.clone());
                                true
                            }
                        });
                        facts.union_layouts.retain(|union, layout| {
                            let seen = seen_layouts.entry(union.clone()).or_default();
                            if seen.contains(layout) {
                                false
                            } else {
                                seen.push(layout.clone());
                                true
                            }
                        });
                        read.insert(index, facts);
                    }
                    Err(why) => {
                        // Never selected again; unread below.
                        failed_asts.insert(index, format!("its AST is not read: {why}"));
                        read.insert(index, MemberFacts::default());
                    }
                }
                Ok::<(), ()>(())
            },
        );
        round_progress.end("read");
    }
    // The units that are not read: a whole-text C++ unit naming a final token
    // (scoped to the tokens it names), any assembly or other non-whole-text-C++
    // unit regardless of whether its `-E` text names a token (card
    // MEMBER-PREPASS-ASSEMBLY-UNITS: C's token-skipping premise does not hold
    // for assembly), a unit whose preprocessing failed (its tokens are
    // unknown), and a C unit whose AST failed.
    let hashes = tokens
        .iter()
        .map(|token| hash(token))
        .collect::<BTreeSet<_>>();
    let names = |ids: &[u32]| hashes.iter().any(|token| ids.binary_search(token).is_ok());
    // Card CALLBACK-MEMBER-NON-C-UNITS: a scoped unread unit's final tokens
    // (a hash collision only adds a token, so only opens more).
    let mut scoped: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (index, reading) in readings.iter().enumerate() {
        let key = label(&entries[index]);
        match reading {
            Reading::Other(ids, why, whole_text_cxx) => {
                match non_c_prepass_action(*whole_text_cxx, names(ids)) {
                    NonCPrepassAction::Skip => {}
                    NonCPrepassAction::UnreadScoped => {
                        scoped.insert(
                            key.clone(),
                            tokens
                                .iter()
                                .filter(|token| ids.binary_search(&hash(token)).is_ok())
                                .cloned()
                                .collect(),
                        );
                        unread.insert(key, why.clone());
                    }
                    NonCPrepassAction::UnreadOpenAll => {
                        unread.insert(key, why.clone());
                    }
                }
            }
            Reading::Failed(why) => {
                unread.insert(key, why.clone());
            }
            Reading::Outside(entry) => {
                outside.insert(key, scope.outside[*entry].why.clone());
            }
            Reading::C(_) => {}
        }
    }
    for (index, why) in failed_asts {
        unread.insert(label(&entries[index]), why);
        read.remove(&index);
    }
    drop(seen_records);
    drop(seen_layouts);
    drop(readings);
    drop(evidence);
    drop(file_ids);
    let mut units = read.into_values().collect::<Vec<_>>();
    units.push(declarations);
    let read_count = units.len() - 1;
    let facts = Arc::new(RunMemberFacts::new(units, unread).with_scoped(tokens.clone(), scoped));
    crate::parallel::reclaim_allocator_pages();
    // Card CALLBACK-MEMBER-NON-C-UNITS: which unread units open each invoked
    // member (evidence; the closure reads the same `opens`).
    let non_c = json!({
        "meaning": "rule 12n, card CALLBACK-MEMBER-NON-C-UNITS: an unread C++ unit whose preprocessed text (its own command, -E) is the whole unit opens only an invoked member whose closure-graph tokens it names (or one with a graph token it was not checked against); every other unread unit (a failed preprocessing, an assembly unit, a C unit whose AST was not read, a C++ unit reading a precompiled header or module) opens every member",
        "scoped": facts.scoped,
        "opened_by": members
            .iter()
            .map(|member| (member.clone(), facts.opening(member)))
            .collect::<BTreeMap<_, _>>(),
    });
    let section = json!({
        "meaning": "the member-facts pre-pass (rule 12n, card OP-APP-RK-CALLBACKS-VIA-POLL-CB, user decisions R1 and F1): every unit of the production compile database was preprocessed; a unit naming a token of an invoked member's closure graph was read whole for its facts, and a unit that names one but could not be read opens every member; a unit naming none holds no store the closure reads",
        "units": entries.len(),
        "read": read_count,
        "rounds": rounds,
        "tokens": tokens,
        "declared_stores": declared.iter().map(|store| format!("{store:?}")).collect::<Vec<_>>(),
        "unread": facts.unread,
        "unread_reasons": facts.unread.values().fold(BTreeMap::<String, usize>::new(), |mut counts, why| {
            *counts.entry(why.chars().take(80).collect()).or_default() += 1;
            counts
        }),
        "outside_program": outside,
        "non_c_units": non_c,
        // Card MEMBER-PREPASS-OTHER-ROUTES: the scope file's exclusions, each
        // re-verified against this run's sources and the final tokens.
        "scope": {
            "meaning": "every exclusion of the profile's member-facts-scope.json, re-verified against this run's own sources (rule 12n): a tokens-absent exclusion holds when the unit's raw text, every file Clang resolves for it under its own command and the generator sources the entry names name no final token and every unresolved include is one the entry names as generated; a not-linked exclusion holds when the named link lines link the archive and not the wrapper. A dropped exclusion's unit is preprocessed and read like any other unit, and opens every member when it cannot be read",
            "evidence_revision": scope.evidence_revision,
            "entries": scope.outside.len(),
            "held": outside.len(),
            "dropped": dropped,
        },
    });
    let mut section = section;
    if !lifetime.is_empty() {
        section["lifetime_protocols"] = serde_json::to_value(
            qcore_c_gateway::loop_lifetime_summary::run_evidence(&facts, contracts),
        )
        .expect("S3 lifetime evidence contains only JSON-compatible fields");
    }
    Some(Prepass { facts, section })
}

/// Card MEMBER-PREPASS-OTHER-ROUTES: SHA-256 of the run's member facts (every
/// read unit's facts, the declarations' unit and the unread units), the
/// identity a checkpoint records for them.
///
/// # Errors
/// A serialisation failure.
pub fn facts_sha256(facts: &RunMemberFacts) -> Result<String, String> {
    use std::io::Write;
    struct Sha256Writer {
        state: [u32; 8],
        block: [u8; 64],
        buffered: usize,
        total_len: u64,
    }
    impl Sha256Writer {
        const K: [u32; 64] = [
            0x428a_2f98,
            0x7137_4491,
            0xb5c0_fbcf,
            0xe9b5_dba5,
            0x3956_c25b,
            0x59f1_11f1,
            0x923f_82a4,
            0xab1c_5ed5,
            0xd807_aa98,
            0x1283_5b01,
            0x2431_85be,
            0x550c_7dc3,
            0x72be_5d74,
            0x80de_b1fe,
            0x9bdc_06a7,
            0xc19b_f174,
            0xe49b_69c1,
            0xefbe_4786,
            0x0fc1_9dc6,
            0x240c_a1cc,
            0x2de9_2c6f,
            0x4a74_84aa,
            0x5cb0_a9dc,
            0x76f9_88da,
            0x983e_5152,
            0xa831_c66d,
            0xb003_27c8,
            0xbf59_7fc7,
            0xc6e0_0bf3,
            0xd5a7_9147,
            0x06ca_6351,
            0x1429_2967,
            0x27b7_0a85,
            0x2e1b_2138,
            0x4d2c_6dfc,
            0x5338_0d13,
            0x650a_7354,
            0x766a_0abb,
            0x81c2_c92e,
            0x9272_2c85,
            0xa2bf_e8a1,
            0xa81a_664b,
            0xc24b_8b70,
            0xc76c_51a3,
            0xd192_e819,
            0xd699_0624,
            0xf40e_3585,
            0x106a_a070,
            0x19a4_c116,
            0x1e37_6c08,
            0x2748_774c,
            0x34b0_bcb5,
            0x391c_0cb3,
            0x4ed8_aa4a,
            0x5b9c_ca4f,
            0x682e_6ff3,
            0x748f_82ee,
            0x78a5_636f,
            0x84c8_7814,
            0x8cc7_0208,
            0x90be_fffa,
            0xa450_6ceb,
            0xbef9_a3f7,
            0xc671_78f2,
        ];
        fn new() -> Self {
            Self {
                state: [
                    0x6a09_e667,
                    0xbb67_ae85,
                    0x3c6e_f372,
                    0xa54f_f53a,
                    0x510e_527f,
                    0x9b05_688c,
                    0x1f83_d9ab,
                    0x5be0_cd19,
                ],
                block: [0; 64],
                buffered: 0,
                total_len: 0,
            }
        }
        fn compress(&mut self, block: &[u8; 64]) {
            let mut w = [0_u32; 64];
            for (slot, chunk) in w.iter_mut().zip(block.as_chunks::<4>().0) {
                *slot = u32::from_be_bytes(*chunk);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
            for (&k, &wi) in Self::K.iter().zip(&w) {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let temp1 = h
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(k)
                    .wrapping_add(wi);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let temp2 = s0.wrapping_add(maj);
                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(temp1);
                d = c;
                c = b;
                b = a;
                a = temp1.wrapping_add(temp2);
            }
            for (slot, delta) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
                *slot = slot.wrapping_add(delta);
            }
        }
        fn update(&mut self, mut bytes: &[u8]) {
            self.total_len = self.total_len.wrapping_add(bytes.len() as u64);
            if self.buffered > 0 {
                let take = (64 - self.buffered).min(bytes.len());
                self.block[self.buffered..self.buffered + take].copy_from_slice(&bytes[..take]);
                self.buffered += take;
                bytes = &bytes[take..];
                if self.buffered == 64 {
                    let block = self.block;
                    self.compress(&block);
                    self.buffered = 0;
                }
            }
            let (chunks, rem) = bytes.as_chunks::<64>();
            for block in chunks {
                self.compress(block);
            }
            if !rem.is_empty() {
                self.block[..rem.len()].copy_from_slice(rem);
                self.buffered = rem.len();
            }
        }
        fn finish_hex(mut self) -> String {
            let bit_length = self.total_len.wrapping_mul(8);
            self.update(&[0x80]);
            let pad = if self.buffered <= 56 {
                56 - self.buffered
            } else {
                120 - self.buffered
            };
            let zeros = [0_u8; 64];
            let mut left = pad;
            while left > 0 {
                let take = left.min(64);
                self.update(&zeros[..take]);
                left -= take;
            }
            self.update(&bit_length.to_be_bytes());
            let mut out = String::with_capacity(64);
            for word in self.state {
                use std::fmt::Write as _;
                let _ = write!(out, "{word:08x}");
            }
            out
        }
    }
    impl Write for Sha256Writer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.update(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // Stream the exact canonical `serde_json::Value` layout of `json!({...})`
    // (alphabetical top-level keys; each `MemberFacts` converted to `Value`
    // one unit at a time) so the digest matches byte-for-byte without holding
    // a full multi-unit JSON DOM or serialized byte vector in memory.
    let mut hasher = Sha256Writer::new();
    let write_raw = |hasher: &mut Sha256Writer, text: &[u8]| {
        hasher.update(text);
    };
    let write_value = |hasher: &mut Sha256Writer, value: &Value| -> Result<(), String> {
        serde_json::to_writer(hasher, value).map_err(|error| error.to_string())
    };
    write_raw(&mut hasher, b"{");
    if !facts.scoped.is_empty() {
        write_raw(&mut hasher, b"\"checked\":");
        let checked = serde_json::to_value(&facts.checked).map_err(|error| error.to_string())?;
        write_value(&mut hasher, &checked)?;
        write_raw(&mut hasher, b",\"scoped\":");
        let scoped = serde_json::to_value(&facts.scoped).map_err(|error| error.to_string())?;
        write_value(&mut hasher, &scoped)?;
        write_raw(&mut hasher, b",");
    }
    write_raw(&mut hasher, b"\"units\":[");
    for (index, unit) in facts.units.iter().enumerate() {
        if index > 0 {
            write_raw(&mut hasher, b",");
        }
        let unit_value = serde_json::to_value(unit).map_err(|error| error.to_string())?;
        write_value(&mut hasher, &unit_value)?;
    }
    write_raw(&mut hasher, b"],\"unread\":");
    let unread = serde_json::to_value(&facts.unread).map_err(|error| error.to_string())?;
    write_value(&mut hasher, &unread)?;
    write_raw(&mut hasher, b"}");
    Ok(hasher.finish_hex())
}

/// Card MEMBER-PREPASS-OTHER-ROUTES: what every route does with a pre-pass
/// once it is read, before any unit is analysed: the evidence section to
/// `QCORE_MEMBER_PREPASS_SECTION` when that names a file, the console line,
/// and the hand-off constants' resolution (rule 13l).
///
/// Returns the console line, already printed.
///
/// # Errors
/// A file write, or a hand-off rejection.
pub fn announce(prepass: &Prepass, contracts: &ResourceContracts) -> Result<String, String> {
    if let Some(path) = std::env::var_os("QCORE_MEMBER_PREPASS_SECTION") {
        fs::write(
            &path,
            serde_json::to_vec_pretty(&prepass.section).map_err(|error| error.to_string())?,
        )
        .map_err(|error| format!("{}: {error}", Path::new(&path).display()))?;
    }
    let line = format!(
        "member facts pre-pass: {} unit(s), {} read, {} unread",
        prepass.section["units"],
        prepass.section["read"],
        prepass.facts.unread.len()
    );
    println!("{line}");
    check_handoff_constants(contracts, &prepass.facts)?;
    Ok(line)
}

/// Card **SUPPLIED-OWNED-RETURN-CODE-HANDOFF** (rule 13l): every hand-off's
/// `@` name resolves, through the units the pre-pass read with Clang, to an
/// enumerator of its candidate's own result type in every read unit that
/// declares the candidate. A typo or a constant of another type rejects the
/// run's contracts: the loader's module rejection, made where Clang has read
/// the units (the loader itself runs no Clang). A candidate no read unit
/// declares is decided nowhere through the run's facts and refuses at each
/// use.
///
/// # Errors
/// The rejection, naming the declaration.
pub fn check_handoff_constants(
    contracts: &ResourceContracts,
    facts: &RunMemberFacts,
) -> Result<(), String> {
    let units = facts.units.iter().collect::<Vec<_>>();
    for (name, declared) in contracts.retaining() {
        let Some(handoff) = &declared.handoff else {
            continue;
        };
        if !units
            .iter()
            .any(|unit| unit.result_types.contains_key(name))
        {
            continue;
        }
        qcore_c_gateway::handoff_branch::resolve(&units, name, &handoff.guard.constant).map_err(
            |why| {
                format!(
                    "the hand-off of `{name}` is rejected (rule 13l: `@` names resolve through \
                     Clang): {why}"
                )
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Card CONF-16: single-source binding of
    /// `QCore.MemberPrepassSourceLocation.route` to [`fallback_route`].
    #[test]
    fn member_prepass_source_location_decision_vectors_hold() {
        let vf = crate::linker_parity::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/member_prepass_source_location.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "route",
            |row| {
                match fallback_route(row.bool("gatewayRead"), row.bool("namesSourceLocation")) {
                    FallbackRoute::Gateway => "gateway",
                    FallbackRoute::OwnText => "ownText",
                    FallbackRoute::Refused => "refused",
                }
                .to_owned()
            },
            |row| row.expected_str().to_owned(),
        );
        harness.finish();
    }

    #[test]
    fn the_source_location_scan_names_every_spelling() {
        for text in [
            "int a = __builtin_LINE();",
            "int b = __builtin_COLUMN();",
            "const char *c = __builtin_FILE();",
            "const char *d = __builtin_FILE_NAME();",
            // Literals and longer identifiers are refused too (a superset of
            // the gateway's identifier scan).
            "const char *e = \"__builtin_LINE\";",
            "int __builtin_LINEX;",
        ] {
            assert!(names_source_location_builtin(text), "{text}");
        }
        for text in [
            "int f(void) { return __LINE__; }",
            "int __builtin_expect;",
            "",
        ] {
            assert!(!names_source_location_builtin(text), "{text}");
        }
    }

    /// A unit directory with `src/unit.c` and a compile entry for it under
    /// the configured Clang and `standard`.
    fn fallback_unit(name: &str, source: &str, standard: &str) -> (PathBuf, CompileEntry) {
        let root = std::env::temp_dir().join(format!(
            "qcore-conf16-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/unit.c"), source).unwrap();
        let command = qcore_c_gateway::clang_command().unwrap();
        let compiler = command.get_program().to_str().unwrap().replace('\\', "/");
        let entry = CompileEntry {
            directory: root.clone(),
            command: format!("\"{compiler}\" -std={standard} -c src/unit.c"),
            file: root.join("src/unit.c"),
        };
        (root, entry)
    }

    const LINE_UNIT: &str = "enum conf16_at { CONF16_AT = __builtin_LINE() };\n\
        enum conf16_at conf16_where(void) { return CONF16_AT; }\n";
    const PLAIN_UNIT: &str = "enum conf16_at { CONF16_AT = 7 };\n\
        enum conf16_at conf16_where(void) { return CONF16_AT; }\n";

    /// Card CONF-16, negative controls: a unit the gateway refuses for its
    /// `__builtin_COLUMN` (rule 11ab), and one whose command the gateway does
    /// not read (`-std=c89`), whose own `-E -P` text names the builtin, yield
    /// no member facts and no record graph: the unit is unread.
    #[test]
    fn a_fallback_text_naming_a_source_location_builtin_is_not_read() {
        let column = LINE_UNIT.replace("__builtin_LINE", "__builtin_COLUMN");
        for (name, unit, standard) in [
            ("line", LINE_UNIT, "c89"),
            ("column", column.as_str(), "c89"),
            ("column", column.as_str(), "c11"),
        ] {
            let (root, entry) = fallback_unit(&format!("{name}-{standard}"), unit, standard);
            let why = read_facts(&entry).expect_err("a fallback text with the builtin is read");
            assert!(why.contains("card CONF-16"), "{why}");
            let graph = read_unit_text(&entry, qcore_c_gateway::outer_record_graph::read_unit);
            assert!(graph.is_err(), "the record graph read a refused text");
            let _ = fs::remove_dir_all(root);
        }
    }

    /// Card `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: the gateway admits
    /// `__builtin_LINE` on its own route through a line-marked copy, so the
    /// unit is read there; its enumerator gets no value from this reader.
    #[test]
    fn a_unit_the_gateway_marks_for_builtin_line_is_read_without_its_value() {
        let (root, entry) = fallback_unit("line-c11", LINE_UNIT, "c11");
        let facts = read_facts(&entry).expect("the gateway admits the marked copy");
        assert!(
            !facts.typed_constants.contains_key("CONF16_AT"),
            "{:?}",
            facts.typed_constants
        );
        let _ = fs::remove_dir_all(root);
    }

    /// Card CONF-16, positive controls: the same unit with a literal
    /// enumerator is read on the gateway route (`-std=c11`) and on the
    /// fallback route (`-std=c89`, which the gateway does not read), with the
    /// enumerator's value.
    #[test]
    fn a_fallback_text_naming_no_source_location_builtin_is_read() {
        for standard in ["c11", "c89"] {
            let (root, entry) = fallback_unit(&format!("plain-{standard}"), PLAIN_UNIT, standard);
            let facts = read_facts(&entry).unwrap_or_else(|why| panic!("{standard}: {why}"));
            assert_eq!(
                facts
                    .typed_constants
                    .get("CONF16_AT")
                    .and_then(|by| by.get("enum conf16_at")),
                Some(&7),
                "{standard}: {:?}",
                facts.typed_constants
            );
            assert!(
                read_unit_text(&entry, qcore_c_gateway::outer_record_graph::read_unit).is_ok(),
                "{standard}"
            );
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn a_dependency_rule_lists_its_files_without_the_target() {
        let rule = "out.o: /a/b.c /a/c.h \\\n  d.h with\\ space.h \\\n  /usr/include/stdio.h\n";
        assert_eq!(
            dependency_files(rule),
            [
                "/a/b.c",
                "/a/c.h",
                "d.h",
                "with space.h",
                "/usr/include/stdio.h"
            ]
        );
        assert_eq!(dependency_files("-: x.h\n"), ["x.h"]);
    }

    #[test]
    fn a_generator_sources_directives_are_kept_with_their_continuations() {
        let text =
            "%{\n#include <stdio.h>\n  #define X(a) \\\n   (a)\nint y;\n%}\n%%\nrule: 'x';\n";
        assert_eq!(
            directive_lines(text),
            "#include <stdio.h>\n  #define X(a) \\\n   (a)\n"
        );
    }

    #[test]
    fn a_scope_file_must_name_its_evidence_revision_and_each_evidence() {
        let directory = std::env::temp_dir().join(format!(
            "qcore-member-scope-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let write = |value: Value| {
            fs::write(directory.join(SCOPE_FILE), value.to_string()).unwrap();
            load_scope(&directory)
        };
        let entry = json!({"fragment": "/x.c", "why": "w", "evidence": {"kind": "tokens-absent"}});
        // Schema 1 and a file with no evidence revision are refused.
        assert!(write(json!({"schema_version": 1, "outside_program": [entry]})).is_err());
        assert!(write(json!({"schema_version": 2, "outside_program": [entry]})).is_err());
        // An entry with no or an unknown evidence kind is refused.
        for evidence in [json!(null), json!({"kind": "trusted"})] {
            let bad = json!({"fragment": "/x.c", "why": "w", "evidence": evidence});
            assert!(
                write(
                    json!({"schema_version": 2, "evidence_revision": "r", "outside_program": [bad]})
                )
                .is_err()
            );
        }
        // A not-linked evidence names its link lines.
        let unlinked = json!({"fragment": "/x.cpp", "why": "w", "evidence": {
            "kind": "not-linked", "links": [], "linked": "a.a", "unlinked": "b"}});
        assert!(
            write(
                json!({"schema_version": 2, "evidence_revision": "r", "outside_program": [unlinked]})
            )
            .is_err()
        );
        let scope = write(json!({"schema_version": 2, "evidence_revision": "r", "outside_program": [
            entry,
            {"fragment": "/y.cpp", "why": "v", "evidence": {
                "kind": "not-linked", "links": ["bin/link.txt"], "linked": "a.a", "unlinked": "b"}},
        ]}))
        .unwrap();
        assert_eq!(scope.evidence_revision.as_deref(), Some("r"));
        assert_eq!(
            scope.outside[0].evidence,
            Evidence::TokensAbsent {
                sources: Vec::new(),
                generated: BTreeSet::new()
            }
        );
        assert!(matches!(
            &scope.outside[1].evidence,
            Evidence::NotLinked { links, .. } if links == &["bin/link.txt"]
        ));
        // No file: nothing excluded.
        fs::remove_file(directory.join(SCOPE_FILE)).unwrap();
        assert_eq!(load_scope(&directory).unwrap(), Scope::default());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_not_linked_exclusion_holds_only_while_its_link_lines_say_so() {
        let root = std::env::temp_dir().join(format!(
            "qcore-member-link-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let unit = root.join("lib/cpp");
        fs::create_dir_all(&unit).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        let entry = CompileEntry {
            directory: unit.clone(),
            command: "c++ -c w.cpp".into(),
            file: unit.join("w.cpp"),
        };
        let outside = Outside {
            fragment: "/cpp/".into(),
            why: "w".into(),
            evidence: Evidence::NotLinked {
                links: vec!["bin/link.txt".into()],
                linked: "libk.a".into(),
                unlinked: "k++".into(),
            },
        };
        // No CMakeCache.txt above the unit: cannot hold.
        assert!(exclusion_files(&entry, &outside, None).is_err());
        fs::write(root.join("CMakeCache.txt"), "").unwrap();
        fs::write(root.join("bin/link.txt"), "cc main.o libk.a -o bin\n").unwrap();
        assert_eq!(exclusion_files(&entry, &outside, None), Ok(Vec::new()));
        fs::write(
            root.join("bin/link.txt"),
            "cc main.o libk.a libk++.a -o bin\n",
        )
        .unwrap();
        assert!(exclusion_files(&entry, &outside, None).is_err());
        fs::write(root.join("bin/link.txt"), "cc main.o -o bin\n").unwrap();
        assert!(exclusion_files(&entry, &outside, None).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn identifiers_are_every_word_hashed_once() {
        let ids = identifiers("int f(int x) { return g(x) + 12u + x; } struct s_t y;");
        for word in ["int", "f", "x", "return", "g", "struct", "s_t", "y"] {
            assert!(ids.binary_search(&hash(word)).is_ok(), "{word}");
        }
        assert!(ids.binary_search(&hash("12u")).is_err());
        assert!(ids.binary_search(&hash("u")).is_err());
        let mut sorted = ids.clone();
        sorted.dedup();
        assert_eq!(sorted, ids);
    }

    #[test]
    fn identifiers_splice_phase_two_line_continuations() {
        let ids = identifiers("struct hand\\\nle_s *h; h->conf.err\\\r\n_cb = rogue;");
        for word in ["handle_s", "err_cb", "rogue"] {
            assert!(ids.binary_search(&hash(word)).is_ok(), "{word}");
        }
    }

    #[test]
    fn tokens_absent_without_missing_headers_scans_preprocessed_pasted_tokens() {
        let Ok(command) = qcore_c_gateway::clang_command() else {
            assert!(std::env::var_os("QCORE_CLANG").is_none());
            return;
        };
        let compiler = command.get_program().to_str().unwrap().replace('\\', "/");
        let root = std::env::temp_dir().join(format!(
            "qcore-member-recheck-paste-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        let pasted_source = "\
#define PASTE(a, b) a##b
struct PASTE(handle, _s) { int PASTE(err, _cb); };
";
        fs::write(root.join("src/pasted.c"), pasted_source).unwrap();
        let entry = CompileEntry {
            directory: root.clone(),
            command: format!("\"{compiler}\" -std=c11 -c src/pasted.c"),
            file: root.join("src/pasted.c"),
        };
        let outside = Outside {
            fragment: "/src/pasted.c".into(),
            why: "test".into(),
            evidence: Evidence::TokensAbsent {
                sources: Vec::new(),
                generated: BTreeSet::new(),
            },
        };
        let ev = exclusion_evidence(&entry, &outside, None)
            .expect("unit with no unresolved includes produces preprocessed_ids");
        let raw_ids = identifiers(pasted_source);
        assert!(raw_ids.binary_search(&hash("handle_s")).is_err());
        assert!(raw_ids.binary_search(&hash("err_cb")).is_err());
        let pre_ids = ev
            .preprocessed_ids
            .expect("preprocessed_ids present when no unresolved includes");
        assert!(pre_ids.binary_search(&hash("handle_s")).is_ok());
        assert!(pre_ids.binary_search(&hash("err_cb")).is_ok());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn streaming_facts_sha256_matches_materialized_json_exactly() {
        let mut unit = MemberFacts::default();
        unit.internal.insert("helper".into());
        unit.result_types.insert("fn_a".into(), "int".into());
        let plain = RunMemberFacts::new(
            vec![unit.clone(), MemberFacts::default()],
            BTreeMap::from([("x.cpp".into(), "not C".into())]),
        );
        let plain_ref = qcore_contract::profile_loader::sha256_hex(
            &serde_json::to_vec(&json!({"units": plain.units, "unread": plain.unread})).unwrap(),
        );
        assert_eq!(facts_sha256(&plain).unwrap(), plain_ref);

        let scoped = plain.with_scoped(
            BTreeSet::from(["tok_a".into(), "tok_b".into()]),
            BTreeMap::from([("x.cpp".into(), BTreeSet::from(["tok_a".into()]))]),
        );
        let scoped_ref = qcore_contract::profile_loader::sha256_hex(
            &serde_json::to_vec(&json!({
                "units": scoped.units,
                "unread": scoped.unread,
                "scoped": scoped.scoped,
                "checked": scoped.checked,
            }))
            .unwrap(),
        );
        assert_eq!(facts_sha256(&scoped).unwrap(), scoped_ref);
    }
}
