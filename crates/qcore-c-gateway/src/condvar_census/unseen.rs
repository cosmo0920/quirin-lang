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

//! What the path reader cannot see change the threads or a local (card
//! **CONDVAR-THREAD-GAPS**, gateway rule 10q as amended).
//!
//! The path reader follows calls by name into read bodies. Everything else a
//! path may run is an **unseen start** here, and leaves the path unresolved:
//!
//! - a call through a pointer: `x->f(…)`, `(*f)(…)`, `f[i](…)`, `(f)(…)`, or a
//!   call by a name the body also uses as a value, since a parameter or a local
//!   may hide the function;
//! - a call of a function with no read body, unless the census's tables give
//!   that function a role (a lock, a join, an allocator, …), or it is provably
//!   thread-free (card **CONDVAR-THREAD-FREE-DECLARATIONS**: either every read
//!   header `static inline` definition of its name is derived thread-free, or
//!   it is in the reviewed non-spawning, non-callback libc/utility set);
//! - a macro a read file defines, unless its replacement names nothing,
//!   writes nothing and takes no address, and it does not rename a function
//!   with a role;
//! - an `#include` or a statement expression inside a body;
//! - a function name with two read definitions of which one starts or joins a
//!   thread: the path reader follows one of them.
//!
//! [`Unseen::closure`] carries this to every caller by name, for the callees
//! the path reader does not enter and for the threads whose bodies run off the
//! path.
//!
//! [`tracked_locals`] says whose value a path may remember: a local or a
//! parameter declared once in the function, with no static, extern or volatile
//! storage, whose address is taken only for a call whose write the path reader
//! models. [`written`] lists the names an expression writes.
//!
//! [`shared_entries`] names every spawned entry that is not one function: the
//! path reader, its join identities and its exits key a thread by that name.
//!
//! Premises stated, not proved (trust boundary 28): the tokenizer's reading;
//! that a macro no read file defines (a header's) hides no call behind a bare
//! name and does not rename one of the names read here; that a function the
//! tables give a role does only that; and that a spawn wrapper starts the entry
//! its caller names and no other thread the caller must wait for.

use std::collections::{BTreeMap, BTreeSet};

use super::evaluated::is_guard;
use super::values::{self, Holds};
use super::{
    Definition, FileScan, KEYWORDS, SyncTables, arguments, calls_in, matching, root_name, texts,
};
use crate::legacy_c::{Token, is_identifier, tokenize_with_directives};
use crate::thread_entry_census::CensusFile;

/// Words that may stand in a cast or a macro's replacement and name nothing.
const TYPE_WORDS: &[&str] = &[
    "int", "char", "short", "long", "signed", "unsigned", "float", "double", "void", "const",
    "volatile", "_Bool",
];

const TAG_WORDS: &[&str] = &["struct", "union", "enum"];

/// Storage under which another call or thread may write the object.
const SHARED_STORAGE: &[&str] = &[
    "static",
    "extern",
    "volatile",
    "typedef",
    "_Atomic",
    "_Thread_local",
    "__thread",
];

/// Reviewed standard libc/POSIX utility functions that start, join and signal
/// no thread and invoke no caller callback (card
/// **CONDVAR-THREAD-FREE-DECLARATIONS**, gateway rule 10q).
///
/// Strictly excludes every thread/process creation function (`pthread_create`,
/// `thrd_create`, `fork`, `vfork`, `clone`, `posix_spawn`, `system`, `popen`),
/// every callback-taking function (`qsort`, `bsearch`, `atexit`, `on_exit`,
/// `signal`, `sigaction`, `pthread_once`, `pthread_atfork`, `twalk`, `nftw`,
/// …), and every synchronization primitive.
const THREAD_FREE_DECLARATIONS: &[&str] = &[
    // Memory and byte operations.
    "memset",
    "memcpy",
    "memmove",
    "memcmp",
    "memchr",
    "bzero",
    // String operations.
    "strlen",
    "strnlen",
    "strcmp",
    "strncmp",
    "strcasecmp",
    "strncasecmp",
    "strcpy",
    "strncpy",
    "strcat",
    "strncat",
    "strchr",
    "strrchr",
    "strstr",
    "strspn",
    "strcspn",
    "strdup",
    "strndup",
    "strerror",
    "strerror_r",
    // Stdio (non-callback, non-spawning).
    "snprintf",
    "vsnprintf",
    "sprintf",
    "printf",
    "fprintf",
    "vfprintf",
    "puts",
    "fputs",
    "fputc",
    "putchar",
    "fgets",
    "fgetc",
    "fread",
    "fwrite",
    "freopen",
    "fopen",
    "fdopen",
    "fclose",
    "fflush",
    "fseek",
    "ftell",
    "rewind",
    "feof",
    "ferror",
    "clearerr",
    "fileno",
    "perror",
    "remove",
    "rename",
    "sscanf",
    // POSIX file descriptor and socket I/O (non-callback, non-spawning).
    "open",
    "close",
    "read",
    "write",
    "pread",
    "pwrite",
    "lseek",
    "fstat",
    "stat",
    "lstat",
    "access",
    "dup",
    "dup2",
    "pipe",
    "fcntl",
    "setsockopt",
    "getsockopt",
    "getsockname",
    "getpeername",
    "socket",
    "bind",
    "listen",
    "accept",
    "connect",
    "shutdown",
    "send",
    "recv",
    "sendto",
    "recvfrom",
    "select",
    "poll",
    // Numeric conversion, time, and network byte order.
    "atoi",
    "atol",
    "atoll",
    "strtol",
    "strtoul",
    "strtoll",
    "strtoull",
    "strtod",
    "time",
    "clock_gettime",
    "gettimeofday",
    "nanosleep",
    "usleep",
    "sleep",
    "getpid",
    "getenv",
    "htons",
    "htonl",
    "ntohs",
    "ntohl",
    "inet_pton",
    "inet_ntop",
];

fn is_thread_free_declaration(name: &str) -> bool {
    THREAD_FREE_DECLARATIONS.contains(&name)
}

/// What the readers know of a macro a read file defines, over all its
/// definitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MacroReading {
    /// The replacement only computes.
    pub(super) inert: bool,
    /// The replacement has a short-circuit or conditional operator (card
    /// CONDVAR-REMAINING-GAPS).
    pub(super) guards: bool,
}

/// Every macro a read file defines, the lines of each file's `#include`s and
/// every name in a replacement.
type Directives = (
    BTreeMap<String, MacroReading>,
    Vec<BTreeSet<usize>>,
    BTreeSet<String>,
);

fn directives(files: &[CensusFile]) -> Directives {
    let mut macros: BTreeMap<String, MacroReading> = BTreeMap::new();
    let mut replacements = BTreeSet::new();
    let mut includes = Vec::new();
    for file in files {
        let text = file.text.as_str();
        let (_, _, others) = tokenize_with_directives(text);
        let mut lines = BTreeSet::new();
        let (mut line, mut counted) = (1, 0);
        for (_, start) in others {
            line += text[counted..start].matches('\n').count();
            counted = start;
            let mut logical = String::new();
            for part in text[start + 1..].split('\n') {
                let part = part.strip_suffix('\r').unwrap_or(part);
                match part.strip_suffix('\\') {
                    Some(spliced) => logical.push_str(spliced),
                    None => {
                        logical.push_str(part);
                        break;
                    }
                }
            }
            let (words, _, _) = tokenize_with_directives(&logical);
            match words.first().map(|word| word.text.as_str()) {
                Some("include" | "include_next" | "import") => {
                    lines.insert(line);
                }
                Some("define") => {
                    if let Some(name) = words.get(1) {
                        let inert = is_inert(&logical, &name.text, &words[2..]);
                        replacements.extend(
                            words[2..]
                                .iter()
                                .filter(|word| is_identifier(&word.text))
                                .map(|word| word.text.clone()),
                        );
                        let guards = words[2..].windows(2).any(|pair| {
                            pair[0].text == pair[1].text && matches!(&*pair[0].text, "&" | "|")
                        }) || words[2..].iter().any(|word| is_guard(&word.text));
                        macros
                            .entry(name.text.clone())
                            .and_modify(|all| {
                                all.inert &= inert;
                                all.guards |= guards;
                            })
                            .or_insert(MacroReading { inert, guards });
                    }
                }
                _ => {}
            }
        }
        includes.push(lines);
    }
    (macros, includes, replacements)
}

/// Whether a macro's replacement names nothing but its own parameters and type
/// words, calls nothing, writes nothing and takes no address.
fn is_inert(logical: &str, name: &str, rest: &[Token]) -> bool {
    let function_like = logical
        .split_once(name)
        .is_some_and(|(_, after)| after.starts_with('('));
    let (parameters, body) = if function_like {
        let Some(close) = matching(rest, 0, "(", ")") else {
            return false;
        };
        (&rest[1..close], &rest[close + 1..])
    } else {
        (&rest[..0], rest)
    };
    let at = |index: usize| body.get(index).map_or("", |token| token.text.as_str());
    (0..body.len()).all(|index| {
        let before = index.checked_sub(1).map_or("", at);
        match at(index) {
            "#" => false,
            "&" => before == "&" || at(index + 1) == "&",
            "+" | "-" => at(index + 1) != at(index),
            "=" => {
                at(index + 1) == "="
                    || matches!(before, "=" | "!")
                    || (matches!(before, "<" | ">") && (index < 2 || at(index - 2) != before))
            }
            "(" => !matches!(before, ")" | "]") && !is_identifier(before),
            text if is_identifier(text) => {
                TYPE_WORDS.contains(&text)
                    || text == "__qcore_literal__"
                    || (parameters.iter().any(|token| token.text == text)
                        && !matches!(before, "." | ">"))
            }
            _ => true,
        }
    })
}

/// The program's unseen starts.
pub(super) struct Unseen<'a> {
    scans: &'a [FileScan],
    definitions: &'a [Definition],
    tables: &'a SyncTables,
    pub(super) macros: BTreeMap<String, MacroReading>,
    /// Every name in a macro's replacement.
    pub(super) replacements: BTreeSet<String>,
    /// Census name -> every definition of it.
    by_census: BTreeMap<&'a str, Vec<usize>>,
    /// Plain name -> every `static inline` definition of it in a read header.
    header_inlines: BTreeMap<&'a str, Vec<usize>>,
    /// Plain names whose read header `static inline` definitions are all
    /// derived thread-free (card CONDVAR-THREAD-FREE-DECLARATIONS).
    thread_free_inlines: BTreeSet<&'a str>,
    /// Per definition: the names its parameters and body use as a value.
    values: Vec<BTreeSet<&'a str>>,
    /// Per definition: the line of an `#include` in its body.
    included: Vec<Option<usize>>,
    /// Functions that start or join a thread by direct calls.
    threading: BTreeSet<usize>,
    /// The first unseen start in each definition's own body.
    pub(super) own: BTreeMap<usize, String>,
    /// The first unseen start in each definition or in one it calls by name.
    pub(super) closure: BTreeMap<usize, String>,
}

impl<'a> Unseen<'a> {
    pub(super) fn new(
        files: &[CensusFile],
        scans: &'a [FileScan],
        definitions: &'a [Definition],
        tables: &'a SyncTables,
        threading: &BTreeSet<usize>,
    ) -> Self {
        let (macros, includes, replacements) = directives(files);
        let mut by_census: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        let mut header_inlines: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (id, definition) in definitions.iter().enumerate() {
            by_census
                .entry(definition.census.as_str())
                .or_default()
                .push(id);
            if definition.static_inline && scans[definition.file].path.ends_with(".h") {
                let plain = definition
                    .census
                    .rsplit_once("::")
                    .map_or(definition.census.as_str(), |(_, name)| name);
                header_inlines.entry(plain).or_default().push(id);
            }
        }
        let values = definitions
            .iter()
            .map(|definition| names_used_as_values(&scans[definition.file].tokens, definition))
            .collect();
        let included = definitions
            .iter()
            .map(|definition| {
                let tokens = &scans[definition.file].tokens;
                let (open, close) = definition.body;
                includes[definition.file]
                    .range(tokens[open].line..=tokens[close].line)
                    .next()
                    .copied()
            })
            .collect();
        let mut unseen = Self {
            scans,
            definitions,
            tables,
            macros,
            replacements,
            by_census,
            header_inlines,
            thread_free_inlines: BTreeSet::new(),
            values,
            included,
            threading: threading.clone(),
            own: BTreeMap::new(),
            closure: BTreeMap::new(),
        };
        unseen.thread_free_inlines = unseen.derive_thread_free_inlines();
        unseen.own = (0..definitions.len())
            .filter_map(|id| {
                let (open, close) = definitions[id].body;
                let why = unseen
                    .included_code(id)
                    .or_else(|| unseen.start_in(id, (open + 1, close)))?;
                Some((id, why))
            })
            .collect();
        unseen.closure = unseen.close();
        unseen
    }

    /// Every caller by name of a function with an unseen start has it too.
    fn close(&self) -> BTreeMap<usize, String> {
        let mut callers: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for (id, definition) in self.definitions.iter().enumerate() {
            let tokens = &self.scans[definition.file].tokens;
            for (name, _, _) in calls_in(tokens, definition.body.0, definition.body.1) {
                let text = tokens[name].text.as_str();
                if !self.is_spawn(text) {
                    for callee in self.candidates(definition.file, text) {
                        callers.entry(*callee).or_default().insert(id);
                    }
                }
            }
        }
        let mut closure = self.own.clone();
        let mut work: Vec<usize> = closure.keys().copied().collect();
        while let Some(callee) = work.pop() {
            let why = closure[&callee].clone();
            for caller in callers.get(&callee).into_iter().flatten() {
                if !closure.contains_key(caller) {
                    closure.insert(*caller, why.clone());
                    work.push(*caller);
                }
            }
        }
        closure
    }

    fn is_spawn(&self, name: &str) -> bool {
        self.tables
            .spawns
            .iter()
            .any(|(spawn, _, _)| *spawn == name)
    }

    /// Derive which read header `static inline` function names are provably
    /// thread-free (card CONDVAR-THREAD-FREE-DECLARATIONS): every definition
    /// of the name in a header makes no thread-start/join/signal/sync calls,
    /// no indirect calls, no `#include` or statement expression, no non-inert
    /// macro, and no calls to non-thread-free unread or read functions.
    fn derive_thread_free_inlines(&self) -> BTreeSet<&'a str> {
        if self.header_inlines.is_empty() {
            return BTreeSet::new();
        }
        let deps_of: Vec<Option<Vec<usize>>> = (0..self.definitions.len())
            .map(|id| self.thread_free_deps(id))
            .collect();
        let mut known = BTreeSet::new();
        loop {
            let mut changed = false;
            for (id, deps) in deps_of.iter().enumerate() {
                if !known.contains(&id)
                    && let Some(deps) = deps
                    && deps.iter().all(|callee| known.contains(callee))
                {
                    known.insert(id);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        self.header_inlines
            .iter()
            .filter(|(_, ids)| !ids.is_empty() && ids.iter().all(|id| known.contains(id)))
            .map(|(name, _)| *name)
            .collect()
    }

    /// Direct callee definitions that must be thread-free for `id` to be
    /// thread-free, or `None` if `id`'s own body has a thread/sync/indirect/
    /// unread-call hazard.
    fn thread_free_deps(&self, id: usize) -> Option<Vec<usize>> {
        if self.included[id].is_some() || self.threading.contains(&id) {
            return None;
        }
        let file = self.definitions[id].file;
        let tokens = self.scans[file].tokens.as_slice();
        let (open, close) = self.definitions[id].body;
        let start = open + 1;
        let mut deps = Vec::new();
        for index in start..close {
            let text = tokens[index].text.as_str();
            let before = index.checked_sub(1).map_or("", |i| tokens[i].text.as_str());
            let after = tokens.get(index + 1).map_or("", |t| t.text.as_str());
            if text == "(" && after == "{" {
                return None;
            }
            if text == "(" && index > start {
                if before == "]" || (before == ")" && !is_cast(tokens, start, index)) {
                    return None;
                }
                continue;
            }
            if self.tables.refused_tokens.iter().any(|(t, _)| *t == text) {
                return None;
            }
            if !is_identifier(text) || KEYWORDS.contains(&text) {
                continue;
            }
            if let Some(reading) = self.macros.get(text) {
                if !reading.inert
                    || self.has_role(text)
                    || is_thread_free_declaration(text)
                    || self.header_inlines.contains_key(text)
                {
                    return None;
                }
                continue;
            }
            if after != "(" {
                continue;
            }
            if matches!(before, "." | "->") || self.values[id].contains(text) {
                return None;
            }
            if self.has_role(text) {
                if !self.tables.truth_macros.contains(&text) {
                    return None;
                }
                continue;
            }
            let candidates = self.candidates(file, text);
            if !candidates.is_empty() {
                deps.extend_from_slice(candidates);
            } else if let Some(inlines) = self.header_inlines.get(text) {
                deps.extend_from_slice(inlines);
            } else if is_thread_free_declaration(text) {
                // Reviewed non-spawning, non-callback libc/utility function.
            } else {
                return None;
            }
        }
        Some(deps)
    }

    /// Whether `name` is provably thread-free: either every read header
    /// `static inline` definition of `name` is derived thread-free, or (when
    /// no header `static inline` defines `name`) `name` is in the reviewed
    /// [`THREAD_FREE_DECLARATIONS`] table.
    pub(super) fn is_thread_free(&self, name: &str) -> bool {
        if self.header_inlines.contains_key(name) {
            self.thread_free_inlines.contains(name)
        } else {
            is_thread_free_declaration(name)
        }
    }

    /// Whether the census's tables or bound declarations give the function a
    /// role: what it does to threads is then read as that role.
    pub(super) fn has_role(&self, name: &str) -> bool {
        let tables = self.tables;
        let roles = &tables.roles;
        self.is_spawn(name)
            || [
                tables.lock,
                tables.unlock,
                tables.broadcast,
                tables.mutex_destroy,
            ]
            .contains(&name)
            || roles.is_join(name)
            || [
                &roles.wait,
                &roles.timed_wait,
                &roles.signal,
                &roles.cond_init,
                &roles.cond_destroy,
            ]
            .iter()
            .any(|role| role.as_str() == name)
            || tables.truth_macros.contains(&name)
            || tables.allocators.contains(&name)
            || tables.releases.contains(&name)
            || tables.exits.contains(&name)
            || tables.refused.iter().any(|(refused, _)| *refused == name)
    }

    /// Every definition a name may be in a file: its own static ones, else the
    /// external ones.
    pub(super) fn candidates(&self, file: usize, name: &str) -> &[usize] {
        let own = format!("{}::{name}", self.scans[file].path);
        self.by_census
            .get(own.as_str())
            .or_else(|| self.by_census.get(name))
            .map_or(&[], Vec::as_slice)
    }

    fn at(&self, definition: usize, index: usize) -> String {
        let scan = &self.scans[self.definitions[definition].file];
        format!("{}:{}", scan.path, scan.tokens[index].line)
    }

    /// Whether `definition` uses `name` as a value (so a call through `name`
    /// may be a call through a function pointer).
    pub(super) fn is_value(&self, definition: usize, name: &str) -> bool {
        self.values[definition].contains(name)
    }

    /// Why a body that includes a file is not wholly read.
    pub(super) fn included_code(&self, definition: usize) -> Option<String> {
        let line = self.included[definition]?;
        let path = &self.scans[self.definitions[definition].file].path;
        Some(format!(
            "the code included at {path}:{line} is not read and may start a thread"
        ))
    }

    /// The first unseen start among a body's tokens `[start, end)`, the bodies
    /// it calls by name apart.
    pub(super) fn start_in(
        &self,
        definition: usize,
        (start, end): (usize, usize),
    ) -> Option<String> {
        let file = self.definitions[definition].file;
        let tokens = self.scans[file].tokens.as_slice();
        let may = |index: usize, what: String| {
            Some(format!(
                "{what} at {} may start a thread",
                self.at(definition, index)
            ))
        };
        for index in start..end {
            let text = tokens[index].text.as_str();
            let before = index.checked_sub(1).map_or("", |i| tokens[i].text.as_str());
            let after = tokens.get(index + 1).map_or("", |t| t.text.as_str());
            if text == "(" && after == "{" {
                return may(index, "a statement expression".to_owned());
            }
            if text == "(" && index > start {
                if before == "]" || (before == ")" && !is_cast(tokens, start, index)) {
                    return may(index, "a call through a pointer".to_owned());
                }
                continue;
            }
            if !is_identifier(text) || KEYWORDS.contains(&text) {
                continue;
            }
            if let Some(reading) = self.macros.get(text) {
                // A macro that renames a function with a role or a thread-free
                // function is not that function.
                if !reading.inert || self.has_role(text) || self.is_thread_free(text) {
                    return may(index, format!("the macro `{text}`"));
                }
                continue;
            }
            if after != "(" {
                continue;
            }
            if matches!(before, "." | "->") {
                return may(index, format!("the call through the field `{text}`"));
            }
            if self.values[definition].contains(text) {
                return may(
                    index,
                    format!("the call through `{text}`, also a value here,"),
                );
            }
            match self.candidates(file, text) {
                [] if self.has_role(text) || self.is_thread_free(text) => {}
                [] => return may(index, format!("the call of `{text}`, which is not read,")),
                [_] => {}
                several => {
                    if several.iter().any(|id| self.threading.contains(id)) {
                        return may(
                            index,
                            format!("the call of `{text}`, one of {} functions,", several.len()),
                        );
                    }
                }
            }
        }
        None
    }
}

/// Whether the parenthesis that closes just before `open` is a cast's: a
/// pointer type, or type words alone. A lone name may be a function's.
pub(super) fn is_cast(tokens: &[Token], start: usize, open: usize) -> bool {
    let Some(first) = (start..open - 1).rev().find(|index| {
        tokens[*index].text == "(" && matching(tokens, *index, "(", ")") == Some(open - 1)
    }) else {
        return false;
    };
    // `if (…) (…)` and the like.
    if first > start
        && matches!(
            tokens[first - 1].text.as_str(),
            "if" | "while" | "for" | "switch" | "sizeof"
        )
    {
        return true;
    }
    let inner = texts(tokens, (first + 1, open - 1));
    if inner.is_empty() || inner.iter().any(|word| matches!(*word, "(" | ")")) {
        return false;
    }
    inner.last() == Some(&"*")
        || inner.iter().enumerate().all(|(index, word)| {
            TYPE_WORDS.contains(word)
                || TAG_WORDS.contains(word)
                || (index > 0 && TAG_WORDS.contains(&inner[index - 1]))
        })
}

/// The names a function's parameters and body use other than in a call by that
/// name, as a member or as a tag.
fn names_used_as_values<'a>(tokens: &'a [Token], definition: &Definition) -> BTreeSet<&'a str> {
    let (open, close) = definition.body;
    let mut start = open;
    while start > 0 && !matches!(tokens[start - 1].text.as_str(), ";" | "}") {
        start -= 1;
    }
    // The definition's own name is followed by its parameter list.
    (start..close)
        .filter(|index| {
            let before = index.checked_sub(1).map_or("", |i| tokens[i].text.as_str());
            is_identifier(&tokens[*index].text)
                && tokens[index + 1].text != "("
                && !matches!(before, "." | "->" | "goto")
                && !TAG_WORDS.contains(&before)
        })
        .map(|index| tokens[index].text.as_str())
        .collect()
}

/// The names `[start, end)` writes: assigned, stepped, or handed by address
/// to a call the path reader models as a write.
pub(super) fn written(tokens: &[Token], (start, end): (usize, usize)) -> BTreeSet<String> {
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let mut names = BTreeSet::new();
    for index in start..end {
        let text = at(index);
        if !is_identifier(text)
            || (index > start && matches!(at(index - 1), "." | "->"))
            || KEYWORDS.contains(&text)
        {
            continue;
        }
        let mut before = index;
        while before > start && at(before - 1) == "(" {
            before -= 1;
        }
        let mut after = index + 1;
        while after < end && at(after) == ")" {
            after += 1;
        }
        let stepped = before > start && matches!(at(before - 1), "++" | "--");
        let assigned = after < end
            && (matches!(
                at(after),
                "=" | "+=" | "-=" | "*=" | "/=" | "|=" | "&=" | "^=" | "<<=" | ">>=" | "++" | "--"
            ) || (at(after) == "%" && at(after + 1) == "="));
        let handed = before > start && at(before - 1) == "&";
        if stepped || assigned || handed {
            names.insert(text.to_owned());
        }
    }
    names
}

/// One declarator of a declaration in a body.
pub(super) struct Declarator {
    /// The token of its name.
    pub(super) name: usize,
    pub(super) pointer: bool,
    /// Declared with none of [`SHARED_STORAGE`].
    pub(super) plain: bool,
    /// The declaration's words before its first name.
    pub(super) words: (usize, usize),
}

/// The declarators of every declaration in a body that starts a statement or a
/// `for` header.
pub(super) fn declarators(tokens: &[Token], (open, close): (usize, usize)) -> Vec<Declarator> {
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let mut out = Vec::new();
    for index in open + 1..close {
        let starts = matches!(at(index - 1), "{" | "}" | ";" | ":")
            || (at(index - 1) == "(" && at(index - 2) == "for");
        if !starts || !is_identifier(at(index)) || KEYWORDS.contains(&at(index)) {
            continue;
        }
        // `WORDS [*…] NAME …`: the last word before a declarator's end.
        let mut cursor = index;
        while is_identifier(at(cursor)) || at(cursor) == "*" {
            cursor += 1;
        }
        let first = cursor - 1;
        if first == index || !matches!(at(cursor), "=" | "," | ";" | "[") {
            continue;
        }
        let words = (index, first);
        let plain = !texts(tokens, words)
            .iter()
            .any(|word| SHARED_STORAGE.contains(word));
        let mut pointer = texts(tokens, words).contains(&"*");
        let mut name = first;
        loop {
            out.push(Declarator {
                name,
                pointer,
                plain,
                words,
            });
            let mut depth = 0usize;
            let mut next = name + 1;
            while next < close && !(depth == 0 && matches!(at(next), "," | ";")) {
                match at(next) {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth = depth.saturating_sub(1),
                    _ => {}
                }
                next += 1;
            }
            if at(next) != "," {
                break;
            }
            name = next + 1;
            pointer = at(name) == "*";
            while matches!(at(name), "*" | "const" | "restrict") {
                name += 1;
            }
            if !is_identifier(at(name)) {
                break;
            }
        }
    }
    out
}

/// The locals and parameters of one function whose value a path may remember,
/// with what each holds of a value assigned to it.
pub(super) fn tracked_locals(
    scan: &FileScan,
    definition: &Definition,
    tables: &SyncTables,
    unseen: &Unseen<'_>,
) -> BTreeMap<String, Holds> {
    let tokens = scan.tokens.as_slice();
    let (open, close) = definition.body;
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    // Name -> how often it is declared, whether plainly, and what it holds.
    let mut declared: BTreeMap<&str, (usize, bool, Holds)> = BTreeMap::new();
    let parameters = values::parameters(tokens, definition, &unseen.macros);
    for (name, _) in &definition.parameters {
        if let Some((name, holds)) = parameters.get_key_value(name.as_str()) {
            declared.entry(name).or_insert((0, true, *holds)).0 += 1;
        }
    }
    for found in declarators(tokens, (open, close)) {
        let words = texts(tokens, found.words);
        let base = words.split(|word| *word == "*").next().unwrap_or(&[]);
        let holds = Holds::of(base, found.pointer, &unseen.macros);
        let entry = declared.entry(at(found.name)).or_insert((0, true, holds));
        entry.0 += 1;
        entry.1 &= found.plain;
    }
    // `&NAME` handed to a call the path reader reads as writing NAME.
    let mut modelled = BTreeSet::new();
    for (name, args_open, args_close) in calls_in(tokens, open, close) {
        let out = match at(name) {
            "memcpy" => Some(0),
            text => tables
                .spawns
                .iter()
                .find(|(spawn, _, _)| *spawn == text)
                .and_then(|(_, _, out)| *out),
        };
        if let Some(range) =
            out.and_then(|out| arguments(tokens, args_open, args_close).get(out).copied())
            && matches!(texts(tokens, range).as_slice(), ["&", _])
        {
            modelled.insert(range.0);
        }
    }
    let mut taken = BTreeSet::new();
    // An identifier before NAME declares it: a declaration this reader did
    // not count makes the name ambiguous.
    let mut adjacent: BTreeMap<&str, usize> = BTreeMap::new();
    for index in open + 1..close {
        if at(index) == "&" && !modelled.contains(&index) {
            let mut name = index + 1;
            while at(name) == "(" {
                name += 1;
            }
            taken.insert(at(name));
        }
        if is_identifier(at(index))
            && is_identifier(at(index - 1))
            && !matches!(at(index - 1), "return" | "else" | "do" | "case" | "sizeof")
        {
            *adjacent.entry(at(index)).or_default() += 1;
        }
    }
    declared
        .into_iter()
        .filter(|(name, (count, plain, _))| {
            *count == 1
                && *plain
                && !taken.contains(name)
                && adjacent.get(name).copied().unwrap_or(0) <= 1
                && !unseen.macros.contains_key(*name)
        })
        .map(|(name, (_, _, holds))| (name.to_owned(), holds))
        .collect()
}

/// Every entry name some spawn gives that does not stand for one function, by
/// the name the path reader keys its thread by, with why.
pub(super) fn shared_entries(unseen: &Unseen<'_>) -> BTreeMap<String, String> {
    // Name -> the functions it stands for, whether it also stands for one
    // that is not read or for a value, and one spawn of it.
    let mut named: BTreeMap<String, (BTreeSet<usize>, bool, String)> = BTreeMap::new();
    for (id, definition) in unseen.definitions.iter().enumerate() {
        let tokens = &unseen.scans[definition.file].tokens;
        let spawns: Vec<_> = calls_in(tokens, definition.body.0, definition.body.1)
            .into_iter()
            .filter_map(|(name, open, close)| {
                let (_, entry, _) = unseen
                    .tables
                    .spawns
                    .iter()
                    .find(|(spawn, _, _)| *spawn == tokens[name].text)?;
                Some((name, arguments(tokens, open, close).get(*entry).copied()?))
            })
            .collect();
        let entries: Vec<_> = spawns.iter().map(|(_, range)| *range).collect();
        for (site, range) in spawns {
            let Some(name) = root_name(tokens, range) else {
                continue;
            };
            // Used as a value anywhere else, the name may be a local's.
            let hidden = (0..definition.body.1)
                .rev()
                .take_while(|index| {
                    !matches!(tokens[*index].text.as_str(), ";" | "}") || *index > definition.body.0
                })
                .any(|index| {
                    tokens[index].text == name
                        && tokens[index + 1].text != "("
                        && !entries.iter().any(|(s, e)| *s <= index && index < *e)
                });
            let read: &[usize] = match texts(tokens, range).as_slice() {
                [_] | ["&", _] if !hidden => unseen.candidates(definition.file, &name),
                _ => &[],
            };
            let entry = named
                .entry(name)
                .or_insert_with(|| (BTreeSet::new(), false, unseen.at(id, site)));
            entry.0.extend(read);
            entry.1 |= read.is_empty();
        }
    }
    named
        .into_iter()
        .filter(|(_, (functions, other, _))| functions.len() + usize::from(*other) > 1)
        .map(|(name, (functions, other, site))| {
            let count = functions.len() + usize::from(other);
            let why = format!(
                "`{name}`, spawned at {site}, is the name of {count} spawned functions, and the \
                 path reader keys a thread by its entry's name"
            );
            (name, why)
        })
        .collect()
}
