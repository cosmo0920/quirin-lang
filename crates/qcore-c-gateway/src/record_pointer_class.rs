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

//! Card **MAY-ALIAS-TYPEDEF-RECORD** (gateway rule 5f amended): the record a
//! declared name points to, read through typedefs.
//!
//! The may-alias rule ([`crate::may_alias`]) relates two names whose declared
//! types point to one record. It read exactly `struct TAG *`, so two names
//! declared `S *` for `typedef struct TAG { … } S` had no class and
//! `k_free(q); return p->n;` was `Safe`. C11 6.7.8p3 makes a typedef name a
//! synonym, so the class is now read of the type, however it is spelled.
//!
//! [`RecordTypes`] reads every `typedef` declaration of one preprocessed unit
//! with its declarators, and [`RecordTypes::declared`] the names one
//! declaration declares. The answer is a [`PointedRecord`]:
//!
//! * `Record`: the type is one pointer to a struct or union. The key is its
//!   tag, or the place of the definition where it has none, so every typedef
//!   of one record gives one key and two records never share one;
//! * `Unread`: the type may be such a pointer and this reader cannot say to
//!   which record. It is related to every record pointer, never to nothing: a
//!   typedef whose declarations disagree (a block-scope typedef that hides
//!   another), one whose declaration is not read, `typeof`, `_Atomic(…)`;
//! * no answer: the type is read and points to no record (a scalar, `void *`,
//!   a record itself, `S **`, a pointer to a function or an array).
//!
//! Qualifiers, storage classes and attributes do not change the record. A
//! parameter of array type is the pointer it is adjusted to (C11 6.7.6.3p7).
//!
//! This is a side reading: no [`crate::typed_field_access::DeclaredType`]
//! answer changes, so no typed rule admits anything it refused. It only adds
//! relations, and a relation only adds refusals. Faithful tokens are a premise
//! (trust boundary 28).

use std::collections::{BTreeMap, BTreeSet};

/// The object type a name's declared type points to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PointedRecord {
    /// Exactly one pointer to the record of this key.
    Record(String),
    /// Exactly one pointer to a non-character scalar of this class
    /// (card MAY-ALIAS-SCALAR-POINTEE). Signed and unsigned versions of the
    /// same integer type share one class per C11 6.5p7.
    Scalar(String),
    /// Exactly one pointer to a character type (`char`, `signed char`,
    /// `unsigned char`), which C11 6.5p7 allows to alias any object type.
    Char,
    /// Possibly a pointer to a record or scalar, and not read which.
    Unread,
}

/// `QCore.MayAlias.related`: whether two names of these classes may point to
/// one object as far as their declared types say (C11 6.5p7).
pub(crate) fn related(one: &PointedRecord, other: &PointedRecord) -> bool {
    match (one, other) {
        (PointedRecord::Record(left), PointedRecord::Record(right)) => left == right,
        (PointedRecord::Scalar(left), PointedRecord::Scalar(right)) => left == right,
        (PointedRecord::Record(_), PointedRecord::Scalar(_))
        | (PointedRecord::Scalar(_), PointedRecord::Record(_)) => false,
        (PointedRecord::Char, _)
        | (_, PointedRecord::Char)
        | (PointedRecord::Unread, _)
        | (_, PointedRecord::Unread) => true,
    }
}

/// Canonical scalar classification of builtin C type-specifier keywords under
/// C11 6.5p7 (signed/unsigned corresponding integer types share one class;
/// character types are `Char`; `void` / `__builtin_va_list` have no pointee
/// class).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlainKind {
    Scalar(&'static str),
    Char,
    Void,
    Unread,
}

pub(crate) fn classify_plain_words(words: &[&str]) -> Option<PlainKind> {
    if words.is_empty() {
        return None;
    }
    if words
        .iter()
        .any(|w| matches!(*w, "void" | "__builtin_va_list"))
    {
        return Some(PlainKind::Void);
    }
    if words.contains(&"char") {
        return Some(PlainKind::Char);
    }
    if words
        .iter()
        .any(|w| matches!(*w, "_Complex" | "_Imaginary"))
    {
        return Some(if words.contains(&"float") {
            PlainKind::Scalar("_Complex float")
        } else if words.contains(&"double") {
            if words.contains(&"long") {
                PlainKind::Scalar("_Complex long double")
            } else {
                PlainKind::Scalar("_Complex double")
            }
        } else {
            PlainKind::Unread
        });
    }
    if words.contains(&"double") {
        return Some(if words.contains(&"long") {
            PlainKind::Scalar("long double")
        } else {
            PlainKind::Scalar("double")
        });
    }
    if words.contains(&"float") {
        return Some(PlainKind::Scalar("float"));
    }
    for ext in [
        "_Float16",
        "_Float32",
        "_Float64",
        "_Float128",
        "_Float32x",
        "_Float64x",
        "__float128",
    ] {
        if words.contains(&ext) {
            return Some(PlainKind::Scalar(ext));
        }
    }
    if words.iter().any(|w| matches!(*w, "_Bool" | "bool")) {
        return Some(PlainKind::Scalar("_Bool"));
    }
    if words
        .iter()
        .any(|w| matches!(*w, "__int128" | "__int128_t" | "__uint128_t"))
    {
        return Some(PlainKind::Scalar("__int128"));
    }
    if words.contains(&"__int64") {
        return Some(PlainKind::Scalar("long long"));
    }
    if words.contains(&"__int32") {
        return Some(PlainKind::Scalar("int"));
    }
    if words.contains(&"short") {
        return Some(PlainKind::Scalar("short"));
    }
    let longs = words.iter().filter(|w| **w == "long").count();
    if longs >= 2 {
        return Some(PlainKind::Scalar("long long"));
    }
    if longs == 1 {
        return Some(PlainKind::Scalar("long"));
    }
    if words.iter().all(|w| {
        matches!(
            *w,
            "int" | "signed" | "unsigned" | "__signed" | "__signed__"
        )
    }) {
        return Some(PlainKind::Scalar("int"));
    }
    None
}

/// The pointee classes each declared name may point to.
pub(crate) type PointedNames = BTreeMap<String, BTreeSet<PointedRecord>>;

/// What a declaration's specifiers name, below every pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Base {
    Record(String),
    /// A non-character scalar type (builtin or enum).
    Scalar(String),
    /// A character type (`char`, `signed char`, `unsigned char`).
    Char,
    /// A type that is read and has no pointee class (`void`, `__builtin_va_list`).
    Void,
    Unread,
}

/// One derivation of a declarator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Pointer,
    Array,
    Function,
}

/// A declared type: its derivations, the outermost first, over its base.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Shape {
    levels: Vec<Level>,
    base: Base,
}

impl Shape {
    const UNREAD: Self = Self {
        levels: Vec::new(),
        base: Base::Unread,
    };

    fn pointed(&self) -> Option<PointedRecord> {
        match (&self.base, self.levels.as_slice()) {
            (Base::Record(key), [Level::Pointer]) => Some(PointedRecord::Record(key.clone())),
            (Base::Scalar(key), [Level::Pointer]) => Some(PointedRecord::Scalar(key.clone())),
            (Base::Char, [Level::Pointer]) => Some(PointedRecord::Char),
            // The unread name may itself be the pointer, or the pointee.
            (Base::Unread, [] | [Level::Pointer]) => Some(PointedRecord::Unread),
            _ => None,
        }
    }
}

/// What a declaration declares its names as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Position {
    Parameter,
    Local,
}

/// Words that say nothing about which record a type names.
const NEUTRAL: &[&str] = &[
    "const",
    "volatile",
    "restrict",
    "__const",
    "__const__",
    "__volatile",
    "__volatile__",
    "__restrict",
    "__restrict__",
    "_Atomic",
    "static",
    "register",
    "extern",
    "auto",
    "inline",
    "__inline",
    "__inline__",
    "_Noreturn",
    "_Thread_local",
    "__thread",
    "__extension__",
    "_Nonnull",
    "_Nullable",
    "__ptr64",
    "__cdecl",
    "__stdcall",
    "__fastcall",
];

/// Words that take a parenthesised operand and name no type.
const ATTRIBUTES: &[&str] = &[
    "__attribute__",
    "__attribute",
    "__declspec",
    "_Alignas",
    "asm",
    "__asm",
    "__asm__",
];

/// Words of the types that are no record.
const PLAIN: &[&str] = &[
    "void",
    "char",
    "short",
    "int",
    "long",
    "signed",
    "unsigned",
    "float",
    "double",
    "_Bool",
    "bool",
    "_Complex",
    "_Imaginary",
    "__signed__",
    "__signed",
    "__int128",
    "__int128_t",
    "__uint128_t",
    "__builtin_va_list",
    "__int64",
    "__int32",
    "_Float16",
    "_Float32",
    "_Float64",
    "_Float128",
    "_Float32x",
    "_Float64x",
    "__float128",
];

/// Words that name a type this reader does not evaluate.
const TYPEOF: &[&str] = &["typeof", "__typeof__", "__typeof", "typeof_unqual"];

fn is_word(text: &str) -> bool {
    text.bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
}

/// The index just past the group that opens at `at`.
fn past_group(texts: &[&str], at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, text) in texts[at..].iter().enumerate() {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at + offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The index past every attribute and neutral word at `at`. `_Atomic (` is a
/// type and is left where it stands.
fn past_neutral(texts: &[&str], mut at: usize) -> Option<usize> {
    while let Some(text) = texts.get(at) {
        let grouped = texts.get(at + 1) == Some(&"(");
        if ATTRIBUTES.contains(text) {
            at += 1;
            // `asm volatile (…)` never stands in a declaration.
            if grouped {
                at = past_group(texts, at)?;
            }
        } else if NEUTRAL.contains(text) && !(*text == "_Atomic" && grouped) {
            at += 1;
        } else {
            break;
        }
    }
    Some(at)
}

/// One declarator at `at`: its name, its derivations and the index past it.
fn declarator<'a>(texts: &[&'a str], at: usize) -> Option<(Option<&'a str>, Vec<Level>, usize)> {
    let mut at = past_neutral(texts, at)?;
    let mut pointers = 0usize;
    // `^` is a block pointer: a pointer to a function.
    while matches!(texts.get(at), Some(&"*" | &"^")) {
        pointers += 1;
        at = past_neutral(texts, at + 1)?;
    }
    let (name, mut levels) = match texts.get(at) {
        // A parenthesised declarator, not an abstract function's parameters.
        Some(&"(")
            if matches!(
                texts.get(past_neutral(texts, at + 1)?),
                Some(&"*" | &"^" | &"(")
            ) || (texts.get(at + 1).is_some_and(|text| is_word(text))
                && texts.get(at + 2) == Some(&")")
                && !PLAIN.contains(&texts[at + 1])) =>
        {
            let (name, levels, end) = declarator(texts, at + 1)?;
            (texts.get(end) == Some(&")")).then_some(())?;
            at = end + 1;
            (name, levels)
        }
        Some(text) if is_word(text) => {
            at += 1;
            (Some(*text), Vec::new())
        }
        _ => (None, Vec::new()),
    };
    at = past_neutral(texts, at)?;
    while let Some(text) = texts.get(at) {
        match *text {
            "[" => levels.push(Level::Array),
            "(" => levels.push(Level::Function),
            _ => break,
        }
        at = past_neutral(texts, past_group(texts, at)?)?;
    }
    levels.extend(std::iter::repeat_n(Level::Pointer, pointers));
    Some((name, levels, at))
}

/// The typedefs of one preprocessed unit.
#[derive(Clone, Debug, Default)]
pub(crate) struct RecordTypes {
    typedefs: BTreeMap<String, Shape>,
}

impl RecordTypes {
    pub(crate) fn read(texts: &[&str]) -> Self {
        let mut types = Self::default();
        for (index, text) in texts.iter().enumerate() {
            if *text != "typedef" {
                continue;
            }
            let end = declaration_end(texts, index + 1);
            let slice = &texts[index + 1..end];
            match types.declaration(slice, index + 1) {
                Some(declared) if !declared.is_empty() => {
                    for (name, shape) in declared {
                        types.note(name, shape);
                    }
                }
                // Whatever it declares is not read: the names outside a body.
                _ => {
                    for name in outer_words(slice) {
                        types.note(name, Shape::UNREAD);
                    }
                }
            }
        }
        types
    }

    /// A second declaration of a name that says something else hides it.
    fn note(&mut self, name: &str, shape: Shape) {
        self.typedefs
            .entry(name.to_owned())
            .and_modify(|known| {
                if *known != shape {
                    *known = Shape::UNREAD;
                }
            })
            .or_insert(shape);
    }

    /// The names one declaration declares with their shapes; `None` when it is
    /// not read to its end. `origin` places an untagged definition in the unit.
    fn declaration<'a>(&self, texts: &[&'a str], origin: usize) -> Option<Vec<(&'a str, Shape)>> {
        let (base, mut at) = self.specifiers(texts, origin)?;
        let mut out = Vec::new();
        while at < texts.len() {
            let (name, mut levels, end) = declarator(texts, at)?;
            at = end;
            match texts.get(at) {
                None => {}
                Some(&"=" | &":") => at = next_comma(texts, at)?,
                Some(&",") => {}
                Some(_) => return None,
            }
            at += 1;
            levels.extend(base.levels.iter().copied());
            if let Some(name) = name {
                out.push((
                    name,
                    Shape {
                        levels,
                        base: base.base.clone(),
                    },
                ));
            }
        }
        Some(out)
    }

    /// The shape a declaration's specifiers name and the index past them.
    fn specifiers(&self, texts: &[&str], origin: usize) -> Option<(Shape, usize)> {
        let mut shape: Option<Shape> = None;
        let mut plain_words: Vec<&str> = Vec::new();
        let mut at = 0usize;
        loop {
            at = past_neutral(texts, at)?;
            let Some(text) = texts.get(at).copied() else {
                break;
            };
            let base = |base| {
                Some(Shape {
                    levels: Vec::new(),
                    base,
                })
            };
            if matches!(text, "struct" | "union" | "enum") {
                let mut next = past_neutral(texts, at + 1)?;
                let tag = texts.get(next).copied().filter(|tag| is_word(tag));
                if tag.is_some() {
                    next += 1;
                }
                let key = match tag {
                    Some(tag) => format!("{text} {tag}"),
                    None => format!("{text} at {}", origin + at),
                };
                if texts.get(next) == Some(&"{") {
                    next = past_group(texts, next)?;
                } else {
                    tag?;
                }
                shape = base(if text == "enum" {
                    Base::Scalar(key)
                } else {
                    Base::Record(key)
                });
                at = next;
            } else if PLAIN.contains(&text) {
                plain_words.push(text);
                at += 1;
            } else if TYPEOF.contains(&text) || matches!(text, "_Atomic" | "_BitInt") {
                shape = base(Base::Unread);
                at = past_group(texts, at + 1)?;
            } else if is_word(text) && shape.is_none() && plain_words.is_empty() {
                // A name no typedef of the unit declares is not read either.
                shape = Some(self.typedefs.get(text).cloned().unwrap_or(Shape::UNREAD));
                at += 1;
            } else {
                break;
            }
        }
        if !plain_words.is_empty() {
            let plain_base = match classify_plain_words(&plain_words) {
                Some(PlainKind::Scalar(key)) => Base::Scalar(key.to_owned()),
                Some(PlainKind::Char) => Base::Char,
                Some(PlainKind::Void) => Base::Void,
                Some(PlainKind::Unread) | None => Base::Unread,
            };
            shape = Some(Shape {
                levels: Vec::new(),
                base: plain_base,
            });
        }
        shape.map(|shape| (shape, at))
    }

    /// Whether `texts` starts a declaration rather than an expression, given
    /// that it has the shape of one: `a * b` declares `b` only when `a` is a
    /// type.
    fn starts_declaration(&self, texts: &[&str]) -> bool {
        texts.first().is_some_and(|first| {
            NEUTRAL.contains(first)
                || PLAIN.contains(first)
                || ATTRIBUTES.contains(first)
                || TYPEOF.contains(first)
                || matches!(*first, "struct" | "union" | "enum" | "_BitInt")
                || self.typedefs.contains_key(*first)
        })
    }

    /// Add the record each name of one declaration points to. A declaration
    /// that is not read leaves its names [`PointedRecord::Unread`].
    pub(crate) fn declared(&self, texts: &[&str], position: Position, classes: &mut PointedNames) {
        if position == Position::Local && !self.starts_declaration(texts) {
            return;
        }
        let mut note = |name: &str, class: PointedRecord| {
            classes.entry(name.to_owned()).or_default().insert(class);
        };
        // No typedef stands there, so an untagged definition shares no key.
        let Some(declared) = self.declaration(texts, usize::MAX / 2) else {
            for name in outer_words(texts) {
                note(name, PointedRecord::Unread);
            }
            return;
        };
        for (name, mut shape) in declared {
            if position == Position::Parameter
                && let Some(outer @ (Level::Array | Level::Function)) = shape.levels.first_mut()
            {
                if *outer == Level::Function {
                    continue;
                }
                *outer = Level::Pointer;
            }
            if let Some(class) = shape.pointed() {
                note(name, class);
            }
        }
    }
}

/// The names of a declaration outside every group, its type words excepted.
fn outer_words<'a>(texts: &[&'a str]) -> Vec<&'a str> {
    let mut depth = 0usize;
    let mut out = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "{" => depth += 1,
            "}" => depth = depth.saturating_sub(1),
            word if depth == 0
                && is_word(word)
                && !NEUTRAL.contains(&word)
                && !PLAIN.contains(&word)
                && !ATTRIBUTES.contains(&word)
                && !TYPEOF.contains(&word)
                && !matches!(word, "struct" | "union" | "enum" | "typedef")
                && !index
                    .checked_sub(1)
                    .is_some_and(|before| matches!(texts[before], "struct" | "union" | "enum")) =>
            {
                out.push(word);
            }
            _ => {}
        }
    }
    out
}

/// The index of the `;` that ends the declaration at `at`.
fn declaration_end(texts: &[&str], at: usize) -> usize {
    let mut depth = 0usize;
    for (offset, text) in texts[at..].iter().enumerate() {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            ";" if depth == 0 => return at + offset,
            _ => {}
        }
    }
    texts.len()
}

/// The next `,` outside every group from `at`, or the end.
fn next_comma(texts: &[&str], at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, text) in texts[at..].iter().enumerate() {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.checked_sub(1)?,
            "," if depth == 0 => return Some(at + offset),
            _ => {}
        }
    }
    Some(texts.len())
}

/// The class of one derivation over one base, for the shared vectors.
#[cfg(test)]
pub(crate) fn vector_class(outer: &str, base: &str) -> String {
    let levels = match outer {
        "object" => vec![],
        "pointer" => vec![Level::Pointer],
        "pointers" => vec![Level::Pointer, Level::Pointer],
        "array" => vec![Level::Array],
        "function" => vec![Level::Function],
        "arrayPointer" => vec![Level::Pointer, Level::Array],
        other => panic!("unknown derivation `{other}`"),
    };
    let base = match base {
        "one" => Base::Record("one".to_owned()),
        "scalar" => Base::Scalar("int".to_owned()),
        "char" => Base::Char,
        "void" => Base::Void,
        "unread" => Base::Unread,
        other => panic!("unknown base `{other}`"),
    };
    match (Shape { levels, base }).pointed() {
        Some(PointedRecord::Record(_)) => "record",
        Some(PointedRecord::Scalar(_)) => "scalar",
        Some(PointedRecord::Char) => "char",
        Some(PointedRecord::Unread) => "unread",
        None => "none",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(source: &str) -> Vec<&str> {
        source.split_whitespace().collect()
    }

    /// The class of `name` in one declaration under `unit`'s typedefs.
    fn class(unit: &str, declaration: &str, position: Position) -> Vec<PointedRecord> {
        let types = RecordTypes::read(&tokens(unit));
        let mut names = PointedNames::new();
        types.declared(&tokens(declaration), position, &mut names);
        names
            .remove("x")
            .map(|classes| classes.into_iter().collect())
            .unwrap_or_default()
    }

    fn record(key: &str) -> Vec<PointedRecord> {
        vec![PointedRecord::Record(key.to_owned())]
    }

    const UNIT: &str = "typedef struct s { int n ; } S , * P , * * PP , A [ 2 ] ; \
        typedef const S C ; typedef int I ; typedef void ( * F ) ( S * y ) ; typedef S G ( int ) ; \
        typedef struct { int n ; } U ; typedef U V ; typedef union { int n ; } W ; \
        typedef __typeof__ ( struct s ) Y ; typedef struct s D ; typedef struct r D ; \
        typedef struct __attribute__ ( ( packed ) ) t { int n ; } T __attribute__ ( ( aligned ( 8 ) ) ) ;";

    #[test]
    fn a_declaration_is_read_through_its_typedefs() {
        use Position::{Local, Parameter};
        for (declaration, position, expected) in [
            ("struct s * x", Local, record("struct s")),
            ("union u * x", Local, record("union u")),
            ("S * x", Local, record("struct s")),
            ("const S * volatile x = y", Local, record("struct s")),
            ("static S * x", Local, record("struct s")),
            ("C * x", Local, record("struct s")),
            ("P x", Local, record("struct s")),
            ("P const x", Local, record("struct s")),
            ("S y , * x = y , z", Local, record("struct s")),
            ("S ( * x )", Local, record("struct s")),
            ("T * x", Local, record("struct t")),
            (
                "struct s * x __attribute__ ( ( unused ) )",
                Local,
                record("struct s"),
            ),
            ("S x [ ]", Parameter, record("struct s")),
            ("A x", Parameter, record("struct s")),
            // No single pointer to a record.
            ("S x", Local, vec![]),
            ("S x [ 4 ]", Local, vec![]),
            ("A x", Local, vec![]),
            ("P * x", Local, vec![]),
            ("PP x", Local, vec![]),
            ("P x [ 4 ]", Local, vec![]),
            ("P x [ 4 ]", Parameter, vec![]),
            ("S ( * x ) [ 4 ]", Local, vec![]),
            ("S * ( * x ) ( int )", Local, vec![]),
            ("S x ( int )", Parameter, vec![]),
            ("F x", Local, vec![]),
            ("G * x", Local, vec![]),
            (
                "I * x",
                Local,
                vec![PointedRecord::Scalar("int".to_owned())],
            ),
            (
                "enum e * x",
                Local,
                vec![PointedRecord::Scalar("enum e".to_owned())],
            ),
            ("char * x", Local, vec![PointedRecord::Char]),
            ("unsigned char * x", Local, vec![PointedRecord::Char]),
            ("signed char * x", Local, vec![PointedRecord::Char]),
            (
                "unsigned int * x",
                Local,
                vec![PointedRecord::Scalar("int".to_owned())],
            ),
            (
                "const double * x",
                Local,
                vec![PointedRecord::Scalar("double".to_owned())],
            ),
            ("void * x", Local, vec![]),
            ("unsigned long x", Local, vec![]),
            // Not read: related to every record pointer.
            ("Y * x", Local, vec![PointedRecord::Unread]),
            ("D * x", Local, vec![PointedRecord::Unread]),
            ("D x", Local, vec![PointedRecord::Unread]),
            ("D * * x", Local, vec![]),
            ("missing * x", Parameter, vec![PointedRecord::Unread]),
            ("typeof ( y ) x", Local, vec![PointedRecord::Unread]),
            ("_Atomic ( S ) * x", Local, vec![PointedRecord::Unread]),
            ("S * x ?", Local, vec![PointedRecord::Unread]),
            // No type: a product.
            ("y * x", Local, vec![]),
        ] {
            assert_eq!(
                class(UNIT, declaration, position),
                expected,
                "{declaration}"
            );
        }
    }

    /// An untagged record has the key of its definition, whichever typedef
    /// names it, and no other record has it.
    #[test]
    fn an_untagged_record_has_one_key() {
        let u = class(UNIT, "U * x", Position::Local);
        assert_eq!(u.len(), 1);
        assert_eq!(u, class(UNIT, "V * x", Position::Local));
        assert_ne!(u, class(UNIT, "W * x", Position::Local));
        assert!(matches!(u[0], PointedRecord::Record(_)));
    }

    /// The second meaning of a name is absorbing, and an agreeing one is none.
    #[test]
    fn a_second_meaning_leaves_the_name_unread() {
        let third = "typedef struct s D ; typedef struct r D ; typedef struct s D ;";
        assert_eq!(
            class(third, "D * x", Position::Local),
            vec![PointedRecord::Unread]
        );
        let same = "typedef struct s D ; typedef struct s D ;";
        assert_eq!(class(same, "D * x", Position::Local), record("struct s"));
        // A typedef this reader does not parse declares names it did not read.
        assert_eq!(
            class("typedef struct s D ? ;", "D * x", Position::Local),
            vec![PointedRecord::Unread]
        );
        assert_eq!(
            class("struct s typedef D ;", "D * x", Position::Local),
            vec![PointedRecord::Unread]
        );
    }
}
