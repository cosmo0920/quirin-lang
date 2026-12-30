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

//! Wrapper caller-argument key resolution for unkeyed condvar signals and waits
//! (card **CONDVAR-UNKEYED-OBJECTS**, gateway rule 10q as amended).
//!
//! When a signal or wait passes a plain pointer (not a field-keyed object), we
//! check whether that argument is an immutable parameter (or local alias of
//! one) of its enclosing function. If the function's caller set is complete
//! (no macro hiding it, no unresolved census entry, unambiguous linkage, no
//! non-call reference or address-taken use, every caller body read, at least
//! one caller, and no recursion), we read what every caller passes for that
//! parameter and count the signal or wait under those field keys. Anything
//! else fails closed, leaving the site unkeyed.

use std::collections::{BTreeMap, BTreeSet};

use super::confined;
use super::destroyed::{Frame, uncast};
use super::unseen::Unseen;
use super::{
    Definition, FileScan, ReadSite, Stmt, SyncSite, arguments, matching, object_key, texts,
};
use crate::thread_entry_census::CensusReading;

#[derive(Clone, Debug, PartialEq, Eq)]
enum ArgRef {
    Key(String),
    Param(usize),
    Unknown,
}

impl ArgRef {
    fn into_key(self) -> Option<String> {
        match self {
            Self::Key(k) => Some(k),
            Self::Param(_) | Self::Unknown => None,
        }
    }
}

struct Resolver<'a> {
    scans: &'a [FileScan],
    definitions: &'a [Definition],
    unseen: &'a Unseen<'a>,
    census: &'a CensusReading,
    unread_defs: BTreeSet<usize>,
    frames: BTreeMap<usize, Frame>,
    /// Cached complete caller list for a definition: `Some(callers)` where
    /// each entry is `(caller_def_id, open_paren_idx, close_paren_idx)`, or
    /// `None` if the caller set is incomplete/unresolved (fail-closed).
    #[allow(clippy::type_complexity)]
    callers: BTreeMap<usize, Option<Vec<(usize, usize, usize)>>>,
}

impl<'a> Resolver<'a> {
    fn new(
        scans: &'a [FileScan],
        definitions: &'a [Definition],
        unseen: &'a Unseen<'a>,
        census: &'a CensusReading,
        trees: &BTreeMap<usize, Result<Vec<Stmt>, String>>,
    ) -> Self {
        let unread_defs = trees
            .iter()
            .filter_map(|(id, res)| res.is_err().then_some(*id))
            .collect();
        Self {
            scans,
            definitions,
            unseen,
            census,
            unread_defs,
            frames: BTreeMap::new(),
            callers: BTreeMap::new(),
        }
    }

    fn frame(&mut self, def_id: usize) -> &Frame {
        self.frames.entry(def_id).or_insert_with(|| {
            let def = &self.definitions[def_id];
            Frame::new(&self.scans[def.file], def, self.unseen)
        })
    }

    fn arg_ref(&mut self, def_id: usize, range: (usize, usize)) -> ArgRef {
        let file = self.definitions[def_id].file;
        let _ = self.frame(def_id);
        let tokens = &self.scans[file].tokens;
        let frame = &self.frames[&def_id];
        if let Some(key) = object_key(tokens, range, &frame.types) {
            return ArgRef::Key(key);
        }
        let inner = uncast(tokens, range);
        let words = texts(tokens, inner);
        if let [name] = words.as_slice()
            && let Some(&param_idx) = frame.parameters.get(*name)
            && !is_name_mutated_in_body(tokens, self.definitions[def_id].body, name)
        {
            return ArgRef::Param(param_idx);
        }
        ArgRef::Unknown
    }

    /// Find the complete set of direct call sites of `def_id`, or `None` if
    /// `def_id` may be called through a pointer, macro, unread body, ambiguous
    /// external name, or has no callers at all.
    fn callers_of(&mut self, def_id: usize) -> Option<Vec<(usize, usize, usize)>> {
        if let Some(cached) = self.callers.get(&def_id) {
            return cached.clone();
        }
        let result = self.compute_callers(def_id);
        self.callers.insert(def_id, result.clone());
        result
    }

    fn compute_callers(&self, def_id: usize) -> Option<Vec<(usize, usize, usize)>> {
        let def = &self.definitions[def_id];
        let plain = confined::plain(&def.census);
        let is_static = def.census.contains("::");

        // A macro with this name may hide calls or rename it.
        if self.unseen.macros.contains_key(plain) {
            return None;
        }
        // If the thread-entry census marked this function unresolved, fail closed.
        if let Some(census_id) = self.census.index(&def.census)
            && self.census.unresolved.contains_key(&census_id)
        {
            return None;
        }
        // External linkage must be unambiguous across the file set.
        if !is_static {
            let external_defs = self
                .definitions
                .iter()
                .filter(|d| !d.census.contains("::") && confined::plain(&d.census) == plain)
                .count();
            if external_defs != 1 {
                return None;
            }
        }

        // Token index of `def`'s own function name (immediately before the `(`
        // of its parameter list, which ends at `def.body.0 - 1`).
        let own_name_token = {
            let tokens = &self.scans[def.file].tokens;
            let mut close_paren = def.body.0.checked_sub(1)?;
            while close_paren > 0 && tokens[close_paren].text != ")" {
                close_paren -= 1;
            }
            if tokens[close_paren].text != ")" {
                return None;
            }
            let mut depth = 0usize;
            let mut open_paren = None;
            for i in (0..=close_paren).rev() {
                match tokens[i].text.as_str() {
                    ")" => depth += 1,
                    "(" => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            open_paren = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            open_paren?.checked_sub(1)?
        };

        let files_in_scope: Vec<usize> = if is_static {
            vec![def.file]
        } else {
            (0..self.scans.len()).collect()
        };

        let mut found = Vec::new();
        for file in files_in_scope {
            // If `def` is external and `file` defines a `static` function of
            // the same plain name, references in `file` bind to that static.
            if !is_static && self.unseen.candidates(file, plain) != [def_id].as_slice() {
                continue;
            }
            let tokens = &self.scans[file].tokens;
            for (index, token) in tokens.iter().enumerate() {
                if token.text != plain {
                    continue;
                }
                // Struct/union field access `x.name` or `x->name` is not the function.
                if index > 0 && matches!(tokens[index - 1].text.as_str(), "." | "->") {
                    continue;
                }
                // Skip `def`'s own definition header.
                if file == def.file && index == own_name_token {
                    continue;
                }
                // Find enclosing definition body, if any.
                let enclosing = self
                    .definitions
                    .iter()
                    .enumerate()
                    .find(|(_, d)| d.file == file && d.body.0 < index && index < d.body.1)
                    .map(|(id, _)| id);

                let followed_by_paren = tokens.get(index + 1).is_some_and(|t| t.text == "(");
                if !followed_by_paren {
                    // Non-call reference (address taken, callback, spawn entry,
                    // local shadowing, or table entry): caller set is incomplete.
                    return None;
                }
                let Some(enclosing_id) = enclosing else {
                    // File-scope `name(...)` is a prototype/declaration unless
                    // it appears in an initializer (`=`).
                    let mut back = index;
                    while back > 0 {
                        back -= 1;
                        match tokens[back].text.as_str() {
                            ";" | "}" | "{" => break,
                            "=" => return None,
                            _ => {}
                        }
                    }
                    continue;
                };
                if self.unread_defs.contains(&enclosing_id) {
                    return None;
                }
                let open = index + 1;
                let close = matching(tokens, open, "(", ")")?;
                found.push((enclosing_id, open, close));
            }
        }

        // At least one direct caller is required; a 0-caller wrapper may be an
        // external entry point and stays unresolved.
        (!found.is_empty()).then_some(found)
    }

    fn resolve_single(
        &mut self,
        def_id: usize,
        param_idx: usize,
        visited: &mut BTreeSet<(usize, usize)>,
    ) -> Option<BTreeSet<String>> {
        if !visited.insert((def_id, param_idx)) {
            return None;
        }
        let callers = self.callers_of(def_id)?;
        let mut out = BTreeSet::new();
        for (caller_id, open, close) in callers {
            let file = self.definitions[caller_id].file;
            let args = arguments(&self.scans[file].tokens, open, close);
            let Some(&arg_range) = args.get(param_idx) else {
                visited.remove(&(def_id, param_idx));
                return None;
            };
            match self.arg_ref(caller_id, arg_range) {
                ArgRef::Key(k) => {
                    out.insert(k);
                }
                ArgRef::Param(q) => {
                    let Some(inner) = self.resolve_single(caller_id, q, visited) else {
                        visited.remove(&(def_id, param_idx));
                        return None;
                    };
                    out.extend(inner);
                }
                ArgRef::Unknown => {
                    visited.remove(&(def_id, param_idx));
                    return None;
                }
            }
        }
        visited.remove(&(def_id, param_idx));
        (!out.is_empty()).then_some(out)
    }

    fn resolve_pair(
        &mut self,
        def_id: usize,
        cond_ref: ArgRef,
        mutex_ref: ArgRef,
        visited: &mut BTreeSet<usize>,
    ) -> Option<Vec<(Option<String>, Option<String>)>> {
        if !matches!(cond_ref, ArgRef::Param(_)) && !matches!(mutex_ref, ArgRef::Param(_)) {
            return Some(vec![(cond_ref.into_key(), mutex_ref.into_key())]);
        }
        if !visited.insert(def_id) {
            return None;
        }
        let callers = self.callers_of(def_id)?;
        let mut out = BTreeSet::new();
        for (caller_id, open, close) in callers {
            let file = self.definitions[caller_id].file;
            let args = arguments(&self.scans[file].tokens, open, close);
            let caller_cond = match &cond_ref {
                ArgRef::Key(k) => ArgRef::Key(k.clone()),
                ArgRef::Unknown => ArgRef::Unknown,
                ArgRef::Param(pc) => args
                    .get(*pc)
                    .copied()
                    .map_or(ArgRef::Unknown, |r| self.arg_ref(caller_id, r)),
            };
            let caller_mutex = match &mutex_ref {
                ArgRef::Key(k) => ArgRef::Key(k.clone()),
                ArgRef::Unknown => ArgRef::Unknown,
                ArgRef::Param(pm) => args
                    .get(*pm)
                    .copied()
                    .map_or(ArgRef::Unknown, |r| self.arg_ref(caller_id, r)),
            };
            let Some(sub) = self.resolve_pair(caller_id, caller_cond, caller_mutex, visited) else {
                visited.remove(&def_id);
                return None;
            };
            out.extend(sub);
        }
        visited.remove(&def_id);
        (!out.is_empty()).then(|| out.into_iter().collect())
    }
}

/// Fail-closed check: returns `true` if `name` is reassigned, stepped, or has
/// its address taken anywhere in `body`.
fn is_name_mutated_in_body(
    tokens: &[crate::legacy_c::Token],
    body: (usize, usize),
    name: &str,
) -> bool {
    let (start, end) = body;
    for i in start..end.min(tokens.len()) {
        if tokens[i].text != name {
            continue;
        }
        // Skip member accesses `x.name` / `x->name`.
        if i > start && matches!(tokens[i - 1].text.as_str(), "." | "->") {
            continue;
        }
        // Preceded by `&`, `++`, `--`.
        if i > start && tokens[i - 1].text == "&" {
            // Distinguish unary `&name` from binary `expr & name`.
            let is_binary = i >= start + 2
                && (tokens[i - 2].text == ")"
                    || tokens[i - 2].text == "]"
                    || tokens[i - 2]
                        .text
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_'));
            if !is_binary {
                return true;
            }
        }
        if i >= start + 2 && crate::legacy_c::Token::is_step_pair(&tokens[i - 2..i]) {
            return true;
        }
        // Followed by `=` (not `==`), compound assignment, or `++`/`--`.
        if let Some(next) = tokens.get(i + 1) {
            if next.text == "=" {
                let is_eq = tokens.get(i + 2).is_some_and(|t| t.text == "=");
                if !is_eq {
                    return true;
                }
            }
            if matches!(
                next.text.as_str(),
                "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="
            ) {
                return true;
            }
            if matches!(
                next.text.as_str(),
                "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"
            ) && tokens.get(i + 2).is_some_and(|t| t.text == "=")
            {
                return true;
            }
            if i + 2 < end.min(tokens.len())
                && crate::legacy_c::Token::is_step_pair(&tokens[i + 1..i + 3])
            {
                return true;
            }
        }
    }
    false
}

/// Resolve wrapper caller arguments for unkeyed signal and wait sites.
pub(super) fn resolve(
    scans: &[FileScan],
    definitions: &[Definition],
    by_census: &BTreeMap<String, usize>,
    unseen: &Unseen<'_>,
    census: &CensusReading,
    trees: &BTreeMap<usize, Result<Vec<Stmt>, String>>,
    sites: &mut [SyncSite],
) {
    let has_unkeyed = sites.iter().any(|site| match &site.site {
        ReadSite::Signal(signal) => signal.condvar.is_none(),
        ReadSite::Wait(wait) => wait.condvar.is_none() || wait.mutex.is_none(),
        _ => false,
    });
    if !has_unkeyed {
        return;
    }
    let mut resolver = Resolver::new(scans, definitions, unseen, census, trees);
    for site in sites.iter_mut() {
        let Some(&def_id) = by_census.get(&site.function) else {
            continue;
        };
        let file = definitions[def_id].file;
        let tokens = &scans[file].tokens;
        let open = site.token + 1;
        let Some(close) = tokens
            .get(open)
            .filter(|t| t.text == "(")
            .and_then(|_| matching(tokens, open, "(", ")"))
        else {
            continue;
        };
        let args = arguments(tokens, open, close);
        match &mut site.site {
            ReadSite::Signal(signal) if signal.condvar.is_none() => {
                let Some(&arg0) = args.first() else {
                    continue;
                };
                if let ArgRef::Param(param_idx) = resolver.arg_ref(def_id, arg0) {
                    let mut visited = BTreeSet::new();
                    signal.caller_condvars =
                        resolver.resolve_single(def_id, param_idx, &mut visited);
                }
            }
            ReadSite::Wait(wait) if wait.condvar.is_none() || wait.mutex.is_none() => {
                let cond_ref = match &wait.condvar {
                    Some(k) => ArgRef::Key(k.clone()),
                    None => args
                        .first()
                        .copied()
                        .map_or(ArgRef::Unknown, |r| resolver.arg_ref(def_id, r)),
                };
                let mutex_ref = match &wait.mutex {
                    Some(k) => ArgRef::Key(k.clone()),
                    None => args
                        .get(1)
                        .copied()
                        .map_or(ArgRef::Unknown, |r| resolver.arg_ref(def_id, r)),
                };
                if matches!(cond_ref, ArgRef::Param(_)) || matches!(mutex_ref, ArgRef::Param(_)) {
                    let mut visited = BTreeSet::new();
                    wait.caller_pairs =
                        resolver.resolve_pair(def_id, cond_ref, mutex_ref, &mut visited);
                }
            }
            _ => {}
        }
    }
}
