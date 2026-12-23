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

//! What makes a condvar's one signal its last use by the thread that signals
//! (card **CONDVAR-REMAINING-GAPS**, gateway rule 10q as amended).
//!
//! The single-signal derivation shows that one thread signals once. A waiter
//! that observed the predicate knows that signal is over only if:
//!
//! - the signalling entry is started at most once in one run of the program
//!   ([`LastUse::started_once`]): every call path is counted, one in a loop or
//!   in a recursion as several, and so are two arms of one test;
//! - the predicate holds only once the signalling section has run
//!   ([`LastUse::predicate_follows_the_signal`]): every other store of it, in
//!   any function, stores the literal the wait loop still waits on, and nothing
//!   takes its address or writes the whole object with another value.
//!
//! The threads that wait are not read here: the adapter compares the threads
//! of every wait with the destroying one.
//!
//! Premises stated, not proved (trust boundary 28): the tokenizer's and the
//! declared-type reader's reading; that an object holding the condvar's struct
//! by value is not written as a whole; that a function nothing in the program
//! calls runs at most once on one object (P-SYNC-INSTANCE); and that the
//! predicate is not read before its first store.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::{
    Definition, Fact, FileScan, Stmt, SyncTables, arguments, calls_in, expression_end, matching,
    parse_body, stop_paths, struct_types, texts, unseen,
};
use crate::legacy_c::{Token, is_identifier};
use crate::thread_entry_census::CensusReading;

const STORES: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%", "&=", "|=", "^=", "<<=", ">>=", "++", "--",
];

/// Token ranges.
type Ranges = Vec<(usize, usize)>;

pub(super) struct LastUse<'a> {
    scans: &'a [FileScan],
    definitions: &'a [Definition],
    types: &'a stop_paths::Types,
    /// Definition -> the definitions a call or spawn in it may run, each with
    /// the call's token.
    callees: Vec<Vec<(usize, usize)>>,
    callers: Vec<BTreeSet<usize>>,
    /// Definitions some path to which the thread-entry census does not derive.
    underived: BTreeMap<usize, String>,
    /// Per definition: the token ranges a loop repeats, `None` where the body
    /// is not read.
    loops: RefCell<BTreeMap<usize, Option<Ranges>>>,
}

/// The expressions of a statement that a loop around them repeats.
fn repeated(stmt: &Stmt, tokens: &[Token], in_loop: bool, out: &mut Ranges) {
    match stmt {
        Stmt::Block(list) => {
            for stmt in list {
                repeated(stmt, tokens, in_loop, out);
            }
        }
        Stmt::Maybe(inner) => repeated(inner, tokens, in_loop, out),
        Stmt::If { cond, then, els } => {
            out.extend(in_loop.then_some(*cond));
            repeated(then, tokens, in_loop, out);
            if let Some(els) = els {
                repeated(els, tokens, in_loop, out);
            }
        }
        Stmt::Loop {
            cond,
            init,
            step,
            body,
            plain,
        } => {
            // `do … while (0)` has one iteration.
            let again = in_loop || cond.is_none_or(|range| texts(tokens, range) != ["0"]);
            // A macro loop's header is its `init`.
            out.extend(init.filter(|_| in_loop || (*plain && again)));
            out.extend(cond.iter().chain(step).filter(|_| again));
            repeated(body, tokens, again, out);
        }
        Stmt::Expr(start, end) | Stmt::Return(start, end) => {
            out.extend(in_loop.then_some((*start, *end)));
        }
        Stmt::Break | Stmt::Continue | Stmt::Empty => {}
    }
}

impl<'a> LastUse<'a> {
    pub(super) fn new(
        scans: &'a [FileScan],
        definitions: &'a [Definition],
        types: &'a stop_paths::Types,
        unseen: &unseen::Unseen<'_>,
        tables: &SyncTables,
        census: &CensusReading,
        by_census: &BTreeMap<String, usize>,
    ) -> Self {
        let mut callees = vec![Vec::new(); definitions.len()];
        let mut callers = vec![BTreeSet::new(); definitions.len()];
        for (id, definition) in definitions.iter().enumerate() {
            let file = definition.file;
            let tokens = &scans[file].tokens;
            for (name, open, close) in calls_in(tokens, definition.body.0, definition.body.1) {
                let text = tokens[name].text.as_str();
                let spawn = tables.spawns.iter().find(|(spawn, _, _)| *spawn == text);
                let names = match spawn {
                    // Every function the entry argument names.
                    Some((_, entry, _)) => arguments(tokens, open, close)
                        .get(*entry)
                        .map_or(&[][..], |range| &tokens[range.0..range.1]),
                    None => &tokens[name..=name],
                };
                for token in names {
                    for callee in unseen.candidates(file, &token.text) {
                        callees[id].push((*callee, name));
                        callers[*callee].insert(id);
                    }
                }
            }
        }
        let underived = census
            .unresolved
            .iter()
            .filter_map(|(id, why)| {
                let definition = by_census.get(&census.functions[*id])?;
                Some((*definition, why.iter().next()?.clone()))
            })
            .collect();
        Self {
            scans,
            definitions,
            types,
            callees,
            callers,
            underived,
            loops: RefCell::default(),
        }
    }

    fn at(&self, file: usize, index: usize) -> String {
        format!(
            "{}:{}",
            self.scans[file].path, self.scans[file].tokens[index].line
        )
    }

    /// Whether a token of a body may run more than once in one run of it.
    fn is_repeated(&self, definition: usize, index: usize) -> bool {
        let mut loops = self.loops.borrow_mut();
        let ranges = loops.entry(definition).or_insert_with(|| {
            let scan = &self.scans[self.definitions[definition].file];
            let tree = parse_body(scan, &self.definitions[definition]).ok()?;
            let mut out = Vec::new();
            for stmt in &tree {
                repeated(stmt, &scan.tokens, false, &mut out);
            }
            Some(out)
        });
        ranges.as_ref().is_none_or(|ranges| {
            ranges
                .iter()
                .any(|(start, end)| (*start..*end).contains(&index))
        })
    }

    /// How often one run of `from` runs the entry whose callers are `known`,
    /// zero, one or more (two).
    fn runs(
        &self,
        from: usize,
        entry: usize,
        known: &BTreeSet<usize>,
        memo: &mut BTreeMap<usize, usize>,
    ) -> usize {
        if let Some(found) = memo.get(&from) {
            return *found;
        }
        // Met again on the way down: a recursion.
        memo.insert(from, 2);
        let mut count = usize::from(from == entry);
        for (callee, index) in &self.callees[from] {
            if count > 1 {
                break;
            }
            if known.contains(callee) {
                let inner = self.runs(*callee, entry, known, memo);
                count += if self.is_repeated(from, *index) {
                    2 * inner
                } else {
                    inner
                };
            }
        }
        let count = count.min(2);
        memo.insert(from, count);
        count
    }

    /// Whether at most one thread of the entry is started in one run of any
    /// function.
    pub(super) fn started_once(&self, entry: usize) -> Result<(), String> {
        let mut known = BTreeSet::from([entry]);
        let mut work = vec![entry];
        while let Some(id) = work.pop() {
            for caller in &self.callers[id] {
                if known.insert(*caller) {
                    work.push(*caller);
                }
            }
        }
        let name = |id: usize| self.definitions[id].census.as_str();
        if let Some((id, why)) = known.iter().find_map(|id| self.underived.get_key_value(id)) {
            return Err(format!(
                "how often `{}` runs is not derived: {why}",
                name(*id)
            ));
        }
        let mut memo = BTreeMap::new();
        for id in &known {
            self.runs(*id, entry, &known, &mut memo);
        }
        // The function whose own calls add up, if one's do.
        let several = |id: &&usize| memo[*id] > 1;
        let own = known.iter().filter(several).find(|id| {
            self.callees[**id]
                .iter()
                .all(|(callee, _)| memo.get(callee).is_none_or(|count| *count < 2))
        });
        match own.or_else(|| known.iter().find(several)) {
            Some(id) => Err(format!(
                "one run of `{}` may start `{}` more than once",
                name(*id),
                name(entry)
            )),
            None => Ok(()),
        }
    }

    /// Whether a fact about a field of `struct TAG` holds only after the
    /// section `[lock, unlock)` of `signaller` wrote it.
    pub(super) fn predicate_follows_the_signal(
        &self,
        ((key, truthy), signaller): (&Fact, usize),
        section: (usize, usize),
    ) -> Result<(), String> {
        let Some((tag, field)) = key.split_once('.') else {
            return Err(format!("`{key}` is not a field"));
        };
        let object = Object {
            tag,
            ty: format!("struct {tag}"),
            truthy: *truthy,
        };
        let refuse = |file: usize, index: usize, what: &str| {
            Err(format!(
                "`{key}` may say so before the signal: it is {what} at {}",
                self.at(file, index)
            ))
        };
        let mut inside: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.scans.len()];
        for (id, definition) in self.definitions.iter().enumerate() {
            let scan = &self.scans[definition.file];
            let tokens = scan.tokens.as_slice();
            let names = struct_types(tokens, definition);
            let (open, close) = definition.body;
            for index in open + 1..close {
                if tokens[index].text == "=" {
                    inside[definition.file].insert(index);
                }
                if tokens[index].text == field
                    && matches!(tokens[index - 1].text.as_str(), "." | "->")
                {
                    let in_section = id == signaller && section.0 < index && index < section.1;
                    let ours = || {
                        let base = index - 2;
                        let simple = is_identifier(&tokens[base].text)
                            && !matches!(tokens[base - 1].text.as_str(), "." | "->");
                        let base = tokens[base].text.as_str();
                        !simple
                            || match names.get(base) {
                                Some(found) => found == tag,
                                None => {
                                    stop_paths::declared_type(scan, definition, base, self.types)
                                        .is_none_or(|(found, _)| found == object.ty)
                                }
                            }
                    };
                    if let Some(what) = field_store(tokens, index, &object)
                        && !(in_section && what == "stored")
                        && ours()
                    {
                        return refuse(definition.file, index, what);
                    }
                } else if tokens[index].text == "="
                    && object.is_written(tokens, index, &|name| {
                        let declared =
                            stop_paths::declared_type(scan, definition, name, self.types);
                        match declared {
                            Some((found, stars)) => (found == object.ty).then_some(Some(stars)),
                            None => {
                                (names.get(name).map(String::as_str) == Some(tag)).then_some(None)
                            }
                        }
                    })
                {
                    return refuse(definition.file, index, "written with its whole object");
                }
            }
        }
        // File-scope objects and their initialisers.
        for (file, scan) in self.scans.iter().enumerate() {
            let tokens = scan.tokens.as_slice();
            for index in 2..tokens.len() {
                let designated = tokens[index].text == field
                    && tokens[index - 1].text == "."
                    && matches!(tokens[index - 2].text.as_str(), "{" | ",");
                if designated && field_store(tokens, index, &object).is_some() {
                    return refuse(file, index, "stored");
                }
                if tokens[index].text == "="
                    && !inside[file].contains(&index)
                    && object.is_written(tokens, index, &|_| None)
                {
                    return refuse(file, index, "written with its whole object");
                }
            }
        }
        Ok(())
    }
}

/// The predicate's struct, and whether the wait ends where the field is not
/// zero.
struct Object<'a> {
    tag: &'a str,
    ty: String,
    truthy: bool,
}

impl Object<'_> {
    /// Whether the assignment at `=` writes a whole object of the struct with
    /// something other than the value the wait loop waits on. `declared` gives
    /// the pointer depth of a name of the struct's type, where it is read.
    fn is_written(
        &self,
        tokens: &[Token],
        equals: usize,
        declared: &dyn Fn(&str) -> Option<Option<usize>>,
    ) -> bool {
        let start = left_side(tokens, equals);
        let left = texts(tokens, (start, equals));
        if left.is_empty() || left.iter().any(|word| matches!(*word, "." | "->")) {
            return false;
        }
        let right = texts(
            tokens,
            (equals + 1, expression_end(tokens, equals + 1, tokens.len())),
        );
        let address = matches!(right.first(), Some(&"&"))
            || matches!(right.as_slice(), ["NULL" | "0"] | ["NULL" | "0", ",", ..]);
        let named: Vec<&&str> = left.iter().filter(|word| is_identifier(word)).collect();
        let spelled = left.windows(2).any(|pair| pair == ["struct", self.tag]);
        let zero = self.truthy && is_zero_initializer(&right);
        match (left[0], named.as_slice()) {
            ("*", _) => !address && (spelled || named.iter().any(|name| declared(name).is_some())),
            (_, [name]) => match declared(name) {
                Some(Some(0)) => !zero,
                Some(depth) => (left.contains(&"[") || depth.is_none()) && !address,
                None => false,
            },
            // A declaration: `TYPE NAME = …`.
            (_, [.., name]) => {
                !left.contains(&"*") && (spelled || declared(name).is_some()) && !zero
            }
            _ => false,
        }
    }
}

/// `{}`, zeros alone, or designators alone (each is read as a store).
fn is_zero_initializer(right: &[&str]) -> bool {
    let Some(close) = right.iter().rposition(|word| *word == "}") else {
        return false;
    };
    let zeros = right[..close]
        .iter()
        .all(|word| matches!(*word, "{" | "}" | "," | "0" | "NULL"));
    let mut depth = 0usize;
    let mut designated = true;
    for (index, word) in right[..close].iter().enumerate() {
        match *word {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 1 && matches!(*word, "{" | ",") {
            designated &= matches!(right[index + 1], "." | "}");
        }
    }
    right.first() == Some(&"{") && (zeros || designated)
}

/// Where the left side of the assignment at `equals` starts.
fn left_side(tokens: &[Token], equals: usize) -> usize {
    let mut depth = 0usize;
    let mut start = equals;
    while start > 0 {
        match tokens[start - 1].text.as_str() {
            ")" | "]" => depth += 1,
            "(" | "[" if depth == 0 => break,
            "(" | "[" => depth -= 1,
            ";" | "{" | "}" | "," | "=" | "&&" | "||" | "?" | ":" if depth == 0 => break,
            _ => {}
        }
        start -= 1;
    }
    start
}

/// How the field named at `index` is written there, if it may be with another
/// value than the one the wait loop waits on.
fn field_store(tokens: &[Token], index: usize, object: &Object<'_>) -> Option<&'static str> {
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let mut after = index + 1;
    while at(after) == "[" {
        after = matching(tokens, after, "[", "]")? + 1;
    }
    while at(after) == ")" {
        after += 1;
    }
    // The start of the member expression.
    let mut start = index;
    while start > 1 && matches!(at(start - 1), "." | "->") {
        start -= 2;
        while start > 0 && matches!(at(start), ")" | "]") {
            let (open, close) = if at(start) == ")" {
                ("(", ")")
            } else {
                ("[", "]")
            };
            start = (0..start)
                .rev()
                .find(|open_at| {
                    at(*open_at) == open && matching(tokens, *open_at, open, close) == Some(start)
                })
                .unwrap_or(0);
            // `f(…)->x`, `a[i].x`.
            if start > 0 && (is_identifier(at(start - 1)) || matches!(at(start - 1), ")" | "]")) {
                start -= 1;
            }
        }
    }
    while start > 0 && at(start - 1) == "(" {
        start -= 1;
    }
    let before = start.checked_sub(1).map_or("", at);
    let operand = start
        .checked_sub(2)
        .map(at)
        .is_some_and(|word| is_identifier(word) && word != "return" || matches!(word, ")" | "]"));
    if before == "&" && !operand {
        return Some("reached by its address");
    }
    if matches!(before, "++" | "--") {
        return Some("stepped");
    }
    let store = at(after);
    if !STORES.contains(&store) || (store == "%" && at(after + 1) != "=") {
        return None;
    }
    let waits_on = |word: &str| {
        if object.truthy {
            matches!(word, "0" | "NULL" | "false")
        } else {
            word == "1"
        }
    };
    let waiting =
        store == "=" && waits_on(at(after + 1)) && matches!(at(after + 2), ";" | "," | ")" | "}");
    (!waiting).then_some("stored")
}
