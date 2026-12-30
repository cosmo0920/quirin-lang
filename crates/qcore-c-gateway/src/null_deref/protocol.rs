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

//! Card **OTEL-PROTO-NULL-CONDITIONAL-READING** (gateway rule 93): the
//! layouts of the protobuf-c messages a unit declares, as protoc-c 1.5
//! generates them, read from Clang's typed AST of the unit's headers.
//!
//! A **message record** is a complete `struct TAG` whose first member is
//! `ProtobufCMessage base`. Its members are read as:
//!
//! * a **singular** message member: a pointer to a message record outside a
//!   oneof union;
//! * a **repeated** message member `F`: a pointer to pointer to a message
//!   record with an integer sibling `n_F` (its count);
//! * a **oneof** message member `M`: a pointer to a message record inside the
//!   anonymous union that follows the oneof's discriminant `O_case`, selected
//!   when the discriminant equals `M`'s field number. protoc-c names the
//!   numbers `PREFIX__O_M` with the constant `PREFIX__O__NOT_SET` beside
//!   them, `PREFIX` the message's upper-case full name: the number is read
//!   only where exactly one `__NOT_SET` constant's prefix spells the record's
//!   tag (letters compared without underscores, case-insensitively) and the
//!   member's constant exists; otherwise the member is [`Field::Other`].
//!
//! Anything else is [`Field::Other`]. An OpenTelemetry message is a message
//! record whose tag starts `Opentelemetry__Proto__`. The reading is
//! syntactic over the generated declarations; a layout it cannot read
//! confers nothing.

use std::collections::BTreeMap;

use qcore_core::null_conditional::Field;
use serde_json::Value;

use crate::typed_c_ast::kind;

use super::ast::{self, kids};

/// One member of a complete struct, as declared.
#[derive(Clone, Debug, Default)]
struct RawMember {
    name: String,
    /// The member's type spelling (desugared where Clang states it).
    ty: String,
    /// The oneof discriminant governing it, when it sits in a union.
    case: Option<String>,
}

/// The protobuf-c message layouts of one unit.
#[derive(Clone, Debug, Default)]
pub(super) struct Layouts {
    records: BTreeMap<String, Vec<RawMember>>,
    /// Every enumeration constant's value, by name.
    constants: BTreeMap<String, i128>,
}

impl Layouts {
    /// Whether the unit declares any message record.
    pub(super) fn any(&self) -> bool {
        self.records.keys().any(|tag| self.is_message(tag))
    }

    /// Record an enumeration constant.
    pub(super) fn constant(&mut self, name: &str, value: i128) {
        self.constants.entry(name.to_owned()).or_insert(value);
    }

    /// Read a complete struct's members (with its oneof unions).
    pub(super) fn read_record(&mut self, decl: &Value) {
        if decl["tagUsed"] != "struct" || decl["completeDefinition"] != true {
            return;
        }
        let Some(tag) = decl["name"].as_str() else {
            return;
        };
        let mut members = Vec::new();
        let mut last_case: Option<String> = None;
        for child in kids(decl) {
            match kind(child) {
                "FieldDecl" => {
                    let name = child["name"].as_str().unwrap_or("").to_owned();
                    if name.ends_with("_case") {
                        last_case = Some(name.clone());
                    }
                    if !name.is_empty() {
                        members.push(RawMember {
                            name,
                            ty: spelled(child),
                            case: None,
                        });
                    }
                }
                "RecordDecl" if child["tagUsed"] == "union" && child["name"].is_null() => {
                    let case = last_case.clone();
                    for member in kids(child).filter(|c| kind(c) == "FieldDecl") {
                        let name = member["name"].as_str().unwrap_or("").to_owned();
                        if name.is_empty() {
                            continue;
                        }
                        members.push(RawMember {
                            name,
                            ty: spelled(member),
                            case: case.clone(),
                        });
                    }
                }
                _ => {}
            }
        }
        self.records.entry(tag.to_owned()).or_insert(members);
    }

    /// Whether `tag` is a message record (first member `ProtobufCMessage
    /// base`).
    pub(super) fn is_message(&self, tag: &str) -> bool {
        self.records.get(tag).is_some_and(|members| {
            members.first().is_some_and(|first| {
                first.name == "base"
                    && first.case.is_none()
                    && matches!(
                        first.ty.trim(),
                        "ProtobufCMessage" | "struct ProtobufCMessage"
                    )
            })
        })
    }

    /// Whether `tag` is an OpenTelemetry message record.
    pub(super) fn is_otel_message(&self, tag: &str) -> bool {
        tag.starts_with("Opentelemetry__Proto__") && self.is_message(tag)
    }

    /// The message record a pointer type spelling points to (`T *`).
    pub(super) fn message_of_pointer(&self, unit: &ast::Unit, spelled: &str) -> Option<String> {
        let tag = super::walk::record_tag(unit, spelled, true)?;
        self.is_message(&tag).then_some(tag)
    }

    /// The message record a pointer-to-pointer type spelling points to
    /// (`T **`).
    pub(super) fn message_of_array(&self, unit: &ast::Unit, spelled: &str) -> Option<String> {
        let text = spelled.trim();
        let inner = text.strip_suffix('*')?.trim_end();
        if !inner.ends_with('*') {
            return None;
        }
        self.message_of_pointer(unit, inner)
    }

    /// Card OTEL-NULL-STRING-BYTES-FACTS: whether `spelled` is a by-value
    /// `ProtobufCBinaryData` struct with an unsigned integer `len` and a
    /// pointer `data` (never a pointer `ProtobufCBinaryData *`, which is a
    /// repeated bytes field).
    pub(super) fn is_binary_data(&self, unit: &ast::Unit, spelled: &str) -> bool {
        let Some(tag) = super::walk::record_tag(unit, spelled, false) else {
            return false;
        };
        if !matches!(tag.as_str(), "ProtobufCBinaryData" | "_ProtobufCBinaryData") {
            return false;
        }
        self.records.get(&tag).is_some_and(|members| {
            members.iter().any(|m| {
                m.name == "len" && m.case.is_none() && ast::integer_type(&m.ty) == Some(true)
            }) && members
                .iter()
                .any(|m| m.name == "data" && m.case.is_none() && ast::is_pointer(&m.ty))
        })
    }

    /// How member `field` of message record `tag` is laid out; the count
    /// and discriminant are given as member names (`n_F`, `O_case`).
    pub(super) fn field(&self, unit: &ast::Unit, tag: &str, field: &str) -> RawField {
        if !self.is_message(tag) {
            return RawField::Other;
        }
        let Some(members) = self.records.get(tag) else {
            return RawField::Other;
        };
        let Some(member) = members.iter().find(|m| m.name == field) else {
            return RawField::Other;
        };
        if let Some(case) = &member.case {
            let Some(number) = self.member_number(tag, case, field) else {
                return RawField::Other;
            };
            if self.message_of_pointer(unit, &member.ty).is_some() {
                return RawField::Member {
                    case: case.clone(),
                    number,
                };
            }
            if is_string_pointer(&member.ty) {
                return RawField::StringMember {
                    case: case.clone(),
                    number,
                };
            }
            if self.is_binary_data(unit, &member.ty) {
                return RawField::BytesMember {
                    case: case.clone(),
                    number,
                };
            }
            return RawField::Other;
        }
        if self.message_of_array(unit, &member.ty).is_some() {
            let count = format!("n_{field}");
            let counted = members
                .iter()
                .any(|m| m.name == count && m.case.is_none() && ast::is_integer_type(&m.ty));
            return if counted {
                RawField::Repeated { count }
            } else {
                RawField::Other
            };
        }
        if self.message_of_pointer(unit, &member.ty).is_some() {
            return RawField::Singular;
        }
        if is_string_pointer(&member.ty) {
            return RawField::String;
        }
        if self.is_binary_data(unit, &member.ty) {
            return RawField::Bytes;
        }
        RawField::Other
    }

    /// The field number of oneof member `member` of `tag`, whose
    /// discriminant is `case` (`O_case`).
    fn member_number(&self, tag: &str, case: &str, member: &str) -> Option<i128> {
        let oneof = case.strip_suffix("_case")?.to_ascii_uppercase();
        let not_set = format!("__{oneof}__NOT_SET");
        let normal = |text: &str| {
            text.chars()
                .filter(|c| *c != '_')
                .map(|c| c.to_ascii_uppercase())
                .collect::<String>()
        };
        let wanted = normal(tag);
        let prefixes = self
            .constants
            .keys()
            .filter_map(|name| name.strip_suffix(&not_set))
            .filter(|prefix| normal(prefix) == wanted)
            .collect::<Vec<_>>();
        let [prefix] = prefixes.as_slice() else {
            return None;
        };
        let constant = format!("{prefix}__{oneof}_{}", member.to_ascii_uppercase());
        self.constants.get(&constant).copied()
    }
}

/// A member's layout with its count and discriminant as member names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RawField {
    Singular,
    Repeated { count: String },
    Member { case: String, number: i128 },
    String,
    StringMember { case: String, number: i128 },
    Bytes,
    BytesMember { case: String, number: i128 },
    Other,
}

impl RawField {
    /// The layout with its places keyed under the base place `base`.
    pub(super) fn keyed(&self, base: &str, field: &str) -> Field {
        match self {
            Self::Singular => Field::Singular,
            Self::Repeated { count } => Field::Repeated {
                count: format!("{base}^.{count}"),
            },
            Self::Member { case, number } => Field::Member {
                case: format!("{base}^.{case}"),
                number: *number,
            },
            Self::String => Field::String,
            Self::StringMember { case, number } => Field::StringMember {
                case: format!("{base}^.{case}"),
                number: *number,
            },
            Self::Bytes => Field::Bytes {
                len: format!("{base}^.{field}.len"),
            },
            Self::BytesMember { case, number } => Field::BytesMember {
                case: format!("{base}^.{case}"),
                number: *number,
                len: format!("{base}^.{field}.len"),
            },
            Self::Other => Field::Other,
        }
    }
}

/// Card OTEL-NULL-STRING-BYTES-FACTS: whether `spelled` is a singular string
/// pointer (`char *`, never `char **`, `unsigned char *`, or `signed char *`).
fn is_string_pointer(spelled: &str) -> bool {
    let words = spelled
        .replace('*', " * ")
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile" | "restrict" | "__restrict"))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    words.len() == 2 && words[0] == "char" && words[1] == "*"
}

fn spelled(node: &Value) -> String {
    node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or("")
        .to_owned()
}
