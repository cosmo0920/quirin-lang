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

//! Which `pthread_cond_init` an earlier `init` or static initialiser of the
//! same condvar may reach with no `pthread_cond_destroy` between (card
//! **CONDVAR-REPEATED-INIT**, gateway rule 10q as amended).
//!
//! POSIX leaves initialising an already-initialised condition variable
//! undefined. This reader follows every path, loop and call in order, and
//! [`read`] names each `pthread_cond_init` that an earlier `init` or
//! `PTHREAD_COND_INITIALIZER` may reach with no `destroy` between.
//!
//! A path ([`State`]) holds the `init`s that may have run, those another thread
//! may run at any time, the objects known **clean** (freshly declared without a
//! static initialiser, freshly allocated, destroyed since the last `init`, or
//! whose tested `init` failed), and the outcomes of tested `init` calls.
//!
//! - Re-initialising after a `destroy` on every path stays admitted.
//! - Re-initialising on the arm where an earlier `init` (or helper returning
//!   its status) failed (returned nonzero) stays admitted, including retry
//!   loops (`while (pthread_cond_init(...) != 0)`).
//! - A local `struct` declared without a static initialiser is fresh on each
//!   run of its declaration (including each loop iteration); a `static` one is
//!   not.
//! - A `PTHREAD_COND_INITIALIZER` on a local, `static` or file-scope object
//!   counts as an earlier `init`.
//! - A loop runs until nothing changes, both arms of a test are taken, and a
//!   call the expression may not make or order conservatively taints without
//!   cleaning.
//!
//! Premises stated, not proved (trust boundary 28): the tokenizer's and the
//! statement reader's reading; P-SYNC-INSTANCE for a field key; that a function
//! nothing calls runs at most once on one object; that a `destroy` leaves a
//! condvar uninitialised; that a failed `init` (nonzero return) leaves a
//! previously uninitialised condvar uninitialised; that a spawn wrapper hands
//! the argument after the entry to the entry; and that a function which is not
//! read initialises no condvar but through a function of the program or an
//! object it was handed.

use std::collections::{BTreeMap, BTreeSet};

use super::destroyed::{
    Call, Frame, Graph, Object, Program, initializer_end, loose_calls, program_calls, uncast,
    write_of,
};
use super::initialised::{
    Value, admits, constant, file_objects, initialised as static_initialised, tag_of, top_level,
};
use super::unseen::{self, Unseen};
use super::{
    Definition, FileScan, ReadRefusal, Stmt, SyncTables, arguments, calls_in, evaluated, matching,
    parse_body, texts, values,
};
use crate::legacy_c::{Token, is_identifier};

/// Earlier `init`s by the condvar they may be of and, in a path's state, the
/// name of the object it lies in (a pointer's until the pointer changes); in a
/// function's effects, the parameter that points at that object. Each with
/// where it stands.
type Inits<B> = BTreeMap<(Object, Option<B>), String>;

/// What one run of a function, with everything it calls, may initialise.
#[derive(Clone, Default, PartialEq)]
struct Effects {
    own: Inits<usize>,
    /// By the threads it starts.
    elsewhere: BTreeMap<Object, String>,
}

/// One way a tested `init` or helper call ended, by the value it returned.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Outcome {
    value: Value,
    /// `(name, key, site)` that this call tainted (and that was clean before),
    /// to undo if every surviving outcome agrees this call did not initialise
    /// it.
    undo: BTreeSet<(String, String, String)>,
}

#[derive(Clone, Default, PartialEq)]
struct State {
    initialised: Inits<String>,
    elsewhere: BTreeMap<Object, String>,
    /// Name and field key of each object known not to be initialised.
    clean: BTreeSet<(String, String)>,
    /// A call the reader does not follow was made already ([`Reader::hide`]).
    hid: bool,
    /// By the variable that holds a tested call's result, or `@` and the call's
    /// token.
    results: BTreeMap<String, Vec<Outcome>>,
}

/// One automatic `struct` declaration inside a function body.
struct AutoDecl {
    at: usize,
    name: String,
    tag: String,
    /// Fields that may be statically initialised at this declaration.
    statically_init: BTreeSet<String>,
}

/// Extra per-function information beyond [`Frame`].
struct Extras {
    /// Automatic local `struct` declarations (re-created on each execution).
    auto_decls: Vec<AutoDecl>,
    /// Non-automatic (`static`) local `struct` declarations with static
    /// initialisers, by `(tag.field, site)`.
    static_inits: Vec<(String, String)>,
    /// Scalar variables whose own assignments alone change them (for tracking
    /// `ret = pthread_cond_init(...)`).
    values: BTreeSet<String>,
}

/// How an expression's value is used.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Statement,
    Test,
    Return,
}

/// Who receives the result of a call.
enum Received {
    Nothing,
    By(String),
    Elsewhere,
}

/// The ways a function returns, by value: the `(parameter, key)` pairs known
/// clean on that return path.
type Returns = Vec<(Value, BTreeSet<(usize, String)>)>;

fn note<K: Ord>(map: &mut BTreeMap<K, String>, key: K, site: &str) {
    map.entry(key).or_insert_with(|| site.to_owned());
}

/// Two different automatic objects one function declares.
fn apart(frame: &Frame, left: Option<&str>, right: Option<&str>) -> bool {
    matches!((left, right), (Some(a), Some(b))
        if a != b && frame.objects.contains_key(a) && frame.objects.contains_key(b))
}

impl State {
    /// The earlier `init` or static initialiser that may have initialised the
    /// condvar `object` in `base`, if one may.
    fn initialiser(&self, frame: &Frame, object: &Object, base: Option<&str>) -> Option<&String> {
        if let (Object::Key(key), Some(base)) = (object, base)
            && self.clean.contains(&(base.to_owned(), key.clone()))
        {
            return None;
        }
        self.initialised
            .iter()
            .find(|((other, place), _)| {
                other.may_be(object) && !apart(frame, place.as_deref(), base)
            })
            .map(|(_, site)| site)
            .or_else(|| self.running(object))
    }

    /// The `init` another thread may run of `object` at any time.
    fn running(&self, object: &Object) -> Option<&String> {
        self.elsewhere
            .iter()
            .find(|(other, _)| other.may_be(object))
            .map(|(_, site)| site)
    }

    fn taint(&mut self, frame: &Frame, object: Object, base: Option<String>, site: &str) {
        self.clean.retain(|(name, key)| {
            !object.may_be(&Object::Key(key.clone())) || apart(frame, base.as_deref(), Some(name))
        });
        for outcome in self.results.values_mut().flatten() {
            outcome.undo.retain(|(name, key, _)| {
                !object.may_be(&Object::Key(key.clone()))
                    || apart(frame, base.as_deref(), Some(name))
            });
        }
        let base =
            base.filter(|name| frame.objects.contains_key(name) || frame.pointers.contains(name));
        note(&mut self.initialised, (object, base), site);
    }

    /// `name` is about to name another object.
    fn rename(&mut self, name: &str) {
        self.clean.retain(|(clean, _)| clean != name);
        for outcome in self.results.values_mut().flatten() {
            outcome.undo.retain(|(of, _, _)| of != name);
        }
        let of_name = |(_, base): &(Object, Option<String>)| base.as_deref() == Some(name);
        let moved: Vec<_> = self
            .initialised
            .iter()
            .filter(|(key, _)| of_name(key))
            .map(|((object, _), site)| (object.clone(), site.clone()))
            .collect();
        self.initialised.retain(|key, _| !of_name(key));
        for (object, site) in moved {
            note(&mut self.initialised, (object, None), &site);
        }
    }

    fn taint_elsewhere(&mut self, object: Object, site: &str) {
        self.clean
            .retain(|(_, key)| !object.may_be(&Object::Key(key.clone())));
        for outcome in self.results.values_mut().flatten() {
            outcome
                .undo
                .retain(|(_, key, _)| !object.may_be(&Object::Key(key.clone())));
        }
        note(&mut self.elsewhere, object, site);
    }

    /// Only the outcomes `admits` accepts remain for `result`; if every
    /// surviving outcome agrees an `init` failed, undo its taint.
    fn settle(&mut self, frame: &Frame, result: &str, admits: impl Fn(Value) -> bool) {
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
        let to_undo: Vec<(String, String, String)> = first
            .undo
            .iter()
            .filter(|entry| left.iter().all(|outcome| outcome.undo.contains(*entry)))
            .cloned()
            .collect();
        for (name, key, site) in to_undo {
            let entry = (Object::Key(key.clone()), Some(name.clone()));
            if self.initialised.get(&entry) == Some(&site) {
                self.initialised.remove(&entry);
            }
            if self
                .initialiser(frame, &Object::Key(key.clone()), Some(&name))
                .is_none()
            {
                self.clean.insert((name, key));
            }
        }
        self.results.insert(result.to_owned(), left);
    }

    /// Both paths: what either may have initialised, and what is clean on each.
    fn join(&mut self, other: &Self, frame: &Frame) {
        let clean = self
            .clean
            .union(&other.clean)
            .filter(|(name, key)| {
                let object = Object::Key(key.clone());
                self.initialiser(frame, &object, Some(name)).is_none()
                    && other.initialiser(frame, &object, Some(name)).is_none()
            })
            .cloned()
            .collect();
        self.clean = clean;
        self.hid &= other.hid;
        for (key, site) in &other.initialised {
            note(&mut self.initialised, key.clone(), site);
        }
        for (key, site) in &other.elsewhere {
            note(&mut self.elsewhere, key.clone(), site);
        }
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
                            undo: BTreeSet::new(),
                        });
                    }
                }
            }
            self.results.insert(name.clone(), all.into_iter().collect());
        }
    }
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

/// The states that leave a statement.
#[derive(Default)]
struct Flow {
    normal: Option<State>,
    breaks: Option<State>,
    continues: Option<State>,
    returns: Option<State>,
}

/// Fields of `struct TAG` declared at `name` that a static initialiser may
/// initialise (fail-closed may-analysis).
fn may_be_statically_initialised(
    scans: &[FileScan],
    scan: &FileScan,
    name: usize,
    tag: &str,
    initialiser: Option<&str>,
    unseen: &Unseen<'_>,
    keys: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut found = static_initialised(scans, scan, name, tag, initialiser, unseen);
    let Some(initialiser) = initialiser else {
        return found;
    };
    let tokens = scan.tokens.as_slice();
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    if at(name + 1) != "=" {
        return found;
    }
    let fields: Vec<String> = keys
        .iter()
        .filter_map(|key| key.split_once('.'))
        .filter(|(own, _)| *own == tag)
        .map(|(_, field)| field.to_owned())
        .collect();
    if fields.is_empty() {
        return found;
    }
    if at(name + 2) == "{"
        && let Some(close) = matching(tokens, name + 2, "{", "}")
    {
        let has_token = (name + 3..close).any(|index| at(index) == initialiser);
        let has_macro = (name + 3..close).any(|index| unseen.macros.contains_key(at(index)));
        if !has_token && !(has_macro && unseen.replacements.contains(initialiser)) {
            return found;
        }
        let entries: Vec<Vec<&str>> = arguments(tokens, name + 2, close)
            .into_iter()
            .map(|range| texts(tokens, range))
            .collect();
        let all_designated = !entries.is_empty()
            && entries
                .iter()
                .all(|words| matches!(words.as_slice(), [".", _, "=", ..]));
        if all_designated {
            for words in &entries {
                if let [".", field, "=", rest @ ..] = words.as_slice()
                    && fields.iter().any(|known| known == field)
                    && (rest.contains(&initialiser)
                        || (unseen.replacements.contains(initialiser)
                            && rest.iter().any(|word| unseen.macros.contains_key(*word))))
                {
                    found.insert((*field).to_owned());
                }
            }
            return found;
        }
        // Positional or mixed initialiser containing the token (or a macro that
        // may expand to it): conservatively taint every condvar field of `tag`.
        found.extend(fields);
        return found;
    }
    // Non-braced initialiser (e.g. a macro `BOX_INITIALIZER`).
    let end = initializer_end(tokens, name + 1, tokens.len());
    let has_token = (name + 2..end).any(|index| at(index) == initialiser);
    let has_macro = (name + 2..end).any(|index| unseen.macros.contains_key(at(index)));
    if has_token || (has_macro && unseen.replacements.contains(initialiser)) {
        found.extend(fields);
    }
    found
}

fn build_extras(
    scans: &[FileScan],
    scan: &FileScan,
    definition: &Definition,
    frame: &Frame,
    initialiser: Option<&str>,
    unseen: &Unseen<'_>,
    keys: &BTreeSet<String>,
) -> Extras {
    let tokens = scan.tokens.as_slice();
    let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
    let declared = unseen::declarators(tokens, definition.body);
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for (name, _) in &definition.parameters {
        *count.entry(name).or_default() += 1;
    }
    for found in &declared {
        *count.entry(at(found.name)).or_default() += 1;
    }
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
    let mut auto_decls = Vec::new();
    let mut static_inits = Vec::new();
    let mut values_set = BTreeSet::new();
    for found in &declared {
        let name = at(found.name);
        let array = at(found.name + 1) == "[";
        if found.pointer {
            continue;
        }
        let words = texts(tokens, found.words);
        match tag_of(&words) {
            Some(tag) => {
                let fields = may_be_statically_initialised(
                    scans,
                    scan,
                    found.name,
                    &tag,
                    initialiser,
                    unseen,
                    keys,
                );
                if found.plain && !array && frame.objects.contains_key(name) {
                    auto_decls.push(AutoDecl {
                        at: found.name,
                        name: name.to_owned(),
                        tag,
                        statically_init: fields,
                    });
                } else {
                    let line = tokens[found.name].line;
                    let site = format!("the static initialiser at {}:{line}", scan.path);
                    for field in fields {
                        static_inits.push((format!("{tag}.{field}"), site.clone()));
                    }
                }
            }
            None if found.plain && !array && single(name) && !taken.contains(name) => {
                values_set.insert(name.to_owned());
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
        if tag_of(&words).is_none() && single(name) && !taken.contains(name.as_str()) {
            values_set.insert(name.clone());
        }
    }
    Extras {
        auto_decls,
        static_inits,
        values: values_set,
    }
}

struct Reader<'a> {
    scans: &'a [FileScan],
    definitions: &'a [Definition],
    tables: &'a SyncTables,
    unseen: &'a Unseen<'a>,
    trees: &'a BTreeMap<usize, Result<Vec<Stmt>, String>>,
    /// Functions that touch a condvar, or call one that does.
    relevant: BTreeSet<usize>,
    frames: BTreeMap<usize, Frame>,
    extras: BTreeMap<usize, Extras>,
    keys: BTreeSet<String>,
    /// File-scope static initialisers, by `(tag.field, site)`.
    file_inits: BTreeMap<String, String>,
    effects: BTreeMap<usize, Effects>,
    /// What a call the reader does not follow may initialise.
    hidden: BTreeMap<Object, String>,
    /// Definition -> parameters and keys every path through it leaves
    /// destroyed (clean).
    destroys: BTreeMap<usize, BTreeSet<(usize, String)>>,
    /// Definition -> the `init`s no `destroy` in it follows, once
    /// [`Reader::destroys`] is complete.
    leaves: Option<BTreeMap<usize, Inits<usize>>>,
    /// Definition -> per return value, parameters and keys left clean.
    returns: BTreeMap<usize, Returns>,
    /// Return summaries collected during the current [`Reader::run`].
    returning: BTreeMap<usize, Returns>,
    /// What each function is entered with, once a caller was read.
    entries: BTreeMap<usize, State>,
    /// Functions whose entry changed.
    changed: BTreeSet<usize>,
    /// Functions that may make a call the reader does not follow, themselves,
    /// through a callee or on a thread they start.
    hides: BTreeSet<usize>,
    /// Only summaries are being computed.
    summarising: bool,
    /// Name token of an `init`, by definition, with the earlier `init` or
    /// static initialiser that may reach it.
    reached: BTreeMap<(usize, usize), String>,
}

impl<'a> Reader<'a> {
    fn tokens(&self, definition: usize) -> &'a [Token] {
        &self.scans[self.definitions[definition].file].tokens
    }

    fn at(&self, definition: usize, index: usize) -> String {
        let scan = &self.scans[self.definitions[definition].file];
        format!("{}:{}", scan.path, scan.tokens[index].line)
    }

    /// Code a body includes is not read: it may initialise any condvar.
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
    /// initialise through its arguments.
    fn handed(&self, definition: usize, call: &Call) -> Vec<(Object, Option<String>)> {
        let tokens = self.tokens(definition);
        let text = tokens[call.name].text.as_str();
        if !call.callees.is_empty() || self.unseen.has_role(text) {
            return Vec::new();
        }
        let frame = &self.frames[&definition];
        let mut out = Vec::new();
        for range in &call.arguments {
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

    /// The callee's `init`s as its caller names them.
    fn translated(
        &self,
        definition: usize,
        call: &Call,
        inits: &Inits<usize>,
    ) -> Vec<(Object, Option<String>, String)> {
        let tokens = self.tokens(definition);
        let frame = &self.frames[&definition];
        let argument = |position: usize| match &call.spawned {
            None => call.arguments.get(position).copied(),
            Some(handed) => handed.filter(|_| position == 0),
        };
        inits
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

    /// The least fixed point of what each function may initialise.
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
            // An automatic object the function declares ends with it.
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
        for (key, site) in &self.extras[&id].static_inits {
            own(Object::Key(key.clone()), None, site);
        }
        let mut elsewhere = BTreeMap::new();
        for call in self.calls(id, self.definitions[id].body) {
            let site = self.at(id, call.name);
            if tokens[call.name].text == self.tables.roles.cond_init
                && !self.unseen.macros.contains_key(&tokens[call.name].text)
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
        for (object, site) in elsewhere {
            note(&mut effects.elsewhere, object, &site);
        }
        effects
    }

    /// A state in which every `init` of `from` (and every file-scope static
    /// initialiser) may have run.
    fn after(&self, from: impl IntoIterator<Item = usize>) -> State {
        let mut state = self.base_state();
        for id in from {
            let Some(effects) = self.effects.get(&id) else {
                continue;
            };
            for ((object, _), site) in &effects.own {
                let object = match object {
                    Object::Parameter(_) => Object::Any,
                    object => object.clone(),
                };
                note(&mut state.initialised, (object, None), site);
            }
            for (object, site) in &effects.elsewhere {
                note(&mut state.initialised, (object.clone(), None), site);
            }
        }
        state
    }

    /// A fresh state seeded with file-scope static initialisers.
    fn base_state(&self) -> State {
        let mut state = State::default();
        for (key, site) in &self.file_inits {
            note(
                &mut state.initialised,
                (Object::Key(key.clone()), None),
                site,
            );
        }
        state
    }

    /// Apply a body's initial object declarations (automatic locals are clean
    /// unless statically initialised; `static` locals with static initialisers
    /// taint their key).
    fn seed_locals(&self, id: usize, state: &mut State) {
        let frame = &self.frames[&id];
        for (key, site) in &self.extras[&id].static_inits {
            note(
                &mut state.initialised,
                (Object::Key(key.clone()), None),
                site,
            );
        }
        for decl in &self.extras[&id].auto_decls {
            self.apply_auto_decl(id, decl, state);
        }
        // Any automatic local in `frame.objects` not covered by `auto_decls`.
        for name in frame.objects.keys() {
            if !self.extras[&id].auto_decls.iter().any(|d| d.name == *name) {
                for key in &self.keys {
                    state.clean.insert((name.clone(), key.clone()));
                }
            }
        }
    }

    fn apply_auto_decl(&self, id: usize, decl: &AutoDecl, state: &mut State) {
        let site = format!("the static initialiser at {}", self.at(id, decl.at));
        for key in &self.keys {
            let Some((tag, field)) = key.split_once('.') else {
                continue;
            };
            if tag != decl.tag {
                continue;
            }
            let entry = (Object::Key(key.clone()), Some(decl.name.clone()));
            state.initialised.remove(&entry);
            for outcome in state.results.values_mut().flatten() {
                outcome
                    .undo
                    .retain(|(of, k, _)| !(of == &decl.name && k == key));
            }
            if decl.statically_init.contains(field) {
                state.clean.remove(&(decl.name.clone(), key.clone()));
                note(&mut state.initialised, entry, &site);
            } else {
                state.clean.insert((decl.name.clone(), key.clone()));
            }
        }
    }

    /// An entry of `id`: its automatic locals start in their declared state.
    fn enter(&mut self, id: usize, mut state: State) {
        self.seed_locals(id, &mut state);
        let frame = &self.frames[&id];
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
            ..State::default()
        };
        for ((object, _), site) in &state.initialised {
            note(&mut inner.initialised, (object.clone(), None), site);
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
                if state.initialiser(frame, &object, Some(&name)).is_none() {
                    inner.clean.insert((parameter.clone(), key.clone()));
                }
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
            state.taint(frame, object.clone(), None, site);
            state.taint_elsewhere(object.clone(), site);
        }
    }

    fn check_init(
        &mut self,
        (definition, name): (usize, usize),
        range: Option<&(usize, usize)>,
        state: &State,
    ) {
        if self.summarising {
            return;
        }
        let frame = &self.frames[&definition];
        let found = range.map_or(Some((Object::Any, None, false)), |range| {
            frame.condvar(self.tokens(definition), *range)
        });
        if let Some((object, base, single)) = found
            && let Some(site) = state.initialiser(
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

    /// Who receives the result of `call` in `range`.
    fn receiver(&self, id: usize, range: (usize, usize), call: &Call, role: Role) -> Received {
        let tokens = self.tokens(id);
        let extras = &self.extras[&id];
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        let mut whole = uncast(tokens, range);
        if texts(tokens, whole).starts_with(&["(", "void", ")"]) {
            whole = uncast(tokens, (whole.0 + 3, whole.1));
        }
        let truth = self.tables.truth_macros.contains(&at(range.0))
            && !self.unseen.macros.contains_key(at(range.0));
        if role == Role::Statement && (whole == (call.name, call.close + 1) || truth) {
            return Received::Nothing;
        }
        if call.name >= range.0 + 2
            && at(call.name - 1) == "="
            && extras.values.contains(at(call.name - 2))
            && initializer_end(tokens, call.name - 1, range.1) == call.close + 1
        {
            return Received::By(at(call.name - 2).to_owned());
        }
        Received::Elsewhere
    }

    /// Outcomes of a tested `init` or helper call, given the `(name, key)`
    /// pairs that were clean before the call and the sites this call tainted
    /// them with.
    fn outcomes(
        &self,
        definition: usize,
        call: &Call,
        was_clean: &BTreeSet<(String, String)>,
        tainted_sites: &BTreeMap<(String, String), String>,
    ) -> Vec<Outcome> {
        let tokens = self.tokens(definition);
        let frame = &self.frames[&definition];
        let text = tokens[call.name].text.as_str();
        if self.unseen.macros.contains_key(text) || call.spawned.is_some() {
            return Vec::new();
        }
        if text == self.tables.roles.cond_init && call.callees.is_empty() {
            let Some((Object::Key(key), Some(base), true)) = call
                .arguments
                .first()
                .and_then(|range| frame.condvar(tokens, *range))
            else {
                return Vec::new();
            };
            let pair = (base.clone(), key.clone());
            if !was_clean.contains(&pair) {
                return Vec::new();
            }
            let Some(site) = tainted_sites.get(&pair) else {
                return Vec::new();
            };
            return vec![
                Outcome {
                    value: Value::Is(0),
                    undo: BTreeSet::new(),
                },
                Outcome {
                    value: Value::NotZero,
                    undo: BTreeSet::from([(base, key, site.clone())]),
                },
            ];
        }
        let [callee] = call.callees[..] else {
            return Vec::new();
        };
        let Some(returns) = self.returns.get(&callee) else {
            return Vec::new();
        };
        if returns.iter().all(|(_, clean)| clean.is_empty()) {
            return Vec::new();
        }
        returns
            .iter()
            .map(|(value, clean)| {
                let undo = clean
                    .iter()
                    .filter_map(|(position, key)| {
                        let (name, _) = call
                            .arguments
                            .get(*position)
                            .and_then(|range| frame.pointed(tokens, *range))?;
                        let pair = (name.clone(), key.clone());
                        if !was_clean.contains(&pair) {
                            return None;
                        }
                        let site = tainted_sites.get(&pair)?;
                        Some((name, key.clone(), site.clone()))
                    })
                    .collect();
                Outcome {
                    value: *value,
                    undo,
                }
            })
            .collect()
    }

    fn expression(
        &mut self,
        definition: usize,
        range: (usize, usize),
        mut state: State,
        role: Role,
    ) -> Option<State> {
        let tokens = self.tokens(definition);
        state.results.retain(|name, _| !name.starts_with('@'));
        // Automatic local `struct` declarations inside this expression range
        // create fresh objects (or apply their static initialiser).
        for index in 0..self.extras[&definition].auto_decls.len() {
            let at = self.extras[&definition].auto_decls[index].at;
            if range.0 <= at && at < range.1 {
                let decl = AutoDecl {
                    at,
                    name: self.extras[&definition].auto_decls[index].name.clone(),
                    tag: self.extras[&definition].auto_decls[index].tag.clone(),
                    statically_init: self.extras[&definition].auto_decls[index]
                        .statically_init
                        .clone(),
                };
                self.apply_auto_decl(definition, &decl, &mut state);
            }
        }
        let raw = calls_in(tokens, range.0, range.1);
        let skipped = evaluated::may_be_skipped(tokens, range, &raw, &self.unseen.macros);
        let calls = self.calls(definition, range);
        let unseen = self.unseen.own.contains_key(&definition)
            && self.unseen.start_in(definition, range).is_some();
        if unseen {
            self.hide(definition, &mut state);
        }
        // What runs again, and what C runs in no fixed order: its inits may
        // come first, and its destroys last.
        let loose = loose_calls(tokens, range, &calls, self.unseen);
        for call in &calls {
            if loose.contains(&call.name) {
                self.inits(definition, call, &mut state);
            }
        }
        let renamed: BTreeSet<&str> = (range.0..range.1)
            .filter(|index| write_of(tokens, *index).is_some())
            .map(|index| tokens[index].text.as_str())
            .collect();
        let mut results: Vec<(String, Vec<Outcome>)> = Vec::new();
        let mut live = true;
        for call in &calls {
            let text = tokens[call.name].text.as_str();
            let roles = &self.tables.roles;
            let sure = !skipped.contains(&call.name)
                && !loose.contains(&call.name)
                && !self.unseen.macros.contains_key(text);
            if text == roles.cond_init && !self.unseen.macros.contains_key(text) {
                self.check_init((definition, call.name), call.arguments.first(), &state);
            }
            for callee in &call.callees {
                if self.relevant.contains(callee) && !self.summarising {
                    let inner = self.handed_down(definition, call, *callee, &state);
                    self.enter(*callee, inner);
                }
            }
            let frame = &self.frames[&definition];
            let was_clean: BTreeSet<(String, String)> = if sure {
                state
                    .clean
                    .iter()
                    .filter(|(name, _)| !renamed.contains(name.as_str()))
                    .cloned()
                    .collect()
            } else {
                BTreeSet::new()
            };
            let tainted_sites = self.inits(definition, call, &mut state);
            if sure {
                let outcomes = self.outcomes(definition, call, &was_clean, &tainted_sites);
                if !outcomes.is_empty() {
                    match self.receiver(definition, range, call, role) {
                        Received::Nothing => {}
                        Received::By(name) => results.push((name, outcomes)),
                        Received::Elsewhere => {
                            state.results.insert(format!("@{}", call.name), outcomes);
                        }
                    }
                }
            }
            let mut cleaned = BTreeSet::new();
            if sure
                && text == roles.cond_destroy
                && !self.unseen.macros.contains_key(text)
                && let Some((Object::Key(key), Some(base), true)) = call
                    .arguments
                    .first()
                    .and_then(|range| frame.condvar(tokens, *range))
            {
                cleaned.insert((base, key));
            }
            if sure
                && call.spawned.is_none()
                && let [callee] = call.callees[..]
            {
                for (position, key) in self.destroys.get(&callee).into_iter().flatten() {
                    if let Some((name, _)) = call
                        .arguments
                        .get(*position)
                        .and_then(|range| frame.pointed(tokens, *range))
                    {
                        cleaned.insert((name, key.clone()));
                    }
                }
            }
            cleaned.retain(|(_, key)| state.running(&Object::Key(key.clone())).is_none());
            for (name, key) in &cleaned {
                if !renamed.contains(name.as_str()) {
                    let entry = (Object::Key(key.clone()), Some(name.clone()));
                    state.initialised.remove(&entry);
                }
            }
            state.clean.extend(cleaned);
            live &= !(sure && self.tables.exits.contains(&text));
        }
        if unseen {
            self.hide(definition, &mut state);
        }
        self.assignments(definition, range, &mut state);
        state.results.extend(results);
        live.then_some(state)
    }

    /// Everything a call may initialise, itself and through what it runs.
    /// Returns `(name, key) -> site` for entries tainted with a known `base`.
    fn inits(
        &self,
        definition: usize,
        call: &Call,
        state: &mut State,
    ) -> BTreeMap<(String, String), String> {
        let tokens = self.tokens(definition);
        let frame = &self.frames[&definition];
        let site = self.at(definition, call.name);
        let mut tainted = BTreeMap::new();
        let mut record_taint =
            |state: &mut State, object: Object, base: Option<String>, s: &str| {
                if let (Object::Key(key), Some(name)) = (&object, &base) {
                    tainted
                        .entry((name.clone(), key.clone()))
                        .or_insert_with(|| s.to_owned());
                }
                state.taint(frame, object, base, s);
            };
        if tokens[call.name].text == self.tables.roles.cond_init
            && !self.unseen.macros.contains_key(&tokens[call.name].text)
        {
            let found = call
                .arguments
                .first()
                .map_or(Some((Object::Any, None, false)), |range| {
                    frame.condvar(tokens, *range)
                });
            if let Some((object, base, _)) = found {
                record_taint(state, object, base, &site);
            }
        }
        for (object, base) in self.handed(definition, call) {
            record_taint(state, object, base, &format!("the call at {site}"));
        }
        if call.spawned.is_some() && call.callees.is_empty() {
            for (object, site) in &self.hidden {
                state.taint_elsewhere(object.clone(), site);
            }
        }
        for callee in &call.callees {
            if self.hides.contains(callee) {
                self.hide(definition, state);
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
                    record_taint(state, object, base, &site);
                } else {
                    state.taint_elsewhere(object, &site);
                }
            }
            for (object, site) in &effects.elsewhere {
                state.taint_elsewhere(object.clone(), site);
            }
        }
        tainted
    }

    /// A pointer that changes names another object; a scalar result variable
    /// written loses its remembered outcome.
    fn assignments(&self, definition: usize, range: (usize, usize), state: &mut State) {
        let tokens = self.tokens(definition);
        let frame = &self.frames[&definition];
        let at = |index: usize| tokens.get(index).map_or("", |token| token.text.as_str());
        for index in range.0..range.1 {
            let name = at(index);
            if !is_identifier(name) || (index > 0 && matches!(at(index - 1), "." | "->")) {
                continue;
            }
            let write = write_of(tokens, index);
            if write.is_none() {
                continue;
            }
            state.results.remove(name);
            if !frame.pointers.contains(name) {
                continue;
            }
            let value = match write.flatten() {
                // `NAME = VALUE` or `TYPE *NAME = VALUE`, and nothing else.
                Some(value)
                    if initializer_end(tokens, value - 1, range.1) == range.1
                        && texts(tokens, (range.0, index))
                            .iter()
                            .all(|word| *word == "*" || is_identifier(word)) =>
                {
                    Some(uncast(tokens, (value, range.1)))
                }
                _ => None,
            };
            let fresh = value.is_some_and(|(start, end)| {
                self.tables.allocators.contains(&at(start))
                    && !self.unseen.macros.contains_key(at(start))
                    && matching(tokens, start + 1, "(", ")") == Some(end - 1)
            });
            let source = value.and_then(|value| frame.pointed(tokens, value));
            let clean: Vec<(String, String)> = self
                .keys
                .iter()
                .filter(|key| {
                    let object = Object::Key((*key).clone());
                    match &source {
                        Some((source, _)) => {
                            state.initialiser(frame, &object, Some(source)).is_none()
                        }
                        None => fresh && state.running(&object).is_none(),
                    }
                })
                .map(|key| (name.to_owned(), key.clone()))
                .collect();
            state.rename(name);
            state.clean.extend(clean);
        }
    }

    /// What a test that came out `taken` says about remembered `init` results.
    fn refine(&self, id: usize, range: (usize, usize), taken: bool, state: &mut State) {
        let tokens = self.tokens(id);
        let frame = &self.frames[&id];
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
                let c = |range: (usize, usize)| constant(&texts(tokens, uncast(tokens, range)));
                if let Some(bound) = c((index + 1, end)) {
                    test = (op, bound);
                    end = *index;
                } else if let Some(bound) = c((start, *index)) {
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
            state.settle(frame, name, |value| admits(value, test, taken));
        }
        if first + 1 < last && matching(tokens, first + 1, "(", ")") == Some(last - 1) {
            state.settle(frame, &format!("@{first}"), |value| {
                admits(value, test, taken)
            });
        }
    }

    fn test(
        &mut self,
        id: usize,
        range: Option<(usize, usize)>,
        state: Option<State>,
    ) -> (Option<State>, Option<State>) {
        let Some(range) = range else {
            return (state.clone(), state);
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
            Stmt::Expr(start, end) => {
                normal(self.expression(definition, (*start, *end), state, Role::Statement))
            }
            Stmt::Return(start, end) => {
                let state = self.expression(definition, (*start, *end), state, Role::Return);
                if let Some(state) = &state {
                    let returns = self.returned(definition, (*start, *end), state);
                    self.returning.insert(*start, returns);
                }
                Flow {
                    returns: state,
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
                let (yes, no) = self.test(definition, Some(*cond), Some(state));
                let left = yes.map_or_else(Flow::default, |state| {
                    self.statement(definition, then, state)
                });
                let right = match (els, no) {
                    (Some(els), Some(state)) => self.statement(definition, els, state),
                    (_, no) => normal(no),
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
                    state = state.and_then(|state| {
                        self.expression(definition, *init, state, Role::Statement)
                    });
                }
                let Some(mut entry) = state else {
                    return Flow::default();
                };
                let once = *plain
                    && cond.is_some_and(|range| texts(self.tokens(definition), range) == ["0"]);
                let last = *plain && !macro_loop;
                let mut returns = None;
                loop {
                    let (head, mut exit) = if last {
                        (Some(entry.clone()), None)
                    } else if macro_loop {
                        let head = init.map_or(Some(entry.clone()), |init| {
                            self.expression(definition, init, entry.clone(), Role::Statement)
                        });
                        (head.clone(), head)
                    } else {
                        self.test(definition, *cond, Some(entry.clone()))
                    };
                    let flow = head
                        .map_or_else(Flow::default, |head| self.statement(definition, body, head));
                    let frame = &self.frames[&definition];
                    returns = join(frame, returns, flow.returns);
                    let mut back = join(frame, flow.normal, flow.continues);
                    if let Some(step) = step {
                        back = back.and_then(|state| {
                            self.expression(definition, *step, state, Role::Statement)
                        });
                    }
                    if last {
                        (back, exit) = self.test(definition, *cond, back);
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

    /// The parameters and keys clean at a `return`, by the value it returns.
    fn returned(&self, id: usize, range: (usize, usize), state: &State) -> Returns {
        let tokens = self.tokens(id);
        let frame = &self.frames[&id];
        let of = |clean: &BTreeSet<(String, String)>| -> BTreeSet<(usize, String)> {
            clean
                .iter()
                .filter_map(|(name, key)| Some((*frame.parameters.get(name)?, key.clone())))
                .collect()
        };
        let range = uncast(tokens, range);
        let words = texts(tokens, range);
        if let Some(value) = constant(&words) {
            return vec![(Value::Is(value), of(&state.clean))];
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
                    let mut clean = of(&state.clean);
                    for (name, key, _) in &outcome.undo {
                        if let Some(position) = frame.parameters.get(name) {
                            clean.insert((*position, key.clone()));
                        }
                    }
                    (outcome.value, clean)
                })
                .collect(),
            None => vec![(Value::Any, of(&state.clean))],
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
        self.returning.clear();
        match tree {
            Ok(tree) if self.unseen.included_code(id).is_none() => {
                let flow = self.block(id, tree, state);
                if let Some(end) = &flow.normal {
                    let returns = self.returned(id, (0, 0), end);
                    self.returning.insert(usize::MAX, returns);
                }
                join(&self.frames[&id], flow.normal, flow.returns)
            }
            // A body that is not read runs its calls in any order.
            _ => {
                let calls = self.calls(id, self.definitions[id].body);
                state.clean.clear();
                state.results.clear();
                if let Some(site) = self.included(id) {
                    state.taint(&self.frames[&id], Object::Any, None, &site);
                }
                self.hide(id, &mut state);
                for call in &calls {
                    self.inits(id, call, &mut state);
                }
                for call in &calls {
                    let text = &self.tokens(id)[call.name].text;
                    if *text == self.tables.roles.cond_init
                        && !self.unseen.macros.contains_key(text)
                    {
                        self.check_init((id, call.name), call.arguments.first(), &state);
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

    /// The `init`s of a function, and of all it calls, that may be the last
    /// thing to happen to their condvar when it returns.
    fn left_by(&mut self, id: usize) -> Inits<usize> {
        let mut left = Inits::new();
        let mut start = State::default();
        self.seed_locals(id, &mut start);
        let Some(exit) = self.run(id, start) else {
            return left;
        };
        let frame = &self.frames[&id];
        for ((object, base), site) in &exit.initialised {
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

    /// The parameters and keys every path through `id` leaves destroyed
    /// (clean), whatever was initialised before.
    fn destroyed_by(&mut self, id: usize) -> BTreeSet<(usize, String)> {
        let mut worst = State::default();
        note(&mut worst.initialised, (Object::Any, None), "");
        let Some(exit) = self.run(id, worst) else {
            return BTreeSet::new();
        };
        let frame = &self.frames[&id];
        exit.clean
            .iter()
            .filter_map(|(name, key)| Some((*frame.parameters.get(name)?, key.clone())))
            .collect()
    }

    /// For each return value of `id`, the parameters and keys left clean when
    /// entered clean.
    fn clean_returns_by(&mut self, id: usize) -> Returns {
        let mut start = State::default();
        self.seed_locals(id, &mut start);
        let frame = &self.frames[&id];
        for name in frame.parameters.keys() {
            for key in &self.keys {
                start.clean.insert((name.clone(), key.clone()));
            }
        }
        self.run(id, start);
        let mut returns: Returns = std::mem::take(&mut self.returning)
            .into_values()
            .flatten()
            .collect();
        returns.sort();
        returns.dedup();
        returns
    }

    fn derive(
        &mut self,
        callers: &BTreeMap<usize, BTreeSet<usize>>,
        open: &BTreeSet<usize>,
        roots: &BTreeSet<usize>,
    ) {
        self.effects.clear();
        self.hidden.clear();
        self.destroys.clear();
        self.leaves = None;
        self.returns.clear();
        self.entries.clear();
        self.close_effects(callers);
        for ((object, _), site) in self.after(open.iter().copied()).initialised {
            note(&mut self.hidden, object, &site);
        }
        let init_name = self.tables.roles.cond_init.as_str();
        if self.unseen.replacements.contains(init_name) {
            note(&mut self.hidden, Object::Any, "a macro's replacement");
        }

        // 1. What each function destroys on every path, from none up.
        self.summarising = true;
        let mut work = self.relevant.clone();
        while let Some(id) = work.pop_first() {
            let destroyed = self.destroyed_by(id);
            if !destroyed.is_empty() && self.destroys.get(&id) != Some(&destroyed) {
                self.destroys.insert(id, destroyed);
                work.extend(callers.get(&id).into_iter().flatten().copied());
            }
        }
        // 2. The `init`s each function returns with, from none up.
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
        // 3. Per-return-value clean parameters (for helpers like `checked` and
        //    `passed` that report a failed `init`).
        let mut work = self.relevant.clone();
        while let Some(id) = work.pop_first() {
            let returns = self.clean_returns_by(id);
            if self.returns.get(&id) != Some(&returns) {
                self.returns.insert(id, returns);
                work.extend(callers.get(&id).into_iter().flatten().copied());
            }
        }
        self.summarising = false;
        self.reached.clear();

        let every: Vec<usize> = self.relevant.iter().copied().collect();
        let starts: BTreeSet<usize> = every
            .iter()
            .copied()
            .filter(|id| roots.contains(id) || open.contains(id) || !callers.contains_key(id))
            .collect();
        for id in &starts {
            let state = if roots.contains(id) && !open.contains(id) {
                self.base_state()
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
            let state = self.after(every.iter().copied());
            self.enter(id, state);
        }
    }
}

/// Every `pthread_cond_init`, by file and name token, that an earlier `init` or
/// static initialiser (`PTHREAD_COND_INITIALIZER`) of the same condvar may
/// reach with no `destroy` between, with where that earlier initialisation
/// stands.
pub(super) fn read(
    program: Program<'_>,
    trees: &BTreeMap<usize, Result<Vec<Stmt>, String>>,
    graph: &Graph,
) -> BTreeMap<(String, usize), String> {
    let (scans, definitions, tables, unseen) = program;
    let roles = &tables.roles;
    let has_init = graph.relevant.iter().any(|id| {
        let tokens = &scans[definitions[*id].file].tokens;
        program_calls(program, *id, definitions[*id].body)
            .iter()
            .any(|call| tokens[call.name].text == roles.cond_init)
    });
    if !has_init {
        return BTreeMap::new();
    }
    let initialiser = tables
        .refused_tokens
        .iter()
        .find(|(_, refusal)| *refusal == ReadRefusal::StaticInitializer)
        .map(|(token, _)| *token);
    let mut reader = Reader {
        scans,
        definitions,
        tables,
        unseen,
        trees,
        relevant: graph.relevant.clone(),
        frames: BTreeMap::new(),
        extras: BTreeMap::new(),
        keys: BTreeSet::new(),
        file_inits: BTreeMap::new(),
        effects: BTreeMap::new(),
        hidden: BTreeMap::new(),
        destroys: BTreeMap::new(),
        leaves: None,
        returns: BTreeMap::new(),
        returning: BTreeMap::new(),
        entries: BTreeMap::new(),
        changed: BTreeSet::new(),
        hides: unseen.own.keys().copied().collect(),
        summarising: true,
        reached: BTreeMap::new(),
    };
    for id in reader.relevant.clone() {
        let frame = Frame::new(&scans[definitions[id].file], &definitions[id], unseen);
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
        reader.frames.insert(id, frame);
    }
    for id in reader.relevant.clone() {
        let scan = &scans[definitions[id].file];
        let extras = build_extras(
            scans,
            scan,
            &definitions[id],
            &reader.frames[&id],
            initialiser,
            unseen,
            &reader.keys,
        );
        reader.extras.insert(id, extras);
    }
    for scan in scans {
        for (at, tag) in file_objects(scan) {
            let fields = may_be_statically_initialised(
                scans,
                scan,
                at,
                &tag,
                initialiser,
                unseen,
                &reader.keys,
            );
            let line = scan.tokens[at].line;
            let site = format!("the static initialiser at {}:{line}", scan.path);
            for field in fields {
                note(&mut reader.file_inits, format!("{tag}.{field}"), &site);
            }
        }
    }
    let mut work: Vec<usize> = reader.hides.iter().copied().collect();
    while let Some(id) = work.pop() {
        for caller in graph.callers.get(&id).into_iter().flatten() {
            if reader.hides.insert(*caller) {
                work.push(*caller);
            }
        }
    }
    let of = |ids: &BTreeSet<usize>| ids.intersection(&graph.relevant).copied().collect();
    let (open, roots): (BTreeSet<usize>, BTreeSet<usize>) = (of(&graph.open), of(&graph.roots));
    reader.derive(&graph.callers, &open, &roots);
    std::mem::take(&mut reader.reached)
        .into_iter()
        .map(|((id, token), site)| ((scans[definitions[id].file].path.clone(), token), site))
        .collect()
}
