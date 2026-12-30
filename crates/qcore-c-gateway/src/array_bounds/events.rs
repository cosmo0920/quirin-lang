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

//! Card **ARRAY-BOUNDS-INDEX-INVALIDATION**: what changes an index between
//! the test and the access, read from the auditor's tokens.
//!
//! The walk of `array_bounds.rs` reads plain assignments, declarations and
//! steps. This module finds everything else a statement, a condition or a loop
//! may change ([`Effects`]), drops the ranges it reaches
//! ([`crate::index_invalidation::range_survives`]), and walks a loop from a
//! state that holds on every pass ([`walk_loop`]). An unclear token shape is
//! read as the event that drops more.

use super::*;
use crate::index_invalidation::{self, Event, IntType};
use crate::status_witness::WitnessDecl;

pub(super) mod validated_prefix;

/// One function-like or object-like macro the unit defines.
#[derive(Clone, Debug, Default)]
struct Macro {
    body: Vec<Token>,
}

/// Facts of the whole unit.
#[derive(Clone, Debug, Default)]
pub(super) struct UnitFacts {
    macros: BTreeMap<String, Macro>,
    /// Names declared `volatile` or atomic outside every function.
    unstable: Unstable,
    /// Functions whose body is defined in this unit (so library semantics do
    /// not apply to them, rule 11rd §6).
    defined_functions: BTreeSet<String>,
}

impl UnitFacts {
    pub(super) fn of(source: &str, tokens: &[Token]) -> Self {
        let mut macros: BTreeMap<String, Macro> = BTreeMap::new();
        let joined = source.replace("\\\r\n", " ").replace("\\\n", " ");
        for line in joined.lines() {
            let Some(rest) = line.trim_start().strip_prefix('#') else {
                continue;
            };
            let Some(definition) = rest.trim_start().strip_prefix("define") else {
                continue;
            };
            let (parts, _) = tokenize_with_conditionals(definition);
            let Some((name, body)) = parts.split_first() else {
                continue;
            };
            // Every definition of a name counts: which one is in force is a
            // question for the preprocessor.
            macros
                .entry(name.text.clone())
                .or_default()
                .body
                .extend(body.iter().cloned());
        }
        let mut unstable = Unstable::default();
        let mut defined_functions = BTreeSet::new();
        // A name a function declares is that function's: skip its body, and
        // its parameters, which stand inside parentheses.
        let mut file_scope: Vec<Token> = Vec::new();
        let mut at = 0usize;
        while at < tokens.len() {
            let opens = tokens[at].text.as_str();
            let body = opens == "{" && text_before(tokens, at) == Some(")");
            // `_Atomic(T)` and `__attribute__((...))` stay.
            let params = opens == "("
                && text_before(tokens, at)
                    .is_some_and(|before| is_ident(before) && !before.starts_with('_'));
            if params
                && let Some(close) = matching(tokens, at, "(", ")")
                && text_at(tokens, close + 1) == Some("{")
                && let Some(fn_name) = text_before(tokens, at)
            {
                defined_functions.insert(fn_name.to_owned());
            }
            if (body || params)
                && let Some(close) = matching(tokens, at, opens, if body { "}" } else { ")" })
            {
                file_scope.push(tokens[close].clone());
                at = close + 1;
                continue;
            }
            file_scope.push(tokens[at].clone());
            at += 1;
        }
        collect_unstable(&file_scope, &mut unstable);
        Self {
            macros,
            unstable,
            defined_functions,
        }
    }

    /// Whether some macro body names `name`: a use the tokens do not show.
    pub(super) fn macro_mentions(&self, name: &str) -> bool {
        self.macros
            .values()
            .any(|m| m.body.iter().any(|t| t.text == name))
    }

    /// Whether `name` is a macro some definition of which names anything.
    fn reads_names(&self, name: &str) -> bool {
        self.macros
            .get(name)
            .is_some_and(|m| m.body.iter().any(|t| is_ident(&t.text)))
    }

    /// Whether some definition of the macro `name`, or of a macro it names,
    /// `shows` something.
    fn expands_to<'t>(
        &'t self,
        name: &str,
        seen: &mut BTreeSet<&'t str>,
        shows: &dyn Fn(&[Token]) -> bool,
    ) -> bool {
        self.macros.get_key_value(name).is_some_and(|(name, m)| {
            seen.insert(name)
                && (shows(&m.body) || m.body.iter().any(|t| self.expands_to(&t.text, seen, shows)))
        })
    }

    /// The effects of expanding `name`, with every name of its body and of
    /// `arguments` written when the body writes anything.
    fn expansion<'t>(
        &'t self,
        name: &'t str,
        arguments: &[Token],
        open: &[&'t str],
    ) -> Option<Effects> {
        let body = &self.macros.get(name)?.body;
        // A macro is not expanded inside its own expansion (C11 §6.10.3.4p2).
        if open.contains(&name) {
            return None;
        }
        let mut open = open.to_vec();
        open.push(name);
        let mut effects = self.effects_at(body, &open);
        // A parameter's write shows as a write to the parameter.
        let writes = !effects.named.is_empty()
            || !effects.stored.is_empty()
            || !effects.elements.is_empty()
            || effects.pointer_store
            || !effects.addressed.is_empty();
        if writes {
            for token in arguments.iter().chain(body) {
                if is_ident(&token.text) {
                    effects.named.push((token.text.clone(), Write::Other));
                    effects.addressed.insert(token.text.clone());
                }
            }
        }
        Some(effects)
    }

    pub(super) fn effects(&self, tokens: &[Token]) -> Effects {
        self.effects_at(tokens, &[])
    }

    fn effects_at<'t>(&'t self, tokens: &'t [Token], open: &[&'t str]) -> Effects {
        let mut out = Effects::default();
        let mut at = 0usize;
        while at < tokens.len() {
            let text = tokens[at].text.as_str();
            let next = text_at(tokens, at + 1);
            let opens_call = next == Some("(");
            match text {
                "sizeof" | "_Alignof" | "__alignof__" if opens_call => {
                    if let Some(close) = matching(tokens, at + 1, "(", ")") {
                        at = close + 1;
                        continue;
                    }
                }
                "asm" | "__asm__" | "__asm" => out.asm = true,
                "=" if is_assignment(tokens, at) => record_assignment(tokens, at, &mut out),
                "+" | "-" if is_step(tokens, at) => {
                    record_step(tokens, at, &mut out);
                    at += 2;
                    continue;
                }
                "&" if is_address_of(tokens, at) => {
                    if let Some(name) = addressed_name(tokens, at + 1) {
                        out.addressed.insert(name);
                    }
                }
                "?" => out.conditional = true,
                "(" if at > 0
                    && match tokens[at - 1].text.as_str() {
                        "]" => true,
                        ")" => !closes_cast(tokens, at - 1),
                        _ => false,
                    } =>
                {
                    out.call(None);
                }
                ":" if at > 0
                    && is_ident(&tokens[at - 1].text)
                    && next != Some(":")
                    && matches!(
                        text_before(tokens, at - 1),
                        None | Some(";" | "{" | "}" | ")" | ":")
                    ) =>
                {
                    out.entry = true;
                }
                _ if is_ident(text) => {
                    let arguments = match opens_call
                        .then(|| matching(tokens, at + 1, "(", ")"))
                        .flatten()
                    {
                        Some(close) => &tokens[at + 2..close],
                        None => &[],
                    };
                    if let Some(expansion) = self.expansion(text, arguments, open) {
                        out.merge(expansion);
                    } else if opens_call {
                        let call_args = split_call_args(arguments);
                        if index_invalidation::is_dest_only_memory_callee(text)
                            && !self.defined_functions.contains(text)
                            && call_args.len() == 3
                            && let Some(first_arg) = call_args.first()
                            && first_arg.len() == 1
                            && is_ident(&first_arg[0].text)
                        {
                            out.mem_write_targets.insert(first_arg[0].text.clone());
                        } else {
                            out.call(Some(text));
                        }
                    }
                }
                _ => {}
            }
            if matches!(text, "&" | "|") && next == Some(text) {
                out.conditional = true;
            }
            if text == "," && in_operator_group(tokens, at) {
                out.sequenced = true;
            }
            at += 1;
        }
        out
    }
}

/// Names declared `volatile` or atomic.
#[derive(Clone, Debug, Default)]
struct Unstable {
    objects: BTreeSet<String>,
    /// `typedef` names of such types.
    types: BTreeSet<String>,
}

/// Add the names `tokens` declares `volatile` or atomic, and those it declares
/// with a type already in `unstable`.
fn collect_unstable(tokens: &[Token], unstable: &mut Unstable) {
    loop {
        let known = unstable.types.len();
        for (at, token) in tokens.iter().enumerate() {
            let text = token.text.as_str();
            let mut next = at + 1;
            let qualifies = text.starts_with("_Atomic")
                || text.starts_with("atomic_")
                || matches!(text, "volatile" | "__volatile__" | "__volatile");
            if !qualifies && !unstable.types.contains(text) {
                continue;
            }
            let is_typedef = tokens[..at]
                .iter()
                .rev()
                .take_while(|t| !matches!(t.text.as_str(), ";" | "{" | "}"))
                .any(|t| t.text == "typedef");
            if text_at(tokens, next) == Some("(") {
                match matching(tokens, next, "(", ")") {
                    Some(close) if text == "_Atomic" => next = close + 1,
                    _ => continue,
                }
            }
            let mut in_initializer = false;
            let mut depth = 0usize;
            while let Some(text) = text_at(tokens, next) {
                match text {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" if depth == 0 => break,
                    ")" | "]" | "}" => depth -= 1,
                    ";" if depth == 0 => break,
                    "," if depth == 0 => in_initializer = false,
                    "=" => in_initializer = true,
                    _ if !in_initializer
                        && is_ident(text)
                        && matches!(
                            text_at(tokens, next + 1),
                            None | Some(";" | "," | "=" | ")" | "[" | ":")
                        ) =>
                    {
                        if is_typedef {
                            unstable.types.insert(text.to_owned());
                        } else {
                            unstable.objects.insert(text.to_owned());
                        }
                    }
                    _ => {}
                }
                next += 1;
            }
        }
        if unstable.types.len() == known {
            return;
        }
    }
}

/// Facts of one function: what a pointer or a callee may reach.
#[derive(Clone, Debug, Default)]
pub(super) struct FunctionFacts {
    pub(super) unit: Rc<UnitFacts>,
    automatic: BTreeSet<String>,
    static_names: BTreeSet<String>,
    /// Names whose address is taken, and `*x` for an `x` handed out bare: an
    /// array decays there.
    addressed: BTreeSet<String>,
    /// Names declared as a MessagePack object or a part of one, whose layout
    /// the auditor knows ([`field_base_refinement_for_path`]): no member of
    /// one is an array.
    msgpack: BTreeSet<String>,
    /// Names declared as arrays, parameters excluded.
    arrays: BTreeSet<String>,
    /// Names some scope declares as something else.
    not_arrays: BTreeSet<String>,
    /// Roots some path of the function leaves through `->`.
    pointer_roots: BTreeSet<String>,
    types: BTreeMap<String, Option<IntType>>,
    /// Labels every jump to which stands before them.
    forward_labels: BTreeSet<String>,
    /// This function's own unstable names, under the unit's types.
    unstable: Unstable,
}

impl FunctionFacts {
    pub(super) fn of(
        unit: &Rc<UnitFacts>,
        params: &[Token],
        body: &[Token],
        contracts: &ArrayBoundsContractTable,
    ) -> Self {
        let mut facts = Self {
            unit: Rc::clone(unit),
            addressed: unit.effects(body).addressed,
            unstable: Unstable {
                objects: BTreeSet::new(),
                types: unit.unstable.types.clone(),
            },
            ..Default::default()
        };
        for param in split_call_args(params) {
            collect_unstable(param, &mut facts.unstable);
            // `T name`, `T name[N]`, `T (*name)(...)`.
            let head = param
                .iter()
                .position(|t| t.text == "[")
                .unwrap_or(param.len());
            if let Some(at) = param[..head].iter().rposition(|t| is_ident(&t.text)) {
                let words: Vec<&str> = param[..at].iter().map(|t| t.text.as_str()).collect();
                let ty = (head == param.len())
                    .then(|| IntType::of_words(&value_words(&words)))
                    .flatten();
                facts.declare(&param[at].text, ty, false);
                facts.not_arrays.insert(param[at].text.clone());
                if words.iter().any(|word| word.starts_with("msgpack_object")) {
                    facts.msgpack.insert(param[at].text.clone());
                }
            }
            if let Some(at) = param
                .windows(3)
                .position(|w| w[0].text == "(" && w[1].text == "*" && is_ident(&w[2].text))
            {
                facts.declare(&param[at + 2].text, None, false);
            }
        }
        collect_unstable(body, &mut facts.unstable);
        facts.forward_labels = forward_labels(unit, body);
        for at in 0..body.len() {
            let starts = at == 0
                || matches!(body[at - 1].text.as_str(), ";" | "{" | "}" | ":" | ")")
                || body[at - 1].text == "(" && at > 1 && body[at - 2].text == "for";
            if starts && let Some(declaration) = declaration_at(&body[at..]) {
                for (name, ty) in &declaration.names {
                    facts.declare(name, *ty, declaration.is_static);
                }
                if body[at].text.starts_with("msgpack_object") {
                    facts
                        .msgpack
                        .extend(declaration.names.iter().map(|(name, _)| name.clone()));
                }
                facts.not_arrays.extend(
                    declaration
                        .names
                        .iter()
                        .map(|(name, _)| name)
                        .filter(|name| !declaration.arrays.contains(name))
                        .cloned(),
                );
                facts.arrays.extend(declaration.arrays);
            }
            if body[at].text == "-" && text_at(body, at + 1) == Some(">") {
                facts.pointer_roots.extend(path_root(body, at));
            }
            // An array member handed out bare points into its object, and an
            // array handed out bare may be written later.
            if is_ident(&body[at].text)
                && !matches!(text_at(body, at + 1), Some("[" | "." | "("))
                && !(text_at(body, at + 1) == Some("-") && text_at(body, at + 2) == Some(">"))
                && is_bare_operand(body, at)
                && !handed_to_reader(body, at, contracts)
            {
                facts.addressed.insert(format!("*{}", body[at].text));
                if text_before(body, at) == Some(".") {
                    facts.addressed.extend(
                        path_root(body, at - 1).filter(|root| !facts.msgpack.contains(root)),
                    );
                }
            }
        }
        facts
    }

    fn declare(&mut self, name: &str, ty: Option<IntType>, is_static: bool) {
        if is_static {
            self.static_names.insert(name.to_owned());
        }
        self.automatic.insert(name.to_owned());
        // Two scopes may declare one name: only a type they share counts.
        self.types
            .entry(name.to_owned())
            .and_modify(|known| {
                if *known != ty {
                    *known = None;
                }
            })
            .or_insert(ty);
    }

    pub(super) fn int_type(&self, name: &str) -> Option<IntType> {
        self.types.get(name).copied().flatten()
    }

    pub(super) fn unstable(&self, key: &str) -> bool {
        // An element is as unstable as what its pointer or array is declared
        // to hold, and its path as every name in it. A macro of the path may
        // read a name the path does not show.
        if is_memory_path(key) {
            return path_names(key).any(|name| self.unstable(name) || self.unit.reads_names(name));
        }
        // A declared name hides a field or an object of that name elsewhere;
        // a field is only known by its name.
        let own = &self.unstable.objects;
        let unit = &self.unit.unstable.objects;
        let mut parts = key.split('.');
        let root = parts.next().unwrap_or(key);
        own.contains(root)
            || !self.automatic.contains(root) && unit.contains(root)
            || parts.any(|part| own.contains(part) || unit.contains(part))
    }

    fn survives(&self, key: &str, event: Event) -> bool {
        // `*p` and `a[i]` are any object a pointer or a callee may reach.
        if is_memory_path(key) {
            return false;
        }
        let root = key.split('.').next().unwrap_or(key);
        let decl = WitnessDecl {
            automatic: self.automatic.contains(root) && !self.static_names.contains(root),
            volatile: self.unstable(key),
            address_taken: self.addressed.contains(root),
        };
        let through_pointer = key.contains('.') && self.pointer_roots.contains(root);
        index_invalidation::range_survives(decl, through_pointer, event)
    }

    fn survives_dest_only(&self, key: &str, dst_is_local_array: bool, dst: &str) -> bool {
        if is_memory_path(key) {
            return false;
        }
        let root = key.split('.').next().unwrap_or(key);
        let decl = WitnessDecl {
            automatic: self.automatic.contains(root) && !self.static_names.contains(root),
            volatile: self.unstable(key),
            address_taken: self.addressed.contains(root),
        };
        let through_pointer = key.contains('.') && self.pointer_roots.contains(root);
        index_invalidation::range_survives_dest_only_call(
            decl,
            through_pointer,
            dst_is_local_array,
            root == dst,
        )
    }

    pub(super) fn is_defined_function(&self, name: &str) -> bool {
        self.unit.defined_functions.contains(name)
    }
}

/// How a name is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Write {
    /// `x++` or `++x`.
    Increment,
    /// `x += K`, `K` a literal.
    Raise,
    Other,
}

/// What a token run may change, in no order.
#[derive(Clone, Debug, Default)]
pub(super) struct Effects {
    named: Vec<(String, Write)>,
    /// Roots of the member paths stored to.
    stored: BTreeSet<String>,
    /// Names an element of which is stored to.
    elements: BTreeSet<String>,
    addressed: BTreeSet<String>,
    callees: BTreeSet<String>,
    /// Destinations of `memcpy`/`memmove`/`memset` calls whose first argument
    /// is a single identifier; when that identifier is a declared automatic
    /// array, the write is confined to that array object and cannot alias a
    /// distinct automatic scalar even if the scalar's address was taken.
    mem_write_targets: BTreeSet<String>,
    unnamed_call: bool,
    pointer_store: bool,
    asm: bool,
    /// Control may enter in the middle.
    entry: bool,
    /// Some operand may not be evaluated.
    conditional: bool,
    /// A comma operator orders two operands of one statement.
    sequenced: bool,
}

impl Effects {
    fn call(&mut self, callee: Option<&str>) {
        match callee {
            Some(callee) => {
                self.entry |= index_invalidation::returns_again(callee);
                self.callees.insert(callee.to_owned());
            }
            None => self.unnamed_call = true,
        }
    }

    fn merge(&mut self, other: Self) {
        self.named.extend(other.named);
        self.stored.extend(other.stored);
        self.elements.extend(other.elements);
        self.addressed.extend(other.addressed);
        self.callees.extend(other.callees);
        self.mem_write_targets.extend(other.mem_write_targets);
        self.unnamed_call |= other.unnamed_call;
        self.pointer_store |= other.pointer_store;
        self.asm |= other.asm;
        self.entry |= other.entry;
        self.conditional |= other.conditional;
        self.sequenced |= other.sequenced;
    }

    fn writes(&self, name: &str) -> bool {
        self.named.iter().any(|(written, _)| written == name)
    }

    fn calls(&self) -> bool {
        self.unnamed_call || !self.callees.is_empty()
    }

    fn changes_nothing(&self) -> bool {
        !self.calls()
            && self.mem_write_targets.is_empty()
            && self.named.is_empty()
            && self.stored.is_empty()
            && self.elements.is_empty()
            && !self.pointer_store
            && !self.asm
            && !self.entry
    }
}

impl FlowState {
    /// The known range of `key`: its type's when the object is `volatile` or
    /// atomic.
    pub(super) fn known(&self, key: &str) -> IndexRefinement {
        if is_memory_path(key) {
            let element = elem_base_refinement_for_path(key, self);
            let held = self
                .vars
                .get(key)
                .filter(|_| !self.facts.unstable(key))
                .cloned()
                .unwrap_or_else(IndexRefinement::top);
            return element.map_or(held.clone(), |element| within(held, &element));
        }
        if self.facts.unstable(key) {
            return self
                .base_types
                .get(key)
                .cloned()
                .unwrap_or_else(IndexRefinement::top);
        }
        self.vars
            .get(key)
            .cloned()
            .unwrap_or_else(IndexRefinement::top)
    }

    /// The range the declared element type of a pointer or array holds.
    pub(super) fn element_range(&self, name: &str) -> Option<IndexRefinement> {
        self.ptr_elem_types.get(name).cloned().or_else(|| {
            self.arrays
                .get(name)
                .and_then(|array| array.elem_refinement.clone())
        })
    }

    /// The type a key's value has in an expression, where it is known.
    pub(super) fn key_type(&self, key: &str) -> Option<IntType> {
        if is_memory_path(key) {
            // Every type this narrow promotes to `int` (C11 §6.3.1.1p2).
            let element = elem_base_refinement_for_path(key, self)?;
            return element
                .hi
                .is_some_and(|hi| hi <= i128::from(u16::MAX))
                .then_some(IntType::INT);
        }
        if key.contains('.') {
            return None;
        }
        self.facts.int_type(key)
    }

    fn forget_members(&mut self, name: &str) {
        let members = format!("{name}.");
        self.vars.retain(|key, _| !key.starts_with(&members));
    }

    /// Forget everything known of `name` and of its members.
    pub(super) fn forget_name(&mut self, name: &str) {
        self.reset_var(name);
        self.forget_members(name);
        self.forget_relations(name);
        self.non_null_ptrs.remove(name);
        self.invalidate_paths_using(name);
    }

    /// Forget what relates `name` to another name: a position in a string, a
    /// copy of a pointer and a string's length each speak of both.
    pub(super) fn forget_relations(&mut self, name: &str) {
        for relation in self.relations_mut() {
            relation.retain(|k, v| k != name && v != name);
        }
    }

    /// Forget every relation of a `volatile` or atomic name: each read of it
    /// may give another value.
    pub(super) fn drop_unstable_relations(&mut self) {
        let facts = Rc::clone(&self.facts);
        for relation in self.relations_mut() {
            relation.retain(|k, v| !facts.unstable(k) && !facts.unstable(v));
        }
    }

    fn relations_mut(&mut self) -> [&mut BTreeMap<String, String>; 3] {
        [
            &mut self.ptr_within,
            &mut self.ptr_alias,
            &mut self.str_len_of,
        ]
    }

    fn drop_reached(&mut self, event: Event) {
        // Elements are any object the event reaches.
        self.validated_prefixes.clear();
        let facts = Rc::clone(&self.facts);
        let names: BTreeSet<String> = self
            .vars
            .keys()
            .chain(self.non_null_ptrs.iter())
            .chain(
                [&self.ptr_within, &self.ptr_alias, &self.str_len_of]
                    .into_iter()
                    .flatten()
                    .flat_map(|(key, value)| [key, value]),
            )
            .filter(|key| !facts.survives(key, event))
            .cloned()
            .collect();
        for name in names {
            if name.contains('.') || is_memory_path(&name) {
                self.vars.remove(&name);
            } else {
                self.forget_name(&name);
            }
        }
    }

    fn drop_reached_dest_only(&mut self, dst: &str) {
        self.validated_prefixes.clear();
        let dst_is_local_array = self.is_local_auto_array(dst);
        let facts = Rc::clone(&self.facts);
        let names: BTreeSet<String> = self
            .vars
            .keys()
            .chain(self.non_null_ptrs.iter())
            .chain(
                [&self.ptr_within, &self.ptr_alias, &self.str_len_of]
                    .into_iter()
                    .flatten()
                    .flat_map(|(key, value)| [key, value]),
            )
            .filter(|key| !facts.survives_dest_only(key, dst_is_local_array, dst))
            .cloned()
            .collect();
        for name in names {
            if name.contains('.') || is_memory_path(&name) {
                self.vars.remove(&name);
            } else if dst_is_local_array && name == dst {
                // Writing the bytes of a local automatic array invalidates its
                // contents and string-length/within relations, but cannot change
                // the array's address (so `p -> dst` in `ptr_alias` still holds).
                self.reset_var(&name);
                self.forget_members(&name);
                self.ptr_within.retain(|k, v| k != &name && v != &name);
                self.str_len_of.retain(|k, v| k != &name && v != &name);
                self.invalidate_paths_using(&name);
            } else {
                self.forget_name(&name);
            }
        }
    }

    /// Drop what `effects` may change through anything but the names in it.
    fn apply_unnamed(&mut self, effects: &Effects, contracts: &ArrayBoundsContractTable) {
        if effects.asm || effects.entry {
            self.drop_reached(Event::Entry);
            self.nul_terminated.clear();
        }
        let mem_write_non_array = effects
            .mem_write_targets
            .iter()
            .any(|dst| !self.is_local_auto_array(dst));
        if effects.calls() {
            self.drop_reached(Event::Call);
        }
        for dst in &effects.mem_write_targets {
            self.drop_reached_dest_only(dst);
            self.invalidate_paths_using(dst);
        }
        // `x[i] = v` stores through `x` unless `x` is itself an array.
        let element_through_pointer = effects.elements.iter().any(|name| !self.is_array(name));
        let pointer_store = effects.pointer_store || element_through_pointer;
        // An array never handed out is no pointer's: only its own elements
        // change. Any other destination drops every element below.
        for name in &effects.elements {
            self.invalidate_paths_using(name);
        }
        if pointer_store {
            self.drop_reached(Event::PointerStore);
        }
        if effects
            .elements
            .iter()
            .chain(&effects.mem_write_targets)
            .any(|name| {
                self.facts.addressed.contains(&format!("*{name}"))
                    || !self.facts.survives(name, Event::PointerStore)
            })
        {
            self.drop_through_pointers();
        }
        for root in &effects.stored {
            let members = format!("{root}.");
            self.vars.retain(|key, _| !key.starts_with(&members));
            if !self.facts.survives(root, Event::PointerStore) {
                self.drop_through_pointers();
            }
        }
        if effects
            .named
            .iter()
            .any(|(name, _)| !self.facts.survives(name, Event::PointerStore))
        {
            self.drop_through_pointers();
        }
        let writes_bytes = pointer_store
            || mem_write_non_array
            || effects.unnamed_call
            || effects
                .callees
                .iter()
                .any(|callee| !reads_bytes(callee, contracts));
        if pointer_store
            || !effects.mem_write_targets.is_empty()
            || effects.unnamed_call
            || effects.callees.iter().any(|callee| {
                contracts.ret_strlen_param_of(callee).is_none()
                    && contracts.ret_ptr_within_param_of(callee).is_none()
            })
        {
            // The string a known length measured may be another now. The two
            // contracts speak of the string as it was passed.
            self.str_len_of.clear();
        }
        if writes_bytes {
            let facts = Rc::clone(&self.facts);
            self.nul_terminated.retain(|array| {
                facts.automatic.contains(array)
                    && !facts.static_names.contains(array)
                    && !facts.addressed.contains(&format!("*{array}"))
                    && !facts.addressed.contains(array)
            });
        }
    }

    /// `name` is an array here, whatever another scope calls so.
    fn is_array(&self, name: &str) -> bool {
        self.arrays.contains_key(name)
            || self.facts.arrays.contains(name) && !self.facts.not_arrays.contains(name)
    }

    /// `name` is a declared automatic local array (not a parameter, pointer,
    /// static, or global), so a destination-only write to it is confined to
    /// that automatic object.
    fn is_local_auto_array(&self, name: &str) -> bool {
        self.is_array(name)
            && self.facts.automatic.contains(name)
            && !self.facts.static_names.contains(name)
            && !self.facts.not_arrays.contains(name)
    }

    fn drop_through_pointers(&mut self) {
        self.invalidate_all_mem_paths();
        let facts = Rc::clone(&self.facts);
        self.vars.retain(|key, _| {
            key.split_once('.')
                .is_none_or(|(root, _)| !facts.pointer_roots.contains(root))
        });
    }

    /// Drop everything an expression may change, in no order.
    pub(super) fn apply_effects(&mut self, tokens: &[Token], contracts: &ArrayBoundsContractTable) {
        let effects = Rc::clone(&self.facts).unit.effects(tokens);
        self.apply_all(&effects, contracts);
    }

    fn apply_all(&mut self, effects: &Effects, contracts: &ArrayBoundsContractTable) {
        self.apply_unnamed(effects, contracts);
        for (name, _) in &effects.named {
            self.forget_name(name);
        }
    }

    /// The type of an arithmetic expression, `None` when an operand's is not
    /// known or the operands' conversions do not decide one.
    pub(super) fn expr_type(&self, tokens: &[Token]) -> Option<IntType> {
        // A shift has its left operand's type (C11 §6.5.7p3).
        if let Some((at, "<<" | ">>")) = outermost_mask_or_shift(tokens) {
            return self.expr_type(&tokens[..at]);
        }
        // Inside, a shift's right operand, a comparison's operands and the
        // test of `?:` do not take part in the type, which is then not that of
        // the widest unsigned name.
        let decides = !tokens
            .iter()
            .any(|t| matches!(t.text.as_str(), "<" | ">" | "=" | "!" | "?" | "&&" | "||"));
        let mut unsigned: Option<IntType> = None;
        let mut signed = IntType::INT;
        let mut at = 0usize;
        while at < tokens.len() {
            let text = tokens[at].text.as_str();
            let ty = if text == "sizeof" {
                at = matching(tokens, at + 1, "(", ")")?;
                IntType::SIZE
            } else if text.starts_with(|c: char| c.is_ascii_digit()) {
                let suffix = text.trim_start_matches("0x").trim_start_matches("0X");
                if suffix.ends_with(['u', 'U']) || suffix.to_ascii_lowercase().contains("ul") {
                    IntType::of_words(&["unsigned"])?
                } else if suffix.ends_with(['l', 'L']) {
                    IntType::of_words(&["long", "long"])?
                } else {
                    IntType::INT
                }
            } else if is_ident(text) {
                if matches!(text_at(tokens, at + 1), Some("(" | "." | "["))
                    || text_at(tokens, at + 1) == Some("-") && text_at(tokens, at + 2) == Some(">")
                {
                    return None;
                }
                // None: an enumeration constant or a macro of the unit's own.
                self.facts.int_type(text)?.promoted()
            } else if crate::composable_syntax::is_c_keyword(text) {
                return None;
            } else {
                at += 1;
                continue;
            };
            if ty.is_unsigned() {
                unsigned = Some(unsigned.map_or(ty, |known| known.wider(ty)));
            } else {
                signed = signed.wider(ty);
            }
            at += 1;
        }
        match unsigned {
            None => Some(signed),
            Some(ty) if decides && signed.changes_only_negatives(ty) => Some(ty),
            Some(_) => None,
        }
    }

    /// The integer type of the member `key` names, where the unit declares it.
    pub(super) fn member_int_type(&self, key: &str) -> Option<IntType> {
        let (root, field) = key.split_once('.')?;
        let owner = self.var_struct_types.get(root)?;
        self.struct_field_types
            .get(&(owner.clone(), field.to_owned()))?
            .1
    }

    /// The mathematical result `value` of `expr`, as `expr`'s type holds it.
    pub(super) fn computed(&self, value: IndexRefinement, expr: &[Token]) -> IndexRefinement {
        index_invalidation::computed(&value, self.expr_type(expr))
    }

    /// The range of `name` after `value`, the range of `expr`, is stored in it.
    pub(super) fn stored(
        &self,
        name: &str,
        value: &IndexRefinement,
        expr: &[Token],
    ) -> IndexRefinement {
        match self.facts.int_type(name) {
            Some(ty) => index_invalidation::converted(value, self.expr_type(expr), ty),
            // An unknown type holds at least these.
            None if value.lo.is_some_and(|lo| lo >= 0) && value.hi.is_some_and(|hi| hi <= 127) => {
                value.clone()
            }
            None => self
                .base_types
                .get(name)
                .cloned()
                .unwrap_or_else(IndexRefinement::top),
        }
    }

    /// Narrow `key` by `key OP other`, where `other` spells the right operand.
    pub(super) fn narrow_key(
        &mut self,
        key: &str,
        op: &str,
        other: &IndexRefinement,
        other_type: Option<IntType>,
    ) {
        if self.facts.unstable(key) {
            return;
        }
        let key_type = self.key_type(key);
        let mut current = if is_memory_path(key) {
            self.known(key)
        } else {
            self.vars
                .get(key)
                .cloned()
                .unwrap_or_else(|| key_type.map_or_else(IndexRefinement::top, IntType::range))
        };
        if let Some(field) = field_base_refinement_for_path(key, self)
            && field.lo == Some(0)
            && current.lo.is_none()
        {
            current = current.narrow_ge(0);
        }
        let known_nonnegative = current.lo.is_some_and(|lo| lo >= 0);
        let signed_comparison = known_nonnegative
            || other_type.is_some_and(|other| {
                !other.is_unsigned()
                    || key_type.is_some_and(|key| !key.is_unsigned() && other.embeds(key))
            });
        if !signed_comparison {
            // C11 §6.3.1.8: the comparison may read a negative key as a large
            // unsigned value, so a lower bound says nothing of it.
            if !matches!(op, "<" | "<=" | "==")
                || other.hi.is_none_or(|hi| hi > i128::from(i32::MAX))
            {
                return;
            }
            if other_type.is_some_and(IntType::is_unsigned) {
                current = current.narrow_ge(0);
            }
        }
        // A negative bound of a possibly unsigned comparison is a large one.
        let may_be_unsigned = key_type.is_none_or(IntType::is_unsigned)
            || other_type.is_none_or(IntType::is_unsigned);
        if may_be_unsigned
            && (other.lo.is_some_and(|lo| lo < 0) || other.hi.is_some_and(|hi| hi < 0))
        {
            return;
        }
        let narrowed = match (op, other.lo, other.hi) {
            ("<", _, Some(hi)) => current.narrow_lt(hi),
            ("<=", _, Some(hi)) => current.narrow_le(hi),
            (">", Some(lo), _) => current.narrow_gt(lo),
            (">=", Some(lo), _) => current.narrow_ge(lo),
            ("==", Some(lo), Some(hi)) if lo == hi => IndexRefinement::exact(lo),
            ("!=", Some(lo), Some(hi)) if lo == hi => {
                let mut trimmed = current;
                if trimmed.lo == Some(lo) {
                    trimmed = trimmed.narrow_gt(lo);
                }
                if trimmed.hi == Some(hi) {
                    trimmed = trimmed.narrow_lt(hi);
                }
                trimmed
            }
            _ => current,
        };
        self.vars.insert(key.to_owned(), narrowed);
    }

    /// `x + K OP other` and `x - K OP other` on `x`, when the sum cannot wrap
    /// across the comparison.
    pub(super) fn narrow_shifted_key(
        &mut self,
        key: &str,
        op: &str,
        shift: i128,
        other: &IndexRefinement,
        other_type: Option<IntType>,
    ) {
        let signed = |ty: Option<IntType>| ty.is_some_and(|ty| !ty.is_unsigned());
        let key_type = self.key_type(key).map(IntType::promoted);
        let all_signed = signed(key_type) && signed(other_type);
        let other_nonnegative = other.lo.is_some_and(|lo| lo >= 0);
        let known_nonnegative = self.known(key).lo.is_some_and(|lo| lo >= 0);
        // `x - K` below a bound: a wrapped difference is above it. `x + K`
        // above a bound: a wrapped sum comes of an `x` above it too.
        let one_sided = other_nonnegative
            && (shift >= 0 && matches!(op, "<" | "<=")
                || shift <= 0 && matches!(op, ">" | ">=") && known_nonnegative);
        if all_signed || one_sided {
            let bound = IndexRefinement {
                lo: other.lo.and_then(|lo| lo.checked_add(shift)),
                hi: other.hi.and_then(|hi| hi.checked_add(shift)),
                symbolic_lt: Vec::new(),
            };
            self.narrow_key(key, op, &bound, Some(IntType::INT));
        }
    }

    /// Steps `x++`, `x--` of a statement, once every other effect is applied.
    pub(super) fn step(&mut self, name: &str, by: i128, maybe: bool) {
        let before = self.known(name);
        let after = index_invalidation::computed(&before.add_const(by), self.facts.int_type(name));
        self.forget_relations(name);
        self.forget_members(name);
        self.invalidate_paths_using(name);
        let after = if after == IndexRefinement::top() {
            self.base_types.get(name).cloned().unwrap_or(after)
        } else {
            after
        };
        self.vars.insert(
            name.to_owned(),
            if maybe { before.join(&after) } else { after },
        );
    }

    fn same_facts(&self, other: &Self) -> bool {
        self.vars == other.vars
            && self.nul_terminated == other.nul_terminated
            && self.ptr_within == other.ptr_within
            && self.non_null_ptrs == other.non_null_ptrs
            && self.ptr_alias == other.ptr_alias
            && self.str_len_of == other.str_len_of
            && self.validated_prefixes == other.validated_prefixes
    }
}

/// A cached element: `*p` or `a[i]`.
pub(super) fn is_memory_path(key: &str) -> bool {
    key.starts_with('*') || key.contains('[')
}

/// The pointer or array and the index an element's key names.
fn path_names(key: &str) -> impl Iterator<Item = &str> {
    key.split(['*', '[', ']']).filter(|part| is_ident(part))
}

/// `held` cut to what the element's type holds.
fn within(held: IndexRefinement, element: &IndexRefinement) -> IndexRefinement {
    let held = element.lo.map_or(held.clone(), |lo| held.narrow_ge(lo));
    element.hi.map_or(held.clone(), |hi| held.narrow_le(hi))
}

/// `stmt` declares `name`.
pub(super) fn declares(stmt: &[Token], name: &str) -> bool {
    declaration_at(stmt).is_some_and(|d| d.names.iter().any(|(declared, _)| declared == name))
}

/// `contracts` without the functions the unit defines. A name counts as defined
/// when a body follows its parameters at file scope, whatever attributes or old
/// style declarations stand between; a doubtful one counts too.
pub(super) fn library_contracts(
    contracts: &ArrayBoundsContractTable,
    tokens: &[Token],
) -> ArrayBoundsContractTable {
    let mut library = contracts.clone();
    let mut headed: Vec<&str> = Vec::new();
    let mut at = 0usize;
    while at < tokens.len() {
        let close = match tokens[at].text.as_str() {
            "(" => matching(tokens, at, "(", ")"),
            "{" => {
                for name in headed.drain(..) {
                    library.functions.remove(name);
                    library.platform_functions.remove(name);
                }
                matching(tokens, at, "{", "}")
            }
            _ => None,
        };
        let next = close.map_or(at + 1, |close| close + 1);
        if tokens[at].text == "(" && !ends_declaration(tokens, next) {
            headed.extend(text_before(tokens, at));
        }
        at = next;
    }
    library
}

/// The declarator that ends before `at` is a prototype's: `;`, `,` or `=`
/// follows, after attributes or one word such as a macro.
fn ends_declaration(tokens: &[Token], mut at: usize) -> bool {
    while text_at(tokens, at).is_some_and(|text| text.starts_with("__"))
        && text_at(tokens, at + 1) == Some("(")
        && let Some(close) = matching(tokens, at + 1, "(", ")")
    {
        at = close + 1;
    }
    if text_at(tokens, at).is_some_and(is_ident) {
        at += 1;
    }
    matches!(text_at(tokens, at), Some(";" | "," | "="))
}

/// A standard function the walk already models by name, or one whose contract
/// reads its string: it writes at most the destination the walk tracks.
fn reads_bytes(callee: &str, contracts: &ArrayBoundsContractTable) -> bool {
    contracts.ret_strlen_param_of(callee).is_some()
        || contracts.ret_ptr_within_param_of(callee).is_some()
        || matches!(
            callee,
            "memset"
                | "fgets"
                | "snprintf"
                | "realpath"
                | "strncpy"
                | "memcpy"
                | "memmove"
                | "strcpy"
                | "sprintf"
                | "strcat"
                | "strncat"
                | "read"
                | "fread"
        )
}

fn text_at(tokens: &[Token], at: usize) -> Option<&str> {
    tokens.get(at).map(|t| t.text.as_str())
}

fn text_before(tokens: &[Token], at: usize) -> Option<&str> {
    at.checked_sub(1).and_then(|at| text_at(tokens, at))
}

/// A token an operand may end with.
fn ends_operand(text: &str) -> bool {
    is_ident(text) || matches!(text, ")" | "]") || text.starts_with(|c: char| c.is_ascii_digit())
}

/// `=` as an assignment or initialization, not part of a comparison.
fn is_assignment(tokens: &[Token], at: usize) -> bool {
    if text_at(tokens, at + 1) == Some("=") {
        return false;
    }
    match text_before(tokens, at) {
        Some("=" | "!") => false,
        Some(angle @ ("<" | ">")) => at >= 2 && tokens[at - 2].text == angle,
        _ => true,
    }
}

/// The first token of `++` or `--`.
fn is_step(tokens: &[Token], at: usize) -> bool {
    tokens
        .get(at + 1)
        .is_some_and(|next| next.text == tokens[at].text && !next.separated_sign)
}

/// A single `&` that takes an address. After `)` it may also be a mask; both
/// are read as an address.
fn is_address_of(tokens: &[Token], at: usize) -> bool {
    let mut start = at;
    while start > 0 && tokens[start - 1].text == "&" {
        start -= 1;
    }
    let mut end = at;
    while text_at(tokens, end + 1) == Some("&") {
        end += 1;
    }
    // `a && &x`: only the last `&` of an odd run is its own operator.
    at == end
        && (end - start).is_multiple_of(2)
        && (start != end
            || text_before(tokens, at).is_none_or(|before| before == ")" || !ends_operand(before)))
}

fn addressed_name(tokens: &[Token], at: usize) -> Option<String> {
    let mut at = at;
    while text_at(tokens, at) == Some("(") {
        at += 1;
    }
    let name = tokens.get(at).filter(|t| is_ident(&t.text))?;
    let mut after = at + 1;
    while text_at(tokens, after) == Some(")") {
        after += 1;
    }
    if text_at(tokens, after) == Some("[") {
        return Some(format!("*{}", name.text));
    }
    if text_at(tokens, after) == Some("-") && text_at(tokens, after + 1) == Some(">") {
        return None;
    }
    Some(name.text.clone())
}

/// `)` that ends a cast: only type words stand inside.
pub(super) fn closes_cast(tokens: &[Token], close: usize) -> bool {
    let mut depth = 0usize;
    for open in (0..close).rev() {
        match tokens[open].text.as_str() {
            ")" => depth += 1,
            "(" if depth > 0 => depth -= 1,
            "(" => {
                let words: Vec<&str> = tokens[open + 1..close]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect();
                return !words.is_empty()
                    && (IntType::of_words(&value_words(&words)).is_some()
                        || words.last() == Some(&"*")
                        || matches!(words[0], "struct" | "union" | "enum" | "void"));
            }
            _ => {}
        }
    }
    false
}

fn value_words<'a>(words: &[&'a str]) -> Vec<&'a str> {
    words
        .iter()
        .copied()
        .filter(|word| {
            !matches!(
                *word,
                "const" | "register" | "static" | "extern" | "restrict"
            )
        })
        .collect()
}

/// `,` in a parenthesized group that is no argument list.
fn in_operator_group(tokens: &[Token], at: usize) -> bool {
    let mut depth = 0usize;
    for open in (0..at).rev() {
        match tokens[open].text.as_str() {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" if depth > 0 => depth -= 1,
            "(" => {
                return open == 0
                    || !(is_ident(&tokens[open - 1].text)
                        || matches!(tokens[open - 1].text.as_str(), ")" | "]"))
                    || tokens[open - 1].text == "return";
            }
            "[" => return true,
            "{" => return false,
            _ => {}
        }
    }
    false
}

/// The bare name at `at` is an argument of a call that stands as a statement of
/// its own, to a function that keeps no pointer to its string or buffer, or of
/// a string-length call.
fn handed_to_reader(tokens: &[Token], at: usize, contracts: &ArrayBoundsContractTable) -> bool {
    let mut depth = 0usize;
    for open in (1..at).rev() {
        match tokens[open].text.as_str() {
            ")" | "]" => depth += 1,
            "(" | "[" if depth > 0 => depth -= 1,
            "(" => {
                let callee = tokens[open - 1].text.as_str();
                return contracts.ret_strlen_param_of(callee).is_some()
                    || contracts.ret_ptr_within_param_of(callee).is_none()
                        && reads_bytes(callee, contracts)
                        && matches!(text_before(tokens, open - 1), Some(";" | "{" | "}"));
            }
            "[" | ";" | "{" | "}" => return false,
            _ => {}
        }
    }
    false
}

/// A name standing alone as an argument or as the right side of a store.
fn is_bare_operand(tokens: &[Token], at: usize) -> bool {
    let mut start = at;
    // Back over `x.`, `x->`.
    loop {
        if start >= 2 && tokens[start - 1].text == "." {
            start -= 2;
        } else if start >= 3 && tokens[start - 1].text == ">" && tokens[start - 2].text == "-" {
            start -= 3;
        } else {
            break;
        }
    }
    let mut before = start;
    while before > 0 && tokens[before - 1].text == ")" && closes_cast(tokens, before - 1) {
        let mut depth = 0usize;
        while before > 0 {
            before -= 1;
            match tokens[before].text.as_str() {
                ")" => depth += 1,
                "(" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    match text_before(tokens, before) {
        Some("(") => {
            before >= 2
                && !matches!(
                    tokens[before - 2].text.as_str(),
                    "sizeof" | "if" | "while" | "switch"
                )
        }
        Some("=") => before >= 2 && is_assignment(tokens, before - 1),
        Some("," | "return" | "?" | ":" | "+" | "-" | "{") => true,
        _ => false,
    }
}

/// The first name of the path `a.b->c` whose token at `at` is inside it.
fn path_root(tokens: &[Token], at: usize) -> Option<String> {
    let mut at = at;
    loop {
        let end = at.checked_sub(1)?;
        match tokens[end].text.as_str() {
            "]" | ")" => {
                let mut depth = 0usize;
                let mut open = end;
                loop {
                    match tokens[open].text.as_str() {
                        "]" | ")" => depth += 1,
                        "[" | "(" => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                    open = open.checked_sub(1)?;
                }
                if tokens[end].text == ")" {
                    return tokens[open..end]
                        .iter()
                        .find(|t| is_ident(&t.text))
                        .map(|t| t.text.clone());
                }
                at = open;
            }
            text if is_ident(text) => match text_before(tokens, end) {
                Some(".") => at = end - 1,
                Some(">") if end >= 2 && tokens[end - 2].text == "-" => at = end - 2,
                _ => return Some(text.to_owned()),
            },
            _ => return None,
        }
    }
}

enum Destination {
    Name(String),
    /// A member of a named object.
    Part(String),
    /// An element of a named array or pointer.
    Element(String),
    /// An element of a member: of the named object, or through a pointer.
    PartOrPointer(String),
    Pointer,
}

/// The destination that ends just before `end`.
fn destination(tokens: &[Token], end: usize) -> Destination {
    let mut at = end;
    let mut part = false;
    let mut element = false;
    while let Some(last) = at.checked_sub(1) {
        match tokens[last].text.as_str() {
            "]" => {
                let mut depth = 0usize;
                let mut open = last;
                loop {
                    match tokens[open].text.as_str() {
                        "]" => depth += 1,
                        "[" => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                    let Some(previous) = open.checked_sub(1) else {
                        return Destination::Pointer;
                    };
                    open = previous;
                }
                element = true;
                at = open;
            }
            ")" => {
                // `(x) = v`: only a parenthesized name is a name.
                if last >= 2 && tokens[last - 2].text == "(" && is_ident(&tokens[last - 1].text) {
                    let called = last >= 3 && ends_operand(&tokens[last - 3].text);
                    return if called
                        || part
                        || element
                        || text_before(tokens, last - 2) == Some("*")
                    {
                        Destination::Pointer
                    } else {
                        Destination::Name(tokens[last - 1].text.clone())
                    };
                }
                return Destination::Pointer;
            }
            text if is_ident(text) => match text_before(tokens, last) {
                // `x.p[i]`: an array of `x`, or through a pointer member.
                Some(".") if element => {
                    return path_root(tokens, last - 1)
                        .map_or(Destination::Pointer, Destination::PartOrPointer);
                }
                Some(".") => {
                    part = true;
                    at = last - 1;
                }
                Some(">") if last >= 2 && tokens[last - 2].text == "-" => {
                    return Destination::Pointer;
                }
                Some("*") => return Destination::Pointer,
                _ => {
                    return if element {
                        Destination::Element(text.to_owned())
                    } else if part {
                        Destination::Part(text.to_owned())
                    } else {
                        Destination::Name(text.to_owned())
                    };
                }
            },
            _ => return Destination::Pointer,
        }
    }
    Destination::Pointer
}

fn record_assignment(tokens: &[Token], at: usize, out: &mut Effects) {
    // `T *p = ...` initializes `p`; it stores through nothing.
    let mut start = at;
    while start > 0 && !matches!(tokens[start - 1].text.as_str(), ";" | "{" | "}" | "(") {
        start -= 1;
    }
    if let Some(declaration) = declaration_at(&tokens[start..])
        && let Some((name, _)) = declaration
            .names
            .iter()
            .zip(&declaration.ends)
            .find(|(_, end)| start + **end == at)
            .map(|(name, _)| name)
    {
        out.named.push((name.clone(), Write::Other));
        return;
    }
    let mut end = at;
    let mut raise = false;
    if let Some(op) = text_before(tokens, at) {
        if matches!(op, "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^") {
            end = at - 1;
            raise = op == "+"
                && tokens
                    .get(at + 1)
                    .is_some_and(|t| parse_c_int_literal(&t.text).is_some())
                && matches!(text_at(tokens, at + 2), None | Some(";" | ")" | ","));
        } else if matches!(op, "<" | ">") {
            end = at - 2;
        }
    }
    out.store(
        destination(tokens, end),
        if raise { Write::Raise } else { Write::Other },
    );
}

fn record_step(tokens: &[Token], at: usize, out: &mut Effects) {
    let how = if tokens[at].text == "+" {
        Write::Increment
    } else {
        Write::Other
    };
    if at > 0 && ends_operand(&tokens[at - 1].text) && tokens[at - 1].text != "return" {
        out.store(destination(tokens, at), how);
        return;
    }
    // Prefix: the operand follows.
    let mut end = at + 2;
    if text_at(tokens, end).is_none_or(|text| !is_ident(text)) {
        out.store(Destination::Pointer, how);
        return;
    }
    end += 1;
    loop {
        match text_at(tokens, end) {
            Some("[") => match matching(tokens, end, "[", "]") {
                Some(close) => end = close + 1,
                None => break,
            },
            Some(".") => end += 2,
            Some("-") if text_at(tokens, end + 1) == Some(">") => end += 3,
            _ => break,
        }
    }
    out.store(destination(&tokens[at + 2..], end - at - 2), how);
}

impl Effects {
    fn store(&mut self, destination: Destination, how: Write) {
        match destination {
            Destination::Name(name) => self.named.push((name, how)),
            Destination::Part(root) => {
                self.stored.insert(root);
            }
            Destination::Element(name) => {
                self.elements.insert(name);
            }
            Destination::PartOrPointer(root) => {
                self.stored.insert(root);
                self.pointer_store = true;
            }
            Destination::Pointer => self.pointer_store = true,
        }
    }
}

/// One declaration: its names, each with the token index just past it.
struct Declaration {
    names: Vec<(String, Option<IntType>)>,
    ends: Vec<usize>,
    arrays: Vec<String>,
    is_static: bool,
}

/// Read a declaration at the start of `tokens`.
fn declaration_at(tokens: &[Token]) -> Option<Declaration> {
    let mut at = 0usize;
    let mut words: Vec<&str> = Vec::new();
    let mut is_static = false;
    let mut has_type = false;
    loop {
        let text = text_at(tokens, at)?;
        match text {
            "static" | "extern" | "_Thread_local" | "__thread" => is_static = true,
            "const" | "volatile" | "register" | "restrict" | "inline" | "__extension__" => {}
            "struct" | "union" | "enum" => {
                has_type = true;
                words.push(text);
                at += 1;
                if text_at(tokens, at).is_some_and(is_ident) {
                    at += 1;
                }
                if text_at(tokens, at) == Some("{") {
                    at = matching(tokens, at, "{", "}")? + 1;
                }
                continue;
            }
            "_Atomic" | "typeof" | "__typeof__" | "__attribute__"
                if text_at(tokens, at + 1) == Some("(") =>
            {
                has_type |= text != "__attribute__";
                if text != "__attribute__" {
                    words.push(text);
                }
                at = matching(tokens, at + 1, "(", ")")? + 1;
                continue;
            }
            "char" | "short" | "int" | "long" | "float" | "double" | "signed" | "unsigned"
            | "void" | "_Bool" | "bool" => {
                has_type = true;
                words.push(text);
            }
            _ if is_ident(text) && !has_type => {
                has_type = true;
                words.push(text);
            }
            _ => break,
        }
        at += 1;
    }
    if !has_type {
        return None;
    }
    let base = IntType::of_words(&words);
    let mut declaration = Declaration {
        names: Vec::new(),
        ends: Vec::new(),
        arrays: Vec::new(),
        is_static,
    };
    loop {
        let mut ty = base;
        while matches!(
            text_at(tokens, at),
            Some("*" | "const" | "volatile" | "restrict" | "(")
        ) {
            if matches!(tokens[at].text.as_str(), "*" | "(") {
                ty = None;
            }
            if tokens[at].text == "(" && text_at(tokens, at + 1) != Some("*") {
                return None;
            }
            at += 1;
        }
        let name = tokens.get(at).filter(|t| is_ident(&t.text))?;
        at += 1;
        match text_at(tokens, at) {
            None | Some("=" | ";" | "," | "__attribute__") => {}
            Some("[") => {
                ty = None;
                declaration.arrays.push(name.text.clone());
            }
            Some(")") if ty.is_none() => {}
            _ => return None,
        }
        declaration.names.push((name.text.clone(), ty));
        declaration.ends.push(at);
        // To the next declarator.
        loop {
            match text_at(tokens, at) {
                None | Some(";" | "}") => return Some(declaration),
                Some(",") => break,
                Some("(") => at = matching(tokens, at, "(", ")")?,
                Some("[") => at = matching(tokens, at, "[", "]")?,
                Some("{") => at = matching(tokens, at, "{", "}")?,
                // The end of an enclosing `for (` or of `(*name`.
                Some(_) => {}
            }
            at += 1;
        }
        at += 1;
    }
}

/// What a statement leaves to do once the walk has read it.
pub(super) struct Pending {
    effects: Effects,
    /// The one name whose store the walk reads.
    target: Option<String>,
    /// The one store ends the statement ([`stores_last`]).
    stores_last: bool,
}

/// `stmt` is `f(...)`, `x = f(...)` or `return f(...)` and does nothing else: its arguments are
/// read before the call (C11 §6.5.2.2p10).
pub(super) fn is_one_call(stmt: &[Token], state: &FlowState) -> bool {
    let end = stmt.len() - usize::from(stmt.last().is_some_and(|t| t.text == ";"));
    let start = match top_level_assignment(stmt) {
        Some(eq) if eq >= 1 && is_ident(&stmt[eq - 1].text) => {
            if text_before(stmt, eq - 1).is_some_and(|t| matches!(t, "." | ">")) {
                return false;
            }
            eq + 1
        }
        Some(_) => return false,
        None => usize::from(text_at(stmt, 0) == Some("return")),
    };
    let call = &stmt[start.min(end)..end];
    let unit = &state.facts.unit;
    call.len() >= 3
        && is_ident(&call[0].text)
        && call[1].text == "("
        && matching(call, 1, "(", ")") == Some(call.len() - 1)
        && !unit.macros.contains_key(&call[0].text)
        && !index_invalidation::returns_again(&call[0].text)
        && unit.effects(&call[2..call.len() - 1]).changes_nothing()
}

/// Read a statement that is one call: from the state before it, keeping of
/// that state what the call cannot change, and what the call's own contract
/// states of its results.
pub(super) fn read_one_call(
    stmt: &[Token],
    state: &mut FlowState,
    contracts: &ArrayBoundsContractTable,
    read: impl FnOnce(&mut FlowState),
) {
    let mut before = state.clone();
    before_statement(stmt, state, contracts);
    let kept = state.clone();
    // A declaration hides its name before its initializer is read.
    before.arrays.clone_from(&kept.arrays);
    if let Some(declaration) = declaration_at(stmt) {
        for (name, _) in &declaration.names {
            before.forget_name(name);
            before.nul_terminated.remove(name);
        }
    }
    let entry = before.clone();
    read(&mut before);
    let mut after = before;
    after.vars.retain(|key, range| {
        entry.vars.get(key) != Some(range) || kept.vars.get(key) == Some(range)
    });
    for (key, range) in &kept.vars {
        after
            .vars
            .entry(key.clone())
            .or_insert_with(|| range.clone());
    }
    after
        .nul_terminated
        .retain(|name| !entry.nul_terminated.contains(name) || kept.nul_terminated.contains(name));
    after
        .ptr_within
        .retain(|k, v| entry.ptr_within.get(k) != Some(v) || kept.ptr_within.get(k) == Some(v));
    after
        .non_null_ptrs
        .retain(|name| !entry.non_null_ptrs.contains(name) || kept.non_null_ptrs.contains(name));
    after
        .ptr_alias
        .retain(|k, v| entry.ptr_alias.get(k) != Some(v) || kept.ptr_alias.get(k) == Some(v));
    after
        .str_len_of
        .retain(|k, v| entry.str_len_of.get(k) != Some(v) || kept.str_len_of.get(k) == Some(v));
    after.validated_prefixes.retain(|k, v| {
        entry.validated_prefixes.get(k) != Some(v) || kept.validated_prefixes.get(k) == Some(v)
    });
    *state = after;
}

/// The operands of `x++, y = x` as statements of their own. A statement that
/// steps nothing is left whole: the walk already reads it in order.
pub(super) fn comma_parts(stmt: &[Token]) -> Option<Vec<&[Token]>> {
    if step_sites(stmt).is_empty()
        || text_at(stmt, 0) == Some("return")
        || declaration_at(stmt).is_some()
    {
        return None;
    }
    let commas: Vec<usize> = (0..stmt.len())
        .filter(|&at| stmt[at].text == "," && depth_at(stmt, at) == 0)
        .collect();
    if commas.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    let mut start = 0usize;
    for comma in commas {
        parts.push(&stmt[start..comma]);
        start = comma + 1;
    }
    parts.push(&stmt[start..]);
    Some(parts)
}

/// `stmt` has a point, outside a call's arguments, after which a step it makes
/// is complete: a comma, or the end of the first operand of `?:`, `&&`, `||`.
fn steps_midway(stmt: &[Token], effects: &Effects) -> bool {
    effects.sequenced
        || effects.conditional
        || (0..stmt.len()).any(|at| stmt[at].text == "," && depth_at(stmt, at) == 0)
}

/// Before the walk reads `stmt`: drop what it may change in an order the walk
/// does not see.
pub(super) fn before_statement(
    stmt: &[Token],
    state: &mut FlowState,
    contracts: &ArrayBoundsContractTable,
) -> Pending {
    let effects = Rc::clone(&state.facts).unit.effects(stmt);
    let stores_last = stores_last(stmt, state);
    let read = stores_last.then(|| state.vars.clone());
    state.apply_unnamed(&effects, contracts);
    if let Some(read) = read {
        state.vars = read;
    }
    let declaration = declaration_at(stmt);
    let mut target = None;
    if let Some(declaration) = &declaration {
        for (name, _) in &declaration.names {
            // The name's old type is another object's.
            state.arrays.remove(name);
            state.var_struct_types.remove(name);
            state.ptr_elem_types.remove(name);
            state.base_types.remove(name);
            state.forget_name(name);
            state.nul_terminated.remove(name);
        }
        if let [(name, _)] = declaration.names.as_slice() {
            target = Some(name.clone());
        }
    } else if let Some(eq) = top_level_assignment(stmt) {
        let compound = eq >= 1
            && matches!(
                stmt[eq - 1].text.as_str(),
                "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"
            );
        if eq == 1 + usize::from(compound)
            && is_ident(&stmt[0].text)
            && !stmt
                .iter()
                .enumerate()
                .any(|(at, t)| t.text == "," && depth_at(stmt, at) == 0)
        {
            target = Some(stmt[0].text.clone());
        }
    }
    let reordered = steps_midway(stmt, &effects);
    for (name, how) in &effects.named {
        let read_by_walk = declaration
            .as_ref()
            .is_some_and(|d| d.names.iter().any(|(declared, _)| declared == name))
            || target.as_ref() == Some(name)
                && effects.named.iter().filter(|(n, _)| n == name).count() == 1
            || is_step_of(stmt, name, *how) && !reordered;
        if !read_by_walk {
            state.forget_name(name);
        }
    }
    Pending {
        effects,
        target,
        stores_last,
    }
}

/// `stmt` is `a[i] = v`, `*p = v` or a compound form, and changes memory
/// nowhere else: the store comes after both operands are read (C11
/// §6.5.16p3), so a subscript of either sees the values from before it.
fn stores_last(stmt: &[Token], state: &FlowState) -> bool {
    let Some(eq) = top_level_assignment(stmt) else {
        return false;
    };
    let destination = &stmt[..eq];
    let destination = destination
        .iter()
        .rposition(|t| t.text == "]" || is_ident(&t.text))
        .map_or(destination, |last| &destination[..=last]);
    let stores = match destination {
        [star, pointer] => star.text == "*" && is_ident(&pointer.text),
        [.., last] => last.text == "]",
        [] => false,
    };
    stores
        && [&stmt[..destination.len()], &stmt[eq + 1..]]
            .iter()
            .all(|operand| {
                let mut effects = state.facts.unit.effects(operand);
                effects.named.clear();
                effects.changes_nothing()
            })
}

/// `name` is only stepped in `stmt`.
fn is_step_of(stmt: &[Token], name: &str, how: Write) -> bool {
    how != Write::Raise
        && stmt.iter().enumerate().all(|(at, t)| {
            t.text != name
                || !matches!(text_at(stmt, at + 1), Some("="))
                || text_at(stmt, at + 2) == Some("=")
        })
        && step_sites(stmt).iter().any(|(stepped, _)| stepped == name)
}

/// Every `x++`, `++x`, `x--`, `--x` whose operand is a plain name.
fn step_sites(stmt: &[Token]) -> Vec<(String, i128)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 1 < stmt.len() {
        if !matches!(stmt[at].text.as_str(), "+" | "-") || !is_step(stmt, at) {
            at += 1;
            continue;
        }
        let mut effects = Effects::default();
        record_step(stmt, at, &mut effects);
        if let [(name, _)] = effects.named.as_slice() {
            out.push((name.clone(), if stmt[at].text == "+" { 1 } else { -1 }));
        }
        at += 2;
    }
    out
}

/// After the walk read `stmt`: apply the writes it does not.
pub(super) fn after_statement(
    stmt: &[Token],
    pending: &Pending,
    state: &mut FlowState,
    contracts: &ArrayBoundsContractTable,
) {
    let effects = &pending.effects;
    if pending.stores_last {
        let mut after = state.clone();
        after.apply_unnamed(effects, contracts);
        state.vars = after.vars;
    }
    let steps = step_sites(stmt);
    let midway = steps_midway(stmt, effects);
    for (name, how) in &effects.named {
        if pending.target.as_ref() == Some(name) {
            // The walk read the new value; the members are another object's.
            state.forget_members(name);
            state.invalidate_paths_using(name);
            continue;
        }
        let declared = declaration_at(stmt)
            .is_some_and(|d| d.names.iter().any(|(declared, _)| declared == name));
        if declared && effects.named.iter().filter(|(n, _)| n == name).count() == 1 {
            continue;
        }
        if midway || !is_step_of(stmt, name, *how) {
            state.forget_name(name);
        }
    }
    if !midway {
        for (name, by) in steps {
            if pending.target.as_ref() == Some(&name) || !is_step_of(stmt, &name, Write::Increment)
            {
                state.forget_name(&name);
            } else {
                state.step(&name, by, effects.conditional);
            }
        }
    }
    // A static object's initializer is its value on the first call only.
    if let Some(declaration) = declaration_at(stmt).filter(|d| d.is_static) {
        for (name, _) in &declaration.names {
            state.forget_name(name);
        }
    }
    // Several declarators run in order: a later one's call follows an
    // earlier one's store.
    if declaration_at(stmt).is_some_and(|d| d.names.len() > 1) {
        state.apply_unnamed(effects, contracts);
    }
    if effects.asm || effects.entry {
        state.apply_unnamed(effects, contracts);
    }
}

fn depth_at(tokens: &[Token], at: usize) -> usize {
    let mut depth = 0usize;
    for token in &tokens[..at] {
        match token.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

fn top_level_assignment(tokens: &[Token]) -> Option<usize> {
    (0..tokens.len()).find(|&at| {
        tokens[at].text == "=" && is_assignment(tokens, at) && depth_at(tokens, at) == 0
    })
}

/// How a condition's operand can be read for a bound.
pub(super) enum Operand {
    /// It decides nothing by itself.
    Opaque,
    Test,
}

/// Apply one condition operand's effects before it is read as a test. An
/// operator that binds looser than a comparison is no test.
pub(super) fn before_operand(
    operand: &[Token],
    state: &mut FlowState,
    contracts: &ArrayBoundsContractTable,
) -> Operand {
    let effects = Rc::clone(&state.facts).unit.effects(operand);
    state.apply_all(&effects, contracts);
    let mut depth = 0usize;
    for (at, token) in operand.iter().enumerate() {
        match token.text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "&" if depth == 0 && at > 0 && ends_operand(&operand[at - 1].text) => {
                return Operand::Opaque;
            }
            "|" | "^" | "?" | "," if depth == 0 => return Operand::Opaque,
            "=" if depth == 0 && is_assignment(operand, at) => return Operand::Opaque,
            _ => {}
        }
    }
    Operand::Test
}

/// Before the right operand of `&&` or `||` is searched for accesses: its own
/// calls and stores may precede them. A step is read where it stands.
pub(super) fn before_right_operand(
    operand: &[Token],
    state: &mut FlowState,
    contracts: &ArrayBoundsContractTable,
) {
    let effects = Rc::clone(&state.facts).unit.effects(operand);
    state.apply_unnamed(&effects, contracts);
    for (name, how) in &effects.named {
        if effects.sequenced || !is_step_of(operand, name, *how) {
            state.forget_name(name);
        }
    }
}

/// A comparison that calls or writes compared a value its object may no
/// longer hold.
pub(super) fn after_operand(
    operand: &[Token],
    state: &mut FlowState,
    contracts: &ArrayBoundsContractTable,
) {
    let effects = Rc::clone(&state.facts).unit.effects(operand);
    if !effects.changes_nothing() {
        state.apply_all(&effects, contracts);
    }
}

/// Top-level positions of `tokens`, last first: C's binary operators of one
/// precedence group from the left, so the last one is the outermost.
pub(super) fn outermost_first(tokens: &[Token]) -> Vec<usize> {
    let mut depth = 0usize;
    let mut out = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        match token.text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ if depth == 0
                && at > 0
                && at + 1 < tokens.len()
                && ends_operand(&tokens[at - 1].text) =>
            {
                out.push(at);
            }
            _ => {}
        }
    }
    out.reverse();
    out
}

/// The loosest top-level operator of `tokens` when that is a mask or, with no
/// mask, a shift: its position and spelling. A looser one than both is
/// [`is_loose_operation`]'s.
pub(super) fn outermost_mask_or_shift(tokens: &[Token]) -> Option<(usize, &'static str)> {
    if is_looser_than_a_mask(tokens) {
        return None;
    }
    let operators = outermost_first(tokens);
    let single = operators.iter().copied().find(|&at| tokens[at].text == "&");
    if let Some(at) = single {
        return Some((at, "&"));
    }
    operators
        .iter()
        .find_map(|&at| shift_at(tokens, at).map(|spelling| (at, spelling)))
}

/// `<<` or `>>` that starts at `at`.
fn shift_at(tokens: &[Token], at: usize) -> Option<&'static str> {
    let shift = match (tokens[at].text.as_str(), text_at(tokens, at + 1)) {
        ("<", Some("<")) => "<<",
        (">", Some(">")) => ">>",
        _ => return None,
    };
    (at + 2 < tokens.len() && text_at(tokens, at + 2) != Some("=")).then_some(shift)
}

/// `tokens` holds, at its top level, `|`, `^`, `&&`, `?:`, a comparison or an
/// assignment.
pub(super) fn is_looser_than_a_mask(tokens: &[Token]) -> bool {
    let operators = outermost_first(tokens);
    operators.iter().any(|&at| {
        let next = text_at(tokens, at + 1);
        match tokens[at].text.as_str() {
            "|" | "^" | "?" | "=" | "!" | "," => true,
            "&" => next == Some("&"),
            // `->` of a path, and a shift.
            ">" if text_before(tokens, at) == Some("-") => false,
            "<" | ">" => shift_at(tokens, at).is_none(),
            _ => false,
        }
    })
}

/// `tokens` is 0 or 1 whatever its operands hold: its loosest operator is
/// `||`, `&&`, a comparison or, on one operand, `!`.
pub(super) fn is_truth_value(tokens: &[Token], state: &FlowState) -> bool {
    let mut logical = false;
    let mut bitwise = false;
    let mut comparison = false;
    let mut at = 0usize;
    while at < tokens.len() {
        let text = tokens[at].text.as_str();
        let next = text_at(tokens, at + 1);
        at += match text {
            "(" | "[" => {
                let close = if text == "(" { ")" } else { "]" };
                match matching(tokens, at, text, close) {
                    Some(close) => close + 1 - at,
                    None => return false,
                }
            }
            "|" | "&" if next == Some(text) => {
                logical = true;
                2
            }
            "|" | "&" | "^" => {
                bitwise = true;
                1
            }
            "=" | "!" if next == Some("=") => {
                comparison = true;
                2
            }
            // An assignment, `?:`, a comma or a statement.
            "=" | "?" | "," | ":" | "{" | ";" => return false,
            "<" | ">" if next == Some(text) => 2,
            ">" if text_before(tokens, at) == Some("-") => 1,
            "<" | ">" => {
                comparison = true;
                1 + usize::from(next == Some("="))
            }
            _ => {
                let hides = |body: &[Token]| {
                    body.iter().any(|t| {
                        matches!(
                            t.text.as_str(),
                            "|" | "&" | "^" | "=" | "?" | "," | "+" | "-"
                        )
                    })
                };
                if state
                    .facts
                    .unit
                    .expands_to(text, &mut BTreeSet::new(), &hides)
                {
                    return false;
                }
                1
            }
        };
    }
    logical
        || !bitwise && comparison
        || !bitwise && text_at(tokens, 0) == Some("!") && is_unary_expression(tokens)
}

/// `tokens` is one operand with its prefix and postfix operators, so a cast
/// before it applies to all of it.
pub(super) fn is_unary_expression(tokens: &[Token]) -> bool {
    let mut at = 0usize;
    // Prefix operators and casts.
    loop {
        match text_at(tokens, at) {
            Some("+" | "-" | "~" | "!" | "*" | "&") => at += 1,
            Some("(") => {
                let Some(close) = matching(tokens, at, "(", ")") else {
                    return false;
                };
                at = close + 1;
                if !closes_cast(tokens, close) {
                    break;
                }
            }
            Some(_) => {
                at += 1;
                break;
            }
            None => return false,
        }
    }
    while let Some(text) = text_at(tokens, at) {
        let next = text_at(tokens, at + 1);
        at = match text {
            "(" | "[" => {
                let close = if text == "(" { ")" } else { "]" };
                match matching(tokens, at, text, close) {
                    Some(close) => close + 1,
                    None => return false,
                }
            }
            "." => at + 2,
            "-" if next == Some(">") => at + 3,
            "+" | "-" if is_step(tokens, at) && at + 2 == tokens.len() => at + 2,
            _ => return false,
        };
    }
    true
}

/// `slice`, which is no mask and no shift, is at its top level a sum or an
/// operation looser than one: reading a tighter operator of it as the
/// outermost one would misread it.
pub(super) fn is_loose_operation(slice: &[Token]) -> bool {
    is_looser_than_a_mask(slice)
        || outermost_first(slice).iter().any(|&at| {
            matches!(slice[at].text.as_str(), "+" | "-")
                && text_at(slice, at + 1) != Some(">")
                && !is_step(slice, at)
        })
}

/// Whether a statement or block leaves its block on every path: some statement
/// of its own is a jump, and no label follows.
pub(super) fn always_leaves(tokens: &[Token]) -> bool {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut at = 0usize;
    let mut leaves = false;
    while at < inner.len() {
        let text = inner[at].text.as_str();
        if matches!(text, "case" | "default")
            || is_ident(text) && text_at(inner, at + 1) == Some(":")
        {
            return false;
        }
        leaves |= matches!(text, "return" | "goto" | "break" | "continue");
        let end = match text {
            "for" | "while" | "switch" if text_at(inner, at + 1) == Some("(") => {
                match matching(inner, at + 1, "(", ")") {
                    Some(close) => find_stmt_end(inner, close + 1),
                    None => return false,
                }
            }
            "if" if text_at(inner, at + 1) == Some("(") => {
                let Some(close) = matching(inner, at + 1, "(", ")") else {
                    return false;
                };
                let then_end = find_stmt_end(inner, close + 1);
                if text_at(inner, then_end) == Some("else") {
                    let else_end = find_stmt_end(inner, then_end + 1);
                    leaves |= always_leaves(&inner[close + 1..then_end])
                        && always_leaves(&inner[then_end + 1..else_end]);
                    else_end
                } else {
                    then_end
                }
            }
            _ => find_stmt_end(inner, at),
        };
        at = end.max(at + 1);
    }
    // A label deeper inside can be entered from anywhere.
    leaves && !has_label(inner)
}

fn has_label(tokens: &[Token]) -> bool {
    tokens.iter().enumerate().any(|(at, t)| {
        t.text == ":"
            && at > 0
            && is_ident(&tokens[at - 1].text)
            && matches!(
                text_before(tokens, at - 1),
                None | Some(";" | "{" | "}" | ")")
            )
    })
}

/// The labels of `body` that only `goto`s written before them reach. A label
/// no `goto` names is reached by something these tokens do not show, and so
/// may be one named in any other way (`&&label`, an `asm goto` operand, a
/// macro).
fn forward_labels(unit: &UnitFacts, body: &[Token]) -> BTreeSet<String> {
    let mut labels: BTreeMap<&str, usize> = BTreeMap::new();
    for at in 0..body.len() {
        if is_label(body, at) {
            labels.insert(&body[at].text, at);
        }
    }
    labels.retain(|name, label| {
        let mut jumps = 0usize;
        body.iter().enumerate().all(|(at, token)| {
            if token.text != *name || at == *label {
                return true;
            }
            jumps += 1;
            at < *label && text_before(body, at) == Some("goto")
        }) && jumps > 0
            && !unit.macro_mentions(name)
            && !unit.macro_mentions("goto")
    });
    labels.into_keys().map(str::to_owned).collect()
}

fn is_label(tokens: &[Token], at: usize) -> bool {
    is_ident(&tokens[at].text)
        && text_at(tokens, at + 1) == Some(":")
        && matches!(
            text_before(tokens, at),
            None | Some(";" | "{" | "}" | ")" | ":")
        )
}

/// The states `goto`s carry to labels ahead of them.
pub(super) type Jumps = Rc<std::cell::RefCell<BTreeMap<String, FlowState>>>;

impl FlowState {
    /// `goto label;`
    pub(super) fn record_goto(&self, label: &str) {
        let mut carried = self.clone();
        // The map does not hold itself.
        carried.gotos = Jumps::default();
        carried.breaks = None;
        carried.continues = None;
        match self.gotos.borrow_mut().entry(label.to_owned()) {
            std::collections::btree_map::Entry::Occupied(mut known) => {
                known.get_mut().join_with(&carried);
            }
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(carried);
            }
        }
    }

    /// `label:` is entered from the statement before it and from every `goto`.
    pub(super) fn enter_label(&mut self, label: &[Token], contracts: &ArrayBoundsContractTable) {
        let carried = self.gotos.borrow().get(&label[0].text).cloned();
        match carried {
            Some(carried) if self.facts.forward_labels.contains(&label[0].text) => {
                self.join_with(&carried);
            }
            _ => self.apply_effects(label, contracts),
        }
    }
}

/// The states jumps carry out of a loop or `switch`.
pub(super) type JumpExit = Rc<std::cell::RefCell<Option<FlowState>>>;

/// Record the state at a `break` or `continue`.
pub(super) fn record_jump(exit: Option<&JumpExit>, state: &FlowState) {
    if let Some(exit) = exit {
        let mut slot = exit.borrow_mut();
        if let Some(known) = slot.as_mut() {
            known.join_with(state);
        } else {
            // The slot does not hold itself.
            *slot = Some(FlowState {
                breaks: None,
                continues: None,
                gotos: Jumps::default(),
                ..state.clone()
            });
        }
    }
}

pub(super) fn join_jump(state: &mut FlowState, exit: &JumpExit) {
    if let Some(taken) = exit.borrow_mut().take() {
        state.join_with(&taken);
    }
}

/// The names the statements of `block` itself declare; an inner block's are
/// that block's.
pub(super) fn declared_in(block: &[Token]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut at = 0usize;
    let mut starts = true;
    while at < block.len() {
        let text = block[at].text.as_str();
        if starts && let Some(declaration) = declaration_at(&block[at..]) {
            out.extend(declaration.names.into_iter().map(|(name, _)| name));
        }
        if matches!(text, "(" | "{" | "[") {
            let close = match text {
                "(" => ")",
                "{" => "}",
                _ => "]",
            };
            at = matching(block, at, text, close).unwrap_or(at);
            starts = text != "[";
        } else {
            starts = matches!(text, ";" | ":" | "}");
        }
        at += 1;
    }
    out
}

impl FlowState {
    /// Leave the scope that declared `names`, entered with `outer`: each name
    /// is again the outer object's, which the scope may have written before
    /// its own declaration hid it.
    pub(super) fn leave_scope_of(&mut self, names: &BTreeSet<String>, outer: &Self) {
        for name in names {
            self.restore_outer(name, outer);
            for exit in [self.breaks.clone(), self.continues.clone()]
                .into_iter()
                .flatten()
            {
                if let Some(taken) = exit.borrow_mut().as_mut() {
                    taken.restore_outer(name, outer);
                }
            }
            for carried in self.gotos.borrow_mut().values_mut() {
                carried.restore_outer(name, outer);
            }
        }
    }

    fn restore_outer(&mut self, name: &str, outer: &Self) {
        fn put<V: Clone>(map: &mut BTreeMap<String, V>, from: &BTreeMap<String, V>, name: &str) {
            match from.get(name) {
                Some(value) => map.insert(name.to_owned(), value.clone()),
                None => map.remove(name),
            };
        }
        put(&mut self.arrays, &outer.arrays, name);
        put(&mut self.base_types, &outer.base_types, name);
        put(&mut self.ptr_elem_types, &outer.ptr_elem_types, name);
        put(&mut self.var_struct_types, &outer.var_struct_types, name);
        self.nul_terminated.remove(name);
        self.forget_name(name);
    }
}

/// The unit, function and tables every walk carries.
#[derive(Clone, Copy)]
pub(super) struct Context<'a> {
    pub(super) unit_path: &'a str,
    pub(super) function: &'a str,
    pub(super) defines: &'a BTreeMap<String, i128>,
    pub(super) contracts: &'a ArrayBoundsContractTable,
}

/// A loop's parts; a missing one is empty.
#[derive(Clone, Copy)]
pub(super) struct Loop<'a> {
    pub(super) condition: &'a [Token],
    pub(super) step: &'a [Token],
    pub(super) body: &'a [Token],
    pub(super) body_base: usize,
    pub(super) body_conds: &'a [ConditionalMark],
    /// `do ... while`: the body runs before the first test.
    pub(super) body_first: bool,
    pub(super) cond_has_pp: bool,
    pub(super) step_has_pp: bool,
}

/// Syntactic identity of a loop within a function's immutable token slice.
type LoopKey = (usize, usize, usize, usize, usize, usize, bool);

/// Cycle-free snapshot of the seven fact maps compared by [`FlowState::same_facts`]
/// and joined by [`FlowState::join_with`].
#[derive(Clone, Debug)]
struct FactSnapshot {
    vars: BTreeMap<String, IndexRefinement>,
    nul_terminated: BTreeSet<String>,
    ptr_within: BTreeMap<String, String>,
    non_null_ptrs: BTreeSet<String>,
    ptr_alias: BTreeMap<String, String>,
    str_len_of: BTreeMap<String, String>,
    validated_prefixes: BTreeMap<String, (String, i128)>,
}

impl FactSnapshot {
    fn of(state: &FlowState) -> Self {
        Self {
            vars: state.vars.clone(),
            nul_terminated: state.nul_terminated.clone(),
            ptr_within: state.ptr_within.clone(),
            non_null_ptrs: state.non_null_ptrs.clone(),
            ptr_alias: state.ptr_alias.clone(),
            str_len_of: state.str_len_of.clone(),
            validated_prefixes: state.validated_prefixes.clone(),
        }
    }

    /// True when `wider` is at least as wide as `self` (`wider ⊔ self == wider`).
    fn subsumed_by(&self, wider: &FlowState) -> bool {
        for (k, w_ref) in &wider.vars {
            match self.vars.get(k) {
                Some(s_ref) => {
                    if w_ref.join(s_ref) != *w_ref {
                        return false;
                    }
                }
                None => {
                    if is_memory_path(k) {
                        return false;
                    }
                    let widened = wider
                        .base_types
                        .get(k)
                        .cloned()
                        .unwrap_or_else(IndexRefinement::top);
                    if *w_ref != widened {
                        return false;
                    }
                }
            }
        }
        wider
            .nul_terminated
            .iter()
            .all(|k| self.nul_terminated.contains(k))
            && wider
                .ptr_within
                .iter()
                .all(|(k, v)| self.ptr_within.get(k) == Some(v))
            && wider
                .non_null_ptrs
                .iter()
                .all(|k| self.non_null_ptrs.contains(k))
            && wider
                .ptr_alias
                .iter()
                .all(|(k, v)| self.ptr_alias.get(k) == Some(v))
            && wider
                .str_len_of
                .iter()
                .all(|(k, v)| self.str_len_of.get(k) == Some(v))
            && wider
                .validated_prefixes
                .iter()
                .all(|(k, v)| self.validated_prefixes.get(k) == Some(v))
    }

    fn join_into(&self, target: &mut FlowState) {
        let keys: Vec<String> = target.vars.keys().cloned().collect();
        for k in keys {
            if let Some(other_ref) = self.vars.get(&k) {
                if let Some(my_ref) = target.vars.get_mut(&k) {
                    *my_ref = my_ref.join(other_ref);
                }
            } else if is_memory_path(&k) {
                target.vars.remove(&k);
            } else if let Some(base) = target.base_types.get(&k).cloned() {
                target.vars.insert(k, base);
            } else {
                target.vars.insert(k, IndexRefinement::top());
            }
        }
        target
            .nul_terminated
            .retain(|k| self.nul_terminated.contains(k));
        target
            .ptr_within
            .retain(|k, v| self.ptr_within.get(k) == Some(v));
        target
            .non_null_ptrs
            .retain(|k| self.non_null_ptrs.contains(k));
        target
            .ptr_alias
            .retain(|k, v| self.ptr_alias.get(k) == Some(v));
        target
            .str_len_of
            .retain(|k, v| self.str_len_of.get(k) == Some(v));
        target
            .validated_prefixes
            .retain(|k, v| self.validated_prefixes.get(k) == Some(v));
    }
}

/// Settled fixpoint head of a loop together with the entry state that produced it.
#[derive(Clone, Debug)]
pub(super) struct SettledLoop {
    entry: FactSnapshot,
    head: FactSnapshot,
}

/// Per-function cache of settled inner-loop heads across outer-loop passes.
pub(super) type LoopCache = Rc<std::cell::RefCell<BTreeMap<LoopKey, SettledLoop>>>;

/// Walk a loop from a state that holds on every pass, and leave `state` at
/// its exit.
///
/// The state is found by iteration: the entry state joined with the state a
/// pass ends in, until a pass adds nothing. A range that still moves after two
/// passes jumps to the next constant the loop compares the name with, and
/// then to no bound. Lean: `loop_invariant_sound`.
///
/// Card ARRAY-BOUNDS-AUDIT-TIME: when an outer loop revisits an inner loop
/// with a monotonically wider (or equal) entry state, the inner loop warm-starts
/// from its previously settled head and still verifies `joined.same_facts(&head)`
/// before accepting it. During trial passes (`state.in_trial`), once the loop
/// converges with no `in_body` overrides, the already-computed exit and goto
/// state from the converging pass are reused directly instead of running a
/// redundant final pass into `scratch`.
pub(super) fn walk_loop(
    parts: Loop<'_>,
    state: &mut FlowState,
    context: Context<'_>,
    report: &mut ArrayBoundsReport,
) {
    let facts = Rc::clone(&state.facts);
    let mut effects = facts.unit.effects(parts.body);
    effects.merge(facts.unit.effects(parts.condition));
    effects.merge(facts.unit.effects(parts.step));
    let loop_key: LoopKey = (
        parts.condition.as_ptr() as usize,
        parts.condition.len(),
        parts.step.as_ptr() as usize,
        parts.step.len(),
        parts.body.as_ptr() as usize,
        parts.body.len(),
        parts.body_first,
    );
    let mut scratch = ArrayBoundsReport {
        diagnostics: Vec::new(),
        ..report.clone()
    };
    let mut pass = |head: &FlowState| {
        let mut trial = head.clone();
        trial.static_call_args = None;
        trial.in_trial = true;
        // What a trial pass carries to a label is not what the loop does.
        let carried = head.gotos.borrow().clone();
        trial.gotos = Rc::new(std::cell::RefCell::new(carried));
        let (after, exit) = one_pass(parts, &trial, &[], context, &mut scratch);
        (after, exit, trial.gotos)
    };
    let mut head = state.clone();
    if let Some(settled) = state.loop_cache.borrow().get(&loop_key)
        && settled.entry.subsumed_by(state)
    {
        settled.head.join_into(&mut head);
    }
    let mut end = None;
    for round in 0..12 {
        let (after, exit, gotos) = pass(&head);
        let mut joined = head.clone();
        joined.join_with(&after);
        if joined.same_facts(&head) {
            end = Some((after, exit, gotos));
            break;
        }
        if round > 0 {
            for (key, range) in &mut joined.vars {
                let before = head.vars.get(key);
                if before != Some(range) {
                    let stops = if round < 7 {
                        compared_constants(parts, key, context.defines)
                    } else {
                        Vec::new()
                    };
                    widen(range, before, &stops);
                }
            }
        }
        head = joined;
    }
    let mut converged_exit = None;
    if let Some((mut after, mut exit, mut gotos)) = end {
        // What holds at the head holds at the entry, or after a pass from it.
        for _ in 0..2 {
            let mut next = state.clone();
            next.join_with(&after);
            // A pass from the same facts ends where the last one did. Each
            // pass walks every inner loop again, so one saved counts for the
            // whole nest.
            if next.same_facts(&head) {
                break;
            }
            head = next;
            (after, exit, gotos) = pass(&head);
        }
        converged_exit = Some((exit, gotos));
        state.loop_cache.borrow_mut().insert(
            loop_key,
            SettledLoop {
                entry: FactSnapshot::of(state),
                head: FactSnapshot::of(&head),
            },
        );
    } else {
        head.drop_reached(Event::Entry);
        head.nul_terminated.clear();
        head.str_len_of.clear();
    }
    let bounded = bounded_counters(parts, state, &head, &effects, context);
    for (name, _, at_exit) in &bounded {
        head.vars.insert(name.clone(), at_exit.clone());
    }
    let in_body: Vec<(String, IndexRefinement)> = bounded
        .into_iter()
        .map(|(name, in_body, _)| (name, in_body))
        .chain(validated_prefix::consumed_by(parts, state, &effects))
        .collect();
    let exit = if state.in_trial
        && in_body.is_empty()
        && let Some((mut exit, gotos)) = converged_exit
    {
        *state.gotos.borrow_mut() = gotos.borrow().clone();
        exit.gotos = Rc::clone(&state.gotos);
        exit
    } else {
        one_pass(parts, &head, &in_body, context, report).1
    };
    let breaks = state.breaks.clone();
    let continues = state.continues.clone();
    let arrays = state.arrays.clone();
    let in_trial = state.in_trial;
    *state = exit;
    state.breaks = breaks;
    state.continues = continues;
    state.arrays = arrays;
    state.in_trial = in_trial;
}

/// Loosen the bounds of `range` that moved since `before` to the next of
/// `stops`, or to none.
fn widen(range: &mut IndexRefinement, before: Option<&IndexRefinement>, stops: &[i128]) {
    if before.is_none_or(|before| before.hi != range.hi) {
        range.hi = range
            .hi
            .and_then(|hi| stops.iter().copied().filter(|stop| *stop >= hi).min());
    }
    if before.is_none_or(|before| before.lo != range.lo) {
        range.lo = range
            .lo
            .and_then(|lo| stops.iter().copied().filter(|stop| *stop <= lo).max());
    }
    if before.is_none_or(|before| before.symbolic_lt != range.symbolic_lt) {
        range.symbolic_lt = Vec::new();
    }
}

/// The constants a loop compares `key` with, and their neighbours: only where
/// the search for a state that holds stops, never a bound by themselves.
fn compared_constants(parts: Loop<'_>, key: &str, defines: &BTreeMap<String, i128>) -> Vec<i128> {
    let name = key.rsplit('.').next().unwrap_or(key);
    let mut out = Vec::new();
    for tokens in [parts.condition, parts.step, parts.body] {
        for (at, token) in tokens.iter().enumerate() {
            if token.text != name || !matches!(text_at(tokens, at + 1), Some("<" | ">" | "=" | "!"))
            {
                continue;
            }
            let from = at + 2 + usize::from(text_at(tokens, at + 2) == Some("="));
            let Some(rest) = tokens.get(from..) else {
                continue;
            };
            let end = rest
                .iter()
                .position(|t| matches!(t.text.as_str(), ")" | ";" | "&" | "|" | "," | "?"))
                .unwrap_or(rest.len());
            if let Some(value) = eval_const_expr(&rest[..end], defines) {
                out.extend([value.saturating_sub(1), value, value.saturating_add(1)]);
            }
        }
    }
    out
}

/// One pass from `head`: the state back at the head, and at the loop's exit.
fn one_pass(
    parts: Loop<'_>,
    head: &FlowState,
    in_body: &[(String, IndexRefinement)],
    context: Context<'_>,
    report: &mut ArrayBoundsReport,
) -> (FlowState, FlowState) {
    let Context {
        unit_path,
        function,
        defines,
        contracts,
    } = context;
    let breaks = JumpExit::default();
    let continues = JumpExit::default();
    let mut state = head.clone();
    state.breaks = Some(Rc::clone(&breaks));
    state.continues = Some(Rc::clone(&continues));
    let test = |state: &mut FlowState, report: &mut ArrayBoundsReport| {
        read_condition(parts.condition, state, context, report);
        if parts.cond_has_pp {
            state.widen_for_conditional();
            return state.clone();
        }
        update_nul_termination_from_stmt(parts.condition, state, defines, contracts);
        let mut exit = state.clone();
        narrow_state_by_condition(parts.condition, false, &mut exit, defines, contracts);
        narrow_state_by_condition(parts.condition, true, state, defines, contracts);
        exit
    };
    let mut exit = (!parts.body_first).then(|| test(&mut state, report));
    for (name, range) in in_body {
        state.vars.insert(name.clone(), range.clone());
    }
    walk_stmt_or_block(
        parts.body,
        parts.body_base,
        parts.body_conds,
        unit_path,
        function,
        &mut state,
        defines,
        contracts,
        report,
    );
    join_jump(&mut state, &continues);
    if parts.body_first {
        exit = Some(test(&mut state, report));
    } else {
        analyze_simple_stmt(
            parts.step, None, unit_path, function, &mut state, defines, contracts, report,
        );
        if parts.step_has_pp {
            state.widen_for_conditional();
        }
    }
    let mut exit = exit.unwrap_or_else(|| state.clone());
    join_jump(&mut exit, &breaks);
    (state, exit)
}

/// Read a condition's effects, calls and subscripts.
pub(super) fn read_condition(
    condition: &[Token],
    state: &mut FlowState,
    context: Context<'_>,
    report: &mut ArrayBoundsReport,
) {
    collect_static_call_args(condition, state, context.defines, context.contracts);
    state.apply_effects(condition, context.contracts);
    check_subscripts_in_expr(
        condition,
        context.unit_path,
        context.function,
        state,
        context.defines,
        context.contracts,
        report,
    );
}

/// Counters a counted `for` steps at most `n` times a pass: the range at the
/// start of the body and at the exit (Lean `bounded_loop_inc_sound`).
fn bounded_counters(
    parts: Loop<'_>,
    entry: &FlowState,
    head: &FlowState,
    effects: &Effects,
    context: Context<'_>,
) -> Vec<(String, IndexRefinement, IndexRefinement)> {
    let unchecked = effects.entry || effects.asm;
    let steps = step_sites(parts.step);
    let [(counter, 1)] = steps.as_slice() else {
        return Vec::new();
    };
    let trusted = |name: &str| {
        head.facts.survives(name, Event::Call)
            && head
                .facts
                .int_type(name)
                .is_some_and(|ty| ty.lower_after_increments(1) == Some(1) || ty.is_unsigned())
    };
    let writes = |name: &str| effects.named.iter().filter(|(n, _)| n == name).count();
    if unchecked
        || parts.body_first
        || parts.cond_has_pp
        || parts.step_has_pp
        || !parts.body_conds.is_empty()
        || !trusted(counter)
        || writes(counter) != 1
    {
        return Vec::new();
    }
    let mut first = head.clone();
    narrow_state_by_condition(
        parts.condition,
        true,
        &mut first,
        context.defines,
        context.contracts,
    );
    let (Some(from), Some(to)) = (entry.known(counter).lo, first.known(counter).hi) else {
        return Vec::new();
    };
    let Some(passes) = to.checked_sub(from).and_then(|n| n.checked_add(1)) else {
        return Vec::new();
    };
    let passes = passes.max(0);
    let mut out = Vec::new();
    for (name, _) in &effects.named {
        let before = entry.known(name);
        if name != counter
            && trusted(name)
            && out.iter().all(|(known, _, _)| known != name)
            && effects
                .named
                .iter()
                .all(|(n, how)| n != name || *how == Write::Increment)
            && !names(parts.condition, name)
            && !names(parts.step, name)
            && let Some(per_pass) = count_unit_increments_only(parts.body, name)
            && let (Some(lo), Some(hi)) = (before.lo, before.hi)
            && let Some(last) = passes
                .checked_mul(per_pass as i128)
                .and_then(|n| hi.checked_add(n))
                .filter(|last| *last <= i128::from(i32::MAX))
        {
            out.push((
                name.clone(),
                IndexRefinement::range(lo, (last - per_pass as i128).max(lo)),
                IndexRefinement::range(lo, last),
            ));
        }
    }
    out
}

fn names(tokens: &[Token], name: &str) -> bool {
    tokens.iter().any(|t| t.text == name)
}
