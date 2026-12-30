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

//! Card **R12H-TYPEDEF-POINTEE** (gateway rule 12h, amended): the pointee of a
//! plain-name view at a call actual, spelled through a typedef.
//!
//! Clang gives a pointer to a typedef (`BYTE *`, `const node_t *`) no
//! desugared spelling: the sugar is on the pointee. Rule 10k's FL-05 table
//! reads the spelling, so it refused `(BYTE *)p` where it admits
//! `(unsigned char *)p`. A typedef name is a synonym for its type (C11
//! 6.7.8p3), so the name is replaced by what every typedef declaration of it
//! in the unit resolves to, and the table decides as before.
//!
//! Only a builtin scalar and a `struct` with a declared tag are read. A union,
//! an untagged record, an enumeration, a pointer, an array or a function
//! stays the name, which the table refuses as a result pointee; so does a name
//! with two different declarations. A `volatile` or `_Atomic` the typedef
//! hides is written out on either side, so the table refuses it.
//!
//! Premise stated, not proved: faithful Clang extraction of each
//! `TypedefDecl`'s resolved type (trust boundary 28). The Lean model is
//! `QCore.UncastLaterLowerings.TypedefPointee`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// What the declarations of one typedef name say.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Named {
    /// Every declaration resolves to this builtin scalar or `struct TAG`, its
    /// qualifiers included.
    Type(String),
    /// Not read; whether any declaration hides `volatile` or `_Atomic`.
    Opaque { volatile_or_atomic: bool },
}

impl Named {
    fn of(resolved: Option<&str>) -> Self {
        let text = resolved.unwrap_or_default();
        let words = text
            .split_whitespace()
            .filter(|word| !matches!(*word, "const" | "volatile"))
            .collect::<Vec<_>>();
        let read = match words.as_slice() {
            ["struct", tag] => crate::typed_field_access::is_name(tag),
            _ => crate::typedef_scalar_element::scalar_spelling(&words.join(" ")).is_some(),
        };
        if read {
            Self::Type(text.split_whitespace().collect::<Vec<_>>().join(" "))
        } else {
            Self::Opaque {
                volatile_or_atomic: text.contains("volatile") || text.contains("_Atomic"),
            }
        }
    }

    fn volatile_or_atomic(&self) -> bool {
        match self {
            Self::Type(text) => text.split_whitespace().any(|word| word == "volatile"),
            Self::Opaque { volatile_or_atomic } => *volatile_or_atomic,
        }
    }

    /// `QCore.UncastLaterLowerings.TypedefPointee.join`.
    fn join(self, other: Self) -> Self {
        if self == other {
            return self;
        }
        Self::Opaque {
            volatile_or_atomic: self.volatile_or_atomic() || other.volatile_or_atomic(),
        }
    }
}

/// The unit's typedef names as view pointees.
#[derive(Clone, Debug, Default)]
pub(crate) struct ViewPointees {
    names: BTreeMap<String, Named>,
    /// The tags of the unit's `struct` declarations, complete or not: Clang
    /// may print an untagged record under its typedef's name.
    tags: BTreeSet<String>,
}

impl ViewPointees {
    pub(crate) fn note_record(&mut self, node: &Value) {
        if node["tagUsed"].as_str() == Some("struct")
            && let Some(tag) = node["name"].as_str().filter(|tag| !tag.is_empty())
        {
            self.tags.insert(tag.to_owned());
        }
    }

    pub(crate) fn note_typedef(&mut self, name: &str, resolved: Option<&str>) {
        let new = Named::of(resolved);
        let joined = match self.names.remove(name) {
            Some(old) => old.join(new),
            None => new,
        };
        self.names.insert(name.to_owned(), joined);
    }

    /// `text` with the typedef name of a single pointer's pointee replaced by
    /// the type it names; any other text unchanged.
    pub(crate) fn read(&self, text: &str) -> String {
        self.resolved(text).unwrap_or_else(|| text.to_owned())
    }

    fn resolved(&self, text: &str) -> Option<String> {
        let (pointee, tail) = text.split_once('*')?;
        if tail.contains(['*', '(', '[']) || pointee.contains(['(', '[']) {
            return None;
        }
        let (qualifiers, names): (Vec<_>, Vec<_>) = pointee
            .split_whitespace()
            .partition(|word| matches!(*word, "const" | "volatile" | "_Atomic" | "__unaligned"));
        let [name] = names.as_slice() else {
            return None;
        };
        let named = self.names.get(*name)?;
        let read = match named {
            Named::Type(read)
                if read
                    .split_once("struct ")
                    .is_none_or(|(_, tag)| self.tags.contains(tag)) =>
            {
                read.clone()
            }
            _ if named.volatile_or_atomic() => format!("volatile {name}"),
            _ => return None,
        };
        let mut words = qualifiers;
        words.push(&read);
        Some(format!("{} *{tail}", words.join(" ")))
    }
}

/// The shared vectors' reading (`QCore.UncastLaterLowerings.typedefViewAdmitted`):
/// one name declared twice, then a `void *` viewed as a pointer to it.
#[cfg(test)]
pub(crate) fn vector_admitted(first: (&str, bool), second: (&str, bool), tag: bool) -> bool {
    use crate::typed_actual_cast_sizeof::{ActualPosition, admit_pointer_cast_actual, cast_input};
    let mut pointees = ViewPointees::default();
    for (shape, hidden) in [first, second] {
        let text = match shape {
            "scalar" => "int",
            "otherScalar" => "double",
            "taggedStruct" => "struct one",
            "otherStruct" => "struct two",
            "opaque" => "union u",
            other => panic!("unknown shape `{other}`"),
        };
        let text = if hidden {
            format!("volatile {text}")
        } else {
            text.to_owned()
        };
        pointees.note_typedef("name", Some(&text));
    }
    if tag {
        for name in ["one", "two"] {
            pointees.note_record(&serde_json::json!({"tagUsed": "struct", "name": name}));
        }
    }
    let to = pointees.read("name *");
    let class = crate::cast_semantics::classify("BitCast", "void *", &to);
    admit_pointer_cast_actual(cast_input(class, "void *", &to, ActualPosition::Borrowed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_one_name_of_a_single_pointer_is_replaced() {
        let mut pointees = ViewPointees::default();
        pointees.note_typedef("byte_t", Some("unsigned char"));
        pointees.note_typedef("held_t", Some("_Atomic(int)"));
        pointees.note_typedef("list_t", Some("volatile int[4]"));
        for (text, read) in [
            ("byte_t *", "unsigned char *"),
            ("const byte_t *const", "const unsigned char *const"),
            ("volatile byte_t *", "volatile unsigned char *"),
            ("held_t *", "volatile held_t *"),
            ("list_t *", "volatile list_t *"),
            ("byte_t **", "byte_t **"),
            ("byte_t (*)[4]", "byte_t (*)[4]"),
            ("byte_t", "byte_t"),
            ("unsigned int *", "unsigned int *"),
            ("other_t *", "other_t *"),
        ] {
            assert_eq!(pointees.read(text), read, "{text}");
        }
    }
}
