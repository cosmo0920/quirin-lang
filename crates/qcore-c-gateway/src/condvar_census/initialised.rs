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
//! - A call that is not read initialises nothing, and what it returns, leaves
//!   in a pointer it is given the address of, or may store into an aggregate,
//!   field, void pointer, or global it can reach is raw. So is an object whose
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
//! it); and that a macro given a `struct` type finds an object and makes none.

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

/// Sentinel field key for a local `pthread_cond_t` variable.
const LOCAL_COND: &str = "<local>";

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
    /// By the variable that holds the result, or `@` and the call's token, or
    /// `base.field` for a tracked scalar field flag.
    results: BTreeMap<String, Vec<Outcome>>,
    /// Pointer-to-condvar field `(base, key)` linked to a local `pthread_cond_t`
    /// variable before its `init`.
    cond_links: BTreeMap<Place, String>,
    /// `(base, flag)` known to hold zero on this path (for cross-function guard
    /// flag validation).
    zeroed_flags: BTreeSet<(String, String)>,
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
        self.cond_links.retain(|(of, _), _| of != name);
        self.zeroed_flags.retain(|(of, _)| of != name);
        self.results
            .retain(|k, _| k.split_once('.').is_none_or(|(of, _)| of != name));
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
        if key == LOCAL_COND {
            let linked: Vec<Place> = self
                .cond_links
                .iter()
                .filter(|(_, target)| target.as_str() == name.as_str())
                .map(|(p, _)| p.clone())
                .collect();
            for target_place in linked {
                ended.extend(self.init(&target_place));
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
                if place.1 == LOCAL_COND {
                    continue;
                }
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
        self.cond_links
            .retain(|k, v| other.cond_links.get(k) == Some(v));
        self.zeroed_flags
            .retain(|pair| other.zeroed_flags.contains(pair));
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
    /// Whether the declaration zero-initialises its non-condvar fields (`static`,
    /// `= {0}`, etc.).
    zeroed: bool,
    /// Its name stands for it alone in the whole body.
    single: bool,
    /// Made at each run of its declaration.
    automatic: bool,
}

/// One declared local `pthread_cond_t` variable of a function.
struct LocalCondvar {
    name: String,
    at: usize,
    /// Statically initialised with `= PTHREAD_COND_INITIALIZER`.
    ready: bool,
    single: bool,
    automatic: bool,
}

/// Statement tree supporting forward-only `goto` to labels in enclosing blocks
/// (used by this reader when `parse_body` refuses a body for `goto` / labels).
#[derive(Clone, Debug)]
enum GStmt {
    Block(Vec<GStmt>),
    If {
        cond: (usize, usize),
        then: Box<GStmt>,
        els: Option<Box<GStmt>>,
    },
    Loop {
        cond: Option<(usize, usize)>,
        init: Option<(usize, usize)>,
        step: Option<(usize, usize)>,
        body: Box<GStmt>,
        plain: bool,
    },
    Return(usize, usize),
    Break,
    Continue,
    Goto(String, usize),
    Label(String, usize),
    Expr(usize, usize),
    Maybe(Box<GStmt>),
    Empty,
}

#[derive(Default)]
struct GFlow {
    normal: Option<State>,
    breaks: Option<State>,
    continues: Option<State>,
    returns: Option<State>,
    gotos: BTreeMap<String, State>,
}

/// How one body names its objects.
struct Names {
    frame: Frame,
    variables: Vec<Variable>,
    condvars: Vec<LocalCondvar>,
    /// Pointers (no arrays) that only assignments to them change.
    pointers: BTreeSet<String>,
    /// Other variables that only assignments to them change.
    values: BTreeSet<String>,
    /// Field names whose address (`&base.field` / `&base->field`) is taken in
    /// this function.
    taken_fields: BTreeSet<String>,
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
    /// Bodies with forward-only `goto` parsed for this reader.
    forward_gotos: BTreeMap<usize, Vec<GStmt>>,
    /// The token of a static condvar initialiser.
    initialiser: Option<&'static str>,
    /// Functions that use a condvar, or call one that does.
    relevant: BTreeSet<usize>,
    keys: BTreeSet<String>,
    /// Field keys used as pointer-to-condvar (`v->cond` without `&`).
    pointer_keys: BTreeSet<String>,
    /// Pointer-to-condvar keys assigned a ready local condvar on some path.
    pointer_begun: RefCell<BTreeSet<String>>,
    /// Read functions derived to deallocate parameter 0 on every non-null path.
    deallocators: BTreeSet<usize>,
    /// Candidate struct field flags (`tag` -> `flag` names) tested in `relevant`.
    guard_candidates: BTreeMap<String, BTreeSet<String>>,
    /// `(cond_key, flag)` pairs that failed a guard invariant during summarisation.
    invalid_guards: RefCell<BTreeSet<(String, String)>>,
    /// Validated cross-function guard flags: `(tag, flag)` -> `cond_key`s.
    guard_flags: BTreeMap<(String, String), Vec<String>>,
    names: RefCell<BTreeMap<usize, Rc<Names>>>,
    /// Definition and parameter -> where it leaves the address.
    publishes: RefCell<BTreeMap<(usize, usize), Reach>>,
    /// Names a call may go through a pointer by: variables of a file.
    variables: BTreeSet<String>,
    /// Whether any file declares file-scope storage (other than `TEST_LIST`)
    /// that an unread call could store a raw object into.
    has_globals: bool,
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

/// Whether the declaration at `name` zero-initialises all scalar fields (`static`
/// without an initialiser, or `= {0}`).
fn zero_initialised(scan: &FileScan, name: usize, automatic: bool) -> bool {
    let tokens = scan.tokens.as_slice();
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    if at(name + 1) != "=" {
        return !automatic;
    }
    if at(name + 2) != "{" {
        return false;
    }
    let Some(close) = matching(tokens, name + 2, "{", "}") else {
        return false;
    };
    let words = texts(tokens, (name + 3, close));
    words.is_empty() || words.as_slice() == ["0"]
}

/// Whether a local `pthread_cond_t` variable at `name` is statically initialised
/// with `= PTHREAD_COND_INITIALIZER`.
fn local_cond_initialised(
    scan: &FileScan,
    name: usize,
    initialiser: Option<&str>,
    unseen: &Unseen<'_>,
) -> bool {
    let tokens = scan.tokens.as_slice();
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let Some(initialiser) = initialiser.filter(|token| !unseen.macros.contains_key(*token)) else {
        return false;
    };
    if at(name + 1) != "=" || at(name + 2) != initialiser {
        return false;
    }
    let end = name + 3;
    !(scan.groups.iter().any(|(s, e)| *s < end && name < *e)
        && !scan
            .groups
            .iter()
            .all(|(s, e)| (*s <= name && end <= *e) || *e <= name || end <= *s))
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
        let mut taken_fields = BTreeSet::new();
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
                if is_identifier(at(name))
                    && matches!(at(name + 1), "." | "->")
                    && is_identifier(at(name + 2))
                {
                    taken_fields.insert(at(name + 2).to_owned());
                }
            }
        }
        let single = |name: &str| {
            count.get(name) == Some(&1)
                && adjacent.get(name).copied().unwrap_or(0) <= 1
                && !unseen.macros.contains_key(name)
        };
        let mut variables = Vec::new();
        let mut condvars = Vec::new();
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
            let words = texts(tokens, found.words);
            match tag_of(&words) {
                Some(tag) => variables.push(Variable {
                    ready: initialised(scans, scan, found.name, &tag, initialiser, unseen),
                    zeroed: zero_initialised(scan, found.name, found.plain),
                    name: name.to_owned(),
                    tag,
                    at: found.name,
                    single: single(name) && !array,
                    automatic: found.plain,
                }),
                None if !array && words.contains(&"pthread_cond_t") => {
                    condvars.push(LocalCondvar {
                        name: name.to_owned(),
                        at: found.name,
                        ready: local_cond_initialised(scan, found.name, initialiser, unseen),
                        single: single(name),
                        automatic: found.plain,
                    });
                }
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
                    zeroed: false,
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
                    && !condvars.iter().any(|cv| cv.name == **name)
            })
            .cloned()
            .collect();
        let returns = returned_pointer(tokens, definition);
        Self {
            frame,
            variables,
            condvars,
            pointers,
            values: held,
            taken_fields,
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

    fn condvar_var(&self, name: &str) -> Option<&LocalCondvar> {
        self.condvars.iter().find(|cv| cv.name == name)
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

    /// A pointer-typed condvar field (`base->field` or `base.field`, without `&`),
    /// and whether it is indexed.
    fn pointer_condvar(&self, tokens: &[Token], range: (usize, usize)) -> Option<(Place, bool)> {
        let range = uncast(tokens, range);
        let key = object_key(tokens, range, &self.frame.types)?;
        match texts(tokens, range).as_slice() {
            [name, "." | "->", _, rest @ ..] if is_identifier(name) => {
                Some((((*name).to_owned(), key), !rest.is_empty()))
            }
            _ => None,
        }
    }

    /// `&c` where `c` is a single local `pthread_cond_t` variable.
    fn local_condvar_arg(&self, tokens: &[Token], range: (usize, usize)) -> Option<Place> {
        let range = uncast(tokens, range);
        match texts(tokens, range).as_slice() {
            ["&", name] if self.condvar_var(name).is_some_and(|cv| cv.single) => {
                Some(((*name).to_owned(), LOCAL_COND.to_owned()))
            }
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
        if unseen.macros.contains_key(text) {
            return false;
        }
        if call.callees.is_empty() {
            tables.deallocators.contains(&text)
        } else {
            call.callees
                .iter()
                .all(|callee| self.deallocators.contains(callee))
        }
    }

    /// Whether a call leaves the address in its argument nowhere.
    fn keeps(&self, tokens: &[Token], call: &Call, at: usize, names: &Names) -> bool {
        let (_, _, tables, unseen) = self.program;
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
            let overwrites_dst = at == 0 && tables.overwriters.contains(&text);
            return plain
                && (unseen.has_role(text) || self.deallocates(call, text) || overwrites_dst);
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

/// Whether any file declares a file-scope variable (excluding `typedef`s and
/// acutest's `TEST_LIST`) that unread code could store a pointer or aggregate
/// into.
fn has_global_storage(scans: &[FileScan]) -> bool {
    for scan in scans {
        let tokens = scan.tokens.as_slice();
        let mut depth = 0usize;
        let mut stmt_start = 0usize;
        for index in 0..tokens.len() {
            let at = |ahead: usize| {
                tokens
                    .get(index + ahead)
                    .map_or("", |token| token.text.as_str())
            };
            match at(0) {
                "{" | "(" => depth += 1,
                "}" | ")" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && at(0) == "}" && !matches!(at(1), ";" | ",") {
                        stmt_start = index + 1;
                    }
                }
                ";" if depth == 0 => stmt_start = index + 1,
                name if depth == 0
                    && is_identifier(name)
                    && name != "TEST_LIST"
                    && matches!(at(1), ";" | "=" | "[") =>
                {
                    let head = texts(tokens, (stmt_start, index));
                    if !head.contains(&"typedef") {
                        return true;
                    }
                }
                _ => {}
            }
        }
    }
    false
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
        for cv in &names.condvars {
            self.declare_condvar(cv, state);
        }
    }

    fn declare_condvar(&self, cv: &LocalCondvar, state: &mut State) {
        let place = (cv.name.clone(), LOCAL_COND.to_owned());
        state.ready.remove(&place);
        if cv.ready && cv.single {
            state.ready.insert(place);
        }
    }

    fn declare(&self, id: usize, variable: &Variable, state: &mut State) {
        let name = &variable.name;
        state
            .raw
            .retain(|(_, _, at), raw| raw.variable.as_ref() != Some(name) || *at != variable.at);
        if variable.single {
            state.forget(name);
            if variable.zeroed
                && let Some(flags) = self.guard_candidates.get(&variable.tag)
            {
                for flag in flags {
                    state.zeroed_flags.insert((name.clone(), flag.clone()));
                }
            }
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
        let found = names.condvar(tokens, *range).or_else(|| {
            names
                .pointer_condvar(tokens, *range)
                .filter(|((_, key), _)| self.pointer_keys.contains(key))
        });
        let Some(((name, key), indexed)) = found else {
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
            let place = call.arguments.first().and_then(|range| {
                names
                    .condvar(tokens, *range)
                    .filter(|((name, _), indexed)| names.single(name) && !indexed)
                    .map(|(place, _)| place)
                    .or_else(|| names.local_condvar_arg(tokens, *range))
            });
            return place.map_or_else(Vec::new, |place| {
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

    /// Whether an argument to an unread call may pass a pointer, address, or
    /// aggregate through which unread code could store an uninitialised object.
    fn argument_may_carry_storage(
        &self,
        tokens: &[Token],
        names: &Names,
        range: (usize, usize),
    ) -> bool {
        let range = uncast(tokens, range);
        let words = texts(tokens, range);
        if words.is_empty() {
            return false;
        }
        if constant(&words).is_some()
            || (words.len() == 1 && words[0].starts_with('"'))
            || matches!(words.first(), Some(&("sizeof" | "typeof" | "__typeof__")))
        {
            return false;
        }
        if let [name] = words.as_slice()
            && names.values.contains(*name)
        {
            return false;
        }
        // Passing `&b` of a declared condvar-holding struct variable itself
        // (rather than a container aggregate, field, or pointer/void-pointer)
        // is tracked on `b` directly.
        if let ["&", name] = words.as_slice()
            && let Some(var) = names.variable(name)
            && !self.keys_of(&var.tag).is_empty()
        {
            return false;
        }
        true
    }

    /// Mark every tracked condvar key as possibly stored raw in memory by
    /// unread code, and invalidate cross-function guard flags during
    /// summarisation.
    fn lose_all_keys(&self, site: &str, state: &mut State) {
        for key in &self.keys {
            state.lose(Held::Key(key.clone()), site);
            if self.summarising
                && let Some((tag, _)) = key.split_once('.')
                && let Some(flags) = self.guard_candidates.get(tag)
            {
                for flag in flags {
                    self.invalid_guards
                        .borrow_mut()
                        .insert((key.clone(), flag.clone()));
                }
            }
        }
    }

    /// Whether `call` is an unread or indirect call that may store an
    /// uninitialised object into an aggregate, field, void pointer, or global
    /// it can reach.
    fn record_unseen_store(
        &self,
        id: usize,
        range: (usize, usize),
        names: &Names,
        call: &Call,
        state: &mut State,
    ) {
        let (_, _, tables, unseen) = self.program;
        let tokens = self.tokens(id);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        let text = at(call.name);
        let through_member = call.name > range.0 && matches!(at(call.name - 1), "." | "->");
        let through_value = self.variables.contains(text)
            || names.parameters.iter().any(|parameter| parameter == text)
            || names
                .frame
                .declared
                .iter()
                .any(|decl| tokens[*decl].text == text);
        let unread = through_member
            || through_value
            || (call.callees.is_empty()
                && !unseen.has_role(text)
                && !self.deallocates(call, text)
                && !tables.overwriters.contains(&text));
        if !unread {
            return;
        }
        // `container_of(p, struct box, member)` and the like find an object
        // without storing into memory.
        let finds_container = call
            .arguments
            .iter()
            .any(|arg| texts(tokens, *arg).first() == Some(&"struct"));
        if finds_container {
            return;
        }
        if self.has_globals
            || call
                .arguments
                .iter()
                .any(|arg| self.argument_may_carry_storage(tokens, names, *arg))
        {
            let site = format!(
                "the object stored by the call, which is not read, at {}",
                self.site(id, call.name)
            );
            self.lose_all_keys(&site, state);
        }
    }

    /// Record indirect and member calls not in `calls_in` (`(*fn)(&e)`,
    /// `f[i](&e)`, `o->start(&e)`) that may store an uninitialised object into
    /// an aggregate, field, void pointer, or global.
    fn record_indirect_unseen_stores(
        &self,
        id: usize,
        range: (usize, usize),
        names: &Names,
        state: &mut State,
    ) {
        let tokens = self.tokens(id);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        for open in range.0 + 1..range.1 {
            if at(open) != "(" {
                continue;
            }
            let before = at(open - 1);
            let indirect = before == "]"
                || (before == ")" && !unseen::is_cast(tokens, range.0, open))
                || (is_identifier(before)
                    && open >= range.0 + 2
                    && matches!(at(open - 2), "." | "->"));
            if !indirect {
                continue;
            }
            let Some(close) = matching(tokens, open, "(", ")") else {
                continue;
            };
            let args = arguments(tokens, open, close);
            if self.has_globals
                || args
                    .iter()
                    .any(|arg| self.argument_may_carry_storage(tokens, names, *arg))
            {
                let site = format!(
                    "the object stored by the call through a pointer at {}",
                    self.site(id, open)
                );
                self.lose_all_keys(&site, state);
            }
        }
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
                self.declare_pointer_inits(id, &names, variable, &mut state);
            }
        }
        for cv in &names.condvars {
            if cv.automatic && range.0 <= cv.at && cv.at < range.1 {
                self.declare_condvar(cv, &mut state);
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
            self.record_unseen_store(id, range, &names, call, &mut state);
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
                && let Some(arg0) = call.arguments.first()
            {
                if let Some(place) = names.local_condvar_arg(tokens, *arg0) {
                    self.invalidate_local_cond(id, &names, &place.0, call.name, &mut state);
                } else if let Some(name) = names.pointed(tokens, *arg0) {
                    let zeros_whole = text == "bzero"
                        || (text == "memset"
                            && call
                                .arguments
                                .get(1)
                                .is_some_and(|arg1| texts(tokens, uncast(tokens, *arg1)) == ["0"]));
                    self.overwrite(id, &names, &name, call.name, zeros_whole, &mut state);
                } else if let Some(((name, _), _)) = names.condvar(tokens, *arg0) {
                    self.overwrite(id, &names, &name, call.name, false, &mut state);
                }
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
        self.record_indirect_unseen_stores(id, range, &names, &mut state);
        self.escapes(id, (range, role), &calls, &written, kept, &mut state);
        for (index, value) in &written {
            self.write(id, range, (*index, *value), &mut consumed, &mut state);
        }
        self.field_writes(id, range, &mut state);
        state.results.extend(results);
        self.leftovers(id, range, &calls, &consumed, &mut state, role);
        live.then_some(state)
    }

    /// Designated initialisers for pointer-to-condvar fields (`struct view v = { .cond = &c };`).
    fn declare_pointer_inits(
        &self,
        id: usize,
        names: &Names,
        variable: &Variable,
        state: &mut State,
    ) {
        if !variable.single {
            return;
        }
        let tokens = self.tokens(id);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        if at(variable.at + 1) != "=" || at(variable.at + 2) != "{" {
            return;
        }
        let Some(close) = matching(tokens, variable.at + 2, "{", "}") else {
            return;
        };
        for item in arguments(tokens, variable.at + 2, close) {
            let words = texts(tokens, item);
            if let [".", field, "=", "&", cv_name] = words.as_slice() {
                let key = format!("{}.{field}", variable.tag);
                if self.pointer_keys.contains(&key)
                    && names.condvar_var(cv_name).is_some_and(|cv| cv.single)
                {
                    let place = (variable.name.clone(), key.clone());
                    state
                        .cond_links
                        .insert(place.clone(), (*cv_name).to_owned());
                    if state
                        .ready
                        .contains(&((*cv_name).to_owned(), LOCAL_COND.to_owned()))
                    {
                        state.init(&place);
                    }
                    self.pointer_begun.borrow_mut().insert(key);
                }
            }
        }
    }

    /// Field assignments: pointer-to-condvar fields (`v.cond = &c`) and scalar
    /// flag fields (`b->started = 1` / `b->started = 0`).
    fn field_writes(&self, id: usize, range: (usize, usize), state: &mut State) {
        let tokens = self.tokens(id);
        let names = self.names(id);
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        for index in range.0..range.1 {
            if index < range.0 + 2
                || !is_identifier(at(index))
                || !matches!(at(index - 1), "." | "->")
                || !is_identifier(at(index - 2))
                || (index >= range.0 + 3 && matches!(at(index - 3), "." | "->"))
            {
                continue;
            }
            let Some(rhs_start) = write_of(tokens, index) else {
                continue;
            };
            let base = at(index - 2);
            let field = at(index);
            let Some(tag) = names.frame.types.get(base) else {
                continue;
            };
            let key = format!("{tag}.{field}");
            let guarded = (range.0..index).any(|i| evaluated::is_guard(at(i)));
            let rhs =
                rhs_start.map(|s| uncast(tokens, (s, initializer_end(tokens, s - 1, range.1))));

            if self.pointer_keys.contains(&key) {
                let before = guarded.then(|| state.clone());
                let place = (base.to_owned(), key.clone());
                if names.single(base)
                    && let Some(rhs_range) = rhs
                    && let Some((cv_name, _)) = names.local_condvar_arg(tokens, rhs_range)
                {
                    state.cond_links.insert(place.clone(), cv_name.clone());
                    if state.ready.contains(&(cv_name, LOCAL_COND.to_owned())) {
                        state.init(&place);
                    } else {
                        state.ready.remove(&place);
                    }
                    self.pointer_begun.borrow_mut().insert(key.clone());
                } else {
                    state.ready.remove(&place);
                    state.cond_links.remove(&place);
                    let site = format!("the assignment at {}", self.site(id, index));
                    let object = Raw {
                        variable: names.variable(base).map(|_| base.to_owned()),
                        ..raw(base, !names.single(base))
                    };
                    state
                        .raw
                        .insert((Held::Key(key.clone()), site, index), object);
                }
                if let Some(before) = before {
                    state.join(&before);
                }
                continue;
            }

            // Intra-procedural scalar field flag tracking.
            if names.single(base) && !names.taken_fields.contains(field) {
                let result_key = format!("{base}.{field}");
                let before = guarded.then(|| state.clone());
                state.results.remove(&result_key);
                if let Some(rhs_range) = rhs
                    && let Some(c) = constant(&texts(tokens, rhs_range))
                {
                    state.results.insert(
                        result_key,
                        vec![Outcome {
                            value: Value::Is(c),
                            ready: state.ready.clone(),
                            undo: BTreeSet::new(),
                            back: BTreeMap::new(),
                            site: String::new(),
                        }],
                    );
                }
                if let Some(before) = before {
                    state.join(&before);
                }
            }

            // Cross-function guard flag validation.
            if self
                .guard_candidates
                .get(tag)
                .is_some_and(|flags| flags.contains(field))
            {
                let is_zero = !guarded
                    && rhs.is_some_and(|rhs_range| constant(&texts(tokens, rhs_range)) == Some(0));
                if is_zero {
                    state
                        .zeroed_flags
                        .insert((base.to_owned(), field.to_owned()));
                } else {
                    state
                        .zeroed_flags
                        .remove(&(base.to_owned(), field.to_owned()));
                    for held in self.keys_of(tag) {
                        if let Held::Key(cond_key) = held
                            && !(names.single(base)
                                && state.ready.contains(&(base.to_owned(), cond_key.clone())))
                        {
                            self.invalid_guards
                                .borrow_mut()
                                .insert((cond_key, field.to_owned()));
                        }
                    }
                }
            }
        }
    }

    /// Record a guard flag as invalid if an object of its struct may escape
    /// without being zero-initialised (and without its condvar being ready).
    fn check_escape_guards(&self, names: &Names, name: &str, state: &State) {
        let Some(tag) = names.frame.types.get(name) else {
            return;
        };
        let Some(flags) = self.guard_candidates.get(tag) else {
            return;
        };
        // Only invalidate if this function owns a raw object under `name` (not
        // an already-initialised parameter passed through).
        let is_raw = state.raw.values().any(|raw| raw.names.contains(name));
        if !is_raw {
            return;
        }
        for held in self.keys_of(tag) {
            let Held::Key(cond_key) = held else {
                continue;
            };
            if state.ready.contains(&(name.to_owned(), cond_key.clone())) {
                continue;
            }
            for flag in flags {
                if !state
                    .zeroed_flags
                    .contains(&(name.to_owned(), flag.clone()))
                {
                    self.invalid_guards
                        .borrow_mut()
                        .insert((cond_key.clone(), flag.clone()));
                }
            }
        }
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
            self.check_escape_guards(&names, text(index), state);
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
            return self.overwrite(id, &names, name, index, false, state);
        }
        if names.condvar_var(name).is_some() && !declares {
            self.invalidate_local_cond(id, &names, name, index, state);
            return;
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
            let copied_zeroed: Vec<String> = match &origin {
                Some(Origin::Named(source)) => state
                    .zeroed_flags
                    .iter()
                    .filter(|(of, _)| of == source)
                    .map(|(_, flag)| flag.clone())
                    .collect(),
                _ => Vec::new(),
            };
            self.assign(
                &names,
                name,
                origin.as_ref().unwrap_or(&stepped),
                &held,
                state,
            );
            for flag in copied_zeroed {
                state.zeroed_flags.insert((name.to_owned(), flag));
            }
            if let Some(val_range) = value
                && let Some(tag) = names.frame.types.get(name)
                && let Some(flags) = self.guard_candidates.get(tag)
            {
                let bare = uncast(tokens, val_range);
                let callee = at(bare.0);
                if matches!(callee, "calloc" | "flb_calloc")
                    && !self.program.3.macros.contains_key(callee)
                {
                    for flag in flags {
                        state.zeroed_flags.insert((name.to_owned(), flag.clone()));
                    }
                }
            }
            // `x->f = p = …` and `f(p = …)`.
            let end = value.map_or(index + 1, |(_, end)| end);
            let (mut first, mut last) = (index, end);
            while first > range.0 && last < range.1 && at(first - 1) == "(" && at(last) == ")" {
                first -= 1;
                last += 1;
            }
            let stored = first > range.0 && matches!(at(first - 1), "=" | "(" | "," | "return");
            if stored && !declares {
                self.check_escape_guards(&names, name, state);
                state.escape(name);
            }
        } else if names.values.contains(name) {
            if let Some(val_range) = value
                && let Some(c) = constant(&texts(tokens, uncast(tokens, val_range)))
            {
                state.results.insert(
                    name.to_owned(),
                    vec![Outcome {
                        value: Value::Is(c),
                        ready: state.ready.clone(),
                        undo: BTreeSet::new(),
                        back: BTreeMap::new(),
                        site: String::new(),
                    }],
                );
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

    /// Invalidate a local `pthread_cond_t` variable and any pointer-to-condvar
    /// fields linked to it (e.g. after `memset(&c, 0, ...)` or `c = other`).
    fn invalidate_local_cond(
        &self,
        id: usize,
        names: &Names,
        cv_name: &str,
        index: usize,
        state: &mut State,
    ) {
        state
            .ready
            .remove(&(cv_name.to_owned(), LOCAL_COND.to_owned()));
        let linked: Vec<Place> = state
            .cond_links
            .iter()
            .filter(|(_, target)| target.as_str() == cv_name)
            .map(|(place, _)| place.clone())
            .collect();
        let site = format!("the copy at {}", self.site(id, index));
        for (base, key) in linked {
            state.ready.remove(&(base.clone(), key.clone()));
            for outcome in state.results.values_mut().flatten() {
                outcome.ready.retain(|(_, other)| other != &key);
            }
            let object = Raw {
                variable: names.variable(&base).map(|_| base.clone()),
                ..raw(&base, true)
            };
            state
                .raw
                .insert((Held::Key(key), site.clone(), index), object);
        }
    }

    /// What `name` stands for, or points at, is written over at `index`.
    fn overwrite(
        &self,
        id: usize,
        names: &Names,
        name: &str,
        index: usize,
        zeros_whole: bool,
        state: &mut State,
    ) {
        let site = format!("the copy at {}", self.site(id, index));
        state
            .results
            .retain(|k, _| k.split_once('.').is_none_or(|(of, _)| of != name));
        if zeros_whole
            && let Some(tag) = names.frame.types.get(name)
            && let Some(flags) = self.guard_candidates.get(tag)
        {
            for flag in flags {
                state.zeroed_flags.insert((name.to_owned(), flag.clone()));
            }
        }
        for held in self.held_by(names, name) {
            let Held::Key(key) = &held else { continue };
            if !zeros_whole
                && let Some((tag, _)) = key.split_once('.')
                && let Some(flags) = self.guard_candidates.get(tag)
            {
                for flag in flags {
                    self.invalid_guards
                        .borrow_mut()
                        .insert((key.clone(), flag.clone()));
                }
            }
            let unescaped_raw = state
                .raw
                .iter()
                .any(|((h, ..), raw)| h == &held && raw.names.contains(name) && !raw.escaped)
                && !state.ready.iter().any(|(_, other)| other == key);
            // By whatever name it is known.
            state.ready.retain(|(_, other)| other != key);
            state.cond_links.retain(|(_, other), _| other != key);
            for outcome in state.results.values_mut().flatten() {
                outcome.ready.retain(|(_, other)| other != key);
            }
            let object = Raw {
                variable: names.variable(name).map(|_| name.to_owned()),
                ..raw(name, !unescaped_raw)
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
            for left_id in left {
                state.raw.remove(&left_id);
                if !dropped {
                    if left_id.0 == Held::Any {
                        for held in self.held_in(tokens, (call.name, call.close)) {
                            state.lose(held, &left_id.1);
                        }
                    } else {
                        state.lose(left_id.0, &left_id.1);
                    }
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
        // A field flag test: `base->field` or `base.field`.
        if let [base, "." | "->", field] = texts(tokens, (first, last)).as_slice()
            && is_identifier(base)
            && is_identifier(field)
            && names.single(base)
        {
            state.settle(&format!("{base}.{field}"), |value| {
                admits(value, test, taken)
            });
            if !self.summarising
                && !admits(Value::Is(0), test, taken)
                && let Some(tag) = names.frame.types.get(*base)
                && let Some(cond_keys) = self
                    .guard_flags
                    .get(&(tag.clone(), (*field).to_owned()))
                    .cloned()
            {
                for cond_key in cond_keys {
                    state.init(&((*base).to_owned(), cond_key));
                }
            }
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
        if unseen.included_code(id).is_none() {
            if let Ok(tree) = tree {
                let flow = self.block(id, tree, state);
                if let Some(end) = &flow.normal {
                    let returns = self.returned(id, (0, 0), end);
                    self.returning.insert(usize::MAX, returns);
                }
                return join(flow.normal, flow.returns);
            }
            if let Some(gtree) = self.forward_gotos.get(&id).cloned() {
                let flow = self.gblock(id, &gtree, state.clone());
                if flow.gotos.is_empty() {
                    if let Some(end) = &flow.normal {
                        let returns = self.returned(id, (0, 0), end);
                        self.returning.insert(usize::MAX, returns);
                    }
                    return join(flow.normal, flow.returns);
                }
            }
        }
        if self.summarising {
            // An unread body may write any guard flag without initialising.
            for (tag, flags) in &self.guard_candidates {
                for held in self.keys_of(tag) {
                    if let Held::Key(cond_key) = held {
                        for flag in flags {
                            self.invalid_guards
                                .borrow_mut()
                                .insert((cond_key.clone(), flag.clone()));
                        }
                    }
                }
            }
        }
        Some(self.unread_body(id, state))
    }

    fn join_gotos(into: &mut BTreeMap<String, State>, from: BTreeMap<String, State>) {
        for (label, state) in from {
            match into.get_mut(&label) {
                Some(existing) => existing.join(&state),
                None => {
                    into.insert(label, state);
                }
            }
        }
    }

    fn gblock(&mut self, id: usize, list: &[GStmt], state: State) -> GFlow {
        let mut flow = GFlow {
            normal: Some(state),
            ..GFlow::default()
        };
        for stmt in list {
            if let GStmt::Label(label, _) = stmt {
                let incoming = flow.gotos.remove(label);
                flow.normal = join(flow.normal, incoming);
                continue;
            }
            let Some(current) = flow.normal.take() else {
                continue;
            };
            let inner = self.gstatement(id, stmt, current);
            flow.normal = inner.normal;
            flow.breaks = join(flow.breaks, inner.breaks);
            flow.continues = join(flow.continues, inner.continues);
            flow.returns = join(flow.returns, inner.returns);
            Self::join_gotos(&mut flow.gotos, inner.gotos);
        }
        flow
    }

    fn gstatement(&mut self, id: usize, stmt: &GStmt, state: State) -> GFlow {
        let normal = |normal| GFlow {
            normal,
            ..GFlow::default()
        };
        match stmt {
            GStmt::Empty | GStmt::Label(..) => normal(Some(state)),
            GStmt::Break => GFlow {
                breaks: Some(state),
                ..GFlow::default()
            },
            GStmt::Continue => GFlow {
                continues: Some(state),
                ..GFlow::default()
            },
            GStmt::Goto(label, _) => GFlow {
                gotos: BTreeMap::from([(label.clone(), state)]),
                ..GFlow::default()
            },
            GStmt::Expr(start, end) => {
                normal(self.expression(id, (*start, *end), state, Role::Statement))
            }
            GStmt::Return(start, end) => {
                let state = self.expression(id, (*start, *end), state, Role::Return);
                if let Some(state) = &state {
                    let returns = self.returned(id, (*start, *end), state);
                    self.returning.insert(*start, returns);
                }
                GFlow {
                    returns: state,
                    ..GFlow::default()
                }
            }
            GStmt::Block(list) => self.gblock(id, list, state),
            GStmt::Maybe(inner) => {
                let mut flow = self.gstatement(id, inner, state.clone());
                flow.normal = join(flow.normal, Some(state));
                flow
            }
            GStmt::If { cond, then, els } => {
                let (yes, no) = self.test(id, Some(*cond), Some(state));
                let mut left =
                    yes.map_or_else(GFlow::default, |state| self.gstatement(id, then, state));
                let right = match (els, no) {
                    (Some(els), Some(state)) => self.gstatement(id, els, state),
                    (_, no) => normal(no),
                };
                Self::join_gotos(&mut left.gotos, right.gotos);
                GFlow {
                    normal: join(left.normal, right.normal),
                    breaks: join(left.breaks, right.breaks),
                    continues: join(left.continues, right.continues),
                    returns: join(left.returns, right.returns),
                    gotos: left.gotos,
                }
            }
            GStmt::Loop {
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
                    return GFlow::default();
                };
                let once =
                    *plain && cond.is_some_and(|range| texts(self.tokens(id), range) == ["0"]);
                let last = *plain && !macro_loop;
                let mut returns = None;
                let mut gotos = BTreeMap::new();
                loop {
                    let (head, mut exit) = if last {
                        (Some(entry.clone()), None)
                    } else if macro_loop {
                        let head = init.map_or(Some(entry.clone()), |init| {
                            self.expression(id, init, entry.clone(), Role::Statement)
                        });
                        (head.clone(), head)
                    } else {
                        self.test(id, *cond, Some(entry.clone()))
                    };
                    let flow =
                        head.map_or_else(GFlow::default, |head| self.gstatement(id, body, head));
                    returns = join(returns, flow.returns);
                    Self::join_gotos(&mut gotos, flow.gotos);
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
                            return GFlow {
                                normal: exit,
                                returns,
                                gotos,
                                ..GFlow::default()
                            };
                        }
                    }
                }
            }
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
            self.record_unseen_store(id, body, &names, call, &mut state);
        }
        self.record_indirect_unseen_stores(id, body, &names, &mut state);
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
                if let Held::Key(cond_key) = held
                    && let Some((tag, _)) = cond_key.split_once('.')
                    && let Some(flags) = self.guard_candidates.get(tag)
                {
                    for flag in flags {
                        let zeroed = raw
                            .names
                            .iter()
                            .any(|n| exit.zeroed_flags.contains(&(n.clone(), flag.clone())));
                        if !zeroed {
                            self.invalid_guards
                                .borrow_mut()
                                .insert((cond_key.clone(), flag.clone()));
                        }
                    }
                }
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
                if let Some((tag, _)) = key.split_once('.')
                    && let Some(flags) = self.guard_candidates.get(tag)
                {
                    for flag in flags {
                        let zeroed = raw
                            .names
                            .iter()
                            .any(|n| exit.zeroed_flags.contains(&(n.clone(), flag.clone())));
                        if !zeroed {
                            self.invalid_guards
                                .borrow_mut()
                                .insert((key.clone(), flag.clone()));
                        }
                    }
                }
            }
        }
        for (key, site) in exit.lost {
            leaves.lost.entry(key).or_insert(site);
        }
        leaves
    }
}

/// Forward-only `goto` statement parser (used only by `initialised.rs` when
/// `parse_body` refuses a function for `goto` / labels).
struct GotoParser<'a> {
    tokens: &'a [Token],
    groups: Vec<(usize, usize)>,
    failed: bool,
}

impl GotoParser<'_> {
    fn expr_end(&self, start: usize, limit: usize) -> usize {
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate().take(limit).skip(start) {
            match token.text.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                ";" if depth == 0 => return index,
                _ => {}
            }
        }
        limit
    }

    fn paren(&mut self, open: usize) -> Option<usize> {
        if self.tokens.get(open).is_none_or(|t| t.text != "(") {
            self.failed = true;
            return None;
        }
        let close = matching(self.tokens, open, "(", ")");
        if close.is_none() {
            self.failed = true;
        }
        close
    }

    fn grouped(&mut self, stmt: GStmt, start: usize, end: usize) -> GStmt {
        let mut maybe = false;
        for (gs, ge) in self.groups.clone() {
            if gs <= start && end < ge {
                maybe = true;
            } else if (gs < end + 1 && ge > start && !(start <= gs && ge <= end + 1))
                || (start < gs
                    && ge <= end + 1
                    && matches!(stmt, GStmt::Expr(..) | GStmt::Return(..)))
            {
                self.failed = true;
            }
        }
        if maybe {
            GStmt::Maybe(Box::new(stmt))
        } else {
            stmt
        }
    }

    fn block(&mut self, open: usize, close: usize) -> Vec<GStmt> {
        let mut out = Vec::new();
        let mut index = open + 1;
        while index < close && !self.failed {
            let (stmt, next) = self.statement(index, close);
            out.push(stmt);
            if next <= index {
                self.failed = true;
                break;
            }
            index = next;
        }
        out
    }

    fn statement(&mut self, index: usize, limit: usize) -> (GStmt, usize) {
        let (stmt, end) = self.statement_inner(index, limit);
        let stmt = self.grouped(stmt, index, end.saturating_sub(1));
        (stmt, end)
    }

    fn statement_inner(&mut self, index: usize, limit: usize) -> (GStmt, usize) {
        let tokens = self.tokens;
        let text = tokens[index].text.as_str();
        match text {
            "{" => {
                let Some(close) = matching(tokens, index, "{", "}") else {
                    self.failed = true;
                    return (GStmt::Empty, limit);
                };
                (GStmt::Block(self.block(index, close)), close + 1)
            }
            ";" => (GStmt::Empty, index + 1),
            "if" => {
                let Some(close) = self.paren(index + 1) else {
                    return (GStmt::Empty, limit);
                };
                let (then, next) = self.statement(close + 1, limit);
                if tokens.get(next).is_some_and(|t| t.text == "else") {
                    let (els, after) = self.statement(next + 1, limit);
                    (
                        GStmt::If {
                            cond: (index + 2, close),
                            then: Box::new(then),
                            els: Some(Box::new(els)),
                        },
                        after,
                    )
                } else {
                    (
                        GStmt::If {
                            cond: (index + 2, close),
                            then: Box::new(then),
                            els: None,
                        },
                        next,
                    )
                }
            }
            "while" => {
                let Some(close) = self.paren(index + 1) else {
                    return (GStmt::Empty, limit);
                };
                let (body, next) = self.statement(close + 1, limit);
                (
                    GStmt::Loop {
                        cond: Some((index + 2, close)),
                        init: None,
                        step: None,
                        body: Box::new(body),
                        plain: false,
                    },
                    next,
                )
            }
            "for" => {
                let Some(close) = self.paren(index + 1) else {
                    return (GStmt::Empty, limit);
                };
                let mut parts = Vec::new();
                let mut start = index + 2;
                let mut depth = 0usize;
                for cursor in index + 2..close {
                    match tokens[cursor].text.as_str() {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth = depth.saturating_sub(1),
                        ";" if depth == 0 => {
                            parts.push((start, cursor));
                            start = cursor + 1;
                        }
                        _ => {}
                    }
                }
                parts.push((start, close));
                if parts.len() != 3 {
                    self.failed = true;
                    return (GStmt::Empty, limit);
                }
                let (body, next) = self.statement(close + 1, limit);
                let nonempty = |(s, e): (usize, usize)| (s < e).then_some((s, e));
                (
                    GStmt::Loop {
                        cond: nonempty(parts[1]),
                        init: nonempty(parts[0]),
                        step: nonempty(parts[2]),
                        body: Box::new(body),
                        plain: false,
                    },
                    next,
                )
            }
            "do" => {
                let (body, next) = self.statement(index + 1, limit);
                if tokens.get(next).is_none_or(|t| t.text != "while") {
                    self.failed = true;
                    return (GStmt::Empty, limit);
                }
                let Some(close) = self.paren(next + 1) else {
                    return (GStmt::Empty, limit);
                };
                (
                    GStmt::Loop {
                        cond: Some((next + 2, close)),
                        init: None,
                        step: None,
                        body: Box::new(body),
                        plain: true,
                    },
                    close + 2,
                )
            }
            "return" => {
                let end = self.expr_end(index + 1, limit);
                (GStmt::Return(index + 1, end), end + 1)
            }
            "break" => (GStmt::Break, index + 2),
            "continue" => (GStmt::Continue, index + 2),
            "goto" => {
                if tokens
                    .get(index + 1)
                    .is_some_and(|t| is_identifier(&t.text))
                    && tokens.get(index + 2).is_some_and(|t| t.text == ";")
                {
                    (
                        GStmt::Goto(tokens[index + 1].text.clone(), index),
                        index + 3,
                    )
                } else {
                    self.failed = true;
                    (GStmt::Empty, limit)
                }
            }
            "switch" | "case" | "default" | "asm" | "__asm__" => {
                self.failed = true;
                (GStmt::Empty, limit)
            }
            _ if is_identifier(text)
                && tokens.get(index + 1).is_some_and(|t| t.text == ":")
                && tokens.get(index + 2).is_none_or(|t| t.text != ":") =>
            {
                (GStmt::Label(text.to_owned(), index), index + 2)
            }
            _ if is_identifier(text)
                && tokens.get(index + 1).is_some_and(|t| t.text == "(")
                && let Some(close) = matching(tokens, index + 1, "(", ")")
                && tokens.get(close + 1).is_some_and(|t| t.text == "{") =>
            {
                let (body, next) = self.statement(close + 1, limit);
                (
                    GStmt::Loop {
                        cond: None,
                        init: Some((index, close + 1)),
                        step: None,
                        body: Box::new(body),
                        plain: true,
                    },
                    next,
                )
            }
            _ => {
                let end = self.expr_end(index, limit);
                (GStmt::Expr(index, end), end + 1)
            }
        }
    }
}

fn collect_labels(stmts: &[GStmt], out: &mut BTreeMap<String, usize>) -> bool {
    for stmt in stmts {
        match stmt {
            GStmt::Label(name, at) => {
                if out.insert(name.clone(), *at).is_some() {
                    return false;
                }
            }
            GStmt::Block(list) => {
                if !collect_labels(list, out) {
                    return false;
                }
            }
            GStmt::If { then, els, .. } => {
                if !collect_labels(std::slice::from_ref(then), out) {
                    return false;
                }
                if let Some(els) = els
                    && !collect_labels(std::slice::from_ref(els), out)
                {
                    return false;
                }
            }
            GStmt::Loop { body, .. } | GStmt::Maybe(body)
                if !collect_labels(std::slice::from_ref(body), out) =>
            {
                return false;
            }
            _ => {}
        }
    }
    true
}

/// Validate that every `goto` jumps strictly forward to a label in the same or
/// an enclosing block, never into a branch/loop and never over a statically
/// initialised automatic condvar.
fn validate_gblock(
    stmts: &[GStmt],
    labels: &BTreeMap<String, usize>,
    static_init_ats: &[usize],
) -> Option<BTreeSet<String>> {
    let mut pending = BTreeSet::new();
    for stmt in stmts {
        match stmt {
            GStmt::Label(name, _) => {
                pending.remove(name);
            }
            GStmt::Goto(name, at) => {
                let label_at = *labels.get(name)?;
                if *at >= label_at {
                    return None;
                }
                if static_init_ats
                    .iter()
                    .any(|decl_at| *at < *decl_at && *decl_at < label_at)
                {
                    return None;
                }
                pending.insert(name.clone());
            }
            GStmt::Block(list) => {
                pending.extend(validate_gblock(list, labels, static_init_ats)?);
            }
            GStmt::If { then, els, .. } => {
                pending.extend(validate_gstmt(then, labels, static_init_ats)?);
                if let Some(els) = els {
                    pending.extend(validate_gstmt(els, labels, static_init_ats)?);
                }
            }
            GStmt::Loop { body, .. } | GStmt::Maybe(body) => {
                pending.extend(validate_gstmt(body, labels, static_init_ats)?);
            }
            _ => {}
        }
    }
    Some(pending)
}

fn validate_gstmt(
    stmt: &GStmt,
    labels: &BTreeMap<String, usize>,
    static_init_ats: &[usize],
) -> Option<BTreeSet<String>> {
    match stmt {
        // A label directly under `if`/`loop`/`maybe` (not in a block) is refused.
        GStmt::Label(..) => None,
        _ => validate_gblock(std::slice::from_ref(stmt), labels, static_init_ats),
    }
}

fn parse_forward_goto(
    scan: &FileScan,
    definition: &Definition,
    names: &Names,
) -> Option<Vec<GStmt>> {
    let (open, close) = definition.body;
    let groups = scan
        .groups
        .iter()
        .copied()
        .filter(|(s, e)| *s > open && *e <= close)
        .collect();
    let mut parser = GotoParser {
        tokens: &scan.tokens,
        groups,
        failed: false,
    };
    let stmts = parser.block(open, close);
    if parser.failed {
        return None;
    }
    let mut labels = BTreeMap::new();
    if !collect_labels(&stmts, &mut labels) {
        return None;
    }
    let mut static_init_ats: Vec<usize> = names
        .variables
        .iter()
        .filter(|v| v.automatic && !v.ready.is_empty())
        .map(|v| v.at)
        .collect();
    static_init_ats.extend(
        names
            .condvars
            .iter()
            .filter(|cv| cv.automatic && cv.ready)
            .map(|cv| cv.at),
    );
    let pending = validate_gblock(&stmts, &labels, &static_init_ats)?;
    pending.is_empty().then_some(stmts)
}

/// Whether `stmts` definitely calls a deallocator on `param` on every path
/// where `param` is non-null.
fn block_deallocates_param(
    program: Program<'_>,
    id: usize,
    stmts: &[Stmt],
    param: &str,
    known_deallocators: &BTreeSet<usize>,
) -> bool {
    let (scans, definitions, tables, unseen) = program;
    let tokens = &scans[definitions[id].file].tokens;
    let is_null_test = |cond: (usize, usize), want_nonnull: bool| -> bool {
        let words = texts(tokens, uncast(tokens, cond));
        if want_nonnull {
            matches!(
                words.as_slice(),
                [p] | [p, "!=", "NULL" | "0"] | ["NULL" | "0", "!=", p] if *p == param
            )
        } else {
            matches!(
                words.as_slice(),
                ["!", p] | [p, "==", "NULL" | "0"] | ["NULL" | "0", "==", p] if *p == param
            )
        }
    };
    let expr_frees = |range: (usize, usize)| -> bool {
        let bare = calls_in(tokens, range.0, range.1);
        let skipped = evaluated::may_be_skipped(tokens, range, &bare, &unseen.macros);
        let calls = program_calls(program, id, range);
        let loose = loose_calls(tokens, range, &calls, unseen);
        calls.iter().any(|call| {
            let text = tokens[call.name].text.as_str();
            if skipped.contains(&call.name)
                || loose.contains(&call.name)
                || unseen.macros.contains_key(text)
            {
                return false;
            }
            let is_dealloc = if call.callees.is_empty() {
                tables.deallocators.contains(&text)
            } else {
                call.callees
                    .iter()
                    .all(|callee| known_deallocators.contains(callee))
            };
            is_dealloc
                && call
                    .arguments
                    .first()
                    .is_some_and(|arg| texts(tokens, uncast(tokens, *arg)) == [param])
        })
    };
    let always_returns = |stmt: &Stmt| -> bool {
        match stmt {
            Stmt::Return(..) => true,
            Stmt::Block(list) => list.iter().any(|s| matches!(s, Stmt::Return(..))),
            _ => false,
        }
    };
    for stmt in stmts {
        match stmt {
            Stmt::Expr(s, e) => {
                if expr_frees((*s, *e)) {
                    return true;
                }
            }
            Stmt::Block(list) => {
                if block_deallocates_param(program, id, list, param, known_deallocators) {
                    return true;
                }
            }
            Stmt::If { cond, then, els } => {
                if is_null_test(*cond, true)
                    && block_deallocates_param(
                        program,
                        id,
                        std::slice::from_ref(then),
                        param,
                        known_deallocators,
                    )
                {
                    return true;
                }
                if is_null_test(*cond, false) && always_returns(then) {
                    // `if (!p) { return; }` — non-null continues below.
                    continue;
                }
                if let Some(els) = els
                    && block_deallocates_param(
                        program,
                        id,
                        std::slice::from_ref(then),
                        param,
                        known_deallocators,
                    )
                    && block_deallocates_param(
                        program,
                        id,
                        std::slice::from_ref(els),
                        param,
                        known_deallocators,
                    )
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Collect candidate struct field flags `(tag, field)` tested in `if` conditions.
fn collect_cond_field_flags(
    tokens: &[Token],
    names: &Names,
    stmts: &[Stmt],
    tags: &BTreeSet<String>,
    cond_keys: &BTreeSet<String>,
    out: &mut BTreeMap<String, BTreeSet<String>>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::If { cond, then, els } => {
                let (s, e) = *cond;
                for index in s..e {
                    if index + 2 < e
                        && is_identifier(&tokens[index].text)
                        && matches!(tokens[index + 1].text.as_str(), "." | "->")
                        && is_identifier(&tokens[index + 2].text)
                    {
                        let base = tokens[index].text.as_str();
                        let field = tokens[index + 2].text.as_str();
                        if let Some(tag) = names.frame.types.get(base)
                            && tags.contains(tag)
                            && !cond_keys.contains(&format!("{tag}.{field}"))
                        {
                            out.entry(tag.clone()).or_default().insert(field.to_owned());
                        }
                    }
                }
                collect_cond_field_flags(
                    tokens,
                    names,
                    std::slice::from_ref(then),
                    tags,
                    cond_keys,
                    out,
                );
                if let Some(els) = els {
                    collect_cond_field_flags(
                        tokens,
                        names,
                        std::slice::from_ref(els),
                        tags,
                        cond_keys,
                        out,
                    );
                }
            }
            Stmt::Block(list) => {
                collect_cond_field_flags(tokens, names, list, tags, cond_keys, out);
            }
            Stmt::Loop { body, .. } | Stmt::Maybe(body) => {
                collect_cond_field_flags(
                    tokens,
                    names,
                    std::slice::from_ref(body),
                    tags,
                    cond_keys,
                    out,
                );
            }
            _ => {}
        }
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
        forward_gotos: BTreeMap::new(),
        initialiser,
        relevant: graph.relevant.clone(),
        keys: BTreeSet::new(),
        pointer_keys: BTreeSet::new(),
        pointer_begun: RefCell::default(),
        deallocators: BTreeSet::new(),
        guard_candidates: BTreeMap::new(),
        invalid_guards: RefCell::default(),
        guard_flags: BTreeMap::new(),
        names: RefCell::default(),
        publishes: RefCell::default(),
        variables: scans.iter().flat_map(file_variables).collect(),
        has_globals: has_global_storage(scans),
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
            } else if reader.is_use(text)
                && let Some(((_, key), _)) = call
                    .arguments
                    .first()
                    .and_then(|range| names.pointer_condvar(tokens, *range))
            {
                reader.pointer_keys.insert(key.clone());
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
    // Functions called by functions in `domain` may also invoke unread code
    // that stores a raw object into an aggregate, field, void pointer, or global.
    let mut expand: Vec<usize> = domain.iter().copied().collect();
    while let Some(id) = expand.pop() {
        for call in program_calls(program, id, definitions[id].body) {
            for callee in call.callees {
                if domain.insert(callee) {
                    expand.push(callee);
                }
            }
        }
    }
    // Derive read deallocator wrappers (e.g. `mk_mem_free(void *p) { if (p) free(p); }`).
    loop {
        let before = reader.deallocators.len();
        for (id, definition) in definitions.iter().enumerate() {
            if reader.deallocators.contains(&id) || unseen.included_code(id).is_some() {
                continue;
            }
            let names = reader.names(id);
            let Some(param) = names.parameters.first() else {
                continue;
            };
            if !names.pointers.contains(param) || reader.publishes(id, 0) != Reach::Kept {
                continue;
            }
            let parsed;
            let tree = match trees.get(&id) {
                Some(tree) => tree,
                None => {
                    parsed = parse_body(&scans[definition.file], definition);
                    &parsed
                }
            };
            if let Ok(stmts) = tree
                && block_deallocates_param(program, id, stmts, param, &reader.deallocators)
            {
                reader.deallocators.insert(id);
            }
        }
        if reader.deallocators.len() == before {
            break;
        }
    }
    // Parse forward-only `goto` bodies in `domain` where `parse_body` failed on `goto`/`label`.
    for id in domain.iter().copied() {
        if unseen.included_code(id).is_some() {
            continue;
        }
        let definition = &definitions[id];
        let parsed;
        let tree = match trees.get(&id) {
            Some(tree) => tree,
            None => {
                parsed = parse_body(&scans[definition.file], definition);
                &parsed
            }
        };
        if let Err(err) = tree
            && (err.contains("`goto`") || err.contains("a label"))
        {
            let names = reader.names(id);
            if let Some(gtree) = parse_forward_goto(&scans[definition.file], definition, &names) {
                reader.forward_gotos.insert(id, gtree);
            }
        }
    }
    // Collect candidate cross-function struct field guard flags.
    let mut taken_fields_anywhere: BTreeSet<String> = BTreeSet::new();
    for scan in scans {
        let tokens = scan.tokens.as_slice();
        for index in 0..tokens.len().saturating_sub(3) {
            if tokens[index].text == "&"
                && is_identifier(&tokens[index + 1].text)
                && matches!(tokens[index + 2].text.as_str(), "." | "->")
                && is_identifier(&tokens[index + 3].text)
            {
                taken_fields_anywhere.insert(tokens[index + 3].text.clone());
            }
        }
    }
    for id in graph.relevant.iter().copied() {
        if let Some(Ok(stmts)) = trees.get(&id) {
            let names = reader.names(id);
            collect_cond_field_flags(
                reader.tokens(id),
                &names,
                stmts,
                &tags,
                &reader.keys,
                &mut reader.guard_candidates,
            );
        }
    }
    for flags in reader.guard_candidates.values_mut() {
        flags.retain(|flag| {
            !taken_fields_anywhere.contains(flag) && !unseen.macros.contains_key(flag.as_str())
        });
    }
    reader.guard_candidates.retain(|_, flags| !flags.is_empty());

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
    reader.invalid_guards.borrow_mut().clear();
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
            if !zero_initialised(scan, at, false)
                && let Some(flags) = reader.guard_candidates.get(&tag)
            {
                for held in reader.keys_of(&tag) {
                    if let Held::Key(cond_key) = held {
                        for flag in flags {
                            reader
                                .invalid_guards
                                .borrow_mut()
                                .insert((cond_key.clone(), flag.clone()));
                        }
                    }
                }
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
    begun.extend(reader.pointer_begun.borrow().iter().cloned());
    // Promote validated cross-function guard flags.
    {
        let invalid = reader.invalid_guards.borrow();
        for (tag, flags) in &reader.guard_candidates {
            for held in reader.keys_of(tag) {
                let Held::Key(cond_key) = held else {
                    continue;
                };
                if !begun.contains(&cond_key) {
                    continue;
                }
                for flag in flags {
                    if !invalid.contains(&(cond_key.clone(), flag.clone())) {
                        reader
                            .guard_flags
                            .entry((tag.clone(), flag.clone()))
                            .or_default()
                            .push(cond_key.clone());
                    }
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
