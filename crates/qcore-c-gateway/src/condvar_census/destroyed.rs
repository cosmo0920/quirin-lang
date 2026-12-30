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

//! Which condvar an earlier `pthread_cond_destroy` may have destroyed already
//! (card **CONDVAR-REPEATED-DESTROY**, gateway rule 10q as amended).
//!
//! A quiescent phase says that no other thread uses a condvar, not that the
//! condvar still exists. This reader follows every path of the program in
//! order, and [`read`] names each `destroy`, wait, signal and broadcast that an
//! earlier destroy may reach with no `init` between. A path holds three things
//! ([`State`]): the destroys that may have run, those another thread may run at
//! any time, and the objects **made** since, by an `init`, an allocation or a
//! declaration, that no destroy may have reached after that.
//!
//! - A loop runs until nothing changes, both arms of a test are taken, and a
//!   call the expression may not make destroys but does not initialise.
//! - A function is entered with what every one of its callers may have
//!   destroyed. A test root enters with nothing (it runs in a process of its
//!   own); a function called through a pointer, with every destroy of the
//!   program; one that nothing calls, with every destroy of the functions
//!   outside it. After a call, every destroy the callee may return after with
//!   no `init` of that object may have run, and what each path through it
//!   initialised through a parameter is made.
//! - A thread starts with its starter's path. Its own destroys may run at any
//!   time after that: the starter's later joins do not order them here.
//! - A call the reader does not follow ([`Unseen::start_in`]) may run every
//!   function whose callers are not all read, and may destroy what it is
//!   handed.
//!
//! That is the reading a `destroy` is decided by. A wait, a signal or a
//! broadcast is refused for any destroy the reader follows to it (by calls by
//! name, thread starts, loops and recursion), and also for any unread call or
//! unread caller that can reach the condvar (**CONDVAR-USE-AFTER-UNSEEN-DESTROY**):
//! an unread call handed `&b` / a pointer to `b`, an unread call when `b` is
//! escaped or file-scope/global (excluding known roles, allocators and
//! deallocators), an `#include` in a body, or a use in a function whose callers
//! are not all read when the condvar is not an unescaped local. A destroy on
//! another thread is not counted for them: no phase admits it while a thread
//! other than its own waits, and it may only follow the last signal.
//!
//! Two names are of different objects only where both are objects the function
//! declares; everything else with the same field key may be one object. An
//! `init` makes only the object of the very name it was given.
//!
//! Another thread that uses the condvar after a destroy it did not start with
//! is not read here: the destroy's own phase answers for it.
//!
//! Premises stated, not proved (trust boundary 28): the tokenizer's and the
//! statement reader's reading; P-SYNC-INSTANCE for a field key; that a function
//! nothing calls runs at most once on one object; that an `init` leaves an
//! initialised condvar; that a spawn wrapper hands the argument after the entry
//! to the entry; and that a function which is not read destroys no condvar but
//! through a function of the program or an object it was handed.

use std::collections::{BTreeMap, BTreeSet};

use super::initialised::{Value, admits, constant, top_level};
use super::unseen::{self, Unseen};
use super::{
    Definition, FileScan, KEYWORDS, Stmt, SyncTables, Val, arguments, calls_in, evaluated,
    matching, object_key, parse_body, struct_types, texts, values,
};
use crate::legacy_c::{Token, is_identifier};
use crate::thread_entry_census::{CensusReading, ReadHop};

/// Sentinel target name for a freshly allocated and initialised object
/// returned directly by a call, before the caller assigns it to a variable.
const RETURNED: &str = "<return>";

/// Per-return-value `(out_param -> keys, direct_return_keys)` accumulator.
type CollectedReturns = BTreeMap<Value, (BTreeMap<usize, BTreeSet<String>>, BTreeSet<String>)>;

/// What a single return value of a callee guarantees about freshly allocated
/// and initialised condvars stored into out-parameters or returned directly.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ReturnEffect {
    value: Value,
    /// Out-parameter position -> condvar keys freshly allocated & initialised
    /// and stored into `*param` on every path returning `value`.
    out_fresh: BTreeMap<usize, BTreeSet<String>>,
    /// Condvar keys of a freshly allocated & initialised object returned
    /// directly on every path returning `value`.
    ret_fresh: BTreeSet<String>,
}

/// One way a call ended, by the value it returned, with the fresh initialised
/// condvars it stored into out-parameters or returned directly.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Outcome {
    value: Value,
    /// `(target_name, condvar_key)` made fresh & initialised on this outcome.
    fresh_made: BTreeSet<(String, String)>,
    /// `(target_name, condvar_key)` whose `inited` must be undone if this
    /// outcome is taken (e.g. `pthread_cond_init` returning nonzero).
    undo_inited: BTreeSet<(String, String)>,
}

/// The condvars a destroy may be of.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Object {
    /// `TAG.FIELD`.
    Key(String),
    /// A field of that name of a struct that is not read.
    Field(String),
    /// Any field of `struct TAG`.
    Struct(String),
    /// What the function's parameter points at.
    Parameter(usize),
    Any,
}

impl Object {
    pub(super) fn may_be(&self, other: &Self) -> bool {
        let split = |object: &Self| match object {
            Self::Key(key) => {
                let (tag, field) = key.split_once('.').unwrap_or((key, ""));
                (Some(tag.to_owned()), Some(field.to_owned()))
            }
            Self::Field(field) => (None, Some(field.clone())),
            Self::Struct(tag) => (Some(tag.clone()), None),
            Self::Parameter(_) | Self::Any => (None, None),
        };
        let agree = |a: Option<String>, b: Option<String>| a.is_none() || b.is_none() || a == b;
        let ((tag, field), (other_tag, other_field)) = (split(self), split(other));
        agree(tag, other_tag) && agree(field, other_field)
    }
}

/// Destroys by the condvar they may be of and, in a path's state, the name of
/// the object it lies in (a pointer's until the pointer changes); in a
/// function's effects, the parameter that points at that object. Each with
/// where it stands.
type Destroys<B> = BTreeMap<(Object, Option<B>), String>;

/// What one run of a function, with everything it calls, may destroy.
#[derive(Clone, Default, PartialEq)]
struct Effects {
    own: Destroys<usize>,
    /// By the threads it starts.
    elsewhere: BTreeMap<Object, String>,
}

#[derive(Clone, Default, PartialEq)]
struct State {
    destroyed: Destroys<String>,
    elsewhere: BTreeMap<Object, String>,
    /// Name and field key of each object that is not destroyed.
    made: BTreeSet<(String, String)>,
    /// A call the reader does not follow was made already ([`Reader::hide`]).
    hid: bool,
    /// Local objects and pointers whose target has not escaped to unread code
    /// or shared/global memory (tracked when `followed`).
    unescaped: BTreeSet<String>,
    /// For each local pointer, the unescaped local objects (or fresh allocation
    /// names) it may point to (tracked when `followed`).
    aliases: BTreeMap<String, BTreeSet<String>>,
    /// Site of an unread call or unread caller that may have destroyed any
    /// escaped or non-local condvar (tracked when `followed`).
    escaped_destroyed: Option<String>,
    /// Local pointers that currently hold a freshly allocated object (from an
    /// allocator or a callee returning a fresh object).
    fresh: BTreeSet<String>,
    /// `(name, key)` pairs where `pthread_cond_init` (or an initialising
    /// callee) has run on `name` with no subsequent destroy.
    inited: BTreeSet<(String, String)>,
    /// Out-parameter position -> condvar keys of a freshly allocated and
    /// initialised object stored into `*param` on every path so far.
    out_stored: BTreeMap<usize, BTreeSet<String>>,
    /// Tracked constant values of non-address-taken scalar locals.
    consts: BTreeMap<String, Value>,
    /// Call outcomes keyed by result variable name or `@<call_token>`.
    results: BTreeMap<String, Vec<Outcome>>,
}

/// How one body names its objects.
pub(super) struct Frame {
    pub(super) types: BTreeMap<String, String>,
    /// Structs the function declares, once, with automatic storage.
    pub(super) objects: BTreeMap<String, String>,
    /// Pointers and arrays declared once whose own address is not taken.
    pub(super) pointers: BTreeSet<String>,
    /// Pointer-to-pointer names (`**`), where `*p = ...` writes a pointer
    /// rather than a whole struct.
    pub(super) double_pointers: BTreeSet<String>,
    /// Names whose address is taken with `&name`.
    pub(super) taken: BTreeSet<String>,
    /// Names that stay equal to a parameter.
    pub(super) parameters: BTreeMap<String, usize>,
    /// `void *` names.
    pub(super) untyped: BTreeSet<String>,
    /// Tokens that declare a name.
    pub(super) declared: BTreeSet<usize>,
}

impl Frame {
    pub(super) fn new(scan: &FileScan, definition: &Definition, unseen: &Unseen<'_>) -> Self {
        let tokens = scan.tokens.as_slice();
        let (open, close) = definition.body;
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        let types = struct_types(tokens, definition);
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for (name, _) in &definition.parameters {
            *count.entry(name).or_default() += 1;
        }
        let declared = unseen::declarators(tokens, definition.body);
        for found in &declared {
            *count.entry(at(found.name)).or_default() += 1;
        }
        let declared_names: BTreeSet<usize> = declared.iter().map(|found| found.name).collect();
        let mut taken = BTreeSet::new();
        let mut adjacent: BTreeMap<&str, usize> = BTreeMap::new();
        let mut writes: BTreeMap<&str, usize> = BTreeMap::new();
        for index in open + 1..close {
            if at(index) == "&" {
                let mut name = index + 1;
                while at(name) == "(" {
                    name += 1;
                }
                // `&x->f` and `&x[i]` take no address of `x`.
                if !matches!(at(name + 1), "->" | "." | "[") {
                    taken.insert(at(name));
                }
            }
            if is_identifier(at(index)) && !matches!(at(index - 1), "." | "->") {
                if is_identifier(at(index - 1))
                    && !matches!(at(index - 1), "return" | "else" | "do" | "case" | "sizeof")
                {
                    *adjacent.entry(at(index)).or_default() += 1;
                }
                let mut lhs_start = index;
                while lhs_start > open + 1 && at(lhs_start - 1) == "(" {
                    lhs_start -= 1;
                }
                let is_deref = !declared_names.contains(&index)
                    && lhs_start > open + 1
                    && at(lhs_start - 1) == "*";
                if !is_deref && write_of(tokens, index).is_some() {
                    *writes.entry(at(index)).or_default() += 1;
                }
            }
        }
        let once = |name: &str| {
            count.get(name) == Some(&1)
                && adjacent.get(name).copied().unwrap_or(0) <= 1
                && !unseen.macros.contains_key(name)
        };
        let mut objects = BTreeMap::new();
        let mut pointers = BTreeSet::new();
        let mut double_pointers = BTreeSet::new();
        let mut untyped = BTreeSet::new();
        for found in &declared {
            let name = at(found.name);
            if !once(name) || !found.plain {
                continue;
            }
            let array = at(found.name + 1) == "[";
            let words = texts(tokens, found.words);
            let stars = (found.words.0..found.name)
                .filter(|&i| at(i) == "*")
                .count();
            if !found.pointer
                && !array
                && let Some(tag) = types.get(name)
                && words.contains(&"struct")
            {
                objects.insert(name.to_owned(), tag.clone());
            } else if (found.pointer || array) && !taken.contains(name) {
                pointers.insert(name.to_owned());
                if stars >= 2 {
                    double_pointers.insert(name.to_owned());
                }
                if words.contains(&"void") {
                    untyped.insert(name.to_owned());
                }
            }
        }
        let mut parameters = BTreeMap::new();
        let list = values::parameter_list(tokens, definition)
            .map(|(open, close)| arguments(tokens, open, close))
            .unwrap_or_default();
        for (position, (name, _)) in definition.parameters.iter().enumerate() {
            if once(name) && !taken.contains(name.as_str()) {
                pointers.insert(name.clone());
                if let Some(range) = list.get(position) {
                    let param_words = texts(tokens, *range);
                    if param_words.contains(&"void") {
                        untyped.insert(name.clone());
                    }
                    if param_words.iter().filter(|w| **w == "*").count() >= 2 {
                        double_pointers.insert(name.clone());
                    }
                }
                if !writes.contains_key(name.as_str()) {
                    parameters.insert(name.clone(), position);
                }
            }
        }
        let mut frame = Self {
            types,
            objects,
            pointers,
            double_pointers,
            taken: taken.into_iter().map(str::to_owned).collect(),
            parameters,
            untyped,
            declared: declared.iter().map(|found| found.name).collect(),
        };
        // `struct box *b = data;`, and nothing else written to `b`.
        loop {
            let before = frame.parameters.len();
            for index in open + 1..close {
                if at(index) == "="
                    && writes.get(at(index - 1)) == Some(&1)
                    && frame.pointers.contains(at(index - 1))
                    && !frame.parameters.contains_key(at(index - 1))
                    && let Some((source, false)) =
                        frame.pointed(tokens, (index + 1, initializer_end(tokens, index, close)))
                    && let Some(position) = frame.parameters.get(&source).copied()
                {
                    frame.parameters.insert(at(index - 1).to_owned(), position);
                }
            }
            if frame.parameters.len() == before {
                break frame;
            }
        }
    }

    /// The object an expression points at: `P`, or `& O`, behind casts and
    /// parentheses; with whether it is `& O`.
    pub(super) fn pointed(
        &self,
        tokens: &[Token],
        range: (usize, usize),
    ) -> Option<(String, bool)> {
        match texts(tokens, uncast(tokens, range)).as_slice() {
            [name] if self.pointers.contains(*name) => Some(((*name).to_owned(), false)),
            ["&", name] if self.objects.contains_key(*name) => Some(((*name).to_owned(), true)),
            _ => None,
        }
    }

    /// The condvar an argument points at, the name of the object it lies in,
    /// and whether that is the only one of its key there; `None` for a condvar
    /// that is no field.
    pub(super) fn condvar(
        &self,
        tokens: &[Token],
        range: (usize, usize),
    ) -> Option<(Object, Option<String>, bool)> {
        let range = uncast(tokens, range);
        let words = texts(tokens, range);
        let Some((&"&", place)) = words.split_first() else {
            let parameter = match words.as_slice() {
                [name] => self.parameters.get(*name),
                _ => None,
            };
            let object = parameter.map_or(Object::Any, |at| Object::Parameter(*at));
            return Some((object, None, false));
        };
        let mut end = place.len();
        let indexed = place.last() == Some(&"]");
        if indexed {
            end = place.iter().position(|word| *word == "[").unwrap_or(0);
        }
        match &place[..end] {
            [base, "." | "->", field] => {
                let known = self.objects.contains_key(*base) || self.pointers.contains(*base);
                let key = object_key(tokens, range, &self.types).filter(|_| known);
                let object = key.map_or_else(|| Object::Field((*field).to_owned()), Object::Key);
                Some((object, known.then(|| (*base).to_owned()), !indexed && known))
            }
            [name] if !indexed && is_identifier(name) => None,
            [.., "." | "->", field]
                if !place
                    .iter()
                    .any(|word| matches!(*word, "?" | "," | "+" | "-")) =>
            {
                Some((Object::Field((*field).to_owned()), None, false))
            }
            _ => Some((Object::Any, None, false)),
        }
    }
}

/// `range` without the casts and parentheses around it.
pub(super) fn uncast(tokens: &[Token], (mut start, mut end): (usize, usize)) -> (usize, usize) {
    while start < end && tokens[start].text == "(" {
        match matching(tokens, start, "(", ")") {
            Some(close) if close == end - 1 => {
                start += 1;
                end -= 1;
            }
            Some(close) if tokens[close - 1].text == "*" => start = close + 1,
            _ => break,
        }
    }
    (start, end)
}

/// Where the value assigned at `equals` ends.
pub(super) fn initializer_end(tokens: &[Token], equals: usize, limit: usize) -> usize {
    let mut depth = 0usize;
    for index in equals + 1..limit {
        match tokens[index].text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" if depth == 0 => return index,
            ")" | "]" | "}" => depth -= 1,
            "," | ";" if depth == 0 => return index,
            _ => {}
        }
    }
    limit
}

/// Whether C orders a call before one that starts after it and is not its
/// argument: a `;`, `&&`, `||`, `?`, `:` or a comma that separates neither
/// arguments nor initialisers stands between them.
pub(super) fn ordered(tokens: &[Token], start: usize, close: usize, next: usize) -> bool {
    let mut depth = 0isize;
    let mut lowest = 0isize;
    let mut found = false;
    for index in close + 1..next {
        match tokens[index].text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                if depth < lowest {
                    lowest = depth;
                    found = false;
                }
            }
            "&&" | "||" | "?" | ":" | ";" | "and" | "or" if depth == lowest => found = true,
            "," if depth == lowest => {
                let mut level = 0usize;
                let open = (start..index)
                    .rev()
                    .find(|at| match tokens[*at].text.as_str() {
                        ")" | "]" | "}" => {
                            level += 1;
                            false
                        }
                        "(" | "[" | "{" if level == 0 => true,
                        "(" | "[" | "{" => {
                            level -= 1;
                            false
                        }
                        _ => false,
                    });
                let separates = open.is_some_and(|open| {
                    let before = open
                        .checked_sub(1)
                        .map_or("", |at| tokens[at].text.as_str());
                    tokens[open].text != "("
                        || matches!(before, ")" | "]")
                        || (is_identifier(before) && !KEYWORDS.contains(&before))
                });
                found |= !separates;
            }
            _ => {}
        }
    }
    found
}

/// How the name at `index` is written there, if it is: `=` and where its value
/// starts, or in another way.
pub(super) fn write_of(tokens: &[Token], index: usize) -> Option<Option<usize>> {
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let (mut before, mut after) = (index, index + 1);
    while before > 0 && at(before - 1) == "(" && at(after) == ")" {
        before -= 1;
        after += 1;
    }
    let stepped = before > 0 && matches!(at(before - 1), "++" | "--");
    match at(after) {
        "=" => Some(Some(after + 1)),
        "+=" | "-=" | "*=" | "/=" | "|=" | "&=" | "^=" | "<<=" | ">>=" | "++" | "--" => Some(None),
        "%" if at(after + 1) == "=" => Some(None),
        _ => stepped.then_some(None),
    }
}

fn note<K: Ord>(map: &mut BTreeMap<K, String>, key: K, site: &str) {
    map.entry(key).or_insert_with(|| site.to_owned());
}

/// A call or spawn of functions of the program, with its arguments' tokens.
pub(super) struct Call {
    pub(super) name: usize,
    pub(super) close: usize,
    pub(super) callees: Vec<usize>,
    /// The callees run on a thread of their own, handed this argument.
    pub(super) spawned: Option<Option<(usize, usize)>>,
    pub(super) arguments: Vec<(usize, usize)>,
}

/// What a reader of the program's calls needs.
pub(super) type Program<'a> = (
    &'a [FileScan],
    &'a [Definition],
    &'a SyncTables,
    &'a Unseen<'a>,
);

/// The calls of `range` the program's bodies answer, inner ones first.
pub(super) fn program_calls(
    (scans, definitions, tables, unseen): Program<'_>,
    definition: usize,
    range: (usize, usize),
) -> Vec<Call> {
    let file = definitions[definition].file;
    let tokens = scans[file].tokens.as_slice();
    let mut calls: Vec<Call> = calls_in(tokens, range.0, range.1)
        .into_iter()
        .map(|(name, open, close)| {
            let text = tokens[name].text.as_str();
            let arguments = arguments(tokens, open, close);
            let spawn = tables.spawns.iter().find(|(spawn, ..)| *spawn == text);
            let (callees, spawned) = match spawn {
                Some((_, entry, _)) => {
                    let named = arguments.get(*entry).copied().unwrap_or((close, close));
                    let callees = (named.0..named.1)
                        .flat_map(|index| unseen.candidates(file, &tokens[index].text))
                        .copied()
                        .collect();
                    (callees, Some(arguments.get(entry + 1).copied()))
                }
                None => (unseen.candidates(file, text).to_vec(), None),
            };
            Call {
                name,
                close,
                callees,
                spawned,
                arguments,
            }
        })
        .collect();
    calls.sort_by_key(|call| call.close);
    calls
}

/// The calls that may run again, or that C runs in no fixed order.
pub(super) fn loose_calls(
    tokens: &[Token],
    range: (usize, usize),
    calls: &[Call],
    unseen: &Unseen<'_>,
) -> BTreeSet<usize> {
    calls
        .iter()
        .filter(|call| {
            may_repeat(tokens, range, call.name, unseen)
                || calls.iter().any(|other| {
                    let (first, second) = if other.name < call.name {
                        (other, *call)
                    } else {
                        (*call, other)
                    };
                    first.name != second.name
                        && first.close < second.name
                        && !ordered(tokens, range.0, first.close, second.name)
                })
        })
        .map(|call| call.name)
        .collect()
}

/// Whether a call stands where a macro of a read file, or a statement
/// expression, may run it more than once.
fn may_repeat(
    tokens: &[Token],
    (start, _): (usize, usize),
    name: usize,
    unseen: &Unseen<'_>,
) -> bool {
    (start..name).any(|index| {
        tokens[index].text == "("
            && matching(tokens, index, "(", ")").is_some_and(|close| name < close)
            && (tokens[index + 1].text == "{"
                || (index > start && unseen.macros.contains_key(&tokens[index - 1].text)))
    })
}

struct Reader<'a> {
    scans: &'a [FileScan],
    definitions: &'a [Definition],
    tables: &'a SyncTables,
    unseen: &'a Unseen<'a>,
    trees: &'a BTreeMap<usize, Result<Vec<Stmt>, String>>,
    /// Functions that destroy or use a condvar, or call one that does.
    relevant: BTreeSet<usize>,
    frames: BTreeMap<usize, Frame>,
    keys: BTreeSet<String>,
    effects: BTreeMap<usize, Effects>,
    /// What a call the reader does not follow may destroy.
    hidden: BTreeMap<Object, String>,
    /// Definition -> parameters and keys every path through it leaves made.
    makes: BTreeMap<usize, BTreeSet<(usize, String)>>,
    /// Definition -> per-return-value fresh initialised out-parameter / direct
    /// return summary.
    fresh_returns: BTreeMap<usize, Vec<ReturnEffect>>,
    /// When summarizing `fresh_returns`, collects each return path's outcome
    /// keyed by `Value`.
    collecting_returns: Option<CollectedReturns>,
    /// Definition -> the destroys no `init` in it follows, once
    /// [`Reader::makes`] is complete.
    leaves: Option<BTreeMap<usize, Destroys<usize>>>,
    /// What each function is entered with, once a caller was read.
    entries: BTreeMap<usize, State>,
    /// Functions whose entry changed.
    changed: BTreeSet<usize>,
    /// Functions that may make a call the reader does not follow, themselves,
    /// through a callee or on a thread they start.
    hides: BTreeSet<usize>,
    /// Functions that may make a non-deallocator unread call (for uses), with
    /// the call's site description.
    hides_uses: BTreeMap<usize, String>,
    /// Definition -> parameter positions that may escape inside it or its
    /// callees.
    escapes_param: BTreeMap<usize, BTreeSet<usize>>,
    /// Only the destroys the reader follows to a use count ([`read`]).
    followed: bool,
    /// Only what each function makes is asked for.
    summarising: bool,
    /// Name token of a use, by definition, with the destroy that may reach it.
    reached: BTreeMap<(usize, usize), String>,
}

/// The states that leave a statement.
#[derive(Default)]
struct Flow {
    normal: Option<State>,
    breaks: Option<State>,
    continues: Option<State>,
    returns: Option<State>,
}

impl State {
    /// The earlier destroy that may have been of the condvar `object` in
    /// `base`, if one may.
    fn destroyer(&self, frame: &Frame, object: &Object, base: Option<&str>) -> Option<&String> {
        if let (Object::Key(key), Some(base)) = (object, base)
            && self.made.contains(&(base.to_owned(), key.clone()))
        {
            return None;
        }
        self.destroyed
            .iter()
            .find(|((other, place), _)| {
                other.may_be(object) && !apart(frame, place.as_deref(), base)
            })
            .map(|(_, site)| site)
            .or_else(|| {
                self.escaped_destroyed
                    .as_ref()
                    .filter(|_| base.is_none_or(|name| !self.unescaped.contains(name)))
            })
            .or_else(|| self.running(object))
    }

    /// The destroy another thread may run of `object` at any time.
    fn running(&self, object: &Object) -> Option<&String> {
        self.elsewhere
            .iter()
            .find(|(other, _)| other.may_be(object))
            .map(|(_, site)| site)
    }

    /// Mark `name` (and any local object or pointer aliasing it) as escaped.
    fn escape(&mut self, name: &str) {
        let mut targets = BTreeSet::new();
        targets.insert(name.to_owned());
        if let Some(set) = self.aliases.get(name) {
            targets.extend(set.iter().cloned());
        }
        let mut to_remove = targets.clone();
        for (ptr, set) in &self.aliases {
            if !set.is_disjoint(&targets) {
                to_remove.insert(ptr.clone());
            }
        }
        for item in &to_remove {
            self.unescaped.remove(item);
        }
    }

    /// An unread call that can reach any escaped or non-local condvar.
    fn destroy_escaped(&mut self, site: &str) {
        self.made.retain(|(name, _)| self.unescaped.contains(name));
        self.inited
            .retain(|(name, _)| self.unescaped.contains(name));
        for outcome in self.results.values_mut().flatten() {
            outcome
                .fresh_made
                .retain(|(name, _)| self.unescaped.contains(name));
        }
        self.out_stored.clear();
        if self.escaped_destroyed.is_none() {
            self.escaped_destroyed = Some(site.to_owned());
        }
    }

    fn destroy(
        &mut self,
        frame: &Frame,
        object: Object,
        base: Option<String>,
        site: &str,
        followed: bool,
    ) {
        let apart_for = |name: &str| {
            apart(frame, base.as_deref(), Some(name))
                || (followed
                    && frame.objects.contains_key(name)
                    && self.unescaped.contains(name)
                    && base.as_deref().is_some_and(|other| {
                        other != name
                            && !self
                                .aliases
                                .get(other)
                                .is_some_and(|set| set.contains(name))
                    }))
        };
        self.made
            .retain(|(name, key)| !object.may_be(&Object::Key(key.clone())) || apart_for(name));
        self.inited
            .retain(|(name, key)| !object.may_be(&Object::Key(key.clone())) || apart_for(name));
        for outcome in self.results.values_mut().flatten() {
            outcome
                .fresh_made
                .retain(|(name, key)| !object.may_be(&Object::Key(key.clone())) || apart_for(name));
        }
        let base_is_local_obj = base
            .as_deref()
            .is_some_and(|name| frame.objects.contains_key(name));
        if !base_is_local_obj {
            for keys in self.out_stored.values_mut() {
                keys.retain(|key| !object.may_be(&Object::Key(key.clone())));
            }
            self.out_stored.retain(|_, keys| !keys.is_empty());
        }
        let base =
            base.filter(|name| frame.objects.contains_key(name) || frame.pointers.contains(name));
        note(&mut self.destroyed, (object, base), site);
    }

    /// `name` is about to name another object.
    fn rename(&mut self, name: &str) {
        self.made.retain(|(made, _)| made != name);
        self.inited.retain(|(inited, _)| inited != name);
        self.fresh.remove(name);
        self.consts.remove(name);
        self.results.remove(name);
        for outcome in self.results.values_mut().flatten() {
            outcome.fresh_made.retain(|(of, _)| of != name);
            outcome.undo_inited.retain(|(of, _)| of != name);
        }
        self.unescaped.remove(name);
        self.aliases.remove(name);
        let of_name = |(_, base): &(Object, Option<String>)| base.as_deref() == Some(name);
        let moved: Vec<_> = self
            .destroyed
            .iter()
            .filter(|(key, _)| of_name(key))
            .map(|((object, _), site)| (object.clone(), site.clone()))
            .collect();
        self.destroyed.retain(|key, _| !of_name(key));
        for (object, site) in moved {
            note(&mut self.destroyed, (object, None), &site);
        }
    }

    fn destroy_elsewhere(&mut self, object: Object, site: &str) {
        self.made
            .retain(|(_, key)| !object.may_be(&Object::Key(key.clone())));
        self.inited
            .retain(|(_, key)| !object.may_be(&Object::Key(key.clone())));
        for outcome in self.results.values_mut().flatten() {
            outcome
                .fresh_made
                .retain(|(_, key)| !object.may_be(&Object::Key(key.clone())));
        }
        for keys in self.out_stored.values_mut() {
            keys.retain(|key| !object.may_be(&Object::Key(key.clone())));
        }
        self.out_stored.retain(|_, keys| !keys.is_empty());
        note(&mut self.elsewhere, object, site);
    }

    /// Only the outcomes `admits` accepts remain for `result`; if every
    /// surviving outcome agrees a fresh initialised object was stored or
    /// returned, record it as made; if every surviving outcome agrees an
    /// `init` failed, undo its `inited` mark.
    fn settle(&mut self, result: &str, admits_fn: impl Fn(Value) -> bool) {
        let Some(outcomes) = self.results.get(result) else {
            return;
        };
        let left: Vec<Outcome> = outcomes
            .iter()
            .filter(|outcome| admits_fn(outcome.value))
            .cloned()
            .collect();
        let Some(first) = left.first() else {
            return;
        };
        let fresh_made: Vec<(String, String)> = first
            .fresh_made
            .iter()
            .filter(|place| {
                left.iter()
                    .all(|outcome| outcome.fresh_made.contains(*place))
            })
            .cloned()
            .collect();
        let undo_inited: Vec<(String, String)> = first
            .undo_inited
            .iter()
            .filter(|place| {
                left.iter()
                    .all(|outcome| outcome.undo_inited.contains(*place))
            })
            .cloned()
            .collect();
        for (name, key) in fresh_made {
            if name != RETURNED && self.running(&Object::Key(key.clone())).is_none() {
                self.destroyed
                    .remove(&(Object::Key(key.clone()), Some(name.clone())));
                self.made.insert((name.clone(), key.clone()));
                self.inited.insert((name.clone(), key));
                self.fresh.insert(name);
            }
        }
        for place in undo_inited {
            self.inited.remove(&place);
        }
        self.results.insert(result.to_owned(), left);
    }

    /// Both paths: what either may have destroyed, and what is made on each.
    fn join(&mut self, other: &Self, frame: &Frame) {
        let made = self
            .made
            .union(&other.made)
            .filter(|(name, key)| {
                let object = Object::Key(key.clone());
                self.destroyer(frame, &object, Some(name)).is_none()
                    && other.destroyer(frame, &object, Some(name)).is_none()
            })
            .cloned()
            .collect();
        self.made = made;
        self.fresh.retain(|name| other.fresh.contains(name));
        self.inited.retain(|pair| other.inited.contains(pair));
        self.out_stored.retain(|pos, keys| {
            let Some(other_keys) = other.out_stored.get(pos) else {
                return false;
            };
            keys.retain(|k| other_keys.contains(k));
            !keys.is_empty()
        });
        self.consts
            .retain(|name, val| other.consts.get(name) == Some(val));
        let results = std::mem::take(&mut self.results);
        let names: BTreeSet<&String> = results.keys().chain(other.results.keys()).collect();
        for name in names {
            let mut all: BTreeSet<Outcome> = BTreeSet::new();
            for side in [results.get(name), other.results.get(name)] {
                match side {
                    Some(outcomes) => all.extend(outcomes.iter().cloned()),
                    None => {
                        all.insert(Outcome {
                            value: Value::Any,
                            fresh_made: BTreeSet::new(),
                            undo_inited: BTreeSet::new(),
                        });
                    }
                }
            }
            self.results.insert(name.clone(), all.into_iter().collect());
        }
        self.hid &= other.hid;
        self.unescaped.retain(|name| other.unescaped.contains(name));
        for (ptr, targets) in &other.aliases {
            self.aliases
                .entry(ptr.clone())
                .or_default()
                .extend(targets.iter().cloned());
        }
        if self.escaped_destroyed.is_none() {
            self.escaped_destroyed = other.escaped_destroyed.clone();
        }
        for (key, site) in &other.destroyed {
            note(&mut self.destroyed, key.clone(), site);
        }
        for (key, site) in &other.elsewhere {
            note(&mut self.elsewhere, key.clone(), site);
        }
    }
}

/// Two different objects one function declares.
fn apart(frame: &Frame, left: Option<&str>, right: Option<&str>) -> bool {
    matches!((left, right), (Some(a), Some(b))
        if a != b && frame.objects.contains_key(a) && frame.objects.contains_key(b))
}

fn join(frame: &Frame, left: Option<State>, right: Option<State>) -> Option<State> {
    match (left, right) {
        (None, state) | (state, None) => state,
        (Some(mut left), Some(right)) => {
            left.join(&right, frame);
            Some(left)
        }
    }
}

impl<'a> Reader<'a> {
    fn tokens(&self, definition: usize) -> &'a [Token] {
        &self.scans[self.definitions[definition].file].tokens
    }

    fn at(&self, definition: usize, index: usize) -> String {
        let scan = &self.scans[self.definitions[definition].file];
        format!("{}:{}", scan.path, scan.tokens[index].line)
    }

    /// Code a body includes is not read: it may destroy any condvar.
    fn included(&self, definition: usize) -> Option<String> {
        self.unseen.included_code(definition)?;
        let body = self.definitions[definition].body.0;
        let site = self.at(definition, body);
        Some(format!("the code included in the body at {site}"))
    }

    fn calls(&self, definition: usize, range: (usize, usize)) -> Vec<Call> {
        program_calls(
            (self.scans, self.definitions, self.tables, self.unseen),
            definition,
            range,
        )
    }

    /// What a call hands a function that is not read: the objects it may
    /// destroy through its arguments.
    fn handed(&self, definition: usize, call: &Call) -> Vec<(Object, Option<String>)> {
        let tokens = self.tokens(definition);
        let text = tokens[call.name].text.as_str();
        let unread_spawn = self.followed && call.spawned.is_some() && call.callees.is_empty();
        if !unread_spawn
            && (!call.callees.is_empty()
                || self.unseen.has_role(text)
                || (self.followed && self.tables.deallocators.contains(&text)))
        {
            return Vec::new();
        }
        let frame = &self.frames[&definition];
        let args: Vec<(usize, usize)> = if unread_spawn {
            call.spawned.flatten().into_iter().collect()
        } else {
            call.arguments.clone()
        };
        let mut out = Vec::new();
        for range in &args {
            let range = uncast(tokens, *range);
            let words = texts(tokens, range);
            match words.as_slice() {
                [name] | ["&", name] if frame.types.contains_key(*name) => {
                    let tag = frame.types[*name].clone();
                    out.push((Object::Struct(tag), Some((*name).to_owned())));
                }
                [name] if frame.untyped.contains(*name) => {
                    out.push((Object::Any, Some((*name).to_owned())));
                }
                ["&", _, _, ..] => {
                    out.extend(
                        frame
                            .condvar(tokens, range)
                            .map(|(object, base, _)| (object, base)),
                    );
                }
                _ => {}
            }
        }
        out.retain(|(object, _)| {
            self.keys
                .iter()
                .any(|key| object.may_be(&Object::Key(key.clone())))
        });
        out
    }

    /// Whether `range` contains a non-deallocator unread call, indirect call,
    /// statement expression, or non-inert macro; returns `(site, local_scope)`
    /// where `local_scope` is true if the construct can directly name local
    /// variables of `definition` (a macro or statement expression).
    fn unseen_use_site(
        &self,
        definition: usize,
        range: (usize, usize),
        calls: &[Call],
    ) -> Option<(String, bool)> {
        let tokens = self.tokens(definition);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        for index in range.0..range.1 {
            let text = at(index);
            let before = index.checked_sub(1).map_or("", at);
            let after = at(index + 1);
            if text == "(" && after == "{" {
                return Some((
                    format!("the statement expression at {}", self.at(definition, index)),
                    true,
                ));
            }
            if is_identifier(text)
                && !KEYWORDS.contains(&text)
                && let Some(reading) = self.unseen.macros.get(text)
                && (!reading.inert || self.unseen.has_role(text))
            {
                return Some((
                    format!("the macro `{text}` at {}", self.at(definition, index)),
                    true,
                ));
            }
            if text == "("
                && index > range.0
                && (before == "]" || (before == ")" && !unseen::is_cast(tokens, range.0, index)))
            {
                return Some((format!("the call at {}", self.at(definition, index)), false));
            }
            if is_identifier(text)
                && !KEYWORDS.contains(&text)
                && after == "("
                && (matches!(before, "." | "->") || self.unseen.is_value(definition, text))
            {
                return Some((format!("the call at {}", self.at(definition, index)), false));
            }
        }
        for call in calls {
            let text = tokens[call.name].text.as_str();
            if call.spawned.is_some() && call.callees.is_empty() {
                return Some((
                    format!("the call at {}", self.at(definition, call.name)),
                    false,
                ));
            }
            if call.callees.is_empty()
                && !self.unseen.has_role(text)
                && !self.tables.deallocators.contains(&text)
            {
                return Some((
                    format!("the call at {}", self.at(definition, call.name)),
                    false,
                ));
            }
        }
        None
    }

    /// Names in `frame.objects` or `frame.pointers` whose address escapes in
    /// `range`.
    fn escaped_names(
        &self,
        definition: usize,
        range: (usize, usize),
        calls: &[Call],
        frame: &Frame,
    ) -> Vec<String> {
        let tokens = self.tokens(definition);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        let mut safe = BTreeSet::new();
        for call in calls {
            let text = tokens[call.name].text.as_str();
            if call.spawned.is_none()
                && (self.unseen.has_role(text) || self.tables.deallocators.contains(&text))
            {
                for arg in &call.arguments {
                    if let Some(tok) = safe_arg_token(tokens, *arg) {
                        safe.insert(tok);
                    }
                }
            } else if call.spawned.is_none() && !call.callees.is_empty() {
                for (pos, arg) in call.arguments.iter().enumerate() {
                    let callee_escapes = call.callees.iter().any(|callee| {
                        self.escapes_param
                            .get(callee)
                            .is_some_and(|set| set.contains(&pos))
                    });
                    if !callee_escapes && let Some(tok) = safe_arg_token(tokens, *arg) {
                        safe.insert(tok);
                    }
                }
            } else if call.spawned.is_some()
                && !call.callees.is_empty()
                && let Some(arg) = call.spawned.flatten()
            {
                let callee_escapes = call.callees.iter().any(|callee| {
                    self.escapes_param
                        .get(callee)
                        .is_some_and(|set| set.contains(&0))
                });
                if !callee_escapes && let Some(tok) = safe_arg_token(tokens, arg) {
                    safe.insert(tok);
                }
            }
        }
        // `p = &b` or `p = q` into a tracked local pointer does not escape.
        for index in range.0..range.1 {
            if frame.pointers.contains(at(index))
                && let Some(Some(value)) = write_of(tokens, index)
                && (index == range.0 || at(index - 1) != "*" || frame.declared.contains(&index))
            {
                let val_range = (value, initializer_end(tokens, value - 1, range.1));
                if frame.pointed(tokens, val_range).is_some() {
                    safe.insert(uncast(tokens, val_range).1 - 1);
                }
            }
        }
        let mut out = Vec::new();
        for index in range.0..range.1 {
            let name = at(index);
            if !is_identifier(name)
                || (index > range.0 && matches!(at(index - 1), "." | "->"))
                || frame.declared.contains(&index)
                || safe.contains(&index)
                || in_unevaluated(tokens, range.0, index)
            {
                continue;
            }
            if write_of(tokens, index).is_some() && (index == range.0 || at(index - 1) != "*") {
                continue;
            }
            if frame.objects.contains_key(name) {
                let mut before = index;
                while before > range.0 && at(before - 1) == "(" {
                    before -= 1;
                }
                if before > range.0 && at(before - 1) == "&" {
                    out.push(name.to_owned());
                }
            } else if frame.pointers.contains(name) {
                let mut before = index;
                while before > range.0 && at(before - 1) == "(" {
                    before -= 1;
                }
                let addr_taken = before > range.0 && at(before - 1) == "&";
                let deref = !addr_taken
                    && (matches!(at(index + 1), "->" | "[")
                        || (before > range.0 && at(before - 1) == "*"));
                let void_cast = index >= range.0 + 3
                    && at(index - 1) == ")"
                    && at(index - 2) == "void"
                    && at(index - 3) == "(";
                let compared = matches!(at(index + 1), "==" | "!=" | "&&" | "||")
                    || (index > range.0
                        && matches!(at(index - 1), "!" | "==" | "!=" | "&&" | "||"))
                    || (index >= range.0 + 2
                        && at(index - 1) == "("
                        && at(index + 1) == ")"
                        && matches!(at(index - 2), "if" | "while"))
                    || uncast(tokens, range) == (index, index + 1);
                if !deref && !void_cast && !compared {
                    out.push(name.to_owned());
                }
            }
        }
        out
    }

    /// The callee's destroys as its caller names them.
    fn translated(
        &self,
        definition: usize,
        call: &Call,
        destroys: &Destroys<usize>,
    ) -> Vec<(Object, Option<String>, String)> {
        let tokens = self.tokens(definition);
        let frame = &self.frames[&definition];
        let argument = |position: usize| match &call.spawned {
            None => call.arguments.get(position).copied(),
            Some(handed) => handed.filter(|_| position == 0),
        };
        destroys
            .iter()
            .filter_map(|((object, place), site)| {
                if let Object::Parameter(position) = object {
                    let Some(range) = argument(*position) else {
                        return Some((Object::Any, None, site.clone()));
                    };
                    let (object, base, _) = frame.condvar(tokens, range)?;
                    return Some((object, base, site.clone()));
                }
                let base = place
                    .and_then(argument)
                    .and_then(|range| frame.pointed(tokens, range))
                    .map(|(name, _)| name);
                Some((object.clone(), base, site.clone()))
            })
            .collect()
    }

    /// The least fixed point of what each function may destroy.
    fn close_effects(&mut self, callers: &BTreeMap<usize, BTreeSet<usize>>) {
        let mut work = self.relevant.clone();
        while let Some(id) = work.pop_first() {
            let found = self.effects_of(id);
            if self.effects.get(&id) != Some(&found) {
                self.effects.insert(id, found);
                work.extend(callers.get(&id).into_iter().flatten().copied());
            }
        }
    }

    fn effects_of(&self, id: usize) -> Effects {
        let mut effects = self.effects.get(&id).cloned().unwrap_or_default();
        let frame = &self.frames[&id];
        let tokens = self.tokens(id);
        let mut own = |object: Object, base: Option<String>, site: &str| {
            // An object the function declares ends with it.
            if base
                .as_ref()
                .is_some_and(|name| frame.objects.contains_key(name))
            {
                return;
            }
            let place = base.and_then(|name| frame.parameters.get(&name).copied());
            note(&mut effects.own, (object, place), site);
        };
        if let Some(site) = self.included(id) {
            own(Object::Any, None, &site);
        }
        let mut elsewhere = BTreeMap::new();
        for call in self.calls(id, self.definitions[id].body) {
            let site = self.at(id, call.name);
            if tokens[call.name].text == self.tables.roles.cond_destroy
                && let Some((object, base, _)) = call
                    .arguments
                    .first()
                    .map_or(Some((Object::Any, None, false)), |range| {
                        frame.condvar(tokens, *range)
                    })
            {
                own(object, base, &site);
            }
            for (object, base) in self.handed(id, &call) {
                own(object, base, &format!("the call at {site}"));
            }
            for callee in &call.callees {
                let Some(inner) = self.effects.get(callee) else {
                    continue;
                };
                for (object, base, site) in self.translated(id, &call, &inner.own) {
                    if call.spawned.is_some() {
                        let object = match object {
                            Object::Parameter(_) => Object::Any,
                            object => object,
                        };
                        note(&mut elsewhere, object, &site);
                    } else {
                        own(object, base, &site);
                    }
                }
                for (object, site) in &inner.elsewhere {
                    note(&mut elsewhere, object.clone(), site);
                }
            }
        }
        // A destroy on a thread is decided there for the uses beside it.
        for (object, site) in elsewhere.into_iter().filter(|_| !self.followed) {
            note(&mut effects.elsewhere, object, &site);
        }
        effects
    }

    /// A state in which every destroy of `from` may have run.
    fn after(&self, from: impl IntoIterator<Item = usize>) -> State {
        let mut state = State::default();
        for id in from {
            let Some(effects) = self.effects.get(&id) else {
                continue;
            };
            for ((object, _), site) in &effects.own {
                let object = match object {
                    Object::Parameter(_) => Object::Any,
                    object => object.clone(),
                };
                note(&mut state.destroyed, (object, None), site);
            }
            for (object, site) in &effects.elsewhere {
                note(&mut state.destroyed, (object.clone(), None), site);
            }
        }
        state
    }

    /// An entry of `id`: the objects it declares are not destroyed yet.
    fn enter(&mut self, id: usize, mut state: State) {
        let frame = &self.frames[&id];
        for name in frame.objects.keys() {
            for key in &self.keys {
                state.made.insert((name.clone(), key.clone()));
            }
            if self.followed {
                state.unescaped.insert(name.clone());
            }
        }
        match self.entries.get_mut(&id) {
            Some(entry) => {
                let before = entry.clone();
                entry.join(&state, frame);
                if *entry != before {
                    self.changed.insert(id);
                }
            }
            None => {
                self.entries.insert(id, state);
                self.changed.insert(id);
            }
        }
    }

    /// The state a call enters its callee with.
    fn handed_down(&self, definition: usize, call: &Call, callee: usize, state: &State) -> State {
        let tokens = self.tokens(definition);
        let frame = &self.frames[&definition];
        let mut inner = State {
            elsewhere: state.elsewhere.clone(),
            hid: state.hid,
            escaped_destroyed: state.escaped_destroyed.clone(),
            ..State::default()
        };
        for ((object, _), site) in &state.destroyed {
            note(&mut inner.destroyed, (object.clone(), None), site);
        }
        let arguments: Vec<Option<(usize, usize)>> = match call.spawned {
            Some(handed) => vec![handed],
            None => call.arguments.iter().copied().map(Some).collect(),
        };
        for (range, (parameter, _)) in arguments
            .into_iter()
            .zip(&self.definitions[callee].parameters)
        {
            let Some((name, _)) = range.and_then(|range| frame.pointed(tokens, range)) else {
                continue;
            };
            if !self.frames[&callee].pointers.contains(parameter) {
                continue;
            }
            for key in &self.keys {
                let object = Object::Key(key.clone());
                if state.destroyer(frame, &object, Some(&name)).is_none() {
                    inner.made.insert((parameter.clone(), key.clone()));
                }
            }
            if self.followed && state.unescaped.contains(&name) {
                inner.unescaped.insert(parameter.clone());
            }
        }
        inner
    }

    /// A call the reader does not follow, somewhere in the expression.
    fn hide(&self, definition: usize, state: &mut State) {
        if state.hid {
            return;
        }
        state.hid = true;
        let frame = &self.frames[&definition];
        for (object, site) in &self.hidden {
            state.destroy(frame, object.clone(), None, site, false);
            state.destroy_elsewhere(object.clone(), site);
        }
    }

    fn uses(
        &mut self,
        (definition, name): (usize, usize),
        range: Option<&(usize, usize)>,
        state: &State,
    ) {
        let frame = &self.frames[&definition];
        let found = range.map_or(Some((Object::Any, None, false)), |range| {
            frame.condvar(self.tokens(definition), *range)
        });
        if let Some((object, base, single)) = found
            && let Some(site) = state.destroyer(
                frame,
                &object,
                base.as_deref().filter(|_| {
                    single || {
                        base.as_ref()
                            .is_some_and(|base| frame.objects.contains_key(base))
                    }
                }),
            )
        {
            let site = site.clone();
            self.reached.entry((definition, name)).or_insert(site);
        }
    }

    fn expression(
        &mut self,
        definition: usize,
        range: (usize, usize),
        mut state: State,
    ) -> Option<State> {
        let tokens = self.tokens(definition);
        let raw = calls_in(tokens, range.0, range.1);
        let skipped = evaluated::may_be_skipped(tokens, range, &raw, &self.unseen.macros);
        let calls = self.calls(definition, range);
        let unseen = self.unseen.own.contains_key(&definition)
            && self.unseen.start_in(definition, range).is_some();
        let unseen_use = self
            .followed
            .then(|| self.unseen_use_site(definition, range, &calls))
            .flatten();
        if self.followed {
            let escaped = self.escaped_names(definition, range, &calls, &self.frames[&definition]);
            for name in escaped {
                state.escape(&name);
            }
        }
        if unseen {
            self.hide(definition, &mut state);
        }
        if let Some((ref site, local_scope)) = unseen_use {
            if local_scope {
                state.destroy(&self.frames[&definition], Object::Any, None, site, false);
            } else {
                state.destroy_escaped(site);
            }
        }
        // What runs again, and what C runs in no fixed order: its destroys may
        // come first, and its inits last.
        let loose = loose_calls(tokens, range, &calls, self.unseen);
        for call in &calls {
            if loose.contains(&call.name) {
                self.destroys(definition, call, &mut state);
            }
        }
        let renamed: BTreeSet<&str> = (range.0..range.1)
            .filter(|index| write_of(tokens, *index).is_some())
            .map(|index| tokens[index].text.as_str())
            .collect();
        let mut live = true;
        for call in &calls {
            let text = tokens[call.name].text.as_str();
            let roles = &self.tables.roles;
            let sure = !skipped.contains(&call.name)
                && !loose.contains(&call.name)
                && !self.unseen.macros.contains_key(text);
            if self.is_use(text) {
                self.uses((definition, call.name), call.arguments.first(), &state);
            }
            for callee in &call.callees {
                if self.relevant.contains(callee) && !self.summarising {
                    let inner = self.handed_down(definition, call, *callee, &state);
                    self.enter(*callee, inner);
                }
            }
            self.destroys(definition, call, &mut state);
            let frame = &self.frames[&definition];
            let mut made = BTreeSet::new();
            let mut inited = BTreeSet::new();
            if sure
                && text == roles.cond_init
                && let Some((Object::Key(key), Some(base), true)) = call
                    .arguments
                    .first()
                    .and_then(|range| frame.condvar(tokens, *range))
            {
                made.insert((base.clone(), key.clone()));
                inited.insert((base.clone(), key.clone()));
                state.results.insert(
                    format!("@{}", call.name),
                    vec![
                        Outcome {
                            value: Value::Is(0),
                            fresh_made: BTreeSet::new(),
                            undo_inited: BTreeSet::new(),
                        },
                        Outcome {
                            value: Value::NotZero,
                            fresh_made: BTreeSet::new(),
                            undo_inited: BTreeSet::from([(base, key)]),
                        },
                    ],
                );
            }
            // Passing `&p` for a tracked pointer `p` may overwrite `p`.
            let out_targets: Vec<Option<String>> = call
                .arguments
                .iter()
                .map(|arg| out_arg_target(tokens, *arg, frame).map(str::to_owned))
                .collect();
            for target in out_targets.iter().flatten() {
                state.rename(target);
            }
            if sure
                && call.spawned.is_none()
                && let [callee] = call.callees[..]
            {
                for (position, key) in self.makes.get(&callee).into_iter().flatten() {
                    if let Some((name, _)) = call
                        .arguments
                        .get(*position)
                        .and_then(|range| frame.pointed(tokens, *range))
                    {
                        made.insert((name.clone(), key.clone()));
                        inited.insert((name, key.clone()));
                    }
                }
                if let Some(effects) = self.fresh_returns.get(&callee)
                    && !effects.is_empty()
                {
                    let outcomes: Vec<Outcome> = effects
                        .iter()
                        .map(|effect| {
                            let mut fresh_made = BTreeSet::new();
                            for (pos, keys) in &effect.out_fresh {
                                if let Some(Some(target)) = out_targets.get(*pos) {
                                    for key in keys {
                                        if state.running(&Object::Key(key.clone())).is_none() {
                                            fresh_made.insert((target.clone(), key.clone()));
                                        }
                                    }
                                }
                            }
                            for key in &effect.ret_fresh {
                                if state.running(&Object::Key(key.clone())).is_none() {
                                    fresh_made.insert((RETURNED.to_owned(), key.clone()));
                                }
                            }
                            Outcome {
                                value: effect.value,
                                fresh_made,
                                undo_inited: BTreeSet::new(),
                            }
                        })
                        .collect();
                    if let Some(first) = outcomes.first() {
                        for (target, key) in &first.fresh_made {
                            if target != RETURNED
                                && outcomes
                                    .iter()
                                    .all(|o| o.fresh_made.contains(&(target.clone(), key.clone())))
                            {
                                made.insert((target.clone(), key.clone()));
                                inited.insert((target.clone(), key.clone()));
                                state.fresh.insert(target.clone());
                            }
                        }
                    }
                    state.results.insert(format!("@{}", call.name), outcomes);
                }
            }
            made.retain(|(_, key)| state.running(&Object::Key(key.clone())).is_none());
            inited.retain(|(_, key)| state.running(&Object::Key(key.clone())).is_none());
            for (name, key) in &made {
                // The object `name` was destroyed as, unless the expression
                // changes `name` too.
                if !renamed.contains(name.as_str()) {
                    let destroyed = (Object::Key(key.clone()), Some(name.clone()));
                    state.destroyed.remove(&destroyed);
                }
            }
            state.made.extend(made);
            state.inited.extend(inited);
            live &= !(sure && self.tables.exits.contains(&text));
        }
        if unseen {
            self.hide(definition, &mut state);
        }
        if let Some((ref site, local_scope)) = unseen_use {
            if local_scope {
                state.destroy(&self.frames[&definition], Object::Any, None, site, false);
            } else {
                state.destroy_escaped(site);
            }
        }
        self.assignments(definition, range, &mut state);
        live.then_some(state)
    }

    /// Whether a condvar must exist for the call.
    fn is_use(&self, name: &str) -> bool {
        let roles = &self.tables.roles;
        [
            roles.wait.as_str(),
            &roles.timed_wait,
            &roles.signal,
            &roles.cond_destroy,
            self.tables.broadcast,
        ]
        .contains(&name)
    }

    /// Everything a call may destroy, itself and through what it runs.
    fn destroys(&self, definition: usize, call: &Call, state: &mut State) {
        let tokens = self.tokens(definition);
        let frame = &self.frames[&definition];
        let site = self.at(definition, call.name);
        if tokens[call.name].text == self.tables.roles.cond_destroy {
            let found = call
                .arguments
                .first()
                .map_or(Some((Object::Any, None, false)), |range| {
                    frame.condvar(tokens, *range)
                });
            if let Some((object, base, _)) = found {
                state.destroy(frame, object, base, &site, self.followed);
            }
        }
        for (object, base) in self.handed(definition, call) {
            if self.followed
                && let Some(ref name) = base
            {
                state.escape(name);
            }
            state.destroy(
                frame,
                object,
                base,
                &format!("the call at {site}"),
                self.followed,
            );
        }
        if call.spawned.is_some() && call.callees.is_empty() {
            for (object, site) in &self.hidden {
                state.destroy_elsewhere(object.clone(), site);
            }
        }
        for callee in &call.callees {
            if self.hides.contains(callee) {
                self.hide(definition, state);
            }
            if self.followed
                && let Some(unseen_site) = self.hides_uses.get(callee)
            {
                state.destroy_escaped(unseen_site);
            }
            let Some(effects) = self.effects.get(callee) else {
                continue;
            };
            let left = match &self.leaves {
                Some(leaves) if call.spawned.is_none() => leaves.get(callee),
                _ => Some(&effects.own),
            };
            for (object, base, site) in left
                .map(|left| self.translated(definition, call, left))
                .unwrap_or_default()
            {
                if call.spawned.is_none() {
                    state.destroy(frame, object, base, &site, self.followed);
                } else if !self.followed {
                    state.destroy_elsewhere(object, &site);
                }
            }
            for (object, site) in &effects.elsewhere {
                state.destroy_elsewhere(object.clone(), site);
            }
        }
    }

    /// A pointer that changes names another object; an object written as a
    /// whole holds no condvar an `init` left.
    fn assignments(&self, definition: usize, range: (usize, usize), state: &mut State) {
        let tokens = self.tokens(definition);
        let frame = &self.frames[&definition];
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        for index in range.0..range.1 {
            let name = at(index);
            if !is_identifier(name) || (index > 0 && matches!(at(index - 1), "." | "->")) {
                continue;
            }
            // `*p = …` and `p[i] = …` write a whole object, and `o = …` too.
            let element = (at(index + 1) == "[")
                .then(|| matching(tokens, index + 1, "[", "]"))
                .flatten()
                .is_some_and(|close| at(close + 1) == "=");
            let write = write_of(tokens, index);
            let declared = frame.declared.contains(&index);
            let mut lhs_start = index;
            while lhs_start > range.0 && at(lhs_start - 1) == "(" {
                lhs_start -= 1;
            }
            let pointee =
                !declared && lhs_start > range.0 && at(lhs_start - 1) == "*" && write.is_some();
            let double_ptr = frame.double_pointers.contains(name);
            let whole = if declared {
                // `struct box b = {…}` holds no copy of a condvar.
                frame.objects.contains_key(name)
                    && write.flatten().is_some_and(|value| at(value) != "{")
            } else {
                element
                    || (pointee && !double_ptr)
                    || (write.is_some() && frame.objects.contains_key(name))
            };
            if whole
                && !self.followed
                && let Some(tag) = frame.types.get(name)
            {
                let site = format!("the copy at {}", self.at(definition, index));
                let object = Object::Struct(tag.clone());
                state.destroy(frame, object, Some(name.to_owned()), &site, self.followed);
            }
            // Store into `*out_param = rt;` (single dereference of a double-pointer parameter).
            if pointee && double_ptr {
                if let Some(&param_pos) = frame.parameters.get(name) {
                    let single_deref = (lhs_start < range.0 + 2 || at(lhs_start - 2) != "*")
                        && texts(tokens, (range.0, lhs_start - 1))
                            .iter()
                            .all(|w| *w == "(");
                    let stored_keys = write
                        .flatten()
                        .filter(|&value| {
                            single_deref && initializer_end(tokens, value - 1, range.1) == range.1
                        })
                        .and_then(|value| {
                            let rhs = uncast(tokens, (value, range.1));
                            let rhs_words = texts(tokens, rhs);
                            let [src] = rhs_words.as_slice() else {
                                return None;
                            };
                            if !state.fresh.contains(*src) {
                                return None;
                            }
                            let keys: BTreeSet<String> = self
                                .keys
                                .iter()
                                .filter(|key| {
                                    state.inited.contains(&((*src).to_owned(), (*key).clone()))
                                        && state
                                            .destroyer(
                                                frame,
                                                &Object::Key((*key).clone()),
                                                Some(src),
                                            )
                                            .is_none()
                                        && state.running(&Object::Key((*key).clone())).is_none()
                                })
                                .cloned()
                                .collect();
                            (!keys.is_empty()).then_some(keys)
                        });
                    match stored_keys {
                        Some(keys) => {
                            state.out_stored.insert(param_pos, keys);
                        }
                        None => {
                            state.out_stored.remove(&param_pos);
                        }
                    }
                }
                continue;
            }
            if write.is_none() {
                continue;
            }
            // Scalar local assignment: track return-code outcomes and constants.
            if !frame.pointers.contains(name) {
                if !pointee && !element && !frame.objects.contains_key(name) {
                    state.results.remove(name);
                    state.consts.remove(name);
                    if !frame.taken.contains(name)
                        && let Some(value) = write.flatten()
                    {
                        let value_end = initializer_end(tokens, value - 1, range.1);
                        let rhs = uncast(tokens, (value, value_end));
                        if rhs.0 + 1 < rhs.1
                            && matching(tokens, rhs.0 + 1, "(", ")") == Some(rhs.1 - 1)
                        {
                            if let Some(outcomes) =
                                state.results.get(&format!("@{}", rhs.0)).cloned()
                            {
                                state.results.insert(name.to_owned(), outcomes);
                            }
                        } else if value_end == range.1 {
                            let words = texts(tokens, rhs);
                            if let Some(c) = constant(&words) {
                                state.consts.insert(name.to_owned(), Value::Is(c));
                            } else if let [src] = words.as_slice() {
                                if let Some(&v) = state.consts.get(*src) {
                                    state.consts.insert(name.to_owned(), v);
                                }
                                if let Some(outcomes) = state.results.get(*src).cloned() {
                                    state.results.insert(name.to_owned(), outcomes);
                                }
                            }
                        }
                    }
                }
                continue;
            }
            if pointee {
                continue;
            }
            let value = match write.flatten() {
                // `NAME = VALUE` or `TYPE *NAME = VALUE`, or `(NAME = CALL(...))`.
                Some(value) => {
                    let value_end = initializer_end(tokens, value - 1, range.1);
                    let rhs = uncast(tokens, (value, value_end));
                    let is_call = rhs.0 + 1 < rhs.1
                        && matching(tokens, rhs.0 + 1, "(", ")") == Some(rhs.1 - 1);
                    let plain_lhs = texts(tokens, (range.0, index))
                        .iter()
                        .all(|word| *word == "*" || is_identifier(word));
                    if (value_end == range.1 && plain_lhs)
                        || (is_call
                            && texts(tokens, (range.0, index))
                                .iter()
                                .all(|word| *word == "("))
                    {
                        Some(rhs)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let fresh = value.is_some_and(|(start, end)| {
                self.tables.allocators.contains(&at(start))
                    && !self.unseen.macros.contains_key(at(start))
                    && matching(tokens, start + 1, "(", ")") == Some(end - 1)
            });
            let direct_call = value.and_then(|(start, end)| {
                (start + 1 < end && matching(tokens, start + 1, "(", ")") == Some(end - 1))
                    .then_some(start)
            });
            let call_outcomes = direct_call
                .and_then(|tok| state.results.get(&format!("@{tok}")).cloned())
                .map(|outcomes| {
                    outcomes
                        .into_iter()
                        .map(|mut o| {
                            let mut rebound = BTreeSet::new();
                            for (target, key) in o.fresh_made {
                                if target == RETURNED {
                                    rebound.insert((name.to_owned(), key));
                                } else {
                                    rebound.insert((target, key));
                                }
                            }
                            o.fresh_made = rebound;
                            o
                        })
                        .collect::<Vec<_>>()
                });
            let call_all_keys: BTreeSet<String> = call_outcomes
                .as_ref()
                .and_then(|outcomes| {
                    let first = outcomes.first()?;
                    let keys: BTreeSet<String> = first
                        .fresh_made
                        .iter()
                        .filter(|(target, key)| {
                            target == name
                                && state.running(&Object::Key(key.clone())).is_none()
                                && outcomes
                                    .iter()
                                    .all(|o| o.fresh_made.contains(&(name.to_owned(), key.clone())))
                        })
                        .map(|(_, key)| key.clone())
                        .collect();
                    Some(keys)
                })
                .unwrap_or_default();
            let source = value.and_then(|value| frame.pointed(tokens, value));
            let mut made: Vec<(String, String)> = self
                .keys
                .iter()
                .filter(|key| {
                    let object = Object::Key((*key).clone());
                    match &source {
                        Some((source, _)) => {
                            state.destroyer(frame, &object, Some(source)).is_none()
                        }
                        None => fresh && state.running(&object).is_none(),
                    }
                })
                .map(|key| (name.to_owned(), key.clone()))
                .collect();
            let mut inited_keys: Vec<(String, String)> = match &source {
                Some((src, _)) => self
                    .keys
                    .iter()
                    .filter(|key| state.inited.contains(&(src.clone(), (*key).clone())))
                    .map(|key| (name.to_owned(), key.clone()))
                    .collect(),
                None => Vec::new(),
            };
            for key in &call_all_keys {
                made.push((name.to_owned(), key.clone()));
                inited_keys.push((name.to_owned(), key.clone()));
            }
            let is_fresh = match &source {
                Some((src, _)) => state.fresh.contains(src),
                None => fresh || !call_all_keys.is_empty(),
            };
            let source_unescaped = match &source {
                Some((source, _)) => state.unescaped.contains(source),
                None => fresh,
            };
            let source_aliases: Option<BTreeSet<String>> = match &source {
                Some((source, true)) => Some(BTreeSet::from([source.clone()])),
                Some((source, false)) => state.aliases.get(source).cloned(),
                None if fresh => Some(BTreeSet::from([name.to_owned()])),
                None => None,
            };
            state.rename(name);
            state.made.extend(made);
            state.inited.extend(inited_keys);
            if is_fresh {
                state.fresh.insert(name.to_owned());
            }
            if let Some(outcomes) = call_outcomes {
                if let Some(tok) = direct_call {
                    state.results.insert(format!("@{tok}"), outcomes.clone());
                }
                state.results.insert(name.to_owned(), outcomes);
            }
            if self.followed {
                if source_unescaped {
                    state.unescaped.insert(name.to_owned());
                }
                if let Some(targets) = source_aliases {
                    state.aliases.insert(name.to_owned(), targets);
                }
            }
        }
    }

    fn block(&mut self, definition: usize, list: &[Stmt], state: State) -> Flow {
        let mut flow = Flow {
            normal: Some(state),
            ..Flow::default()
        };
        for stmt in list {
            let Some(state) = flow.normal.take() else {
                break;
            };
            let inner = self.statement(definition, stmt, state);
            let frame = &self.frames[&definition];
            flow.normal = inner.normal;
            flow.breaks = join(frame, flow.breaks, inner.breaks);
            flow.continues = join(frame, flow.continues, inner.continues);
            flow.returns = join(frame, flow.returns, inner.returns);
        }
        flow
    }

    /// What a branch condition that came out `taken` says about call outcomes.
    fn refine(&self, id: usize, range: (usize, usize), taken: bool, state: &mut State) {
        let tokens = self.tokens(id);
        let (mut start, mut end) = uncast(tokens, range);
        let text = |index: usize| tokens[index].text.as_str();
        if start >= end {
            return;
        }
        if self.tables.truth_macros.contains(&text(start))
            && !self.unseen.macros.contains_key(text(start))
            && start + 1 < end
            && matching(tokens, start + 1, "(", ")") == Some(end - 1)
        {
            return self.refine(id, (start + 2, end - 1), taken, state);
        }
        let operators = top_level(tokens, (start, end));
        if text(start) == "!" && operators.is_empty() {
            return self.refine(id, (start + 1, end), !taken, state);
        }
        for (all, whole) in [("||", false), ("&&", true)] {
            if operators.iter().any(|(_, op)| *op == all) {
                if taken == whole
                    && operators.iter().all(|(_, op)| !matches!(*op, "?" | ","))
                    && !operators
                        .iter()
                        .any(|(_, op)| matches!(*op, "||" | "&&") && *op != all)
                {
                    for (index, _) in operators.iter().filter(|(_, op)| *op == all) {
                        self.refine(id, (start, *index), taken, state);
                        start = index + 1;
                    }
                    self.refine(id, (start, end), taken, state);
                }
                return;
            }
        }
        let mut test = ("!=", 0);
        let compares = |op: &str| matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=");
        let found: Vec<(usize, &str)> = operators
            .iter()
            .filter(|(_, op)| compares(op))
            .copied()
            .collect();
        match found.as_slice() {
            [] => {}
            [(index, op)] => {
                let const_val =
                    |range: (usize, usize)| constant(&texts(tokens, uncast(tokens, range)));
                if let Some(bound) = const_val((index + 1, end)) {
                    test = (op, bound);
                    end = *index;
                } else if let Some(bound) = const_val((start, *index)) {
                    let op = match *op {
                        "<" => ">",
                        ">" => "<",
                        "<=" => ">=",
                        ">=" => "<=",
                        other => other,
                    };
                    test = (op, bound);
                    start = index + 1;
                } else {
                    return;
                }
            }
            _ => return,
        }
        let (mut first, last) = uncast(tokens, (start, end));
        let mut result = None;
        if first + 1 < last && text(first + 1) == "=" {
            if initializer_end(tokens, first + 1, last) != last {
                return;
            }
            result = Some(text(first));
            first += 2;
        } else if first + 1 == last {
            result = Some(text(first));
        }
        let (first, last) = uncast(tokens, (first, last));
        if let Some(name) = result {
            state.settle(name, |value| admits(value, test, taken));
        }
        if first + 1 < last && matching(tokens, first + 1, "(", ")") == Some(last - 1) {
            state.settle(&format!("@{first}"), |value| admits(value, test, taken));
        }
    }

    /// Record a return path into [`Reader::collecting_returns`] when summarizing
    /// `fresh_returns`.
    fn record_return(&mut self, id: usize, expr: Option<(usize, usize)>, state: &State) {
        if self.collecting_returns.is_none() {
            return;
        }
        let (value, ret_fresh) = match expr {
            None => (Value::Any, BTreeSet::new()),
            Some((start, end)) => {
                let tokens = self.tokens(id);
                let frame = &self.frames[&id];
                let range = uncast(tokens, (start, end));
                let words = texts(tokens, range);
                if words.is_empty() {
                    (Value::Any, BTreeSet::new())
                } else if let Some(c) = constant(&words) {
                    let scan = &self.scans[self.definitions[id].file];
                    let kept = values::result(scan, &self.definitions[id], &self.unseen.macros)
                        .keep(Val::Const(c))
                        .is_some();
                    if kept {
                        (Value::Is(c), BTreeSet::new())
                    } else {
                        (Value::Any, BTreeSet::new())
                    }
                } else if let [name] = words.as_slice() {
                    if state.fresh.contains(*name) {
                        let keys: BTreeSet<String> = self
                            .keys
                            .iter()
                            .filter(|key| {
                                state.inited.contains(&((*name).to_owned(), (*key).clone()))
                                    && state
                                        .destroyer(frame, &Object::Key((*key).clone()), Some(name))
                                        .is_none()
                                    && state.running(&Object::Key((*key).clone())).is_none()
                            })
                            .cloned()
                            .collect();
                        if !keys.is_empty() {
                            (Value::NotZero, keys)
                        } else {
                            (Value::Any, BTreeSet::new())
                        }
                    } else if let Some(&val) = state.consts.get(*name) {
                        (val, BTreeSet::new())
                    } else {
                        (Value::Any, BTreeSet::new())
                    }
                } else {
                    (Value::Any, BTreeSet::new())
                }
            }
        };
        let Some(map) = self.collecting_returns.as_mut() else {
            return;
        };
        match map.get_mut(&value) {
            None => {
                map.insert(value, (state.out_stored.clone(), ret_fresh));
            }
            Some((existing_out, existing_ret)) => {
                existing_out.retain(|pos, keys| {
                    let Some(other_keys) = state.out_stored.get(pos) else {
                        return false;
                    };
                    keys.retain(|k| other_keys.contains(k));
                    !keys.is_empty()
                });
                existing_ret.retain(|k| ret_fresh.contains(k));
            }
        }
    }

    fn statement(&mut self, definition: usize, stmt: &Stmt, state: State) -> Flow {
        let normal = |normal| Flow {
            normal,
            ..Flow::default()
        };
        match stmt {
            Stmt::Empty => normal(Some(state)),
            Stmt::Break => Flow {
                breaks: Some(state),
                ..Flow::default()
            },
            Stmt::Continue => Flow {
                continues: Some(state),
                ..Flow::default()
            },
            Stmt::Expr(start, end) => normal(self.expression(definition, (*start, *end), state)),
            Stmt::Return(start, end) => {
                let returned = self.expression(definition, (*start, *end), state);
                if let Some(ref ret_state) = returned {
                    self.record_return(definition, Some((*start, *end)), ret_state);
                }
                Flow {
                    returns: returned,
                    ..Flow::default()
                }
            }
            Stmt::Block(list) => self.block(definition, list, state),
            Stmt::Maybe(inner) => {
                let mut flow = self.statement(definition, inner, state.clone());
                flow.normal = join(&self.frames[&definition], flow.normal, Some(state));
                flow
            }
            Stmt::If { cond, then, els } => {
                let Some(state) = self.expression(definition, *cond, state) else {
                    return Flow::default();
                };
                let mut then_state = state.clone();
                let mut else_state = state;
                self.refine(definition, *cond, true, &mut then_state);
                self.refine(definition, *cond, false, &mut else_state);
                let left = self.statement(definition, then, then_state);
                let right = match els {
                    Some(els) => self.statement(definition, els, else_state),
                    None => normal(Some(else_state)),
                };
                let frame = &self.frames[&definition];
                Flow {
                    normal: join(frame, left.normal, right.normal),
                    breaks: join(frame, left.breaks, right.breaks),
                    continues: join(frame, left.continues, right.continues),
                    returns: join(frame, left.returns, right.returns),
                }
            }
            Stmt::Loop {
                cond,
                init,
                step,
                body,
                plain,
            } => {
                let macro_loop = *plain && cond.is_none();
                let mut state = Some(state);
                if let (Some(init), false) = (init, macro_loop) {
                    state = state.and_then(|state| self.expression(definition, *init, state));
                }
                let Some(mut entry) = state else {
                    return Flow::default();
                };
                let once = *plain
                    && cond.is_some_and(|range| texts(self.tokens(definition), range) == ["0"]);
                let mut returns = None;
                loop {
                    // The test before the body; a macro loop's header is run
                    // before every iteration.
                    let test = if macro_loop { init } else { cond };
                    let run = |reader: &mut Self, state: Option<State>| {
                        state.and_then(|state| match test {
                            Some(test) => reader.expression(definition, *test, state),
                            None => Some(state),
                        })
                    };
                    let first = *plain && !macro_loop;
                    let (head, mut exit) = if first {
                        (Some(entry.clone()), Some(entry.clone()))
                    } else {
                        let tested = run(self, Some(entry.clone()));
                        let head = tested.clone().map(|mut s| {
                            if let Some(test) = test {
                                self.refine(definition, *test, true, &mut s);
                            }
                            s
                        });
                        let exit = tested.map(|mut s| {
                            if let Some(test) = test {
                                self.refine(definition, *test, false, &mut s);
                            }
                            s
                        });
                        (head, exit)
                    };
                    let flow = match head {
                        Some(head) => self.statement(definition, body, head),
                        None => Flow::default(),
                    };
                    let frame = &self.frames[&definition];
                    returns = join(frame, returns, flow.returns);
                    let mut back = join(frame, flow.normal, flow.continues);
                    if let Some(step) = step {
                        back = back.and_then(|state| self.expression(definition, *step, state));
                    }
                    if first {
                        let tested = run(self, back);
                        back = tested.clone().map(|mut s| {
                            if let Some(test) = test {
                                self.refine(definition, *test, true, &mut s);
                            }
                            s
                        });
                        exit = tested.map(|mut s| {
                            if let Some(test) = test {
                                self.refine(definition, *test, false, &mut s);
                            }
                            s
                        });
                    }
                    let frame = &self.frames[&definition];
                    let exit = join(frame, exit, flow.breaks);
                    let next = join(frame, Some(entry.clone()), back.filter(|_| !once));
                    match next {
                        Some(next) if next != entry => entry = next,
                        _ => {
                            return Flow {
                                normal: exit,
                                returns,
                                ..Flow::default()
                            };
                        }
                    }
                }
            }
        }
    }

    /// Read `id` from `state`: the state it returns with, if it returns.
    fn run(&mut self, id: usize, mut state: State) -> Option<State> {
        let trees = self.trees;
        let parsed;
        let scan = &self.scans[self.definitions[id].file];
        let tree = match trees.get(&id) {
            Some(tree) => tree,
            None => {
                parsed = parse_body(scan, &self.definitions[id]);
                &parsed
            }
        };
        match tree {
            Ok(tree) if self.unseen.included_code(id).is_none() => {
                let flow = self.block(id, tree, state);
                if let Some(ref normal_state) = flow.normal {
                    self.record_return(id, None, normal_state);
                }
                join(&self.frames[&id], flow.normal, flow.returns)
            }
            // A body that is not read runs its calls in any order.
            _ => {
                let calls = self.calls(id, self.definitions[id].body);
                state.made.clear();
                if let Some(site) = self.included(id) {
                    state.destroy(&self.frames[&id], Object::Any, None, &site, false);
                }
                self.hide(id, &mut state);
                if self.followed {
                    state.unescaped.clear();
                    if let Some((site, _)) =
                        self.unseen_use_site(id, self.definitions[id].body, &calls)
                    {
                        state.destroy_escaped(&site);
                    }
                }
                for call in &calls {
                    self.destroys(id, call, &mut state);
                }
                for call in &calls {
                    if self.is_use(&self.tokens(id)[call.name].text) {
                        self.uses((id, call.name), call.arguments.first(), &state);
                    }
                    for callee in &call.callees {
                        if self.relevant.contains(callee) && !self.summarising {
                            let inner = self.handed_down(id, call, *callee, &state);
                            self.enter(*callee, inner);
                        }
                    }
                }
                Some(state)
            }
        }
    }

    /// Find every use an earlier destroy may reach: with `followed`, by the
    /// paths the reader follows alone. `open` holds the functions some caller
    /// of which is not read, `roots` the test roots.
    fn derive(
        &mut self,
        followed: bool,
        callers: &BTreeMap<usize, BTreeSet<usize>>,
        open: &BTreeSet<usize>,
        roots: &BTreeSet<usize>,
    ) {
        self.followed = followed;
        self.effects.clear();
        self.hidden.clear();
        self.makes.clear();
        self.fresh_returns.clear();
        self.collecting_returns = None;
        self.leaves = None;
        self.entries.clear();
        self.close_effects(callers);
        if !followed {
            for ((object, _), site) in self.after(open.iter().copied()).destroyed {
                note(&mut self.hidden, object, &site);
            }
            let destroy = self.tables.roles.cond_destroy.as_str();
            if self.unseen.replacements.contains(destroy) {
                note(&mut self.hidden, Object::Any, "a macro's replacement");
            }
        }

        // What each function initialises, from none up: each round uses only
        // what the last one derived.
        self.summarising = true;
        let mut work = self.relevant.clone();
        while let Some(id) = work.pop_first() {
            let made = self.made_by(id);
            let mut updated = false;
            if !made.is_empty() && self.makes.get(&id) != Some(&made) {
                self.makes.insert(id, made);
                updated = true;
            }
            let fresh_ret = self.fresh_returns_of(id);
            if !fresh_ret.is_empty() && self.fresh_returns.get(&id) != Some(&fresh_ret) {
                self.fresh_returns.insert(id, fresh_ret);
                updated = true;
            }
            if updated {
                work.extend(callers.get(&id).into_iter().flatten().copied());
            }
        }
        // The destroys each function returns with, from none up.
        self.leaves = Some(BTreeMap::new());
        let mut work = self.relevant.clone();
        while let Some(id) = work.pop_first() {
            let left = self.left_by(id);
            let known = self.leaves.as_mut().and_then(|leaves| {
                let known = leaves.entry(id).or_default();
                let before = known.len();
                for (key, site) in &left {
                    note(known, key.clone(), site);
                }
                (known.len() != before).then_some(())
            });
            if known.is_some() {
                work.extend(callers.get(&id).into_iter().flatten().copied());
            }
        }
        self.summarising = false;
        self.reached.clear();

        let every: Vec<usize> = self.relevant.iter().copied().collect();
        let is_external =
            |id: usize| !self.definitions[id].census.contains("::") && !roots.contains(&id);
        let starts: BTreeSet<usize> = every
            .iter()
            .copied()
            .filter(|id| {
                roots.contains(id)
                    || open.contains(id)
                    || !callers.contains_key(id)
                    || (followed && is_external(*id))
            })
            .collect();
        for id in &starts {
            let state = if roots.contains(id) && !open.contains(id) {
                State::default()
            } else if followed {
                if open.contains(id) || is_external(*id) {
                    let mut state = self.after(every.iter().copied());
                    state.escaped_destroyed = Some("an unread caller".to_owned());
                    state
                } else {
                    State::default()
                }
            } else if open.contains(id) {
                self.after(every.iter().copied())
            } else {
                self.after(starts.iter().copied().filter(|other| other != id))
            };
            self.enter(*id, state);
        }
        loop {
            while let Some(id) = self.changed.pop_first() {
                let state = self.entries[&id].clone();
                self.run(id, state);
            }
            // Functions only a recursion calls, or only code no path reaches.
            let Some(id) = every
                .iter()
                .copied()
                .find(|id| !self.entries.contains_key(id))
            else {
                break;
            };
            let state = if followed {
                State::default()
            } else {
                self.after(every.iter().copied())
            };
            self.enter(id, state);
        }
    }

    /// The destroys of a function, and of all it calls, that may be the last
    /// thing to happen to their condvar when it returns.
    fn left_by(&mut self, id: usize) -> Destroys<usize> {
        let mut left = Destroys::new();
        let Some(exit) = self.run(id, State::default()) else {
            return left;
        };
        let frame = &self.frames[&id];
        for ((object, base), site) in &exit.destroyed {
            if let Some(name) = base
                && frame.objects.contains_key(name)
            {
                continue;
            }
            let place = base
                .as_ref()
                .and_then(|name| frame.parameters.get(name).copied());
            note(&mut left, (object.clone(), place), site);
        }
        left
    }

    /// The parameters and keys every path through `id` leaves made, whatever
    /// was destroyed before.
    fn made_by(&mut self, id: usize) -> BTreeSet<(usize, String)> {
        let mut worst = State::default();
        note(&mut worst.destroyed, (Object::Any, None), "");
        let Some(exit) = self.run(id, worst) else {
            return BTreeSet::new();
        };
        let frame = &self.frames[&id];
        exit.made
            .iter()
            .filter_map(|(name, key)| Some((*frame.parameters.get(name)?, key.clone())))
            .collect()
    }

    /// Per-return-value summary of freshly allocated and initialised condvars
    /// that `id` stores into `*out_param` or returns directly on every path
    /// returning that value.
    fn fresh_returns_of(&mut self, id: usize) -> Vec<ReturnEffect> {
        let trees = self.trees;
        let parsed;
        let scan = &self.scans[self.definitions[id].file];
        let tree = match trees.get(&id) {
            Some(tree) => tree,
            None => {
                parsed = parse_body(scan, &self.definitions[id]);
                &parsed
            }
        };
        if tree.is_err() || self.unseen.included_code(id).is_some() {
            return Vec::new();
        }
        let mut worst = State::default();
        note(&mut worst.destroyed, (Object::Any, None), "");
        self.collecting_returns = Some(BTreeMap::new());
        let _ = self.run(id, worst);
        let collected = self.collecting_returns.take().unwrap_or_default();
        let has_any_fresh = collected
            .values()
            .any(|(out, ret)| !out.is_empty() || !ret.is_empty());
        if !has_any_fresh {
            return Vec::new();
        }
        collected
            .into_iter()
            .map(|(value, (out_fresh, ret_fresh))| ReturnEffect {
                value,
                out_fresh,
                ret_fresh,
            })
            .collect()
    }

    /// Track local pointer variables whose address `&p` is only ever taken as
    /// a direct argument to a read callee that does not escape that parameter.
    fn extend_out_param_pointers(&mut self) {
        let ids: Vec<usize> = self.relevant.iter().copied().collect();
        for id in ids {
            let definition = &self.definitions[id];
            let tokens = self.tokens(id);
            let (open, close) = definition.body;
            let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
            let declared = unseen::declarators(tokens, definition.body);
            let calls = self.calls(id, definition.body);
            let mut count: BTreeMap<&str, usize> = BTreeMap::new();
            for (name, _) in &definition.parameters {
                *count.entry(name).or_default() += 1;
            }
            for found in &declared {
                *count.entry(at(found.name)).or_default() += 1;
            }
            let mut adjacent: BTreeMap<&str, usize> = BTreeMap::new();
            for index in open + 1..close {
                if is_identifier(at(index))
                    && !matches!(at(index - 1), "." | "->")
                    && is_identifier(at(index - 1))
                    && !matches!(at(index - 1), "return" | "else" | "do" | "case" | "sizeof")
                {
                    *adjacent.entry(at(index)).or_default() += 1;
                }
            }
            let mut to_add: Vec<(String, bool, bool)> = Vec::new();
            for found in &declared {
                let name = at(found.name);
                if !found.plain
                    || !found.pointer
                    || at(found.name + 1) == "["
                    || count.get(name) != Some(&1)
                    || adjacent.get(name).copied().unwrap_or(0) > 1
                    || self.unseen.macros.contains_key(name)
                    || self.frames[&id].pointers.contains(name)
                {
                    continue;
                }
                let mut saw_addr = false;
                let mut all_safe = true;
                for index in open + 1..close {
                    if at(index) != "&" {
                        continue;
                    }
                    let mut var = index + 1;
                    while at(var) == "(" {
                        var += 1;
                    }
                    if at(var) != name || matches!(at(var + 1), "->" | "." | "[") {
                        continue;
                    }
                    saw_addr = true;
                    let safe_out_arg = calls.iter().any(|call| {
                        if call.spawned.is_some() || self.unseen.macros.contains_key(at(call.name))
                        {
                            return false;
                        }
                        let [callee] = call.callees[..] else {
                            return false;
                        };
                        call.arguments.iter().enumerate().any(|(pos, arg)| {
                            let (s, e) = uncast(tokens, *arg);
                            if s != index || s >= e {
                                return false;
                            }
                            let inner = uncast(tokens, (s + 1, e));
                            inner == (var, var + 1)
                                && !self
                                    .escapes_param
                                    .get(&callee)
                                    .is_some_and(|set| set.contains(&pos))
                        })
                    });
                    if !safe_out_arg {
                        all_safe = false;
                        break;
                    }
                }
                if saw_addr && all_safe {
                    let words = texts(tokens, found.words);
                    let stars = (found.words.0..found.name)
                        .filter(|&i| at(i) == "*")
                        .count();
                    to_add.push((name.to_owned(), stars >= 2, words.contains(&"void")));
                }
            }
            if let Some(frame) = self.frames.get_mut(&id) {
                for (name, double_ptr, is_void) in to_add {
                    frame.pointers.insert(name.clone());
                    if double_ptr {
                        frame.double_pointers.insert(name.clone());
                    }
                    if is_void {
                        frame.untyped.insert(name);
                    }
                }
            }
        }
    }
}

/// If `range` is `&target` (behind casts/parens) for a tracked pointer
/// `target` in `frame.pointers`, return `Some(target)`.
fn out_arg_target<'a>(
    tokens: &'a [Token],
    range: (usize, usize),
    frame: &Frame,
) -> Option<&'a str> {
    let (start, end) = uncast(tokens, range);
    if start >= end || tokens[start].text != "&" {
        return None;
    }
    let inner = uncast(tokens, (start + 1, end));
    match texts(tokens, inner).as_slice() {
        [name] if frame.pointers.contains(*name) => Some(*name),
        _ => None,
    }
}

/// Token index of the variable named in a simple argument (`x`, `&x`, `&x.f`,
/// `&x->f`, `&x.f[i]`, `&x->f[i]`), if the argument is one.
fn safe_arg_token(tokens: &[Token], range: (usize, usize)) -> Option<usize> {
    let (start, end) = uncast(tokens, range);
    let words = texts(tokens, (start, end));
    match words.as_slice() {
        [name] if is_identifier(name) => Some(start),
        ["&", name] if is_identifier(name) => Some(start + 1),
        ["&", name, "." | "->", _] if is_identifier(name) => Some(start + 1),
        ["&", name, "." | "->", _, "[", .., "]"] if is_identifier(name) => Some(start + 1),
        _ => None,
    }
}

/// Whether `index` stands inside an unevaluated `sizeof(...)` or
/// `__typeof__(...)` operand.
fn in_unevaluated(tokens: &[Token], start: usize, index: usize) -> bool {
    (start..index).any(|at| {
        tokens[at].text == "("
            && at > start
            && matches!(
                tokens[at - 1].text.as_str(),
                "sizeof" | "__typeof__" | "typeof" | "_Alignof" | "__alignof__"
            )
            && matching(tokens, at, "(", ")").is_some_and(|close| index < close)
    })
}

/// Every `destroy`, wait, signal and broadcast, by file and name token, that an
/// earlier destroy (or an unread call / unread caller that can reach it) may
/// reach with no `init` between, with where that destroy or call stands.
pub(super) fn read(
    program: Program<'_>,
    trees: &BTreeMap<usize, Result<Vec<Stmt>, String>>,
    graph: &Graph,
) -> BTreeMap<(String, usize), String> {
    let (scans, definitions, tables, unseen) = program;
    if graph.relevant.is_empty() {
        return BTreeMap::new();
    }
    let roles = &tables.roles;
    let destroys = unseen.replacements.contains(roles.cond_destroy.as_str())
        || graph.relevant.iter().any(|id| {
            let tokens = &scans[definitions[*id].file].tokens;
            program_calls(program, *id, definitions[*id].body)
                .iter()
                .any(|call| tokens[call.name].text == roles.cond_destroy)
        });
    let mut reader = Reader {
        scans,
        definitions,
        tables,
        unseen,
        trees,
        relevant: graph.relevant.clone(),
        frames: BTreeMap::new(),
        keys: BTreeSet::new(),
        effects: BTreeMap::new(),
        hidden: BTreeMap::new(),
        makes: BTreeMap::new(),
        fresh_returns: BTreeMap::new(),
        collecting_returns: None,
        leaves: None,
        entries: BTreeMap::new(),
        changed: BTreeSet::new(),
        hides: unseen.own.keys().copied().collect(),
        hides_uses: BTreeMap::new(),
        escapes_param: BTreeMap::new(),
        followed: false,
        summarising: true,
        reached: BTreeMap::new(),
    };
    for id in reader.relevant.clone() {
        let frame = Frame::new(&scans[definitions[id].file], &definitions[id], unseen);
        reader.frames.insert(id, frame);
    }
    let mut work: Vec<usize> = reader.hides.iter().copied().collect();
    while let Some(id) = work.pop() {
        for caller in graph.callers.get(&id).into_iter().flatten() {
            if reader.hides.insert(*caller) {
                work.push(*caller);
            }
        }
    }
    // Functions that transitively make a non-deallocator unread call (for uses).
    for id in 0..definitions.len() {
        let body = definitions[id].body;
        let site = reader.included(id).or_else(|| {
            let calls = reader.calls(id, body);
            reader
                .unseen_use_site(id, (body.0 + 1, body.1), &calls)
                .map(|(site, _)| site)
        });
        if let Some(site) = site {
            reader.hides_uses.insert(id, site);
        }
    }
    let mut work: Vec<usize> = reader.hides_uses.keys().copied().collect();
    while let Some(id) = work.pop() {
        let site = reader.hides_uses[&id].clone();
        for caller in graph.callers.get(&id).into_iter().flatten() {
            if !reader.hides_uses.contains_key(caller) {
                reader.hides_uses.insert(*caller, site.clone());
                work.push(*caller);
            }
        }
    }
    // Parameters that escape inside any function forward-reachable from `relevant`.
    let mut reachable: BTreeSet<usize> = reader.relevant.clone();
    let mut fwd: Vec<usize> = reachable.iter().copied().collect();
    while let Some(id) = fwd.pop() {
        for call in reader.calls(id, definitions[id].body) {
            for callee in call.callees {
                if reachable.insert(callee) {
                    fwd.push(callee);
                }
            }
        }
    }
    let mut extra_frames: BTreeMap<usize, Frame> = BTreeMap::new();
    for &id in &reachable {
        if !reader.frames.contains_key(&id) {
            extra_frames.insert(
                id,
                Frame::new(&scans[definitions[id].file], &definitions[id], unseen),
            );
        }
    }
    let mut escape_work: BTreeSet<usize> = reachable.clone();
    while let Some(id) = escape_work.pop_first() {
        let body = definitions[id].body;
        let mut found = BTreeSet::new();
        if unseen.included_code(id).is_some() {
            found.extend(0..definitions[id].parameters.len());
        } else {
            let frame = reader.frames.get(&id).unwrap_or_else(|| &extra_frames[&id]);
            let calls = reader.calls(id, body);
            for name in reader.escaped_names(id, (body.0 + 1, body.1), &calls, frame) {
                if let Some(&pos) = frame.parameters.get(&name) {
                    found.insert(pos);
                }
            }
        }
        let changed = match reader.escapes_param.get_mut(&id) {
            Some(existing) => {
                let before = existing.len();
                existing.extend(found);
                existing.len() != before
            }
            None if !found.is_empty() => {
                reader.escapes_param.insert(id, found);
                true
            }
            None => false,
        };
        if changed {
            escape_work.extend(
                graph
                    .callers
                    .get(&id)
                    .into_iter()
                    .flatten()
                    .filter(|caller| reachable.contains(caller))
                    .copied(),
            );
        }
    }
    reader.extend_out_param_pointers();
    for id in reader.relevant.clone() {
        let frame = &reader.frames[&id];
        let tokens = reader.tokens(id);
        for call in reader.calls(id, definitions[id].body) {
            if tables
                .condvar_calls()
                .contains(&tokens[call.name].text.as_str())
                && let Some((Object::Key(key), ..)) = call
                    .arguments
                    .first()
                    .and_then(|range| frame.condvar(tokens, *range))
            {
                reader.keys.insert(key);
            }
        }
    }
    let of = |ids: &BTreeSet<usize>| ids.intersection(&graph.relevant).copied().collect();
    let (open, roots): (BTreeSet<usize>, BTreeSet<usize>) = (of(&graph.open), of(&graph.roots));
    let mut found = BTreeMap::new();
    for followed in [false, true] {
        if !followed && !destroys {
            continue;
        }
        reader.derive(followed, &graph.callers, &open, &roots);
        for ((id, token), site) in std::mem::take(&mut reader.reached) {
            let destroy = reader.tokens(id)[token].text == roles.cond_destroy;
            if destroy != followed {
                found.insert((scans[definitions[id].file].path.clone(), token), site);
            }
        }
    }
    found
}

/// What the readers of condvars need of the call graph.
pub(super) struct Graph {
    /// Functions that name a condvar call, or call one that does.
    pub(super) relevant: BTreeSet<usize>,
    pub(super) callers: BTreeMap<usize, BTreeSet<usize>>,
    /// Functions some caller of which is not read by name.
    pub(super) open: BTreeSet<usize>,
    pub(super) roots: BTreeSet<usize>,
}

impl Graph {
    pub(super) fn new(program: Program<'_>, census: &CensusReading) -> Self {
        let (scans, definitions, tables, unseen) = program;
        let mut relevant = BTreeSet::new();
        // Who calls or spawns whom, and who names a condvar call.
        let mut callers: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for (id, definition) in definitions.iter().enumerate() {
            let tokens = &scans[definition.file].tokens;
            // Code that is not read may destroy too.
            if unseen.included_code(id).is_some() {
                relevant.insert(id);
            }
            for call in program_calls(program, id, definition.body) {
                if tables
                    .condvar_calls()
                    .contains(&tokens[call.name].text.as_str())
                {
                    relevant.insert(id);
                }
                for callee in &call.callees {
                    callers.entry(*callee).or_default().insert(id);
                }
            }
        }
        let mut work: Vec<usize> = relevant.iter().copied().collect();
        while let Some(id) = work.pop() {
            for caller in callers.get(&id).into_iter().flatten() {
                if relevant.insert(*caller) {
                    work.push(*caller);
                }
            }
        }
        let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (id, definition) in definitions.iter().enumerate() {
            by_name.entry(&definition.census).or_default().push(id);
        }
        let named = |name: &str| by_name.get(name).cloned().unwrap_or_default();
        let open = census
            .edges
            .iter()
            .filter(|edge| edge.hop != ReadHop::Direct)
            .map(|edge| edge.callee)
            .chain(census.unresolved.keys().copied())
            .flat_map(|id| named(&census.functions[id]))
            .collect();
        let roots = census
            .roots
            .iter()
            .flat_map(|(id, _)| named(&census.functions[*id]))
            .collect();
        Self {
            relevant,
            callers,
            open,
            roots,
        }
    }
}
