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

//! What a spawned thread can touch beyond its own locals (card
//! **CONDVAR-RETAINER-PATHS**, gateway rule 10q as amended).
//!
//! A live thread blocks the release of storage unless the program derives
//! that it cannot use it. This reader supplies that derivation for one shape
//! only: a **confined** thread, every function of which is read and names
//! nothing but its own locals. Such a thread holds no address of another
//! object, and it calls nothing that could hold one for it or open a file, so
//! it can use neither a published local nor a fixture file.
//!
//! The reading starts at the entry's name and follows every call by name to
//! every definition of that name, whichever file it is in; no file name is
//! compared. It stops at the first thing it cannot rule out
//! ([`ThreadReach::foreign`]): a name that is not a local in scope (a
//! file-scope object, a constant, a function's address, a type name), a call
//! of a function with no read body, a macro, the entry's own argument used
//! other than in `(void) NAME;`, a storage class, an unread body, or a spawn
//! that does not name the entry itself. The kernel
//! (`qcore_core::condvar_join::cannot_use_released_storage`) decides.
//!
//! Premises stated, not proved (trust boundary 28): the tokenizer's reading;
//! that a macro no read file defines (a header's) does not rename one of the
//! names read here; that a spawn wrapper hands its argument to the entry and
//! uses it for nothing else; and that a pointer is made from an object's
//! address, never from an integer.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{Definition, FileScan, SyncTables, arguments, calls_in, matching, parse_body, texts};
use crate::legacy_c::{is_identifier, tokenize_with_directives};
use crate::thread_entry_census::CensusFile;

/// What the reader found of one spawned entry, by its plain name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadReach {
    /// The functions read, the entry first.
    pub functions: Vec<String>,
    /// The first thing it may reach beyond its own locals, or that is not
    /// read, with its site.
    pub foreign: Option<String>,
}

/// Words that begin a declaration this reader reads.
const TYPE_WORDS: &[&str] = &[
    "int", "char", "short", "long", "signed", "unsigned", "float", "double", "void", "const",
    "volatile", "_Bool", "struct", "union", "enum",
];

/// Words that name nothing.
const PLAIN_WORDS: &[&str] = &[
    "if", "else", "while", "for", "do", "return", "break", "continue", "sizeof", "NULL",
];

/// Every macro a read file defines, and the lines each file's directives
/// other than conditionals stand on.
fn directives(files: &[CensusFile]) -> (BTreeSet<String>, Vec<Vec<usize>>) {
    let mut defined = BTreeSet::new();
    let mut lines = Vec::new();
    for file in files {
        let text = file.text.as_str();
        let (_, _, others) = tokenize_with_directives(text);
        let mut at = Vec::new();
        let (mut line, mut counted) = (1, 0);
        for (_, start) in others {
            line += text[counted..start].matches('\n').count();
            counted = start;
            at.push(line);
            // The directive's own words, to the end of its logical line.
            let mut words = String::new();
            for part in text[start + 1..].split('\n') {
                let part = part.strip_suffix('\r').unwrap_or(part);
                match part.strip_suffix('\\') {
                    Some(spliced) => words.push_str(spliced),
                    None => {
                        words.push_str(part);
                        break;
                    }
                }
            }
            let (words, _, _) = tokenize_with_directives(&words);
            if let [define, name, ..] = words.as_slice()
                && define.text == "define"
            {
                defined.insert(name.text.clone());
            }
        }
        lines.push(at);
    }
    (defined, lines)
}

struct Reader<'a> {
    scans: &'a [FileScan],
    definitions: &'a [Definition],
    by_name: BTreeMap<&'a str, Vec<usize>>,
    macros: BTreeSet<String>,
    directive_lines: Vec<Vec<usize>>,
}

pub(super) fn plain(census: &str) -> &str {
    census.rsplit_once("::").map_or(census, |(_, name)| name)
}

impl Reader<'_> {
    fn at(&self, definition: &Definition, index: usize) -> String {
        let scan = &self.scans[definition.file];
        format!("{}:{}", scan.path, scan.tokens[index].line)
    }

    /// The plain functions one body calls, or the first thing it may reach
    /// beyond its own locals.
    fn body(&self, id: usize, entry: bool) -> Result<BTreeSet<String>, String> {
        let definition = &self.definitions[id];
        let scan = &self.scans[definition.file];
        let tokens = scan.tokens.as_slice();
        let (open, close) = definition.body;
        let refuse =
            |index: usize, why: String| Err(format!("{} {why}", self.at(definition, index)));
        if let Err(why) = parse_body(scan, definition) {
            return refuse(open, format!("the body is not read: {why}"));
        }
        let span = tokens[open].line..=tokens[close].line;
        if self.directive_lines[definition.file]
            .iter()
            .any(|line| span.contains(line))
        {
            return refuse(open, "a directive stands in the body".to_owned());
        }
        // Parameters are read only from a list without a nested declarator.
        let mut start = open - 1;
        while start > 0 && tokens[start - 1].text != "(" {
            start -= 1;
            if matches!(tokens[start].text.as_str(), ")" | "[" | "]") {
                return refuse(open, "a parameter's declarator is not read".to_owned());
            }
        }
        let parameters: BTreeSet<&str> = definition
            .parameters
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        let mut scopes: Vec<BTreeSet<&str>> = vec![if entry {
            BTreeSet::new()
        } else {
            parameters.clone()
        }];
        let mut callees = BTreeSet::new();
        // The end of the declaration being read, whether a declarator's name
        // comes next, and the bracket depth of its initializer.
        let mut declaration: Option<(usize, bool, usize)> = None;
        let mut index = open;
        while index <= close {
            let text = tokens[index].text.as_str();
            let before = index.checked_sub(1).map_or("", |i| tokens[i].text.as_str());
            let after = tokens.get(index + 1).map_or("", |t| t.text.as_str());
            if let Some((end, expected, depth)) = &mut declaration {
                match text {
                    "(" | "[" | "{" => *depth += 1,
                    ")" | "]" | "}" => *depth = depth.saturating_sub(1),
                    _ => {}
                }
                if index == *end {
                    if *expected {
                        return refuse(index, "a declaration is not read".to_owned());
                    }
                    declaration = None;
                } else if text == "," && *depth == 0 {
                    *expected = true;
                    index += 1;
                    continue;
                } else if *expected {
                    if matches!(text, "*" | "const" | "volatile") {
                        index += 1;
                        continue;
                    }
                    if !is_identifier(text)
                        || TYPE_WORDS.contains(&text)
                        || PLAIN_WORDS.contains(&text)
                        || self.macros.contains(text)
                        || !matches!(after, "=" | "[" | "," | ";")
                    {
                        return refuse(index, "a declaration is not read".to_owned());
                    }
                    scopes.last_mut().expect("the body's scope").insert(text);
                    *expected = false;
                    index += 1;
                    continue;
                }
            }
            match text {
                "{" => scopes.push(BTreeSet::new()),
                "}" => {
                    scopes.pop();
                }
                _ if !is_identifier(text) || text == "__qcore_literal__" => {}
                _ if self.macros.contains(text) => {
                    return refuse(index, format!("`{text}` is a macro"));
                }
                _ if matches!(before, "." | "->") => {
                    if after == "(" {
                        return refuse(index, format!("`{text}` is called through a field"));
                    }
                }
                _ if matches!(before, "struct" | "union" | "enum") => {}
                _ if TYPE_WORDS.contains(&text) => {
                    if declaration.is_none() && matches!(before, "{" | "}" | ";") {
                        // `TYPE-WORDS DECLARATOR, … ;`
                        let mut cursor = index;
                        while TYPE_WORDS.contains(&tokens[cursor].text.as_str()) {
                            if matches!(tokens[cursor].text.as_str(), "struct" | "union" | "enum")
                                && !is_identifier(&tokens[cursor + 1].text)
                            {
                                return refuse(cursor, "an untagged type is not read".to_owned());
                            }
                            cursor += if matches!(
                                tokens[cursor].text.as_str(),
                                "struct" | "union" | "enum"
                            ) {
                                2
                            } else {
                                1
                            };
                        }
                        let end = super::expression_end(tokens, cursor, close);
                        declaration = Some((end, true, 0));
                        index = cursor;
                        continue;
                    }
                }
                _ if PLAIN_WORDS.contains(&text) => {}
                _ if scopes.iter().any(|scope| scope.contains(text)) => {
                    if after == "(" {
                        return refuse(index, format!("`{text}` is called through a pointer"));
                    }
                }
                _ if entry && parameters.contains(text) => {
                    // `(void) NAME;`
                    let discarded = index >= 4
                        && after == ";"
                        && texts(tokens, (index - 3, index)) == ["(", "void", ")"]
                        && matches!(tokens[index - 4].text.as_str(), "{" | "}" | ";");
                    if !discarded {
                        return refuse(index, format!("the argument `{text}` is used"));
                    }
                }
                _ if after == "(" => {
                    callees.insert(text.to_owned());
                }
                _ => return refuse(index, format!("`{text}` is not one of its locals")),
            }
            index += 1;
        }
        Ok(callees)
    }

    fn reach(&self, entry: &str) -> ThreadReach {
        let mut reach = ThreadReach::default();
        let mut seen = BTreeSet::from([entry.to_owned()]);
        let mut work = VecDeque::from([entry.to_owned()]);
        while let Some(name) = work.pop_front() {
            let found = self.by_name.get(name.as_str());
            if self.macros.contains(&name) || found.is_none() {
                reach.foreign = Some(format!("`{name}` has no body read under its own name"));
                return reach;
            }
            for id in found.into_iter().flatten() {
                reach.functions.push(self.definitions[*id].census.clone());
                match self.body(*id, name == entry) {
                    Ok(callees) => {
                        for callee in callees {
                            if seen.insert(callee.clone()) {
                                work.push_back(callee);
                            }
                        }
                    }
                    Err(why) => {
                        reach.foreign = Some(why);
                        return reach;
                    }
                }
            }
        }
        reach
    }
}

/// Read every entry some spawn names, by the plain name the path reader keys
/// its thread by, and every spawn wrapper with a spawn that names no entry.
pub(super) fn read(
    files: &[CensusFile],
    scans: &[FileScan],
    definitions: &[Definition],
    tables: &SyncTables,
) -> (BTreeMap<String, ThreadReach>, BTreeMap<String, String>) {
    let (macros, directive_lines) = directives(files);
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (id, definition) in definitions.iter().enumerate() {
        by_name
            .entry(plain(&definition.census))
            .or_default()
            .push(id);
    }
    let reader = Reader {
        scans,
        definitions,
        by_name,
        macros,
        directive_lines,
    };
    // Entry -> the first spawn that may start something else under its name.
    let mut spawned: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut unnamed: BTreeMap<String, String> = BTreeMap::new();
    for definition in definitions {
        let tokens = &scans[definition.file].tokens;
        let spawns: Vec<_> = calls_in(tokens, definition.body.0, definition.body.1)
            .into_iter()
            .filter_map(|(name, open, close)| {
                let (wrapper, entry_arg, _) = tables
                    .spawns
                    .iter()
                    .find(|(spawn, _, _)| *spawn == tokens[name].text)?;
                let argument = arguments(tokens, open, close).get(*entry_arg).copied();
                Some((name, *wrapper, argument))
            })
            .collect();
        let entry_arguments: Vec<_> = spawns.iter().filter_map(|(_, _, a)| *a).collect();
        for (name_index, wrapper, argument) in spawns {
            let site = reader.at(definition, name_index);
            let words = argument
                .map(|range| texts(tokens, range))
                .unwrap_or_default();
            let exact = match words.as_slice() {
                [name] | ["&", name] => reader.by_name.contains_key(name).then_some(*name),
                _ => None,
            }
            // Any other mention may be a local that hides the function.
            .filter(|name| {
                (open_of_parameters(tokens, definition.body.0)..definition.body.1).all(|index| {
                    tokens[index].text != *name
                        || tokens[index + 1].text == "("
                        || entry_arguments
                            .iter()
                            .any(|(start, end)| *start <= index && index < *end)
                })
            });
            if exact.is_none() {
                unnamed
                    .entry(wrapper.to_owned())
                    .or_insert_with(|| site.clone());
            }
            if let Some(key) = argument.and_then(|range| super::root_name(tokens, range)) {
                let doubt = spawned.entry(key).or_default();
                if exact.is_none() && doubt.is_none() {
                    *doubt = Some(format!("the spawn at {site} does not name the function"));
                }
            }
        }
    }
    let reaches = spawned
        .into_iter()
        .map(|(entry, doubt)| {
            let mut reach = reader.reach(&entry);
            if doubt.is_some() {
                reach.foreign = doubt;
            }
            (entry, reach)
        })
        .collect();
    (reaches, unnamed)
}

/// The `(` of the parameter list that ends just before the body at `open`.
fn open_of_parameters(tokens: &[crate::legacy_c::Token], open: usize) -> usize {
    (0..open)
        .rev()
        .find(|index| {
            tokens[*index].text == "(" && matching(tokens, *index, "(", ")") == Some(open - 1)
        })
        .unwrap_or(0)
}
