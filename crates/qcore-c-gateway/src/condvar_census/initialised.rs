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

//! Whether a condvar was initialised at all (card **CONDVAR-NEVER-INITIALISED**,
//! gateway rule 10q as amended).
//!
//! [`super::destroyed`] asks whether a destroy may have come after the last
//! `init`. This reader asks whether there was an `init`. A declared object, an
//! allocated one, and one whose making is not read start **raw**: they hold no
//! condvar until an `init`, or a static initialiser, that every path makes. It
//! names each `destroy`, wait, signal and broadcast that a raw object may reach.
//!
//! A path ([`State`]) holds the raw objects with the names each is known by, the
//! raw objects any pointer may name (`lost`), and the condvars that are
//! **ready**, by name. A use of a ready condvar is admitted. Any other use is
//! admitted only where no raw object of its field may stand there (none on the
//! path, and none that some function leaves raw where others can find it), and
//! only where the program initialises that field at all.
//!
//! - An object is lost once its address is stored, handed to a call that is not
//!   read, or handed to a function that does either. Until then only its names
//!   lead to it, and a callee that is not given one cannot meet it.
//! - A pointer that is null on an arm names no object there.
//! - An `init` whose result is tested ([`Outcome`]) made the condvar only on the
//!   arms where the result is zero. One whose result nothing tests is taken to
//!   have succeeded. A function counts as an `init` of what its parameter points
//!   at on the return values with which every path through it made one.
//! - A call that is not read initialises nothing, and what it returns, or leaves
//!   in a pointer it is given the address of, is raw. So is an object whose
//!   address is taken in a form this reader does not name (`&o.inner`, `&a[i]`, a
//!   `typedef`), and what a function gets from a caller that is not read.
//! - `= { … }` initialises a condvar only by a `.FIELD = PTHREAD_COND_INITIALIZER`,
//!   or by its position in a `struct` that is read.
//!
//! Premises stated, not proved (trust boundary 28): the tokenizer's, the
//! statement reader's and the declaration reader's reading; P-SYNC-INSTANCE for
//! a field key; that an `init` whose result nothing tests succeeds; that a
//! deallocated object is not used; that another thread meets no object before
//! the `init` that follows its publication (that `init`'s own phase answers for
//! it); that a macro given a `struct` type finds an object and makes none; and
//! that an object kept in a place whose type is not read was not made raw by
//! code that is not read.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::destroyed::{
    Call, Frame, Graph, Program, initializer_end, loose_calls, program_calls, uncast, write_of,
};
use super::unseen::{self, Unseen};
use super::{
    Definition, FileScan, ReadRefusal, Stmt, arguments, calls_in, evaluated, matching, object_key,
    parse_body, texts, values,
};
use crate::legacy_c::{Token, is_identifier};

/// The name a returned object has until its caller names it.
const RETURNED: &str = "return";

/// The condvars an object may hold: one field key, or any (`void *`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Held {
    Key(String),
    Any,
}

impl Held {
    fn may_be(&self, key: &str) -> bool {
        match self {
            Self::Key(own) => own == key,
            Self::Any => true,
        }
    }
}

/// A raw object: what it may hold, how it came to be, and the token of the
/// declaration or call that brought it into this function.
type Id = (Held, String, usize);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Raw {
    names: BTreeSet<String>,
    /// More than its names may lead to it.
    escaped: bool,
    /// The object is the variable of that name.
    variable: Option<String>,
}

/// A variable or a pointer, and the field key of a condvar in what it names.
type Place = (String, String);

/// What a returned value may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Value {
    Is(i64),
    NotZero,
    Any,
}

/// One way a call ended, by the value it returned.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Outcome {
    value: Value,
    /// The condvars it made ready.
    ready: BTreeSet<Place>,
    /// The condvars it did not, taken as ready until the result is tested, with
    /// the raw objects to bring back.
    undo: BTreeSet<Place>,
    back: BTreeMap<Id, Raw>,
    site: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    ready: BTreeSet<Place>,
    raw: BTreeMap<Id, Raw>,
    /// Raw objects any pointer may name, by field key.
    lost: BTreeMap<String, String>,
    /// By the variable that holds the result, or `@` and the call's token.
    results: BTreeMap<String, Vec<Outcome>>,
}

impl State {
    fn lose(&mut self, held: Held, site: &str) {
        if let Held::Key(key) = held {
            self.lost.entry(key).or_insert_with(|| site.to_owned());
        }
    }

    /// Add a raw object. One the same place made before keeps no name here.
    fn add(&mut self, id: Id, raw: Raw) {
        if let Some(old) = self.raw.insert(id.clone(), raw)
            && old.variable.is_none()
        {
            self.lose(id.0, &id.1);
        }
    }

    /// `name` no longer stands for what it did.
    fn forget(&mut self, name: &str) {
        self.ready.retain(|(of, _)| of != name);
        for outcome in self.results.values_mut().flatten() {
            outcome.ready.retain(|(of, _)| of != name);
            outcome.undo.retain(|(of, _)| of != name);
            for raw in outcome.back.values_mut() {
                if raw.names.remove(name) && raw.names.is_empty() {
                    raw.escaped = true;
                }
            }
        }
        let mut gone = Vec::new();
        self.raw.retain(|id, raw| {
            if !raw.names.remove(name) || !raw.names.is_empty() {
                return true;
            }
            if raw.escaped {
                gone.push(id.clone());
            }
            false
        });
        for (held, site, _) in gone {
            self.lose(held, &site);
        }
    }

    /// The object `name` stands for is gone, or never was.
    fn end(&mut self, name: &str) {
        self.raw.retain(|_, raw| !raw.names.contains(name));
    }

    /// The condvar `place` was initialised; the raw objects that ends.
    fn init(&mut self, place: &Place) -> BTreeMap<Id, Raw> {
        let (name, key) = place;
        let mut ended = BTreeMap::new();
        self.raw.retain(|id, raw| {
            let ends = raw.names.contains(name) && id.0 == Held::Key(key.clone());
            if ends {
                ended.insert(id.clone(), raw.clone());
            }
            !ends
        });
        self.ready.insert(place.clone());
        for raw in ended.values() {
            // A variable is always itself.
            if let Some(variable) = &raw.variable {
                self.ready.insert((variable.clone(), key.clone()));
            }
        }
        ended
    }

    fn escape(&mut self, name: &str) {
        for raw in self.raw.values_mut() {
            raw.escaped |= raw.names.contains(name);
        }
    }

    /// The raw object that may stand where `name` is used, if one may.
    fn refuse(&self, name: &str, single: bool, key: &str) -> Option<&String> {
        if single && self.ready.contains(&(name.to_owned(), key.to_owned())) {
            return None;
        }
        let variable = |raw: &Raw| raw.variable.as_deref() == Some(name);
        let itself = self.raw.values().any(variable);
        self.raw
            .iter()
            .find(|((held, ..), raw)| {
                held.may_be(key)
                    && (raw.names.contains(name)
                        // Two variables are two objects.
                        || raw.escaped && !(itself && raw.variable.is_some()))
            })
            .map(|((_, site, _), _)| site)
            .or_else(|| self.lost.get(key))
    }

    /// Only the outcomes `value` admits are left.
    fn settle(&mut self, result: &str, admits: impl Fn(Value) -> bool) {
        let Some(outcomes) = self.results.get(result) else {
            return;
        };
        let left: Vec<Outcome> = outcomes
            .iter()
            .filter(|outcome| admits(outcome.value))
            .cloned()
            .collect();
        let Some(first) = left.first() else {
            return;
        };
        let ready: Vec<Place> = first
            .ready
            .iter()
            .filter(|place| left.iter().all(|outcome| outcome.ready.contains(place)))
            .cloned()
            .collect();
        for place in &ready {
            self.init(place);
        }
        for outcome in &left {
            for place in &outcome.undo {
                self.ready.remove(place);
                if !outcome
                    .back
                    .values()
                    .any(|raw| raw.names.contains(&place.0))
                {
                    let id = (Held::Key(place.1.clone()), outcome.site.clone(), 0);
                    let raw = Raw {
                        names: BTreeSet::from([place.0.clone()]),
                        escaped: true,
                        variable: None,
                    };
                    self.raw.insert(id, raw);
                }
            }
            for (id, raw) in &outcome.back {
                if let Some(variable) = &raw.variable
                    && let Held::Key(key) = &id.0
                {
                    self.ready.remove(&(variable.clone(), key.clone()));
                }
                self.raw.insert(id.clone(), raw.clone());
            }
        }
        self.results.insert(result.to_owned(), left);
    }

    /// Both paths: what may be raw on either, and what is ready on each.
    fn join(&mut self, other: &Self) {
        self.ready.retain(|place| other.ready.contains(place));
        for (key, site) in &other.lost {
            self.lose(Held::Key(key.clone()), site);
        }
        let mut gone = Vec::new();
        for (id, theirs) in &other.raw {
            match self.raw.get_mut(id) {
                None => {
                    self.raw.insert(id.clone(), theirs.clone());
                }
                Some(own) => {
                    // A name of one path alone may still be its name.
                    own.escaped |= theirs.escaped || own.names != theirs.names;
                    own.names.retain(|name| theirs.names.contains(name));
                    if own.names.is_empty() {
                        gone.push(id.clone());
                    }
                }
            }
        }
        for id in gone {
            self.raw.remove(&id);
            self.lose(id.0, &id.1);
        }
        let results = std::mem::take(&mut self.results);
        let names: BTreeSet<&String> = results.keys().chain(other.results.keys()).collect();
        for name in names {
            let mut all: BTreeSet<Outcome> = BTreeSet::new();
            for side in [results.get(name), other.results.get(name)] {
                match side {
                    Some(outcomes) => all.extend(outcomes.iter().cloned()),
                    // The variable holds something else there.
                    None => {
                        all.insert(Outcome {
                            value: Value::Any,
                            ready: BTreeSet::new(),
                            undo: BTreeSet::new(),
                            back: BTreeMap::new(),
                            site: String::new(),
                        });
                    }
                }
            }
            self.results.insert(name.clone(), all.into_iter().collect());
        }
    }
}

fn join(left: Option<State>, right: Option<State>) -> Option<State> {
    match (left, right) {
        (None, state) | (state, None) => state,
        (Some(mut left), Some(right)) => {
            left.join(&right);
            Some(left)
        }
    }
}

/// The states that leave a statement.
#[derive(Default)]
struct Flow {
    normal: Option<State>,
    breaks: Option<State>,
    continues: Option<State>,
    returns: Option<State>,
}

/// One declared object of a function.
struct Variable {
    name: String,
    tag: String,
    /// The token that declares it, or the body's `{` for a parameter.
    at: usize,
    /// The fields a static initialiser makes condvars of.
    ready: BTreeSet<String>,
    /// Its name stands for it alone in the whole body.
    single: bool,
    /// Made at each run of its declaration.
    automatic: bool,
}

/// How one body names its objects.
struct Names {
    frame: Frame,
    variables: Vec<Variable>,
    /// Pointers (no arrays) that only assignments to them change.
    pointers: BTreeSet<String>,
    /// Other variables that only assignments to them change.
    values: BTreeSet<String>,
    /// The names of the parameters, by position.
    parameters: Vec<String>,
    /// The tag of the `struct` it returns, or an empty one for `void *`.
    returns: Option<String>,
}

/// Where a pointer value comes from.
enum Origin {
    /// What the name stands for.
    Named(String),
    /// A static object whose condvars of these keys were initialised.
    Ready(BTreeSet<String>),
    /// A raw object, with where it comes from, the token, and whether others may
    /// have its address.
    Raw(String, usize, bool),
    /// The result of a call that is read, by its token.
    Result(usize),
    /// An object found through memory.
    Found,
}

/// Who has an address after it was used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    /// Nobody new.
    Kept,
    /// Whoever looks later.
    Stored,
    /// Code whose caller is not read by name, at once.
    Met,
}

/// The ways a function returns, by the value: the parameters' condvars each
/// makes ready.
type Returns = Vec<(Value, BTreeSet<(usize, String)>)>;

/// The raw objects a function returns, and those it leaves where others find
/// them.
#[derive(Clone, Default, PartialEq)]
struct Leaves {
    returned: BTreeMap<Held, String>,
    lost: BTreeMap<String, String>,
}

struct Reader<'a> {
    program: Program<'a>,
    trees: &'a BTreeMap<usize, Result<Vec<Stmt>, String>>,
    /// The token of a static condvar initialiser.
    initialiser: Option<&'static str>,
    /// Functions that use a condvar, or call one that does.
    relevant: BTreeSet<usize>,
    keys: BTreeSet<String>,
    names: RefCell<BTreeMap<usize, Rc<Names>>>,
    /// Definition and parameter -> where it leaves the address.
    publishes: RefCell<BTreeMap<(usize, usize), Reach>>,
    /// Names a call may go through a pointer by: variables of a file.
    variables: BTreeSet<String>,
    /// Field key -> a raw object that a call through a pointer, or one given a
    /// function to call, was handed.
    met: RefCell<BTreeMap<String, String>>,
    returns: BTreeMap<usize, Returns>,
    leaves: BTreeMap<usize, Leaves>,
    /// What each function is entered with, once a caller was read.
    entries: BTreeMap<usize, State>,
    changed: BTreeSet<usize>,
    /// Only what each function returns with is asked for.
    summarising: bool,
    /// The returns of the function being read, by token.
    returning: BTreeMap<usize, Returns>,
    /// Name token of a use, by definition, with the raw object that may stand
    /// there.
    reached: BTreeMap<(usize, usize), String>,
    /// Uses that no raw object of the path reaches, of a condvar that is not
    /// known to be ready.
    open: BTreeMap<(usize, usize), String>,
}

/// The integer a constant expression is, where it is a plain one.
pub(super) fn constant(words: &[&str]) -> Option<i64> {
    match words {
        ["NULL"] => Some(0),
        ["-", number] => number.parse::<i64>().ok().map(|value| -value),
        [number] => number.parse().ok(),
        _ => None,
    }
}

/// Whether `value op bound` may have the truth `taken`.
pub(super) fn admits(value: Value, (op, bound): (&str, i64), taken: bool) -> bool {
    let test = |value: i64| match op {
        "==" => value == bound,
        "!=" => value != bound,
        "<" => value < bound,
        ">" => value > bound,
        "<=" => value <= bound,
        _ => value >= bound,
    };
    match value {
        Value::Is(value) => test(value) == taken,
        // Zero is the only value it does not have.
        Value::NotZero => match op {
            "==" if bound == 0 => !taken,
            "!=" if bound == 0 => taken,
            _ => true,
        },
        Value::Any => true,
    }
}

/// The operators of an expression outside every parenthesis.
pub(super) fn top_level(tokens: &[Token], (start, end): (usize, usize)) -> Vec<(usize, &str)> {
    let mut depth = 0usize;
    let mut found = Vec::new();
    for index in start..end {
        match tokens[index].text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            text if depth == 0
                && !is_identifier(text)
                && !matches!(text, "." | "->" | "!" | "*" | "&")
                && !text.starts_with(|c: char| c.is_ascii_digit() || c == '"') =>
            {
                found.push((index, text));
            }
            _ => {}
        }
    }
    found
}

/// The fields of `struct TAG` in order, where every definition of it that is
/// read has the same plain ones.
fn layout(scans: &[FileScan], tag: &str) -> Option<Vec<String>> {
    let mut known: Option<Vec<String>> = None;
    for scan in scans {
        let tokens = scan.tokens.as_slice();
        for open in 2..tokens.len() {
            if tokens[open].text != "{"
                || tokens[open - 1].text != tag
                || tokens[open - 2].text != "struct"
            {
                continue;
            }
            let close = matching(tokens, open, "{", "}")?;
            if scan.groups.iter().any(|(s, e)| *s < close && open < *e)
                || texts(tokens, (open + 1, close))
                    .iter()
                    .any(|word| matches!(*word, "{" | "(" | ":"))
            {
                return None;
            }
            let fields: Vec<String> = (open + 1..close)
                .filter(|index| {
                    is_identifier(&tokens[*index].text)
                        && matches!(tokens[index + 1].text.as_str(), ";" | "," | "[")
                })
                .map(|index| tokens[index].text.clone())
                .collect();
            if known.as_ref().is_some_and(|known| *known != fields) {
                return None;
            }
            known = Some(fields);
        }
    }
    known
}

/// The fields of the object declared at `name` that a static initialiser
/// makes condvars of.
pub(super) fn initialised(
    scans: &[FileScan],
    scan: &FileScan,
    name: usize,
    tag: &str,
    initialiser: Option<&str>,
    unseen: &Unseen<'_>,
) -> BTreeSet<String> {
    let tokens = scan.tokens.as_slice();
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let mut ready = BTreeSet::new();
    let Some(initialiser) = initialiser.filter(|token| !unseen.macros.contains_key(*token)) else {
        return ready;
    };
    if at(name + 1) != "=" || at(name + 2) != "{" {
        return ready;
    }
    let Some(close) = matching(tokens, name + 2, "{", "}") else {
        return ready;
    };
    if scan.groups.iter().any(|(s, e)| *s < close && name < *e) && {
        // The whole declaration may stand in one arm of a conditional group.
        !scan
            .groups
            .iter()
            .all(|(s, e)| (*s <= name && close < *e) || *e <= name || close <= *s)
    } {
        return ready;
    }
    let values: Vec<Vec<&str>> = arguments(tokens, name + 2, close)
        .into_iter()
        .map(|range| texts(tokens, range))
        .collect();
    let designated = values
        .iter()
        .any(|words| matches!(words.first(), Some(&("." | "["))));
    if designated {
        let mut other = BTreeSet::new();
        for words in &values {
            match words.as_slice() {
                [".", field, "=", value] if *value == initialiser => {
                    ready.insert((*field).to_owned());
                }
                // Its place depends on the one before it.
                [first, ..] if *first != "." => return BTreeSet::new(),
                [_, field, ..] => {
                    other.insert((*field).to_owned());
                }
                _ => {}
            }
        }
        // The last one counts, and which that is is not asked.
        ready.retain(|field| !other.contains(field));
    } else if let Some(fields) = layout(scans, tag) {
        // Braces may be left out of a nested initialiser only where a member is
        // an aggregate; a macro may hide more than one value.
        let plain = |words: &Vec<&str>| {
            words.iter().all(|word| !unseen.macros.contains_key(*word)) && !words.is_empty()
        };
        for (value, field) in values.iter().take_while(|words| plain(words)).zip(&fields) {
            if value.as_slice() == [initialiser] {
                ready.insert(field.clone());
            }
        }
    }
    ready
}

impl Names {
    fn new(
        (scans, definitions, _, unseen): Program<'_>,
        initialiser: Option<&str>,
        id: usize,
    ) -> Self {
        let definition = &definitions[id];
        let scan = &scans[definition.file];
        let tokens = scan.tokens.as_slice();
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        let frame = Frame::new(scan, definition, unseen);
        let declared = unseen::declarators(tokens, definition.body);
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for (name, _) in &definition.parameters {
            *count.entry(name).or_default() += 1;
        }
        for found in &declared {
            *count.entry(at(found.name)).or_default() += 1;
        }
        // As in `Frame`: a declaration the reader did not count, and an address
        // that is taken.
        let mut adjacent: BTreeMap<&str, usize> = BTreeMap::new();
        let mut taken = BTreeSet::new();
        for index in definition.body.0 + 1..definition.body.1 {
            if is_identifier(at(index))
                && is_identifier(at(index - 1))
                && !matches!(at(index - 1), "return" | "else" | "do" | "case" | "sizeof")
            {
                *adjacent.entry(at(index)).or_default() += 1;
            }
            if at(index) == "&" {
                let mut name = index + 1;
                while at(name) == "(" {
                    name += 1;
                }
                taken.insert(at(name));
            }
        }
        let single = |name: &str| {
            count.get(name) == Some(&1)
                && adjacent.get(name).copied().unwrap_or(0) <= 1
                && !unseen.macros.contains_key(name)
        };
        let mut variables = Vec::new();
        let mut arrays = BTreeSet::new();
        let mut held = BTreeSet::new();
        for found in &declared {
            let name = at(found.name);
            let array = at(found.name + 1) == "[";
            if array {
                arrays.insert(name);
            }
            if found.pointer {
                continue;
            }
            match tag_of(&texts(tokens, found.words)) {
                Some(tag) => variables.push(Variable {
                    ready: initialised(scans, scan, found.name, &tag, initialiser, unseen),
                    name: name.to_owned(),
                    tag,
                    at: found.name,
                    single: single(name) && !array,
                    automatic: found.plain,
                }),
                None if found.plain && !array && single(name) && !taken.contains(name) => {
                    held.insert(name.to_owned());
                }
                None => {}
            }
        }
        let list = values::parameter_list(tokens, definition);
        for (position, range) in list
            .map(|(open, close)| arguments(tokens, open, close))
            .unwrap_or_default()
            .into_iter()
            .enumerate()
        {
            let words = texts(tokens, range);
            if words.iter().any(|word| matches!(*word, "*" | "[" | "(")) {
                continue;
            }
            let Some((name, _)) = definition.parameters.get(position) else {
                continue;
            };
            match tag_of(&words) {
                // A copy of a condvar is none.
                Some(tag) => variables.push(Variable {
                    ready: BTreeSet::new(),
                    name: name.clone(),
                    tag,
                    at: definition.body.0,
                    single: single(name),
                    automatic: false,
                }),
                None if single(name) && !taken.contains(name.as_str()) => {
                    held.insert(name.clone());
                }
                None => {}
            }
        }
        let pointers = frame
            .pointers
            .iter()
            .filter(|name| {
                !arrays.contains(name.as_str())
                    && !held.contains(*name)
                    && !variables.iter().any(|variable| variable.name == **name)
            })
            .cloned()
            .collect();
        let returns = returned_pointer(tokens, definition);
        Self {
            frame,
            variables,
            pointers,
            values: held,
            parameters: definition
                .parameters
                .iter()
                .map(|(name, _)| name.clone())
                .collect(),
            returns,
        }
    }

    fn variable(&self, name: &str) -> Option<&Variable> {
        self.variables.iter().find(|variable| variable.name == name)
    }

    /// Whether only its own assignments change what `name` stands for.
    fn single(&self, name: &str) -> bool {
        self.pointers.contains(name) || self.variable(name).is_some_and(|found| found.single)
    }

    /// The name of the object an expression points at: `P`, or `& O`.
    fn pointed(&self, tokens: &[Token], range: (usize, usize)) -> Option<String> {
        match texts(tokens, uncast(tokens, range)).as_slice() {
            [name] if self.pointers.contains(*name) => Some((*name).to_owned()),
            ["&", name] if self.variable(name).is_some_and(|found| found.single) => {
                Some((*name).to_owned())
            }
            _ => None,
        }
    }

    /// The condvar an argument points at, and whether it is one of an array.
    fn condvar(&self, tokens: &[Token], range: (usize, usize)) -> Option<(Place, bool)> {
        let range = uncast(tokens, range);
        let key = object_key(tokens, range, &self.frame.types)?;
        match texts(tokens, range).as_slice() {
            ["&", name, _, _, rest @ ..] => Some((((*name).to_owned(), key), !rest.is_empty())),
            _ => None,
        }
    }
}

/// The tag of the `struct` a function returns a pointer to; an empty one for a
/// pointer to anything else.
fn returned_pointer(tokens: &[Token], definition: &Definition) -> Option<String> {
    let (open, _) = values::parameter_list(tokens, definition)?;
    let start = (0..open)
        .rev()
        .find(|index| matches!(tokens[*index].text.as_str(), ";" | "}"))
        .map_or(0, |index| index + 1);
    let words = texts(tokens, (start, open));
    words
        .contains(&"*")
        .then(|| tag_of(&words).unwrap_or_default())
}

pub(super) fn tag_of(words: &[&str]) -> Option<String> {
    words
        .windows(2)
        .find(|pair| pair[0] == "struct")
        .map(|pair| pair[1].to_owned())
}

/// Where a name's occurrence at `index` stands: the token before it and the one
/// after it, outside the parentheses around it alone.
fn around(tokens: &[Token], (start, end): (usize, usize), index: usize) -> (usize, usize) {
    let (mut first, mut last) = (index, index + 1);
    while first > start
        && last < end
        && tokens[first - 1].text == "("
        && tokens[last].text == ")"
        && !(first - 1 > start && is_identifier(&tokens[first - 2].text))
    {
        first -= 1;
        last += 1;
    }
    (first, last)
}

/// Whether an occurrence of a pointer or a variable only looks at it.
fn only_looks(tokens: &[Token], range: (usize, usize), index: usize) -> bool {
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let (first, last) = around(tokens, range, index);
    let before = if first > range.0 { at(first - 1) } else { "" };
    let after = if last < range.1 { at(last) } else { "" };
    if matches!(after, "." | "->" | "[") {
        return before != "&";
    }
    let test = |word: &str| {
        matches!(
            word,
            "" | "==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||" | "and" | "or"
        )
    };
    match before {
        "&" => false,
        _ if matches!(after, "==" | "!=") => true,
        "*" | "!" | "==" | "!=" => true,
        "(" => first > range.0 + 1 && matches!(at(first - 2), "sizeof" | "typeof" | "__typeof__"),
        ")" => after.is_empty() && first >= range.0 + 3 && at(first - 2) == "void",
        _ => test(before) && (test(after) || after == "?"),
    }
}

impl<'a> Reader<'a> {
    fn tokens(&self, id: usize) -> &'a [Token] {
        let (scans, definitions, ..) = self.program;
        &scans[definitions[id].file].tokens
    }

    fn site(&self, id: usize, index: usize) -> String {
        let (scans, definitions, ..) = self.program;
        let scan = &scans[definitions[id].file];
        format!("{}:{}", scan.path, scan.tokens[index].line)
    }

    fn names(&self, id: usize) -> Rc<Names> {
        if let Some(names) = self.names.borrow().get(&id) {
            return Rc::clone(names);
        }
        let names = Rc::new(Names::new(self.program, self.initialiser, id));
        self.names.borrow_mut().insert(id, Rc::clone(&names));
        names
    }

    fn keys_of(&self, tag: &str) -> Vec<Held> {
        let of = |key: &&String| key.split_once('.').is_some_and(|(own, _)| own == tag);
        self.keys
            .iter()
            .filter(of)
            .cloned()
            .map(Held::Key)
            .collect()
    }

    /// What an object may hold that `name` points at.
    fn held_by(&self, names: &Names, name: &str) -> Vec<Held> {
        match names.frame.types.get(name) {
            Some(tag) => self.keys_of(tag),
            None if names.frame.untyped.contains(name) => vec![Held::Any],
            None => Vec::new(),
        }
    }

    /// The condvars of the `struct`s an expression names.
    fn held_in(&self, tokens: &[Token], range: (usize, usize)) -> Vec<Held> {
        texts(tokens, range)
            .windows(2)
            .filter(|pair| pair[0] == "struct")
            .flat_map(|pair| self.keys_of(pair[1]))
            .collect()
    }

    /// Where a function may leave the address in a parameter: in memory, in its
    /// result, or with a call that is not read.
    fn publishes(&self, id: usize, position: usize) -> Reach {
        if let Some(known) = self.publishes.borrow().get(&(id, position)) {
            return *known;
        }
        // Until it is known, and so in a recursion.
        self.publishes
            .borrow_mut()
            .insert((id, position), Reach::Met);
        let found = self.leaves_elsewhere(id, position);
        self.publishes.borrow_mut().insert((id, position), found);
        found
    }

    fn leaves_elsewhere(&self, id: usize, position: usize) -> Reach {
        let (_, definitions, _, unseen) = self.program;
        let names = self.names(id);
        let tokens = self.tokens(id);
        let body = (definitions[id].body.0 + 1, definitions[id].body.1);
        let Some(parameter) = names.parameters.get(position) else {
            return Reach::Met;
        };
        if unseen.included_code(id).is_some() || !names.pointers.contains(parameter) {
            return Reach::Met;
        }
        let calls = program_calls(self.program, id, body);
        let mut own = BTreeSet::from([parameter.clone()]);
        let mut kept = BTreeSet::new();
        loop {
            let before = own.len();
            for call in &calls {
                for (at, range) in call.arguments.iter().enumerate() {
                    if self.keeps(tokens, call, at, &names) {
                        kept.insert(uncast(tokens, *range).1 - 1);
                        kept.insert(uncast(tokens, *range).0 + 1);
                    }
                }
            }
            for index in body.0..body.1 {
                if let Some(Some(value)) = write_of(tokens, index)
                    && names.pointers.contains(&tokens[index].text)
                {
                    let value = (value, initializer_end(tokens, value - 1, body.1));
                    if names
                        .pointed(tokens, value)
                        .is_some_and(|name| own.contains(&name))
                    {
                        kept.insert(uncast(tokens, value).1 - 1);
                        own.insert(tokens[index].text.clone());
                    }
                }
            }
            if own.len() == before {
                break;
            }
        }
        // Statement by statement, so that a test is seen as one.
        let mut found = Reach::Kept;
        let mut start = body.0;
        for end in body.0..=body.1 {
            if end < body.1 && !matches!(tokens[end].text.as_str(), ";" | "{" | "}") {
                continue;
            }
            for index in start..end {
                let member = index > start && matches!(&*tokens[index - 1].text, "." | "->");
                if own.contains(&tokens[index].text)
                    && !member
                    && !kept.contains(&index)
                    && !names.frame.declared.contains(&index)
                    && (write_of(tokens, index).is_none() || tokens[index - 1].text == "=")
                    && !only_looks(tokens, self.test_around(tokens, (start, end), index), index)
                {
                    found = found.max(self.reach(id, &calls, index));
                }
            }
            start = end + 1;
        }
        found
    }

    /// Who gets the address the name at `index` stands for, where that is
    /// somebody.
    fn reach(&self, id: usize, calls: &[Call], index: usize) -> Reach {
        let (_, definitions, _, unseen) = self.program;
        let file = definitions[id].file;
        let tokens = self.tokens(id);
        let names = self.names(id);
        let text = |index: usize| tokens[index].text.as_str();
        let mut found = Reach::Stored;
        for call in calls {
            if index <= call.name || call.close <= index {
                continue;
            }
            let name = text(call.name);
            if call.callees.is_empty() {
                let through = self.variables.contains(name)
                    || names.parameters.iter().any(|parameter| parameter == name)
                    || names.frame.declared.iter().any(|at| text(*at) == name);
                let given = call.arguments.iter().any(|range| {
                    match texts(tokens, uncast(tokens, *range)).as_slice() {
                        [name] | ["&", name] => !unseen.candidates(file, name).is_empty(),
                        _ => false,
                    }
                });
                if !unseen.has_role(name) && (through || given) {
                    return Reach::Met;
                }
            } else if call.spawned.is_none()
                && let Some(at) = call
                    .arguments
                    .iter()
                    .position(|(start, end)| *start <= index && index < *end)
            {
                for callee in &call.callees {
                    found = found.max(self.publishes(*callee, at));
                }
            }
        }
        // `x->f(p)`, `(*f)(p)`, `f[i](p)`.
        let start = definitions[id].body.0;
        let mut depth = 0usize;
        for open in (start + 1..index).rev() {
            match text(open) {
                ")" | "]" => depth += 1,
                "[" => depth = depth.saturating_sub(1),
                "(" if depth > 0 => depth -= 1,
                "(" => {
                    let member =
                        is_identifier(text(open - 1)) && matches!(text(open - 2), "." | "->");
                    if member || matches!(text(open - 1), ")" | "]") {
                        return Reach::Met;
                    }
                }
                ";" | "{" | "}" => break,
                _ => {}
            }
        }
        found
    }

    /// The test of an `if` or `while` that `index` stands in, or the statement.
    fn test_around(
        &self,
        tokens: &[Token],
        (start, end): (usize, usize),
        index: usize,
    ) -> (usize, usize) {
        (start + 1..index)
            .rev()
            .filter(|open| {
                tokens[*open].text == "(" && matches!(&*tokens[open - 1].text, "if" | "while")
            })
            .find_map(|open| {
                matching(tokens, open, "(", ")")
                    .filter(|close| index < *close && *close <= end)
                    .map(|close| (open + 1, close))
            })
            .unwrap_or((start, end))
    }

    fn deallocates(&self, call: &Call, text: &str) -> bool {
        let (_, _, tables, unseen) = self.program;
        call.callees.is_empty()
            && tables.deallocators.contains(&text)
            && !unseen.macros.contains_key(text)
    }

    /// Whether a call leaves the address in its argument nowhere.
    fn keeps(&self, tokens: &[Token], call: &Call, at: usize, names: &Names) -> bool {
        let (_, _, _, unseen) = self.program;
        let text = tokens[call.name].text.as_str();
        if unseen.macros.contains_key(text) || call.spawned.is_some() {
            return false;
        }
        if call.callees.is_empty() {
            let plain = texts(tokens, uncast(tokens, call.arguments[at]))
                .iter()
                .enumerate()
                .all(|(index, word)| match *word {
                    "&" => index == 0,
                    word => is_identifier(word) || matches!(word, "." | "->" | "[" | "]"),
                });
            return plain && (unseen.has_role(text) || self.deallocates(call, text));
        }
        names.pointed(tokens, call.arguments[at]).is_some()
            && call
                .callees
                .iter()
                .all(|callee| self.publishes(*callee, at) == Reach::Kept)
    }

    /// The object that `name` of a file is, where it is one of the file's own.
    fn file_object(&self, id: usize, name: &str) -> Option<(String, BTreeSet<String>)> {
        let (scans, definitions, _, unseen) = self.program;
        let scan = &scans[definitions[id].file];
        let mut found: Option<(String, BTreeSet<String>)> = None;
        for (at, tag) in file_objects(scan) {
            if scan.tokens[at].text != name {
                continue;
            }
            if found.is_some() || scan.tokens[at + 1].text == "[" {
                return None;
            }
            let ready = initialised(scans, scan, at, &tag, self.initialiser, unseen);
            found = Some((tag, ready));
        }
        found
    }

    /// Where the pointer value `range` comes from.
    fn origin(&self, id: usize, names: &Names, range: (usize, usize)) -> Origin {
        let (_, definitions, tables, unseen) = self.program;
        let tokens = self.tokens(id);
        let range = uncast(tokens, range);
        if let Some(name) = names.pointed(tokens, range) {
            return Origin::Named(name);
        }
        let words = texts(tokens, range);
        let Some(first) = words.first().copied() else {
            return Origin::Found;
        };
        let at = |what: &str, index: usize| {
            Origin::Raw(format!("{what} at {}", self.site(id, index)), index, false)
        };
        let known = |what: &str, index: usize| {
            Origin::Raw(format!("{what} at {}", self.site(id, index)), index, true)
        };
        if first == "&" {
            if let [_, name] = words.as_slice()
                && names.variable(name).is_none()
                && !names
                    .frame
                    .declared
                    .iter()
                    .any(|index| tokens[*index].text == **name)
                && !names.parameters.iter().any(|parameter| parameter == name)
                && let Some((tag, ready)) = self.file_object(id, name)
                && !ready.is_empty()
            {
                let keys: BTreeSet<String> =
                    ready.iter().map(|field| format!("{tag}.{field}")).collect();
                if self
                    .keys_of(&tag)
                    .iter()
                    .all(|held| keys.iter().any(|key| *held == Held::Key(key.clone())))
                {
                    return Origin::Ready(keys);
                }
            }
            return known("the object whose address is taken", range.0);
        }
        if names.variable(first).is_some() && words.len() == 1 {
            return known("the object named", range.0);
        }
        // `(struct box[]) { … }`, and `p + 1`.
        if words.contains(&"{") {
            return known("the object made", range.0);
        }
        if top_level(tokens, range)
            .iter()
            .any(|(_, op)| matches!(*op, "+" | "-"))
        {
            return known("the object a step leads to", range.0);
        }
        let file = definitions[id].file;
        let made = |name: usize| {
            let text = tokens[name].text.as_str();
            if tables.allocators.contains(&text) && !unseen.macros.contains_key(text) {
                Some(at("the object allocated", name))
            } else if unseen.candidates(file, text).is_empty() && !unseen.has_role(text) {
                let close = matching(tokens, name + 1, "(", ")").unwrap_or(range.1);
                // `container_of(p, struct box, member)` and the like.
                let finds = arguments(tokens, name + 1, close)
                    .iter()
                    .any(|range| texts(tokens, *range).first() == Some(&"struct"));
                (!finds).then(|| at("the object got from the call, which is not read,", name))
            } else {
                None
            }
        };
        let calls = calls_in(tokens, range.0, range.1);
        if let Some((name, _, close)) = calls.first()
            && *name == range.0
            && close + 1 == range.1
        {
            return made(*name).unwrap_or(if unseen.has_role(first) {
                Origin::Found
            } else {
                Origin::Result(*name)
            });
        }
        // A call through a pointer.
        if words.last() == Some(&")")
            && let Some(open) = (range.0 + 1..range.1).find(|open| {
                tokens[*open].text == "(" && matching(tokens, *open, "(", ")") == Some(range.1 - 1)
            })
            && !matches!(first, "(" | "*")
        {
            return at("the object got from the call through a pointer", open);
        }
        calls
            .iter()
            .filter(|(name, _, _)| {
                // Not in an argument or an index.
                let mut depth = 0isize;
                (range.0..*name).rev().all(|index| {
                    match tokens[index].text.as_str() {
                        ")" | "]" => depth += 1,
                        "(" if depth == 0 => {
                            return !(index > range.0 && is_identifier(&tokens[index - 1].text));
                        }
                        "[" if depth == 0 => return false,
                        "(" | "[" => depth -= 1,
                        _ => {}
                    }
                    true
                })
            })
            .find_map(|(name, _, _)| made(*name))
            .unwrap_or(Origin::Found)
    }
}

/// The names a file declares outside every function other than functions.
fn file_variables(scan: &FileScan) -> Vec<String> {
    let tokens = scan.tokens.as_slice();
    let mut found = Vec::new();
    let mut depth = 0usize;
    for index in 0..tokens.len() {
        let at = |ahead: usize| {
            tokens
                .get(index + ahead)
                .map_or("", |token| token.text.as_str())
        };
        match at(0) {
            // `(*NAME)(…)`, and `(*NAME[…])(…)`.
            "(" if at(1) == "*" && is_identifier(at(2)) && matches!(at(3), ")" | "[") => {
                found.push(at(2).to_owned());
                depth += 1;
            }
            "{" | "(" => depth += 1,
            "}" | ")" => depth = depth.saturating_sub(1),
            name if depth == 0 && is_identifier(name) && matches!(at(1), ";" | "=" | "[") => {
                found.push(name.to_owned());
            }
            _ => {}
        }
    }
    found
}

/// The objects of a `struct` type a file declares outside every function, by
/// the token of the name, with the tag. A declaration that starts no storage
/// (`extern`) is left out.
pub(super) fn file_objects(scan: &FileScan) -> Vec<(usize, String)> {
    let tokens = scan.tokens.as_slice();
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for index in 0..tokens.len() {
        match at(index) {
            "{" | "(" => depth += 1,
            "}" | ")" => {
                depth = depth.saturating_sub(1);
                if depth == 0 && at(index) == "}" && at(index + 1) != ";" && at(index + 1) != "," {
                    start = index + 1;
                }
            }
            ";" if depth == 0 => start = index + 1,
            "struct" if depth == 0 => {
                let words = texts(tokens, (start, index));
                if words
                    .iter()
                    .any(|word| matches!(*word, "extern" | "typedef"))
                {
                    continue;
                }
                let mut name = index + 2;
                while is_identifier(at(name)) && matches!(at(name + 1), ";" | "=" | "[" | ",") {
                    found.push((name, at(index + 1).to_owned()));
                    name = initializer_end(tokens, name, tokens.len());
                    if at(name) != "," {
                        break;
                    }
                    name += 1;
                }
            }
            _ => {}
        }
    }
    found
}

/// How an expression's value is used.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Statement,
    Test,
    Return,
}

fn raw(name: &str, escaped: bool) -> Raw {
    Raw {
        names: BTreeSet::from([name.to_owned()]),
        escaped,
        variable: None,
    }
}

impl Reader<'_> {
    /// The objects a body declares, as they are before their declarations.
    fn begin(&self, id: usize, state: &mut State) {
        let names = self.names(id);
        for variable in &names.variables {
            self.declare(id, variable, state);
        }
    }

    fn declare(&self, id: usize, variable: &Variable, state: &mut State) {
        let name = &variable.name;
        state
            .raw
            .retain(|(_, _, at), raw| raw.variable.as_ref() != Some(name) || *at != variable.at);
        if variable.single {
            state.forget(name);
        }
        let site = format!("the object declared at {}", self.site(id, variable.at));
        for held in self.keys_of(&variable.tag) {
            let Held::Key(key) = &held else { continue };
            let made = key
                .split_once('.')
                .is_some_and(|(_, field)| variable.ready.contains(field));
            if made && variable.single {
                state.ready.insert((name.clone(), key.clone()));
            } else {
                let object = Raw {
                    variable: Some(name.clone()),
                    ..raw(name, false)
                };
                state.raw.insert((held, site.clone(), variable.at), object);
            }
        }
    }

    /// `name` now points at what `origin` says.
    fn assign(
        &self,
        names: &Names,
        name: &str,
        origin: &Origin,
        value: &[Held],
        state: &mut State,
    ) {
        let held = self.held_by(names, name);
        // A `void *` that is read as a pointer to a `struct` holds that one's.
        let split = |id: Id, raw: Raw| -> Vec<(Id, Raw)> {
            if id.0 == Held::Any && !held.is_empty() {
                let (_, site, at) = id;
                held.iter()
                    .map(|held| ((held.clone(), site.clone(), at), raw.clone()))
                    .collect()
            } else {
                vec![(id, raw)]
            }
        };
        match origin {
            Origin::Named(source) if source == name => {}
            Origin::Named(source) => {
                let ready: Vec<Place> = state
                    .ready
                    .iter()
                    .filter(|(of, _)| of == source)
                    .map(|(_, key)| (name.to_owned(), key.clone()))
                    .collect();
                state.forget(name);
                let own: Vec<Id> = state
                    .raw
                    .iter()
                    .filter(|(_, raw)| raw.names.contains(source))
                    .map(|(id, _)| id.clone())
                    .collect();
                // A pointer to a type that is not read.
                let known = !own.is_empty()
                    || !ready.is_empty()
                    || names.frame.types.contains_key(source)
                    || names.frame.untyped.contains(source);
                for id in own {
                    if let Some(mut raw) = state.raw.remove(&id) {
                        raw.names.insert(name.to_owned());
                        state.raw.extend(split(id, raw));
                    }
                }
                state.ready.extend(ready);
                if !known {
                    let site = format!("the object `{source}` points at, whose type is not read");
                    for held in held {
                        state.add((held, site.clone(), 0), raw(name, true));
                    }
                }
            }
            Origin::Ready(keys) => {
                state.forget(name);
                state
                    .ready
                    .extend(keys.iter().map(|key| (name.to_owned(), key.clone())));
            }
            Origin::Raw(site, at, escaped) => {
                state.forget(name);
                let all = if held == [Held::Any] && !value.is_empty() {
                    value
                } else {
                    &held
                };
                for held in all {
                    state.add((held.clone(), site.clone(), *at), raw(name, *escaped));
                }
            }
            Origin::Result(call) => {
                state.forget(name);
                let own: Vec<Id> = state
                    .raw
                    .iter()
                    .filter(|((_, _, at), raw)| at == call && raw.names.contains(RETURNED))
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in own {
                    if let Some(mut raw) = state.raw.remove(&id) {
                        raw.names.remove(RETURNED);
                        raw.names.insert(name.to_owned());
                        state.raw.extend(split(id, raw));
                    }
                }
            }
            Origin::Found => state.forget(name),
        }
    }

    /// The state a call enters its callee with.
    fn handed_down(&self, id: usize, call: &Call, callee: usize, state: &State) -> State {
        let names = self.names(id);
        let inner_names = self.names(callee);
        let tokens = self.tokens(id);
        let mut inner = State {
            lost: state.lost.clone(),
            ..State::default()
        };
        let arguments: Vec<(usize, usize)> = match call.spawned {
            Some(handed) => handed.into_iter().collect(),
            None => call.arguments.clone(),
        };
        let mut of: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (range, parameter) in arguments.iter().zip(&inner_names.parameters) {
            let origin = self.origin(id, &names, *range);
            if !inner_names.pointers.contains(parameter) {
                // More than its assignments change it.
                if let (Origin::Raw(site, ..), Some(tag)) =
                    (&origin, inner_names.frame.types.get(parameter))
                {
                    for held in self.keys_of(tag) {
                        inner.lose(held, site);
                    }
                }
                continue;
            }
            match origin {
                Origin::Named(name) => {
                    let ready = state.ready.iter().filter(|(own, _)| *own == name);
                    inner
                        .ready
                        .extend(ready.map(|(_, key)| (parameter.clone(), key.clone())));
                    let known = names.frame.types.contains_key(&name)
                        || names.frame.untyped.contains(&name)
                        || state.raw.values().any(|raw| raw.names.contains(&name));
                    if !known {
                        let origin = Origin::Raw(
                            format!("the object `{name}` points at, whose type is not read,"),
                            0,
                            true,
                        );
                        self.assign(&inner_names, parameter, &origin, &[], &mut inner);
                    }
                    of.entry(name).or_default().insert(parameter.clone());
                }
                Origin::Result(at) => {
                    // The result of a call in the argument.
                    for ((held, site, from), raw) in &state.raw {
                        if *from == at && raw.names.contains(RETURNED) {
                            inner.lose(held.clone(), site);
                        }
                    }
                }
                Origin::Found => {}
                origin => self.assign(&inner_names, parameter, &origin, &[], &mut inner),
            }
        }
        for ((held, site, at), object) in &state.raw {
            let known: BTreeSet<String> = object
                .names
                .iter()
                .filter_map(|name| of.get(name))
                .flatten()
                .cloned()
                .collect();
            let named = || {
                arguments.iter().any(|range| {
                    texts(tokens, *range)
                        .iter()
                        .any(|word| object.names.contains(*word))
                })
            };
            if !known.is_empty() {
                let handed = Raw {
                    names: known,
                    escaped: object.escaped || call.spawned.is_some(),
                    variable: None,
                };
                inner.raw.insert((held.clone(), site.clone(), *at), handed);
            } else if object.escaped || named() {
                inner.lose(held.clone(), site);
            }
        }
        inner
    }

    fn enter(&mut self, id: usize, state: State) {
        match self.entries.get_mut(&id) {
            Some(entry) => {
                let before = entry.clone();
                entry.join(&state);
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

    /// A use of the condvar an argument points at.
    fn uses(&mut self, id: usize, call: &Call, state: &State) {
        if self.summarising {
            return;
        }
        let names = self.names(id);
        let tokens = self.tokens(id);
        let Some(range) = call.arguments.first() else {
            return;
        };
        let Some(((name, key), indexed)) = names.condvar(tokens, *range) else {
            // `x->cond`, a pointer to a condvar somewhere else. Any other form
            // has no field key, and is undecided already.
            let words = texts(tokens, uncast(tokens, *range)).concat();
            self.reached
                .entry((id, call.name))
                .or_insert_with(|| format!("what `{words}` points at, which is not followed"));
            return;
        };
        let single = names.single(&name) && !indexed;
        match state.refuse(&name, single, &key) {
            Some(site) => {
                self.reached
                    .entry((id, call.name))
                    .or_insert_with(|| site.clone());
            }
            None if !(single && state.ready.contains(&(name, key.clone()))) => {
                self.open.insert((id, call.name), key);
            }
            None => {}
        }
    }

    fn is_use(&self, name: &str) -> bool {
        let (_, _, tables, _) = self.program;
        let roles = &tables.roles;
        [
            roles.wait.as_str(),
            &roles.timed_wait,
            &roles.signal,
            &roles.cond_destroy,
            tables.broadcast,
        ]
        .contains(&name)
    }

    /// The ways a call ends, by its result, with the condvars it makes ready
    /// as the caller names them.
    fn outcomes(&self, id: usize, call: &Call) -> Vec<Outcome> {
        let (_, _, tables, unseen) = self.program;
        let tokens = self.tokens(id);
        let names = self.names(id);
        let text = tokens[call.name].text.as_str();
        let site = format!("the init at {}, which failed", self.site(id, call.name));
        let outcome = |value, ready, undo| Outcome {
            value,
            ready,
            undo,
            back: BTreeMap::new(),
            site: site.clone(),
        };
        if unseen.macros.contains_key(text) || call.spawned.is_some() {
            return Vec::new();
        }
        if text == tables.roles.cond_init && call.callees.is_empty() {
            let place = call
                .arguments
                .first()
                .and_then(|range| names.condvar(tokens, *range))
                .filter(|((name, _), indexed)| names.single(name) && !indexed);
            return place.map_or_else(Vec::new, |(place, _)| {
                let place = BTreeSet::from([place]);
                vec![
                    outcome(Value::Is(0), place.clone(), BTreeSet::new()),
                    outcome(Value::NotZero, BTreeSet::new(), place),
                ]
            });
        }
        let [callee] = call.callees[..] else {
            return Vec::new();
        };
        let Some(returns) = self.returns.get(&callee) else {
            return Vec::new();
        };
        if returns.iter().all(|(_, ready)| ready.is_empty()) {
            return Vec::new();
        }
        returns
            .iter()
            .map(|(value, ready)| {
                let ready = ready
                    .iter()
                    .filter_map(|(position, key)| {
                        let range = call.arguments.get(*position)?;
                        Some((names.pointed(tokens, *range)?, key.clone()))
                    })
                    .collect();
                outcome(*value, ready, BTreeSet::new())
            })
            .collect()
    }

    /// The variable that alone receives a call's result, or `None` where nothing
    /// does.
    fn receiver(&self, id: usize, range: (usize, usize), call: &Call, role: Role) -> Received {
        let (_, _, tables, unseen) = self.program;
        let names = self.names(id);
        let tokens = self.tokens(id);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        let mut whole = uncast(tokens, range);
        if texts(tokens, whole).starts_with(&["(", "void", ")"]) {
            whole = uncast(tokens, (whole.0 + 3, whole.1));
        }
        let truth =
            tables.truth_macros.contains(&at(range.0)) && !unseen.macros.contains_key(at(range.0));
        if role == Role::Statement && (whole == (call.name, call.close + 1) || truth) {
            return Received::Nothing;
        }
        if call.name >= range.0 + 2
            && at(call.name - 1) == "="
            && names.values.contains(at(call.name - 2))
            && initializer_end(tokens, call.name - 1, range.1) == call.close + 1
        {
            return Received::By(at(call.name - 2).to_owned());
        }
        Received::Elsewhere
    }

    fn expression(
        &mut self,
        id: usize,
        range: (usize, usize),
        mut state: State,
        role: Role,
    ) -> Option<State> {
        let (_, _, tables, unseen) = self.program;
        let tokens = self.tokens(id);
        let names = self.names(id);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        state.results.retain(|name, _| !name.starts_with('@'));
        for variable in &names.variables {
            if variable.automatic && range.0 <= variable.at && variable.at < range.1 {
                self.declare(id, variable, &mut state);
            }
        }
        let bare = calls_in(tokens, range.0, range.1);
        let skipped = evaluated::may_be_skipped(tokens, range, &bare, &unseen.macros);
        let calls = program_calls(self.program, id, range);
        let loose = loose_calls(tokens, range, &calls, unseen);
        let written: Vec<(usize, Option<usize>)> = (range.0..range.1)
            .filter(|index| {
                is_identifier(at(*index)) && !matches!(at(index.wrapping_sub(1)), "." | "->")
            })
            .filter_map(|index| Some((index, write_of(tokens, index)?)))
            .collect();
        let mut kept: BTreeSet<usize> = BTreeSet::new();
        let mut results: Vec<(String, Vec<Outcome>)> = Vec::new();
        let mut consumed: BTreeSet<usize> = BTreeSet::new();
        let mut live = true;
        for call in &calls {
            let text = at(call.name);
            let sure = !skipped.contains(&call.name)
                && !loose.contains(&call.name)
                && !unseen.macros.contains_key(text);
            if self.is_use(text) {
                self.uses(id, call, &state);
            }
            for callee in &call.callees {
                if self.relevant.contains(callee) && !self.summarising {
                    let inner = self.handed_down(id, call, *callee, &state);
                    self.enter(*callee, inner);
                }
            }
            for (position, argument) in call.arguments.iter().enumerate() {
                let bare = uncast(tokens, *argument);
                if self.keeps(tokens, call, position, &names) {
                    kept.insert(bare.0 + 1);
                    kept.insert(bare.1.saturating_sub(1));
                }
                // `make_box(&p)`.
                if call.callees.is_empty()
                    && !unseen.has_role(text)
                    && let ["&", name] = texts(tokens, bare).as_slice()
                    && names.variable(name).is_none()
                    && let Some(tag) = names.frame.types.get(*name)
                {
                    let site = format!(
                        "the object got from the call, which is not read, at {}",
                        self.site(id, call.name)
                    );
                    for held in self.keys_of(tag) {
                        state.lose(held, &site);
                    }
                }
            }
            if sure
                && self.deallocates(call, text)
                && let Some(name) = call
                    .arguments
                    .first()
                    .and_then(|range| names.pointed(tokens, *range))
            {
                state.end(&name);
            }
            // `memset(&b, …)`, and of its condvar alone.
            if call.callees.is_empty()
                && tables.overwriters.contains(&text)
                && let Some(range) = call.arguments.first()
                && let Some(name) = names
                    .pointed(tokens, *range)
                    .or_else(|| Some(names.condvar(tokens, *range)?.0.0))
            {
                self.overwrite(id, &names, &name, call.name, &mut state);
            }
            for callee in &call.callees {
                let Some(leaves) = self.leaves.get(callee).cloned() else {
                    continue;
                };
                for (key, site) in &leaves.lost {
                    state.lose(Held::Key(key.clone()), site);
                }
                for (held, site) in &leaves.returned {
                    if call.spawned.is_some() {
                        state.lose(held.clone(), site);
                    } else {
                        state.add(
                            (held.clone(), site.clone(), call.name),
                            raw(RETURNED, false),
                        );
                    }
                }
            }
            let mut outcomes = self.outcomes(id, call);
            let changes = |place: &Place| {
                written
                    .iter()
                    .any(|(index, _)| at(*index) == place.0 && at(index.wrapping_sub(1)) != "*")
            };
            for outcome in &mut outcomes {
                outcome.ready.retain(|place| !changes(place));
                outcome.undo.retain(|place| !changes(place));
            }
            if !outcomes.is_empty()
                && !loose.contains(&call.name)
                && !unseen.macros.contains_key(text)
            {
                let received = self.receiver(id, range, call, role);
                let direct = outcomes.iter().any(|outcome| !outcome.undo.is_empty());
                let always: BTreeSet<Place> = outcomes[0]
                    .ready
                    .iter()
                    .filter(|place| {
                        direct || outcomes.iter().all(|outcome| outcome.ready.contains(place))
                    })
                    .cloned()
                    .collect();
                let taken = sure && !(direct && matches!(received, Received::Elsewhere));
                if taken {
                    for place in &always {
                        let ended = state.init(place);
                        for outcome in &mut outcomes {
                            if outcome.undo.contains(place) {
                                outcome.back.extend(ended.clone());
                            }
                        }
                    }
                } else {
                    // What was ready before a failed `init` is not after it.
                    for outcome in &mut outcomes {
                        outcome.undo.retain(|place| state.ready.contains(place));
                    }
                }
                match received {
                    Received::Nothing => {}
                    Received::By(name) if sure => results.push((name, outcomes)),
                    Received::By(_) | Received::Elsewhere => {
                        state.results.insert(format!("@{}", call.name), outcomes);
                    }
                }
            }
            live &= !(sure && tables.exits.contains(&text));
        }
        self.escapes(id, (range, role), &calls, &written, kept, &mut state);
        for (index, value) in &written {
            self.write(id, range, (*index, *value), &mut consumed, &mut state);
        }
        state.results.extend(results);
        self.leftovers(id, range, &calls, &consumed, &mut state, role);
        live.then_some(state)
    }

    /// Every name whose address the expression puts where others find it.
    fn escapes(
        &self,
        id: usize,
        (range, role): ((usize, usize), Role),
        calls: &[Call],
        written: &[(usize, Option<usize>)],
        mut kept: BTreeSet<usize>,
        state: &mut State,
    ) {
        let tokens = self.tokens(id);
        let names = self.names(id);
        let text = |index: usize| tokens[index].text.as_str();
        for (index, value) in written {
            // `q = p`, both read.
            if let Some(value) = value
                && names.pointers.contains(text(*index))
                && (*index == range.0
                    || text(index - 1) != "*"
                    || names.frame.declared.contains(index))
            {
                let value = (*value, initializer_end(tokens, value - 1, range.1));
                if names.pointed(tokens, value).is_some() {
                    kept.insert(uncast(tokens, value).1 - 1);
                }
            }
        }
        if role == Role::Return && names.pointed(tokens, range).is_some() {
            kept.insert(uncast(tokens, range).1 - 1);
        }
        for index in range.0..range.1 {
            let member = index > range.0 && matches!(text(index - 1), "." | "->");
            if member
                || kept.contains(&index)
                || names.frame.declared.contains(&index)
                || written.iter().any(|(at, _)| *at == index)
                || !state
                    .raw
                    .values()
                    .any(|raw| raw.names.contains(text(index)))
                || only_looks(tokens, range, index)
            {
                continue;
            }
            if self.reach(id, calls, index) == Reach::Met {
                for ((held, site, _), raw) in &state.raw {
                    if raw.names.contains(text(index))
                        && let Held::Key(key) = held
                    {
                        self.met
                            .borrow_mut()
                            .entry(key.clone())
                            .or_insert_with(|| site.clone());
                    }
                }
            }
            state.escape(text(index));
        }
    }

    /// One assignment.
    fn write(
        &self,
        id: usize,
        range: (usize, usize),
        (index, value): (usize, Option<usize>),
        consumed: &mut BTreeSet<usize>,
        state: &mut State,
    ) {
        let tokens = self.tokens(id);
        let names = self.names(id);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        let name = at(index);
        let declares = names.frame.declared.contains(&index);
        let through = !declares && index > range.0 && at(index - 1) == "*";
        // A copy over a whole object holds no condvar.
        if through || (names.variable(name).is_some() && !declares) {
            return self.overwrite(id, &names, name, index, state);
        }
        // The write may stand where it is not made.
        let guarded = (range.0..index).any(|index| evaluated::is_guard(at(index)));
        let before = guarded.then(|| state.clone());
        state.results.remove(name);
        let value = value.map(|value| (value, initializer_end(tokens, value - 1, range.1)));
        let origin = value.map(|value| self.origin(id, &names, value));
        let held = value.map_or_else(Vec::new, |value| self.held_in(tokens, value));
        if let Some(Origin::Raw(_, at, _) | Origin::Result(at)) = &origin
            && (names.pointers.contains(name) || names.frame.types.contains_key(name))
        {
            consumed.insert(*at);
        }
        if names.pointers.contains(name) {
            let stepped = Origin::Raw(
                format!("the object a step leads to at {}", self.site(id, index)),
                index,
                true,
            );
            self.assign(
                &names,
                name,
                origin.as_ref().unwrap_or(&stepped),
                &held,
                state,
            );
            // `x->f = p = …` and `f(p = …)`.
            let end = value.map_or(index + 1, |(_, end)| end);
            let (mut first, mut last) = (index, end);
            while first > range.0 && last < range.1 && at(first - 1) == "(" && at(last) == ")" {
                first -= 1;
                last += 1;
            }
            let stored = first > range.0 && matches!(at(first - 1), "=" | "(" | "," | "return");
            if stored && !declares {
                state.escape(name);
            }
        } else if let Some(tag) = names.frame.types.get(name)
            && names.variable(name).is_none()
            && let Some(Origin::Raw(site, ..)) = &origin
        {
            // A pointer more than its assignments change.
            for held in self.keys_of(tag) {
                state.lose(held, site);
            }
        }
        if let Some(before) = before {
            state.join(&before);
        }
    }

    /// What `name` stands for, or points at, is written over at `index`.
    fn overwrite(&self, id: usize, names: &Names, name: &str, index: usize, state: &mut State) {
        let site = format!("the copy at {}", self.site(id, index));
        for held in self.held_by(names, name) {
            let Held::Key(key) = &held else { continue };
            // By whatever name it is known.
            state.ready.retain(|(_, other)| other != key);
            let object = Raw {
                variable: names.variable(name).map(|_| name.to_owned()),
                ..raw(name, true)
            };
            state.raw.insert((held, site.clone(), index), object);
        }
    }

    /// The objects made in the expression that no pointer was assigned.
    fn leftovers(
        &self,
        id: usize,
        range: (usize, usize),
        calls: &[Call],
        consumed: &BTreeSet<usize>,
        state: &mut State,
        role: Role,
    ) {
        let (_, _, tables, unseen) = self.program;
        let tokens = self.tokens(id);
        let names = self.names(id);
        let mut result = None;
        if role == Role::Return && range.0 < range.1 {
            match self.origin(id, &names, range) {
                Origin::Named(name) => {
                    for raw in state.raw.values_mut() {
                        if raw.names.contains(&name) {
                            raw.names.insert(RETURNED.to_owned());
                        }
                    }
                }
                Origin::Raw(site, at, _) => {
                    if let Some(tag) = &names.returns {
                        let named = self.held_in(tokens, range);
                        let held = match self.keys_of(tag) {
                            _ if !named.is_empty() => named,
                            keys if tag.is_empty() || !keys.is_empty() => {
                                if keys.is_empty() {
                                    vec![Held::Any]
                                } else {
                                    keys
                                }
                            }
                            keys => keys,
                        };
                        for held in held {
                            state.add((held, site.clone(), at), raw(RETURNED, false));
                        }
                    }
                    result = Some(at);
                }
                Origin::Result(at) => result = Some(at),
                Origin::Ready(_) | Origin::Found => {}
            }
        }
        let whole = uncast(tokens, range);
        for call in calls {
            let text = tokens[call.name].text.as_str();
            let dropped = role == Role::Statement && whole == (call.name, call.close + 1);
            if result == Some(call.name) {
                continue;
            }
            // An allocation that names its `struct`.
            if tables.allocators.contains(&text)
                && !unseen.macros.contains_key(text)
                && !consumed.contains(&call.name)
                && !dropped
            {
                let site = format!("the object allocated at {}", self.site(id, call.name));
                for held in self.held_in(tokens, (call.name, call.close)) {
                    state.lose(held, &site);
                }
            }
            let left: Vec<Id> = state
                .raw
                .iter()
                .filter(|((_, _, at), raw)| *at == call.name && raw.names.contains(RETURNED))
                .map(|(id, _)| id.clone())
                .collect();
            for id in left {
                state.raw.remove(&id);
                if !dropped {
                    state.lose(id.0, &id.1);
                }
            }
        }
    }

    /// What a test that came out `taken` says.
    fn refine(&self, id: usize, range: (usize, usize), taken: bool, state: &mut State) {
        let (_, _, tables, unseen) = self.program;
        let tokens = self.tokens(id);
        let names = self.names(id);
        let (mut start, mut end) = uncast(tokens, range);
        let text = |index: usize| tokens[index].text.as_str();
        if start >= end {
            return;
        }
        if tables.truth_macros.contains(&text(start))
            && !unseen.macros.contains_key(text(start))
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
                let constant =
                    |range: (usize, usize)| constant(&texts(tokens, uncast(tokens, range)));
                if let Some(bound) = constant((index + 1, end)) {
                    test = (op, bound);
                    end = *index;
                } else if let Some(bound) = constant((start, *index)) {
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
        // What is compared: a name, a call, or an assignment of either.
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
            if names.pointers.contains(name) {
                let null = !admits(Value::NotZero, test, taken);
                if null {
                    state.end(name);
                }
            }
            state.settle(name, |value| admits(value, test, taken));
        }
        if first + 1 < last && matching(tokens, first + 1, "(", ")") == Some(last - 1) {
            state.settle(&format!("@{first}"), |value| admits(value, test, taken));
        }
    }

    fn block(&mut self, id: usize, list: &[Stmt], state: State) -> Flow {
        let mut flow = Flow {
            normal: Some(state),
            ..Flow::default()
        };
        for stmt in list {
            let Some(state) = flow.normal.take() else {
                break;
            };
            let inner = self.statement(id, stmt, state);
            flow.normal = inner.normal;
            flow.breaks = join(flow.breaks, inner.breaks);
            flow.continues = join(flow.continues, inner.continues);
            flow.returns = join(flow.returns, inner.returns);
        }
        flow
    }

    /// The state on each arm of a test.
    fn test(
        &mut self,
        id: usize,
        range: Option<(usize, usize)>,
        state: Option<State>,
    ) -> (Option<State>, Option<State>) {
        let Some(range) = range else {
            // `for (;;)` ends by a `break`. What it leaves for other threads
            // counts though it never does.
            let other = state.clone().filter(|_| self.summarising);
            return (state, other);
        };
        let Some(state) = state.and_then(|state| self.expression(id, range, state, Role::Test))
        else {
            return (None, None);
        };
        let mut other = state.clone();
        let mut state = state;
        self.refine(id, range, true, &mut state);
        self.refine(id, range, false, &mut other);
        (Some(state), Some(other))
    }

    fn statement(&mut self, id: usize, stmt: &Stmt, state: State) -> Flow {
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
            Stmt::Expr(start, end) => {
                normal(self.expression(id, (*start, *end), state, Role::Statement))
            }
            Stmt::Return(start, end) => {
                let state = self.expression(id, (*start, *end), state, Role::Return);
                if let Some(state) = &state {
                    let returns = self.returned(id, (*start, *end), state);
                    self.returning.insert(*start, returns);
                }
                Flow {
                    returns: state,
                    ..Flow::default()
                }
            }
            Stmt::Block(list) => self.block(id, list, state),
            Stmt::Maybe(inner) => {
                let mut flow = self.statement(id, inner, state.clone());
                flow.normal = join(flow.normal, Some(state));
                flow
            }
            Stmt::If { cond, then, els } => {
                let (yes, no) = self.test(id, Some(*cond), Some(state));
                let left = yes.map_or_else(Flow::default, |state| self.statement(id, then, state));
                let right = match (els, no) {
                    (Some(els), Some(state)) => self.statement(id, els, state),
                    (_, no) => normal(no),
                };
                Flow {
                    normal: join(left.normal, right.normal),
                    breaks: join(left.breaks, right.breaks),
                    continues: join(left.continues, right.continues),
                    returns: join(left.returns, right.returns),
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
                    state =
                        state.and_then(|state| self.expression(id, *init, state, Role::Statement));
                }
                let Some(mut entry) = state else {
                    return Flow::default();
                };
                let once =
                    *plain && cond.is_some_and(|range| texts(self.tokens(id), range) == ["0"]);
                let last = *plain && !macro_loop;
                let mut returns = None;
                loop {
                    let (head, mut exit) = if last {
                        (Some(entry.clone()), None)
                    } else if macro_loop {
                        // The header may end the loop, or not.
                        let head = init.map_or(Some(entry.clone()), |init| {
                            self.expression(id, init, entry.clone(), Role::Statement)
                        });
                        (head.clone(), head)
                    } else {
                        self.test(id, *cond, Some(entry.clone()))
                    };
                    let flow =
                        head.map_or_else(Flow::default, |head| self.statement(id, body, head));
                    returns = join(returns, flow.returns);
                    let mut back = join(flow.normal, flow.continues);
                    if let Some(step) = step {
                        back = back
                            .and_then(|state| self.expression(id, *step, state, Role::Statement));
                    }
                    if last {
                        (back, exit) = self.test(id, *cond, back);
                    }
                    let exit = join(exit, flow.breaks);
                    let next = join(Some(entry.clone()), back.filter(|_| !once));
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

    /// The condvars ready at a `return`, by the value it returns.
    fn returned(&self, id: usize, range: (usize, usize), state: &State) -> Returns {
        let tokens = self.tokens(id);
        let names = self.names(id);
        let of = |ready: &BTreeSet<Place>| -> BTreeSet<(usize, String)> {
            ready
                .iter()
                .filter_map(|(name, key)| Some((*names.frame.parameters.get(name)?, key.clone())))
                .collect()
        };
        let range = uncast(tokens, range);
        let words = texts(tokens, range);
        if let Some(value) = constant(&words) {
            return vec![(Value::Is(value), of(&state.ready))];
        }
        let result = match words.as_slice() {
            [name] => (*name).to_owned(),
            [_, "(", ..] if matching(tokens, range.0 + 1, "(", ")") == Some(range.1 - 1) => {
                format!("@{}", range.0)
            }
            _ => String::new(),
        };
        match state.results.get(&result) {
            Some(outcomes) => outcomes
                .iter()
                .map(|outcome| {
                    let mut ready = of(&state.ready);
                    ready.extend(of(&outcome.ready));
                    for place in of(&outcome.undo) {
                        ready.remove(&place);
                    }
                    (outcome.value, ready)
                })
                .collect(),
            None => vec![(Value::Any, of(&state.ready))],
        }
    }

    /// Read `id` from `state`: the state it returns with, if it returns.
    fn run(&mut self, id: usize, mut state: State) -> Option<State> {
        let (scans, definitions, _, unseen) = self.program;
        let trees = self.trees;
        let parsed;
        let tree = match trees.get(&id) {
            Some(tree) => tree,
            None => {
                parsed = parse_body(&scans[definitions[id].file], &definitions[id]);
                &parsed
            }
        };
        self.returning.clear();
        self.begin(id, &mut state);
        match tree {
            Ok(tree) if unseen.included_code(id).is_none() => {
                let flow = self.block(id, tree, state);
                if let Some(end) = &flow.normal {
                    let returns = self.returned(id, (0, 0), end);
                    self.returning.insert(usize::MAX, returns);
                }
                join(flow.normal, flow.returns)
            }
            _ => Some(self.unread_body(id, state)),
        }
    }

    /// A body that is not read runs its expressions in any order: nothing in it
    /// is ready, and what it makes may be anywhere.
    fn unread_body(&mut self, id: usize, mut state: State) -> State {
        let (_, definitions, tables, _) = self.program;
        let names = self.names(id);
        let tokens = self.tokens(id);
        let body = (definitions[id].body.0 + 1, definitions[id].body.1);
        state.ready.clear();
        state.results.clear();
        let calls = program_calls(self.program, id, body);
        for index in body.0..body.1 {
            let Some(Some(value)) = write_of(tokens, index) else {
                continue;
            };
            let name = tokens[index].text.as_str();
            let value = (value, initializer_end(tokens, value - 1, body.1));
            if let Origin::Raw(site, ..) = self.origin(id, &names, value) {
                for held in self.held_by(&names, name) {
                    state.lose(held, &site);
                }
            }
        }
        for call in &calls {
            if tables.allocators.contains(&tokens[call.name].text.as_str()) {
                let site = format!("the object allocated at {}", self.site(id, call.name));
                for held in self.held_in(tokens, (call.name, call.close)) {
                    state.lose(held, &site);
                }
            }
            for callee in &call.callees {
                let leaves = self.leaves.get(callee).cloned().unwrap_or_default();
                for (key, site) in &leaves.lost {
                    state.lose(Held::Key(key.clone()), site);
                }
                for (held, site) in &leaves.returned {
                    state.lose(held.clone(), site);
                }
            }
        }
        for raw in state.raw.values_mut() {
            raw.escaped = true;
        }
        for call in &calls {
            if self.is_use(&tokens[call.name].text) {
                self.uses(id, call, &state);
            }
            for callee in &call.callees {
                if self.relevant.contains(callee) && !self.summarising {
                    let inner = self.handed_down(id, call, *callee, &state);
                    self.enter(*callee, inner);
                }
            }
        }
        state
    }

    /// The raw objects `id` and what it calls leave behind.
    fn left_by(&mut self, id: usize) -> Leaves {
        let mut leaves = Leaves::default();
        let Some(exit) = self.run(id, State::default()) else {
            return leaves;
        };
        let names = self.names(id);
        for ((held, site, _), raw) in &exit.raw {
            if raw.names.contains(RETURNED) {
                leaves.returned.insert(held.clone(), site.clone());
            }
            // What a parameter points at is its caller's to follow.
            let handed = raw
                .names
                .iter()
                .any(|name| names.parameters.contains(name) && names.variable(name).is_none());
            if raw.escaped
                && !handed
                && let Held::Key(key) = held
            {
                leaves
                    .lost
                    .entry(key.clone())
                    .or_insert_with(|| site.clone());
            }
        }
        for (key, site) in exit.lost {
            leaves.lost.entry(key).or_insert(site);
        }
        leaves
    }
}

/// Who receives the result of a call.
enum Received {
    Nothing,
    By(String),
    Elsewhere,
}

/// Every `destroy`, wait, signal and broadcast, by file and name token, that a
/// condvar no `init` made may reach, with the object that may hold it.
pub(super) fn read(
    program: Program<'_>,
    trees: &BTreeMap<usize, Result<Vec<Stmt>, String>>,
    graph: &Graph,
) -> BTreeMap<(String, usize), String> {
    let (scans, definitions, tables, unseen) = program;
    let initialiser = tables
        .refused_tokens
        .iter()
        .find(|(_, refusal)| *refusal == ReadRefusal::StaticInitializer)
        .map(|(token, _)| *token);
    let mut reader = Reader {
        program,
        trees,
        initialiser,
        relevant: graph.relevant.clone(),
        keys: BTreeSet::new(),
        names: RefCell::default(),
        publishes: RefCell::default(),
        variables: scans.iter().flat_map(file_variables).collect(),
        met: RefCell::default(),
        returns: BTreeMap::new(),
        leaves: BTreeMap::new(),
        entries: BTreeMap::new(),
        changed: BTreeSet::new(),
        summarising: true,
        returning: BTreeMap::new(),
        reached: BTreeMap::new(),
        open: BTreeMap::new(),
    };
    // The fields used as condvars, and those the program initialises at all.
    let mut begun: BTreeSet<String> = BTreeSet::new();
    for id in graph.relevant.iter().copied() {
        let names = reader.names(id);
        let tokens = reader.tokens(id);
        for call in program_calls(program, id, definitions[id].body) {
            let text = tokens[call.name].text.as_str();
            let init = text == tables.roles.cond_init;
            if (init || reader.is_use(text))
                && let Some(((_, key), _)) = call
                    .arguments
                    .first()
                    .and_then(|range| names.condvar(tokens, *range))
            {
                if init && !unseen.macros.contains_key(text) {
                    begun.insert(key.clone());
                }
                reader.keys.insert(key);
            }
        }
    }
    if reader.keys.is_empty() {
        return BTreeMap::new();
    }
    let tags: BTreeSet<String> = reader
        .keys
        .iter()
        .filter_map(|key| key.split_once('.'))
        .map(|(tag, _)| tag.to_owned())
        .collect();
    // Functions that name such a `struct` may make one.
    let mut domain = graph.relevant.clone();
    for (id, definition) in definitions.iter().enumerate() {
        let tokens = &scans[definition.file].tokens;
        let start = values::parameter_list(tokens, definition)
            .map_or(definition.body.0, |list| list.0.saturating_sub(5));
        if texts(tokens, (start, definition.body.1))
            .windows(2)
            .any(|pair| pair[0] == "struct" && tags.contains(pair[1]))
        {
            domain.insert(id);
        } else if returned_pointer(tokens, definition).is_some_and(|tag| tag.is_empty()) {
            // `void *new_object(…)`.
            domain.insert(id);
        }
    }
    for id in domain.iter().copied() {
        for variable in &reader.names(id).variables {
            let ready = variable.ready.iter();
            begun.extend(ready.map(|field| format!("{}.{field}", variable.tag)));
        }
    }

    // What each function initialises, from none up.
    let mut work = graph.relevant.clone();
    while let Some(id) = work.pop_first() {
        reader.run(id, State::default());
        let mut returns: Returns = std::mem::take(&mut reader.returning)
            .into_values()
            .flatten()
            .collect();
        returns.sort();
        returns.dedup();
        if reader.returns.get(&id) != Some(&returns) {
            reader.returns.insert(id, returns);
            work.extend(graph.callers.get(&id).into_iter().flatten().copied());
        }
    }
    reader.met.borrow_mut().clear();
    // The raw objects each function leaves, from none up.
    let mut work = domain.clone();
    while let Some(id) = work.pop_first() {
        let left = reader.left_by(id);
        let known = reader.leaves.entry(id).or_default();
        let before = (known.returned.len(), known.lost.len());
        for (held, site) in left.returned {
            known.returned.entry(held).or_insert(site);
        }
        for (key, site) in left.lost {
            known.lost.entry(key).or_insert(site);
        }
        if (known.returned.len(), known.lost.len()) != before {
            work.extend(graph.callers.get(&id).into_iter().flatten().copied());
        }
    }
    let mut anywhere: BTreeMap<String, String> = BTreeMap::new();
    for scan in scans {
        for (at, tag) in file_objects(scan) {
            if !tags.contains(&tag) {
                continue;
            }
            let ready = initialised(scans, scan, at, &tag, initialiser, unseen);
            begun.extend(ready.iter().map(|field| format!("{tag}.{field}")));
            let name = scan.tokens[at].text.as_str();
            let array = scan.tokens[at + 1].text == "[";
            let found = scan.tokens.windows(3).any(|three| {
                three[0].text == "&"
                    && three[1].text == name
                    && !matches!(three[2].text.as_str(), "." | "->")
            });
            if !array && !found {
                continue;
            }
            for held in reader.keys_of(&tag) {
                if let Held::Key(key) = held
                    && key
                        .split_once('.')
                        .is_none_or(|(_, field)| array || !ready.contains(field))
                {
                    let line = scan.tokens[at].line;
                    let site = format!("the object declared at {}:{line}", scan.path);
                    anywhere.entry(key).or_insert(site);
                }
            }
        }
    }

    reader.summarising = false;
    reader.reached.clear();
    reader.open.clear();
    let every: Vec<usize> = graph.relevant.iter().copied().collect();
    let starts = every.iter().copied().filter(|id| {
        graph.roots.contains(id) || graph.open.contains(id) || !graph.callers.contains_key(id)
    });
    let unnamed = |id: usize| {
        let definition = &definitions[id];
        let tokens = &scans[definition.file].tokens;
        definition
            .census
            .rsplit_once("::")
            .is_some_and(|(_, name)| {
                !unseen.replacements.contains(name)
                    && !tokens
                        .windows(2)
                        .any(|pair| pair[0].text == name && pair[1].text != "(")
            })
    };
    // What a caller that is not read hands over.
    let handed = |reader: &Reader<'_>, id: usize| {
        let names = reader.names(id);
        let mut state = State::default();
        let site = format!(
            "the object a caller that is not read hands the function at {}",
            reader.site(id, definitions[id].body.0)
        );
        for name in &names.parameters {
            if names.pointers.contains(name) {
                for held in reader.held_by(&names, name) {
                    let at = definitions[id].body.0;
                    state.add((held, format!("{site} as `{name}`"), at), raw(name, true));
                }
            }
        }
        state
    };
    for id in starts {
        // What a call through a pointer hands over is made in the program, and
        // nobody calls a static function that nothing names.
        let state = if graph.roots.contains(&id) || graph.open.contains(&id) || unnamed(id) {
            State::default()
        } else {
            handed(&reader, id)
        };
        reader.enter(id, state);
    }
    loop {
        while let Some(id) = reader.changed.pop_first() {
            let state = reader.entries[&id].clone();
            reader.run(id, state);
        }
        // Functions only a recursion calls, or only code no path reaches.
        let Some(id) = every
            .iter()
            .copied()
            .find(|id| !reader.entries.contains_key(id))
        else {
            break;
        };
        let state = handed(&reader, id);
        reader.enter(id, state);
    }
    // The raw objects that code on another path may find.
    let mut lose = |key: &String, site: &String| {
        anywhere.entry(key.clone()).or_insert_with(|| site.clone());
    };
    for (key, site) in reader.met.borrow().iter() {
        lose(key, site);
    }
    for (id, leaves) in &reader.leaves {
        for (key, site) in &leaves.lost {
            lose(key, site);
        }
        if !graph.callers.contains_key(id) || graph.open.contains(id) {
            for (held, site) in &leaves.returned {
                if let Held::Key(key) = held {
                    lose(key, site);
                }
            }
        }
    }
    let mut found = std::mem::take(&mut reader.reached);
    for (place, key) in std::mem::take(&mut reader.open) {
        if let Some(raw) = anywhere.get(&key) {
            found.entry(place).or_insert_with(|| raw.clone());
        } else if !begun.contains(&key) {
            found
                .entry(place)
                .or_insert_with(|| format!("`{key}`, which no init that is read makes"));
        }
    }
    found
        .into_iter()
        .map(|((id, token), site)| ((scans[definitions[id].file].path.clone(), token), site))
        .collect()
}
